use super::*;
use crate::db;
use store::{AssignmentScope as Scope, Selection};

fn set(conn: &Connection, scope: Scope<'_>, ids: &[&str]) {
    let version = store::assignment(conn, &scope, "build")
        .unwrap()
        .map_or(0, |a| a.version);
    store::assign(
        conn,
        &scope,
        "build",
        version,
        &Selection::Override {
            agent_ids: ids.iter().map(|s| s.to_string()).collect(),
        },
        1,
    )
    .unwrap();
}

#[test]
fn preserves_empty_overrides_inheritance_versions_and_fix_role() {
    let conn = db::open_in_memory().unwrap();
    conn.execute(
        "INSERT INTO board_cards(number,title,note,since) VALUES(7,'Test','',1)",
        [],
    )
    .unwrap();
    let t = store::legacy_task(&conn, "roost-7").unwrap().unwrap();
    set(&conn, Scope::Global, &["codex", "claude-code"]);
    assert_eq!(
        for_card(&conn, "roost-7", "fix").unwrap().candidates,
        ["codex", "claude-code"]
    );
    set(&conn, Scope::Task(&t.id), &[]);
    let empty = for_card(&conn, "roost-7", "build").unwrap();
    assert!(empty.candidates.is_empty());
    assert_eq!(empty.source, "task");
    set(&conn, Scope::Task(&t.id), &["outrein:local"]);
    let changed = for_card(&conn, "roost-7", "build").unwrap();
    assert_ne!(changed.versions, empty.versions);
    assert_eq!(changed.candidates, ["outrein:local"]);
    let v = store::assignment(&conn, &Scope::Task(&t.id), "build")
        .unwrap()
        .unwrap()
        .version;
    store::assign(
        &conn,
        &Scope::Task(&t.id),
        "build",
        v,
        &Selection::Inherit,
        2,
    )
    .unwrap();
    assert_eq!(
        for_card(&conn, "roost-7", "build").unwrap().candidates,
        ["codex", "claude-code"]
    );
    let starts: i64 = conn
        .query_row("SELECT count(*) FROM board_starts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(starts, 0);
}

fn cap(id: &str) -> tools::Capability {
    tools::Capability {
        version: 1,
        agent_id: id.into(),
        adapter_id: id.into(),
        enabled: true,
        availability: "available".into(),
        start_jobs: vec!["build".into()],
        observe: true,
        open_session: true,
        stop_owned: true,
        resume_owned: false,
        evidence: vec![],
        usage: false,
        model: None,
    }
}

#[test]
fn explicit_selection_never_substitutes_and_rejects_disabled_unknown_or_observe_only() {
    let r = Resolution {
        candidates: vec!["codex".into(), "claude-code".into()],
        versions: vec![],
        source: "task".into(),
    };
    let caps = vec![cap("codex"), cap("claude-code")];
    assert_eq!(
        validate(&r, &caps, "codex", "build").unwrap().agent_id,
        "codex"
    );
    assert!(validate(&r, &caps, "", "build").is_err());
    assert!(validate(&r, &caps, "outrein", "build").is_err());
    for bad in [
        tools::Capability {
            version: 2,
            ..cap("codex")
        },
        tools::Capability {
            enabled: false,
            ..cap("codex")
        },
        tools::Capability {
            availability: "unknown".into(),
            ..cap("codex")
        },
        tools::Capability {
            start_jobs: vec![],
            ..cap("codex")
        },
    ] {
        assert!(validate(&r, &[bad, cap("claude-code")], "codex", "build").is_err());
    }
}

#[test]
fn malformed_legacy_choice_is_not_an_empty_default() {
    let conn = db::open_in_memory().unwrap();
    conn.execute(
        "INSERT INTO board_crew(card,job,who) VALUES('','build','not json')",
        [],
    )
    .unwrap();
    assert!(for_card(&conn, "card", "build").is_err());
}

#[test]
fn initiative_defaults_and_task_overrides_preserve_reassignment_and_clear() {
    let conn = db::open_in_memory().unwrap();
    let content = store::RevisionInput {
        title: "Initiative".into(),
        instructions: String::new(),
        acceptance_criteria: vec![],
        project_id: None,
        source_snapshot_id: None,
        created_at: 1,
    };
    let source = store::IssueIdentity {
        host: "github.com".into(),
        node_id: "fixture".into(),
        repository: "fixture/repo".into(),
        number: 1,
    };
    let initiative = store::import_initiative(&conn, &source, &content).unwrap();
    conn.execute(
        "INSERT INTO board_cards(number,title,note,since) VALUES(7,'Test','',1)",
        [],
    )
    .unwrap();
    let t = store::legacy_task(&conn, "roost-7").unwrap().unwrap();
    set(&conn, Scope::Global, &["codex"]);
    set(&conn, Scope::Initiative(&initiative.id), &["claude-code"]);
    assert_eq!(
        resolve(&conn, Some(&t.id), Some(&initiative.id), "build")
            .unwrap()
            .candidates,
        ["claude-code"]
    );
    set(&conn, Scope::Task(&t.id), &["outrein:local"]);
    assert_eq!(
        resolve(&conn, Some(&t.id), Some(&initiative.id), "build")
            .unwrap()
            .candidates,
        ["outrein:local"]
    );
    board::choose(&conn, "roost-7", "build", &[]).unwrap();
    assert_eq!(
        resolve(&conn, Some(&t.id), Some(&initiative.id), "build")
            .unwrap()
            .candidates,
        ["claude-code"]
    );
}

#[test]
fn native_profile_model_and_disabled_source_are_descriptive_not_execution_authority() {
    let conn = db::open_in_memory().unwrap();
    conn.execute("INSERT INTO profiles(id,name,system_prompt,model,use_tools,created_at) VALUES('fixture','Local','','ollama::fixture',1,1)", []).unwrap();
    let hands = ["outrein:fixture", "codex", "observer"].map(|key| board::Hand {
        key: key.into(),
        name: key.into(),
        who: None,
        app: None,
    });
    let caps = tools::capabilities(&conn, &hands).unwrap();
    assert_eq!(caps[0].model.as_deref(), Some("ollama::fixture"));
    assert!(caps[0].start_jobs.is_empty());
    assert!(!caps[1].enabled);
    assert!(caps[2].start_jobs.is_empty());
    assert!(!caps[2].stop_owned);
    assert!(!caps[2].resume_owned);
    assert!(caps.iter().all(|c| c.version == 1));
}

#[test]
fn prepared_plan_binds_assignment_versions_and_keeps_existing_ownership_checks() {
    use super::super::notes::tests::Temp;
    use std::process::Command;
    let temp = Temp::new();
    std::fs::create_dir_all(&temp.0).unwrap();
    for args in [
        vec!["init", "-q", "-b", "trunk"],
        vec![
            "-c",
            "user.name=fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "fixture",
        ],
    ] {
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(&temp.0)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let conn = db::open_in_memory().unwrap();
    conn.execute("INSERT INTO projects(id,name,workspace,created_at,updated_at) VALUES('p','Fixture',?1,'','')", [temp.0.to_string_lossy()]).unwrap();
    conn.execute(
        "INSERT INTO board_cards(number,title,note,since) VALUES(7,'Test','',1)",
        [],
    )
    .unwrap();
    let card = board::Card {
        id: "roost-7".into(),
        column: board::Column::Ready,
        kind: "own".into(),
        title: "Test".into(),
        note: "Task only".into(),
        mine: true,
        number: Some(7),
        link: None,
        project_id: Some("p".into()),
        project_name: None,
        pulls: vec![],
        branches: vec![],
        work: vec![],
        by: vec![],
        started: None,
    };
    tools::Tool::Claude.choose(&conn, true).unwrap();
    board::choose(&conn, &card.id, "build", &["claude-code".into()]).unwrap();
    let caps = [cap("claude-code"), cap("codex")];
    let before = prepare(&conn, &card, "build", tools::Tool::Claude, &caps).unwrap();
    assert_eq!(before.plan.text.matches("Task only").count(), 1);
    assert!(prepare(&conn, &card, "build", tools::Tool::Codex, &caps).is_err());
    let json = serde_json::to_value(&before).unwrap();
    assert_eq!(serde_json::from_value::<Prepared>(json).unwrap(), before);
    assert!(
        serde_json::from_value::<Prepared>(serde_json::to_value(&before.plan).unwrap()).is_err()
    );
    board::choose(&conn, &card.id, "build", &["codex".into()]).unwrap();
    assert!(prepare(&conn, &card, "build", tools::Tool::Claude, &caps).is_err());
    board::choose(&conn, &card.id, "build", &["claude-code".into()]).unwrap();
    let after = prepare(&conn, &card, "build", tools::Tool::Claude, &caps).unwrap();
    assert_eq!(before.plan, after.plan);
    assert_ne!(before, after); // An ABA reassignment still invalidates the old confirmation.
    let foreign = board::Card {
        mine: false,
        ..card.clone()
    };
    assert!(prepare(&conn, &foreign, "build", tools::Tool::Claude, &caps).is_err());
    tools::Tool::Claude.choose(&conn, false).unwrap();
    assert!(prepare(&conn, &card, "build", tools::Tool::Claude, &caps).is_err());
    let starts: i64 = conn
        .query_row("SELECT count(*) FROM board_starts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(starts, 0);
}

#[test]
fn disabling_a_reporter_preserves_assignment_without_offering_it_as_a_new_choice() {
    let conn = db::open_in_memory().unwrap();
    let temp = super::super::notes::tests::Temp::new();
    conn.execute_batch("INSERT INTO board_cards(number,title,note,since) VALUES(7,'Test','',1);
        INSERT INTO outside_work(id,source,app,session,folder,title,stage,started_at,seen_at) VALUES('1','robin','Robin','s','','','finished',1,1);").unwrap();
    board::choose(&conn, "roost-7", "build", &["robin".into()]).unwrap();
    super::super::reporters::choose(&conn, &temp.0, "robin", false).unwrap();
    let board = board::board(&conn, &temp.0, vec![], 0).unwrap();
    assert!(!board.crew.iter().any(|h| h.key == "robin"));
    assert_eq!(
        board
            .choices
            .iter()
            .find(|c| c.card == "roost-7" && c.job == "build")
            .unwrap()
            .who,
        ["robin"]
    );
    let cap = board
        .capabilities
        .iter()
        .find(|c| c.agent_id == "robin")
        .unwrap();
    assert!(!cap.enabled);
    assert!(cap.start_jobs.is_empty());
}

#[test]
fn fix_can_explicitly_select_any_capable_agent_but_does_not_relax_other_roles() {
    let assigned = Resolution {
        candidates: vec!["claude-code".into()],
        versions: vec!["fixture:1".into()],
        source: "task".into(),
    };
    let capable = tools::Capability {
        start_jobs: vec!["build".into(), "fix".into()],
        ..cap("codex")
    };
    assert_eq!(
        validate(&assigned, std::slice::from_ref(&capable), "codex", "fix")
            .unwrap()
            .agent_id,
        "codex"
    );
    assert!(validate(&assigned, std::slice::from_ref(&capable), "codex", "build").is_err());
    assert!(validate(&assigned, std::slice::from_ref(&capable), "", "fix").is_err());
    for unavailable in [
        tools::Capability {
            enabled: false,
            ..capable.clone()
        },
        tools::Capability {
            availability: "unknown".into(),
            ..capable.clone()
        },
        tools::Capability {
            version: 2,
            ..capable.clone()
        },
        tools::Capability {
            start_jobs: vec![],
            ..capable.clone()
        },
    ] {
        assert!(validate(&assigned, &[unavailable], "codex", "fix").is_err());
    }
}
