use super::*;

#[test]
fn migration_keeps_legacy_usage_unknown_and_totals_separate() {
    let conn = Connection::open_in_memory().unwrap();
    db::migrate_to(&conn, 57).unwrap();
    let project = crate::projects::create(
        &conn,
        crate::projects::ProjectDraft {
            name: "Accounting".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let chat = crate::projects::new_chat(&conn, &project.id, Some("m".into())).unwrap();
    conn.execute("INSERT INTO usage (conversation_id,model,prompt_tokens,output_tokens,wall_ms,created_at) VALUES (?1,'m',5,NULL,10,?2)", params![chat.id, db::now()]).unwrap();
    db::migrate_to(&conn, db::MIGRATIONS.len()).unwrap();
    let legacy: (Option<i64>, Option<i64>) = conn
        .query_row("SELECT model_requests,output_tokens FROM usage", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(legacy, (None, None));
    let stats = TurnStats {
        model_requests: Some(2),
        prompt_eval_count: Some(10),
        eval_count: Some(3),
        ..Default::default()
    };
    record_step(&conn, &chat.id, "m", &stats, 20, "shared-step").unwrap();
    record_step(
        &conn,
        &chat.id,
        "other",
        &TurnStats {
            model_requests: Some(1),
            ..Default::default()
        },
        5,
        "shared-step",
    )
    .unwrap();
    let totals = for_project(&conn, &project.id).unwrap().all;
    assert_eq!(totals.steps, 2);
    assert_eq!(totals.model_requests, 3);
    assert_eq!(totals.untracked_steps, 1);
    assert_eq!(
        (totals.prompt_tokens, totals.output_tokens, totals.wall_ms),
        (15, 3, 35)
    );
    let detail = breakdown(&conn, &project.id).unwrap();
    assert_eq!(detail.chats[0].totals, totals);
    assert_eq!(detail.days.iter().map(|d| d.steps).sum::<u64>(), 2);
    assert_eq!(
        detail
            .models
            .iter()
            .map(|m| m.totals.model_requests)
            .sum::<u64>(),
        3
    );
}

#[tokio::test]
async fn concurrent_request_counters_are_isolated() {
    let (one, two) = tokio::join!(
        count_requests(async {
            request_started();
            tokio::task::yield_now().await;
        }),
        count_requests(async {
            request_started();
            tokio::task::yield_now().await;
            request_started();
        })
    );
    assert_eq!(one.1, 1);
    assert_eq!(two.1, 2);
    assert_eq!(count_requests(async {}).await.1, 0);
}

#[tokio::test]
async fn pre_cancelled_call_does_not_count_a_request() {
    let client = crate::ollama::Ollama::new("http://localhost:1");
    let (result, count) = count_requests(client.chat_stream(
        "m",
        &[],
        None,
        &crate::context::GenParams::default(),
        &std::sync::atomic::AtomicBool::new(true),
        |_| Ok(()),
    ))
    .await;
    assert!(result.is_err());
    assert_eq!(count, 0);
}

#[tokio::test]
async fn openai_compatibility_retry_counts_both_http_attempts() {
    let (url, seen) = crate::agent::tests::fake_ollama(vec![
        "400 {\"error\":{\"message\":\"unsupported logprobs\"}}".into(),
        "data: {\"choices\":[{\"delta\":{\"content\":\"Done\"},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":7,\"completion_tokens\":2}}\n\ndata: [DONE]\n\n".into(),
    ]).await;
    let client = crate::openai::OpenAiCompat::new(url, None);
    let mut stats = TurnStats::default();
    let (result, count) = count_requests(client.chat_stream(
        "m",
        &[],
        None,
        &crate::context::GenParams {
            logprobs: true,
            ..Default::default()
        },
        &std::sync::atomic::AtomicBool::new(false),
        |chunk| {
            stats.observe(&chunk);
            Ok(())
        },
    ))
    .await;
    result.unwrap();
    assert_eq!(count, 2);
    assert_eq!(seen.lock().unwrap().len(), 2);
    assert_eq!(
        (stats.prompt_eval_count, stats.eval_count),
        (Some(7), Some(2))
    );
}
