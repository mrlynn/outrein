//! ChatGPT data export: conversations.json with a mapping tree.

use std::collections::HashMap;

use serde_json::Value;

use super::{ImportedChat, ImportedMessage, ParsedTurn, unix_or_rfc3339};

pub fn looks_like(v: &Value) -> bool {
    v.get("mapping").is_some()
        || v.get("conversation_id").is_some() && v.get("current_node").is_some()
}

pub fn parse_chat(
    v: &Value,
    files: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<ImportedChat, String> {
    let mapping = v
        .get("mapping")
        .and_then(|m| m.as_object())
        .ok_or_else(|| "mapping is missing or not a tree".to_string())?;
    let id = string_field(v, &["conversation_id", "id"])
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("anon-{}", hash_title(v)));
    let title = string_field(v, &["title"]).unwrap_or_else(|| "Imported chat".into());
    let created = time_field(v, &["create_time", "created_at"]);
    let updated = time_field(v, &["update_time", "updated_at"]).or_else(|| created.clone());
    let current = string_field(v, &["current_node"]);
    let path = branch_path(mapping, current.as_deref());
    let mut messages = Vec::new();
    for node_id in path {
        let Some(node) = mapping.get(&node_id) else {
            continue;
        };
        let Some(msg) = node.get("message").filter(|m| !m.is_null()) else {
            continue;
        };
        if hidden(msg) {
            continue;
        }
        let role = msg
            .pointer("/author/role")
            .and_then(|r| r.as_str())
            .unwrap_or("");
        if matches!(role, "system" | "tool") {
            continue;
        }
        if role != "user" && role != "assistant" {
            continue;
        }
        let turn = content_of(msg.get("content"), files);
        if turn.text.trim().is_empty() && turn.images.is_empty() && turn.attachments.is_empty() {
            continue;
        }
        messages.push(ImportedMessage {
            role: role.into(),
            content: turn.text,
            created_at: time_field(msg, &["create_time", "created_at"]),
            images: turn.images,
            attachments: turn.attachments,
        });
    }
    if messages.is_empty() {
        return Err("no user or assistant messages on the current branch".into());
    }
    Ok(ImportedChat {
        source_id: id,
        title,
        created_at: created,
        updated_at: updated,
        project_source_id: None,
        messages,
    })
}

fn branch_path(mapping: &serde_json::Map<String, Value>, current: Option<&str>) -> Vec<String> {
    let start = current
        .filter(|id| mapping.contains_key(*id))
        .map(str::to_string)
        .or_else(|| deepest_leaf(mapping));
    let Some(mut id) = start else {
        return Vec::new();
    };
    let mut path = Vec::new();
    let mut guard = 0;
    loop {
        path.push(id.clone());
        let parent = mapping
            .get(&id)
            .and_then(|n| n.get("parent"))
            .and_then(|p| p.as_str())
            .filter(|p| !p.is_empty());
        match parent {
            Some(p) if mapping.contains_key(p) && guard < mapping.len() + 2 => {
                id = p.to_string();
                guard += 1;
            }
            _ => break,
        }
    }
    path.reverse();
    path
}

fn deepest_leaf(mapping: &serde_json::Map<String, Value>) -> Option<String> {
    let mut children: HashMap<&str, usize> = HashMap::new();
    for (id, node) in mapping {
        let n = node
            .get("children")
            .and_then(|c| c.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        children.insert(id.as_str(), n);
    }
    mapping
        .keys()
        .filter(|id| children.get(id.as_str()).copied().unwrap_or(0) == 0)
        .max_by_key(|id| branch_path_len(mapping, id))
        .cloned()
}

fn branch_path_len(mapping: &serde_json::Map<String, Value>, start: &str) -> usize {
    let mut n = 0;
    let mut id = start.to_string();
    while n < mapping.len() + 2 {
        n += 1;
        let parent = mapping
            .get(&id)
            .and_then(|n| n.get("parent"))
            .and_then(|p| p.as_str());
        match parent {
            Some(p) if mapping.contains_key(p) => id = p.to_string(),
            _ => break,
        }
    }
    n
}

fn hidden(msg: &Value) -> bool {
    msg.pointer("/metadata/is_visually_hidden_from_conversation")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

fn content_of(content: Option<&Value>, files: &dyn Fn(&str) -> Option<Vec<u8>>) -> ParsedTurn {
    let mut turn = ParsedTurn::default();
    let Some(content) = content else {
        return turn;
    };
    let kind = content
        .get("content_type")
        .and_then(|k| k.as_str())
        .unwrap_or("text");
    match kind {
        "text" | "multimodal_text" => {
            if let Some(parts) = content.get("parts").and_then(|p| p.as_array()) {
                for part in parts {
                    push_part(&mut turn, part, files);
                }
            } else if let Some(text) = content.get("text").and_then(|t| t.as_str()) {
                turn.push_text(text);
            }
        }
        "code" => {
            let lang = content
                .get("language")
                .and_then(|l| l.as_str())
                .unwrap_or("");
            let text = content
                .get("text")
                .and_then(|t| t.as_str())
                .or_else(|| {
                    content
                        .get("parts")
                        .and_then(|p| p.as_array())
                        .and_then(|a| a.first())
                        .and_then(|p| p.as_str())
                })
                .unwrap_or("");
            if !text.is_empty() {
                turn.push_text(&format!("```{lang}\n{text}\n```"));
            }
        }
        "user_editable_context" | "tether_browsing_display" | "system_error" => {}
        _ => {
            if let Some(parts) = content.get("parts").and_then(|p| p.as_array()) {
                for part in parts {
                    push_part(&mut turn, part, files);
                }
            } else if let Some(text) = content.get("text").and_then(|t| t.as_str()) {
                turn.push_text(text);
            }
        }
    }
    turn
}

fn push_part(turn: &mut ParsedTurn, part: &Value, files: &dyn Fn(&str) -> Option<Vec<u8>>) {
    if let Some(text) = part.as_str() {
        turn.push_text(text);
        return;
    }
    let kind = part
        .get("content_type")
        .and_then(|k| k.as_str())
        .unwrap_or("");
    if kind.contains("image") || part.get("asset_pointer").is_some() {
        let pointer = part
            .get("asset_pointer")
            .and_then(|p| p.as_str())
            .unwrap_or("");
        if let Some(bytes) = files(pointer)
            && looks_like_image(&bytes)
        {
            turn.images.push(base64::Engine::encode(
                &base64::engine::general_purpose::STANDARD,
                bytes,
            ));
            return;
        }
        turn.push_text("[Image]");
        return;
    }
    if let Some(text) = part.get("text").and_then(|t| t.as_str()) {
        turn.push_text(text);
    }
}

fn looks_like_image(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x89, b'P', b'N', b'G'])
        || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(b"GIF8")
        || bytes.starts_with(b"RIFF")
}

fn string_field(v: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(s) = v.get(*k).and_then(|x| x.as_str()) {
            let t = s.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

fn time_field(v: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(raw) = v.get(*k)
            && let Some(t) = unix_or_rfc3339(raw)
        {
            return Some(t);
        }
    }
    None
}

fn hash_title(v: &Value) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(v.to_string().as_bytes());
    format!("{:x}", h.finalize())[..12].to_string()
}
