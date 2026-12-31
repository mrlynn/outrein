use super::*;
use std::sync::atomic::AtomicBool;

async fn cancellation_case(before: bool, answer: Option<Decision>, stop: bool) {
    let state = tests::state_for("http://localhost:1");
    let ws = tests::workspace_with("a.txt", "original");
    let conv = db::create_conversation(&state.db.lock().unwrap(), None, Some(ws.clone())).unwrap();
    db::set_setting(
        &state.db.lock().unwrap(),
        &permission_key("write_file"),
        if before { "allow" } else { "ask" },
    )
    .unwrap();
    let ctx = ToolCtx {
        conv: &conv.id,
        turn_id: "test",
        workspace: Some(Path::new(&ws)),
        profile: None,
        shell: tools::ShellPolicy::platform_default(),
        trace_key: &conv.id,
        delegation: None,
        subagent: None,
        model: "m",
        look_back: false,
        more_tools: None,
    };
    let call = StoredToolCall {
        id: "cancelled-write".into(),
        name: "write_file".into(),
        arguments: serde_json::json!({"path":"a.txt","content":"changed"}),
        parse_error: None,
        diff: None,
        note: None,
    };
    let cancel = AtomicBool::new(before);
    let sink = |event| {
        if let ChatEvent::ApprovalNeeded { call_id, .. } = event {
            if let Some(decision) = answer {
                let pending = state.pending.lock().unwrap().remove(&call_id).unwrap();
                pending.tx.send(decision).unwrap();
            }
            // The response is queued before Stop, but the awaiting task has not
            // resumed. No sleeps or scheduler timing decide this race.
            if stop {
                cancel.store(true, Ordering::SeqCst);
            }
        }
        Ok(())
    };
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        run_one(
            &state,
            &ctx,
            &call,
            &mut Overlay::new(),
            false,
            &sink,
            &cancel,
            &ToolClock::new(),
        ),
    )
    .await;
    let contents = std::fs::read_to_string(Path::new(&ws).join("a.txt")).unwrap();
    std::fs::remove_dir_all(&ws).unwrap();
    assert!(result.is_ok(), "cancellation must wake an approval waiter");
    let result = result.unwrap();
    if before || stop {
        assert_eq!(contents, "original", "stopped tools must not write");
        assert!(result.is_err() || result.is_ok_and(|(ok, _)| !ok));
        if !before {
            assert_eq!(
                permission_for(&state, "write_file").unwrap(),
                Permission::Ask
            );
        }
    } else {
        assert_eq!(contents, "changed");
        assert!(result.unwrap().0);
    }
    assert!(state.pending.lock().unwrap().is_empty());
}

#[tokio::test]
async fn cancelled_before_dispatch_does_not_write() {
    cancellation_case(true, None, true).await;
}
#[tokio::test]
async fn stop_wins_over_queued_allow() {
    cancellation_case(false, Some(Decision::Approve), true).await;
}
#[tokio::test]
async fn stop_wins_over_queued_always_allow() {
    cancellation_case(false, Some(Decision::AlwaysAllow), true).await;
}
#[tokio::test]
async fn cancellation_wakes_a_pending_approval_without_a_response() {
    cancellation_case(false, None, true).await;
}
#[tokio::test]
async fn approval_without_stop_still_runs() {
    cancellation_case(false, Some(Decision::Approve), false).await;
}

#[tokio::test]
async fn stop_overrides_every_queued_approval_kind() {
    let state = tests::state_for("http://localhost:1");
    let cancel = AtomicBool::new(true);
    for decision in [
        Decision::Approve,
        Decision::AlwaysAllow,
        Decision::AllowFolder,
        Decision::AlwaysFolder,
        Decision::Branch,
        Decision::Stay,
        Decision::AllowApp,
        Decision::AlwaysApp,
    ] {
        let (tx, rx) = oneshot::channel();
        tx.send(decision).unwrap();
        assert!(matches!(
            tool_decision(&state, "call", rx, &cancel).await,
            Decision::Deny
        ));
    }
}

#[tokio::test]
async fn stop_wakes_an_already_polling_approval_and_cleans_up() {
    use std::future::Future;
    use std::task::Poll;
    let state = tests::state_for("http://localhost:1");
    let cancel = AtomicBool::new(false);
    let (tx, rx) = oneshot::channel();
    state.pending.lock().unwrap().insert(
        "call".into(),
        Pending {
            conversation_id: "chat".into(),
            tx,
            label: "test".into(),
            kind: AskKind::Tool,
        },
    );
    let waiting = tool_decision(&state, "call", rx, &cancel);
    tokio::pin!(waiting);
    std::future::poll_fn(|cx| {
        assert!(waiting.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
    cancel.store(true, Ordering::SeqCst);
    let decision = tokio::time::timeout(std::time::Duration::from_secs(2), waiting)
        .await
        .unwrap();
    assert!(matches!(decision, Decision::Deny));
    assert!(state.pending.lock().unwrap().is_empty());
}
