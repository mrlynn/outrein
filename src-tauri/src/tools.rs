//! Built-in tools the agent can call. Every file and shell tool is confined to
//! the conversation's workspace folder; nothing runs without a workspace.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Output beyond this many bytes is cut so it doesn't flood a small context window.
const MAX_OUTPUT: usize = 16 * 1024;
const SHELL_TIMEOUT: Duration = Duration::from_secs(60);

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
            description: "List files and folders at a path inside the workspace. Use \".\" for the workspace root.",
            risk: "Reads file names in the workspace.",
            default_permission: Permission::Allow,
            parameters: json!({
                "type": "object",
                "required": ["path"],
                "properties": { "path": { "type": "string", "description": "Path relative to the workspace" } }
            }),
        },
        ToolSpec {
            name: "read_file",
            description: "Read a UTF-8 text file inside the workspace.",
            risk: "Reads file contents in the workspace.",
            default_permission: Permission::Allow,
            parameters: json!({
                "type": "object",
                "required": ["path"],
                "properties": { "path": { "type": "string", "description": "Path relative to the workspace" } }
            }),
        },
        ToolSpec {
            name: "write_file",
            description: "Create or overwrite a text file inside the workspace. Creates parent folders as needed.",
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

pub async fn execute(
    name: &str,
    args: &Value,
    workspace: Option<&Path>,
    http: &reqwest::Client,
) -> ToolOutput {
    let str_arg = |k: &str| args.get(k).and_then(Value::as_str);
    let needs_ws = || workspace.ok_or("no workspace folder is set for this chat");

    match name {
        "list_dir" => {
            let (Ok(ws), Some(p)) = (needs_ws(), str_arg("path")) else {
                return ToolOutput::err("needs a workspace and a `path`");
            };
            match resolve(ws, p) {
                Ok(dir) => list_dir(&dir).map_or_else(ToolOutput::err, ToolOutput::ok),
                Err(e) => ToolOutput::err(e),
            }
        }
        "read_file" => {
            let (Ok(ws), Some(p)) = (needs_ws(), str_arg("path")) else {
                return ToolOutput::err("needs a workspace and a `path`");
            };
            match resolve(ws, p)
                .and_then(|f| std::fs::read_to_string(&f).map_err(|e| e.to_string()))
            {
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

fn list_dir(dir: &Path) -> Result<String, String> {
    let mut entries: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                format!("{name}/")
            } else {
                name
            }
        })
        .collect();
    entries.sort();
    if entries.is_empty() {
        Ok("(empty)".into())
    } else {
        Ok(entries.join("\n"))
    }
}

async fn run_shell(ws: &Path, cmd: &str) -> ToolOutput {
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
        Err(_) => ToolOutput::err(format!("timed out after {}s", SHELL_TIMEOUT.as_secs())),
        Ok(Err(e)) => ToolOutput::err(e.to_string()),
        Ok(Ok(out)) => {
            let code = out
                .status
                .code()
                .map_or("signal".to_string(), |c| c.to_string());
            let text = format!(
                "exit code: {code}\n--- stdout ---\n{}\n--- stderr ---\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            ToolOutput {
                ok: out.status.success(),
                content: truncate(text),
            }
        }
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
