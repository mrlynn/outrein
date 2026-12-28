//! Every call that was written down, as the Meetings page lists and searches them.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{Connection, params};
use serde::Serialize;

use super::{Labels, meeting, notes};
use crate::error::AppResult;
use crate::search::{MARK_END, MARK_START, fts_query};

/// Meetings one search shows, and lines of each.
const MEETINGS: usize = 30;
const LINES: usize = 3;
/// Lines of its notes.
const NOTES: usize = 2;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub conversation_id: String,
    pub title: String,
    pub app: String,
    pub live: bool,
    pub started_at: String,
    pub seconds: f64,
    pub project_id: Option<String>,
    /// The people the person has named, in the order of their voices.
    pub people: Vec<String>,
    /// Voices nobody has named yet.
    pub unnamed: usize,
    /// How far the notes are. `None` when nobody asked for any yet.
    pub notes: Option<notes::State>,
    pub problem: Option<String>,
    pub parts_done: u32,
    pub parts_total: u32,
    pub summary: Option<String>,
    /// Follow-ups that aren't ticked off, whoever they are for.
    pub follow_ups: u32,
}

/// What was said that matches a search, in one meeting.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub conversation_id: String,
    /// The best few lines, in the order they were said.
    pub lines: Vec<FoundLine>,
    /// How many more lines match.
    pub more: usize,
    /// What the notes say about it.
    pub notes: Vec<FoundNote>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundNote {
    pub kind: notes::Kind,
    pub snippet: String,
    pub at: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundLine {
    pub start: f64,
    pub who: String,
    /// Matches sit between U+0002 and U+0003, as in `search.rs`.
    pub snippet: String,
}

/// The best lines of one meeting while a search is read, by their id.
struct Group {
    chat: String,
    lines: Vec<(i64, String)>,
    more: usize,
    notes: Vec<FoundNote>,
}

/// Newest first.
pub fn list(conn: &Connection) -> AppResult<Vec<Row>> {
    let mut names: BTreeMap<String, BTreeMap<u8, String>> = BTreeMap::new();
    let mut stmt = conn.prepare("SELECT conversation_id, speaker, name FROM meeting_names")?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        names
            .entry(r.get(0)?)
            .or_default()
            .insert(r.get(1)?, r.get(2)?);
    }
    let mut voices: BTreeMap<String, BTreeSet<u8>> = BTreeMap::new();
    let mut stmt = conn.prepare(
        "SELECT DISTINCT conversation_id, speaker FROM meeting_lines WHERE speaker IS NOT NULL",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        voices.entry(r.get(0)?).or_default().insert(r.get(1)?);
    }
    let mut stmt = conn.prepare(
        "SELECT m.conversation_id, c.title, m.app, m.live, m.started_at, m.seconds, c.project_id,
                n.state, n.problem, COALESCE(n.parts_done, 0), COALESCE(n.parts_total, 0),
                (SELECT text FROM meeting_items i WHERE i.conversation_id = c.id AND i.kind = 'summary'),
                (SELECT COUNT(*) FROM meeting_items i WHERE i.conversation_id = c.id AND i.kind = 'todo' AND i.done = 0)
         FROM meetings m JOIN conversations c ON c.id = m.conversation_id
         LEFT JOIN meeting_notes n ON n.conversation_id = m.conversation_id
         ORDER BY m.started_at DESC, m.rowid DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        let id: String = r.get(0)?;
        let mut people: Vec<String> = Vec::new();
        let mut unnamed = 0;
        for voice in voices.get(&id).into_iter().flatten() {
            match names.get(&id).and_then(|n| n.get(voice)) {
                // Two voices with one name are one person.
                Some(name) if people.contains(name) => {}
                Some(name) => people.push(name.clone()),
                None => unnamed += 1,
            }
        }
        Ok(Row {
            conversation_id: id,
            title: r.get(1)?,
            app: r.get(2)?,
            live: r.get(3)?,
            started_at: r.get(4)?,
            seconds: r.get(5)?,
            project_id: r.get(6)?,
            people,
            unnamed,
            notes: r.get::<_, Option<String>>(7)?.map(|s| notes::State::of(&s)),
            problem: r.get(8)?,
            parts_done: r.get(9)?,
            parts_total: r.get(10)?,
            summary: r.get(11)?,
            follow_ups: r.get(12)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// What the notes of any call say that matches, best first.
fn in_notes(conn: &Connection, query: &str) -> AppResult<Vec<Group>> {
    let mut stmt = conn.prepare(
        "SELECT i.conversation_id, i.kind, i.at, snippet(meeting_items_fts, 0, ?2, ?3, '…', 24)
         FROM meeting_items_fts f
         JOIN meeting_items i ON i.id = f.rowid
         WHERE meeting_items_fts MATCH ?1
         ORDER BY bm25(meeting_items_fts), i.id",
    )?;
    let hits = stmt.query_map(
        params![query, MARK_START.to_string(), MARK_END.to_string()],
        |r| {
            let note = FoundNote {
                kind: notes::Kind::of(&r.get::<_, String>(1)?),
                at: r.get(2)?,
                snippet: r.get(3)?,
            };
            Ok((r.get::<_, String>(0)?, note))
        },
    )?;
    let mut found: Vec<Group> = Vec::new();
    for hit in hits {
        let (chat, note) = hit?;
        match found.iter().position(|g| g.chat == chat) {
            Some(i) if found[i].notes.len() < NOTES => found[i].notes.push(note),
            Some(_) => {}
            None if found.len() < MEETINGS => found.push(Group {
                chat,
                lines: Vec::new(),
                more: 0,
                notes: vec![note],
            }),
            None => {}
        }
    }
    Ok(found)
}

/// Meetings where the words are in the notes, then those where they were only
/// said, best match first.
pub fn search(conn: &Connection, text: &str) -> AppResult<Vec<Found>> {
    let Some(query) = fts_query(text) else {
        return Ok(Vec::new());
    };
    let mut stmt = conn.prepare(
        "SELECT l.conversation_id, l.id, snippet(meeting_lines_fts, 0, ?2, ?3, '…', 24)
         FROM meeting_lines_fts f
         JOIN meeting_lines l ON l.id = f.rowid
         WHERE meeting_lines_fts MATCH ?1
         ORDER BY bm25(meeting_lines_fts), l.id",
    )?;
    let hits = stmt.query_map(
        params![query, MARK_START.to_string(), MARK_END.to_string()],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
            ))
        },
    )?;
    let mut found = in_notes(conn, &query)?;
    for hit in hits {
        let (chat, line, snippet) = hit?;
        match found.iter().position(|g| g.chat == chat) {
            Some(i) if found[i].lines.len() < LINES => found[i].lines.push((line, snippet)),
            Some(i) => found[i].more += 1,
            None if found.len() < MEETINGS => found.push(Group {
                chat,
                lines: vec![(line, snippet)],
                more: 0,
                notes: Vec::new(),
            }),
            None => {}
        }
    }
    let mut at = conn.prepare("SELECT who, speaker, start FROM meeting_lines WHERE id = ?1")?;
    let mut out = Vec::new();
    for group in found {
        let Some(call) = meeting::get(conn, &group.chat)? else {
            continue;
        };
        let labels = Labels::new(&call.lines, Some(&call.names));
        let mut lines = Vec::new();
        for (id, snippet) in group.lines {
            let (who, speaker, start): (String, Option<u8>, f64) =
                at.query_row(params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            let line = call.lines.iter().find(|l| {
                l.start == start
                    && l.speaker == speaker
                    && (l.who == super::Who::You) == (who == "you")
            });
            lines.push(FoundLine {
                start,
                who: line.map(|l| labels.of(l)).unwrap_or_default(),
                snippet,
            });
        }
        lines.sort_by(|a, b| a.start.total_cmp(&b.start));
        out.push(Found {
            conversation_id: group.chat,
            lines,
            more: group.more,
            notes: group.notes,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::{Line, Who};
    use super::*;

    fn say(conn: &Connection, chat: &str, speaker: Option<u8>, start: f64, text: &str) {
        let line = Line {
            who: if speaker.is_some() {
                Who::Them
            } else {
                Who::You
            },
            speaker,
            start,
            end: start + 2.0,
            text: text.into(),
        };
        meeting::add_line(conn, chat, &line).unwrap();
    }

    fn call(conn: &Connection, title: &str) -> String {
        let chat = crate::db::create_conversation(conn, None, None).unwrap();
        crate::db::rename_conversation(conn, &chat.id, title).unwrap();
        meeting::create(conn, &chat.id, "Zoom").unwrap();
        chat.id
    }

    #[test]
    fn a_word_said_in_a_call_finds_the_call_and_the_moment() {
        let conn = crate::db::open_in_memory().unwrap();
        let launch = call(&conn, "Launch");
        say(&conn, &launch, Some(1), 10.0, "The beta opens in January.");
        say(&conn, &launch, None, 20.0, "Fine by me.");
        say(&conn, &launch, Some(2), 30.0, "Who invites the beta group?");
        meeting::name_speaker(&conn, &launch, 1, "Dana").unwrap();
        let other = call(&conn, "Contract");
        say(&conn, &other, Some(1), 5.0, "Nothing new here.");

        let found = search(&conn, "Beta").unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].conversation_id, launch);
        assert_eq!(found[0].more, 0);
        let said: Vec<_> = found[0]
            .lines
            .iter()
            .map(|l| (l.start, l.who.as_str()))
            .collect();
        assert_eq!(said, [(10.0, "Dana"), (30.0, "Speaker 2")]);
        assert!(found[0].lines[0].snippet.contains("\u{2}beta\u{3}"));
        assert!(search(&conn, "  ").unwrap().is_empty());
        assert!(search(&conn, "\"* OR").unwrap().is_empty());

        // Its words go with it, and only its words.
        crate::db::delete_conversation(&conn, &launch).unwrap();
        assert!(search(&conn, "beta").unwrap().is_empty());
        assert_eq!(search(&conn, "nothing").unwrap().len(), 1);
        conn.execute_batch(
            "INSERT INTO meeting_lines_fts (meeting_lines_fts) VALUES ('integrity-check')",
        )
        .unwrap();
    }

    #[test]
    fn many_matches_are_counted_and_not_all_shown() {
        let conn = crate::db::open_in_memory().unwrap();
        let id = call(&conn, "Long");
        for i in 0..10 {
            say(&conn, &id, None, f64::from(i), "budget again");
        }
        let found = search(&conn, "budget").unwrap();
        assert_eq!((found[0].lines.len(), found[0].more), (LINES, 10 - LINES));
    }

    #[test]
    fn a_meeting_lists_who_was_there() {
        let conn = crate::db::open_in_memory().unwrap();
        let first = call(&conn, "First");
        conn.execute(
            "UPDATE meetings SET started_at = '2026-01-01T00:00:00Z' WHERE conversation_id = ?1",
            params![first],
        )
        .unwrap();
        let id = call(&conn, "Second");
        for speaker in [1, 2, 3, 4] {
            say(&conn, &id, Some(speaker), f64::from(speaker), "Hello.");
        }
        meeting::name_speaker(&conn, &id, 1, "Dana").unwrap();
        meeting::name_speaker(&conn, &id, 3, "Dana").unwrap();
        let rows = list(&conn).unwrap();
        assert_eq!(
            rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(),
            ["Second", "First"]
        );
        assert_eq!(rows[0].people, ["Dana"]);
        assert_eq!(rows[0].unnamed, 2);
        assert!(rows[1].people.is_empty() && rows[1].unnamed == 0);
    }

    #[test]
    fn calls_from_before_the_index_are_found_too() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        crate::db::migrate_to(&conn, 54).unwrap();
        let id = call(&conn, "Old");
        say(&conn, &id, None, 7.0, "We said tomatoes.");
        crate::db::migrate(&conn).unwrap();
        assert_eq!(search(&conn, "tomatoes").unwrap()[0].lines[0].start, 7.0);
    }

    #[test]
    fn a_search_reads_the_notes_and_a_row_sums_them_up() {
        let mut conn = crate::db::open_in_memory().unwrap();
        let item = |kind, text: &str| notes::Item {
            id: 0,
            kind,
            text: text.into(),
            owner: Some("Theo".into()),
            due: None,
            at: Some(4.0),
            done: false,
        };
        let said = notes::tests::call(&conn, &[(None, 4.0, "The invoice is late.")]);
        let noted = notes::tests::call(&conn, &[(None, 4.0, "It is late.")]);
        notes::ask(&conn, &noted, Some("ollama::m"), false).unwrap();
        let items = [
            item(notes::Kind::Summary, "About money."),
            item(notes::Kind::Todo, "Send the invoice"),
        ];
        notes::finish(&mut conn, &noted, &items).unwrap();
        let found = search(&conn, "invoice").unwrap();
        let ids: Vec<&str> = found.iter().map(|f| f.conversation_id.as_str()).collect();
        assert_eq!(ids, [&noted, &said]);
        assert_eq!(found[0].notes[0].kind, notes::Kind::Todo);
        assert!(found[0].lines.is_empty() && found[1].notes.is_empty());
        assert_eq!(search(&conn, "theo").unwrap().len(), 1);
        let row = list(&conn).unwrap();
        let row = row.iter().find(|r| r.conversation_id == noted).unwrap();
        assert_eq!(row.notes, Some(notes::State::Done));
        assert_eq!(row.summary.as_deref(), Some("About money."));
        assert_eq!(row.follow_ups, 1);
    }
}
