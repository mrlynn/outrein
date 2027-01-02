//! WP12: explicit initiative import and local dependency planning; never launches work.
use super::store;
use crate::error::{AppError, AppResult};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
pub mod source;
use source::{Issue, Observation};
fn error(s: &str) -> AppError {
    AppError::Other(s.into())
}
fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Edge {
    pub prerequisite: String,
    /// None means full package. Named gates never stand in for full acceptance.
    pub gate: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node {
    issue: Option<Issue>,
    member: bool,
    missing: bool,
    content_conflict: bool,
    dependencies: Option<Vec<Edge>>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    version: u8,
    last_complete_at: Option<i64>,
    nodes: BTreeMap<String, Node>,
    errors: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Override {
    version: u8,
    initiative_id: String,
    base: Vec<Edge>,
    edges: Vec<Edge>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub task: store::Task,
    pub revision: store::Revision,
    pub source: Option<Issue>,
    pub member: bool,
    pub dependencies: Vec<Edge>,
    pub local_override: bool,
    pub override_reason: Option<String>,
    pub reasons: Vec<String>,
    pub accepted: bool,
    pub running_needs_review: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub contract_version: u8,
    pub initiative: store::Initiative,
    /// Conservative token: downstream launch plans must recheck it at confirmation (WP03).
    pub version: String,
    pub snapshot_id: String,
    pub observed_at: i64,
    pub last_complete_at: Option<i64>,
    pub status: String,
    pub errors: Vec<String>,
    pub cards: Vec<Card>,
    pub integration_accepted: bool,
}
fn state(conn: &Connection, initiative: &str) -> AppResult<(store::Snapshot, State)> {
    let snapshot = store::snapshots(conn, initiative)?
        .pop()
        .ok_or_else(|| error("Import the initiative first."))?;
    let state: State = serde_json::from_value(snapshot.observation.clone())
        .map_err(|_| error("Unsupported initiative snapshot."))?;
    if state.version != 1 {
        return Err(error("Unsupported initiative version."));
    }
    Ok((snapshot, state))
}
fn token(conn: &Connection, snapshot: &str) -> AppResult<String> {
    let numbers: (i64, i64, i64, i64) = conn.query_row("SELECT (SELECT coalesce(max(sequence),0) FROM roost_history),(SELECT count(*) FROM roost_deliverables),(SELECT count(*) FROM roost_acceptances),(SELECT count(*) FROM roost_revocations)", [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
    Ok(format!(
        "{snapshot}:{}:{}:{}:{}",
        numbers.0, numbers.1, numbers.2, numbers.3
    ))
}
/// Rechecked before network access and before committing an observation.
pub fn allow_import(conn: &Connection, expected: Option<(&str, &str)>) -> AppResult<()> {
    if !super::github::is_on(conn)? {
        return Err(error(
            "Enable GitHub in Roost Connections before importing.",
        ));
    }
    if let Some((initiative, version)) = expected {
        assert_version(conn, initiative, version)?;
    }
    Ok(())
}
pub fn assert_version(conn: &Connection, initiative: &str, expected: &str) -> AppResult<()> {
    let (s, _) = state(conn, initiative)?;
    if token(conn, &s.id)? != expected {
        return Err(error(
            "The initiative changed. Preview again before saving or starting.",
        ));
    }
    Ok(())
}

/// Update only content still owned by the source. Local divergent content remains a conflict.
fn upsert(
    conn: &Connection,
    issue: &Issue,
    old: Option<(&str, &Node)>,
    at: i64,
) -> AppResult<(String, bool)> {
    // Link an unknown legacy locator only when an explicit API response confirms identity.
    let known: Option<String> = conn
        .query_row(
            "SELECT id FROM roost_tasks WHERE source_host=?1 AND source_node_id=?2",
            params![issue.identity.host, issue.identity.node_id],
            |r| r.get(0),
        )
        .optional()?;
    let locator = format!("{}#{}", issue.identity.repository, issue.identity.number);
    if let Some(legacy) = store::legacy_task(conn, &locator)? {
        if known.as_ref().is_some_and(|k| k != &legacy.id)
            || legacy
                .source
                .as_ref()
                .is_some_and(|s| s.node_id != issue.identity.node_id)
        {
            return Err(error(
                "Legacy/source identity conflict; no import was saved.",
            ));
        }
        if legacy.source.is_none() {
            conn.execute("UPDATE roost_tasks SET source_host=?2,source_node_id=?3,repository=?4,issue_number=?5 WHERE id=?1", params![legacy.id, issue.identity.host,issue.identity.node_id,issue.identity.repository,issue.identity.number])?;
        }
    }
    let task = store::ensure_task(conn, Some(&issue.identity), &issue.content(at))?;
    let current = store::revisions(conn, &task)?.pop();
    let input = issue.content(at);
    let mut conflict = false;
    if let Some(current) = current {
        let source_changed = old.and_then(|(_, n)| n.issue.as_ref()).is_some_and(|i| {
            i.body != issue.body
                || i.title != issue.title
                || i.state != issue.state
                || i.updated_at != issue.updated_at
        });
        let matches_new = current.content.title == input.title
            && current.content.instructions == input.instructions;
        let matches_old = old.and_then(|(_, n)| n.issue.as_ref()).is_some_and(|i| {
            i.body == current.content.instructions && i.title == current.content.title
        });
        if !matches_new && !matches_old {
            conflict = true;
        } else if source_changed || !matches_new {
            let mut content = input;
            content.project_id = current.content.project_id;
            store::insert_revision(conn, &task, Some(&current.id), &content)?;
        }
    } else {
        store::insert_revision(conn, &task, None, &input)?;
    }
    Ok((task, conflict))
}

/// Single transaction: a malformed issue or failed write rolls back the entire refresh.
pub fn import(
    conn: &Connection,
    observation: &Observation,
    existing: Option<&str>,
    at: i64,
) -> AppResult<Plan> {
    let tx = conn.unchecked_transaction()?;
    let found: Option<String> = if existing.is_none() {
        observation
            .parent
            .as_ref()
            .map(|p| {
                tx.query_row(
                    "SELECT id FROM roost_initiatives WHERE source_host=?1 AND source_node_id=?2",
                    params![p.identity.host, p.identity.node_id],
                    |r| r.get(0),
                )
                .optional()
            })
            .transpose()?
            .flatten()
    } else {
        None
    };
    let existing = existing.or(found.as_deref());
    let prior = existing.map(|i| state(&tx, i)).transpose()?;
    let mut saved = prior.as_ref().map(|(_, s)| s.clone()).unwrap_or(State {
        version: 1,
        last_complete_at: None,
        nodes: BTreeMap::new(),
        errors: vec![],
    });
    saved.errors = observation.errors.clone();
    let initiative = if let Some(parent) = &observation.parent {
        if let Some(existing) = existing {
            let i = store::initiative_by_id(&tx, existing)?
                .ok_or_else(|| error("Unknown initiative."))?;
            if i.source.node_id != parent.identity.node_id {
                return Err(error("Parent identity changed; no import saved."));
            }
        }
        if observation
            .children
            .iter()
            .any(|i| i.identity.node_id == parent.identity.node_id)
        {
            return Err(error("Parent cannot be its own child."));
        }
        let old = saved.nodes.iter().find(|(_, n)| {
            n.issue
                .as_ref()
                .is_some_and(|i| i.identity.node_id == parent.identity.node_id)
        });
        let (integration, conflict) = upsert(&tx, parent, old.map(|(k, v)| (k.as_str(), v)), at)?;
        let dependencies = saved
            .nodes
            .get(&integration)
            .and_then(|n| n.dependencies.clone());
        saved.nodes.insert(
            integration.clone(),
            Node {
                issue: Some(parent.clone()),
                member: false,
                missing: false,
                content_conflict: conflict,
                dependencies,
            },
        );
        let found: Option<String> = tx
            .query_row(
                "SELECT id FROM roost_initiatives WHERE source_host=?1 AND source_node_id=?2",
                params![parent.identity.host, parent.identity.node_id],
                |r| r.get(0),
            )
            .optional()?;
        let initiative = found.unwrap_or_else(id);
        // Re-importing by URL is a refresh, not a second graph.
        if prior.is_none() && store::snapshots(&tx, &initiative)?.last().is_some() {
            return Err(error(
                "This initiative is already imported. Open it and Refresh.",
            ));
        }
        tx.execute("INSERT INTO roost_initiatives(id,source_host,source_node_id,repository,issue_number,integration_task_id) VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(id) DO UPDATE SET repository=excluded.repository,issue_number=excluded.issue_number",params![initiative,parent.identity.host,parent.identity.node_id,parent.identity.repository,parent.identity.number,integration])?;
        initiative
    } else {
        existing
            .ok_or_else(|| {
                error("Parent unavailable. Enable GitHub and check access before importing.")
            })?
            .to_owned()
    };
    let mut incoming = BTreeMap::new();
    for issue in observation
        .parent
        .iter()
        .chain(observation.children.iter())
        .chain(observation.blockers.values().flatten())
    {
        if let Some(other) = incoming.insert(issue.identity.node_id.clone(), issue.clone())
            && other != *issue
        {
            return Err(error("Source changed during import; refresh again."));
        }
    }
    let children: BTreeSet<_> = observation
        .children
        .iter()
        .map(|i| &i.identity.node_id)
        .collect();
    for node in saved.nodes.values_mut() {
        if observation.children_complete
            && node.member
            && node
                .issue
                .as_ref()
                .is_some_and(|i| !children.contains(&i.identity.node_id))
        {
            node.missing = true;
        }
    }
    for issue in incoming.values() {
        let old = saved.nodes.iter().find(|(_, n)| {
            n.issue
                .as_ref()
                .is_some_and(|i| i.identity.node_id == issue.identity.node_id)
        });
        let (task, conflict) = upsert(&tx, issue, old.map(|(k, v)| (k.as_str(), v)), at)?;
        let member = children.contains(&issue.identity.node_id)
            || saved.nodes.get(&task).is_some_and(|n| n.member);
        if member {
            store::add_member(&tx, &initiative, &task)?;
        }
        let old = saved.nodes.remove(&task);
        saved.nodes.insert(
            task,
            Node {
                issue: Some(issue.clone()),
                member,
                missing: !children.contains(&issue.identity.node_id)
                    && ((member && observation.children_complete)
                        || old.as_ref().is_some_and(|n| n.missing)),
                content_conflict: conflict,
                dependencies: old.and_then(|n| n.dependencies),
            },
        );
    }
    let mapping: BTreeMap<_, _> = saved
        .nodes
        .iter()
        .filter_map(|(id, n)| {
            n.issue
                .as_ref()
                .map(|i| (i.identity.node_id.clone(), id.clone()))
        })
        .collect();
    for (node, blockers) in &observation.blockers {
        if let Some(task) = mapping.get(node) {
            let mut edges = blockers
                .iter()
                .map(|b| {
                    mapping
                        .get(&b.identity.node_id)
                        .cloned()
                        .map(|prerequisite| Edge {
                            prerequisite,
                            gate: None,
                        })
                        .ok_or_else(|| error("Unresolved prerequisite."))
                })
                .collect::<AppResult<Vec<_>>>()?;
            edges.sort_by(|a, b| a.prerequisite.cmp(&b.prerequisite));
            edges.dedup();
            saved.nodes.get_mut(task).unwrap().dependencies = Some(edges);
        }
    }
    let status = if observation.parent.is_none() {
        "unavailable"
    } else if observation.errors.is_empty() && observation.children_complete {
        "complete"
    } else {
        "partial"
    };
    if status == "complete" {
        saved.last_complete_at = Some(at);
    }
    store::record_snapshot(
        &tx,
        &initiative,
        status,
        &serde_json::to_value(&saved).map_err(|e| error(&e.to_string()))?,
        at,
    )?;
    let plan = read(&tx, &initiative)?;
    tx.commit()?;
    Ok(plan)
}

fn latest_override(
    conn: &Connection,
    task: &str,
    initiative: &str,
) -> AppResult<Option<(store::Override, Override)>> {
    let mut result = None;
    for record in store::overrides(conn, task)? {
        if record
            .input
            .operation
            .get("initiativeId")
            .and_then(|v| v.as_str())
            != Some(initiative)
        {
            continue;
        }
        let change: Override = serde_json::from_value(record.input.operation.clone())
            .map_err(|_| error("Unsupported local dependency override."))?;
        if change.version != 1 {
            return Err(error("Unsupported dependency version."));
        }
        result = Some((record, change));
    }
    Ok(result)
}
fn accepted(conn: &Connection, task: &store::Task, gate: Option<&str>) -> AppResult<bool> {
    let Some(revision) = &task.current_revision_id else {
        return Ok(false);
    };
    let artifacts = store::deliverables(conn, revision)?;
    let kind = if gate.is_some() {
        "contractArtifact"
    } else {
        "commit"
    };
    // Latest observed artifact of this kind is current; never accept a superseded commit.
    let Some((current, _)) = artifacts.iter().rev().find(|(_, d)| d.kind == kind) else {
        return Ok(false);
    };
    Ok(store::acceptances(conn, &task.id)?.iter().any(|a| {
        a.revoked_at.is_none()
            && a.input.task_revision_id == *revision
            && a.input.deliverable_id == *current
            && match (&a.input.scope, gate) {
                (store::Requirement::Package, None) => true,
                (store::Requirement::Contract { gate_id }, Some(g)) => gate_id == g,
                _ => false,
            }
    }))
}
fn reaches(
    graph: &BTreeMap<String, Vec<Edge>>,
    from: &str,
    target: &str,
    seen: &mut BTreeSet<String>,
) -> bool {
    if !seen.insert(from.into()) {
        return false;
    }
    graph.get(from).is_some_and(|edges| {
        edges
            .iter()
            .any(|e| e.prerequisite == target || reaches(graph, &e.prerequisite, target, seen))
    })
}
fn active(conn: &Connection, task: &str) -> AppResult<bool> {
    Ok(conn.query_row("SELECT EXISTS(SELECT 1 FROM roost_attempts a JOIN roost_revisions r ON r.id=a.task_revision_id JOIN roost_attempt_events e ON e.attempt_id=a.id WHERE r.task_id=?1 AND e.sequence=(SELECT max(sequence) FROM roost_attempt_events WHERE attempt_id=a.id) AND e.state IN ('starting','running','waiting','reconciling'))",[task],|r|r.get(0))?)
}
pub fn read(conn: &Connection, initiative: &str) -> AppResult<Plan> {
    let initiative =
        store::initiative_by_id(conn, initiative)?.ok_or_else(|| error("Unknown initiative."))?;
    let (snapshot, state) = state(conn, &initiative.id)?;
    let mut graph = BTreeMap::new();
    let mut cards = vec![];
    for (task_id, node) in &state.nodes {
        let task = store::task(conn, task_id)?.ok_or_else(|| error("Missing retained task."))?;
        let revision = store::revisions(conn, task_id)?
            .pop()
            .ok_or_else(|| error("Missing task revision."))?;
        let local = latest_override(conn, task_id, &initiative.id)?;
        let dependencies = local
            .as_ref()
            .map(|(_, o)| o.edges.clone())
            .unwrap_or_else(|| node.dependencies.clone().unwrap_or_default());
        graph.insert(task_id.clone(), dependencies.clone());
        let mut reasons = vec![];
        if node.missing {
            reasons.push("Source membership removed; retained task needs reconciliation.".into());
        }
        if node.content_conflict {
            reasons.push("Source content conflicts with local edits.".into());
        }
        if node.dependencies.is_none() {
            reasons.push("Dependencies unknown.".into());
        }
        if task.archived_at.is_some() {
            reasons.push("Task is archived.".into());
        }
        if local
            .as_ref()
            .is_some_and(|(_, o)| Some(&o.base) != node.dependencies.as_ref())
        {
            reasons.push("Source dependencies changed; review the local override.".into());
        }
        let accepted = accepted(conn, &task, None)? && !node.missing && !node.content_conflict;
        cards.push(Card {
            task,
            revision,
            source: node.issue.clone(),
            member: node.member,
            dependencies,
            local_override: local.is_some(),
            override_reason: local.as_ref().map(|(r, _)| r.input.reason.clone()),
            reasons,
            accepted,
            running_needs_review: false,
        });
    }
    let mut blocked: BTreeSet<String> = cards
        .iter()
        .filter(|c| !c.reasons.is_empty())
        .map(|c| c.task.id.clone())
        .collect();
    for card in &mut cards {
        if reaches(&graph, &card.task.id, &card.task.id, &mut BTreeSet::new()) {
            card.reasons
                .push("Dependency cycle needs resolution.".into());
            blocked.insert(card.task.id.clone());
        }
        for edge in &card.dependencies {
            if card.member
                && edge.prerequisite == initiative.integration_task_id
                && edge.gate.is_none()
            {
                card.reasons.push(
                    "A child cannot require its own parent's full integration acceptance.".into(),
                );
                blocked.insert(card.task.id.clone());
            }
            let prerequisite = store::task(conn, &edge.prerequisite)?;
            let satisfied = match prerequisite {
                Some(ref t) => accepted(conn, t, edge.gate.as_deref())?,
                None => false,
            };
            if !satisfied || !graph.contains_key(&edge.prerequisite) {
                card.reasons.push(format!(
                    "{} needs current {} acceptance.",
                    edge.prerequisite,
                    edge.gate.as_deref().unwrap_or("package")
                ));
                blocked.insert(card.task.id.clone());
            }
        }
    }
    // Propagate reopened/unknown prerequisites through accepted intermediates too.
    loop {
        let before = blocked.len();
        for (task, edges) in &graph {
            if edges.iter().any(|e| blocked.contains(&e.prerequisite)) {
                blocked.insert(task.clone());
            }
        }
        if blocked.len() == before {
            break;
        }
    }
    for card in &mut cards {
        if blocked.contains(&card.task.id) && card.reasons.is_empty() {
            card.reasons
                .push("A prerequisite needs revalidation.".into());
        }
        let changed_since_start: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM roost_attempts a JOIN roost_revisions r ON r.id=a.task_revision_id WHERE r.task_id=?1 AND (a.created_at<=?2 OR EXISTS(SELECT 1 FROM roost_overrides WHERE created_at>=a.created_at)))",params![card.task.id,snapshot.observed_at],|r|r.get(0))?;
        card.running_needs_review =
            active(conn, &card.task.id)? && (!card.reasons.is_empty() || changed_since_start);
    }
    let mut integration_accepted = cards
        .iter()
        .filter(|c| c.member || c.task.id == initiative.integration_task_id)
        .all(|c| c.accepted && c.reasons.is_empty());
    // A combined result accepted before a child changed cannot certify the new combination.
    if integration_accepted {
        let parent_order: i64 = conn.query_row("SELECT coalesce(max(a.rowid),0) FROM roost_acceptances a JOIN roost_revisions r ON r.id=a.task_revision_id WHERE r.task_id=?1 AND a.scope='package' AND a.task_revision_id=(SELECT current_revision_id FROM roost_tasks WHERE id=?1) AND a.deliverable_id=(SELECT id FROM roost_deliverables WHERE task_revision_id=a.task_revision_id AND kind='commit' ORDER BY rowid DESC LIMIT 1) AND NOT EXISTS(SELECT 1 FROM roost_revocations WHERE acceptance_id=a.id)",[&initiative.integration_task_id],|r|r.get(0))?;
        let children_order: i64 = conn.query_row("SELECT coalesce(max(a.rowid),0) FROM roost_acceptances a JOIN roost_revisions r ON r.id=a.task_revision_id JOIN roost_members m ON m.task_id=r.task_id WHERE m.initiative_id=?1",[&initiative.id],|r|r.get(0))?;
        integration_accepted = parent_order > children_order;
    }
    Ok(Plan {
        contract_version: 1,
        version: token(conn, &snapshot.id)?,
        snapshot_id: snapshot.id,
        observed_at: snapshot.observed_at,
        last_complete_at: state.last_complete_at,
        status: snapshot.status,
        errors: state.errors,
        initiative,
        cards,
        integration_accepted,
    })
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Edit {
    pub contract_version: u8,
    pub initiative_id: String,
    pub expected_version: String,
    pub task_id: String,
    pub dependencies: Vec<Edge>,
    pub reason: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Impact {
    pub edit: Edit,
    pub affected: Vec<String>,
    pub running: Vec<String>,
}
pub fn preview(conn: &Connection, edit: &Edit) -> AppResult<Impact> {
    if edit.contract_version != 1
        || edit.reason.trim().is_empty()
        || edit.reason.len() > 16384
        || edit.dependencies.len() > 2000
    {
        return Err(error(
            "Use version 1 and a bounded reason for this local edit.",
        ));
    }
    assert_version(conn, &edit.initiative_id, &edit.expected_version)?;
    let plan = read(conn, &edit.initiative_id)?;
    let mut graph: BTreeMap<_, _> = plan
        .cards
        .iter()
        .map(|c| (c.task.id.clone(), c.dependencies.clone()))
        .collect();
    if !graph.contains_key(&edit.task_id) {
        return Err(error("Task is not in this initiative."));
    }
    let mut seen = BTreeSet::new();
    for edge in &edit.dependencies {
        if edge.prerequisite == plan.initiative.integration_task_id
            && edge.gate.is_none()
            && plan.initiative.task_ids.contains(&edit.task_id)
        {
            return Err(error(
                "A child cannot require its own parent's full integration acceptance.",
            ));
        }
        if !graph.contains_key(&edge.prerequisite)
            || !seen.insert(&edge.prerequisite)
            || edge
                .gate
                .as_ref()
                .is_some_and(|g| g.trim().is_empty() || g.len() > 1024)
        {
            return Err(error(
                "Unknown or duplicate prerequisite, or invalid contract gate.",
            ));
        }
    }
    let before = graph.clone();
    graph.insert(edit.task_id.clone(), edit.dependencies.clone());
    if reaches(&graph, &edit.task_id, &edit.task_id, &mut BTreeSet::new()) {
        return Err(error("That dependency edit creates a cycle."));
    }
    let affected: Vec<_> = graph
        .keys()
        .filter(|k| {
            **k == edit.task_id
                || reaches(&graph, k, &edit.task_id, &mut BTreeSet::new())
                || reaches(&before, k, &edit.task_id, &mut BTreeSet::new())
        })
        .cloned()
        .collect();
    let running = affected
        .iter()
        .filter_map(|id| match active(conn, id) {
            Ok(true) => Some(Ok(id.clone())),
            Ok(false) => None,
            Err(e) => Some(Err(e)),
        })
        .collect::<AppResult<_>>()?;
    Ok(Impact {
        edit: edit.clone(),
        affected,
        running,
    })
}
pub fn save(conn: &Connection, edit: &Edit, at: i64) -> AppResult<Plan> {
    let tx = conn.unchecked_transaction()?;
    preview(&tx, edit)?;
    let (snapshot, state) = state(&tx, &edit.initiative_id)?;
    let base = state.nodes[&edit.task_id]
        .dependencies
        .clone()
        .ok_or_else(|| error("Fetch a complete dependency list before editing it."))?;
    let prior = latest_override(&tx, &edit.task_id, &edit.initiative_id)?;
    let change = Override {
        version: 1,
        initiative_id: edit.initiative_id.clone(),
        base,
        edges: edit.dependencies.clone(),
    };
    store::record_override(
        &tx,
        &store::OverrideInput {
            task_id: edit.task_id.clone(),
            base_snapshot_id: snapshot.id,
            supersedes_id: prior.map(|(p, _)| p.id),
            operation: serde_json::to_value(change).map_err(|e| error(&e.to_string()))?,
            actor_id: "local-main-window".into(),
            reason: edit.reason.clone(),
            created_at: at,
        },
    )?;
    let plan = read(&tx, &edit.initiative_id)?;
    tx.commit()?;
    Ok(plan)
}
pub fn local_child(
    conn: &Connection,
    initiative: &str,
    expected: &str,
    title: &str,
    instructions: &str,
    at: i64,
) -> AppResult<Plan> {
    let tx = conn.unchecked_transaction()?;
    assert_version(&tx, initiative, expected)?;
    let (snapshot, mut state) = state(&tx, initiative)?;
    let task = store::ensure_task(
        &tx,
        None,
        &store::RevisionInput {
            title: title.into(),
            instructions: instructions.into(),
            acceptance_criteria: vec![],
            project_id: None,
            source_snapshot_id: None,
            created_at: at,
        },
    )?;
    store::add_member(&tx, initiative, &task)?;
    state.nodes.insert(
        task,
        Node {
            issue: None,
            member: true,
            missing: false,
            content_conflict: false,
            dependencies: Some(vec![]),
        },
    );
    store::record_snapshot(
        &tx,
        initiative,
        &snapshot.status,
        &serde_json::to_value(state).map_err(|e| error(&e.to_string()))?,
        snapshot.observed_at,
    )?;
    let plan = read(&tx, initiative)?;
    tx.commit()?;
    Ok(plan)
}
pub fn list(conn: &Connection) -> AppResult<Vec<store::Initiative>> {
    let mut q = conn.prepare("SELECT id FROM roost_initiatives ORDER BY rowid DESC")?;
    let ids = q
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    ids.iter()
        .map(|id| store::initiative_by_id(conn, id)?.ok_or_else(|| error("Missing initiative.")))
        .collect()
}
#[cfg(test)]
mod tests;
