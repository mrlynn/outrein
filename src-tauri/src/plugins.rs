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
use crate::hooks::HookEvent;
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

/// One helper agent a plugin brings (`agents/*.md`), as written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginAgent {
    pub name: String,
    pub description: String,
    /// The file, relative to the plugin root.
    pub path: String,
    /// `model` as written: `haiku`, `sonnet`, `opus`, `inherit`, a model id, or empty.
    pub model: String,
    /// `tools` as written, in the other agent's names. Empty: every tool.
    pub tools: Vec<String>,
    /// What may not work here, such as tools with no match.
    pub notes: Vec<String>,
}

/// One hook a plugin declares, in Claude Code's format.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginHook {
    /// Claude's event name, such as `PreToolUse`.
    pub event: String,
    /// The event it runs on here. None: it won't run here.
    pub runs_on: Option<HookEvent>,
    /// Claude's matcher, as written (`Bash`, `Write|Edit`, `mcp__x__.*`).
    pub matcher: String,
    /// The command, as written (before `${…}` is filled in).
    pub command: String,
    pub timeout_secs: u32,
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
    /// Helper agents (`agents/*.md`).
    #[serde(default)]
    pub agents: Vec<PluginAgent>,
    /// Hooks (`hooks/hooks.json`), including ones that won't run here.
    #[serde(default)]
    pub hooks: Vec<PluginHook>,
    /// Hash of the hooks that run here. Turning hooks on approves this hash.
    #[serde(default)]
    pub hooks_hash: String,
    /// Panels it adds (`extensions."com.outrein".panels`).
    #[serde(default)]
    pub panels: Vec<PluginPanel>,
    /// Parts of the plugin this version doesn't use, such as "2 agents".
    pub unsupported: Vec<String>,
    /// Problems with the manifest: bad paths, unreadable files, and so on.
    pub problems: Vec<String>,
}

/// A panel a plugin adds: one HTML page from its folder, opened beside the
/// chat in a sandboxed frame with no network.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginPanel {
    pub id: String,
    pub title: String,
    /// The HTML file, relative to the plugin folder.
    pub entry: String,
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
    /// Helper agents load (when Subagents are on).
    #[serde(default = "on_by_default")]
    pub agents_on: bool,
    /// The hooks hash the person approved. Hooks run only while it matches.
    #[serde(default)]
    pub hooks: Option<String>,
    /// `plugin@marketplace`, when installed from a marketplace: updates are
    /// looked for there.
    #[serde(default)]
    pub marketplace: Option<String>,
    /// Where it is on: everywhere, only in some projects, or everywhere but some.
    #[serde(default)]
    pub scope: Scope,
}

fn on_by_default() -> bool {
    true
}

/// Where an enabled plugin is on. Projects are named by id. A chat outside
/// any project counts as "no project": on for `Everywhere` and `Except`, off
/// for `Only`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "mode")]
pub enum Scope {
    #[default]
    Everywhere,
    Only {
        projects: Vec<String>,
    },
    Except {
        projects: Vec<String>,
    },
}

impl Scope {
    pub fn allows(&self, project: Option<&str>) -> bool {
        match self {
            Scope::Everywhere => true,
            Scope::Only { projects } => project.is_some_and(|p| projects.iter().any(|x| x == p)),
            Scope::Except { projects } => !project.is_some_and(|p| projects.iter().any(|x| x == p)),
        }
    }

    /// The same scope with `project` turned on or off, kept as simple as it
    /// can be: an `Except` list that empties becomes `Everywhere`.
    pub fn with(&self, project: &str, on: bool) -> Scope {
        let edit = |list: &[String], add: bool| {
            let mut out: Vec<String> = list.iter().filter(|p| *p != project).cloned().collect();
            if add {
                out.push(project.to_string());
            }
            out
        };
        match (self, on) {
            (Scope::Everywhere, true) => Scope::Everywhere,
            (Scope::Everywhere, false) => Scope::Except {
                projects: vec![project.to_string()],
            },
            (Scope::Only { projects }, on) => Scope::Only {
                projects: edit(projects, on),
            },
            (Scope::Except { projects }, on) => {
                let projects = edit(projects, !on);
                if projects.is_empty() {
                    Scope::Everywhere
                } else {
                    Scope::Except { projects }
                }
            }
        }
    }
}

impl Installed {
    /// Hooks are on, for what the plugin holds now.
    pub fn hooks_approved(&self, plugin: &Plugin) -> bool {
        !plugin.hooks_hash.is_empty() && self.hooks.as_deref() == Some(plugin.hooks_hash.as_str())
    }

    /// Hooks were turned on, but they have changed since.
    pub fn hooks_changed(&self, plugin: &Plugin) -> bool {
        self.hooks
            .as_deref()
            .is_some_and(|h| h != plugin.hooks_hash)
    }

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
    /// Hooks were on before and haven't changed.
    #[serde(default)]
    pub hooks_on: bool,
    /// `plugin@marketplace`, when it comes from a marketplace.
    #[serde(default)]
    pub marketplace: Option<String>,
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
    /// Load its helper agents. Defaults to on.
    #[serde(default = "on_by_default")]
    pub agents: bool,
    /// Run its hooks. Defaults to off.
    #[serde(default)]
    pub hooks: bool,
    /// `plugin@marketplace` it was picked from, if any.
    #[serde(default)]
    pub marketplace: Option<String>,
    /// Where it is on. Left out: as before for an update, everywhere for a
    /// new install.
    #[serde(default)]
    pub scope: Option<Scope>,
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
    let agents = read_agents(root, m, &mut problems);
    let mut unsupported = find_unsupported(root, m);
    let hooks = read_hooks(root, m, &mut problems, &mut unsupported);
    let hooks_hash = hash_hooks(root, &hooks);
    let panels = read_panels(root, m, &mut problems);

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
        agents,
        hooks,
        hooks_hash,
        panels,
        unsupported,
        problems,
    };
    if format == Format::Folder
        && plugin.skills.is_empty()
        && plugin.servers.is_empty()
        && plugin.agents.is_empty()
        && plugin.hooks.is_empty()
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

/// Parts of a plugin this version finds but doesn't use.
fn find_unsupported(root: &Path, m: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    let has = |key: &str| m.is_some_and(|m| m.get(key).is_some());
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

// ---------------------------------------------------------------------------
// Panels

/// The key this app's own manifest extras live under.
pub const EXTENSION_KEY: &str = "com.outrein";

/// The key from before the rename from OpenHarness, still read.
pub const OLD_EXTENSION_KEY: &str = "dev.openharness";

/// `extensions."com.outrein".panels`: `[{ id, title, entry }]`.
fn read_panels(root: &Path, m: Option<&Value>, problems: &mut Vec<String>) -> Vec<PluginPanel> {
    let Some(list) = m
        .and_then(|m| m.get("extensions"))
        .and_then(|e| e.get(EXTENSION_KEY).or_else(|| e.get(OLD_EXTENSION_KEY)))
        .and_then(|e| e.get("panels"))
    else {
        return Vec::new();
    };
    let Some(list) = list.as_array() else {
        problems.push("panels should be a list".into());
        return Vec::new();
    };
    let mut out: Vec<PluginPanel> = Vec::new();
    for v in list {
        let id = v.get("id").and_then(Value::as_str).unwrap_or("").trim();
        if id.is_empty()
            || id.len() > 48
            || !id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        {
            problems.push(format!(
                "panel id `{id}` should be lowercase letters, digits, - or _"
            ));
            continue;
        }
        if out.iter().any(|p| p.id == id) {
            problems.push(format!("two panels are named `{id}`"));
            continue;
        }
        let entry = v.get("entry").and_then(Value::as_str).unwrap_or("");
        match resolve_in(root, entry) {
            Ok(path) if path.is_file() && is_html(&path) => out.push(PluginPanel {
                id: id.to_string(),
                title: v
                    .get("title")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .unwrap_or(id)
                    .to_string(),
                entry: rel_of(root, &path),
            }),
            Ok(_) => problems.push(format!("panel `{id}`: `{entry}` isn't an HTML file")),
            Err(why) => problems.push(format!("panel `{id}`: {why}")),
        }
    }
    out
}

fn is_html(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
}

/// Most bytes one panel may pull in from its folder, all files together.
const PANEL_BYTES: usize = 2 * 1024 * 1024;

/// A panel's page with its own scripts, styles and images folded in, so the
/// sandboxed frame never loads anything: `<script src>`, `<link
/// rel=stylesheet href>` and `<img src>` that name files in the plugin
/// become inline. Anything else (other folders, the web) is left as written,
/// and the frame's policy blocks it.
pub fn panel_html(root: &Path, panel: &PluginPanel) -> AppResult<String> {
    use base64::Engine;
    let entry = resolve_in(root, &panel.entry).map_err(AppError::Other)?;
    let html = std::fs::read_to_string(&entry).map_err(io)?;
    let base = entry.parent().unwrap_or(root).to_path_buf();
    let rel_base = base
        .strip_prefix(root)
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    let mut budget = PANEL_BYTES.saturating_sub(html.len());
    let mut local = |src: &str| -> Option<(PathBuf, Vec<u8>)> {
        if src.contains("://") || src.starts_with("//") || src.starts_with("data:") {
            return None;
        }
        let rel = rel_base.join(src.trim_start_matches("./"));
        let path = resolve_in(root, &rel.to_string_lossy()).ok()?;
        let bytes = std::fs::read(&path).ok()?;
        if bytes.len() > budget {
            return None;
        }
        budget -= bytes.len();
        Some((path, bytes))
    };
    let script = regex::Regex::new(
        r#"(?is)<script\b([^>]*?)\bsrc\s*=\s*["']([^"']+)["']([^>]*)>\s*</script>"#,
    )
    .expect("script pattern");
    let link = regex::Regex::new(r#"(?is)<link\b[^>]*?\brel\s*=\s*["']stylesheet["'][^>]*>"#)
        .expect("link pattern");
    let href = regex::Regex::new(r#"(?is)\bhref\s*=\s*["']([^"']+)["']"#).expect("href pattern");
    let img = regex::Regex::new(r#"(?is)(<img\b[^>]*?\bsrc\s*=\s*)["']([^"']+)["']"#)
        .expect("img pattern");
    let mut out = String::with_capacity(html.len());
    let mut last = 0;
    for c in script.captures_iter(&html) {
        let m = c.get(0).unwrap();
        out.push_str(&html[last..m.start()]);
        match local(&c[2]) {
            Some((_, bytes)) => {
                let code = String::from_utf8_lossy(&bytes).replace("</script", "<\\/script");
                let attrs = format!("{}{}", &c[1], &c[3]);
                out.push_str(&format!("<script{attrs}>{code}</script>"));
            }
            None => out.push_str(m.as_str()),
        }
        last = m.end();
    }
    out.push_str(&html[last..]);
    let html = out;
    let mut out = String::with_capacity(html.len());
    let mut last = 0;
    for m in link.find_iter(&html) {
        out.push_str(&html[last..m.start()]);
        let inlined = href
            .captures(m.as_str())
            .and_then(|h| local(&h[1]))
            .map(|(_, b)| format!("<style>{}</style>", String::from_utf8_lossy(&b)));
        out.push_str(inlined.as_deref().unwrap_or(m.as_str()));
        last = m.end();
    }
    out.push_str(&html[last..]);
    let html = out;
    let mut out = String::with_capacity(html.len());
    let mut last = 0;
    for c in img.captures_iter(&html) {
        let m = c.get(0).unwrap();
        out.push_str(&html[last..m.start()]);
        let data = local(&c[2]).map(|(path, bytes)| {
            let mime = match path
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref()
            {
                Some("svg") => "image/svg+xml",
                Some("png") => "image/png",
                Some("jpg" | "jpeg") => "image/jpeg",
                Some("gif") => "image/gif",
                Some("webp") => "image/webp",
                _ => "application/octet-stream",
            };
            format!(
                "data:{mime};base64,{}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            )
        });
        match data {
            Some(d) => out.push_str(&format!("{}\"{d}\"", &c[1])),
            None => out.push_str(m.as_str()),
        }
        last = m.end();
    }
    out.push_str(&html[last..]);
    Ok(out)
}

/// A panel someone can open here: the plugin is enabled and on in this place.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelEntry {
    pub plugin: String,
    pub plugin_name: String,
    #[serde(flatten)]
    pub panel: PluginPanel,
}

/// The panels of plugins that are on in `project`.
pub fn panels(data_dir: &Path, project: Option<&str>) -> Vec<PanelEntry> {
    let mut out = Vec::new();
    for inst in list(data_dir)
        .into_iter()
        .filter(|i| i.enabled && i.scope.allows(project))
    {
        let Ok(plugin) = load(data_dir, &inst) else {
            continue;
        };
        for panel in plugin.panels {
            out.push(PanelEntry {
                plugin: inst.id.clone(),
                plugin_name: inst.name.clone(),
                panel,
            });
        }
    }
    out
}

/// One panel's page, ready for the frame.
pub fn open_panel(data_dir: &Path, id: &str, panel: &str) -> AppResult<String> {
    let inst = get(data_dir, id)?;
    let root = root_of(data_dir, &inst);
    let plugin = scan(&root)?;
    let p = plugin
        .panels
        .iter()
        .find(|p| p.id == panel)
        .ok_or_else(|| AppError::Other(format!("{} has no panel `{panel}`", inst.name)))?;
    panel_html(&root, p)
}

// ---------------------------------------------------------------------------
// Agents and hooks

/// Claude Code tool names and the tools they are here.
const CLAUDE_TOOLS: &[(&str, &[&str])] = &[
    ("Bash", &["run_shell"]),
    ("Read", &["read_file"]),
    ("Write", &["write_file"]),
    ("Edit", &["search_replace"]),
    ("MultiEdit", &["search_replace"]),
    ("Grep", &["grep", "search_code"]),
    ("Glob", &["glob"]),
    ("LS", &["list_dir"]),
    ("WebSearch", &["web_search"]),
];

/// The tools here for one Claude tool name. `mcp__server__tool` becomes the
/// plugin's own server tool when the server is the plugin's.
pub fn map_claude_tool(name: &str, plugin_id: &str, servers: &[String]) -> Vec<String> {
    let name = name.trim();
    if let Some((_, ours)) = CLAUDE_TOOLS.iter().find(|(c, _)| *c == name) {
        return ours.iter().map(|s| s.to_string()).collect();
    }
    if let Some(rest) = name.strip_prefix("mcp__") {
        let (server, tool) = rest.split_once("__").unwrap_or((rest, "*"));
        let server = if servers.iter().any(|s| s == server) {
            let mut n = format!("{plugin_id}-{server}");
            n.truncate(40);
            n
        } else {
            server.to_string()
        };
        return vec![format!("{server}__{tool}")];
    }
    // A name already in this app's terms is kept.
    if !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return vec![name.to_string()];
    }
    Vec::new()
}

/// This app's tool name in Claude's terms, for hook input.
pub fn claude_tool_name(ours: &str) -> String {
    if let Some((c, _)) = CLAUDE_TOOLS.iter().find(|(_, o)| o.first() == Some(&ours)) {
        return c.to_string();
    }
    if ours.contains("__") {
        return format!("mcp__{ours}");
    }
    ours.to_string()
}

fn agent_files(root: &Path, m: Option<&Value>, problems: &mut Vec<String>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let add_dir = |dir: &Path, out: &mut Vec<PathBuf>| {
        if let Ok(entries) = std::fs::read_dir(dir) {
            let mut files: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "md") && p.is_file())
                .collect();
            files.sort();
            out.extend(files);
        }
    };
    match m.and_then(|m| m.get("agents")) {
        Some(v) => {
            for rel in paths_of(v) {
                match resolve_in(root, &rel) {
                    Ok(p) if p.is_dir() => add_dir(&p, &mut out),
                    Ok(p) if p.is_file() => out.push(p),
                    Ok(_) => problems.push(format!("agents: `{rel}` wasn't found")),
                    Err(e) => problems.push(format!("agents: {e}")),
                }
            }
        }
        None => add_dir(&root.join("agents"), &mut out),
    }
    out
}

fn read_agents(root: &Path, m: Option<&Value>, problems: &mut Vec<String>) -> Vec<PluginAgent> {
    let mut out: Vec<PluginAgent> = Vec::new();
    for file in agent_files(root, m, problems) {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let (meta, body) = skills::parse(&text);
        let stem = file
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let Some(name) = skills::normalize_name(meta.name.as_deref().unwrap_or(&stem)) else {
            problems.push(format!("{}: no usable agent name", rel_of(root, &file)));
            continue;
        };
        if out.iter().any(|a| a.name == name) {
            continue;
        }
        let Some(description) = meta.description.clone() else {
            problems.push(format!(
                "agent `{name}` has no description, so it can't be offered"
            ));
            continue;
        };
        let mut notes = Vec::new();
        let unknown: Vec<&String> = meta
            .tools
            .iter()
            .filter(|t| map_claude_tool(t, "", &[]).is_empty())
            .collect();
        if !unknown.is_empty() {
            notes.push(format!(
                "No tool here for {}",
                unknown
                    .iter()
                    .map(|t| format!("`{t}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if body.trim().is_empty() {
            notes.push("No instructions".into());
        }
        out.push(PluginAgent {
            name,
            description,
            path: rel_of(root, &file),
            model: meta.model.clone().unwrap_or_default(),
            tools: meta.tools.clone(),
            notes,
        });
    }
    out
}

/// Claude event names and what runs them here.
fn hook_event(name: &str) -> Option<HookEvent> {
    match name {
        "PreToolUse" => Some(HookEvent::PreToolUse),
        "PostToolUse" => Some(HookEvent::PostToolUse),
        "UserPromptSubmit" => Some(HookEvent::TurnStart),
        "Stop" => Some(HookEvent::TurnStop),
        _ => None,
    }
}

/// `hooks/hooks.json`, or the manifest's `hooks` (an object or a path).
fn read_hooks(
    root: &Path,
    m: Option<&Value>,
    problems: &mut Vec<String>,
    unsupported: &mut Vec<String>,
) -> Vec<PluginHook> {
    let mut sources: Vec<Value> = Vec::new();
    let read = |p: &Path, problems: &mut Vec<String>| -> Option<Value> {
        let text = std::fs::read_to_string(p).ok()?;
        match serde_json::from_str::<Value>(&text) {
            Ok(v) => Some(v),
            Err(e) => {
                problems.push(format!("{}: {e}", rel_of(root, p)));
                None
            }
        }
    };
    match m.and_then(|m| m.get("hooks")) {
        Some(v @ Value::Object(_)) => sources.push(v.clone()),
        Some(v) => {
            for rel in paths_of(v) {
                match resolve_in(root, &rel) {
                    Ok(p) => sources.extend(read(&p, problems)),
                    Err(e) => problems.push(format!("hooks: {e}")),
                }
            }
        }
        None => {
            let default = root.join("hooks/hooks.json");
            if default.is_file() {
                sources.extend(read(&default, problems));
            }
        }
    }
    let mut out = Vec::new();
    let mut skipped_events: Vec<String> = Vec::new();
    let mut skipped_types: Vec<String> = Vec::new();
    for src in sources {
        // The file wraps the events in `hooks`; a manifest object may not.
        let events = src.get("hooks").unwrap_or(&src);
        let Some(events) = events.as_object() else {
            problems.push("hooks: expected an object of events".into());
            continue;
        };
        for (event, groups) in events {
            let Some(groups) = groups.as_array() else {
                problems.push(format!("hooks.{event}: expected a list"));
                continue;
            };
            let runs_on = hook_event(event);
            for group in groups {
                let matcher = group
                    .get("matcher")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                for h in group
                    .get("hooks")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let kind = h.get("type").and_then(Value::as_str).unwrap_or("command");
                    if kind != "command" {
                        if !skipped_types.contains(&kind.to_string()) {
                            skipped_types.push(kind.to_string());
                        }
                        continue;
                    }
                    let Some(command) = h.get("command").and_then(Value::as_str) else {
                        problems.push(format!("hooks.{event}: a hook has no command"));
                        continue;
                    };
                    if runs_on.is_none() && !skipped_events.contains(event) {
                        skipped_events.push(event.clone());
                    }
                    out.push(PluginHook {
                        event: event.clone(),
                        runs_on,
                        matcher: matcher.clone(),
                        command: command.to_string(),
                        timeout_secs: h
                            .get("timeout")
                            .and_then(Value::as_u64)
                            .map(|t| t.clamp(1, 600) as u32)
                            .unwrap_or(crate::hooks::DEFAULT_TIMEOUT_SECS),
                    });
                }
            }
        }
    }
    if !skipped_events.is_empty() {
        unsupported.push(format!("hooks on {}", skipped_events.join(", ")));
    }
    if !skipped_types.is_empty() {
        unsupported.push(format!("{} hooks", skipped_types.join(", ")));
    }
    out
}

/// Files in the plugin a command names through `${CLAUDE_PLUGIN_ROOT}/…`.
fn scripts_named(root: &Path, command: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for marker in ["${CLAUDE_PLUGIN_ROOT}/", "$CLAUDE_PLUGIN_ROOT/"] {
        let mut rest = command;
        while let Some(i) = rest.find(marker) {
            let after = &rest[i + marker.len()..];
            let end = after
                .find(|c: char| {
                    c.is_whitespace() || c == '"' || c == '\'' || c == ';' || c == '&' || c == '|'
                })
                .unwrap_or(after.len());
            if let Ok(p) = resolve_in(root, &after[..end])
                && p.is_file()
            {
                out.push(p);
            }
            rest = &after[end..];
        }
    }
    out
}

/// The hooks that run here, and the scripts they name: an edit to either
/// needs a new approval.
fn hash_hooks(root: &Path, hooks: &[PluginHook]) -> String {
    let running: Vec<&PluginHook> = hooks.iter().filter(|h| h.runs_on.is_some()).collect();
    if running.is_empty() {
        return String::new();
    }
    let mut hasher = Sha256::new();
    hasher.update(
        serde_json::to_string(&running)
            .unwrap_or_default()
            .as_bytes(),
    );
    for h in &running {
        for script in scripts_named(root, &h.command) {
            hasher.update(rel_of(root, &script).as_bytes());
            hasher.update(std::fs::read(&script).unwrap_or_default());
        }
    }
    let digest = hasher.finalize();
    digest.iter().take(12).map(|b| format!("{b:02x}")).collect()
}

/// The userConfig block of a manifest. Unknown keys inside a field are a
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

/// Sets where the plugin is on.
pub fn set_scope(data_dir: &Path, id: &str, scope: Scope) -> AppResult<Installed> {
    let mut inst = get(data_dir, id)?;
    inst.scope = scope;
    write_installed(data_dir, &inst)?;
    Ok(inst)
}

/// Turns the plugin on or off for one project, keeping the rest of its scope.
/// Turning it on also enables it, since a disabled plugin is off everywhere.
pub fn set_in_project(data_dir: &Path, id: &str, project: &str, on: bool) -> AppResult<Installed> {
    let mut inst = get(data_dir, id)?;
    if on && !inst.enabled {
        // Enabling it for this project shouldn't also turn it on elsewhere.
        inst.enabled = true;
        inst.scope = match &inst.scope {
            Scope::Only { .. } => inst.scope.with(project, true),
            _ => Scope::Only {
                projects: vec![project.to_string()],
            },
        };
    } else {
        inst.scope = inst.scope.with(project, on);
    }
    write_installed(data_dir, &inst)?;
    Ok(inst)
}

/// Enabled plugins that are off in `project` (`None`: a chat in no project).
/// Their tools, skills, agents and hooks are left out of runs there.
pub fn hidden_here(data_dir: &Path, project: Option<&str>) -> Vec<String> {
    list(data_dir)
        .into_iter()
        .filter(|i| i.enabled && !i.scope.allows(project))
        .map(|i| i.id)
        .collect()
}

/// The plugin a server or hook id belongs to: `plugin:<id>:<name>`.
pub fn plugin_of(id: &str) -> Option<&str> {
    id.strip_prefix(SERVER_ID_PREFIX)?.split(':').next()
}

/// The server or hook id belongs to one of `hidden`.
pub fn is_hidden(id: &str, hidden: &[String]) -> bool {
    plugin_of(id).is_some_and(|p| hidden.iter().any(|h| h == p))
}

/// A plugin agent (`<id>:<agent>`) belongs to one of `hidden`.
pub fn agent_hidden(name: &str, hidden: &[String]) -> bool {
    name.split_once(':')
        .is_some_and(|(p, _)| hidden.iter().any(|h| h == p))
}

/// What a plugin adds to every request, in estimated tokens.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginCost {
    /// Tools its running servers offer.
    pub tools: u32,
    pub tool_tokens: u32,
    /// Skills listed in the system prompt (manual ones cost nothing).
    pub skills: u32,
    pub skill_tokens: u32,
    /// Helper agents named in the delegate tool.
    pub agents: u32,
    pub agent_tokens: u32,
    pub total: u32,
}

/// The cost of plugin `id`, from the tools running now and the skills and
/// agents a run would get.
pub fn cost_of(
    id: &str,
    tools: &[crate::mcp::McpTool],
    skills: &[skills::Skill],
    agents: &[crate::subagent::SubagentDef],
) -> PluginCost {
    use crate::context::estimate_tokens;
    let mine: Vec<&crate::mcp::McpTool> = tools
        .iter()
        .filter(|t| plugin_of(&t.server_id) == Some(id))
        .collect();
    let tool_tokens = mine
        .iter()
        .map(|t| estimate_tokens(&crate::mcp::tool_def(t).to_string()))
        .sum();
    let listed: Vec<&skills::Skill> = skills
        .iter()
        .filter(|s| s.plugin.as_deref() == Some(id) && s.enabled && s.invocation == skills::AUTO)
        .collect();
    let skill_tokens = listed
        .iter()
        .map(|s| estimate_tokens(&format!("- `{}`: {}\n", s.name, s.description)))
        .sum();
    let prefix = format!("{id}:");
    let helpers: Vec<&crate::subagent::SubagentDef> = agents
        .iter()
        .filter(|a| a.name.starts_with(&prefix))
        .collect();
    let agent_tokens = helpers
        .iter()
        .map(|a| estimate_tokens(&format!("- {}: {}\n", a.name, a.description)))
        .sum();
    let mut cost = PluginCost {
        tools: mine.len() as u32,
        tool_tokens,
        skills: listed.len() as u32,
        skill_tokens,
        agents: helpers.len() as u32,
        agent_tokens,
        total: 0,
    };
    cost.total = cost.tool_tokens + cost.skill_tokens + cost.agent_tokens;
    cost
}

/// Past this many tools in one request, small models start picking the wrong one.
pub const TOOL_WARN: usize = 40;
/// Past this share of the window, plugins crowd out the chat.
pub const PLUGIN_SHARE_WARN: f64 = 0.15;

/// The plugins' share of one place's requests, with a warning when it's a lot.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Budget {
    pub project: Option<String>,
    pub window: u32,
    /// Every tool a request there carries: built-in, your servers, plugins.
    pub tools: u32,
    pub plugin_tools: u32,
    pub plugin_tokens: u32,
    /// Plugins that are on there, costliest first.
    pub plugins: Vec<BudgetLine>,
    /// Why it's too much, or `None`.
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetLine {
    pub id: String,
    pub name: String,
    pub cost: PluginCost,
}

/// Adds up the plugins on in `project`. `other_tools` counts the tools that
/// aren't from plugins.
pub fn budget(
    data_dir: &Path,
    project: Option<&str>,
    window: u32,
    other_tools: usize,
    tools: &[crate::mcp::McpTool],
    skills: &[skills::Skill],
    agents: &[crate::subagent::SubagentDef],
) -> Budget {
    let mut lines: Vec<BudgetLine> = list(data_dir)
        .into_iter()
        .filter(|i| i.enabled && i.scope.allows(project))
        .map(|i| BudgetLine {
            cost: cost_of(&i.id, tools, skills, agents),
            id: i.id,
            name: i.name,
        })
        .filter(|l| l.cost.total > 0)
        .collect();
    lines.sort_by(|a, b| b.cost.total.cmp(&a.cost.total).then(a.id.cmp(&b.id)));
    let plugin_tools: u32 = lines.iter().map(|l| l.cost.tools).sum();
    let plugin_tokens: u32 = lines.iter().map(|l| l.cost.total).sum();
    let all_tools = other_tools as u32 + plugin_tools;
    let share = f64::from(plugin_tokens) / f64::from(window.max(1));
    let warning = if plugin_tools > 0 && all_tools as usize > TOOL_WARN {
        Some(format!(
            "{all_tools} tools in every request. Past about {TOOL_WARN}, local models start to pick the wrong one."
        ))
    } else if share > PLUGIN_SHARE_WARN {
        Some(format!(
            "Plugins take about {}% of the {}k context window before the chat starts.",
            (share * 100.0).round(),
            window / 1024
        ))
    } else {
        None
    };
    Budget {
        project: project.map(str::to_string),
        window,
        tools: all_tools,
        plugin_tools,
        plugin_tokens,
        plugins: lines,
        warning,
    }
}

/// A plugin a folder's `.claude/settings.json` asks for in `enabledPlugins`.
/// Only ever offered: nothing is installed or turned on from it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    /// As written: `name@marketplace`, or a bare name.
    pub key: String,
    pub name: String,
    pub marketplace: Option<String>,
    /// The installed plugin it matches, if any.
    pub installed: Option<String>,
    /// That plugin is already on there.
    pub on_here: bool,
    /// The marketplace is added here.
    pub market_known: bool,
    /// Where `extraKnownMarketplaces` says the marketplace lives, as
    /// `owner/repo`, a folder or a link, when the folder says.
    pub market_source: Option<String>,
}

/// Reads `<folder>/.claude/settings.json` for plugins to suggest.
pub fn suggestions(data_dir: &Path, folder: &Path, project: Option<&str>) -> Vec<Suggestion> {
    let Ok(text) = std::fs::read_to_string(folder.join(".claude").join("settings.json")) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let wanted: Vec<String> = match json.get("enabledPlugins") {
        Some(Value::Object(map)) => map
            .iter()
            .filter(|(_, v)| v.as_bool() == Some(true))
            .map(|(k, _)| k.clone())
            .collect(),
        Some(Value::Array(list)) => list
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    };
    let markets: Vec<String> = crate::marketplace::list(data_dir)
        .into_iter()
        .map(|m| m.name)
        .collect();
    let installed = list(data_dir);
    let mut out = Vec::new();
    for key in wanted {
        let (name, market) = match key.split_once('@') {
            Some((n, m)) => (n.to_string(), Some(m.to_string())),
            None => (key.clone(), None),
        };
        if name.is_empty() {
            continue;
        }
        let found = installed
            .iter()
            .find(|i| i.marketplace.as_deref() == Some(key.as_str()))
            .or_else(|| installed.iter().find(|i| i.id == name || i.name == name));
        let market_source = market.as_deref().and_then(|m| {
            let src = json.get("extraKnownMarketplaces")?.get(m)?.get("source")?;
            ["repo", "url", "path"]
                .iter()
                .find_map(|k| src.get(*k).and_then(Value::as_str))
                .map(str::to_string)
        });
        out.push(Suggestion {
            on_here: found.is_some_and(|i| i.enabled && i.scope.allows(project)),
            installed: found.map(|i| i.id.clone()),
            market_known: market
                .as_deref()
                .is_some_and(|m| markets.iter().any(|x| x == m)),
            market_source,
            marketplace: market,
            name,
            key,
        });
    }
    out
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

pub fn set_agents(data_dir: &Path, id: &str, on: bool) -> AppResult<Installed> {
    let mut inst = get(data_dir, id)?;
    inst.agents_on = on;
    write_installed(data_dir, &inst)?;
    Ok(inst)
}

/// Turns a plugin's hooks on (approving what they run now) or off.
pub fn set_hooks(data_dir: &Path, id: &str, on: bool) -> AppResult<Installed> {
    let mut inst = get(data_dir, id)?;
    inst.hooks = if on {
        let plugin = load(data_dir, &inst)?;
        if plugin.hooks_hash.is_empty() {
            return Err(AppError::Other(format!(
                "{} has no hooks that run here",
                inst.name
            )));
        }
        Some(plugin.hooks_hash)
    } else {
        None
    };
    write_installed(data_dir, &inst)?;
    Ok(inst)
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
        ("OUTREIN_PLUGIN_ROOT".to_string(), root.clone()),
        ("OPENHARNESS_PLUGIN_ROOT".to_string(), root),
        ("CLAUDE_PLUGIN_DATA".to_string(), data.clone()),
        ("OUTREIN_PLUGIN_DATA".to_string(), data.clone()),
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

/// Turns a Claude matcher (`Bash`, `Write|Edit`, `mcp__db__.*`, `*`) into
/// this app's tool globs. A matcher with nothing that maps never matches.
fn hook_matcher(matcher: &str, plugin_id: &str, servers: &[String]) -> String {
    let m = matcher.trim();
    if m.is_empty() || m == "*" || m == ".*" {
        return String::new();
    }
    let mut out: Vec<String> = Vec::new();
    for alt in m.trim_matches(['(', ')', '^', '$']).split('|') {
        let alt = alt.trim().replace(".*", "*");
        for t in map_claude_tool(&alt, plugin_id, servers) {
            if !out.contains(&t) {
                out.push(t);
            }
        }
    }
    if out.is_empty() {
        // No tool here has that name.
        NO_TOOL.into()
    } else {
        out.join("|")
    }
}

/// A tool name nothing has: a matcher or allow-list of only this matches nothing.
const NO_TOOL: &str = "!no-such-tool";

/// The hooks of enabled plugins whose hooks the person approved, ready to
/// run. Paths are filled in; settings reach them as
/// `CLAUDE_PLUGIN_OPTION_<KEY>`.
pub fn hooks(data_dir: &Path) -> Vec<crate::hooks::Hook> {
    let mut out = Vec::new();
    for inst in list(data_dir).into_iter().filter(|i| i.enabled) {
        let Ok(plugin) = load(data_dir, &inst) else {
            continue;
        };
        if !inst.hooks_approved(&plugin) {
            continue;
        }
        let vars = vars(data_dir, &inst, None);
        let mut env: Vec<(String, String)> = vars
            .iter()
            .filter(|(k, _)| k.as_str() != "CLAUDE_PROJECT_DIR")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (k, v) in &config_values(&inst, &plugin, true) {
            env.push((
                format!("CLAUDE_PLUGIN_OPTION_{}", k.to_ascii_uppercase()),
                v.clone(),
            ));
        }
        env.sort();
        let plain = config_values(&inst, &plugin, false);
        let servers: Vec<String> = plugin.servers.iter().map(|s| s.name.clone()).collect();
        let _ = std::fs::create_dir_all(data_folder(data_dir, &inst.id));
        for (i, h) in plugin.hooks.iter().enumerate() {
            let Some(event) = h.runs_on else {
                continue;
            };
            out.push(crate::hooks::Hook {
                id: format!("{SERVER_ID_PREFIX}{}:hook{i}", inst.id),
                event,
                matcher: hook_matcher(&h.matcher, &inst.id, &servers),
                command: expand_user_config(&expand_plugin_vars(&h.command, &vars), &plain, &[]),
                timeout_secs: h.timeout_secs,
                enabled: true,
                created_at: String::new(),
                plugin: Some(inst.name.clone()),
                claude: true,
                env: env.clone(),
            });
        }
    }
    out
}

/// The helper agents of enabled plugins, named `<plugin>:<agent>`.
pub fn agents(data_dir: &Path) -> Vec<crate::subagent::SubagentDef> {
    let mut out = Vec::new();
    for inst in list(data_dir)
        .into_iter()
        .filter(|i| i.enabled && i.agents_on)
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
        let servers: Vec<String> = plugin.servers.iter().map(|s| s.name.clone()).collect();
        for a in &plugin.agents {
            let Ok(text) = std::fs::read_to_string(root.join(&a.path)) else {
                continue;
            };
            let (_, body) = skills::parse(&text);
            let mut tools: Vec<String> = Vec::new();
            for t in &a.tools {
                for ours in map_claude_tool(t, &inst.id, &servers) {
                    if !tools.contains(&ours) {
                        tools.push(ours);
                    }
                }
            }
            if !a.tools.is_empty() && tools.is_empty() {
                // Listed tools, none of which exist here: give it none
                // rather than every tool.
                tools.push(NO_TOOL.into());
            }
            let model = match a.model.trim().to_ascii_lowercase().as_str() {
                "haiku" => "fast",
                "sonnet" | "opus" => "heavy",
                _ => "",
            };
            let mut instructions =
                expand_user_config(&expand_plugin_vars(body.trim(), &vars), &values, &sensitive);
            if let Some(note) = skillpacks::compat(body, &a.tools, &[]).adapt {
                instructions = format!("{note}\n\n{instructions}");
            }
            out.push(crate::subagent::SubagentDef {
                name: format!("{}:{}", inst.id, a.name),
                description: a.description.clone(),
                instructions,
                model: model.into(),
                tools,
                enabled: true,
            });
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
    let hooks_on = before.as_ref().is_some_and(|b| b.hooks_approved(&plugin));
    PluginPreview {
        hooks_on,
        marketplace: None,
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

pub fn local_path(input: &str) -> PathBuf {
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
    if let Some((plugin, market)) = crate::marketplace::split_id(input) {
        return crate::marketplace::preview_entry(http, data_dir, market, plugin).await;
    }
    let source = skillpacks::parse_source(input)?;
    preview_source(http, data_dir, &source).await
}

/// Downloads and stages a plugin from GitHub.
pub async fn preview_source(
    http: &reqwest::Client,
    data_dir: &Path,
    source: &PackSource,
) -> AppResult<PluginPreview> {
    let (git_ref, sha) = skillpacks::resolve(http, source).await?;
    let bytes = skillpacks::download(http, source, &sha).await?;
    stage(data_dir, source, &git_ref, &sha, &bytes)
}

const UPDATES: &str = ".updates.json";
const UPDATE_EVERY_HOURS: i64 = 24;

/// What the daily update check found.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
    pub checked_at: String,
    /// Plugin id → the newer commit.
    pub available: BTreeMap<String, String>,
    /// Plugin id → why it couldn't be checked.
    #[serde(default)]
    pub failed: BTreeMap<String, String>,
}

pub fn updates(data_dir: &Path) -> UpdateState {
    std::fs::read_to_string(plugins_root(data_dir).join(UPDATES))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn write_updates(data_dir: &Path, u: &UpdateState) {
    let _ = std::fs::create_dir_all(plugins_root(data_dir));
    let _ = std::fs::write(
        plugins_root(data_dir).join(UPDATES),
        serde_json::to_string_pretty(u).unwrap_or_default(),
    );
}

/// Checks every GitHub and marketplace plugin for a newer commit, at most
/// once a day unless `force`. Nothing is installed: an update still goes
/// through the dialog, where anything that runs and changed starts off.
pub async fn check_all(http: &reqwest::Client, data_dir: &Path, force: bool) -> UpdateState {
    let before = updates(data_dir);
    let due = chrono::DateTime::parse_from_rfc3339(&before.checked_at)
        .map(|t| chrono::Utc::now().signed_duration_since(t).num_hours() >= UPDATE_EVERY_HOURS)
        .unwrap_or(true);
    let remote: Vec<Installed> = list(data_dir)
        .into_iter()
        .filter(|i| matches!(i.origin, Origin::Github { .. }))
        .collect();
    if (!force && !due) || remote.is_empty() {
        return before;
    }
    let mut out = UpdateState {
        checked_at: chrono::Utc::now().to_rfc3339(),
        ..Default::default()
    };
    for inst in remote {
        match check_update(http, data_dir, &inst.id).await {
            Ok(c) if !c.up_to_date => {
                out.available.insert(inst.id.clone(), c.latest);
            }
            Ok(_) => {}
            Err(e) => {
                out.failed.insert(inst.id.clone(), e.to_string());
            }
        }
    }
    write_updates(data_dir, &out);
    out
}

/// An install or update clears what the check found for that plugin.
fn clear_update(data_dir: &Path, id: &str) {
    let mut u = updates(data_dir);
    if u.available.remove(id).is_some() {
        write_updates(data_dir, &u);
    }
}

/// Writes a staged preview back after a change (a local one has no file).
pub fn save_preview(data_dir: &Path, preview: &PluginPreview) -> AppResult<()> {
    let Some(staging) = &preview.staging else {
        return Ok(());
    };
    std::fs::write(
        staging_dir(data_dir, staging)?.join(PREVIEW),
        serde_json::to_string_pretty(preview).unwrap_or_default(),
    )
    .map_err(io)
}

/// The newest version of an installed plugin, staged (GitHub) or re-read (local).
pub async fn preview_update(
    http: &reqwest::Client,
    data_dir: &Path,
    id: &str,
) -> AppResult<PluginPreview> {
    let inst = get(data_dir, id)?;
    if let Some(m) = &inst.marketplace {
        let (target, _) = crate::marketplace::latest(http, data_dir, m).await?;
        let mut preview = match target {
            crate::marketplace::Target::Github(source) => {
                preview_source(http, data_dir, &source).await?
            }
            crate::marketplace::Target::Local(path) => preview_local(data_dir, &path)?,
        };
        preview.marketplace = Some(m.clone());
        save_preview(data_dir, &preview)?;
        return Ok(preview);
    }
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
    if let Some(m) = &inst.marketplace
        && let Origin::Github { sha, .. } = &inst.origin
    {
        let (_, latest) = crate::marketplace::latest(http, data_dir, m).await?;
        return Ok(skillpacks::UpdateCheck {
            id: inst.id.clone(),
            up_to_date: &latest == sha,
            current: sha.clone(),
            latest,
        });
    }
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
        secrets: before
            .as_ref()
            .map(|b| b.secrets.clone())
            .unwrap_or_default(),
        agents_on: choice.agents,
        marketplace: choice.marketplace.clone().or(preview.marketplace.clone()),
        scope: choice
            .scope
            .clone()
            .or_else(|| before.as_ref().map(|b| b.scope.clone()))
            .unwrap_or_default(),
        hooks: (choice.hooks && !preview.plugin.hooks_hash.is_empty())
            .then(|| preview.plugin.hooks_hash.clone()),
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
    clear_update(data_dir, &inst.id);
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
        agents_on: false,
        hooks: None,
        marketplace: None,
        scope: Scope::Everywhere,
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
                (
                    "agents/reviewer.md",
                    "---\nname: reviewer\ndescription: Reviews code\ntools: Read, NotebookEdit\n---\nReview.",
                ),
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
        assert_eq!(p.agents[0].name, "reviewer");
        assert_eq!(p.agents[0].notes, vec!["No tool here for `NotebookEdit`"]);
        assert!(p.hooks.is_empty() && p.hooks_hash.is_empty());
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
            ..Default::default()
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
        assert_eq!(
            claude.unsupported,
            vec!["hooks on SessionStart".to_string()]
        );
        assert_eq!(claude.agents.len(), 1);
        assert_eq!(claude.agents[0].tools, vec!["Read", "Grep", "Glob"]);
        assert_eq!(claude.hooks.len(), 3);
        assert_eq!(
            claude.hooks.iter().filter(|h| h.runs_on.is_some()).count(),
            2
        );
        assert!(!claude.hooks_hash.is_empty());
        assert!(claude.problems.is_empty(), "{:?}", claude.problems);
        let ap = scan(&fixture("agent-plugins-demo")).unwrap();
        assert_eq!(ap.format, Format::AgentPlugins);
        assert_eq!(ap.skills[0].name, "cite");
        assert!(ap.servers[0].downloads);
    }

    fn copy_dir(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap().flatten() {
            let target = to.join(e.file_name());
            if e.path().is_dir() {
                copy_dir(&e.path(), &target);
            } else {
                std::fs::copy(e.path(), target).unwrap();
            }
        }
    }

    #[tokio::test]
    async fn update_check_skips_local_plugins_and_install_clears_it() {
        let tmp = Tmp::new();
        let data = tmp.path().join("data");
        let local = fixture("claude-demo")
            .canonicalize()
            .unwrap()
            .display()
            .to_string();
        install(&data, None, Some(&local), &Choice::default()).unwrap();
        write_updates(
            &data,
            &UpdateState {
                checked_at: "2000-01-01T00:00:00Z".into(),
                available: BTreeMap::from([("claude-demo".to_string(), "abc".to_string())]),
                ..Default::default()
            },
        );
        // Only local plugins: nothing to ask GitHub, the state is left as it was.
        let http = reqwest::Client::new();
        assert_eq!(
            check_all(&http, &data, true).await.checked_at,
            "2000-01-01T00:00:00Z"
        );
        install(&data, None, Some(&local), &Choice::default()).unwrap();
        assert!(updates(&data).available.is_empty());
    }

    #[test]
    fn scope_turns_on_and_off_per_project() {
        let all = Scope::Everywhere;
        assert!(all.allows(None) && all.allows(Some("a")));
        let not_a = all.with("a", false);
        assert_eq!(
            not_a,
            Scope::Except {
                projects: vec!["a".into()]
            }
        );
        assert!(!not_a.allows(Some("a")) && not_a.allows(Some("b")) && not_a.allows(None));
        // Turning it back on empties the list: everywhere again.
        assert_eq!(not_a.with("a", true), Scope::Everywhere);
        let only = Scope::Only {
            projects: vec!["a".into()],
        };
        assert!(only.allows(Some("a")) && !only.allows(Some("b")) && !only.allows(None));
        assert_eq!(
            only.with("b", true).with("a", false),
            Scope::Only {
                projects: vec!["b".into()]
            }
        );
    }

    #[test]
    fn per_project_plugins_hide_where_off() {
        let tmp = Tmp::new();
        let data = tmp.path().join("data");
        let local = fixture("claude-demo")
            .canonicalize()
            .unwrap()
            .display()
            .to_string();
        let choice = Choice {
            skills: true,
            scope: Some(Scope::Only {
                projects: vec!["p1".into()],
            }),
            ..Default::default()
        };
        let inst = install(&data, None, Some(&local), &choice).unwrap();
        assert!(hidden_here(&data, None).contains(&inst.id));
        assert!(hidden_here(&data, Some("p1")).is_empty());
        assert!(is_hidden(
            &server_id(&inst.id, "clock"),
            &hidden_here(&data, Some("p2"))
        ));
        assert!(agent_hidden(
            &format!("{}:reviewer", inst.id),
            std::slice::from_ref(&inst.id)
        ));
        assert!(!is_hidden("own-server", std::slice::from_ref(&inst.id)));
        // An update keeps the scope.
        let again = install(&data, None, Some(&local), &Choice::default()).unwrap();
        assert_eq!(again.scope, inst.scope);
        // Turning a disabled plugin on for one project enables it there only.
        set_enabled(&data, &inst.id, false).unwrap();
        set_scope(&data, &inst.id, Scope::Everywhere).unwrap();
        let on = set_in_project(&data, &inst.id, "p2", true).unwrap();
        assert!(on.enabled);
        assert_eq!(
            on.scope,
            Scope::Only {
                projects: vec!["p2".into()]
            }
        );
        // Disabled plugins aren't "hidden": they're off everywhere already.
        set_enabled(&data, &inst.id, false).unwrap();
        assert!(hidden_here(&data, None).is_empty());
    }

    fn tool(server: &str, name: &str, description: &str) -> crate::mcp::McpTool {
        crate::mcp::McpTool {
            exposed_name: format!("{server}__{name}"),
            server_id: server.into(),
            server_name: server.into(),
            tool_name: name.into(),
            description: description.into(),
            input_schema: serde_json::json!({"type": "object", "properties": {}}),
            hints: Default::default(),
        }
    }

    #[test]
    fn cost_counts_tools_listed_skills_and_agents() {
        let tmp = Tmp::new();
        let data = tmp.path().join("data");
        let local = fixture("claude-demo")
            .canonicalize()
            .unwrap()
            .display()
            .to_string();
        let choice = Choice {
            agents: true,
            ..Default::default()
        };
        let inst = install(&data, None, Some(&local), &choice).unwrap();
        let sid = server_id(&inst.id, "clock");
        let tools = vec![
            tool(&sid, "now", &"Tells the time. ".repeat(20)),
            tool("mine", "other", "Not the plugin's."),
        ];
        let mut skill = skills::Skill {
            name: "demo".into(),
            description: "A skill.".into(),
            source: "plugin".into(),
            plugin: Some(inst.id.clone()),
            enabled: true,
            invocation: skills::MANUAL.into(),
            ..skills::Skill::default()
        };
        let agents = agents(&data);
        let cost = cost_of(&inst.id, &tools, std::slice::from_ref(&skill), &agents);
        assert_eq!(cost.tools, 1);
        assert!(cost.tool_tokens > 80);
        // Manual skills aren't in the prompt.
        assert_eq!((cost.skills, cost.skill_tokens), (0, 0));
        assert_eq!(cost.agents, 1);
        skill.invocation = skills::AUTO.into();
        let cost = cost_of(&inst.id, &tools, std::slice::from_ref(&skill), &agents);
        assert_eq!(cost.skills, 1);
        assert_eq!(
            cost.total,
            cost.tool_tokens + cost.skill_tokens + cost.agent_tokens
        );

        // Tokens past 15% of a small window warn; a big window doesn't.
        let b = budget(&data, None, 512, 10, &tools, &[], &agents);
        assert_eq!(b.plugin_tools, 1);
        assert_eq!(b.tools, 11);
        assert!(b.warning.as_deref().unwrap().contains("context window"));
        assert!(
            budget(&data, None, 131_072, 10, &tools, &[], &agents)
                .warning
                .is_none()
        );
        // Past 40 tools warns.
        let many = budget(&data, None, 131_072, 40, &tools, &[], &agents);
        assert!(many.warning.as_deref().unwrap().starts_with("41 tools"));
        // Off in this project: not counted.
        set_scope(
            &data,
            &inst.id,
            Scope::Except {
                projects: vec!["p".into()],
            },
        )
        .unwrap();
        assert!(
            budget(&data, Some("p"), 512, 10, &tools, &[], &agents)
                .plugins
                .is_empty()
        );
    }

    #[test]
    fn suggests_plugins_a_folder_asks_for() {
        let tmp = Tmp::new();
        let data = tmp.path().join("data");
        let local = fixture("claude-demo")
            .canonicalize()
            .unwrap()
            .display()
            .to_string();
        let inst = install(&data, None, Some(&local), &Choice::default()).unwrap();
        let folder = tmp.path().join("work");
        write(
            &folder,
            &[(
                ".claude/settings.json",
                r#"{
                  "enabledPlugins": {
                    "claude-demo@demo-market": true,
                    "formatter@team": true,
                    "old@team": false
                  },
                  "extraKnownMarketplaces": {
                    "team": { "source": { "source": "github", "repo": "acme/plugins" } }
                  }
                }"#,
            )],
        );
        let found = suggestions(&data, &folder, Some("p"));
        assert_eq!(found.len(), 2);
        let demo = found.iter().find(|s| s.name == "claude-demo").unwrap();
        assert_eq!(demo.installed.as_deref(), Some(inst.id.as_str()));
        assert!(demo.on_here);
        let fmt = found.iter().find(|s| s.name == "formatter").unwrap();
        assert_eq!(fmt.installed, None);
        assert_eq!(fmt.marketplace.as_deref(), Some("team"));
        assert_eq!(fmt.market_source.as_deref(), Some("acme/plugins"));
        assert!(!fmt.market_known);
        // Nothing was turned on or installed by reading it.
        assert_eq!(list(&data).len(), 1);
        assert!(suggestions(&data, tmp.path(), None).is_empty());
    }

    #[test]
    fn panels_load_with_their_files_folded_in() {
        let root = fixture("claude-demo");
        let plugin = scan(&root).unwrap();
        assert!(plugin.problems.is_empty(), "{:?}", plugin.problems);
        assert_eq!(
            plugin.panels,
            vec![PluginPanel {
                id: "clock".into(),
                title: "Clock".into(),
                entry: "panel/index.html".into(),
            }]
        );
        let html = panel_html(&root, &plugin.panels[0]).unwrap();
        assert!(html.contains("outrein.callTool(\"now\""));
        assert!(html.contains("<style>body {"));
        assert!(html.contains("src=\"data:image/svg+xml;base64,"));
        assert!(!html.contains("panel.js"));
        assert!(!html.contains("panel.css"));

        let tmp = Tmp::new();
        let bad = tmp.path().join("bad");
        write(
            &bad,
            &[
                (
                    "plugin.json",
                    r#"{"name":"bad","extensions":{"com.outrein":{"panels":[
                        {"id":"Up Per","entry":"a.html"},
                        {"id":"out","entry":"../a.html"},
                        {"id":"txt","entry":"notes.txt"},
                        {"id":"ok","entry":"a.html"},
                        {"id":"ok","entry":"a.html"}
                    ]}}}"#,
                ),
                (
                    "a.html",
                    "<script src=\"https://cdn.example/x.js\"></script><script src=\"../../etc/passwd\"></script>",
                ),
                ("notes.txt", "hi"),
            ],
        );
        let plugin = scan(&bad).unwrap();
        assert_eq!(plugin.panels.len(), 1);
        assert_eq!(plugin.panels[0].title, "ok");
        assert_eq!(plugin.problems.len(), 4, "{:?}", plugin.problems);
        // Web and outside paths are left as written; the frame's policy blocks them.
        let html = panel_html(&bad, &plugin.panels[0]).unwrap();
        assert!(html.contains("https://cdn.example/x.js"));
        assert!(html.contains("../../etc/passwd"));
    }

    #[test]
    fn panels_under_the_old_extension_key_still_load() {
        let tmp = Tmp::new();
        let old = tmp.path().join("old");
        write(
            &old,
            &[
                (
                    "plugin.json",
                    r#"{"name":"old","extensions":{"dev.openharness":{"panels":[
                        {"id":"clock","title":"Clock","entry":"a.html"}
                    ]}}}"#,
                ),
                ("a.html", "<p>tick</p>"),
            ],
        );
        let plugin = scan(&old).unwrap();
        assert!(plugin.problems.is_empty(), "{:?}", plugin.problems);
        assert_eq!(plugin.panels.len(), 1);
        assert_eq!(plugin.panels[0].id, "clock");
    }

    #[test]
    fn panels_follow_where_the_plugin_is_on() {
        let tmp = Tmp::new();
        let data = tmp.path().join("data");
        let local = fixture("claude-demo")
            .canonicalize()
            .unwrap()
            .display()
            .to_string();
        let choice = Choice {
            scope: Some(Scope::Only {
                projects: vec!["p1".into()],
            }),
            ..Default::default()
        };
        install(&data, None, Some(&local), &choice).unwrap();
        assert!(panels(&data, None).is_empty());
        let here = panels(&data, Some("p1"));
        assert_eq!(here.len(), 1);
        assert_eq!(here[0].plugin, "claude-demo");
        assert!(
            open_panel(&data, "claude-demo", "clock")
                .unwrap()
                .contains("<style>")
        );
        assert!(open_panel(&data, "claude-demo", "nope").is_err());
    }

    #[test]
    fn claude_names_map_to_tools_here() {
        let servers = vec!["db".to_string()];
        assert_eq!(map_claude_tool("Bash", "p", &servers), vec!["run_shell"]);
        assert_eq!(
            map_claude_tool("mcp__db__query", "p", &servers),
            vec!["p-db__query"]
        );
        assert_eq!(
            map_claude_tool("mcp__other__x", "p", &servers),
            vec!["other__x"]
        );
        assert!(map_claude_tool("NotebookEdit", "p", &servers).is_empty());
        assert_eq!(
            hook_matcher("Write|Edit", "p", &servers),
            "write_file|search_replace"
        );
        assert_eq!(hook_matcher("mcp__db__.*", "p", &servers), "p-db__*");
        assert_eq!(hook_matcher("*", "p", &servers), "");
        assert_eq!(hook_matcher("Task", "p", &servers), NO_TOOL);
        assert_eq!(claude_tool_name("search_replace"), "Edit");
        assert_eq!(claude_tool_name("p-db__query"), "mcp__p-db__query");
    }

    #[test]
    fn agents_load_and_hooks_wait_for_approval() {
        let tmp = Tmp::new();
        let data = tmp.path().join("data");
        let src = tmp.path().join("claude-demo");
        copy_dir(&fixture("claude-demo"), &src);
        let local = preview_local(&data, &src).unwrap().local.unwrap();
        let choice = Choice {
            skills: true,
            agents: true,
            ..Default::default()
        };
        install(&data, None, Some(&local), &choice).unwrap();
        // Agents come in as plugin:agent with tools and model mapped.
        let agents = agents(&data);
        assert_eq!(agents.len(), 1);
        assert_eq!(agents[0].name, "claude-demo:reviewer");
        assert_eq!(agents[0].model, "fast");
        assert_eq!(
            agents[0].tools,
            vec!["read_file", "grep", "search_code", "glob"]
        );
        assert!(agents[0].instructions.contains("Report each one"));
        set_agents(&data, "claude-demo", false).unwrap();
        assert!(super::agents(&data).is_empty());
        // Hooks don't run until turned on.
        assert!(hooks(&data).is_empty());
        set_hooks(&data, "claude-demo", true).unwrap();
        let h = hooks(&data);
        assert_eq!(h.len(), 2);
        let guard = h.iter().find(|h| h.event == HookEvent::PreToolUse).unwrap();
        assert_eq!(guard.matcher, "run_shell");
        assert!(guard.claude);
        assert_eq!(guard.plugin.as_deref(), Some("Claude Demo"));
        assert!(
            guard
                .command
                .contains(&format!("{local}/scripts/guard.mjs"))
        );
        assert!(guard.env.contains(&(
            "CLAUDE_PLUGIN_OPTION_LABEL".to_string(),
            "Local".to_string()
        )));
        // Editing a script a hook runs stops the hooks until approved again.
        std::fs::write(src.join("scripts/guard.mjs"), "process.exit(0)").unwrap();
        let inst = get(&data, "claude-demo").unwrap();
        let plugin = load(&data, &inst).unwrap();
        assert!(inst.hooks_changed(&plugin) && !inst.hooks_approved(&plugin));
        assert!(hooks(&data).is_empty());
        // An update keeps hooks on only when nothing changed.
        assert!(!preview_local(&data, &src).unwrap().hooks_on);
        set_hooks(&data, "claude-demo", true).unwrap();
        assert!(preview_local(&data, &src).unwrap().hooks_on);
    }

    /// Runs the fixture's Claude hooks through hooks.rs, as a turn does.
    #[tokio::test]
    async fn runs_claude_hooks_end_to_end() {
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
        let local = fixture("claude-demo")
            .canonicalize()
            .unwrap()
            .display()
            .to_string();
        install(
            &data,
            None,
            Some(&local),
            &Choice {
                hooks: true,
                ..Default::default()
            },
        )
        .unwrap();
        let list = hooks(&data);
        let env = crate::hooks::HookEnv {
            conversation_id: "c1",
            turn_id: "t1",
            workspace: Some(tmp.path()),
        };
        let run = |cmd: &str| serde_json::json!({ "command": cmd });
        let denied = crate::hooks::pre_tool(&list, &env, "run_shell", &run("rm -rf /")).await;
        assert_eq!(denied.decision, Some(crate::tools::Permission::Deny));
        assert_eq!(
            denied.reason().as_deref(),
            Some("claude-demo refuses rm -rf")
        );
        assert!(
            denied.runs[0]
                .title()
                .starts_with("Hook · Claude Demo · before run_shell")
        );
        let asked = crate::hooks::pre_tool(&list, &env, "run_shell", &run("git push")).await;
        assert_eq!(asked.decision, Some(crate::tools::Permission::Ask));
        let fine = crate::hooks::pre_tool(&list, &env, "run_shell", &run("ls")).await;
        assert_eq!(fine.decision, None);
        assert!(fine.runs[0].error.is_none(), "{:?}", fine.runs[0]);
        let other = crate::hooks::pre_tool(&list, &env, "read_file", &run("rm -rf /")).await;
        assert!(other.runs.is_empty(), "the matcher is Bash only");
        let started = crate::hooks::turn_start(&list, &env, "hi", "m", true).await;
        assert_eq!(started.context, vec!["Clock label: Local".to_string()]);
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
