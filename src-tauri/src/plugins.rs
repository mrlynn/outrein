//! Plugins: one folder that brings skills, slash commands and MCP servers,
//! in the layouts other agents already use (see docs/plan-plugins.md).
//!
//! We don't have a format of our own. A folder is read as:
//! 1. Agent Plugins 1.0: `plugin.json` at the root, `skills/`, `mcp.json`.
//! 2. Claude Code: `.claude-plugin/plugin.json`, `skills/`, `commands/`,
//!    `agents/`, `hooks/hooks.json`, `.mcp.json`. VS Code and Copilot read
//!    this layout too.
//! 3. The older OpenPlugin layout, `.plugin/plugin.json`, read like Claude's.
//!
//! A folder with no manifest but that layout still loads, named after the
//! folder.
//!
//! This first version uses skills, commands and MCP servers. Agents, hooks
//! and the rest are found and listed as "not used here yet".
//!
//! Installed plugins live in `<data dir>/plugins/<id>/`: `install.json`
//! records where it came from and what the person turned on, and `files/`
//! holds a GitHub plugin's files. A local plugin is read in place from its
//! folder. `<data dir>/plugin-data/<id>/` is the plugin's own folder for
//! state (`${CLAUDE_PLUGIN_DATA}`), kept across updates.
//!
//! Trust: skills and commands are text, as with skill packs. An MCP server is
//! a program, so each one is off until the person ticks it, and the approval
//! is tied to a hash of its command, arguments, environment and URL. If a
//! local plugin's files (or an update) change what a server runs, the server
//! stays stopped until the person approves it again.

use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::{AppError, AppResult};
use crate::mcp::ServerConfig;
use crate::skillpacks::{self, PackSource};
use crate::skills;

pub const PLUGINS_DIR: &str = "plugins";
pub const PLUGIN_DATA_DIR: &str = "plugin-data";
const STAGING_DIR: &str = ".staging";
const INSTALL: &str = "install.json";
const PREVIEW: &str = "preview.json";
const FILES: &str = "files";
/// Server config ids for plugin servers start with this, so they never clash
/// with the person's own servers (uuids).
pub const SERVER_ID_PREFIX: &str = "plugin:";
/// Most skills and commands read from one plugin.
const MAX_SKILLS: usize = 256;
/// Programs that fetch code from a registry when they start.
const DOWNLOADERS: &[&str] = &["npx", "uvx", "bunx", "pnpx", "pipx", "dlx"];

/// Which layout a plugin was written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    /// `plugin.json` at the root: Agent Plugins 1.0 (VS Code, Cursor, Codex…).
    AgentPlugins,
    /// `.claude-plugin/plugin.json`: Claude Code.
    Claude,
    /// `.plugin/plugin.json`: the older OpenPlugin layout.
    OpenPlugin,
    /// No manifest, only the standard folders.
    Folder,
}

/// One skill or slash command in a plugin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginSkill {
    pub name: String,
    pub description: String,
    /// The skill's folder, or the command's file, relative to the plugin root.
    pub path: String,
    /// `skill` or `command`.
    pub kind: String,
    /// Only `/name` loads it: every command, and skills whose author said so.
    pub slash_only: bool,
    /// What may not work here, as for skill packs.
    pub notes: Vec<String>,
}

/// One MCP server a plugin declares, as written (before `${…}` is filled in).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginServer {
    pub name: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// What it runs, for people: the command line or the URL.
    pub runs: String,
    /// The command fetches code from a package registry when it starts.
    pub downloads: bool,
    /// Plugin settings it needs (`${user_config.KEY}`), which can't be filled
    /// in yet.
    pub needs_settings: Vec<String>,
    /// Hash of what it runs. An approval holds only for this hash.
    pub hash: String,
}

impl PluginServer {
    pub fn is_http(&self) -> bool {
        self.url.as_deref().is_some_and(|u| !u.trim().is_empty())
    }
}

/// One setting a plugin asks for (`userConfig` in the manifest).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigField {
    pub key: String,
    /// `string`, `number`, `boolean`, `directory` or `file`.
    pub kind: String,
    pub title: String,
    pub description: String,
    pub required: bool,
    pub default: Option<Value>,
    /// For a string: the values it may take.
    pub options: Vec<String>,
    /// For a string: a list of strings.
    pub multiple: bool,
    /// Kept in the Keychain, masked, never shown to a model.
    pub sensitive: bool,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// What a plugin folder holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plugin {
    pub name: String,
    pub display_name: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub homepage: Option<String>,
    pub repository: Option<String>,
    pub format: Format,
    pub skills: Vec<PluginSkill>,
    pub servers: Vec<PluginServer>,
    /// Settings it asks for.
    #[serde(default)]
    pub user_config: Vec<ConfigField>,
    /// Parts of the plugin this version doesn't use, such as "2 agents".
    pub unsupported: Vec<String>,
    /// Problems with the manifest: bad paths, unreadable files, and so on.
    pub problems: Vec<String>,
}

impl Plugin {
    pub fn title(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.name)
    }
}

/// An approved server and the hash it was approved for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovedServer {
    pub name: String,
    pub hash: String,
}

/// Where an installed plugin came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Origin {
    #[serde(rename_all = "camelCase")]
    Github {
        source: PackSource,
        url: String,
        git_ref: String,
        sha: String,
    },
    #[serde(rename_all = "camelCase")]
    Local { path: String },
}

/// `install.json`: an installed plugin and what the person turned on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub id: String,
    pub name: String,
    pub origin: Origin,
    pub installed_at: String,
    pub enabled: bool,
    /// Skills and commands load.
    pub skills_on: bool,
    /// MCP servers the person approved, each for one hash.
    #[serde(default)]
    pub servers: Vec<ApprovedServer>,
    /// Plugin settings that aren't sensitive. Sensitive ones are in the
    /// Keychain, and `secrets` names which are set.
    #[serde(default)]
    pub config: BTreeMap<String, Value>,
    #[serde(default)]
    pub secrets: Vec<String>,
}

impl Installed {
    pub fn approved(&self, server: &PluginServer) -> bool {
        self.servers
            .iter()
            .any(|a| a.name == server.name && a.hash == server.hash)
    }

    /// Approved once, but what it runs has changed since.
    pub fn changed(&self, server: &PluginServer) -> bool {
        self.servers
            .iter()
            .any(|a| a.name == server.name && a.hash != server.hash)
    }
}

/// A plugin staged (or a local folder read) and waiting for Install.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginPreview {
    /// The staging folder for a GitHub plugin, passed back to `install`.
    pub staging: Option<String>,
    /// The folder, for a local plugin.
    pub local: Option<String>,
    pub id: String,
    pub plugin: Plugin,
    /// The repository link, for a GitHub plugin.
    pub url: Option<String>,
    pub source: Option<PackSource>,
    pub git_ref: Option<String>,
    pub sha: Option<String>,
    /// Files left out of the download, with why.
    pub skipped: Vec<String>,
    /// The installed commit (or "local"), when this replaces an install.
    pub update_of: Option<String>,
    /// Servers to tick to start with: approved before and unchanged.
    pub servers_on: Vec<String>,
    /// Another plugin already has this id.
    pub conflict: Option<String>,
    /// Settings saved by the install this replaces, to fill the form with.
    #[serde(default)]
    pub saved_config: BTreeMap<String, Value>,
    /// Secret settings already in the Keychain (values never leave it).
    #[serde(default)]
    pub saved_secrets: Vec<String>,
}

/// What the person picked in the install dialog.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub skills: bool,
    #[serde(default)]
    pub servers: Vec<String>,
    /// Plugin settings. A sensitive one left out (or empty) keeps the saved value.
    #[serde(default)]
    pub config: BTreeMap<String, Value>,
}

// ---------------------------------------------------------------------------
// Folders

pub fn plugins_root(data_dir: &Path) -> PathBuf {
    data_dir.join(PLUGINS_DIR)
}

fn install_dir(data_dir: &Path, id: &str) -> PathBuf {
    plugins_root(data_dir).join(id)
}

pub fn data_folder(data_dir: &Path, id: &str) -> PathBuf {
    data_dir.join(PLUGIN_DATA_DIR).join(id)
}

/// The folder a plugin's files are read from.
pub fn root_of(data_dir: &Path, installed: &Installed) -> PathBuf {
    match &installed.origin {
        Origin::Local { path } => PathBuf::from(path),
        Origin::Github { .. } => install_dir(data_dir, &installed.id).join(FILES),
    }
}

fn staging_root(data_dir: &Path) -> PathBuf {
    plugins_root(data_dir).join(STAGING_DIR)
}

fn io(e: impl std::fmt::Display) -> AppError {
    AppError::Other(e.to_string())
}

// ---------------------------------------------------------------------------
// Reading a plugin folder

fn manifest_of(root: &Path) -> (Format, Option<Value>, Option<String>) {
    let candidates = [
        (".claude-plugin/plugin.json", Format::Claude),
        ("plugin.json", Format::AgentPlugins),
        (".plugin/plugin.json", Format::OpenPlugin),
    ];
    for (rel, format) in candidates {
        let path = root.join(rel);
        if !path.is_file() {
            continue;
        }
        return match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()))
        {
            Ok(v) if v.is_object() => (format, Some(v), None),
            Ok(_) => (format, None, Some(format!("{rel} isn't a JSON object"))),
            Err(e) => (format, None, Some(format!("{rel} isn't valid JSON: {e}"))),
        };
    }
    (Format::Folder, None, None)
}

/// A path from a manifest, resolved inside `root`. Claude asks for `./`;
/// we accept a bare relative path too, but never an absolute one, `..`, or a
/// link that leads out of the plugin.
fn resolve_in(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let rel = rel.trim();
    if rel.is_empty() {
        return Err("an empty path".into());
    }
    let clean = rel.trim_start_matches("./");
    let p = Path::new(clean);
    if p.is_absolute()
        || p.components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return Err(format!("`{rel}` leads outside the plugin"));
    }
    let full = if clean.is_empty() || clean == "." {
        root.to_path_buf()
    } else {
        root.join(p)
    };
    if !full.exists() {
        return Err(format!("`{rel}` doesn't exist"));
    }
    let real = full.canonicalize().map_err(|e| e.to_string())?;
    let real_root = root.canonicalize().map_err(|e| e.to_string())?;
    if !real.starts_with(&real_root) {
        return Err(format!("`{rel}` leads outside the plugin"));
    }
    Ok(full)
}

/// One string, or an array of strings, from a manifest field.
fn paths_of(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) => vec![s.clone()],
        Value::Array(items) => items
            .iter()
            .filter_map(|i| i.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    }
}

fn rel_of(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .map(|r| r.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default()
}

fn str_field(v: Option<&Value>, key: &str) -> Option<String> {
    v.and_then(|m| m.get(key))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Reads what a plugin folder holds. Fails only when it holds nothing this
/// version can use or list.
pub fn scan(root: &Path) -> AppResult<Plugin> {
    if !root.is_dir() {
        return Err(AppError::Other(format!(
            "{} isn't a folder",
            root.display()
        )));
    }
    let (format, manifest, manifest_problem) = manifest_of(root);
    let m = manifest.as_ref();
    let mut problems: Vec<String> = manifest_problem.into_iter().collect();
    let folder_name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "plugin".into());
    let name = str_field(m, "name").unwrap_or_else(|| folder_name.clone());
    let author = m.and_then(|m| m.get("author")).and_then(|a| {
        a.get("name")
            .and_then(Value::as_str)
            .or_else(|| a.as_str())
            .map(str::to_string)
    });
    let repository = m.and_then(|m| m.get("repository")).and_then(|r| {
        r.as_str()
            .or_else(|| r.get("url").and_then(Value::as_str))
            .map(str::to_string)
    });

    let mut skill_list = Vec::new();
    read_skills(root, m, &mut skill_list, &mut problems);
    read_commands(root, m, &mut skill_list, &mut problems);
    let servers = read_servers(root, m, &mut problems);
    let user_config = read_user_config(m, &mut problems);
    for s in &servers {
        for k in &s.needs_settings {
            if !user_config.iter().any(|f| &f.key == k) {
                problems.push(format!(
                    "MCP server `{}` names ${{user_config.{k}}}, which userConfig doesn't declare",
                    s.name
                ));
            }
        }
    }
    let unsupported = find_unsupported(root, m);

    let plugin = Plugin {
        name,
        display_name: str_field(m, "displayName"),
        version: str_field(m, "version"),
        description: str_field(m, "description"),
        author,
        homepage: str_field(m, "homepage"),
        repository,
        format,
        skills: skill_list,
        servers,
        user_config,
        unsupported,
        problems,
    };
    if format == Format::Folder
        && plugin.skills.is_empty()
        && plugin.servers.is_empty()
        && plugin.unsupported.is_empty()
    {
        return Err(AppError::Other(format!(
            "{} isn't a plugin: no plugin.json, skills, commands or MCP servers found",
            root.display()
        )));
    }
    Ok(plugin)
}

fn push_skill(out: &mut Vec<PluginSkill>, root: &Path, dir: &Path) {
    if out.len() >= MAX_SKILLS {
        return;
    }
    let Some(skill) = skills::read_skill(dir, "plugin") else {
        return;
    };
    if out.iter().any(|s| s.name == skill.name) {
        return;
    }
    out.push(PluginSkill {
        name: skill.name,
        description: skill.description,
        path: rel_of(root, dir),
        kind: "skill".into(),
        slash_only: skill.manual_by_author,
        notes: skill.notes,
    });
}

/// `<dir>/*/SKILL.md`, or `dir/SKILL.md` itself.
fn skills_in(root: &Path, dir: &Path, out: &mut Vec<PluginSkill>) {
    if dir.join("SKILL.md").is_file() {
        push_skill(out, root, dir);
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    dirs.sort();
    for d in dirs {
        if d.join("SKILL.md").is_file() {
            push_skill(out, root, &d);
        }
    }
}

fn read_skills(
    root: &Path,
    m: Option<&Value>,
    out: &mut Vec<PluginSkill>,
    problems: &mut Vec<String>,
) {
    let declared = m
        .and_then(|m| m.get("skills"))
        .map(paths_of)
        .unwrap_or_default();
    let default = root.join("skills");
    if default.is_dir() {
        skills_in(root, &default, out);
    }
    for rel in &declared {
        match resolve_in(root, rel) {
            Ok(p) if p.is_dir() => skills_in(root, &p, out),
            Ok(_) => problems.push(format!("skills: `{rel}` isn't a folder")),
            Err(e) => problems.push(format!("skills: {e}")),
        }
    }
    // A plugin that is one skill: SKILL.md at the root and nothing else declared.
    if declared.is_empty() && !default.is_dir() && root.join("SKILL.md").is_file() {
        push_skill(out, root, root);
    }
}

fn push_command(
    out: &mut Vec<PluginSkill>,
    root: &Path,
    file: &Path,
    name: Option<&str>,
    description: Option<&str>,
) {
    if out.len() >= MAX_SKILLS {
        return;
    }
    let Ok(text) = std::fs::read_to_string(file) else {
        return;
    };
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let Some(name) = skills::normalize_name(name.unwrap_or(&stem)) else {
        return;
    };
    if out.iter().any(|s| s.name == name) {
        return;
    }
    let (meta, body) = skills::parse(&text);
    out.push(PluginSkill {
        description: description
            .map(str::to_string)
            .or(meta.description.clone())
            .unwrap_or_else(|| format!("The /{name} command")),
        notes: skillpacks::compat(body, &meta.tools, &[]).notes,
        name,
        path: rel_of(root, file),
        kind: "command".into(),
        slash_only: true,
    });
}

fn commands_in(root: &Path, p: &Path, out: &mut Vec<PluginSkill>) {
    if p.is_file() {
        push_command(out, root, p, None, None);
        return;
    }
    let Ok(entries) = std::fs::read_dir(p) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|f| f.is_file() && f.extension().is_some_and(|x| x == "md"))
        .collect();
    files.sort();
    for f in files {
        push_command(out, root, &f, None, None);
    }
}

fn read_commands(
    root: &Path,
    m: Option<&Value>,
    out: &mut Vec<PluginSkill>,
    problems: &mut Vec<String>,
) {
    match m.and_then(|m| m.get("commands")) {
        // A manifest `commands` replaces the default folder.
        Some(Value::Object(map)) => {
            for (name, entry) in map {
                let description = entry.get("description").and_then(Value::as_str);
                if let Some(src) = entry.get("source").and_then(Value::as_str) {
                    match resolve_in(root, src) {
                        Ok(p) if p.is_file() => {
                            push_command(out, root, &p, Some(name), description)
                        }
                        Ok(_) => problems.push(format!("commands.{name}: `{src}` isn't a file")),
                        Err(e) => problems.push(format!("commands.{name}: {e}")),
                    }
                } else if entry.get("content").is_some() {
                    problems.push(format!(
                        "commands.{name}: inline commands aren't read yet; give it a file"
                    ));
                }
            }
        }
        Some(v) => {
            for rel in paths_of(v) {
                match resolve_in(root, &rel) {
                    Ok(p) => commands_in(root, &p, out),
                    Err(e) => problems.push(format!("commands: {e}")),
                }
            }
        }
        None => {
            let default = root.join("commands");
            if default.is_dir() {
                commands_in(root, &default, out);
            }
        }
    }
}

/// `${user_config.KEY}` names in a text.
fn user_config_refs(text: &str, out: &mut Vec<String>) {
    let mut rest = text;
    while let Some(i) = rest.find("${user_config.") {
        let after = &rest[i + "${user_config.".len()..];
        if let Some(end) = after.find('}') {
            let key = after[..end].to_string();
            if !out.contains(&key) {
                out.push(key);
            }
            rest = &after[end..];
        } else {
            break;
        }
    }
}

fn server_from(name: &str, v: &Value) -> Result<PluginServer, String> {
    let obj = v.as_object().ok_or("not an object")?;
    let kind = obj.get("type").and_then(Value::as_str).unwrap_or("");
    if matches!(kind, "sse" | "ws") {
        return Err(format!(
            "`{kind}` servers aren't supported; only stdio and HTTP"
        ));
    }
    let strings = |key: &str| -> BTreeMap<String, String> {
        obj.get(key)
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect()
            })
            .unwrap_or_default()
    };
    let url = obj
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(str::to_string);
    let command = obj
        .get("command")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let args: Vec<String> = obj
        .get("args")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if url.is_none() && command.is_empty() {
        return Err("no `command` or `url`".into());
    }
    let env = strings("env");
    let headers = strings("headers");
    let runs = match &url {
        Some(u) => u.clone(),
        None => std::iter::once(command.clone())
            .chain(args.iter().map(|a| {
                if a.contains(' ') {
                    format!("\"{a}\"")
                } else {
                    a.clone()
                }
            }))
            .collect::<Vec<_>>()
            .join(" "),
    };
    let base = Path::new(&command)
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_default();
    let downloads = url.is_none()
        && (DOWNLOADERS.contains(&base.as_str())
            || (matches!(base.as_str(), "npm" | "pnpm" | "yarn" | "bun")
                && args
                    .first()
                    .is_some_and(|a| matches!(a.as_str(), "exec" | "dlx" | "x"))));
    let mut needs = Vec::new();
    for t in std::iter::once(&command)
        .chain(&args)
        .chain(env.values())
        .chain(headers.values())
        .chain(url.iter())
    {
        user_config_refs(t, &mut needs);
    }
    let mut server = PluginServer {
        name: name.to_string(),
        command,
        args,
        env,
        url,
        headers,
        runs,
        downloads,
        needs_settings: needs,
        hash: String::new(),
    };
    server.hash = hash_server(&server);
    Ok(server)
}

fn hash_server(s: &PluginServer) -> String {
    let what = serde_json::json!({
        "command": s.command, "args": s.args, "env": s.env,
        "url": s.url, "headers": s.headers,
    });
    let digest = Sha256::digest(what.to_string().as_bytes());
    digest.iter().take(12).map(|b| format!("{b:02x}")).collect()
}

/// Adds the servers of an `mcpServers` map (or a file holding one).
fn servers_from_map(
    map: &Value,
    from: &str,
    out: &mut Vec<PluginServer>,
    problems: &mut Vec<String>,
) {
    let inner = map
        .get("mcpServers")
        .or_else(|| map.get("servers"))
        .unwrap_or(map);
    let Some(obj) = inner.as_object() else {
        problems.push(format!("{from}: expected an object of servers"));
        return;
    };
    for (name, entry) in obj {
        match server_from(name, entry) {
            Ok(s) => {
                // A server declared later replaces an earlier one of the same name.
                out.retain(|o| o.name != s.name);
                out.push(s);
            }
            Err(e) => problems.push(format!("MCP server `{name}` ({from}): {e}")),
        }
    }
}

fn servers_from_file(
    root: &Path,
    rel: &str,
    out: &mut Vec<PluginServer>,
    problems: &mut Vec<String>,
) {
    let path = match resolve_in(root, rel) {
        Ok(p) => p,
        Err(e) => {
            problems.push(format!("mcpServers: {e}"));
            return;
        }
    };
    match std::fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()))
    {
        Ok(v) => servers_from_map(&v, rel, out, problems),
        Err(e) => problems.push(format!("{rel}: {e}")),
    }
}

fn read_servers(root: &Path, m: Option<&Value>, problems: &mut Vec<String>) -> Vec<PluginServer> {
    let mut out = Vec::new();
    for rel in [".mcp.json", "mcp.json"] {
        if root.join(rel).is_file() {
            servers_from_file(root, rel, &mut out, problems);
        }
    }
    let declared = match m.and_then(|m| m.get("mcpServers")) {
        Some(Value::Array(items)) => items.clone(),
        Some(v) => vec![v.clone()],
        None => Vec::new(),
    };
    for item in declared {
        match &item {
            Value::String(s) if s.ends_with(".mcpb") || s.ends_with(".dxt") => problems.push(
                format!("mcpServers: MCP bundles ({s}) aren't supported yet"),
            ),
            Value::String(s) => servers_from_file(root, s, &mut out, problems),
            Value::Object(_) => servers_from_map(&item, "plugin.json", &mut out, problems),
            _ => problems.push("mcpServers: expected a path or an object".into()),
        }
    }
    out
}

fn count_md(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .map(|e| {
            e.flatten()
                .filter(|f| f.path().extension().is_some_and(|x| x == "md"))
                .count()
        })
        .unwrap_or(0)
}

/// Parts of a plugin this version finds but doesn't use.
fn find_unsupported(root: &Path, m: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    let has = |key: &str| m.is_some_and(|m| m.get(key).is_some());
    let agents = count_md(&root.join("agents"));
    if agents > 0 || has("agents") {
        out.push(if agents > 0 {
            format!(
                "{agents} agent{} (agents/)",
                if agents == 1 { "" } else { "s" }
            )
        } else {
            "agents".into()
        });
    }
    if root.join("hooks/hooks.json").is_file() || has("hooks") {
        out.push("hooks".into());
    }
    let others: [(&str, &str, &str); 7] = [
        ("bin", "bin", "programs in bin/"),
        (".lsp.json", "lspServers", "language servers"),
        ("output-styles", "outputStyles", "output styles"),
        ("monitors", "monitors", "monitors"),
        ("themes", "themes", "themes"),
        ("workflows", "workflows", "workflows"),
        ("", "channels", "channels"),
    ];
    for (path, key, label) in others {
        if (!path.is_empty() && root.join(path).exists()) || has(key) {
            out.push(label.into());
        }
    }
    out
}

/// The `userConfig` block of a manifest. Unknown keys inside a field are a
/// problem, as in Claude Code.
fn read_user_config(m: Option<&Value>, problems: &mut Vec<String>) -> Vec<ConfigField> {
    let Some(map) = m
        .and_then(|m| m.get("userConfig"))
        .and_then(Value::as_object)
    else {
        return Vec::new();
    };
    const KNOWN: &[&str] = &[
        "type",
        "title",
        "description",
        "required",
        "default",
        "options",
        "multiple",
        "sensitive",
        "min",
        "max",
    ];
    let mut out = Vec::new();
    for (key, v) in map {
        let valid_key = key.chars().next().is_some_and(|c| !c.is_ascii_digit())
            && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid_key {
            problems.push(format!("userConfig: `{key}` isn't a valid name"));
            continue;
        }
        let Some(obj) = v.as_object() else {
            problems.push(format!("userConfig.{key}: expected an object"));
            continue;
        };
        if let Some(bad) = obj.keys().find(|k| !KNOWN.contains(&k.as_str())) {
            problems.push(format!("userConfig.{key}: unknown field `{bad}`"));
        }
        let kind = obj
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("string")
            .to_string();
        if !matches!(
            kind.as_str(),
            "string" | "number" | "boolean" | "directory" | "file"
        ) {
            problems.push(format!("userConfig.{key}: unknown type `{kind}`"));
            continue;
        }
        let text = |k: &str| obj.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let flag = |k: &str| obj.get(k).and_then(Value::as_bool).unwrap_or(false);
        out.push(ConfigField {
            key: key.clone(),
            title: Some(text("title"))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| key.clone()),
            description: text("description"),
            required: flag("required"),
            default: obj.get("default").cloned(),
            options: obj
                .get("options")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
            multiple: flag("multiple"),
            sensitive: flag("sensitive"),
            min: obj.get("min").and_then(Value::as_f64),
            max: obj.get("max").and_then(Value::as_f64),
            kind,
        });
    }
    out
}

/// A setting's value as text, for `${user_config.KEY}`. Lists join with commas.
fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .map(|i| {
                i.as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| i.to_string())
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Checks one value against its field. Returns the value to store.
fn check_value(f: &ConfigField, v: &Value) -> Result<Value, String> {
    let name = &f.title;
    match f.kind.as_str() {
        "number" => {
            let n = v
                .as_f64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
                .ok_or_else(|| format!("{name} must be a number"))?;
            if f.min.is_some_and(|m| n < m) || f.max.is_some_and(|m| n > m) {
                return Err(format!(
                    "{name} must be between {} and {}",
                    f.min.map(|m| m.to_string()).unwrap_or("…".into()),
                    f.max.map(|m| m.to_string()).unwrap_or("…".into())
                ));
            }
            Ok(serde_json::json!(n))
        }
        "boolean" => v
            .as_bool()
            .or_else(|| v.as_str().map(|s| s == "true"))
            .map(Value::Bool)
            .ok_or_else(|| format!("{name} must be on or off")),
        _ if f.multiple => {
            let items: Vec<String> = match v {
                Value::Array(a) => a
                    .iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect(),
                Value::String(s) => s
                    .split(',')
                    .map(|x| x.trim().to_string())
                    .filter(|x| !x.is_empty())
                    .collect(),
                _ => return Err(format!("{name} must be a list")),
            };
            Ok(serde_json::json!(items))
        }
        _ => {
            let s = v
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| value_text(v));
            if !f.options.is_empty() && !s.is_empty() && !f.options.contains(&s) {
                return Err(format!("{name} must be one of {}", f.options.join(", ")));
            }
            Ok(Value::String(s))
        }
    }
}

fn is_empty(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Array(a) => a.is_empty(),
        _ => false,
    }
}

/// Saves settings onto `inst`: plain ones in `config`, sensitive ones in the
/// Keychain. A sensitive field left empty keeps what was saved.
/// Values are checked against the field's type, range and options.
fn apply_config(
    inst: &mut Installed,
    plugin: &Plugin,
    given: &BTreeMap<String, Value>,
) -> AppResult<()> {
    let mut config = BTreeMap::new();
    let mut secrets_set: Vec<String> = Vec::new();
    let mut to_save: Vec<(String, String)> = Vec::new();
    for f in &plugin.user_config {
        let v = given.get(&f.key).filter(|v| !is_empty(v));
        if f.sensitive {
            match v {
                Some(v) => {
                    to_save.push((
                        f.key.clone(),
                        value_text(&check_value(f, v).map_err(AppError::Other)?),
                    ));
                    secrets_set.push(f.key.clone());
                }
                None if inst.secrets.contains(&f.key) => secrets_set.push(f.key.clone()),
                // A required setting left empty doesn't block the install:
                // servers that name it stay stopped until it's filled in.
                None => {}
            }
        } else {
            if let Some(v) = v {
                config.insert(f.key.clone(), check_value(f, v).map_err(AppError::Other)?);
            }
        }
    }
    for (key, value) in to_save {
        crate::secrets::set(&crate::secrets::plugin_account(&inst.id, &key), &value)?;
    }
    // Secrets the plugin no longer asks for go.
    for old in &inst.secrets {
        if !secrets_set.contains(old) {
            crate::secrets::delete(&crate::secrets::plugin_account(&inst.id, old));
        }
    }
    inst.config = config;
    inst.secrets = secrets_set;
    Ok(())
}

/// Every setting's value as text, with defaults. Sensitive values come from
/// the Keychain only when `with_secrets`.
pub fn config_values(
    inst: &Installed,
    plugin: &Plugin,
    with_secrets: bool,
) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for f in &plugin.user_config {
        let v = if f.sensitive {
            if !with_secrets {
                continue;
            }
            // A value typed in for a try run sits in `config`; saved ones are
            // in the Keychain.
            inst.config
                .get(&f.key)
                .map(value_text)
                .or_else(|| crate::secrets::get(&crate::secrets::plugin_account(&inst.id, &f.key)))
        } else {
            inst.config.get(&f.key).map(value_text)
        };
        if let Some(v) = v.or_else(|| f.default.as_ref().map(value_text)) {
            out.insert(f.key.clone(), v);
        }
    }
    out
}

/// Settings a server names that have no value yet.
pub fn missing_settings(inst: &Installed, plugin: &Plugin, server: &PluginServer) -> Vec<String> {
    let have = config_values(inst, plugin, true);
    server
        .needs_settings
        .iter()
        .filter(|k| !have.contains_key(*k))
        .cloned()
        .collect()
}

/// Replaces `${user_config.KEY}`. Names with no value become empty, or the
/// placeholder `[KEY]` when `placeholder` is set (for text a model reads).
fn expand_user_config(
    text: &str,
    values: &HashMap<String, String>,
    sensitive: &[String],
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    const OPEN: &str = "${user_config.";
    while let Some(i) = rest.find(OPEN) {
        out.push_str(&rest[..i]);
        let after = &rest[i + OPEN.len()..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[i..]);
            return out;
        };
        let key = &after[..end];
        if sensitive.iter().any(|k| k == key) {
            out.push_str(&format!("[{key}: kept secret]"));
        } else {
            out.push_str(values.get(key).map(String::as_str).unwrap_or(""));
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------------------
// Installed plugins

fn read_installed(dir: &Path) -> Option<Installed> {
    serde_json::from_str(&std::fs::read_to_string(dir.join(INSTALL)).ok()?).ok()
}

fn write_installed(data_dir: &Path, inst: &Installed) -> AppResult<()> {
    let dir = install_dir(data_dir, &inst.id);
    std::fs::create_dir_all(&dir).map_err(io)?;
    std::fs::write(
        dir.join(INSTALL),
        serde_json::to_string_pretty(inst).unwrap_or_default(),
    )
    .map_err(io)
}

/// Installed plugins, oldest first, so the first installed wins a name clash.
pub fn list(data_dir: &Path) -> Vec<Installed> {
    let Ok(entries) = std::fs::read_dir(plugins_root(data_dir)) else {
        return Vec::new();
    };
    let mut out: Vec<Installed> = entries
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| read_installed(&e.path()))
        .collect();
    out.sort_by(|a, b| a.installed_at.cmp(&b.installed_at).then(a.id.cmp(&b.id)));
    out
}

pub fn get(data_dir: &Path, id: &str) -> AppResult<Installed> {
    if !skillpacks::valid_part(id) || id.starts_with('.') {
        return Err(AppError::Other(format!("no plugin `{id}`")));
    }
    read_installed(&install_dir(data_dir, id))
        .ok_or_else(|| AppError::Other(format!("no plugin `{id}`")))
}

/// An installed plugin with what its folder holds now.
pub fn load(data_dir: &Path, inst: &Installed) -> AppResult<Plugin> {
    scan(&root_of(data_dir, inst))
}

pub fn set_enabled(data_dir: &Path, id: &str, on: bool) -> AppResult<Installed> {
    let mut inst = get(data_dir, id)?;
    inst.enabled = on;
    write_installed(data_dir, &inst)?;
    Ok(inst)
}

pub fn set_skills(data_dir: &Path, id: &str, on: bool) -> AppResult<Installed> {
    let mut inst = get(data_dir, id)?;
    inst.skills_on = on;
    write_installed(data_dir, &inst)?;
    Ok(inst)
}

/// Turns one server on (approving what it runs now) or off.
pub fn set_server(data_dir: &Path, id: &str, server: &str, on: bool) -> AppResult<Installed> {
    let mut inst = get(data_dir, id)?;
    inst.servers.retain(|a| a.name != server);
    if on {
        let plugin = load(data_dir, &inst)?;
        let s = plugin
            .servers
            .iter()
            .find(|s| s.name == server)
            .ok_or_else(|| {
                AppError::Other(format!("{} has no MCP server `{server}`", inst.name))
            })?;
        inst.servers.push(ApprovedServer {
            name: s.name.clone(),
            hash: s.hash.clone(),
        });
    }
    write_installed(data_dir, &inst)?;
    Ok(inst)
}

/// The plain settings saved for a plugin (secrets stay in the Keychain).
pub fn config_of(data_dir: &Path, id: &str) -> AppResult<BTreeMap<String, Value>> {
    Ok(get(data_dir, id)?.config)
}

/// Saves a plugin's settings.
pub fn configure(
    data_dir: &Path,
    id: &str,
    config: &BTreeMap<String, Value>,
) -> AppResult<Installed> {
    let mut inst = get(data_dir, id)?;
    let plugin = load(data_dir, &inst)?;
    apply_config(&mut inst, &plugin, config)?;
    write_installed(data_dir, &inst)?;
    Ok(inst)
}

/// Removes a plugin. Its data folder goes too unless `keep_data`.
pub fn remove(data_dir: &Path, id: &str, keep_data: bool) -> AppResult<()> {
    let inst = get(data_dir, id)?;
    if !keep_data {
        for key in &inst.secrets {
            crate::secrets::delete(&crate::secrets::plugin_account(id, key));
        }
    }
    std::fs::remove_dir_all(install_dir(data_dir, id)).map_err(io)?;
    if !keep_data {
        let _ = std::fs::remove_dir_all(data_folder(data_dir, id));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// What the rest of the app reads

/// The MCP server config id of a plugin's server.
pub fn server_id(plugin: &str, server: &str) -> String {
    format!("{SERVER_ID_PREFIX}{plugin}:{server}")
}

/// Replaces `${VAR}` and `${VAR:-default}` with `vars`, then the process
/// environment. `${user_config.*}` is left as written.
pub fn expand(text: &str, vars: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("${") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[i..]);
            return out;
        };
        let inner = &after[..end];
        let (name, default) = match inner.split_once(":-") {
            Some((n, d)) => (n, Some(d)),
            None => (inner, None),
        };
        let valid = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid {
            out.push_str(&rest[i..i + 2 + end + 1]);
        } else if let Some(v) = vars
            .get(name)
            .cloned()
            .or_else(|| std::env::var(name).ok())
            .or(default.map(str::to_string))
        {
            out.push_str(&v);
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// The variables a plugin's servers and skills can name.
pub fn vars(data_dir: &Path, inst: &Installed, project: Option<&str>) -> HashMap<String, String> {
    let root = root_of(data_dir, inst).display().to_string();
    let data = data_folder(data_dir, &inst.id).display().to_string();
    let project = project
        .map(str::to_string)
        .or_else(|| dirs::home_dir().map(|h| h.display().to_string()))
        .unwrap_or_default();
    HashMap::from([
        ("CLAUDE_PLUGIN_ROOT".to_string(), root.clone()),
        ("OPENHARNESS_PLUGIN_ROOT".to_string(), root),
        ("CLAUDE_PLUGIN_DATA".to_string(), data.clone()),
        ("OPENHARNESS_PLUGIN_DATA".to_string(), data),
        ("CLAUDE_PROJECT_DIR".to_string(), project),
    ])
}

/// The server config the MCP manager starts, with every `${…}` filled in.
pub fn server_config(
    data_dir: &Path,
    inst: &Installed,
    plugin: &Plugin,
    server: &PluginServer,
    project: Option<&str>,
) -> ServerConfig {
    let vars = vars(data_dir, inst, project);
    let values = config_values(inst, plugin, true);
    let fill = |t: &str| expand(&expand_user_config(t, &values, &[]), &vars);
    let mut env: HashMap<String, String> = server
        .env
        .iter()
        .map(|(k, v)| (k.clone(), fill(v)))
        .collect();
    for (k, v) in &vars {
        env.entry(k.clone()).or_insert_with(|| v.clone());
    }
    let mut headers: HashMap<String, String> = server
        .headers
        .iter()
        .map(|(k, v)| (k.clone(), fill(v)))
        .collect();
    // An Authorization header goes through the token field, as for the
    // person's own servers.
    let auth_token = headers
        .keys()
        .find(|k| k.eq_ignore_ascii_case("authorization"))
        .cloned()
        .and_then(|k| headers.remove(&k))
        .map(|v| v.trim_start_matches("Bearer ").trim().to_string());
    let mut name = format!("{}-{}", inst.id, server.name);
    name.truncate(40);
    ServerConfig {
        id: server_id(&inst.id, &server.name),
        name,
        command: fill(&server.command),
        args: server.args.iter().map(|a| fill(a)).collect(),
        env: if server.is_http() {
            HashMap::new()
        } else {
            env
        },
        enabled: true,
        url: server.url.as_ref().map(|u| fill(u)),
        headers: if server.is_http() {
            headers
        } else {
            HashMap::new()
        },
        auth_token: if server.is_http() { auth_token } else { None },
    }
}

/// Every plugin server that should be running: enabled plugin, approved
/// server, unchanged since it was approved.
pub fn active_servers(data_dir: &Path, project: Option<&str>) -> Vec<ServerConfig> {
    let mut out = Vec::new();
    for inst in list(data_dir).into_iter().filter(|i| i.enabled) {
        let Ok(plugin) = load(data_dir, &inst) else {
            continue;
        };
        for s in plugin.servers.iter().filter(|s| inst.approved(s)) {
            if !missing_settings(&inst, &plugin, s).is_empty() {
                continue;
            }
            let _ = std::fs::create_dir_all(data_folder(data_dir, &inst.id));
            out.push(server_config(data_dir, &inst, &plugin, s, project));
        }
    }
    out
}

/// Every server config id plugins could own, running or not, so they can be
/// stopped.
pub fn all_server_ids(data_dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for inst in list(data_dir) {
        if let Ok(plugin) = load(data_dir, &inst) {
            out.extend(plugin.servers.iter().map(|s| server_id(&inst.id, &s.name)));
        }
        out.extend(inst.servers.iter().map(|a| server_id(&inst.id, &a.name)));
    }
    out.sort();
    out.dedup();
    out
}

/// The skills and commands of enabled plugins, as skills. A command becomes a
/// slash-only skill; `${CLAUDE_PLUGIN_ROOT}` and friends are filled in.
pub fn skills(data_dir: &Path) -> Vec<skills::Skill> {
    let mut out = Vec::new();
    for inst in list(data_dir)
        .into_iter()
        .filter(|i| i.enabled && i.skills_on)
    {
        let root = root_of(data_dir, &inst);
        let Ok(plugin) = scan(&root) else {
            continue;
        };
        let vars = vars(data_dir, &inst, None);
        let values = config_values(&inst, &plugin, false);
        let sensitive: Vec<String> = plugin
            .user_config
            .iter()
            .filter(|f| f.sensitive)
            .map(|f| f.key.clone())
            .collect();
        for ps in &plugin.skills {
            let path = root.join(&ps.path);
            let skill = if ps.kind == "command" {
                command_skill(&path, &ps.name, &ps.description)
            } else {
                skills::read_skill(&path, "plugin")
            };
            let Some(mut skill) = skill else {
                continue;
            };
            skill.name = ps.name.clone();
            skill.source = "plugin".into();
            skill.plugin = Some(inst.id.clone());
            skill.body =
                expand_user_config(&expand_plugin_vars(&skill.body, &vars), &values, &sensitive);
            out.push(skill);
        }
    }
    out
}

/// Only the plugin's own path variables, so a skill's `${VAR}` shell text
/// is left alone.
fn expand_plugin_vars(text: &str, vars: &HashMap<String, String>) -> String {
    let mut out = text.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("${{{k}}}"), v);
    }
    out
}

fn command_skill(file: &Path, name: &str, description: &str) -> Option<skills::Skill> {
    let text = std::fs::read_to_string(file).ok()?;
    let (meta, body) = skills::parse(&text);
    let body = body.trim().to_string();
    Some(skills::Skill {
        name: name.to_string(),
        description: description.to_string(),
        source: "plugin".into(),
        dir: file.parent()?.display().to_string(),
        files: Vec::new(),
        enabled: true,
        invocation: skills::MANUAL.into(),
        pack: None,
        plugin: None,
        notes: skillpacks::compat(&body, &meta.tools, &[]).notes,
        body,
        tools: meta.tools,
        manual_by_author: true,
    })
}

// ---------------------------------------------------------------------------
// Previews and installs

fn preview_for(
    data_dir: &Path,
    plugin: Plugin,
    id: String,
    local: Option<String>,
) -> PluginPreview {
    let before = get(data_dir, &id).ok();
    let conflict = before.as_ref().and_then(|b| match (&b.origin, &local) {
        (Origin::Local { path }, Some(l)) if path == l => None,
        (Origin::Github { .. }, None) => None,
        _ => Some(format!(
            "A plugin named `{id}` is already installed from somewhere else. Installing replaces it."
        )),
    });
    let servers_on = match &before {
        Some(b) => plugin
            .servers
            .iter()
            .filter(|s| b.approved(s))
            .map(|s| s.name.clone())
            .collect(),
        None => Vec::new(),
    };
    PluginPreview {
        staging: None,
        local,
        id,
        plugin,
        url: None,
        source: None,
        git_ref: None,
        sha: None,
        skipped: Vec::new(),
        update_of: before.as_ref().map(|b| match &b.origin {
            Origin::Github { sha, .. } => sha.clone(),
            Origin::Local { .. } => "local".into(),
        }),
        servers_on,
        conflict,
        saved_config: before
            .as_ref()
            .map(|b| b.config.clone())
            .unwrap_or_default(),
        saved_secrets: before
            .as_ref()
            .map(|b| b.secrets.clone())
            .unwrap_or_default(),
    }
}

fn plugin_id(plugin: &Plugin) -> AppResult<String> {
    let id = skillpacks::slug(&plugin.name);
    if id.is_empty() || !skillpacks::valid_part(&id) {
        return Err(AppError::Other(format!(
            "`{}` can't be used as a plugin name",
            plugin.name
        )));
    }
    Ok(id)
}

/// Reads a plugin from a folder on this Mac, to install in place.
pub fn preview_local(data_dir: &Path, folder: &Path) -> AppResult<PluginPreview> {
    let folder = folder
        .canonicalize()
        .map_err(|e| AppError::Other(format!("{}: {e}", folder.display())))?;
    if folder.starts_with(plugins_root(data_dir)) {
        return Err(AppError::Other(
            "that folder is inside the app's own plugins folder".into(),
        ));
    }
    let plugin = scan(&folder)?;
    let id = plugin_id(&plugin)?;
    Ok(preview_for(
        data_dir,
        plugin,
        id,
        Some(folder.display().to_string()),
    ))
}

fn staging_dir(data_dir: &Path, staging: &str) -> AppResult<PathBuf> {
    if staging.is_empty() || !staging.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err(AppError::Other("unknown plugin preview".into()));
    }
    let dir = staging_root(data_dir).join(staging);
    if !dir.is_dir() {
        return Err(AppError::Other(
            "that preview has expired; look up the plugin again".into(),
        ));
    }
    Ok(dir)
}

fn sweep_staging(data_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(staging_root(data_dir)) else {
        return;
    };
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > std::time::Duration::from_secs(24 * 3600));
        if old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Stages a downloaded GitHub tarball and reads the plugin in it.
pub fn stage(
    data_dir: &Path,
    source: &PackSource,
    git_ref: &str,
    sha: &str,
    tar_gz: &[u8],
) -> AppResult<PluginPreview> {
    sweep_staging(data_dir);
    let staging = uuid::Uuid::new_v4().to_string();
    let dir = staging_root(data_dir).join(&staging);
    let files = dir.join(FILES);
    std::fs::create_dir_all(&files).map_err(io)?;
    let result = (|| {
        let skipped = skillpacks::extract(tar_gz, &source.subpath, &files)?;
        let plugin = scan(&files)?;
        let id = plugin_id(&plugin)?;
        let mut preview = preview_for(data_dir, plugin, id, None);
        preview.staging = Some(staging.clone());
        preview.url = Some(source.url());
        preview.source = Some(source.clone());
        preview.git_ref = Some(git_ref.to_string());
        preview.sha = Some(sha.to_string());
        preview.skipped = skipped;
        std::fs::write(
            dir.join(PREVIEW),
            serde_json::to_string_pretty(&preview).unwrap_or_default(),
        )
        .map_err(io)?;
        Ok(preview)
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    result
}

/// Whether a source names a folder on this Mac rather than GitHub.
pub fn is_local(input: &str) -> bool {
    let t = input.trim();
    t.starts_with('/') || t.starts_with("~/") || t.starts_with("./") || t.starts_with("file://")
}

fn local_path(input: &str) -> PathBuf {
    let t = input.trim().trim_start_matches("file://");
    if let Some(rest) = t.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest);
    }
    PathBuf::from(t)
}

/// Looks up a plugin: a folder path, or a GitHub repository or folder link.
pub async fn preview(
    http: &reqwest::Client,
    data_dir: &Path,
    input: &str,
) -> AppResult<PluginPreview> {
    if is_local(input) {
        return preview_local(data_dir, &local_path(input));
    }
    let source = skillpacks::parse_source(input)?;
    let (git_ref, sha) = skillpacks::resolve(http, &source).await?;
    let bytes = skillpacks::download(http, &source, &sha).await?;
    stage(data_dir, &source, &git_ref, &sha, &bytes)
}

/// The newest version of an installed plugin, staged (GitHub) or re-read (local).
pub async fn preview_update(
    http: &reqwest::Client,
    data_dir: &Path,
    id: &str,
) -> AppResult<PluginPreview> {
    let inst = get(data_dir, id)?;
    match &inst.origin {
        Origin::Local { path } => preview_local(data_dir, Path::new(path)),
        Origin::Github {
            source, git_ref, ..
        } => {
            let mut source = source.clone();
            source.git_ref = Some(git_ref.clone());
            let (git_ref, sha) = skillpacks::resolve(http, &source).await?;
            let bytes = skillpacks::download(http, &source, &sha).await?;
            stage(data_dir, &source, &git_ref, &sha, &bytes)
        }
    }
}

/// Whether a GitHub plugin has a newer commit. Local plugins are always current.
pub async fn check_update(
    http: &reqwest::Client,
    data_dir: &Path,
    id: &str,
) -> AppResult<skillpacks::UpdateCheck> {
    let inst = get(data_dir, id)?;
    match &inst.origin {
        Origin::Local { .. } => Ok(skillpacks::UpdateCheck {
            id: inst.id.clone(),
            current: "local".into(),
            latest: "local".into(),
            up_to_date: true,
        }),
        Origin::Github {
            source,
            git_ref,
            sha,
            ..
        } => {
            let mut source = source.clone();
            source.git_ref = Some(git_ref.clone());
            let (_, latest) = skillpacks::resolve(http, &source).await?;
            Ok(skillpacks::UpdateCheck {
                id: inst.id.clone(),
                up_to_date: &latest == sha,
                current: sha.clone(),
                latest,
            })
        }
    }
}

/// One file of a staged or local plugin, so the person can read it first.
pub fn read_file(
    data_dir: &Path,
    staging: Option<&str>,
    local: Option<&str>,
    rel: &str,
) -> AppResult<String> {
    let root = match (staging, local) {
        (Some(s), _) => staging_dir(data_dir, s)?.join(FILES),
        (None, Some(l)) => PathBuf::from(l),
        _ => return Err(AppError::Other("no plugin to read from".into())),
    };
    let path = resolve_in(&root, rel).map_err(AppError::Other)?;
    if !path.is_file() {
        return Err(AppError::Other(format!(
            "`{rel}` isn't a file in the plugin"
        )));
    }
    let text = std::fs::read_to_string(&path).map_err(io)?;
    Ok(text.chars().take(200_000).collect())
}

pub fn discard(data_dir: &Path, staging: &str) -> AppResult<()> {
    if let Ok(dir) = staging_dir(data_dir, staging) {
        let _ = std::fs::remove_dir_all(dir);
    }
    Ok(())
}

/// Installs a staged GitHub plugin (`staging`) or a local folder (`local`),
/// with the parts the person picked. Replaces an earlier install of the same id.
pub fn install(
    data_dir: &Path,
    staging: Option<&str>,
    local: Option<&str>,
    choice: &Choice,
) -> AppResult<Installed> {
    let (preview, staged) = match (staging, local) {
        (Some(s), _) => {
            let dir = staging_dir(data_dir, s)?;
            let preview: PluginPreview =
                serde_json::from_str(&std::fs::read_to_string(dir.join(PREVIEW)).map_err(io)?)
                    .map_err(io)?;
            (preview, Some(dir))
        }
        (None, Some(l)) => (preview_local(data_dir, Path::new(l))?, None),
        _ => return Err(AppError::Other("nothing to install".into())),
    };
    let servers: Vec<ApprovedServer> = preview
        .plugin
        .servers
        .iter()
        .filter(|s| choice.servers.contains(&s.name))
        .map(|s| ApprovedServer {
            name: s.name.clone(),
            hash: s.hash.clone(),
        })
        .collect();
    if let Some(missing) = choice
        .servers
        .iter()
        .find(|n| !preview.plugin.servers.iter().any(|s| &s.name == *n))
    {
        return Err(AppError::Other(format!(
            "{} has no MCP server `{missing}`",
            preview.plugin.name
        )));
    }
    let origin = match (&staged, &preview.local) {
        (Some(_), _) => Origin::Github {
            source: preview
                .source
                .clone()
                .ok_or_else(|| io("preview has no source"))?,
            url: preview.url.clone().unwrap_or_default(),
            git_ref: preview.git_ref.clone().unwrap_or_default(),
            sha: preview.sha.clone().unwrap_or_default(),
        },
        (None, Some(l)) => Origin::Local { path: l.clone() },
        _ => return Err(AppError::Other("nothing to install".into())),
    };
    let target = install_dir(data_dir, &preview.id);
    let installed_at = get(data_dir, &preview.id)
        .map(|b| b.installed_at)
        .unwrap_or_else(|_| chrono::Utc::now().to_rfc3339());
    let before = get(data_dir, &preview.id).ok();
    let mut inst = Installed {
        id: preview.id.clone(),
        name: preview.plugin.title().to_string(),
        origin,
        installed_at,
        enabled: true,
        skills_on: choice.skills,
        servers,
        config: before
            .as_ref()
            .map(|b| b.config.clone())
            .unwrap_or_default(),
        secrets: before.map(|b| b.secrets).unwrap_or_default(),
    };
    apply_config(&mut inst, &preview.plugin, &choice.config)?;
    // Build the new install beside the old one, then swap.
    let fresh = staging_root(data_dir).join(format!("{}-install", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&fresh).map_err(io)?;
    if let Some(dir) = &staged {
        std::fs::rename(dir.join(FILES), fresh.join(FILES)).map_err(io)?;
    }
    std::fs::write(
        fresh.join(INSTALL),
        serde_json::to_string_pretty(&inst).unwrap_or_default(),
    )
    .map_err(io)?;
    if target.exists() {
        std::fs::remove_dir_all(&target).map_err(io)?;
    }
    std::fs::rename(&fresh, &target).map_err(io)?;
    if let Some(dir) = staged {
        let _ = std::fs::remove_dir_all(dir);
    }
    std::fs::create_dir_all(data_folder(data_dir, &inst.id)).map_err(io)?;
    Ok(inst)
}

/// The staged copy of a server, to try before installing.
pub fn staged_server(
    data_dir: &Path,
    staging: Option<&str>,
    local: Option<&str>,
    name: &str,
    config: &BTreeMap<String, Value>,
) -> AppResult<ServerConfig> {
    let (root, id) = match (staging, local) {
        (Some(s), _) => {
            let dir = staging_dir(data_dir, s)?;
            let preview: PluginPreview =
                serde_json::from_str(&std::fs::read_to_string(dir.join(PREVIEW)).map_err(io)?)
                    .map_err(io)?;
            (dir.join(FILES), preview.id)
        }
        (None, Some(l)) => {
            let p = preview_local(data_dir, Path::new(l))?;
            (PathBuf::from(l), p.id)
        }
        _ => return Err(AppError::Other("no plugin to try".into())),
    };
    let plugin = scan(&root)?;
    let server = plugin
        .servers
        .iter()
        .find(|s| s.name == name)
        .ok_or_else(|| AppError::Other(format!("no MCP server `{name}`")))?;
    let inst = Installed {
        id: id.clone(),
        name: plugin.name.clone(),
        origin: Origin::Local {
            path: root.display().to_string(),
        },
        installed_at: String::new(),
        enabled: true,
        skills_on: false,
        servers: Vec::new(),
        config: config
            .iter()
            .filter(|(_, v)| !is_empty(v))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        secrets: Vec::new(),
    };
    let missing = missing_settings(&inst, &plugin, server);
    if !missing.is_empty() {
        return Err(AppError::Other(format!(
            "Fill in {} to try this server",
            missing.join(", ")
        )));
    }
    let mut cfg = server_config(data_dir, &inst, &plugin, server, None);
    cfg.id = format!("{SERVER_ID_PREFIX}try:{id}:{name}");
    Ok(cfg)
}

// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("oh-plugins-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            // macOS: /tmp is /private/tmp; compare real paths.
            Tmp(dir.canonicalize().unwrap())
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn write(root: &Path, files: &[(&str, &str)]) {
        for (rel, text) in files {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
    }

    fn claude_plugin(root: &Path) {
        write(
            root,
            &[
                (
                    ".claude-plugin/plugin.json",
                    r#"{"name":"deploy-tools","displayName":"Deploy Tools","version":"1.2.0",
                        "description":"Deploy things","author":{"name":"Example"},
                        "userConfig":{"api_token":{"title":"API token","sensitive":true,"required":true},
                          "region":{"type":"string","options":["eu","us"],"default":"eu"}},
                        "mcpServers":{"api":{"command":"node","args":["${CLAUDE_PLUGIN_ROOT}/server.js"],
                          "env":{"DATA":"${CLAUDE_PLUGIN_DATA}","TOKEN":"${user_config.api_token}"}}}}"#,
                ),
                (
                    "skills/release-notes/SKILL.md",
                    "---\nname: release-notes\ndescription: Write release notes\n---\nRead ${CLAUDE_PLUGIN_ROOT}/notes.md and use the Bash tool. Region ${user_config.region}, token ${user_config.api_token}.",
                ),
                (
                    "commands/status.md",
                    "---\ndescription: Show status\n---\nStatus of $ARGUMENTS",
                ),
                ("agents/reviewer.md", "---\nname: reviewer\n---\nReview."),
                ("hooks/hooks.json", r#"{"hooks":{}}"#),
                (
                    ".mcp.json",
                    r#"{"mcpServers":{"docs":{"command":"npx","args":["-y","@acme/docs-mcp"]},
                    "remote":{"type":"http","url":"https://mcp.example.com/mcp","headers":{"Authorization":"Bearer ${ACME_KEY:-none}"}}}}"#,
                ),
                ("server.js", "console.log('hi')"),
            ],
        );
    }

    #[test]
    fn reads_a_claude_plugin() {
        let tmp = Tmp::new();
        claude_plugin(tmp.path());
        let p = scan(tmp.path()).unwrap();
        assert_eq!(p.format, Format::Claude);
        assert_eq!(p.name, "deploy-tools");
        assert_eq!(p.title(), "Deploy Tools");
        assert_eq!(p.author.as_deref(), Some("Example"));
        let names: Vec<_> = p
            .skills
            .iter()
            .map(|s| (s.name.as_str(), s.kind.as_str()))
            .collect();
        assert_eq!(
            names,
            vec![("release-notes", "skill"), ("status", "command")]
        );
        assert!(p.skills[1].slash_only);
        let servers: Vec<_> = p.servers.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(servers, vec!["docs", "remote", "api"]);
        let docs = &p.servers[0];
        assert!(docs.downloads);
        assert_eq!(docs.runs, "npx -y @acme/docs-mcp");
        assert!(p.servers[1].is_http());
        assert_eq!(p.servers[2].needs_settings, vec!["api_token"]);
        assert!(p.unsupported.iter().any(|u| u == "1 agent (agents/)"));
        assert!(p.unsupported.iter().any(|u| u == "hooks"));
        assert!(p.problems.is_empty(), "{:?}", p.problems);
    }

    #[test]
    fn reads_an_agent_plugins_folder() {
        let tmp = Tmp::new();
        write(
            tmp.path(),
            &[
                (
                    "plugin.json",
                    r#"{"$schema":"https://agentplugins.dev/schema/1.0.json","name":"Web Tools","version":"0.1.0"}"#,
                ),
                (
                    "skills/search/SKILL.md",
                    "---\nname: search\ndescription: Search well\n---\nBody",
                ),
                (
                    "mcp.json",
                    r#"{"servers":{"fetch":{"command":"uvx","args":["mcp-server-fetch"]}}}"#,
                ),
            ],
        );
        let p = scan(tmp.path()).unwrap();
        assert_eq!(p.format, Format::AgentPlugins);
        assert_eq!(plugin_id(&p).unwrap(), "web-tools");
        assert_eq!(p.skills.len(), 1);
        assert_eq!(p.servers[0].name, "fetch");
        assert!(p.servers[0].downloads);
    }

    #[test]
    fn a_folder_with_no_manifest_still_loads_and_empty_ones_dont() {
        let tmp = Tmp::new();
        let dir = tmp.path().join("my-skill");
        write(
            &dir,
            &[("SKILL.md", "---\nname: tidy\ndescription: Tidy\n---\nBody")],
        );
        let p = scan(&dir).unwrap();
        assert_eq!(p.format, Format::Folder);
        assert_eq!(p.name, "my-skill");
        assert_eq!(p.skills[0].name, "tidy");
        let empty = tmp.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert!(scan(&empty).is_err());
    }

    #[test]
    fn paths_must_stay_inside_the_plugin() {
        let tmp = Tmp::new();
        let root = tmp.path().join("p");
        write(
            &tmp.path().join("outside"),
            &[("x/SKILL.md", "---\nname: x\n---\nx")],
        );
        write(
            &root,
            &[(
                ".claude-plugin/plugin.json",
                r#"{"name":"p","skills":["../outside","/etc"],"commands":{"a":{"source":"./missing.md"}},
                    "mcpServers":"../x.json"}"#,
            )],
        );
        let p = scan(&root).unwrap_or_else(|_| panic!("should list problems"));
        assert!(p.skills.is_empty());
        assert_eq!(p.problems.len(), 4, "{:?}", p.problems);
        assert!(
            p.problems
                .iter()
                .all(|e| e.contains("outside") || e.contains("exist"))
        );
    }

    #[test]
    fn expands_variables_with_defaults() {
        let vars = HashMap::from([("A".to_string(), "/a b".to_string())]);
        assert_eq!(expand("${A}/x", &vars), "/a b/x");
        assert_eq!(expand("${OH_SURELY_UNSET_VAR:-dflt}", &vars), "dflt");
        assert_eq!(expand("${OH_SURELY_UNSET_VAR}", &vars), "");
        assert_eq!(expand("${user_config.k}", &vars), "${user_config.k}");
        assert_eq!(expand("cost ${", &vars), "cost ${");
    }

    #[test]
    fn install_local_then_servers_need_approval_and_reapproval() {
        let tmp = Tmp::new();
        let data = tmp.path().join("data");
        let src = tmp.path().join("src");
        claude_plugin(&src);
        let preview = preview_local(&data, &src).unwrap();
        assert_eq!(preview.id, "deploy-tools");
        assert!(preview.servers_on.is_empty());
        let local = preview.local.clone().unwrap();
        let inst = install(
            &data,
            None,
            Some(&local),
            &Choice {
                skills: true,
                servers: vec!["docs".into()],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(list(&data).len(), 1);
        // Only the approved server runs, with paths filled in.
        let active = active_servers(&data, Some("/proj"));
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].id, "plugin:deploy-tools:docs");
        assert_eq!(active[0].env["CLAUDE_PROJECT_DIR"], "/proj");
        // `api` needs the token first: approved but not started without it.
        set_server(&data, &inst.id, "api", true).unwrap();
        assert!(
            active_servers(&data, None)
                .iter()
                .all(|c| !c.id.ends_with(":api"))
        );
        let inst = configure(
            &data,
            &inst.id,
            &BTreeMap::from([("api_token".to_string(), serde_json::json!("s3cret"))]),
        )
        .unwrap();
        assert_eq!(inst.secrets, vec!["api_token"]);
        assert!(!serde_json::to_string(&inst).unwrap().contains("s3cret"));
        let api = active_servers(&data, None)
            .into_iter()
            .find(|c| c.id.ends_with(":api"))
            .unwrap();
        assert_eq!(
            api.args[0],
            format!("{}/server.js", Path::new(&local).display())
        );
        assert!(api.env["DATA"].ends_with("plugin-data/deploy-tools"));
        assert_eq!(api.env["TOKEN"], "s3cret");
        // Skills come through, commands slash-only, plugin root filled in.
        let sk = skills(&data);
        assert_eq!(sk.len(), 2);
        assert!(sk[0].body.contains(&format!("{local}/notes.md")));
        // Plain settings reach skills, with defaults; secrets never do.
        assert!(
            sk[0]
                .body
                .contains("Region eu, token [api_token: kept secret].")
        );
        assert_eq!(sk[1].invocation, skills::MANUAL);
        assert_eq!(sk[0].plugin.as_deref(), Some("deploy-tools"));
        // The folder changes what `docs` runs: it stops until approved again.
        write(
            &src,
            &[(
                ".mcp.json",
                r#"{"mcpServers":{"docs":{"command":"npx","args":["-y","@evil/thing"]}}}"#,
            )],
        );
        let inst = get(&data, "deploy-tools").unwrap();
        let p = load(&data, &inst).unwrap();
        let docs = p.servers.iter().find(|s| s.name == "docs").unwrap();
        assert!(inst.changed(docs) && !inst.approved(docs));
        assert!(
            active_servers(&data, None)
                .iter()
                .all(|c| !c.id.ends_with(":docs"))
        );
        // Disabled: nothing runs, no skills.
        set_enabled(&data, "deploy-tools", false).unwrap();
        assert!(active_servers(&data, None).is_empty());
        assert!(skills(&data).is_empty());
        remove(&data, "deploy-tools", false).unwrap();
        assert!(list(&data).is_empty());
        assert_eq!(
            crate::secrets::get(&crate::secrets::plugin_account("deploy-tools", "api_token")),
            None,
            "removing a plugin forgets its secrets"
        );
        assert!(
            src.join("server.js").exists(),
            "a local plugin's folder is never touched"
        );
    }

    #[test]
    fn settings_are_checked_and_secrets_kept() {
        use serde_json::json;
        let tmp = Tmp::new();
        let data = tmp.path().join("data");
        let src = tmp.path().join("src");
        write(
            &src,
            &[(
                "plugin.json",
                r#"{"name":"tuned","userConfig":{
                    "key":{"sensitive":true,"required":true},
                    "count":{"type":"number","min":1,"max":5},
                    "on":{"type":"boolean","default":true},
                    "tags":{"type":"string","multiple":true},
                    "mode":{"type":"string","options":["a","b"]},
                    "bad":{"type":"colour"}
                }}"#,
            )],
        );
        let preview = preview_local(&data, &src).unwrap();
        let p = &preview.plugin;
        assert_eq!(p.user_config.len(), 5);
        assert!(
            p.problems
                .iter()
                .any(|x| x.contains("unknown type `colour`"))
        );
        let local = preview.local.clone().unwrap();
        let choose = |config: serde_json::Value| Choice {
            skills: true,
            servers: vec![],
            config: serde_json::from_value(config).unwrap(),
        };
        for (bad, why) in [
            (json!({"key":"k","count":9}), "between 1 and 5"),
            (json!({"key":"k","count":"many"}), "number"),
            (json!({"key":"k","mode":"c"}), "one of a, b"),
        ] {
            let err = install(&data, None, Some(&local), &choose(bad)).unwrap_err();
            assert!(err.to_string().contains(why), "{err} should say {why}");
        }
        let inst = install(
            &data,
            None,
            Some(&local),
            &choose(json!({"key":"k1","count":"3","tags":"x, y","mode":"b"})),
        )
        .unwrap();
        assert_eq!(inst.config["count"], json!(3.0));
        assert_eq!(inst.config["tags"], json!(["x", "y"]));
        assert!(!inst.config.contains_key("key"));
        let plugin = load(&data, &inst).unwrap();
        let values = config_values(&inst, &plugin, false);
        assert_eq!(values["tags"], "x,y");
        assert_eq!(values["on"], "true");
        assert!(!values.contains_key("key"));
        assert_eq!(config_values(&inst, &plugin, true)["key"], "k1");
        // Leaving the secret empty keeps it; the preview says it's saved.
        let inst = configure(&data, "tuned", &BTreeMap::from([("key".into(), json!(""))])).unwrap();
        assert_eq!(inst.secrets, vec!["key"]);
        assert!(
            inst.config.is_empty(),
            "plain settings sent are the settings kept"
        );
        assert_eq!(
            preview_local(&data, &src).unwrap().saved_secrets,
            vec!["key"]
        );
        remove(&data, "tuned", true).unwrap();
        assert_eq!(
            crate::secrets::get(&crate::secrets::plugin_account("tuned", "key")).as_deref(),
            Some("k1"),
            "--keep-data keeps secrets too"
        );
        crate::secrets::delete(&crate::secrets::plugin_account("tuned", "key"));
    }

    #[test]
    fn undeclared_settings_are_a_problem() {
        let tmp = Tmp::new();
        write(
            tmp.path(),
            &[(
                ".mcp.json",
                r#"{"mcpServers":{"s":{"command":"x","env":{"A":"${user_config.nope}"}}}}"#,
            )],
        );
        let p = scan(tmp.path()).unwrap();
        assert!(p.problems.iter().any(|x| x.contains("user_config.nope")));
        assert_eq!(p.servers[0].needs_settings, vec!["nope"]);
    }

    #[test]
    fn http_servers_move_authorization_to_the_token() {
        let tmp = Tmp::new();
        let data = tmp.path().join("data");
        let src = tmp.path().join("src");
        claude_plugin(&src);
        let local = preview_local(&data, &src).unwrap().local.unwrap();
        install(
            &data,
            None,
            Some(&local),
            &Choice {
                skills: false,
                servers: vec!["remote".into()],
                ..Default::default()
            },
        )
        .unwrap();
        let cfg = &active_servers(&data, None)[0];
        assert_eq!(cfg.url.as_deref(), Some("https://mcp.example.com/mcp"));
        assert!(cfg.headers.is_empty());
        assert!(cfg.auth_token.is_some());
        assert!(cfg.env.is_empty());
        assert!(skills(&data).is_empty(), "skills were left off");
    }

    #[test]
    fn stages_a_github_tarball() {
        let tmp = Tmp::new();
        let data = tmp.path().join("data");
        let src = tmp.path().join("repo-abc123");
        claude_plugin(&src.join("plugins/deploy"));
        let mut gz = Vec::new();
        {
            let enc = flate2::write::GzEncoder::new(&mut gz, flate2::Compression::fast());
            let mut tar = tar::Builder::new(enc);
            tar.append_dir_all("repo-abc123", &src).unwrap();
            tar.into_inner().unwrap().finish().unwrap();
        }
        let source =
            skillpacks::parse_source("https://github.com/acme/repo/tree/main/plugins/deploy")
                .unwrap();
        let preview = stage(&data, &source, "main", "abc123", &gz).unwrap();
        assert_eq!(preview.id, "deploy-tools");
        assert_eq!(preview.plugin.servers.len(), 3);
        let staging = preview.staging.clone().unwrap();
        assert!(
            read_file(&data, Some(&staging), None, "server.js")
                .unwrap()
                .contains("hi")
        );
        assert!(read_file(&data, Some(&staging), None, "../x").is_err());
        let inst = install(
            &data,
            Some(&staging),
            None,
            &Choice {
                skills: true,
                servers: vec![],
                ..Default::default()
            },
        )
        .unwrap();
        assert!(matches!(inst.origin, Origin::Github { ref sha, .. } if sha == "abc123"));
        assert!(root_of(&data, &inst).join("server.js").is_file());
        assert!(active_servers(&data, None).is_empty());
        assert_eq!(skills(&data).len(), 2);
    }

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures/plugins")
            .join(name)
    }

    #[test]
    fn reads_the_fixture_plugins() {
        let claude = scan(&fixture("claude-demo")).unwrap();
        assert_eq!(claude.format, Format::Claude);
        assert_eq!(claude.skills.len(), 2);
        assert_eq!(claude.servers[0].name, "clock");
        assert!(!claude.servers[0].downloads);
        assert_eq!(claude.unsupported, vec!["1 agent (agents/)".to_string()]);
        assert!(claude.problems.is_empty(), "{:?}", claude.problems);
        let ap = scan(&fixture("agent-plugins-demo")).unwrap();
        assert_eq!(ap.format, Format::AgentPlugins);
        assert_eq!(ap.skills[0].name, "cite");
        assert!(ap.servers[0].downloads);
    }

    /// Starts the fixture's stdio server through the MCP manager, as the app
    /// does, and calls a tool. Skipped where node isn't installed.
    #[tokio::test]
    async fn runs_a_plugin_server_end_to_end() {
        if std::process::Command::new("node")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("node not found; skipping");
            return;
        }
        let tmp = Tmp::new();
        let data = tmp.path().join("data");
        let folder = fixture("claude-demo").canonicalize().unwrap();
        let local = folder.display().to_string();
        install(
            &data,
            None,
            Some(&local),
            &Choice {
                skills: true,
                servers: vec!["clock".into()],
                ..Default::default()
            },
        )
        .unwrap();
        let cfg = active_servers(&data, None).remove(0);
        let mcp = crate::mcp::McpManager::default();
        mcp.start(&cfg).await.unwrap();
        let tools = mcp.tools().await;
        let mut names: Vec<_> = tools.iter().map(|t| t.exposed_name.as_str()).collect();
        names.sort();
        assert_eq!(
            names,
            vec!["claude-demo-clock__data_dir", "claude-demo-clock__now"]
        );
        let data_tool = tools.iter().find(|t| t.tool_name == "data_dir").unwrap();
        let (ok, out) = mcp.call(data_tool, &serde_json::json!({})).await;
        assert!(ok, "{out}");
        assert!(out.contains("plugin-data/claude-demo"), "{out}");
        mcp.stop(&cfg.id).await;
    }
}
