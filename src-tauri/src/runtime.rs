//! Shared in-process controls for desktop, headless and terminal clients.
//!
//! Input -> controls -> pending decision / cancellation -> agent -> EventSink
//! Transport adapters belong at the edge; this module does not depend on Tauri.
use crate::agent::Decision;
use crate::error::AppResult;
use crate::{AppState, agent, changeset, db, goal, plan, tools};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

/// A synchronous, typed event destination. Implementations must not block the
/// agent on rendering. Delivery failure is returned to the existing run logic.
pub(crate) trait EventSink: Send + Sync {
    fn send(&self, event: agent::ChatEvent) -> AppResult<()>;
}

impl<F> EventSink for F
where
    F: Fn(agent::ChatEvent) -> AppResult<()> + Send + Sync,
{
    fn send(&self, event: agent::ChatEvent) -> AppResult<()> {
        self(event)
    }
}

pub(crate) fn default_data_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join(crate::rename::IDENTIFIER))
}

pub(crate) fn stop_chat(state: &AppState, conversation_id: &str) {
    let conversation_id = conversation_id.to_string();
    // Stopping a chat that runs a goal stops the goal, not only its current turn.
    if !goal::request_stop(&conversation_id) {
        crate::activity::stop_terminal_goal(&state.data_dir, &conversation_id);
    }
    if let Some(flag) = state.running.lock().unwrap().get(&conversation_id) {
        flag.store(true, Ordering::SeqCst);
    }
    // Unblock any approval the run is waiting on.
    let mut pending = state.pending.lock().unwrap();
    let ids: Vec<String> = pending
        .iter()
        .filter(|(_, p)| p.conversation_id == conversation_id)
        .map(|(id, _)| id.clone())
        .collect();
    for id in ids {
        if let Some(p) = pending.remove(&id) {
            let _ = p.tx.send(Decision::Deny);
        }
    }
    drop(pending);
    let mut reviews = state.reviews.lock().unwrap();
    let review_ids: Vec<String> = reviews
        .iter()
        .filter(|(_, r)| r.conversation_id == conversation_id)
        .map(|(id, _)| id.clone())
        .collect();
    for id in review_ids {
        if let Some(r) = reviews.remove(&id) {
            let _ = r.tx.send(changeset::ChangesetDecision::reject_all());
        }
    }
    drop(reviews);
    state
        .plans
        .lock()
        .unwrap()
        .retain(|_, p| p.conversation_id != conversation_id);
}

pub(crate) fn respond_plan(
    state: &AppState,
    plan_id: String,
    decision: plan::PlanDecision,
) -> bool {
    match state.plans.lock().unwrap().remove(&plan_id) {
        Some(wait) => wait.tx.send(decision).is_ok(),
        None => false,
    }
}

pub(crate) fn respond_tool_call(state: &AppState, call_id: String, decision: Decision) -> bool {
    state
        .pending
        .lock()
        .unwrap()
        .remove(&call_id)
        .is_some_and(|p| p.tx.send(decision).is_ok())
}

pub(crate) fn respond_waiting_changeset(
    state: &AppState,
    id: &str,
    decision: changeset::ChangesetDecision,
) -> bool {
    state
        .reviews
        .lock()
        .unwrap()
        .remove(id)
        .is_some_and(|wait| wait.tx.send(decision).is_ok())
}

pub(crate) async fn respond_changeset(
    state: &AppState,
    changeset_id: String,
    decision: changeset::ChangesetDecision,
) -> AppResult<Option<changeset::ChangesetView>> {
    if let Some(wait) = state.reviews.lock().unwrap().remove(&changeset_id) {
        let _ = wait.tx.send(decision);
        return Ok(None);
    }
    let outcome = {
        let conn = state.db.lock().unwrap();
        changeset::resolve(&conn, &changeset_id, &decision)?
    };
    if outcome.applied_any {
        let command = outcome
            .view
            .verify_command
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if let Some(command) = command {
            let shell = {
                let conn = state.db.lock().unwrap();
                let raw = db::get_setting(&conn, db::SETTING_SHELL_SANDBOX)
                    .ok()
                    .flatten();
                tools::ShellPolicy::from_setting(raw.as_deref())
            };
            let workspace = std::path::PathBuf::from(&outcome.view.workspace);
            let (ok, output) = changeset::run_verify_command(&workspace, &command, shell).await;
            let conn = state.db.lock().unwrap();
            changeset::save_verify(&conn, &changeset_id, ok, &output)?;
        }
    }
    if outcome.rejected_any
        && let Some(feedback) = outcome.feedback.clone()
        && let Some(conv) = outcome.view.conversation_id.clone()
    {
        agent::save_rejection_feedback(state, &conv, &feedback)?;
    }
    let conn = state.db.lock().unwrap();
    Ok(Some(changeset::load(&conn, &changeset_id)?))
}

pub(crate) async fn start_mcp(state: &AppState) {
    let _ = start_mcp_report(state).await;
}

pub(crate) async fn start_mcp_report(state: &AppState) -> Vec<String> {
    let mut errors = Vec::new();
    let servers = db::list_mcp_servers(&state.db.lock().unwrap()).unwrap_or_default();
    for server in servers.into_iter().filter(|s| s.enabled) {
        if let Err(error) = state.mcp.start(&server).await {
            errors.push(format!("MCP {}: {error}", server.id));
        }
    }
    for server in crate::plugins::active_servers(&state.data_dir, None) {
        if let Err(error) = state.mcp.start(&server).await {
            errors.push(format!("MCP {}: {error}", server.id));
        }
    }
    errors
}

pub(crate) async fn stop_mcp(state: &AppState) {
    let servers = db::list_mcp_servers(&state.db.lock().unwrap()).unwrap_or_default();
    for server in servers {
        state.mcp.stop(&server.id).await;
    }
    for id in crate::plugins::all_server_ids(&state.data_dir) {
        state.mcp.stop(&id).await;
    }
}

/// Per-run restrictions; desktop and unattended runs retain their current defaults.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Capabilities {
    #[default]
    Full,
    Terminal,
}

tokio::task_local! { static CAPABILITIES: Capabilities; }

pub(crate) async fn with_capabilities<F: std::future::Future>(
    caps: Capabilities,
    future: F,
) -> F::Output {
    CAPABILITIES.scope(caps, future).await
}

pub(crate) fn terminal_mode() -> bool {
    CAPABILITIES
        .try_with(|c| *c == Capabilities::Terminal)
        .unwrap_or(false)
}

pub(crate) fn tool_allowed(name: &str) -> bool {
    !terminal_mode()
        || !(crate::computer::TOOLS.contains(&name)
            || crate::connect::TOOLS.contains(&name)
            || crate::imagegen::is_image_tool(name)
            || name == crate::imageops::TRANSFORM_TOOL)
}

pub(crate) struct SessionOptions {
    pub conversation: Option<String>,
    pub model: Option<String>,
    pub workspace: Option<PathBuf>,
}

pub(crate) struct Session {
    pub id: String,
    pub model: String,
    pub workspace: Option<String>,
}

/// Validate everything before updating a resumed session. New terminal sessions
/// use cwd; resumed sessions keep their saved folder unless explicitly changed.
pub(crate) fn prepare_session(state: &AppState, options: SessionOptions) -> AppResult<Session> {
    use crate::error::AppError;
    let _lock = options
        .conversation
        .as_deref()
        .map(|id| conversation_lock(state, id))
        .transpose()?;
    let conn = state.db.lock().unwrap();
    let prior = match options.conversation.as_deref() {
        Some(id) => Some(
            db::conversation_title_model(&conn, id)?
                .ok_or_else(|| AppError::Other(format!("No conversation `{id}`")))?,
        ),
        None => None,
    };
    let model = options
        .model
        .or_else(|| prior.map(|(_, model)| model))
        .filter(|m| !m.trim().is_empty())
        .ok_or_else(|| {
            AppError::Other("Choose a model with --model KEY (see `outrein list models`).".into())
        })?;
    // Validate the backend before creating or changing a conversation.
    let (backend_id, _) = crate::backend::split_key(&model);
    if !crate::backend::load(&conn)?
        .iter()
        .any(|b| b.id == backend_id && b.enabled)
    {
        return Err(AppError::Other(format!(
            "No enabled backend `{backend_id}`"
        )));
    }
    let requested = match options.workspace {
        Some(path) => Some(path),
        None if options.conversation.is_none() => Some(std::env::current_dir()?),
        None => None,
    };
    let folder = requested
        .map(|path| {
            let path = std::fs::canonicalize(path)?;
            if !path.is_dir() {
                return Err(AppError::Other("Workspace must be a directory".into()));
            }
            Ok(path.to_string_lossy().into_owned())
        })
        .transpose()?;
    let id = match options.conversation {
        Some(id) => {
            if let Some(folder) = &folder {
                db::set_workspace(&conn, &id, Some(folder))?;
            }
            id
        }
        None => db::create_conversation(&conn, Some(model.clone()), folder)?.id,
    };
    let workspace = db::get_workspace(&conn, &id)?;
    Ok(Session {
        id,
        model,
        workspace,
    })
}

/// The OS releases this lock even after a crash. All agent entry points acquire
/// it, preventing desktop/headless/TUI from generating into one chat at once.
pub(crate) struct ConversationLock(std::fs::File);

impl Drop for ConversationLock {
    fn drop(&mut self) {
        // Explicit unlock also releases a lock whose descriptor was briefly
        // inherited by a concurrent fork before that child execs.
        let _ = self.0.unlock();
    }
}

pub(crate) fn conversation_lock(state: &AppState, id: &str) -> AppResult<ConversationLock> {
    use sha2::{Digest, Sha256};
    let dir = state.data_dir.join("session-locks");
    std::fs::create_dir_all(&dir)?;
    let name = format!("{:x}.lock", Sha256::digest(id.as_bytes()));
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(name))?;
    match file.try_lock() {
        Ok(()) => Ok(ConversationLock(file)),
        Err(std::fs::TryLockError::WouldBlock) => Err(crate::error::AppError::Other(
            "This conversation is already running in another window or terminal.".into(),
        )),
        Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
    }
}
