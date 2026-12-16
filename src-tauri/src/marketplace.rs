//! Plugin marketplaces: a `marketplace.json` that lists many plugins, each
//! with its own source, in the format Claude Code, VS Code and Copilot read.
//! Add a marketplace once, then browse it and install `name@marketplace`.
//!
//! Where the file comes from:
//! - a GitHub repository (`owner/repo`, `owner/repo@ref`, or a github.com
//!   link to a folder or to the file), pinned to the commit it was read at;
//! - a folder on this Mac (read in place);
//! - an `https` link straight to a `marketplace.json`.
//!
//! In a repository or folder the file is looked for at
//! `.claude-plugin/marketplace.json`, then `.github/plugin/marketplace.json`,
//! then `marketplace.json`. The folder that holds `.claude-plugin/` (or
//! `.github/`) is the marketplace root, which relative plugin sources start
//! from.
//!
//! Plugin sources this app installs: a relative path (`./plugins/x`, or a
//! bare name under `metadata.pluginRoot`), `github`, and `url` or
//! `git-subdir` pointing at GitHub. `npm`, `archive`, other git hosts, and
//! `command` sources (which run a program to find the plugin) are listed but
//! can't be installed here.
//!
//! Each marketplace is stored as `<data>/marketplaces/<name>.json`, with its
//! plugin list as it was when last refreshed. No migration.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::plugins::{self, PluginPreview};
use crate::skillpacks::{self, PackSource};

const DIR: &str = "marketplaces";
/// Where the file is looked for, in order, under the marketplace root.
const CANDIDATES: &[&str] = &[
    ".claude-plugin/marketplace.json",
    ".github/plugin/marketplace.json",
    "marketplace.json",
];
const MAX_FILE: usize = 4 * 1024 * 1024;

/// Where a marketplace's file came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum MarketOrigin {
    /// `source.subpath` is the marketplace root; `path` the file inside the repo.
    #[serde(rename_all = "camelCase")]
    Github {
        source: PackSource,
        git_ref: String,
        sha: String,
        path: String,
    },
    /// `path` is the marketplace root.
    #[serde(rename_all = "camelCase")]
    Local { path: String },
    /// A link straight to the file. Relative plugin sources can't resolve.
    #[serde(rename_all = "camelCase")]
    Url { url: String },
}

/// One plugin a marketplace lists.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub display_name: Option<String>,
    pub description: Option<String>,
    pub version: Option<String>,
    pub category: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub author: Option<String>,
    pub homepage: Option<String>,
    /// The entry's `source`, as written.
    pub source: Value,
    /// Where it comes from, for people: `owner/repo`, `./plugins/x` …
    pub from: String,
    /// Why it can't be installed here, if it can't.
    pub why_not: Option<String>,
    /// What it brings, when known: `connector`, `skills`, `agents`, `hooks`.
    /// From the entry itself, or from the plugin's folder in a local marketplace.
    #[serde(default)]
    pub kinds: Vec<String>,
}

/// What an entry brings, from the keys it carries inline and, for a plugin
/// already on disk, from its folder.
fn kinds_of(e: &Value, folder: Option<&std::path::Path>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |k: &str| {
        if !out.iter().any(|x| x == k) {
            out.push(k.to_string());
        }
    };
    if e.get("mcpServers").is_some() {
        add("connector");
    }
    if e.get("skills").is_some() || e.get("commands").is_some() {
        add("skills");
    }
    if e.get("agents").is_some() {
        add("agents");
    }
    if e.get("hooks").is_some() {
        add("hooks");
    }
    if let Some(plugin) = folder.and_then(|f| crate::plugins::scan(f).ok()) {
        if !plugin.servers.is_empty() {
            add("connector");
        }
        if !plugin.skills.is_empty() {
            add("skills");
        }
        if !plugin.agents.is_empty() {
            add("agents");
        }
        if !plugin.hooks.is_empty() {
            add("hooks");
        }
    }
    let order = ["connector", "skills", "agents", "hooks"];
    out.sort_by_key(|k| order.iter().position(|o| o == k));
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Marketplace {
    pub name: String,
    pub description: Option<String>,
    pub owner: Option<String>,
    pub origin: MarketOrigin,
    /// What the person typed to add it, to refresh from.
    pub input: String,
    pub added_at: String,
    pub refreshed_at: String,
    #[serde(default)]
    pub plugin_root: String,
    pub plugins: Vec<Entry>,
    /// Entries that couldn't be read, and other problems.
    #[serde(default)]
    pub problems: Vec<String>,
}

/// Where an entry's plugin is fetched from.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Github(PackSource),
    Local(PathBuf),
}

fn io(e: impl std::fmt::Display) -> AppError {
    AppError::Other(e.to_string())
}

/// Marketplace and plugin names: letters, digits, `.`, `_`, `-`, starting
/// with a letter or digit, no `..`.
pub fn valid_name(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && !name.contains("..")
        && name.len() <= 128
}

// ---------------------------------------------------------------------------
// Reading the file

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// A relative plugin source, cleaned: no `..`, no leading `./`.
fn relative(path: &str, plugin_root: &str) -> Result<String, String> {
    let p = path.trim();
    let rel = if p == "." || p == "./" {
        String::new()
    } else if let Some(rest) = p.strip_prefix("./") {
        rest.trim_end_matches('/').to_string()
    } else if !p.contains('/') && !p.is_empty() && !plugin_root.is_empty() {
        format!(
            "{}/{p}",
            plugin_root.trim_start_matches("./").trim_end_matches('/')
        )
    } else {
        return Err(format!("`{p}` should start with ./"));
    };
    if rel
        .split('/')
        .any(|part| part == ".." || part.contains('\\'))
    {
        return Err(format!("`{p}` leaves the marketplace"));
    }
    Ok(rel.trim_matches('/').to_string())
}

/// `owner/repo` from a GitHub URL or shorthand, or None for other hosts.
fn github_repo(url: &str) -> Option<(String, String)> {
    let u = url.trim();
    let rest = u
        .strip_prefix("https://github.com/")
        .or_else(|| u.strip_prefix("http://github.com/"))
        .or_else(|| u.strip_prefix("git@github.com:"))
        .or_else(|| u.strip_prefix("github.com/"))
        .or_else(|| (!u.contains(':') && u.matches('/').count() == 1).then_some(u))?;
    let mut parts = rest.trim_end_matches('/').splitn(3, '/');
    let owner = parts.next()?.to_string();
    let repo = parts.next()?.trim_end_matches(".git").to_string();
    (skillpacks::valid_part(&owner) && skillpacks::valid_part(&repo)).then_some((owner, repo))
}

/// What an entry's source points at, or why it can't be installed here.
pub fn target(m: &Marketplace, source: &Value) -> Result<Target, String> {
    let pin = |obj: &Value| text(obj, "sha").or_else(|| text(obj, "ref"));
    match source {
        Value::String(s) => {
            let rel = relative(s, &m.plugin_root)?;
            match &m.origin {
                MarketOrigin::Github { source, sha, .. } => {
                    let sub = [source.subpath.as_str(), rel.as_str()]
                        .iter()
                        .filter(|p| !p.is_empty())
                        .copied()
                        .collect::<Vec<_>>()
                        .join("/");
                    Ok(Target::Github(PackSource {
                        owner: source.owner.clone(),
                        repo: source.repo.clone(),
                        git_ref: Some(sha.clone()),
                        subpath: sub,
                    }))
                }
                MarketOrigin::Local { path } => Ok(Target::Local(Path::new(path).join(&rel))),
                MarketOrigin::Url { .. } => Err(
                    "a marketplace added by a link to its file has no folders, so relative sources can't be found"
                        .into(),
                ),
            }
        }
        Value::Object(_) => {
            let kind = text(source, "source").unwrap_or_default();
            match kind.as_str() {
                "github" => {
                    let repo = text(source, "repo").ok_or("a github source needs `repo`")?;
                    let (owner, repo) =
                        github_repo(&repo).ok_or_else(|| format!("`{repo}` isn't owner/repo"))?;
                    Ok(Target::Github(PackSource {
                        owner,
                        repo,
                        git_ref: pin(source),
                        subpath: String::new(),
                    }))
                }
                "url" | "git-subdir" => {
                    let url = text(source, "url").ok_or("this source needs `url`")?;
                    let (owner, repo) = github_repo(&url).ok_or_else(|| {
                        format!("only GitHub repositories can be installed here, not {url}")
                    })?;
                    let subpath = if kind == "git-subdir" {
                        let p = text(source, "path").ok_or("a git-subdir source needs `path`")?;
                        let p = p.trim_matches('/').to_string();
                        if p.split('/')
                            .any(|part| part == ".." || !skillpacks::valid_part(part))
                        {
                            return Err(format!("`{p}` isn't a usable folder"));
                        }
                        p
                    } else {
                        String::new()
                    };
                    Ok(Target::Github(PackSource {
                        owner,
                        repo,
                        git_ref: pin(source),
                        subpath,
                    }))
                }
                "npm" => Err("npm packages can't be installed here yet".into()),
                "archive" => Err("zip archives can't be installed here yet".into()),
                "command" => Err(
                    "it runs a program on your Mac to find the plugin, which this app never does"
                        .into(),
                ),
                "" => Err("the source has no type".into()),
                other => Err(format!("`{other}` sources aren't supported")),
            }
        }
        _ => Err("the source isn't a path or an object".into()),
    }
}

fn describe_source(source: &Value) -> String {
    match source {
        Value::String(s) => s.clone(),
        Value::Object(_) => {
            let kind = text(source, "source").unwrap_or_default();
            let what = text(source, "repo")
                .or_else(|| text(source, "url"))
                .or_else(|| text(source, "package"))
                .or_else(|| text(source, "command"))
                .unwrap_or_default();
            let path = text(source, "path")
                .map(|p| format!(" · {p}"))
                .unwrap_or_default();
            let pin = text(source, "sha")
                .map(|s| format!(" @ {}", &s[..s.len().min(7)]))
                .or_else(|| text(source, "ref").map(|r| format!(" @ {r}")))
                .unwrap_or_default();
            format!("{kind}: {what}{path}{pin}")
        }
        _ => "?".into(),
    }
}

/// Reads a `marketplace.json` into a marketplace (without its storage fields).
pub fn parse(raw: &str, origin: MarketOrigin, input: &str) -> AppResult<Marketplace> {
    let v: Value = serde_json::from_str(raw)
        .map_err(|e| AppError::Other(format!("marketplace.json isn't valid JSON: {e}")))?;
    let name = text(&v, "name").ok_or_else(|| io("marketplace.json has no `name`"))?;
    if !valid_name(&name) {
        return Err(io(format!("`{name}` can't be used as a marketplace name")));
    }
    let meta = v.get("metadata").cloned().unwrap_or(Value::Null);
    let mut m = Marketplace {
        name,
        description: text(&v, "description").or_else(|| text(&meta, "description")),
        owner: v.get("owner").and_then(|o| text(o, "name")),
        origin,
        input: input.trim().to_string(),
        added_at: String::new(),
        refreshed_at: chrono::Utc::now().to_rfc3339(),
        plugin_root: text(&meta, "pluginRoot").unwrap_or_default(),
        plugins: Vec::new(),
        problems: Vec::new(),
    };
    let Some(list) = v.get("plugins").and_then(Value::as_array) else {
        return Err(io("marketplace.json has no `plugins` list"));
    };
    for (i, e) in list.iter().enumerate() {
        let Some(name) = text(e, "name") else {
            m.problems.push(format!("plugins[{i}] has no name"));
            continue;
        };
        if !valid_name(&name) {
            m.problems
                .push(format!("plugins[{i}]: `{name}` isn't a usable plugin name"));
            continue;
        }
        if m.plugins.iter().any(|p| p.name == name) {
            m.problems.push(format!("two plugins are named `{name}`"));
            continue;
        }
        let Some(source) = e.get("source").cloned() else {
            m.problems.push(format!("`{name}` has no source"));
            continue;
        };
        let target_here = target(&m, &source);
        let folder = match &target_here {
            Ok(Target::Local(path)) => Some(path.clone()),
            _ => None,
        };
        let kinds = kinds_of(e, folder.as_deref());
        let why_not = target_here.err();
        m.plugins.push(Entry {
            kinds,
            display_name: text(e, "displayName"),
            description: text(e, "description"),
            version: text(e, "version"),
            category: text(e, "category"),
            tags: e
                .get("tags")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|t| t.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
            author: e
                .get("author")
                .and_then(|a| text(a, "name").or_else(|| a.as_str().map(str::to_string))),
            homepage: text(e, "homepage"),
            from: describe_source(&source),
            source,
            why_not,
            name,
        });
    }
    Ok(m)
}

// ---------------------------------------------------------------------------
// Fetching

fn get(http: &reqwest::Client, url: &str) -> reqwest::RequestBuilder {
    http.get(url)
        .header("User-Agent", "OpenHarness")
        .timeout(Duration::from_secs(60))
}

/// Fetches a small text file; None on 404.
async fn fetch_text(http: &reqwest::Client, url: &str) -> AppResult<Option<String>> {
    let resp = get(http, url)
        .send()
        .await
        .map_err(|e| io(format!("could not reach {url}: {e}")))?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(io(format!("{url} answered {}", resp.status())));
    }
    let bytes = resp.bytes().await.map_err(io)?;
    if bytes.len() > MAX_FILE {
        return Err(io("marketplace.json is over 4 MB"));
    }
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

/// The marketplace root and file for a local folder or file.
fn local_file(path: &Path) -> AppResult<(PathBuf, PathBuf)> {
    let path = path
        .canonicalize()
        .map_err(|e| io(format!("{}: {e}", path.display())))?;
    if path.is_file() {
        // <root>/.claude-plugin/marketplace.json → <root>
        let parent = path.parent().unwrap_or(Path::new("/"));
        let root = match parent.file_name().and_then(|n| n.to_str()) {
            Some(".claude-plugin") => parent.parent().unwrap_or(parent).to_path_buf(),
            Some("plugin") if parent.parent().is_some_and(|g| g.ends_with(".github")) => parent
                .parent()
                .and_then(Path::parent)
                .unwrap_or(parent)
                .to_path_buf(),
            _ => parent.to_path_buf(),
        };
        return Ok((root, path));
    }
    for c in CANDIDATES {
        let f = path.join(c);
        if f.is_file() {
            return Ok((path.clone(), f));
        }
    }
    Err(io(format!(
        "{} has no .claude-plugin/marketplace.json",
        path.display()
    )))
}

/// Reads a marketplace from what the person typed. Nothing is saved.
pub async fn fetch(http: &reqwest::Client, input: &str) -> AppResult<Marketplace> {
    let input = input.trim();
    if plugins::is_local(input) {
        let (root, file) = local_file(&plugins::local_path(input))?;
        let raw = std::fs::read_to_string(&file).map_err(io)?;
        return parse(
            &raw,
            MarketOrigin::Local {
                path: root.display().to_string(),
            },
            input,
        );
    }
    let is_github = input.contains("github.com/") || !input.contains("://");
    if !is_github {
        if !input.starts_with("https://") {
            return Err(io("use an https link to a marketplace.json"));
        }
        let raw = fetch_text(http, input)
            .await?
            .ok_or_else(|| io(format!("{input} wasn't found")))?;
        return parse(
            &raw,
            MarketOrigin::Url {
                url: input.to_string(),
            },
            input,
        );
    }
    let mut source = skillpacks::parse_source(input)?;
    let (git_ref, sha) = skillpacks::resolve(http, &source).await?;
    // A link to the file itself: its root is the folder above `.claude-plugin/`.
    let (root, candidates): (String, Vec<String>) = if source.subpath.ends_with(".json") {
        let file = source.subpath.clone();
        let mut parts: Vec<&str> = file.split('/').collect();
        parts.pop();
        if parts.last() == Some(&".claude-plugin") {
            parts.pop();
        } else if parts.ends_with(&[".github", "plugin"]) {
            parts.truncate(parts.len() - 2);
        }
        (parts.join("/"), vec![file])
    } else {
        let root = source.subpath.clone();
        let c = CANDIDATES
            .iter()
            .map(|c| {
                if root.is_empty() {
                    c.to_string()
                } else {
                    format!("{root}/{c}")
                }
            })
            .collect();
        (root, c)
    };
    for path in candidates {
        let url = format!(
            "https://raw.githubusercontent.com/{}/{}/{sha}/{path}",
            source.owner, source.repo
        );
        if let Some(raw) = fetch_text(http, &url).await? {
            source.subpath = root;
            return parse(
                &raw,
                MarketOrigin::Github {
                    source,
                    git_ref,
                    sha,
                    path,
                },
                input,
            );
        }
    }
    Err(io(format!(
        "{}/{} has no .claude-plugin/marketplace.json{}",
        source.owner,
        source.repo,
        if source.subpath.is_empty() {
            String::new()
        } else {
            format!(" in {}", source.subpath)
        }
    )))
}

// ---------------------------------------------------------------------------
// Storage

fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join(DIR)
}

fn file_of(data_dir: &Path, name: &str) -> AppResult<PathBuf> {
    if !valid_name(name) {
        return Err(io(format!("no marketplace `{name}`")));
    }
    Ok(dir(data_dir).join(format!("{name}.json")))
}

pub fn list(data_dir: &Path) -> Vec<Marketplace> {
    let Ok(entries) = std::fs::read_dir(dir(data_dir)) else {
        return Vec::new();
    };
    let mut out: Vec<Marketplace> = entries
        .flatten()
        .filter_map(|e| serde_json::from_str(&std::fs::read_to_string(e.path()).ok()?).ok())
        .collect();
    out.sort_by(|a, b| a.added_at.cmp(&b.added_at).then(a.name.cmp(&b.name)));
    out
}

pub fn get_market(data_dir: &Path, name: &str) -> AppResult<Marketplace> {
    let raw = std::fs::read_to_string(file_of(data_dir, name)?)
        .map_err(|_| io(format!("no marketplace `{name}`")))?;
    serde_json::from_str(&raw).map_err(io)
}

fn save(data_dir: &Path, m: &Marketplace) -> AppResult<()> {
    std::fs::create_dir_all(dir(data_dir)).map_err(io)?;
    std::fs::write(
        file_of(data_dir, &m.name)?,
        serde_json::to_string_pretty(m).unwrap_or_default(),
    )
    .map_err(io)
}

/// Saves a fetched marketplace. Another one with the same name is refused.
pub fn store(data_dir: &Path, mut m: Marketplace) -> AppResult<Marketplace> {
    match get_market(data_dir, &m.name) {
        Ok(old) if old.input != m.input => {
            return Err(io(format!(
                "a marketplace named `{}` is already added, from {}. Remove it first.",
                m.name, old.input
            )));
        }
        Ok(old) => m.added_at = old.added_at,
        Err(_) => m.added_at = chrono::Utc::now().to_rfc3339(),
    }
    save(data_dir, &m)?;
    Ok(m)
}

pub async fn add(http: &reqwest::Client, data_dir: &Path, input: &str) -> AppResult<Marketplace> {
    let m = fetch(http, input).await?;
    store(data_dir, m)
}

/// Reads the marketplace again from where it was added.
pub async fn refresh(
    http: &reqwest::Client,
    data_dir: &Path,
    name: &str,
) -> AppResult<Marketplace> {
    let old = get_market(data_dir, name)?;
    let m = fetch(http, &old.input).await?;
    if m.name != old.name {
        return Err(io(format!(
            "{} now calls itself `{}`. Remove `{}` and add it again.",
            old.input, m.name, old.name
        )));
    }
    store(data_dir, m)
}

/// Removes a marketplace. Plugins installed from it stay installed.
pub fn remove(data_dir: &Path, name: &str) -> AppResult<()> {
    std::fs::remove_file(file_of(data_dir, name)?)
        .map_err(|_| io(format!("no marketplace `{name}`")))
}

/// Splits `plugin@marketplace`. None for anything else (`owner/repo@ref` has a `/`).
pub fn split_id(input: &str) -> Option<(&str, &str)> {
    let t = input.trim();
    if t.contains('/') || t.contains(':') {
        return None;
    }
    let (p, m) = t.split_once('@')?;
    (valid_name(p) && valid_name(m)).then_some((p, m))
}

// ---------------------------------------------------------------------------
// Installing

/// Stages one entry of a marketplace for the install dialog.
pub async fn preview_entry(
    http: &reqwest::Client,
    data_dir: &Path,
    market: &str,
    plugin: &str,
) -> AppResult<PluginPreview> {
    let m = get_market(data_dir, market)?;
    let entry = m
        .plugins
        .iter()
        .find(|e| e.name == plugin)
        .ok_or_else(|| io(format!("{market} has no plugin `{plugin}`")))?;
    let target = target(&m, &entry.source)
        .map_err(|why| io(format!("{plugin}@{market} can't be installed here: {why}")))?;
    let mut preview = match target {
        Target::Github(source) => plugins::preview_source(http, data_dir, &source).await?,
        Target::Local(path) => plugins::preview_local(data_dir, &path)?,
    };
    preview.marketplace = Some(format!("{plugin}@{market}"));
    plugins::save_preview(data_dir, &preview)?;
    Ok(preview)
}

/// Where an installed marketplace plugin's newest version is now: the
/// marketplace is read again first, so a new pin or a moved plugin is seen.
pub async fn latest(
    http: &reqwest::Client,
    data_dir: &Path,
    id: &str,
) -> AppResult<(Target, String)> {
    let (plugin, market) =
        split_id(id).ok_or_else(|| io(format!("`{id}` isn't plugin@marketplace")))?;
    let m = match refresh(http, data_dir, market).await {
        Ok(m) => m,
        Err(e) => return Err(io(format!("could not refresh {market}: {e}"))),
    };
    let entry = m
        .plugins
        .iter()
        .find(|e| e.name == plugin)
        .ok_or_else(|| io(format!("{market} no longer lists `{plugin}`")))?;
    let t = target(&m, &entry.source).map_err(io)?;
    let sha = match &t {
        Target::Github(source) => skillpacks::resolve(http, source).await?.1,
        Target::Local(_) => "local".into(),
    };
    Ok((t, sha))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn github_origin() -> MarketOrigin {
        MarketOrigin::Github {
            source: PackSource {
                owner: "acme".into(),
                repo: "plugins".into(),
                git_ref: None,
                subpath: String::new(),
            },
            git_ref: "main".into(),
            sha: "abc123".into(),
            path: ".claude-plugin/marketplace.json".into(),
        }
    }

    const FILE: &str = r#"{
        "name": "acme-tools",
        "owner": { "name": "Acme" },
        "metadata": { "description": "Acme's plugins", "pluginRoot": "./plugins" },
        "plugins": [
            { "name": "formatter", "source": "./plugins/formatter", "description": "Formats", "category": "dev" },
            { "name": "linter", "source": "linter" },
            { "name": "deploy", "source": { "source": "github", "repo": "acme/deploy", "sha": "0123456789abcdef0123456789abcdef01234567" } },
            { "name": "mono", "source": { "source": "git-subdir", "url": "https://github.com/acme/mono.git", "path": "tools/mono", "ref": "v2" } },
            { "name": "gitlab", "source": { "source": "url", "url": "https://gitlab.com/acme/x.git" } },
            { "name": "pkg", "source": { "source": "npm", "package": "@acme/pkg" } },
            { "name": "cmd", "source": { "source": "command", "command": "acme-tool path" } },
            { "name": "escape", "source": "./../etc" },
            { "name": "formatter", "source": "./again" },
            { "source": "./nameless" }
        ]
    }"#;

    #[test]
    fn inline_keys_say_what_an_entry_brings() {
        let e =
            serde_json::json!({"name": "x", "hooks": {}, "mcpServers": {}, "commands": ["./c.md"]});
        assert_eq!(kinds_of(&e, None), vec!["connector", "skills", "hooks"]);
        assert!(kinds_of(&serde_json::json!({"name": "y"}), None).is_empty());
    }

    #[test]
    fn reads_entries_and_resolves_sources() {
        let m = parse(FILE, github_origin(), "acme/plugins").unwrap();
        assert_eq!(m.name, "acme-tools");
        assert_eq!(m.owner.as_deref(), Some("Acme"));
        assert_eq!(m.description.as_deref(), Some("Acme's plugins"));
        assert_eq!(m.plugins.len(), 8);
        assert_eq!(m.problems.len(), 2, "{:?}", m.problems);
        let by = |n: &str| m.plugins.iter().find(|e| e.name == n).unwrap();
        let t = |n: &str| target(&m, &by(n).source);
        // Relative sources stay at the marketplace's commit.
        assert_eq!(
            t("formatter").unwrap(),
            Target::Github(PackSource {
                owner: "acme".into(),
                repo: "plugins".into(),
                git_ref: Some("abc123".into()),
                subpath: "plugins/formatter".into(),
            })
        );
        match t("linter").unwrap() {
            Target::Github(s) => assert_eq!(s.subpath, "plugins/linter"),
            other => panic!("{other:?}"),
        }
        match t("deploy").unwrap() {
            Target::Github(s) => {
                assert_eq!((s.owner.as_str(), s.repo.as_str()), ("acme", "deploy"));
                assert_eq!(
                    s.git_ref.as_deref(),
                    Some("0123456789abcdef0123456789abcdef01234567")
                );
            }
            other => panic!("{other:?}"),
        }
        match t("mono").unwrap() {
            Target::Github(s) => {
                assert_eq!(s.subpath, "tools/mono");
                assert_eq!(s.git_ref.as_deref(), Some("v2"));
            }
            other => panic!("{other:?}"),
        }
        assert!(
            by("gitlab")
                .why_not
                .as_deref()
                .unwrap()
                .contains("only GitHub")
        );
        assert!(by("pkg").why_not.as_deref().unwrap().contains("npm"));
        assert!(by("cmd").why_not.as_deref().unwrap().contains("never does"));
        assert!(
            by("escape")
                .why_not
                .as_deref()
                .unwrap()
                .contains("leaves the marketplace")
        );
        assert_eq!(by("formatter").category.as_deref(), Some("dev"));
        assert_eq!(
            by("mono").from,
            "git-subdir: https://github.com/acme/mono.git · tools/mono @ v2"
        );
    }

    #[test]
    fn link_only_marketplaces_cant_use_relative_sources() {
        let m = parse(
            FILE,
            MarketOrigin::Url {
                url: "https://x.dev/m.json".into(),
            },
            "https://x.dev/m.json",
        )
        .unwrap();
        let f = m.plugins.iter().find(|e| e.name == "formatter").unwrap();
        assert!(f.why_not.as_deref().unwrap().contains("no folders"));
        assert!(
            m.plugins
                .iter()
                .find(|e| e.name == "deploy")
                .unwrap()
                .why_not
                .is_none()
        );
    }

    #[test]
    fn names_and_ids() {
        assert!(valid_name("acme-tools.v2"));
        assert!(!valid_name("-x") && !valid_name("a..b") && !valid_name("a b"));
        assert_eq!(
            split_id("formatter@acme-tools"),
            Some(("formatter", "acme-tools"))
        );
        assert_eq!(split_id("acme/plugins@main"), None);
        assert_eq!(
            github_repo("git@github.com:acme/x.git"),
            Some(("acme".into(), "x".into()))
        );
        assert_eq!(github_repo("acme/x"), Some(("acme".into(), "x".into())));
        assert_eq!(github_repo("https://gitlab.com/acme/x"), None);
        assert!(
            parse(
                &json!({"name":"bad name","owner":{},"plugins":[]}).to_string(),
                github_origin(),
                "x"
            )
            .is_err()
        );
    }

    #[tokio::test]
    async fn local_marketplace_installs_by_name() {
        let tmp = std::env::temp_dir().join(format!("oh-market-{}", uuid::Uuid::new_v4()));
        let root = tmp.join("market");
        let data = tmp.join("data");
        std::fs::create_dir_all(root.join(".claude-plugin")).unwrap();
        std::fs::create_dir_all(root.join("plugins/hello/skills/hi")).unwrap();
        std::fs::write(
            root.join(".claude-plugin/marketplace.json"),
            r#"{"name":"local-market","owner":{"name":"me"},"plugins":[{"name":"hello","source":"./plugins/hello"}]}"#,
        )
        .unwrap();
        std::fs::write(
            root.join("plugins/hello/skills/hi/SKILL.md"),
            "---\nname: hi\ndescription: Say hi\n---\nSay hi.",
        )
        .unwrap();
        let http = reqwest::Client::new();
        let m = add(&http, &data, &root.display().to_string())
            .await
            .unwrap();
        assert_eq!(m.name, "local-market");
        assert_eq!(list(&data).len(), 1);
        // A local plugin's folder says what it brings.
        assert_eq!(m.plugins[0].kinds, vec!["skills".to_string()]);
        // A different source under the same name is refused.
        let other = parse(
            r#"{"name":"local-market","owner":{"name":"x"},"plugins":[]}"#,
            MarketOrigin::Url {
                url: "https://x.dev/m.json".into(),
            },
            "https://x.dev/m.json",
        )
        .unwrap();
        assert!(store(&data, other).is_err());
        let preview = preview_entry(&http, &data, "local-market", "hello")
            .await
            .unwrap();
        assert_eq!(preview.marketplace.as_deref(), Some("hello@local-market"));
        let inst = plugins::install(
            &data,
            None,
            preview.local.as_deref(),
            &plugins::Choice {
                skills: true,
                marketplace: preview.marketplace.clone(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(inst.marketplace.as_deref(), Some("hello@local-market"));
        // Refreshing re-reads the file.
        std::fs::write(
            root.join(".claude-plugin/marketplace.json"),
            r#"{"name":"local-market","owner":{"name":"me"},"plugins":[]}"#,
        )
        .unwrap();
        assert!(
            refresh(&http, &data, "local-market")
                .await
                .unwrap()
                .plugins
                .is_empty()
        );
        remove(&data, "local-market").unwrap();
        assert!(list(&data).is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
