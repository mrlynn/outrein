use super::*;
use serde_json::json;

type UsageRow = (Option<i64>, Option<i64>, Option<i64>, String);
async fn run_recorded(replies: Vec<String>, openai: bool) -> (Vec<UsageRow>, usize) {
    run_recorded_with_cancel(replies, openai, false).await
}
async fn run_recorded_with_cancel(
    replies: Vec<String>,
    openai: bool,
    stop: bool,
) -> (Vec<UsageRow>, usize) {
    let (url, seen) = tests::fake_ollama(replies).await;
    let state = tests::state_for(&url);
    let model = if openai {
        crate::backend::save(
            &state.db.lock().unwrap(),
            &[crate::backend::BackendConfig {
                id: "test".into(),
                name: "test".into(),
                kind: crate::backend::Kind::OpenAi,
                base_url: format!("{url}/v1"),
                api_key: None,
                key_ref: None,
                enabled: true,
                builtin: false,
                auto: false,
                hosted: None,
            }],
        )
        .unwrap();
        "test::m"
    } else {
        "m"
    };
    let ws = tests::workspace_with("a.txt", "test");
    let conv = db::create_conversation(&state.db.lock().unwrap(), None, Some(ws.clone())).unwrap();
    subagent::set_enabled(&state.db.lock().unwrap(), true).unwrap();
    let _ = run(
        &state,
        RunArgs {
            conversation_id: conv.id.clone(),
            model: model.into(),
            content: "Inspect the file".into(),
            use_tools: true,
            images: vec![],
            attachments: vec![],
        },
        &|event| {
            if stop && matches!(event, ChatEvent::Delta { .. }) {
                crate::runtime::stop_chat(&state, &conv.id);
            }
            Ok(())
        },
    )
    .await;
    let conn = state.db.lock().unwrap();
    let rows = conn.prepare("SELECT model_requests, prompt_tokens, output_tokens, logical_step_id FROM usage WHERE conversation_id=?1 ORDER BY id").unwrap()
        .query_map([&conv.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap()
        .collect::<Result<Vec<UsageRow>, _>>().unwrap();
    let count = seen.lock().unwrap().len();
    std::fs::remove_dir_all(ws).unwrap();
    (rows, count)
}
fn good() -> String {
    format!(
        "{}\n",
        json!({"message":{"role":"assistant","content":"Done"},"done":true,"prompt_eval_count":10,"eval_count":2})
    )
}

#[tokio::test]
async fn tool_fallback_counts_two_requests_but_one_logical_step() {
    let (rows, requests) = run_recorded(
        vec![
            "400 {\"error\":\"model does not support tools\"}".into(),
            good(),
        ],
        false,
    )
    .await;
    assert_eq!(requests, 2);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].0, Some(1));
    assert_eq!(rows[1].0, Some(1));
    assert_eq!(rows[0].3, rows[1].3);
    assert_eq!((rows[0].1, rows[0].2), (None, None));
    assert_eq!((rows[1].1, rows[1].2), (Some(10), Some(2)));
}
#[tokio::test]
async fn transient_retry_counts_physical_requests() {
    let (rows, requests) = run_recorded(vec!["503 model busy".into(), good()], false).await;
    assert_eq!(requests, 2);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, Some(2));
    assert_eq!((rows[0].1, rows[0].2), (Some(10), Some(2)));
}
#[tokio::test]
async fn interrupted_openai_preserves_last_usage_without_double_counting() {
    let body = concat!(
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":17,\"completion_tokens\":2}}\n\n",
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":17,\"completion_tokens\":3}}\n\n"
    );
    let (rows, requests) = run_recorded(vec![body.into()], true).await;
    assert_eq!(requests, 1);
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].1, rows[0].2), (Some(17), Some(3)));
    assert_eq!(rows[0].0, Some(1));
}
#[tokio::test]
async fn interrupted_subagent_preserves_known_usage() {
    let delegate = format!(
        "{}\n",
        json!({"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":"delegate","arguments":{"agent":"explorer","task":"Inspect a.txt"}}}]},"done":true})
    );
    let interrupted = format!(
        "{}\n",
        json!({"message":{"role":"assistant","content":"Partial"},"done":false,"prompt_eval_count":23,"eval_count":4})
    );
    let (rows, requests) = run_recorded(vec![delegate, interrupted, good()], false).await;
    assert_eq!(requests, 3);
    assert_eq!(rows.len(), 3);
    assert_eq!((rows[1].1, rows[1].2), (Some(23), Some(4)));
    assert!(rows.iter().all(|r| r.0 == Some(1)));
    assert_ne!(rows[0].3, rows[1].3);
}

#[tokio::test]
async fn error_chunk_preserves_usage_but_not_pending_calls() {
    let body = format!(
        "{}\n",
        json!({"error":"stream failed","prompt_eval_count":31,"eval_count":5,"message":{"role":"assistant","tool_calls":[{"function":{"name":"read_file","arguments":{"path":"a.txt"}}}]}})
    );
    let (rows, requests) = run_recorded(vec![body], false).await;
    assert_eq!(requests, 1);
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].1, rows[0].2), (Some(31), Some(5)));
}

#[tokio::test]
async fn successful_openai_usage_is_not_added_twice() {
    let body = concat!(
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":17,\"completion_tokens\":3}}\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"Done\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n"
    );
    let (rows, requests) = run_recorded(vec![body.into()], true).await;
    assert_eq!(requests, 1);
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].1, rows[0].2), (Some(17), Some(3)));
}

#[tokio::test]
async fn user_stop_keeps_usage_already_reported() {
    let body = concat!(
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":19,\"completion_tokens\":4}}\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"Stop now\"}}]}\n\n"
    );
    let (rows, requests) = run_recorded_with_cancel(vec![body.into()], true, true).await;
    assert_eq!(requests, 1);
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].1, rows[0].2), (Some(19), Some(4)));
    assert_eq!(rows[0].0, Some(1));
}
