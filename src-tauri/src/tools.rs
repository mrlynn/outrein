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
            description: "Run a shell command with the workspace as the working directory. Returns exit code, stdout and stderr. Times out after 60 seconds.",
            risk: "Runs any command as you. It starts in the workspace but is not sandboxed.",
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

/// The `tools` array in Ollama's / OpenAI's request format.
pub fn ollama_tool_defs() -> Vec<Value> {
    specs()
        .into_iter()
        .map(|s| {
            json!({
                "type": "function",
                "function": { "name": s.name, "description": s.description, "parameters": s.parameters }
            })
        })
        .collect()
}

pub fn default_permission(name: &str) -> Permission {
    specs()
        .into_iter()
        .find(|s| s.name == name)
        .map(|s| s.default_permission)
        .unwrap_or(Permission::Ask)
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

pub async fn execute(
    name: &str,
    args: &Value,
    workspace: Option<&Path>,
    http: &reqwest::Client,
) -> ToolOutput {
    let str_arg = |k: &str| arg_str(args, k);
    let needs_ws = || workspace.ok_or("no workspace folder is set for this chat");

    match name {
        "list_dir" => {
            let (Ok(ws), Some(p)) = (needs_ws(), str_arg("path")) else {
                return ToolOutput::err("needs a workspace and a `path`");
            };
            match resolve(ws, p).and_then(|dir| list_dir(ws, &dir)) {
                Ok(s) => ToolOutput::ok(s),
                Err(e) => ToolOutput::err(e),
            }
        }
        "glob" => {
            let (Ok(ws), Some(pattern)) = (needs_ws(), str_arg("pattern")) else {
                return ToolOutput::err("needs a workspace and a `pattern`");
            };
            glob_search(ws, str_arg("path").unwrap_or("."), pattern)
                .map_or_else(ToolOutput::err, ToolOutput::ok)
        }
        "grep" => {
            let (Ok(ws), Some(pattern)) = (needs_ws(), str_arg("pattern")) else {
                return ToolOutput::err("needs a workspace and a `pattern`");
            };
            grep_search(ws, str_arg("path").unwrap_or("."), pattern, str_arg("glob"))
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
            match resolve(ws, p).and_then(|f| read_ranged(&f, offset, limit)) {
                Ok(s) => ToolOutput::ok(s),
                Err(e) => ToolOutput::err(e),
            }
        }
        "write_file" => {
            let (Ok(ws), Some(p), Some(content)) =
                (needs_ws(), str_arg("path"), str_arg("content"))
            else {
                return ToolOutput::err("needs a workspace, a `path` and `content`");
            };
            let res = resolve(ws, p).and_then(|f| {
                if let Some(parent) = f.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                std::fs::write(&f, content).map_err(|e| e.to_string())
            });
            match res {
                Ok(()) => ToolOutput::ok(format!("Wrote {} bytes to {p}", content.len())),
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
            run_shell(ws, cmd).await
        }
        "fetch_url" => match str_arg("url") {
            Some(url) if url.starts_with("http://") || url.starts_with("https://") => {
                fetch_url(http, url).await
            }
            _ => ToolOutput::err("`url` must start with http:// or https://"),
        },
        other => ToolOutput::err(format!("unknown tool `{other}`")),
    }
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

fn list_dir(workspace: &Path, dir: &Path) -> Result<String, String> {
    let root = workspace
        .canonicalize()
        .map_err(|e| format!("workspace folder is not accessible: {e}"))?;
    let dir = dir
        .canonicalize()
        .map_err(|e| format!("folder is not accessible: {e}"))?;
    let rules = Rules::covering(&root, &dir);
    let mut hidden = 0usize;
    let mut entries: Vec<String> = Vec::new();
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

fn read_ranged(path: &Path, offset: Option<usize>, limit: Option<usize>) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let ranged = offset.is_some() || limit.is_some();
    if !ranged {
        if text.len() <= MAX_OUTPUT {
            return Ok(text);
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

fn glob_search(workspace: &Path, path: &str, pattern: &str) -> Result<String, String> {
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

fn grep_search(
    workspace: &Path,
    path: &str,
    pattern: &str,
    glob: Option<&str>,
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
        let Ok(text) = std::fs::read_to_string(file) else {
            return Ok(());
        };
        if text.as_bytes().contains(&0) {
            return Ok(());
        }
        for (n, line) in text.lines().enumerate() {
            if re.is_match(line) {
                let shown: String = line.chars().take(300).collect();
                hits.push(format!("{rel}:{}:{shown}", n + 1));
                if hits.len() >= MAX_GREP_MATCHES {
                    stopped = true;
                    break;
                }
            }
        }
        Ok(())
    })?;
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

async fn spawn_shell(ws: &Path, cmd: &str) -> Result<std::process::Output, String> {
    // Apps launched from Finder get a bare PATH, so on macOS use a login shell
    // to pick up Homebrew, nvm and the like from the user's profile.
    #[cfg(target_os = "macos")]
    let (shell, flag) = ("/bin/zsh", "-lc");
    #[cfg(not(target_os = "macos"))]
    let (shell, flag) = ("/bin/sh", "-c");
    let mut command = tokio::process::Command::new(shell);
    command
        .arg(flag)
        .arg(cmd)
        .current_dir(ws)
        .kill_on_drop(true);
    match tokio::time::timeout(SHELL_TIMEOUT, command.output()).await {
        Err(_) => Err(format!("timed out after {}s", SHELL_TIMEOUT.as_secs())),
        Ok(Err(e)) => Err(e.to_string()),
        Ok(Ok(out)) => Ok(out),
    }
}

/// Runs a command and returns the raw streams. Callers bound the text.
pub async fn shell_raw(ws: &Path, cmd: &str) -> ShellResult {
    match spawn_shell(ws, cmd).await {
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

async fn run_shell(ws: &Path, cmd: &str) -> ToolOutput {
    let result = shell_raw(ws, cmd).await;
    if let Some(e) = result.error {
        return ToolOutput::err(e);
    }
    let text = format!(
        "exit code: {}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        result.code, result.stdout, result.stderr
    );
    ToolOutput {
        ok: result.ok,
        content: truncate(text),
    }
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
    }
}
