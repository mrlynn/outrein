//! MCP client: launches configured stdio servers and exposes their tools to the
//! agent. Uses the official `rmcp` SDK, which speaks both the current stateless
//! protocol (server/discover) and the older initialize handshake.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ClientCapabilities, ClientConfig,
    ElicitationCapability, FormElicitationCapability, Implementation, ProtocolVersion,
    RootsCapabilities, Tool,
};
use rmcp::service::{RequestContext, RunningService};
use rmcp::transport::streamable_http_client::{
    StreamableHttpClientTransport, StreamableHttpClientTransportConfig,
};
use rmcp::transport::{ConfigureCommandExt, IntoTransport, TokioChildProcess};
use rmcp::{ClientHandler, ClientLifecycleMode, ClientServiceExt, RoleClient};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::connect::google::Question;
use crate::error::{AppError, AppResult};

/// Separates server and tool in the names the model sees, e.g. `github__create_issue`.
pub const SEP: &str = "__";
const MAX_OUTPUT: usize = 16 * 1024;
const STDERR_LINES: usize = 40;
const STDERR_LINE_CHARS: usize = 500;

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
    /// Streamable HTTP endpoint. When set, `command` is not used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub headers: HashMap<String, String>,
    /// Bearer token sent as `Authorization`. Kept out of the UI payload.
    #[serde(default, skip_serializing)]
    pub auth_token: Option<String>,
}

impl ServerConfig {
    pub fn is_http(&self) -> bool {
        self.url.as_ref().is_some_and(|u| !u.trim().is_empty())
    }

    pub fn has_auth_token(&self) -> bool {
        self.auth_token
            .as_ref()
            .is_some_and(|t| !t.trim().is_empty())
    }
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
    /// What the server says the tool does to its data, when it says.
    #[serde(skip)]
    pub hints: rmcp::model::ToolAnnotations,
}

struct Connection {
    service: RunningService<RoleClient, HarnessClient>,
    tools: Vec<McpTool>,
}

#[derive(Default)]
pub struct McpManager {
    connections: Mutex<HashMap<String, Arc<Connection>>>,
    status: std::sync::Mutex<HashMap<String, ServerStatus>>,
    /// PATH from the user's login shell, so `npx`, `uvx` etc. resolve when the
    /// app is launched from Finder.
    path: std::sync::OnceLock<Option<String>>,
    /// Active chat workspace, advertised as an MCP root.
    root: Arc<std::sync::Mutex<Option<String>>>,
    stderr: Arc<std::sync::Mutex<HashMap<String, Vec<String>>>>,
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
        self.stderr.lock().unwrap().remove(&cfg.id);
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

    /// Advertises the active chat workspace as an MCP root, and tells running
    /// servers when it changes.
    pub async fn set_workspace_root(&self, path: Option<String>) {
        let path = path.and_then(|p| {
            let t = p.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        });
        let changed = {
            let mut guard = self.root.lock().unwrap();
            if *guard == path {
                false
            } else {
                *guard = path;
                true
            }
        };
        if !changed {
            return;
        }
        let conns: Vec<Arc<Connection>> = self.connections.lock().await.values().cloned().collect();
        for conn in conns {
            let _ = conn.service.notify_roots_list_changed().await;
        }
    }

    pub fn recent_stderr(&self, id: &str) -> Vec<String> {
        self.stderr
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .unwrap_or_default()
    }

    async fn connect(&self, cfg: &ServerConfig) -> AppResult<Connection> {
        if cfg.is_http() && crate::connect::web::of_server(&cfg.id).is_some() {
            self.connect_signed_in(cfg).await
        } else if cfg.is_http() {
            self.connect_http(cfg).await
        } else {
            self.connect_stdio(cfg).await
        }
    }

    async fn connect_stdio(&self, cfg: &ServerConfig) -> AppResult<Connection> {
        if cfg.command.trim().is_empty() {
            return Err(AppError::Other(
                "stdio server needs a command, or set a url for Streamable HTTP".into(),
            ));
        }
        let path = self.login_path();
        let cmd = tokio::process::Command::new(&cfg.command).configure(|c| {
            c.args(&cfg.args);
            if let Some(p) = &path {
                c.env("PATH", p);
            }
            c.envs(&cfg.env);
        });
        let (transport, stderr) = TokioChildProcess::builder(cmd)
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| AppError::Other(format!("could not start `{}`: {e}", cfg.command)))?;
        if let Some(stderr) = stderr {
            spawn_stderr_reader(self.stderr.clone(), &cfg.id, stderr);
        }
        self.handshake(cfg, transport).await
    }

    async fn connect_http(&self, cfg: &ServerConfig) -> AppResult<Connection> {
        let url = cfg.url.as_deref().unwrap_or("");
        let transport = StreamableHttpClientTransport::from_config(
            http_transport_config(url, &cfg.headers, cfg.auth_token.as_deref())
                .map_err(AppError::Other)?,
        );
        self.handshake(cfg, transport).await
    }

    /// A web app the person signed in to with their browser.
    async fn connect_signed_in(&self, cfg: &ServerConfig) -> AppResult<Connection> {
        let url = cfg.url.as_deref().unwrap_or("");
        let client = crate::connect::web::client(&cfg.id, &cfg.name, url).await?;
        let transport = StreamableHttpClientTransport::with_client(
            client,
            http_transport_config(url, &cfg.headers, None).map_err(AppError::Other)?,
        );
        self.handshake(cfg, transport).await
    }

    async fn handshake<T, E, A>(&self, cfg: &ServerConfig, transport: T) -> AppResult<Connection>
    where
        T: IntoTransport<RoleClient, E, A>,
        E: std::error::Error + Send + Sync + 'static,
    {
        let client = HarnessClient {
            info: client_config(crate::connect::web::may_ask(&cfg.id)),
            root: self.root.clone(),
        };
        let lifecycle = ClientLifecycleMode::Auto {
            preferred_versions: vec![ProtocolVersion::LATEST],
            legacy_version: Some(ProtocolVersion::LATEST_WITH_INITIALIZE),
        };
        let service = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            client.serve_with_lifecycle(transport, lifecycle),
        )
        .await
        .map_err(|_| AppError::Other("timed out waiting for the server to start".into()))?
        .map_err(|e| AppError::Other(format!("handshake failed: {e}")))?;

        let listed = service
            .list_all_tools()
            .await
            .map_err(|e| AppError::Other(format!("tools/list failed: {e}")))?;
        let tools = listed.into_iter().map(|t| to_mcp_tool(cfg, t)).collect();
        let tools = crate::connect::web::fit(&cfg.id, tools);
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
        self.try_call(tool, args)
            .await
            .unwrap_or_else(|gone| (false, format!("Error: {gone}")))
    }

    /// Like [`Self::call`], and tells a server that couldn't be reached (`Err`)
    /// from one that answered with an error.
    pub async fn try_call(&self, tool: &McpTool, args: &Value) -> Result<(bool, String), String> {
        let conn = match self.connections.lock().await.get(&tool.server_id) {
            Some(c) => c.clone(),
            None => return Err(format!("MCP server `{}` is not running.", tool.server_name)),
        };
        match conn.service.call_tool(request(&tool.tool_name, args)).await {
            Ok(res) => Ok(flat(&tool.server_id, &res)),
            Err(e @ rmcp::ServiceError::McpError(_)) => Ok((false, format!("Error: {e}"))),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Like [`Self::try_call`], for a server that may want the person's word
    /// before it goes on. `answer` is what they said to its question.
    pub async fn call_step(
        &self,
        tool: &McpTool,
        args: &Value,
        answer: Option<(&Question, bool)>,
    ) -> Result<Told, String> {
        if !crate::connect::web::may_ask(&tool.server_id) {
            let (ok, out) = self.try_call(tool, args).await?;
            return Ok(Told::Done(ok, out));
        }
        let conn = self.connections.lock().await.get(&tool.server_id).cloned();
        let conn = conn.ok_or_else(|| format!("{} is not connected.", tool.server_name))?;
        let mut call = request(&tool.tool_name, args);
        if let Some((question, yes)) = answer {
            call = question.answer(call, yes);
        }
        let done = |(ok, out)| Ok(Told::Done(ok, out));
        match conn.service.call_tool_once(call).await {
            Ok(CallToolResponse::Complete(res)) => done(flat(&tool.server_id, &res)),
            Ok(CallToolResponse::InputRequired(asked)) => match Question::read(asked) {
                Some(question) => Ok(Told::Asks(question)),
                None => done((
                    false,
                    format!(
                        "Error: {} asked something Outrein can't show, so this was not done.",
                        tool.server_name
                    ),
                )),
            },
            Ok(_) => done((false, "Error: an answer Outrein doesn't know.".into())),
            Err(e @ rmcp::ServiceError::McpError(_)) => done((false, format!("Error: {e}"))),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Looks something up for Outrein itself, not for a model.
    pub async fn look(&self, server_id: &str, tool: &str, args: Value) -> Result<Value, String> {
        let conn = self.connections.lock().await.get(server_id).cloned();
        let conn = conn.ok_or("the app is not connected.")?;
        let answer = conn.service.call_tool_once(request(tool, &args)).await;
        let Ok(CallToolResponse::Complete(res)) = answer else {
            return Err("the app didn't answer a question about this. Try again.".into());
        };
        if res.is_error == Some(true) {
            return Err(flat(server_id, &res).1);
        }
        if let Some(value) = res.structured_content {
            return Ok(value);
        }
        let text = res.content.iter().find_map(|c| c.as_text());
        text.and_then(|t| serde_json::from_str(&t.text).ok())
            .ok_or_else(|| "the app gave an answer Outrein doesn't know.".into())
    }
}

impl McpManager {
    /// Makes a change Outrein decided on itself, not a model. An app that wants
    /// the person's word first is not answered for them.
    pub async fn change(&self, server_id: &str, tool: &str, args: Value) -> Result<(), String> {
        let conn = self.connections.lock().await.get(server_id).cloned();
        let conn = conn.ok_or("the app is not connected.")?;
        match conn.service.call_tool_once(request(tool, &args)).await {
            Ok(CallToolResponse::Complete(res)) if res.is_error == Some(true) => {
                Err(flat(server_id, &res).1)
            }
            Ok(CallToolResponse::Complete(_)) => Ok(()),
            Ok(_) => Err("The app wants a yes from you for this, each time.".into()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// What came of a call to a server that may ask the person something.
pub enum Told {
    Done(bool, String),
    Asks(Question),
}

fn request(tool: &str, args: &Value) -> CallToolRequestParams {
    let call = CallToolRequestParams::new(tool.to_string());
    match args {
        Value::Object(map) => call.with_arguments(map.clone()),
        _ => call,
    }
}

/// A result as text for the model, and whether it went well.
fn flat(server_id: &str, res: &CallToolResult) -> (bool, String) {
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
    let text = crate::connect::web::tidy(server_id, parts.join("\n"));
    (!res.is_error.unwrap_or(false), truncate(text))
}

fn to_mcp_tool(cfg: &ServerConfig, t: Tool) -> McpTool {
    McpTool {
        exposed_name: exposed_name(&cfg.name, &t.name),
        server_id: cfg.id.clone(),
        server_name: cfg.name.clone(),
        tool_name: t.name.to_string(),
        description: t.description.map(|d| d.to_string()).unwrap_or_default(),
        input_schema: Value::Object((*t.input_schema).clone()),
        hints: t.annotations.unwrap_or_default(),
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

#[derive(Clone)]
struct HarnessClient {
    info: ClientConfig,
    root: Arc<std::sync::Mutex<Option<String>>>,
}

impl ClientHandler for HarnessClient {
    fn get_info(&self) -> ClientConfig {
        self.info.clone()
    }

    #[allow(deprecated)]
    fn list_roots(
        &self,
        _context: RequestContext<RoleClient>,
    ) -> impl std::future::Future<Output = Result<rmcp::model::ListRootsResult, rmcp::ErrorData>>
    + Send
    + '_ {
        let path = self.root.lock().unwrap().clone();
        std::future::ready(Ok(roots_result(path.as_deref())))
    }
}

#[allow(deprecated)]
fn client_config(may_ask: bool) -> ClientConfig {
    let mut capabilities = ClientCapabilities::default();
    let mut roots = RootsCapabilities::default();
    roots.list_changed = Some(true);
    capabilities.roots = Some(roots);
    if may_ask {
        capabilities.elicitation =
            Some(ElicitationCapability::new().with_form(FormElicitationCapability::default()));
    }
    ClientConfig::new(
        capabilities,
        Implementation::new("Outrein", env!("CARGO_PKG_VERSION")),
    )
}

#[allow(deprecated)]
pub fn roots_result(workspace: Option<&str>) -> rmcp::model::ListRootsResult {
    let roots = match workspace.map(str::trim).filter(|s| !s.is_empty()) {
        Some(path) => {
            let name = Path::new(path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("workspace")
                .to_string();
            vec![rmcp::model::Root::new(file_uri(path)).with_name(name)]
        }
        None => Vec::new(),
    };
    rmcp::model::ListRootsResult::new(roots)
}

/// `file://` URI with the characters Seatbelt and MCP both accept left intact.
pub fn file_uri(path: &str) -> String {
    let mut out = String::from("file://");
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

const RESERVED_HEADERS: &[&str] = &[
    "content-type",
    "content-length",
    "host",
    "connection",
    "accept",
    "transfer-encoding",
];

/// Builds the Streamable HTTP transport config. A bearer token is sent as
/// `Authorization`; reserved hop-by-hop headers are rejected.
pub fn http_transport_config(
    url: &str,
    headers: &HashMap<String, String>,
    auth_token: Option<&str>,
) -> Result<StreamableHttpClientTransportConfig, String> {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("url must start with http:// or https://".into());
    }
    let mut token = auth_token
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string);
    let mut map = HashMap::new();
    for (name, value) in headers {
        let header_name = http::HeaderName::from_bytes(name.trim().as_bytes())
            .map_err(|_| format!("invalid header name `{name}`"))?;
        if header_name == http::header::AUTHORIZATION {
            if token.is_none() {
                let bare = strip_bearer(value);
                if !bare.is_empty() {
                    token = Some(bare.to_string());
                }
            }
            continue;
        }
        if RESERVED_HEADERS.contains(&header_name.as_str()) {
            return Err(format!("header `{name}` is reserved"));
        }
        let header_value = http::HeaderValue::from_str(value)
            .map_err(|_| format!("invalid header value for `{name}`"))?;
        map.insert(header_name, header_value);
    }
    let mut config = StreamableHttpClientTransportConfig::with_uri(url);
    if let Some(token) = token {
        config = config.auth_header(token);
    }
    Ok(config.custom_headers(map))
}

fn strip_bearer(value: &str) -> &str {
    let value = value.trim();
    value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("bearer "))
        .unwrap_or(value)
        .trim()
}

/// Pulls a bearer token out of imported headers and leaves the rest.
pub fn split_imported_headers(
    headers: HashMap<String, String>,
) -> (HashMap<String, String>, Option<String>) {
    let mut rest = HashMap::new();
    let mut token = None;
    for (name, value) in headers {
        if name.eq_ignore_ascii_case("authorization") {
            if token.is_none() {
                let bare = strip_bearer(&value);
                if !bare.is_empty() {
                    token = Some(bare.to_string());
                }
            }
            continue;
        }
        rest.insert(name, value);
    }
    (rest, token)
}

pub fn push_stderr_line(buf: &mut Vec<String>, line: &str) {
    let line = line.trim_end_matches(['\r', '\n']);
    if line.trim().is_empty() {
        return;
    }
    let clipped: String = line.chars().take(STDERR_LINE_CHARS).collect();
    buf.push(clipped);
    if buf.len() > STDERR_LINES {
        let extra = buf.len() - STDERR_LINES;
        buf.drain(0..extra);
    }
}

fn spawn_stderr_reader(
    buf: Arc<std::sync::Mutex<HashMap<String, Vec<String>>>>,
    id: &str,
    stderr: tokio::process::ChildStderr,
) {
    let id = id.to_string();
    tokio::spawn(async move {
        use tokio::io::AsyncBufReadExt;
        let mut reader = tokio::io::BufReader::new(stderr);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let mut map = buf.lock().unwrap();
                    let entry = map.entry(id.clone()).or_default();
                    push_stderr_line(entry, &line);
                }
            }
        }
    });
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
        url: Option<String>,
        #[serde(default)]
        headers: HashMap<String, String>,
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
        let url = e
            .url
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty());
        let command = e.command.unwrap_or_default();
        if url.is_none() && command.trim().is_empty() {
            continue;
        }
        let (headers, auth_token) = split_imported_headers(e.headers);
        out.push(ServerConfig {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.clone(),
            command: if url.is_some() {
                String::new()
            } else {
                command
            },
            args: if url.is_some() { Vec::new() } else { e.args },
            env: e.env,
            enabled: !e.disabled,
            url,
            headers,
            auth_token,
        });
    }
    if out.is_empty() {
        return Err(AppError::Other(
            "no servers (with a `command` or `url`) found".into(),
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
            "remote": {"url": "https://example.com/mcp", "headers": {"Authorization": "Bearer secret-token", "X-Team": "a"}}
        }}"#;
        let mut s = parse_import(cfg).unwrap();
        s.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].name, "filesystem");
        assert_eq!(s[0].args.len(), 3);
        assert!(s[0].url.is_none());
        assert!(!s[1].enabled);
        assert_eq!(s[1].env["TOKEN"], "x");
        assert_eq!(s[2].url.as_deref(), Some("https://example.com/mcp"));
        assert_eq!(s[2].auth_token.as_deref(), Some("secret-token"));
        assert_eq!(s[2].headers.get("X-Team").map(String::as_str), Some("a"));
        assert!(s[2].command.is_empty());
        let hidden = serde_json::to_value(&s[2]).unwrap();
        assert!(hidden.get("authToken").is_none());
        assert!(hidden.get("auth_token").is_none());
        assert!(parse_import("{}").is_err());
    }

    #[test]
    #[allow(deprecated)]
    fn http_config_rejects_reserved_headers_and_non_http_urls() {
        let err = http_transport_config("ftp://example.com", &HashMap::new(), None).unwrap_err();
        assert!(err.contains("http://"), "{err}");
        let mut headers = HashMap::new();
        headers.insert("Content-Type".into(), "text/plain".into());
        assert!(http_transport_config("https://example.com/mcp", &headers, None).is_err());
        headers.clear();
        headers.insert("X-Team".into(), "a".into());
        let cfg = http_transport_config("https://example.com/mcp", &headers, Some("tok")).unwrap();
        assert_eq!(cfg.auth_header.as_deref(), Some("tok"));
        assert_eq!(cfg.custom_headers.len(), 1);
        assert_eq!(file_uri("/tmp/my project"), "file:///tmp/my%20project");
        let roots = roots_result(Some("/tmp/my project"));
        assert_eq!(roots.roots.len(), 1);
        assert!(roots.roots[0].uri.contains("my%20project"));
        let mut buf = Vec::new();
        for i in 0..STDERR_LINES + 3 {
            push_stderr_line(&mut buf, &format!("line-{i}\n"));
        }
        push_stderr_line(&mut buf, "   \n");
        assert_eq!(buf.len(), STDERR_LINES);
        assert_eq!(buf[0], "line-3");
        assert_eq!(buf.last().map(String::as_str), Some("line-42"));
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
            url: None,
            headers: HashMap::new(),
            auth_token: None,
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
            url: None,
            headers: HashMap::new(),
            auth_token: None,
        };
        assert!(m.start(&cfg).await.is_err());
        assert!(matches!(m.status("bad"), ServerStatus::Failed { .. }));
    }

    /// The stdio server asks for roots during tools/list and writes them to stderr.
    #[tokio::test]
    async fn captures_stderr_and_answers_roots_list() {
        if std::process::Command::new("python3")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("python3 not found, skipping");
            return;
        }
        let script = std::env::temp_dir().join(format!("oh-mcp-roots-{}.py", uuid::Uuid::new_v4()));
        std::fs::write(&script, ROOTS_SERVER).unwrap();
        let cfg = ServerConfig {
            id: "roots".into(),
            name: "roots".into(),
            command: "python3".into(),
            args: vec![script.to_string_lossy().into()],
            env: HashMap::new(),
            enabled: true,
            url: None,
            headers: HashMap::new(),
            auth_token: None,
        };
        let m = McpManager::default();
        m.set_workspace_root(Some("/tmp/oh-workspace".into())).await;
        m.start(&cfg).await.unwrap();
        let mut lines = Vec::new();
        for _ in 0..40 {
            lines = m.recent_stderr("roots");
            if lines.iter().any(|l| l.contains("ROOTS")) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let joined = lines.join("\n");
        assert!(joined.contains("mcp-stderr-marker"), "stderr was {joined}");
        assert!(
            joined.contains("file:///tmp/oh-workspace"),
            "roots reply was {joined}"
        );
        m.stop("roots").await;
        let _ = std::fs::remove_file(script);
    }

    #[tokio::test]
    async fn streamable_http_sends_auth_and_lists_tools() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let record = seen.clone();
        tokio::spawn(async move {
            loop {
                let Ok((sock, _)) = listener.accept().await else {
                    break;
                };
                let record = record.clone();
                tokio::spawn(async move {
                    let _ = serve_fake_http(sock, record).await;
                });
            }
        });
        let mut headers = HashMap::new();
        headers.insert("X-Team".into(), "platform".into());
        let cfg = ServerConfig {
            id: "http".into(),
            name: "remote".into(),
            command: String::new(),
            args: vec![],
            env: HashMap::new(),
            enabled: true,
            url: Some(format!("http://{addr}/mcp")),
            headers,
            auth_token: Some("secret-token".into()),
        };
        let m = McpManager::default();
        m.start(&cfg).await.expect("http handshake");
        let tools = m.tools().await;
        assert_eq!(
            tools.len(),
            1,
            "{:?}",
            tools.iter().map(|t| &t.exposed_name).collect::<Vec<_>>()
        );
        assert_eq!(tools[0].exposed_name, "remote__ping");
        let recorded = seen.lock().unwrap().clone();
        assert!(
            recorded.iter().any(|h| h.contains("Bearer secret-token")),
            "{recorded:?}"
        );
        assert!(
            recorded
                .iter()
                .any(|h| h.to_ascii_lowercase().contains("x-team: platform")),
            "{recorded:?}"
        );
        m.stop("http").await;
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

    const ROOTS_SERVER: &str = r#"
import json, sys
def send(msg):
    sys.stdout.write(json.dumps(msg) + "\n"); sys.stdout.flush()
def read_msg():
    while True:
        line = sys.stdin.readline()
        if not line:
            return None
        line = line.strip()
        if line:
            return json.loads(line)
sys.stderr.write("mcp-stderr-marker\n"); sys.stderr.flush()
while True:
    req = read_msg()
    if req is None:
        break
    method, rid = req.get("method"), req.get("id")
    if rid is None:
        continue
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": rid, "result": {
            "protocolVersion": req["params"]["protocolVersion"],
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "roots", "version": "0.1"}}})
    elif method == "tools/list":
        send({"jsonrpc": "2.0", "id": "roots-1", "method": "roots/list"})
        resp = read_msg()
        sys.stderr.write("ROOTS " + json.dumps(resp) + "\n"); sys.stderr.flush()
        send({"jsonrpc": "2.0", "id": rid, "result": {"tools": [{
            "name": "noop", "description": "noop",
            "inputSchema": {"type": "object", "properties": {}}}]}})
    else:
        send({"jsonrpc": "2.0", "id": rid, "error": {"code": -32601, "message": "Method not found"}})
"#;

    async fn serve_fake_http(
        mut sock: tokio::net::TcpStream,
        seen: Arc<std::sync::Mutex<Vec<String>>>,
    ) -> std::io::Result<()> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        loop {
            let header_end = loop {
                if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break i + 4;
                }
                let n = sock.read(&mut tmp).await?;
                if n == 0 {
                    return Ok(());
                }
                buf.extend_from_slice(&tmp[..n]);
                if buf.len() > 1024 * 1024 {
                    return Ok(());
                }
            };
            let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
            let mut content_length = 0usize;
            for line in head.lines() {
                if let Some(v) = line.split_once(':')
                    && v.0.eq_ignore_ascii_case("content-length")
                {
                    content_length = v.1.trim().parse().unwrap_or(0);
                }
            }
            while buf.len() < header_end + content_length {
                let n = sock.read(&mut tmp).await?;
                if n == 0 {
                    return Ok(());
                }
                buf.extend_from_slice(&tmp[..n]);
            }
            let body = buf[header_end..header_end + content_length].to_vec();
            buf.drain(..header_end + content_length);
            {
                let mut guard = seen.lock().unwrap();
                for line in head.lines() {
                    if line.to_ascii_lowercase().starts_with("authorization:")
                        || line.to_ascii_lowercase().starts_with("x-team:")
                    {
                        guard.push(line.to_string());
                    }
                }
            }
            let first = head.lines().next().unwrap_or("");
            if first.starts_with("GET ") {
                let resp = b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n";
                sock.write_all(resp).await?;
                continue;
            }
            let msg: serde_json::Value = serde_json::from_slice(&body).unwrap_or(json!({}));
            let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
            let id = msg.get("id").cloned().unwrap_or(Value::Null);
            let response_body = if id.is_null() && !method.is_empty() {
                None
            } else if method == "server/discover" || method.is_empty() {
                Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {"code": -32601, "message": "Method not found"}
                }))
            } else if method == "initialize" {
                let version = msg
                    .pointer("/params/protocolVersion")
                    .cloned()
                    .unwrap_or(json!("2025-11-25"));
                Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "protocolVersion": version,
                        "capabilities": {"tools": {}},
                        "serverInfo": {"name": "http-fake", "version": "0.1"}
                    }
                }))
            } else if method == "tools/list" {
                Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {"tools": [{
                        "name": "ping",
                        "description": "ping",
                        "inputSchema": {"type": "object", "properties": {}}
                    }]}
                }))
            } else {
                Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {"code": -32601, "message": "Method not found"}
                }))
            };
            match response_body {
                None => {
                    let resp = b"HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n";
                    sock.write_all(resp).await?;
                }
                Some(payload) => {
                    let bytes = serde_json::to_vec(&payload).unwrap_or_default();
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
                        bytes.len()
                    );
                    sock.write_all(header.as_bytes()).await?;
                    sock.write_all(&bytes).await?;
                }
            }
        }
    }
}
