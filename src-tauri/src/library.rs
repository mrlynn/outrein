//! A project's library: one list of what the project has to work from.
//!
//! - **Added**: files the person dropped on the project (`projects.files`).
//!   A pinned file is pasted into every chat's prompt, as before; an
//!   unpinned one is only named there and found with `library_search`, so a
//!   40-page spec doesn't eat a small model's window.
//! - **Made**: files that chats and threads wrote (`write_file`,
//!   `search_replace`) and images they saved, read back from their messages.
//! - **Sources**: what the wiki keeps under `sources/`.
//!
//! See `docs/plan-projects-redesign.md` §5.6 and §6.3.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::Serialize;
use serde_json::{Value, json};

use crate::db;
use crate::error::AppResult;
use crate::projects::Project;

pub const SEARCH_TOOL: &str = "library_search";
pub const READ_TOOL: &str = "library_read";
pub const TOOLS: &[&str] = &[SEARCH_TOOL, READ_TOOL];

const MAX_HITS: usize = 8;
const SNIPPET: usize = 400;
/// One `library_read` part.
const PART: usize = 6_000;
/// Made text files bigger than this aren't searched.
const MAX_MADE_BYTES: u64 = 512 * 1024;
const IMAGE_TOOLS: &[&str] = &["image_generate", "image_edit", "transform_image"];
const EDIT_TOOLS: &[&str] = &["write_file", "search_replace"];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// "file" | "made" | "image" | "source"
    pub kind: String,
    pub name: String,
    /// Where it lives, relative to the chat's folder for made items.
    pub path: Option<String>,
    /// The chat or thread that made it.
    pub chat_id: Option<String>,
    pub chat_title: Option<String>,
    pub when: Option<String>,
    /// Added files only: pasted into every prompt.
    pub pinned: bool,
    pub size: u64,
    /// The first line of its text, for the prompt and the list.
    pub summary: String,
    /// How many times a chat wrote it.
    pub edits: u32,
}

pub(crate) fn summary_of(text: &str) -> String {
    let line = text
        .lines()
        .map(|l| l.trim().trim_start_matches('#').trim())
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let cut: String = line.chars().take(120).collect();
    if cut.chars().count() < line.chars().count() {
        format!("{cut}…")
    } else {
        cut
    }
}

/// Files the person added, with whether each is pinned.
pub fn added(p: &Project) -> Vec<Item> {
    p.files
        .iter()
        .map(|f| Item {
            kind: "file".into(),
            name: f.name.clone(),
            path: None,
            chat_id: None,
            chat_title: None,
            when: None,
            pinned: !f.unpinned,
            size: f.size,
            summary: summary_of(&f.text),
            edits: 0,
        })
        .collect()
}

fn saved_image_path(result: &str) -> Option<String> {
    let rest = result.strip_prefix("Saved ")?;
    let end = rest.find(" (").unwrap_or(rest.len());
    let path = rest[..end].trim();
    (!path.is_empty() && !path.contains('\n')).then(|| path.to_string())
}

/// Files and images the project's chats made, newest first, that still exist.
pub fn made(conn: &Connection, data_dir: &Path, project: &str) -> AppResult<Vec<Item>> {
    let chats: Vec<(String, String)> = {
        let mut st = conn.prepare(
            "SELECT id, title FROM conversations WHERE project_id = ?1 ORDER BY updated_at DESC",
        )?;
        st.query_map([project], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?
    };
    let mut out: Vec<Item> = Vec::new();
    for (chat, title) in chats {
        let mut seen: HashMap<(String, String), usize> = HashMap::new();
        let mut found: Vec<Item> = Vec::new();
        let messages = db::list_messages(conn, &chat)?;
        let ok: HashMap<&str, bool> = messages
            .iter()
            .filter_map(|m| Some((m.tool_call_id.as_deref()?, m.tool_ok.unwrap_or(true))))
            .collect();
        for m in &messages {
            let mut hits: Vec<(&str, String)> = Vec::new();
            for c in m.tool_calls.iter().flatten() {
                if EDIT_TOOLS.contains(&c.name.as_str())
                    && ok.get(c.id.as_str()).copied().unwrap_or(true)
                    && let Some(path) = c.arguments.get("path").and_then(Value::as_str)
                {
                    hits.push(("made", path.to_string()));
                }
            }
            if m.role == "tool"
                && m.tool_ok != Some(false)
                && m.tool_name
                    .as_deref()
                    .is_some_and(|n| IMAGE_TOOLS.contains(&n))
                && let Some(path) = saved_image_path(&m.content)
            {
                hits.push(("image", path));
            }
            for (kind, path) in hits {
                let key = (kind.to_string(), path.clone());
                if let Some(&i) = seen.get(&key) {
                    found[i].edits += 1;
                    found[i].when = Some(m.created_at.clone());
                    continue;
                }
                seen.insert(key, found.len());
                found.push(Item {
                    kind: kind.into(),
                    name: Path::new(&path)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.clone()),
                    path: Some(path),
                    chat_id: Some(chat.clone()),
                    chat_title: Some(title.clone()),
                    when: Some(m.created_at.clone()),
                    pinned: false,
                    size: 0,
                    summary: String::new(),
                    edits: 1,
                });
            }
        }
        for mut item in found {
            let Ok(full) = crate::scratch::resolve_file(
                conn,
                data_dir,
                &chat,
                item.path.as_deref().unwrap_or(""),
            ) else {
                continue;
            };
            let Ok(meta) = std::fs::metadata(&full) else {
                continue;
            };
            item.size = meta.len();
            if item.kind == "made"
                && meta.len() <= MAX_MADE_BYTES
                && let Ok(text) = std::fs::read_to_string(&full)
            {
                item.summary = summary_of(&text);
            }
            out.push(item);
        }
    }
    out.sort_by(|a, b| b.when.cmp(&a.when));
    Ok(out)
}

fn sources(data_dir: &Path, project: &str) -> Vec<(Item, PathBuf)> {
    let Ok(dir) = crate::wiki::dir(data_dir, project) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir.join("sources")) else {
        return Vec::new();
    };
    let mut out: Vec<(Item, PathBuf)> = entries
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| {
            let path = e.path();
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let item = Item {
                kind: "source".into(),
                name: e.file_name().to_string_lossy().into_owned(),
                path: Some(format!("sources/{}", e.file_name().to_string_lossy())),
                chat_id: None,
                chat_title: None,
                when: None,
                pinned: false,
                size: text.len() as u64,
                summary: summary_of(&text),
                edits: 0,
            };
            (item, path)
        })
        .collect();
    out.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    out
}

/// Everything in the library: added, then made, then wiki sources.
pub fn list(conn: &Connection, data_dir: &Path, p: &Project) -> AppResult<Vec<Item>> {
    let mut out = added(p);
    out.extend(made(conn, data_dir, &p.id)?);
    out.extend(sources(data_dir, &p.id).into_iter().map(|(i, _)| i));
    Ok(out)
}

/// Every searchable text: (label, text). Made files are read from disk.
fn texts(conn: &Connection, data_dir: &Path, p: &Project) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = p
        .files
        .iter()
        .map(|f| (f.name.clone(), f.text.clone()))
        .collect();
    for item in made(conn, data_dir, &p.id).unwrap_or_default() {
        if item.kind != "made" || item.size > MAX_MADE_BYTES {
            continue;
        }
        let (Some(chat), Some(path)) = (&item.chat_id, &item.path) else {
            continue;
        };
        if let Ok(full) = crate::scratch::resolve_file(conn, data_dir, chat, path)
            && let Ok(text) = std::fs::read_to_string(full)
        {
            out.push((path.clone(), text));
        }
    }
    for (item, path) in sources(data_dir, &p.id) {
        if let Ok(text) = std::fs::read_to_string(path) {
            out.push((item.path.unwrap_or(item.name), text));
        }
    }
    out
}

/// Paragraph-sized pieces, so a hit comes back with its context.
fn pieces(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for para in text.split("\n\n") {
        let para = para.trim();
        if para.is_empty() {
            continue;
        }
        if !cur.is_empty() && cur.len() + para.len() > SNIPPET {
            out.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push('\n');
        }
        cur.push_str(para);
        while cur.chars().count() > SNIPPET * 2 {
            let cut: String = cur.chars().take(SNIPPET).collect();
            let rest: String = cur.chars().skip(SNIPPET).collect();
            out.push(cut);
            cur = rest;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The words of a search, without punctuation.
fn words_of(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|w| w.len() > 1)
        .collect()
}

/// Pieces of library text that match a message someone wrote, best first.
/// Short words are left out: "is" and "the" are in every piece.
pub fn passages(texts: &[(String, String)], message: &str) -> Vec<String> {
    let mut words = words_of(message);
    words.retain(|w| w.chars().count() > 3);
    matches(texts, &words)
}

/// Finds pieces of library text that match the words of `query`.
pub fn search_texts(texts: &[(String, String)], query: &str) -> String {
    let words = words_of(query);
    if words.is_empty() {
        return "Error: give some words to search for.".into();
    }
    let hits = matches(texts, &words);
    if hits.is_empty() {
        return format!("Nothing in the library matches `{query}`. Try other words.");
    }
    let total = hits.len();
    let mut out: Vec<String> = hits.into_iter().take(MAX_HITS).collect();
    if total > MAX_HITS {
        out.push(format!("…and {} more matches.", total - MAX_HITS));
    }
    out.push("Read more with library_read and the name.".into());
    out.join("\n\n")
}

/// Every piece with one of `words` in it, best first, under its file's name.
fn matches(texts: &[(String, String)], words: &[String]) -> Vec<String> {
    let mut hits: Vec<(usize, String)> = Vec::new();
    for (label, text) in texts {
        let name_score = words
            .iter()
            .filter(|w| label.to_lowercase().contains(*w))
            .count();
        for (n, piece) in pieces(text).into_iter().enumerate() {
            let lower = piece.to_lowercase();
            let score = words.iter().filter(|w| lower.contains(*w)).count();
            if score == 0 {
                continue;
            }
            let snippet: String = piece.chars().take(SNIPPET).collect();
            hits.push((
                score * 2 + name_score,
                format!(
                    "[{label} · part {}]\n{}",
                    n / (PART / SNIPPET).max(1) + 1,
                    snippet.trim()
                ),
            ));
        }
    }
    hits.sort_by_key(|h| std::cmp::Reverse(h.0));
    hits.into_iter().map(|(_, s)| s).collect()
}

/// One part of a library text.
pub fn read_text(texts: &[(String, String)], name: &str, part: usize) -> String {
    let name = name.trim();
    let found = texts
        .iter()
        .find(|(l, _)| l == name)
        .or_else(|| texts.iter().find(|(l, _)| l.eq_ignore_ascii_case(name)))
        .or_else(|| {
            texts
                .iter()
                .find(|(l, _)| l.rsplit('/').next() == Some(name))
        });
    let Some((label, text)) = found else {
        let names: Vec<&str> = texts.iter().take(20).map(|(l, _)| l.as_str()).collect();
        return format!(
            "Error: the library has no `{name}`. It has: {}.",
            if names.is_empty() {
                "nothing yet".to_string()
            } else {
                names.join(", ")
            }
        );
    };
    let chars: Vec<char> = text.chars().collect();
    let parts = chars.len().div_ceil(PART).max(1);
    let part = part.clamp(1, parts);
    let body: String = chars.iter().skip((part - 1) * PART).take(PART).collect();
    let more = if part < parts {
        format!(
            "\n\n[Part {part} of {parts}. Read part {} next if you need it.]",
            part + 1
        )
    } else if parts > 1 {
        format!("\n\n[Part {part} of {parts}, the last.]")
    } else {
        String::new()
    };
    format!("{label}:\n{body}{more}")
}

/// Search and read, for the project's library, the assistant's own (shelf.rs)
/// or both: they share the tools, so a small model has fewer to choose from.
pub fn tool_defs(project: bool, own: bool) -> Vec<Value> {
    let project_has = "files the person added, files chats in this project wrote, and wiki sources";
    let (search, read) = match (project, own) {
        (true, true) => (
            format!("Search your own library and the project's: {project_has}."),
            "Read a file from your own library or the project's",
        ),
        (false, true) => (
            "Search your own library: files the person gave you and files you kept.".to_string(),
            "Read a file from your own library",
        ),
        _ => (
            format!("Search the project's library: {project_has}."),
            "Read a file from the project's library",
        ),
    };
    vec![
        json!({
            "type": "function",
            "function": {
                "name": SEARCH_TOOL,
                "description": format!("{search} Returns matching passages with their file name."),
                "parameters": {
                    "type": "object",
                    "properties": { "query": { "type": "string", "description": "Words to look for." } },
                    "required": ["query"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": READ_TOOL,
                "description": format!("{read} by name, in parts of about 6,000 characters."),
                "parameters": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "description": "The file's name, as library_search or the prompt shows it." },
                        "part": { "type": "integer", "description": "Which part, from 1. Default 1." }
                    },
                    "required": ["name"]
                }
            }
        }),
    ]
}

/// Runs a library tool over the assistant's own files (`own`) and the chat's
/// project. A project file named like one of the assistant's is told apart.
pub fn run(
    conn: &Connection,
    data_dir: &Path,
    p: Option<&Project>,
    own: Vec<(String, String)>,
    name: &str,
    args: &Value,
) -> (bool, String) {
    let mut texts = own;
    let mine = texts.len();
    for (label, text) in p
        .map(|p| self::texts(conn, data_dir, p))
        .unwrap_or_default()
    {
        let taken = texts[..mine].iter().any(|(l, _)| *l == label);
        let label = if taken {
            format!("project/{label}")
        } else {
            label
        };
        texts.push((label, text));
    }
    match name {
        SEARCH_TOOL => {
            let q = args.get("query").and_then(Value::as_str).unwrap_or("");
            let out = search_texts(&texts, q);
            (!out.starts_with("Error"), out)
        }
        READ_TOOL => {
            let n = args.get("name").and_then(Value::as_str).unwrap_or("");
            let part = args.get("part").and_then(Value::as_u64).unwrap_or(1) as usize;
            let out = read_text(&texts, n, part);
            (!out.starts_with("Error"), out)
        }
        _ => (false, format!("Error: unknown library tool {name}.")),
    }
}

/// Whether the library has anything to search beyond pinned files.
pub fn worth_offering(conn: &Connection, data_dir: &Path, p: &Project) -> bool {
    p.files.iter().any(|f| f.unpinned)
        || !sources(data_dir, &p.id).is_empty()
        || made(conn, data_dir, &p.id).is_ok_and(|m| m.iter().any(|i| i.kind == "made"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts() -> Vec<(String, String)> {
        vec![
            (
                "spec.pdf".into(),
                format!(
                    "# Garden spec\n\nBeds are 1.2 by 2.4 metres.\n\n{}\n\nDrip irrigation runs at 2 litres per hour per emitter.",
                    "Filler paragraph about soil. ".repeat(400)
                ),
            ),
            (
                "beds-2026.md".into(),
                "Bed 1: tomatoes and basil.\n\nBed 2: beans.".into(),
            ),
        ]
    }

    #[test]
    fn search_finds_passages_and_names_the_file() {
        let out = search_texts(&texts(), "drip irrigation litres");
        assert!(out.starts_with("[spec.pdf · part "), "{out}");
        assert!(out.contains("2 litres per hour"));
        assert!(!out.contains("Filler paragraph about soil. Filler paragraph about soil. Filler paragraph about soil. Filler paragraph about soil. Filler paragraph about soil. Filler paragraph about soil. Filler paragraph about soil. Filler paragraph about soil. Filler paragraph about soil. Filler paragraph about soil. Filler paragraph about soil. Filler paragraph about soil. Filler paragraph about soil. Filler paragraph about soil. Filler"), "snippets stay short");
        let out = search_texts(&texts(), "tomatoes");
        assert!(out.starts_with("[beds-2026.md"), "{out}");
        assert!(search_texts(&texts(), "zucchini").starts_with("Nothing in the library"));
        assert!(search_texts(&texts(), " ? ").starts_with("Error"));
    }

    #[test]
    fn read_comes_in_parts() {
        let t = texts();
        let first = read_text(&t, "spec.pdf", 1);
        assert!(first.starts_with("spec.pdf:\n# Garden spec"));
        assert!(
            first.contains("[Part 1 of 2. Read part 2 next"),
            "{}",
            &first[first.len() - 80..]
        );
        let last = read_text(&t, "SPEC.PDF", 9);
        assert!(last.contains("Part 2 of 2, the last") && last.contains("2 litres"));
        assert_eq!(
            read_text(&t, "beds-2026.md", 1),
            "beds-2026.md:\nBed 1: tomatoes and basil.\n\nBed 2: beans."
        );
        assert!(read_text(&t, "nope.md", 1).contains("It has: spec.pdf, beds-2026.md"));
    }

    #[test]
    fn image_paths_come_from_the_saved_line() {
        assert_eq!(
            saved_image_path("Saved images/fox.png (96×64, 12 KB) with x").as_deref(),
            Some("images/fox.png")
        );
        assert_eq!(saved_image_path("Error: no backend"), None);
    }

    #[test]
    fn made_lists_written_files_and_images_that_exist() {
        let conn = db::open_in_memory().unwrap();
        let data = std::env::temp_dir().join(format!("oh-lib-{}", uuid::Uuid::new_v4()));
        let folder = data.join("garden");
        std::fs::create_dir_all(folder.join("images")).unwrap();
        std::fs::write(folder.join("beds.md"), "# Bed plan\nTomatoes.").unwrap();
        std::fs::write(folder.join("images/fox.png"), [0u8; 10]).unwrap();
        let p = crate::projects::create(
            &conn,
            crate::projects::ProjectDraft {
                name: "Garden".into(),
                workspace: Some(folder.to_string_lossy().into()),
                ..Default::default()
            },
        )
        .unwrap();
        let chat = crate::projects::new_chat(&conn, &p.id, None).unwrap();
        let call = |id: &str, path: &str| db::StoredToolCall {
            id: id.into(),
            name: "write_file".into(),
            arguments: json!({ "path": path, "content": "x" }),
            parse_error: None,
            diff: None,
            note: None,
        };
        db::insert_message_with(
            &conn,
            &chat.id,
            "assistant",
            "",
            None,
            db::MessageExtras {
                tool_calls: Some(vec![call("c1", "beds.md"), call("c2", "gone.md")]),
                ..Default::default()
            },
        )
        .unwrap();
        db::insert_message_with(
            &conn,
            &chat.id,
            "assistant",
            "",
            None,
            db::MessageExtras {
                tool_calls: Some(vec![call("c3", "beds.md")]),
                ..Default::default()
            },
        )
        .unwrap();
        db::insert_message_with(
            &conn,
            &chat.id,
            "tool",
            "Saved images/fox.png (96×64, 1 KB) with z.",
            None,
            db::MessageExtras {
                tool_call_id: Some("c4".into()),
                tool_name: Some("image_generate".into()),
                tool_ok: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        let items = made(&conn, &data, &p.id).unwrap();
        let names: Vec<(&str, &str, u32)> = items
            .iter()
            .map(|i| (i.kind.as_str(), i.name.as_str(), i.edits))
            .collect();
        assert!(names.contains(&("made", "beds.md", 2)), "{names:?}");
        assert!(names.contains(&("image", "fox.png", 1)), "{names:?}");
        assert!(
            !names.iter().any(|n| n.1 == "gone.md"),
            "missing files are left out"
        );
        let beds = items.iter().find(|i| i.name == "beds.md").unwrap();
        assert_eq!(beds.summary, "Bed plan");
        assert_eq!(beds.chat_id.as_deref(), Some(chat.id.as_str()));

        let out = run(
            &conn,
            &data,
            Some(&p),
            vec![("beds.md".into(), "Tomatoes like sun.".into())],
            SEARCH_TOOL,
            &json!({ "query": "tomatoes" }),
        );
        assert!(out.0 && out.1.contains("[beds.md"), "{out:?}");
        assert!(out.1.contains("[project/beds.md"), "{out:?}");
        assert!(worth_offering(&conn, &data, &p));
    }
}
