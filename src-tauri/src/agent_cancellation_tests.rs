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

// Exercise the real approval entry points, including their persistence and
// dispatch behavior, rather than only the shared decision helper.
async fn specialized_approval_case(kind: &str, answer: Option<Decision>, stop: bool) {
    specialized_approval_timing_case(kind, answer, stop, false).await;
}

async fn specialized_approval_timing_case(
    kind: &str,
    answer: Option<Decision>,
    stop: bool,
    after_poll: bool,
) {
    let state = tests::state_for("http://localhost:1");
    let ws = if kind == "branch" {
        crate::git::tests::repo()
            .expect("git is required for branch regression")
            .to_string_lossy()
            .into_owned()
    } else {
        tests::workspace_with("original.txt", "original")
    };
    let outside = tests::workspace_with("target.txt", "original");
    let conv = db::create_conversation(&state.db.lock().unwrap(), None, Some(ws.clone())).unwrap();
    db::set_setting(
        &state.db.lock().unwrap(),
        &permission_key("write_file"),
        "allow",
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
    let target = if kind == "folder" {
        Path::new(&outside).join("target.txt")
    } else {
        Path::new(&ws).join("approval-target.txt")
    };
    let call = StoredToolCall {
        id: "specialized-approval".into(),
        name: "write_file".into(),
        arguments: serde_json::json!({"path": target, "content": "changed"}),
        parse_error: None,
        diff: None,
        note: None,
    };
    let app = crate::computer::AppInfo {
        name: "Test App".into(),
        bundle_id: "org.outrein.test-approval".into(),
        pid: 0,
    };
    let cancel = AtomicBool::new(false);
    let asks = std::sync::atomic::AtomicUsize::new(0);
    let proposed_branch = Mutex::new(None::<String>);
    let sink = |event| {
        if let ChatEvent::ApprovalNeeded {
            call_id,
            folder,
            app,
            branch,
            ..
        } = event
        {
            assert_eq!(folder.is_some(), kind == "folder");
            assert_eq!(app.is_some(), kind == "app");
            assert_eq!(branch.is_some(), kind == "branch");
            if let Some(branch) = branch {
                *proposed_branch.lock().unwrap() = Some(branch.proposed);
            }
            asks.fetch_add(1, Ordering::SeqCst);
            if after_poll {
                return Ok(());
            }
            if let Some(decision) = answer {
                state
                    .pending
                    .lock()
                    .unwrap()
                    .remove(&call_id)
                    .unwrap()
                    .tx
                    .send(decision)
                    .unwrap();
            }
            if stop {
                cancel.store(true, Ordering::SeqCst);
            }
        }
        Ok(())
    };
    let clock = ToolClock::new();
    let waiting = async {
        if kind == "app" {
            ask_app(&state, &ctx, &call, &app, &sink, &cancel, &clock)
                .await
                .unwrap()
        } else {
            run_one(
                &state,
                &ctx,
                &call,
                &mut Overlay::new(),
                false,
                &sink,
                &cancel,
                &clock,
            )
            .await
            .unwrap()
            .0
        }
    };
    tokio::pin!(waiting);
    if after_poll {
        use std::future::Future;
        use std::task::Poll;
        assert!(stop);
        // Drive the actual entry point until its approval receiver is Pending.
        // Queue an optional response and Stop before polling it again.
        std::future::poll_fn(|cx| {
            assert!(waiting.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        assert_eq!(asks.load(Ordering::SeqCst), 1);
        assert!(state.pending.lock().unwrap().contains_key(&call.id));
        assert!(!cancel.load(Ordering::SeqCst));
        if let Some(decision) = answer {
            state
                .pending
                .lock()
                .unwrap()
                .remove(&call.id)
                .unwrap()
                .tx
                .send(decision)
                .unwrap();
        }
        cancel.store(true, Ordering::SeqCst);
    }
    let granted = tokio::time::timeout(std::time::Duration::from_secs(2), waiting)
        .await
        .expect("Stop must release the actual approval waiter");
    assert_eq!(asks.load(Ordering::SeqCst), 1);
    assert_eq!(granted, !stop);
    assert!(state.pending.lock().unwrap().is_empty());
    let conn = state.db.lock().unwrap();
    if stop {
        assert!(
            crate::folders::list_chat(&conn, &conv.id)
                .unwrap()
                .is_empty()
        );
        assert!(crate::folders::list_always(&conn).unwrap().is_empty());
        assert!(!crate::computer::granted(&conn, &conv.id, &app.bundle_id).unwrap());
        assert!(!crate::computer::granted(&conn, "another-chat", &app.bundle_id).unwrap());
        assert!(
            crate::gitops::branch_choice(&conn, &conv.id)
                .unwrap()
                .is_none()
        );
        if kind == "folder" {
            assert_eq!(std::fs::read_to_string(&target).unwrap(), "original");
        } else {
            assert!(!target.exists());
        }
        if kind == "branch" {
            let output = std::process::Command::new("git")
                .args(["branch", "--format=%(refname:short)"])
                .current_dir(&ws)
                .output()
                .unwrap();
            assert!(output.status.success());
            assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), "main");
        }
    } else if kind == "app" {
        assert!(crate::computer::granted(&conn, &conv.id, &app.bundle_id).unwrap());
    } else {
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "changed");
        if kind == "folder" {
            let expected = Path::new(&outside)
                .canonicalize()
                .unwrap()
                .to_string_lossy()
                .into_owned();
            assert_eq!(
                crate::folders::list_chat(&conn, &conv.id).unwrap(),
                [expected]
            );
            assert!(crate::folders::list_always(&conn).unwrap().is_empty());
            assert!(
                crate::folders::list_chat(&conn, "another-chat")
                    .unwrap()
                    .is_empty()
            );
        } else if kind == "branch" {
            assert_eq!(
                crate::gitops::branch_choice(&conn, &conv.id).unwrap(),
                Some(crate::gitops::BranchChoice::Branch)
            );
            let proposed = proposed_branch.lock().unwrap().clone().unwrap();
            assert_ne!(proposed, "main");
            let current = std::process::Command::new("git")
                .args(["branch", "--show-current"])
                .current_dir(&ws)
                .output()
                .unwrap();
            assert!(current.status.success());
            assert_eq!(String::from_utf8(current.stdout).unwrap().trim(), proposed);
            let branches = std::process::Command::new("git")
                .args(["branch", "--format=%(refname:short)"])
                .current_dir(&ws)
                .output()
                .unwrap();
            assert!(branches.status.success());
            let branches = String::from_utf8(branches.stdout).unwrap();
            let mut actual: Vec<_> = branches.lines().collect();
            actual.sort_unstable();
            let mut expected = vec!["main", proposed.as_str()];
            expected.sort_unstable();
            assert_eq!(actual, expected);
        }
    }
    drop(conn);
    std::fs::remove_dir_all(&ws).unwrap();
    std::fs::remove_dir_all(outside).unwrap();
}

#[tokio::test]
async fn folder_approval_stop_does_not_grant_or_write() {
    for answer in [
        Some(Decision::AllowFolder),
        Some(Decision::AlwaysFolder),
        None,
    ] {
        specialized_approval_case("folder", answer, true).await;
    }
    specialized_approval_case("folder", Some(Decision::AllowFolder), false).await;
}

#[tokio::test]
async fn app_approval_stop_does_not_persist_access() {
    for answer in [None, Some(Decision::AllowApp), Some(Decision::AlwaysApp)] {
        specialized_approval_case("app", answer, true).await;
    }
    specialized_approval_case("app", Some(Decision::AllowApp), false).await;
}

#[tokio::test]
async fn branch_approval_stop_does_not_choose_branch_or_edit() {
    for answer in [None, Some(Decision::Branch), Some(Decision::Stay)] {
        specialized_approval_case("branch", answer, true).await;
    }
    specialized_approval_case("branch", Some(Decision::Branch), false).await;
}

#[tokio::test]
async fn folder_approval_stop_after_waiter_polls() {
    for answer in [
        None,
        Some(Decision::AllowFolder),
        Some(Decision::AlwaysFolder),
    ] {
        specialized_approval_timing_case("folder", answer, true, true).await;
    }
}

#[tokio::test]
async fn app_approval_stop_after_waiter_polls() {
    for answer in [None, Some(Decision::AllowApp), Some(Decision::AlwaysApp)] {
        specialized_approval_timing_case("app", answer, true, true).await;
    }
}

#[tokio::test]
async fn branch_approval_stop_after_waiter_polls() {
    for answer in [None, Some(Decision::Branch), Some(Decision::Stay)] {
        specialized_approval_timing_case("branch", answer, true, true).await;
    }
}
