use crate::db;
use rusqlite::Connection;

#[test]
fn upgrading_a_legacy_board_keeps_its_card_and_creates_a_durable_revision() {
    let conn = Connection::open_in_memory().unwrap();
    db::migrate_to(&conn, 68).unwrap();
    conn.execute_batch("PRAGMA foreign_keys=ON;
        INSERT INTO board_cards(number,title,note,since) VALUES(7,'Labels','For jars',42);
        INSERT INTO board_ready VALUES('roost-7',43);
        INSERT INTO board_crew VALUES('roost-7','build','[\"outrein:local\"]');
        INSERT INTO board_starts(folder,card,job,session,branch,at) VALUES('/fixture/copy','roost-7','build','old-session','b',44);").unwrap();
    db::migrate(&conn).unwrap();
    let title: String = conn.query_row("SELECT r.title FROM roost_tasks t JOIN roost_revisions r ON r.id=t.current_revision_id WHERE t.legacy_card_id='roost-7'", [], |r| r.get(0)).unwrap();
    assert_eq!(title, "Labels");
    for table in ["board_cards", "board_ready", "board_crew", "board_starts"] {
        let count: i64 = conn
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }
}

use super::{board, own, start, store::*};
use std::path::PathBuf;

struct FileDb(PathBuf);
impl FileDb {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("outrein-roost-{}.sqlite", uuid::Uuid::new_v4())))
    }
}
impl Drop for FileDb {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", self.0.display()));
        }
    }
}
fn content(title: &str) -> RevisionInput {
    RevisionInput {
        title: title.into(),
        instructions: "Bounded task".into(),
        acceptance_criteria: vec!["Preserve data".into()],
        project_id: None,
        source_snapshot_id: None,
        created_at: 10,
    }
}
fn source(node: &str) -> IssueIdentity {
    IssueIdentity {
        host: "github.com".into(),
        node_id: node.into(),
        repository: "example/fixture".into(),
        number: 1,
    }
}
fn count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}
fn workspace_input() -> WorkspaceInput {
    WorkspaceInput {
        project_id: "fixture-project".into(),
        folder: "/fixture/workspace".into(),
        branch: "work".into(),
        base_commit: "0123456789abcdef".into(),
        owner: "roost".into(),
    }
}

#[test]
fn failed_migration_rolls_back_schema_data_and_version_and_can_be_reopened() {
    let file = FileDb::new();
    {
        let conn = Connection::open(&file.0).unwrap();
        db::migrate_to(&conn, 68).unwrap();
        conn.execute_batch("INSERT INTO board_cards(title,note,since) VALUES('Keep me','Exact text',12); CREATE TABLE roost_history(collision TEXT);").unwrap();
        assert!(db::migrate(&conn).is_err());
        assert!(conn.is_autocommit());
        assert_eq!(
            conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            68
        );
        assert_eq!(
            conn.query_row(
                "SELECT count(*) FROM sqlite_master WHERE name='roost_tasks'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
        assert_eq!(
            conn.query_row("SELECT note FROM board_cards", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "Exact text"
        );
        conn.execute_batch("DROP TABLE roost_history").unwrap();
    }
    let conn = db::open(&file.0).unwrap();
    let first = legacy_task(&conn, "roost-1").unwrap().unwrap();
    db::migrate(&conn).unwrap();
    assert_eq!(legacy_task(&conn, "roost-1").unwrap().unwrap(), first);
    assert_eq!(count(&conn, "roost_revisions"), 1);
}

#[test]
fn imported_identity_membership_and_assignment_versions_survive_restart() {
    let file = FileDb::new();
    let (initiative_id, task_id, revision_id);
    {
        let conn = db::open(&file.0).unwrap();
        let initiative =
            import_initiative(&conn, &source("parent"), &content("Initiative")).unwrap();
        let imported = import_task(&conn, Some(&source("child")), &content("Package")).unwrap();
        add_member(&conn, &initiative.id, &imported.id).unwrap();
        add_member(&conn, &initiative.id, &imported.id).unwrap();
        assign(
            &conn,
            &AssignmentScope::Global,
            "build",
            0,
            &Selection::Override {
                agent_ids: vec!["fixture-native".into()],
            },
            11,
        )
        .unwrap();
        assign(
            &conn,
            &AssignmentScope::Task(&imported.id),
            "build",
            0,
            &Selection::Override { agent_ids: vec![] },
            12,
        )
        .unwrap();
        initiative_id = initiative.id;
        task_id = imported.id;
        revision_id = imported.current_revision_id;
    }
    let conn = db::open(&file.0).unwrap();
    assert_eq!(
        initiative_by_id(&conn, &initiative_id)
            .unwrap()
            .unwrap()
            .task_ids,
        vec![task_id.clone()]
    );
    let mut moved = source("child");
    moved.repository = "example/renamed".into();
    moved.number = 99;
    let same = import_task(
        &conn,
        Some(&moved),
        &content("Remote replacement must not silently overwrite local revision"),
    )
    .unwrap();
    assert_eq!(same.id, task_id);
    assert_eq!(same.current_revision_id, revision_id);
    assert_eq!(same.source.unwrap().repository, "example/renamed");
    let scope = AssignmentScope::Task(&task_id);
    assert_eq!(
        assignment(&conn, &scope, "build")
            .unwrap()
            .unwrap()
            .selection,
        Selection::Override { agent_ids: vec![] }
    );
    assert!(assign(&conn, &scope, "build", 0, &Selection::Inherit, 13).is_err());
    assert_eq!(
        assign(&conn, &scope, "build", 1, &Selection::Inherit, 13)
            .unwrap()
            .version,
        2
    );
    assert!(matches!(
        assignment(&conn, &AssignmentScope::Global, "build")
            .unwrap()
            .unwrap()
            .selection,
        Selection::Override { .. }
    ));
    assert_eq!(count(&conn, "roost_members"), 1);
}

#[test]
fn legacy_unknowns_stay_unknown_and_malformed_choices_are_preserved() {
    let conn = Connection::open_in_memory().unwrap();
    db::migrate_to(&conn, 68).unwrap();
    conn.execute_batch(
        "INSERT INTO board_ready VALUES('example/fixture#9',10);
        INSERT INTO board_crew VALUES('example/fixture#9','review','broken json');
        INSERT INTO board_crew VALUES('','build','[1]');",
    )
    .unwrap();
    db::migrate(&conn).unwrap();
    let task = legacy_task(&conn, "example/fixture#9").unwrap().unwrap();
    assert!(task.source.is_none());
    assert!(task.current_revision_id.is_none());
    assert_eq!(
        assignment(&conn, &AssignmentScope::Task(&task.id), "review")
            .unwrap()
            .unwrap()
            .selection,
        Selection::LegacyUnknown {
            raw: "broken json".into()
        }
    );
    assert!(matches!(
        assignment(&conn, &AssignmentScope::Global, "build")
            .unwrap()
            .unwrap()
            .selection,
        Selection::LegacyUnknown { .. }
    ));
    assert_eq!(count(&conn, "roost_attempts"), 0);
    assert_eq!(count(&conn, "board_ready"), 1);
}

#[test]
fn existing_card_and_choice_writers_keep_immutable_revisions_after_delete() {
    let mut conn = db::open_in_memory().unwrap();
    let number = own::save(&conn, None, "First", "Original", None).unwrap();
    let card = own::id(number);
    let task_id = legacy_task(&conn, &card).unwrap().unwrap().id;
    own::save(&conn, Some(number), "Second", "Changed", None).unwrap();
    board::choose(&conn, &card, "build", &["fixture-agent".into()]).unwrap();
    board::choose(&conn, &card, "build", &[]).unwrap();
    own::finish(&conn, number, true, 20).unwrap();
    assert_eq!(
        count(&conn, "roost_acceptances"),
        0,
        "a legacy Done flag is not acceptance"
    );
    own::delete(&mut conn, number).unwrap();
    let versions = revisions(&conn, &task_id).unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[0].content.title, "First");
    assert_eq!(versions[1].content.title, "Second");
    assert_eq!(
        versions[1].predecessor_id.as_deref(),
        Some(versions[0].id.as_str())
    );
    assert!(
        task(&conn, &task_id)
            .unwrap()
            .unwrap()
            .archived_at
            .is_some()
    );
    assert!(matches!(
        assignment(&conn, &AssignmentScope::Task(&task_id), "build")
            .unwrap()
            .unwrap()
            .selection,
        Selection::Inherit
    ));
    assert_eq!(count(&conn, "board_cards"), 0);
    assert!(
        conn.execute("UPDATE roost_revisions SET title='Lost'", [])
            .is_err()
    );
    assert!(conn.execute("DELETE FROM roost_revisions", []).is_err());
}

#[test]
fn old_start_writers_retain_every_observation_after_workspace_removal() {
    let conn = db::open_in_memory().unwrap();
    conn.execute("INSERT INTO board_starts(folder,card,job,session,branch,at) VALUES('/fixture/old','unknown-card','build','','b',1)",[]).unwrap();
    start::keep(
        &conn,
        std::path::Path::new("/fixture/old"),
        "same-session",
        2,
    )
    .unwrap();
    start::keep(
        &conn,
        std::path::Path::new("/fixture/old"),
        "same-session",
        3,
    )
    .unwrap();
    conn.execute("DELETE FROM board_starts WHERE folder='/fixture/old'", [])
        .unwrap();
    let task = legacy_task(&conn, "unknown-card").unwrap().unwrap();
    let observations = legacy_starts(&conn, &task.id).unwrap();
    assert_eq!(observations.len(), 4);
    assert_eq!(observations[1].at, 2);
    assert_eq!(observations[2].at, 3);
    assert_eq!(observations[3].observation, "removed");
    assert!(task.current_revision_id.is_none());
    assert_eq!(count(&conn, "roost_attempts"), 0);
}

#[test]
fn write_failure_cannot_leave_half_a_task_or_history() {
    let conn = db::open_in_memory().unwrap();
    conn.execute_batch("CREATE TEMP TRIGGER fail_revision BEFORE INSERT ON roost_revisions BEGIN SELECT RAISE(ABORT,'injected write failure'); END;").unwrap();
    assert!(import_task(&conn, None, &content("Must roll back")).is_err());
    assert!(conn.is_autocommit());
    assert_eq!(count(&conn, "roost_tasks"), 0);
    assert_eq!(count(&conn, "roost_history"), 0);
    conn.execute_batch("DROP TRIGGER fail_revision").unwrap();
    let task = import_task(&conn, None, &content("Saved")).unwrap();
    let revision = task.current_revision_id.unwrap();
    conn.execute_batch("CREATE TEMP TRIGGER fail_pointer BEFORE UPDATE OF current_revision_id ON roost_tasks BEGIN SELECT RAISE(ABORT,'injected pointer failure'); END;").unwrap();
    assert!(revise(&conn, &task.id, Some(&revision), &content("Not saved")).is_err());
    assert_eq!(revisions(&conn, &task.id).unwrap().len(), 1);
    assert_eq!(history(&conn, &task.id, 0, 100).unwrap().len(), 1);
}

#[test]
fn task_revision_compare_and_swap_rejects_stale_edits() {
    let conn = db::open_in_memory().unwrap();
    let task = import_task(&conn, None, &content("One")).unwrap();
    let old = task.current_revision_id.unwrap();
    let next = revise(&conn, &task.id, Some(&old), &content("Two")).unwrap();
    assert!(revise(&conn, &task.id, Some(&old), &content("Stale")).is_err());
    assert_eq!(
        self::task(&conn, &task.id)
            .unwrap()
            .unwrap()
            .current_revision_id,
        Some(next)
    );
    assert_eq!(revisions(&conn, &task.id).unwrap().len(), 2);
    assert!(
        conn.execute(
            "UPDATE roost_tasks SET current_revision_id='missing' WHERE id=?1",
            [&task.id]
        )
        .is_err()
    );
}

#[test]
fn repeated_attempts_keep_distinct_ids_even_with_the_same_provider_session() {
    let file = FileDb::new();
    let (task_id, workspace_id, first, second);
    {
        let conn = db::open(&file.0).unwrap();
        let task = import_task(&conn, None, &content("Build")).unwrap();
        task_id = task.id;
        workspace_id = create_workspace(&conn, &workspace_input()).unwrap();
        let mut input = AttemptInput {
            task_revision_id: task.current_revision_id.unwrap(),
            workspace_id: workspace_id.clone(),
            plan_id: "plan-1".into(),
            agent_id: "fixture-agent".into(),
            job: "build".into(),
            created_at: 1,
        };
        first = create_attempt(&conn, &input).unwrap();
        assert!(create_attempt(&conn, &input).is_err());
        let session = Some(Session {
            adapter_id: "fixture-adapter".into(),
            session_id: "same-session".into(),
            owned: true,
        });
        record_attempt_event(
            &conn,
            &first,
            0,
            &AttemptEvent {
                sequence: 1,
                state: "finished".into(),
                session: session.clone(),
                at: 2,
            },
        )
        .unwrap();
        assert!(
            record_attempt_event(
                &conn,
                &first,
                0,
                &AttemptEvent {
                    sequence: 1,
                    state: "running".into(),
                    session: session.clone(),
                    at: 3
                }
            )
            .is_err()
        );
        assert!(
            record_attempt_event(
                &conn,
                &first,
                1,
                &AttemptEvent {
                    sequence: 2,
                    state: "running".into(),
                    session: session.clone(),
                    at: 3
                }
            )
            .is_err()
        );
        input.plan_id = "plan-2".into();
        second = create_attempt(&conn, &input).unwrap();
        record_attempt_event(
            &conn,
            &second,
            0,
            &AttemptEvent {
                sequence: 1,
                state: "running".into(),
                session,
                at: 3,
            },
        )
        .unwrap();
        workspace_state(&conn, &workspace_id, "missing").unwrap();
        input.plan_id = "plan-3".into();
        assert!(create_attempt(&conn, &input).is_err());
    }
    let conn = db::open(&file.0).unwrap();
    assert_ne!(first, second);
    assert_eq!(
        attempt(&conn, &first)
            .unwrap()
            .unwrap()
            .events
            .last()
            .unwrap()
            .state,
        "finished"
    );
    assert_eq!(
        attempt(&conn, &second)
            .unwrap()
            .unwrap()
            .events
            .last()
            .unwrap()
            .state,
        "running"
    );
    assert_eq!(
        workspace(&conn, &workspace_id).unwrap().unwrap().state,
        "missing"
    );
    assert_eq!(
        history(&conn, &task_id, 0, 100)
            .unwrap()
            .iter()
            .filter(|h| h.kind == "attempt")
            .count(),
        2
    );
    assert_eq!(count(&conn, "roost_acceptances"), 0);
}

#[test]
fn source_refresh_cannot_erase_acceptance_or_local_override_history() {
    let file = FileDb::new();
    let (task_id, accepted, override_id, initiative_id);
    {
        let conn = db::open(&file.0).unwrap();
        let initiative = import_initiative(&conn, &source("parent"), &content("Parent")).unwrap();
        initiative_id = initiative.id;
        let task = import_task(&conn, Some(&source("child")), &content("Child")).unwrap();
        task_id = task.id;
        add_member(&conn, &initiative_id, &task_id).unwrap();
        let revision = task.current_revision_id.unwrap();
        let snap = record_snapshot(
            &conn,
            &initiative_id,
            "complete",
            &serde_json::json!({"children":["child"]}),
            1,
        )
        .unwrap();
        override_id = record_override(
            &conn,
            &OverrideInput {
                task_id: task_id.clone(),
                base_snapshot_id: snap,
                supersedes_id: None,
                operation: serde_json::json!({"kind":"remove","dependencyId":"edge-1"}),
                actor_id: "fixture-person".into(),
                reason: "Reviewed local plan".into(),
                created_at: 2,
            },
        )
        .unwrap();
        let deliverable = record_deliverable(
            &conn,
            &DeliverableInput {
                task_revision_id: revision.clone(),
                workspace_id: None,
                kind: "contractArtifact".into(),
                revision: "v1".into(),
                reference: "fixture:contract".into(),
            },
        )
        .unwrap();
        let input = AcceptanceInput {
            task_revision_id: revision.clone(),
            deliverable_id: deliverable,
            scope: Requirement::Contract {
                gate_id: "schema-v1".into(),
            },
            actor_id: "fixture-person".into(),
            reason: "Reviewed contract".into(),
            evidence_ids: vec![],
            limitations: vec!["Manual acceptance; verification incomplete".into()],
            accepted_at: 3,
        };
        accepted = accept(&conn, &input).unwrap();
        record_snapshot(
            &conn,
            &initiative_id,
            "partial",
            &serde_json::json!({"unresolved":["child"]}),
            4,
        )
        .unwrap();
        revise(&conn, &task_id, Some(&revision), &content("Changed child")).unwrap();
        assert!(
            accept(&conn, &input).is_err(),
            "old revision cannot be newly accepted"
        );
    }
    let conn = db::open(&file.0).unwrap();
    let acceptance = acceptances(&conn, &task_id).unwrap();
    assert_eq!(acceptance.len(), 1);
    assert_eq!(acceptance[0].id, accepted);
    assert!(
        matches!(&acceptance[0].input.scope,Requirement::Contract{gate_id} if gate_id=="schema-v1")
    );
    assert_ne!(
        task(&conn, &task_id)
            .unwrap()
            .unwrap()
            .current_revision_id
            .as_deref(),
        Some(acceptance[0].input.task_revision_id.as_str())
    );
    assert_eq!(overrides(&conn, &task_id).unwrap()[0].id, override_id);
    assert_eq!(snapshots(&conn, &initiative_id).unwrap().len(), 2);
    revoke(&conn, &accepted, "fixture-person", "Reopened", 5).unwrap();
    assert_eq!(acceptances(&conn, &task_id).unwrap()[0].revoked_at, Some(5));
    assert_eq!(count(&conn, "roost_acceptances"), 1);
}

#[test]
fn archive_search_and_history_have_stable_pages_beyond_today() {
    let conn = db::open_in_memory().unwrap();
    let mut ids = vec![];
    for title in ["100%_literal", "100%_literal two", "Unrelated"] {
        let t = import_task(&conn, None, &content(title)).unwrap();
        archive(&conn, &t.id, Some(1)).unwrap();
        ids.push(t.id);
    }
    let first = search(&conn, true, "%_", None, 1).unwrap();
    assert_eq!(first.len(), 1);
    let second = search(&conn, true, "%_", Some(&first[0].id), 1).unwrap();
    assert_eq!(second.len(), 1);
    assert_ne!(first[0].id, second[0].id);
    assert!(
        search(&conn, true, "%_", Some(&second[0].id), 1)
            .unwrap()
            .is_empty()
    );
    assert!(search(&conn, false, "", None, 100).unwrap().is_empty());
    let page = history(&conn, &ids[0], 0, 1).unwrap();
    let next = history(&conn, &ids[0], page[0].sequence, 1).unwrap();
    assert_eq!(page[0].kind, "revision");
    assert_eq!(next[0].kind, "archived");
    archive(&conn, &ids[0], None).unwrap();
    assert_eq!(search(&conn, false, "", None, 100).unwrap().len(), 1);
    assert_eq!(
        history(&conn, &ids[0], next[0].sequence, 1).unwrap()[0].kind,
        "restored"
    );
}

#[test]
fn foreign_keys_reject_cross_task_revisions_and_acceptance_artifacts() {
    let conn = db::open_in_memory().unwrap();
    let one = import_task(&conn, None, &content("One")).unwrap();
    let two = import_task(&conn, None, &content("Two")).unwrap();
    let first = one.current_revision_id.unwrap();
    let second = two.current_revision_id.unwrap();
    assert!(
        conn.execute(
            "UPDATE roost_tasks SET current_revision_id=?2 WHERE id=?1",
            rusqlite::params![one.id, second]
        )
        .is_err()
    );
    let artifact = record_deliverable(
        &conn,
        &DeliverableInput {
            task_revision_id: first.clone(),
            workspace_id: None,
            kind: "contractArtifact".into(),
            revision: "v1".into(),
            reference: "fixture:one".into(),
        },
    )
    .unwrap();
    assert!(
        accept(
            &conn,
            &AcceptanceInput {
                task_revision_id: second,
                deliverable_id: artifact.clone(),
                scope: Requirement::Package,
                actor_id: "person".into(),
                reason: "Wrong task".into(),
                evidence_ids: vec![],
                limitations: vec![],
                accepted_at: 1
            }
        )
        .is_err()
    );
    assert_eq!(count(&conn, "roost_acceptances"), 0);
    assert_eq!(deliverables(&conn, &first).unwrap()[0].0, artifact);
}

#[test]
fn failed_attempt_event_write_rolls_back_the_attempt_and_its_history() {
    let conn = db::open_in_memory().unwrap();
    let task = import_task(&conn, None, &content("Task")).unwrap();
    let ws = create_workspace(&conn, &workspace_input()).unwrap();
    conn.execute_batch("CREATE TEMP TRIGGER fail_event BEFORE INSERT ON roost_attempt_events BEGIN SELECT RAISE(ABORT,'injected event failure'); END;").unwrap();
    assert!(
        create_attempt(
            &conn,
            &AttemptInput {
                task_revision_id: task.current_revision_id.unwrap(),
                workspace_id: ws.clone(),
                plan_id: "p".into(),
                agent_id: "a".into(),
                job: "build".into(),
                created_at: 1
            }
        )
        .is_err()
    );
    assert_eq!(count(&conn, "roost_attempts"), 0);
    assert_eq!(history(&conn, &task.id, 0, 100).unwrap().len(), 1);
    workspace_state(&conn, &ws, "archived").unwrap();
    let events = workspace_history(&conn, &ws, 0, 100).unwrap();
    assert_eq!(
        events.iter().map(|e| e.state.as_str()).collect::<Vec<_>>(),
        vec!["available", "archived"]
    );
    assert!(workspace(&conn, &ws).unwrap().is_some());
}

#[test]
fn legacy_statement_and_capture_roll_back_together_on_write_error() {
    let conn = db::open_in_memory().unwrap();
    conn.execute_batch("CREATE TEMP TRIGGER fail_capture BEFORE INSERT ON roost_revisions BEGIN SELECT RAISE(ABORT,'injected capture failure'); END;").unwrap();
    assert!(own::save(&conn, None, "Atomic card", "", None).is_err());
    assert_eq!(count(&conn, "board_cards"), 0);
    assert_eq!(count(&conn, "roost_tasks"), 0);
    assert_eq!(count(&conn, "roost_history"), 0);
}

#[test]
fn legacy_replacements_reuse_identity_without_replacing_durable_records() {
    let conn = db::open_in_memory().unwrap();
    let number = own::save(&conn, None, "Card", "", None).unwrap();
    let card = own::id(number);
    let original = legacy_task(&conn, &card).unwrap().unwrap();
    for agent in ["one", "two"] {
        board::choose(&conn, &card, "review", &[agent.into()]).unwrap();
    }
    assert_eq!(
        assignment(&conn, &AssignmentScope::Task(&original.id), "review")
            .unwrap()
            .unwrap()
            .version,
        2
    );
    for session in ["one", "two"] {
        conn.execute("INSERT OR REPLACE INTO board_starts(folder,card,job,session,branch,at) VALUES('/fixture/copy',?1,'build',?2,'b',1)",rusqlite::params![card,session]).unwrap();
    }
    assert_eq!(legacy_task(&conn, &card).unwrap().unwrap(), original);
    assert_eq!(legacy_starts(&conn, &original.id).unwrap().len(), 2);
    assert_eq!(count(&conn, "roost_revisions"), 1);
}

#[test]
fn upgrade_preserves_every_legacy_column_including_done_ready_and_global_crew() {
    let file = FileDb::new();
    let before;
    fn rows(conn: &Connection) -> Vec<String> {
        let mut all = vec![];
        for sql in [
            "SELECT json_array(number,title,note,project_id,since,done_at) FROM board_cards ORDER BY number",
            "SELECT json_array(card,at) FROM board_ready ORDER BY card",
            "SELECT json_array(card,job,who) FROM board_crew ORDER BY card,job",
            "SELECT json_array(folder,card,job,commit_id,session,branch,at,stopped,tool) FROM board_starts ORDER BY folder",
        ] {
            let mut q = conn.prepare(sql).unwrap();
            all.extend(
                q.query_map([], |r| r.get::<_, String>(0))
                    .unwrap()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap(),
            );
        }
        all
    }
    {
        let conn = Connection::open(&file.0).unwrap();
        db::migrate_to(&conn, 68).unwrap();
        conn.execute_batch("INSERT INTO projects(id,name,created_at,updated_at) VALUES('project','Fixture','','');
            INSERT INTO board_cards(number,title,note,project_id,since,done_at) VALUES(9,'Original','Keep every character ☀','project',12,13);
            INSERT INTO board_ready VALUES('roost-9',14);
            INSERT INTO board_crew VALUES('','build','[\"outrein:local\"]'),('roost-9','review','[\"codex\"]');
            INSERT INTO board_starts(folder,card,job,commit_id,session,branch,at,stopped,tool) VALUES('/fixture/copy','roost-9','review','abc123','session','feature',15,1,'codex');").unwrap();
        before = rows(&conn);
    }
    let conn = db::open(&file.0).unwrap();
    assert_eq!(rows(&conn), before);
    let t = legacy_task(&conn, "roost-9").unwrap().unwrap();
    let retained = revisions(&conn, &t.id).unwrap();
    assert_eq!(retained[0].content.project_id.as_deref(), Some("project"));
    assert_eq!(retained[0].content.instructions, "Keep every character ☀");
    let observations = legacy_starts(&conn, &t.id).unwrap();
    assert_eq!(observations[0].observation, "imported");
    assert_eq!(observations[0].commit_id, "abc123");
    assert_eq!(count(&conn, "roost_acceptances"), 0);
    assert_eq!(count(&conn, "roost_attempts"), 0);
}

#[test]
fn replace_cannot_bypass_immutable_record_guards() {
    let conn = db::open_in_memory().unwrap();
    let task = import_task(&conn, None, &content("Original")).unwrap();
    let revision = task.current_revision_id.unwrap();
    assert!(conn.execute("INSERT OR REPLACE INTO roost_revisions(id,task_id,title,instructions,criteria,created_at) VALUES(?1,?2,'Replaced','','[]',1)",rusqlite::params![revision,task.id]).is_err());
    let first = assign(
        &conn,
        &AssignmentScope::Task(&task.id),
        "build",
        0,
        &Selection::Inherit,
        1,
    )
    .unwrap();
    assert!(conn.execute("INSERT OR REPLACE INTO roost_assignments(id,task_id,role,version,selection,created_at) VALUES('replacement',?1,'build',1,'{\"kind\":\"inherit\"}',1)",[&task.id]).is_err());
    assert_eq!(
        assignment(&conn, &AssignmentScope::Task(&task.id), "build")
            .unwrap()
            .unwrap()
            .id,
        first.id
    );
    assert_eq!(
        revisions(&conn, &task.id).unwrap()[0].content.title,
        "Original"
    );
}

#[test]
fn global_choices_cannot_be_attached_to_an_empty_legacy_card_id() {
    let conn = Connection::open_in_memory().unwrap();
    db::migrate_to(&conn, 68).unwrap();
    conn.execute_batch("INSERT INTO board_ready VALUES('',0); INSERT INTO board_crew VALUES('','build','[\"first\"]');").unwrap();
    db::migrate(&conn).unwrap();
    assert!(
        assignment(&conn, &AssignmentScope::Global, "build")
            .unwrap()
            .is_some()
    );
    board::choose(&conn, "", "build", &["second".into()]).unwrap();
    assert_eq!(
        assignment(&conn, &AssignmentScope::Global, "build")
            .unwrap()
            .unwrap()
            .version,
        2
    );
}
