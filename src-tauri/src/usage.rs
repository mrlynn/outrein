//! What chats cost, one row per model step: tokens in and out, the model's
//! own time, and wall-clock time. Locally tokens are free and time isn't, so
//! the project page leads with time.

use rusqlite::{Connection, params};
use serde::Serialize;

use crate::db;
use crate::error::AppResult;
use crate::ollama::TurnStats;

/// Records one model step. Servers that don't report a number leave it empty.
pub fn record(
    conn: &Connection,
    conversation: &str,
    model: &str,
    stats: &TurnStats,
    wall_ms: u64,
) -> AppResult<()> {
    let model_ms = match (stats.prompt_eval_duration, stats.eval_duration) {
        (None, None) => stats.total_duration.map(|ns| ns / 1_000_000),
        (p, e) => Some((p.unwrap_or(0) + e.unwrap_or(0)) / 1_000_000),
    };
    conn.execute(
        "INSERT INTO usage (conversation_id, model, prompt_tokens, output_tokens, model_ms, wall_ms, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            conversation,
            model,
            stats.prompt_eval_count.map(|n| n as i64),
            stats.eval_count.map(|n| n as i64),
            model_ms.map(|n| n as i64),
            wall_ms as i64,
            db::now(),
        ],
    )?;
    Ok(())
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub steps: u64,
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
        "SELECT COUNT(*), COALESCE(SUM(u.prompt_tokens), 0), COALESCE(SUM(u.output_tokens), 0), COALESCE(SUM(u.model_ms), 0), COALESCE(SUM(u.wall_ms), 0)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects;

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
    }
}
