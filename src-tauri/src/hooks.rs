//! Lifecycle hooks: shell commands the user configures to run at points in an
//! agent turn. A hook gets a JSON description of the event on stdin and can
//! answer on stdout to allow, ask about, deny or change what happens next.
//!
//! Events:
//! - `turnStart` runs when a message is sent, before the model sees it. It can
//!   block the turn, or add context to the system prompt for that turn.
//! - `preToolUse` runs before a tool call's permission check. It can deny the
//!   call, ask for approval, allow it, or replace its arguments.
//! - `postToolUse` runs after a tool call ran. It can replace the output the
//!   model sees, add a note to it, or mark the call as failed.
//! - `turnStop` runs when the turn ends with an answer, before the turn is
//!   reported finished. It gets the prompt and the answer, and can answer
//!   `{"suggestion":"…"}` to put a next message in the composer. The
//!   built-in next-step hook (nextstep.rs) does that with a model.
//!
//! A hook answers with its exit code and stdout:
//! - Exit 0 with nothing on stdout: no opinion.
//! - Exit 0 with a JSON object: `decision` (`allow`, `ask` or `deny`; `block`
//!   is read as deny), `reason`, `arguments` (a new arguments object, before a
//!   tool call), `output` (a new tool output, after a tool call) and `context`
//!   (text added to the prompt at turn start, or to the tool output after a call),
//!   and `suggestion` (at turn stop, a next message offered in the composer).
//! - Exit 0 with other text: at turn start, the text is added as context.
//! - Exit 2: deny or block, with stderr as the reason.
//! - Any other exit, a timeout or a launch failure is recorded in Runs and
//!   ignored, so a broken hook never stops the agent on its own.
//!
//! Where hooks sit in the permission order for one tool call:
//! 1. The profile's tool allow-list.
//! 2. `preToolUse` hooks, which may also replace the arguments.
//! 3. Shell command rules, checked on the arguments the hooks left.
//! 4. The tool's own Allow, Ask or Deny setting.
//!
//! The strictest answer wins: a deny from a hook or a rule refuses the call,
//! then an ask from either one pauses for approval, then an allow from either
//! one runs it without asking. With no answer from hooks or rules, the tool's
//! setting decides. Hooks run outside the shell sandbox, like any program the
//! user starts.
//!
//! The hook list is stored as JSON in the settings table, so no migration is
//! needed.

use std::path::Path;
use std::time::{Duration, Instant};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use crate::db;
use crate::error::{AppError, AppResult};
use crate::tools::Permission;

pub const SETTING_HOOKS: &str = "hooks";
pub const SETTING_HOOKS_ENABLED: &str = "hooks_enabled";
pub const DEFAULT_TIMEOUT_SECS: u32 = 30;
const MAX_TIMEOUT_SECS: u32 = 600;
/// How much of a hook's stdout and stderr is kept for the trace.
const KEEP_CHARS: usize = 4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HookEvent {
    TurnStart,
    PreToolUse,
    PostToolUse,
    TurnStop,
}

impl HookEvent {
    pub fn label(self) -> &'static str {
        match self {
            HookEvent::TurnStart => "turn start",
            HookEvent::PreToolUse => "before",
            HookEvent::PostToolUse => "after",
            HookEvent::TurnStop => "turn stop",
        }
    }

    fn token(self) -> &'static str {
        match self {
            HookEvent::TurnStart => "turnStart",
            HookEvent::PreToolUse => "preToolUse",
            HookEvent::PostToolUse => "postToolUse",
            HookEvent::TurnStop => "turnStop",
        }
    }

    fn is_tool(self) -> bool {
        matches!(self, HookEvent::PreToolUse | HookEvent::PostToolUse)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hook {
    pub id: String,
    pub event: HookEvent,
    /// Tool names for tool events, as globs split on `|`, such as
    /// `run_shell` or `write_file|search_replace`. Empty or `*` matches every tool.
    #[serde(default)]
    pub matcher: String,
    pub command: String,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u32,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    #[serde(default)]
    pub created_at: String,
    /// The plugin that brought it. Plugin hooks aren't saved in settings;
    /// they are read from the plugin each run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
    /// Written for Claude Code: it gets Claude's input and answers in
    /// Claude's output format.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub claude: bool,
    /// More environment for the command (a plugin's paths and settings).
    #[serde(skip)]
    pub env: Vec<(String, String)>,
}

fn default_timeout() -> u32 {
    DEFAULT_TIMEOUT_SECS
}
fn enabled_by_default() -> bool {
    true
}

impl Hook {
    fn matches(&self, event: HookEvent, tool: Option<&str>) -> bool {
        if !self.enabled || self.event != event {
            return false;
        }
        if !event.is_tool() {
            return true;
        }
        let pattern = self.matcher.trim();
        if pattern.is_empty() {
            return true;
        }
        let tool = tool.unwrap_or_default();
        pattern
            .split('|')
            .map(str::trim)
            .any(|p| p.is_empty() || crate::rules::glob_match(p, tool))
    }
}

/// What the Settings tab saves: a new hook has no id yet.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookDraft {
    #[serde(default)]
    pub id: Option<String>,
    pub event: HookEvent,
    #[serde(default)]
    pub matcher: String,
    pub command: String,
    #[serde(default)]
    pub timeout_secs: Option<u32>,
    #[serde(default)]
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookSettings {
    pub enabled: bool,
    pub hooks: Vec<Hook>,
}

pub fn list(conn: &Connection) -> AppResult<Vec<Hook>> {
    let Some(raw) = db::get_setting(conn, SETTING_HOOKS)? else {
        return Ok(Vec::new());
    };
    Ok(serde_json::from_str(&raw).unwrap_or_default())
}

/// The master switch. On unless the user turned it off.
pub fn enabled(conn: &Connection) -> AppResult<bool> {
    Ok(db::get_setting(conn, SETTING_HOOKS_ENABLED)?.as_deref() != Some("false"))
}

pub fn set_enabled(conn: &Connection, on: bool) -> AppResult<()> {
    db::set_setting(
        conn,
        SETTING_HOOKS_ENABLED,
        if on { "true" } else { "false" },
    )
}

pub fn settings(conn: &Connection) -> AppResult<HookSettings> {
    Ok(HookSettings {
        enabled: enabled(conn)?,
        hooks: list(conn)?,
    })
}

/// The hooks a run should use: none when the master switch is off.
pub fn active(conn: &Connection) -> AppResult<Vec<Hook>> {
    if !enabled(conn)? {
        return Ok(Vec::new());
    }
    Ok(list(conn)?.into_iter().filter(|h| h.enabled).collect())
}

fn save_all(conn: &Connection, hooks: &[Hook]) -> AppResult<()> {
    let raw = serde_json::to_string(hooks).map_err(|e| AppError::Other(e.to_string()))?;
    db::set_setting(conn, SETTING_HOOKS, &raw)
}

/// Adds a hook, or updates the one with the draft's id.
pub fn save(conn: &Connection, draft: HookDraft) -> AppResult<Hook> {
    let command = draft.command.trim().to_string();
    if command.is_empty() {
        return Err(AppError::Other("A hook needs a command to run.".into()));
    }
    let timeout_secs = draft
        .timeout_secs
        .unwrap_or(DEFAULT_TIMEOUT_SECS)
        .clamp(1, MAX_TIMEOUT_SECS);
    let matcher = if draft.event.is_tool() {
        draft.matcher.trim().to_string()
    } else {
        String::new()
    };
    let mut hooks = list(conn)?;
    let hook = match draft
        .id
        .as_deref()
        .and_then(|id| hooks.iter_mut().find(|h| h.id == id))
    {
        Some(existing) => {
            existing.event = draft.event;
            existing.matcher = matcher;
            existing.command = command;
            existing.timeout_secs = timeout_secs;
            if let Some(on) = draft.enabled {
                existing.enabled = on;
            }
            existing.clone()
        }
        None => {
            let hook = Hook {
                id: uuid::Uuid::new_v4().to_string(),
                event: draft.event,
                matcher,
                command,
                timeout_secs,
                enabled: draft.enabled.unwrap_or(true),
                created_at: chrono::Utc::now().to_rfc3339(),
                plugin: None,
                claude: false,
                env: Vec::new(),
            };
            hooks.push(hook.clone());
            hook
        }
    };
    save_all(conn, &hooks)?;
    Ok(hook)
}

pub fn remove(conn: &Connection, id: &str) -> AppResult<()> {
    let mut hooks = list(conn)?;
    hooks.retain(|h| h.id != id);
    save_all(conn, &hooks)
}

/// Where a hook runs and what it is told about the chat.
#[derive(Debug, Clone, Copy)]
pub struct HookEnv<'a> {
    pub conversation_id: &'a str,
    pub turn_id: &'a str,
    pub workspace: Option<&'a Path>,
}

/// A hook's answer, parsed from its exit code and stdout.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HookReply {
    pub decision: Option<Permission>,
    pub reason: Option<String>,
    pub arguments: Option<Value>,
    pub output: Option<String>,
    pub context: Option<String>,
    /// At turn stop: a next message to offer in the composer.
    pub suggestion: Option<String>,
}

/// One hook run, for the Runs trace.
#[derive(Debug, Clone, PartialEq)]
pub struct HookRun {
    pub event: HookEvent,
    /// The plugin the hook came from.
    pub plugin: Option<String>,
    pub tool: Option<String>,
    pub command: String,
    /// The exit code, or `None` when the hook did not finish.
    pub exit_code: Option<i32>,
    pub error: Option<String>,
    pub reply: HookReply,
    pub stderr: String,
    pub elapsed_ms: u64,
}

impl HookRun {
    /// A one-line title such as "Hook · before run_shell · deny".
    pub fn title(&self) -> String {
        let what = match &self.tool {
            Some(tool) => format!("{} {tool}", self.event.label()),
            None => self.event.label().to_string(),
        };
        let verdict = if self.error.is_some() {
            "failed, ignored".to_string()
        } else {
            let mut parts: Vec<&str> = Vec::new();
            match self.reply.decision {
                Some(Permission::Deny) => parts.push(match self.event {
                    HookEvent::PreToolUse => "deny",
                    _ => "block",
                }),
                Some(Permission::Ask) => parts.push("ask"),
                Some(Permission::Allow) => parts.push("allow"),
                None => {}
            }
            if self.reply.arguments.is_some() {
                parts.push("changed arguments");
            }
            if self.reply.output.is_some() {
                parts.push("changed output");
            }
            if self.reply.context.is_some() {
                parts.push("added context");
            }
            if self.reply.suggestion.is_some() {
                parts.push("suggested a next step");
            }
            if parts.is_empty() {
                "no change".into()
            } else {
                parts.join(", ")
            }
        };
        match &self.plugin {
            Some(p) => format!("Hook · {p} · {what} · {verdict}"),
            None => format!("Hook · {what} · {verdict}"),
        }
    }

    pub fn body(&self) -> String {
        let mut out = format!("$ {}\n", self.command);
        match (self.exit_code, &self.error) {
            (_, Some(err)) => out.push_str(&format!("{err} · {} ms\n", self.elapsed_ms)),
            (Some(code), None) => out.push_str(&format!("exit {code} · {} ms\n", self.elapsed_ms)),
            (None, None) => {}
        }
        if let Some(reason) = &self.reply.reason {
            out.push_str(&format!("reason: {reason}\n"));
        }
        if let Some(args) = &self.reply.arguments {
            out.push_str(&format!("new arguments: {args}\n"));
        }
        if let Some(output) = &self.reply.output {
            out.push_str(&format!("new output: {}\n", clip(output)));
        }
        if let Some(context) = &self.reply.context {
            out.push_str(&format!("context: {}\n", clip(context)));
        }
        if let Some(suggestion) = &self.reply.suggestion {
            out.push_str(&format!("suggestion: {}\n", clip(suggestion)));
        }
        if !self.stderr.trim().is_empty() {
            out.push_str(&format!("--- stderr ---\n{}\n", self.stderr.trim_end()));
        }
        out.trim_end().to_string()
    }

    /// Every run is recorded, so a hook that passes silently still shows in Runs.
    pub fn duration(&self) -> Option<u64> {
        Some(self.elapsed_ms)
    }
}

fn clip(s: &str) -> String {
    if s.chars().count() <= KEEP_CHARS {
        return s.to_string();
    }
    let kept: String = s.chars().take(KEEP_CHARS).collect();
    format!("{kept}… (cut)")
}

fn parse_decision(raw: &str, event: HookEvent) -> Option<Permission> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "deny" | "block" => Some(Permission::Deny),
        // Only a tool call can wait for approval or be allowed past it.
        "ask" if event == HookEvent::PreToolUse => Some(Permission::Ask),
        "allow" | "approve" if event == HookEvent::PreToolUse => Some(Permission::Allow),
        _ => None,
    }
}

/// Reads a hook's answer from its exit code and output.
pub fn parse_reply(
    event: HookEvent,
    code: i32,
    stdout: &str,
    stderr: &str,
) -> Result<HookReply, String> {
    if code == 2 {
        let reason = [stderr.trim(), stdout.trim()]
            .into_iter()
            .find(|s| !s.is_empty())
            .map(str::to_string);
        return Ok(HookReply {
            decision: Some(Permission::Deny),
            reason,
            ..Default::default()
        });
    }
    if code != 0 {
        return Err(format!("exited with code {code}"));
    }
    let text = stdout.trim();
    if text.is_empty() {
        return Ok(HookReply::default());
    }
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(text) else {
        return Ok(if event == HookEvent::TurnStart {
            HookReply {
                context: Some(text.to_string()),
                ..Default::default()
            }
        } else {
            HookReply::default()
        });
    };
    let string = |key: &str| {
        obj.get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .filter(|s| !s.trim().is_empty())
    };
    let mut reply = HookReply {
        decision: obj
            .get("decision")
            .and_then(Value::as_str)
            .and_then(|d| parse_decision(d, event)),
        reason: string("reason"),
        context: string("context")
            .filter(|_| matches!(event, HookEvent::TurnStart | HookEvent::PostToolUse)),
        suggestion: string("suggestion")
            .filter(|_| event == HookEvent::TurnStop)
            .map(|s| s.trim().to_string()),
        ..Default::default()
    };
    if event == HookEvent::PreToolUse {
        match obj.get("arguments") {
            Some(v @ Value::Object(_)) => reply.arguments = Some(v.clone()),
            Some(Value::Null) | None => {}
            Some(_) => return Err("`arguments` must be a JSON object".into()),
        }
    }
    if event == HookEvent::PostToolUse {
        reply.output = obj
            .get("output")
            .and_then(Value::as_str)
            .map(str::to_string);
    }
    Ok(reply)
}

fn hook_argv(command: &str) -> (String, Vec<String>) {
    // Like run_shell: a login shell on macOS so Homebrew and nvm are on PATH.
    if cfg!(target_os = "macos") {
        ("/bin/zsh".into(), vec!["-lc".into(), command.into()])
    } else {
        ("/bin/sh".into(), vec!["-c".into(), command.into()])
    }
}

/// The hooks a run uses: the person's own, then those of enabled plugins
/// whose hooks were approved. None when the master switch is off. With a
/// chat, plugins that are off in its project are left out.
pub fn for_run(state: &crate::AppState, chat: Option<&str>) -> AppResult<Vec<Hook>> {
    let mut out = active(&state.db.lock().unwrap())?;
    if enabled(&state.db.lock().unwrap())? {
        let hidden = chat
            .map(|c| crate::agent::hidden_plugins(state, c))
            .unwrap_or_default();
        out.extend(
            crate::plugins::hooks(&state.data_dir)
                .into_iter()
                .filter(|h| !crate::plugins::is_hidden(&h.id, &hidden)),
        );
    }
    Ok(out)
}

/// Runs one hook with `input` on stdin.
pub async fn run_hook(
    hook: &Hook,
    env: &HookEnv<'_>,
    tool: Option<&str>,
    input: &Value,
) -> HookRun {
    let started = Instant::now();
    let mut run = HookRun {
        event: hook.event,
        plugin: hook.plugin.clone(),
        tool: tool.map(str::to_string),
        command: hook.command.clone(),
        exit_code: None,
        error: None,
        reply: HookReply::default(),
        stderr: String::new(),
        elapsed_ms: 0,
    };
    let (program, args) = hook_argv(&hook.command);
    let mut command = tokio::process::Command::new(program);
    command
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .env("OUTREIN_HOOK_EVENT", hook.event.token())
        .env("OUTREIN_CONVERSATION_ID", env.conversation_id)
        // The names from before the rename, so older hook scripts keep working.
        .env("OPENHARNESS_HOOK_EVENT", hook.event.token())
        .env("OPENHARNESS_CONVERSATION_ID", env.conversation_id)
        .kill_on_drop(true);
    if let Some(tool) = tool {
        command.env("OUTREIN_TOOL_NAME", tool);
        command.env("OPENHARNESS_TOOL_NAME", tool);
    }
    for (k, v) in &hook.env {
        command.env(k, v);
    }
    if hook.claude
        && let Some(ws) = env.workspace
    {
        command.env("CLAUDE_PROJECT_DIR", ws);
    }
    match env.workspace {
        Some(ws) => {
            command
                .current_dir(ws)
                .env("OUTREIN_WORKSPACE", ws)
                .env("OPENHARNESS_WORKSPACE", ws);
        }
        None => {
            if let Some(home) = std::env::var_os("HOME") {
                command.current_dir(home);
            }
        }
    }
    let timeout = Duration::from_secs(u64::from(hook.timeout_secs.clamp(1, MAX_TIMEOUT_SECS)));
    let payload = if hook.claude {
        crate::claudehooks::input(hook.event, env, input).to_string()
    } else {
        input.to_string()
    };
    let result = tokio::time::timeout(timeout, async {
        let mut child = command
            .spawn()
            .map_err(|e| format!("could not start: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            // A hook that ignores stdin closes the pipe early; that is fine.
            let _ = stdin.write_all(payload.as_bytes()).await;
            drop(stdin);
        }
        child
            .wait_with_output()
            .await
            .map_err(|e| format!("failed: {e}"))
    })
    .await;
    run.elapsed_ms = started.elapsed().as_millis() as u64;
    match result {
        Err(_) => run.error = Some(format!("timed out after {}s", timeout.as_secs())),
        Ok(Err(e)) => run.error = Some(e),
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
            run.stderr = clip(&String::from_utf8_lossy(&out.stderr));
            match out.status.code() {
                None => run.error = Some("stopped by a signal".into()),
                Some(code) => {
                    run.exit_code = Some(code);
                    let parsed = if hook.claude {
                        crate::claudehooks::parse_reply(hook.event, code, &stdout, &run.stderr)
                    } else {
                        parse_reply(hook.event, code, &stdout, &run.stderr)
                    };
                    match parsed {
                        Ok(reply) => run.reply = reply,
                        Err(e) => run.error = Some(e),
                    }
                }
            }
        }
    }
    run
}

fn base_input(event: HookEvent, env: &HookEnv<'_>) -> serde_json::Map<String, Value> {
    let mut m = serde_json::Map::new();
    m.insert("event".into(), json!(event.token()));
    m.insert("conversationId".into(), json!(env.conversation_id));
    m.insert("turnId".into(), json!(env.turn_id));
    m.insert(
        "workspace".into(),
        json!(env.workspace.map(|p| p.to_string_lossy().into_owned())),
    );
    m
}

/// What the `preToolUse` hooks decided for one call.
#[derive(Debug, Clone, Default)]
pub struct PreToolOutcome {
    /// The strictest decision any hook gave.
    pub decision: Option<Permission>,
    /// The reasons given with that decision.
    pub reasons: Vec<String>,
    /// New arguments, when a hook replaced them.
    pub arguments: Option<Value>,
    pub runs: Vec<HookRun>,
}

impl PreToolOutcome {
    pub fn reason(&self) -> Option<String> {
        (!self.reasons.is_empty()).then(|| self.reasons.join("; "))
    }
}

fn strictness(p: Permission) -> u8 {
    match p {
        Permission::Allow => 0,
        Permission::Ask => 1,
        Permission::Deny => 2,
    }
}

/// Runs the matching `preToolUse` hooks in order. Each sees the arguments the
/// one before it left. A deny stops the rest.
pub async fn pre_tool(
    hooks: &[Hook],
    env: &HookEnv<'_>,
    tool: &str,
    arguments: &Value,
) -> PreToolOutcome {
    let mut out = PreToolOutcome::default();
    for hook in hooks
        .iter()
        .filter(|h| h.matches(HookEvent::PreToolUse, Some(tool)))
    {
        let mut input = base_input(HookEvent::PreToolUse, env);
        input.insert(
            "tool".into(),
            json!({
                "name": tool,
                "arguments": out.arguments.as_ref().unwrap_or(arguments),
            }),
        );
        let run = run_hook(hook, env, Some(tool), &Value::Object(input)).await;
        if run.error.is_none() {
            if let Some(args) = &run.reply.arguments {
                out.arguments = Some(args.clone());
            }
            if let Some(d) = run.reply.decision {
                let stricter = out
                    .decision
                    .is_none_or(|cur| strictness(d) > strictness(cur));
                if stricter {
                    out.decision = Some(d);
                    out.reasons.clear();
                }
                if out.decision == Some(d)
                    && let Some(r) = &run.reply.reason
                {
                    out.reasons.push(r.clone());
                }
            }
        }
        let denied = out.decision == Some(Permission::Deny);
        out.runs.push(run);
        if denied {
            break;
        }
    }
    out
}

/// Combines a hook decision and a command-rule decision: the strictest wins.
pub fn combine(hook: Option<Permission>, rule: Option<Permission>) -> Option<Permission> {
    match (hook, rule) {
        (Some(a), Some(b)) => Some(if strictness(a) >= strictness(b) { a } else { b }),
        (a, b) => a.or(b),
    }
}

/// What the `postToolUse` hooks did to a finished call.
#[derive(Debug, Clone)]
pub struct PostToolOutcome {
    pub ok: bool,
    pub output: String,
    pub runs: Vec<HookRun>,
}

/// Runs the matching `postToolUse` hooks in order. Each sees the output the one
/// before it left.
pub async fn post_tool(
    hooks: &[Hook],
    env: &HookEnv<'_>,
    tool: &str,
    arguments: &Value,
    ok: bool,
    output: String,
) -> PostToolOutcome {
    let mut out = PostToolOutcome {
        ok,
        output,
        runs: Vec::new(),
    };
    for hook in hooks
        .iter()
        .filter(|h| h.matches(HookEvent::PostToolUse, Some(tool)))
    {
        let mut input = base_input(HookEvent::PostToolUse, env);
        input.insert(
            "tool".into(),
            json!({ "name": tool, "arguments": arguments }),
        );
        input.insert(
            "result".into(),
            json!({ "ok": out.ok, "output": out.output }),
        );
        let run = run_hook(hook, env, Some(tool), &Value::Object(input)).await;
        if run.error.is_none() {
            if let Some(new) = &run.reply.output {
                out.output = new.clone();
            }
            if let Some(ctx) = &run.reply.context {
                out.output = format!("{}\n\n[hook] {ctx}", out.output.trim_end());
            }
            if run.reply.decision == Some(Permission::Deny) {
                out.ok = false;
                let why = run
                    .reply
                    .reason
                    .clone()
                    .unwrap_or_else(|| "a hook flagged this result".into());
                out.output = format!("{}\n\n[hook] {why}", out.output.trim_end());
            }
        }
        out.runs.push(run);
    }
    out
}

/// What the `turnStart` hooks decided.
#[derive(Debug, Clone, Default)]
pub struct TurnStartOutcome {
    /// Set when a hook blocked the turn, with its reason.
    pub blocked: Option<String>,
    /// Text the hooks asked to add to this turn's system prompt.
    pub context: Vec<String>,
    pub runs: Vec<HookRun>,
}

pub async fn turn_start(
    hooks: &[Hook],
    env: &HookEnv<'_>,
    prompt: &str,
    model: &str,
    first_turn: bool,
) -> TurnStartOutcome {
    let mut out = TurnStartOutcome::default();
    for hook in hooks
        .iter()
        .filter(|h| h.matches(HookEvent::TurnStart, None))
    {
        let mut input = base_input(HookEvent::TurnStart, env);
        input.insert("prompt".into(), json!(prompt));
        input.insert("model".into(), json!(model));
        input.insert("firstTurn".into(), json!(first_turn));
        let run = run_hook(hook, env, None, &Value::Object(input)).await;
        let blocked = run.error.is_none() && run.reply.decision == Some(Permission::Deny);
        if run.error.is_none()
            && let Some(ctx) = &run.reply.context
        {
            out.context.push(ctx.clone());
        }
        if blocked {
            out.blocked = Some(
                run.reply
                    .reason
                    .clone()
                    .unwrap_or_else(|| "no reason given".into()),
            );
        }
        out.runs.push(run);
        if blocked {
            break;
        }
    }
    out
}

/// What the `turnStop` hooks left behind.
#[derive(Debug, Clone, Default)]
pub struct TurnStopOutcome {
    /// The last suggestion a hook offered for the composer.
    pub suggestion: Option<String>,
    pub runs: Vec<HookRun>,
}

/// Runs the matching `turnStop` hooks. They cannot change the answer; they
/// can offer a next message for the composer.
pub async fn turn_stop(
    hooks: &[Hook],
    env: &HookEnv<'_>,
    prompt: &str,
    answer: &str,
    model: &str,
) -> TurnStopOutcome {
    let mut out = TurnStopOutcome::default();
    for hook in hooks
        .iter()
        .filter(|h| h.matches(HookEvent::TurnStop, None))
    {
        let mut input = base_input(HookEvent::TurnStop, env);
        input.insert("prompt".into(), json!(prompt));
        input.insert("answer".into(), json!(answer));
        input.insert("model".into(), json!(model));
        let run = run_hook(hook, env, None, &Value::Object(input)).await;
        if run.error.is_none()
            && let Some(s) = &run.reply.suggestion
        {
            out.suggestion = Some(s.clone());
        }
        out.runs.push(run);
    }
    out
}

/// Adds each hook run to the chat's Runs trace as a `hook` step.
pub fn record(state: &crate::AppState, conv: &str, runs: &[HookRun]) {
    for run in runs {
        crate::trace::record_step(
            state,
            conv,
            "hook",
            &run.title(),
            &run.body(),
            run.duration(),
        );
    }
}

/// A sample input for the "Test" button in Settings.
pub fn sample_input(event: HookEvent, env: &HookEnv<'_>) -> (Option<&'static str>, Value) {
    let mut input = base_input(event, env);
    let tool = match event {
        HookEvent::TurnStart => {
            input.insert("prompt".into(), json!("Run the tests and fix what fails."));
            input.insert("model".into(), json!("ollama:qwen3:8b"));
            input.insert("firstTurn".into(), json!(true));
            None
        }
        HookEvent::PreToolUse => {
            input.insert(
                "tool".into(),
                json!({ "name": "run_shell", "arguments": { "command": "npm test" } }),
            );
            Some("run_shell")
        }
        HookEvent::PostToolUse => {
            input.insert(
                "tool".into(),
                json!({ "name": "run_shell", "arguments": { "command": "npm test" } }),
            );
            input.insert(
                "result".into(),
                json!({ "ok": true, "output": "exit code: 0\n--- stdout ---\n12 passed" }),
            );
            Some("run_shell")
        }
        HookEvent::TurnStop => {
            input.insert("prompt".into(), json!("Run the tests and fix what fails."));
            input.insert("answer".into(), json!("All 12 tests pass."));
            input.insert("model".into(), json!("ollama:qwen3:8b"));
            None
        }
    };
    (tool, Value::Object(input))
}

/// The result of testing a hook from Settings.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookTestResult {
    pub input: String,
    pub title: String,
    pub body: String,
}

pub async fn test(hook: &Hook, workspace: Option<&Path>) -> HookTestResult {
    let env = HookEnv {
        conversation_id: "test",
        turn_id: "test",
        workspace,
    };
    let (tool, input) = sample_input(hook.event, &env);
    let run = run_hook(hook, &env, tool, &input).await;
    HookTestResult {
        input: serde_json::to_string_pretty(&input).unwrap_or_default(),
        title: run.title(),
        body: run.body(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hook(event: HookEvent, matcher: &str, command: &str) -> Hook {
        Hook {
            id: command.into(),
            event,
            matcher: matcher.into(),
            command: command.into(),
            timeout_secs: 5,
            enabled: true,
            created_at: String::new(),
            plugin: None,
            claude: false,
            env: Vec::new(),
        }
    }

    fn env() -> HookEnv<'static> {
        HookEnv {
            conversation_id: "c1",
            turn_id: "t1",
            workspace: None,
        }
    }

    #[test]
    fn matcher_uses_globs_split_on_bars() {
        let h = hook(HookEvent::PreToolUse, "write_file|search_*", "true");
        assert!(h.matches(HookEvent::PreToolUse, Some("write_file")));
        assert!(h.matches(HookEvent::PreToolUse, Some("search_replace")));
        assert!(!h.matches(HookEvent::PreToolUse, Some("run_shell")));
        assert!(!h.matches(HookEvent::PostToolUse, Some("write_file")));
        let any = hook(HookEvent::PreToolUse, "", "true");
        assert!(any.matches(HookEvent::PreToolUse, Some("anything")));
        let star = hook(HookEvent::PostToolUse, "*", "true");
        assert!(star.matches(HookEvent::PostToolUse, Some("read_file")));
        let mut off = any.clone();
        off.enabled = false;
        assert!(!off.matches(HookEvent::PreToolUse, Some("x")));
    }

    #[test]
    fn parses_exit_codes_and_json_replies() {
        let pre = HookEvent::PreToolUse;
        assert_eq!(parse_reply(pre, 0, "", "").unwrap(), HookReply::default());
        let denied = parse_reply(pre, 2, "", "no pushes on Fridays\n").unwrap();
        assert_eq!(denied.decision, Some(Permission::Deny));
        assert_eq!(denied.reason.as_deref(), Some("no pushes on Fridays"));
        assert!(parse_reply(pre, 1, "", "boom").is_err());
        let r = parse_reply(
            pre,
            0,
            r#"{"decision":"ask","reason":"touches prod","arguments":{"command":"npm test -- --ci"}}"#,
            "",
        )
        .unwrap();
        assert_eq!(r.decision, Some(Permission::Ask));
        assert_eq!(r.reason.as_deref(), Some("touches prod"));
        assert_eq!(r.arguments.unwrap()["command"], "npm test -- --ci");
        assert!(parse_reply(pre, 0, r#"{"arguments":"nope"}"#, "").is_err());
        // Plain text before a tool call is ignored.
        assert_eq!(
            parse_reply(pre, 0, "hello", "").unwrap(),
            HookReply::default()
        );
        // At turn start it becomes context; allow means nothing there.
        let start = parse_reply(HookEvent::TurnStart, 0, "Use pnpm, not npm.", "").unwrap();
        assert_eq!(start.context.as_deref(), Some("Use pnpm, not npm."));
        let start = parse_reply(HookEvent::TurnStart, 0, r#"{"decision":"allow"}"#, "").unwrap();
        assert_eq!(start.decision, None);
        let block = parse_reply(
            HookEvent::TurnStart,
            0,
            r#"{"decision":"block","reason":"x"}"#,
            "",
        )
        .unwrap();
        assert_eq!(block.decision, Some(Permission::Deny));
        let post = parse_reply(
            HookEvent::PostToolUse,
            0,
            r#"{"output":"redacted","context":"3 lint errors"}"#,
            "",
        )
        .unwrap();
        assert_eq!(post.output.as_deref(), Some("redacted"));
        assert_eq!(post.context.as_deref(), Some("3 lint errors"));
    }

    #[test]
    fn strictest_decision_wins() {
        use Permission::*;
        assert_eq!(combine(Some(Allow), Some(Deny)), Some(Deny));
        assert_eq!(combine(Some(Ask), Some(Allow)), Some(Ask));
        assert_eq!(combine(Some(Allow), None), Some(Allow));
        assert_eq!(combine(None, Some(Ask)), Some(Ask));
        assert_eq!(combine(None, None), None);
    }

    #[test]
    fn stores_hooks_in_settings() {
        let conn = Connection::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        assert!(list(&conn).unwrap().is_empty());
        assert!(enabled(&conn).unwrap());
        let draft = |id: Option<String>, command: &str| HookDraft {
            id,
            event: HookEvent::PreToolUse,
            matcher: " run_shell ".into(),
            command: command.into(),
            timeout_secs: Some(9999),
            enabled: None,
        };
        assert!(save(&conn, draft(None, "  ")).is_err());
        let h = save(&conn, draft(None, " ./guard.sh ")).unwrap();
        assert_eq!(h.command, "./guard.sh");
        assert_eq!(h.matcher, "run_shell");
        assert_eq!(h.timeout_secs, MAX_TIMEOUT_SECS);
        let h2 = save(&conn, draft(Some(h.id.clone()), "./other.sh")).unwrap();
        assert_eq!(h2.id, h.id);
        assert_eq!(list(&conn).unwrap().len(), 1);
        assert_eq!(active(&conn).unwrap().len(), 1);
        set_enabled(&conn, false).unwrap();
        assert!(active(&conn).unwrap().is_empty());
        assert!(!settings(&conn).unwrap().enabled);
        remove(&conn, &h.id).unwrap();
        assert!(list(&conn).unwrap().is_empty());
    }

    #[tokio::test]
    async fn pre_tool_hooks_chain_arguments_and_stop_at_deny() {
        let hooks = vec![
            // Reads stdin, so the payload must arrive; rewrites the command.
            hook(
                HookEvent::PreToolUse,
                "run_shell",
                r#"grep -q '"command":"npm test"' && echo '{"decision":"allow","arguments":{"command":"npm test -- --ci"}}'"#,
            ),
            // Sees the rewritten command.
            hook(
                HookEvent::PreToolUse,
                "run_shell",
                r#"grep -q -- '--ci' && echo '{"decision":"ask","reason":"CI flag added"}'"#,
            ),
            hook(HookEvent::PreToolUse, "read_file", "exit 2"),
        ];
        let out = pre_tool(&hooks, &env(), "run_shell", &json!({"command": "npm test"})).await;
        assert_eq!(out.runs.len(), 2, "{:?}", out.runs);
        assert_eq!(out.decision, Some(Permission::Ask));
        assert_eq!(out.reason().as_deref(), Some("CI flag added"));
        assert_eq!(out.arguments.unwrap()["command"], "npm test -- --ci");
        assert_eq!(
            out.runs[0].title(),
            "Hook · before run_shell · allow, changed arguments"
        );

        let deny = vec![
            hook(HookEvent::PreToolUse, "", "echo 'not on main' >&2; exit 2"),
            hook(HookEvent::PreToolUse, "", "echo never-runs"),
        ];
        let out = pre_tool(&deny, &env(), "write_file", &json!({})).await;
        assert_eq!(out.decision, Some(Permission::Deny));
        assert_eq!(out.reason().as_deref(), Some("not on main"));
        assert_eq!(out.runs.len(), 1);
        assert_eq!(out.runs[0].title(), "Hook · before write_file · deny");
    }

    #[tokio::test]
    async fn broken_hooks_are_recorded_and_ignored() {
        let mut slow = hook(HookEvent::PreToolUse, "", "sleep 5");
        slow.timeout_secs = 1;
        let hooks = vec![hook(HookEvent::PreToolUse, "", "exit 7"), slow];
        let out = pre_tool(&hooks, &env(), "run_shell", &json!({})).await;
        assert_eq!(out.decision, None);
        assert_eq!(out.runs.len(), 2);
        assert_eq!(out.runs[0].error.as_deref(), Some("exited with code 7"));
        assert!(out.runs[1].error.as_deref().unwrap().contains("timed out"));
        assert_eq!(
            out.runs[1].title(),
            "Hook · before run_shell · failed, ignored"
        );
    }

    #[tokio::test]
    async fn post_tool_hooks_rewrite_output_and_flag_failures() {
        let hooks = vec![
            hook(
                HookEvent::PostToolUse,
                "*",
                r#"echo '{"output":"[redacted]"}'"#,
            ),
            hook(
                HookEvent::PostToolUse,
                "*",
                r#"grep -q redacted && echo '{"decision":"block","reason":"lint failed","context":"run npm run lint"}'"#,
            ),
        ];
        let out = post_tool(
            &hooks,
            &env(),
            "write_file",
            &json!({}),
            true,
            "secret".into(),
        )
        .await;
        assert!(!out.ok);
        assert!(out.output.starts_with("[redacted]"), "{}", out.output);
        assert!(out.output.contains("[hook] run npm run lint"));
        assert!(out.output.contains("[hook] lint failed"));
    }

    #[tokio::test]
    async fn turn_hooks_add_context_or_block() {
        let hooks = vec![
            hook(HookEvent::TurnStart, "", "echo 'Use pnpm.'"),
            hook(
                HookEvent::TurnStart,
                "",
                r#"grep -q deploy && { echo 'no deploys' >&2; exit 2; }; true"#,
            ),
            hook(HookEvent::TurnStop, "", "cat > /dev/null"),
        ];
        let ok = turn_start(&hooks, &env(), "fix the tests", "m", true).await;
        assert!(ok.blocked.is_none());
        assert_eq!(ok.context, vec!["Use pnpm."]);
        let blocked = turn_start(&hooks, &env(), "deploy now", "m", false).await;
        assert_eq!(blocked.blocked.as_deref(), Some("no deploys"));
        let stop = turn_stop(&hooks, &env(), "fix the tests", "done", "m").await;
        assert_eq!(stop.runs.len(), 1);
        assert!(stop.suggestion.is_none());
        assert_eq!(stop.runs[0].title(), "Hook · turn stop · no change");
        let suggesting = vec![hook(
            HookEvent::TurnStop,
            "",
            r#"grep -q '"prompt":"fix the tests"' && echo '{"suggestion":"Now run the linter."}'"#,
        )];
        let stop = turn_stop(&suggesting, &env(), "fix the tests", "done", "m").await;
        assert_eq!(stop.suggestion.as_deref(), Some("Now run the linter."));
        assert_eq!(
            stop.runs[0].title(),
            "Hook · turn stop · suggested a next step"
        );
        // Only turn stop can suggest.
        let r = parse_reply(HookEvent::PostToolUse, 0, r#"{"suggestion":"x"}"#, "").unwrap();
        assert!(r.suggestion.is_none());
    }
}
