//! What chats cost, one row per model invocation: tokens in and out, the model's
//! own time, and wall-clock time. Locally tokens are free and time isn't, so
//! the project page leads with time.

use rusqlite::{Connection, params};
use serde::Serialize;

#[cfg(test)]
#[path = "usage_accounting_tests.rs"]
mod accounting_tests;

use crate::db;
use crate::error::AppResult;
use crate::ollama::TurnStats;

tokio::task_local! {
    static REQUESTS: std::sync::Arc<std::sync::atomic::AtomicU64>;
}

/// Scope one model invocation without sharing counters across concurrent chats.
pub async fn count_requests<F: std::future::Future>(future: F) -> (F::Output, u64) {
    use std::sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    };
    let count = Arc::new(AtomicU64::new(0));
    let result = REQUESTS.scope(count.clone(), future).await;
    (result, count.load(Ordering::Relaxed))
}

/// Called immediately before attempting a chat HTTP request, never for discovery.
pub(crate) fn request_started() {
    let _ = REQUESTS.try_with(|count| count.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
}

/// Records one model step. Servers that don't report a number leave it empty.
pub fn record(
    conn: &Connection,
    conversation: &str,
    model: &str,
    stats: &TurnStats,
    wall_ms: u64,
) -> AppResult<()> {
    record_step(
        conn,
        conversation,
        model,
        stats,
        wall_ms,
        &uuid::Uuid::new_v4().to_string(),
    )
}

/// Several invocations (routing or tool-mode fallback) may share one step.
pub fn record_step(
    conn: &Connection,
    conversation: &str,
    model: &str,
    stats: &TurnStats,
    wall_ms: u64,
    logical_step_id: &str,
) -> AppResult<()> {
    let model_ms = match (stats.prompt_eval_duration, stats.eval_duration) {
        (None, None) => stats.total_duration.map(|ns| ns / 1_000_000),
        (p, e) => Some((p.unwrap_or(0) + e.unwrap_or(0)) / 1_000_000),
    };
    conn.execute(
        "INSERT INTO usage (conversation_id, model, prompt_tokens, output_tokens, model_ms, wall_ms, created_at, load_ms, prompt_ms, output_ms, model_requests, logical_step_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            conversation,
            model,
            stats.prompt_eval_count.map(|n| n as i64),
            stats.eval_count.map(|n| n as i64),
            model_ms.map(|n| n as i64),
            wall_ms as i64,
            db::now(),
            stats.load_duration.map(|ns| (ns / 1_000_000) as i64),
            stats.prompt_eval_duration.map(|ns| (ns / 1_000_000) as i64),
            stats.eval_duration.map(|ns| (ns / 1_000_000) as i64),
            stats.model_requests.map(|n| n as i64),
            logical_step_id,
        ],
    )?;
    Ok(())
}

/// How a model has run on this Mac lately, from real chats.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Pace {
    /// Steps with a known writing speed.
    pub steps: u32,
    /// Seconds to load it, the middle of its last loads.
    pub load_seconds: Option<f64>,
    /// Tokens a second, reading and writing.
    pub reads: Option<f64>,
    pub writes: Option<f64>,
}

impl Pace {
    /// It has run at a usable speed often enough to say it fits this Mac,
    /// whatever its size suggests.
    pub fn runs_well(&self) -> bool {
        self.steps >= 3 && self.writes.is_some_and(|tps| tps >= 8.0)
    }
}

fn middle(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied()
}

/// Servers report a load of a few milliseconds for a model that was in memory.
const REAL_LOAD_MS: i64 = 500;
/// Too short a prompt or reply says little about speed.
const ENOUGH_TOKENS: i64 = 16;
/// Steps looked back on.
const LATELY: i64 = 30;

pub fn pace(conn: &Connection, model: &str) -> AppResult<Pace> {
    let recent = |sql: &str, least: i64| -> AppResult<Vec<f64>> {
        let mut st = conn.prepare_cached(sql)?;
        let rows = st.query_map(params![model, least, LATELY], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    };
    let loads = recent(
        "SELECT load_ms / 1000.0 FROM usage WHERE model = ?1 AND load_ms >= ?2 ORDER BY id DESC LIMIT ?3",
        REAL_LOAD_MS,
    )?;
    // Right after a load nothing is remembered, so the whole prompt was read.
    let reads = recent(
        "SELECT prompt_tokens * 1000.0 / prompt_ms FROM usage
         WHERE model = ?1 AND prompt_tokens >= ?2 AND prompt_ms > 0 AND load_ms >= 500 ORDER BY id DESC LIMIT ?3",
        ENOUGH_TOKENS,
    )?;
    let writes = recent(
        "SELECT output_tokens * 1000.0 / output_ms FROM usage
         WHERE model = ?1 AND output_tokens >= ?2 AND output_ms > 0 ORDER BY id DESC LIMIT ?3",
        ENOUGH_TOKENS,
    )?;
    Ok(Pace {
        steps: writes.len() as u32,
        load_seconds: middle(loads),
        reads: middle(reads),
        writes: middle(writes),
    })
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub steps: u64,
    /// Known physical requests; old records do not invent a request count.
    pub model_requests: u64,
    pub untracked_steps: u64,
    pub prompt_tokens: u64,
    pub output_tokens: u64,
    pub model_ms: u64,
    pub wall_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectUsage {
    pub week: Totals,
    pub all: Totals,
}

fn totals(conn: &Connection, project: &str, since: Option<&str>) -> AppResult<Totals> {
    let since = since.unwrap_or("");
    Ok(conn.query_row(
        "SELECT COUNT(DISTINCT COALESCE(u.logical_step_id, 'legacy:' || u.id)), COALESCE(SUM(u.prompt_tokens), 0), COALESCE(SUM(u.output_tokens), 0), COALESCE(SUM(u.model_ms), 0), COALESCE(SUM(u.wall_ms), 0), COALESCE(SUM(u.model_requests), 0), COUNT(DISTINCT CASE WHEN u.model_requests IS NULL THEN COALESCE(u.logical_step_id, 'legacy:' || u.id) END)
         FROM usage u JOIN conversations c ON c.id = u.conversation_id
         WHERE c.project_id = ?1 AND u.created_at >= ?2",
        params![project, since],
        |r| {
            Ok(Totals {
                steps: r.get::<_, i64>(0)? as u64,
                prompt_tokens: r.get::<_, i64>(1)? as u64,
                output_tokens: r.get::<_, i64>(2)? as u64,
                model_ms: r.get::<_, i64>(3)? as u64,
                wall_ms: r.get::<_, i64>(4)? as u64,
                model_requests: r.get::<_, i64>(5)? as u64,
                untracked_steps: r.get::<_, i64>(6)? as u64,
            })
        },
    )?)
}

/// Totals for the chats now in a project: the last 7 days and all time.
pub fn for_project(conn: &Connection, project: &str) -> AppResult<ProjectUsage> {
    let week = (chrono::Utc::now() - chrono::Duration::days(7)).to_rfc3339();
    Ok(ProjectUsage {
        week: totals(conn, project, Some(&week))?,
        all: totals(conn, project, None)?,
    })
}

/// One chat's or model's share of a project's model time.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Share {
    /// The chat id, or the model key.
    pub key: String,
    /// The chat's title, or the model key.
    pub label: String,
    /// The chat's thread state, if it is a thread.
    pub thread_state: Option<String>,
    pub totals: Totals,
}

/// Model time per day, oldest first.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    /// YYYY-MM-DD, UTC.
    pub date: String,
    pub model_ms: u64,
    pub steps: u64,
}

/// Where a project's model time went: slowest chats first, per model, and
/// per day for the last 14 days.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Breakdown {
    pub chats: Vec<Share>,
    pub models: Vec<Share>,
    pub days: Vec<Day>,
}

const TOP: usize = 10;
const DAYS: i64 = 14;

fn shares(conn: &Connection, sql: &str, project: &str) -> AppResult<Vec<Share>> {
    let mut st = conn.prepare(sql)?;
    let rows = st.query_map(params![project, TOP as i64], |r| {
        Ok(Share {
            key: r.get(0)?,
            label: r.get(1)?,
            thread_state: r.get(2)?,
            totals: Totals {
                steps: r.get::<_, i64>(3)? as u64,
                prompt_tokens: r.get::<_, i64>(4)? as u64,
                output_tokens: r.get::<_, i64>(5)? as u64,
                model_ms: r.get::<_, i64>(6)? as u64,
                wall_ms: r.get::<_, i64>(7)? as u64,
                model_requests: r.get::<_, i64>(8)? as u64,
                untracked_steps: r.get::<_, i64>(9)? as u64,
            },
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

const SUMS: &str = "COUNT(DISTINCT COALESCE(u.logical_step_id, 'legacy:' || u.id)), COALESCE(SUM(u.prompt_tokens), 0), COALESCE(SUM(u.output_tokens), 0), COALESCE(SUM(u.model_ms), 0), COALESCE(SUM(u.wall_ms), 0), COALESCE(SUM(u.model_requests), 0), COUNT(DISTINCT CASE WHEN u.model_requests IS NULL THEN COALESCE(u.logical_step_id, 'legacy:' || u.id) END)";

pub fn breakdown(conn: &Connection, project: &str) -> AppResult<Breakdown> {
    let chats = shares(
        conn,
        &format!(
            "SELECT c.id, c.title, c.thread_state, {SUMS} FROM usage u JOIN conversations c ON c.id = u.conversation_id
             WHERE c.project_id = ?1 GROUP BY c.id ORDER BY SUM(u.model_ms) DESC, COUNT(*) DESC LIMIT ?2"
        ),
        project,
    )?;
    let models = shares(
        conn,
        &format!(
            "SELECT u.model, u.model, NULL, {SUMS} FROM usage u JOIN conversations c ON c.id = u.conversation_id
             WHERE c.project_id = ?1 GROUP BY u.model ORDER BY SUM(u.model_ms) DESC LIMIT ?2"
        ),
        project,
    )?;
    let today = chrono::Utc::now().date_naive();
    let since = (today - chrono::Duration::days(DAYS - 1)).to_string();
    let mut st = conn.prepare(
        "SELECT substr(u.created_at, 1, 10) AS d, COALESCE(SUM(u.model_ms), 0), COUNT(DISTINCT COALESCE(u.logical_step_id, 'legacy:' || u.id))
         FROM usage u JOIN conversations c ON c.id = u.conversation_id
         WHERE c.project_id = ?1 AND u.created_at >= ?2 GROUP BY d",
    )?;
    let found: std::collections::HashMap<String, (u64, u64)> = st
        .query_map(params![project, since], |r| {
            Ok((
                r.get::<_, String>(0)?,
                (r.get::<_, i64>(1)? as u64, r.get::<_, i64>(2)? as u64),
            ))
        })?
        .collect::<Result<_, _>>()?;
    let days = (0..DAYS)
        .rev()
        .map(|back| {
            let date = (today - chrono::Duration::days(back)).to_string();
            let (model_ms, steps) = found.get(&date).copied().unwrap_or_default();
            Day {
                date,
                model_ms,
                steps,
            }
        })
        .collect();
    Ok(Breakdown {
        chats,
        models,
        days,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects;

    #[test]
    fn pace_is_the_middle_of_what_was_measured() {
        let conn = db::open_in_memory().unwrap();
        assert_eq!(pace(&conn, "m").unwrap(), Pace::default());
        let step = |load_ms: u64, out_ms: u64| TurnStats {
            load_duration: Some(load_ms * 1_000_000),
            prompt_eval_count: Some(1_000),
            prompt_eval_duration: Some(2_000_000_000),
            eval_count: Some(100),
            eval_duration: Some(out_ms * 1_000_000),
            ..Default::default()
        };
        // Loaded once, slowly. After that the server reports next to nothing.
        for (load, out) in [(12_000, 2_000), (3, 2_000), (4, 50_000)] {
            record(&conn, "c", "m", &step(load, out), 1).unwrap();
        }
        let p = pace(&conn, "m").unwrap();
        assert_eq!(p.load_seconds, Some(12.0));
        assert_eq!((p.reads, p.writes, p.steps), (Some(500.0), Some(50.0), 3));
        assert!(p.runs_well());
        assert!(!Pace { steps: 2, ..p }.runs_well());
        assert_eq!(pace(&conn, "other").unwrap().steps, 0);
    }

    #[test]
    fn sums_steps_of_chats_in_the_project() {
        let conn = db::open_in_memory().unwrap();
        let p = projects::create(
            &conn,
            projects::ProjectDraft {
                name: "P".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let inside = projects::new_chat(&conn, &p.id, Some("m".into())).unwrap();
        let outside = db::create_conversation(&conn, Some("m".into()), None).unwrap();
        let stats = TurnStats {
            prompt_eval_count: Some(1_000),
            eval_count: Some(50),
            prompt_eval_duration: Some(2_000_000_000),
            eval_duration: Some(1_000_000_000),
            ..Default::default()
        };
        record(&conn, &inside.id, "m", &stats, 3_500).unwrap();
        record(&conn, &inside.id, "m", &TurnStats::default(), 100).unwrap();
        record(&conn, &outside.id, "m", &stats, 3_500).unwrap();
        let u = for_project(&conn, &p.id).unwrap();
        assert_eq!(u.all.steps, 2);
        assert_eq!(u.all.prompt_tokens, 1_000);
        assert_eq!(u.all.output_tokens, 50);
        assert_eq!(u.all.model_ms, 3_000);
        assert_eq!(u.all.wall_ms, 3_600);
        assert_eq!(u.week, u.all);
        let empty = for_project(&conn, "nope").unwrap();
        assert_eq!(empty.all.steps, 0);

        let b = breakdown(&conn, &p.id).unwrap();
        assert_eq!(b.chats.len(), 1);
        assert_eq!(b.chats[0].key, inside.id);
        assert_eq!(b.chats[0].totals.model_ms, 3_000);
        assert_eq!(b.models[0].key, "m");
        assert_eq!(b.days.len(), 14);
        assert_eq!(b.days.last().unwrap().steps, 2, "today");
        assert_eq!(b.days.iter().map(|d| d.steps).sum::<u64>(), 2);
    }
}
