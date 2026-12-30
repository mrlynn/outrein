//! Git practices for the agent, after the way Claude Code works with git:
//! look at the status first, work on a branch, make small commits with clear
//! messages and credit, never force or skip hooks, never commit secrets, and
//! push or open a pull request only when the person says so.
//!
//! Small local models forget rules and get git flags wrong, so the app does
//! the bookkeeping and enforces the rules in code:
//! - every turn in a repository gets a short git note in the system prompt;
//! - narrow tools (`git_status`, `git_diff`, `git_log`, `git_commit`,
//!   `git_push`, `open_pull_request`) replace hand-written git command lines;
//! - `git_commit` tidies the message, adds a credit trailer and leaves out
//!   files that look like secrets;
//! - [`shell_check`] stops `run_shell` from committing or pushing behind the
//!   tools' back and always asks before commands that throw work away.
//!
//! Settings live as JSON in the `git_practices` setting, so no migration.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db;
use crate::error::{AppError, AppResult};
use crate::tools::Permission;

pub const STATUS_TOOL: &str = "git_status";
pub const DIFF_TOOL: &str = "git_diff";
pub const LOG_TOOL: &str = "git_log";
pub const COMMIT_TOOL: &str = "git_commit";
pub const PUSH_TOOL: &str = "git_push";
pub const PR_TOOL: &str = "open_pull_request";
pub const TOOLS: &[&str] = &[
    STATUS_TOOL,
    DIFF_TOOL,
    LOG_TOOL,
    COMMIT_TOOL,
    PUSH_TOOL,
    PR_TOOL,
];
/// Tools that only read the repository.
pub const READ_TOOLS: &[&str] = &[STATUS_TOOL, DIFF_TOOL, LOG_TOOL];

pub const SETTING: &str = "git_practices";
/// Per chat: what the person said about working on the default branch.
pub const BRANCH_CHOICE_PREFIX: &str = "git_branch_choice.";

const MAX_OUTPUT: usize = 12_000;
const SUBJECT_MAX: usize = 72;

/// What happens when the agent is about to change files on the default branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OnMain {
    /// Ask once per chat: branch, or stay.
    #[default]
    Ask,
    /// Switch to a new branch without asking, and say so.
    Branch,
    /// Work where the folder is checked out.
    Stay,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Git note, git tools and shell guardrails in repositories.
    pub enabled: bool,
    pub on_main: OnMain,
    /// Added to every commit the agent makes. `{model}` becomes the chat's model.
    pub trailer: String,
    /// Offer git_push and open_pull_request.
    pub remote: bool,
}

pub const DEFAULT_TRAILER: &str = "Assisted-by: Outrein ({model})";

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            on_main: OnMain::Ask,
            trailer: DEFAULT_TRAILER.into(),
            remote: true,
        }
    }
}

pub fn load(conn: &Connection) -> AppResult<Settings> {
    Ok(db::get_setting(conn, SETTING)?
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default())
}

pub fn save(conn: &Connection, settings: &Settings) -> AppResult<Settings> {
    let mut s = settings.clone();
    s.trailer = s.trailer.trim().to_string();
    let raw = serde_json::to_string(&s).map_err(|e| AppError::Other(e.to_string()))?;
    db::set_setting(conn, SETTING, &raw)?;
    Ok(s)
}

// ---------------------------------------------------------------------------
// Running git

fn git_in(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = crate::git::command(dir, args)
        .env("GIT_EDITOR", "true")
        .env("GIT_TERMINAL_PROMPT", "0")
        // Plain output a model can read.
        .env("GIT_PAGER", "cat")
        .env("NO_COLOR", "1")
        .output()
        .map_err(|e| format!("could not run git: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim_end().to_string();
    if out.status.success() {
        Ok(stdout)
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let both = [err, stdout]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        Err(if both.is_empty() {
            format!("git {} failed", args.first().unwrap_or(&""))
        } else {
            both
        })
    }
}

/// What the agent needs to know about a repository, read in one go.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Repo {
    pub root: String,
    /// `None` on a detached HEAD.
    pub branch: Option<String>,
    /// The remote's default branch, or main/master when there is no remote.
    pub default_branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// `git status --porcelain` lines.
    pub changes: Vec<String>,
    /// The last commit, as `abc1234 Subject`.
    pub last: Option<String>,
    /// A linked worktree, such as a thread's or a goal's.
    pub is_worktree: bool,
}

impl Repo {
    /// On the default branch (or main/master), where commits ask first.
    pub fn on_default(&self) -> bool {
        match &self.branch {
            Some(b) => is_protected_name(b) || self.default_branch.as_deref() == Some(b.as_str()),
            None => false,
        }
    }
}

fn is_protected_name(branch: &str) -> bool {
    matches!(branch, "main" | "master" | "trunk")
}

/// Reads the repository that holds `dir`, or `None` when it is not in one.
pub fn repo(dir: &Path) -> Option<Repo> {
    let info = crate::git::info(dir);
    if !info.is_repo {
        return None;
    }
    let root = info.root.clone()?;
    let upstream = git_in(
        dir,
        &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
    )
    .ok()
    .filter(|s| !s.is_empty());
    let (ahead, behind) = upstream
        .as_ref()
        .and_then(|_| git_in(dir, &["rev-list", "--left-right", "--count", "HEAD...@{u}"]).ok())
        .and_then(|s| {
            let mut it = s.split_whitespace().filter_map(|n| n.parse::<u32>().ok());
            Some((it.next()?, it.next()?))
        })
        .unwrap_or((0, 0));
    let changes = git_in(dir, &["status", "--porcelain"])
        .map(|s| {
            s.lines()
                .filter(|l| !l.trim().is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let last = git_in(dir, &["log", "-1", "--format=%h %s"])
        .ok()
        .filter(|s| !s.is_empty());
    Some(Repo {
        root,
        branch: info.branch,
        default_branch: default_branch(dir),
        upstream,
        ahead,
        behind,
        changes,
        last,
        is_worktree: info.is_worktree,
    })
}

fn default_branch(dir: &Path) -> Option<String> {
    if let Ok(head) = git_in(
        dir,
        &[
            "symbolic-ref",
            "--quiet",
            "--short",
            "refs/remotes/origin/HEAD",
        ],
    ) && let Some(name) = head.strip_prefix("origin/")
    {
        return Some(name.to_string());
    }
    ["main", "master", "trunk"].into_iter().find_map(|b| {
        git_in(
            dir,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{b}"),
            ],
        )
        .ok()
        .map(|_| b.to_string())
    })
}

/// Every changed file by its exact name, from the repository's root. A new
/// folder is listed file by file, so each one gets the secrets check.
fn changed_paths(dir: &Path) -> Result<Vec<String>, String> {
    let out = git_in(
        dir,
        &["status", "--porcelain", "-z", "--untracked-files=all"],
    )?;
    let mut entries = out.split('\0').filter(|e| !e.is_empty());
    let mut paths = Vec::new();
    while let Some(entry) = entries.next() {
        // Two letters of state, a space, the path. A rename's old path follows.
        let state = entry.get(..2).unwrap_or_default();
        paths.extend(entry.get(3..).map(str::to_string));
        if state.contains(['R', 'C']) {
            entries.next();
        }
    }
    Ok(paths)
}

// ---------------------------------------------------------------------------
// Prompt

/// The git note for the system prompt, or `None` outside a repository.
/// Short on purpose: small models follow six plain rules better than a page.
pub fn prompt_note(dir: &Path, remote_tools: bool) -> Option<String> {
    let r = repo(dir)?;
    let mut where_ = match &r.branch {
        Some(b) if r.on_default() => format!("on `{b}`, the default branch"),
        Some(b) => format!("on branch `{b}`"),
        None => "on a detached HEAD".into(),
    };
    if r.is_worktree {
        where_.push_str(", in its own worktree");
    }
    let changed = match r.changes.len() {
        0 => "no uncommitted changes".to_string(),
        1 => "1 uncommitted file".to_string(),
        n => format!("{n} uncommitted files"),
    };
    let mut state = format!("The workspace is a git repository {where_}, with {changed}");
    if let Some(last) = &r.last {
        state.push_str(&format!("; the last commit is `{last}`"));
    }
    if let Some(up) = &r.upstream
        && r.ahead > 0
    {
        state.push_str(&format!("; {} commit(s) not pushed to `{up}`", r.ahead));
    }
    state.push('.');
    let push = if remote_tools {
        "- Push with git_push and open a pull request with open_pull_request only when the user asks for it.\n"
    } else {
        "- Don't push unless the user asks for it.\n"
    };
    let main = if r.on_default() {
        "- You are on the default branch. Committing here needs the user's approval.\n"
    } else {
        ""
    };
    Some(format!(
        "# Git\n\n{state}\n\nGit rules:\n\
         - Call git_status before you start changing files and again before you commit.\n\
         - When a piece of work is done and its checks pass, commit it with git_commit. One change per commit.\n\
         - Commit message: a short first line in the imperative, such as \"Fix CSV quoting\", under 72 characters. Then a blank line and why, if it helps.\n\
         - Commit only files you changed for this task. Never commit secrets such as .env files, keys or tokens.\n\
         - Never force push, rewrite history, or skip hooks. Don't run git commit or git push in the shell; use the git tools.\n\
         {push}{main}"
    ).trim_end().to_string())
}

// ---------------------------------------------------------------------------
// Tool definitions

fn def(name: &str, description: &str, parameters: Value) -> Value {
    json!({
        "type": "function",
        "function": { "name": name, "description": description, "parameters": parameters }
    })
}

/// The git tools to offer: the read tools and git_commit always, push and
/// pull request when `remote` is on, the pull request only with `gh`.
pub fn tool_defs(remote: bool, gh: bool) -> Vec<Value> {
    let mut out = vec![
        def(
            STATUS_TOOL,
            "Show the git branch, how far it is ahead of or behind its remote, and which files have uncommitted changes.",
            json!({ "type": "object", "properties": {} }),
        ),
        def(
            DIFF_TOOL,
            "Show uncommitted changes as a diff, with a summary of changed files first. Pass a path to see one file, or base to compare with a branch or commit.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Optional file or folder, relative to the workspace" },
                    "base": { "type": "string", "description": "Optional branch or commit to compare with, such as main" }
                }
            }),
        ),
        def(
            LOG_TOOL,
            "List recent commits, newest first, one per line.",
            json!({
                "type": "object",
                "properties": {
                    "count": { "type": "integer", "description": "How many commits. Defaults to 10, at most 30." },
                    "path": { "type": "string", "description": "Optional file or folder to show the history of" }
                }
            }),
        ),
        def(
            COMMIT_TOOL,
            "Commit changed files with a message. Without paths, commits every changed file except ones that look like secrets. The app adds a credit line to the message.",
            json!({
                "type": "object",
                "required": ["message"],
                "properties": {
                    "message": { "type": "string", "description": "First line: what changed, in the imperative, under 72 characters, such as \"Add a --json flag\". Optionally a blank line and why." },
                    "paths": { "type": "array", "items": { "type": "string" }, "description": "Optional files to commit, relative to the workspace. Leave out to commit all changes." }
                }
            }),
        ),
    ];
    if remote {
        out.push(def(
            PUSH_TOOL,
            "Push the current branch to its remote (origin), setting it up the first time. Never forces, and never pushes the default branch. Only when the user asks.",
            json!({ "type": "object", "properties": {} }),
        ));
        if gh {
            out.push(def(
                PR_TOOL,
                "Open a draft pull request on GitHub for the current branch, after it has been pushed. Only when the user asks.",
                json!({
                    "type": "object",
                    "required": ["title", "body"],
                    "properties": {
                        "title": { "type": "string", "description": "Short title, like a commit subject" },
                        "body": { "type": "string", "description": "What changed and why, and how it was tested, in Markdown" },
                        "base": { "type": "string", "description": "Optional branch to merge into. Defaults to the default branch." }
                    }
                }),
            ));
        }
    }
    out
}

pub fn default_permission(name: &str) -> Permission {
    if READ_TOOLS.contains(&name) {
        Permission::Allow
    } else {
        Permission::Ask
    }
}

/// One line per git tool for Settings: (name, description, risk).
pub fn describe() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        (
            STATUS_TOOL,
            "Show the git branch and uncommitted files. Offered in git folders.",
            "Reads the repository. Changes nothing.",
        ),
        (
            DIFF_TOOL,
            "Show uncommitted changes, or changes since a branch.",
            "Reads the repository. Changes nothing.",
        ),
        (
            LOG_TOOL,
            "List recent commits.",
            "Reads the repository. Changes nothing.",
        ),
        (
            COMMIT_TOOL,
            "Commit changed files with a tidied message and a credit line. Leaves out files that look like secrets.",
            "Makes a commit. On its own branch it doesn't ask; on main or master it does.",
        ),
        (
            PUSH_TOOL,
            "Push the current branch to origin. Never forces, never pushes the default branch.",
            "Sends commits to the remote.",
        ),
        (
            PR_TOOL,
            "Open a draft pull request with the GitHub CLI (gh). Offered when gh is installed.",
            "Creates a pull request on GitHub as you.",
        ),
    ]
}

// ---------------------------------------------------------------------------
// Secrets

/// Whether a path's name says it holds secrets.
pub fn secret_name(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    if name == ".env" || (name.starts_with(".env.") || name.ends_with(".env")) {
        return !["example", "sample", "template", "dist", "defaults"]
            .iter()
            .any(|s| name.ends_with(s));
    }
    let exact = [
        ".npmrc",
        ".pypirc",
        ".netrc",
        "_netrc",
        ".htpasswd",
        "id_rsa",
        "id_dsa",
        "id_ecdsa",
        "id_ed25519",
        "credentials",
        "credentials.json",
        "service-account.json",
        "secrets.json",
        "secrets.yml",
        "secrets.yaml",
        "secrets.toml",
    ];
    if exact.contains(&name.as_str()) {
        return true;
    }
    let ext = [
        ".pem",
        ".key",
        ".p12",
        ".pfx",
        ".keystore",
        ".jks",
        ".ppk",
        ".asc",
    ];
    ext.iter().any(|e| name.ends_with(e))
}

/// Whether a file's text holds something that looks like a key or token.
pub fn secret_text(text: &str) -> Option<&'static str> {
    static RES: OnceLock<Vec<(regex::Regex, &'static str)>> = OnceLock::new();
    let res = RES.get_or_init(|| {
        [
            (r"-----BEGIN [A-Z ]*PRIVATE KEY-----", "a private key"),
            (r"\bAKIA[0-9A-Z]{16}\b", "an AWS access key"),
            (r"\bgh[pousr]_[A-Za-z0-9]{36,}\b", "a GitHub token"),
            (r"\bgithub_pat_[A-Za-z0-9_]{40,}\b", "a GitHub token"),
            (r"\bsk-(?:ant-|proj-)?[A-Za-z0-9_-]{32,}\b", "an API key"),
            (r"\bxox[abprs]-[A-Za-z0-9-]{10,}\b", "a Slack token"),
            (r"\bAIza[0-9A-Za-z_-]{35}\b", "a Google API key"),
        ]
        .into_iter()
        .filter_map(|(p, what)| regex::Regex::new(p).ok().map(|r| (r, what)))
        .collect()
    });
    res.iter()
        .find(|(re, _)| re.is_match(text))
        .map(|(_, w)| *w)
}

/// Why a changed file must stay out of a commit, if it must.
fn secret_reason(root: &Path, rel: &str) -> Option<String> {
    if secret_name(rel) {
        return Some("its name says it holds secrets".into());
    }
    let path = root.join(rel);
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > 1_000_000 {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    secret_text(&text).map(|what| format!("it looks like it holds {what}"))
}

// ---------------------------------------------------------------------------
// Commit messages

/// Tidies a model's commit message: drops quotes and a pasted `git commit -m`,
/// keeps the subject under 72 characters (the rest moves to the body), drops a
/// trailing full stop, and adds the credit trailer once.
pub fn tidy_message(raw: &str, trailer: Option<&str>) -> Result<String, String> {
    let mut text = raw.trim().replace("\r\n", "\n");
    for prefix in ["git commit -m ", "git commit -am "] {
        if let Some(rest) = text.strip_prefix(prefix) {
            text = rest.trim().to_string();
        }
    }
    let quoted = |s: &str| {
        s.len() >= 2
            && ((s.starts_with('"') && s.ends_with('"'))
                || (s.starts_with('\'') && s.ends_with('\'')))
    };
    if quoted(&text) {
        text = text[1..text.len() - 1].trim().to_string();
    }
    let mut lines = text.lines();
    let first = lines.next().unwrap_or("").trim();
    let first = first
        .trim_start_matches(['#', '-', '*', ' '])
        .trim_end_matches('.')
        .trim();
    if first.is_empty() {
        return Err("write a commit message: one short line saying what changed".into());
    }
    let rest: Vec<&str> = lines.collect();
    let mut body = rest.join("\n").trim().to_string();
    let mut subject = first.to_string();
    if subject.chars().count() > SUBJECT_MAX {
        let mut cut = String::new();
        for word in first.split_whitespace() {
            if cut.chars().count() + word.chars().count() + 1 > SUBJECT_MAX - 1 {
                break;
            }
            if !cut.is_empty() {
                cut.push(' ');
            }
            cut.push_str(word);
        }
        if cut.is_empty() {
            cut = first.chars().take(SUBJECT_MAX - 1).collect();
        }
        let overflow = first[cut.len()..].trim();
        subject = format!("{cut}…");
        body = if body.is_empty() {
            format!("…{overflow}")
        } else {
            format!("…{overflow}\n\n{body}")
        };
    }
    let mut chars = subject.chars();
    if let Some(c) = chars.next()
        && c.is_lowercase()
    {
        subject = c.to_uppercase().collect::<String>() + chars.as_str();
    }
    let mut msg = subject;
    if !body.is_empty() {
        msg.push_str("\n\n");
        msg.push_str(&body);
    }
    if let Some(t) = trailer.map(str::trim).filter(|t| !t.is_empty())
        && !msg.contains(t)
    {
        msg.push_str("\n\n");
        msg.push_str(t);
    }
    Ok(msg)
}

pub fn trailer_for(settings: &Settings, model: &str) -> String {
    settings.trailer.replace("{model}", model)
}

// ---------------------------------------------------------------------------
// Running the tools

/// What a git tool call needs besides its arguments.
pub struct Ctx<'a> {
    pub workspace: &'a Path,
    pub model: &'a str,
    pub settings: &'a Settings,
    /// Paths whose edits are staged for review and not on disk yet.
    pub staged: Vec<String>,
}

fn clip(mut s: String) -> String {
    if s.len() > MAX_OUTPUT {
        let mut cut = MAX_OUTPUT;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
        s.push_str("\n… (cut; pass a path to see one file)");
    }
    s
}

/// Runs a git tool. Blocking: call it off the async runtime.
pub fn run(ctx: &Ctx, name: &str, args: &Value) -> (bool, String) {
    let Some(r) = repo(ctx.workspace) else {
        return (
            false,
            "Error: the workspace is not a git repository, so git tools don't apply here.".into(),
        );
    };
    let out = match name {
        STATUS_TOOL => Ok(status_text(&r)),
        DIFF_TOOL => diff(ctx.workspace, args),
        LOG_TOOL => log(ctx.workspace, args),
        COMMIT_TOOL => commit(ctx, &r, args),
        PUSH_TOOL => push(ctx.workspace, &r),
        PR_TOOL => pull_request(ctx, &r, args),
        _ => Err(format!("there is no git tool named `{name}`")),
    };
    match out {
        Ok(text) => (true, clip(text)),
        Err(e) => (false, clip(format!("Error: {e}"))),
    }
}

pub fn status_text(r: &Repo) -> String {
    let mut s = match &r.branch {
        Some(b) if r.on_default() => format!("On branch {b} (the default branch)"),
        Some(b) => format!("On branch {b}"),
        None => "On a detached HEAD".into(),
    };
    match &r.upstream {
        Some(up) => s.push_str(&format!(
            ", tracking {up}: {} ahead, {} behind",
            r.ahead, r.behind
        )),
        None => s.push_str(", not pushed yet"),
    }
    s.push('\n');
    if let Some(last) = &r.last {
        s.push_str(&format!("Last commit: {last}\n"));
    }
    if r.changes.is_empty() {
        s.push_str("No uncommitted changes.");
    } else {
        s.push_str(&format!(
            "{} changed file(s) (XY: X = staged, Y = not staged; M modified, A added, D deleted, ?? new):\n",
            r.changes.len()
        ));
        for line in r.changes.iter().take(100) {
            s.push_str(line);
            s.push('\n');
        }
        if r.changes.len() > 100 {
            s.push_str(&format!("… and {} more\n", r.changes.len() - 100));
        }
    }
    s.trim_end().to_string()
}

fn arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// A ref from the model must look like a ref, never like a flag.
fn safe_ref(s: &str) -> Result<&str, String> {
    if s.starts_with('-') || s.contains("..") && s.contains(' ') || s.contains(char::is_whitespace)
    {
        return Err(format!("`{s}` is not a branch or commit name"));
    }
    Ok(s)
}

fn diff(dir: &Path, args: &Value) -> Result<String, String> {
    let base = arg(args, "base").map(safe_ref).transpose()?;
    let path = arg(args, "path");
    let mut stat_args = vec!["diff", "--stat"];
    let mut patch_args = vec!["diff"];
    if let Some(b) = base {
        stat_args.push(b);
        patch_args.push(b);
    } else {
        stat_args.push("HEAD");
        patch_args.push("HEAD");
    }
    stat_args.push("--");
    patch_args.push("--");
    if let Some(p) = path {
        stat_args.push(p);
        patch_args.push(p);
    }
    let stat = git_in(dir, &stat_args)?;
    let patch = git_in(dir, &patch_args)?;
    let untracked: Vec<String> = git_in(dir, &["ls-files", "--others", "--exclude-standard"])?
        .lines()
        .filter(|l| path.is_none_or(|p| l.starts_with(p.trim_end_matches('/'))))
        .map(str::to_string)
        .collect();
    let mut out = String::new();
    if stat.is_empty() && untracked.is_empty() {
        return Ok("No changes.".into());
    }
    if !stat.is_empty() {
        out.push_str(&stat);
        out.push_str("\n\n");
    }
    if !untracked.is_empty() {
        out.push_str(&format!(
            "New files git doesn't track yet: {}\n\n",
            untracked.join(", ")
        ));
    }
    out.push_str(&patch);
    Ok(out.trim_end().to_string())
}

fn log(dir: &Path, args: &Value) -> Result<String, String> {
    let count = args
        .get("count")
        .and_then(Value::as_u64)
        .unwrap_or(10)
        .clamp(1, 30)
        .to_string();
    let n = format!("-n{count}");
    let mut a = vec!["log", n.as_str(), "--format=%h %ad %an: %s", "--date=short"];
    if let Some(p) = arg(args, "path") {
        a.push("--");
        a.push(p);
    }
    let out = git_in(dir, &a)?;
    Ok(if out.is_empty() {
        "No commits yet.".into()
    } else {
        out
    })
}

fn commit(ctx: &Ctx, r: &Repo, args: &Value) -> Result<String, String> {
    let raw = arg(args, "message").unwrap_or("");
    let trailer = trailer_for(ctx.settings, ctx.model);
    let message = tidy_message(raw, Some(&trailer))?;
    let root = PathBuf::from(&r.root);
    // Paths in porcelain are relative to the repository's root; the model's
    // are relative to the workspace, which may be a folder inside it.
    let prefix = git_in(ctx.workspace, &["rev-parse", "--show-prefix"]).unwrap_or_default();
    let changed = changed_paths(ctx.workspace)?;
    let asked: Option<Vec<String>> = args.get("paths").and_then(Value::as_array).map(|a| {
        a.iter()
            .filter_map(Value::as_str)
            .map(|p| p.trim().trim_start_matches("./").to_string())
            .filter(|p| !p.is_empty())
            .collect()
    });
    let mut notes = Vec::new();
    let candidates: Vec<String> = match asked.filter(|a| !a.is_empty()) {
        Some(list) => {
            let mut picked = Vec::new();
            for p in list {
                let full = if p == "." {
                    prefix.trim_end_matches('/').to_string()
                } else {
                    format!("{prefix}{}", p.trim_end_matches('/'))
                };
                let hits: Vec<&String> = changed
                    .iter()
                    .filter(|c| {
                        full.is_empty() || **c == full || c.starts_with(&format!("{full}/"))
                    })
                    .collect();
                if hits.is_empty() {
                    notes.push(format!("`{p}` has no changes, so it was skipped."));
                }
                for h in hits {
                    if !picked.contains(h) {
                        picked.push(h.clone());
                    }
                }
            }
            picked
        }
        None => changed
            .iter()
            .filter(|c| c.starts_with(&prefix))
            .cloned()
            .collect(),
    };
    let staged_review: Vec<String> = candidates
        .iter()
        .filter(|c| ctx.staged.iter().any(|s| format!("{prefix}{s}") == **c))
        .cloned()
        .collect();
    if !staged_review.is_empty() {
        notes.push(format!(
            "Waiting for the user's review, so not committed yet: {}.",
            staged_review
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let mut files = Vec::new();
    for c in candidates {
        if staged_review.contains(&c) {
            continue;
        }
        if let Some(why) = secret_reason(&root, &c) {
            notes.push(format!(
                "Left out `{c}`: {why}. Never commit it; add it to .gitignore if it should stay local."
            ));
            continue;
        }
        files.push(c);
    }
    if files.is_empty() {
        let mut e = "there is nothing to commit".to_string();
        if !notes.is_empty() {
            e.push_str(". ");
            e.push_str(&notes.join(" "));
        }
        return Err(e);
    }
    // Paths are relative to the root, so commit from there. Hooks run.
    let sha = crate::git::commit_paths(&root, &files, &message).map_err(|e| {
        format!("the commit did not go through. If a hook failed, fix what it reports and commit again; don't skip hooks.\n{e}")
    })?;
    let stat = git_in(&root, &["show", "--stat", "--format=", "HEAD"]).unwrap_or_default();
    let subject = message.lines().next().unwrap_or("");
    let branch = r.branch.as_deref().unwrap_or("detached HEAD");
    let mut out = format!("Committed {sha} on {branch}: {subject}\n{stat}");
    if !notes.is_empty() {
        out.push_str("\n\n");
        out.push_str(&notes.join("\n"));
    }
    let left = repo(ctx.workspace).map(|r| r.changes.len()).unwrap_or(0);
    if left > 0 {
        out.push_str(&format!(
            "\n\n{left} file(s) still have uncommitted changes."
        ));
    }
    Ok(out)
}

fn push(dir: &Path, r: &Repo) -> Result<String, String> {
    let Some(branch) = r.branch.as_deref() else {
        return Err("HEAD is detached; make a branch before pushing".into());
    };
    if r.on_default() {
        return Err(format!(
            "`{branch}` is the default branch, and Outrein doesn't push it. Ask the user to push it themselves, or work on a branch."
        ));
    }
    let remotes = git_in(dir, &["remote"])?;
    let remote = if remotes.lines().any(|l| l == "origin") {
        "origin".to_string()
    } else {
        match remotes.lines().next() {
            Some(r) => r.to_string(),
            None => return Err("this repository has no remote to push to".into()),
        }
    };
    if r.upstream.is_some() && r.ahead == 0 {
        return Ok(format!(
            "Nothing to push: {branch} is up to date with {remote}."
        ));
    }
    let out = git_in(dir, &["push", "--porcelain", "-u", &remote, branch]).map_err(|e| {
        if e.contains("rejected") || e.contains("non-fast-forward") || e.contains("fetch first") {
            format!(
                "the remote has commits this branch doesn't. Tell the user; don't force push.\n{e}"
            )
        } else {
            e
        }
    })?;
    let summary = out
        .lines()
        .filter(|l| !l.starts_with("To ") && *l != "Done")
        .collect::<Vec<_>>()
        .join("\n");
    Ok(format!("Pushed {branch} to {remote}.\n{summary}")
        .trim_end()
        .to_string())
}

static GH: OnceLock<Option<PathBuf>> = OnceLock::new();

/// The GitHub CLI, looked for on PATH and where Homebrew puts it, since an app
/// opened from the Finder gets a short PATH.
pub fn gh_path() -> Option<PathBuf> {
    GH.get_or_init(|| {
        let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
        dirs.into_iter().map(|d| d.join("gh")).find(|p| p.is_file())
    })
    .clone()
}

fn pull_request(ctx: &Ctx, r: &Repo, args: &Value) -> Result<String, String> {
    let gh = gh_path().ok_or("the GitHub CLI (gh) is not installed")?;
    let Some(branch) = r.branch.as_deref() else {
        return Err("HEAD is detached; make a branch first".into());
    };
    if r.on_default() {
        return Err(format!(
            "`{branch}` is the default branch. A pull request needs work on its own branch."
        ));
    }
    if r.upstream.is_none() || r.ahead > 0 {
        return Err("push the branch with git_push first".into());
    }
    let title = arg(args, "title").ok_or("give the pull request a title")?;
    let title = tidy_message(title, None)?;
    let title = title.lines().next().unwrap_or("").to_string();
    let mut body = arg(args, "body").unwrap_or("").to_string();
    let credit = format!("Opened with Outrein ({}).", ctx.model);
    if !body.contains("Outrein") {
        body.push_str(&format!("\n\n---\n_{credit}_"));
    }
    let base = arg(args, "base")
        .map(safe_ref)
        .transpose()?
        .map(str::to_string)
        .or_else(|| r.default_branch.clone());
    let mut cmd = Command::new(gh);
    cmd.current_dir(ctx.workspace)
        .args([
            "pr", "create", "--draft", "--title", &title, "--body", &body, "--head", branch,
        ])
        .env("GH_PROMPT_DISABLED", "1")
        .env("NO_COLOR", "1");
    if let Some(b) = &base {
        cmd.args(["--base", b]);
    }
    let out = cmd.output().map_err(|e| format!("could not run gh: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let hint = if err.contains("auth login") || err.contains("not logged") {
            " Ask the user to run `gh auth login` in Terminal."
        } else {
            ""
        };
        return Err(format!("gh could not open the pull request: {err}{hint}"));
    }
    let url = stdout
        .lines()
        .rev()
        .find(|l| l.starts_with("http"))
        .unwrap_or(&stdout);
    Ok(format!("Opened a draft pull request: {url}"))
}

// ---------------------------------------------------------------------------
// Shell guardrails

const CHANGES_CONFIG: &str = "it changes git settings";
const CHANGES_REMOTES: &str = "it changes the repository's remotes";

/// What the guardrails say about a shell command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guard {
    pub action: Permission,
    pub reasons: Vec<String>,
}

impl Guard {
    /// True when the command changes which programs git runs, so it needs the
    /// files the sandbox otherwise keeps closed.
    pub fn changes_settings(&self) -> bool {
        self.reasons
            .iter()
            .any(|r| r == CHANGES_CONFIG || r == CHANGES_REMOTES)
    }

    pub fn reason(&self) -> String {
        self.reasons.join("; ")
    }
}

/// Checks a `run_shell` command for git commands that need the person, or
/// that should go through the git tools (`tools_on`). Deny beats Ask.
pub fn shell_check(command: &str, tools_on: bool) -> Option<Guard> {
    let mut deny = Vec::new();
    let mut ask = Vec::new();
    for part in crate::rules::split_command(command) {
        let bare = crate::rules::strip_wrappers(&part);
        let words = shell_words(&bare);
        let Some(i) = words.iter().position(|w| w == "git" || w.ends_with("/git")) else {
            continue;
        };
        if i != 0 {
            continue;
        }
        // Skip git's own options: -C dir, -c key=value, --no-pager and friends.
        let mut rest = &words[1..];
        while let Some(w) = rest.first() {
            if w == "-C" || w == "-c" || w == "--git-dir" || w == "--work-tree" {
                rest = rest.get(2..).unwrap_or(&[]);
            } else if w.starts_with('-') {
                rest = &rest[1..];
            } else {
                break;
            }
        }
        let Some((sub, args)) = rest.split_first() else {
            continue;
        };
        let has = |flag: &str| {
            args.iter()
                .any(|a| a == flag || a.starts_with(&format!("{flag}=")))
        };
        let short = |c: char| {
            args.iter()
                .any(|a| a.starts_with('-') && !a.starts_with("--") && a.contains(c))
        };
        if has("--no-verify") || (sub == "commit" && short('n')) {
            ask.push("it skips the repository's hooks".to_string());
        }
        match sub.as_str() {
            "commit" if tools_on => deny.push(
                "commit with the git_commit tool instead of the shell, so the message, the secrets check and the credit line are handled".into(),
            ),
            "push" => {
                let forced = has("--force")
                    || has("--force-with-lease")
                    || has("--force-if-includes")
                    || short('f')
                    || args.iter().any(|a| a.starts_with('+'));
                let deleting = has("--delete") || short('d') || args.iter().any(|a| a.starts_with(':'));
                let to_main = args.iter().any(|a| {
                    let target = a.trim_start_matches('+').rsplit(':').next().unwrap_or(a);
                    let target = target.trim_start_matches("refs/heads/");
                    is_protected_name(target)
                });
                if (forced || deleting) && to_main {
                    deny.push("force pushing or deleting main or master is never allowed".into());
                } else if forced {
                    ask.push("a force push rewrites history on the remote".into());
                } else if deleting {
                    ask.push("it deletes a branch on the remote".into());
                } else if tools_on {
                    deny.push("push with the git_push tool instead of the shell, and only when the user asks".into());
                }
            }
            "reset" if has("--hard") || has("--merge") || has("--keep") => {
                ask.push("reset --hard throws away uncommitted work".into())
            }
            "clean" if has("--force") || short('f') => {
                ask.push("git clean deletes untracked files".into())
            }
            "branch" if has("-D") || (has("--delete") && has("--force")) || has("--force") || short('f') => {
                ask.push("it force-deletes or moves a branch".into())
            }
            "checkout" if args.iter().any(|a| a == "--" || a == "." || a == "-f" || a == "--force") => {
                ask.push("it throws away changes to files".into())
            }
            "switch" if has("--discard-changes") || has("--force") || short('f') => {
                ask.push("it throws away changes to files".into())
            }
            "restore" if !has("--staged") || has("--worktree") => {
                ask.push("git restore throws away changes to files".into())
            }
            "rebase" | "filter-branch" | "filter-repo" | "replace" => {
                ask.push(format!("git {sub} rewrites history"))
            }
            "stash" if args.first().is_some_and(|a| a == "drop" || a == "clear") => {
                ask.push("it deletes stashed work".into())
            }
            "update-ref" | "reflog" if has("-d") || args.first().is_some_and(|a| a == "expire" || a == "delete") => {
                ask.push("it deletes git history records".into())
            }
            "config" if !(has("--get") || has("--get-all") || has("--list") || short('l') || has("--get-regexp") || args.len() == 1) => {
                ask.push(CHANGES_CONFIG.into())
            }
            "remote" if args.first().is_some_and(|a| a == "add" || a == "remove" || a == "rm" || a == "set-url" || a == "rename") => {
                ask.push(CHANGES_REMOTES.into())
            }
            _ => {}
        }
    }
    dedup(&mut deny);
    dedup(&mut ask);
    if !deny.is_empty() {
        Some(Guard {
            action: Permission::Deny,
            reasons: deny,
        })
    } else if !ask.is_empty() {
        Some(Guard {
            action: Permission::Ask,
            reasons: ask,
        })
    } else {
        None
    }
}

fn dedup(v: &mut Vec<String>) {
    let mut seen = Vec::new();
    v.retain(|s| {
        if seen.contains(s) {
            false
        } else {
            seen.push(s.clone());
            true
        }
    });
}

/// Splits a command into words, honouring quotes. Good enough for flags.
fn shell_words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut any = false;
    for c in s.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                any = true;
            }
            None if c.is_whitespace() => {
                if !cur.is_empty() || any {
                    out.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            None => cur.push(c),
        }
    }
    if !cur.is_empty() || any {
        out.push(cur);
    }
    out
}

// ---------------------------------------------------------------------------
// Working on a branch

/// Per-chat answer to "branch off main?".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BranchChoice {
    Branch,
    Stay,
}

pub fn branch_choice(conn: &Connection, conv: &str) -> AppResult<Option<BranchChoice>> {
    Ok(
        db::get_setting(conn, &format!("{BRANCH_CHOICE_PREFIX}{conv}"))?
            .and_then(|v| serde_json::from_value(Value::String(v)).ok()),
    )
}

pub fn set_branch_choice(conn: &Connection, conv: &str, choice: BranchChoice) -> AppResult<()> {
    let v = match choice {
        BranchChoice::Branch => "branch",
        BranchChoice::Stay => "stay",
    };
    db::set_setting(conn, &format!("{BRANCH_CHOICE_PREFIX}{conv}"), v)
}

/// Tools that change files, so the first one on the default branch asks.
pub const EDIT_TOOLS: &[&str] = &["write_file", "search_replace", COMMIT_TOOL];

/// The branch the agent would make for a chat, such as `outrein/fix-csv`.
pub fn branch_name_for(dir: &Path, title: &str) -> String {
    let base = crate::git::slug(title);
    for n in 1..100 {
        let name = if n == 1 {
            format!("{}{base}", crate::git::BRANCH_PREFIX)
        } else {
            format!("{}{base}-{n}", crate::git::BRANCH_PREFIX)
        };
        if git_in(
            dir,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{name}"),
            ],
        )
        .is_err()
        {
            return name;
        }
    }
    format!(
        "{}{base}-{}",
        crate::git::BRANCH_PREFIX,
        uuid::Uuid::new_v4().simple()
    )
}

/// Switches the checkout to a new branch where it stands. Uncommitted
/// changes come along, as `git switch -c` does.
pub fn start_branch(dir: &Path, name: &str) -> Result<String, String> {
    if name.starts_with('-') || name.contains(char::is_whitespace) {
        return Err(format!("`{name}` is not a branch name"));
    }
    git_in(dir, &["switch", "-c", name])?;
    Ok(name.to_string())
}

/// Whether an edit in this chat should stop for "branch off main?" first.
/// `None` when not: outside a repository, off the default branch, or
/// already answered.
pub fn needs_branch(conn: &Connection, conv: &str, dir: &Path) -> AppResult<Option<Repo>> {
    let settings = load(conn)?;
    if !settings.enabled || settings.on_main == OnMain::Stay {
        return Ok(None);
    }
    if branch_choice(conn, conv)?.is_some() {
        return Ok(None);
    }
    Ok(repo(dir).filter(Repo::on_default))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(dir: &Path, args: &[&str]) -> String {
        git_in(dir, args).unwrap()
    }

    fn settings() -> Settings {
        Settings::default()
    }

    #[test]
    fn tidies_commit_messages() {
        assert_eq!(
            tidy_message(
                "\"fix the csv parser.\"",
                Some("Assisted-by: Outrein (qwen)")
            )
            .unwrap(),
            "Fix the csv parser\n\nAssisted-by: Outrein (qwen)"
        );
        assert_eq!(
            tidy_message("git commit -m 'Add flag'", None).unwrap(),
            "Add flag"
        );
        let long = "Add a very long subject line that keeps going well past the seventy two character limit for subjects";
        let t = tidy_message(long, None).unwrap();
        let subject = t.lines().next().unwrap();
        assert!(subject.chars().count() <= SUBJECT_MAX, "{subject}");
        assert!(t.contains("…"), "{t}");
        assert!(t.contains("subjects"), "{t}");
        assert!(tidy_message("  ", None).is_err());
        // The trailer is added once.
        let once = tidy_message("Fix\n\nAssisted-by: X", Some("Assisted-by: X")).unwrap();
        assert_eq!(once.matches("Assisted-by").count(), 1);
        assert_eq!(
            tidy_message("Fix it\nbecause it broke", None).unwrap(),
            "Fix it\n\nbecause it broke"
        );
    }

    #[test]
    fn spots_secret_files_and_text() {
        for p in [
            ".env",
            "app/.env.local",
            "prod.env",
            "id_rsa",
            "certs/server.pem",
            "x/credentials.json",
            ".npmrc",
        ] {
            assert!(secret_name(p), "{p}");
        }
        for p in [
            ".env.example",
            "src/env.rs",
            "README.md",
            "keys.ts",
            ".env.sample",
        ] {
            assert!(!secret_name(p), "{p}");
        }
        assert!(secret_text("token = ghp_abcdefghijklmnopqrstuvwxyz0123456789").is_some());
        assert!(secret_text("-----BEGIN OPENSSH PRIVATE KEY-----").is_some());
        assert!(secret_text("AKIAABCDEFGHIJKLMNOP").is_some());
        assert!(secret_text("let sk = 1; // skip").is_none());
    }

    #[test]
    fn guards_shell_git() {
        let check = |c: &str| shell_check(c, true).map(|g| g.action);
        assert_eq!(check("git status"), None);
        assert_eq!(check("git diff HEAD~1"), None);
        assert_eq!(check("git commit -m 'x'"), Some(Permission::Deny));
        assert_eq!(shell_check("git commit -m 'x'", false), None);
        assert_eq!(check("git push"), Some(Permission::Deny));
        assert_eq!(shell_check("git push", false), None);
        assert_eq!(
            check("git push --force origin main"),
            Some(Permission::Deny)
        );
        assert_eq!(check("git push origin +main"), Some(Permission::Deny));
        assert_eq!(
            shell_check("git push -f origin feature", false).map(|g| g.action),
            Some(Permission::Ask)
        );
        assert_eq!(check("git reset --hard HEAD~1"), Some(Permission::Ask));
        assert_eq!(check("git reset HEAD file.txt"), None);
        assert_eq!(check("git clean -fdx"), Some(Permission::Ask));
        assert_eq!(check("git clean -n"), None);
        assert_eq!(check("git branch -D old"), Some(Permission::Ask));
        assert_eq!(check("git branch new"), None);
        assert_eq!(check("git checkout -- ."), Some(Permission::Ask));
        assert_eq!(check("git checkout -b feature"), None);
        assert_eq!(check("git restore src/a.rs"), Some(Permission::Ask));
        assert_eq!(check("git restore --staged src/a.rs"), None);
        assert_eq!(check("git rebase -i main"), Some(Permission::Ask));
        assert_eq!(check("git config user.email x@y"), Some(Permission::Ask));
        assert_eq!(check("git config --get user.email"), None);
        assert_eq!(check("git config user.email"), None);
        assert_eq!(check("git stash drop"), Some(Permission::Ask));
        assert_eq!(check("git stash"), None);
        assert_eq!(check("git -C sub reset --hard"), Some(Permission::Ask));
        assert_eq!(check("npm test && git reset --hard"), Some(Permission::Ask));
        assert_eq!(check("sudo git clean -fd"), Some(Permission::Ask));
        assert_eq!(check("echo 'git reset --hard'"), None);
        assert_eq!(
            shell_check("git merge --no-verify x", false).map(|g| g.action),
            Some(Permission::Ask)
        );
        // Deny wins over ask on the same line.
        assert_eq!(
            check("git reset --hard && git push -f origin main"),
            Some(Permission::Deny)
        );
    }

    #[test]
    fn notes_the_branch_in_the_prompt() {
        let Some(dir) = crate::git::tests::repo() else {
            return;
        };
        let note = prompt_note(&dir, true).unwrap();
        assert!(note.contains("on `main`, the default branch"), "{note}");
        assert!(
            note.contains("Committing here needs the user's approval"),
            "{note}"
        );
        assert!(note.contains("git_push"), "{note}");
        std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
        g(&dir, &["switch", "-q", "-c", "outrein/x"]);
        let note = prompt_note(&dir, false).unwrap();
        assert!(note.contains("on branch `outrein/x`"), "{note}");
        assert!(note.contains("1 uncommitted file"), "{note}");
        assert!(!note.contains("git_push"), "{note}");
        let plain = std::env::temp_dir().join(format!("oh-plain-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&plain).unwrap();
        assert!(prompt_note(&plain, true).is_none());
    }

    #[test]
    fn commits_changes_but_never_secrets() {
        let Some(dir) = crate::git::tests::repo() else {
            return;
        };
        g(&dir, &["switch", "-q", "-c", "outrein/work"]);
        std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
        std::fs::write(dir.join(".env"), "TOKEN=1\n").unwrap();
        std::fs::write(
            dir.join("conf.txt"),
            "key ghp_abcdefghijklmnopqrstuvwxyz0123456789\n",
        )
        .unwrap();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/new.rs"), "fn x() {}\n").unwrap();
        let s = settings();
        let ctx = Ctx {
            workspace: &dir,
            model: "qwen4:latest",
            settings: &s,
            staged: vec![],
        };
        let (ok, out) = run(
            &ctx,
            COMMIT_TOOL,
            &json!({"message": "update a and add new.rs."}),
        );
        assert!(ok, "{out}");
        assert!(out.contains("Committed"), "{out}");
        assert!(out.contains("Left out `.env`"), "{out}");
        assert!(out.contains("Left out `conf.txt`"), "{out}");
        let files = g(&dir, &["show", "--name-only", "--format=", "HEAD"]);
        assert!(
            files.contains("a.txt") && files.contains("src/new.rs"),
            "{files}"
        );
        assert!(
            !files.contains(".env") && !files.contains("conf.txt"),
            "{files}"
        );
        let msg = g(&dir, &["log", "-1", "--format=%B"]);
        assert!(msg.starts_with("Update a and add new.rs\n"), "{msg}");
        assert!(msg.contains("Assisted-by: Outrein (qwen4:latest)"), "{msg}");

        // Named paths only; an unchanged one is reported.
        std::fs::write(dir.join("a.txt"), "again\n").unwrap();
        std::fs::write(dir.join("b.txt"), "also\n").unwrap();
        let (ok, out) = run(
            &ctx,
            COMMIT_TOOL,
            &json!({"message": "Change a", "paths": ["a.txt", "nope.txt"]}),
        );
        assert!(ok, "{out}");
        assert!(out.contains("`nope.txt` has no changes"), "{out}");
        let files = g(&dir, &["show", "--name-only", "--format=", "HEAD"]);
        assert_eq!(files.trim(), "a.txt");

        // Only a secret left: nothing to commit.
        let (ok, out) = run(
            &ctx,
            COMMIT_TOOL,
            &json!({"message": "Env", "paths": [".env"]}),
        );
        assert!(!ok && out.contains("nothing to commit"), "{out}");

        // Staged-for-review files wait.
        let ctx2 = Ctx {
            staged: vec!["b.txt".into()],
            ..ctx
        };
        let (ok, out) = run(
            &ctx2,
            COMMIT_TOOL,
            &json!({"message": "B", "paths": ["b.txt"]}),
        );
        assert!(
            !ok && out.contains("Waiting for the user's review"),
            "{out}"
        );
    }

    #[test]
    fn checks_every_file_of_a_new_folder_for_secrets() {
        let Some(dir) = crate::git::tests::repo() else {
            return;
        };
        g(&dir, &["switch", "-q", "-c", "outrein/work"]);
        std::fs::create_dir_all(dir.join("config/deep")).unwrap();
        std::fs::write(dir.join("config/.env"), "TOKEN=1\n").unwrap();
        std::fs::write(
            dir.join("config/deep/keys.txt"),
            "key ghp_abcdefghijklmnopqrstuvwxyz0123456789\n",
        )
        .unwrap();
        std::fs::write(dir.join("config/app.toml"), "port = 1\n").unwrap();
        std::fs::write(dir.join("config/caf\u{e9} [1].txt"), "menu\n").unwrap();
        let s = settings();
        let ctx = Ctx {
            workspace: &dir,
            model: "m",
            settings: &s,
            staged: vec![],
        };
        for args in [
            json!({"message": "Add config", "paths": ["config"]}),
            json!({"message": "Add the rest"}),
        ] {
            let (_, out) = run(&ctx, COMMIT_TOOL, &args);
            assert!(out.contains("Left out `config/.env`"), "{out}");
            assert!(out.contains("Left out `config/deep/keys.txt`"), "{out}");
        }
        let files = g(&dir, &["ls-files", "-z", "config"]);
        assert_eq!(files, "config/app.toml\0config/caf\u{e9} [1].txt\0");
    }

    #[test]
    fn commits_from_a_folder_inside_the_repo() {
        let Some(dir) = crate::git::tests::repo() else {
            return;
        };
        let sub = dir.join("web");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("index.html"), "<p>hi</p>\n").unwrap();
        std::fs::write(dir.join("a.txt"), "outside the workspace\n").unwrap();
        let s = settings();
        let ctx = Ctx {
            workspace: &sub,
            model: "m",
            settings: &s,
            staged: vec![],
        };
        let (ok, out) = run(&ctx, COMMIT_TOOL, &json!({"message": "Add page"}));
        assert!(ok, "{out}");
        let files = g(&dir, &["show", "--name-only", "--format=", "HEAD"]);
        assert_eq!(files.trim(), "web/index.html");
    }

    #[test]
    fn status_diff_and_log_read_the_repo() {
        let Some(dir) = crate::git::tests::repo() else {
            return;
        };
        let s = settings();
        let ctx = Ctx {
            workspace: &dir,
            model: "m",
            settings: &s,
            staged: vec![],
        };
        let (_, status) = run(&ctx, STATUS_TOOL, &json!({}));
        assert!(
            status.contains("On branch main (the default branch)"),
            "{status}"
        );
        assert!(status.contains("No uncommitted changes"), "{status}");
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        std::fs::write(dir.join("c.txt"), "new\n").unwrap();
        let (_, status) = run(&ctx, STATUS_TOOL, &json!({}));
        assert!(
            status.contains(" M a.txt") && status.contains("?? c.txt"),
            "{status}"
        );
        let (ok, diff) = run(&ctx, DIFF_TOOL, &json!({}));
        assert!(
            ok && diff.contains("+two") && diff.contains("c.txt"),
            "{diff}"
        );
        let (ok, d) = run(&ctx, DIFF_TOOL, &json!({"base": "--output=/tmp/x"}));
        assert!(!ok, "{d}");
        let (ok, log) = run(&ctx, LOG_TOOL, &json!({"count": 5}));
        assert!(ok && log.contains("init"), "{log}");
    }

    #[test]
    fn push_refuses_the_default_branch_and_pushes_a_branch() {
        let Some(dir) = crate::git::tests::repo() else {
            return;
        };
        let remote = dir.with_extension("remote.git");
        g(&dir, &["init", "-q", "--bare", remote.to_str().unwrap()]);
        g(&dir, &["remote", "add", "origin", remote.to_str().unwrap()]);
        let s = settings();
        let ctx = Ctx {
            workspace: &dir,
            model: "m",
            settings: &s,
            staged: vec![],
        };
        let (ok, out) = run(&ctx, PUSH_TOOL, &json!({}));
        assert!(!ok && out.contains("default branch"), "{out}");
        g(&dir, &["switch", "-q", "-c", "outrein/feature"]);
        std::fs::write(dir.join("a.txt"), "x\n").unwrap();
        assert!(run(&ctx, COMMIT_TOOL, &json!({"message": "X"})).0);
        let (ok, out) = run(&ctx, PUSH_TOOL, &json!({}));
        assert!(ok, "{out}");
        assert!(out.contains("Pushed outrein/feature"), "{out}");
        let (ok, out) = run(&ctx, PUSH_TOOL, &json!({}));
        assert!(ok && out.contains("Nothing to push"), "{out}");
    }

    #[test]
    fn starts_a_branch_and_names_it_from_the_chat() {
        let Some(dir) = crate::git::tests::repo() else {
            return;
        };
        let name = branch_name_for(&dir, "Fix the CSV parser!");
        assert_eq!(name, "outrein/fix-the-csv-parser");
        std::fs::write(dir.join("a.txt"), "wip\n").unwrap();
        start_branch(&dir, &name).unwrap();
        let r = repo(&dir).unwrap();
        assert_eq!(r.branch.as_deref(), Some(name.as_str()));
        assert!(!r.on_default());
        assert_eq!(r.changes.len(), 1, "uncommitted work comes along");
        assert_eq!(
            branch_name_for(&dir, "Fix the CSV parser!"),
            "outrein/fix-the-csv-parser-2"
        );
        assert!(start_branch(&dir, "--force").is_err());
    }

    #[test]
    fn offers_pr_only_with_gh_and_remote() {
        let names = |d: Vec<Value>| -> Vec<String> {
            d.iter()
                .map(|v| v["function"]["name"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(names(tool_defs(false, true)).len(), 4);
        assert!(!names(tool_defs(true, false)).contains(&PR_TOOL.to_string()));
        assert!(names(tool_defs(true, true)).contains(&PR_TOOL.to_string()));
        assert_eq!(default_permission(STATUS_TOOL), Permission::Allow);
        assert_eq!(default_permission(COMMIT_TOOL), Permission::Ask);
    }
}
