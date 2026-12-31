use super::*;
use serde_json::json;

fn reply(content: &str, calls: Value, reason: &str) -> String {
    format!(
        "{}\n",
        json!({"message":{"role":"assistant","content":content,"tool_calls":calls},"done":true,"done_reason":reason})
    )
}
fn bad_calls() -> Value {
    json!([{"function":{"name":"read_file","arguments":{"path":"a.txt"}}},
        {"function":{"name":"read_file","arguments":{}}}])
}
async fn run_replies(replies: Vec<String>) -> ((bool, String), Vec<Value>) {
    run_replies_with(replies, false).await
}

async fn run_replies_with(replies: Vec<String>, openai: bool) -> ((bool, String), Vec<Value>) {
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
    let ws = tests::workspace_with("a.txt", "private-file-content");
    let conv = db::create_conversation(&state.db.lock().unwrap(), None, Some(ws.clone())).unwrap();
    let defs = tools::ollama_tool_defs();
    let delegation = Delegation {
        agents: subagent::builtin(),
        tool_defs: &defs,
        chat_model: model,
        workspace: Some(&ws),
        images: vec![],
    };
    let ctx = ToolCtx {
        conv: &conv.id,
        turn_id: "test",
        workspace: Some(Path::new(&ws)),
        profile: None,
        shell: tools::ShellPolicy::platform_default(),
        trace_key: &conv.id,
        delegation: Some(&delegation),
        subagent: None,
        model,
        look_back: false,
        more_tools: None,
    };
    let call = StoredToolCall {
        id: "delegate-test".into(),
        name: "delegate".into(),
        arguments: json!({"agent":"explorer","task":"Inspect the file and report."}),
        parse_error: None,
        diff: None,
        note: None,
    };
    let result = run_subagent(
        &state,
        &ctx,
        &call,
        &mut Overlay::new(),
        false,
        &|_| Ok(()),
        &std::sync::atomic::AtomicBool::new(false),
    )
    .await
    .unwrap();
    let requests = seen
        .lock()
        .unwrap()
        .iter()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    std::fs::remove_dir_all(ws).unwrap();
    (result, requests)
}

#[tokio::test]
async fn empty_reply_gets_a_budgeted_recovery() {
    let ((ok, report), requests) = run_replies(vec![
        reply("", json!([]), "stop"),
        reply("Recovered", json!([]), "stop"),
    ])
    .await;
    assert!(ok && report.contains("Recovered"));
    assert_eq!(requests.len(), 2);
}
#[tokio::test]
async fn malformed_batch_is_discarded_before_recovery() {
    let ((ok, report), requests) = run_replies(vec![
        reply("discard-me", bad_calls(), "stop"),
        reply("Recovered", json!([]), "stop"),
    ])
    .await;
    assert!(ok && report.contains("0 tool calls"));
    assert_eq!(requests.len(), 2);
    assert!(!requests[1].to_string().contains("private-file-content"));
    assert!(!requests[1].to_string().contains("discard-me"));
}
#[tokio::test]
async fn output_limit_discards_calls_and_caps_recovery_output() {
    let ((ok, report), requests) = run_replies(vec![
        reply("discard-me", bad_calls(), "length"),
        reply("Recovered", json!([]), "stop"),
    ])
    .await;
    assert!(ok && report.contains("Recovered") && report.contains("0 tool calls"));
    assert_eq!(requests.len(), 2);
    assert!(
        requests[1]["options"]["num_predict"].as_u64().unwrap()
            <= u64::from(crate::steplimit::RECOVERY_OUTPUT_LIMIT)
    );
    assert!(!requests[1].to_string().contains("discard-me"));
}
#[tokio::test]
async fn repeated_empty_replies_exhaust_exactly_eight_steps() {
    let ((ok, report), requests) = run_replies(vec![reply("", json!([]), "stop"); 9]).await;
    assert!(!ok && report.contains("8 steps"));
    assert_eq!(requests.len(), 8);
}
#[tokio::test]
async fn mixed_failures_can_recover_on_the_eighth_step() {
    let mut replies: Vec<_> = (0..7)
        .map(|i| match i % 3 {
            0 => reply("", json!([]), "stop"),
            1 => reply("discard-me", bad_calls(), "stop"),
            _ => reply("discard-me", bad_calls(), "length"),
        })
        .collect();
    replies.push(reply("Recovered", json!([]), "stop"));
    let ((ok, report), requests) = run_replies(replies).await;
    assert!(ok && report.contains("Recovered") && report.contains("0 tool calls, 8 steps"));
    assert_eq!(requests.len(), 8);
}

#[tokio::test]
async fn native_tool_fallback_does_not_refund_a_step() {
    let mut replies = vec!["400 {\"error\":\"model does not support tools\"}".into()];
    replies.extend(vec![reply("", json!([]), "stop"); 8]);
    let ((ok, report), requests) = run_replies(replies).await;
    assert!(!ok && report.contains("8 steps"));
    assert_eq!(requests.len(), 8);
    assert!(requests[0].get("tools").is_some());
    assert!(requests[1].get("tools").is_none());
}

#[tokio::test]
async fn repeated_malformed_and_truncated_replies_stop_at_eight() {
    for reason in ["stop", "length"] {
        let ((ok, report), requests) =
            run_replies(vec![reply("discard-me", bad_calls(), reason); 9]).await;
        assert!(!ok && report.contains("8 steps"));
        assert_eq!(requests.len(), 8);
        assert!(!report.contains("discard-me"));
        assert!(
            requests
                .iter()
                .all(|r| !r.to_string().contains("private-file-content"))
        );
    }
}

#[tokio::test]
async fn malformed_json_arguments_recover_without_execution() {
    let calls = json!([{"function":{"name":"read_file","arguments":"{bad json"}}]);
    let ((ok, report), requests) = run_replies(vec![
        reply("", calls, "stop"),
        reply("Recovered", json!([]), "stop"),
    ])
    .await;
    assert!(ok && report.contains("0 tool calls, 2 steps"));
    assert_eq!(requests.len(), 2);
}

#[tokio::test]
async fn protocol_error_recovers_but_interrupted_transport_does_not() {
    let bad = "data: {\"error\":{\"message\":\"The model produced output that does not match the expected peg-native format\"}}\n\n";
    let good = "data: {\"choices\":[{\"delta\":{\"content\":\"Recovered\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
    let ((ok, report), requests) = run_replies_with(vec![bad.into(), good.into()], true).await;
    assert!(ok && report.contains("Recovered"));
    assert_eq!(requests.len(), 2);
    let interrupted = "data: {\"choices\":[{\"delta\":{\"content\":\"Partial\"}}]}\n\n";
    let ((ok, _), requests) = run_replies_with(vec![interrupted.into(), good.into()], true).await;
    assert!(!ok);
    assert_eq!(requests.len(), 1);
}

#[tokio::test]
async fn valid_tool_call_after_recovery_runs_normally() {
    let calls = json!([{"function":{"name":"read_file","arguments":{"path":"a.txt"}}}]);
    let ((ok, report), requests) = run_replies(vec![
        reply("", json!([]), "stop"),
        reply("", calls, "stop"),
        reply("Recovered", json!([]), "stop"),
    ])
    .await;
    assert!(ok && report.contains("1 tool call, 3 steps"));
    assert_eq!(requests.len(), 3);
    assert!(requests[2].to_string().contains("private-file-content"));
}
