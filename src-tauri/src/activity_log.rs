//! Finished work, kept so Activity can show it after a restart.
//!
//! Live jobs still come from [`crate::activity::now`]. This module writes each
//! one into `activity_log` while it runs, then records how it ended. A row
//! still marked running when the app opens was cut off by a quit.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::activity::{Kind, State, View};
use crate::error::AppResult;

/// The words shown for a run the last quit cut off.
pub const INTERRUPTED: &str = "Stopped when Outrein quit";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Failed,
    Stopped,
    Interrupted,
}

impl Outcome {
    fn as_str(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Stopped => "stopped",
            Self::Interrupted => "interrupted",
        }
    }

    #[cfg(test)]
    fn parse(s: &str) -> Option<Self> {
        match s {
            "done" => Some(Self::Done),
            "failed" => Some(Self::Failed),
            "stopped" => Some(Self::Stopped),
            "interrupted" => Some(Self::Interrupted),
            _ => None,
        }
    }
}

/// One finished (or interrupted) item, as Activity lists it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub model: Option<String>,
    pub project_id: Option<String>,
    pub chat_id: Option<String>,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub outcome: String,
    pub summary: String,
    pub reason: String,
    pub can_retry: bool,
    pub seen: bool,
    pub terminal: bool,
}

pub(crate) fn kind_name(kind: Kind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "chat".into())
}

fn state_name(state: State) -> &'static str {
    match state {
        State::Running => "running",
        State::Waiting => "waiting",
        State::Stopping => "stopping",
    }
}

fn can_retry(kind: &str, outcome: Outcome) -> bool {
    matches!(
        (kind, outcome),
        (
            "download" | "imageDownload" | "chat" | "goal" | "recipe",
            Outcome::Failed | Outcome::Interrupted | Outcome::Stopped
        )
    )
}

/// Marks every job that was still open as stopped by the quit.
/// Terminal jobs whose lock is still held are left alone: that command is
/// still running.
pub fn recover(conn: &Connection, still_held: impl Fn(&str) -> bool) -> AppResult<usize> {
    let mut stmt = conn.prepare(
        "SELECT id, terminal, kind FROM activity_log WHERE state IN ('running', 'waiting', 'stopping')",
    )?;
    let open: Vec<(String, bool, String)> = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)? != 0,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<Result<_, _>>()?;
    drop(stmt);
    let now = chrono::Utc::now().timestamp_millis();
    let mut n = 0;
    for (id, terminal, kind) in open {
        if terminal && still_held(&id) {
            continue;
        }
        let retry = can_retry(&kind, Outcome::Interrupted) as i64;
        conn.execute(
            "UPDATE activity_log SET state = 'interrupted', outcome = 'interrupted',
             ended_at = ?2, summary = ?3, reason = ?3, can_retry = ?4, seen = 0
             WHERE id = ?1",
            params![id, now, INTERRUPTED, retry],
        )?;
        n += 1;
    }
    Ok(n)
}

/// Writes the live list, and finishes anything that was open and is gone.
pub fn sync(conn: &Connection, live: &[View]) -> AppResult<Vec<Record>> {
    let now = chrono::Utc::now().timestamp_millis();
    let live_ids: Vec<&str> = live.iter().map(|j| j.id.as_str()).collect();

    for job in live {
        let started = job.started_at.unwrap_or(now);
        // The same live id (a chat, Sleep, Ratchet) can run again. Keep the
        // finished row under a new id so the new run can be recorded.
        conn.execute(
            "UPDATE activity_log SET id = id || ':' || ended_at
             WHERE id = ?1 AND ended_at IS NOT NULL",
            params![job.id],
        )?;
        conn.execute(
            "INSERT INTO activity_log (id, kind, title, detail, model, project_id, chat_id,
                started_at, state, terminal, waiting_since)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
                CASE WHEN ?9 = 'waiting' THEN ?11 END)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                detail = excluded.detail,
                model = excluded.model,
                project_id = excluded.project_id,
                chat_id = excluded.chat_id,
                state = excluded.state,
                terminal = excluded.terminal,
                waiting_since = CASE WHEN excluded.state = 'waiting'
                    THEN COALESCE(activity_log.waiting_since, excluded.waiting_since) END
             WHERE activity_log.ended_at IS NULL",
            params![
                job.id,
                kind_name(job.kind),
                job.title,
                job.detail,
                job.model,
                job.project_id,
                job.chat_id,
                started,
                state_name(job.state),
                job.terminal as i64,
                now,
            ],
        )?;
    }

    let mut stmt = conn.prepare(
        "SELECT id, kind, title, detail, state FROM activity_log
         WHERE ended_at IS NULL AND state IN ('running', 'waiting', 'stopping')",
    )?;
    let open: Vec<(String, String, String, String, String)> = stmt
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<Result<_, _>>()?;
    drop(stmt);

    let mut finished = Vec::new();
    for (id, kind, title, detail, state) in open {
        if live_ids.iter().any(|live| *live == id) {
            continue;
        }
        let outcome = if state == "stopping" {
            Outcome::Stopped
        } else {
            Outcome::Done
        };
        let summary = match outcome {
            Outcome::Stopped => {
                if detail.is_empty() {
                    "Stopped".into()
                } else {
                    detail.clone()
                }
            }
            _ => {
                if detail.is_empty() {
                    "Finished".into()
                } else {
                    detail.clone()
                }
            }
        };
        let retry = can_retry(&kind, outcome) as i64;
        conn.execute(
            "UPDATE activity_log SET state = ?2, outcome = ?2, ended_at = ?3,
             summary = ?4, can_retry = ?5, seen = 0
             WHERE id = ?1 AND ended_at IS NULL",
            params![id, outcome.as_str(), now, summary, retry],
        )?;
        if let Some(row) = get(conn, &id)? {
            finished.push(row);
        }
        let _ = title;
    }
    Ok(finished)
}

/// Records a failure for a job that is about to leave the live list.
pub fn note_failure(conn: &Connection, id: &str, reason: &str) -> AppResult<()> {
    let now = chrono::Utc::now().timestamp_millis();
    let kind: String = conn
        .query_row(
            "SELECT kind FROM activity_log WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or_else(|| "chat".into());
    let retry = can_retry(&kind, Outcome::Failed) as i64;
    conn.execute(
        "UPDATE activity_log SET state = 'failed', outcome = 'failed', ended_at = ?2,
         summary = ?3, reason = ?3, can_retry = ?4, seen = 0
         WHERE id = ?1",
        params![id, now, reason, retry],
    )?;
    Ok(())
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Record> {
    Ok(Record {
        id: r.get(0)?,
        kind: r.get(1)?,
        title: r.get(2)?,
        detail: r.get(3)?,
        model: r.get(4)?,
        project_id: r.get(5)?,
        chat_id: r.get(6)?,
        started_at: r.get(7)?,
        ended_at: r.get(8)?,
        outcome: r
            .get::<_, Option<String>>(9)?
            .unwrap_or_else(|| "done".into()),
        summary: r.get(10)?,
        reason: r.get(11)?,
        can_retry: r.get::<_, i64>(12)? != 0,
        seen: r.get::<_, i64>(13)? != 0,
        terminal: r.get::<_, i64>(14)? != 0,
    })
}

const COLS: &str = "id, kind, title, detail, model, project_id, chat_id, started_at, ended_at,
     outcome, summary, reason, can_retry, seen, terminal";

pub fn get(conn: &Connection, id: &str) -> AppResult<Option<Record>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLS} FROM activity_log WHERE id = ?1"),
            params![id],
            row,
        )
        .optional()?)
}

/// The jobs the window wrote down as going, for a command that can't see into
/// it. They are true only while the window is open. Jobs in a terminal are
/// left out, since those list themselves.
pub fn open_jobs(conn: &Connection) -> AppResult<Vec<View>> {
    let mut stmt = conn.prepare(
        "SELECT id, kind, title, detail, model, project_id, chat_id, started_at, state
         FROM activity_log WHERE ended_at IS NULL AND terminal = 0
            AND state IN ('running', 'waiting', 'stopping')",
    )?;
    let rows = stmt.query_map([], |r| {
        let kind = serde_json::from_value(r.get::<_, String>(1)?.into()).unwrap_or(Kind::Chat);
        let mut v = View::new(r.get::<_, String>(0)?, kind, r.get::<_, String>(2)?);
        v.detail = r.get(3)?;
        v.model = r.get(4)?;
        v.project_id = r.get(5)?;
        v.chat_id = r.get(6)?;
        v.started_at = r.get(7)?;
        v.state = match r.get::<_, String>(8)?.as_str() {
            "waiting" => State::Waiting,
            "stopping" => State::Stopping,
            _ => State::Running,
        };
        Ok(v)
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// When each job that is waiting for the person began to wait.
pub fn waits(conn: &Connection) -> AppResult<HashMap<String, i64>> {
    let mut stmt = conn.prepare(
        "SELECT id, waiting_since FROM activity_log
         WHERE state = 'waiting' AND ended_at IS NULL AND waiting_since IS NOT NULL",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Items that finished at `from` (Unix milliseconds) or later, newest first,
/// not including ones the person cleared.
pub fn done_since(conn: &Connection, from: i64) -> AppResult<Vec<Record>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLS} FROM activity_log
         WHERE ended_at >= ?1 AND cleared = 0
         ORDER BY ended_at DESC, started_at DESC"
    ))?;
    let rows = stmt
        .query_map(params![from], row)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Finished items, newest first, not including ones the person cleared.
pub fn list_done(conn: &Connection) -> AppResult<Vec<Record>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLS} FROM activity_log
         WHERE ended_at IS NOT NULL AND cleared = 0
         ORDER BY ended_at DESC, started_at DESC"
    ))?;
    let rows = stmt.query_map([], row)?.collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn mark_seen(conn: &Connection) -> AppResult<()> {
    conn.execute(
        "UPDATE activity_log SET seen = 1 WHERE ended_at IS NOT NULL AND seen = 0",
        [],
    )?;
    Ok(())
}

/// Hides finished items. Returns the ids so Clear can be undone.
pub fn clear_finished(conn: &Connection) -> AppResult<Vec<String>> {
    let mut stmt =
        conn.prepare("SELECT id FROM activity_log WHERE ended_at IS NOT NULL AND cleared = 0")?;
    let ids: Vec<String> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    drop(stmt);
    conn.execute(
        "UPDATE activity_log SET cleared = 1 WHERE ended_at IS NOT NULL AND cleared = 0",
        [],
    )?;
    Ok(ids)
}

pub fn undo_clear(conn: &Connection, ids: &[String]) -> AppResult<()> {
    for id in ids {
        conn.execute(
            "UPDATE activity_log SET cleared = 0 WHERE id = ?1",
            params![id],
        )?;
    }
    Ok(())
}

/// Unseen finished items, for the sidebar badge.
pub fn unseen_finished(conn: &Connection) -> AppResult<usize> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM activity_log WHERE ended_at IS NOT NULL AND seen = 0 AND cleared = 0",
        [],
        |r| r.get(0),
    )?;
    Ok(n as usize)
}

/// A Needs you item that is not a live waiting job: a paused recipe, a
/// recipe waiting for approval, or Morning review.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Need {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub chat_id: Option<String>,
    pub project_id: Option<String>,
    pub recipe_run_id: Option<String>,
    /// `allow`, `approve`, `resume`, or `open`.
    pub action: String,
    pub ask_id: Option<String>,
    /// When it began to wait, in Unix milliseconds, when that is known.
    pub since: Option<i64>,
}

pub fn extra_needs(conn: &Connection, live: &[View]) -> AppResult<Vec<Need>> {
    let mut out = Vec::new();
    let live_chats: Vec<&str> = live.iter().filter_map(|j| j.chat_id.as_deref()).collect();
    if let Ok(runs) = crate::recipes::list_runs(conn, None) {
        for run in runs {
            if live_chats.iter().any(|c| *c == run.conversation_id) {
                continue;
            }
            let (detail, action) = match run.status.as_str() {
                "waiting_approval" => ("Waiting for you to approve this stage", "approve"),
                "paused" => ("Paused", "resume"),
                _ => continue,
            };
            out.push(Need {
                id: format!("recipe:{}", run.id),
                kind: "recipe".into(),
                title: run.title,
                detail: detail.into(),
                chat_id: Some(run.conversation_id),
                project_id: None,
                recipe_run_id: Some(run.id),
                action: action.into(),
                ask_id: None,
                since: crate::activity::unix_ms(&run.updated_at),
            });
        }
    }
    let pending = crate::night::pending_count(conn).unwrap_or(0);
    if pending > 0 {
        out.push(Need {
            id: "dreams".into(),
            kind: "sleep".into(),
            title: "Dream Journal".into(),
            detail: if pending == 1 {
                "1 memory change to review".into()
            } else {
                format!("{pending} memory changes to review")
            },
            chat_id: None,
            project_id: None,
            recipe_run_id: None,
            action: "open".into(),
            ask_id: None,
            since: None,
        });
    }
    Ok(out)
}

pub fn needs_from_live(live: &[View]) -> Vec<Need> {
    live.iter()
        .filter(|j| j.state == State::Waiting)
        .map(|j| Need {
            id: j.id.clone(),
            kind: kind_name(j.kind),
            title: j.title.clone(),
            detail: if j.detail.is_empty() {
                "Waiting for you".into()
            } else {
                j.detail.clone()
            },
            chat_id: j.chat_id.clone(),
            project_id: j.project_id.clone(),
            recipe_run_id: None,
            action: if j.ask_id.is_some() { "allow" } else { "open" }.into(),
            ask_id: j.ask_id.clone(),
            since: None,
        })
        .collect()
}

/// Used by tests that check a recorded outcome.
#[cfg(test)]
pub fn outcome_of(conn: &Connection, id: &str) -> Option<Outcome> {
    get(conn, id)
        .ok()
        .flatten()
        .and_then(|r| Outcome::parse(&r.outcome))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity::{Kind, View};
    use crate::db;

    fn job(id: &str, title: &str) -> View {
        let mut v = View::new(id, Kind::Chat, title);
        v.started_at = Some(1_000);
        v.chat_id = Some("c1".into());
        v.model = Some("ollama::qwen".into());
        v
    }

    #[test]
    fn a_job_is_kept_while_it_runs_and_after_it_ends() {
        let conn = db::open_in_memory().unwrap();
        let mut live = job("chat:c1", "Fix the upload");
        live.detail = "Reading files".into();
        sync(&conn, &[live.clone()]).unwrap();
        assert!(list_done(&conn).unwrap().is_empty());
        live.state = State::Waiting;
        live.detail = "Run npm test".into();
        sync(&conn, &[live]).unwrap();
        let finished = sync(&conn, &[]).unwrap();
        assert_eq!(finished.len(), 1);
        assert_eq!(finished[0].title, "Fix the upload");
        assert_eq!(finished[0].outcome, "done");
        assert_eq!(finished[0].summary, "Run npm test");
        assert_eq!(list_done(&conn).unwrap().len(), 1);
    }

    #[test]
    fn a_wait_keeps_the_time_it_began_and_a_new_wait_starts_over() {
        let conn = db::open_in_memory().unwrap();
        let mut live = job("chat:c1", "Fix the upload");
        sync(&conn, &[live.clone()]).unwrap();
        assert!(waits(&conn).unwrap().is_empty());
        live.state = State::Waiting;
        sync(&conn, &[live.clone()]).unwrap();
        assert!(waits(&conn).unwrap().contains_key("chat:c1"));
        conn.execute("UPDATE activity_log SET waiting_since = 5", [])
            .unwrap();
        sync(&conn, &[live.clone()]).unwrap();
        assert_eq!(waits(&conn).unwrap()["chat:c1"], 5);
        live.state = State::Running;
        sync(&conn, &[live.clone()]).unwrap();
        assert!(waits(&conn).unwrap().is_empty());
        live.state = State::Waiting;
        sync(&conn, &[live]).unwrap();
        assert!(waits(&conn).unwrap()["chat:c1"] > 5);
        sync(&conn, &[]).unwrap();
        assert!(waits(&conn).unwrap().is_empty());
    }

    #[test]
    fn stopping_then_gone_is_recorded_as_stopped() {
        let conn = db::open_in_memory().unwrap();
        let mut live = job("chat:c1", "Long run");
        live.state = State::Stopping;
        sync(&conn, &[live]).unwrap();
        sync(&conn, &[]).unwrap();
        assert_eq!(outcome_of(&conn, "chat:c1"), Some(Outcome::Stopped));
    }

    #[test]
    fn a_failure_keeps_its_plain_reason() {
        let conn = db::open_in_memory().unwrap();
        let live = job("d1", "gpt-oss 20B");
        sync(
            &conn,
            &[View {
                kind: Kind::Download,
                ..live
            }],
        )
        .unwrap();
        note_failure(&conn, "d1", "The disk is full.").unwrap();
        let row = get(&conn, "d1").unwrap().unwrap();
        assert_eq!(row.outcome, "failed");
        assert_eq!(row.reason, "The disk is full.");
        assert!(row.can_retry);
        // A later sync must not rewrite a finished failure as done.
        sync(&conn, &[]).unwrap();
        assert_eq!(get(&conn, "d1").unwrap().unwrap().outcome, "failed");
    }

    #[test]
    fn a_quit_marks_open_jobs_interrupted() {
        let conn = db::open_in_memory().unwrap();
        sync(&conn, &[job("chat:c1", "Fix the upload")]).unwrap();
        let n = recover(&conn, |_| false).unwrap();
        assert_eq!(n, 1);
        let row = get(&conn, "chat:c1").unwrap().unwrap();
        assert_eq!(row.outcome, "interrupted");
        assert_eq!(row.reason, INTERRUPTED);
        assert_eq!(row.summary, INTERRUPTED);
        assert!(row.can_retry);
        assert!(list_done(&conn).unwrap()[0].reason == INTERRUPTED);
    }

    #[test]
    fn an_interrupted_lab_run_is_not_retried_from_activity() {
        let conn = db::open_in_memory().unwrap();
        let mut live = job("lab-1", "Lab: concise vs careful");
        live.kind = Kind::Lab;
        sync(&conn, &[live]).unwrap();
        recover(&conn, |_| false).unwrap();
        let row = get(&conn, "lab-1").unwrap().unwrap();
        assert_eq!(row.outcome, "interrupted");
        assert!(!row.can_retry);
    }

    #[test]
    fn a_terminal_job_still_held_is_not_interrupted() {
        let conn = db::open_in_memory().unwrap();
        let mut live = job("term-1", "Job kit");
        live.terminal = true;
        live.kind = Kind::Kits;
        sync(&conn, &[live]).unwrap();
        let n = recover(&conn, |id| id == "term-1").unwrap();
        assert_eq!(n, 0);
        assert!(get(&conn, "term-1").unwrap().unwrap().ended_at.is_none());
    }

    #[test]
    fn history_survives_and_clear_can_be_undone() {
        let conn = db::open_in_memory().unwrap();
        sync(&conn, &[job("chat:c1", "One"), job("chat:c2", "Two")]).unwrap();
        sync(&conn, &[]).unwrap();
        assert_eq!(list_done(&conn).unwrap().len(), 2);
        assert_eq!(unseen_finished(&conn).unwrap(), 2);
        mark_seen(&conn).unwrap();
        assert_eq!(unseen_finished(&conn).unwrap(), 0);
        let ids = clear_finished(&conn).unwrap();
        assert_eq!(ids.len(), 2);
        assert!(list_done(&conn).unwrap().is_empty());
        undo_clear(&conn, &ids).unwrap();
        assert_eq!(list_done(&conn).unwrap().len(), 2);
    }

    #[test]
    fn waiting_live_jobs_become_needs() {
        let mut waiting = job("chat:c1", "Fix the upload");
        waiting.state = State::Waiting;
        waiting.detail = "Run npm test".into();
        waiting.ask_id = Some("call-1".into());
        let needs = needs_from_live(&[waiting, job("chat:c2", "Other")]);
        assert_eq!(needs.len(), 1);
        assert_eq!(needs[0].action, "allow");
        assert_eq!(needs[0].ask_id.as_deref(), Some("call-1"));
    }

    #[test]
    fn the_same_chat_can_run_again_after_it_finished() {
        let conn = db::open_in_memory().unwrap();
        sync(&conn, &[job("chat:c1", "First")]).unwrap();
        sync(&conn, &[]).unwrap();
        sync(&conn, &[job("chat:c1", "Second")]).unwrap();
        assert!(get(&conn, "chat:c1").unwrap().unwrap().ended_at.is_none());
        assert_eq!(list_done(&conn).unwrap().len(), 1);
        assert_eq!(list_done(&conn).unwrap()[0].title, "First");
    }
}
