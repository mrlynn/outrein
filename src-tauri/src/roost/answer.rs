//! Passing the person's yes or no to Claude Code or Codex, when they turned
//! that on.
//!
//! Codex repeats its question to whoever joins a thread on its own server
//! (server.rs), so for a thread that Roost started, Roost joins and answers.
//!
//! For Claude Code, a second small plugin runs `outrein answer` when it asks
//! for permission. That program connects to a socket of the running app, says
//! what is asked and waits. Claude Code shows its own question all the while,
//! and takes whichever answer comes first.
//!
//! An answer exists only in memory, on its way from a click in the main window,
//! or from a phone the person lets answer (phone/roost.rs), to the one program
//! that asked. It is never read from a file, and what is
//! asked is never written to one here. When the app is closed, the switch is
//! off or anything is odd, nothing is answered.
//!
//! When the app goes away under a question, for an update or a restart, that
//! program waits a few minutes for it to come back and asks again. The app
//! takes it only when it is still what the session waits with.
//!
//! "Always allow" is the one exception that does write something down: a
//! rule in Claude Code's own settings, never Roost's own enforcement.
//! See docs/roost-always-allow-design.md.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use super::claude::{self, Session};
use super::notes::{line, plain_id};
use super::server;
use super::start::Started;
use super::tools::Tool;
use crate::db;
use crate::error::AppResult;

/// What is longer isn't shown whole, so it is answered in Claude Code.
const MAX_COMMAND: usize = 1_500;
const MAX_LINES: usize = 30;
const MAX_MESSAGE: u64 = 64 * 1024;
const MAX_OPEN: usize = 50;
/// A question can't be answered sooner than it can be read.
const TOO_SOON: i64 = 1_000;

fn setting(tool: Tool) -> &'static str {
    match tool {
        Tool::Claude => "roost_claude_code_answers",
        Tool::Codex => "roost_codex_answers",
    }
}

pub fn is_on(conn: &Connection, tool: Tool) -> AppResult<bool> {
    Ok(db::get_setting(conn, setting(tool))?.as_deref() == Some("on"))
}

pub fn choose(conn: &Connection, tool: Tool, on: bool) -> AppResult<()> {
    if on {
        db::set_setting(conn, setting(tool), "on")
    } else {
        db::delete_setting(conn, setting(tool))
    }
}

/// What the program that waits says to the app. Without a command, it is a
/// request that Roost doesn't answer. It still ends the one before it.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Message {
    session: String,
    #[serde(default)]
    folder: String,
    #[serde(default)]
    command: Option<String>,
    #[serde(default)]
    reason: String,
    /// It would run outside Claude Code's sandbox.
    #[serde(default)]
    outside: bool,
    /// It was asked before, and the app went away.
    #[serde(default)]
    again: bool,
}

/// A command that the person can answer in Roost.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
    pub id: String,
    /// All of it, as it would run.
    pub command: String,
    pub folder: String,
    /// What the assistant says it is for.
    pub reason: String,
    /// It would run outside the sandbox that its assistant is locked in.
    pub outside: bool,
    /// Whether "Always allow" can be offered for it. Always false for Codex:
    /// no such rule exists for it yet (docs/roost-always-allow-design.md).
    pub remember: bool,
}

/// A script of the project's own that only checks it: `test`, `lint:fix`.
fn check_script(name: &str) -> bool {
    let (base, rest) = name.split_once(':').unwrap_or((name, "run"));
    [
        "test",
        "tests",
        "lint",
        "typecheck",
        "type-check",
        "check",
        "format",
        "fmt",
        "build",
    ]
    .contains(&base)
        && [
            "run",
            "unit",
            "integration",
            "e2e",
            "ci",
            "all",
            "check",
            "types",
            "lint",
            "format",
            "fix",
        ]
        .contains(&rest)
}

/// A word after the check itself: a name or path inside the project, or an
/// option that only narrows or shapes the check. Any other option might run
/// or write something else.
fn harmless(word: &str) -> bool {
    const OPTIONS: [&str; 22] = [
        "--",
        "-q",
        "-v",
        "--quiet",
        "--silent",
        "--verbose",
        "--lib",
        "--bins",
        "--tests",
        "--doc",
        "--all",
        "--workspace",
        "--all-targets",
        "--all-features",
        "--release",
        "--locked",
        "--offline",
        "--check",
        "--run",
        "--nocapture",
        "-D",
        "--no-fail-fast",
    ];
    if word.starts_with('-') {
        return OPTIONS.contains(&word);
    }
    word == "./..."
        || (!word.starts_with('/')
            && !word.contains("..")
            && word
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_./:".contains(c)))
}

/// Whether "Always allow" can be offered for this command at all: only for a
/// check that is known here, on its own. So nothing that is joined, quoted,
/// redirected, substituted or has a `*`, which Claude Code would read as
/// "anything". See docs/roost-always-allow-design.md.
pub(super) fn remember_eligible(command: &str) -> bool {
    let words: Vec<&str> = command.split(' ').collect();
    let rest = match words.as_slice() {
        ["npm", "test", rest @ ..] => rest,
        ["npm" | "pnpm" | "yarn" | "bun", "run", script, rest @ ..] if check_script(script) => rest,
        ["pnpm" | "yarn", script, rest @ ..] if check_script(script) => rest,
        [
            "cargo",
            "test" | "check" | "clippy" | "fmt" | "build",
            rest @ ..,
        ] => rest,
        ["go", "test" | "vet" | "build", rest @ ..] => rest,
        ["ruff", "check" | "format", rest @ ..] => rest,
        ["pytest" | "mypy", rest @ ..] => rest,
        // Every word after it is another thing to make.
        ["make", target] if check_script(target) => &[],
        _ => return false,
    };
    whole(command) && rest.iter().all(|w| !w.is_empty() && harmless(w))
}

/// Whether everything in it can be seen on the screen.
pub(super) fn whole(command: &str) -> bool {
    let plain = |c: char| match c {
        ' ' | '\n' | '\t' => true,
        // Blank, or changing how the rest is shown.
        '\u{ad}'
        | '\u{34f}'
        | '\u{61c}'
        | '\u{115f}'
        | '\u{1160}'
        | '\u{17b4}'
        | '\u{17b5}'
        | '\u{180b}'..='\u{180f}'
        | '\u{200b}'..='\u{200f}'
        | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}'
        | '\u{2800}'
        | '\u{3164}'
        | '\u{fe00}'..='\u{fe0f}'
        | '\u{feff}'
        | '\u{ffa0}'
        | '\u{fff0}'..='\u{fffb}'
        | '\u{e0000}'..='\u{e0fff}' => false,
        c => !c.is_control() && !c.is_whitespace(),
    };
    !command.trim().is_empty()
        && command.chars().count() <= MAX_COMMAND
        && command.lines().count() <= MAX_LINES
        && command.chars().all(plain)
}

/// What a hook's input asks, to send to the app.
fn message(input: &Value) -> Option<Message> {
    if input["hook_event_name"] != "PermissionRequest" {
        return None;
    }
    let what = &input["tool_input"];
    // Said above the buttons. Anything but a plain yes or no isn't understood.
    let outside = match &what["dangerouslyDisableSandbox"] {
        Value::Null => Some(false),
        Value::Bool(b) => Some(*b),
        _ => None,
    };
    // Anything else there would go unsaid.
    let known = outside.is_some()
        && what.as_object().is_some_and(|o| {
            o.keys().all(|k| {
                [
                    "command",
                    "description",
                    "timeout",
                    "run_in_background",
                    "dangerouslyDisableSandbox",
                ]
                .contains(&k.as_str())
            })
        });
    let command = what["command"]
        .as_str()
        .filter(|c| input["tool_name"] == "Bash" && known && whole(c));
    Some(Message {
        session: input["session_id"].as_str()?.into(),
        folder: input["cwd"].as_str().unwrap_or_default().into(),
        command: command.map(Into::into),
        reason: line(what["description"].as_str().unwrap_or_default(), 200),
        outside: outside.unwrap_or_default(),
        again: false,
    })
}

/// What Claude Code takes as an answer.
fn decision(yes: bool) -> Value {
    let decision = if yes {
        json!({ "behavior": "allow" })
    } else {
        json!({ "behavior": "deny", "message": "The person said no to this in Outrein." })
    };
    json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } })
}

// ---- What is open ----

/// A yes or a no, and where to say that it arrived.
type Said = (bool, oneshot::Sender<()>);

struct Open {
    ask: Option<Ask>,
    session: String,
    at: i64,
    to: Way,
}

enum Way {
    /// To Claude Code's program. Dropped, it ends that without an answer.
    Program(oneshot::Sender<Said>),
    /// To Codex's server, for the question with this key.
    Codex(String),
}

impl Open {
    fn tool(&self) -> Tool {
        match self.to {
            Way::Program(_) => Tool::Claude,
            Way::Codex(_) => Tool::Codex,
        }
    }
}

static OPEN: Mutex<Option<HashMap<String, Open>>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut HashMap<String, Open>) -> T) -> T {
    f(OPEN.lock().unwrap().get_or_insert_with(HashMap::new))
}

/// Keeps a question. A session stands still for one at a time, so the one
/// before it was answered over there, or is further down the line.
fn open(m: Message, now: i64) -> Option<(String, oneshot::Receiver<Said>)> {
    if !plain_id(&m.session) {
        return None;
    }
    let (to, answer) = oneshot::channel();
    let id = uuid::Uuid::new_v4().to_string();
    // It came over a socket, so it is looked at again.
    let ask = m.command.filter(|c| whole(c)).map(|command| {
        // A rule for a command outside the sandbox would let it leave unasked.
        let remember = !m.outside && remember_eligible(&command);
        Ask {
            id: id.clone(),
            command,
            folder: line(&m.folder, 400),
            reason: line(&m.reason, 200),
            outside: m.outside,
            remember,
        }
    });
    with(|all| {
        all.retain(|_, o| o.session != m.session);
        if all.len() >= MAX_OPEN {
            return None;
        }
        all.insert(
            id.clone(),
            Open {
                ask,
                session: m.session,
                at: now,
                to: Way::Program(to),
            },
        );
        Some((id, answer))
    })
}

/// The command a session asks about, when it can be answered here.
pub fn of(session: &str) -> Option<Ask> {
    with(|all| all.values().find(|o| o.session == session)?.ask.clone())
}

/// The command a still-open request of Claude Code's asks about, with its
/// folder. `None` once it is answered, gone, or was Codex's.
pub fn open_ask(id: &str) -> Option<Ask> {
    with(|all| {
        let o = all.get(id)?;
        matches!(o.to, Way::Program(_)).then(|| o.ask.clone())?
    })
}

/// Lets go of every question of a tool, unanswered.
pub fn clear(tool: Tool) {
    with(|all| all.retain(|_, o| o.tool() != tool));
}

/// The threads that wait for a permission and that Roost started, the only ones
/// it answers.
pub fn codex_waits<'a>(list: &'a [Session], ours: &'a [Started]) -> impl Iterator<Item = &'a str> {
    list.iter()
        .filter(|s| claude::wants_permission(s))
        .map(|s| s.session_id.as_str())
        .filter(|id| ours.iter().any(|o| o.codex() == Some(id)))
}

/// Keeps what a thread of Codex's asks now. The same question keeps its id.
pub fn codex_asks(session: &str, pending: Option<server::Pending>, now: i64) {
    with(|all| {
        let same = |o: &Open| matches!((&o.to, &pending), (Way::Codex(k), Some(p)) if *k == p.key);
        all.retain(|_, o| o.session != session || same(o));
        let Some(p) = pending.as_ref() else { return };
        if all.len() >= MAX_OPEN || all.values().any(|o| o.session == session) {
            return;
        }
        let id = uuid::Uuid::new_v4().to_string();
        let ask = p.command.clone().map(|c| Ask {
            id: id.clone(),
            command: c.command,
            folder: line(&c.folder, 400),
            reason: line(&c.reason, 200),
            outside: true,
            remember: false,
        });
        all.insert(
            id,
            Open {
                ask,
                session: session.into(),
                at: now,
                to: Way::Codex(p.key.clone()),
            },
        );
    });
}

/// Lets go of questions of threads that don't stand still for one.
pub fn codex_settle(list: &[Session]) {
    with(|all| {
        all.retain(|_, o| {
            o.tool() != Tool::Codex
                || list
                    .iter()
                    .any(|s| s.session_id == o.session && claude::wants_permission(s))
        });
    });
}

/// Lets go of questions that Claude Code no longer asks. A list asked for
/// before the question came says nothing about it.
pub(super) fn settle(list: &[Session], asked: i64) {
    with(|all| {
        all.retain(|_, o| {
            o.tool() != Tool::Claude
                || o.at >= asked - claude::SETTLES
                || list
                    .iter()
                    .any(|s| s.session_id == o.session && claude::wants_permission(s))
        });
    });
}

/// What [`answer`] says when nothing was passed on.
pub const GONE: &str = "That was already answered, or isn't asked any more.";
pub const JUST_CAME: &str = "That question only just came. Read it, then answer.";

/// Passes one answer to the question `id`, if it is still asked. The tool and
/// the session it was for come back.
pub async fn answer(id: &str, yes: bool) -> Result<(Tool, String), String> {
    let now = chrono::Utc::now().timestamp_millis();
    if let Some((session, key)) = codex_key(id, now)? {
        let mut codex = server::connect().await?.ok_or(GONE)?;
        return if codex.answer(&session, &key, yes).await? {
            Ok((Tool::Codex, session))
        } else {
            Err(GONE.into())
        };
    }
    let list = claude::sessions().await?;
    let session = pass(id, yes, &list, chrono::Utc::now().timestamp_millis()).await?;
    Ok((Tool::Claude, session))
}

/// Takes a question of Codex's that can be answered now: its thread and key.
/// `None` when it isn't Codex's. Taken, it can't be answered a second time.
fn codex_key(id: &str, now: i64) -> Result<Option<(String, String)>, String> {
    with(|all| {
        let o = all.get(id).ok_or(GONE)?;
        let taken = match &o.to {
            Way::Program(_) => return Ok(None),
            Way::Codex(_) if o.ask.is_none() => return Err(GONE.into()),
            Way::Codex(_) if now - o.at < TOO_SOON => return Err(JUST_CAME.into()),
            Way::Codex(key) => (o.session.clone(), key.clone()),
        };
        all.remove(id);
        Ok(Some(taken))
    })
}

async fn pass(id: &str, yes: bool, list: &[Session], now: i64) -> Result<String, String> {
    let taken = with(|all| {
        let o = all.get(id).ok_or(GONE)?;
        if o.ask.is_none() {
            return Err(GONE);
        }
        if now - o.at < TOO_SOON {
            return Err(JUST_CAME);
        }
        let o = all.remove(id).ok_or(GONE)?;
        let waits = list
            .iter()
            .any(|s| s.session_id == o.session && claude::wants_permission(s));
        if waits { Ok(o) } else { Err(GONE) }
    })?;
    let Way::Program(to) = taken.to else {
        return Err(GONE.into());
    };
    let (arrived, heard) = oneshot::channel();
    to.send((yes, arrived)).map_err(|_| GONE)?;
    match tokio::time::timeout(std::time::Duration::from_secs(3), heard).await {
        Ok(Ok(())) => Ok(taken.session),
        _ => Err("Outrein can't tell whether the answer arrived. Look in Claude Code.".into()),
    }
}

// ---- Remembering a rule ----
//
// docs/roost-always-allow-design.md settles who keeps the rule, what it
// covers, where it holds, what it never covers, how it is undone and what
// Roost stores. The short version: the rule's real, enforced copy is an
// entry Roost adds to Claude Code's own `permissions.allow`, in the main
// checkout's `.claude/settings.local.json`, which Claude Code also reads for
// every git worktree copy a card runs in. Roost's database keeps only a pointer to it,
// for the Connections list.

/// Where a remembered rule holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Project,
    /// Not offered any more, but one made earlier holds until it is removed.
    Everywhere,
}

impl Scope {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "project" => Some(Scope::Project),
            "everywhere" => Some(Scope::Everywhere),
            _ => None,
        }
    }
}

/// A rule Roost added to Claude Code's own settings, for the Connections
/// list. Removing it removes that settings entry too, not just this row.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Remembered {
    pub id: String,
    pub command: String,
    pub scope: Scope,
    /// The project's folder; empty for `Everywhere`.
    pub project: String,
    pub at: i64,
}

/// The main checkout a folder belongs to: itself, unless it is a git
/// worktree copy, whose own folder a card's copy is removed along with.
fn project_root(folder: &str) -> Option<PathBuf> {
    let info = crate::git::info(Path::new(folder));
    info.main_root.or(info.root).map(PathBuf::from)
}

/// Claude Code's settings for the project on this computer. Not
/// `settings.json`: a card's copy reads only its own one of those.
fn settings_path(folder: &str) -> Result<PathBuf, String> {
    let root = project_root(folder).ok_or("This isn't a project Outrein can find on disk.")?;
    Ok(root.join(".claude").join("settings.local.json"))
}

fn write_atomic(path: &Path, json: &Value) -> Result<(), String> {
    let dir = path.parent().ok_or("that has no folder")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let name = path
        .file_name()
        .ok_or("that has no file")?
        .to_string_lossy();
    let tmp = path.with_file_name(format!("{name}.tmp"));
    let text = serde_json::to_string_pretty(json).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn rule_of(command: &str) -> String {
    format!("Bash({command})")
}

/// Adds `command` to `path`'s `permissions.allow`, keeping everything else
/// in the file as it was. The file, and its `.claude` folder, are made when
/// neither exists yet.
fn add_rule(path: &Path, command: &str) -> Result<(), String> {
    let mut json: Value = match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| format!("{} isn't valid JSON: {e}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(e.to_string()),
    };
    let obj = json
        .as_object_mut()
        .ok_or_else(|| format!("{} isn't a JSON object", path.display()))?;
    let perms = obj.entry("permissions").or_insert_with(|| json!({}));
    let perms = perms
        .as_object_mut()
        .ok_or("permissions isn't an object".to_string())?;
    let allow = perms.entry("allow").or_insert_with(|| json!([]));
    let allow = allow
        .as_array_mut()
        .ok_or("permissions.allow isn't a list".to_string())?;
    let rule = rule_of(command);
    if !allow.iter().any(|v| v.as_str() == Some(rule.as_str())) {
        allow.push(Value::String(rule));
    }
    write_atomic(path, &json)
}

/// Takes `command` out of `path`'s `permissions.allow`. Fails when the rule
/// may still be there, so that the list keeps showing it.
fn remove_rule(path: &Path, command: &str) -> Result<(), String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    let mut json: Value =
        serde_json::from_str(&text).map_err(|e| format!("it isn't valid JSON: {e}"))?;
    let rule = rule_of(command);
    let Some(allow) = json
        .pointer_mut("/permissions/allow")
        .and_then(Value::as_array_mut)
    else {
        return Ok(());
    };
    let before = allow.len();
    allow.retain(|v| v.as_str() != Some(rule.as_str()));
    if allow.len() == before {
        return Ok(());
    }
    write_atomic(path, &json)
}

/// Keeps a project's own settings file out of its commits, as Claude Code
/// does when it makes that file itself.
fn keep_out_of_git(path: &Path) {
    let Some(root) = path.parent().and_then(Path::parent) else {
        return;
    };
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
    };
    const FILE: &str = ".claude/settings.local.json";
    // 1 means "not ignored"; anything else is ignored already, or an error.
    if !git(&["check-ignore", "-q", FILE]).is_ok_and(|o| o.status.code() == Some(1)) {
        return;
    }
    let Ok(out) = git(&["rev-parse", "--git-path", "info/exclude"]) else {
        return;
    };
    let exclude = root.join(String::from_utf8_lossy(&out.stdout).trim());
    if !out.status.success() {
        return;
    }
    let mut text = std::fs::read_to_string(&exclude).unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!("/{FILE}\n"));
    if let Some(dir) = exclude.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&exclude, text);
}

/// Adds a rule for `command` to Claude Code's own settings, and a pointer to
/// it in Roost's database for the Connections list. Refuses anything
/// [`remember_eligible`] wouldn't offer, even if asked for directly.
pub fn remember(
    conn: &Connection,
    folder: &str,
    command: &str,
    now: i64,
) -> Result<Remembered, String> {
    if !remember_eligible(command) {
        return Err("That command can't be remembered.".into());
    }
    let path = settings_path(folder)?;
    let project = path
        .parent()
        .and_then(Path::parent)
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    // The same rule, clicked again, keeps one pointer, not a second one.
    use rusqlite::OptionalExtension;
    let existing: Option<String> = conn
        .query_row(
            "SELECT id FROM roost_always_allow WHERE path = ?1 AND command = ?2",
            params![path.to_string_lossy(), command],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some(id) = existing {
        add_rule(&path, command)?;
        return Ok(Remembered {
            id,
            command: command.into(),
            scope: Scope::Project,
            project,
            at: now,
        });
    }
    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO roost_always_allow (id, command, scope, project, path, at)
         VALUES (?1, ?2, 'project', ?3, ?4, ?5)",
        params![id, command, project, path.to_string_lossy(), now],
    )
    .map_err(|e| e.to_string())?;
    // Listed first, so that a rule in force is never missing from the list.
    if let Err(e) = add_rule(&path, command) {
        let _ = conn.execute("DELETE FROM roost_always_allow WHERE id = ?1", params![id]);
        return Err(e);
    }
    keep_out_of_git(&path);
    Ok(Remembered {
        id,
        command: command.into(),
        scope: Scope::Project,
        project,
        at: now,
    })
}

/// Every rule Roost has added, newest first.
pub fn remembered(conn: &Connection) -> AppResult<Vec<Remembered>> {
    let mut stmt = conn.prepare(
        "SELECT id, command, scope, project, at FROM roost_always_allow ORDER BY at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        let scope: String = r.get(2)?;
        Ok(Remembered {
            id: r.get(0)?,
            command: r.get(1)?,
            scope: Scope::parse(&scope).unwrap_or(Scope::Project),
            project: r.get(3)?,
            at: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Removes a rule: from Claude Code's own settings first, then its pointer.
/// A rule that another program already removed is still forgotten here. One
/// that can't be taken out stays on the list, because it is still in force.
pub fn forget(conn: &Connection, id: &str) -> AppResult<()> {
    use rusqlite::OptionalExtension;
    let found: Option<(String, String)> = conn
        .query_row(
            "SELECT command, path FROM roost_always_allow WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((command, path)) = found {
        remove_rule(Path::new(&path), &command).map_err(|e| {
            crate::error::AppError::Other(format!(
                "Not removed, so Claude Code may still run this without asking. Outrein couldn't change {path}: {e}"
            ))
        })?;
    }
    conn.execute("DELETE FROM roost_always_allow WHERE id = ?1", params![id])?;
    Ok(())
}

// ---- Between the two programs ----

#[cfg(unix)]
mod wire {
    use std::io::{BufRead, Read, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    use tokio::net::{UnixListener, UnixStream};

    use super::super::notes::waits_with;
    use super::{MAX_MESSAGE, Message, decision, message, open, with};

    /// How long a question waits for the app to come back. A build of it from
    /// source takes a few minutes.
    const BACK: Duration = Duration::from_secs(5 * 60);
    /// Tells the program that its question is over here, so that it ends. When
    /// the app itself ends, there is no word.
    const OVER: &[u8] = b"over\n";

    static LISTENS: Mutex<Option<tokio::task::JoinHandle<()>>> = Mutex::new(None);

    /// Short, because a socket's path may have only about 100 letters.
    fn place(data_dir: &Path) -> PathBuf {
        data_dir.join("roost").join("ask").join("s")
    }

    /// Whether another Outrein listens here. One that just ended may still seem
    /// to for a few milliseconds: a program that was being started right then
    /// holds a copy of its socket. So one look isn't enough.
    fn taken(at: &Path) -> bool {
        (0..10).all(|n| {
            if n > 0 {
                std::thread::sleep(Duration::from_millis(20));
            }
            std::os::unix::net::UnixStream::connect(at).is_ok()
        })
    }

    pub fn start(data_dir: &Path) -> std::io::Result<()> {
        let mut listens = LISTENS.lock().unwrap();
        if listens.as_ref().is_some_and(|l| !l.is_finished()) {
            return Ok(());
        }
        let at = place(data_dir);
        let dir = at.parent().expect("has a folder");
        std::fs::create_dir_all(dir)?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        if taken(&at) {
            return Err(std::io::Error::other("another Outrein is open"));
        }
        let _ = std::fs::remove_file(&at);
        let listener = UnixListener::bind(&at)?;
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o600))?;
        let data_dir = data_dir.to_path_buf();
        *listens = Some(tokio::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => {
                        tokio::spawn(hear(stream, data_dir.clone()));
                    }
                    Err(_) => tokio::time::sleep(Duration::from_secs(1)).await,
                }
            }
        }));
        Ok(())
    }

    pub fn stop(data_dir: &Path) {
        if let Some(l) = LISTENS.lock().unwrap().take() {
            l.abort();
            let _ = std::fs::remove_file(place(data_dir));
        }
        super::clear(super::Tool::Claude);
    }

    /// Whether a question that comes back is still the one its session waits
    /// with. A newer one may have come while the app was away.
    fn still(data_dir: &Path, m: &Message) -> bool {
        let newer = with(|all| all.values().any(|o| o.session == m.session));
        let command = m.command.as_deref();
        !newer && command.is_some_and(|c| waits_with(data_dir, &m.session, c))
    }

    async fn hear(mut stream: UnixStream, data_dir: PathBuf) {
        // SAFETY: it only asks who runs this.
        let me = unsafe { libc::geteuid() };
        if stream.peer_cred().map_or(true, |c| c.uid() != me) {
            return;
        }
        let (from, mut to) = stream.split();
        let mut from = BufReader::new(from.take(MAX_MESSAGE));
        let mut text = String::new();
        let read = from.read_line(&mut text);
        if !matches!(
            tokio::time::timeout(Duration::from_secs(5), read).await,
            Ok(Ok(_))
        ) {
            return;
        }
        let opened = serde_json::from_str::<Message>(&text)
            .ok()
            .filter(|m| !m.again || still(&data_dir, m))
            .and_then(|m| open(m, chrono::Utc::now().timestamp_millis()));
        let Some((id, answer)) = opened else {
            let _ = to.write_all(OVER).await;
            return;
        };
        let mut rest = [0u8; 1];
        tokio::select! {
            said = answer => {
                if let Ok((yes, arrived)) = said {
                    let word: &[u8] = if yes { b"allow\n" } else { b"deny\n" };
                    // It closes its end once it has passed the answer on.
                    if to.write_all(word).await.is_ok() && matches!(from.read(&mut rest).await, Ok(0)) {
                        let _ = arrived.send(());
                    }
                } else {
                    let _ = to.write_all(OVER).await;
                }
            }
            _ = from.read(&mut rest) => {}
        }
        with(|all| all.remove(&id));
    }

    /// Asks the app and waits, for as long as it takes.
    pub fn wait(data_dir: &Path, input: impl Read, mut out: impl Write) {
        let mut text = Vec::new();
        // A big edit can be in the input.
        if input.take(32 * 1024 * 1024).read_to_end(&mut text).is_err() {
            return;
        }
        let Some(mut m) = serde_json::from_slice(&text)
            .ok()
            .as_ref()
            .and_then(message)
        else {
            return;
        };
        let mut lost: Option<Instant> = None;
        loop {
            let Ok(mut app) = std::os::unix::net::UnixStream::connect(place(data_dir)) else {
                // One that was never there isn't waited for.
                if lost.is_none_or(|at| at.elapsed() > BACK) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(500));
                continue;
            };
            let said = serde_json::to_string(&m).expect("plain text");
            let mut word = String::new();
            let heard = app
                .write_all(format!("{said}\n").as_bytes())
                .and_then(|()| std::io::BufReader::new((&app).take(16)).read_line(&mut word));
            let yes = match word.as_str() {
                "allow\n" => true,
                "deny\n" => false,
                // It ended without a word, so the app is gone and not the question.
                "" if m.command.is_some() => {
                    drop(heard);
                    m.again = true;
                    lost = Some(Instant::now());
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                }
                _ => return,
            };
            // Closing it, once this is passed on, tells the app that it arrived.
            let _ = writeln!(out, "{}", decision(yes)).and_then(|()| out.flush());
            return;
        }
    }
}

#[cfg(unix)]
pub use wire::{start, stop, wait};

#[cfg(not(unix))]
pub fn start(_: &std::path::Path) -> std::io::Result<()> {
    Err(std::io::Error::other("only on a Mac"))
}
#[cfg(not(unix))]
pub fn stop(_: &std::path::Path) {
    clear(Tool::Claude);
}
#[cfg(not(unix))]
pub fn wait(_: &std::path::Path, _: impl std::io::Read, _: impl std::io::Write) {}

/// Asks like a session of Claude Code's that waits, and hears the answer.
#[cfg(test)]
pub fn pretend(session: &str, command: &str) -> tokio::task::JoinHandle<Option<bool>> {
    let message = Message {
        session: session.into(),
        command: Some(command.into()),
        ..Message::default()
    };
    let (_, answer) = open(message, chrono::Utc::now().timestamp_millis() - TOO_SOON).unwrap();
    tokio::spawn(async move {
        let (yes, arrived) = answer.await.ok()?;
        let _ = arrived.send(());
        Some(yes)
    })
}

#[cfg(all(test, unix))]
pub(crate) mod tests {
    use std::path::Path;

    use super::super::notes::tests::Temp;
    use super::*;

    /// What is open is shared, so these take turns.
    pub(crate) static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// A Mac's own folder for such files is too deep for a socket.
    fn short() -> Temp {
        let id = uuid::Uuid::new_v4().to_string();
        Temp(format!("/tmp/outrein-{}", &id[..8]).into())
    }

    fn hook(session: &str, tool: &str, input: Value) -> String {
        json!({ "hook_event_name": "PermissionRequest", "session_id": session, "cwd": "/g/garden",
            "tool_name": tool, "tool_input": input, "transcript_path": "/t" })
        .to_string()
    }

    fn bash(session: &str, command: &str) -> String {
        let input = json!({ "command": command, "description": "Lists\nthings" });
        hook(session, "Bash", input)
    }

    fn listed(session: &str, status: &str, waiting_for: &str) -> Vec<Session> {
        let text = json!([{ "sessionId": session, "status": status, "waitingFor": waiting_for }]);
        claude::parse(&text.to_string()).unwrap()
    }

    fn waits(session: &str) -> Vec<Session> {
        listed(session, "waiting", "permission prompt")
    }

    /// The program that Claude Code runs, and what it prints.
    fn program(dir: &Path, input: String) -> tokio::task::JoinHandle<String> {
        let dir = dir.to_path_buf();
        tokio::task::spawn_blocking(move || {
            let mut out = Vec::new();
            wait(&dir, input.as_bytes(), &mut out);
            String::from_utf8(out).unwrap()
        })
    }

    fn codex(key: &str) -> Option<server::Pending> {
        Some(server::Pending::test(key, "git push"))
    }

    #[test]
    fn only_threads_that_roost_started_and_that_wait_are_looked_at() {
        let conn = db::open_in_memory().unwrap();
        for (session, tool) in [
            ("ours", "codex"),
            ("busy", "codex"),
            ("claudes", "claude-code"),
        ] {
            let sql = "INSERT INTO board_starts (folder, card, job, session, branch, at, tool)
                       VALUES (?1, 'roost-1', 'build', ?1, 'b', 1, ?2)";
            conn.execute(sql, [session, tool]).unwrap();
        }
        let ours = super::super::start::all(&conn).unwrap();
        let mut list = waits("the person's");
        list.extend(waits("ours"));
        list.extend(waits("claudes"));
        list.extend(listed("busy", "busy", ""));
        assert_eq!(codex_waits(&list, &ours).collect::<Vec<_>>(), ["ours"]);
    }

    #[tokio::test]
    async fn a_question_of_codexs_is_taken_once_and_only_while_it_is_asked() {
        let _turn = TURN.lock().await;
        clear(Tool::Codex);
        codex_asks("c", codex("1"), 10_000);
        let ask = of("c").unwrap();
        assert!(ask.outside);
        assert_eq!(
            (ask.command.as_str(), ask.folder.as_str()),
            ("git push", "/copy")
        );
        // Seen again it is the same one, and another one starts anew.
        codex_asks("c", codex("1"), 13_000);
        assert_eq!(of("c").unwrap(), ask);
        assert_eq!(codex_key(&ask.id, 10_999).unwrap_err(), JUST_CAME);
        codex_asks("c", codex("2"), 20_000);
        assert_eq!(codex_key(&ask.id, 30_000).unwrap_err(), GONE);
        let id = of("c").unwrap().id;
        assert_eq!(codex_key(&id, 20_500).unwrap_err(), JUST_CAME);
        assert_eq!(
            codex_key(&id, 21_000).unwrap().unwrap(),
            ("c".into(), "2".into())
        );
        assert_eq!(codex_key(&id, 21_000).unwrap_err(), GONE);

        codex_asks("c", codex("3"), 30_000);
        codex_settle(&waits("c"));
        assert!(of("c").is_some());
        // Claude Code's list says nothing about it.
        settle(&[], i64::MAX);
        clear(Tool::Claude);
        assert!(of("c").is_some());
        codex_settle(&listed("c", "busy", ""));
        assert!(of("c").is_none());
        codex_asks("c", codex("4"), 30_000);
        codex_asks("c", None, 31_000);
        assert!(of("c").is_none());
        codex_asks("c", codex("5"), 30_000);
        clear(Tool::Codex);
        assert!(of("c").is_none());
    }

    async fn until(done: impl Fn() -> bool) {
        for _ in 0..200 {
            if done() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("it never came");
    }

    fn now() -> i64 {
        chrono::Utc::now().timestamp_millis()
    }

    /// Long enough to have read it.
    fn later() -> i64 {
        now() + TOO_SOON
    }

    #[tokio::test]
    async fn a_yes_or_a_no_reaches_the_one_that_asked_and_only_once() {
        let _turn = TURN.lock().await;
        let t = short();
        start(&t.0).unwrap();
        let first = program(&t.0, bash("s1", "ls -la"));
        let second = program(&t.0, bash("s2", "rm notes"));
        until(|| of("s1").is_some() && of("s2").is_some()).await;
        let (one, two) = (of("s1").unwrap(), of("s2").unwrap());
        assert_eq!(
            (
                one.command.as_str(),
                one.folder.as_str(),
                one.reason.as_str()
            ),
            ("ls -la", "/g/garden", "Lists things")
        );
        assert_eq!(
            pass(&one.id, true, &waits("s1"), later()).await.unwrap(),
            "s1"
        );
        let said: Value = serde_json::from_str(&first.await.unwrap()).unwrap();
        // Only a yes: no changed command, and no rule for the next time.
        assert_eq!(
            said,
            json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest",
                "decision": { "behavior": "allow" } } })
        );
        assert!(!second.is_finished() && of("s1").is_none());
        assert!(pass(&one.id, true, &waits("s1"), later()).await.is_err());
        pass(&two.id, false, &waits("s2"), later()).await.unwrap();
        assert!(second.await.unwrap().contains(r#""behavior":"deny""#));
        stop(&t.0);
    }

    #[tokio::test]
    async fn a_question_that_was_answered_over_there_takes_no_answer() {
        let _turn = TURN.lock().await;
        let t = short();
        start(&t.0).unwrap();
        // It works again, asks something else, or is closed.
        for list in [
            listed("s", "busy", ""),
            listed("s", "waiting", "input needed"),
            vec![],
        ] {
            let p = program(&t.0, bash("s", "ls"));
            until(|| of("s").is_some()).await;
            let id = of("s").unwrap().id;
            assert!(pass(&id, true, &list, later()).await.is_err());
            assert_eq!(p.await.unwrap(), "");
        }
        // The list finds out by itself too, but not one from before.
        let p = program(&t.0, bash("s", "ls"));
        until(|| of("s").is_some()).await;
        settle(&[], now() - 60_000);
        assert!(of("s").is_some());
        settle(&waits("s"), now() + 60_000);
        assert!(of("s").is_some());
        settle(&listed("s", "busy", ""), now() + 60_000);
        assert!(of("s").is_none());
        assert_eq!(p.await.unwrap(), "");
        stop(&t.0);
    }

    #[tokio::test]
    async fn a_new_question_ends_the_one_before_it() {
        let _turn = TURN.lock().await;
        let t = short();
        start(&t.0).unwrap();
        let old = program(&t.0, bash("s", "ls"));
        until(|| of("s").is_some()).await;
        let id = of("s").unwrap().id;
        let new = program(&t.0, bash("s", "rm -rf seeds"));
        assert_eq!(old.await.unwrap(), "");
        until(|| of("s").is_some()).await;
        assert!(pass(&id, true, &waits("s"), later()).await.is_err());
        assert_eq!(of("s").unwrap().command, "rm -rf seeds");
        // One that Roost doesn't answer does too.
        let edit = program(&t.0, hook("s", "Edit", json!({ "file_path": "/g/a" })));
        assert_eq!(new.await.unwrap(), "");
        until(|| with(|all| all.len() == 1)).await;
        assert!(of("s").is_none());
        let id = with(|all| all.keys().next().unwrap().clone());
        assert!(pass(&id, true, &waits("s"), later()).await.is_err());
        stop(&t.0);
        assert_eq!(edit.await.unwrap(), "");
    }

    #[tokio::test]
    async fn nothing_is_answered_at_once_or_after_it_is_turned_off() {
        let _turn = TURN.lock().await;
        let t = short();
        // The app is closed, or the switch is off.
        assert_eq!(program(&t.0, bash("s", "ls")).await.unwrap(), "");
        start(&t.0).unwrap();
        let p = program(&t.0, bash("s", "ls"));
        until(|| of("s").is_some()).await;
        let id = of("s").unwrap().id;
        assert!(pass(&id, true, &waits("s"), now()).await.is_err());
        // It still waits for a real one.
        assert!(!p.is_finished() && of("s").is_some());
        stop(&t.0);
        assert!(of("s").is_none());
        assert_eq!(p.await.unwrap(), "");
        assert_eq!(program(&t.0, bash("s", "ls")).await.unwrap(), "");
    }

    /// An app that hears one question and ends without a word.
    async fn dies_under(dir: &std::path::Path, asks: String) -> tokio::task::JoinHandle<String> {
        let at = dir.join("roost/ask/s");
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        let _ = std::fs::remove_file(&at);
        let app = tokio::net::UnixListener::bind(&at).unwrap();
        let p = program(dir, asks);
        let (mut stream, _) = app.accept().await.unwrap();
        let mut some = [0u8; 8];
        tokio::io::AsyncReadExt::read(&mut stream, &mut some)
            .await
            .unwrap();
        p
    }

    fn noted(dir: &std::path::Path, asks: &str) {
        super::super::notes::take(dir, "claude-code", None, asks.as_bytes());
    }

    #[tokio::test]
    async fn a_question_comes_back_after_the_app_was_started_again() {
        let _turn = TURN.lock().await;
        let t = short();
        noted(&t.0, &bash("s", "ls -la"));
        let p = dies_under(&t.0, bash("s", "ls -la")).await;
        start(&t.0).unwrap();
        until(|| of("s").is_some()).await;
        let ask = of("s").unwrap();
        assert_eq!(ask.command, "ls -la");
        // It has to be read again, and its session still has to wait.
        assert!(pass(&ask.id, true, &waits("s"), now()).await.is_err());
        pass(&ask.id, true, &waits("s"), later()).await.unwrap();
        assert!(p.await.unwrap().contains(r#""behavior":"allow""#));
        stop(&t.0);
    }

    #[tokio::test]
    async fn a_question_that_is_over_by_then_doesnt_come_back() {
        let _turn = TURN.lock().await;
        let t = short();
        // Without a note, and with the note of a newer question.
        let p = dies_under(&t.0, bash("s", "ls")).await;
        start(&t.0).unwrap();
        assert_eq!(p.await.unwrap(), "");
        stop(&t.0);
        noted(&t.0, &bash("s", "ls"));
        noted(&t.0, &bash("s", "rm -rf seeds"));
        let p = dies_under(&t.0, bash("s", "ls")).await;
        start(&t.0).unwrap();
        assert_eq!(p.await.unwrap(), "");
        assert!(of("s").is_none());
        // It never takes the place of one that is here.
        let new = program(&t.0, bash("s", "rm -rf seeds"));
        until(|| of("s").is_some()).await;
        let id = of("s").unwrap().id;
        let mut old = std::os::unix::net::UnixStream::connect(t.0.join("roost/ask/s")).unwrap();
        let said = r#"{"session":"s","command":"rm -rf seeds","again":true}"#;
        std::io::Write::write_all(&mut old, format!("{said}\n").as_bytes()).unwrap();
        let word = tokio::task::spawn_blocking(move || {
            let mut word = String::new();
            std::io::Read::read_to_string(&mut old, &mut word).unwrap();
            word
        });
        assert_eq!(word.await.unwrap(), "over\n");
        assert_eq!(of("s").unwrap().id, id);
        stop(&t.0);
        assert_eq!(new.await.unwrap(), "");
    }

    #[tokio::test]
    async fn only_an_app_that_stays_keeps_another_from_listening() {
        let _turn = TURN.lock().await;
        let t = short();
        let at = t.0.join("roost/ask/s");
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        let app = std::os::unix::net::UnixListener::bind(&at).unwrap();
        assert!(start(&t.0).is_err());
        // A copy of its socket outlives it for a moment.
        let copy = app.try_clone().unwrap();
        drop(app);
        let gone = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            drop(copy);
        });
        start(&t.0).unwrap();
        gone.join().unwrap();
        stop(&t.0);
    }

    #[tokio::test]
    async fn a_question_goes_when_its_program_does() {
        let _turn = TURN.lock().await;
        let t = short();
        start(&t.0).unwrap();
        let mut stream = std::os::unix::net::UnixStream::connect(t.0.join("roost/ask/s")).unwrap();
        let said = r#"{"session":"s","command":"ls"}"#;
        std::io::Write::write_all(&mut stream, format!("{said}\n").as_bytes()).unwrap();
        until(|| of("s").is_some()).await;
        drop(stream);
        until(|| of("s").is_none()).await;
        stop(&t.0);
    }

    #[test]
    fn only_a_command_that_shows_whole_can_be_answered() {
        let asks = |tool: &str, input: Value| {
            let input = serde_json::from_str(&hook("s", tool, input)).unwrap();
            message(&input).unwrap().command
        };
        let run = |c: &str| asks("Bash", json!({ "command": c }));
        let two = "git add -A &&\n\tgit commit -m 'Søk på æbler 🍏'";
        assert_eq!(run(two).as_deref(), Some(two));
        for odd in [
            "",
            " \n",
            "ls\r# rm -rf ~",
            "ls \u{1b}[8m; rm x",
            "ls \u{202e}x",
            "rm a\u{200b}b",
            "rm a\u{a0}b",
            "ls\u{2028}rm x",
            "ls \u{e0041}",
            &"x".repeat(MAX_COMMAND + 1),
            &"x\n".repeat(MAX_LINES + 1),
        ] {
            assert_eq!(run(odd), None, "{odd:?}");
        }
        assert_eq!(
            asks("Write", json!({ "file_path": "/g/a", "content": "x" })),
            None
        );
        assert_eq!(asks("mcp__x__run", json!({ "command": "ls" })), None);
        // More than a command: what isn't known isn't answered here.
        for more in [
            json!({ "command": "ls", "dangerouslyDisableSandbox": "yes" }),
            json!({ "command": "ls", "allowed_domains": ["example.com"] }),
        ] {
            assert_eq!(asks("Bash", more), None);
        }
        // The app looks again, whatever the program said.
        let m = Message {
            session: "odd".into(),
            command: Some("ls \u{202e}x".into()),
            ..Default::default()
        };
        let _turn = TURN.blocking_lock();
        open(m, 1).unwrap();
        assert!(of("odd").is_none());
        clear(Tool::Claude);
    }

    #[tokio::test]
    async fn a_command_that_leaves_the_sandbox_says_so() {
        let _turn = TURN.lock().await;
        let t = short();
        start(&t.0).unwrap();
        for (beyond, outside) in [(json!(true), true), (json!(false), false)] {
            let input = json!({ "command": "npm test", "dangerouslyDisableSandbox": beyond });
            let p = program(&t.0, hook("s", "Bash", input));
            until(|| of("s").is_some()).await;
            let ask = of("s").unwrap();
            assert_eq!((ask.command.as_str(), ask.outside), ("npm test", outside));
            // Only one that stays inside can be remembered.
            assert_eq!(ask.remember, !outside);
            pass(&ask.id, true, &waits("s"), later()).await.unwrap();
            assert!(p.await.unwrap().contains(r#""behavior":"allow""#));
        }
        stop(&t.0);
    }

    #[test]
    fn only_a_known_check_can_be_remembered() {
        for check in [
            "npm test",
            "npm run test",
            "npm run lint:fix",
            "npm run test -- src/garden.test.ts",
            "pnpm typecheck",
            "cargo test --lib roost::answer",
            "cargo clippy --all-targets -- -D warnings",
            "cargo fmt -- --check",
            "go test ./...",
            "make build",
        ] {
            assert!(remember_eligible(check), "{check:?}");
        }
        for never in [
            "ls -la",
            "git push",
            "git commit -m x",
            "gh pr create",
            "npm install",
            "npm run deploy",
            "npm run build:deploy",
            "npm publish",
            "npx vitest",
            "bash -c ls",
            "python -c x",
            "curl example.com",
            "sudo npm test",
            "rm -rf build",
            "CI=1 npm test",
            "cd site && npm test",
            "npm test; ls",
            "npm test & ls",
            "npm test | sh",
            "npm test > out.txt",
            "npm test\nls",
            "npm test $(ls)",
            "npm test `ls`",
            "npm test $HOME",
            "npm test *.js",
            "npm test 'a b'",
            "npm test /etc",
            "npm test ../other",
            "npm test --prefix other",
            "cargo test --config x",
            "cargo run",
            "go test -exec sh",
            "make test deploy",
            " npm test",
            "npm  test",
            "npm test \u{202e}x",
            &format!("npm test {}", "x".repeat(MAX_COMMAND)),
        ] {
            assert!(!remember_eligible(never), "{never:?}");
        }
    }

    #[test]
    fn a_remembered_rule_is_added_then_undone_in_claude_codes_own_settings() {
        let conn = db::open_in_memory().unwrap();
        let t = short();
        let project = t.0.join("project");
        std::fs::create_dir_all(&project).unwrap();
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(&project)
            .status()
            .unwrap();
        let home = t.0.join("home");
        std::fs::create_dir_all(&home).unwrap();

        let folder = project.display().to_string();
        let r = remember(&conn, &folder, "npm test", 1_000).unwrap();
        assert_eq!(
            Path::new(&r.project).canonicalize().unwrap(),
            project.canonicalize().unwrap()
        );
        let settings = project.join(".claude").join("settings.local.json");
        let json: Value =
            serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(json["permissions"]["allow"], json!(["Bash(npm test)"]));
        assert_eq!(remembered(&conn).unwrap(), vec![r.clone()]);

        // Remembering the same command again doesn't write a second rule.
        remember(&conn, &folder, "npm test", 2_000).unwrap();
        let json: Value =
            serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(json["permissions"]["allow"].as_array().unwrap().len(), 1);

        forget(&conn, &r.id).unwrap();
        assert!(remembered(&conn).unwrap().is_empty());
        let json: Value =
            serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(json["permissions"]["allow"], json!([]));
    }

    #[test]
    fn a_rule_from_a_copy_is_kept_in_the_main_checkout_and_out_of_git() {
        let conn = db::open_in_memory().unwrap();
        let t = short();
        let project = t.0.join("project");
        std::fs::create_dir_all(&project).unwrap();
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
                .args(args)
                .current_dir(&project)
                .output()
                .unwrap();
            assert!(out.status.success(), "{args:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        git(&["init", "-q"]);
        git(&["commit", "-q", "--allow-empty", "-m", "one"]);
        let copy = t.0.join("copy");
        let copy = copy.to_str().unwrap();
        git(&["worktree", "add", "-q", copy]);

        remember(&conn, copy, "npm test", 1_000).unwrap();
        let claude = project.join(".claude");
        assert!(claude.join("settings.local.json").exists());
        assert!(!claude.join("settings.json").exists());
        assert!(!Path::new(copy).join(".claude").exists());
        assert_eq!(git(&["status", "--porcelain"]), "");
    }

    fn git_init(dir: &Path) {
        let init = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir)
            .status();
        assert!(init.unwrap().success());
    }

    #[test]
    fn a_rule_that_cant_be_taken_out_stays_listed() {
        let conn = db::open_in_memory().unwrap();
        let t = short();
        std::fs::create_dir_all(&t.0).unwrap();
        git_init(&t.0);
        let folder = t.0.to_str().unwrap();
        let settings = t.0.join(".claude").join("settings.local.json");
        let r = remember(&conn, folder, "npm test", 1_000).unwrap();
        let good = std::fs::read_to_string(&settings).unwrap();

        std::fs::write(&settings, format!("// mine\n{good}")).unwrap();
        let said = forget(&conn, &r.id).unwrap_err().to_string();
        assert!(said.starts_with("Not removed"), "{said}");
        assert_eq!(remembered(&conn).unwrap(), vec![r.clone()]);

        std::fs::write(&settings, good).unwrap();
        forget(&conn, &r.id).unwrap();
        assert!(remembered(&conn).unwrap().is_empty());

        // A rule that couldn't be added isn't listed.
        std::fs::write(&settings, "{").unwrap();
        assert!(remember(&conn, folder, "npm test", 1_000).is_err());
        assert!(remembered(&conn).unwrap().is_empty());

        // One whose file is gone has nothing left in force.
        std::fs::remove_file(&settings).unwrap();
        let r = remember(&conn, folder, "npm test", 1_000).unwrap();
        std::fs::remove_file(&settings).unwrap();
        forget(&conn, &r.id).unwrap();
        assert!(remembered(&conn).unwrap().is_empty());
    }

    #[test]
    fn a_rule_for_everywhere_made_earlier_is_listed_and_can_be_removed() {
        let conn = db::open_in_memory().unwrap();
        let t = short();
        std::fs::create_dir_all(&t.0).unwrap();
        let settings = t.0.join("settings.json");
        let rules = r#"{"permissions":{"allow":["Bash(git push)","Bash(ls)"]}}"#;
        std::fs::write(&settings, rules).unwrap();
        conn.execute(
            "INSERT INTO roost_always_allow (id, command, scope, project, path, at)
             VALUES ('r', 'git push', 'everywhere', '', ?1, 1)",
            [settings.to_str().unwrap()],
        )
        .unwrap();
        assert_eq!(remembered(&conn).unwrap()[0].scope, Scope::Everywhere);
        forget(&conn, "r").unwrap();
        assert!(remembered(&conn).unwrap().is_empty());
        let json: Value =
            serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(json["permissions"]["allow"], json!(["Bash(ls)"]));
    }

    #[test]
    fn remembering_a_command_that_cant_be_remembered_writes_nothing() {
        let conn = db::open_in_memory().unwrap();
        let t = short();
        std::fs::create_dir_all(&t.0).unwrap();
        git_init(&t.0);
        assert!(remember(&conn, t.0.to_str().unwrap(), "git push", 1_000).is_err());
        assert!(!t.0.join(".claude").exists());
        assert!(remembered(&conn).unwrap().is_empty());
    }

    #[test]
    fn it_is_off_until_it_is_turned_on() {
        let conn = db::open_in_memory().unwrap();
        let on = |t| is_on(&conn, t).unwrap();
        assert!(!on(Tool::Claude) && !on(Tool::Codex));
        choose(&conn, Tool::Claude, true).unwrap();
        assert!(on(Tool::Claude) && !on(Tool::Codex));
        choose(&conn, Tool::Codex, true).unwrap();
        choose(&conn, Tool::Claude, false).unwrap();
        assert!(!on(Tool::Claude) && on(Tool::Codex));
    }
}
