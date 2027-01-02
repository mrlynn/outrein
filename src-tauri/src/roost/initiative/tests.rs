use super::*;
fn db() -> Connection {
    let c = Connection::open_in_memory().unwrap();
    crate::db::migrate(&c).unwrap();
    c.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    c
}
fn issue(n: i64) -> Issue {
    Issue {
        identity: store::IssueIdentity {
            host: "github.com".into(),
            node_id: format!("node-{n}"),
            repository: "fixture/roost".into(),
            number: n,
        },
        title: format!("WP{n}"),
        body: "- [ ] Keep history".into(),
        state: "open".into(),
        updated_at: "2027-01-01T00:00:00Z".into(),
        milestone: Some("M1".into()),
        labels: vec!["P0".into()],
        sub_issue_count: None,
    }
}
fn observation() -> Observation {
    let children: Vec<_> = (290..306).map(issue).collect();
    let mut blockers: BTreeMap<_, _> = children
        .iter()
        .map(|i| (i.identity.node_id.clone(), vec![]))
        .collect();
    blockers.insert("node-289".into(), vec![]);
    blockers.insert("node-301".into(), vec![issue(291)]);
    Observation {
        parent: Some(issue(289)),
        children,
        children_complete: true,
        blockers,
        errors: vec![],
    }
}
fn card(p: &Plan, n: i64) -> &Card {
    p.cards
        .iter()
        .find(|c| c.source.as_ref().is_some_and(|i| i.identity.number == n))
        .unwrap()
}
fn accept(c: &Connection, card: &Card, gate: Option<&str>) -> String {
    let d = store::record_deliverable(
        c,
        &store::DeliverableInput {
            task_revision_id: card.revision.id.clone(),
            workspace_id: None,
            kind: if gate.is_some() {
                "contractArtifact"
            } else {
                "commit"
            }
            .into(),
            revision: "abc123".into(),
            reference: "fixture".into(),
        },
    )
    .unwrap();
    store::accept(
        c,
        &store::AcceptanceInput {
            task_revision_id: card.revision.id.clone(),
            deliverable_id: d,
            scope: gate
                .map(|g| store::Requirement::Contract { gate_id: g.into() })
                .unwrap_or(store::Requirement::Package),
            actor_id: "fixture-human".into(),
            reason: "Explicit review".into(),
            evidence_ids: vec![],
            limitations: vec!["manual".into()],
            accepted_at: 1,
        },
    )
    .unwrap()
}
#[test]
fn imports_all_members_deduplicates_and_preserves_legacy_records() {
    let c = db();
    c.execute("INSERT INTO board_ready VALUES('fixture/roost#291',42)", [])
        .unwrap();
    let legacy = store::legacy_task(&c, "fixture/roost#291")
        .unwrap()
        .unwrap();
    let p = import(&c, &observation(), None, 1).unwrap();
    assert_eq!(p.initiative.task_ids.len(), 16);
    assert_eq!(card(&p, 291).task.id, legacy.id);
    let q = import(&c, &observation(), None, 2).unwrap();
    assert_eq!(q.initiative.id, p.initiative.id);
    assert_eq!(q.initiative.task_ids, p.initiative.task_ids);
    assert_eq!(card(&q, 291).revision.id, card(&p, 291).revision.id);
    assert_eq!(
        c.query_row("SELECT at FROM board_ready", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        42
    );
    assert!(!q.integration_accepted);
    assert!(!card(&q, 301).reasons.is_empty());
}
#[test]
fn only_current_explicit_acceptance_unblocks_and_source_reopen_invalidates() {
    let c = db();
    let p = import(&c, &observation(), None, 1).unwrap();
    accept(&c, card(&p, 291), Some("schema"));
    assert!(
        !card(&read(&c, &p.initiative.id).unwrap(), 301)
            .reasons
            .is_empty()
    );
    let a = accept(&c, card(&p, 291), None);
    assert!(
        card(&read(&c, &p.initiative.id).unwrap(), 301)
            .reasons
            .is_empty()
    );
    assert!(assert_version(&c, &p.initiative.id, &p.version).is_err());
    store::revoke(&c, &a, "human", "send back", 2).unwrap();
    assert!(
        !card(&read(&c, &p.initiative.id).unwrap(), 301)
            .reasons
            .is_empty()
    );
    accept(&c, card(&p, 291), None);
    let mut changed = observation();
    changed
        .children
        .iter_mut()
        .find(|i| i.identity.number == 291)
        .unwrap()
        .updated_at = "2027-01-02T00:00:00Z".into();
    changed.blockers.get_mut("node-301").unwrap()[0].updated_at = "2027-01-02T00:00:00Z".into();
    let q = import(&c, &changed, Some(&p.initiative.id), 3).unwrap();
    assert_ne!(card(&p, 291).revision.id, card(&q, 291).revision.id);
    assert!(!card(&q, 301).reasons.is_empty());
}
#[test]
fn a_new_deliverable_invalidates_acceptance_without_inventing_failure() {
    let c = db();
    let p = import(&c, &observation(), None, 1).unwrap();
    accept(&c, card(&p, 291), None);
    store::record_deliverable(
        &c,
        &store::DeliverableInput {
            task_revision_id: card(&p, 291).revision.id.clone(),
            workspace_id: None,
            kind: "commit".into(),
            revision: "new".into(),
            reference: "fixture".into(),
        },
    )
    .unwrap();
    assert!(
        !card(&read(&c, &p.initiative.id).unwrap(), 301)
            .reasons
            .is_empty()
    );
    assert_eq!(
        store::acceptances(&c, &card(&p, 291).task.id)
            .unwrap()
            .len(),
        1
    );
}
fn edit(p: &Plan, n: i64, deps: Vec<Edge>) -> Edit {
    Edit {
        contract_version: 1,
        initiative_id: p.initiative.id.clone(),
        expected_version: p.version.clone(),
        task_id: card(p, n).task.id.clone(),
        dependencies: deps,
        reason: "Agreed local plan".into(),
    }
}
#[test]
fn edits_preview_impact_reject_cycles_and_stale_confirmation_and_conflict_on_refresh() {
    let c = db();
    let p = import(&c, &observation(), None, 1).unwrap();
    let cycle = edit(
        &p,
        291,
        vec![Edge {
            prerequisite: card(&p, 301).task.id.clone(),
            gate: None,
        }],
    );
    assert!(preview(&c, &cycle).is_err());
    let change = edit(&p, 301, vec![]);
    assert!(
        preview(&c, &change)
            .unwrap()
            .affected
            .contains(&card(&p, 301).task.id)
    );
    let q = save(&c, &change, 2).unwrap();
    assert!(card(&q, 301).local_override);
    assert!(card(&q, 301).reasons.is_empty());
    assert!(save(&c, &change, 3).is_err());
    let mut o = observation();
    o.blockers.insert("node-301".into(), vec![issue(290)]);
    let r = import(&c, &o, Some(&p.initiative.id), 4).unwrap();
    assert!(card(&r, 301).dependencies.is_empty());
    assert!(card(&r, 301).reasons.iter().any(|s| s.contains("override")));
    let resolved = save(&c, &edit(&r, 301, vec![]), 5).unwrap();
    assert!(card(&resolved, 301).reasons.is_empty());
}
#[test]
fn partial_refresh_keeps_known_graph_but_new_unknowns_and_removed_members_block() {
    let c = db();
    let p = import(&c, &observation(), None, 1).unwrap();
    let mut o = observation();
    o.blockers.clear();
    o.children_complete = false;
    o.errors.push("disconnected".into());
    let q = import(&c, &o, Some(&p.initiative.id), 2).unwrap();
    assert_eq!(q.status, "partial");
    assert_eq!(card(&q, 301).dependencies, card(&p, 301).dependencies);
    let c2 = db();
    let r = import(&c2, &o, None, 2).unwrap();
    assert!(
        card(&r, 290)
            .reasons
            .contains(&"Dependencies unknown.".into())
    );
    let mut deleted = observation();
    deleted.children.retain(|i| i.identity.number != 290);
    deleted.blockers.remove("node-290");
    let r = import(&c, &deleted, Some(&p.initiative.id), 3).unwrap();
    assert_eq!(r.initiative.task_ids.len(), 16);
    assert!(card(&r, 290).reasons.iter().any(|s| s.contains("removed")));
}
#[test]
fn named_gate_does_not_complete_parent_and_local_children_survive_refresh() {
    let c = db();
    let p = import(&c, &observation(), None, 1).unwrap();
    let gate = edit(
        &p,
        301,
        vec![Edge {
            prerequisite: card(&p, 291).task.id.clone(),
            gate: Some("schema".into()),
        }],
    );
    let p = save(&c, &gate, 2).unwrap();
    accept(&c, card(&p, 291), Some("schema"));
    let p = read(&c, &p.initiative.id).unwrap();
    assert!(card(&p, 301).reasons.is_empty());
    assert!(!card(&p, 291).accepted);
    assert!(!p.integration_accepted);
    let p = local_child(
        &c,
        &p.initiative.id,
        &p.version,
        "Integration notes",
        "Keep limitations",
        3,
    )
    .unwrap();
    let p = import(&c, &observation(), Some(&p.initiative.id), 4).unwrap();
    assert_eq!(p.initiative.task_ids.len(), 17);
    assert!(
        p.cards
            .iter()
            .any(|c| c.source.is_none() && c.revision.content.title == "Integration notes")
    );
}
#[test]
fn transaction_failure_leaves_no_partial_import() {
    let c = db();
    c.execute_batch("CREATE TRIGGER fail_member BEFORE INSERT ON roost_members BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    assert!(import(&c, &observation(), None, 1).is_err());
    assert!(list(&c).unwrap().is_empty());
    assert!(store::search(&c, false, "", None, 100).unwrap().is_empty());
}
#[test]
fn parent_requires_own_explicit_integration_acceptance() {
    let c = db();
    let p = import(&c, &observation(), None, 1).unwrap();
    for child in p.cards.iter().filter(|c| c.member) {
        accept(&c, child, None);
    }
    assert!(!read(&c, &p.initiative.id).unwrap().integration_accepted);
    accept(&c, card(&p, 289), None);
    assert!(read(&c, &p.initiative.id).unwrap().integration_accepted);
}
fn json_issue(n: i64) -> serde_json::Value {
    serde_json::json!({"node_id":format!("node-{n}"),"number":n,"html_url":format!("https://github.com/fixture/roost/issues/{n}"),"title":format!("WP{n}"),"body":"criteria","state":"open","updated_at":"2027-01-01T00:00:00Z","labels":[{"name":"P0"}],"milestone":{"title":"M1"}})
}
#[tokio::test]
async fn transport_paginates_deduplicates_and_keeps_partial_children() {
    let locator = source::Locator::parse("fixture/roost#289").unwrap();
    let o = source::observe(&locator, |path| async move {
        if path.ends_with("/issues/289") {
            Ok(json_issue(289))
        } else if path.contains("sub_issues") && path.ends_with("page=1") {
            Ok(serde_json::Value::Array(
                (290..390).map(json_issue).collect(),
            ))
        } else if path.contains("sub_issues") {
            Err(error("inaccessible page"))
        } else {
            Ok(serde_json::json!([]))
        }
    })
    .await;
    assert_eq!(o.children.len(), 100);
    assert!(!o.children_complete);
    assert!(!o.errors.is_empty());
    let o = source::observe(&locator, |path| async move {
        if path.ends_with("/issues/289") {
            Ok(json_issue(289))
        } else if path.contains("sub_issues") && path.ends_with("page=1") {
            Ok(serde_json::Value::Array(
                (290..390).map(json_issue).collect(),
            ))
        } else if path.contains("sub_issues") {
            Ok(serde_json::json!([json_issue(389), json_issue(390)]))
        } else {
            Ok(serde_json::json!([]))
        }
    })
    .await;
    assert_eq!(o.children.len(), 101);
    assert!(o.children_complete);
}
#[test]
fn locator_rejects_paths_flags_and_other_hosts() {
    for bad in [
        "https://evil.test/x/y/issues/1",
        "../repo#2",
        "owner/repo#-1",
        "owner/repo#1?x=y",
        "-x/repo;touch#2",
    ] {
        assert!(source::Locator::parse(bad).is_err(), "{bad}");
    }
}
#[test]
fn refresh_preserves_local_content_conflicts_and_missing_members_referenced_by_edges() {
    let c = db();
    let p = import(&c, &observation(), None, 1).unwrap();
    let task = card(&p, 291);
    let mut content = task.revision.content.clone();
    content.instructions = "Local edit".into();
    store::revise(&c, &task.task.id, Some(&task.revision.id), &content).unwrap();
    let mut o = observation();
    o.children.retain(|i| i.identity.number != 291);
    let q = import(&c, &o, Some(&p.initiative.id), 2).unwrap();
    assert_eq!(card(&q, 291).revision.content.instructions, "Local edit");
    assert!(card(&q, 291).reasons.iter().any(|s| s.contains("removed")));
    assert!(
        card(&q, 291)
            .reasons
            .iter()
            .any(|s| s.contains("conflicts"))
    );
}
#[test]
fn accepting_a_changed_child_requires_a_new_integration_decision() {
    let c = db();
    let p = import(&c, &observation(), None, 1).unwrap();
    for child in p.cards.iter().filter(|c| c.member) {
        accept(&c, child, None);
    }
    accept(&c, card(&p, 289), None);
    assert!(read(&c, &p.initiative.id).unwrap().integration_accepted);
    accept(&c, card(&p, 290), None);
    assert!(!read(&c, &p.initiative.id).unwrap().integration_accepted);
}
#[test]
fn reopen_preserves_overrides_and_snapshot_freshness() {
    let path = std::env::temp_dir().join(format!("wp12-{}.sqlite", id()));
    let conn = Connection::open(&path).unwrap();
    crate::db::migrate(&conn).unwrap();
    let p = import(&conn, &observation(), None, 1).unwrap();
    let p = save(&conn, &edit(&p, 301, vec![]), 2).unwrap();
    let initiative = p.initiative.id.clone();
    drop(conn);
    let conn = Connection::open(&path).unwrap();
    let p = read(&conn, &initiative).unwrap();
    assert!(card(&p, 301).local_override);
    assert_eq!(p.observed_at, 1);
    let p = local_child(&conn, &initiative, &p.version, "Child", "criteria", 3).unwrap();
    assert_eq!(p.observed_at, 1);
    drop(conn);
    std::fs::remove_file(path).unwrap();
}
#[test]
fn accepted_intermediates_do_not_hide_a_reopened_prerequisite() {
    let c = db();
    let mut o = observation();
    o.blockers.insert("node-302".into(), vec![issue(301)]);
    let p = import(&c, &o, None, 1).unwrap();
    let a = accept(&c, card(&p, 291), None);
    accept(&c, card(&p, 301), None);
    assert!(
        card(&read(&c, &p.initiative.id).unwrap(), 302)
            .reasons
            .is_empty()
    );
    store::revoke(&c, &a, "person", "changed criterion", 2).unwrap();
    assert!(
        !card(&read(&c, &p.initiative.id).unwrap(), 302)
            .reasons
            .is_empty()
    );
}
#[test]
fn a_partial_refresh_cannot_clear_a_known_removed_membership() {
    let c = db();
    let p = import(&c, &observation(), None, 1).unwrap();
    let mut o = observation();
    o.children.retain(|i| i.identity.number != 291);
    o.blockers.remove("node-291");
    let p = import(&c, &o, Some(&p.initiative.id), 2).unwrap();
    o.children_complete = false;
    o.errors.push("partial".into());
    let p = import(&c, &o, Some(&p.initiative.id), 3).unwrap();
    assert!(card(&p, 291).reasons.iter().any(|s| s.contains("removed")));
}
#[test]
fn parent_import_resolves_a_legacy_identity_without_duplicating_it() {
    let c = db();
    c.execute("INSERT INTO board_ready VALUES('fixture/roost#289',42)", [])
        .unwrap();
    let legacy = store::legacy_task(&c, "fixture/roost#289")
        .unwrap()
        .unwrap();
    let p = import(&c, &observation(), None, 1).unwrap();
    assert_eq!(p.initiative.integration_task_id, legacy.id);
}
#[test]
fn full_sixteen_package_graph_matches_the_contract_sequence() {
    let c = db();
    let deps: Vec<Vec<i64>> = vec![
        vec![],
        vec![1],
        vec![2, 5, 12],
        vec![2, 3, 5, 12],
        vec![1],
        vec![2, 3, 5],
        vec![2, 3, 8],
        vec![3, 4, 5, 6],
        vec![2, 4, 5, 7],
        vec![3, 5, 9],
        vec![2, 7, 8, 9],
        vec![2],
        vec![3, 4, 5, 6, 12],
        vec![3, 4, 5, 12, 13],
        vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14],
        vec![2, 3, 5, 15],
    ];
    let mut o = observation();
    for (n, edges) in deps.iter().enumerate() {
        o.blockers.insert(
            format!("node-{}", 290 + n),
            edges.iter().map(|n| issue(289 + n)).collect(),
        );
    }
    let p = import(&c, &o, None, 1).unwrap();
    assert_eq!(p.initiative.task_ids.len(), 16);
    accept(&c, card(&p, 290), None);
    accept(&c, card(&p, 291), None);
    let p = read(&c, &p.initiative.id).unwrap();
    assert!(card(&p, 301).reasons.is_empty());
    assert!(!card(&p, 292).reasons.is_empty());
    assert!(
        p.cards
            .iter()
            .all(|c| !c.reasons.iter().any(|s| s.contains("cycle")))
    );
}
#[test]
fn failed_refresh_keeps_last_complete_time_and_does_not_delete_data() {
    let c = db();
    let p = import(&c, &observation(), None, 10).unwrap();
    let p = import(
        &c,
        &Observation {
            errors: vec!["offline".into()],
            ..Default::default()
        },
        Some(&p.initiative.id),
        20,
    )
    .unwrap();
    assert_eq!(p.status, "unavailable");
    assert_eq!(p.observed_at, 20);
    assert_eq!(p.last_complete_at, Some(10));
    assert_eq!(p.initiative.task_ids.len(), 16);
    let p = local_child(
        &c,
        &p.initiative.id,
        &p.version,
        "Offline child",
        "criteria",
        30,
    )
    .unwrap();
    assert_eq!(p.status, "unavailable");
    assert_eq!(p.last_complete_at, Some(10));
}
#[test]
fn import_consent_and_version_are_rechecked_before_saving() {
    let c = db();
    assert!(allow_import(&c, None).is_err());
    super::super::github::choose(&c, true).unwrap();
    assert!(allow_import(&c, None).is_ok());
    let p = import(&c, &observation(), None, 1).unwrap();
    assert!(allow_import(&c, Some((&p.initiative.id, &p.version))).is_ok());
    save(&c, &edit(&p, 301, vec![]), 2).unwrap();
    assert!(allow_import(&c, Some((&p.initiative.id, &p.version))).is_err());
    super::super::github::choose(&c, false).unwrap();
    assert!(allow_import(&c, None).is_err());
    assert_eq!(
        read(&c, &p.initiative.id)
            .unwrap()
            .initiative
            .task_ids
            .len(),
        16
    );
}
#[test]
fn unsupported_edit_versions_and_missing_reasons_never_write_overrides() {
    let c = db();
    let p = import(&c, &observation(), None, 1).unwrap();
    let mut e = edit(&p, 301, vec![]);
    e.contract_version = 2;
    assert!(save(&c, &e, 2).is_err());
    e.contract_version = 1;
    e.reason = " ".into();
    assert!(save(&c, &e, 2).is_err());
    assert!(store::overrides(&c, &e.task_id).unwrap().is_empty());
}
#[test]
fn dependency_edit_flags_running_work_without_stopping_or_rewriting_attempts() {
    let c = db();
    let p = import(&c, &observation(), None, 1).unwrap();
    let workspace = store::create_workspace(
        &c,
        &store::WorkspaceInput {
            project_id: "synthetic".into(),
            folder: "/fixture/copy".into(),
            branch: "fixture".into(),
            base_commit: "base".into(),
            owner: "roost".into(),
        },
    )
    .unwrap();
    let attempt = store::create_attempt(
        &c,
        &store::AttemptInput {
            task_revision_id: card(&p, 301).revision.id.clone(),
            workspace_id: workspace,
            plan_id: "fixture-plan".into(),
            agent_id: "synthetic".into(),
            job: "build".into(),
            created_at: 2,
        },
    )
    .unwrap();
    store::record_attempt_event(
        &c,
        &attempt,
        0,
        &store::AttemptEvent {
            sequence: 1,
            state: "running".into(),
            session: None,
            at: 3,
        },
    )
    .unwrap();
    let p = read(&c, &p.initiative.id).unwrap();
    let change = edit(&p, 301, vec![]);
    assert_eq!(
        preview(&c, &change).unwrap().running,
        vec![card(&p, 301).task.id.clone()]
    );
    let p = save(&c, &change, 4).unwrap();
    assert!(card(&p, 301).running_needs_review);
    assert_eq!(
        store::attempt(&c, &attempt)
            .unwrap()
            .unwrap()
            .events
            .last()
            .unwrap()
            .state,
        "running"
    );
}
#[test]
fn child_cannot_depend_on_its_own_full_parent_integration() {
    let c = db();
    let p = import(&c, &observation(), None, 1).unwrap();
    let e = edit(
        &p,
        301,
        vec![Edge {
            prerequisite: p.initiative.integration_task_id.clone(),
            gate: None,
        }],
    );
    assert!(preview(&c, &e).is_err());
    assert!(save(&c, &e, 2).is_err());
    let mut o = observation();
    o.blockers.insert("node-301".into(), vec![issue(289)]);
    let p = import(&c, &o, Some(&p.initiative.id), 3).unwrap();
    assert!(card(&p, 301).reasons.iter().any(|s| s.contains("parent")));
}
#[tokio::test]
async fn hidden_children_cannot_be_reported_as_a_complete_import() {
    let locator = source::Locator::parse("fixture/roost#289").unwrap();
    let o = source::observe(&locator, |path| async move {
        if path.ends_with("/issues/289") {
            let mut parent = json_issue(289);
            parent["sub_issues_summary"] = serde_json::json!({"total":16});
            Ok(parent)
        } else if path.contains("sub_issues") {
            Ok(serde_json::json!([json_issue(290)]))
        } else {
            Ok(serde_json::json!([]))
        }
    })
    .await;
    assert_eq!(o.children.len(), 1);
    assert!(!o.children_complete);
    assert!(!o.errors.is_empty());
}
