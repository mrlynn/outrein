//! Durable Roost records. No process, network, filesystem or approval side effects.
//!
//! task -> immutable revisions -> attempts -> append-only observations
//!                           \-> deliverables -> acceptance / revocation
//! Legacy board writers are captured by v69 triggers in the same transaction.

use crate::error::{AppError, AppResult};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn error(message: &str) -> AppError {
    AppError::Other(message.into())
}
fn json(value: &impl Serialize) -> AppResult<String> {
    serde_json::to_string(value).map_err(|e| error(&e.to_string()))
}
fn column<T: DeserializeOwned>(r: &Row<'_>, n: usize) -> rusqlite::Result<T> {
    let text: String = r.get(n)?;
    serde_json::from_str(&text).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(n, rusqlite::types::Type::Text, Box::new(e))
    })
}
fn changed(n: usize) -> AppResult<()> {
    if n == 1 {
        Ok(())
    } else {
        Err(error(
            "Roost record changed or is missing. Refresh before saving.",
        ))
    }
}
fn bounded(text: &str, max: usize, required: bool) -> AppResult<()> {
    if (required && text.trim().is_empty()) || text.chars().count() > max {
        return Err(error(
            "Roost content is empty or exceeds its storage limit.",
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IssueIdentity {
    pub host: String,
    pub node_id: String,
    pub repository: String,
    pub number: i64,
}
impl IssueIdentity {
    fn validate(&self) -> AppResult<()> {
        bounded(&self.host, 255, true)?;
        bounded(&self.node_id, 1024, true)?;
        bounded(&self.repository, 1024, true)?;
        if self.number <= 0 {
            return Err(error("An issue needs a positive number."));
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub legacy_card_id: Option<String>,
    pub source: Option<IssueIdentity>,
    /// NULL only for legacy identities whose original content was never saved.
    pub current_revision_id: Option<String>,
    pub archived_at: Option<i64>,
}
fn task_row(r: &Row<'_>) -> rusqlite::Result<Task> {
    let host: Option<String> = r.get(2)?;
    let source = match host {
        Some(host) => Some(IssueIdentity {
            host,
            node_id: r.get(3)?,
            repository: r.get(4)?,
            number: r.get(5)?,
        }),
        None => None,
    };
    Ok(Task {
        id: r.get(0)?,
        legacy_card_id: r.get(1)?,
        source,
        current_revision_id: r.get(6)?,
        archived_at: r.get(7)?,
    })
}
const TASK_COLUMNS: &str = "id,legacy_card_id,source_host,source_node_id,repository,issue_number,current_revision_id,archived_at";
pub fn task(conn: &Connection, task_id: &str) -> AppResult<Option<Task>> {
    Ok(conn
        .query_row(
            &format!("SELECT {TASK_COLUMNS} FROM roost_tasks WHERE id=?1"),
            [task_id],
            task_row,
        )
        .optional()?)
}
pub fn legacy_task(conn: &Connection, card: &str) -> AppResult<Option<Task>> {
    Ok(conn
        .query_row(
            &format!("SELECT {TASK_COLUMNS} FROM roost_tasks WHERE legacy_card_id=?1"),
            [card],
            task_row,
        )
        .optional()?)
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RevisionInput {
    pub title: String,
    pub instructions: String,
    pub acceptance_criteria: Vec<String>,
    pub project_id: Option<String>,
    pub source_snapshot_id: Option<String>,
    pub created_at: i64,
}
impl RevisionInput {
    fn validate(&self) -> AppResult<()> {
        bounded(&self.title, 200, true)?;
        bounded(&self.instructions, 65_536, false)?;
        if self.acceptance_criteria.len() > 256 {
            return Err(error("Too many acceptance criteria."));
        }
        bounded(&json(&self.acceptance_criteria)?, 65_536, false)
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Revision {
    pub id: String,
    pub task_id: String,
    pub predecessor_id: Option<String>,
    #[serde(flatten)]
    pub content: RevisionInput,
}
fn revision_row(r: &Row<'_>) -> rusqlite::Result<Revision> {
    Ok(Revision {
        id: r.get(0)?,
        task_id: r.get(1)?,
        predecessor_id: r.get(2)?,
        content: RevisionInput {
            source_snapshot_id: r.get(3)?,
            title: r.get(4)?,
            instructions: r.get(5)?,
            acceptance_criteria: column(r, 6)?,
            project_id: r.get(7)?,
            created_at: r.get(8)?,
        },
    })
}
pub fn revisions(conn: &Connection, task_id: &str) -> AppResult<Vec<Revision>> {
    let mut q=conn.prepare("SELECT id,task_id,predecessor_id,source_snapshot_id,title,instructions,criteria,project_id,created_at FROM roost_revisions WHERE task_id=?1 ORDER BY rowid")?;
    Ok(q.query_map([task_id], revision_row)?
        .collect::<Result<_, _>>()?)
}
pub(super) fn insert_revision(
    conn: &Connection,
    task_id: &str,
    predecessor: Option<&str>,
    input: &RevisionInput,
) -> AppResult<String> {
    input.validate()?;
    let revision = id();
    conn.execute("INSERT INTO roost_revisions(id,task_id,predecessor_id,source_snapshot_id,title,instructions,criteria,project_id,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![revision,task_id,predecessor,input.source_snapshot_id,input.title,input.instructions,json(&input.acceptance_criteria)?,input.project_id,input.created_at])?;
    changed(conn.execute(
        "UPDATE roost_tasks SET current_revision_id=?2 WHERE id=?1 AND current_revision_id IS ?3",
        params![task_id, revision, predecessor],
    )?)?;
    Ok(revision)
}
pub(super) fn ensure_task(
    conn: &Connection,
    source: Option<&IssueIdentity>,
    input: &RevisionInput,
) -> AppResult<String> {
    if let Some(s) = source {
        s.validate()?;
        let found: Option<String> = conn
            .query_row(
                "SELECT id FROM roost_tasks WHERE source_host=?1 AND source_node_id=?2",
                params![s.host.to_ascii_lowercase(), s.node_id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(found) = found {
            conn.execute(
                "UPDATE roost_tasks SET repository=?2,issue_number=?3 WHERE id=?1",
                params![found, s.repository, s.number],
            )?;
            return Ok(found);
        }
    }
    let task_id = id();
    conn.execute("INSERT INTO roost_tasks(id,source_host,source_node_id,repository,issue_number) VALUES(?1,?2,?3,?4,?5)",params![task_id,source.map(|s|s.host.to_ascii_lowercase()),source.map(|s|&s.node_id),source.map(|s|&s.repository),source.map(|s|s.number)])?;
    insert_revision(conn, &task_id, None, input)?;
    Ok(task_id)
}
/// Reimport deduplicates by stable source identity. Existing content is only changed by revise().
pub fn import_task(
    conn: &Connection,
    source: Option<&IssueIdentity>,
    input: &RevisionInput,
) -> AppResult<Task> {
    let tx = conn.unchecked_transaction()?;
    let task_id = ensure_task(&tx, source, input)?;
    let result = task(&tx, &task_id)?.ok_or_else(|| error("Task was not saved."))?;
    tx.commit()?;
    Ok(result)
}
pub fn revise(
    conn: &Connection,
    task_id: &str,
    expected: Option<&str>,
    input: &RevisionInput,
) -> AppResult<String> {
    let tx = conn.unchecked_transaction()?;
    let current = task(&tx, task_id)?.ok_or_else(|| error("That task is gone."))?;
    if current.current_revision_id.as_deref() != expected {
        return Err(error("The task revision changed. Refresh before saving."));
    }
    let revision = insert_revision(&tx, task_id, expected, input)?;
    tx.commit()?;
    Ok(revision)
}
/// Keyset pagination, including archives of any age. Search treats %, _ and quotes literally.
pub fn search(
    conn: &Connection,
    archived: bool,
    query: &str,
    after: Option<&str>,
    limit: usize,
) -> AppResult<Vec<Task>> {
    let limit = limit.clamp(1, 100) as i64;
    let columns = TASK_COLUMNS
        .split(',')
        .map(|c| format!("t.{c}"))
        .collect::<Vec<_>>()
        .join(",");
    let mut q=conn.prepare(&format!("SELECT {columns} FROM roost_tasks t LEFT JOIN roost_revisions r ON r.id=t.current_revision_id WHERE (t.archived_at IS NOT NULL)=?1 AND (?2 IS NULL OR t.id>?2) AND (instr(lower(coalesce(r.title,'')),lower(?3))>0 OR instr(lower(coalesce(r.instructions,'')),lower(?3))>0 OR instr(lower(coalesce(t.legacy_card_id,'')),lower(?3))>0) ORDER BY t.id LIMIT ?4"))?;
    Ok(
        q.query_map(params![archived, after, query, limit], task_row)?
            .collect::<Result<_, _>>()?,
    )
}
pub fn archive(conn: &Connection, task_id: &str, at: Option<i64>) -> AppResult<()> {
    changed(conn.execute(
        "UPDATE roost_tasks SET archived_at=?2 WHERE id=?1",
        params![task_id, at],
    )?)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Initiative {
    pub id: String,
    pub source: IssueIdentity,
    pub integration_task_id: String,
    pub task_ids: Vec<String>,
}
pub fn import_initiative(
    conn: &Connection,
    source: &IssueIdentity,
    content: &RevisionInput,
) -> AppResult<Initiative> {
    let tx = conn.unchecked_transaction()?;
    let integration = ensure_task(&tx, Some(source), content)?;
    let old: Option<String> = tx
        .query_row(
            "SELECT id FROM roost_initiatives WHERE source_host=?1 AND source_node_id=?2",
            params![source.host.to_ascii_lowercase(), source.node_id],
            |r| r.get(0),
        )
        .optional()?;
    let initiative = old.unwrap_or_else(id);
    tx.execute("INSERT INTO roost_initiatives(id,source_host,source_node_id,repository,issue_number,integration_task_id) VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(id) DO UPDATE SET repository=excluded.repository,issue_number=excluded.issue_number",params![initiative,source.host.to_ascii_lowercase(),source.node_id,source.repository,source.number,integration])?;
    let result =
        initiative_by_id(&tx, &initiative)?.ok_or_else(|| error("Initiative was not saved."))?;
    tx.commit()?;
    Ok(result)
}
pub fn initiative_by_id(conn: &Connection, initiative: &str) -> AppResult<Option<Initiative>> {
    let found=conn.query_row("SELECT id,source_host,source_node_id,repository,issue_number,integration_task_id FROM roost_initiatives WHERE id=?1",[initiative],|r|Ok(Initiative{id:r.get(0)?,source:IssueIdentity{host:r.get(1)?,node_id:r.get(2)?,repository:r.get(3)?,number:r.get(4)?},integration_task_id:r.get(5)?,task_ids:vec![]})).optional()?;
    let Some(mut found) = found else {
        return Ok(None);
    };
    let mut q =
        conn.prepare("SELECT task_id FROM roost_members WHERE initiative_id=?1 ORDER BY task_id")?;
    found.task_ids = q
        .query_map([initiative], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(Some(found))
}
pub fn add_member(conn: &Connection, initiative: &str, task_id: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO roost_members(initiative_id,task_id) VALUES(?1,?2) ON CONFLICT DO NOTHING",
        params![initiative, task_id],
    )?;
    Ok(())
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub id: String,
    pub initiative_id: String,
    pub observed_at: i64,
    pub status: String,
    pub observation: serde_json::Value,
}
pub fn record_snapshot(
    conn: &Connection,
    initiative: &str,
    status: &str,
    observation: &serde_json::Value,
    at: i64,
) -> AppResult<String> {
    let snapshot = id();
    conn.execute("INSERT INTO roost_snapshots(id,initiative_id,observed_at,status,observation) VALUES(?1,?2,?3,?4,?5)",params![snapshot,initiative,at,status,json(observation)?])?;
    Ok(snapshot)
}
pub fn snapshots(conn: &Connection, initiative: &str) -> AppResult<Vec<Snapshot>> {
    let mut q=conn.prepare("SELECT id,initiative_id,observed_at,status,observation FROM roost_snapshots WHERE initiative_id=?1 ORDER BY rowid")?;
    Ok(q.query_map([initiative], |r| {
        Ok(Snapshot {
            id: r.get(0)?,
            initiative_id: r.get(1)?,
            observed_at: r.get(2)?,
            status: r.get(3)?,
            observation: column(r, 4)?,
        })
    })?
    .collect::<Result<_, _>>()?)
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Selection {
    Inherit,
    Override {
        #[serde(rename = "agentIds")]
        agent_ids: Vec<String>,
    },
    LegacyUnknown {
        raw: String,
    },
}
#[derive(Debug, Clone)]
pub enum AssignmentScope<'a> {
    Global,
    Initiative(&'a str),
    Task(&'a str),
}
impl AssignmentScope<'_> {
    fn keys(&self) -> (Option<&str>, Option<&str>) {
        match self {
            Self::Global => (None, None),
            Self::Initiative(id) => (None, Some(id)),
            Self::Task(id) => (Some(id), None),
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Assignment {
    pub id: String,
    pub version: i64,
    pub selection: Selection,
}
pub fn assignment(
    conn: &Connection,
    scope: &AssignmentScope<'_>,
    role: &str,
) -> AppResult<Option<Assignment>> {
    let (task, initiative) = scope.keys();
    Ok(conn.query_row("SELECT id,version,selection FROM roost_assignments WHERE task_id IS ?1 AND initiative_id IS ?2 AND role=?3 ORDER BY version DESC LIMIT 1",params![task,initiative,role],|r|Ok(Assignment{id:r.get(0)?,version:r.get(1)?,selection:column(r,2)?})).optional()?)
}
pub fn assign(
    conn: &Connection,
    scope: &AssignmentScope<'_>,
    role: &str,
    expected: i64,
    selection: &Selection,
    at: i64,
) -> AppResult<Assignment> {
    if matches!(selection, Selection::LegacyUnknown { .. }) {
        return Err(error("Unknown legacy choices need an explicit assignment."));
    }
    let tx = conn.unchecked_transaction()?;
    let version = assignment(&tx, scope, role)?.map_or(0, |a| a.version);
    if version != expected {
        return Err(error("Assignments changed. Refresh before saving."));
    }
    let (task, initiative) = scope.keys();
    let assignment = id();
    tx.execute("INSERT INTO roost_assignments(id,task_id,initiative_id,role,version,selection,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![assignment,task,initiative,role,version+1,json(selection)?,at])?;
    tx.commit()?;
    Ok(Assignment {
        id: assignment,
        version: version + 1,
        selection: selection.clone(),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInput {
    pub project_id: String,
    pub folder: String,
    pub branch: String,
    pub base_commit: String,
    pub owner: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    #[serde(flatten)]
    pub input: WorkspaceInput,
    pub state: String,
}
pub fn create_workspace(conn: &Connection, input: &WorkspaceInput) -> AppResult<String> {
    for text in [
        &input.project_id,
        &input.folder,
        &input.branch,
        &input.base_commit,
    ] {
        bounded(text, 16_384, true)?;
    }
    let workspace = id();
    conn.execute("INSERT INTO roost_workspaces(id,project_id,folder,branch,base_commit,owner,state) VALUES(?1,?2,?3,?4,?5,?6,'available')",params![workspace,input.project_id,input.folder,input.branch,input.base_commit,input.owner])?;
    Ok(workspace)
}
pub fn workspace(conn: &Connection, workspace_id: &str) -> AppResult<Option<Workspace>> {
    Ok(conn.query_row("SELECT id,project_id,folder,branch,base_commit,owner,state FROM roost_workspaces WHERE id=?1",[workspace_id],|r|Ok(Workspace{id:r.get(0)?,input:WorkspaceInput{project_id:r.get(1)?,folder:r.get(2)?,branch:r.get(3)?,base_commit:r.get(4)?,owner:r.get(5)?},state:r.get(6)?})).optional()?)
}
/// Records missing/archived references; never removes a filesystem path or history.
pub fn workspace_state(conn: &Connection, workspace_id: &str, state: &str) -> AppResult<()> {
    changed(conn.execute(
        "UPDATE roost_workspaces SET state=?2 WHERE id=?1",
        params![workspace_id, state],
    )?)
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptInput {
    pub task_revision_id: String,
    pub workspace_id: String,
    pub plan_id: String,
    pub agent_id: String,
    pub job: String,
    pub created_at: i64,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub adapter_id: String,
    pub session_id: String,
    pub owned: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptEvent {
    pub sequence: i64,
    pub state: String,
    pub session: Option<Session>,
    pub at: i64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attempt {
    pub id: String,
    #[serde(flatten)]
    pub input: AttemptInput,
    pub events: Vec<AttemptEvent>,
}
pub fn create_attempt(conn: &Connection, input: &AttemptInput) -> AppResult<String> {
    bounded(&input.plan_id, 1024, true)?;
    bounded(&input.agent_id, 1024, true)?;
    let tx = conn.unchecked_transaction()?;
    let workspace =
        workspace(&tx, &input.workspace_id)?.ok_or_else(|| error("Workspace is missing."))?;
    if workspace.state != "available" {
        return Err(error("Workspace is not available."));
    }
    let attempt = id();
    tx.execute("INSERT INTO roost_attempts(id,task_revision_id,workspace_id,plan_id,agent_id,job,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![attempt,input.task_revision_id,input.workspace_id,input.plan_id,input.agent_id,input.job,input.created_at])?;
    tx.execute(
        "INSERT INTO roost_attempt_events(attempt_id,sequence,state,at) VALUES(?1,0,'prepared',?2)",
        params![attempt, input.created_at],
    )?;
    tx.commit()?;
    Ok(attempt)
}
pub fn attempt(conn: &Connection, attempt_id: &str) -> AppResult<Option<Attempt>> {
    let found=conn.query_row("SELECT id,task_revision_id,workspace_id,plan_id,agent_id,job,created_at FROM roost_attempts WHERE id=?1",[attempt_id],|r|Ok(Attempt{id:r.get(0)?,input:AttemptInput{task_revision_id:r.get(1)?,workspace_id:r.get(2)?,plan_id:r.get(3)?,agent_id:r.get(4)?,job:r.get(5)?,created_at:r.get(6)?},events:vec![]})).optional()?;
    let Some(mut found) = found else {
        return Ok(None);
    };
    let mut q=conn.prepare("SELECT sequence,state,session,at FROM roost_attempt_events WHERE attempt_id=?1 ORDER BY sequence")?;
    found.events = q
        .query_map([attempt_id], |r| {
            Ok(AttemptEvent {
                sequence: r.get(0)?,
                state: r.get(1)?,
                session: if r.get::<_, Option<String>>(2)?.is_some() {
                    Some(column(r, 2)?)
                } else {
                    None
                },
                at: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(Some(found))
}
pub fn record_attempt_event(
    conn: &Connection,
    attempt_id: &str,
    expected: i64,
    event: &AttemptEvent,
) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    let (sequence,state):(i64,String)=tx.query_row("SELECT sequence,state FROM roost_attempt_events WHERE attempt_id=?1 ORDER BY sequence DESC LIMIT 1",[attempt_id],|r|Ok((r.get(0)?,r.get(1)?)))?;
    if expected != sequence || event.sequence != sequence + 1 {
        return Err(error(
            "Attempt changed. Refresh before recording its result.",
        ));
    }
    if matches!(
        state.as_str(),
        "finished" | "failed" | "stopped" | "launchFailed"
    ) && state != event.state
    {
        return Err(error("A terminal attempt cannot be reopened."));
    }
    tx.execute("INSERT INTO roost_attempt_events(attempt_id,sequence,state,session,at) VALUES(?1,?2,?3,?4,?5)",params![attempt_id,event.sequence,event.state,event.session.as_ref().map(json).transpose()?,event.at])?;
    tx.commit()?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliverableInput {
    pub task_revision_id: String,
    pub workspace_id: Option<String>,
    pub kind: String,
    pub revision: String,
    pub reference: String,
}
pub fn record_deliverable(conn: &Connection, input: &DeliverableInput) -> AppResult<String> {
    bounded(&input.revision, 1024, true)?;
    bounded(&input.reference, 16_384, true)?;
    let deliverable = id();
    conn.execute("INSERT INTO roost_deliverables(id,task_revision_id,workspace_id,kind,revision,reference) VALUES(?1,?2,?3,?4,?5,?6)",params![deliverable,input.task_revision_id,input.workspace_id,input.kind,input.revision,input.reference])?;
    Ok(deliverable)
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Requirement {
    Package,
    Contract {
        #[serde(rename = "gateId")]
        gate_id: String,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptanceInput {
    pub task_revision_id: String,
    pub deliverable_id: String,
    pub scope: Requirement,
    pub actor_id: String,
    pub reason: String,
    pub evidence_ids: Vec<String>,
    pub limitations: Vec<String>,
    pub accepted_at: i64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Acceptance {
    pub id: String,
    #[serde(flatten)]
    pub input: AcceptanceInput,
    pub revoked_at: Option<i64>,
}
pub fn accept(conn: &Connection, input: &AcceptanceInput) -> AppResult<String> {
    bounded(&input.actor_id, 1024, true)?;
    bounded(&input.reason, 16_384, true)?;
    let tx = conn.unchecked_transaction()?;
    let current: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM roost_tasks WHERE current_revision_id=?1)",
        [&input.task_revision_id],
        |r| r.get(0),
    )?;
    if !current {
        return Err(error("Only a current task revision can be accepted."));
    }
    let (scope, gate) = match &input.scope {
        Requirement::Package => ("package", None),
        Requirement::Contract { gate_id } => {
            bounded(gate_id, 1024, true)?;
            ("contract", Some(gate_id))
        }
    };
    let acceptance = id();
    tx.execute("INSERT INTO roost_acceptances(id,task_revision_id,deliverable_id,scope,gate_id,actor_id,reason,evidence_ids,limitations,accepted_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",params![acceptance,input.task_revision_id,input.deliverable_id,scope,gate,input.actor_id,input.reason,json(&input.evidence_ids)?,json(&input.limitations)?,input.accepted_at])?;
    tx.commit()?;
    Ok(acceptance)
}
pub fn acceptances(conn: &Connection, task_id: &str) -> AppResult<Vec<Acceptance>> {
    let mut q=conn.prepare("SELECT a.id,a.task_revision_id,a.deliverable_id,a.scope,a.gate_id,a.actor_id,a.reason,a.evidence_ids,a.limitations,a.accepted_at,(SELECT min(at) FROM roost_revocations WHERE acceptance_id=a.id) FROM roost_acceptances a JOIN roost_revisions r ON r.id=a.task_revision_id WHERE r.task_id=?1 ORDER BY a.rowid")?;
    Ok(q.query_map([task_id], |r| {
        Ok(Acceptance {
            id: r.get(0)?,
            input: AcceptanceInput {
                task_revision_id: r.get(1)?,
                deliverable_id: r.get(2)?,
                scope: if r.get::<_, String>(3)? == "package" {
                    Requirement::Package
                } else {
                    Requirement::Contract { gate_id: r.get(4)? }
                },
                actor_id: r.get(5)?,
                reason: r.get(6)?,
                evidence_ids: column(r, 7)?,
                limitations: column(r, 8)?,
                accepted_at: r.get(9)?,
            },
            revoked_at: r.get(10)?,
        })
    })?
    .collect::<Result<_, _>>()?)
}
pub fn revoke(
    conn: &Connection,
    acceptance: &str,
    actor: &str,
    reason: &str,
    at: i64,
) -> AppResult<()> {
    bounded(actor, 1024, true)?;
    bounded(reason, 16_384, true)?;
    conn.execute(
        "INSERT INTO roost_revocations(id,acceptance_id,actor_id,reason,at) VALUES(?1,?2,?3,?4,?5)",
        params![id(), acceptance, actor, reason, at],
    )?;
    Ok(())
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverrideInput {
    pub task_id: String,
    pub base_snapshot_id: String,
    pub supersedes_id: Option<String>,
    pub operation: serde_json::Value,
    pub actor_id: String,
    pub reason: String,
    pub created_at: i64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Override {
    pub id: String,
    #[serde(flatten)]
    pub input: OverrideInput,
}
pub fn record_override(conn: &Connection, input: &OverrideInput) -> AppResult<String> {
    bounded(&input.actor_id, 1024, true)?;
    bounded(&input.reason, 16_384, true)?;
    let override_id = id();
    conn.execute("INSERT INTO roost_overrides(id,task_id,base_snapshot_id,supersedes_id,operation,actor_id,reason,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",params![override_id,input.task_id,input.base_snapshot_id,input.supersedes_id,json(&input.operation)?,input.actor_id,input.reason,input.created_at])?;
    Ok(override_id)
}
pub fn overrides(conn: &Connection, task_id: &str) -> AppResult<Vec<Override>> {
    let mut q=conn.prepare("SELECT id,task_id,base_snapshot_id,supersedes_id,operation,actor_id,reason,created_at FROM roost_overrides WHERE task_id=?1 ORDER BY rowid")?;
    Ok(q.query_map([task_id], |r| {
        Ok(Override {
            id: r.get(0)?,
            input: OverrideInput {
                task_id: r.get(1)?,
                base_snapshot_id: r.get(2)?,
                supersedes_id: r.get(3)?,
                operation: column(r, 4)?,
                actor_id: r.get(5)?,
                reason: r.get(6)?,
                created_at: r.get(7)?,
            },
        })
    })?
    .collect::<Result<_, _>>()?)
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    pub sequence: i64,
    pub kind: String,
    pub entity_id: String,
    pub at: i64,
}
pub fn history(
    conn: &Connection,
    task_id: &str,
    after: i64,
    limit: usize,
) -> AppResult<Vec<History>> {
    let mut q=conn.prepare("SELECT sequence,kind,entity_id,at FROM roost_history WHERE task_id=?1 AND sequence>?2 ORDER BY sequence LIMIT ?3")?;
    Ok(
        q.query_map(params![task_id, after, limit.clamp(1, 100) as i64], |r| {
            Ok(History {
                sequence: r.get(0)?,
                kind: r.get(1)?,
                entity_id: r.get(2)?,
                at: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?,
    )
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyStart {
    pub sequence: i64,
    pub card: String,
    pub folder: String,
    pub job: String,
    pub commit_id: String,
    pub session: String,
    pub branch: String,
    pub at: i64,
    pub stopped: bool,
    pub tool: String,
    pub observation: String,
}
pub fn legacy_starts(conn: &Connection, task_id: &str) -> AppResult<Vec<LegacyStart>> {
    let mut q=conn.prepare("SELECT sequence,card,folder,job,commit_id,session,branch,at,stopped,tool,observation FROM roost_legacy_starts WHERE task_id=?1 ORDER BY sequence")?;
    Ok(q.query_map([task_id], |r| {
        Ok(LegacyStart {
            sequence: r.get(0)?,
            card: r.get(1)?,
            folder: r.get(2)?,
            job: r.get(3)?,
            commit_id: r.get(4)?,
            session: r.get(5)?,
            branch: r.get(6)?,
            at: r.get(7)?,
            stopped: r.get(8)?,
            tool: r.get(9)?,
            observation: r.get(10)?,
        })
    })?
    .collect::<Result<_, _>>()?)
}

/// Retained artifact references; freshness against a live branch is checked by WP08.
pub fn deliverables(
    conn: &Connection,
    revision: &str,
) -> AppResult<Vec<(String, DeliverableInput)>> {
    let mut q=conn.prepare("SELECT id,task_revision_id,workspace_id,kind,revision,reference FROM roost_deliverables WHERE task_revision_id=?1 ORDER BY rowid")?;
    Ok(q.query_map([revision], |r| {
        Ok((
            r.get(0)?,
            DeliverableInput {
                task_revision_id: r.get(1)?,
                workspace_id: r.get(2)?,
                kind: r.get(3)?,
                revision: r.get(4)?,
                reference: r.get(5)?,
            },
        ))
    })?
    .collect::<Result<_, _>>()?)
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceEvent {
    pub sequence: i64,
    pub state: String,
    pub at: i64,
}
pub fn workspace_history(
    conn: &Connection,
    workspace_id: &str,
    after: i64,
    limit: usize,
) -> AppResult<Vec<WorkspaceEvent>> {
    let mut q=conn.prepare("SELECT sequence,state,at FROM roost_workspace_events WHERE workspace_id=?1 AND sequence>?2 ORDER BY sequence LIMIT ?3")?;
    Ok(q.query_map(
        params![workspace_id, after, limit.clamp(1, 100) as i64],
        |r| {
            Ok(WorkspaceEvent {
                sequence: r.get(0)?,
                state: r.get(1)?,
                at: r.get(2)?,
            })
        },
    )?
    .collect::<Result<_, _>>()?)
}

const HANDED: &str = "handedOver";
const HAND_ENDED: &str = "handoverEnded";

/// Adds to the history of a card's task, which is made if there is none yet.
fn append_for_card(
    conn: &Connection,
    card: &str,
    kind: &str,
    entity: &str,
    at: i64,
) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO roost_tasks(id,legacy_card_id) SELECT ?1,?2 WHERE NOT EXISTS(SELECT 1 FROM roost_tasks WHERE legacy_card_id=?2)",
        params![id(), card],
    )?;
    tx.execute(
        "INSERT INTO roost_history(task_id,kind,entity_id,at) SELECT id,?2,?3,?4 FROM roost_tasks WHERE legacy_card_id=?1",
        params![card, kind, entity, at],
    )?;
    tx.commit()?;
    Ok(())
}

/// Records that the person took a card to an assistant in the cloud. It isn't an
/// attempt: Roost has no workspace there and doesn't know that anything started.
pub fn hand_over(conn: &Connection, card: &str, to: &str, at: i64) -> AppResult<()> {
    append_for_card(conn, card, HANDED, to, at)
}

/// Its work was seen, or the person took it back.
pub fn end_handover(conn: &Connection, card: &str, at: i64) -> AppResult<()> {
    append_for_card(conn, card, HAND_ENDED, card, at)
}

/// The handovers that aren't over: the card, who got it and when.
pub fn handovers(conn: &Connection) -> AppResult<Vec<(String, String, i64)>> {
    let mut q = conn.prepare(
        "SELECT t.legacy_card_id,h.entity_id,h.at FROM roost_history h JOIN roost_tasks t ON t.id=h.task_id
         WHERE h.kind=?1 AND t.legacy_card_id IS NOT NULL AND NOT EXISTS(
            SELECT 1 FROM roost_history l WHERE l.task_id=h.task_id AND l.sequence>h.sequence AND l.kind IN (?1,?2))",
    )?;
    Ok(q.query_map(params![HANDED, HAND_ENDED], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })?
    .collect::<Result<_, _>>()?)
}
