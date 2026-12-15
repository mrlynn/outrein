//! Finding and organising chats: full-text search over what was written
//! (SQLite FTS5, kept current by triggers from migration v24), pinning,
//! archiving, and short titles written by the model after the first reply.

use std::sync::atomic::AtomicBool;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::AppState;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::ollama::ChatMessage;

/// Marks the start and end of a matched word in a snippet. The interface
/// turns them into highlights; they never appear in what people write.
pub const MARK_START: char = '\u{2}';
pub const MARK_END: char = '\u{3}';

/// The best match in one chat.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub conversation_id: String,
    pub message_id: String,
    pub role: String,
    /// Words around the match, with matches between `MARK_START` and `MARK_END`.
    pub snippet: String,
}

/// Turns what someone typed into an FTS5 query: every word must appear, and
/// the last one may be the start of a word, so results come while typing.
/// Each word is quoted, so FTS5 operators in the text are taken literally.
pub fn fts_query(text: &str) -> Option<String> {
    let words: Vec<String> = text
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{}\"", w.replace('"', "\"\"")))
        .collect();
    if words.is_empty() {
        return None;
    }
    let mut query = words.join(" ");
    query.push('*');
    Some(query)
}

/// The best-matching message in each chat, best chats first.
pub fn search(conn: &Connection, text: &str, limit: usize) -> AppResult<Vec<SearchHit>> {
    let Some(query) = fts_query(text) else {
        return Ok(Vec::new());
    };
    let mut stmt = conn.prepare(
        "SELECT f.conversation_id, f.message_id, m.role,
                snippet(messages_fts, 0, ?2, ?3, '…', 14) AS snip,
                bm25(messages_fts) AS score
         FROM messages_fts f
         JOIN messages m ON m.id = f.message_id AND m.branch_id IS NULL
         WHERE messages_fts MATCH ?1
         ORDER BY score
         LIMIT 400",
    )?;
    let rows = stmt.query_map(
        params![query, MARK_START.to_string(), MARK_END.to_string()],
        |r| {
            Ok(SearchHit {
                conversation_id: r.get(0)?,
                message_id: r.get(1)?,
                role: r.get(2)?,
                snippet: r.get::<_, String>(3)?.replace('\n', " "),
            })
        },
    )?;
    let mut out: Vec<SearchHit> = Vec::new();
    for hit in rows {
        let hit = hit?;
        if out.iter().any(|h| h.conversation_id == hit.conversation_id) {
            continue;
        }
        out.push(hit);
        if out.len() >= limit {
            break;
        }
    }
    Ok(out)
}

pub fn set_pinned(conn: &Connection, id: &str, pinned: bool) -> AppResult<()> {
    conn.execute(
        "UPDATE conversations SET pinned_at = ?2 WHERE id = ?1",
        params![id, pinned.then(|| chrono::Utc::now().to_rfc3339())],
    )?;
    Ok(())
}

/// Archiving also unpins, so an archived chat leaves the sidebar entirely.
pub fn set_archived(conn: &Connection, id: &str, archived: bool) -> AppResult<()> {
    if archived {
        conn.execute(
            "UPDATE conversations SET archived_at = ?2, pinned_at = NULL WHERE id = ?1",
            params![id, chrono::Utc::now().to_rfc3339()],
        )?;
    } else {
        conn.execute(
            "UPDATE conversations SET archived_at = NULL WHERE id = ?1",
            params![id],
        )?;
    }
    Ok(())
}

/// A title the person typed. The model never replaces it.
pub fn rename_by_person(conn: &Connection, id: &str, title: &str) -> AppResult<()> {
    db::rename_conversation(conn, id, title)?;
    conn.execute(
        "UPDATE conversations SET title_source = 'person' WHERE id = ?1",
        params![id],
    )?;
    Ok(())
}

/// The setting that turns model-written titles off. On unless set to "off".
pub const SETTING_AUTO_TITLES: &str = "auto_titles";

pub fn auto_titles_on(conn: &Connection) -> AppResult<bool> {
    Ok(db::get_setting(conn, SETTING_AUTO_TITLES)?.as_deref() != Some("off"))
}

/// The first exchange of a chat whose title the model may still write.
fn title_material(conn: &Connection, id: &str) -> AppResult<Option<(String, String, String)>> {
    let row: Option<(String, Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT title, title_source, model FROM conversations WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((title, source, Some(model))) = row else {
        return Ok(None);
    };
    if source.is_some() {
        return Ok(None);
    }
    let messages = db::list_messages(conn, id)?;
    let ask = messages
        .iter()
        .find(|m| m.role == "user" && !m.content.trim().is_empty());
    let answer = messages
        .iter()
        .find(|m| m.role == "assistant" && !m.content.trim().is_empty());
    match (ask, answer) {
        // Chats from before titles were tracked may have been renamed by
        // hand: only a title still made from the first message is replaced.
        (Some(a), Some(_)) if title != crate::title_from(&a.content) && title != "New chat" => {
            Ok(None)
        }
        (Some(a), Some(b)) => Ok(Some((model, a.content.clone(), b.content.clone()))),
        _ => Ok(None),
    }
}

fn clip(text: &str, max: usize) -> String {
    let t: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        format!("{t}…")
    } else {
        t
    }
}

pub fn title_prompt(ask: &str, answer: &str) -> String {
    format!(
        "Write a short title for this chat, 2 to 6 words, in the language of the message. \
         Name the topic, not the assistant. No quotes, no ending punctuation, no emoji. \
         Reply with the title only.\n\nMessage:\n{}\n\nReply:\n{}",
        clip(ask.trim(), 1200),
        clip(crate::llmjson::strip_reasoning(answer).trim(), 800)
    )
}

/// Cleans what the model wrote into a title, or None when nothing usable is left.
pub fn clean_title(raw: &str) -> Option<String> {
    let text = crate::llmjson::strip_reasoning(raw);
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())?
        .trim_start_matches(|c: char| c == '#' || c == '*' || c.is_whitespace());
    let line = line
        .strip_prefix("Title:")
        .or_else(|| line.strip_prefix("title:"))
        .unwrap_or(line)
        .trim()
        .trim_matches(|c: char| matches!(c, '"' | '\'' | '“' | '”' | '‘' | '’' | '*' | '`'))
        .trim_end_matches(['.', '!', ':', ';', ','])
        .trim();
    if line.is_empty() {
        return None;
    }
    let words: Vec<&str> = line.split_whitespace().take(8).collect();
    let title = clip(&words.join(" "), 60);
    Some(title)
}

/// Asks the chat's model for a short title after the first reply and saves
/// it. Does nothing once a person or the model has titled the chat, or when
/// the setting is off. Returns the new title.
pub async fn write_title(state: &AppState, id: &str) -> AppResult<Option<String>> {
    let material = {
        let conn = state.db.lock().unwrap();
        if !auto_titles_on(&conn)? {
            return Ok(None);
        }
        title_material(&conn, id)?
    };
    let Some((model, ask, answer)) = material else {
        return Ok(None);
    };
    let (client, name) = state.client_for(&model)?;
    let params = crate::context::GenParams {
        temperature: Some(0.2),
        think: Some(false),
        num_predict: Some(crate::llmjson::budget(40)),
        max_tokens: crate::llmjson::budget(40),
        ..crate::context::GenParams::default()
    };
    let cancel = AtomicBool::new(false);
    let mut text = String::new();
    client
        .chat_stream(
            &name,
            &[ChatMessage::text("user", title_prompt(&ask, &answer))],
            None,
            &params,
            &cancel,
            |chunk| {
                if let Some(m) = chunk.message {
                    text.push_str(&m.content);
                }
                Ok(())
            },
        )
        .await
        .map_err(|e| AppError::Other(format!("The model did not write a title: {e}")))?;
    let Some(title) = clean_title(&text) else {
        return Ok(None);
    };
    let conn = state.db.lock().unwrap();
    // A person may have renamed the chat while the model was writing.
    let changed = conn.execute(
        "UPDATE conversations SET title = ?2, title_source = 'model'
         WHERE id = ?1 AND title_source IS NULL",
        params![id, title],
    )?;
    Ok((changed > 0).then_some(title))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(conn: &Connection, title: &str) -> String {
        let c = db::create_conversation(conn, Some("ollama::m".into()), None).unwrap();
        db::rename_conversation(conn, &c.id, title).unwrap();
        c.id
    }

    #[test]
    fn query_quotes_words_and_matches_prefixes() {
        assert_eq!(
            fts_query("  rust life").as_deref(),
            Some("\"rust\" \"life\"*")
        );
        assert_eq!(
            fts_query("say \"hi\" OR x").as_deref(),
            Some("\"say\" \"hi\" \"OR\" \"x\"*")
        );
        assert_eq!(fts_query(" ?! "), None);
    }

    #[test]
    fn finds_words_in_messages_with_a_snippet() {
        let conn = db::open_in_memory().unwrap();
        let a = chat(&conn, "Garden");
        let b = chat(&conn, "Code");
        db::insert_message(&conn, &a, "user", "When should I plant tomatoes?", None).unwrap();
        db::insert_message(
            &conn,
            &a,
            "assistant",
            "Plant tomatoes after the last frost.",
            None,
        )
        .unwrap();
        db::insert_message(&conn, &b, "user", "Explain Rust lifetimes", None).unwrap();

        let hits = search(&conn, "tomato", 20).unwrap();
        assert_eq!(hits.len(), 1, "one hit per chat");
        assert_eq!(hits[0].conversation_id, a);
        assert!(
            hits[0].snippet.contains("\u{2}tomatoes\u{3}"),
            "{}",
            hits[0].snippet
        );

        let hits = search(&conn, "rust lifet", 20).unwrap();
        assert_eq!(hits[0].conversation_id, b);
        assert!(search(&conn, "rust tomatoes", 20).unwrap().is_empty());
    }

    #[test]
    fn hidden_versions_and_deleted_chats_are_not_found() {
        let conn = db::open_in_memory().unwrap();
        let a = chat(&conn, "A");
        let q = db::insert_message(&conn, &a, "user", "first draft about zebras", None).unwrap();
        crate::branches::branch_at(&conn, &a, &q.id).unwrap();
        assert!(search(&conn, "zebras", 20).unwrap().is_empty());
        db::insert_message(&conn, &a, "user", "now about giraffes", None).unwrap();
        assert_eq!(search(&conn, "giraffes", 20).unwrap().len(), 1);
        db::delete_conversation(&conn, &a).unwrap();
        assert!(search(&conn, "giraffes", 20).unwrap().is_empty());
    }

    #[test]
    fn migration_indexes_messages_written_before_it() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::migrate_to(&conn, 23).unwrap();
        let a = chat(&conn, "Old");
        // Written as the app wrote messages then, before later columns existed.
        conn.execute(
            "INSERT INTO messages (id, conversation_id, role, content, created_at)
             VALUES ('m1', ?1, 'assistant', 'an older answer about walruses', '2026-01-01')",
            params![a],
        )
        .unwrap();
        db::migrate(&conn).unwrap();
        assert_eq!(search(&conn, "walrus", 20).unwrap().len(), 1);
    }

    #[test]
    fn pin_archive_and_person_titles() {
        let conn = db::open_in_memory().unwrap();
        let a = chat(&conn, "A");
        set_pinned(&conn, &a, true).unwrap();
        let c = db::list_conversations(&conn).unwrap().remove(0);
        assert!(c.pinned_at.is_some() && c.archived_at.is_none());
        set_archived(&conn, &a, true).unwrap();
        let c = db::list_conversations(&conn).unwrap().remove(0);
        assert!(c.pinned_at.is_none() && c.archived_at.is_some());
        set_archived(&conn, &a, false).unwrap();
        assert!(
            db::list_conversations(&conn).unwrap()[0]
                .archived_at
                .is_none()
        );

        db::insert_message(&conn, &a, "user", "hi there", None).unwrap();
        db::insert_message(&conn, &a, "assistant", "hello", None).unwrap();
        assert!(
            title_material(&conn, &a).unwrap().is_none(),
            "a hand-made title from before"
        );
        db::rename_conversation(&conn, &a, &crate::title_from("hi there")).unwrap();
        assert!(title_material(&conn, &a).unwrap().is_some());
        rename_by_person(&conn, &a, "Mine").unwrap();
        assert!(title_material(&conn, &a).unwrap().is_none());
    }

    #[test]
    fn cleans_model_titles() {
        assert_eq!(
            clean_title("\"Planting Tomatoes After Frost.\"").as_deref(),
            Some("Planting Tomatoes After Frost")
        );
        assert_eq!(
            clean_title("<think>hmm</think>\nTitle: Rust lifetimes").as_deref(),
            Some("Rust lifetimes")
        );
        assert_eq!(
            clean_title("## **Weekly plan**\nextra").as_deref(),
            Some("Weekly plan")
        );
        assert_eq!(clean_title("   "), None);
        let long = clean_title("one two three four five six seven eight nine ten").unwrap();
        assert_eq!(long, "one two three four five six seven eight");
    }
}
