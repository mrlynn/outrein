//! Work that other tools did, one row for each stretch from start to end, so
//! that Roost can draw the day. What a tool asked is not kept (see notes.rs).

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use super::notes::{self, Note};
use crate::error::AppResult;

/// Without news for this long, nobody knows how the work is going.
const SILENT: i64 = 60_000;
/// A tool that only writes notes may work this long between two of them.
const QUIET_NOTE: i64 = 30 * 60_000;

/// How a session is now, as its tool says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Now {
    Working,
    Waiting,
    Over { failed: bool },
}

#[derive(Debug, Clone)]
pub struct Seen<'a> {
    pub source: &'a str,
    pub app: &'a str,
    pub session: &'a str,
    pub folder: &'a str,
    pub title: &'a str,
    /// The kind of wait, in words of ours, for when there is no note.
    pub asks: &'a str,
    pub now: Now,
    pub note: Option<&'a Note>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: String,
    pub source: String,
    pub app: String,
    pub session: String,
    pub folder: String,
    pub title: String,
    pub asks: String,
    /// `working`, `waiting`, `finished`, `failed` or `unheard`.
    pub stage: String,
    pub started_at: i64,
    pub since: Option<i64>,
    pub seen_at: i64,
    pub ended_at: Option<i64>,
}

/// Keeps what was seen of one session at `at`.
pub fn observe(conn: &Connection, s: &Seen, at: i64) -> AppResult<()> {
    let open: Option<(String, i64, Option<i64>, i64)> = conn
        .query_row(
            "SELECT id, started_at, since, seen_at FROM outside_work
             WHERE source = ?1 AND session = ?2 AND ended_at IS NULL
             ORDER BY started_at DESC LIMIT 1",
            params![s.source, s.session],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let ends = |started: i64, seen: i64| match s.note {
        Some(n)
            if matches!(n.state, notes::State::Finished | notes::State::Failed)
                && n.time >= started =>
        {
            n.time
        }
        // Nobody watched, so all that is known is when it was last seen.
        _ if at - seen > SILENT => seen,
        _ => at,
    };
    let insert = |started: i64| -> AppResult<String> {
        let id = format!("{}:{}:{started}", s.source, s.session);
        conn.execute(
            "INSERT OR IGNORE INTO outside_work
                (id, source, app, session, folder, title, asks, stage, started_at, seen_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, '', 'working', ?7, ?8)",
            params![
                id, s.source, s.app, s.session, s.folder, s.title, started, at
            ],
        )?;
        Ok(id)
    };
    let end = |id: &str, failed: bool, when: i64| {
        conn.execute(
            "UPDATE outside_work SET stage = ?2, asks = '', since = NULL, seen_at = ?3,
                ended_at = ?3 WHERE id = ?1",
            params![id, if failed { "failed" } else { "finished" }, when],
        )
    };
    match s.now {
        Now::Over { failed } => {
            if let Some((id, started, _, seen)) = open {
                end(&id, failed, ends(started, seen))?;
            } else if let Some(n) = s.note.filter(|n| {
                matches!(n.state, notes::State::Finished | notes::State::Failed)
                    && n.time > n.started
            }) {
                // It began and ended between two looks.
                let id = insert(n.started)?;
                end(&id, n.state == notes::State::Failed, n.time)?;
            }
        }
        Now::Working | Now::Waiting => {
            let live = s
                .note
                .filter(|n| matches!(n.state, notes::State::Working | notes::State::Waiting));
            let (id, since) = match open {
                Some((id, _, since, _)) => (id, since),
                None => (insert(live.map_or(at, |n| n.started.min(at)))?, None),
            };
            let waits = s.now == Now::Waiting;
            let asked = live
                .filter(|n| n.state == notes::State::Waiting)
                .map(|n| n.time.min(at));
            // A newer question starts the wait again.
            let since = waits.then(|| since.max(asked).unwrap_or(at));
            conn.execute(
                "UPDATE outside_work SET stage = ?2, asks = ?3, since = ?4,
                    seen_at = max(seen_at, ?5),
                    folder = ?6, title = iif(?7 = '', title, ?7), app = ?8, ended_at = NULL WHERE id = ?1",
                params![
                    id,
                    if waits { "waiting" } else { "working" },
                    if waits { s.asks } else { "" },
                    since,
                    at,
                    s.folder,
                    s.title,
                    s.app
                ],
            )?;
        }
    }
    Ok(())
}

/// The sessions of `source` that were going when last looked at.
pub fn open_sessions(conn: &Connection, source: &str) -> AppResult<Vec<String>> {
    let mut stmt =
        conn.prepare("SELECT session FROM outside_work WHERE source = ?1 AND ended_at IS NULL")?;
    let rows = stmt.query_map(params![source], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Whether a process is still there. One that belongs to somebody else is.
fn running(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let Ok(pid) = i32::try_from(pid) else {
            return false;
        };
        // SAFETY: signal 0 only asks.
        pid > 0
            && (unsafe { libc::kill(pid, 0) } == 0
                || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        true
    }
}

/// Tools that say everything in notes. A note is believed until it has been
/// too quiet, or its process is gone.
pub fn from_notes(conn: &Connection, data_dir: &Path, all: &mut [Note]) -> AppResult<()> {
    // Codex itself is asked about those Roost started (codex.rs).
    let started = super::start::all(conn)?;
    let asked = |n: &Note| started.iter().any(|s| s.made(&n.from, &n.id));
    for n in all
        .iter_mut()
        .filter(|n| n.from != notes::CLAUDE && !asked(n))
    {
        let going = matches!(n.state, notes::State::Working | notes::State::Waiting);
        let gone = going && n.pid.is_some_and(|p| !running(p));
        if gone && !n.needs.is_empty() {
            notes::settle(data_dir, n);
            n.needs.clear();
        }
        let app = if n.app.is_empty() { &n.from } else { &n.app };
        observe(
            conn,
            &Seen {
                source: &n.from,
                app,
                session: &n.id,
                folder: &n.folder,
                title: &n.title,
                asks: "",
                now: match n.state {
                    _ if gone => Now::Over { failed: false },
                    notes::State::Working => Now::Working,
                    notes::State::Waiting => Now::Waiting,
                    notes::State::Finished => Now::Over { failed: false },
                    notes::State::Failed => Now::Over { failed: true },
                },
                note: Some(n),
            },
            n.time,
        )?;
    }
    end_without_note(conn, data_dir, all)
}

/// A tool may delete its note once the work is over, and then nothing else
/// would end it. Claude Code and Codex are asked themselves.
fn end_without_note(conn: &Connection, data_dir: &Path, all: &[Note]) -> AppResult<()> {
    let open: Vec<(String, String, String)> = conn
        .prepare(
            "SELECT id, source, session FROM outside_work
             WHERE ended_at IS NULL AND source NOT IN (?1, ?2)",
        )?
        .query_map([notes::CLAUDE, notes::CODEX], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<Result<_, _>>()?;
    for (id, source, session) in open {
        let there = all.iter().any(|n| n.from == source && n.id == session)
            || notes::dir(data_dir)
                .join(format!("{source}.{session}.json"))
                .exists();
        if !there {
            conn.execute(
                "UPDATE outside_work SET stage = 'finished', asks = '', since = NULL,
                    ended_at = seen_at WHERE id = ?1",
                [id],
            )?;
        }
    }
    Ok(())
}

/// What ended since `day_start`, and what hasn't ended. Work nobody has heard
/// of lately is `unheard`, and no longer says that it waits.
pub fn rows(conn: &Connection, day_start: i64, now: i64) -> AppResult<Vec<Row>> {
    let mut stmt = conn.prepare(
        "SELECT id, source, app, session, folder, title, asks, stage, started_at, since,
            seen_at, ended_at FROM outside_work
         WHERE ended_at >= ?1 OR (ended_at IS NULL AND seen_at >= ?1 - 86400000)
         ORDER BY started_at DESC",
    )?;
    let rows = stmt.query_map(params![day_start], |r| {
        Ok(Row {
            id: r.get(0)?,
            source: r.get(1)?,
            app: r.get(2)?,
            session: r.get(3)?,
            folder: r.get(4)?,
            title: r.get(5)?,
            asks: r.get(6)?,
            stage: r.get(7)?,
            started_at: r.get(8)?,
            since: r.get(9)?,
            seen_at: r.get(10)?,
            ended_at: r.get(11)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        let mut row = row?;
        let limit = match (row.source.as_str(), row.stage.as_str()) {
            (notes::CLAUDE, _) => SILENT,
            // A question stays asked, however long the tool says nothing.
            (_, "waiting") => 24 * 60 * 60_000,
            _ => QUIET_NOTE,
        };
        if row.ended_at.is_none() && now - row.seen_at > limit {
            row.stage = "unheard".into();
            row.since = None;
        }
        out.push(row);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn note(state: notes::State, started: i64, time: i64) -> Note {
        Note {
            version: 1,
            from: notes::CLAUDE.into(),
            app: String::new(),
            id: "s".into(),
            folder: "/g".into(),
            title: String::new(),
            state,
            needs: String::new(),
            started,
            time,
            pid: None,
        }
    }

    fn see(conn: &Connection, now: Now, n: Option<&Note>, at: i64) {
        let seen = Seen {
            source: notes::CLAUDE,
            app: "Claude Code",
            session: "s",
            folder: "/g",
            title: "T",
            asks: "It asks",
            now,
            note: n,
        };
        observe(conn, &seen, at).unwrap();
    }

    fn day(conn: &Connection, now: i64) -> Vec<(String, i64, Option<i64>, Option<i64>)> {
        rows(conn, 0, now)
            .unwrap()
            .into_iter()
            .map(|r| (r.stage, r.started_at, r.since, r.ended_at))
            .collect()
    }

    #[test]
    fn a_turn_is_one_stretch_and_the_next_turn_another() {
        let conn = db::open_in_memory().unwrap();
        see(&conn, Now::Working, None, 100);
        see(&conn, Now::Waiting, None, 200);
        see(&conn, Now::Waiting, None, 300);
        assert_eq!(day(&conn, 300), [("waiting".into(), 100, Some(200), None)]);
        see(&conn, Now::Working, None, 400);
        assert_eq!(day(&conn, 400), [("working".into(), 100, None, None)]);
        see(&conn, Now::Over { failed: false }, None, 500);
        see(&conn, Now::Over { failed: false }, None, 600);
        see(&conn, Now::Working, None, 700);
        assert_eq!(
            day(&conn, 700),
            [
                ("working".into(), 700, None, None),
                ("finished".into(), 100, None, Some(500))
            ]
        );
    }

    #[test]
    fn a_note_gives_the_exact_times_and_a_new_question_waits_anew() {
        let conn = db::open_in_memory().unwrap();
        see(
            &conn,
            Now::Waiting,
            Some(&note(notes::State::Waiting, 50, 90)),
            100,
        );
        assert_eq!(day(&conn, 100), [("waiting".into(), 50, Some(90), None)]);
        see(
            &conn,
            Now::Waiting,
            Some(&note(notes::State::Waiting, 50, 190)),
            200,
        );
        assert_eq!(day(&conn, 200)[0].2, Some(190));
        see(
            &conn,
            Now::Over { failed: false },
            Some(&note(notes::State::Finished, 50, 250)),
            300,
        );
        assert_eq!(day(&conn, 300), [("finished".into(), 50, None, Some(250))]);
        // A whole turn between two looks still shows.
        see(
            &conn,
            Now::Over { failed: false },
            Some(&note(notes::State::Finished, 310, 320)),
            400,
        );
        assert_eq!(day(&conn, 400).len(), 2);
        see(
            &conn,
            Now::Over { failed: false },
            Some(&note(notes::State::Finished, 310, 320)),
            500,
        );
        assert_eq!(day(&conn, 500).len(), 2);
    }

    #[test]
    fn silence_is_never_a_wait() {
        let conn = db::open_in_memory().unwrap();
        see(&conn, Now::Waiting, None, 1_000);
        let later = 1_000 + SILENT + 1;
        assert_eq!(day(&conn, later), [("unheard".into(), 1_000, None, None)]);
        // Found gone much later: it ended when it was last seen, as far as anyone knows.
        see(&conn, Now::Over { failed: false }, None, later);
        assert_eq!(day(&conn, later)[0].3, Some(1_000));
    }

    #[test]
    fn a_tool_with_only_notes_is_believed() {
        let conn = db::open_in_memory().unwrap();
        let mut n = note(notes::State::Waiting, 10, 20);
        n.from = "robin".into();
        let t = notes::tests::Temp::new();
        let take = |n: &Note| from_notes(&conn, &t.0, &mut [n.clone()]).unwrap();
        take(&n);
        take(&n);
        let row = &rows(&conn, 0, QUIET_NOTE * 2).unwrap()[0];
        assert_eq!((row.app.as_str(), row.stage.as_str()), ("robin", "waiting"));
        n.state = notes::State::Failed;
        n.time = 30;
        take(&n);
        assert_eq!(rows(&conn, 0, 40).unwrap()[0].stage, "failed");
    }

    #[test]
    fn a_wait_ends_when_its_note_is_deleted() {
        let conn = db::open_in_memory().unwrap();
        let t = notes::tests::Temp::new();
        let mut n = note(notes::State::Waiting, 10, 20);
        n.from = "robin".into();
        n.write(&t.0).unwrap();
        from_notes(&conn, &t.0, &mut notes::all(&t.0)).unwrap();
        // While the tool is turned off, its notes aren't read. It still waits.
        from_notes(&conn, &t.0, &mut []).unwrap();
        assert_eq!(rows(&conn, 0, 40).unwrap()[0].stage, "waiting");
        let file = notes::dir(&t.0).join(format!("robin.{}.json", n.id));
        std::fs::remove_file(file).unwrap();
        from_notes(&conn, &t.0, &mut []).unwrap();
        assert_eq!(rows(&conn, 0, 40).unwrap()[0].stage, "finished");
    }

    #[cfg(unix)]
    #[test]
    fn a_wait_ends_when_its_process_is_gone() {
        let conn = db::open_in_memory().unwrap();
        let t = notes::tests::Temp::new();
        let mut child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let mut n = note(notes::State::Waiting, 10, 20);
        n.from = notes::CODEX.into();
        n.needs = "Run ls".into();
        n.pid = Some(child.id());
        n.write(&t.0).unwrap();
        let look = || {
            from_notes(&conn, &t.0, &mut notes::all(&t.0)).unwrap();
            rows(&conn, 0, 40).unwrap()[0].stage.clone()
        };
        assert_eq!(look(), "waiting");
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(look(), "finished");
        assert_eq!(notes::all(&t.0)[0].needs, "");
        assert_eq!(look(), "finished");
    }

    #[test]
    fn an_older_database_gets_the_table_and_keeps_its_own_work() {
        let conn = Connection::open_in_memory().unwrap();
        db::migrate_to(&conn, 60).unwrap();
        conn.execute(
            "INSERT INTO projects (id, name, created_at, updated_at) VALUES ('p', 'Old', '', '')",
            [],
        )
        .unwrap();
        assert!(rows(&conn, 0, 0).is_err());
        db::migrate(&conn).unwrap();
        assert!(rows(&conn, 0, 0).unwrap().is_empty());
        let kept: i64 = conn
            .query_row("SELECT count(*) FROM projects", [], |r| r.get(0))
            .unwrap();
        assert_eq!(kept, 1);
    }
}
