//! Versions of a chat turn: edit a message or retry a reply, then move
//! between the versions with ‹ n / m ›.
//!
//! A chat stays one linear list of messages, so the agent loop, export,
//! search and everything else that reads `db::list_messages` see only the
//! version on screen. Editing or retrying turn N moves turn N and everything
//! after it into a stored branch (`messages.branch_id` set) and sends the turn
//! again. A branch hangs off its *anchor*: the message just before the turn,
//! or `""` when the turn is the first in the chat. Switching versions stores
//! the visible tail as a new branch and brings the chosen one back.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::db;
use crate::error::{AppError, AppResult};

/// The versions that hang off one anchor, as the navigator shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnVersions {
    /// The message before the turn, or `""` for the chat's first turn.
    pub anchor_id: String,
    /// The first message of the visible version (a user message).
    pub turn_id: String,
    /// 1-based position of the visible version, oldest first.
    pub current: usize,
    pub total: usize,
    /// Stored branch to show for ‹, if any.
    pub prev: Option<String>,
    /// Stored branch to show for ›, if any.
    pub next: Option<String>,
}

/// Ids of the visible messages, in order, with their rowids.
fn visible(conn: &Connection, conversation_id: &str) -> AppResult<Vec<(String, i64, String)>> {
    let mut stmt = conn.prepare(
        "SELECT id, rowid, role FROM messages
         WHERE conversation_id = ?1 AND branch_id IS NULL ORDER BY rowid ASC",
    )?;
    let rows = stmt.query_map(params![conversation_id], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Moves `ids` into a new stored branch under `anchor`. Returns the branch id.
fn store(
    conn: &Connection,
    conversation_id: &str,
    anchor: &str,
    ids: &[String],
) -> AppResult<String> {
    let branch = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO message_branches (id, conversation_id, anchor_id, created_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![
            branch,
            conversation_id,
            anchor,
            chrono::Utc::now().to_rfc3339()
        ],
    )?;
    let mut stmt = conn.prepare("UPDATE messages SET branch_id = ?1 WHERE id = ?2")?;
    for id in ids {
        stmt.execute(params![branch, id])?;
    }
    Ok(branch)
}

/// Stores the turn that starts at `message_id` (a user message) and everything
/// after it, so the turn can be sent again. Returns the anchor.
pub fn branch_at(conn: &Connection, conversation_id: &str, message_id: &str) -> AppResult<String> {
    let rows = visible(conn, conversation_id)?;
    let at = rows
        .iter()
        .position(|(id, _, _)| id == message_id)
        .ok_or_else(|| AppError::Other("That message is not in this chat.".into()))?;
    if rows[at].2 != "user" {
        return Err(AppError::Other(
            "Only your own messages start a new version.".into(),
        ));
    }
    let anchor = if at == 0 {
        String::new()
    } else {
        rows[at - 1].0.clone()
    };
    let tail: Vec<String> = rows[at..].iter().map(|(id, _, _)| id.clone()).collect();
    let tx = conn.unchecked_transaction()?;
    store(&tx, conversation_id, &anchor, &tail)?;
    tx.commit()?;
    Ok(anchor)
}

/// Shows a stored branch in place of the visible version of its turn.
pub fn switch_to(conn: &Connection, conversation_id: &str, branch_id: &str) -> AppResult<()> {
    let anchor: String = conn
        .query_row(
            "SELECT anchor_id FROM message_branches WHERE id = ?1 AND conversation_id = ?2",
            params![branch_id, conversation_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| AppError::Other("That version is gone.".into()))?;
    let rows = visible(conn, conversation_id)?;
    let start = if anchor.is_empty() {
        0
    } else {
        rows.iter()
            .position(|(id, _, _)| *id == anchor)
            .map(|i| i + 1)
            .ok_or_else(|| {
                AppError::Other("That version belongs to a hidden part of the chat.".into())
            })?
    };
    let tail: Vec<String> = rows[start..].iter().map(|(id, _, _)| id.clone()).collect();
    let tx = conn.unchecked_transaction()?;
    if !tail.is_empty() {
        store(&tx, conversation_id, &anchor, &tail)?;
    }
    tx.execute(
        "UPDATE messages SET branch_id = NULL WHERE branch_id = ?1",
        params![branch_id],
    )?;
    tx.execute(
        "DELETE FROM message_branches WHERE id = ?1",
        params![branch_id],
    )?;
    tx.commit()?;
    Ok(())
}

/// The navigator for every visible turn that has more than one version.
pub fn versions(conn: &Connection, conversation_id: &str) -> AppResult<Vec<TurnVersions>> {
    let rows = visible(conn, conversation_id)?;
    // Each stored branch with its anchor and where it starts.
    let mut stmt = conn.prepare(
        "SELECT b.id, b.anchor_id, MIN(m.rowid) FROM message_branches b
         JOIN messages m ON m.branch_id = b.id
         WHERE b.conversation_id = ?1 GROUP BY b.id",
    )?;
    let stored: Vec<(String, String, i64)> = stmt
        .query_map(params![conversation_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut out = Vec::new();
    let mut anchors: Vec<&str> = stored.iter().map(|(_, a, _)| a.as_str()).collect();
    anchors.sort_unstable();
    anchors.dedup();
    for anchor in anchors {
        let start = if anchor.is_empty() {
            Some(0)
        } else {
            rows.iter()
                .position(|(id, _, _)| id == anchor)
                .map(|i| i + 1)
        };
        // The anchor is hidden, or nothing visible follows it: no navigator.
        let Some((turn_id, turn_row, _)) = start.and_then(|s| rows.get(s)) else {
            continue;
        };
        // None marks the visible version.
        let mut all: Vec<(i64, Option<&str>)> = stored
            .iter()
            .filter(|(_, a, _)| a == anchor)
            .map(|(id, _, first)| (*first, Some(id.as_str())))
            .collect();
        all.push((*turn_row, None));
        all.sort_by_key(|(first, _)| *first);
        let at = all.iter().position(|(_, id)| id.is_none()).unwrap_or(0);
        out.push(TurnVersions {
            anchor_id: anchor.to_string(),
            turn_id: turn_id.clone(),
            current: at + 1,
            total: all.len(),
            prev: at.checked_sub(1).and_then(|i| all[i].1).map(str::to_string),
            next: all.get(at + 1).and_then(|(_, id)| id.map(str::to_string)),
        });
    }
    Ok(out)
}

/// True once any turn of the chat has been edited or retried.
pub fn has_branches(conn: &Connection, conversation_id: &str) -> AppResult<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM message_branches WHERE conversation_id = ?1 LIMIT 1",
            params![conversation_id],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

fn columns(conn: &Connection, table: &str) -> AppResult<Vec<String>> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let names = stmt.query_map([], |r| r.get::<_, String>(1))?;
    Ok(names.collect::<Result<_, _>>()?)
}

/// Copies the chat, up to and including `through_id`, into a new chat that
/// keeps its model, folder and profile. Returns the new chat.
pub fn copy_to_new_chat(
    conn: &Connection,
    conversation_id: &str,
    through_id: &str,
) -> AppResult<db::Conversation> {
    let rows = visible(conn, conversation_id)?;
    let end = rows
        .iter()
        .position(|(id, _, _)| id == through_id)
        .ok_or_else(|| AppError::Other("That message is not in this chat.".into()))?;
    let title: String = conn.query_row(
        "SELECT title FROM conversations WHERE id = ?1",
        params![conversation_id],
        |r| r.get(0),
    )?;
    let new_id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn.unchecked_transaction()?;

    // Every column of the chat carries over except its identity, title, times
    // and comparison group, so settings added later come along too.
    let conv_cols: Vec<String> = columns(&tx, "conversations")?
        .into_iter()
        .filter(|c| {
            !matches!(
                c.as_str(),
                "id" | "title"
                    | "created_at"
                    | "updated_at"
                    | "compare_group"
                    | "pinned_at"
                    | "archived_at"
                    | "title_source"
                    | "import_source"
                    | "import_id"
            )
        })
        .collect();
    let list = conv_cols.join(", ");
    tx.execute(
        &format!(
            "INSERT INTO conversations (id, title, created_at, updated_at, {list})
             SELECT ?1, ?2, ?3, ?3, {list} FROM conversations WHERE id = ?4"
        ),
        params![new_id, format!("Branch · {title}"), now, conversation_id],
    )?;

    let msg_cols: Vec<String> = columns(&tx, "messages")?
        .into_iter()
        .filter(|c| !matches!(c.as_str(), "id" | "conversation_id" | "branch_id"))
        .collect();
    let list = msg_cols.join(", ");
    let sql = format!(
        "INSERT INTO messages (id, conversation_id, {list})
         SELECT ?1, ?2, {list} FROM messages WHERE id = ?3"
    );
    for (old, _, _) in &rows[..=end] {
        tx.execute(&sql, params![uuid::Uuid::new_v4().to_string(), new_id, old])?;
    }
    tx.commit()?;
    db::list_conversations(conn)?
        .into_iter()
        .find(|c| c.id == new_id)
        .ok_or_else(|| AppError::Other("The new chat was not saved.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(conn: &Connection) -> String {
        db::create_conversation(conn, Some("ollama::m".into()), None)
            .unwrap()
            .id
    }

    fn say(conn: &Connection, conv: &str, role: &str, text: &str) -> String {
        db::insert_message(conn, conv, role, text, None).unwrap().id
    }

    fn texts(conn: &Connection, conv: &str) -> Vec<String> {
        db::list_messages(conn, conv)
            .unwrap()
            .into_iter()
            .map(|m| m.content)
            .collect()
    }

    #[test]
    fn retry_keeps_the_old_reply_as_a_version() {
        let conn = db::open_in_memory().unwrap();
        let conv = chat(&conn);
        say(&conn, &conv, "user", "hi");
        say(&conn, &conv, "assistant", "hello");
        let q = say(&conn, &conv, "user", "2+2?");
        say(&conn, &conv, "assistant", "5");

        let anchor = branch_at(&conn, &conv, &q).unwrap();
        assert_eq!(texts(&conn, &conv), ["hi", "hello"]);
        // The turn is sent again.
        say(&conn, &conv, "user", "2+2?");
        say(&conn, &conv, "assistant", "4");
        assert_eq!(texts(&conn, &conv), ["hi", "hello", "2+2?", "4"]);

        let v = versions(&conn, &conv).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].anchor_id, anchor);
        assert_eq!((v[0].current, v[0].total), (2, 2));
        assert!(v[0].next.is_none());

        switch_to(&conn, &conv, v[0].prev.as_ref().unwrap()).unwrap();
        assert_eq!(texts(&conn, &conv), ["hi", "hello", "2+2?", "5"]);
        let v = versions(&conn, &conv).unwrap();
        assert_eq!((v[0].current, v[0].total), (1, 2));
        switch_to(&conn, &conv, v[0].next.as_ref().unwrap()).unwrap();
        assert_eq!(texts(&conn, &conv), ["hi", "hello", "2+2?", "4"]);
    }

    #[test]
    fn editing_the_first_message_anchors_at_the_start() {
        let conn = db::open_in_memory().unwrap();
        let conv = chat(&conn);
        let first = say(&conn, &conv, "user", "draft");
        say(&conn, &conv, "assistant", "ok");
        assert_eq!(branch_at(&conn, &conv, &first).unwrap(), "");
        assert!(texts(&conn, &conv).is_empty());
        assert!(has_branches(&conn, &conv).unwrap());
        say(&conn, &conv, "user", "final");
        say(&conn, &conv, "assistant", "done");
        let v = versions(&conn, &conv).unwrap();
        assert_eq!(
            (v[0].anchor_id.as_str(), v[0].current, v[0].total),
            ("", 2, 2)
        );
    }

    #[test]
    fn only_user_messages_start_a_version() {
        let conn = db::open_in_memory().unwrap();
        let conv = chat(&conn);
        say(&conn, &conv, "user", "hi");
        let reply = say(&conn, &conv, "assistant", "hello");
        assert!(branch_at(&conn, &conv, &reply).is_err());
    }

    #[test]
    fn versions_inside_a_hidden_version_wait_until_it_is_shown() {
        let conn = db::open_in_memory().unwrap();
        let conv = chat(&conn);
        let a = say(&conn, &conv, "user", "a");
        say(&conn, &conv, "assistant", "A1");
        let b = say(&conn, &conv, "user", "b");
        say(&conn, &conv, "assistant", "B1");
        // Retry b, then retry a: b's versions are now inside a hidden version.
        branch_at(&conn, &conv, &b).unwrap();
        say(&conn, &conv, "user", "b");
        say(&conn, &conv, "assistant", "B2");
        branch_at(&conn, &conv, &a).unwrap();
        say(&conn, &conv, "user", "a");
        say(&conn, &conv, "assistant", "A2");
        let v = versions(&conn, &conv).unwrap();
        assert_eq!(v.len(), 1);
        switch_to(&conn, &conv, v[0].prev.as_ref().unwrap()).unwrap();
        assert_eq!(texts(&conn, &conv), ["a", "A1", "b", "B2"]);
        let v = versions(&conn, &conv).unwrap();
        assert_eq!(v.len(), 2);
    }

    #[test]
    fn branch_copies_the_chat_up_to_a_message() {
        let conn = db::open_in_memory().unwrap();
        let conv = chat(&conn);
        say(&conn, &conv, "user", "one");
        let r = say(&conn, &conv, "assistant", "uno");
        say(&conn, &conv, "user", "two");
        let copy = copy_to_new_chat(&conn, &conv, &r).unwrap();
        assert_eq!(copy.model.as_deref(), Some("ollama::m"));
        assert!(copy.title.starts_with("Branch · "));
        assert_eq!(texts(&conn, &copy.id), ["one", "uno"]);
        assert_eq!(texts(&conn, &conv), ["one", "uno", "two"]);
    }
}
