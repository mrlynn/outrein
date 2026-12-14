//! What the agent knows about its own sleep: a short note in every chat's
//! system prompt, and the read-only `dream_journal` tool.

use rusqlite::Connection;
use serde_json::{Value, json};

use crate::error::AppResult;
use crate::night::{self, NightDetail, NightSummary};

pub const DREAM_TOOL: &str = "dream_journal";

/// Longest answer the tool gives, in characters.
const ANSWER_BUDGET: usize = 6000;

fn day(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%A %Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| iso.to_string())
}

fn memories_waiting(conn: &Connection) -> AppResult<usize> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sleep_proposals WHERE target = 'memory' AND status = 'pending'",
        [],
        |r| r.get(0),
    )?;
    Ok(n as usize)
}

fn facts_held(conn: &Connection) -> AppResult<usize> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sleep_proposals WHERE target = 'wiki' AND status = 'held'",
        [],
        |r| r.get(0),
    )?;
    Ok(n as usize)
}

/// The note every chat gets: that OpenHarness sleeps, and what its last
/// night did. `tool` says whether dream_journal is offered in this chat.
pub fn prompt_note(conn: &Connection, tool: bool) -> AppResult<String> {
    let mut note = String::from(
        "## Sleep\n\nOpenHarness (the app you run in) has a Sleep mode. While it sleeps, it reads recent chats, files project facts into project wikis that are turned on, and suggests memory changes that the person keeps or rejects in the morning in the Dream Journal. The person starts it with the moon button or Go to Sleep in ⌘K, or on a schedule or after idle time set in Settings › Sleep. The animated night sky is its dreaming.",
    );
    let nights: Vec<NightSummary> = night::list_nights(conn)?;
    match nights.iter().find(|n| n.status != "skipped") {
        None => note.push_str("\n\nIt hasn't slept yet."),
        Some(n) => {
            note.push_str(&format!(
                "\n\nLast slept: {} ({}). {}",
                day(&n.started_at),
                n.status,
                n.summary.trim()
            ));
            let waiting = memories_waiting(conn)?;
            let held = facts_held(conn)?;
            if waiting > 0 {
                note.push_str(&format!(
                    " {waiting} memory change{} wait for the person's review.",
                    if waiting == 1 { "" } else { "s" }
                ));
            }
            if held > 0 {
                note.push_str(&format!(
                    " {held} project fact{} wait for a wiki to be turned on.",
                    if held == 1 { "" } else { "s" }
                ));
            }
            let (current, retired): (i64, i64) = conn.query_row(
                "SELECT COALESCE(SUM(status = 'active'), 0), COALESCE(SUM(status IN ('stale', 'superseded')), 0) FROM sleep_facts",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            if current + retired > 0 {
                note.push_str(&format!(
                    " Across nights it keeps {current} project fact{}, each with a confidence, the date it was last seen and the files it was checked against; {retired} were retired as no longer true.",
                    if current == 1 { "" } else { "s" }
                ));
            }
        }
    }
    if tool {
        note.push_str(&format!(
            "\n\nWhen asked what you dreamed, learned while asleep, or noticed about a project overnight, call {DREAM_TOOL} (with `project` alone for everything known about a project). Don't guess."
        ));
    }
    Ok(note)
}

pub fn tool_def() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": DREAM_TOOL,
            "description": "Read the Dream Journal: what OpenHarness learned while asleep. With no arguments it lists recent nights. With `night` (an id, a date like 2026-12-14, or \"last\") it shows what that night learned: memory changes and their review status, and project facts filed into wikis or waiting for one, with the chats they came from. With only `project` it shows everything known about that project across nights: current facts with confidence, when each was last seen and the files it was checked against, and facts retired as out of date.",
            "parameters": {
                "type": "object",
                "properties": {
                    "night": { "type": "string", "description": "\"last\", a date (YYYY-MM-DD) or a night id" },
                    "project": { "type": "string", "description": "Only facts about this project (part of its name)" }
                }
            }
        }
    })
}

fn find_night<'a>(nights: &'a [NightSummary], want: &str) -> Option<&'a NightSummary> {
    let want = want.trim();
    if want.is_empty() || want.eq_ignore_ascii_case("last") || want.eq_ignore_ascii_case("latest") {
        return nights.iter().find(|n| n.status != "skipped");
    }
    nights
        .iter()
        .find(|n| n.id == want || n.id.starts_with(want))
        .or_else(|| {
            nights
                .iter()
                .find(|n| day(&n.started_at).contains(want) || n.started_at.starts_with(want))
        })
}

fn list(nights: &[NightSummary]) -> String {
    if nights.is_empty() {
        return "OpenHarness hasn't slept yet. The person can start a night with Go to Sleep."
            .into();
    }
    let mut out = String::from("Nights, newest first:\n");
    for n in nights.iter().take(14) {
        out.push_str(&format!(
            "- {} · {} · id {} · {}\n",
            day(&n.started_at),
            n.status,
            &n.id[..n.id.len().min(8)],
            n.summary.trim()
        ));
    }
    out
}

fn describe(d: &NightDetail, project: Option<&str>) -> String {
    let n = &d.night;
    let mut out = format!(
        "Night of {} ({}, {}, model {}).\n{}\n",
        day(&n.started_at),
        n.status,
        n.trigger,
        n.model,
        n.summary.trim()
    );
    let wanted = |pid: &Option<String>| match (project, pid) {
        (None, _) => true,
        (Some(q), Some(pid)) => d
            .projects
            .get(pid)
            .is_some_and(|name| name.to_lowercase().contains(&q.to_lowercase())),
        (Some(_), None) => false,
    };
    let memory: Vec<_> = d
        .proposals
        .iter()
        .filter(|p| p.target == "memory")
        .collect();
    if project.is_none() && !memory.is_empty() {
        out.push_str("\nMemory changes (the person decides; pending ones are not saved yet):\n");
        for p in memory {
            let old: Vec<_> = p
                .memories
                .iter()
                .filter_map(|m| m.text.as_deref())
                .collect();
            out.push_str(&format!("- [{}] {} {}", p.status, p.op, p.text.trim()));
            if !old.is_empty() {
                out.push_str(&format!(" (was: {})", old.join(" / ")));
            }
            out.push('\n');
        }
    }
    let facts: Vec<_> = d
        .proposals
        .iter()
        .filter(|p| p.target == "wiki" && wanted(&p.project_id))
        .collect();
    if !facts.is_empty() {
        out.push_str("\nProject facts (filed = in the project's wiki; held = waiting for its wiki to be turned on):\n");
        for p in facts {
            let project = p
                .project_id
                .as_ref()
                .and_then(|id| d.projects.get(id))
                .map(String::as_str)
                .unwrap_or("a project");
            let status = if p.status == "applied" {
                "filed"
            } else {
                p.status.as_str()
            };
            let chats: Vec<_> = p
                .chats
                .iter()
                .map(|c| format!("“{}” {}", c.title, c.date))
                .collect();
            out.push_str(&format!(
                "- [{status}] {project} › {}: {} (from {})\n",
                p.title.as_deref().unwrap_or("page"),
                p.text.trim(),
                chats.join(", ")
            ));
        }
    } else if project.is_some() {
        out.push_str("\nNo facts about that project this night.\n");
    }
    if d.dropped > 0 {
        out.push_str(&format!(
            "\n{} claims were dropped as unsupported.\n",
            d.dropped
        ));
    }
    out
}

fn clip_answer(mut text: String) -> String {
    if text.len() > ANSWER_BUDGET {
        let mut cut = ANSWER_BUDGET;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
        text.push_str("\n… (more in the Dream Journal)");
    }
    text
}

/// What the fact graph holds about a project: current facts, strongest
/// first, then the ones retired as out of date.
fn known(conn: &Connection, query: &str) -> AppResult<Option<String>> {
    let q = query.to_lowercase();
    let Some(p) = crate::projects::list(conn)?
        .into_iter()
        .find(|p| p.id == query || p.name.to_lowercase().contains(&q))
    else {
        return Ok(None);
    };
    let now = chrono::Utc::now();
    let mut current = crate::facts::list(conn, Some(&p.id), &["active"])?;
    current.sort_by(|a, b| {
        crate::facts::effective(b, now)
            .partial_cmp(&crate::facts::effective(a, now))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let retired = crate::facts::list(conn, Some(&p.id), &["stale", "superseded"])?;
    if current.is_empty() && retired.is_empty() {
        return Ok(None);
    }
    let mut out = format!(
        "What sleep knows about {} ({} current fact{}):\n",
        p.name,
        current.len(),
        if current.len() == 1 { "" } else { "s" }
    );
    for f in &current {
        let files: Vec<_> = f.files.iter().map(|r| r.path.as_str()).collect();
        out.push_str(&format!(
            "- {} (confidence {:.0}%, seen {}×, last {}{}{})\n",
            f.text.trim(),
            crate::facts::effective(f, now) * 100.0,
            f.seen_count.max(1),
            day(&f.last_seen),
            if files.is_empty() {
                String::new()
            } else {
                format!(", checked against {}", files.join(", "))
            },
            if f.filed { ", in the wiki" } else { "" }
        ));
    }
    if !retired.is_empty() {
        out.push_str("\nRetired (no longer true):\n");
        for f in retired.iter().take(12) {
            out.push_str(&format!(
                "- {} ({}: {})\n",
                f.text.trim(),
                f.status,
                f.reason.as_deref().unwrap_or("replaced by a newer fact")
            ));
        }
    }
    Ok(Some(out))
}

pub fn run(conn: &Connection, args: &Value) -> (bool, String) {
    let nights = match night::list_nights(conn) {
        Ok(n) => n,
        Err(e) => return (false, format!("Error: {e}")),
    };
    let project = args
        .get("project")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|p| !p.is_empty());
    let want = args.get("night").and_then(Value::as_str);
    if want.is_none() && project.is_none() {
        return (true, list(&nights));
    }
    if let (None, Some(q)) = (want, project) {
        // Nothing in the graph yet (nights before it existed): fall back
        // to the last night's facts about the project.
        match known(conn, q) {
            Ok(Some(text)) => return (true, clip_answer(text)),
            Ok(None) => {}
            Err(e) => return (false, format!("Error: {e}")),
        }
    }
    let Some(n) = find_night(&nights, want.unwrap_or("last")) else {
        return (
            false,
            format!("No night matches that.\n\n{}", list(&nights)),
        );
    };
    match night::night_detail(conn, &n.id) {
        Ok(d) => (true, clip_answer(describe(&d, project))),
        Err(e) => (false, format!("Error: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        crate::db::migrate(&conn).unwrap();
        conn
    }

    fn seed(conn: &Connection) {
        conn.execute(
            "INSERT INTO sleep_nights (id, started_at, ended_at, trigger, status, model, summary) VALUES ('n1abcdef9', '2026-12-14T02:00:00+00:00', '2026-12-14T02:18:00+00:00', 'manual', 'done', 'ollama::qwen4', 'Read 3 chats, filed 1 fact on 1 wiki page, 1 memory to review.')",
            [],
        )
        .unwrap();
        let p = crate::projects::create(
            conn,
            crate::projects::ProjectDraft {
                name: "Breakout".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let ins = |id: &str,
                   target: &str,
                   op: &str,
                   status: &str,
                   project: Option<&str>,
                   payload: Value| {
            conn.execute(
                "INSERT INTO sleep_proposals (id, night_id, target, op, project_id, payload, status, created_at) VALUES (?1, 'n1abcdef9', ?2, ?3, ?4, ?5, ?6, '2026-12-14T02:10:00Z')",
                rusqlite::params![id, target, op, project, payload.to_string(), status],
            )
            .unwrap();
        };
        ins(
            "m",
            "memory",
            "add",
            "pending",
            None,
            json!({"text": "Prefers MUI.", "chats": [{"id": "c1", "title": "Theme", "date": "2026-12-13"}]}),
        );
        ins(
            "w",
            "wiki",
            "create",
            "applied",
            Some(&p.id),
            json!({"text": "Levels live in src/levels.json.", "title": "Levels", "page": "pages/levels.md", "chats": [{"id": "c2", "title": "Levels refactor", "date": "2026-12-13"}]}),
        );
    }

    #[test]
    fn the_note_says_it_has_not_slept_yet() {
        let conn = db();
        let note = prompt_note(&conn, true).unwrap();
        assert!(note.contains("Sleep mode"));
        assert!(note.contains("hasn't slept yet"));
        assert!(note.contains(DREAM_TOOL));
        assert!(!prompt_note(&conn, false).unwrap().contains(DREAM_TOOL));
    }

    #[test]
    fn the_note_names_last_night_and_what_waits() {
        let conn = db();
        seed(&conn);
        let note = prompt_note(&conn, true).unwrap();
        assert!(note.contains("Last slept:"), "{note}");
        assert!(note.contains("Read 3 chats"));
        assert!(note.contains("1 memory change wait"));
    }

    #[test]
    fn the_tool_lists_nights_and_reads_one() {
        let conn = db();
        seed(&conn);
        let (ok, text) = run(&conn, &json!({}));
        assert!(ok);
        assert!(text.contains("n1abcdef"), "{text}");
        let (ok, text) = run(&conn, &json!({"night": "last"}));
        assert!(ok);
        assert!(text.contains("[pending] add Prefers MUI."), "{text}");
        assert!(text.contains("[filed] Breakout › Levels: Levels live in src/levels.json. (from “Levels refactor” 2026-12-13)"), "{text}");
        let (_, text) = run(&conn, &json!({"project": "break"}));
        assert!(text.contains("Levels live"));
        assert!(!text.contains("Prefers MUI"));
        let (_, text) = run(&conn, &json!({"night": "2026-12-14"}));
        assert!(text.contains("Night of"));
        let (ok, text) = run(&conn, &json!({"night": "1999-01-01"}));
        assert!(!ok);
        assert!(text.contains("No night matches"));
    }

    #[test]
    fn project_alone_shows_what_is_known_and_what_was_retired() {
        let conn = db();
        let p = crate::projects::create(
            &conn,
            crate::projects::ProjectDraft {
                name: "Breakout Game.".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let now = chrono::Utc::now().to_rfc3339();
        let fact = |id: &str, text: &str, status: &str| crate::facts::Fact {
            id: id.into(),
            project_id: p.id.clone(),
            text: text.into(),
            confidence: 0.8,
            last_seen: now.clone(),
            first_seen: now.clone(),
            seen_count: 2,
            status: status.into(),
            reason: (status == "stale").then(|| "LEVELS is defined on line 31".into()),
            files: vec![crate::facts::FileRef {
                path: "lib/game.js".into(),
                hash: "h".into(),
            }],
            ..Default::default()
        };
        crate::facts::insert(
            &conn,
            &fact("f1", "Levels live in lib/levels.js.", "active"),
        )
        .unwrap();
        crate::facts::insert(&conn, &fact("f2", "LEVELS is undefined.", "stale")).unwrap();
        let (ok, text) = run(&conn, &json!({"project": "breakout"}));
        assert!(ok);
        assert!(text.contains("1 current fact"), "{text}");
        assert!(
            text.contains("Levels live in lib/levels.js. (confidence 80%, seen 2×"),
            "{text}"
        );
        assert!(text.contains("checked against lib/game.js"), "{text}");
        assert!(
            text.contains("LEVELS is undefined. (stale: LEVELS is defined on line 31)"),
            "{text}"
        );
        let note = prompt_note(&conn, true).unwrap();
        assert!(
            !note.contains("keeps 1 project fact"),
            "no night yet, so no counts: {note}"
        );
    }
}
