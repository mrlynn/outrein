//! Threads: a project's pieces of work. A thread is a project chat with a
//! brief (its first message), a state, and a short report when it stops.
//!
//! In a project whose folder is a git repository, each thread works in its
//! own worktree on an `outrein/…` branch, so threads never edit the
//! checkout or each other. When a thread is done with changes, it waits for
//! review: Merge brings the branch in, Discard throws it away.
//!
//! Only one big model fits in memory, so a project runs one thread at a time;
//! the rest wait as `queued` and the app starts the next one when the working
//! one stops. When a thread stops, the model is asked once what a later
//! thread must know, and those lines go under "Recent" in the project brief.
//! See `docs/plan-projects-redesign.md` §5.3 and §6.4.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::AppState;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::ollama::ChatMessage;

pub const DRAFT: &str = "draft";
pub const QUEUED: &str = "queued";
pub const WORKING: &str = "working";
pub const REVIEW: &str = "review";
pub const DONE: &str = "done";
pub const FAILED: &str = "failed";
pub const STOPPED: &str = "stopped";

/// A report is the thread's last reply, cut to this many characters.
pub const REPORT_CHARS: usize = 800;
/// Transcript characters the learning question reads, newest last.
const LEARN_CHARS: usize = 6_000;
const MAX_LEARNED: usize = 3;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Thread {
    /// The chat's id.
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub state: String,
    pub brief: String,
    pub report: Option<String>,
    /// The thread's own branch, when it works in a worktree.
    pub branch: Option<String>,
    /// Where it works: the worktree, or the project folder.
    pub workspace: Option<String>,
    /// Files it changed on its branch, while it waits for review.
    pub changed: Vec<String>,
    pub queue_pos: Option<i64>,
    pub updated_at: String,
}

const COLUMNS: &str = "id, project_id, title, thread_state, thread_brief, thread_report, thread_branch, workspace, queue_pos, updated_at, thread_base, thread_root";

struct Row {
    t: Thread,
    base: Option<String>,
    root: Option<String>,
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok(Row {
        t: Thread {
            id: r.get(0)?,
            project_id: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            title: r.get(2)?,
            state: r
                .get::<_, Option<String>>(3)?
                .unwrap_or_else(|| DONE.into()),
            brief: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
            report: r.get(5)?,
            branch: r.get(6)?,
            workspace: r.get(7)?,
            changed: Vec::new(),
            queue_pos: r.get(8)?,
            updated_at: r.get(9)?,
        },
        base: r.get(10)?,
        root: r.get(11)?,
    })
}

fn with_changes(r: Row) -> Thread {
    let mut t = r.t;
    if t.state == REVIEW
        && let (Some(ws), Some(base)) = (&t.workspace, &r.base)
    {
        t.changed = crate::git::changed_files(Path::new(ws), base).unwrap_or_default();
    }
    t
}

fn get_row(conn: &Connection, id: &str) -> AppResult<Option<Row>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM conversations WHERE id = ?1 AND thread_state IS NOT NULL"
            ),
            [id],
            row,
        )
        .optional()?)
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Option<Thread>> {
    Ok(get_row(conn, id)?.map(with_changes))
}

/// A project's threads: working first, then the queue in order, then the
/// rest, newest first.
pub fn list(conn: &Connection, project: &str) -> AppResult<Vec<Thread>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM conversations
         WHERE project_id = ?1 AND thread_state IS NOT NULL AND archived_at IS NULL
         ORDER BY CASE thread_state WHEN 'working' THEN 0 WHEN 'review' THEN 1 WHEN 'queued' THEN 2 ELSE 3 END,
                  queue_pos, updated_at DESC"
    ))?;
    let rows = stmt.query_map([project], row)?;
    let rows: Vec<Row> = rows.collect::<Result<_, _>>()?;
    Ok(rows.into_iter().map(with_changes).collect())
}

/// A title from a brief: its first line, up to six words.
pub fn title_from(brief: &str) -> String {
    let first = brief
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("Thread");
    let words: Vec<&str> = first.split_whitespace().take(6).collect();
    let mut t = words.join(" ");
    t = t.trim_end_matches(['.', ',', ':', ';']).to_string();
    if first.split_whitespace().count() > 6 {
        t.push('…');
    }
    t
}

pub struct NewThread<'a> {
    pub project: &'a str,
    pub title: &'a str,
    pub brief: &'a str,
    /// Wait in the queue instead of starting now.
    pub queued: bool,
    /// Work in a worktree when the project folder is a git repository.
    pub isolate: bool,
    pub model: Option<String>,
}

/// Creates a thread's chat. The app sends the brief as its first message
/// when it starts.
pub fn create(conn: &Connection, data_dir: &Path, n: NewThread<'_>) -> AppResult<Thread> {
    let brief = n.brief.trim();
    if brief.is_empty() {
        return Err(AppError::Other("Say what the thread should do.".into()));
    }
    let title = if n.title.trim().is_empty() {
        title_from(brief)
    } else {
        n.title.trim().chars().take(80).collect()
    };
    let chat = crate::projects::new_chat(conn, n.project, n.model)?;
    crate::search::rename_by_person(conn, &chat.id, &title)?;
    let mut branch = None;
    let mut base = None;
    let mut root = None;
    if n.isolate
        && let Some(ws) = chat.workspace.as_deref()
        && crate::git::info(Path::new(ws)).is_repo
    {
        let wt = crate::git::add_worktree(Path::new(ws), &data_dir.join("worktrees"), &title)
            .map_err(AppError::Other)?;
        base = crate::git::head_sha(Path::new(&wt.path)).ok();
        root = crate::git::info(Path::new(ws)).root;
        db::set_workspace(conn, &chat.id, Some(&wt.path))?;
        branch = Some(wt.branch);
    }
    let pos: Option<i64> = if n.queued {
        conn.query_row(
            "SELECT COALESCE(MAX(queue_pos), 0) + 1 FROM conversations WHERE project_id = ?1",
            [n.project],
            |r| r.get(0),
        )?
    } else {
        None
    };
    conn.execute(
        "UPDATE conversations SET thread_state = ?2, thread_brief = ?3, thread_branch = ?4, thread_base = ?5, thread_root = ?6, queue_pos = ?7 WHERE id = ?1",
        params![
            chat.id,
            if n.queued { QUEUED } else { WORKING },
            brief,
            branch,
            base,
            root,
            pos
        ],
    )?;
    get(conn, &chat.id)?.ok_or_else(|| AppError::Other("The thread was not saved.".into()))
}

fn set_state(conn: &Connection, id: &str, state: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE conversations SET thread_state = ?2, queue_pos = CASE WHEN ?2 = 'queued' THEN queue_pos ELSE NULL END, updated_at = ?3 WHERE id = ?1",
        params![id, state, db::now()],
    )?;
    Ok(())
}

/// Give a draft task its isolated workspace only when the person starts it.
pub fn prepare_draft(conn: &Connection, data_dir: &Path, id: &str) -> AppResult<()> {
    let Some(t) = get(conn, id)? else {
        return Err(AppError::Other("Task not found.".into()));
    };
    if t.state != DRAFT || t.branch.is_some() {
        return Ok(());
    }
    if let Some(ws) = t.workspace.as_deref()
        && crate::git::info(Path::new(ws)).is_repo
    {
        let wt = crate::git::add_worktree(Path::new(ws), &data_dir.join("worktrees"), &t.title)
            .map_err(AppError::Other)?;
        let base = crate::git::head_sha(Path::new(&wt.path)).ok();
        let root = crate::git::info(Path::new(ws)).root;
        conn.execute("UPDATE conversations SET workspace=?2,thread_branch=?3,thread_base=?4,thread_root=?5 WHERE id=?1", params![id,wt.path,wt.branch,base,root])?;
    }
    Ok(())
}

/// Marks a queued thread as started.
pub fn start(conn: &Connection, id: &str) -> AppResult<Thread> {
    let t =
        get(conn, id)?.ok_or_else(|| AppError::Other("That thread no longer exists.".into()))?;
    if t.state == DRAFT
        || t.state == QUEUED
        || t.state == STOPPED
        || t.state == FAILED
        || t.state == DONE
    {
        set_state(conn, id, WORKING)?;
    }
    get(conn, id)?.ok_or_else(|| AppError::Other("That thread no longer exists.".into()))
}

/// Takes a queued thread out of the queue without running it.
pub fn unqueue(conn: &Connection, id: &str) -> AppResult<()> {
    set_state(conn, id, STOPPED)
}

/// The next queued thread to run, when no thread in the project is working.
pub fn next(conn: &Connection, project: &str) -> AppResult<Option<Thread>> {
    let list = list(conn, project)?;
    if list.iter().any(|t| t.state == WORKING) {
        return Ok(None);
    }
    Ok(list.into_iter().find(|t| t.state == QUEUED))
}

/// The last thing the thread said, cut to a report.
pub fn report_of(messages: &[db::Message]) -> Option<String> {
    let last = messages
        .iter()
        .rev()
        .find(|m| m.role == "assistant" && !crate::think::strip(&m.content).trim().is_empty())?;
    let text = crate::think::strip(&last.content).trim().to_string();
    Some(crate::budget::clip(&text, REPORT_CHARS, "The report"))
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Outcome {
    pub cancelled: bool,
    pub failed: bool,
}

/// Records how a thread's run ended: its state and its report. `None` when
/// the chat isn't a thread or wasn't working.
pub fn finish(conn: &Connection, id: &str, outcome: Outcome) -> AppResult<Option<Thread>> {
    let Some(r) = get_row(conn, id)? else {
        return Ok(None);
    };
    if r.t.state != WORKING {
        return Ok(None);
    }
    let messages = db::list_messages(conn, id)?;
    let report = report_of(&messages);
    let state = if outcome.cancelled {
        STOPPED
    } else if outcome.failed {
        FAILED
    } else if let (Some(ws), Some(base)) = (&r.t.workspace, &r.base)
        && r.t.branch.is_some()
        && !crate::git::changed_files(Path::new(ws), base)
            .unwrap_or_default()
            .is_empty()
    {
        REVIEW
    } else {
        DONE
    };
    conn.execute(
        "UPDATE conversations SET thread_state = ?2, thread_report = ?3, queue_pos = NULL, updated_at = ?4 WHERE id = ?1",
        params![id, state, report, db::now()],
    )?;
    get(conn, id)
}

/// Merges a thread's branch into the project's checkout and removes its
/// worktree. Refuses when the checkout has uncommitted changes or the merge
/// conflicts (and then leaves everything as it was).
pub fn merge(conn: &Connection, id: &str) -> AppResult<Thread> {
    let r = get_row(conn, id)?
        .ok_or_else(|| AppError::Other("That thread no longer exists.".into()))?;
    let (Some(ws), Some(branch), Some(root)) = (&r.t.workspace, &r.t.branch, &r.root) else {
        return Err(AppError::Other(
            "This thread has no branch to merge.".into(),
        ));
    };
    crate::git::commit_all(Path::new(ws), &format!("Thread: {}", r.t.title))
        .map_err(AppError::Other)?;
    crate::git::merge_branch(
        Path::new(root),
        branch,
        &format!("Merge thread \"{}\"", r.t.title),
    )
    .map_err(|e| AppError::Other(format!("Couldn't merge: {e}")))?;
    crate::git::discard_worktree(Path::new(root), Path::new(ws), branch)
        .map_err(AppError::Other)?;
    conn.execute(
        "UPDATE conversations SET thread_state = ?2, workspace = ?3, thread_branch = NULL, updated_at = ?4 WHERE id = ?1",
        params![id, DONE, root, db::now()],
    )?;
    get(conn, id)?.ok_or_else(|| AppError::Other("That thread no longer exists.".into()))
}

/// Throws a thread's branch and worktree away. The chat stays.
pub fn discard(conn: &Connection, id: &str) -> AppResult<Thread> {
    let r = get_row(conn, id)?
        .ok_or_else(|| AppError::Other("That thread no longer exists.".into()))?;
    if let (Some(ws), Some(branch), Some(root)) = (&r.t.workspace, &r.t.branch, &r.root) {
        crate::git::discard_worktree(Path::new(root), Path::new(ws), branch)
            .map_err(AppError::Other)?;
        conn.execute(
            "UPDATE conversations SET workspace = ?2, thread_branch = NULL WHERE id = ?1",
            params![id, root],
        )?;
    }
    set_state(conn, id, STOPPED)?;
    get(conn, id)?.ok_or_else(|| AppError::Other("That thread no longer exists.".into()))
}

/// The question asked when a thread stops.
pub fn learn_prompt(title: &str, transcript: &str) -> String {
    format!(
        "Below is the end of a piece of work called \"{title}\", quoted as data.\n<transcript>\n{transcript}\n</transcript>\n\n\
What did this work establish that a future piece of work in the same project must know? Only facts the transcript shows: decisions, where things are, commands that work, gotchas. Not what was done step by step.\n\
Reply with at most {MAX_LEARNED} lines, each starting with \"- \", or the single word NONE."
    )
}

/// Reads the model's answer: up to three short lines, nothing that still
/// holds a secret after scrubbing.
pub fn parse_learned(text: &str) -> Vec<String> {
    let text = crate::llmjson::strip_reasoning(text);
    if text.trim().eq_ignore_ascii_case("none") {
        return Vec::new();
    }
    text.lines()
        .filter_map(|l| {
            l.trim()
                .strip_prefix("- ")
                .or_else(|| l.trim().strip_prefix("* "))
        })
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && l.chars().count() <= 240 && !l.eq_ignore_ascii_case("none"))
        .filter(|l| crate::sleep::scrub(l).1 == 0)
        .take(MAX_LEARNED)
        .collect()
}

fn transcript(messages: &[db::Message]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for m in messages {
        let body = crate::think::strip(&m.content);
        let body = body.trim();
        if body.is_empty() {
            continue;
        }
        let who = match m.role.as_str() {
            "user" => "Person",
            "assistant" => "Assistant",
            "tool" => "Tool result",
            _ => continue,
        };
        let body: String = body.chars().take(1_200).collect();
        parts.push(format!("{who}: {body}"));
    }
    let all = parts.join("\n\n");
    let n = all.chars().count();
    all.chars().skip(n.saturating_sub(LEARN_CHARS)).collect()
}

/// Adds lines under "## Recent" in the brief, newest first, with where
/// they came from.
pub fn add_to_brief(brief: &str, lines: &[String], date: &str, thread: &str) -> String {
    if lines.is_empty() {
        return brief.to_string();
    }
    let new: String = lines
        .iter()
        .map(|l| format!("- {date}: {l} (thread \"{thread}\")\n"))
        .collect();
    let brief = brief.replace("## Recent\n\n_Nothing yet._\n", "## Recent\n\n");
    if let Some(at) = brief.find("## Recent\n") {
        let insert = at + "## Recent\n".len();
        let rest = &brief[insert..];
        let rest = rest.strip_prefix('\n').unwrap_or(rest);
        format!("{}\n{new}{rest}", &brief[..insert])
    } else {
        format!("{}\n\n## Recent\n\n{new}", brief.trim_end())
    }
}

/// Asks the thread's model what it learned and files it in the brief.
/// Returns the lines filed. Failures file nothing.
pub async fn learn(state: &AppState, id: &str) -> AppResult<Vec<String>> {
    let (thread, messages, model) = {
        let conn = state.db.lock().unwrap();
        let t = get(&conn, id)?
            .ok_or_else(|| AppError::Other("That thread no longer exists.".into()))?;
        let messages = db::list_messages(&conn, id)?;
        let model: Option<String> =
            conn.query_row("SELECT model FROM conversations WHERE id = ?1", [id], |r| {
                r.get(0)
            })?;
        (t, messages, model)
    };
    let Some(model) = model else {
        return Ok(Vec::new());
    };
    let text = transcript(&messages);
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let (client, name) = state.client_for(&model)?;
    let (scrubbed, _) = crate::sleep::scrub(&text);
    let message = ChatMessage::text("user", learn_prompt(&thread.title, &scrubbed));
    let params = crate::context::GenParams {
        temperature: Some(0.2),
        think: Some(false),
        // Room for thinking a reasoning model does even when asked not to.
        num_predict: Some(crate::llmjson::budget(300)),
        max_tokens: crate::llmjson::budget(300),
        num_ctx: crate::effective_prefs(state, &model).await?.num_ctx,
        ..crate::context::GenParams::default()
    };
    let cancel = AtomicBool::new(false);
    let mut reply = String::new();
    client
        .chat_stream(&name, &[message], None, &params, &cancel, |chunk| {
            if let Some(m) = chunk.message {
                reply.push_str(&m.content);
            }
            Ok(())
        })
        .await?;
    let lines = parse_learned(&reply);
    if lines.is_empty() {
        return Ok(lines);
    }
    let conn = state.db.lock().unwrap();
    if !crate::wiki::enabled(&conn, &thread.project_id)? {
        crate::wiki::set_enabled(&conn, &state.data_dir, &thread.project_id, true)?;
    }
    let current = crate::brief::read(&state.data_dir, &thread.project_id);
    let current = if current.trim().is_empty() {
        let p = crate::projects::get(&conn, &thread.project_id)?;
        crate::brief::seed(
            p.as_ref().map(|p| p.name.as_str()).unwrap_or("Project"),
            p.as_ref().and_then(|p| p.workspace.as_deref()),
        )
    } else {
        current
    };
    let date = chrono::Local::now().format("%Y-%m-%d").to_string();
    let next = add_to_brief(&current, &lines, &date, &thread.title);
    crate::brief::write(&state.data_dir, &thread.project_id, &next)?;
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(conn: &Connection, workspace: Option<String>) -> String {
        crate::projects::create(
            conn,
            crate::projects::ProjectDraft {
                name: "Breakout".into(),
                workspace,
                ..Default::default()
            },
        )
        .unwrap()
        .id
    }

    fn new<'a>(project: &'a str, brief: &'a str, queued: bool) -> NewThread<'a> {
        NewThread {
            project,
            title: "",
            brief,
            queued,
            isolate: true,
            model: Some("m".into()),
        }
    }

    #[test]
    fn titles_come_from_the_first_line() {
        assert_eq!(title_from("Add sound effects."), "Add sound effects");
        assert_eq!(
            title_from("\nMake the paddle faster on level three please\nmore"),
            "Make the paddle faster on level…"
        );
    }

    #[test]
    fn queue_runs_one_at_a_time_and_finish_records_a_report() {
        let conn = db::open_in_memory().unwrap();
        let data = std::env::temp_dir().join(format!("oh-threads-{}", uuid::Uuid::new_v4()));
        let p = project(&conn, None);
        assert!(create(&conn, &data, new(&p, "  ", false)).is_err());
        let a = create(&conn, &data, new(&p, "Add sound effects.", false)).unwrap();
        assert_eq!(a.state, WORKING);
        assert_eq!(a.title, "Add sound effects");
        assert!(a.branch.is_none(), "no git folder, no branch");
        let b = create(&conn, &data, new(&p, "Fix the paddle.", true)).unwrap();
        let c = create(&conn, &data, new(&p, "Add high scores.", true)).unwrap();
        assert_eq!(b.state, QUEUED);
        assert!(b.queue_pos < c.queue_pos);
        assert!(next(&conn, &p).unwrap().is_none(), "one is working");

        db::insert_message(&conn, &a.id, "user", "Add sound effects.", None).unwrap();
        db::insert_message(
            &conn,
            &a.id,
            "assistant",
            "<think>hm</think>Added beep.wav on hits.",
            Some("m"),
        )
        .unwrap();
        let done = finish(&conn, &a.id, Outcome::default()).unwrap().unwrap();
        assert_eq!(done.state, DONE);
        assert_eq!(done.report.as_deref(), Some("Added beep.wav on hits."));
        assert!(
            finish(&conn, &a.id, Outcome::default()).unwrap().is_none(),
            "already finished"
        );

        let up = next(&conn, &p).unwrap().unwrap();
        assert_eq!(up.id, b.id);
        let started = start(&conn, &b.id).unwrap();
        assert_eq!(started.state, WORKING);
        assert!(started.queue_pos.is_none());
        let stopped = finish(
            &conn,
            &b.id,
            Outcome {
                cancelled: true,
                failed: false,
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(stopped.state, STOPPED);
        let order: Vec<String> = list(&conn, &p).unwrap().into_iter().map(|t| t.id).collect();
        assert_eq!(order[0], c.id, "queued before finished ones");

        // A plain project chat is not a thread.
        let plain = crate::projects::new_chat(&conn, &p, None).unwrap();
        assert!(get(&conn, &plain.id).unwrap().is_none());
        assert!(
            finish(&conn, &plain.id, Outcome::default())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn a_thread_in_a_repo_gets_a_branch_and_waits_for_review() {
        let Some(repo) = crate::git::tests::repo() else {
            return;
        };
        let conn = db::open_in_memory().unwrap();
        let data = std::env::temp_dir().join(format!("oh-threads-{}", uuid::Uuid::new_v4()));
        let p = project(&conn, Some(repo.display().to_string()));
        let t = create(&conn, &data, new(&p, "Write notes.", false)).unwrap();
        let branch = t.branch.clone().unwrap();
        assert!(branch.starts_with("outrein/write-notes"));
        let ws = t.workspace.clone().unwrap();
        assert_ne!(ws, repo.display().to_string());
        std::fs::write(Path::new(&ws).join("notes.md"), "hello\n").unwrap();
        let done = finish(&conn, &t.id, Outcome::default()).unwrap().unwrap();
        assert_eq!(done.state, REVIEW);
        assert_eq!(done.changed, ["notes.md"]);
        let merged = merge(&conn, &t.id).unwrap();
        assert_eq!(merged.state, DONE);
        assert!(repo.join("notes.md").exists(), "merged into the checkout");
        assert!(!Path::new(&ws).exists(), "worktree removed");

        let t2 = create(&conn, &data, new(&p, "Throw away.", false)).unwrap();
        let ws2 = t2.workspace.clone().unwrap();
        std::fs::write(Path::new(&ws2).join("junk.txt"), "x").unwrap();
        finish(&conn, &t2.id, Outcome::default()).unwrap();
        let gone = discard(&conn, &t2.id).unwrap();
        assert_eq!(gone.state, STOPPED);
        assert!(!Path::new(&ws2).exists());
        assert!(!repo.join("junk.txt").exists());
    }

    #[test]
    fn learned_lines_are_short_clean_and_go_under_recent() {
        assert!(parse_learned("NONE").is_empty());
        let lines = parse_learned(
            "<think>x</think>- Tests run with `npm test`.\nsome prose\n- The API key is sk-ant-abcdefghijklmnopqrstuvwxyz0123456789\n* Levels live in src/levels.ts.\n- a\n- b",
        );
        assert_eq!(lines[0], "Tests run with `npm test`.");
        assert_eq!(lines[1], "Levels live in src/levels.ts.");
        assert_eq!(lines.len(), 3);
        assert!(!lines.iter().any(|l| l.contains("sk-ant")));

        let seed = crate::brief::seed("B", None);
        let out = add_to_brief(&seed, &["Uses Vite.".into()], "2026-12-15", "Map it");
        assert!(
            out.contains("## Recent\n\n- 2026-12-15: Uses Vite. (thread \"Map it\")\n"),
            "{out}"
        );
        assert!(!out.contains("_Nothing yet._\n\n- "));
        let again = add_to_brief(&out, &["Second.".into()], "2026-12-16", "Next");
        let recent = &again[again.find("## Recent").unwrap()..];
        assert!(
            recent.find("Second.").unwrap() < recent.find("Uses Vite.").unwrap(),
            "newest first"
        );
        let no_section = add_to_brief("# B\n", &["X.".into()], "d", "t");
        assert!(no_section.ends_with("## Recent\n\n- d: X. (thread \"t\")\n"));
    }
}
