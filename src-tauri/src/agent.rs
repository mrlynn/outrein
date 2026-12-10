//! The agent loop: stream a reply, run any tools the model asks for (after the
//! user approves them where required), feed the results back, and repeat until
//! the model answers without calling a tool.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::ipc::Channel;
use tokio::sync::oneshot;

use crate::AppState;
use crate::backend;
use crate::db::{self, Message, MessageExtras, StoredToolCall};
use crate::error::{AppError, AppResult};
use crate::ollama::{ChatMessage, ToolCall, ToolCallFunction};
use crate::prompt_tools;
use crate::tools::{self, Permission};

/// Stops a model that keeps calling tools without ever answering.
const MAX_STEPS: usize = 12;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
pub enum ChatEvent {
    #[serde(rename_all = "camelCase")]
    Started { user_message: Message },
    /// A chunk of the assistant's text for the turn in progress.
    Delta { text: String },
    /// An assistant turn is complete and saved (it may carry tool calls).
    Assistant { message: Message },
    /// A tool call is waiting for the user to approve or deny it.
    #[serde(rename_all = "camelCase")]
    ApprovalNeeded { call_id: String },
    /// A tool call finished (or was denied) and its result is saved.
    ToolResult { message: Message },
    /// Something the user should know that isn't an error.
    Notice { text: String },
    #[serde(rename_all = "camelCase")]
    Finished {
        tokens_per_second: Option<f64>,
        cancelled: bool,
    },
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Decision {
    Approve,
    /// Approve and set this tool to Allow from now on.
    AlwaysAllow,
    Deny,
}

pub struct Pending {
    pub conversation_id: String,
    pub tx: oneshot::Sender<Decision>,
}

/// How a model is asked to call tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolMode {
    /// Try the API's native tool calling; switch to Prompt if the model can't.
    Auto,
    Native,
    /// Describe tools in the system prompt and parse `<tool_call>` blocks.
    Prompt,
}

pub fn tool_mode_key(model_key: &str) -> String {
    format!("tool_mode.{model_key}")
}

pub fn tool_mode(state: &AppState, model_key: &str) -> AppResult<ToolMode> {
    let conn = state.db.lock().unwrap();
    Ok(db::get_setting(&conn, &tool_mode_key(model_key))?
        .and_then(|v| serde_json::from_value(Value::String(v)).ok())
        .unwrap_or(ToolMode::Auto))
}

pub fn permission_key(tool: &str) -> String {
    format!("tool_permission.{tool}")
}

pub fn permission_for(state: &AppState, tool: &str) -> AppResult<Permission> {
    let conn = state.db.lock().unwrap();
    Ok(db::get_setting(&conn, &permission_key(tool))?
        .and_then(|v| serde_json::from_value(Value::String(v)).ok())
        .unwrap_or_else(|| tools::default_permission(tool)))
}

fn send(ch: &Channel<ChatEvent>, ev: ChatEvent) -> AppResult<()> {
    ch.send(ev)
        .map_err(|e| AppError::Other(format!("UI channel closed: {e}")))
}

fn system_prompt(workspace: Option<&str>) -> String {
    let ws = match workspace {
        Some(w) => format!("The user's workspace folder is `{w}`. File paths in tool calls are relative to it."),
        None => "No workspace folder is set, so file and shell tools will fail. If the user wants file work, ask them to choose a workspace folder.".into(),
    };
    format!(
        "You are OpenHarness, an agent running locally on the user's Mac. \
         You can call tools to inspect and change files, run shell commands and fetch web pages. \
         {ws} Prefer reading before writing. When a task is done, reply with a short summary of what you did. \
         The user may deny a tool call; if so, don't retry the same call, explain or ask instead."
    )
}

/// Converts saved messages into what Ollama expects.
fn to_wire(messages: &[Message]) -> Vec<ChatMessage> {
    messages
        .iter()
        .map(|m| ChatMessage {
            role: m.role.clone(),
            content: m.content.clone(),
            tool_calls: m.tool_calls.as_ref().map(|calls| {
                calls
                    .iter()
                    .map(|c| ToolCall {
                        id: Some(c.id.clone()),
                        function: ToolCallFunction {
                            name: c.name.clone(),
                            arguments: c.arguments.clone(),
                        },
                    })
                    .collect()
            }),
            tool_name: m.tool_name.clone(),
            tool_call_id: m.tool_call_id.clone(),
        })
        .collect()
}

pub struct RunArgs {
    pub conversation_id: String,
    pub model: String,
    pub content: String,
    pub use_tools: bool,
}

pub async fn run(state: &AppState, args: RunArgs, on_event: &Channel<ChatEvent>) -> AppResult<()> {
    let RunArgs {
        conversation_id: conv,
        model,
        content,
        use_tools,
    } = args;

    let (user_message, workspace, profile) = {
        let conn = state.db.lock().unwrap();
        let is_first = db::list_messages(&conn, &conv)?.is_empty();
        let m = db::insert_message(&conn, &conv, "user", &content, None)?;
        db::touch_conversation(&conn, &conv, &model)?;
        if is_first {
            db::rename_conversation(&conn, &conv, &crate::title_from(&content))?;
        }
        (
            m,
            db::get_workspace(&conn, &conv)?,
            crate::profiles::for_conversation(&conn, &conv)?,
        )
    };
    send(on_event, ChatEvent::Started { user_message })?;

    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    state
        .running
        .lock()
        .unwrap()
        .insert(conv.clone(), cancel.clone());
    let (client, model_name) = state.client_for(&model)?;
    let mut tool_defs = tools::ollama_tool_defs();
    tool_defs.extend(state.mcp.tools().await.iter().map(crate::mcp::tool_def));
    if let Some(p) = &profile {
        tool_defs.retain(|d| d["function"]["name"].as_str().is_some_and(|n| p.allows(n)));
    }
    let profile_prompt = profile
        .as_ref()
        .map(|p| p.system_prompt.trim().to_string())
        .filter(|p| !p.is_empty());
    let ws_path = workspace.as_ref().map(PathBuf::from);
    let mode = tool_mode(state, &model)?;
    let mut prompt_mode = use_tools && mode == ToolMode::Prompt;
    let mut tps = None;

    let result: AppResult<()> = async {
        for step in 0..MAX_STEPS {
            let history = {
                let conn = state.db.lock().unwrap();
                db::list_messages(&conn, &conv)?
            };
            let mut wire = Vec::with_capacity(history.len() + 1);
            if use_tools {
                let mut sys = system_prompt(workspace.as_deref());
                if let Some(pp) = &profile_prompt {
                    sys.push_str("\n\n");
                    sys.push_str(pp);
                }
                if prompt_mode {
                    sys.push_str(&prompt_tools::instructions(&tool_defs));
                }
                wire.push(ChatMessage::text("system", sys));
            } else if let Some(pp) = &profile_prompt {
                wire.push(ChatMessage::text("system", pp.clone()));
            }
            if prompt_mode {
                wire.extend(prompt_tools::to_plain_history(to_wire(&history)));
            } else {
                wire.extend(to_wire(&history));
            }
            let native_tools = (use_tools && !prompt_mode).then_some(tool_defs.as_slice());

            let mut text = String::new();
            let mut shown = 0usize;
            let mut calls: Vec<ToolCall> = Vec::new();
            let stream = client
                .chat_stream(&model_name, &wire, native_tools, |chunk| {
                    if cancel.load(Ordering::SeqCst) {
                        return Err(AppError::Other("cancelled".into()));
                    }
                    if let Some(m) = chunk.message {
                        if !m.content.is_empty() {
                            text.push_str(&m.content);
                            // In prompt mode, hold back anything that may be a <tool_call> block.
                            let upto = if prompt_mode { prompt_tools::visible_len(&text) } else { text.len() };
                            if upto > shown {
                                send(on_event, ChatEvent::Delta { text: text[shown..upto].to_string() })?;
                                shown = upto;
                            }
                        }
                        if let Some(c) = m.tool_calls {
                            calls.extend(c);
                        }
                    }
                    if let (Some(n), Some(ns)) = (chunk.eval_count, chunk.eval_duration)
                        && ns > 0
                    {
                        tps = Some(n as f64 / (ns as f64 / 1e9));
                    }
                    Ok(())
                })
                .await;

            if let Err(e) = stream {
                if mode == ToolMode::Auto
                    && native_tools.is_some()
                    && step == 0 && text.is_empty() && backend::is_tools_unsupported(&e) {
                    prompt_mode = true;
                    {
                        let conn = state.db.lock().unwrap();
                        db::set_setting(&conn, &tool_mode_key(&model), "prompt")?;
                    }
                    send(
                        on_event,
                        ChatEvent::Notice {
                            text: format!(
                                "{model_name} has no native tool calling, so OpenHarness switched it to prompt-based tool calling. You can change this next to the Tools switch."
                            ),
                        },
                    )?;
                    continue;
                }
                // Save whatever streamed before a cancel so it isn't lost.
                if cancel.load(Ordering::SeqCst) && !text.is_empty() {
                    let visible = if prompt_mode { prompt_tools::parse(&text).0 } else { text.clone() };
                    let conn = state.db.lock().unwrap();
                    let message = db::insert_message(&conn, &conv, "assistant", &visible, Some(&model))?;
                    drop(conn);
                    send(on_event, ChatEvent::Assistant { message })?;
                }
                return Err(e);
            }

            if prompt_mode {
                let (visible, parsed) = prompt_tools::parse(&text);
                text = visible;
                calls.extend(parsed);
            }

            let stored: Vec<StoredToolCall> = calls
                .iter()
                .map(|c| StoredToolCall {
                    id: uuid::Uuid::new_v4().to_string(),
                    name: c.function.name.clone(),
                    arguments: c.function.arguments.clone(),
                })
                .collect();
            let message = {
                let conn = state.db.lock().unwrap();
                db::insert_message_with(
                    &conn,
                    &conv,
                    "assistant",
                    &text,
                    Some(&model),
                    MessageExtras {
                        tool_calls: (!stored.is_empty()).then(|| stored.clone()),
                        ..Default::default()
                    },
                )?
            };
            send(on_event, ChatEvent::Assistant { message })?;

            if stored.is_empty() {
                return Ok(());
            }

            for call in stored {
                let (ok, output) = run_one(state, &conv, &call, ws_path.as_deref(), profile.as_ref(), on_event, &cancel).await?;
                let message = {
                    let conn = state.db.lock().unwrap();
                    db::insert_message_with(
                        &conn,
                        &conv,
                        "tool",
                        &output,
                        None,
                        MessageExtras {
                            tool_call_id: Some(call.id.clone()),
                            tool_name: Some(call.name.clone()),
                            tool_ok: Some(ok),
                            ..Default::default()
                        },
                    )?
                };
                send(on_event, ChatEvent::ToolResult { message })?;
                if cancel.load(Ordering::SeqCst) {
                    return Err(AppError::Other("cancelled".into()));
                }
            }
        }
        send(
            on_event,
            ChatEvent::Notice {
                text: format!("Stopped after {MAX_STEPS} tool steps without a final answer."),
            },
        )
    }
    .await;

    state.running.lock().unwrap().remove(&conv);
    state
        .pending
        .lock()
        .unwrap()
        .retain(|_, p| p.conversation_id != conv);
    let cancelled = cancel.load(Ordering::SeqCst);
    match result {
        Err(e) if !cancelled => Err(e),
        _ => send(
            on_event,
            ChatEvent::Finished {
                tokens_per_second: tps,
                cancelled,
            },
        ),
    }
}

/// Checks permission, waits for approval if needed, and runs one tool call.
async fn run_one(
    state: &AppState,
    conv: &str,
    call: &StoredToolCall,
    workspace: Option<&std::path::Path>,
    profile: Option<&crate::profiles::Profile>,
    on_event: &Channel<ChatEvent>,
    cancel: &std::sync::atomic::AtomicBool,
) -> AppResult<(bool, String)> {
    if let Some(p) = profile
        && !p.allows(&call.name)
    {
        return Ok((
            false,
            format!(
                "Error: `{}` is not enabled in the `{}` profile.",
                call.name, p.name
            ),
        ));
    }
    let builtin = tools::specs().iter().any(|s| s.name == call.name);
    let mcp_tool = if builtin {
        None
    } else {
        state.mcp.find(&call.name).await
    };
    if !builtin && mcp_tool.is_none() {
        return Ok((
            false,
            format!("Error: there is no tool named `{}`.", call.name),
        ));
    }
    match permission_for(state, &call.name)? {
        Permission::Deny => {
            return Ok((
                false,
                format!(
                    "The user has blocked the `{}` tool. Do not call it again.",
                    call.name
                ),
            ));
        }
        Permission::Allow => {}
        Permission::Ask => {
            let (tx, rx) = oneshot::channel();
            state.pending.lock().unwrap().insert(
                call.id.clone(),
                Pending {
                    conversation_id: conv.into(),
                    tx,
                },
            );
            send(
                on_event,
                ChatEvent::ApprovalNeeded {
                    call_id: call.id.clone(),
                },
            )?;
            let decision = rx.await.unwrap_or(Decision::Deny);
            match decision {
                Decision::Deny => {
                    let msg = if cancel.load(Ordering::SeqCst) {
                        "The user stopped the run before this tool call was approved."
                    } else {
                        "The user denied this tool call."
                    };
                    return Ok((false, msg.into()));
                }
                Decision::AlwaysAllow => {
                    let conn = state.db.lock().unwrap();
                    db::set_setting(&conn, &permission_key(&call.name), "allow")?;
                }
                Decision::Approve => {}
            }
        }
    }
    if let Some(t) = mcp_tool {
        return Ok(state.mcp.call(&t, &call.arguments).await);
    }
    let out = tools::execute(&call.name, &call.arguments, workspace, &state.http).await;
    Ok((out.ok, out.content))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_format_keeps_tool_fields() {
        let m = Message {
            id: "1".into(),
            conversation_id: "c".into(),
            role: "assistant".into(),
            content: "".into(),
            model: None,
            created_at: "".into(),
            tool_calls: Some(vec![StoredToolCall {
                id: "x".into(),
                name: "list_dir".into(),
                arguments: serde_json::json!({"path": "."}),
            }]),
            tool_call_id: None,
            tool_name: None,
            tool_ok: None,
        };
        let w = to_wire(&[m]);
        let v = serde_json::to_value(&w[0]).unwrap();
        assert_eq!(v["tool_calls"][0]["function"]["name"], "list_dir");
        assert!(v["tool_calls"][0].get("id").is_none());
    }

    #[test]
    fn decision_parses_from_ui() {
        let d: Decision = serde_json::from_str("\"alwaysAllow\"").unwrap();
        assert!(matches!(d, Decision::AlwaysAllow));
    }

    #[test]
    fn prompt_mentions_workspace() {
        assert!(system_prompt(Some("/Users/me/proj")).contains("/Users/me/proj"));
        assert!(system_prompt(None).contains("No workspace"));
    }

    // ---- End-to-end loop against a fake Ollama ----

    use std::collections::HashMap;
    use std::sync::Mutex;
    use tauri::ipc::InvokeResponseBody;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Serves one canned NDJSON body per request, in order, and records request bodies.
    async fn fake_ollama(bodies: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen2 = seen.clone();
        tokio::spawn(async move {
            for body in bodies {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 8192];
                // Read headers, then Content-Length bytes of body.
                loop {
                    let n = sock.read(&mut chunk).await.unwrap();
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf).to_string();
                    if let Some(h) = text.find("\r\n\r\n") {
                        let len = text[..h]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if buf.len() >= h + 4 + len {
                            seen2.lock().unwrap().push(
                                String::from_utf8_lossy(&buf[h + 4..h + 4 + len]).to_string(),
                            );
                            break;
                        }
                    }
                    if n == 0 {
                        break;
                    }
                }
                // A body starting with a status code is sent as an error response.
                let (status, body) = match body.split_once(' ') {
                    Some((code, rest)) if code.len() == 3 && code.parse::<u16>().is_ok() => {
                        (format!("{code} Error"), rest.to_string())
                    }
                    _ => ("200 OK".to_string(), body),
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
        });
        (format!("http://{addr}"), seen)
    }

    fn state_for(url: &str) -> AppState {
        let conn = db::open_in_memory().unwrap();
        db::set_setting(&conn, "ollama_base_url", url).unwrap();
        AppState {
            db: std::sync::Mutex::new(conn),
            http: reqwest::Client::new(),
            running: std::sync::Mutex::new(HashMap::new()),
            pending: std::sync::Mutex::new(HashMap::new()),
            mcp: crate::mcp::McpManager::default(),
        }
    }

    fn recording_channel() -> (Channel<ChatEvent>, Arc<Mutex<Vec<Value>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let ev2 = events.clone();
        let ch = Channel::new(move |body| {
            if let InvokeResponseBody::Json(s) = body {
                ev2.lock().unwrap().push(serde_json::from_str(&s).unwrap());
            }
            Ok(())
        });
        (ch, events)
    }

    fn workspace_with(file: &str, text: &str) -> String {
        let d = std::env::temp_dir().join(format!("oh-agent-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(file), text).unwrap();
        d.to_string_lossy().into_owned()
    }

    #[tokio::test]
    async fn runs_allowed_tool_and_feeds_result_back() {
        let (url, seen) = fake_ollama(vec![
            "{\"message\":{\"role\":\"assistant\",\"content\":\"\",\"tool_calls\":[{\"function\":{\"name\":\"read_file\",\"arguments\":{\"path\":\"a.txt\"}}}]},\"done\":true}\n".into(),
            "{\"message\":{\"role\":\"assistant\",\"content\":\"It says secret-42.\"},\"done\":false}\n{\"done\":true,\"eval_count\":4,\"eval_duration\":1000000000}\n".into(),
        ])
        .await;
        let state = state_for(&url);
        let ws = workspace_with("a.txt", "secret-42");
        let conv = {
            let conn = state.db.lock().unwrap();
            db::create_conversation(&conn, None, Some(ws)).unwrap()
        };
        let (ch, events) = recording_channel();
        run(
            &state,
            RunArgs {
                conversation_id: conv.id.clone(),
                model: "m".into(),
                content: "what's in a.txt?".into(),
                use_tools: true,
            },
            &ch,
        )
        .await
        .unwrap();

        let msgs = db::list_messages(&state.db.lock().unwrap(), &conv.id).unwrap();
        let roles: Vec<&str> = msgs.iter().map(|m| m.role.as_str()).collect();
        assert_eq!(roles, ["user", "assistant", "tool", "assistant"]);
        assert_eq!(msgs[2].content, "secret-42");
        assert_eq!(
            msgs[2].tool_call_id.as_deref(),
            Some(msgs[1].tool_calls.as_ref().unwrap()[0].id.as_str())
        );
        assert_eq!(msgs[3].content, "It says secret-42.");

        let reqs = seen.lock().unwrap();
        assert!(reqs[0].contains("\"tools\""));
        assert!(reqs[0].contains("\"role\":\"system\""));
        assert!(reqs[1].contains("\"tool_name\":\"read_file\""));
        assert!(reqs[1].contains("secret-42"));

        let kinds: Vec<String> = events
            .lock()
            .unwrap()
            .iter()
            .map(|e| e["event"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(kinds.first().map(String::as_str), Some("started"));
        assert_eq!(kinds.last().map(String::as_str), Some("finished"));
        assert!(!kinds.contains(&"approvalNeeded".to_string()));
    }

    #[tokio::test]
    async fn asks_before_writing_and_respects_deny() {
        let (url, _) = fake_ollama(vec![
            "{\"message\":{\"role\":\"assistant\",\"content\":\"\",\"tool_calls\":[{\"function\":{\"name\":\"write_file\",\"arguments\":{\"path\":\"b.txt\",\"content\":\"x\"}}}]},\"done\":true}\n".into(),
            "{\"message\":{\"role\":\"assistant\",\"content\":\"OK, I won't.\"},\"done\":true}\n".into(),
        ])
        .await;
        let state = state_for(&url);
        let ws = workspace_with("a.txt", "");
        let conv = {
            let conn = state.db.lock().unwrap();
            db::create_conversation(&conn, None, Some(ws.clone())).unwrap()
        };
        let (ch, events) = recording_channel();
        let responder = async {
            loop {
                let id = events.lock().unwrap().iter().find_map(|e| {
                    (e["event"] == "approvalNeeded")
                        .then(|| e["data"]["callId"].as_str().unwrap().to_string())
                });
                if let Some(id) = id {
                    let p = state.pending.lock().unwrap().remove(&id).unwrap();
                    p.tx.send(Decision::Deny).unwrap();
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        };
        let (res, ()) = tokio::join!(
            run(
                &state,
                RunArgs {
                    conversation_id: conv.id.clone(),
                    model: "m".into(),
                    content: "write b".into(),
                    use_tools: true
                },
                &ch
            ),
            responder
        );
        res.unwrap();
        assert!(!std::path::Path::new(&ws).join("b.txt").exists());
        let msgs = db::list_messages(&state.db.lock().unwrap(), &conv.id).unwrap();
        assert_eq!(msgs[2].tool_ok, Some(false));
        assert!(msgs[2].content.contains("denied"));
        assert_eq!(msgs[3].content, "OK, I won't.");
    }

    #[tokio::test]
    async fn routes_calls_to_mcp_servers() {
        if std::process::Command::new("python3")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let (url, seen) = fake_ollama(vec![
            "{\"message\":{\"role\":\"assistant\",\"content\":\"\",\"tool_calls\":[{\"function\":{\"name\":\"demo__echo\",\"arguments\":{\"text\":\"ping\"}}}]},\"done\":true}\n".into(),
            "{\"message\":{\"role\":\"assistant\",\"content\":\"Done.\"},\"done\":true}\n".into(),
        ])
        .await;
        let state = state_for(&url);
        let script = std::env::temp_dir().join(format!("oh-mcp-{}.py", uuid::Uuid::new_v4()));
        std::fs::write(&script, crate::mcp::tests::FAKE_SERVER).unwrap();
        let cfg = crate::mcp::ServerConfig {
            id: "s".into(),
            name: "demo".into(),
            command: "python3".into(),
            args: vec![script.to_string_lossy().into()],
            env: Default::default(),
            enabled: true,
        };
        state.mcp.start(&cfg).await.unwrap();
        let conv = {
            let conn = state.db.lock().unwrap();
            db::set_setting(&conn, &permission_key("demo__echo"), "allow").unwrap();
            db::create_conversation(&conn, None, None).unwrap()
        };
        let (ch, _events) = recording_channel();
        run(
            &state,
            RunArgs {
                conversation_id: conv.id.clone(),
                model: "m".into(),
                content: "echo ping".into(),
                use_tools: true,
            },
            &ch,
        )
        .await
        .unwrap();
        assert!(seen.lock().unwrap()[0].contains("demo__echo"));
        let msgs = db::list_messages(&state.db.lock().unwrap(), &conv.id).unwrap();
        assert_eq!(msgs[2].content, "echo: ping");
        assert_eq!(msgs[2].tool_ok, Some(true));
    }

    #[tokio::test]
    async fn falls_back_to_prompt_tools_when_model_lacks_support() {
        let (url, seen) = fake_ollama(vec![
            "400 {\"error\":\"registry.ollama.ai/library/tiny:1b does not support tools\"}".into(),
            "{\"message\":{\"role\":\"assistant\",\"content\":\"Checking. <tool_call>{\\\"name\\\": \\\"read_file\\\", \\\"arguments\\\": {\\\"path\\\": \\\"a.txt\\\"}}</tool_call>\"},\"done\":true}\n".into(),
            "{\"message\":{\"role\":\"assistant\",\"content\":\"It says hello.\"},\"done\":true}\n".into(),
        ])
        .await;
        let state = state_for(&url);
        let ws = workspace_with("a.txt", "hello");
        let conv = {
            let conn = state.db.lock().unwrap();
            db::create_conversation(&conn, None, Some(ws)).unwrap()
        };
        let (ch, events) = recording_channel();
        run(
            &state,
            RunArgs {
                conversation_id: conv.id.clone(),
                model: "tiny:1b".into(),
                content: "read a.txt".into(),
                use_tools: true,
            },
            &ch,
        )
        .await
        .unwrap();

        assert_eq!(tool_mode(&state, "tiny:1b").unwrap(), ToolMode::Prompt);
        let reqs = seen.lock().unwrap();
        assert!(reqs[0].contains("\"tools\""));
        assert!(!reqs[1].contains("\"tools\""));
        assert!(reqs[1].contains("<tool_call>"));
        assert!(reqs[2].contains("<tool_result name=\\\"read_file\\\">"));

        let msgs = db::list_messages(&state.db.lock().unwrap(), &conv.id).unwrap();
        assert_eq!(msgs[1].content, "Checking.");
        assert_eq!(msgs[1].tool_calls.as_ref().unwrap()[0].name, "read_file");
        assert_eq!(msgs[2].content, "hello");
        assert_eq!(msgs[3].content, "It says hello.");

        // The raw <tool_call> block never reached the UI as streamed text.
        let streamed: String = events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e["event"] == "delta")
            .map(|e| e["data"]["text"].as_str().unwrap().to_string())
            .collect();
        assert!(!streamed.contains("<tool_call>"), "{streamed}");
        assert!(
            events
                .lock()
                .unwrap()
                .iter()
                .any(|e| e["event"] == "notice")
        );
    }

    #[tokio::test]
    async fn profile_limits_tools_and_adds_its_prompt() {
        let (url, seen) = fake_ollama(vec![
            "{\"message\":{\"role\":\"assistant\",\"content\":\"\",\"tool_calls\":[{\"function\":{\"name\":\"read_file\",\"arguments\":{\"path\":\"a.txt\"}}}]},\"done\":true}\n".into(),
            "{\"message\":{\"role\":\"assistant\",\"content\":\"Can't read it.\"},\"done\":true}\n".into(),
        ])
        .await;
        let state = state_for(&url);
        let ws = workspace_with("a.txt", "secret");
        let conv = {
            let conn = state.db.lock().unwrap();
            let p = crate::profiles::save(
                &conn,
                crate::profiles::Profile {
                    id: String::new(),
                    name: "Lister".into(),
                    system_prompt: "Only ever list folders.".into(),
                    model: None,
                    use_tools: true,
                    allowed_tools: Some(vec!["list_dir".into()]),
                },
            )
            .unwrap();
            let c = db::create_conversation(&conn, None, Some(ws)).unwrap();
            crate::profiles::set_for_conversation(&conn, &c.id, Some(&p.id)).unwrap();
            c
        };
        let (ch, _) = recording_channel();
        run(
            &state,
            RunArgs {
                conversation_id: conv.id.clone(),
                model: "m".into(),
                content: "read a.txt".into(),
                use_tools: true,
            },
            &ch,
        )
        .await
        .unwrap();
        let req: Value = serde_json::from_str(&seen.lock().unwrap()[0]).unwrap();
        let names: Vec<&str> = req["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["list_dir"]);
        assert!(
            req["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("Only ever list folders.")
        );
        let msgs = db::list_messages(&state.db.lock().unwrap(), &conv.id).unwrap();
        assert_eq!(msgs[2].tool_ok, Some(false));
        assert!(msgs[2].content.contains("not enabled"));
        assert!(!msgs[2].content.contains("secret"));
    }

    #[tokio::test]
    async fn two_runs_proceed_side_by_side() {
        let (url, _) = fake_ollama(vec![
            "{\"message\":{\"role\":\"assistant\",\"content\":\"answer\"},\"done\":true}\n".into(),
            "{\"message\":{\"role\":\"assistant\",\"content\":\"answer\"},\"done\":true}\n".into(),
        ])
        .await;
        let state = state_for(&url);
        let (a, b) = {
            let conn = state.db.lock().unwrap();
            (
                db::create_conversation(&conn, None, None).unwrap(),
                db::create_conversation(&conn, None, None).unwrap(),
            )
        };
        let (ch_a, _) = recording_channel();
        let (ch_b, _) = recording_channel();
        let args = |id: &str| RunArgs {
            conversation_id: id.into(),
            model: "m".into(),
            content: "same prompt".into(),
            use_tools: false,
        };
        let (ra, rb) = tokio::join!(
            run(&state, args(&a.id), &ch_a),
            run(&state, args(&b.id), &ch_b)
        );
        ra.unwrap();
        rb.unwrap();
        for c in [&a, &b] {
            let msgs = db::list_messages(&state.db.lock().unwrap(), &c.id).unwrap();
            assert_eq!(msgs.len(), 2);
            assert_eq!(msgs[1].content, "answer");
        }
        assert!(state.running.lock().unwrap().is_empty());
    }
}
