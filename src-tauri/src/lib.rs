mod agent;
mod db;
mod error;
mod ollama;
mod tools;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{Manager, State};

use agent::{ChatEvent, Decision, Pending};
use db::{Conversation, Message};
use error::AppResult;
use ollama::{ModelInfo, Ollama};
use tools::Permission;

const SETTING_OLLAMA_URL: &str = "ollama_base_url";

pub struct AppState {
    db: Mutex<Connection>,
    http: reqwest::Client,
    /// Cancel flags for in-flight runs, keyed by conversation id.
    running: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// Tool calls waiting for approval, keyed by call id.
    pending: Mutex<HashMap<String, Pending>>,
}

impl AppState {
    fn ollama(&self) -> AppResult<Ollama> {
        let url = {
            let conn = self.db.lock().unwrap();
            db::get_setting(&conn, SETTING_OLLAMA_URL)?
        };
        Ok(Ollama::new(
            url.unwrap_or_else(|| ollama::DEFAULT_BASE_URL.into()),
        ))
    }
}

#[tauri::command]
async fn list_models(state: State<'_, AppState>) -> AppResult<Vec<ModelInfo>> {
    state.ollama()?.list_models().await
}

#[tauri::command]
fn get_ollama_url(state: State<'_, AppState>) -> AppResult<String> {
    let conn = state.db.lock().unwrap();
    Ok(db::get_setting(&conn, SETTING_OLLAMA_URL)?
        .unwrap_or_else(|| ollama::DEFAULT_BASE_URL.into()))
}

#[tauri::command]
fn set_ollama_url(state: State<'_, AppState>, url: String) -> AppResult<()> {
    let conn = state.db.lock().unwrap();
    db::set_setting(&conn, SETTING_OLLAMA_URL, url.trim())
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
    #[serde(flatten)]
    spec: tools::ToolSpec,
    permission: Permission,
}

#[tauri::command]
fn list_tool_settings(state: State<'_, AppState>) -> AppResult<Vec<ToolSetting>> {
    tools::specs()
        .into_iter()
        .map(|spec| {
            let permission = agent::permission_for(&state, spec.name)?;
            Ok(ToolSetting { spec, permission })
        })
        .collect()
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
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_models,
            get_ollama_url,
            set_ollama_url,
            list_conversations,
            create_conversation,
            rename_conversation,
            delete_conversation,
            set_workspace,
            list_messages,
            send_message,
            cancel_generation,
            respond_tool_call,
            list_tool_settings,
            set_tool_permission,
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
