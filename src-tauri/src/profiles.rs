//! Agent profiles: a saved system prompt, default model, and the set of tools
//! an agent may use. A chat can be tied to one profile.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub system_prompt: String,
    /// `backend::model` to switch to when the profile is picked.
    pub model: Option<String>,
    /// Used for planning and for read-only exploration (`list_dir`, `glob`,
    /// `grep`, `read_file`). Empty means the chat model.
    #[serde(default)]
    pub fast_model: Option<String>,
    /// Used for edits, the step after exploration, and retries of a failure.
    /// Empty means the chat model.
    #[serde(default)]
    pub heavy_model: Option<String>,
    /// Shell command run after a turn changes files, for example `npm test`.
    #[serde(default)]
    pub verify_command: Option<String>,
    /// Extra attempts after a failed verify command. `None` means the default.
    #[serde(default)]
    pub verify_max_retries: Option<u32>,
    /// When true, `write_file` and `search_replace` wait for review instead of
    /// touching the workspace. Chats can override this.
    #[serde(default)]
    pub review_edits: bool,
    /// When true, each turn starts in plan mode: read-only tools, then a plan
    /// the user approves before anything runs. Chats can override this.
    #[serde(default)]
    pub plan_first: bool,
    pub use_tools: bool,
    /// Tool names the agent may call. `None` allows every tool. An entry
    /// ending in `__*` allows every tool from that MCP server.
    pub allowed_tools: Option<Vec<String>>,
    /// An emoji shown beside the assistant's name.
    #[serde(default)]
    pub icon: Option<String>,
}

impl Profile {
    pub fn verify_limit(&self) -> u32 {
        self.verify_max_retries
            .unwrap_or(crate::verify::DEFAULT_MAX_RETRIES)
            .min(10)
    }

    pub fn allows(&self, tool: &str) -> bool {
        match &self.allowed_tools {
            None => true,
            Some(list) => list.iter().any(|a| match a.strip_suffix('*') {
                Some(prefix) => tool.starts_with(prefix),
                None => a == tool,
            }),
        }
    }
}

pub fn list(conn: &Connection) -> AppResult<Vec<Profile>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, system_prompt, model, use_tools, allowed_tools, fast_model, heavy_model, verify_command, verify_max_retries, review_edits, plan_first, icon FROM profiles ORDER BY name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Option<Profile>> {
    Ok(conn
        .query_row(
            "SELECT id, name, system_prompt, model, use_tools, allowed_tools, fast_model, heavy_model, verify_command, verify_max_retries, review_edits, plan_first, icon FROM profiles WHERE id = ?1",
            params![id],
            row,
        )
        .optional()?)
}

fn clean_opt(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Profile> {
    let allowed: Option<String> = r.get(5)?;
    let retries: Option<i64> = r.get(9)?;
    let review: i64 = r.get(10)?;
    let plan_first: i64 = r.get(11)?;
    Ok(Profile {
        id: r.get(0)?,
        name: r.get(1)?,
        system_prompt: r.get(2)?,
        model: r.get(3)?,
        use_tools: r.get(4)?,
        allowed_tools: allowed.and_then(|a| serde_json::from_str(&a).ok()),
        fast_model: r.get(6)?,
        heavy_model: r.get(7)?,
        verify_command: r.get(8)?,
        verify_max_retries: retries.map(|n| n as u32),
        review_edits: review != 0,
        plan_first: plan_first != 0,
        icon: r.get(12)?,
    })
}

/// Inserts or updates. An empty id creates a new profile; the saved one is returned.
pub fn save(conn: &Connection, mut p: Profile) -> AppResult<Profile> {
    p.name = p.name.trim().to_string();
    if p.name.is_empty() {
        return Err(AppError::Other("give the assistant a name".into()));
    }
    if p.id.is_empty() {
        p.id = uuid::Uuid::new_v4().to_string();
    }
    p.model = clean_opt(p.model);
    p.fast_model = clean_opt(p.fast_model);
    p.heavy_model = clean_opt(p.heavy_model);
    p.verify_command = clean_opt(p.verify_command);
    p.icon = clean_opt(p.icon).map(|i| i.chars().take(8).collect());
    if let Some(n) = p.verify_max_retries {
        p.verify_max_retries = Some(n.min(10));
    }
    let allowed = p
        .allowed_tools
        .as_ref()
        .map(|a| serde_json::to_string(a).unwrap_or_default());
    conn.execute(
        "INSERT INTO profiles (id, name, system_prompt, model, use_tools, allowed_tools, created_at,
                               fast_model, heavy_model, verify_command, verify_max_retries, review_edits, plan_first, icon)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, system_prompt = excluded.system_prompt,
           model = excluded.model, use_tools = excluded.use_tools, allowed_tools = excluded.allowed_tools,
           fast_model = excluded.fast_model, heavy_model = excluded.heavy_model,
           verify_command = excluded.verify_command, verify_max_retries = excluded.verify_max_retries,
           review_edits = excluded.review_edits, plan_first = excluded.plan_first,
           icon = excluded.icon",
        params![
            p.id,
            p.name,
            p.system_prompt,
            p.model,
            p.use_tools,
            allowed,
            chrono::Utc::now().to_rfc3339(),
            p.fast_model,
            p.heavy_model,
            p.verify_command,
            p.verify_max_retries.map(|n| n as i64),
            p.review_edits,
            p.plan_first,
            p.icon,
        ],
    )?;
    Ok(p)
}

pub fn delete(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE conversations SET profile_id = NULL WHERE profile_id = ?1",
        params![id],
    )?;
    conn.execute("DELETE FROM profiles WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn for_conversation(conn: &Connection, conversation_id: &str) -> AppResult<Option<Profile>> {
    let id: Option<String> = conn
        .query_row(
            "SELECT profile_id FROM conversations WHERE id = ?1",
            params![conversation_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    match id {
        Some(id) => get(conn, &id),
        None => Ok(None),
    }
}

pub fn set_for_conversation(
    conn: &Connection,
    conversation_id: &str,
    profile_id: Option<&str>,
) -> AppResult<()> {
    conn.execute(
        "UPDATE conversations SET profile_id = ?2 WHERE id = ?1",
        params![conversation_id, profile_id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn sample() -> Profile {
        Profile {
            id: String::new(),
            name: " Reviewer ".into(),
            system_prompt: "Review code.".into(),
            model: Some("ollama::qwen3".into()),
            fast_model: None,
            heavy_model: None,
            verify_command: None,
            verify_max_retries: None,
            review_edits: false,
            plan_first: false,
            icon: None,
            use_tools: true,
            allowed_tools: Some(vec!["read_file".into(), "github__*".into()]),
        }
    }

    #[test]
    fn allow_list_matching() {
        let p = sample();
        assert!(p.allows("read_file"));
        assert!(p.allows("github__create_issue"));
        assert!(!p.allows("run_shell"));
        let all = Profile {
            allowed_tools: None,
            ..p
        };
        assert!(all.allows("run_shell"));
    }

    #[test]
    fn crud_and_conversation_link() {
        let conn = db::open_in_memory().unwrap();
        let p = save(&conn, sample()).unwrap();
        assert!(!p.id.is_empty());
        assert_eq!(p.name, "Reviewer");
        let c = db::create_conversation(&conn, None, None).unwrap();
        set_for_conversation(&conn, &c.id, Some(&p.id)).unwrap();
        assert_eq!(for_conversation(&conn, &c.id).unwrap(), Some(p.clone()));

        let edited = save(
            &conn,
            Profile {
                system_prompt: "Be brief.".into(),
                allowed_tools: None,
                ..p.clone()
            },
        )
        .unwrap();
        assert_eq!(list(&conn).unwrap(), vec![edited]);

        delete(&conn, &p.id).unwrap();
        assert!(list(&conn).unwrap().is_empty());
        assert_eq!(for_conversation(&conn, &c.id).unwrap(), None);
        assert!(
            save(
                &conn,
                Profile {
                    name: "  ".into(),
                    ..sample()
                }
            )
            .is_err()
        );
    }

    #[test]
    fn router_and_verify_fields_roundtrip_and_old_json_still_parses() {
        let conn = db::open_in_memory().unwrap();
        let saved = save(
            &conn,
            Profile {
                fast_model: Some(" ollama::fast ".into()),
                heavy_model: Some("ollama::heavy".into()),
                verify_command: Some(" npm test ".into()),
                verify_max_retries: Some(99),
                ..sample()
            },
        )
        .unwrap();
        assert_eq!(saved.fast_model.as_deref(), Some("ollama::fast"));
        assert_eq!(saved.verify_command.as_deref(), Some("npm test"));
        assert_eq!(saved.verify_max_retries, Some(10));
        assert_eq!(saved.verify_limit(), 10);
        assert_eq!(list(&conn).unwrap()[0], saved);

        let legacy: Profile = serde_json::from_str(
            r#"{"id":"1","name":"A","systemPrompt":"","model":"ollama::m","useTools":true,"allowedTools":null}"#,
        )
        .unwrap();
        assert!(legacy.fast_model.is_none());
        assert!(legacy.heavy_model.is_none());
        assert!(legacy.verify_command.is_none());
        assert!(!legacy.review_edits);
        assert_eq!(legacy.verify_limit(), 2);
    }

    #[test]
    fn review_edits_round_trips() {
        let conn = db::open_in_memory().unwrap();
        let saved = save(
            &conn,
            Profile {
                review_edits: true,
                plan_first: false,
                ..sample()
            },
        )
        .unwrap();
        assert!(saved.review_edits);
        assert!(list(&conn).unwrap()[0].review_edits);
    }

    #[test]
    fn plan_first_round_trips() {
        let conn = db::open_in_memory().unwrap();
        let saved = save(
            &conn,
            Profile {
                plan_first: true,
                ..sample()
            },
        )
        .unwrap();
        assert!(saved.plan_first);
        assert!(get(&conn, &saved.id).unwrap().unwrap().plan_first);
    }
}
