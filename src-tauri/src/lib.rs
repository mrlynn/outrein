mod agent;
mod backend;
mod bakeoff;
mod changeset;
mod checkpoint;
mod context;
mod db;
mod diff;
mod error;
mod ignore;
mod index;
mod mcp;
mod menu;
mod ollama;
mod openai;
mod profiles;
mod prompt_tools;
mod repo_map;
mod router;
mod think;
mod tools;
mod verify;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{Manager, State};

use agent::{ChatEvent, Decision, Pending};
use db::{Conversation, Message};
use error::{AppError, AppResult};
use tools::Permission;

pub struct AppState {
    db: Mutex<Connection>,
    http: reqwest::Client,
    /// Cancel flags for in-flight runs, keyed by conversation id.
    running: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// Tool calls waiting for approval, keyed by call id.
    pending: Mutex<HashMap<String, Pending>>,
    /// Changeset reviews the agent loop is waiting on, keyed by changeset id.
    reviews: Mutex<HashMap<String, agent::ReviewWait>>,
    mcp: mcp::McpManager,
}

impl AppState {
    /// Resolves a `backend::model` key to a client and the backend's own model name.
    fn client_for(&self, model_key: &str) -> AppResult<(backend::Client, String)> {
        let (id, name) = backend::split_key(model_key);
        let configs = backend::load(&self.db.lock().unwrap())?;
        let cfg = configs
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| AppError::Other(format!("no backend named `{id}`; check Settings")))?;
        Ok((backend::Client::for_config(cfg), name.to_string()))
    }
}

#[tauri::command]
async fn list_models(state: State<'_, AppState>) -> AppResult<backend::ModelList> {
    let configs = backend::load(&state.db.lock().unwrap())?;
    let budget = {
        let conn = state.db.lock().unwrap();
        let prefs = db::runtime_prefs(&conn)?;
        ollama::effective_budget_bytes(&prefs.vram_budget)
    };
    let ollama: Vec<backend::BackendConfig> = configs
        .iter()
        .filter(|c| c.enabled && c.kind == backend::Kind::Ollama)
        .cloned()
        .collect();
    let ollama_ids: std::collections::HashSet<String> =
        ollama.iter().map(|c| c.id.clone()).collect();
    let (mut list, groups) = tokio::join!(
        backend::list_all(configs),
        futures_util::future::join_all(ollama.into_iter().map(|cfg| async move {
            match ollama::Ollama::new(&cfg.base_url).ps().await {
                Ok(models) => models
                    .into_iter()
                    .map(|model| (cfg.id.clone(), model))
                    .collect::<Vec<_>>(),
                Err(_) => Vec::new(),
            }
        }))
    );
    let running: Vec<_> = groups.into_iter().flatten().collect();
    backend::annotate_runtime(&mut list, &ollama_ids, &running, budget);
    Ok(list)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RuntimeSettings {
    vram_budget: String,
    keep_alive: String,
    /// Gigabytes seen on this machine, when auto-detect could see a GPU or unified memory.
    detected_vram_gb: Option<f64>,
    embedding_model: String,
    /// Whether the Seatbelt toggle is on. On macOS that is the default.
    shell_sandbox: bool,
    /// True only when `sandbox-exec` will actually wrap the command.
    shell_sandbox_active: bool,
    shell_sandbox_note: String,
}

fn shell_policy(prefs: &db::RuntimePrefs) -> tools::ShellPolicy {
    tools::ShellPolicy::from_setting(match prefs.shell_sandbox.trim() {
        "" => None,
        other => Some(other),
    })
}

fn runtime_settings_view(prefs: &db::RuntimePrefs) -> RuntimeSettings {
    let shell = shell_policy(prefs);
    RuntimeSettings {
        vram_budget: prefs.vram_budget.clone(),
        keep_alive: prefs.keep_alive.clone(),
        detected_vram_gb: ollama::detect_vram_bytes().map(ollama::bytes_to_gb),
        embedding_model: prefs.embedding_model.clone(),
        shell_sandbox: shell.enabled,
        shell_sandbox_active: matches!(shell.resolve(), tools::SandboxStatus::Active),
        shell_sandbox_note: shell.card_note(),
    }
}

#[tauri::command]
fn get_runtime_settings(state: State<'_, AppState>) -> AppResult<RuntimeSettings> {
    let prefs = db::runtime_prefs(&state.db.lock().unwrap())?;
    Ok(runtime_settings_view(&prefs))
}

#[tauri::command]
fn set_runtime_settings(
    state: State<'_, AppState>,
    vram_budget: String,
    keep_alive: String,
    embedding_model: String,
    shell_sandbox: bool,
) -> AppResult<RuntimeSettings> {
    let vram_budget = vram_budget.trim().to_string();
    let keep_alive = keep_alive.trim().to_string();
    let embedding_model = embedding_model.trim().to_string();
    ollama::validate_vram_budget(&vram_budget).map_err(AppError::Other)?;
    ollama::validate_keep_alive(&keep_alive).map_err(AppError::Other)?;
    ollama::validate_embedding_model(&embedding_model).map_err(AppError::Other)?;
    let prefs = db::RuntimePrefs {
        vram_budget,
        keep_alive,
        embedding_model,
        shell_sandbox: if shell_sandbox { "on" } else { "off" }.into(),
    };
    db::set_runtime_prefs(&state.db.lock().unwrap(), &prefs)?;
    Ok(runtime_settings_view(&prefs))
}

#[tauri::command]
fn set_shell_sandbox(state: State<'_, AppState>, enabled: bool) -> AppResult<RuntimeSettings> {
    let conn = state.db.lock().unwrap();
    db::set_setting(
        &conn,
        db::SETTING_SHELL_SANDBOX,
        if enabled { "on" } else { "off" },
    )?;
    let prefs = db::runtime_prefs(&conn)?;
    Ok(runtime_settings_view(&prefs))
}

#[tauri::command]
async fn list_embedding_models(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    let base = {
        let conn = state.db.lock().unwrap();
        index::ollama_base_url(&conn).map_err(AppError::Other)?
    };
    ollama::Ollama::new(&base).embedding_models().await
}

#[tauri::command]
fn index_status(state: State<'_, AppState>, workspace: String) -> AppResult<index::IndexStatus> {
    let path = std::path::PathBuf::from(&workspace);
    let conn = state.db.lock().unwrap();
    let key = index::workspace_key(&path).map_err(AppError::Other)?;
    let model = db::get_setting(&conn, db::SETTING_EMBEDDING_MODEL)?.unwrap_or_default();
    index::status(&conn, &key, model.trim())
}

#[tauri::command]
async fn index_workspace(
    state: State<'_, AppState>,
    workspace: String,
) -> AppResult<index::IndexStatus> {
    let path = std::path::PathBuf::from(&workspace);
    let (base, saved) = {
        let conn = state.db.lock().unwrap();
        let base = index::ollama_base_url(&conn).map_err(AppError::Other)?;
        let saved = db::get_setting(&conn, db::SETTING_EMBEDDING_MODEL)?.unwrap_or_default();
        (base, saved)
    };
    let model = index::resolve_model(&saved, &base)
        .await
        .map_err(AppError::Other)?;
    if saved.trim().is_empty() {
        let conn = state.db.lock().unwrap();
        db::set_setting(&conn, db::SETTING_EMBEDDING_MODEL, &model)?;
    }
    let keep = {
        let conn = state.db.lock().unwrap();
        let raw = db::get_setting(&conn, db::SETTING_KEEP_ALIVE)
            .ok()
            .flatten();
        ollama::keep_alive_from_setting(raw.as_deref())
    };
    index::reindex(&state.db, &path, &base, &model, Some(&keep)).await
}

#[tauri::command]
async fn set_active_workspace(
    state: State<'_, AppState>,
    workspace: Option<String>,
) -> AppResult<()> {
    state.mcp.set_workspace_root(workspace).await;
    Ok(())
}

#[tauri::command]
fn list_backends(state: State<'_, AppState>) -> AppResult<Vec<backend::BackendConfig>> {
    backend::load(&state.db.lock().unwrap())
}

#[tauri::command]
fn save_backends(
    state: State<'_, AppState>,
    backends: Vec<backend::BackendConfig>,
) -> AppResult<()> {
    let mut seen = std::collections::HashSet::new();
    for b in &backends {
        if b.id.contains(backend::KEY_SEP) || b.id.is_empty() || !seen.insert(b.id.clone()) {
            return Err(AppError::Other(format!(
                "invalid or duplicate backend id `{}`",
                b.id
            )));
        }
    }
    backend::save(&state.db.lock().unwrap(), &backends)
}

#[tauri::command]
fn list_profiles(state: State<'_, AppState>) -> AppResult<Vec<profiles::Profile>> {
    profiles::list(&state.db.lock().unwrap())
}

#[tauri::command]
fn save_profile(
    state: State<'_, AppState>,
    profile: profiles::Profile,
) -> AppResult<profiles::Profile> {
    profiles::save(&state.db.lock().unwrap(), profile)
}

#[tauri::command]
fn delete_profile(state: State<'_, AppState>, id: String) -> AppResult<()> {
    profiles::delete(&state.db.lock().unwrap(), &id)
}

#[tauri::command]
fn set_conversation_profile(
    state: State<'_, AppState>,
    id: String,
    profile_id: Option<String>,
) -> AppResult<()> {
    profiles::set_for_conversation(&state.db.lock().unwrap(), &id, profile_id.as_deref())
}

#[tauri::command]
fn get_tool_mode(state: State<'_, AppState>, model: String) -> AppResult<agent::ToolMode> {
    agent::tool_mode(&state, &model)
}

#[tauri::command]
fn set_tool_mode(
    state: State<'_, AppState>,
    model: String,
    mode: agent::ToolMode,
) -> AppResult<()> {
    let value = serde_json::to_value(mode).unwrap();
    db::set_setting(
        &state.db.lock().unwrap(),
        &agent::tool_mode_key(&model),
        value.as_str().unwrap_or("auto"),
    )
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ModelPrefs {
    num_ctx: u32,
    temperature: Option<f32>,
    think: Option<bool>,
}

fn prefs_of(state: &AppState, model: &str) -> AppResult<ModelPrefs> {
    let conn = state.db.lock().unwrap();
    let parsed = context::parse_prefs(
        db::get_setting(&conn, &context::num_ctx_key(model))?.as_deref(),
        db::get_setting(&conn, &context::temperature_key(model))?.as_deref(),
        db::get_setting(&conn, &context::think_key(model))?.as_deref(),
    );
    Ok(ModelPrefs {
        num_ctx: parsed.num_ctx,
        temperature: parsed.temperature,
        think: parsed.think,
    })
}

#[tauri::command]
fn get_model_prefs(state: State<'_, AppState>, model: String) -> AppResult<ModelPrefs> {
    prefs_of(&state, &model)
}

/// `pref` is `numCtx`, `temperature`, or `think`. `value` null clears it back to the model default.
#[tauri::command]
fn set_model_pref(
    state: State<'_, AppState>,
    model: String,
    pref: String,
    value: Option<String>,
) -> AppResult<ModelPrefs> {
    let key = match pref.as_str() {
        "numCtx" => context::num_ctx_key(&model),
        "temperature" => context::temperature_key(&model),
        "think" => context::think_key(&model),
        other => return Err(AppError::Other(format!("unknown model setting `{other}`"))),
    };
    if let Some(value) = value.as_deref() {
        if pref == "numCtx" {
            let n: u32 = value
                .parse()
                .map_err(|_| AppError::Other("context window must be a number".into()))?;
            if !(512..=131_072).contains(&n) {
                return Err(AppError::Other(
                    "context window must be between 512 and 131072".into(),
                ));
            }
        } else if pref == "temperature" {
            let t: f32 = value
                .parse()
                .map_err(|_| AppError::Other("temperature must be a number".into()))?;
            if !(0.0..=2.0).contains(&t) {
                return Err(AppError::Other(
                    "temperature must be between 0 and 2".into(),
                ));
            }
        } else if value != "on" && value != "off" {
            return Err(AppError::Other("thinking must be on or off".into()));
        }
        db::set_setting(&state.db.lock().unwrap(), &key, value)?;
    } else {
        db::delete_setting(&state.db.lock().unwrap(), &key)?;
    }
    prefs_of(&state, &model)
}

#[tauri::command]
fn list_conversations(state: State<'_, AppState>) -> AppResult<Vec<Conversation>> {
    db::list_conversations(&state.db.lock().unwrap())
}

#[tauri::command]
fn create_conversation(
    state: State<'_, AppState>,
    model: Option<String>,
    workspace: Option<String>,
) -> AppResult<Conversation> {
    db::create_conversation(&state.db.lock().unwrap(), model, workspace)
}

/// Creates one chat per model, linked as a comparison, so the same prompt can
/// be sent to each and the replies watched side by side.
#[tauri::command]
fn create_comparison(
    state: State<'_, AppState>,
    models: Vec<String>,
    workspace: Option<String>,
    profile_id: Option<String>,
) -> AppResult<Vec<Conversation>> {
    if models.len() < 2 {
        return Err(AppError::Other(
            "pick at least two models to compare".into(),
        ));
    }
    let group = uuid::Uuid::new_v4().to_string();
    let conn = state.db.lock().unwrap();
    let mut out = Vec::new();
    for m in models {
        let mut c = db::create_conversation(&conn, Some(m), workspace.clone())?;
        db::set_compare_group(&conn, &c.id, &group)?;
        profiles::set_for_conversation(&conn, &c.id, profile_id.as_deref())?;
        c.compare_group = Some(group.clone());
        c.profile_id = profile_id.clone();
        out.push(c);
    }
    Ok(out)
}

#[tauri::command]
fn rename_conversation(state: State<'_, AppState>, id: String, title: String) -> AppResult<()> {
    db::rename_conversation(&state.db.lock().unwrap(), &id, &title)
}

#[tauri::command]
fn delete_conversation(state: State<'_, AppState>, id: String) -> AppResult<()> {
    db::delete_conversation(&state.db.lock().unwrap(), &id)
}

#[tauri::command]
fn set_workspace(
    state: State<'_, AppState>,
    id: String,
    workspace: Option<String>,
) -> AppResult<()> {
    db::set_workspace(&state.db.lock().unwrap(), &id, workspace.as_deref())
}

#[tauri::command]
fn list_turn_edits(
    state: State<'_, AppState>,
    conversation_id: String,
) -> AppResult<Vec<checkpoint::TurnEdit>> {
    checkpoint::list_turns(&state.db.lock().unwrap(), &conversation_id)
}

/// Restores every file the turn changed to the bytes snapshotted before the edit.
#[tauri::command]
fn revert_turn(
    state: State<'_, AppState>,
    conversation_id: String,
    message_id: String,
) -> AppResult<checkpoint::RevertReport> {
    checkpoint::revert_turn(&state.db.lock().unwrap(), &conversation_id, &message_id)
}

#[tauri::command]
fn list_messages(state: State<'_, AppState>, conversation_id: String) -> AppResult<Vec<Message>> {
    db::list_messages(&state.db.lock().unwrap(), &conversation_id)
}

#[tauri::command]
fn cancel_generation(state: State<'_, AppState>, conversation_id: String) {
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
}

#[tauri::command]
fn respond_tool_call(state: State<'_, AppState>, call_id: String, decision: Decision) {
    if let Some(p) = state.pending.lock().unwrap().remove(&call_id) {
        let _ = p.tx.send(decision);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ToolSetting {
    name: String,
    description: String,
    risk: String,
    /// "Built-in" or the MCP server's name.
    source: String,
    permission: Permission,
}

#[tauri::command]
async fn list_tool_settings(state: State<'_, AppState>) -> AppResult<Vec<ToolSetting>> {
    let shell = {
        let conn = state.db.lock().unwrap();
        let raw = db::get_setting(&conn, db::SETTING_SHELL_SANDBOX)
            .ok()
            .flatten();
        tools::ShellPolicy::from_setting(raw.as_deref())
    };
    let mut out = Vec::new();
    for spec in tools::specs() {
        out.push(ToolSetting {
            name: spec.name.into(),
            description: spec.description.into(),
            risk: if spec.name == "run_shell" {
                shell.risk()
            } else {
                spec.risk.into()
            },
            source: "Built-in".into(),
            permission: agent::permission_for(&state, spec.name)?,
        });
    }
    for t in state.mcp.tools().await {
        out.push(ToolSetting {
            permission: agent::permission_for(&state, &t.exposed_name)?,
            risk: if t.description.is_empty() {
                format!("Runs `{}` on the {} server.", t.tool_name, t.server_name)
            } else {
                t.description.clone()
            },
            name: t.exposed_name,
            description: t.description,
            source: t.server_name,
        });
    }
    Ok(out)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct McpServerView {
    #[serde(flatten)]
    config: mcp::ServerConfig,
    status: mcp::ServerStatus,
    stderr: Vec<String>,
    has_auth_token: bool,
}

#[tauri::command]
fn list_mcp_servers(state: State<'_, AppState>) -> AppResult<Vec<McpServerView>> {
    let configs = db::list_mcp_servers(&state.db.lock().unwrap())?;
    Ok(configs
        .into_iter()
        .map(|config| {
            let status = state.mcp.status(&config.id);
            let stderr = state.mcp.recent_stderr(&config.id);
            let has_auth_token = config.has_auth_token();
            McpServerView {
                config,
                status,
                stderr,
                has_auth_token,
            }
        })
        .collect())
}

/// Saves new servers and starts the enabled ones. A server that fails to start
/// shows that in its status instead of failing the save.
async fn add_servers(state: &AppState, servers: Vec<mcp::ServerConfig>) -> AppResult<()> {
    {
        let conn = state.db.lock().unwrap();
        for s in &servers {
            db::insert_mcp_server(&conn, s)?;
        }
    }
    for s in servers.iter().filter(|s| s.enabled) {
        let _ = state.mcp.start(s).await;
    }
    Ok(())
}

#[tauri::command]
async fn add_mcp_server(
    state: State<'_, AppState>,
    name: String,
    command_line: Option<String>,
    env: Option<HashMap<String, String>>,
    url: Option<String>,
    headers: Option<HashMap<String, String>>,
    auth_token: Option<String>,
) -> AppResult<()> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::Other("enter a name".into()));
    }
    let url = url.and_then(|u| {
        let t = u.trim().to_string();
        (!t.is_empty()).then_some(t)
    });
    let (headers, imported) = mcp::split_imported_headers(headers.unwrap_or_default());
    let auth_token = auth_token
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .or(imported);
    let (command, args) = if let Some(url) = &url {
        mcp::http_transport_config(url, &headers, auth_token.as_deref())
            .map_err(AppError::Other)?;
        (String::new(), Vec::new())
    } else {
        let mut parts = mcp::split_command_line(&command_line.unwrap_or_default()).into_iter();
        let command = parts
            .next()
            .ok_or_else(|| AppError::Other("enter a command to run, or a server url".into()))?;
        (command, parts.collect())
    };
    let cfg = mcp::ServerConfig {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        command,
        args,
        env: env.unwrap_or_default(),
        enabled: true,
        url,
        headers,
        auth_token,
    };
    add_servers(&state, vec![cfg]).await
}

#[tauri::command]
async fn import_mcp_servers(state: State<'_, AppState>, json: String) -> AppResult<usize> {
    let servers = mcp::parse_import(&json)?;
    let n = servers.len();
    add_servers(&state, servers).await?;
    Ok(n)
}

fn find_server(state: &AppState, id: &str) -> AppResult<mcp::ServerConfig> {
    db::list_mcp_servers(&state.db.lock().unwrap())?
        .into_iter()
        .find(|s| s.id == id)
        .ok_or_else(|| AppError::Other("no such MCP server".into()))
}

#[tauri::command]
async fn set_mcp_server_enabled(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> AppResult<()> {
    db::set_mcp_enabled(&state.db.lock().unwrap(), &id, enabled)?;
    if enabled {
        let cfg = find_server(&state, &id)?;
        let _ = state.mcp.start(&cfg).await;
    } else {
        state.mcp.stop(&id).await;
    }
    Ok(())
}

#[tauri::command]
async fn restart_mcp_server(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let cfg = find_server(&state, &id)?;
    let _ = state.mcp.start(&cfg).await;
    Ok(())
}

#[tauri::command]
async fn remove_mcp_server(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.mcp.stop(&id).await;
    db::delete_mcp_server(&state.db.lock().unwrap(), &id)
}

#[tauri::command]
fn set_tool_permission(
    state: State<'_, AppState>,
    name: String,
    permission: Permission,
) -> AppResult<()> {
    let value = serde_json::to_value(permission).unwrap();
    let conn = state.db.lock().unwrap();
    db::set_setting(
        &conn,
        &agent::permission_key(&name),
        value.as_str().unwrap_or("ask"),
    )
}

#[tauri::command]
fn set_conversation_review(
    state: State<'_, AppState>,
    id: String,
    mode: Option<bool>,
) -> AppResult<()> {
    let conn = state.db.lock().unwrap();
    db::set_review_edits(&conn, &id, mode)
}

#[tauri::command]
fn pending_changeset(
    state: State<'_, AppState>,
    conversation_id: String,
) -> AppResult<Option<changeset::ChangesetView>> {
    let conn = state.db.lock().unwrap();
    changeset::pending_for(&conn, &conversation_id)
}

/// Applies or rejects a pending changeset. When the agent loop is waiting, the
/// decision is handed to it and this returns `None` (the loop emits the result).
/// Otherwise the changeset is resolved here, verify runs once if anything was
/// written, and rejection notes are saved for the next turn.
#[tauri::command]
async fn respond_changeset(
    state: State<'_, AppState>,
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
        agent::save_rejection_feedback(&state, &conv, &feedback)?;
    }
    let conn = state.db.lock().unwrap();
    Ok(Some(changeset::load(&conn, &changeset_id)?))
}

#[tauri::command]
fn revert_changeset(state: State<'_, AppState>, id: String) -> AppResult<String> {
    let conn = state.db.lock().unwrap();
    changeset::revert(&conn, &id)
}

#[tauri::command]
async fn start_bakeoff(
    state: State<'_, AppState>,
    prompt: String,
    workspace: String,
    profile_id: Option<String>,
    models: Vec<String>,
    use_tools: bool,
    on_event: Channel<bakeoff::BakeoffEvent>,
) -> AppResult<bakeoff::BakeoffDetail> {
    bakeoff::execute(
        &state,
        bakeoff::Spec {
            prompt,
            workspace: std::path::PathBuf::from(workspace),
            profile_id,
            models,
            use_tools,
        },
        &on_event,
    )
    .await
}

#[tauri::command]
fn list_bakeoffs(state: State<'_, AppState>) -> AppResult<Vec<bakeoff::BakeoffDetail>> {
    let conn = state.db.lock().unwrap();
    bakeoff::list_summaries(&conn)
}

#[tauri::command]
fn get_bakeoff(state: State<'_, AppState>, id: String) -> AppResult<bakeoff::BakeoffDetail> {
    let conn = state.db.lock().unwrap();
    bakeoff::load(&conn, &id)
}

#[tauri::command]
fn stage_bakeoff_winner(
    state: State<'_, AppState>,
    run_id: String,
) -> AppResult<changeset::ChangesetView> {
    let conn = state.db.lock().unwrap();
    bakeoff::stage_winner(&conn, &run_id)
}

/// Saves the user's message and runs the agent loop, streaming progress over `on_event`.
#[tauri::command]
async fn send_message(
    state: State<'_, AppState>,
    conversation_id: String,
    model: String,
    content: String,
    use_tools: bool,
    on_event: Channel<ChatEvent>,
) -> AppResult<()> {
    agent::run(
        &state,
        agent::RunArgs {
            conversation_id,
            model,
            content,
            use_tools,
        },
        &on_event,
    )
    .await
}

pub(crate) fn title_from(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().take(8).collect();
    let mut t = words.join(" ");
    if t.chars().count() > 60 {
        t = t.chars().take(60).collect::<String>() + "…";
    }
    if t.is_empty() { "New chat".into() } else { t }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            menu::install(app.handle())?;
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let conn = db::open(&dir.join("openharness.db"))?;
            app.manage(AppState {
                db: Mutex::new(conn),
                http: reqwest::Client::builder()
                    .user_agent(concat!("OpenHarness/", env!("CARGO_PKG_VERSION")))
                    .build()?,
                running: Mutex::new(HashMap::new()),
                pending: Mutex::new(HashMap::new()),
                reviews: Mutex::new(HashMap::new()),
                mcp: mcp::McpManager::default(),
            });
            // Start enabled MCP servers in the background so the window opens right away.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                let servers = db::list_mcp_servers(&state.db.lock().unwrap()).unwrap_or_default();
                for s in servers.into_iter().filter(|s| s.enabled) {
                    let _ = state.mcp.start(&s).await;
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_models,
            get_runtime_settings,
            set_runtime_settings,
            set_shell_sandbox,
            list_embedding_models,
            index_status,
            index_workspace,
            set_active_workspace,
            list_backends,
            save_backends,
            get_tool_mode,
            set_tool_mode,
            get_model_prefs,
            set_model_pref,
            list_profiles,
            save_profile,
            delete_profile,
            set_conversation_profile,
            list_conversations,
            create_conversation,
            create_comparison,
            rename_conversation,
            delete_conversation,
            set_workspace,
            list_turn_edits,
            revert_turn,
            list_messages,
            send_message,
            cancel_generation,
            respond_tool_call,
            set_conversation_review,
            pending_changeset,
            respond_changeset,
            revert_changeset,
            start_bakeoff,
            list_bakeoffs,
            get_bakeoff,
            stage_bakeoff_winner,
            list_tool_settings,
            set_tool_permission,
            list_mcp_servers,
            add_mcp_server,
            import_mcp_servers,
            set_mcp_server_enabled,
            restart_mcp_server,
            remove_mcp_server,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::title_from;

    #[test]
    fn titles() {
        assert_eq!(title_from("  "), "New chat");
        assert_eq!(
            title_from("one two three four five six seven eight nine"),
            "one two three four five six seven eight"
        );
    }
}
