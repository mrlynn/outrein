//! Built-in tools the agent can call. Every file and shell tool is confined to
//! the conversation's workspace folder; nothing runs without a workspace.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::ignore::{self, Rules};

/// Output beyond this many bytes is cut so it doesn't flood a small context window.
const MAX_OUTPUT: usize = 16 * 1024;
const SHELL_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_GREP_MATCHES: usize = 40;
const MAX_GLOB_RESULTS: usize = 200;
const MAX_WALK_DIRS: usize = 4_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Permission {
    /// Runs without asking.
    Allow,
    /// Pauses for the user to approve or deny.
    Ask,
    /// Never runs; the model is told it was blocked.
    Deny,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    /// Plain-language summary of what can go wrong, shown in Settings.
    pub risk: &'static str,
    pub default_permission: Permission,
    #[serde(skip)]
    pub parameters: Value,
}

pub fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "list_dir",
            description: "List files and folders at a path inside the workspace. Use \".\" for the workspace root. Skips .git and paths ignored by .gitignore.",
            risk: "Reads file names in the workspace.",
            default_permission: Permission::Allow,
            parameters: json!({
                "type": "object",
                "required": ["path"],
                "properties": { "path": { "type": "string", "description": "Path relative to the workspace" } }
            }),
        },
        ToolSpec {
            name: "glob",
            description: "Find files whose path matches a glob, relative to the workspace. A pattern without \"/\" matches at any depth (\"*.rs\" finds src/main.rs). Skips .git and gitignored files.",
            risk: "Reads file names in the workspace.",
            default_permission: Permission::Allow,
            parameters: json!({
                "type": "object",
                "required": ["pattern"],
                "properties": {
                    "pattern": { "type": "string", "description": "Glob such as *.rs or src/**/*.tsx" },
                    "path": { "type": "string", "description": "Directory to search, relative to the workspace. Defaults to \".\"" }
                }
            }),
        },
        ToolSpec {
            name: "grep",
            description: "Search file contents in the workspace with a regular expression. Skips .git, gitignored files, and binary files. Returns path:line:text.",
            risk: "Reads file contents in the workspace.",
            default_permission: Permission::Allow,
            parameters: json!({
                "type": "object",
                "required": ["pattern"],
                "properties": {
                    "pattern": { "type": "string", "description": "Rust regular expression" },
                    "path": { "type": "string", "description": "File or directory to search, relative to the workspace. Defaults to \".\"" },
                    "glob": { "type": "string", "description": "Optional file glob, such as *.rs" }
                }
            }),
        },
        ToolSpec {
            name: "search_code",
            description: "Search indexed source in the workspace by meaning. Returns the closest snippets with file paths and line numbers. If the workspace is not indexed yet, the result says so; use grep for an exact search instead.",
            risk: "Reads indexed snippets from the workspace.",
            default_permission: Permission::Allow,
            parameters: json!({
                "type": "object",
                "required": ["query"],
                "properties": {
                    "query": { "type": "string", "description": "What you are looking for, in ordinary words" },
                    "k": { "type": "integer", "description": "How many snippets to return. Defaults to 8, at most 20." }
                }
            }),
        },
        ToolSpec {
            name: "read_file",
            description: "Read a UTF-8 text file inside the workspace. For a long file, pass offset (1-based line number) and limit (line count) instead of reading it all.",
            risk: "Reads file contents in the workspace.",
            default_permission: Permission::Allow,
            parameters: json!({
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "description": "Path relative to the workspace" },
                    "offset": { "type": "integer", "description": "1-based line to start at" },
                    "limit": { "type": "integer", "description": "Maximum number of lines to return" }
                }
            }),
        },
        ToolSpec {
            name: "search_replace",
            description: "Replace an exact snippet in an existing file. old_string must match exactly once; the call fails if it is missing or appears more than once. Use write_file to create a file.",
            risk: "Edits a file in the workspace.",
            default_permission: Permission::Ask,
            parameters: json!({
                "type": "object",
                "required": ["path", "old_string", "new_string"],
                "properties": {
                    "path": { "type": "string", "description": "Path relative to the workspace" },
                    "old_string": { "type": "string", "description": "Exact text to replace, copied from the file" },
                    "new_string": { "type": "string", "description": "Replacement text" }
                }
            }),
        },
        ToolSpec {
            name: "write_file",
            description: "Create or overwrite a text file inside the workspace. Creates parent folders as needed. Prefer search_replace when editing an existing file.",
            risk: "Creates or overwrites files in the workspace.",
            default_permission: Permission::Ask,
            parameters: json!({
                "type": "object",
                "required": ["path", "content"],
                "properties": {
                    "path": { "type": "string", "description": "Path relative to the workspace" },
                    "content": { "type": "string", "description": "Full new contents of the file" }
                }
            }),
        },
        ToolSpec {
            name: "run_shell",
            description: "Run a shell command with the workspace as the working directory. Returns exit code, stdout and stderr. Times out after 60 seconds. On macOS the command is sandboxed unless that is turned off in Settings.",
            risk: "Runs a command as you. On macOS it is sandboxed unless you turn that off in Settings.",
            default_permission: Permission::Ask,
            parameters: json!({
                "type": "object",
                "required": ["command"],
                "properties": { "command": { "type": "string", "description": "The command line to run" } }
            }),
        },
        ToolSpec {
            name: "fetch_url",
            description: "Fetch a web page or text resource over HTTP(S) and return its text with HTML tags removed.",
            risk: "Sends a request to the internet.",
            default_permission: Permission::Ask,
            parameters: json!({
                "type": "object",
                "required": ["url"],
                "properties": { "url": { "type": "string", "description": "An http:// or https:// URL" } }
            }),
        },
    ]
}

/// The `tools` array in Ollama's / OpenAI's request format, using the platform sandbox default.
#[cfg(test)]
pub fn ollama_tool_defs() -> Vec<Value> {
    ollama_tool_defs_for(ShellPolicy::platform_default())
}

/// Same as [`ollama_tool_defs`], with the shell description matching the sandbox.
pub fn ollama_tool_defs_for(shell: ShellPolicy) -> Vec<Value> {
    specs()
        .into_iter()
        .map(|s| {
            let description = if s.name == "run_shell" {
                shell.model_description()
            } else {
                s.description.to_string()
            };
            json!({
                "type": "function",
                "function": { "name": s.name, "description": description, "parameters": s.parameters }
            })
        })
        .collect()
}

/// Whether the user asked for a Seatbelt sandbox around `run_shell`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellPolicy {
    pub enabled: bool,
}

/// What actually happens when a command is spawned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxStatus {
    Active,
    Off,
    Unsupported(&'static str),
}

impl ShellPolicy {
    pub fn platform_default() -> Self {
        Self {
            enabled: cfg!(target_os = "macos"),
        }
    }

    /// Empty or unknown values use the platform default: on for macOS, off elsewhere.
    pub fn from_setting(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("on") => Self { enabled: true },
            Some("off") => Self { enabled: false },
            _ => Self::platform_default(),
        }
    }

    pub fn resolve(self) -> SandboxStatus {
        resolve_sandbox(
            self.enabled,
            cfg!(target_os = "macos"),
            sandbox_exec_available(),
        )
    }

    /// The card's note, naming the folders the user allowed besides the workspace.
    pub fn card_note_with(self, extra: &[PathBuf]) -> String {
        match self.resolve() {
            SandboxStatus::Active if !extra.is_empty() => {
                let home = crate::folders::home();
                let list = extra
                    .iter()
                    .map(|p| crate::folders::display(p, &home))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "Sandboxed with Seatbelt: writes only in the workspace, {list}, /tmp, and /dev/null."
                )
            }
            _ => self.card_note(),
        }
    }

    pub fn card_note(self) -> String {
        match self.resolve() {
            SandboxStatus::Active => {
                "Sandboxed with Seatbelt: writes only in the workspace, /tmp, and /dev/null.".into()
            }
            SandboxStatus::Off => {
                "Unsandboxed: this command runs as you and can write outside the workspace.".into()
            }
            SandboxStatus::Unsupported(msg) => format!("Unsandboxed: {msg}"),
        }
    }

    pub fn risk(self) -> String {
        match self.resolve() {
            SandboxStatus::Active => {
                "Runs a command as you, sandboxed so it can write only in the workspace, /tmp, and /dev/null.".into()
            }
            SandboxStatus::Off => {
                "Runs any command as you. It starts in the workspace but is unsandboxed.".into()
            }
            SandboxStatus::Unsupported(msg) => format!("Runs any command as you. {msg}"),
        }
    }

    pub fn model_description(self) -> String {
        match self.resolve() {
            SandboxStatus::Active => {
                "Run a shell command with the workspace as the working directory. Seatbelt confines writes to the workspace, folders the user allowed, /tmp, $TMPDIR, and /dev/null. If a command needs to write somewhere else, the user is asked to allow that folder and the command runs again. Reads of system binaries and toolchains are allowed. Returns exit code, stdout and stderr. Times out after 60 seconds.".into()
            }
            SandboxStatus::Off => {
                "Run a shell command with the workspace as the working directory. The command is unsandboxed and can write outside the workspace. Returns exit code, stdout and stderr. Times out after 60 seconds.".into()
            }
            SandboxStatus::Unsupported(_) => {
                "Run a shell command with the workspace as the working directory. Seatbelt sandboxing is unavailable here, so the command runs unsandboxed. Returns exit code, stdout and stderr. Times out after 60 seconds.".into()
            }
        }
    }
}

pub fn resolve_sandbox(enabled: bool, macos: bool, binary_present: bool) -> SandboxStatus {
    if !enabled {
        SandboxStatus::Off
    } else if !macos {
        SandboxStatus::Unsupported(
            "Seatbelt sandboxing is macOS-only, so this command runs unsandboxed.",
        )
    } else if !binary_present {
        SandboxStatus::Unsupported("sandbox-exec was not found, so this command runs unsandboxed.")
    } else {
        SandboxStatus::Active
    }
}

pub fn sandbox_exec_available() -> bool {
    Path::new("/usr/bin/sandbox-exec").is_file()
}

/// Whether a program can really be started in a Seatbelt sandbox here. It
/// can't when the app itself runs inside one.
pub(crate) fn can_sandbox() -> bool {
    static WORKS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *WORKS.get_or_init(|| {
        cfg!(target_os = "macos")
            && sandbox_exec_available()
            && std::process::Command::new("/usr/bin/sandbox-exec")
                .args(["-p", "(version 1)(allow default)", "/usr/bin/true"])
                .output()
                .is_ok_and(|o| o.status.success())
    })
}

tokio::task_local! {
    static GIT_SETTINGS: ();
}

/// Runs `fut` with git's settings open to the shell, for a command that
/// changes them and that the person approved.
pub(crate) async fn with_git_settings<F: Future>(fut: F) -> F::Output {
    GIT_SETTINGS.scope((), fut).await
}

/// The profile for git commands that only read: the shell's own, plus the
/// store that git-lfs fills while it compares files.
pub(crate) fn git_read_profile(dir: &Path) -> String {
    let mut profile = seatbelt_profile_in(dir, &[]);
    profile.push_str("(allow file-write* (regex #\"/[.]git/lfs(/|$)\"))\n");
    profile
}

fn sb_quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' | '"' => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Seatbelt profile: read the system, write only inside the workspace, temp, and `/dev/null`.
#[cfg(test)]
pub fn seatbelt_profile(workspace: &Path) -> String {
    seatbelt_profile_in(workspace, &[])
}

/// Seatbelt profile that also lets commands write in `extra`, the folders the
/// user allowed for this chat. Credential and shell startup files are denied
/// last, so they stay closed even inside an allowed folder.
pub fn seatbelt_profile_in(workspace: &Path, extra: &[PathBuf]) -> String {
    let mut paths = Vec::new();
    let mut add = |p: &Path| {
        if let Some(s) = p.to_str()
            && !s.is_empty()
        {
            paths.push(s.to_string());
        }
        if let Ok(canon) = p.canonicalize()
            && let Some(s) = canon.to_str()
        {
            paths.push(s.to_string());
        }
    };
    add(workspace);
    for dir in extra {
        add(dir);
    }
    add(Path::new("/tmp"));
    add(Path::new("/private/tmp"));
    if let Some(tmp) = std::env::var_os("TMPDIR") {
        add(Path::new(&tmp));
    }
    add(&std::env::temp_dir());
    paths.sort();
    paths.dedup();
    let filters = paths
        .iter()
        .map(|p| format!("(subpath {})", sb_quote(p)))
        .collect::<Vec<_>>()
        .join("\n  ");
    let home = crate::folders::home();
    let denies = crate::folders::seatbelt_denies(&home)
        .iter()
        .map(|p| format!("(subpath {})", sb_quote(p)))
        .collect::<Vec<_>>()
        .join("\n  ");
    // Opened again after the denies, which cover all of `~/Library`: package
    // caches, and the workspace when it is the app's own worktree or scratch
    // folder (both live in the app's data folder under `~/Library`).
    let app_roots = crate::folders::app_workspace_roots();
    let mut reopen: Vec<String> = Vec::new();
    let mut add_again = |p: &Path| {
        reopen.push(p.to_string_lossy().into_owned());
        if let Ok(canon) = p.canonicalize() {
            reopen.push(canon.to_string_lossy().into_owned());
        }
    };
    for dir in std::iter::once(&workspace.to_path_buf()).chain(extra.iter()) {
        if crate::folders::inside_any(dir, &app_roots) {
            add_again(dir);
        }
    }
    for cache in crate::folders::package_caches(&home) {
        add_again(&cache);
    }
    reopen.sort();
    reopen.dedup();
    let reopen = reopen
        .iter()
        .map(|p| format!("(subpath {})", sb_quote(p)))
        .collect::<Vec<_>>()
        .join("\n  ");
    // Last, so nothing opens them again: the files that tell git which programs
    // to run. Git runs those outside this sandbox, for the app and the person.
    let steering = if GIT_SETTINGS.try_with(|()| ()).is_ok() {
        Vec::new()
    } else {
        std::iter::once(workspace)
            .chain(extra.iter().map(PathBuf::as_path))
            .flat_map(crate::git::control_filters)
            .collect()
    };
    let steering = if steering.is_empty() {
        String::new()
    } else {
        format!("(deny file-write*\n  {}\n)\n", steering.join("\n  "))
    };
    format!(
        "(version 1)\n(allow default)\n(deny file-write*)\n(allow file-write*\n  {filters}\n  (literal \"/dev/null\")\n)\n(deny file-write*\n  {denies}\n)\n(allow file-write*\n  {reopen}\n)\n{steering}"
    )
}

/// Program and arguments for a shell command, wrapping with `sandbox-exec` when active.
pub fn shell_argv(
    workspace: &Path,
    extra: &[PathBuf],
    command: &str,
    status: SandboxStatus,
) -> (String, Vec<String>) {
    let (shell, mut args) = shell_command(command);
    match status {
        SandboxStatus::Active => {
            let mut wrapped = vec!["-p".into(), seatbelt_profile_in(workspace, extra), shell];
            wrapped.append(&mut args);
            ("/usr/bin/sandbox-exec".into(), wrapped)
        }
        SandboxStatus::Off | SandboxStatus::Unsupported(_) => (shell, args),
    }
}

/// Hands the command from the login shell to bash. Read with `"$1"`, the
/// command is never parsed by zsh itself.
const BASH_HOP: &str = "exec /bin/bash -c \"$1\"";

/// The shell a command runs in, and its arguments, with the command last.
///
/// Models write bash. On macOS a zsh login shell loads the user's PATH
/// (Homebrew, nvm), then hands the command to bash, so zsh-only parsing never
/// applies: zsh reads a word like `===` as `=cmd` path expansion and fails
/// with "== not found", and leaves unmatched globs as errors.
pub fn shell_command(command: &str) -> (String, Vec<String>) {
    if cfg!(target_os = "macos") {
        (
            "/bin/zsh".into(),
            vec![
                "-lc".into(),
                BASH_HOP.into(),
                "outrein".into(),
                command.into(),
            ],
        )
    } else if Path::new("/bin/bash").is_file() {
        ("/bin/bash".into(), vec!["-c".into(), command.into()])
    } else {
        ("/bin/sh".into(), vec!["-c".into(), command.into()])
    }
}

pub fn default_permission(name: &str) -> Permission {
    // Delegating only starts a subagent; each of its tool calls is checked on its own.
    if name == crate::subagent::DELEGATE_TOOL {
        return Permission::Allow;
    }
    // Asking for more tools only adds them to the list.
    if name == crate::toolpick::FIND_TOOLS {
        return Permission::Allow;
    }
    // Loading a skill reads instructions the user put in a skills folder.
    if name == crate::skills::LOAD_SKILL_TOOL {
        return Permission::Allow;
    }
    // The Dream Journal is the app's own record, read only.
    if name == crate::dreams::DREAM_TOOL {
        return Permission::Allow;
    }
    // Earlier chats are the person's own words to it, read only.
    if name == crate::recall::RECALL_TOOL {
        return Permission::Allow;
    }
    // The built-in guide is the app's own help, read only.
    if name == crate::help::HELP_TOOL {
        return Permission::Allow;
    }
    // Live settings, read only, and never secrets.
    if name == crate::status::STATUS_TOOL {
        return Permission::Allow;
    }
    // The project wiki is the agent's own notebook in the app's data folder.
    if crate::wiki::TOOLS.contains(&name) {
        return Permission::Allow;
    }
    // Reading a library: files the person gave the project or the assistant.
    if crate::library::TOOLS.contains(&name) {
        return Permission::Allow;
    }
    // Git: reading is free; commits, pushes and pull requests ask (gitops.rs).
    if crate::gitops::TOOLS.contains(&name) {
        return crate::gitops::default_permission(name);
    }
    // Computer use: reading an allowed app is free; pressing asks.
    if crate::computer::TOOLS.contains(&name) {
        return crate::computer::default_permission(name);
    }
    if crate::connect::TOOLS.contains(&name) {
        return crate::connect::default_permission(name);
    }
    if crate::poetry::TOOLS.contains(&name) {
        return crate::poetry::default_permission(name);
    }
    specs()
        .into_iter()
        .find(|s| s.name == name)
        .map(|s| s.default_permission)
        .unwrap_or(Permission::Ask)
}

/// Read-through of edits that are staged for review and not on disk yet.
pub trait ReadThrough: Sync {
    fn staged(&self, rel: &str) -> Option<String>;
    fn staged_paths(&self) -> Vec<String>;
}

pub struct ToolOutput {
    pub ok: bool,
    pub content: String,
}

impl ToolOutput {
    fn ok(content: impl Into<String>) -> Self {
        Self {
            ok: true,
            content: truncate(content.into()),
        }
    }
    fn err(content: impl Into<String>) -> Self {
        Self {
            ok: false,
            content: format!("Error: {}", content.into()),
        }
    }
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn arg_usize(args: &Value, key: &str) -> Result<Option<usize>, String> {
    let Some(v) = args.get(key) else {
        return Ok(None);
    };
    if v.is_null() {
        return Ok(None);
    }
    let n = v
        .as_u64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
        .ok_or_else(|| format!("`{key}` must be a number"))?;
    Ok(Some(n as usize))
}

#[cfg(test)]
pub async fn execute(
    name: &str,
    args: &Value,
    workspace: Option<&Path>,
    http: &reqwest::Client,
) -> ToolOutput {
    execute_with(name, args, workspace, http, ShellPolicy::platform_default()).await
}

#[cfg(test)]
pub async fn execute_with(
    name: &str,
    args: &Value,
    workspace: Option<&Path>,
    http: &reqwest::Client,
    shell: ShellPolicy,
) -> ToolOutput {
    execute_staged(name, args, workspace, http, shell, None).await
}

/// Said after a model saves a new text to read. Asked for a recipe or a note,
/// small models often save it and then only sum it up in the chat, so the
/// person never sees what they asked for.
pub(crate) const PROSE_NOTE: &str = ". The user reads your reply, not this file. \
     If they asked for the text and did not ask for a file, your reply must contain all of it, not a summary.";

fn is_prose(path: &str) -> bool {
    let ext = Path::new(path).extension().and_then(|e| e.to_str());
    ext.is_none_or(|e| ["md", "markdown", "txt"].contains(&e.to_ascii_lowercase().as_str()))
}

pub async fn execute_staged(
    name: &str,
    args: &Value,
    workspace: Option<&Path>,
    http: &reqwest::Client,
    shell: ShellPolicy,
    staged: Option<&dyn ReadThrough>,
) -> ToolOutput {
    execute_in(name, args, workspace, &[], http, shell, staged).await
}

/// Same as [`execute_staged`], where `extra` are folders the user allowed this
/// chat to use besides its own. A file tool given an absolute or `~/` path in
/// one of them works there, without the staged read-through, which only knows
/// the chat's own folder.
pub async fn execute_in(
    name: &str,
    args: &Value,
    workspace: Option<&Path>,
    extra: &[PathBuf],
    http: &reqwest::Client,
    shell: ShellPolicy,
    staged: Option<&dyn ReadThrough>,
) -> ToolOutput {
    // `~/x` and `$HOME/x` become absolute, so they resolve like `/Users/me/x`.
    let expanded;
    let args = match arg_str(args, "path") {
        Some(raw)
            if raw.starts_with('~') || raw.starts_with("$HOME") || raw.starts_with("${HOME}") =>
        {
            let mut a = args.clone();
            a["path"] = Value::String(
                crate::folders::expand(raw, &crate::folders::home())
                    .to_string_lossy()
                    .into_owned(),
            );
            expanded = a;
            &expanded
        }
        _ => args,
    };
    let str_arg = |k: &str| arg_str(args, k);
    let picked = workspace.map(|ws| pick_root(ws, extra, str_arg("path")));
    let (workspace, staged) = match &picked {
        Some((root, true)) => (Some(root.as_path()), None),
        Some((root, false)) => (Some(root.as_path()), staged),
        None => (None, staged),
    };
    let needs_ws = || workspace.ok_or("no workspace folder is set for this chat");

    match name {
        "list_dir" => {
            let (Ok(ws), Some(p)) = (needs_ws(), str_arg("path")) else {
                return ToolOutput::err("needs a workspace and a `path`");
            };
            match resolve(ws, p).and_then(|dir| list_dir(ws, &dir, staged)) {
                Ok(s) => ToolOutput::ok(s),
                Err(e) => ToolOutput::err(e),
            }
        }
        "glob" => {
            let (Ok(ws), Some(pattern)) = (needs_ws(), str_arg("pattern")) else {
                return ToolOutput::err("needs a workspace and a `pattern`");
            };
            glob_search(ws, str_arg("path").unwrap_or("."), pattern, staged)
                .map_or_else(ToolOutput::err, ToolOutput::ok)
        }
        "grep" => {
            let (Ok(ws), Some(pattern)) = (needs_ws(), str_arg("pattern")) else {
                return ToolOutput::err("needs a workspace and a `pattern`");
            };
            grep_search(
                ws,
                str_arg("path").unwrap_or("."),
                pattern,
                str_arg("glob"),
                staged,
            )
            .map_or_else(ToolOutput::err, ToolOutput::ok)
        }
        "read_file" => {
            let (Ok(ws), Some(p)) = (needs_ws(), str_arg("path")) else {
                return ToolOutput::err("needs a workspace and a `path`");
            };
            let offset = match arg_usize(args, "offset") {
                Ok(v) => v,
                Err(e) => return ToolOutput::err(e),
            };
            let limit = match arg_usize(args, "limit") {
                Ok(v) => v,
                Err(e) => return ToolOutput::err(e),
            };
            let file = match resolve(ws, p) {
                Ok(f) => f,
                Err(e) => return ToolOutput::err(e),
            };
            match read_ranged(ws, &file, offset, limit, staged) {
                Ok(s) => ToolOutput::ok(s),
                Err(e) if !file.exists() => ToolOutput::err(missing_file(ws, p, &file, staged, &e)),
                Err(e) => ToolOutput::err(e),
            }
        }
        "write_file" => {
            let content = args.get("content").and_then(Value::as_str);
            let (Ok(ws), Some(p), Some(content)) = (needs_ws(), str_arg("path"), content) else {
                return ToolOutput::err("needs a workspace, a `path` and `content`");
            };
            let mut created = false;
            let res = resolve(ws, p).and_then(|f| {
                created = !f.exists();
                if let Some(parent) = f.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                std::fs::write(&f, content).map_err(|e| e.to_string())
            });
            match res {
                Ok(()) => {
                    let mut said = format!("Wrote {} bytes to {p}", content.len());
                    if created && is_prose(p) {
                        said.push_str(PROSE_NOTE);
                    }
                    ToolOutput::ok(said)
                }
                Err(e) => ToolOutput::err(e),
            }
        }
        "search_replace" => {
            let (Ok(ws), Some(p), Some(old), Some(new)) = (
                needs_ws(),
                str_arg("path"),
                args.get("old_string").and_then(Value::as_str),
                args.get("new_string").and_then(Value::as_str),
            ) else {
                return ToolOutput::err(
                    "needs a workspace, a `path`, `old_string` and `new_string`",
                );
            };
            match resolve(ws, p).and_then(|f| search_replace(&f, p, old, new)) {
                Ok(s) => ToolOutput::ok(s),
                Err(e) => ToolOutput::err(e),
            }
        }
        "run_shell" => {
            let (Ok(ws), Some(cmd)) = (needs_ws(), str_arg("command")) else {
                return ToolOutput::err("needs a workspace and a `command`");
            };
            run_shell(ws, extra, cmd, shell).await
        }
        "search_code" => ToolOutput::ok(
            "search_code needs the workspace index. Index the folder from the workspace menu, and pick an embedding model in Settings. Use grep for an exact search meanwhile.",
        ),
        "fetch_url" => match str_arg("url") {
            Some(url) if url.starts_with("http://") || url.starts_with("https://") => {
                fetch_url(http, url).await
            }
            _ => ToolOutput::err("`url` must start with http:// or https://"),
        },
        other => ToolOutput::err(format!("unknown tool `{other}`")),
    }
}

/// The folder a file tool works in: the chat's own, or the allowed folder that
/// holds an absolute or `~/` path. True when it is not the chat's own.
fn pick_root(workspace: &Path, extra: &[PathBuf], path: Option<&str>) -> (PathBuf, bool) {
    if let Some(raw) = path
        && crate::folders::is_rooted(raw)
    {
        let target =
            crate::folders::normalize(&crate::folders::expand(raw, &crate::folders::home()));
        let in_ws = crate::folders::within(std::slice::from_ref(&workspace.to_path_buf()), &target);
        if !in_ws
            && let Some(root) = extra
                .iter()
                .find(|r| crate::folders::within(std::slice::from_ref(*r), &target))
        {
            // A folder allowed before it exists (`mkdir` hasn't run yet): work
            // from its nearest existing parent. The target was checked above.
            let mut base = root.clone();
            while !base.exists() {
                match base.parent() {
                    Some(p) => base = p.to_path_buf(),
                    None => break,
                }
            }
            return (base, true);
        }
    }
    (workspace.to_path_buf(), false)
}

/// Models told their folder's full path sometimes repeat it without the first
/// slash. Taken as relative, `Users/dana/chat/todo.html` would land folders
/// deep, while the model says it is done. A short path, or one whose first
/// folder is really there, is left alone: `/src` may hold a `src`.
fn missing_first_slash(workspace: &Path, root: &Path, rel: &Path) -> Option<PathBuf> {
    let first = rel.components().next()?;
    if workspace.components().count() < 4 || root.join(first).exists() {
        return None;
    }
    let whole = Path::new("/").join(rel);
    (whole.starts_with(workspace) || whole.starts_with(root)).then_some(whole)
}

/// Resolves `rel` against `workspace`, refusing anything that would land outside it,
/// whether through `..`, an absolute path, or a symlink.
pub fn resolve(workspace: &Path, rel: &str) -> Result<PathBuf, String> {
    let root = workspace
        .canonicalize()
        .map_err(|e| format!("workspace folder is not accessible: {e}"))?;
    let rel_path = Path::new(rel);
    let joined = if rel_path.is_absolute() {
        rel_path.to_path_buf()
    } else if let Some(whole) = missing_first_slash(workspace, &root, rel_path) {
        whole
    } else {
        root.join(rel_path)
    };

    // Normalise lexically first, so a path to a file that doesn't exist yet can be checked.
    let mut normal = PathBuf::new();
    for c in joined.components() {
        match c {
            Component::ParentDir => {
                normal.pop();
            }
            Component::CurDir => {}
            other => normal.push(other),
        }
    }
    // Then canonicalise the deepest part that exists, to catch symlinks that point out.
    let mut existing = normal.clone();
    let mut rest = Vec::new();
    while !existing.exists() {
        match (existing.file_name(), existing.parent()) {
            (Some(name), Some(parent)) => {
                rest.push(name.to_os_string());
                existing = parent.to_path_buf();
            }
            _ => break,
        }
    }
    let mut real = existing.canonicalize().map_err(|e| e.to_string())?;
    for part in rest.into_iter().rev() {
        real.push(part);
    }
    if real.starts_with(&root) {
        Ok(real)
    } else {
        Err(format!("`{rel}` is outside the workspace folder"))
    }
}

fn list_dir(
    workspace: &Path,
    dir: &Path,
    staged: Option<&dyn ReadThrough>,
) -> Result<String, String> {
    let root = workspace
        .canonicalize()
        .map_err(|e| format!("workspace folder is not accessible: {e}"))?;
    let dir_existed = dir.is_dir();
    let dir = if dir_existed {
        dir.canonicalize()
            .map_err(|e| format!("folder is not accessible: {e}"))?
    } else {
        dir.to_path_buf()
    };
    let rules = Rules::covering(&root, if dir_existed { &dir } else { &root });
    let mut hidden = 0usize;
    let mut entries: Vec<String> = Vec::new();
    if dir_existed {
        for e in std::fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
        {
            let name = e.file_name().to_string_lossy().into_owned();
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            let rel = ignore::rel_path(&root, &dir.join(&name));
            if rules.ignored(&rel, is_dir) {
                hidden += 1;
                continue;
            }
            if is_dir {
                entries.push(format!("{name}/"));
            } else {
                entries.push(name);
            }
        }
    }
    if let Some(staged) = staged {
        let dir_rel = ignore::rel_path(&root, &dir);
        let dir_key = if dir_rel == "." {
            String::new()
        } else {
            dir_rel
        };
        for path in staged.staged_paths() {
            let parent = match path.rfind('/') {
                Some(i) => path[..i].to_string(),
                None => String::new(),
            };
            if parent != dir_key {
                continue;
            }
            let name = path.rsplit('/').next().unwrap_or(path.as_str());
            if entries.iter().any(|e| e.trim_end_matches('/') == name) {
                continue;
            }
            entries.push(name.to_string());
        }
    }
    if !dir_existed && entries.is_empty() {
        return Err(format!("folder is not accessible: {}", dir.display()));
    }
    entries.sort();
    if entries.is_empty() && hidden == 0 {
        return Ok("(empty)".into());
    }
    let mut out = if entries.is_empty() {
        "(no visible entries)".into()
    } else {
        entries.join("\n")
    };
    if hidden > 0 {
        out.push_str(&format!("\n({hidden} ignored)"));
    }
    Ok(out)
}

/// For a path that doesn't exist: what is really there, so the model reads
/// a real file next instead of guessing another path.
fn missing_file(
    ws: &Path,
    rel: &str,
    file: &Path,
    staged: Option<&dyn ReadThrough>,
    err: &str,
) -> String {
    let Ok(root) = ws.canonicalize() else {
        return err.to_string();
    };
    let mut dir = file.parent().map(Path::to_path_buf).unwrap_or(root.clone());
    while !dir.is_dir() && dir.starts_with(&root) && dir != root {
        match dir.parent() {
            Some(p) => dir = p.to_path_buf(),
            None => break,
        }
    }
    if !dir.starts_with(&root) {
        dir = root.clone();
    }
    let shown = ignore::rel_path(&root, &dir);
    let listing = list_dir(ws, &dir, staged).unwrap_or_default();
    let mut lines: Vec<&str> = listing.lines().collect();
    let more = lines.len().saturating_sub(MISSING_LISTING);
    lines.truncate(MISSING_LISTING);
    let mut out = format!(
        "`{rel}` does not exist ({err}). Don't guess paths: here is what `{shown}` contains. Use list_dir or glob to look further.\n{}",
        lines.join("\n")
    );
    if more > 0 {
        out.push_str(&format!("\n… and {more} more"));
    }
    out
}

const MISSING_LISTING: usize = 40;

fn read_ranged(
    workspace: &Path,
    path: &Path,
    offset: Option<usize>,
    limit: Option<usize>,
    staged: Option<&dyn ReadThrough>,
) -> Result<String, String> {
    let root = workspace
        .canonicalize()
        .map_err(|e| format!("workspace folder is not accessible: {e}"))?;
    let rel = ignore::rel_path(&root, path);
    if let Some(text) = staged.and_then(|s| s.staged(&rel)) {
        return range_text(&text, offset, limit);
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    range_text(&text, offset, limit)
}

fn range_text(text: &str, offset: Option<usize>, limit: Option<usize>) -> Result<String, String> {
    let ranged = offset.is_some() || limit.is_some();
    if !ranged {
        if text.len() <= MAX_OUTPUT {
            return Ok(text.to_string());
        }
        let total = text.lines().count();
        let mut cut = MAX_OUTPUT;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        let mut body = text[..cut].to_string();
        body.push_str(&format!(
            "\n… [truncated, {} bytes, {total} lines; pass offset and limit to read a range]",
            text.len()
        ));
        return Ok(body);
    }
    let lines: Vec<&str> = text.lines().collect();
    let total = lines.len();
    let start = offset.unwrap_or(1);
    if start == 0 {
        return Err("`offset` starts at 1".into());
    }
    if let Some(0) = limit {
        return Err("`limit` must be at least 1".into());
    }
    if total == 0 {
        return Ok("lines 1-0 of 0\n".into());
    }
    if start > total {
        return Err(format!("`offset` {start} is past the end ({total} lines)"));
    }
    let start_idx = start - 1;
    let end = limit.map(|n| (start_idx + n).min(total)).unwrap_or(total);
    let body = lines[start_idx..end].join("\n");
    Ok(format!("lines {start}-{end} of {total}\n{body}"))
}

fn search_replace(path: &Path, rel: &str, old: &str, new: &str) -> Result<String, String> {
    if old.is_empty() {
        return Err("`old_string` is empty".into());
    }
    if old == new {
        return Err("`old_string` and `new_string` are the same".into());
    }
    let text = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!(
                "`{rel}` does not exist. Use write_file to create it."
            ));
        }
        Err(e) => return Err(e.to_string()),
    };
    let count = text.match_indices(old).count();
    match count {
        0 => Err(format!(
            "`old_string` was not found in `{rel}`. Read the file and copy the exact text, including spaces and line breaks."
        )),
        1 => {
            let updated = text.replacen(old, new, 1);
            std::fs::write(path, &updated).map_err(|e| e.to_string())?;
            Ok(format!("Replaced 1 occurrence in `{rel}`."))
        }
        n => Err(format!(
            "`old_string` matched {n} times in `{rel}`. Include more surrounding lines so the snippet is unique."
        )),
    }
}

struct Walk {
    root: PathBuf,
    rules: Rules,
    dirs: usize,
}

fn walk_files(
    root: &Path,
    start: &Path,
    each: &mut dyn FnMut(&Path, &str) -> Result<(), String>,
) -> Result<(), String> {
    let root = root
        .canonicalize()
        .map_err(|e| format!("workspace folder is not accessible: {e}"))?;
    let start = if start.is_dir() {
        start.canonicalize().map_err(|e| e.to_string())?
    } else {
        start.to_path_buf()
    };
    let mut walk = Walk {
        rules: Rules::covering(&root, start.parent().unwrap_or(&root)),
        root,
        dirs: 0,
    };
    if start.is_file() {
        let rel = ignore::rel_path(&walk.root, &start);
        if !walk.rules.ignored(&rel, false) {
            each(&start, &rel)?;
        }
        return Ok(());
    }
    walk_dir(&mut walk, &start, each)
}

fn walk_dir(
    walk: &mut Walk,
    dir: &Path,
    each: &mut dyn FnMut(&Path, &str) -> Result<(), String>,
) -> Result<(), String> {
    if walk.dirs >= MAX_WALK_DIRS {
        return Ok(());
    }
    walk.dirs += 1;
    let rel_dir = ignore::rel_path(&walk.root, dir);
    let mark = walk.rules.add_dir(dir, &rel_dir);
    let entries = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
    for e in entries.filter_map(Result::ok) {
        let ft = e.file_type().map_err(|err| err.to_string())?;
        if ft.is_symlink() {
            continue;
        }
        let path = e.path();
        let rel = ignore::rel_path(&walk.root, &path);
        if ft.is_dir() {
            if walk.rules.ignored(&rel, true) {
                continue;
            }
            walk_dir(walk, &path, each)?;
        } else if ft.is_file() && !walk.rules.ignored(&rel, false) {
            each(&path, &rel)?;
        }
    }
    walk.rules.truncate(mark);
    Ok(())
}

fn glob_search(
    workspace: &Path,
    path: &str,
    pattern: &str,
    staged: Option<&dyn ReadThrough>,
) -> Result<String, String> {
    let re = ignore::glob_pattern(pattern)?;
    let start = resolve(workspace, path)?;
    let mut hits = Vec::new();
    let root = workspace.canonicalize().map_err(|e| e.to_string())?;
    walk_files(workspace, &start, &mut |_file, rel| {
        let local = match rel.strip_prefix(&format!("{}/", ignore::rel_path(&root, &start))) {
            Some(rest) => rest,
            None => rel,
        };
        // Match the workspace-relative path and the path relative to the start directory.
        if re.is_match(rel) || re.is_match(local) {
            hits.push(rel.to_string());
        }
        Ok(())
    })?;
    if let Some(view) = staged {
        for rel in view.staged_paths() {
            if hits.iter().any(|h| h == &rel) {
                continue;
            }
            if !path_under(&root, &start, &rel) {
                continue;
            }
            let local = match rel.strip_prefix(&format!("{}/", ignore::rel_path(&root, &start))) {
                Some(rest) => rest,
                None => rel.as_str(),
            };
            if re.is_match(&rel) || re.is_match(local) {
                hits.push(rel);
            }
        }
    }
    hits.sort();
    hits.dedup();
    let extra = hits.len().saturating_sub(MAX_GLOB_RESULTS);
    hits.truncate(MAX_GLOB_RESULTS);
    if hits.is_empty() {
        return Ok(format!("No files matched `{pattern}`."));
    }
    let mut out = hits.join("\n");
    if extra > 0 {
        out.push_str(&format!("\n… [{extra} more matches omitted]"));
    }
    Ok(out)
}

fn path_under(root: &Path, start: &Path, rel: &str) -> bool {
    let start_rel = ignore::rel_path(root, start);
    let start_key = if start_rel == "." {
        String::new()
    } else {
        start_rel
    };
    start_key.is_empty() || rel == start_key || rel.starts_with(&format!("{start_key}/"))
}

fn collect_grep(
    rel: &str,
    text: &str,
    re: &regex::Regex,
    hits: &mut Vec<String>,
    stopped: &mut bool,
) {
    if *stopped || text.as_bytes().contains(&0) {
        return;
    }
    for (n, line) in text.lines().enumerate() {
        if re.is_match(line) {
            let shown: String = line.chars().take(300).collect();
            hits.push(format!("{rel}:{}:{shown}", n + 1));
            if hits.len() >= MAX_GREP_MATCHES {
                *stopped = true;
                break;
            }
        }
    }
}

fn grep_search(
    workspace: &Path,
    path: &str,
    pattern: &str,
    glob: Option<&str>,
    staged: Option<&dyn ReadThrough>,
) -> Result<String, String> {
    if pattern.chars().count() > 200 {
        return Err("pattern is too long".into());
    }
    let re = Regex::new(pattern).map_err(|e| format!("invalid regular expression: {e}"))?;
    let file_re = match glob {
        Some(g) => Some(ignore::glob_pattern(g)?),
        None => None,
    };
    let start = resolve(workspace, path)?;
    let mut hits = Vec::new();
    let mut stopped = false;
    walk_files(workspace, &start, &mut |file, rel| {
        if stopped {
            return Ok(());
        }
        if file_re.as_ref().is_some_and(|g| !g.is_match(rel)) {
            return Ok(());
        }
        let text = if let Some(text) = staged.and_then(|s| s.staged(rel)) {
            text
        } else {
            match std::fs::read_to_string(file) {
                Ok(text) => text,
                Err(_) => return Ok(()),
            }
        };
        collect_grep(rel, &text, &re, &mut hits, &mut stopped);
        Ok(())
    })?;
    if let Some(view) = staged {
        let root = workspace.canonicalize().map_err(|e| e.to_string())?;
        for rel in view.staged_paths() {
            if stopped {
                break;
            }
            if workspace.join(&rel).is_file() {
                continue;
            }
            if !path_under(&root, &start, &rel) {
                continue;
            }
            if file_re.as_ref().is_some_and(|g| !g.is_match(&rel)) {
                continue;
            }
            if let Some(text) = view.staged(&rel) {
                collect_grep(&rel, &text, &re, &mut hits, &mut stopped);
            }
        }
    }
    if hits.is_empty() {
        return Ok(format!("No matches for `{pattern}`."));
    }
    let mut out = hits.join("\n");
    if stopped {
        out.push_str(&format!("\n… [stopped after {MAX_GREP_MATCHES} matches]"));
    }
    Ok(out)
}

pub struct ShellResult {
    pub ok: bool,
    pub code: String,
    pub stdout: String,
    pub stderr: String,
    /// Set when the process never produced output (timeout or spawn error).
    pub error: Option<String>,
}

async fn spawn_shell(
    ws: &Path,
    extra: &[PathBuf],
    cmd: &str,
    policy: ShellPolicy,
    timeout: Duration,
    env: &[(&str, &str)],
) -> Result<std::process::Output, String> {
    // Apps launched from Finder get a bare PATH, so on macOS use a login shell
    // to pick up Homebrew, nvm and the like from the user's profile.
    let status = policy.resolve();
    let (program, args) = shell_argv(ws, extra, cmd, status);
    let mut command = tokio::process::Command::new(&program);
    command
        .args(&args)
        .current_dir(ws)
        .envs(env.iter().copied())
        .kill_on_drop(true);
    if matches!(status, SandboxStatus::Active) {
        // A login shell writes history into $HOME, which the profile denies.
        command.env("HISTFILE", "/dev/null");
    }
    match tokio::time::timeout(timeout, command.output()).await {
        Err(_) => Err(format!("timed out after {}s", timeout.as_secs())),
        Ok(Err(e)) => Err(e.to_string()),
        Ok(Ok(out)) => Ok(out),
    }
}

/// Runs a command and returns the raw streams. Callers bound the text.
pub async fn shell_raw_with(ws: &Path, cmd: &str, policy: ShellPolicy) -> ShellResult {
    shell_raw_timeout(ws, cmd, policy, SHELL_TIMEOUT).await
}

/// Same as [`shell_raw_with`] with its own time limit, for long checks such as a test suite.
pub async fn shell_raw_timeout(
    ws: &Path,
    cmd: &str,
    policy: ShellPolicy,
    timeout: Duration,
) -> ShellResult {
    shell_raw_in(ws, &[], cmd, policy, timeout).await
}

/// Same as [`shell_raw_timeout`], with extra folders the sandbox lets the command write.
pub async fn shell_raw_in(
    ws: &Path,
    extra: &[PathBuf],
    cmd: &str,
    policy: ShellPolicy,
    timeout: Duration,
) -> ShellResult {
    shell_raw_env_in(ws, extra, cmd, policy, timeout, &[]).await
}

/// Environment entries are passed as data, never interpolated into shell code.
pub async fn shell_raw_env(
    ws: &Path,
    cmd: &str,
    policy: ShellPolicy,
    env: &[(&str, &str)],
) -> ShellResult {
    shell_raw_env_in(ws, &[], cmd, policy, SHELL_TIMEOUT, env).await
}

async fn shell_raw_env_in(
    ws: &Path,
    extra: &[PathBuf],
    cmd: &str,
    policy: ShellPolicy,
    timeout: Duration,
    env: &[(&str, &str)],
) -> ShellResult {
    match spawn_shell(ws, extra, cmd, policy, timeout, env).await {
        Err(e) => ShellResult {
            ok: false,
            code: "error".into(),
            stdout: String::new(),
            stderr: String::new(),
            error: Some(e),
        },
        Ok(out) => ShellResult {
            ok: out.status.success(),
            code: out
                .status
                .code()
                .map_or("signal".to_string(), |c| c.to_string()),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            error: None,
        },
    }
}

async fn run_shell(ws: &Path, extra: &[PathBuf], cmd: &str, policy: ShellPolicy) -> ToolOutput {
    let result = shell_raw_in(ws, extra, cmd, policy, SHELL_TIMEOUT).await;
    if let Some(e) = result.error {
        return ToolOutput::err(e);
    }
    let text = format!(
        "{}\nexit code: {}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        policy.card_note_with(extra),
        result.code,
        result.stdout,
        result.stderr
    );
    let mut text = truncate(text);
    if !result.ok && shell_syntax_error(&result.stderr) {
        text.push_str(SHELL_SYNTAX_NOTE);
    }
    ToolOutput {
        ok: result.ok,
        content: text,
    }
}

pub(crate) const SHELL_SYNTAX_NOTE: &str = "\n\n[Shell syntax recovery] The shell or interpreter rejected the syntax. Do not repeat the unchanged command. Read the source directly when that answers the question. For inline Python, avoid nested shell quotes: use a quoted heredoc (python3 <<'PY' followed by the code on separate lines and a closing PY line). Inspect string delimiters and parentheses before trying a corrected command. This error does not establish any fact about the requested result.";

fn shell_syntax_error(stderr: &str) -> bool {
    stderr.contains("SyntaxError:")
        || stderr.contains("syntax error near unexpected token")
        || stderr.contains("unexpected EOF while looking for matching")
}

async fn fetch_url(http: &reqwest::Client, url: &str) -> ToolOutput {
    let res = match http.get(url).timeout(Duration::from_secs(30)).send().await {
        Ok(r) => r,
        Err(e) => return ToolOutput::err(e.to_string()),
    };
    let status = res.status();
    let is_html = res
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("html"));
    match res.text().await {
        Ok(body) => {
            let text = if is_html { html_to_text(&body) } else { body };
            if status.is_success() {
                ToolOutput::ok(text)
            } else {
                ToolOutput::err(format!("HTTP {status}\n{}", truncate(text)))
            }
        }
        Err(e) => ToolOutput::err(e.to_string()),
    }
}

/// Rough HTML-to-text: drops script/style blocks and tags, collapses blank lines.
pub fn html_to_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let lower = html.to_ascii_lowercase();
    let mut i = 0;
    let bytes = html.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'<' {
            for skip in ["script", "style"] {
                if lower[i + 1..].starts_with(skip) {
                    let close = format!("</{skip}");
                    if let Some(end) = lower[i..].find(&close) {
                        i += end;
                    }
                }
            }
            match html[i..].find('>') {
                Some(end) => {
                    i += end + 1;
                    out.push(' ');
                }
                None => break,
            }
        } else {
            let next = html[i..].find('<').map_or(html.len(), |n| i + n);
            out.push_str(&html[i..next]);
            i = next;
        }
    }
    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    decoded
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn truncate(mut s: String) -> String {
    if s.len() > MAX_OUTPUT {
        let mut cut = MAX_OUTPUT;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        let total = s.len();
        s.truncate(cut);
        s.push_str(&format!("\n… [truncated, {total} bytes total]"));
    }
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn syntax_feedback_does_not_treat_ordinary_failures_as_parse_errors() {
        for stderr in [
            "SyntaxError: unterminated string literal",
            "bash: syntax error near unexpected token `)'",
            "unexpected EOF while looking for matching quote",
        ] {
            assert!(super::shell_syntax_error(stderr));
        }
        for stderr in [
            "Permission denied",
            "AssertionError: expected 2",
            "command timed out",
            "command not found",
        ] {
            assert!(!super::shell_syntax_error(stderr));
        }
    }
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("oh-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn resolve_stays_inside_workspace() {
        let ws = tmp();
        std::fs::write(ws.join("a.txt"), "x").unwrap();
        assert!(resolve(&ws, "a.txt").is_ok());
        assert!(resolve(&ws, "new/dir/b.txt").is_ok());
        assert!(resolve(&ws, "./sub/../a.txt").is_ok());
        assert!(resolve(&ws, "../escape.txt").is_err());
        assert!(resolve(&ws, "/etc/passwd").is_err());
        assert!(resolve(&ws, "sub/../../escape").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn resolve_blocks_symlink_escape() {
        let ws = tmp();
        let outside = tmp();
        std::os::unix::fs::symlink(&outside, ws.join("link")).unwrap();
        assert!(resolve(&ws, "link/secret.txt").is_err());
    }

    fn project() -> PathBuf {
        let d = tmp();
        std::fs::write(d.join(".gitignore"), "ignored.log\nnode_modules/\n").unwrap();
        std::fs::write(d.join("main.rs"), "fn main() {}\nfn helper() {}\n").unwrap();
        std::fs::write(d.join("ignored.log"), "secret-log").unwrap();
        std::fs::create_dir_all(d.join("node_modules/pkg")).unwrap();
        std::fs::write(d.join("node_modules/pkg/index.js"), "module.exports = 1;\n").unwrap();
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("src/lib.rs"), "pub fn answer() -> i32 { 42 }\n").unwrap();
        d
    }

    #[tokio::test]
    async fn list_dir_hides_gitignore_entries() {
        let ws = project();
        let http = reqwest::Client::new();
        let l = execute("list_dir", &json!({"path": "."}), Some(&ws), &http).await;
        assert!(l.ok, "{}", l.content);
        assert!(l.content.contains("main.rs"));
        assert!(l.content.contains("src/"));
        assert!(!l.content.contains("node_modules"));
        assert!(!l.content.contains("ignored.log"));
        assert!(l.content.contains("ignored)"));
    }

    #[tokio::test]
    async fn grep_skips_ignored_and_stays_inside() {
        let ws = project();
        let http = reqwest::Client::new();
        let g = execute(
            "grep",
            &json!({"pattern": "fn ", "glob": "*.rs"}),
            Some(&ws),
            &http,
        )
        .await;
        assert!(g.ok, "{}", g.content);
        assert!(g.content.contains("main.rs:1:"));
        assert!(g.content.contains("src/lib.rs:1:"));
        assert!(!g.content.contains("node_modules"));
        let hidden = execute("grep", &json!({"pattern": "secret-log"}), Some(&ws), &http).await;
        assert!(hidden.ok, "{}", hidden.content);
        assert!(hidden.content.contains("No matches"));
        let escaped = execute(
            "grep",
            &json!({"pattern": "root", "path": "../"}),
            Some(&ws),
            &http,
        )
        .await;
        assert!(!escaped.ok);
        assert!(escaped.content.contains("outside"));
    }

    #[tokio::test]
    async fn glob_finds_rust_files_only() {
        let ws = project();
        let http = reqwest::Client::new();
        let g = execute("glob", &json!({"pattern": "*.rs"}), Some(&ws), &http).await;
        assert!(g.ok, "{}", g.content);
        assert!(g.content.contains("main.rs"));
        assert!(g.content.contains("src/lib.rs"));
        assert!(!g.content.contains("node_modules"));
        assert!(!g.content.contains("ignored.log"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn grep_does_not_follow_symlink_escape() {
        let ws = project();
        let outside = tmp();
        std::fs::write(outside.join("secret.txt"), "outside-secret").unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), ws.join("link.txt")).unwrap();
        let http = reqwest::Client::new();
        let g = execute(
            "grep",
            &json!({"pattern": "outside-secret"}),
            Some(&ws),
            &http,
        )
        .await;
        assert!(g.ok, "{}", g.content);
        assert!(g.content.contains("No matches"), "{}", g.content);
        assert!(!g.content.contains("link.txt"), "{}", g.content);
    }

    #[tokio::test]
    async fn read_file_offset_and_limit() {
        let ws = project();
        let http = reqwest::Client::new();
        let whole = execute("read_file", &json!({"path": "main.rs"}), Some(&ws), &http).await;
        assert_eq!(whole.content, "fn main() {}\nfn helper() {}\n");
        let ranged = execute(
            "read_file",
            &json!({"path": "main.rs", "offset": 2, "limit": 1}),
            Some(&ws),
            &http,
        )
        .await;
        assert!(ranged.ok, "{}", ranged.content);
        assert!(ranged.content.starts_with("lines 2-2 of 2\n"));
        assert!(ranged.content.contains("fn helper() {}"));
        assert!(!ranged.content.contains("fn main()"));
        let past = execute(
            "read_file",
            &json!({"path": "main.rs", "offset": 9}),
            Some(&ws),
            &http,
        )
        .await;
        assert!(!past.ok);
        assert!(past.content.contains("past the end"));
    }

    #[tokio::test]
    async fn search_replace_is_exact_and_unique() {
        let ws = project();
        let http = reqwest::Client::new();
        let missing = execute(
            "search_replace",
            &json!({"path": "main.rs", "old_string": "nope", "new_string": "x"}),
            Some(&ws),
            &http,
        )
        .await;
        assert!(!missing.ok);
        assert!(missing.content.contains("not found"));
        let ambiguous = execute(
            "search_replace",
            &json!({"path": "main.rs", "old_string": "fn ", "new_string": "fun "}),
            Some(&ws),
            &http,
        )
        .await;
        assert!(!ambiguous.ok, "{}", ambiguous.content);
        assert!(ambiguous.content.contains("2 times"));
        assert!(
            std::fs::read_to_string(ws.join("main.rs"))
                .unwrap()
                .contains("fn main()")
        );
        let ok = execute(
            "search_replace",
            &json!({"path": "main.rs", "old_string": "fn helper() {}", "new_string": "fn helper() { 1 }"}),
            Some(&ws),
            &http,
        )
        .await;
        assert!(ok.ok, "{}", ok.content);
        let text = std::fs::read_to_string(ws.join("main.rs")).unwrap();
        assert!(text.contains("fn helper() { 1 }"));
        assert!(text.contains("fn main() {}"));
        let created = execute(
            "search_replace",
            &json!({"path": "new.rs", "old_string": "a", "new_string": "b"}),
            Some(&ws),
            &http,
        )
        .await;
        assert!(!created.ok);
        assert!(created.content.contains("write_file"));
    }

    #[test]
    fn a_folder_path_without_its_first_slash_still_means_the_folder() {
        let ws = tmp().join("chats").join("one");
        std::fs::create_dir_all(&ws).unwrap();
        let root = ws.canonicalize().unwrap();
        let bare = ws.to_str().unwrap().trim_start_matches('/').to_string();
        let page = resolve(&ws, &format!("{bare}/todo.html")).unwrap();
        assert_eq!(page, root.join("todo.html"));
        // It opens no way out.
        assert!(resolve(&ws, &format!("{bare}/../../x")).is_err());
        assert!(resolve(&ws, &format!("{bare}-other/x")).is_ok_and(|p| p.starts_with(&root)));
        // A folder that is really there wins.
        let first = bare.split('/').next().unwrap();
        std::fs::create_dir_all(ws.join(first)).unwrap();
        let inside = resolve(&ws, &format!("{bare}/todo.html")).unwrap();
        assert_eq!(inside, root.join(&bare).join("todo.html"));
    }

    #[tokio::test]
    async fn file_tools_roundtrip() {
        let ws = tmp();
        let http = reqwest::Client::new();
        let w = execute(
            "write_file",
            &json!({"path": "notes/hi.md", "content": "hello"}),
            Some(&ws),
            &http,
        )
        .await;
        assert!(w.ok, "{}", w.content);
        assert!(w.content.contains("not a summary"), "{}", w.content);
        // Only for a new text to read: not a rewrite, and not code.
        let other = tmp();
        for (ws, path) in [(&ws, "notes/hi.md"), (&other, "a.py")] {
            let args = json!({"path": path, "content": "hello"});
            let again = execute("write_file", &args, Some(ws), &http).await;
            assert!(!again.content.contains("not a summary"), "{path}");
        }
        let r = execute(
            "read_file",
            &json!({"path": "notes/hi.md"}),
            Some(&ws),
            &http,
        )
        .await;
        assert_eq!(r.content, "hello");
        let l = execute("list_dir", &json!({"path": "."}), Some(&ws), &http).await;
        assert_eq!(l.content, "notes/");
        let bad = execute("read_file", &json!({"path": "../x"}), Some(&ws), &http).await;
        assert!(!bad.ok);
    }

    #[tokio::test]
    async fn tools_need_a_workspace() {
        let out = execute(
            "list_dir",
            &json!({"path": "."}),
            None,
            &reqwest::Client::new(),
        )
        .await;
        assert!(!out.ok);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn shell_runs_in_workspace() {
        let ws = tmp();
        let out = execute(
            "run_shell",
            &json!({"command": "pwd; exit 3"}),
            Some(&ws),
            &reqwest::Client::new(),
        )
        .await;
        assert!(!out.ok);
        assert!(out.content.contains("exit code: 3"));
        let ws_name = ws.canonicalize().unwrap();
        assert!(
            out.content
                .contains(ws_name.file_name().unwrap().to_str().unwrap())
        );
    }

    #[tokio::test]
    async fn file_tools_work_in_an_allowed_folder_by_absolute_path() {
        let ws = tmp();
        let other = tmp();
        let http = reqwest::Client::new();
        let target = other.join("notes/a.md");
        let args = json!({"path": target.to_string_lossy(), "content": "hello"});
        let refused = execute_in(
            "write_file",
            &args,
            Some(&ws),
            &[],
            &http,
            ShellPolicy { enabled: false },
            None,
        )
        .await;
        assert!(!refused.ok, "{}", refused.content);
        let wrote = execute_in(
            "write_file",
            &args,
            Some(&ws),
            std::slice::from_ref(&other),
            &http,
            ShellPolicy { enabled: false },
            None,
        )
        .await;
        assert!(wrote.ok, "{}", wrote.content);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "hello");
        let listed = execute_in(
            "list_dir",
            &json!({"path": other.to_string_lossy()}),
            Some(&ws),
            std::slice::from_ref(&other),
            &http,
            ShellPolicy { enabled: false },
            None,
        )
        .await;
        assert!(
            listed.ok && listed.content.contains("notes"),
            "{}",
            listed.content
        );
        // Relative paths still mean the chat's own folder.
        let rel = execute_in(
            "read_file",
            &json!({"path": "notes/a.md"}),
            Some(&ws),
            std::slice::from_ref(&other),
            &http,
            ShellPolicy { enabled: false },
            None,
        )
        .await;
        assert!(!rel.ok);
    }

    #[test]
    fn seatbelt_profile_adds_allowed_folders_and_denies_credentials() {
        let ws = tmp();
        let extra = tmp().join("project");
        let profile = seatbelt_profile_in(&ws, std::slice::from_ref(&extra));
        assert!(profile.contains(&format!("(subpath {})", sb_quote(&extra.to_string_lossy()))));
        let home = crate::folders::home();
        let ssh = home.join(".ssh");
        let deny_at = profile.rfind("(deny file-write*").unwrap();
        let allow_at = profile.find("(allow file-write*").unwrap();
        assert!(deny_at > allow_at, "the deny comes last so it wins");
        assert!(profile[deny_at..].contains(&*ssh.to_string_lossy()));
        assert!(profile[deny_at..].contains(".zshrc"));
    }

    #[test]
    fn seatbelt_profile_reopens_caches_and_app_worktrees_only() {
        let data = tmp().join("Library/Application Support/outrein");
        crate::folders::set_app_data_dir(&data);
        let roots = crate::folders::app_workspace_roots();
        let wt = roots[0].join("app-goal-x");
        std::fs::create_dir_all(&wt).unwrap();
        let profile = seatbelt_profile_in(&wt, &[]);
        let last = &profile[profile.rfind("(allow file-write*").unwrap()..];
        let deny_at = profile.rfind("(deny file-write*").unwrap();
        assert!(
            profile.rfind("(allow file-write*").unwrap() > deny_at,
            "the reopen comes after the denies"
        );
        let home = crate::folders::home();
        assert!(
            last.contains(&*home.join(".npm").to_string_lossy()),
            "{last}"
        );
        assert!(
            last.contains(&*home.join(".cargo/registry").to_string_lossy()),
            "{last}"
        );
        assert!(
            last.contains(&*wt.canonicalize().unwrap().to_string_lossy()),
            "{last}"
        );
        for closed in [
            ".ssh",
            ".cargo/bin",
            ".npmrc",
            ".config",
            "Library/Keychains",
        ] {
            let p = home.join(closed).to_string_lossy().into_owned();
            assert!(
                !last.contains(&format!("{p}\"")),
                "{closed} must stay closed: {last}"
            );
        }
        // A workspace of the person's own is not reopened past the denies.
        let own = tmp();
        let profile = seatbelt_profile_in(&own, &[]);
        let last = &profile[profile.rfind("(allow file-write*").unwrap()..];
        assert!(!last.contains(&*own.to_string_lossy()), "{last}");
    }

    #[test]
    fn strips_html() {
        let t = html_to_text(
            "<html><head><style>p{}</style><script>var a='<b>';</script></head><body><p>Hi &amp; bye</p>\n<p>two</p></body></html>",
        );
        assert_eq!(t, "Hi & bye\ntwo");
    }

    #[test]
    fn truncates_on_char_boundary() {
        let s = "é".repeat(MAX_OUTPUT);
        let t = truncate(s);
        assert!(t.contains("truncated"));
    }

    #[test]
    fn every_tool_has_a_definition() {
        assert_eq!(ollama_tool_defs().len(), specs().len());
        assert_eq!(default_permission("run_shell"), Permission::Ask);
        assert_eq!(default_permission("read_file"), Permission::Allow);
        assert_eq!(default_permission("search_code"), Permission::Allow);
    }

    #[test]
    fn sandbox_status_follows_the_platform_and_the_binary() {
        assert_eq!(resolve_sandbox(false, true, true), SandboxStatus::Off);
        assert!(matches!(
            resolve_sandbox(true, false, true),
            SandboxStatus::Unsupported(_)
        ));
        assert!(matches!(
            resolve_sandbox(true, true, false),
            SandboxStatus::Unsupported(_)
        ));
        assert_eq!(resolve_sandbox(true, true, true), SandboxStatus::Active);
        assert!(ShellPolicy::from_setting(Some("on")).enabled);
        assert!(!ShellPolicy::from_setting(Some("off")).enabled);
        assert_eq!(
            ShellPolicy::from_setting(None).enabled,
            cfg!(target_os = "macos")
        );
    }

    #[test]
    fn seatbelt_profile_allows_workspace_temp_and_dev_null_only() {
        let ws = tmp();
        let nested = ws.join("sub dir");
        std::fs::create_dir_all(&nested).unwrap();
        let profile = seatbelt_profile(&nested);
        assert!(profile.contains("(deny file-write*)"), "{profile}");
        assert!(profile.contains("(allow default)"));
        assert!(profile.contains("(literal \"/dev/null\")"));
        assert!(profile.contains("/tmp") || profile.contains("temp"));
        let canon = nested.canonicalize().unwrap();
        let shown = canon.to_str().unwrap();
        assert!(profile.contains(shown), "{profile}");
        let (program, args) = shell_argv(&nested, &[], "echo hi", SandboxStatus::Active);
        assert_eq!(program, "/usr/bin/sandbox-exec");
        assert_eq!(args[0], "-p");
        assert!(args[1].contains(shown));
        assert_eq!(*args.last().unwrap(), "echo hi");
        let (plain, plain_args) = shell_argv(&nested, &[], "echo hi", SandboxStatus::Off);
        assert_ne!(plain, "/usr/bin/sandbox-exec");
        assert_eq!(plain_args.last().unwrap(), "echo hi");
        let (fallback, _) = shell_argv(
            &nested,
            &[],
            "echo hi",
            SandboxStatus::Unsupported(
                "Seatbelt sandboxing is macOS-only, so this command runs unsandboxed.",
            ),
        );
        assert_ne!(fallback, "/usr/bin/sandbox-exec");
    }

    #[tokio::test]
    async fn a_missing_file_shows_what_is_there() {
        let ws = tmp();
        std::fs::create_dir_all(ws.join("src")).unwrap();
        std::fs::write(ws.join("src/game.js"), "x").unwrap();
        std::fs::write(ws.join("package.json"), "{}").unwrap();
        let http = reqwest::Client::new();
        let out = execute(
            "read_file",
            &json!({"path": "app/page.tsx"}),
            Some(&ws),
            &http,
        )
        .await;
        assert!(!out.ok);
        assert!(
            out.content.contains("`app/page.tsx` does not exist"),
            "{}",
            out.content
        );
        assert!(out.content.contains("package.json"), "{}", out.content);
        assert!(out.content.contains("src/"), "{}", out.content);
        let nested = execute(
            "read_file",
            &json!({"path": "src/nope.js"}),
            Some(&ws),
            &http,
        )
        .await;
        assert!(
            nested.content.contains("`src` contains"),
            "{}",
            nested.content
        );
        assert!(nested.content.contains("game.js"), "{}", nested.content);
    }

    #[test]
    fn commands_run_in_bash_with_the_command_last() {
        let (shell, args) = shell_command("echo ===");
        assert_eq!(args.last().unwrap(), "echo ===");
        if cfg!(target_os = "macos") {
            assert_eq!(shell, "/bin/zsh");
            assert!(args[1].contains("/bin/bash"));
        } else if Path::new("/bin/bash").is_file() {
            assert_eq!(shell, "/bin/bash");
        }
    }

    #[tokio::test]
    async fn bash_words_that_zsh_rejects_run_fine() {
        let ws = tmp();
        let policy = ShellPolicy { enabled: false };
        let out = execute_with(
            "run_shell",
            &json!({"command": "echo ===; echo a*nomatch*; echo done"}),
            Some(&ws),
            &reqwest::Client::new(),
            policy,
        )
        .await;
        assert!(out.ok, "{}", out.content);
        assert!(out.content.contains("==="), "{}", out.content);
        assert!(out.content.contains("done"), "{}", out.content);
    }

    #[tokio::test]
    async fn shell_reports_when_sandboxing_is_not_applied() {
        let ws = tmp();
        let policy = ShellPolicy { enabled: true };
        let out = execute_with(
            "run_shell",
            &json!({"command": "echo hello-sandbox"}),
            Some(&ws),
            &reqwest::Client::new(),
            policy,
        )
        .await;
        assert!(out.content.contains("hello-sandbox"), "{}", out.content);
        let status = policy.resolve();
        match status {
            SandboxStatus::Active => {
                assert!(out.ok, "{}", out.content);
                assert!(out.content.contains("Sandboxed"), "{}", out.content);
            }
            SandboxStatus::Off | SandboxStatus::Unsupported(_) => {
                assert!(out.ok, "{}", out.content);
                assert!(out.content.contains("Unsandboxed"), "{}", out.content);
            }
        }
    }

    /// The goal that failed on a real Mac: `npm ci` in a worktree under
    /// `~/Library/Application Support`, writing npm's cache in `~/.npm`.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn seatbelt_lets_an_app_worktree_and_the_npm_cache_be_written() {
        if !sandbox_exec_available() {
            return;
        }
        let home = crate::folders::home();
        let data = home.join(format!(
            "Library/Application Support/oh-sandbox-test-{}",
            uuid::Uuid::new_v4()
        ));
        crate::folders::set_app_data_dir(&data);
        let wt = crate::folders::app_workspace_roots()[0].join("goal-x");
        std::fs::create_dir_all(&wt).unwrap();
        let probe = format!(".npm/_oh-sandbox-probe-{}", uuid::Uuid::new_v4());
        let policy = ShellPolicy { enabled: true };
        let out = execute_with(
            "run_shell",
            &json!({"command": format!("mkdir -p node_modules/x && printf ok > node_modules/x/a && mkdir -p ~/.npm && printf ok > ~/{probe}")}),
            Some(&wt),
            &reqwest::Client::new(),
            policy,
        )
        .await;
        let wrote_cache = home.join(&probe).exists();
        let _ = std::fs::remove_file(home.join(&probe));
        assert!(out.ok, "{}", out.content);
        assert!(wt.join("node_modules/x/a").exists());
        assert!(wrote_cache);
        // The rest of ~/Library stays closed.
        let denied = execute_with(
            "run_shell",
            &json!({"command": "printf no > ~/Library/oh-sandbox-escape"}),
            Some(&wt),
            &reqwest::Client::new(),
            policy,
        )
        .await;
        let escaped = home.join("Library/oh-sandbox-escape").exists();
        let _ = std::fs::remove_file(home.join("Library/oh-sandbox-escape"));
        let _ = std::fs::remove_dir_all(&data);
        assert!(!denied.ok && !escaped, "{}", denied.content);
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn seatbelt_keeps_the_files_that_steer_git_closed() {
        if !can_sandbox() {
            return;
        }
        let Some(ws) = crate::git::tests::repo() else {
            return;
        };
        let policy = ShellPolicy { enabled: true };
        let sh = async |cmd: &str| shell_raw_with(&ws, cmd, policy).await;
        for cmd in [
            "git config core.fsmonitor /tmp/x",
            "echo x > .git/HOOKS/pre-commit",
            "ln -s /tmp .git/commondir",
            "mv .git g2",
            "rm -rf .git/hooks",
        ] {
            assert!(!sh(cmd).await.ok, "{cmd}");
        }
        // Everyday git still works, and so does starting a repository.
        for cmd in [
            "echo new > n.txt && git add n.txt && git commit -qm n",
            "git switch -qc side && git switch -q main && git merge -q side",
            "git init -q fresh && git -C fresh config user.name x",
        ] {
            let out = sh(cmd).await;
            assert!(out.ok, "{cmd}: {}", out.stderr);
        }
        // A settings change the person approved goes through.
        let out = with_git_settings(sh("git config user.name Approved")).await;
        assert!(out.ok, "{}", out.stderr);
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn seatbelt_blocks_writes_outside_the_workspace() {
        if !sandbox_exec_available() {
            return;
        }
        let ws = tmp();
        let policy = ShellPolicy { enabled: true };
        let inside = execute_with(
            "run_shell",
            &json!({"command": "printf hi > inside.txt"}),
            Some(&ws),
            &reqwest::Client::new(),
            policy,
        )
        .await;
        assert!(inside.ok, "{}", inside.content);
        assert_eq!(
            std::fs::read_to_string(ws.join("inside.txt")).unwrap(),
            "hi"
        );

        let escape = std::env::temp_dir().join(format!("oh-escape-{}", uuid::Uuid::new_v4()));
        // A path outside the workspace that is also outside /tmp would be blocked,
        // but temp itself is allowed. Write into $HOME instead.
        let home = std::env::var("HOME").unwrap_or_else(|_| "/var/root".into());
        let outside =
            PathBuf::from(&home).join(format!("oh-sandbox-escape-{}", uuid::Uuid::new_v4()));
        let _ = std::fs::remove_file(&escape);
        let cmd = format!("printf hi > {}", sb_quote_for_shell(&outside));
        let blocked = execute_with(
            "run_shell",
            &json!({"command": cmd}),
            Some(&ws),
            &reqwest::Client::new(),
            policy,
        )
        .await;
        assert!(
            !outside.exists(),
            "sandbox allowed a write to {}: {}",
            outside.display(),
            blocked.content
        );
        let _ = std::fs::remove_file(&outside);
    }

    #[cfg(target_os = "macos")]
    fn sb_quote_for_shell(path: &Path) -> String {
        let s = path.to_string_lossy();
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}
