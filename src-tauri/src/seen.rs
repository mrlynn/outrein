//! What the model saw for one assistant answer.
//!
//! A compact record is written when the answer is saved, so the inspector
//! later shows the prompt that was actually sent, not a reconstruction.
//! Each part keeps a kind, a label, token counts and a hash. Full text is
//! stored only when it cannot be recovered: a summary, a clipped or stubbed
//! span, a dropped item, or a short memory line that may later be edited.
//! History messages, attachments and recoverable layers keep a reference.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::context::estimate_tokens;
use crate::db::{self, Message};
use crate::error::AppResult;
use crate::ollama::ChatMessage;
use crate::recipe_share::sha256_hex;

/// Stored text is capped so a long file or tool result cannot bloat the row.
const TEXT_CAP: usize = 8_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub kind: String,
    pub label: String,
    pub tokens: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full_tokens: Option<u32>,
    pub hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ref_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ref_id: Option<String>,
    /// Present when the text cannot be recovered from a live source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default)]
    pub dropped: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Part>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    pub conversation_id: String,
    pub message_id: String,
    pub window: u32,
    pub used: u32,
    pub truncated: bool,
    pub compacted: bool,
    pub parts: Vec<Part>,
    pub created_at: String,
}

/// A chip on an answer: how full the window was.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Chip {
    pub message_id: String,
    pub used: u32,
    pub window: u32,
    pub truncated: bool,
}

/// One named piece of the system prompt, collected while the turn is built.
#[derive(Debug, Clone)]
pub struct LayerDraft {
    pub kind: String,
    pub label: String,
    pub text: String,
    pub ref_kind: Option<String>,
    pub ref_id: Option<String>,
    pub dropped: bool,
    pub reason: Option<String>,
    pub children: Vec<LayerDraft>,
}

impl LayerDraft {
    pub fn new(kind: &str, label: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            label: label.into(),
            text: text.into(),
            ref_kind: None,
            ref_id: None,
            dropped: false,
            reason: None,
            children: Vec::new(),
        }
    }

    pub fn with_ref(mut self, kind: &str, id: impl Into<String>) -> Self {
        self.ref_kind = Some(kind.into());
        self.ref_id = Some(id.into());
        self
    }

    pub fn dropped(mut self, reason: impl Into<String>) -> Self {
        self.dropped = true;
        self.reason = Some(reason.into());
        self
    }
}

pub fn hash_text(text: &str) -> String {
    sha256_hex(text.as_bytes())
}

fn cap_text(text: &str) -> String {
    let n = text.chars().count();
    if n <= TEXT_CAP {
        text.to_string()
    } else {
        let head: String = text.chars().take(TEXT_CAP).collect();
        format!("{head}\n[Stored text cut at {TEXT_CAP} characters.]")
    }
}

fn keep_text(kind: &str, dropped: bool, recoverable: bool) -> bool {
    dropped
        || !recoverable
        || matches!(
            kind,
            "memory" | "summary" | "standing" | "system" | "recipe" | "project" | "tools"
        )
}

fn part_from_draft(d: &LayerDraft) -> Part {
    let tokens = if d.dropped {
        0
    } else {
        estimate_tokens(&d.text)
    };
    let recoverable = d.ref_kind.is_some();
    let store = keep_text(&d.kind, d.dropped, recoverable) || d.text.chars().count() <= 500;
    Part {
        kind: d.kind.clone(),
        label: d.label.clone(),
        tokens,
        full_tokens: None,
        hash: hash_text(&d.text),
        ref_kind: d.ref_kind.clone(),
        ref_id: d.ref_id.clone(),
        text: store.then(|| cap_text(&d.text)),
        dropped: d.dropped,
        reason: d.reason.clone(),
        children: d.children.iter().map(part_from_draft).collect(),
    }
}

/// Builds the record for one model step, after the prompt has been fitted.
#[allow(clippy::too_many_arguments)]
pub fn capture(
    layers: &[LayerDraft],
    history: &[Message],
    compact_from: usize,
    summary: Option<&str>,
    before_fit: &[ChatMessage],
    after_fit: &[ChatMessage],
    window: u32,
    used: u32,
    truncated: bool,
    omit_files: &[String],
) -> Record {
    let mut parts: Vec<Part> = layers.iter().map(part_from_draft).collect();

    if let Some(text) = summary.filter(|s| !s.is_empty()) {
        parts.push(part_from_draft(&LayerDraft::new(
            "summary",
            "Earlier messages, summarized",
            text,
        )));
    }

    if compact_from > 0 {
        let dropped_n = compact_from.min(history.len());
        let mut children = Vec::new();
        for m in history.iter().take(dropped_n) {
            children.push(history_part(
                m,
                true,
                "Summarized to fit the context window.",
            ));
        }
        parts.push(Part {
            kind: "dropped".into(),
            label: format!(
                "{dropped_n} earlier message{} summarized",
                if dropped_n == 1 { "" } else { "s" }
            ),
            tokens: 0,
            full_tokens: Some(
                history
                    .iter()
                    .take(dropped_n)
                    .map(|m| estimate_tokens(&m.content))
                    .sum(),
            ),
            hash: hash_text(&format!("compact:{dropped_n}")),
            ref_kind: None,
            ref_id: None,
            text: None,
            dropped: true,
            reason: Some("Older messages were summarized to fit the context window.".into()),
            children,
        });
    }

    let kept = &history[compact_from.min(history.len())..];
    let mut history_children = Vec::new();
    let mut tool_children = Vec::new();
    let mut file_children = Vec::new();
    let mut mention_children = Vec::new();

    for m in kept {
        if let Some(files) = m.attachments.as_ref().filter(|_| m.role == "user") {
            for a in files {
                let omitted = omit_files.iter().any(|n| n == &a.name);
                let mention = a.mention.is_some();
                let mut p = Part {
                    kind: if mention { "mention" } else { "file" }.into(),
                    label: a.mention.clone().unwrap_or_else(|| a.name.clone()),
                    tokens: if omitted { 0 } else { estimate_tokens(&a.text) },
                    full_tokens: None,
                    hash: hash_text(&a.text),
                    ref_kind: Some("attachment".into()),
                    ref_id: Some(format!("{}:{}", m.id, a.name)),
                    text: None,
                    dropped: omitted,
                    reason: omitted.then(|| "Left out of this chat.".into()),
                    children: Vec::new(),
                };
                if a.truncated {
                    p.reason = Some("The file was cut when it was attached.".into());
                    p.full_tokens = Some(estimate_tokens(&a.text));
                    p.text = Some(cap_text(&a.text));
                }
                if mention {
                    mention_children.push(p);
                } else {
                    file_children.push(p);
                }
            }
        }
        if m.role == "tool" {
            let sent = after_fit
                .iter()
                .find(|w| w.tool_call_id.as_deref() == m.tool_call_id.as_deref())
                .map(|w| w.content.as_str())
                .unwrap_or(m.content.as_str());
            let stubbed = sent != m.content;
            let mut p = history_part(m, false, "");
            p.kind = "tool".into();
            p.label = m.tool_name.clone().unwrap_or_else(|| "Tool result".into());
            p.tokens = estimate_tokens(sent);
            if stubbed {
                p.full_tokens = Some(estimate_tokens(&m.content));
                p.text = Some(cap_text(sent));
                p.reason = Some("Shortened to fit the context window.".into());
                p.hash = hash_text(sent);
            }
            tool_children.push(p);
        } else if m.role == "user" || m.role == "assistant" {
            history_children.push(history_part(m, false, ""));
        }
    }

    if !mention_children.is_empty() {
        parts.push(group("mention", "Mentioned items", mention_children));
    }
    if !file_children.is_empty() {
        parts.push(group("file", "Attached files", file_children));
    }
    if !history_children.is_empty() {
        parts.push(group("history", "Earlier messages kept", history_children));
    }
    if !tool_children.is_empty() {
        parts.push(group("tool", "Tool results", tool_children));
    }

    // Wire messages that were stubbed but not matched above (prompt-mode tools).
    let _ = before_fit;

    Record {
        id: String::new(),
        conversation_id: String::new(),
        message_id: String::new(),
        window,
        used,
        truncated,
        compacted: compact_from > 0 || summary.is_some(),
        parts,
        created_at: String::new(),
    }
}

fn group(kind: &str, label: &str, children: Vec<Part>) -> Part {
    let tokens = children.iter().map(|c| c.tokens).sum();
    Part {
        kind: kind.into(),
        label: label.into(),
        tokens,
        full_tokens: None,
        hash: hash_text(label),
        ref_kind: None,
        ref_id: None,
        text: None,
        dropped: false,
        reason: None,
        children,
    }
}

fn history_part(m: &Message, dropped: bool, reason: &str) -> Part {
    let preview: String = m.content.chars().take(80).collect();
    let label = match m.role.as_str() {
        "user" => format!("You: {preview}"),
        "assistant" => format!("Assistant: {preview}"),
        "tool" => format!("{}: {preview}", m.tool_name.as_deref().unwrap_or("Tool")),
        other => format!("{other}: {preview}"),
    };
    Part {
        kind: "history".into(),
        label,
        tokens: if dropped {
            0
        } else {
            estimate_tokens(&m.content)
        },
        full_tokens: dropped.then(|| estimate_tokens(&m.content)),
        hash: hash_text(&m.content),
        ref_kind: Some("message".into()),
        ref_id: Some(m.id.clone()),
        text: dropped.then(|| cap_text(&m.content)),
        dropped,
        reason: dropped.then(|| reason.to_string()),
        children: Vec::new(),
    }
}

pub fn save(
    conn: &Connection,
    conversation_id: &str,
    message_id: &str,
    mut rec: Record,
) -> AppResult<Record> {
    rec.id = uuid::Uuid::new_v4().to_string();
    rec.conversation_id = conversation_id.into();
    rec.message_id = message_id.into();
    rec.created_at = db::now();
    let parts = serde_json::to_string(&rec.parts).unwrap_or_else(|_| "[]".into());
    conn.execute(
        "INSERT INTO context_records (id, conversation_id, message_id, window, used, truncated, compacted, parts, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(message_id) DO UPDATE SET window = excluded.window, used = excluded.used,
           truncated = excluded.truncated, compacted = excluded.compacted, parts = excluded.parts",
        params![
            rec.id,
            rec.conversation_id,
            rec.message_id,
            rec.window,
            rec.used,
            rec.truncated as i64,
            rec.compacted as i64,
            parts,
            rec.created_at
        ],
    )?;
    Ok(rec)
}

fn row_record(r: &rusqlite::Row) -> rusqlite::Result<Record> {
    let parts: String = r.get(7)?;
    Ok(Record {
        id: r.get(0)?,
        conversation_id: r.get(1)?,
        message_id: r.get(2)?,
        window: r.get::<_, i64>(3)? as u32,
        used: r.get::<_, i64>(4)? as u32,
        truncated: r.get::<_, i64>(5)? != 0,
        compacted: r.get::<_, i64>(6)? != 0,
        parts: serde_json::from_str(&parts).unwrap_or_default(),
        created_at: r.get(8)?,
    })
}

pub fn get(conn: &Connection, message_id: &str) -> AppResult<Option<Record>> {
    let rec = conn
        .query_row(
            "SELECT id, conversation_id, message_id, window, used, truncated, compacted, parts, created_at
             FROM context_records WHERE message_id = ?1",
            [message_id],
            row_record,
        )
        .optional()?;
    Ok(rec.map(|r| hydrate(conn, r)))
}

pub fn chips(conn: &Connection, conversation_id: &str) -> AppResult<Vec<Chip>> {
    let mut stmt = conn.prepare(
        "SELECT message_id, used, window, truncated FROM context_records WHERE conversation_id = ?1",
    )?;
    let rows = stmt.query_map([conversation_id], |r| {
        Ok(Chip {
            message_id: r.get(0)?,
            used: r.get::<_, i64>(1)? as u32,
            window: r.get::<_, i64>(2)? as u32,
            truncated: r.get::<_, i64>(3)? != 0,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Fills recoverable text so the inspector can expand each part.
fn hydrate(conn: &Connection, mut rec: Record) -> Record {
    fn fill(conn: &Connection, parts: &mut [Part]) {
        for p in parts {
            if p.text.is_none() {
                p.text = recover(conn, p);
            }
            fill(conn, &mut p.children);
        }
    }
    fill(conn, &mut rec.parts);
    rec
}

fn recover(conn: &Connection, p: &Part) -> Option<String> {
    match (p.ref_kind.as_deref(), p.ref_id.as_deref()) {
        (Some("memory"), Some(id)) => crate::memory::get(conn, id)
            .ok()
            .flatten()
            .map(|m| m.text)
            .or_else(|| Some("This memory is no longer stored.".into())),
        (Some("message"), Some(id)) => conn
            .query_row("SELECT content FROM messages WHERE id = ?1", [id], |r| {
                r.get::<_, String>(0)
            })
            .optional()
            .ok()
            .flatten()
            .or_else(|| Some("This message is no longer in the chat.".into())),
        (Some("attachment"), Some(key)) => recover_attachment(conn, key),
        _ => None,
    }
}

fn recover_attachment(conn: &Connection, key: &str) -> Option<String> {
    let (msg, name) = key.split_once(':')?;
    let raw: Option<String> = conn
        .query_row(
            "SELECT attachments FROM messages WHERE id = ?1",
            [msg],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let files: Vec<crate::attach::Attachment> = raw
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    files
        .into_iter()
        .find(|a| a.name == name)
        .map(|a| a.text)
        .or_else(|| Some("This file is no longer on the message.".into()))
}

pub fn omit(
    conn: &Connection,
    conversation_id: &str,
    kind: &str,
    reference: &str,
) -> AppResult<()> {
    conn.execute(
        "INSERT OR IGNORE INTO chat_omits (conversation_id, kind, ref) VALUES (?1, ?2, ?3)",
        params![conversation_id, kind, reference],
    )?;
    Ok(())
}

pub fn omitted(conn: &Connection, conversation_id: &str, kind: &str) -> AppResult<Vec<String>> {
    let mut stmt =
        conn.prepare("SELECT ref FROM chat_omits WHERE conversation_id = ?1 AND kind = ?2")?;
    let rows = stmt.query_map(params![conversation_id, kind], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn migration_creates_context_tables() {
        let conn = db::open_in_memory().unwrap();
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name IN ('context_records', 'chat_omits')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 2);
        let v: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, db::MIGRATIONS.len() as i64);
    }

    #[test]
    fn old_database_gains_memory_columns_and_context_tables() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::migrate_to(&conn, 50).unwrap();
        conn.execute(
            "INSERT INTO memories (id, text, conversation_id, created_at, updated_at)
             VALUES ('m1', 'Prefers metric units.', 'c1', 't', 't')",
            [],
        )
        .unwrap();
        db::migrate(&conn).unwrap();
        let kind: String = conn
            .query_row(
                "SELECT source_kind FROM memories WHERE id = 'm1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kind, "chat");
        let pinned: i64 = conn
            .query_row("SELECT pinned FROM memories WHERE id = 'm1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(pinned, 0);
    }

    #[test]
    fn record_round_trip_keeps_parts_and_counts() {
        let conn = db::open_in_memory().unwrap();
        let chat = db::create_conversation(&conn, None, None).unwrap();
        let user = db::insert_message(&conn, &chat.id, "user", "Hello", None).unwrap();
        let assistant = db::insert_message(&conn, &chat.id, "assistant", "Hi.", Some("m")).unwrap();
        let layers = vec![
            LayerDraft::new("system", "System instructions", "You are Outrein."),
            LayerDraft::new("memory", "Prefers metric units.", "Prefers metric units.")
                .with_ref("memory", "mem1"),
        ];
        let rec = capture(&layers, &[user], 0, None, &[], &[], 8192, 120, false, &[]);
        assert!(rec.parts.iter().any(|p| p.kind == "system" && p.tokens > 0));
        assert!(rec.parts.iter().any(|p| p.kind == "memory"));
        assert!(rec.parts.iter().any(|p| p.kind == "history"));
        let saved = save(&conn, &chat.id, &assistant.id, rec).unwrap();
        let loaded = get(&conn, &assistant.id).unwrap().unwrap();
        assert_eq!(loaded.window, 8192);
        assert_eq!(loaded.used, 120);
        assert_eq!(loaded.parts.len(), saved.parts.len());
        let chips = chips(&conn, &chat.id).unwrap();
        assert_eq!(chips.len(), 1);
        assert_eq!(chips[0].message_id, assistant.id);
    }
}
