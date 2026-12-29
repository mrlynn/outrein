//! Personal context that follows the person from chat to chat: an "About
//! you" note they write, and memories. A model can suggest a memory with the
//! `remember` tool, which asks before saving by default; the person lists,
//! edits, pins, scopes and deletes memories in Memory.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db;
use crate::error::{AppError, AppResult};

const KEY: &str = "memory";
pub const REMEMBER_TOOL: &str = "remember";
pub const MAX_ABOUT: usize = 4_000;
pub const MAX_MEMORY: usize = 500;
pub const MAX_NAME: usize = 60;
/// Memories share this many characters of the prompt, newest first.
pub const MEMORY_BUDGET: usize = 6_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MemorySettings {
    /// What the person likes to be called. Greetings use it, and so do models.
    pub name: String,
    /// What the person wants every model to know about them.
    pub about_you: String,
    /// How they like answers: tone, length, format.
    pub style: String,
    /// Sends memories with each chat.
    pub use_memories: bool,
    /// Offers the `remember` tool, so models can suggest memories.
    pub suggest: bool,
    /// Lets models look back at earlier chats (recall.rs).
    pub past_chats: bool,
}

impl Default for MemorySettings {
    fn default() -> Self {
        Self {
            name: String::new(),
            about_you: String::new(),
            style: String::new(),
            use_memories: true,
            suggest: true,
            past_chats: true,
        }
    }
}

pub fn load(conn: &Connection) -> AppResult<MemorySettings> {
    Ok(db::get_setting(conn, KEY)?
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default())
}

pub fn save(conn: &Connection, mut s: MemorySettings) -> AppResult<MemorySettings> {
    s.name = s.name.split_whitespace().collect::<Vec<_>>().join(" ");
    s.about_you = s.about_you.trim().to_string();
    s.style = s.style.trim().to_string();
    if s.name.chars().count() > MAX_NAME {
        return Err(AppError::Other(format!(
            "Keep the name under {MAX_NAME} characters."
        )));
    }
    if s.about_you.chars().count() > MAX_ABOUT || s.style.chars().count() > MAX_ABOUT {
        return Err(AppError::Other(format!(
            "Keep each box under {MAX_ABOUT} characters."
        )));
    }
    let json = serde_json::to_string(&s).map_err(|e| AppError::Other(e.to_string()))?;
    db::set_setting(conn, KEY, &json)?;
    Ok(s)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    pub id: String,
    pub text: String,
    /// The chat a model suggested it in; `None` when the person added it.
    pub conversation_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub pinned: bool,
    /// `None` means Everywhere. Otherwise only that project's chats.
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub last_used_at: Option<String>,
    /// `person`, `chat`, or `dream`.
    #[serde(default = "default_source")]
    pub source_kind: String,
    #[serde(default)]
    pub source_id: Option<String>,
    /// Chat title, night date, or "Added by you". Filled when listing.
    #[serde(default)]
    pub source_label: Option<String>,
}

fn default_source() -> String {
    "person".into()
}

const COLS: &str = "id, text, conversation_id, created_at, updated_at, pinned, project_id, last_used_at, source_kind, source_id";

fn clean(text: &str) -> AppResult<String> {
    let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        return Err(AppError::Other("A memory can't be empty.".into()));
    }
    if t.chars().count() > MAX_MEMORY {
        return Err(AppError::Other(format!(
            "Keep a memory under {MAX_MEMORY} characters: one fact per memory."
        )));
    }
    Ok(t)
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Memory> {
    Ok(Memory {
        id: r.get(0)?,
        text: r.get(1)?,
        conversation_id: r.get(2)?,
        created_at: r.get(3)?,
        updated_at: r.get(4)?,
        pinned: r.get::<_, i64>(5)? != 0,
        project_id: r.get(6)?,
        last_used_at: r.get(7)?,
        source_kind: r
            .get::<_, Option<String>>(8)?
            .unwrap_or_else(default_source),
        source_id: r.get(9)?,
        source_label: None,
    })
}

fn with_label(conn: &Connection, mut m: Memory) -> Memory {
    m.source_label = Some(source_label(conn, &m));
    m
}

fn source_label(conn: &Connection, m: &Memory) -> String {
    match m.source_kind.as_str() {
        "dream" => {
            if let Some(id) = m.source_id.as_deref().filter(|s| *s != "sleep")
                && let Some(started) = conn
                    .query_row(
                        "SELECT started_at FROM sleep_nights WHERE id = ?1",
                        [id],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()
                    .ok()
                    .flatten()
            {
                return format!("Dream · {}", started.get(..10).unwrap_or(&started));
            }
            "Dream".into()
        }
        "chat" => {
            if let Some(id) = m.source_id.as_deref().or(m.conversation_id.as_deref())
                && let Some(title) = conn
                    .query_row("SELECT title FROM conversations WHERE id = ?1", [id], |r| {
                        r.get::<_, String>(0)
                    })
                    .optional()
                    .ok()
                    .flatten()
            {
                return title;
            }
            "A chat".into()
        }
        _ => "Added by you".into(),
    }
}

/// Newest first, pinned ones ahead of the rest.
pub fn list(conn: &Connection) -> AppResult<Vec<Memory>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLS} FROM memories ORDER BY pinned DESC, created_at DESC, rowid DESC"
    ))?;
    let rows = stmt.query_map([], row)?;
    let mut out = Vec::new();
    for m in rows {
        out.push(with_label(conn, m?));
    }
    Ok(out)
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Option<Memory>> {
    let m = conn
        .query_row(
            &format!("SELECT {COLS} FROM memories WHERE id = ?1"),
            [id],
            row,
        )
        .optional()?;
    Ok(m.map(|m| with_label(conn, m)))
}

/// Memories a chat may use: Everywhere, plus those scoped to its project.
/// Recipe chats that keep global memory out skip Everywhere. Chat omits skip
/// a memory the person left out of this chat.
pub fn list_for_chat(conn: &Connection, conversation_id: &str) -> AppResult<Vec<Memory>> {
    let project = crate::projects::for_chat(conn, conversation_id)?.map(|p| p.id);
    let exclude_global = crate::recipes::excludes_memory(conn, conversation_id);
    let omitted = crate::seen::omitted(conn, conversation_id, "memory")?;
    let mut all = list(conn)?;
    all.retain(|m| {
        if omitted.iter().any(|id| id == &m.id) {
            return false;
        }
        match m.project_id.as_deref() {
            None => !exclude_global,
            Some(pid) => project.as_deref() == Some(pid),
        }
    });
    Ok(all)
}

pub fn list_for_project(conn: &Connection, project_id: &str) -> AppResult<Vec<Memory>> {
    let mut all = list(conn)?;
    all.retain(|m| m.project_id.as_deref().is_none_or(|p| p == project_id));
    Ok(all)
}

/// Saves a memory. Saving one that is already there, ignoring case, returns
/// the existing one.
pub fn add(conn: &Connection, text: &str, conversation_id: Option<&str>) -> AppResult<Memory> {
    let text = clean(text)?;
    if let Some(existing) = conn
        .query_row(
            &format!("SELECT {COLS} FROM memories WHERE lower(text) = lower(?1)"),
            [&text],
            row,
        )
        .optional()?
    {
        return Ok(with_label(conn, existing));
    }
    let ts = db::now();
    let (source_kind, source_id) = match conversation_id {
        None => ("person".into(), None),
        Some("sleep") => ("dream".into(), Some("sleep".into())),
        Some(id) => ("chat".into(), Some(id.to_string())),
    };
    let m = Memory {
        id: uuid::Uuid::new_v4().to_string(),
        text,
        conversation_id: conversation_id.map(str::to_string),
        created_at: ts.clone(),
        updated_at: ts,
        pinned: false,
        project_id: None,
        last_used_at: None,
        source_kind,
        source_id,
        source_label: None,
    };
    conn.execute(
        "INSERT INTO memories (id, text, conversation_id, created_at, updated_at, pinned, project_id, last_used_at, source_kind, source_id)
         VALUES (?1, ?2, ?3, ?4, ?5, 0, NULL, NULL, ?6, ?7)",
        params![
            m.id,
            m.text,
            m.conversation_id,
            m.created_at,
            m.updated_at,
            m.source_kind,
            m.source_id
        ],
    )?;
    Ok(with_label(conn, m))
}

pub fn pin(conn: &Connection, id: &str, pinned: bool) -> AppResult<()> {
    conn.execute(
        "UPDATE memories SET pinned = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, pinned as i64, db::now()],
    )?;
    Ok(())
}

/// `None` scopes the memory to Everywhere.
pub fn set_scope(conn: &Connection, id: &str, project_id: Option<&str>) -> AppResult<()> {
    if let Some(pid) = project_id
        && crate::projects::get(conn, pid)?.is_none()
    {
        return Err(AppError::Other("That project no longer exists.".into()));
    }
    conn.execute(
        "UPDATE memories SET project_id = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, project_id, db::now()],
    )?;
    Ok(())
}

pub fn touch_used(conn: &Connection, ids: &[String]) -> AppResult<()> {
    let ts = db::now();
    for id in ids {
        conn.execute(
            "UPDATE memories SET last_used_at = ?2 WHERE id = ?1",
            params![id, ts],
        )?;
    }
    Ok(())
}

pub fn update(conn: &Connection, id: &str, text: &str) -> AppResult<()> {
    let text = clean(text)?;
    conn.execute(
        "UPDATE memories SET text = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, text, db::now()],
    )?;
    Ok(())
}

pub fn delete(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM memories WHERE id = ?1", [id])?;
    Ok(())
}

pub fn clear(conn: &Connection) -> AppResult<()> {
    conn.execute("DELETE FROM memories", [])?;
    Ok(())
}

/// What every chat's system prompt gets from the person: About you, how
/// they like answers, and memories. `None` when there is nothing to send.
#[cfg(test)]
pub fn prompt(settings: &MemorySettings, memories: &[Memory]) -> Option<String> {
    prompt_within(settings, memories, usize::MAX)
}

/// The same, within `budget` characters (see `budget.rs`). About you and
/// style come first; memories fill what is left, newest-first order kept.
pub fn prompt_within(
    settings: &MemorySettings,
    memories: &[Memory],
    budget: usize,
) -> Option<String> {
    let mut parts = Vec::new();
    let mut left = budget;
    if !settings.name.is_empty() {
        let line = format!(
            "The person you are helping likes to be called {}.",
            settings.name
        );
        left = left.saturating_sub(line.chars().count());
        parts.push(line);
    }
    if !settings.about_you.is_empty() {
        let about =
            crate::budget::clip(&settings.about_you, left.saturating_mul(2) / 3, "About you");
        left = left.saturating_sub(about.chars().count());
        parts.push(format!(
            "About the person you are helping, in their words:\n{about}"
        ));
    }
    if !settings.style.is_empty() && left > 0 {
        let style = crate::budget::clip(&settings.style, left / 2, "Style");
        left = left.saturating_sub(style.chars().count());
        parts.push(format!("How they like answers:\n{style}"));
    }
    if settings.use_memories && !memories.is_empty() {
        let mut left = left.min(MEMORY_BUDGET);
        let mut lines = Vec::new();
        for m in memories {
            let n = m.text.chars().count() + 3;
            if n > left {
                break;
            }
            left -= n;
            lines.push(format!("- {}", m.text));
        }
        if !lines.is_empty() {
            parts.push(format!(
                "Things you remember about them from earlier chats. Use them when they help; don't recite them:\n{}",
                lines.join("\n")
            ));
        }
    }
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

/// The prompt from the database, for one turn.
pub fn prompt_from(conn: &Connection) -> AppResult<Option<String>> {
    prompt_from_within(conn, usize::MAX)
}

pub fn prompt_from_within(conn: &Connection, budget: usize) -> AppResult<Option<String>> {
    let s = load(conn)?;
    let memories = if s.use_memories {
        list(conn)?
            .into_iter()
            .filter(|m| m.project_id.is_none())
            .collect()
    } else {
        vec![]
    };
    Ok(prompt_within(&s, &memories, budget))
}

/// Prompt text for one chat, plus the memories that went in and those that
/// did not fit.
pub fn prompt_for_chat(
    conn: &Connection,
    conversation_id: &str,
    budget: usize,
) -> AppResult<(Option<String>, Vec<Memory>, Vec<Memory>)> {
    let s = load(conn)?;
    let memories = if s.use_memories {
        list_for_chat(conn, conversation_id)?
    } else {
        vec![]
    };
    let (text, used, dropped) = split_within(&s, &memories, budget);
    if !used.is_empty() {
        let ids: Vec<String> = used.iter().map(|m| m.id.clone()).collect();
        touch_used(conn, &ids)?;
    }
    Ok((text, used, dropped))
}

pub fn prompt_for_project(
    conn: &Connection,
    project_id: &str,
    budget: usize,
) -> AppResult<Option<String>> {
    let s = load(conn)?;
    let memories = if s.use_memories {
        list_for_project(conn, project_id)?
    } else {
        vec![]
    };
    Ok(prompt_within(&s, &memories, budget))
}

fn split_within(
    settings: &MemorySettings,
    memories: &[Memory],
    budget: usize,
) -> (Option<String>, Vec<Memory>, Vec<Memory>) {
    let text = prompt_within(settings, memories, budget);
    if !settings.use_memories {
        return (text, vec![], memories.to_vec());
    }
    // Replay the same budget walk so the inspector lists who fitted.
    let mut left = budget;
    if !settings.name.is_empty() {
        left = left.saturating_sub(
            format!(
                "The person you are helping likes to be called {}.",
                settings.name
            )
            .chars()
            .count(),
        );
    }
    if !settings.about_you.is_empty() {
        let about =
            crate::budget::clip(&settings.about_you, left.saturating_mul(2) / 3, "About you");
        left = left.saturating_sub(about.chars().count());
    }
    if !settings.style.is_empty() && left > 0 {
        let style = crate::budget::clip(&settings.style, left / 2, "Style");
        left = left.saturating_sub(style.chars().count());
    }
    let mut used = Vec::new();
    if settings.use_memories && !memories.is_empty() {
        let mut left = left.min(MEMORY_BUDGET);
        for m in memories {
            let n = m.text.chars().count() + 3;
            if n > left {
                break;
            }
            left -= n;
            used.push(m.clone());
        }
    }
    let dropped = memories
        .iter()
        .filter(|m| !used.iter().any(|u| u.id == m.id))
        .cloned()
        .collect();
    (text, used, dropped)
}

/// Offered when memories are on and suggestions are allowed.
pub fn offered(conn: &Connection) -> AppResult<bool> {
    let s = load(conn)?;
    Ok(s.use_memories && s.suggest)
}

pub fn tool_def() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": REMEMBER_TOOL,
            "description": "Save one lasting fact about the person to memory, so later chats know it: a preference, their role, a project, a tool they use. Only for things that will still matter in other chats, never secrets, and only when they said it or clearly implied it. The person approves each one.",
            "parameters": {
                "type": "object",
                "required": ["memory"],
                "properties": {
                    "memory": {
                        "type": "string",
                        "description": "One short sentence in the third person, such as \"Prefers TypeScript over JavaScript.\""
                    }
                }
            }
        }
    })
}

/// Runs a `remember` call the person allowed.
pub fn run(conn: &Connection, conversation_id: &str, args: &Value) -> (bool, String) {
    let Some(text) = args.get("memory").and_then(Value::as_str) else {
        return (false, "Error: `memory` is required.".into());
    };
    match add(conn, text, Some(conversation_id)) {
        Ok(m) => (
            true,
            format!(
                "Saved to memory: \"{}\". The person can see and change it in Memory.",
                m.text
            ),
        ),
        Err(e) => (false, format!("Error: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_default_and_round_trip() {
        let conn = db::open_in_memory().unwrap();
        let s = load(&conn).unwrap();
        assert!(s.use_memories && s.suggest && s.about_you.is_empty());
        let saved = save(
            &conn,
            MemorySettings {
                name: "  Michael   ".into(),
                about_you: "  I'm a developer advocate. ".into(),
                style: "Short answers.".into(),
                use_memories: true,
                suggest: false,
                past_chats: false,
            },
        )
        .unwrap();
        assert_eq!(saved.about_you, "I'm a developer advocate.");
        assert_eq!(saved.name, "Michael");
        assert_eq!(load(&conn).unwrap(), saved);
        assert!(!offered(&conn).unwrap());
        assert!(
            save(
                &conn,
                MemorySettings {
                    about_you: "x".repeat(MAX_ABOUT + 1),
                    ..Default::default()
                }
            )
            .is_err()
        );
    }

    #[test]
    fn add_edit_delete_and_dedupe() {
        let conn = db::open_in_memory().unwrap();
        let a = add(&conn, "  Prefers   MUI over Tailwind. ", None).unwrap();
        assert_eq!(a.text, "Prefers MUI over Tailwind.");
        let again = add(&conn, "prefers mui over tailwind.", Some("c1")).unwrap();
        assert_eq!(again.id, a.id);
        let chat = db::create_conversation(&conn, None, None).unwrap();
        let b = add(&conn, "Uses Ollama on a Mac Studio.", Some(&chat.id)).unwrap();
        assert_eq!(list(&conn).unwrap().len(), 2);
        update(&conn, &b.id, "Uses Ollama and LM Studio.").unwrap();
        assert!(update(&conn, &b.id, " ").is_err());
        assert!(add(&conn, &"x".repeat(MAX_MEMORY + 1), None).is_err());
        delete(&conn, &a.id).unwrap();
        let left = list(&conn).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].text, "Uses Ollama and LM Studio.");
        // Deleting the chat keeps what was learned in it.
        db::delete_conversation(&conn, &chat.id).unwrap();
        assert_eq!(list(&conn).unwrap().len(), 1);
        clear(&conn).unwrap();
        assert!(list(&conn).unwrap().is_empty());
    }

    #[test]
    fn prompt_has_about_style_and_memories_within_budget() {
        let mem = |t: &str| Memory {
            id: t.into(),
            text: t.into(),
            conversation_id: None,
            created_at: String::new(),
            updated_at: String::new(),
            pinned: false,
            project_id: None,
            last_used_at: None,
            source_kind: "person".into(),
            source_id: None,
            source_label: None,
        };
        let mut s = MemorySettings::default();
        assert!(prompt(&s, &[]).is_none());
        s.about_you = "I live in Pennsylvania.".into();
        s.style = "Plain language.".into();
        let big = "y".repeat(MEMORY_BUDGET);
        let memories = vec![mem("Prefers metric units."), mem(&big)];
        let p = prompt(&s, &memories).unwrap();
        assert!(p.contains("I live in Pennsylvania."));
        assert!(p.contains("How they like answers:\nPlain language."));
        assert!(p.contains("- Prefers metric units."));
        assert!(!p.contains(&big));
        s.use_memories = false;
        assert!(!prompt(&s, &memories).unwrap().contains("Prefers metric"));
    }

    #[test]
    fn remember_tool_saves_and_reports() {
        let conn = db::open_in_memory().unwrap();
        let (ok, out) = run(
            &conn,
            "c1",
            &json!({"memory": "Keeps a notebook of garden notes."}),
        );
        assert!(ok, "{out}");
        assert!(out.contains("Memory"));
        assert_eq!(
            list(&conn).unwrap()[0].conversation_id.as_deref(),
            Some("c1")
        );
        let (ok, _) = run(&conn, "c1", &json!({}));
        assert!(!ok);
        assert_eq!(tool_def()["function"]["name"], REMEMBER_TOOL);
    }

    #[test]
    fn pin_scope_and_project_exclusion() {
        let conn = db::open_in_memory().unwrap();
        let garden = crate::projects::create(
            &conn,
            crate::projects::ProjectDraft {
                name: "Garden".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let kitchen = crate::projects::create(
            &conn,
            crate::projects::ProjectDraft {
                name: "Kitchen".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let everywhere = add(&conn, "Prefers metric units.", None).unwrap();
        let scoped = add(&conn, "Water the raised beds on Sundays.", None).unwrap();
        pin(&conn, &scoped.id, true).unwrap();
        set_scope(&conn, &scoped.id, Some(&garden.id)).unwrap();
        update(&conn, &everywhere.id, "Prefers metric units in recipes.").unwrap();

        let garden_chat = crate::projects::new_chat(&conn, &garden.id, None).unwrap();
        let kitchen_chat = crate::projects::new_chat(&conn, &kitchen.id, None).unwrap();
        let outside = db::create_conversation(&conn, None, None).unwrap();

        let in_garden: Vec<_> = list_for_chat(&conn, &garden_chat.id)
            .unwrap()
            .into_iter()
            .map(|m| m.text)
            .collect();
        assert!(in_garden.iter().any(|t| t.contains("raised beds")));
        assert!(in_garden.iter().any(|t| t.contains("metric")));
        assert_eq!(in_garden[0], "Water the raised beds on Sundays.");

        let in_kitchen: Vec<_> = list_for_chat(&conn, &kitchen_chat.id)
            .unwrap()
            .into_iter()
            .map(|m| m.text)
            .collect();
        assert!(!in_kitchen.iter().any(|t| t.contains("raised beds")));
        assert!(in_kitchen.iter().any(|t| t.contains("metric")));

        let loose: Vec<_> = list_for_chat(&conn, &outside.id)
            .unwrap()
            .into_iter()
            .map(|m| m.text)
            .collect();
        assert!(!loose.iter().any(|t| t.contains("raised beds")));

        pin(&conn, &scoped.id, false).unwrap();
        assert!(!get(&conn, &scoped.id).unwrap().unwrap().pinned);
        delete(&conn, &everywhere.id).unwrap();
        assert!(get(&conn, &everywhere.id).unwrap().is_none());
        assert_eq!(
            get(&conn, &scoped.id)
                .unwrap()
                .unwrap()
                .project_id
                .as_deref(),
            Some(garden.id.as_str())
        );
    }
}
