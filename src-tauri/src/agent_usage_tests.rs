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

#[tokio::test]
async fn compaction_routing_and_fallback_share_step_but_preserve_all_usage() {
    let reply = |message: Value, n: u64| {
        format!(
            "{}\n",
            json!({
                "message": message, "done": true, "prompt_eval_count": n * 10, "eval_count": n
            })
        )
    };
    let call = |name: &str, arguments: Value| {
        json!({"role":"assistant", "content":"",
        "tool_calls":[{"function":{"name":name,"arguments":arguments}}]})
    };
    let (url, seen) = tests::fake_ollama(vec![
        reply(call("read_file", json!({"path":"a.txt"})), 1),
        reply(call("read_file", json!({"path":"b.txt"})), 2),
        reply(call("read_file", json!({"path":"b.txt"})), 3),
        reply(
            json!({"role":"assistant","content":"## Facts learned\na.txt is all A."}),
            4,
        ),
        // After compaction the heavy model proposes more exploration, so
        // the router discards this batch and reruns on the fast model.
        reply(call("read_file", json!({"path":"discarded.txt"})), 5),
        "400 {\"error\":\"model does not support tools\"}".into(),
        reply(json!({"role":"assistant","content":"Done."}), 7),
    ])
    .await;
    let state = tests::state_for(&url);
    let ws = tests::workspace_with("a.txt", &"A".repeat(7_000));
    std::fs::write(Path::new(&ws).join("b.txt"), "B".repeat(7_000)).unwrap();
    let conv = {
        let conn = state.db.lock().unwrap();
        for model in ["ollama::base", "ollama::fast", "ollama::heavy"] {
            db::set_setting(&conn, &context::num_ctx_key(model), "8192").unwrap();
        }
        let conv = db::create_conversation(&conn, None, Some(ws.clone())).unwrap();
        let profile = crate::profiles::save(
            &conn,
            crate::profiles::Profile {
                id: String::new(),
                name: "Accounting regression".into(),
                system_prompt: String::new(),
                model: None,
                fast_model: Some("ollama::fast".into()),
                heavy_model: Some("ollama::heavy".into()),
                verify_command: None,
                verify_max_retries: None,
                review_edits: false,
                plan_first: false,
                icon: None,
                tagline: None,
                look: None,
                greeting: None,
                tone: vec![],
                sample: None,
                kit: None,
                use_tools: true,
                allowed_tools: None,
            },
        )
        .unwrap();
        crate::profiles::set_for_conversation(&conn, &conv.id, Some(&profile.id)).unwrap();
        conv
    };
    run(
        &state,
        RunArgs {
            conversation_id: conv.id.clone(),
            model: "ollama::base".into(),
            content: "read the files".into(),
            use_tools: true,
            images: vec![],
            attachments: vec![],
        },
        &|_| Ok(()),
    )
    .await
    .unwrap();
    let requests: Vec<Value> = seen
        .lock()
        .unwrap()
        .iter()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(
        requests
            .iter()
            .map(|r| r["model"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["fast", "heavy", "fast", "heavy", "heavy", "fast", "fast"]
    );
    assert!(
        requests[3].get("tools").is_none(),
        "compaction must actually occur"
    );
    assert!(requests[3].to_string().contains("Facts learned"));
    for request in &requests[4..] {
        assert!(
            request.to_string().contains("a.txt is all A."),
            "summary must survive routing and fallback"
        );
    }
    assert!(requests[5].get("tools").is_some());
    assert!(
        requests[6].get("tools").is_none(),
        "native-tool fallback must actually occur"
    );
    let conn = state.db.lock().unwrap();
    let rows = conn.prepare("SELECT model_requests, prompt_tokens, output_tokens, logical_step_id FROM usage WHERE conversation_id=?1 ORDER BY id").unwrap()
        .query_map([&conv.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap()
        .collect::<Result<Vec<UsageRow>, _>>().unwrap();
    assert_eq!(rows.len(), 7);
    assert!(rows.iter().all(|r| r.0 == Some(1)));
    assert_eq!(
        rows.iter().map(|r| (r.1, r.2)).collect::<Vec<_>>(),
        [
            (Some(10), Some(1)),
            (Some(20), Some(2)),
            (Some(30), Some(3)),
            (Some(40), Some(4)),
            (Some(50), Some(5)),
            (None, None),
            (Some(70), Some(7)),
        ]
    );
    assert_eq!(
        rows.iter()
            .map(|r| &r.3)
            .collect::<std::collections::HashSet<_>>()
            .len(),
        3
    );
    assert!(
        rows[3..].iter().all(|r| r.3 == rows[3].3),
        "summary, discarded route, rejection and fallback are one step"
    );
    assert_eq!(rows[1].3, rows[2].3);
    let history = db::list_messages(&conn, &conv.id).unwrap();
    assert!(
        !history
            .iter()
            .any(|m| m.tool_calls.as_ref().is_some_and(|calls| calls
                .iter()
                .any(|c| c.arguments.to_string().contains("discarded.txt"))))
    );
    drop(conn);
    std::fs::remove_dir_all(ws).unwrap();
}

#[tokio::test]
async fn later_finish_marker_does_not_dispatch_truncated_write() {
    for truncated in [true, false] {
        let first = if truncated { "length" } else { "tool_calls" };
        let body = format!(
            "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
            json!({"choices":[{"delta":{},"finish_reason":first}]}),
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"write","function":{
                "name":"write_file","arguments":"{\"path\":\"a.txt\",\"content\":\"changed\"}"
            }}]},"finish_reason":"tool_calls"}]})
        );
        let done = "data: {\"choices\":[{\"delta\":{\"content\":\"Done\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
        let (url, seen) = tests::fake_ollama(vec![body, done.into()]).await;
        let state = tests::state_for(&url);
        let ws = tests::workspace_with("a.txt", "original");
        let conv = {
            let conn = state.db.lock().unwrap();
            crate::backend::save(
                &conn,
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
            db::set_setting(&conn, &permission_key("write_file"), "allow").unwrap();
            db::create_conversation(&conn, None, Some(ws.clone())).unwrap()
        };
        run(
            &state,
            RunArgs {
                conversation_id: conv.id.clone(),
                model: "test::m".into(),
                content: "Update a.txt".into(),
                use_tools: true,
                images: vec![],
                attachments: vec![],
            },
            &|_| Ok(()),
        )
        .await
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(Path::new(&ws).join("a.txt")).unwrap(),
            if truncated { "original" } else { "changed" }
        );
        let requests = seen.lock().unwrap();
        assert_eq!(
            requests.len(),
            2,
            "use only the existing recovery allowance"
        );
        let history = db::list_messages(&state.db.lock().unwrap(), &conv.id).unwrap();
        assert_eq!(history.iter().any(|m| m.role == "tool"), !truncated);
        if truncated {
            let recovery: Value = serde_json::from_str(&requests[1]).unwrap();
            assert!(
                recovery["messages"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|m| m["role"] != "tool" && m.get("tool_calls").is_none())
            );
            assert!(
                history
                    .iter()
                    .all(|m| m.tool_calls.as_ref().is_none_or(Vec::is_empty))
            );
        }
        std::fs::remove_dir_all(ws).unwrap();
    }
}

#[tokio::test]
async fn unterminated_tail_after_finish_never_dispatches_or_retries_write() {
    let body = format!(
        "data: {}\n\ndata: {{\"error\":",
        json!({
            "choices":[{"delta":{"tool_calls":[{"index":0,"id":"write","function":{
                "name":"write_file","arguments":"{\"path\":\"a.txt\",\"content\":\"changed\"}"
            }}]},"finish_reason":"tool_calls"}],
            "usage":{"prompt_tokens":19,"completion_tokens":5}
        })
    );
    let done = "data: {\"choices\":[{\"delta\":{\"content\":\"Done\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
    let (url, seen) = tests::fake_ollama(vec![body, done.into()]).await;
    let state = tests::state_for(&url);
    let ws = tests::workspace_with("a.txt", "original");
    let conv = {
        let conn = state.db.lock().unwrap();
        crate::backend::save(
            &conn,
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
        db::set_setting(&conn, &permission_key("write_file"), "allow").unwrap();
        db::create_conversation(&conn, None, Some(ws.clone())).unwrap()
    };
    let _ = run(
        &state,
        RunArgs {
            conversation_id: conv.id.clone(),
            model: "test::m".into(),
            content: "Update a.txt".into(),
            use_tools: true,
            images: vec![],
            attachments: vec![],
        },
        &|_| Ok(()),
    )
    .await;
    assert_eq!(
        std::fs::read_to_string(Path::new(&ws).join("a.txt")).unwrap(),
        "original"
    );
    assert_eq!(
        seen.lock().unwrap().len(),
        1,
        "never automatically replay an interrupted stream"
    );
    let conn = state.db.lock().unwrap();
    let history = db::list_messages(&conn, &conv.id).unwrap();
    assert!(
        history
            .iter()
            .all(|m| m.role != "tool" && m.tool_calls.as_ref().is_none_or(Vec::is_empty))
    );
    let row: (i64, i64, i64, i64) = conn.query_row(
        "SELECT COUNT(*), SUM(model_requests), SUM(prompt_tokens), SUM(output_tokens) FROM usage WHERE conversation_id=?1",
        [&conv.id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap();
    assert_eq!(row, (1, 1, 19, 5));
    drop(conn);
    std::fs::remove_dir_all(ws).unwrap();
}

#[tokio::test]
async fn alternate_choice_write_never_dispatches() {
    let body = format!(
        "data: {}\n\ndata: [DONE]\n\n",
        json!({
            "choices":[
                {"index":0,"delta":{"content":"No change needed."},"finish_reason":"stop"},
                {"index":1,"delta":{"tool_calls":[{"index":0,"id":"alternate","function":{
                    "name":"write_file","arguments":"{\"path\":\"a.txt\",\"content\":\"changed\"}"
                }}]},"finish_reason":"tool_calls"}
            ], "usage":{"prompt_tokens":19,"completion_tokens":5}
        })
    );
    let done = "data: {\"choices\":[{\"delta\":{\"content\":\"Done\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
    let (url, seen) = tests::fake_ollama(vec![body, done.into()]).await;
    let state = tests::state_for(&url);
    let ws = tests::workspace_with("a.txt", "original");
    let conv = {
        let conn = state.db.lock().unwrap();
        crate::backend::save(
            &conn,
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
        db::set_setting(&conn, &permission_key("write_file"), "allow").unwrap();
        db::create_conversation(&conn, None, Some(ws.clone())).unwrap()
    };
    run(
        &state,
        RunArgs {
            conversation_id: conv.id.clone(),
            model: "test::m".into(),
            content: "Update a.txt".into(),
            use_tools: true,
            images: vec![],
            attachments: vec![],
        },
        &|_| Ok(()),
    )
    .await
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(Path::new(&ws).join("a.txt")).unwrap(),
        "original"
    );
    assert_eq!(
        seen.lock().unwrap().len(),
        1,
        "alternate choices must not add tool steps"
    );
    let conn = state.db.lock().unwrap();
    let history = db::list_messages(&conn, &conv.id).unwrap();
    assert!(
        history
            .iter()
            .any(|m| m.role == "assistant" && m.content == "No change needed.")
    );
    assert!(
        history
            .iter()
            .all(|m| m.role != "tool" && m.tool_calls.as_ref().is_none_or(Vec::is_empty))
    );
    let row: (i64, i64, i64, i64) = conn.query_row(
        "SELECT COUNT(*), SUM(model_requests), SUM(prompt_tokens), SUM(output_tokens) FROM usage WHERE conversation_id=?1",
        [&conv.id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap();
    assert_eq!(row, (1, 1, 19, 5));
    drop(conn);
    std::fs::remove_dir_all(ws).unwrap();
}
