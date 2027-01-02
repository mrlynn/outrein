//! Claude Code's sessions on this Mac, once the person turns them on.
//!
//! Two things are put together. `claude agents --json` lists the sessions that
//! are open, and whether each is busy, idle or waiting. A small plugin adds
//! what it is waiting for, through notes (notes.rs). The list also ends a
//! wait: Claude Code has no hook for when the person says no.
//!
//! Neither keeps what was said in a session.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use rusqlite::Connection;
use serde::Deserialize;

use super::answer;
use super::notes::{self, CLAUDE, Note};
use super::outside::{self, Now, Seen};
use super::tools::Tool;
use crate::error::AppResult;

/// How long the list may lag behind a hook.
pub(super) const SETTLES: i64 = 2_000;

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    #[serde(default)]
    pub pid: Option<u32>,
    pub session_id: String,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub waiting_for: String,
}

/// Sessions this version doesn't understand are left out, not guessed at.
pub fn parse(text: &str) -> Option<Vec<Session>> {
    let all: Vec<serde_json::Value> = serde_json::from_str(text).ok()?;
    Some(
        all.into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect(),
    )
}

/// The list, in a test that has no Claude Code.
#[cfg(test)]
pub static PRETEND: std::sync::Mutex<Option<&'static str>> = std::sync::Mutex::new(None);

pub async fn sessions() -> Result<Vec<Session>, String> {
    #[cfg(test)]
    if let Some(text) = *PRETEND.lock().unwrap() {
        return Ok(parse(text).unwrap());
    }
    let text = Tool::Claude
        .run(
            &["agents".as_ref(), "--json".as_ref()],
            Duration::from_secs(10),
        )
        .await?;
    parse(&text).ok_or_else(|| "Claude Code's list wasn't one Outrein can read.".into())
}

/// Claude Code names a session after its folder, as in `garden-e9`. That says
/// nothing new, so only a name somebody chose is a title.
fn title(s: &Session) -> String {
    let folder = Path::new(&s.cwd)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let own = s
        .name
        .strip_prefix(folder.as_str())
        .and_then(|rest| rest.strip_prefix('-'))
        .is_some_and(|rest| rest.len() <= 4 && rest.chars().all(|c| c.is_ascii_hexdigit()));
    match (s.name.trim(), folder.as_str()) {
        (name, _) if !name.is_empty() && !own => name.into(),
        (_, "") => "Claude Code session".into(),
        (_, folder) => format!("Session in {folder}"),
    }
}

const PERMISSION: &str = "permission prompt";

/// Whether it stands still for a yes or a no.
pub(super) fn wants_permission(s: &Session) -> bool {
    s.status == "waiting" && s.waiting_for == PERMISSION
}

pub(super) const ASKS_PERMISSION: &str = "It asks for your permission";

pub(super) fn asks(s: &Session) -> &'static str {
    match s.waiting_for.as_str() {
        PERMISSION => ASKS_PERMISSION,
        "input needed" => "It has a question for you",
        _ => "It waits for you",
    }
}

/// The process of each session last listed, to bring its window forward.
pub(super) fn pids() -> &'static Mutex<HashMap<String, u32>> {
    static PIDS: std::sync::OnceLock<Mutex<HashMap<String, u32>>> = std::sync::OnceLock::new();
    PIDS.get_or_init(Default::default)
}

/// Keeps what the list and the notes say together. `asked` is when the list
/// was asked for and `at` when it came.
pub fn keep(
    conn: &Connection,
    data_dir: &Path,
    list: &[Session],
    all: &[Note],
    asked: i64,
    at: i64,
) -> AppResult<()> {
    answer::settle(list, asked);
    *pids().lock().unwrap() = list
        .iter()
        .filter_map(|s| Some((s.session_id.clone(), s.pid?)))
        .collect();
    let mine: HashMap<&str, &Note> = all
        .iter()
        .filter(|n| n.from == CLAUDE)
        .map(|n| (n.id.as_str(), n))
        .collect();
    for s in list {
        let note = mine.get(s.session_id.as_str()).copied();
        let now = match s.status.as_str() {
            "busy" => Now::Working,
            "waiting" => Now::Waiting,
            "idle" => Now::Over {
                failed: note.is_some_and(|n| n.state == notes::State::Failed),
            },
            // A word this version doesn't know. Say nothing.
            _ => continue,
        };
        // The hook speaks a moment before the list changes, and the list may
        // have been asked for before the hook spoke. Look again next time.
        let agrees = match note.map(|n| n.state) {
            Some(notes::State::Waiting) => now == Now::Waiting,
            Some(notes::State::Finished | notes::State::Failed) => {
                matches!(now, Now::Over { .. })
            }
            _ => true,
        };
        if !agrees && note.is_some_and(|n| n.time >= asked - SETTLES) {
            continue;
        }
        outside::observe(
            conn,
            &Seen {
                source: CLAUDE,
                app: "Claude Code",
                session: &s.session_id,
                folder: &s.cwd,
                title: &title(s),
                asks: asks(s),
                now,
                note,
            },
            at,
        )?;
        if let Some(n) = note
            && now != Now::Waiting
        {
            notes::settle(data_dir, n);
        }
    }
    // Closed since the last look.
    let listed = |id: &str| list.iter().any(|s| s.session_id == id);
    for id in outside::open_sessions(conn, CLAUDE)? {
        let note = mine.get(id.as_str()).copied();
        if listed(&id) || note.is_some_and(|n| n.time >= asked) {
            continue;
        }
        outside::observe(
            conn,
            &Seen {
                source: CLAUDE,
                app: "Claude Code",
                session: &id,
                folder: "",
                title: "",
                asks: "",
                now: Now::Over { failed: false },
                note,
            },
            at,
        )?;
    }
    for n in mine.values().filter(|n| !listed(&n.id)) {
        if n.time < asked {
            n.remove(data_dir);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::notes::tests::Temp;
    use super::*;
    use crate::db;

    const LIST: &str = r#"[
        {"pid": 7, "cwd": "/g/garden", "kind": "interactive", "startedAt": 1, "sessionId": "a", "name": "garden-e9", "status": "waiting", "waitingFor": "permission prompt"},
        {"pid": 8, "cwd": "/g/garden", "sessionId": "b", "name": "New layout", "status": "busy"},
        {"cwd": "/g/x", "sessionId": "c", "status": "dreaming"},
        {"odd": true}]"#;

    fn stages(conn: &Connection, now: i64) -> Vec<(String, String, String)> {
        let mut out: Vec<_> = outside::rows(conn, 0, now)
            .unwrap()
            .into_iter()
            .map(|r| (r.session, r.stage, r.title))
            .collect();
        out.sort();
        out
    }

    fn row(session: &str, stage: &str, title: &str) -> (String, String, String) {
        (session.into(), stage.into(), title.into())
    }

    fn asks_note(time: i64) -> Note {
        Note {
            version: 1,
            from: CLAUDE.into(),
            app: String::new(),
            id: "a".into(),
            folder: "/g/garden".into(),
            title: String::new(),
            state: notes::State::Waiting,
            needs: "Run npm run migrate".into(),
            started: 10,
            time,
            pid: None,
        }
    }

    #[test]
    fn the_list_is_kept_and_a_word_it_does_not_know_is_left_out() {
        let (t, conn) = (Temp::new(), db::open_in_memory().unwrap());
        let list = parse(LIST).unwrap();
        keep(&conn, &t.0, &list, &[], 100, 110).unwrap();
        assert_eq!(
            stages(&conn, 110),
            [
                row("a", "waiting", "Session in garden"),
                row("b", "working", "New layout")
            ]
        );
        assert_eq!(
            outside::rows(&conn, 0, 110)
                .unwrap()
                .iter()
                .find(|r| r.session == "a")
                .unwrap()
                .asks,
            "It asks for your permission"
        );
        keep(&conn, &t.0, &[], &[], 200, 210).unwrap();
        assert!(stages(&conn, 210).iter().all(|s| s.1 == "finished"));
        assert!(parse("Error: no").is_none());
    }

    #[test]
    fn a_no_ends_the_wait_and_the_words_go_with_it() {
        let (t, conn) = (Temp::new(), db::open_in_memory().unwrap());
        asks_note(90).write(&t.0).unwrap();
        let mut list = parse(LIST).unwrap();
        list.truncate(1);
        keep(&conn, &t.0, &list, &notes::all(&t.0), 100, 110).unwrap();
        assert_eq!(notes::all(&t.0)[0].needs, "Run npm run migrate");
        // Claude Code says nothing after a no, but the list shows it idle.
        list[0].status = "idle".into();
        // A list from just after the question may not know of it yet.
        keep(&conn, &t.0, &list, &notes::all(&t.0), 1_000, 1_020).unwrap();
        assert_eq!(stages(&conn, 1_020)[0].1, "waiting");
        keep(&conn, &t.0, &list, &notes::all(&t.0), 3_000, 3_010).unwrap();
        assert_eq!(stages(&conn, 3_010)[0].1, "finished");
        assert_eq!(notes::all(&t.0)[0].needs, "");
        // The note goes when the session does.
        keep(&conn, &t.0, &[], &notes::all(&t.0), 4_000, 4_010).unwrap();
        assert!(notes::all(&t.0).is_empty());
    }

    #[test]
    fn a_list_that_lags_does_not_start_a_turn_again() {
        let (t, conn) = (Temp::new(), db::open_in_memory().unwrap());
        let mut list = parse(LIST).unwrap();
        list.truncate(1);
        list[0].status = "busy".into();
        let done = Note {
            state: notes::State::Finished,
            needs: String::new(),
            ..asks_note(500)
        };
        keep(&conn, &t.0, &list, &[done], 510, 600).unwrap();
        assert!(stages(&conn, 600).is_empty());
    }
}
