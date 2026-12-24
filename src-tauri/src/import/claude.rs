//! Claude data export: conversations.json, projects.json, users.json.

use serde_json::Value;

use super::{ImportedChat, ImportedMessage, ImportedProject};
use crate::attach::Attachment;

pub fn looks_like_chat(v: &Value) -> bool {
    v.get("chat_messages").is_some() || v.get("uuid").is_some() && v.get("name").is_some()
}

pub fn parse_chat(v: &Value) -> Result<ImportedChat, String> {
    let id = v
        .get("uuid")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "conversation has no uuid".to_string())?
        .to_string();
    let messages_v = v
        .get("chat_messages")
        .and_then(|m| m.as_array())
        .ok_or_else(|| "chat_messages is missing".to_string())?;
    let title = v
        .get("name")
        .and_then(|n| n.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Imported chat")
        .to_string();
    let mut messages = Vec::new();
    for msg in messages_v {
        let sender = msg.get("sender").and_then(|s| s.as_str()).unwrap_or("");
        let role = match sender {
            "human" | "user" => "user",
            "assistant" => "assistant",
            _ => continue,
        };
        let mut text = text_from_message(msg);
        let mut attachments = Vec::new();
        if let Some(list) = msg.get("attachments").and_then(|a| a.as_array()) {
            for a in list {
                let name = a
                    .get("file_name")
                    .or_else(|| a.get("filename"))
                    .and_then(|n| n.as_str())
                    .unwrap_or("attachment")
                    .to_string();
                let extracted = a
                    .get("extracted_content")
                    .and_then(|t| t.as_str())
                    .unwrap_or("");
                let size = a.get("file_size").and_then(|s| s.as_u64()).unwrap_or(0);
                if extracted.is_empty() {
                    if text.is_empty() {
                        text = format!("[Attachment: {name}]");
                    } else {
                        text.push_str(&format!("\n\n[Attachment: {name}]"));
                    }
                } else {
                    attachments.push(Attachment {
                        name,
                        kind: "text".into(),
                        size,
                        text: extracted.chars().take(crate::attach::MAX_CHARS).collect(),
                        pages: None,
                        truncated: extracted.chars().count() > crate::attach::MAX_CHARS,
                        unpinned: false,
                        mention: None,
                        path: None,
                    });
                }
            }
        }
        if text.trim().is_empty() && attachments.is_empty() {
            continue;
        }
        messages.push(ImportedMessage {
            role: role.into(),
            content: text,
            created_at: msg.get("created_at").and_then(super::unix_or_rfc3339),
            images: Vec::new(),
            attachments,
        });
    }
    if messages.is_empty() {
        return Err("no human or assistant messages".into());
    }
    Ok(ImportedChat {
        source_id: id,
        title,
        created_at: v.get("created_at").and_then(super::unix_or_rfc3339),
        updated_at: v.get("updated_at").and_then(super::unix_or_rfc3339),
        project_source_id: v
            .get("project_uuid")
            .or_else(|| v.get("project"))
            .and_then(|p| p.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        messages,
    })
}

pub fn parse_project(v: &Value) -> Result<ImportedProject, String> {
    let id = v
        .get("uuid")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "project has no uuid".to_string())?
        .to_string();
    let name = v
        .get("name")
        .and_then(|n| n.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Imported project")
        .to_string();
    let description = v
        .get("description")
        .and_then(|d| d.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let prompt = v
        .get("prompt_template")
        .and_then(|d| d.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let mut instructions = String::new();
    if !description.is_empty() {
        instructions.push_str(&description);
    }
    if !prompt.is_empty() {
        if !instructions.is_empty() {
            instructions.push_str("\n\n");
        }
        instructions.push_str(&prompt);
    }
    if instructions.chars().count() > crate::projects::MAX_INSTRUCTIONS {
        instructions = instructions
            .chars()
            .take(crate::projects::MAX_INSTRUCTIONS)
            .collect();
    }
    let mut files = Vec::new();
    if let Some(docs) = v.get("docs").and_then(|d| d.as_array()) {
        for doc in docs.iter().take(crate::projects::MAX_FILES) {
            let name = doc
                .get("filename")
                .or_else(|| doc.get("file_name"))
                .and_then(|n| n.as_str())
                .unwrap_or("note.md")
                .to_string();
            let content = doc
                .get("content")
                .and_then(|c| c.as_str())
                .unwrap_or("")
                .to_string();
            files.push(Attachment {
                name,
                kind: "text".into(),
                size: content.len() as u64,
                text: content.chars().take(crate::attach::MAX_CHARS).collect(),
                pages: None,
                truncated: content.chars().count() > crate::attach::MAX_CHARS,
                unpinned: false,
                mention: None,
                path: None,
            });
        }
    }
    Ok(ImportedProject {
        source_id: id,
        name,
        instructions,
        files,
        created_at: v.get("created_at").and_then(super::unix_or_rfc3339),
        updated_at: v.get("updated_at").and_then(super::unix_or_rfc3339),
    })
}

fn text_from_message(msg: &Value) -> String {
    if let Some(blocks) = msg.get("content").and_then(|c| c.as_array()) {
        let mut parts = Vec::new();
        for b in blocks {
            let kind = b.get("type").and_then(|t| t.as_str()).unwrap_or("text");
            if kind == "text"
                && let Some(t) = b.get("text").and_then(|t| t.as_str())
                && !t.is_empty()
            {
                parts.push(t.to_string());
            }
        }
        if !parts.is_empty() {
            return parts.join("\n\n");
        }
    }
    msg.get("text")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string()
}
