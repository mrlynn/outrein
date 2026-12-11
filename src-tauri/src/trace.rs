//! A timeline of one harness run: what was sent, what came back, and how long
//! it took. New chats record this as they run. Older chats are rebuilt from
//! the saved transcript.

use std::time::Instant;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db::{self, Message};
use crate::error::{AppError, AppResult};
use crate::ollama::{ChatMessage, ToolCall};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceStep {
    pub kind: String,
    pub title: String,
    pub body: String,
    pub at_ms: u64,
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceView {
    pub id: String,
    pub conversation_id: Option<String>,
    pub source: String,
    pub title: String,
    pub model: Option<String>,
    pub created_at: String,
    pub steps: Vec<TraceStep>,
    /// `recorded` when the harness saved the exchange, `rebuilt` from messages.
    pub origin: String,
}

pub struct Builder {
    pub model: String,
    started: Instant,
    steps: Vec<TraceStep>,
}

impl Builder {
    pub fn new(model: &str) -> Self {
        Self {
            model: model.to_string(),
            started: Instant::now(),
            steps: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    pub fn has_kind(&self, kind: &str) -> bool {
        self.steps.iter().any(|s| s.kind == kind)
    }

    pub fn count_kind(&self, kind: &str) -> usize {
        self.steps.iter().filter(|s| s.kind == kind).count()
    }

    pub fn step(
        &mut self,
        kind: &str,
        title: impl Into<String>,
        body: impl Into<String>,
        duration_ms: Option<u64>,
    ) {
        self.steps.push(TraceStep {
            kind: kind.to_string(),
            title: title.into(),
            body: body.into(),
            at_ms: self.started.elapsed().as_millis() as u64,
            duration_ms,
        });
    }

    pub fn steps(&self) -> &[TraceStep] {
        &self.steps
    }
}

pub fn begin(state: &crate::AppState, conv: &str, model: &str) {
    state
        .trace_logs
        .lock()
        .unwrap()
        .insert(conv.to_string(), Builder::new(model));
}

pub fn record_request(
    state: &crate::AppState,
    conv: &str,
    messages: &[ChatMessage],
    tools: Option<&[Value]>,
    prompt_mode: bool,
) {
    let mut logs = state.trace_logs.lock().unwrap();
    let Some(builder) = logs.get_mut(conv) else {
        return;
    };
    if !builder.has_kind("system") {
        let system = messages
            .iter()
            .find(|m| m.role == "system")
            .map(|m| m.content.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "No system prompt on this turn.".into());
        builder.step("system", "System prompt", system, None);
        let tools_body = if let Some(tools) = tools {
            serde_json::to_string_pretty(tools).unwrap_or_else(|_| "[]".into())
        } else if prompt_mode {
            "Prompt mode: the tool schemas are written into the system prompt, not sent as an API tools array.".into()
        } else {
            "Tools are off, so this turn is a plain chat.".into()
        };
        builder.step("tools", "Tool schemas", tools_body, None);
    }
    let n = builder.count_kind("template") + 1;
    builder.step(
        "template",
        format!("Messages sent · turn {n}"),
        render_chat(messages),
        None,
    );
}

pub fn record_model(
    state: &crate::AppState,
    conv: &str,
    answer: &str,
    calls: &[ToolCall],
    tps: Option<f64>,
    duration_ms: u64,
) {
    let mut logs = state.trace_logs.lock().unwrap();
    let Some(builder) = logs.get_mut(conv) else {
        return;
    };
    let n = builder.count_kind("model") + 1;
    let body = if answer.trim().is_empty() {
        "(no text — the model asked for tools)".into()
    } else {
        answer.to_string()
    };
    builder.step("model", format!("Model turn {n}"), body, Some(duration_ms));
    for call in calls {
        if let Some(err) = &call.parse_error {
            builder.step(
                "repair",
                "Repair · the tool call was not valid JSON",
                format!(
                    "{err}\n\nThe harness does not run this call. It sends the error back so the model can try again."
                ),
                None,
            );
        }
        let args = serde_json::to_string_pretty(&call.function.arguments)
            .unwrap_or_else(|_| call.function.arguments.to_string());
        builder.step(
            "tool_call",
            format!("Tool call · {}", call.function.name),
            args,
            None,
        );
    }
    let timing = match tps {
        Some(tps) => format!("This turn took {duration_ms} ms, about {tps:.1} tokens/sec."),
        None => format!("This turn took {duration_ms} ms."),
    };
    builder.step("timing", "Timing", timing, Some(duration_ms));
}

pub fn record_tool_result(state: &crate::AppState, conv: &str, name: &str, ok: bool, output: &str) {
    let mut logs = state.trace_logs.lock().unwrap();
    let Some(builder) = logs.get_mut(conv) else {
        return;
    };
    let status = if ok { "ok" } else { "failed" };
    builder.step(
        "tool_result",
        format!("Tool result · {name} · {status}"),
        clip(output, 8000),
        None,
    );
}

pub fn record_note(state: &crate::AppState, conv: &str, kind: &str, title: &str, body: &str) {
    let mut logs = state.trace_logs.lock().unwrap();
    let Some(builder) = logs.get_mut(conv) else {
        return;
    };
    builder.step(kind, title, body, None);
}

pub fn finish(state: &crate::AppState, conv: &str, title: &str) {
    let builder = state.trace_logs.lock().unwrap().remove(conv);
    let Some(builder) = builder else {
        return;
    };
    if builder.is_empty() {
        return;
    }
    let conn = state.db.lock().unwrap();
    let _ = persist(
        &conn,
        Some(conv),
        "chat",
        title,
        Some(&builder.model),
        builder.steps(),
    );
}

pub fn persist(
    conn: &Connection,
    conversation_id: Option<&str>,
    source: &str,
    title: &str,
    model: Option<&str>,
    steps: &[TraceStep],
) -> AppResult<String> {
    let id = uuid::Uuid::new_v4().to_string();
    let steps_json = serde_json::to_string(steps).unwrap_or_else(|_| "[]".into());
    conn.execute(
        "INSERT INTO harness_traces (id, conversation_id, source, title, model, created_at, steps)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            id,
            conversation_id,
            source,
            title,
            model,
            chrono::Utc::now().to_rfc3339(),
            steps_json
        ],
    )?;
    Ok(id)
}

pub fn latest_for_conversation(
    conn: &Connection,
    conversation_id: &str,
) -> AppResult<Option<TraceView>> {
    let row = conn
        .query_row(
            "SELECT id, conversation_id, source, title, model, created_at, steps
             FROM harness_traces WHERE conversation_id = ?1
             ORDER BY created_at DESC LIMIT 1",
            params![conversation_id],
            read_trace,
        )
        .optional()?;
    Ok(row)
}

pub fn get(conn: &Connection, id: &str) -> AppResult<TraceView> {
    conn.query_row(
        "SELECT id, conversation_id, source, title, model, created_at, steps
         FROM harness_traces WHERE id = ?1",
        params![id],
        read_trace,
    )
    .optional()?
    .ok_or_else(|| AppError::Other("that harness trace is gone".into()))
}

fn read_trace(row: &rusqlite::Row<'_>) -> rusqlite::Result<TraceView> {
    let steps_json: String = row.get(6)?;
    let steps = serde_json::from_str(&steps_json).unwrap_or_default();
    Ok(TraceView {
        id: row.get(0)?,
        conversation_id: row.get(1)?,
        source: row.get(2)?,
        title: row.get(3)?,
        model: row.get(4)?,
        created_at: row.get(5)?,
        steps,
        origin: "recorded".into(),
    })
}

/// Shows the message list the way a chat template would, and says that the
/// model server applies the model's own template on top.
pub fn render_chat(messages: &[ChatMessage]) -> String {
    let mut out = String::from(
        "The harness sends these messages in order. The model server then applies this model's chat template. OpenHarness does not rewrite that template.\n\n",
    );
    for message in messages {
        out.push_str(&format!("<|{}|>\n{}\n", message.role, message.content));
        if let Some(calls) = &message.tool_calls {
            for call in calls {
                out.push_str(&format!(
                    "tool_call {} {}\n",
                    call.function.name, call.function.arguments
                ));
            }
        }
        out.push('\n');
    }
    out
}

pub fn reconstruct(messages: &[Message], title: &str, model: Option<&str>) -> TraceView {
    let mut steps = Vec::new();
    steps.push(TraceStep {
        kind: "system".into(),
        title: "Rebuilt from the transcript".into(),
        body: "This run was saved before the harness recorded each exchange. The timeline below is the messages that were kept: user turns, model turns, tool calls, repairs, and tool results.".into(),
        at_ms: 0,
        duration_ms: None,
    });
    for (index, message) in messages.iter().enumerate() {
        let at = (index as u64) + 1;
        match message.role.as_str() {
            "user" => steps.push(TraceStep {
                kind: "request".into(),
                title: "User".into(),
                body: message.content.clone(),
                at_ms: at,
                duration_ms: None,
            }),
            "assistant" => {
                steps.push(TraceStep {
                    kind: "model".into(),
                    title: "Model turn".into(),
                    body: if message.content.is_empty() {
                        "(no text)".into()
                    } else {
                        message.content.clone()
                    },
                    at_ms: at,
                    duration_ms: None,
                });
                if let Some(calls) = &message.tool_calls {
                    for call in calls {
                        if let Some(err) = &call.parse_error {
                            steps.push(TraceStep {
                                kind: "repair".into(),
                                title: format!("Repair · {}", call.name),
                                body: err.clone(),
                                at_ms: at,
                                duration_ms: None,
                            });
                        }
                        steps.push(TraceStep {
                            kind: "tool_call".into(),
                            title: format!("Tool call · {}", call.name),
                            body: serde_json::to_string_pretty(&call.arguments)
                                .unwrap_or_else(|_| call.arguments.to_string()),
                            at_ms: at,
                            duration_ms: None,
                        });
                    }
                }
            }
            "tool" => steps.push(TraceStep {
                kind: "tool_result".into(),
                title: format!(
                    "Tool result · {} · {}",
                    message.tool_name.as_deref().unwrap_or("tool"),
                    if message.tool_ok == Some(false) {
                        "failed"
                    } else {
                        "ok"
                    }
                ),
                body: message.content.clone(),
                at_ms: at,
                duration_ms: None,
            }),
            _ => {}
        }
    }
    if steps.len() == 1 {
        steps.push(TraceStep {
            kind: "timing".into(),
            title: "Nothing recorded yet".into(),
            body: "Send a message, or run a probe. The timeline fills in as the harness works."
                .into(),
            at_ms: 0,
            duration_ms: None,
        });
    }
    TraceView {
        id: "rebuilt".into(),
        conversation_id: messages.first().map(|m| m.conversation_id.clone()),
        source: "chat".into(),
        title: title.to_string(),
        model: model.map(str::to_string),
        created_at: messages
            .last()
            .map(|m| m.created_at.clone())
            .unwrap_or_default(),
        steps,
        origin: "rebuilt".into(),
    }
}

pub fn inspect_conversation(conn: &Connection, conversation_id: &str) -> AppResult<TraceView> {
    if let Some(trace) = latest_for_conversation(conn, conversation_id)? {
        return Ok(trace);
    }
    let messages = db::list_messages(conn, conversation_id)?;
    let title = conn
        .query_row(
            "SELECT title, model FROM conversations WHERE id = ?1",
            params![conversation_id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)),
        )
        .optional()?
        .unwrap_or_else(|| ("Run".into(), None));
    Ok(reconstruct(&messages, &title.0, title.1.as_deref()))
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    s.chars().take(max).collect::<String>() + "…"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{MessageExtras, StoredToolCall};

    #[test]
    fn records_a_round_trip_and_rebuilds_when_nothing_was_saved() {
        let conn = db::open_in_memory().unwrap();
        let mut builder = Builder::new("ollama::qwen");
        builder.step("system", "System prompt", "You are OpenHarness.", None);
        builder.step("tools", "Tool schemas", "[{\"name\":\"read_file\"}]", None);
        builder.step(
            "template",
            "Messages sent · turn 1",
            render_chat(&[ChatMessage::text("user", "hi")]),
            None,
        );
        builder.step("model", "Model turn 1", "hello", Some(120));
        builder.step("repair", "Repair", "invalid JSON arguments", None);
        let id = persist(
            &conn,
            Some("conv-1"),
            "chat",
            "hi",
            Some("ollama::qwen"),
            builder.steps(),
        )
        .unwrap();
        let loaded = get(&conn, &id).unwrap();
        assert_eq!(loaded.origin, "recorded");
        assert_eq!(loaded.steps.len(), 5);
        assert_eq!(loaded.steps[0].kind, "system");
        assert!(loaded.steps[2].body.contains("<|user|>"));
        assert!(inspect_conversation(&conn, "conv-1").unwrap().steps.len() >= 5);

        let conv = db::create_conversation(&conn, Some("ollama::qwen".into()), None).unwrap();
        db::insert_message(&conn, &conv.id, "user", "read the file", None).unwrap();
        db::insert_message_with(
            &conn,
            &conv.id,
            "assistant",
            "",
            Some("ollama::qwen"),
            MessageExtras {
                tool_calls: Some(vec![StoredToolCall {
                    id: "c1".into(),
                    name: "read_file".into(),
                    arguments: serde_json::json!({"path": "a.rs"}),
                    parse_error: Some("invalid JSON".into()),
                    diff: None,
                    note: None,
                }]),
                ..Default::default()
            },
        )
        .unwrap();
        db::insert_message_with(
            &conn,
            &conv.id,
            "tool",
            "fixed",
            None,
            MessageExtras {
                tool_name: Some("read_file".into()),
                tool_ok: Some(false),
                tool_call_id: Some("c1".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let rebuilt = inspect_conversation(&conn, &conv.id).unwrap();
        assert_eq!(rebuilt.origin, "rebuilt");
        assert!(rebuilt.steps.iter().any(|s| s.kind == "repair"));
        assert!(rebuilt.steps.iter().any(|s| s.kind == "tool_result"));
        assert!(rebuilt.steps.iter().any(|s| s.kind == "model"));
    }
}
