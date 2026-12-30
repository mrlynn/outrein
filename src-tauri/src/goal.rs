//! Goal mode: give the agent one objective and a command that proves it is
//! done, and it keeps taking turns until that command passes.
//!
//! "Done" is never the model's say-so. After every turn the harness runs the
//! check command itself, records a progress entry, and stops only when:
//! - the check passes (`passed`), after one more turn in which the model
//!   reviews its own change, when the goal asks for that,
//! - a turn, time or token budget runs out (`budget`),
//! - several turns in a row change nothing or leave the check failing the
//!   same way (`stuck`),
//! - the person stops it, or rejects the plan (`stopped`),
//! - the model or the setup command keeps failing (`failed`).
//!
//! In a git repository each goal works in its own worktree on an
//! `outrein/goal-…` branch, and every turn is committed there, so the
//! checkout the app was built from is never edited live. When the goal ends
//! the person reviews the diff and merges or discards the branch.
//!
//! Each turn runs as an unattended agent turn under a [`GoalGuard`]: extra
//! command rules (no pushes, no branch switching, no `rm -rf`), with file
//! edits inside the worktree allowed and other Ask tools following the goal's
//! ask policy. The user's own rules and hooks still apply, and a deny in
//! either wins. These are tripwires, not a sandbox: a shell command can still
//! reach outside the worktree, so the macOS shell sandbox stays worth having.
//!
//! Goals are stored as JSON documents in the `goals` table (migration v21).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::ipc::{Channel, InvokeResponseBody};

use crate::agent::{self, AskPolicy, EditsPolicy, GoalGuard, Unattended};
use crate::error::{AppError, AppResult};
use crate::rules::CommandRule;
use crate::tools::Permission;
use crate::{AppState, db, git};

pub const DEFAULT_MAX_TURNS: u32 = 20;
pub const DEFAULT_MAX_MINUTES: u32 = 60;
pub const DEFAULT_STUCK_TURNS: u32 = 3;
pub const DEFAULT_CHECK_TIMEOUT_SECS: u64 = 20 * 60;
const MAX_TURNS_CAP: u32 = 200;
/// Model errors in a row before the goal gives up.
const MAX_ERRORS_IN_A_ROW: u32 = 2;
/// Planning turns that may end without a plan before the goal stops.
const MAX_TURNS_WITHOUT_PLAN: u32 = 2;
/// Check output kept on a progress entry.
const ENTRY_OUTPUT: usize = 2 * 1024;
/// Check output handed to the model in the next turn's prompt.
const PROMPT_OUTPUT: usize = 6 * 1024;
/// The goal's own diff shown to the model when it reviews its change.
const REVIEW_PATCH: usize = 12 * 1024;
const NOTE_CHARS: usize = 600;
/// Progress entries repeated in each prompt; older ones are summarised by count.
const PROMPT_HISTORY: usize = 8;

/// Commands a goal may never run, on top of the user's own deny rules.
pub const GUARD_DENY: &[&str] = &[
    "git push*",
    "git reset --hard*",
    "git clean*",
    "git switch*",
    "git checkout -b*",
    "git rebase*",
    "git merge*",
    "git worktree*",
    "git branch -D*",
    "git branch -d*",
    "git remote*",
    "rm -rf*",
    "rm -fr*",
    "sudo *",
];

/// Commands a goal may run without asking, so a goal with the ask policy set
/// to deny can still build, test and commit.
pub const GUARD_ALLOW: &[&str] = &[
    "cargo *",
    "npm *",
    "npx *",
    "git status*",
    "git diff*",
    "git log*",
    "git show*",
    "git add *",
    "git commit *",
    "ls*",
    "pwd",
    "cat *",
    "head *",
    "tail *",
    "wc *",
    "grep *",
    "rg *",
];

fn d_turns() -> u32 {
    DEFAULT_MAX_TURNS
}
fn d_minutes() -> u32 {
    DEFAULT_MAX_MINUTES
}
fn d_stuck() -> u32 {
    DEFAULT_STUCK_TURNS
}
fn d_check_timeout() -> u64 {
    DEFAULT_CHECK_TIMEOUT_SECS
}
fn yes() -> bool {
    true
}

/// What the person asks for when they start a goal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalSpec {
    pub objective: String,
    /// Exits 0 when the goal is met, such as `cargo test && npm test`.
    pub check_command: String,
    /// Run once in the new worktree before the first turn, such as `npm ci`.
    #[serde(default)]
    pub setup_command: Option<String>,
    #[serde(default = "d_turns")]
    pub max_turns: u32,
    #[serde(default = "d_minutes")]
    pub max_minutes: u32,
    /// Prompt plus reply tokens across all turns. None means no limit.
    #[serde(default)]
    pub max_tokens: Option<u64>,
    /// Turns in a row without progress before the goal counts as stuck.
    #[serde(default = "d_stuck")]
    pub stuck_turns: u32,
    #[serde(default = "d_check_timeout")]
    pub check_timeout_secs: u64,
    /// Plan with read-only tools first; the plan is approved once.
    #[serde(default = "yes")]
    pub plan_first: bool,
    /// Once the check passes, take one more turn in which the model reviews
    /// its own change, since a check rarely sees everything the goal asks for.
    /// Needs a branch, and turns and time left.
    #[serde(default = "yes")]
    pub self_review: bool,
    /// Tool calls set to Ask run as if approved. Off refuses them, except file
    /// edits in the worktree and the commands in [`GUARD_ALLOW`].
    #[serde(default)]
    pub allow_ask: bool,
    /// Work in a new worktree on its own branch. Only off when the person
    /// asks to work in place; a folder that is not a repository always is.
    #[serde(default = "yes")]
    pub worktree: bool,
    /// The folder to work on, when it is not the chat's own folder, such as
    /// one the chat was allowed to use. The chat moves to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Path globs, relative to the repository root, that the goal's file
    /// edits may not touch (self-improvement goals).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub protected: Vec<String>,
    /// The check may already pass and must keep passing: the goal works
    /// towards something the check doesn't see (more tests, a smaller
    /// build), and is done when it has changed something and the check
    /// still passes. Ratchet's tests and perf lanes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_passing: bool,
}

impl GoalSpec {
    pub fn normalized(mut self) -> AppResult<Self> {
        self.objective = self.objective.trim().to_string();
        self.check_command = self.check_command.trim().to_string();
        self.setup_command = self
            .setup_command
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        self.folder = self
            .folder
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if self.objective.is_empty() {
            return Err(AppError::Other("Describe the goal.".into()));
        }
        if self.check_command.is_empty() {
            return Err(AppError::Other(
                "Give a check command that exits 0 when the goal is met, such as `cargo test`."
                    .into(),
            ));
        }
        if self.max_turns == 0 || self.max_turns > MAX_TURNS_CAP {
            return Err(AppError::Other(format!(
                "Turns must be between 1 and {MAX_TURNS_CAP}."
            )));
        }
        if self.max_minutes == 0 || self.max_minutes > 24 * 60 {
            return Err(AppError::Other(
                "Minutes must be between 1 and 1440.".into(),
            ));
        }
        self.stuck_turns = self.stuck_turns.max(2);
        self.check_timeout_secs = self.check_timeout_secs.clamp(10, 4 * 60 * 60);
        self.max_tokens = self.max_tokens.filter(|t| *t > 0);
        Ok(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GoalStatus {
    /// Created; no turn has run yet.
    Ready,
    Running,
    /// The check passed. The branch waits for review.
    Passed,
    Stopped,
    Budget,
    Stuck,
    Failed,
    Merged,
    Discarded,
}

impl GoalStatus {
    /// Statuses `run` can continue from.
    pub fn can_run(self) -> bool {
        matches!(
            self,
            Self::Ready | Self::Stopped | Self::Budget | Self::Stuck | Self::Failed
        )
    }

    /// Statuses where the branch can be merged or discarded.
    pub fn can_settle(self) -> bool {
        !matches!(self, Self::Running | Self::Merged | Self::Discarded)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Running => "running",
            Self::Passed => "passed",
            Self::Stopped => "stopped",
            Self::Budget => "out of budget",
            Self::Stuck => "stuck",
            Self::Failed => "failed",
            Self::Merged => "merged",
            Self::Discarded => "discarded",
        }
    }
}

/// One line of the progress log: a turn and the check that followed it.
/// Turn 0 is the baseline check before any work.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEntry {
    pub turn: u32,
    pub at: String,
    pub check_passed: bool,
    /// Exit code, `timeout` or `error`.
    pub check_code: String,
    /// The end of the check's output.
    pub check_tail: String,
    /// Output with numbers taken out, hashed, to spot the same failure twice.
    pub check_fingerprint: String,
    pub check_seconds: f64,
    pub files_changed: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// The model's last reply of the turn, shortened.
    pub note: String,
    pub tokens: u64,
    pub seconds: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
    /// True for the turn in which the model reviewed its own change.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub review: bool,
    /// Set when the turn ended with an error instead of a reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Goal {
    pub id: String,
    pub conversation_id: String,
    pub spec: GoalSpec,
    pub status: GoalStatus,
    /// Why the goal stopped, in a sentence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// `setup`, `working`, `reviewing` or `checking` while running.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    /// Where the turns work: the worktree, or the folder itself.
    pub workspace: String,
    /// The checkout the branch merges back into.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_root: Option<String>,
    /// The chat's folder before the goal moved it into a worktree. It goes
    /// back there after a merge or discard.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_sha: Option<String>,
    /// True when each turn is committed to the goal's own branch.
    pub commits: bool,
    pub turns: u32,
    /// The turn count this run stops at. Continuing a goal raises it.
    pub turn_limit: u32,
    pub tokens: u64,
    pub elapsed_secs: u64,
    pub setup_done: bool,
    /// The plan the person approved, if the goal planned first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    pub progress: Vec<ProgressEntry>,
    /// The end of the setup command's output when it failed, for "Show output".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_sha: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl Goal {
    pub fn last_check(&self) -> Option<&ProgressEntry> {
        self.progress.last()
    }
}

// ---------------------------------------------------------------- storage

pub fn save(conn: &Connection, goal: &Goal) -> AppResult<()> {
    let body = serde_json::to_string(goal).map_err(|e| AppError::Other(e.to_string()))?;
    conn.execute(
        "INSERT INTO goals (id, conversation_id, body, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(id) DO UPDATE SET body = excluded.body, updated_at = excluded.updated_at",
        params![
            goal.id,
            goal.conversation_id,
            body,
            goal.created_at,
            goal.updated_at
        ],
    )?;
    Ok(())
}

fn parse(body: String) -> AppResult<Goal> {
    serde_json::from_str(&body)
        .map_err(|e| AppError::Other(format!("a saved goal is unreadable: {e}")))
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Goal> {
    let body: Option<String> = conn
        .query_row("SELECT body FROM goals WHERE id = ?1", params![id], |r| {
            r.get(0)
        })
        .optional()?;
    parse(body.ok_or_else(|| AppError::Other("that goal is gone".into()))?)
}

/// The chat's most recent goal.
pub fn latest_for_conversation(
    conn: &Connection,
    conversation_id: &str,
) -> AppResult<Option<Goal>> {
    let body: Option<String> = conn
        .query_row(
            "SELECT body FROM goals WHERE conversation_id = ?1 ORDER BY created_at DESC, rowid DESC LIMIT 1",
            params![conversation_id],
            |r| r.get(0),
        )
        .optional()?;
    body.map(parse).transpose()
}

/// The chat's latest goal for the app. A goal saved as running that no task
/// runs, here or in a terminal, was cut off (the app quit), so it reads as
/// stopped.
pub fn current_for_conversation(
    conn: &Connection,
    data_dir: &Path,
    conversation_id: &str,
) -> AppResult<Option<Goal>> {
    let Some(mut goal) = latest_for_conversation(conn, conversation_id)? else {
        return Ok(None);
    };
    if goal.status == GoalStatus::Running
        && !is_running(conversation_id)
        && !in_a_terminal(data_dir, conversation_id)
    {
        goal.status = GoalStatus::Stopped;
        goal.phase = None;
        goal.reason =
            Some("It was cut off when the app quit. Continue to pick it up again.".into());
        goal.updated_at = now();
        save(conn, &goal)?;
    }
    Ok(Some(goal))
}

pub fn list(conn: &Connection) -> AppResult<Vec<Goal>> {
    let mut stmt = conn.prepare("SELECT body FROM goals ORDER BY created_at DESC")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    let mut out = Vec::new();
    for body in rows {
        if let Ok(goal) = parse(body?) {
            out.push(goal);
        }
    }
    Ok(out)
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

// ---------------------------------------------------------------- stopping

fn stops() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    static STOPS: OnceLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = OnceLock::new();
    STOPS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Asks the goal running in this chat to stop after its current step.
/// Returns false when no goal is running there.
pub fn request_stop(conversation_id: &str) -> bool {
    match stops().lock().unwrap().get(conversation_id) {
        Some(flag) => {
            flag.store(true, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

pub fn is_running(conversation_id: &str) -> bool {
    stops().lock().unwrap().contains_key(conversation_id)
}

/// Whether a command in a terminal is running a goal in this chat. It works
/// in the same worktree and database, so this process keeps its hands off.
fn in_a_terminal(data_dir: &Path, conversation_id: &str) -> bool {
    crate::activity::terminal_goal(data_dir, conversation_id).is_some()
}

fn refuse_in_a_terminal(data_dir: &Path, conversation_id: &str) -> AppResult<()> {
    if in_a_terminal(data_dir, conversation_id) {
        return Err(AppError::Other(
            "This goal is still running in a terminal. Stop it first.".into(),
        ));
    }
    Ok(())
}

/// Holds a chat's stop flag while its goal runs.
struct StopSlot {
    conv: String,
    flag: Arc<AtomicBool>,
}

impl StopSlot {
    fn claim(conv: &str) -> AppResult<Self> {
        let mut map = stops().lock().unwrap();
        if map.contains_key(conv) {
            return Err(AppError::Other(
                "A goal is already running in this chat.".into(),
            ));
        }
        let flag = Arc::new(AtomicBool::new(false));
        map.insert(conv.to_string(), flag.clone());
        Ok(Self {
            conv: conv.to_string(),
            flag,
        })
    }

    fn stopped(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

impl Drop for StopSlot {
    fn drop(&mut self) {
        stops().lock().unwrap().remove(&self.conv);
    }
}

// ---------------------------------------------------------------- pure parts

/// The JavaScript package manager a folder uses, from its lockfile.
fn js_manager(dir: &Path) -> &'static str {
    let has = |p: &str| dir.join(p).exists();
    if has("pnpm-lock.yaml") {
        "pnpm"
    } else if has("yarn.lock") {
        "yarn"
    } else if has("bun.lockb") || has("bun.lock") {
        "bun"
    } else {
        "npm"
    }
}

/// `package.json`'s scripts, without the placeholder `npm init` writes for `test`.
fn package_scripts(dir: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(dir.join("package.json")) else {
        return Vec::new();
    };
    let Ok(Value::Object(pkg)) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let Some(Value::Object(scripts)) = pkg.get("scripts") else {
        return Vec::new();
    };
    scripts
        .iter()
        .filter(|(name, body)| {
            let body = body.as_str().unwrap_or_default();
            !(name.as_str() == "test" && body.contains("no test specified"))
        })
        .map(|(name, _)| name.clone())
        .collect()
}

/// `next lint` with no ESLint config asks how to set ESLint up and waits for
/// an answer, so as a check it hangs until the timeout.
fn lint_would_prompt(dir: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(dir.join("package.json")) else {
        return false;
    };
    let Ok(pkg) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    let lint = pkg["scripts"]["lint"].as_str().unwrap_or_default();
    if !lint.contains("next lint") || pkg.get("eslintConfig").is_some() {
        return false;
    }
    let configured = std::fs::read_dir(dir)
        .map(|entries| {
            entries.flatten().any(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.starts_with(".eslintrc") || n.starts_with("eslint.config")
            })
        })
        .unwrap_or(false);
    !configured
}

/// Check commands for a JavaScript project: its test script first, then
/// scripts that at least prove the code builds. Dev servers never finish, so
/// `dev` and `start` are left out.
fn js_checks(dir: &Path) -> Vec<String> {
    if !dir.join("package.json").exists() {
        return Vec::new();
    }
    let pm = js_manager(dir);
    let scripts = package_scripts(dir);
    let run = |name: &str| match (pm, name) {
        ("npm", "test") => "npm test".to_string(),
        ("npm", _) => format!("npm run {name}"),
        (pm, _) => format!("{pm} run {name}"),
    };
    let mut out = Vec::new();
    for name in ["test", "test:unit", "typecheck", "lint", "build"] {
        if name == "lint" && lint_would_prompt(dir) {
            continue;
        }
        if scripts.iter().any(|s| s == name) {
            out.push(run(name));
        }
    }
    out
}

/// Check commands that fit the folder, best first. They come from the
/// folder itself, never from a repository it happens to sit in.
pub fn suggest_checks(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let has = |p: &str| dir.join(p).exists();
    let cargo = if has("Cargo.toml") {
        Some("cargo test")
    } else if has("src-tauri/Cargo.toml") {
        Some("cargo test --manifest-path src-tauri/Cargo.toml")
    } else {
        None
    };
    let js = js_checks(dir);
    match (cargo, js.first()) {
        (Some(c), Some(j)) => {
            out.push(format!("{c} && {j}"));
            out.push(c.to_string());
        }
        (Some(c), None) => out.push(c.to_string()),
        (None, _) => {}
    }
    out.extend(js);
    if has("pyproject.toml") || has("pytest.ini") || has("setup.py") {
        out.push("pytest -q".into());
    }
    if has("go.mod") {
        out.push("go test ./...".into());
    }
    if has("Makefile") {
        out.push("make test".into());
    }
    out.dedup();
    out
}

/// A setup command for a fresh worktree, which has no installed packages.
pub fn suggest_setup(dir: &Path) -> Option<String> {
    if !dir.join("package.json").exists() {
        return None;
    }
    let locked = [
        "package-lock.json",
        "npm-shrinkwrap.json",
        "pnpm-lock.yaml",
        "yarn.lock",
        "bun.lockb",
        "bun.lock",
    ]
    .iter()
    .any(|f| dir.join(f).exists());
    Some(
        match (js_manager(dir), locked) {
            ("npm", true) => "npm ci",
            ("npm", false) => "npm install",
            ("pnpm", _) => "pnpm install --frozen-lockfile",
            ("yarn", _) => "yarn install --frozen-lockfile",
            _ => "bun install --frozen-lockfile",
        }
        .into(),
    )
}

/// The folder the suggestions come from: the chat's folder, or, when it holds
/// no project file, the nearest folder above it (up to `stop`, the repository
/// root) that does. A folder inside a big repository gets its own checks.
pub fn project_dir(folder: &Path, stop: Option<&Path>) -> PathBuf {
    const MARKERS: &[&str] = &[
        "package.json",
        "Cargo.toml",
        "src-tauri/Cargo.toml",
        "pyproject.toml",
        "pytest.ini",
        "setup.py",
        "go.mod",
        "Makefile",
    ];
    let mut dir = folder;
    loop {
        if MARKERS.iter().any(|m| dir.join(m).exists()) {
            return dir.to_path_buf();
        }
        if stop.is_some_and(|s| dir == s) {
            break;
        }
        match dir.parent() {
            Some(p) if stop.is_some_and(|s| p.starts_with(s)) => dir = p,
            _ => break,
        }
    }
    folder.to_path_buf()
}

/// A short title for a goal: the objective's first line, without Markdown
/// heading marks, cut at a word near 80 characters. A pasted error report
/// becomes its first line rather than the whole report.
pub fn short_title(objective: &str) -> String {
    let lines: Vec<&str> = objective
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    // Prose lines first: a pasted report's headings ("## Error Type") say little.
    let prose: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| !l.starts_with('#'))
        .collect();
    let picked = if prose.is_empty() { &lines } else { &prose };
    let mut line = picked
        .first()
        .map(|l| l.trim_start_matches('#').trim().to_string())
        .unwrap_or_default();
    // A short first line such as "Runtime ReferenceError" takes the next one along.
    if line.chars().count() < 30
        && let Some(next) = picked.get(1)
    {
        line = format!(
            "{}: {}",
            line.trim_end_matches(':'),
            next.trim_start_matches('#').trim()
        );
    }
    let line = line.as_str();
    const MAX: usize = 80;
    if line.chars().count() <= MAX {
        return line.to_string();
    }
    let cut: String = line.chars().take(MAX).collect();
    let cut = match cut.rfind(' ') {
        Some(i) if i > MAX / 2 => &cut[..i],
        _ => cut.as_str(),
    };
    format!("{}…", cut.trim_end_matches([',', ';', ':', '.', ' ']))
}

/// Where `folder` sits in a worktree of the repository at `root`. Both
/// spellings of a path (`/tmp` and `/private/tmp` on macOS) are tried.
fn worktree_folder(worktree: &Path, root: &Path, folder: &Path) -> String {
    let canon = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let rel = folder
        .strip_prefix(root)
        .ok()
        .map(Path::to_path_buf)
        .or_else(|| {
            canon(folder)
                .strip_prefix(canon(root))
                .ok()
                .map(Path::to_path_buf)
        })
        .unwrap_or_default();
    let inner = worktree.join(&rel);
    if rel.as_os_str().is_empty() || !inner.is_dir() {
        worktree.display().to_string()
    } else {
        inner.display().to_string()
    }
}

/// The goal's command rules: [`GUARD_DENY`], [`GUARD_ALLOW`], and the goal's
/// own check and setup commands as allowed.
pub fn guard_rules(spec: &GoalSpec) -> Vec<CommandRule> {
    let created = now();
    let rule = |i: usize, pattern: &str, action: Permission| CommandRule {
        id: format!("goal-guard-{i}"),
        pattern: pattern.split_whitespace().collect::<Vec<_>>().join(" "),
        action,
        created_at: created.clone(),
    };
    let mut rules: Vec<CommandRule> = GUARD_DENY
        .iter()
        .map(|p| (*p, Permission::Deny))
        .chain(GUARD_ALLOW.iter().map(|p| (*p, Permission::Allow)))
        .enumerate()
        .map(|(i, (p, a))| rule(i, p, a))
        .collect();
    let n = rules.len();
    for (i, cmd) in std::iter::once(&spec.check_command)
        .chain(spec.setup_command.as_ref())
        .enumerate()
    {
        // Each part of a compound command is checked on its own.
        rules.push(rule(n + i, cmd, Permission::Allow));
        // Models often add this to read the whole output. It writes no file.
        rules.push(rule(n + 100 + i, &format!("{cmd} 2>&1"), Permission::Allow));
        for (j, part) in cmd.split("&&").enumerate() {
            let part = part.trim();
            if !part.is_empty() {
                rules.push(rule(n + 10 + i * 10 + j, part, Permission::Allow));
            }
        }
    }
    rules
}

/// FNV-1a over the output with digit runs and whitespace folded, so timings
/// and counts that drift between runs don't hide the same failure.
pub fn fingerprint(output: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut last_was_digit = false;
    let mut last_was_space = false;
    for c in output.chars() {
        let folded = if c.is_ascii_digit() {
            if last_was_digit {
                continue;
            }
            last_was_digit = true;
            last_was_space = false;
            '#'
        } else if c.is_whitespace() {
            if last_was_space {
                continue;
            }
            last_was_space = true;
            last_was_digit = false;
            ' '
        } else {
            last_was_digit = false;
            last_was_space = false;
            c
        };
        let mut buf = [0u8; 4];
        for b in folded.encode_utf8(&mut buf).bytes() {
            hash ^= b as u64;
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{hash:016x}")
}

/// How much of a failed setup's output the goal keeps.
const SETUP_OUTPUT_CHARS: usize = 8000;

/// One line, without the tool's prefix: `npm error `, `npm ERR! `.
fn clean_line(line: &str) -> Option<&str> {
    let mut l = line.trim();
    for prefix in ["npm error", "npm ERR!", "pnpm:", "error:", "ERROR:"] {
        if let Some(rest) = l.strip_prefix(prefix) {
            l = rest.trim();
        }
    }
    let lower = l.to_ascii_lowercase();
    let noise = l.is_empty()
        || l.chars().all(|c| "{}[](),".contains(c))
        || lower.starts_with("npm warn")
        || lower.starts_with("npm notice")
        || lower.starts_with("warn ")
        || lower.starts_with("a complete log of this run")
        || lower.starts_with("log files were not written")
        || lower.starts_with("you can rerun the command");
    (!noise).then_some(l)
}

/// The first absolute path quoted in `text`, as in `mkdir '/Users/me/.npm/_logs'`.
fn quoted_path(text: &str) -> Option<String> {
    for quote in ['\'', '"', '`'] {
        let mut rest = text;
        while let Some(i) = rest.find(quote) {
            let after = &rest[i + 1..];
            let Some(j) = after.find(quote) else { break };
            let inner = &after[..j];
            if inner.starts_with('/') && !inner.contains('\n') {
                return Some(inner.to_string());
            }
            rest = &after[j + 1..];
        }
    }
    None
}

/// A failed setup or check command, said in a sentence or two instead of the
/// tool's whole log. Writes the sandbox refused get a plain explanation.
pub fn failure_summary(what: &str, cmd: &str, code: &str, output: &str) -> String {
    let lower = output.to_ascii_lowercase();
    let head = match code {
        "timeout" => format!("The {what} `{cmd}` timed out."),
        "error" => format!("The {what} `{cmd}` could not start."),
        code => format!("The {what} `{cmd}` failed (exit {code})."),
    };
    let denied = lower.contains("operation not permitted")
        || lower.contains("eperm")
        || lower.contains("eacces")
        || lower.contains("rejected by your operating system");
    if denied {
        let place = quoted_path(output)
            .map(|p| crate::folders::display(Path::new(&p), &crate::folders::home()))
            .map(|p| format!("`{p}`"))
            .unwrap_or_else(|| "a file outside the goal's folder".into());
        return format!(
            "{head} It was not allowed to write {place}. Goal commands may write only in the goal's folder, temp folders and package caches. Show the output for the full log."
        );
    }
    if lower.contains("command not found") {
        let tool = cmd.split_whitespace().next().unwrap_or(cmd);
        return format!(
            "{head} `{tool}` is not installed, or a login shell can't find it on its PATH."
        );
    }
    let lines: Vec<&str> = output.lines().filter_map(clean_line).collect();
    if lines.is_empty() {
        return head;
    }
    let start = lines.len().saturating_sub(4);
    format!("{head} {}", shorten(&lines[start..].join(" · "), 320))
}

fn tail(s: &str, max: usize) -> String {
    let s = s.trim_end();
    if s.len() <= max {
        return s.to_string();
    }
    let mut start = s.len() - max;
    while !s.is_char_boundary(start) {
        start += 1;
    }
    format!("… {}", &s[start..])
}

fn shorten(s: &str, max: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

/// Trailing turns that made no progress: no files changed, or the check
/// failed exactly as it did after the turn before.
pub fn no_progress_streak(progress: &[ProgressEntry]) -> u32 {
    let mut streak = 0;
    for (i, entry) in progress.iter().enumerate().rev() {
        if entry.turn == 0 {
            break;
        }
        let same_failure = i > 0
            && !entry.check_passed
            && progress[i - 1].check_fingerprint == entry.check_fingerprint;
        if entry.error.is_some() || entry.files_changed == 0 || same_failure {
            streak += 1;
        } else {
            break;
        }
    }
    streak
}

/// Why the goal must stop before another turn, if it must.
pub fn budget_stop(
    goal: &Goal,
    run_elapsed: Duration,
    run_tokens: u64,
) -> Option<(GoalStatus, String)> {
    let spec = &goal.spec;
    if goal.turns >= goal.turn_limit {
        return Some((
            GoalStatus::Budget,
            format!(
                "Used its {} turns without the check passing.",
                spec.max_turns
            ),
        ));
    }
    if run_elapsed >= Duration::from_secs(spec.max_minutes as u64 * 60) {
        return Some((
            GoalStatus::Budget,
            format!(
                "Ran for its {} minutes without the check passing.",
                spec.max_minutes
            ),
        ));
    }
    if let Some(max) = spec.max_tokens
        && run_tokens >= max
    {
        return Some((
            GoalStatus::Budget,
            format!("Used its {max} tokens without the check passing."),
        ));
    }
    let streak = no_progress_streak(&goal.progress);
    if streak >= spec.stuck_turns {
        return Some((
            GoalStatus::Stuck,
            format!(
                "{streak} turns in a row changed nothing or left the check failing the same way."
            ),
        ));
    }
    None
}

fn where_note(goal: &Goal) -> String {
    match &goal.branch {
        Some(branch) if goal.commits => format!(
            "You work in `{}`, a git worktree on branch `{branch}`. The harness commits your changes after every turn. Do not push, switch branches, merge, or change files outside this folder.",
            goal.workspace
        ),
        _ => format!(
            "You work in `{}`. Do not change files outside this folder.",
            goal.workspace
        ),
    }
}

fn check_block(entry: &ProgressEntry, full_output: Option<&str>) -> String {
    let output = full_output
        .map(|o| tail(o, PROMPT_OUTPUT))
        .unwrap_or_else(|| entry.check_tail.clone());
    if entry.check_passed {
        return format!(
            "The check passes. It must still pass when you're done. The end of its output:\n```\n{output}\n```"
        );
    }
    format!(
        "The check failed (exit {}). The end of its output:\n```\n{}\n```",
        entry.check_code, output
    )
}

/// The first turn's message.
pub fn first_prompt(goal: &Goal, baseline: Option<(&ProgressEntry, &str)>) -> String {
    let spec = &goal.spec;
    if spec.keep_passing {
        let mut out = format!(
            "Goal: {}\n\nYou are in Goal mode. This check command passes now and must still pass when you're done:\n\n    {}\n\nThe harness runs it after each of your turns. The goal is done once you have changed files and the check passes; your change is then measured.\n\n{}\n\nEach turn: make focused progress and end your reply with a short progress note: what you changed and what is left. Budget: up to {} turns and {} minutes.",
            spec.objective,
            spec.check_command,
            where_note(goal),
            spec.max_turns,
            spec.max_minutes,
        );
        if let Some((entry, output)) = baseline {
            out.push_str("\n\nBefore you start: ");
            out.push_str(&check_block(entry, Some(output)));
        }
        return out;
    }
    let mut out = format!(
        "Goal: {}\n\nYou are in Goal mode. You will work over several turns until this check command passes:\n\n    {}\n\nThe harness runs the check after each of your turns and shows you the result. The goal counts as done only when the check exits 0, not when you say so.\n\n{}\n\nEach turn: make focused progress, run the check or a faster part of it yourself when that helps, and end your reply with a short progress note: what you changed and what is left. Budget: up to {} turns and {} minutes.",
        spec.objective,
        spec.check_command,
        where_note(goal),
        spec.max_turns,
        spec.max_minutes,
    );
    if let Some((entry, output)) = baseline {
        out.push_str("\n\nBefore you start: ");
        out.push_str(&check_block(entry, Some(output)));
    }
    out
}

/// Why a goal stopped when its check passed before any work.
pub fn baseline_passed_reason(check: &str) -> String {
    format!(
        "`{check}` already passes before any change, so it can't show when the goal is met. Nothing was changed. Start again with a check that fails now, such as a test that reproduces the problem (you can ask for one in Chat first)."
    )
}

/// The message for every turn after the first.
pub fn continue_prompt(goal: &Goal, last_output: Option<&str>) -> String {
    let spec = &goal.spec;
    let n = goal.turns + 1;
    let mut out = format!(
        "Goal turn {n} of {}. Goal: {}\n\n",
        goal.turn_limit, spec.objective
    );
    if let Some(last) = goal.last_check() {
        if let Some(err) = &last.error {
            out.push_str(&format!("Your last turn ended with an error: {err}\n\n"));
        }
        out.push_str(&check_block(last, last_output));
        out.push_str("\n\n");
        if last.turn > 0 && last.files_changed == 0 {
            out.push_str("Your last turn changed no files. Try a different approach.\n\n");
        } else if no_progress_streak(&goal.progress) > 0 {
            out.push_str(
                "The check failed the same way as before. Look at the failure again and try a different fix.\n\n",
            );
        }
    }
    let turns: Vec<&ProgressEntry> = goal.progress.iter().filter(|e| e.turn > 0).collect();
    if !turns.is_empty() {
        out.push_str("Progress so far:\n");
        let skip = turns.len().saturating_sub(PROMPT_HISTORY);
        if skip > 0 {
            out.push_str(&format!("- ({skip} earlier turns)\n"));
        }
        for e in &turns[skip..] {
            let note = if e.note.is_empty() {
                "(no note)".to_string()
            } else {
                shorten(&e.note.replace('\n', " "), 240)
            };
            out.push_str(&format!(
                "- Turn {}: {} files changed, check {}. {}\n",
                e.turn,
                e.files_changed,
                if e.check_passed { "passed" } else { "failed" },
                note
            ));
        }
        out.push('\n');
    }
    out.push_str(&format!(
        "Keep going: fix what the check reports. {} End with a short progress note.",
        where_note(goal)
    ));
    out
}

/// The message for the one turn after the check passes, in which the model
/// reviews its own change. `base` is the commit the goal started from.
pub fn review_prompt(goal: &Goal, base: &str, stat: &str, patch: &str) -> String {
    let shown = if patch.len() <= REVIEW_PATCH {
        patch.trim_end().to_string()
    } else {
        let mut cut = REVIEW_PATCH;
        while !patch.is_char_boundary(cut) {
            cut -= 1;
        }
        format!(
            "{}\n\n(The rest is cut. Read it with `git diff {base}`.)",
            &patch[..cut]
        )
    };
    format!(
        "Goal turn {} of {}. The check passes now, and this is the last turn. A passing check sees only part of the work, so review your own change before it goes to a person.\n\nGoal: {}\n\nEverything you changed:\n```\n{}\n```\n```diff\n{shown}\n```\n\nRead the code around the change again and answer these for yourself:\n1. Does it do everything the goal asks, including any test the goal asks for?\n2. Who else uses the code you changed? Follow one ordinary case, where the problem never came up, through the new code. The result must be the same as before.\n3. Would a new test fail without the change, and pass on another computer and system?\n4. Is anything left over, such as debug output or an unrelated edit?\n\nFix what is wrong, then run the tests for the files you changed. If nothing is wrong, change nothing. {} End with a short note: what you looked at, and what you fixed or are still unsure of.",
        goal.turns + 1,
        goal.turn_limit,
        goal.spec.objective,
        stat.trim_end(),
        where_note(goal)
    )
}

// ---------------------------------------------------------------- create

/// Starts a goal in a chat: makes its worktree, points the chat at it, and
/// saves the goal as `ready`. [`run`] does the work.
pub fn create(state: &AppState, conversation_id: &str, spec: GoalSpec) -> AppResult<Goal> {
    let name = format!("goal {}", short_title(&spec.objective));
    create_named(state, conversation_id, spec, &name, None)
}

/// [`create`], with the worktree's name (its branch becomes
/// `outrein/<slug of name>`) and the ref it starts from (HEAD when `None`).
pub fn create_named(
    state: &AppState,
    conversation_id: &str,
    spec: GoalSpec,
    name: &str,
    base: Option<&str>,
) -> AppResult<Goal> {
    let spec = spec.normalized()?;
    if is_running(conversation_id) {
        return Err(AppError::Other(
            "A goal is already running in this chat.".into(),
        ));
    }
    refuse_in_a_terminal(&state.data_dir, conversation_id)?;
    let conn = state.db.lock().unwrap();
    if !db::conversation_exists(&conn, conversation_id)? {
        return Err(AppError::Other("that chat is gone".into()));
    }
    let folder = match &spec.folder {
        Some(f) => {
            let places = crate::folders::Places::current(&state.data_dir);
            let dir = crate::folders::checked(f, &places)?;
            if !dir.is_dir() {
                return Err(AppError::Other(format!("{f} is not a folder.")));
            }
            let dir = dir.display().to_string();
            db::set_workspace(&conn, conversation_id, Some(&dir))?;
            dir
        }
        None => db::get_workspace(&conn, conversation_id)?.ok_or_else(|| {
            AppError::Other(
                "Choose a folder for this chat first. Goal mode works on a project folder, ideally a git repository."
                    .into(),
            )
        })?,
    };
    // A chat still sitting in an earlier goal's worktree starts the new goal
    // from the folder that goal came from, never from a worktree of a worktree.
    let folder =
        match crate::goalfolder::origin_of_worktree(&conn, conversation_id, Path::new(&folder))? {
            Some(origin) => {
                db::set_workspace(&conn, conversation_id, Some(&origin))?;
                origin
            }
            None => folder,
        };
    let info = git::info(Path::new(&folder));
    let created = now();
    let mut goal = Goal {
        id: uuid::Uuid::new_v4().to_string(),
        conversation_id: conversation_id.to_string(),
        spec: spec.clone(),
        status: GoalStatus::Ready,
        reason: None,
        phase: None,
        workspace: folder.clone(),
        repo_root: None,
        origin: Some(folder.clone()),
        branch: None,
        base_branch: None,
        base_sha: None,
        commits: false,
        turns: 0,
        turn_limit: spec.max_turns,
        tokens: 0,
        elapsed_secs: 0,
        setup_done: false,
        plan: None,
        progress: Vec::new(),
        setup_output: None,
        merged_sha: None,
        created_at: created.clone(),
        updated_at: created,
    };
    if info.is_repo {
        let root = info.root.clone().unwrap_or(folder.clone());
        goal.repo_root = Some(root.clone());
        goal.base_branch = match base {
            Some(b) => Some(b.to_string()),
            None => info.branch.clone(),
        };
        goal.base_sha = match base {
            Some(b) => git::rev_parse(Path::new(&root), b).ok(),
            None => git::head_sha(Path::new(&root)).ok(),
        };
        if spec.worktree {
            let wt = git::add_worktree_at(
                Path::new(&root),
                &state.data_dir.join("worktrees"),
                name,
                base.unwrap_or("HEAD"),
            )
            .map_err(|e| AppError::Other(format!("could not make the goal's worktree: {e}")))?;
            // A folder inside a bigger repository keeps its place in the
            // worktree, so the turns, setup and check run in the same project.
            let inner = worktree_folder(Path::new(&wt.path), Path::new(&root), Path::new(&folder));
            db::set_workspace(&conn, conversation_id, Some(&inner))?;
            goal.workspace = inner;
            goal.branch = Some(wt.branch);
            goal.commits = true;
        } else {
            goal.branch = info.branch;
        }
    }
    save(&conn, &goal)?;
    Ok(goal)
}

// ---------------------------------------------------------------- run

/// How [`run`] reports progress: chat events from the turns, plus
/// `{"event":"goal","data":Goal}` whenever the goal changes.
pub type Emit = Arc<dyn Fn(Value) + Send + Sync>;

pub struct RunOptions {
    pub model: String,
    /// The person approves the plan in the app. Headless goals approve it as proposed.
    pub plan_by_person: bool,
    /// When continuing a goal that stopped: how many more turns it gets.
    /// Defaults to the goal's own `max_turns`.
    pub more_turns: Option<u32>,
}

fn emit_goal(emit: &Emit, goal: &Goal) {
    emit(json!({ "event": "goal", "data": goal }));
}

fn emit_notice(emit: &Emit, text: &str) {
    emit(json!({ "event": "notice", "data": { "text": text } }));
}

/// What a turn's events said, for the parts the goal loop cares about.
#[derive(Default)]
struct Tap {
    plan_status: Option<String>,
    plan_text: Option<String>,
    cancelled: bool,
}

fn tap_channel(emit: Emit, tap: Arc<Mutex<Tap>>) -> Channel<agent::ChatEvent> {
    Channel::new(move |body| {
        if let InvokeResponseBody::Json(raw) = body
            && let Ok(value) = serde_json::from_str::<Value>(&raw)
        {
            match value["event"].as_str() {
                Some("planResolved") => {
                    let mut t = tap.lock().unwrap();
                    t.plan_status = value["data"]["plan"]["status"].as_str().map(str::to_string);
                    t.plan_text = value["data"]["plan"]["plan"].as_str().map(str::to_string);
                }
                Some("finished") => {
                    tap.lock().unwrap().cancelled = value["data"]["cancelled"] == true;
                }
                _ => {}
            }
            emit(value);
        }
        Ok(())
    })
}

struct CheckRun {
    passed: bool,
    code: String,
    output: String,
    seconds: f64,
}

async fn run_command(state: &AppState, ws: &Path, cmd: &str, timeout_secs: u64) -> CheckRun {
    let shell = agent::shell_policy(state);
    let started = Instant::now();
    let raw =
        crate::tools::shell_raw_timeout(ws, cmd, shell, Duration::from_secs(timeout_secs)).await;
    let seconds = started.elapsed().as_secs_f64();
    match raw.error {
        Some(err) => CheckRun {
            passed: false,
            code: if err.starts_with("timed out") {
                "timeout".into()
            } else {
                "error".into()
            },
            output: err,
            seconds,
        },
        None => CheckRun {
            passed: raw.ok,
            code: raw.code,
            output: format!("{}\n{}", raw.stdout.trim_end(), raw.stderr.trim_end())
                .trim()
                .to_string(),
            seconds,
        },
    }
}

/// Prompt and reply tokens over every model step of a trace, subagents included.
fn trace_tokens(steps: &[crate::trace::TraceStep]) -> u64 {
    steps
        .iter()
        .map(|s| {
            let own = s
                .response
                .as_ref()
                .map(|r| r.prompt_eval_count.unwrap_or(0) + r.eval_count.unwrap_or(0))
                .unwrap_or(0);
            own + trace_tokens(&s.children)
        })
        .sum()
}

/// The turn's last non-empty assistant reply, without reasoning.
fn turn_note(messages: &[db::Message]) -> String {
    messages
        .iter()
        .rev()
        .filter(|m| m.role == "assistant")
        .map(|m| crate::think::strip(&m.content).trim().to_string())
        .find(|t| !t.is_empty())
        .map(|t| shorten(&t, NOTE_CHARS))
        .unwrap_or_default()
}

fn persist(state: &AppState, goal: &mut Goal, emit: &Emit) -> AppResult<()> {
    goal.updated_at = now();
    save(&state.db.lock().unwrap(), goal)?;
    emit_goal(emit, goal);
    Ok(())
}

fn finish(
    state: &AppState,
    goal: &mut Goal,
    emit: &Emit,
    status: GoalStatus,
    mut reason: String,
) -> AppResult<()> {
    // Only a review turn follows a passing check, so say what it undid.
    if status != GoalStatus::Passed
        && !goal.spec.keep_passing
        && let Some(e) = goal.progress.iter().rfind(|e| e.turn > 0 && e.check_passed)
    {
        reason.push_str(&format!(
            " The check did pass after turn {}, before it reviewed its change.",
            e.turn
        ));
    }
    goal.status = status;
    goal.reason = Some(reason.clone());
    goal.phase = None;
    persist(state, goal, emit)?;
    emit_notice(emit, &format!("Goal {}: {reason}", status.label()));
    Ok(())
}

/// The review turn's message, or None when the goal doesn't want one, has had
/// it, or has no branch to read a diff from.
fn review_turn(goal: &Goal) -> Option<String> {
    if !goal.spec.self_review || !goal.commits || goal.progress.iter().any(|e| e.review) {
        return None;
    }
    let base = goal.base_sha.as_deref()?;
    let (stat, patch) = git::diff_since(Path::new(&goal.workspace), base).ok()?;
    (!patch.trim().is_empty()).then(|| review_prompt(goal, base, &stat, &patch))
}

/// Runs a goal until its check passes or something stops it. Returns the goal
/// as it ended. Continuing a goal that stopped gives it a fresh budget.
pub async fn run(state: &AppState, goal_id: &str, opts: RunOptions, emit: Emit) -> AppResult<Goal> {
    let mut goal = get(&state.db.lock().unwrap(), goal_id)?;
    if !goal.status.can_run() {
        return Err(AppError::Other(format!(
            "This goal is {}, so there is nothing to run.",
            goal.status.label()
        )));
    }
    state.check_place(&opts.model)?;
    refuse_in_a_terminal(&state.data_dir, &goal.conversation_id)?;
    let slot = StopSlot::claim(&goal.conversation_id)?;
    let ws = PathBuf::from(&goal.workspace);
    if !ws.is_dir() {
        let reason = format!("Its folder {} is gone.", goal.workspace);
        finish(state, &mut goal, &emit, GoalStatus::Failed, reason)?;
        return Ok(goal);
    }
    if goal.status != GoalStatus::Ready {
        goal.turn_limit = goal.turns + opts.more_turns.unwrap_or(goal.spec.max_turns).max(1);
    }
    goal.status = GoalStatus::Running;
    goal.reason = None;
    persist(state, &mut goal, &emit)?;

    let run_started = Instant::now();
    let base_elapsed = goal.elapsed_secs;
    let tokens_at_start = goal.tokens;
    let policy = Unattended {
        ask: if goal.spec.allow_ask {
            AskPolicy::Allow
        } else {
            AskPolicy::Deny
        },
        edits: EditsPolicy::Apply,
    };
    let guard = GoalGuard {
        rules: guard_rules(&goal.spec),
        plan_by_person: opts.plan_by_person,
        protected: goal.spec.protected.clone(),
        // Edits land in the worktree, so paths are judged from its root.
        protected_root: git::info(Path::new(&goal.workspace))
            .root
            .map(PathBuf::from)
            .or_else(|| goal.repo_root.as_ref().map(PathBuf::from)),
    };

    if !goal.setup_done {
        if let Some(cmd) = goal.spec.setup_command.clone() {
            goal.phase = Some("setup".into());
            persist(state, &mut goal, &emit)?;
            emit_notice(&emit, &format!("Goal setup: running `{cmd}`…"));
            // The person wrote it and no turn has run yet, so it may install
            // git hooks, as many projects' setup does.
            let setup = crate::tools::with_git_settings(run_command(
                state,
                &ws,
                &cmd,
                goal.spec.check_timeout_secs,
            ))
            .await;
            if !setup.passed {
                let reason = failure_summary("setup command", &cmd, &setup.code, &setup.output);
                goal.setup_output = Some(tail(&setup.output, SETUP_OUTPUT_CHARS));
                finish(state, &mut goal, &emit, GoalStatus::Failed, reason)?;
                return Ok(goal);
            }
        }
        goal.setup_done = true;
    }

    // The check before any work: the first turn sees how it fails, and a goal
    // that is already met stops here.
    let mut last_output: Option<String> = None;
    if goal.progress.is_empty() {
        goal.phase = Some("checking".into());
        persist(state, &mut goal, &emit)?;
        let check = run_command(
            state,
            &ws,
            &goal.spec.check_command,
            goal.spec.check_timeout_secs,
        )
        .await;
        goal.progress.push(ProgressEntry {
            turn: 0,
            at: now(),
            check_passed: check.passed,
            check_code: check.code.clone(),
            check_tail: tail(&check.output, ENTRY_OUTPUT),
            check_fingerprint: fingerprint(&check.output),
            check_seconds: check.seconds,
            files_changed: 0,
            commit: None,
            note: "Baseline check before any work.".into(),
            tokens: 0,
            seconds: 0.0,
            trace_id: None,
            review: false,
            error: None,
        });
        if check.passed && !goal.spec.keep_passing {
            // A check that passes before any work can't tell when the goal is
            // met (a build passes with a runtime error in it), so this is not a
            // pass: the person picks a check that fails now.
            let reason = baseline_passed_reason(&goal.spec.check_command);
            finish(state, &mut goal, &emit, GoalStatus::Stopped, reason)?;
            return Ok(goal);
        }
        last_output = Some(check.output);
    }

    let mut errors_in_a_row = 0u32;
    // A stuck turn may hand the rest of the goal to a bigger model.
    let mut model = opts.model.clone();
    let may_hand_off = crate::handoff::load(&state.db.lock().unwrap())?.unattended;
    // The message for the review turn, set once the check has passed.
    let mut review: Option<String> = None;
    let mut turns_without_plan = 0;
    loop {
        goal.elapsed_secs = base_elapsed + run_started.elapsed().as_secs();
        if slot.stopped() {
            finish(
                state,
                &mut goal,
                &emit,
                GoalStatus::Stopped,
                "You stopped it.".into(),
            )?;
            break;
        }
        // Without its folder nothing can be checked or saved, and the turns
        // would work wherever the chat points now.
        if !ws.is_dir() {
            let reason = format!("Its folder {} was removed while it ran.", goal.workspace);
            finish(state, &mut goal, &emit, GoalStatus::Failed, reason)?;
            break;
        }
        if let Some((status, reason)) =
            budget_stop(&goal, run_started.elapsed(), goal.tokens - tokens_at_start)
        {
            finish(state, &mut goal, &emit, status, reason)?;
            break;
        }

        let n = goal.turns + 1;
        let planning = goal.spec.plan_first && goal.plan.is_none();
        let review_message = review.take();
        let reviewing = review_message.is_some();
        let prompt = if let Some(prompt) = review_message {
            prompt
        } else if goal.turns == 0 || planning {
            let checked = goal.progress.iter().rfind(|e| e.check_code != "skipped");
            let baseline = checked.cloned();
            first_prompt(&goal, baseline.as_ref().zip(last_output.as_deref()))
        } else {
            continue_prompt(&goal, last_output.as_deref())
        };
        goal.phase = Some(if reviewing { "reviewing" } else { "working" }.into());
        persist(state, &mut goal, &emit)?;

        let plan_before = {
            let conn = state.db.lock().unwrap();
            let before = db::plan_first(&conn, &goal.conversation_id)?;
            db::set_plan_first(&conn, &goal.conversation_id, Some(planning))?;
            before
        };
        let tap = Arc::new(Mutex::new(Tap::default()));
        let channel = tap_channel(emit.clone(), tap.clone());
        let before = db::list_messages(&state.db.lock().unwrap(), &goal.conversation_id)?.len();
        let turn_started = Instant::now();
        let result = agent::with_goal_guard(
            guard.clone(),
            crate::handoff::unattended(
                may_hand_off,
                agent::run_unattended(
                    state,
                    agent::RunArgs {
                        conversation_id: goal.conversation_id.clone(),
                        model: model.clone(),
                        content: prompt,
                        use_tools: true,
                        images: Vec::new(),
                        attachments: Vec::new(),
                    },
                    policy,
                    &channel,
                ),
            ),
        )
        .await;
        db::set_plan_first(
            &state.db.lock().unwrap(),
            &goal.conversation_id,
            plan_before,
        )?;
        let seconds = turn_started.elapsed().as_secs_f64();
        goal.turns = n;
        goal.elapsed_secs = base_elapsed + run_started.elapsed().as_secs();

        let (messages, trace) = {
            let conn = state.db.lock().unwrap();
            let all = db::list_messages(&conn, &goal.conversation_id)?;
            let turn: Vec<db::Message> = all.into_iter().skip(before).collect();
            let trace = crate::trace::latest_for_conversation(&conn, &goal.conversation_id)?;
            (turn, trace)
        };
        let tokens = trace.as_ref().map(|t| trace_tokens(&t.steps)).unwrap_or(0);
        goal.tokens += tokens;
        let note = turn_note(&messages);
        let tap = std::mem::take(&mut *tap.lock().unwrap());

        let mut no_plan = false;
        if planning {
            match tap.plan_status.as_deref() {
                Some("approved") | Some("edited") => {
                    goal.plan = tap.plan_text.clone().or(Some(String::new()));
                }
                Some("rejected") => {
                    finish(
                        state,
                        &mut goal,
                        &emit,
                        GoalStatus::Stopped,
                        "The plan was rejected, so nothing was changed.".into(),
                    )?;
                    break;
                }
                _ if result.is_ok() && !tap.cancelled && !slot.stopped() => {
                    no_plan = true;
                }
                _ => {}
            }
        }

        let error = match &result {
            Err(e) => {
                errors_in_a_row += 1;
                Some(e.to_string())
            }
            Ok(()) => {
                errors_in_a_row = 0;
                None
            }
        };

        // Commit what the turn changed, even when it was stopped part way.
        let (files_changed, commit) = if goal.commits {
            let files = git::changed_files(&ws, "HEAD")
                .map(|f| f.len() as u32)
                .unwrap_or(0);
            let mut commit = None;
            if files > 0 {
                let first = note.lines().next().unwrap_or("").trim();
                let message = if first.is_empty() {
                    format!("Goal turn {n}")
                } else {
                    format!("Goal turn {n}: {}", shorten(first, 60))
                };
                match git::commit_all(&ws, &message) {
                    Ok(sha) => commit = sha,
                    Err(e) => emit_notice(&emit, &format!("Could not commit turn {n}: {e}")),
                }
            }
            (files, commit)
        } else {
            // Without a branch, count the tool calls that wrote files.
            let files = messages
                .iter()
                .filter(|m| {
                    m.role == "tool"
                        && m.tool_ok == Some(true)
                        && m.tool_name
                            .as_deref()
                            .is_some_and(|t| agent::GOAL_EDIT_TOOLS.contains(&t))
                })
                .count() as u32;
            (files, None)
        };

        if tap.cancelled || slot.stopped() {
            goal.progress.push(ProgressEntry {
                turn: n,
                at: now(),
                check_passed: false,
                check_code: "skipped".into(),
                check_tail: String::new(),
                check_fingerprint: String::new(),
                check_seconds: 0.0,
                files_changed,
                commit,
                note,
                tokens,
                seconds,
                trace_id: trace.map(|t| t.id),
                review: reviewing,
                error,
            });
            finish(
                state,
                &mut goal,
                &emit,
                GoalStatus::Stopped,
                "You stopped it.".into(),
            )?;
            break;
        }

        // Planning only reads, so there is nothing to check yet. One more turn
        // to plan, then stop: work without a plan is what Plan first rules out.
        if no_plan {
            goal.progress.push(ProgressEntry {
                turn: n,
                at: now(),
                check_passed: false,
                check_code: "skipped".into(),
                check_tail: String::new(),
                check_fingerprint: String::new(),
                check_seconds: 0.0,
                files_changed,
                commit,
                note: "No plan came back, so no work was started.".into(),
                tokens,
                seconds,
                trace_id: trace.map(|t| t.id),
                review: false,
                error: None,
            });
            turns_without_plan += 1;
            if turns_without_plan >= MAX_TURNS_WITHOUT_PLAN {
                let reason = format!(
                    "The model did not write a plan in {turns_without_plan} turns, so no work was started. Run it again, or use another model."
                );
                finish(state, &mut goal, &emit, GoalStatus::Stuck, reason)?;
                break;
            }
            persist(state, &mut goal, &emit)?;
            emit_notice(&emit, "No plan came back. The goal asks for it once more.");
            continue;
        }

        goal.phase = Some("checking".into());
        persist(state, &mut goal, &emit)?;
        let check = run_command(
            state,
            &ws,
            &goal.spec.check_command,
            goal.spec.check_timeout_secs,
        )
        .await;
        goal.progress.push(ProgressEntry {
            turn: n,
            at: now(),
            check_passed: check.passed,
            check_code: check.code.clone(),
            check_tail: tail(&check.output, ENTRY_OUTPUT),
            check_fingerprint: fingerprint(&check.output),
            check_seconds: check.seconds,
            files_changed,
            commit,
            note,
            tokens,
            seconds,
            trace_id: trace.map(|t| t.id),
            review: reviewing,
            error: error.clone(),
        });
        goal.elapsed_secs = base_elapsed + run_started.elapsed().as_secs();
        // Keep-passing goals are done only once they have changed something.
        let changed = !goal.spec.keep_passing || goal.progress.iter().any(|e| e.files_changed > 0);
        if check.passed && changed {
            let left = budget_stop(&goal, run_started.elapsed(), goal.tokens - tokens_at_start);
            if left.is_none()
                && let Some(prompt) = review_turn(&goal)
            {
                review = Some(prompt);
                last_output = Some(check.output);
                errors_in_a_row = 0;
                persist(state, &mut goal, &emit)?;
                emit_notice(
                    &emit,
                    "The check passes. The goal takes one more turn to review its own change.",
                );
                continue;
            }
            let mut reason = format!("The check passed after {n} turns.");
            if reviewing && error.is_none() {
                reason.push_str(" In the last one it reviewed its own change.");
            }
            finish(state, &mut goal, &emit, GoalStatus::Passed, reason)?;
            break;
        }
        if errors_in_a_row >= MAX_ERRORS_IN_A_ROW {
            let reason = format!(
                "The model failed {errors_in_a_row} turns in a row: {}",
                error.unwrap_or_default()
            );
            finish(state, &mut goal, &emit, GoalStatus::Failed, reason)?;
            break;
        }
        last_output = Some(check.output);
        persist(state, &mut goal, &emit)?;
        let bigger = crate::handoff::next_model(&state.db.lock().unwrap(), &goal.conversation_id)?;
        if let Some(bigger) = bigger.filter(|_| may_hand_off) {
            let name = crate::backend::split_key(&bigger).1;
            emit_notice(
                &emit,
                &format!("That turn got stuck, so the goal carries on with {name}."),
            );
            model = bigger;
        }
    }
    drop(slot);
    Ok(goal)
}

// ---------------------------------------------------------------- review

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalDiff {
    pub stat: String,
    pub patch: String,
    /// True when the patch was cut to keep the view responsive.
    pub truncated: bool,
}

const MAX_PATCH: usize = 400 * 1024;

pub fn diff(goal: &Goal) -> AppResult<GoalDiff> {
    let base = goal.base_sha.as_deref().ok_or_else(|| {
        AppError::Other("This goal is not in a git repository, so there is no diff.".into())
    })?;
    let ws = Path::new(&goal.workspace);
    if !ws.is_dir() {
        return Err(AppError::Other("The goal's folder is gone.".into()));
    }
    let (stat, mut patch) = git::diff_since(ws, base).map_err(AppError::Other)?;
    let truncated = patch.len() > MAX_PATCH;
    if truncated {
        let mut cut = MAX_PATCH;
        while !patch.is_char_boundary(cut) {
            cut -= 1;
        }
        patch.truncate(cut);
    }
    Ok(GoalDiff {
        stat,
        patch,
        truncated,
    })
}

fn settle_checks(data_dir: &Path, goal: &Goal) -> AppResult<(PathBuf, String)> {
    refuse_in_a_terminal(data_dir, &goal.conversation_id)?;
    if !goal.status.can_settle() {
        return Err(AppError::Other(format!(
            "This goal is {}.",
            goal.status.label()
        )));
    }
    if is_running(&goal.conversation_id) {
        return Err(AppError::Other("Stop the goal first.".into()));
    }
    let (Some(root), Some(branch), true) = (&goal.repo_root, &goal.branch, goal.commits) else {
        return Err(AppError::Other(
            "This goal worked in place, so there is no branch to merge or discard.".into(),
        ));
    };
    Ok((PathBuf::from(root), branch.clone()))
}

/// Merges the goal's branch into the checkout it came from, removes the
/// worktree, and points the chat back at that checkout.
pub fn merge(state: &AppState, goal_id: &str) -> AppResult<Goal> {
    let mut goal = get(&state.db.lock().unwrap(), goal_id)?;
    let (root, branch) = settle_checks(&state.data_dir, &goal)?;
    let current = git::info(&root).branch;
    if let Some(base) = &goal.base_branch
        && current.as_deref() != Some(base.as_str())
    {
        return Err(AppError::Other(format!(
            "{} is on {}, not {base}. Switch it back to {base}, then merge.",
            root.display(),
            current.as_deref().unwrap_or("a detached HEAD")
        )));
    }
    let ws = PathBuf::from(&goal.workspace);
    if ws.is_dir() {
        git::commit_all(&ws, "Goal: last changes").map_err(AppError::Other)?;
    }
    let message = format!("Merge goal: {}", shorten(&goal.spec.objective, 60));
    let sha = git::merge_branch(&root, &branch, &message).map_err(AppError::Other)?;
    // The branch is merged, so its worktree and the branch itself can go.
    if let Err(e) = git::discard_worktree(&root, &ws, &branch) {
        eprintln!("goal worktree cleanup: {e}");
    }
    let conn = state.db.lock().unwrap();
    let back = goal
        .origin
        .clone()
        .unwrap_or_else(|| root.display().to_string());
    db::set_workspace(&conn, &goal.conversation_id, Some(&back))?;
    goal.status = GoalStatus::Merged;
    goal.merged_sha = Some(sha.clone());
    goal.reason = Some(format!(
        "Merged into {} as {sha}.",
        goal.base_branch.as_deref().unwrap_or("the checkout")
    ));
    goal.updated_at = now();
    save(&conn, &goal)?;
    Ok(goal)
}

/// Deletes the goal's worktree and branch, and points the chat back at the checkout.
pub fn discard(state: &AppState, goal_id: &str) -> AppResult<Goal> {
    let mut goal = get(&state.db.lock().unwrap(), goal_id)?;
    let (root, branch) = settle_checks(&state.data_dir, &goal)?;
    git::discard_worktree(&root, Path::new(&goal.workspace), &branch).map_err(AppError::Other)?;
    let conn = state.db.lock().unwrap();
    let back = goal
        .origin
        .clone()
        .unwrap_or_else(|| root.display().to_string());
    db::set_workspace(&conn, &goal.conversation_id, Some(&back))?;
    goal.status = GoalStatus::Discarded;
    goal.reason = Some(format!("Discarded {branch} and its worktree."));
    goal.updated_at = now();
    save(&conn, &goal)?;
    Ok(goal)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> GoalSpec {
        GoalSpec {
            objective: "Make the tests pass".into(),
            check_command: "cargo test && npm test".into(),
            setup_command: Some("npm ci".into()),
            max_turns: 5,
            max_minutes: 30,
            max_tokens: None,
            stuck_turns: 3,
            check_timeout_secs: 60,
            plan_first: true,
            self_review: true,
            allow_ask: false,
            worktree: true,
            folder: None,
            protected: Vec::new(),
            keep_passing: false,
        }
    }

    fn entry(turn: u32, files: u32, fp: &str) -> ProgressEntry {
        ProgressEntry {
            turn,
            at: now(),
            check_passed: false,
            check_code: "1".into(),
            check_tail: "test failed".into(),
            check_fingerprint: fp.into(),
            check_seconds: 1.0,
            files_changed: files,
            commit: None,
            note: format!("note {turn}"),
            tokens: 10,
            seconds: 1.0,
            trace_id: None,
            review: false,
            error: None,
        }
    }

    fn goal_with(progress: Vec<ProgressEntry>) -> Goal {
        let s = spec();
        Goal {
            id: "g".into(),
            conversation_id: "c".into(),
            turn_limit: s.max_turns,
            spec: s,
            status: GoalStatus::Running,
            reason: None,
            phase: None,
            workspace: "/tmp/wt".into(),
            repo_root: Some("/tmp/repo".into()),
            origin: Some("/tmp/repo".into()),
            branch: Some("outrein/goal-make-the-tests-pass".into()),
            base_branch: Some("main".into()),
            base_sha: Some("abc".into()),
            commits: true,
            turns: progress.iter().map(|e| e.turn).max().unwrap_or(0),
            tokens: 0,
            elapsed_secs: 0,
            setup_done: true,
            plan: None,
            progress,
            setup_output: None,
            merged_sha: None,
            created_at: now(),
            updated_at: now(),
        }
    }

    #[test]
    fn spec_needs_an_objective_and_a_check() {
        let mut s = spec();
        s.objective = "  ".into();
        assert!(s.normalized().is_err());
        let mut s = spec();
        s.check_command = "".into();
        assert!(s.normalized().is_err());
        let mut s = spec();
        s.max_turns = 0;
        assert!(s.normalized().is_err());
        let mut s = spec();
        s.stuck_turns = 0;
        s.setup_command = Some("  ".into());
        let s = s.normalized().unwrap();
        assert_eq!(s.stuck_turns, 2);
        assert_eq!(s.setup_command, None);
        // Defaults fill in from JSON the app sends.
        let parsed: GoalSpec =
            serde_json::from_value(json!({"objective": "x", "checkCommand": "true"})).unwrap();
        assert_eq!(parsed.max_turns, DEFAULT_MAX_TURNS);
        assert!(parsed.plan_first && parsed.worktree && !parsed.allow_ask);
        assert!(parsed.self_review);
    }

    #[test]
    fn fingerprint_ignores_timings_and_spacing() {
        let a = "test result: FAILED. 3 passed; 1 failed; finished in 0.42s";
        let b = "test result: FAILED. 3 passed; 1 failed;   finished in 12.07s";
        let c = "test result: FAILED. 3 passed; 1 failed; error in parse_csv";
        assert_eq!(fingerprint(a), fingerprint(b));
        assert_ne!(fingerprint(a), fingerprint(c));
    }

    #[test]
    fn streak_counts_turns_without_progress() {
        let g = goal_with(vec![
            entry(0, 0, "a"),
            entry(1, 2, "b"),
            entry(2, 0, "c"),
            entry(3, 1, "c"),
        ]);
        // Turn 3 changed a file but failed exactly like turn 2; turn 2 changed nothing.
        assert_eq!(no_progress_streak(&g.progress), 2);
        let g = goal_with(vec![entry(0, 0, "a"), entry(1, 2, "b")]);
        assert_eq!(no_progress_streak(&g.progress), 0);
        // The baseline never counts.
        let g = goal_with(vec![entry(0, 0, "a"), entry(1, 0, "a")]);
        assert_eq!(no_progress_streak(&g.progress), 1);
    }

    #[test]
    fn budgets_and_stuck_stop_the_loop() {
        let g = goal_with(vec![entry(0, 0, "a"), entry(1, 1, "b")]);
        assert_eq!(budget_stop(&g, Duration::from_secs(5), 0), None);
        let mut g2 = g.clone();
        g2.turns = 5;
        assert_eq!(
            budget_stop(&g2, Duration::ZERO, 0).unwrap().0,
            GoalStatus::Budget
        );
        assert_eq!(
            budget_stop(&g, Duration::from_secs(30 * 60), 0).unwrap().0,
            GoalStatus::Budget
        );
        let mut g3 = g.clone();
        g3.spec.max_tokens = Some(100);
        assert!(budget_stop(&g3, Duration::ZERO, 99).is_none());
        assert_eq!(
            budget_stop(&g3, Duration::ZERO, 100).unwrap().0,
            GoalStatus::Budget
        );
        let stuck = goal_with(vec![
            entry(0, 0, "a"),
            entry(1, 0, "a"),
            entry(2, 3, "a"),
            entry(3, 0, "b"),
        ]);
        let (status, reason) = budget_stop(&stuck, Duration::ZERO, 0).unwrap();
        assert_eq!(status, GoalStatus::Stuck);
        assert!(reason.starts_with("3 turns"), "{reason}");
    }

    #[test]
    fn guard_denies_pushes_and_allows_the_check() {
        let rules = guard_rules(&spec());
        let eval = |cmd: &str| crate::rules::evaluate_rules(&rules, cmd).map(|m| m.action);
        assert_eq!(eval("git push origin main"), Some(Permission::Deny));
        assert_eq!(eval("sudo git push"), Some(Permission::Deny));
        assert_eq!(eval("rm -rf /"), Some(Permission::Deny));
        assert_eq!(
            eval("cargo build && git checkout -b x"),
            Some(Permission::Deny)
        );
        assert_eq!(eval("cargo test && npm test"), Some(Permission::Allow));
        assert_eq!(eval("npm ci"), Some(Permission::Allow));
        assert_eq!(eval("git commit -m 'wip'"), Some(Permission::Allow));
        assert_eq!(eval("curl https://example.com"), None);
        // Deny wins over allow inside one line.
        assert_eq!(eval("git add . && git push"), Some(Permission::Deny));
        // The check may be read whole, but not sent to a file.
        let mut own = spec();
        own.check_command = "python3 /checks/one.py .".into();
        let rules = guard_rules(&own);
        let eval = |cmd: &str| crate::rules::evaluate_rules(&rules, cmd).map(|m| m.action);
        assert_eq!(
            eval("python3 /checks/one.py . 2>&1 | tail -20"),
            Some(Permission::Allow)
        );
        assert_eq!(eval("python3 /checks/one.py . > out.txt"), None);
        assert_eq!(eval("python3 /checks/two.py . 2>&1"), None);
    }

    #[test]
    fn prompts_carry_the_check_and_the_progress_log() {
        let g = goal_with(vec![entry(0, 0, "a")]);
        let first = first_prompt(
            &g,
            Some((&g.progress[0], "assertion failed: left == right")),
        );
        assert!(first.contains("cargo test && npm test"));
        assert!(first.contains("outrein/goal-make-the-tests-pass"));
        assert!(first.contains("assertion failed"));
        assert!(first.contains("not when you say so"));

        let g = goal_with(vec![entry(0, 0, "a"), entry(1, 2, "b"), entry(2, 0, "c")]);
        let next = continue_prompt(&g, Some("expected 3, got 4"));
        assert!(next.starts_with("Goal turn 3 of 5."), "{next}");
        assert!(next.contains("expected 3, got 4"));
        assert!(next.contains("- Turn 1: 2 files changed"));
        assert!(next.contains("changed no files"));
        assert!(!next.contains("Turn 0"));
    }

    #[test]
    fn review_prompt_shows_the_goal_and_the_change() {
        let g = goal_with(vec![entry(1, 1, "x")]);
        let text = review_prompt(&g, "abc", " a.txt | 1 +", "+fixed");
        assert!(text.starts_with("Goal turn 2 of 5."), "{text}");
        assert!(text.contains("Make the tests pass") && text.contains("+fixed"));
        assert!(!text.contains("The rest is cut"));
        // A long change is cut on a character, and says how to read the rest.
        let long = "é".repeat(REVIEW_PATCH);
        let text = review_prompt(&g, "abc", "", &long);
        assert!(text.contains("git diff abc") && text.len() < REVIEW_PATCH + 3000);
    }

    fn temp_project(files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oh-goal-{}", uuid::Uuid::new_v4()));
        for (name, body) in files {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn suggests_package_scripts_and_skips_the_npm_init_placeholder() {
        // A Next.js app with no tests: build and lint still prove something.
        let dir = temp_project(&[
            (
                "package.json",
                r#"{"scripts":{"dev":"next dev","build":"next build","start":"next start","lint":"next lint","test":"echo \"Error: no test specified\" && exit 1"}}"#,
            ),
            ("package-lock.json", "{}"),
            ("eslint.config.mjs", "export default [];"),
        ]);
        assert_eq!(suggest_checks(&dir), vec!["npm run lint", "npm run build"]);
        assert_eq!(suggest_setup(&dir).as_deref(), Some("npm ci"));
        let _ = std::fs::remove_dir_all(&dir);

        let dir = temp_project(&[
            (
                "package.json",
                r#"{"scripts":{"test":"vitest run","typecheck":"tsc"}}"#,
            ),
            ("pnpm-lock.yaml", ""),
        ]);
        assert_eq!(
            suggest_checks(&dir),
            vec!["pnpm run test", "pnpm run typecheck"]
        );
        assert_eq!(
            suggest_setup(&dir).as_deref(),
            Some("pnpm install --frozen-lockfile")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn project_dir_prefers_the_chat_folder_over_the_repository() {
        let root = temp_project(&[
            ("src-tauri/Cargo.toml", ""),
            ("package.json", "{}"),
            (
                "games/breakout/package.json",
                r#"{"scripts":{"build":"next build"}}"#,
            ),
            ("games/breakout/lib/.keep", ""),
        ]);
        let inner = root.join("games/breakout");
        assert_eq!(project_dir(&inner, Some(&root)), inner);
        // A folder with no project file of its own climbs to the nearest one.
        assert_eq!(project_dir(&inner.join("lib"), Some(&root)), inner);
        // It never climbs past the repository.
        let loose = temp_project(&[("notes/a.txt", "")]);
        assert_eq!(
            project_dir(&loose.join("notes"), Some(&loose.join("notes"))),
            loose.join("notes")
        );
        assert_eq!(project_dir(&loose.join("notes"), None), loose.join("notes"));
        assert_eq!(suggest_checks(&inner), vec!["npm run build"]);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&loose);
    }

    #[test]
    fn worktree_folder_keeps_the_subfolder() {
        let wt = temp_project(&[("games/breakout/package.json", "{}")]);
        let root = Path::new("/repo");
        assert_eq!(
            worktree_folder(&wt, root, Path::new("/repo/games/breakout")),
            wt.join("games/breakout").display().to_string()
        );
        assert_eq!(worktree_folder(&wt, root, root), wt.display().to_string());
        // A folder the branch does not have falls back to the worktree root.
        assert_eq!(
            worktree_folder(&wt, root, Path::new("/repo/untracked")),
            wt.display().to_string()
        );
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn short_titles_from_pasted_reports() {
        let pasted = "## Error Type\nRuntime ReferenceError\n\n## Error Message\nLEVELS is not defined\n\n    at launchBall (lib/game.js:76:17)\n    at Game.tsx:12";
        assert_eq!(
            short_title(pasted),
            "Runtime ReferenceError: LEVELS is not defined"
        );
        assert_eq!(short_title("Make the tests pass"), "Make the tests pass");
        let long = "Refactor the importer so that every CSV dialect we have seen in the wild parses cleanly and quickly";
        let t = short_title(long);
        assert!(t.ends_with('…') && t.chars().count() <= 81, "{t}");
        assert!(!t.contains("quickly"));
    }

    #[test]
    fn setup_failures_read_as_a_sentence() {
        let npm = "npm error code EPERM\nnpm error syscall mkdir\nnpm error path /Users/me/code/x/node_modules\nnpm error errno -1\nnpm error Error: EPERM: operation not permitted, mkdir '/Users/me/.npm/_cacache'\nnpm error  {\nnpm error }\nnpm error\nnpm error The operation was rejected by your operating system.\nnpm error Log files were not written due to an error writing to the directory: /Users/me/.npm/_logs";
        let s = failure_summary("setup command", "npm ci", "255", npm);
        assert!(
            s.starts_with("The setup command `npm ci` failed (exit 255)."),
            "{s}"
        );
        assert!(s.contains("/.npm/_cacache"), "{s}");
        assert!(s.contains("package caches"), "{s}");
        assert!(s.len() < 400, "{s}");

        let missing = failure_summary(
            "setup command",
            "pnpm install",
            "127",
            "zsh:1: command not found: pnpm",
        );
        assert!(missing.contains("`pnpm` is not installed"), "{missing}");

        let plain = failure_summary(
            "setup command",
            "npm ci",
            "1",
            "npm warn deprecated x\nnpm error code ETARGET\nnpm error notarget No matching version found for left-pad@9.\nnpm error A complete log of this run can be found in: /x",
        );
        assert!(
            plain.contains("ETARGET") && plain.contains("No matching version"),
            "{plain}"
        );
        assert!(
            !plain.contains("deprecated") && !plain.contains("complete log"),
            "{plain}"
        );
    }

    #[test]
    fn skips_next_lint_without_an_eslint_config() {
        let pkg = r#"{"scripts":{"dev":"next dev","build":"next build","lint":"next lint"}}"#;
        let dir = temp_project(&[("package.json", pkg)]);
        assert_eq!(suggest_checks(&dir), vec!["npm run build"]);
        std::fs::write(dir.join("eslint.config.mjs"), "export default [];").unwrap();
        assert_eq!(suggest_checks(&dir), vec!["npm run lint", "npm run build"]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn suggests_checks_from_the_folder() {
        let dir = std::env::temp_dir().join(format!("oh-goal-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("src-tauri")).unwrap();
        std::fs::write(dir.join("src-tauri/Cargo.toml"), "").unwrap();
        std::fs::write(
            dir.join("package.json"),
            r#"{"scripts":{"test":"vitest run"}}"#,
        )
        .unwrap();
        std::fs::write(dir.join("package-lock.json"), "{}").unwrap();
        let checks = suggest_checks(&dir);
        assert_eq!(
            checks[0],
            "cargo test --manifest-path src-tauri/Cargo.toml && npm test"
        );
        assert_eq!(suggest_setup(&dir).as_deref(), Some("npm ci"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stores_and_reads_back_goals() {
        let conn = db::open_in_memory().unwrap();
        let conv = db::create_conversation(&conn, None, None).unwrap();
        let mut g = goal_with(vec![entry(0, 0, "a")]);
        g.conversation_id = conv.id.clone();
        save(&conn, &g).unwrap();
        g.status = GoalStatus::Passed;
        save(&conn, &g).unwrap();
        let back = latest_for_conversation(&conn, &conv.id).unwrap().unwrap();
        assert_eq!(back.status, GoalStatus::Passed);
        assert_eq!(back.progress.len(), 1);
        assert_eq!(list(&conn).unwrap().len(), 1);
        assert!(latest_for_conversation(&conn, "nope").unwrap().is_none());
        // A goal left running by a run that is gone reads as stopped.
        let dir = std::env::temp_dir().join(format!("outrein-goal-{}", uuid::Uuid::new_v4()));
        g.status = GoalStatus::Running;
        save(&conn, &g).unwrap();
        let back = current_for_conversation(&conn, &dir, &conv.id)
            .unwrap()
            .unwrap();
        assert_eq!(back.status, GoalStatus::Stopped);
        assert!(back.status.can_run());
    }

    /// A state with a passed goal in a worktree of its own, and where both live.
    fn goal_in_a_worktree() -> Option<(AppState, Goal, PathBuf)> {
        let root = git::tests::repo()?;
        let data = std::env::temp_dir().join(format!("outrein-goal-{}", uuid::Uuid::new_v4()));
        let state = AppState::open(data.clone()).unwrap();
        let conv = {
            let conn = state.db.lock().unwrap();
            db::create_conversation(&conn, None, Some(root.display().to_string())).unwrap()
        };
        let goal = create(&state, &conv.id, spec()).unwrap();
        assert!(Path::new(&goal.workspace).is_dir());
        Some((state, goal, root))
    }

    fn clean_up(state: AppState, root: &Path) {
        let data = state.data_dir.clone();
        drop(state);
        let _ = std::fs::remove_dir_all(data);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_goal_in_a_terminal_reads_as_running_and_keeps_its_worktree() {
        let Some((state, mut goal, root)) = goal_in_a_worktree() else {
            return;
        };
        let chat = goal.conversation_id.clone();
        let job = crate::activity::pretend_terminal_goal(&state.data_dir, &chat);
        goal.status = GoalStatus::Running;
        save(&state.db.lock().unwrap(), &goal).unwrap();
        let read = |state: &AppState| {
            let conn = state.db.lock().unwrap();
            current_for_conversation(&conn, &state.data_dir, &chat)
                .unwrap()
                .unwrap()
                .status
        };
        assert_eq!(read(&state), GoalStatus::Running);
        // Another chat's goal is not kept alive by it.
        assert!(!in_a_terminal(&state.data_dir, "another chat"));

        // An older version may have saved it as stopped already.
        goal.status = GoalStatus::Stopped;
        save(&state.db.lock().unwrap(), &goal).unwrap();
        for refused in [merge(&state, &goal.id), discard(&state, &goal.id)] {
            assert!(refused.unwrap_err().to_string().contains("in a terminal"));
        }
        assert!(create(&state, &chat, spec()).is_err());
        assert!(Path::new(&goal.workspace).is_dir());

        // Once that command is over, all of it is the person's again.
        drop(job);
        goal.status = GoalStatus::Running;
        save(&state.db.lock().unwrap(), &goal).unwrap();
        assert_eq!(read(&state), GoalStatus::Stopped);
        discard(&state, &goal.id).unwrap();
        assert!(!Path::new(&goal.workspace).exists());
        clean_up(state, &root);
    }

    #[test]
    fn stop_reaches_a_goal_in_a_terminal() {
        let data = std::env::temp_dir().join(format!("outrein-goal-{}", uuid::Uuid::new_v4()));
        let state = AppState::open(data).unwrap();
        let flag = Arc::new(AtomicBool::new(false));
        let _job =
            crate::activity::pretend_terminal_goal(&state.data_dir, "chat").stop_flag(flag.clone());
        crate::runtime::stop_chat(&state, "chat");
        let until = Instant::now() + Duration::from_secs(10);
        while !flag.load(Ordering::SeqCst) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(flag.load(Ordering::SeqCst));
        let root = state.data_dir.join("none");
        clean_up(state, &root);
    }

    #[tokio::test]
    async fn a_goal_stops_when_its_folder_is_removed_under_it() {
        let Some((state, mut goal, root)) = goal_in_a_worktree() else {
            return;
        };
        // The setup command stands in for someone removing the folder.
        goal.spec.setup_command = Some(format!("rm -rf '{}'", goal.workspace));
        save(&state.db.lock().unwrap(), &goal).unwrap();
        let done = run(
            &state,
            &goal.id,
            RunOptions {
                model: "ollama::none".into(),
                plan_by_person: false,
                more_turns: None,
            },
            Arc::new(|_| {}),
        )
        .await
        .unwrap();
        assert_eq!(done.status, GoalStatus::Failed);
        assert!(done.reason.unwrap().contains("was removed while it ran"));
        assert_eq!(done.turns, 0);
        clean_up(state, &root);
    }
}
