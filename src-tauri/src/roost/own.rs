//! Cards the person writes in Roost. They live on this Mac only, and need no
//! GitHub. A session or a pull request belongs to card 7 when its branch or its
//! title says `roost-7`, in the card's own project if it has one.

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::{AppError, AppResult};

const TITLE: usize = 200;
const NOTE: usize = 10_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Own {
    pub number: i64,
    pub title: String,
    pub note: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    /// When it was written, or opened again. Only what was merged later ends it.
    pub since: i64,
    pub done: Option<i64>,
}

/// How a card is named on the board, in branches and in titles.
pub fn id(number: i64) -> String {
    format!("roost-{number}")
}

/// Whether a branch or a title names this card: `roost-7-labels`, `me/roost-7`.
pub fn named(text: &str, number: i64) -> bool {
    let (text, id) = (text.to_lowercase(), id(number));
    text.match_indices(&id).any(|(at, _)| {
        !text[..at].ends_with(|c: char| c.is_alphanumeric())
            && !text[at + id.len()..].starts_with(|c: char| c.is_alphanumeric())
    })
}

/// The cards that aren't done, and those done since `day_start`.
pub fn list(conn: &Connection, day_start: i64) -> AppResult<Vec<Own>> {
    let mut stmt = conn.prepare(
        "SELECT c.number, c.title, c.note, c.project_id, p.name, c.since, c.done_at
         FROM board_cards c LEFT JOIN projects p ON p.id = c.project_id
         WHERE c.done_at IS NULL OR c.done_at >= ?1 ORDER BY c.number DESC",
    )?;
    let rows = stmt.query_map([day_start], |r| {
        Ok(Own {
            number: r.get(0)?,
            title: r.get(1)?,
            note: r.get(2)?,
            project_id: r.get(3)?,
            project_name: r.get(4)?,
            since: r.get(5)?,
            done: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Writes a new card, or changes one. Says its number.
pub fn save(
    conn: &Connection,
    number: Option<i64>,
    title: &str,
    note: &str,
    project: Option<&str>,
) -> AppResult<i64> {
    let (title, note) = (title.trim(), note.trim());
    if title.is_empty() {
        return Err(AppError::Other("A card needs a title.".into()));
    }
    if title.chars().count() > TITLE || note.chars().count() > NOTE {
        return Err(AppError::Other("That is too long for a card.".into()));
    }
    let Some(number) = number else {
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "INSERT INTO board_cards (title, note, project_id, since) VALUES (?1, ?2, ?3, ?4)",
            params![title, note, project, now],
        )?;
        return Ok(conn.last_insert_rowid());
    };
    let n = conn.execute(
        "UPDATE board_cards SET title = ?2, note = ?3, project_id = ?4 WHERE number = ?1",
        params![number, title, note, project],
    )?;
    found(n).map(|()| number)
}

/// Ends a card, or opens it again.
pub fn finish(conn: &Connection, number: i64, done: bool, at: i64) -> AppResult<()> {
    let sql = if done {
        "UPDATE board_cards SET done_at = ?2 WHERE number = ?1"
    } else {
        "UPDATE board_cards SET done_at = NULL, since = ?2 WHERE number = ?1"
    };
    found(conn.execute(sql, params![number, at])?)
}

/// Deletes a card with what was chosen for it. Its number isn't used again.
pub fn delete(conn: &mut Connection, number: i64) -> AppResult<()> {
    let tx = conn.transaction()?;
    let known = tx
        .query_row(
            "SELECT 1 FROM board_cards WHERE number = ?1",
            [number],
            |_| Ok(()),
        )
        .optional()?;
    found(known.map_or(0, |()| 1))?;
    tx.execute("DELETE FROM board_ready WHERE card = ?1", [id(number)])?;
    tx.execute("DELETE FROM board_crew WHERE card = ?1", [id(number)])?;
    tx.execute("DELETE FROM board_cards WHERE number = ?1", [number])?;
    tx.commit()?;
    Ok(())
}

fn found(n: usize) -> AppResult<()> {
    if n == 0 {
        return Err(AppError::Other("That card is gone.".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::board;
    use super::*;
    use crate::db;

    #[test]
    fn only_its_whole_name_points_to_a_card() {
        for t in [
            "roost-7",
            "roost-7-labels",
            "me/roost-7_x",
            "Work on card Roost-7, labels",
        ] {
            assert!(named(t, 7), "{t}");
        }
        for t in ["roost-70", "7-labels", "#7", "microost-7", "roost-7b"] {
            assert!(!named(t, 7), "{t}");
        }
    }

    #[test]
    fn a_card_is_kept_changed_finished_and_deleted_after_the_upgrade() {
        let mut conn = Connection::open_in_memory().unwrap();
        db::migrate_to(&conn, 64).unwrap();
        board::set_ready(&conn, "me/garden#1", true).unwrap();
        conn.execute(
            "INSERT INTO projects (id, name, created_at, updated_at) VALUES ('p', 'Garden', '', '')",
            [],
        )
        .unwrap();
        db::migrate(&conn).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();

        let one = save(&conn, None, " Labels ", "For jars", Some("p")).unwrap();
        assert!(save(&conn, None, "  ", "", None).is_err());
        assert!(save(&conn, None, "x", "", Some("nowhere")).is_err());
        save(&conn, Some(one), "Labels for jars", "", Some("p")).unwrap();
        let card = &list(&conn, 0).unwrap()[0];
        assert_eq!(
            (card.title.as_str(), card.project_name.as_deref()),
            ("Labels for jars", Some("Garden"))
        );

        // One that was done before today leaves the board, and can't be lost.
        finish(&conn, one, true, 50).unwrap();
        assert_eq!(list(&conn, 50).unwrap().len(), 1);
        assert!(list(&conn, 51).unwrap().is_empty());
        finish(&conn, one, false, 60).unwrap();
        assert_eq!(list(&conn, 51).unwrap()[0].since, 60);

        // A deleted project leaves its cards.
        conn.execute("DELETE FROM projects", []).unwrap();
        assert_eq!(list(&conn, 0).unwrap()[0].project_id, None);

        board::set_ready(&conn, &id(one), true).unwrap();
        delete(&mut conn, one).unwrap();
        assert!(delete(&mut conn, one).is_err());
        let ready: i64 = conn
            .query_row("SELECT count(*) FROM board_ready", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ready, 1);
        // An old branch must not find its way to a new card.
        assert!(save(&conn, None, "Next", "", None).unwrap() > one);
    }
}
