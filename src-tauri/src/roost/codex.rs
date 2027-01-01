//! Codex's threads on this Mac, once the person turns them on.
//!
//! A small plugin says when a thread starts, waits and ends, through notes
//! (notes.rs). Codex skips its hooks until the person has reviewed them. The
//! list from `codex app-server` adds threads' names, and the threads that no
//! hook spoke for. It never says whether one is going, so those are only
//! shown as last heard.
//!
//! The list also holds how each thread began. That is used to tell whether a
//! name is only those words again, and is never kept.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use rusqlite::{Connection, params};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::claude::{self, Session};
use super::notes::{self, CODEX, Note, State};
use super::outside::{self, Now, Seen};
use super::start;
use super::tools::Tool;
use crate::error::AppResult;

/// The list gives whole seconds, and a hook speaks a little later.
const SLACK: i64 = 5_000;

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Thread {
    pub id: String,
    pub cwd: String,
    pub name: Option<String>,
    preview: Option<String>,
    parent_thread_id: Option<String>,
    ephemeral: bool,
    /// When the person last wrote, and when anything last happened, in Unix
    /// seconds.
    recency_at: Option<i64>,
    updated_at: i64,
}

impl Thread {
    /// A name, unless it is only the first words of the thread.
    fn title(&self) -> &str {
        let name = self.name.as_deref().unwrap_or_default().trim();
        let first = self.preview.as_deref().unwrap_or_default().trim();
        let start = name.trim_end_matches(['…', '.']);
        if first.starts_with(start) { "" } else { name }
    }
}

/// Threads the person started. Helpers that a thread started are left out,
/// and so is anything this version doesn't understand.
fn parse(result: &Value) -> Option<Vec<Thread>> {
    Some(
        result["data"]
            .as_array()?
            .iter()
            .filter_map(|v| serde_json::from_value::<Thread>(v.clone()).ok())
            .filter(|t| !t.id.is_empty() && !t.ephemeral && t.parent_thread_id.is_none())
            .collect(),
    )
}

/// The threads that changed last. Reading is all this asks for.
pub async fn threads() -> Result<Vec<Thread>, String> {
    let mut child = Tool::Codex
        .command(&["app-server".as_ref()])?
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Couldn't start Codex: {e}"))?;
    let mut to = child.stdin.take().ok_or("Codex has no input.")?;
    let from = child.stdout.take().ok_or("Codex has no output.")?;
    let talk = async {
        let mut lines = BufReader::new(from).lines();
        let version = env!("CARGO_PKG_VERSION");
        let hello =
            json!({ "clientInfo": { "name": "outrein", "title": "Outrein", "version": version } });
        let ask = json!({ "limit": 50, "sortKey": "updated_at" });
        let say = format!(
            "{}\n",
            json!({ "id": 1, "method": "initialize", "params": hello })
        );
        to.write_all(say.as_bytes()).await.ok()?;
        while let Some(line) = lines.next_line().await.ok()? {
            let Ok(said) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if said["id"] == 1 {
                let next = format!(
                    "{}\n{}\n",
                    json!({ "method": "initialized", "params": {} }),
                    json!({ "id": 2, "method": "thread/list", "params": ask })
                );
                to.write_all(next.as_bytes()).await.ok()?;
            } else if said["id"] == 2 {
                return parse(&said["result"]);
            }
        }
        None
    };
    let list = tokio::time::timeout(Duration::from_secs(20), talk).await;
    // Closed input ends it by itself. It is stopped if that takes long.
    drop(to);
    if tokio::time::timeout(Duration::from_secs(2), child.wait())
        .await
        .is_err()
    {
        let _ = child.kill().await;
    }
    list.map_err(|_| "Codex took too long to answer.".to_string())?
        .ok_or_else(|| "Codex's list wasn't one Outrein can read.".into())
}

/// Keeps how the threads are that Roost started. `list` is what Codex's server
/// has open now, and a thread that isn't there does nothing. `asked` is when
/// the server was asked. A hook adds what a thread is waiting for.
pub fn keep_started(
    conn: &Connection,
    data_dir: &Path,
    list: &[Session],
    notes: &[Note],
    asked: i64,
) -> AppResult<()> {
    let going = outside::open_sessions(conn, CODEX)?;
    for s in start::all(conn)? {
        let Some(id) = s.codex() else { continue };
        let open = list.iter().find(|l| l.session_id == id);
        let now = match open.map(|l| l.status.as_str()) {
            Some("busy") => Now::Working,
            Some("waiting") => Now::Waiting,
            _ if !going.iter().any(|g| g == id) => continue,
            Some("failed") => Now::Over { failed: true },
            _ => Now::Over { failed: false },
        };
        let note = notes.iter().find(|n| n.from == CODEX && n.id == id);
        // What it asked is over, also when no hook said so.
        if let Some(n) = note.filter(|n| now != Now::Waiting && n.time < asked) {
            notes::settle(data_dir, n);
        }
        outside::observe(
            conn,
            &Seen {
                source: CODEX,
                app: Tool::Codex.name(),
                session: id,
                folder: &s.folder,
                title: open.map_or("", |l| &l.name),
                asks: open.map_or("", claude::asks),
                now,
                note: note.filter(|n| now == Now::Waiting && n.state == State::Waiting),
            },
            asked,
        )?;
    }
    Ok(())
}

/// Puts the list beside what the hooks said.
pub fn keep(conn: &Connection, list: &[Thread]) -> AppResult<()> {
    for t in list {
        let updated = t.updated_at * 1000;
        let began = t.recency_at.unwrap_or(t.updated_at) * 1000;
        let title = t.title();
        if !title.is_empty() {
            conn.execute(
                "UPDATE outside_work SET title = ?3 WHERE source = ?1 AND session = ?2",
                params![CODEX, t.id, title],
            )?;
        }
        // Something still happens in it, even if no hook speaks for a while.
        conn.execute(
            "UPDATE outside_work SET seen_at = max(seen_at, ?3)
             WHERE source = ?1 AND session = ?2 AND ended_at IS NULL",
            params![CODEX, t.id, updated],
        )?;
        let told: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM outside_work WHERE source = ?1 AND session = ?2
                AND stage <> 'unheard' AND (ended_at IS NULL OR started_at >= ?3))",
            params![CODEX, t.id, began - SLACK],
            |r| r.get(0),
        )?;
        let id = format!("{CODEX}:{}:list:{began}", t.id);
        if told {
            continue;
        }
        conn.execute(
            "INSERT INTO outside_work
                (id, source, app, session, folder, title, stage, started_at, seen_at, ended_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'unheard', ?7, ?8, ?8)
             ON CONFLICT (id) DO UPDATE SET seen_at = ?8, ended_at = ?8, title = ?6",
            params![
                id,
                CODEX,
                Tool::Codex.name(),
                t.id,
                t.cwd,
                title,
                began,
                updated.max(began)
            ],
        )?;
    }
    // The list can be a moment ahead of the hooks.
    conn.execute(
        "DELETE FROM outside_work AS l WHERE source = ?1 AND stage = 'unheard' AND EXISTS (
            SELECT 1 FROM outside_work AS h WHERE h.source = l.source AND h.session = l.session
                AND h.stage <> 'unheard' AND abs(h.started_at - l.started_at) <= ?2)",
        params![CODEX, SLACK],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::notes::tests::Temp;
    use super::*;
    use crate::db;

    fn list() -> Vec<Thread> {
        parse(&json!({ "data": [
            { "id": "a", "cwd": "/g/garden", "name": "PRIVATE words", "preview": "PRIVATE words and more", "recencyAt": 100, "updatedAt": 160, "ephemeral": false },
            { "id": "b", "cwd": "/g/garden", "name": "New layout", "preview": "PRIVATE", "recencyAt": 200, "updatedAt": 260 },
            { "id": "c", "cwd": "/g", "parentThreadId": "b", "updatedAt": 260 },
            { "id": 7 },
        ]}))
        .unwrap()
    }

    fn see(conn: &Connection) -> Vec<(String, String, String, i64, Option<i64>)> {
        let mut all: Vec<_> = outside::rows(conn, 0, 300_000)
            .unwrap()
            .into_iter()
            .map(|r| (r.session, r.stage, r.title, r.started_at, r.ended_at))
            .collect();
        all.sort();
        all
    }

    fn row(
        s: &str,
        stage: &str,
        title: &str,
        from: i64,
        to: Option<i64>,
    ) -> (String, String, String, i64, Option<i64>) {
        (s.into(), stage.into(), title.into(), from, to)
    }

    #[test]
    fn a_thread_no_hook_spoke_for_is_only_last_heard_and_its_words_are_not_kept() {
        let conn = db::open_in_memory().unwrap();
        keep(&conn, &list()).unwrap();
        keep(&conn, &list()).unwrap();
        assert_eq!(
            see(&conn),
            [
                row("a", "unheard", "", 100_000, Some(160_000)),
                row("b", "unheard", "New layout", 200_000, Some(260_000)),
            ]
        );
    }

    #[test]
    fn what_a_hook_said_goes_first_and_gets_the_name() {
        let conn = db::open_in_memory().unwrap();
        let t = Temp::new();
        // Listed before the hook was heard.
        keep(&conn, &list()).unwrap();
        let mut n = Note {
            version: 1,
            from: CODEX.into(),
            app: "Codex".into(),
            id: "b".into(),
            folder: "/g/garden".into(),
            title: String::new(),
            state: State::Working,
            needs: String::new(),
            started: 200_700,
            time: 200_700,
            pid: None,
        };
        let look = |n: &Note| {
            outside::from_notes(&conn, &t.0, &mut [n.clone()]).unwrap();
            keep(&conn, &list()).unwrap();
            outside::from_notes(&conn, &t.0, &mut [n.clone()]).unwrap();
            see(&conn)
                .into_iter()
                .filter(|r| r.0 == "b")
                .collect::<Vec<_>>()
        };
        assert_eq!(look(&n), [row("b", "working", "New layout", 200_700, None)]);
        n.state = State::Finished;
        n.time = 260_900;
        assert_eq!(
            look(&n),
            [row("b", "finished", "New layout", 200_700, Some(260_900))]
        );
        // The list was ahead of the hook that says this turn began.
        let mut ahead = list();
        ahead[1].recency_at = Some(270);
        ahead[1].updated_at = 270;
        keep(&conn, &ahead).unwrap();
        n.started = 270_700;
        n.time = 270_700;
        n.state = State::Working;
        look(&n);
        n.state = State::Finished;
        n.time = 275_000;
        look(&n);
        let turns = see(&conn).into_iter().filter(|r| r.0 == "b");
        assert!(turns.clone().all(|r| r.1 == "finished") && turns.count() == 2);
        // A later turn that no hook spoke for is told apart from it.
        let mut later = list();
        later[1].recency_at = Some(280);
        later[1].updated_at = 290;
        keep(&conn, &later).unwrap();
        assert_eq!(see(&conn).iter().filter(|r| r.0 == "b").count(), 3);
    }
}
