mod db;
mod error;
mod ollama;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{Manager, State};

use db::{Conversation, Message};
use error::{AppError, AppResult};
use ollama::{ChatMessage, ModelInfo, Ollama};

const SETTING_OLLAMA_URL: &str = "ollama_base_url";

pub struct AppState {
    db: Mutex<Connection>,
    /// Cancel flags for in-flight generations, keyed by conversation id.
    running: Mutex<HashMap<String, Arc<AtomicBool>>>,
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

/// Events streamed to the UI while a reply is generated.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
pub enum ChatEvent {
    #[serde(rename_all = "camelCase")]
    Started {
        user_message: Message,
    },
    Delta {
        text: String,
    },
    #[serde(rename_all = "camelCase")]
    Finished {
        assistant_message: Message,
        tokens_per_second: Option<f64>,
        cancelled: bool,
    },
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
) -> AppResult<Conversation> {
    db::create_conversation(&state.db.lock().unwrap(), model)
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
fn list_messages(state: State<'_, AppState>, conversation_id: String) -> AppResult<Vec<Message>> {
    db::list_messages(&state.db.lock().unwrap(), &conversation_id)
}

#[tauri::command]
fn cancel_generation(state: State<'_, AppState>, conversation_id: String) {
    if let Some(flag) = state.running.lock().unwrap().get(&conversation_id) {
        flag.store(true, Ordering::SeqCst);
    }
}

/// Saves the user's message, streams the model's reply over `on_event`,
/// and saves the reply (including a partial one if cancelled).
#[tauri::command]
async fn send_message(
    state: State<'_, AppState>,
    conversation_id: String,
    model: String,
    content: String,
    on_event: Channel<ChatEvent>,
) -> AppResult<()> {
    let (history, user_message, is_first) = {
        let conn = state.db.lock().unwrap();
        let before = db::list_messages(&conn, &conversation_id)?;
        let user_message = db::insert_message(&conn, &conversation_id, "user", &content, None)?;
        db::touch_conversation(&conn, &conversation_id, &model)?;
        let mut history: Vec<ChatMessage> = before
            .into_iter()
            .map(|m| ChatMessage {
                role: m.role,
                content: m.content,
            })
            .collect();
        let is_first = history.is_empty();
        history.push(ChatMessage {
            role: "user".into(),
            content: content.clone(),
        });
        (history, user_message, is_first)
    };
    if is_first {
        let conn = state.db.lock().unwrap();
        db::rename_conversation(&conn, &conversation_id, &title_from(&content))?;
    }
    send(&on_event, ChatEvent::Started { user_message })?;

    let cancel = Arc::new(AtomicBool::new(false));
    state
        .running
        .lock()
        .unwrap()
        .insert(conversation_id.clone(), cancel.clone());

    let mut reply = String::new();
    let mut tps = None;
    let result = state
        .ollama()?
        .chat_stream(&model, &history, |chunk| {
            if cancel.load(Ordering::SeqCst) {
                return Err(AppError::Other("cancelled".into()));
            }
            if let Some(m) = chunk.message
                && !m.content.is_empty()
            {
                reply.push_str(&m.content);
                send(&on_event, ChatEvent::Delta { text: m.content })?;
            }
            if let (Some(n), Some(ns)) = (chunk.eval_count, chunk.eval_duration)
                && ns > 0
            {
                tps = Some(n as f64 / (ns as f64 / 1e9));
            }
            Ok(())
        })
        .await;
    state.running.lock().unwrap().remove(&conversation_id);

    let cancelled = cancel.load(Ordering::SeqCst);
    if let Err(e) = result
        && !cancelled
    {
        return Err(e);
    }

    let assistant_message = {
        let conn = state.db.lock().unwrap();
        db::insert_message(&conn, &conversation_id, "assistant", &reply, Some(&model))?
    };
    send(
        &on_event,
        ChatEvent::Finished {
            assistant_message,
            tokens_per_second: tps,
            cancelled,
        },
    )
}

fn send(ch: &Channel<ChatEvent>, ev: ChatEvent) -> AppResult<()> {
    ch.send(ev)
        .map_err(|e| AppError::Other(format!("UI channel closed: {e}")))
}

fn title_from(text: &str) -> String {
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
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let conn = db::open(&dir.join("openharness.db"))?;
            app.manage(AppState {
                db: Mutex::new(conn),
                running: Mutex::new(HashMap::new()),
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
            list_messages,
            send_message,
            cancel_generation,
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
