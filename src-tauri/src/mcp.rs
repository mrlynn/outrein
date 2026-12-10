//! MCP client: launches configured stdio servers and exposes their tools to the
//! agent. Uses the official `rmcp` SDK, which speaks both the current stateless
//! protocol (server/discover) and the older initialize handshake.

use std::collections::HashMap;
use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, ClientCapabilities, ClientConfig, Implementation, ProtocolVersion, Tool,
};
use rmcp::service::RunningService;
use rmcp::transport::{ConfigureCommandExt, TokioChildProcess};
use rmcp::{ClientLifecycleMode, ClientServiceExt, RoleClient};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::error::{AppError, AppResult};

/// Separates server and tool in the names the model sees, e.g. `github__create_issue`.
pub const SEP: &str = "__";
const MAX_OUTPUT: usize = 16 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ServerConfig {
    pub id: String,
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum ServerStatus {
    Stopped,
    Starting,
    #[serde(rename_all = "camelCase")]
    Running {
        server_name: Option<String>,
        protocol_version: String,
        tool_count: usize,
    },
    Failed {
        error: String,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpTool {
    /// Name the model calls, `<server>__<tool>`.
    pub exposed_name: String,
    pub server_id: String,
    pub server_name: String,
    pub tool_name: String,
    pub description: String,
    #[serde(skip)]
    pub input_schema: Value,
}

struct Connection {
    service: RunningService<RoleClient, ClientConfig>,
    tools: Vec<McpTool>,
}

#[derive(Default)]
pub struct McpManager {
    connections: Mutex<HashMap<String, Arc<Connection>>>,
    status: std::sync::Mutex<HashMap<String, ServerStatus>>,
    /// PATH from the user's login shell, so `npx`, `uvx` etc. resolve when the
    /// app is launched from Finder.
    path: std::sync::OnceLock<Option<String>>,
}

impl McpManager {
    pub fn status(&self, id: &str) -> ServerStatus {
        self.status
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .unwrap_or(ServerStatus::Stopped)
    }

    fn set_status(&self, id: &str, s: ServerStatus) {
        self.status.lock().unwrap().insert(id.to_string(), s);
    }

    fn login_path(&self) -> Option<String> {
        self.path
            .get_or_init(|| {
                if !cfg!(target_os = "macos") {
                    return None;
                }
                let out = std::process::Command::new("/bin/zsh")
                    .args(["-lc", "printf %s \"$PATH\""])
                    .output()
                    .ok()?;
                let p = String::from_utf8(out.stdout).ok()?;
                (!p.trim().is_empty()).then_some(p)
            })
            .clone()
    }

    /// Starts (or restarts) a server and lists its tools.
    pub async fn start(&self, cfg: &ServerConfig) -> AppResult<()> {
        self.stop(&cfg.id).await;
        self.set_status(&cfg.id, ServerStatus::Starting);
        match self.connect(cfg).await {
            Ok(conn) => {
                let info = conn.service.peer_info();
                self.set_status(
                    &cfg.id,
                    ServerStatus::Running {
                        server_name: info
                            .as_ref()
                            .and_then(|i| i.server_info.as_ref().map(|s| s.name.clone())),
                        protocol_version: info
                            .as_ref()
                            .map(|i| i.protocol_version.to_string())
                            .unwrap_or_default(),
                        tool_count: conn.tools.len(),
                    },
                );
                self.connections
                    .lock()
                    .await
                    .insert(cfg.id.clone(), Arc::new(conn));
                Ok(())
            }
            Err(e) => {
                self.set_status(
                    &cfg.id,
                    ServerStatus::Failed {
                        error: e.to_string(),
                    },
                );
                Err(e)
            }
        }
    }

    async fn connect(&self, cfg: &ServerConfig) -> AppResult<Connection> {
        let path = self.login_path();
        let cmd = tokio::process::Command::new(&cfg.command).configure(|c| {
            c.args(&cfg.args);
            if let Some(p) = &path {
                c.env("PATH", p);
            }
            c.envs(&cfg.env);
            c.stderr(std::process::Stdio::null());
        });
        let transport = TokioChildProcess::new(cmd)
            .map_err(|e| AppError::Other(format!("could not start `{}`: {e}", cfg.command)))?;
        let client_info = ClientConfig::new(
            ClientCapabilities::default(),
            Implementation::new("OpenHarness", env!("CARGO_PKG_VERSION")),
        );
        let lifecycle = ClientLifecycleMode::Auto {
            preferred_versions: vec![ProtocolVersion::LATEST],
            legacy_version: Some(ProtocolVersion::LATEST_WITH_INITIALIZE),
        };
        let service = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            client_info.serve_with_lifecycle(transport, lifecycle),
        )
        .await
        .map_err(|_| AppError::Other("timed out waiting for the server to start".into()))?
        .map_err(|e| AppError::Other(format!("handshake failed: {e}")))?;

        let listed = service
            .list_all_tools()
            .await
            .map_err(|e| AppError::Other(format!("tools/list failed: {e}")))?;
        let tools = listed.into_iter().map(|t| to_mcp_tool(cfg, t)).collect();
        Ok(Connection { service, tools })
    }

    pub async fn stop(&self, id: &str) {
        if let Some(conn) = self.connections.lock().await.remove(id)
            && let Ok(conn) = Arc::try_unwrap(conn)
        {
            let _ = conn.service.cancel().await;
        }
        self.set_status(id, ServerStatus::Stopped);
    }

    pub async fn tools(&self) -> Vec<McpTool> {
        let conns = self.connections.lock().await;
        let mut out: Vec<McpTool> = conns.values().flat_map(|c| c.tools.clone()).collect();
        out.sort_by(|a, b| a.exposed_name.cmp(&b.exposed_name));
        out
    }

    pub async fn find(&self, exposed_name: &str) -> Option<McpTool> {
        self.tools()
            .await
            .into_iter()
            .find(|t| t.exposed_name == exposed_name)
    }

    /// Calls a tool and flattens its result to text for the model.
    pub async fn call(&self, tool: &McpTool, args: &Value) -> (bool, String) {
        let conn = match self.connections.lock().await.get(&tool.server_id) {
            Some(c) => c.clone(),
            None => {
                return (
                    false,
                    format!("Error: MCP server `{}` is not running.", tool.server_name),
                );
            }
        };
        let mut params = CallToolRequestParams::new(tool.tool_name.clone());
        if let Value::Object(map) = args {
            params = params.with_arguments(map.clone());
        }
        match conn.service.call_tool(params).await {
            Ok(res) => {
                let mut parts: Vec<String> = res
                    .content
                    .iter()
                    .map(|c| match c.as_text() {
                        Some(t) => t.text.clone(),
                        None => "[non-text content omitted]".to_string(),
                    })
                    .collect();
                if parts.is_empty()
                    && let Some(s) = &res.structured_content
                {
                    parts.push(s.to_string());
                }
                let ok = !res.is_error.unwrap_or(false);
                (ok, truncate(parts.join("\n")))
            }
            Err(e) => (false, format!("Error: {e}")),
        }
    }
}

fn to_mcp_tool(cfg: &ServerConfig, t: Tool) -> McpTool {
    McpTool {
        exposed_name: exposed_name(&cfg.name, &t.name),
        server_id: cfg.id.clone(),
        server_name: cfg.name.clone(),
        tool_name: t.name.to_string(),
        description: t.description.map(|d| d.to_string()).unwrap_or_default(),
        input_schema: Value::Object((*t.input_schema).clone()),
    }
}

/// Builds a tool name that model APIs accept: `[a-zA-Z0-9_-]`, at most 64 chars.
pub fn exposed_name(server: &str, tool: &str) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    };
    let mut name = format!("{}{SEP}{}", clean(server), clean(tool));
    name.truncate(64);
    name
}

pub fn tool_def(t: &McpTool) -> Value {
    let description = if t.description.is_empty() {
        format!(
            "Tool `{}` from the {} MCP server.",
            t.tool_name, t.server_name
        )
    } else {
        format!("[{} MCP server] {}", t.server_name, t.description)
    };
    json!({
        "type": "function",
        "function": { "name": t.exposed_name, "description": description, "parameters": t.input_schema }
    })
}

fn truncate(mut s: String) -> String {
    if s.len() > MAX_OUTPUT {
        let mut cut = MAX_OUTPUT;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
        s.push_str("\n… [truncated]");
    }
    s
}

/// Parses the `mcpServers` block used by Claude Desktop, Cursor and others,
/// so people can paste a config they already have.
pub fn parse_import(json_text: &str) -> AppResult<Vec<ServerConfig>> {
    #[derive(Deserialize)]
    struct Entry {
        command: Option<String>,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        env: HashMap<String, String>,
        #[serde(default)]
        disabled: bool,
    }
    let v: Value = serde_json::from_str(json_text)
        .map_err(|e| AppError::Other(format!("not valid JSON: {e}")))?;
    let servers = v.get("mcpServers").unwrap_or(&v);
    let map = servers.as_object().ok_or_else(|| {
        AppError::Other("expected an object of servers under `mcpServers`".into())
    })?;
    let mut out = Vec::new();
    for (name, entry) in map {
        let e: Entry = serde_json::from_value(entry.clone())
            .map_err(|err| AppError::Other(format!("server `{name}`: {err}")))?;
        let Some(command) = e.command else {
            // Remote (url) servers come in a later step.
            continue;
        };
        out.push(ServerConfig {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.clone(),
            command,
            args: e.args,
            env: e.env,
            enabled: !e.disabled,
        });
    }
    if out.is_empty() {
        return Err(AppError::Other(
            "no stdio servers (with a `command`) found".into(),
        ));
    }
    Ok(out)
}

/// Splits a command line typed into the UI, honouring single and double quotes.
pub fn split_command_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut has_token = false;
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                has_token = true;
            }
            (None, c) if c.is_whitespace() => {
                if has_token {
                    out.push(std::mem::take(&mut cur));
                    has_token = false;
                }
            }
            (None, c) => {
                cur.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        out.push(cur);
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn names_are_api_safe() {
        assert_eq!(
            exposed_name("git hub", "create.issue"),
            "git_hub__create_issue"
        );
        assert!(exposed_name(&"x".repeat(80), "y").len() <= 64);
    }

    #[test]
    fn splits_command_lines() {
        assert_eq!(
            split_command_line(r#"npx -y "@scope/server name" --root '/a b'"#),
            ["npx", "-y", "@scope/server name", "--root", "/a b"]
        );
        assert_eq!(split_command_line("  "), Vec::<String>::new());
        assert_eq!(split_command_line(r#"a """#), ["a", ""]);
    }

    #[test]
    fn imports_claude_desktop_config() {
        let cfg = r#"{"mcpServers": {
            "filesystem": {"command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem", "/tmp"]},
            "gh": {"command": "gh-mcp", "env": {"TOKEN": "x"}, "disabled": true},
            "remote": {"url": "https://example.com/mcp"}
        }}"#;
        let mut s = parse_import(cfg).unwrap();
        s.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].name, "filesystem");
        assert_eq!(s[0].args.len(), 3);
        assert!(!s[1].enabled);
        assert_eq!(s[1].env["TOKEN"], "x");
        assert!(parse_import("{}").is_err());
    }

    /// Runs a tiny legacy (initialize-handshake) MCP server written in Python
    /// to check that discovery falls back, tools are listed, and calls work.
    #[tokio::test]
    async fn talks_to_a_legacy_stdio_server() {
        if std::process::Command::new("python3")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("python3 not found, skipping");
            return;
        }
        let script = std::env::temp_dir().join(format!("oh-mcp-{}.py", uuid::Uuid::new_v4()));
        std::fs::write(&script, FAKE_SERVER).unwrap();
        let cfg = ServerConfig {
            id: "s1".into(),
            name: "demo".into(),
            command: "python3".into(),
            args: vec![script.to_string_lossy().into()],
            env: HashMap::new(),
            enabled: true,
        };
        let m = McpManager::default();
        m.start(&cfg).await.unwrap();
        assert!(matches!(
            m.status("s1"),
            ServerStatus::Running { tool_count: 1, .. }
        ));

        let tools = m.tools().await;
        assert_eq!(tools[0].exposed_name, "demo__echo");
        assert_eq!(
            tool_def(&tools[0])["function"]["parameters"]["required"][0],
            "text"
        );

        let (ok, out) = m.call(&tools[0], &json!({"text": "hi"})).await;
        assert!(ok, "{out}");
        assert_eq!(out, "echo: hi");

        m.stop("s1").await;
        assert!(matches!(m.status("s1"), ServerStatus::Stopped));
        assert!(m.tools().await.is_empty());
    }

    #[tokio::test]
    async fn reports_a_missing_command() {
        let m = McpManager::default();
        let cfg = ServerConfig {
            id: "bad".into(),
            name: "bad".into(),
            command: "definitely-not-a-real-binary-xyz".into(),
            args: vec![],
            env: HashMap::new(),
            enabled: true,
        };
        assert!(m.start(&cfg).await.is_err());
        assert!(matches!(m.status("bad"), ServerStatus::Failed { .. }));
    }

    pub(crate) const FAKE_SERVER: &str = r#"
import json, sys
def send(msg):
    sys.stdout.write(json.dumps(msg) + "\n"); sys.stdout.flush()
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    req = json.loads(line)
    method, rid = req.get("method"), req.get("id")
    if rid is None:
        continue  # notification
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": rid, "result": {
            "protocolVersion": req["params"]["protocolVersion"],
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "fake", "version": "0.1"}}})
    elif method == "tools/list":
        send({"jsonrpc": "2.0", "id": rid, "result": {"tools": [{
            "name": "echo", "description": "Echo text back",
            "inputSchema": {"type": "object", "required": ["text"],
                            "properties": {"text": {"type": "string"}}}}]}})
    elif method == "tools/call":
        text = req["params"]["arguments"]["text"]
        send({"jsonrpc": "2.0", "id": rid, "result": {
            "content": [{"type": "text", "text": "echo: " + text}], "isError": False}})
    else:
        send({"jsonrpc": "2.0", "id": rid, "error": {"code": -32601, "message": "Method not found"}})
"#;
}
