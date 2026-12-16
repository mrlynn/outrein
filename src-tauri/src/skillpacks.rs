//! Skill packs: folders of skills installed from a GitHub repository.
//!
//! A pack is any repository (or folder in one) with `SKILL.md` folders, the
//! layout Claude Code, Cursor and Codex skills share, plus Claude Code style
//! `commands/*.md` slash commands. Installing is two steps: `preview` downloads
//! the repository at one commit into a staging folder and lists what it found,
//! with notes on what may not work here; `install` copies the skills the
//! person picked into `<data dir>/skillpacks/<id>/` beside a `pack.json`.
//!
//! A pack is third-party text. Nothing in it runs when it is installed or
//! loaded: only text files are kept, symlinks and binaries are dropped, and a
//! skill's scripts are listed, never executed. The model can only run one by
//! calling `run_shell`, which goes through the usual approvals.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::skills;

pub const PACKS_DIR: &str = "skillpacks";
const STAGING_DIR: &str = ".staging";
const MANIFEST: &str = "pack.json";
const PREVIEW: &str = "preview.json";
/// Largest download accepted, compressed.
const MAX_DOWNLOAD: usize = 80 * 1024 * 1024;
/// Largest file kept from a pack. Bigger files are usually data or assets.
const MAX_FILE: u64 = 512 * 1024;
/// Most text kept from one pack, in bytes.
const MAX_TOTAL: u64 = 64 * 1024 * 1024;
/// Most skills offered from one pack.
const MAX_CANDIDATES: usize = 256;
/// Folders never searched for skills: dependencies, tests and fixtures hold
/// copies and samples, not the pack's own skills.
const SKIP_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    ".github",
    "test",
    "tests",
    "__tests__",
    "fixtures",
    "__fixtures__",
    "vendor",
];
/// Files that look like code a skill may tell the model to run.
const SCRIPT_EXTS: &[&str] = &[
    "sh", "bash", "zsh", "py", "js", "mjs", "cjs", "ts", "rb", "pl", "ps1",
];

/// Where a pack comes from: a repository, a ref, and a folder in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackSource {
    pub owner: String,
    pub repo: String,
    /// A branch, tag or commit. None means the default branch.
    pub git_ref: Option<String>,
    /// A folder in the repository, without leading or trailing slashes.
    pub subpath: String,
}

impl PackSource {
    pub fn url(&self) -> String {
        let mut url = format!("https://github.com/{}/{}", self.owner, self.repo);
        if self.git_ref.is_some() || !self.subpath.is_empty() {
            url.push_str(&format!(
                "/tree/{}",
                self.git_ref.as_deref().unwrap_or("HEAD")
            ));
            if !self.subpath.is_empty() {
                url.push('/');
                url.push_str(&self.subpath);
            }
        }
        url
    }

    /// The folder name the pack installs under, such as `garrytan-gstack` or
    /// `cursor-plugins-pstack`.
    pub fn id(&self) -> String {
        let mut parts = vec![self.owner.clone(), self.repo.clone()];
        if let Some(last) = self.subpath.rsplit('/').next().filter(|s| !s.is_empty()) {
            parts.push(last.to_string());
        }
        slug(&parts.join("-"))
    }
}

/// What `pack.json` holds for an installed pack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackManifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    pub url: String,
    pub source: PackSource,
    /// The branch or tag the pack follows, resolved when it was installed.
    pub git_ref: String,
    /// The commit installed.
    pub sha: String,
    pub installed_at: String,
    /// The skills installed, by name.
    pub skills: Vec<String>,
    /// Every skill the pack offered at that commit, so an update can tell
    /// the ones the person left out from new ones.
    #[serde(default)]
    pub available: Vec<String>,
}

/// One skill or command found in a pack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub name: String,
    pub description: String,
    /// The folder (or command file) in the pack, relative to its root.
    pub path: String,
    /// `skill` (a SKILL.md folder) or `command` (a commands/*.md file).
    pub kind: String,
    /// Files that come with it besides SKILL.md.
    pub files: Vec<String>,
    /// Bytes it will take on disk.
    pub bytes: u64,
    /// What may not work here.
    pub notes: Vec<String>,
    /// The scripts among its files. None runs by itself.
    pub scripts: Vec<String>,
    /// The author set `disable-model-invocation`.
    pub slash_only: bool,
    /// Another skill already uses this name, and which one wins.
    pub conflict: Option<String>,
    /// For an update: true when the installed version doesn't have it.
    pub new: bool,
    /// For an update: true when the installed version has it.
    pub installed: bool,
    /// Whether the dialog ticks it to start with.
    pub selected: bool,
}

/// What a pack holds, staged and waiting for the person to pick skills.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackPreview {
    /// The staging folder's id, passed back to `install`.
    pub staging: String,
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub author: Option<String>,
    pub url: String,
    pub source: PackSource,
    pub git_ref: String,
    pub sha: String,
    pub skills: Vec<Candidate>,
    /// Files left out, with why, such as `assets/demo.mp4 (binary)`.
    pub skipped: Vec<String>,
    /// Subagent definitions in the pack (`agents/*.md`), which aren't imported.
    pub agents: usize,
    /// The installed commit, when this preview is an update.
    pub update_of: Option<String>,
}

/// Whether an installed pack has a newer commit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheck {
    pub id: String,
    pub current: String,
    pub latest: String,
    pub up_to_date: bool,
}

pub fn packs_root(data_dir: &Path) -> PathBuf {
    data_dir.join(PACKS_DIR)
}

pub fn pack_dir(data_dir: &Path, id: &str) -> PathBuf {
    packs_root(data_dir).join(id)
}

pub(crate) fn slug(raw: &str) -> String {
    let s: String = raw
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    s.split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .chars()
        .take(64)
        .collect()
}

pub(crate) fn valid_part(part: &str) -> bool {
    !part.is_empty()
        && part != "."
        && part != ".."
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Reads `owner/repo`, `owner/repo@ref`, `github.com/owner/repo`, or a
/// GitHub URL, including `/tree/<ref>/<folder>` links to a folder.
pub fn parse_source(input: &str) -> AppResult<PackSource> {
    let bad = || {
        AppError::Other(format!(
            "`{}` isn't a GitHub repository. Use owner/repo or a github.com link.",
            input.trim()
        ))
    };
    let mut rest = input.trim().trim_end_matches('/');
    for prefix in ["https://", "http://"] {
        if let Some(r) = rest.strip_prefix(prefix) {
            rest = r;
        }
    }
    if let Some(r) = rest.strip_prefix("www.") {
        rest = r;
    }
    if let Some(r) = rest.strip_prefix("github.com/") {
        rest = r;
    } else if rest.contains("://")
        || (rest.contains('.') && rest.split('/').next().is_some_and(|h| h.contains('.')))
    {
        return Err(bad());
    }
    let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return Err(bad());
    }
    let owner = parts[0].to_string();
    let (repo, mut git_ref) = match parts[1].split_once('@') {
        Some((repo, r)) => (repo.to_string(), Some(r.to_string())),
        None => (parts[1].trim_end_matches(".git").to_string(), None),
    };
    let mut subpath: Vec<&str> = Vec::new();
    if parts.len() > 2 {
        match parts[2] {
            "tree" | "blob" if parts.len() > 3 => {
                git_ref = Some(parts[3].to_string());
                subpath.extend(&parts[4..]);
            }
            _ => subpath.extend(&parts[2..]),
        }
    }
    // A link to a SKILL.md names its folder.
    if subpath
        .last()
        .is_some_and(|l| l.eq_ignore_ascii_case("SKILL.md"))
    {
        subpath.pop();
    }
    if !valid_part(&owner) || !valid_part(&repo) || !subpath.iter().all(|p| valid_part(p)) {
        return Err(bad());
    }
    if let Some(r) = &git_ref
        && (r.is_empty() || r.contains("..") || r.chars().any(|c| c.is_whitespace()))
    {
        return Err(bad());
    }
    Ok(PackSource {
        owner,
        repo,
        git_ref,
        subpath: subpath.join("/"),
    })
}

// ---------------------------------------------------------------------------
// Fetching from GitHub

fn github_error(source: &PackSource, status: reqwest::StatusCode, what: &str) -> AppError {
    let repo = format!("{}/{}", source.owner, source.repo);
    AppError::Other(match status.as_u16() {
        404 => format!(
            "GitHub has no public repository {repo}{}. Private repositories aren't supported.",
            source
                .git_ref
                .as_deref()
                .map(|r| format!(" with a branch or tag `{r}`"))
                .unwrap_or_default()
        ),
        403 | 429 => format!(
            "GitHub refused to {what} {repo} ({status}). Its limit for apps that aren't signed in is 60 requests an hour; try again later."
        ),
        _ => format!("GitHub couldn't {what} {repo}: {status}"),
    })
}

fn get(http: &reqwest::Client, url: &str) -> reqwest::RequestBuilder {
    http.get(url)
        .header("User-Agent", "OpenHarness")
        .timeout(Duration::from_secs(120))
}

/// The branch or tag to follow and the commit it points at now.
pub async fn resolve(http: &reqwest::Client, source: &PackSource) -> AppResult<(String, String)> {
    let git_ref = match &source.git_ref {
        Some(r) => r.clone(),
        None => {
            let url = format!(
                "https://api.github.com/repos/{}/{}",
                source.owner, source.repo
            );
            let resp = get(http, &url)
                .header("Accept", "application/vnd.github+json")
                .send()
                .await
                .map_err(|e| AppError::Other(format!("could not reach GitHub: {e}")))?;
            if !resp.status().is_success() {
                return Err(github_error(source, resp.status(), "look up"));
            }
            let info: serde_json::Value = resp
                .json()
                .await
                .map_err(|e| AppError::Other(e.to_string()))?;
            info["default_branch"]
                .as_str()
                .unwrap_or("main")
                .to_string()
        }
    };
    let url = format!(
        "https://api.github.com/repos/{}/{}/commits/{}",
        source.owner, source.repo, git_ref
    );
    let resp = get(http, &url)
        .header("Accept", "application/vnd.github.sha")
        .send()
        .await
        .map_err(|e| AppError::Other(format!("could not reach GitHub: {e}")))?;
    if !resp.status().is_success() {
        return Err(github_error(
            source,
            resp.status(),
            "find the latest commit of",
        ));
    }
    let sha = resp
        .text()
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
        .trim()
        .to_string();
    if sha.len() < 7 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(AppError::Other(format!(
            "GitHub sent an unexpected commit id for {}/{}",
            source.owner, source.repo
        )));
    }
    Ok((git_ref, sha))
}

pub(crate) async fn download(
    http: &reqwest::Client,
    source: &PackSource,
    sha: &str,
) -> AppResult<Vec<u8>> {
    let url = format!(
        "https://codeload.github.com/{}/{}/tar.gz/{}",
        source.owner, source.repo, sha
    );
    let mut resp = get(http, &url)
        .send()
        .await
        .map_err(|e| AppError::Other(format!("could not download the pack: {e}")))?;
    if !resp.status().is_success() {
        return Err(github_error(source, resp.status(), "download"));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| AppError::Other(format!("the download stopped: {e}")))?
    {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX_DOWNLOAD {
            return Err(AppError::Other(format!(
                "{}/{} is over {} MB. Link to the folder that holds its skills instead.",
                source.owner,
                source.repo,
                MAX_DOWNLOAD / 1024 / 1024
            )));
        }
    }
    Ok(bytes)
}

// ---------------------------------------------------------------------------
// Staging

/// Writes the text files of a GitHub tarball under `subpath` into `dest`.
/// Returns the files left out, with why.
pub(crate) fn extract(tar_gz: &[u8], subpath: &str, dest: &Path) -> AppResult<Vec<String>> {
    let gz = flate2::read::GzDecoder::new(tar_gz);
    let mut archive = tar::Archive::new(gz);
    let mut skipped = Vec::new();
    let mut total: u64 = 0;
    let mut kept = 0usize;
    let prefix: Vec<&str> = subpath.split('/').filter(|p| !p.is_empty()).collect();
    let entries = archive
        .entries()
        .map_err(|e| AppError::Other(format!("the download isn't a readable archive: {e}")))?;
    for entry in entries {
        let mut entry =
            entry.map_err(|e| AppError::Other(format!("the archive is damaged: {e}")))?;
        let Ok(path) = entry.path().map(|p| p.into_owned()) else {
            continue;
        };
        // GitHub puts everything under one `<repo>-<sha>/` folder.
        let mut parts: Vec<String> = Vec::new();
        let mut safe = true;
        for comp in path.components().skip(1) {
            match comp {
                Component::Normal(p) => parts.push(p.to_string_lossy().to_string()),
                Component::CurDir => {}
                _ => safe = false,
            }
        }
        if !safe || parts.len() < prefix.len() + 1 {
            continue;
        }
        if parts.iter().zip(&prefix).any(|(a, b)| a != b) {
            continue;
        }
        let rel_parts = &parts[prefix.len()..];
        let rel = rel_parts.join("/");
        if rel_parts
            .iter()
            .take(rel_parts.len().saturating_sub(1))
            .any(|p| SKIP_DIRS.contains(&p.as_str()))
        {
            continue;
        }
        let kind = entry.header().entry_type();
        if kind.is_symlink() || kind.is_hard_link() {
            skipped.push(format!("{rel} (link)"));
            continue;
        }
        if !kind.is_file() {
            continue;
        }
        let size = entry.header().size().unwrap_or(0);
        if size > MAX_FILE {
            skipped.push(format!("{rel} (over {} KB)", MAX_FILE / 1024));
            continue;
        }
        if total + size > MAX_TOTAL {
            skipped.push(format!("{rel} (pack too large)"));
            continue;
        }
        let mut bytes = Vec::with_capacity(size as usize);
        if entry.read_to_end(&mut bytes).is_err() {
            continue;
        }
        if std::str::from_utf8(&bytes).is_err() || bytes.contains(&0) {
            skipped.push(format!("{rel} (binary)"));
            continue;
        }
        let out = dest.join(rel_parts.iter().collect::<PathBuf>());
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| AppError::Other(e.to_string()))?;
        }
        std::fs::write(&out, &bytes).map_err(|e| AppError::Other(e.to_string()))?;
        // Keep the executable bit, so a plugin's own scripts can be started
        // by path. Nothing here runs them.
        #[cfg(unix)]
        if entry.header().mode().is_ok_and(|m| m & 0o111 != 0) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755));
        }
        total += size;
        kept += 1;
    }
    if kept == 0 {
        return Err(AppError::Other(if subpath.is_empty() {
            "the repository has no text files".into()
        } else {
            format!("the repository has no folder `{subpath}`")
        }));
    }
    Ok(skipped)
}

/// A folder's files, relative to it, leaving out the subfolders in `except`.
fn files_under(dir: &Path, except: &[PathBuf], recursive: bool) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                let name = entry.file_name().to_string_lossy().to_string();
                if recursive && !except.contains(&path) && !SKIP_DIRS.contains(&name.as_str()) {
                    stack.push(path);
                }
            } else if kind.is_file()
                && let Ok(rel) = path.strip_prefix(dir)
            {
                let rel = rel.to_string_lossy().replace('\\', "/");
                if rel != "SKILL.md" && !rel.ends_with(".tmpl") {
                    out.push((rel, entry.metadata().map(|m| m.len()).unwrap_or(0)));
                }
            }
        }
    }
    out.sort();
    out
}

fn is_script(file: &str) -> bool {
    let lower = file.to_lowercase();
    lower.starts_with("bin/")
        || lower.contains("/bin/")
        || lower
            .rsplit_once('.')
            .is_some_and(|(_, ext)| SCRIPT_EXTS.contains(&ext))
}

/// Every skill folder and command file under `root`, shallowest first.
fn find_candidates(root: &Path) -> (Vec<Candidate>, usize) {
    let mut skill_dirs: Vec<PathBuf> = Vec::new();
    let mut command_files: Vec<PathBuf> = Vec::new();
    let mut agents = 0;
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        if dir.join("SKILL.md").is_file() {
            skill_dirs.push(dir.clone());
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let here = dir.file_name().map(|n| n.to_string_lossy().to_string());
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if depth < 6 && !SKIP_DIRS.contains(&name.as_str()) {
                    stack.push((path, depth + 1));
                }
            } else if kind.is_file() && name.ends_with(".md") {
                match here.as_deref() {
                    Some("commands") => command_files.push(path),
                    Some("agents") => agents += 1,
                    _ => {}
                }
            }
        }
    }
    skill_dirs.sort_by_key(|d| (d.components().count(), d.clone()));
    command_files.sort_by_key(|d| (d.components().count(), d.clone()));
    let rel_of = |p: &Path| {
        p.strip_prefix(root)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default()
    };
    let mut out: Vec<Candidate> = Vec::new();
    let mut names: HashSet<String> = HashSet::new();
    for dir in &skill_dirs {
        if out.len() >= MAX_CANDIDATES {
            break;
        }
        let Some(skill) = skills::read_skill(dir, "pack") else {
            continue;
        };
        if !names.insert(skill.name.clone()) {
            continue;
        }
        // A skill folder that holds other skills (often the pack's root)
        // keeps only the files beside its SKILL.md.
        let nested: Vec<PathBuf> = skill_dirs
            .iter()
            .filter(|d| *d != dir && d.starts_with(dir))
            .cloned()
            .collect();
        let files = files_under(dir, &nested, nested.is_empty());
        let bytes = files.iter().map(|(_, b)| b).sum::<u64>()
            + std::fs::metadata(dir.join("SKILL.md"))
                .map(|m| m.len())
                .unwrap_or(0);
        let files: Vec<String> = files.into_iter().map(|(f, _)| f).collect();
        let scripts: Vec<String> = files.iter().filter(|f| is_script(f)).cloned().collect();
        out.push(Candidate {
            name: skill.name.clone(),
            description: skill.description.clone(),
            path: rel_of(dir),
            kind: "skill".into(),
            notes: compat(&skill.body, &skill.tools, &files).notes,
            files,
            bytes,
            scripts,
            slash_only: skill.manual_by_author,
            conflict: None,
            new: false,
            installed: false,
            selected: true,
        });
    }
    for file in &command_files {
        if out.len() >= MAX_CANDIDATES {
            break;
        }
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        let stem = file
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let Some(name) = skills::normalize_name(&stem) else {
            continue;
        };
        if !names.insert(name.clone()) {
            continue;
        }
        let (meta, body) = skills::parse(&text);
        let description = meta
            .description
            .clone()
            .unwrap_or_else(|| format!("The /{name} command"));
        out.push(Candidate {
            name,
            description,
            path: rel_of(file),
            kind: "command".into(),
            files: Vec::new(),
            bytes: text.len() as u64,
            notes: compat(body, &meta.tools, &[]).notes,
            scripts: Vec::new(),
            slash_only: true,
            conflict: None,
            new: false,
            installed: false,
            selected: true,
        });
    }
    (out, agents)
}

/// The pack's own name and description, from a plugin manifest if it has one.
fn pack_info(root: &Path, source: &PackSource) -> (String, Option<String>, Option<String>) {
    for rel in [
        "plugin.json",
        ".claude-plugin/plugin.json",
        ".cursor-plugin/plugin.json",
        "package.json",
    ] {
        let Ok(text) = std::fs::read_to_string(root.join(rel)) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let Some(name) = v["name"].as_str().filter(|n| !n.is_empty()) else {
            continue;
        };
        let author = v["author"]["name"]
            .as_str()
            .or_else(|| v["author"].as_str())
            .map(str::to_string);
        let description = v["description"].as_str().map(|d| {
            let d = d.trim();
            if d.chars().count() > 240 {
                format!("{}…", d.chars().take(240).collect::<String>())
            } else {
                d.to_string()
            }
        });
        return (name.to_string(), description, author);
    }
    let name = source
        .subpath
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(&source.repo)
        .to_string();
    (name, None, Some(source.owner.clone()))
}

fn staging_root(data_dir: &Path) -> PathBuf {
    packs_root(data_dir).join(STAGING_DIR)
}

fn staging_dir(data_dir: &Path, staging: &str) -> AppResult<PathBuf> {
    if staging.is_empty() || !staging.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err(AppError::Other("unknown pack preview".into()));
    }
    let dir = staging_root(data_dir).join(staging);
    if !dir.is_dir() {
        return Err(AppError::Other(
            "that preview has expired; look up the pack again".into(),
        ));
    }
    Ok(dir)
}

/// Removes previews older than a day.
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
            .is_some_and(|age| age > Duration::from_secs(24 * 3600));
        if old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Stages a downloaded tarball and lists what it holds. `existing` is every
/// skill found now, for name clashes.
pub fn stage(
    data_dir: &Path,
    source: &PackSource,
    git_ref: &str,
    sha: &str,
    tar_gz: &[u8],
    existing: &[skills::Skill],
) -> AppResult<PackPreview> {
    sweep_staging(data_dir);
    let staging = uuid::Uuid::new_v4().to_string();
    let dir = staging_root(data_dir).join(&staging);
    let files = dir.join("files");
    std::fs::create_dir_all(&files).map_err(|e| AppError::Other(e.to_string()))?;
    let result = (|| {
        let skipped = extract(tar_gz, &source.subpath, &files)?;
        let (mut candidates, agents) = find_candidates(&files);
        if candidates.is_empty() {
            return Err(AppError::Other(format!(
                "{} has no skills: no folder with a SKILL.md and no commands/*.md.",
                source.url()
            )));
        }
        let id = source.id();
        let installed = read_manifest(&pack_dir(data_dir, &id));
        for c in &mut candidates {
            if let Some(m) = &installed {
                c.installed = m.skills.contains(&c.name);
                c.new = !c.installed && !m.available.contains(&c.name);
                // An update keeps what the person picked last time, and offers new ones.
                c.selected = c.installed || c.new;
            }
            if let Some(other) = existing
                .iter()
                .find(|s| s.name == c.name && s.pack.as_deref() != Some(id.as_str()))
            {
                c.conflict = Some(match other.source.as_str() {
                    "workspace" => format!(
                        "A project skill named /{} wins in chats that use that folder.",
                        c.name
                    ),
                    "library" => {
                        format!("Your library skill /{} wins; this one won't load.", c.name)
                    }
                    _ => format!(
                        "/{} is also in the {} pack, which was installed first and wins.",
                        c.name,
                        other.pack.as_deref().unwrap_or("other")
                    ),
                });
            }
            if c.conflict.is_some() && !c.installed {
                c.selected = false;
            }
        }
        let (name, description, author) = pack_info(&files, source);
        let preview = PackPreview {
            staging: staging.clone(),
            id,
            name,
            description,
            author,
            url: source.url(),
            source: source.clone(),
            git_ref: git_ref.to_string(),
            sha: sha.to_string(),
            skills: candidates,
            skipped,
            agents,
            update_of: installed.map(|m| m.sha),
        };
        std::fs::write(
            dir.join(PREVIEW),
            serde_json::to_string_pretty(&preview).unwrap_or_default(),
        )
        .map_err(|e| AppError::Other(e.to_string()))?;
        Ok(preview)
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    result
}

/// Downloads a pack and stages it for the person to look over.
pub async fn preview(
    http: &reqwest::Client,
    data_dir: &Path,
    input: &str,
    existing: &[skills::Skill],
) -> AppResult<PackPreview> {
    let source = parse_source(input)?;
    let (git_ref, sha) = resolve(http, &source).await?;
    let bytes = download(http, &source, &sha).await?;
    stage(data_dir, &source, &git_ref, &sha, &bytes, existing)
}

/// One staged file's text, so the person can read a skill before installing.
pub fn read_staged(data_dir: &Path, staging: &str, rel: &str) -> AppResult<String> {
    let root = staging_dir(data_dir, staging)?.join("files");
    let rel = rel.replace('\\', "/");
    if rel.split('/').any(|p| p == ".." || p.is_empty()) || rel.starts_with('/') {
        return Err(AppError::Other("not a file in the pack".into()));
    }
    let path = root.join(&rel);
    let real = path
        .canonicalize()
        .map_err(|_| AppError::Other(format!("`{rel}` isn't in the pack")))?;
    let real_root = root
        .canonicalize()
        .map_err(|e| AppError::Other(e.to_string()))?;
    if !real.starts_with(&real_root) || !real.is_file() {
        return Err(AppError::Other(format!("`{rel}` isn't in the pack")));
    }
    std::fs::read_to_string(&real).map_err(|e| AppError::Other(e.to_string()))
}

pub fn discard(data_dir: &Path, staging: &str) -> AppResult<()> {
    if let Ok(dir) = staging_dir(data_dir, staging) {
        let _ = std::fs::remove_dir_all(dir);
    }
    Ok(())
}

fn copy_tree(from: &Path, to: &Path, files: &[String]) -> AppResult<()> {
    std::fs::create_dir_all(to).map_err(|e| AppError::Other(e.to_string()))?;
    for rel in std::iter::once("SKILL.md").chain(files.iter().map(String::as_str)) {
        let src = from.join(rel);
        let dst = to.join(rel);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| AppError::Other(e.to_string()))?;
        }
        std::fs::copy(&src, &dst)
            .map_err(|e| AppError::Other(format!("could not copy {rel}: {e}")))?;
    }
    Ok(())
}

/// Installs the skills picked from a staged preview, replacing any earlier
/// version of the pack. The staged `preview.json` decides what the pack
/// holds, so only names it lists can be installed.
pub fn install(data_dir: &Path, staging: &str, picked: &[String]) -> AppResult<PackManifest> {
    let dir = staging_dir(data_dir, staging)?;
    let preview: PackPreview = serde_json::from_str(
        &std::fs::read_to_string(dir.join(PREVIEW)).map_err(|e| AppError::Other(e.to_string()))?,
    )
    .map_err(|e| AppError::Other(e.to_string()))?;
    let chosen: Vec<&Candidate> = preview
        .skills
        .iter()
        .filter(|c| picked.contains(&c.name))
        .collect();
    if chosen.is_empty() {
        return Err(AppError::Other("pick at least one skill to install".into()));
    }
    let files = dir.join("files");
    let root = packs_root(data_dir);
    let target = root.join(&preview.id);
    let fresh = root.join(format!("{STAGING_DIR}/{staging}-install"));
    let _ = std::fs::remove_dir_all(&fresh);
    std::fs::create_dir_all(&fresh).map_err(|e| AppError::Other(e.to_string()))?;
    for c in &chosen {
        let out = fresh.join(&c.name);
        if c.kind == "command" {
            let text = std::fs::read_to_string(files.join(&c.path))
                .map_err(|e| AppError::Other(e.to_string()))?;
            let (meta, body) = skills::parse(&text);
            let mut front = format!(
                "---\nname: {}\ndescription: {}\ndisable-model-invocation: true\n",
                c.name,
                c.description.replace('\n', " ")
            );
            if !meta.tools.is_empty() {
                front.push_str(&format!("allowed-tools: {}\n", meta.tools.join(", ")));
            }
            front.push_str("---\n\n");
            std::fs::create_dir_all(&out).map_err(|e| AppError::Other(e.to_string()))?;
            std::fs::write(out.join("SKILL.md"), front + body.trim() + "\n")
                .map_err(|e| AppError::Other(e.to_string()))?;
        } else {
            let from = if c.path.is_empty() {
                files.clone()
            } else {
                files.join(&c.path)
            };
            copy_tree(&from, &out, &c.files)?;
        }
    }
    let manifest = PackManifest {
        id: preview.id.clone(),
        name: preview.name.clone(),
        description: preview.description.clone(),
        author: preview.author.clone(),
        url: preview.url.clone(),
        source: preview.source.clone(),
        git_ref: preview.git_ref.clone(),
        sha: preview.sha.clone(),
        installed_at: chrono::Utc::now().to_rfc3339(),
        skills: chosen.iter().map(|c| c.name.clone()).collect(),
        available: preview.skills.iter().map(|c| c.name.clone()).collect(),
    };
    std::fs::write(
        fresh.join(MANIFEST),
        serde_json::to_string_pretty(&manifest).unwrap_or_default(),
    )
    .map_err(|e| AppError::Other(e.to_string()))?;
    if target.exists() {
        std::fs::remove_dir_all(&target).map_err(|e| AppError::Other(e.to_string()))?;
    }
    std::fs::rename(&fresh, &target).map_err(|e| AppError::Other(e.to_string()))?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(manifest)
}

fn read_manifest(dir: &Path) -> Option<PackManifest> {
    let text = std::fs::read_to_string(dir.join(MANIFEST)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Installed packs, oldest first, so the first installed wins a name clash.
pub fn list(data_dir: &Path) -> Vec<PackManifest> {
    let Ok(entries) = std::fs::read_dir(packs_root(data_dir)) else {
        return Vec::new();
    };
    let mut out: Vec<PackManifest> = entries
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| read_manifest(&e.path()))
        .collect();
    out.sort_by(|a, b| a.installed_at.cmp(&b.installed_at).then(a.id.cmp(&b.id)));
    out
}

fn installed(data_dir: &Path, id: &str) -> AppResult<PackManifest> {
    if !valid_part(id) || id.starts_with('.') {
        return Err(AppError::Other(format!("no skill pack `{id}`")));
    }
    read_manifest(&pack_dir(data_dir, id))
        .ok_or_else(|| AppError::Other(format!("no skill pack `{id}`")))
}

pub fn remove(data_dir: &Path, id: &str) -> AppResult<()> {
    installed(data_dir, id)?;
    std::fs::remove_dir_all(pack_dir(data_dir, id)).map_err(|e| AppError::Other(e.to_string()))
}

pub async fn check_update(
    http: &reqwest::Client,
    data_dir: &Path,
    id: &str,
) -> AppResult<UpdateCheck> {
    let pack = installed(data_dir, id)?;
    let mut source = pack.source.clone();
    source.git_ref = Some(pack.git_ref.clone());
    let (_, latest) = resolve(http, &source).await?;
    Ok(UpdateCheck {
        id: pack.id,
        up_to_date: latest == pack.sha,
        current: pack.sha,
        latest,
    })
}

/// Stages the newest commit of an installed pack, as a preview to install.
pub async fn preview_update(
    http: &reqwest::Client,
    data_dir: &Path,
    id: &str,
    existing: &[skills::Skill],
) -> AppResult<PackPreview> {
    let pack = installed(data_dir, id)?;
    let mut source = pack.source.clone();
    source.git_ref = Some(pack.git_ref.clone());
    let (git_ref, sha) = resolve(http, &source).await?;
    let bytes = download(http, &source, &sha).await?;
    let mut preview = stage(data_dir, &pack.source, &git_ref, &sha, &bytes, existing)?;
    preview.update_of = Some(pack.sha);
    Ok(preview)
}

// ---------------------------------------------------------------------------
// Skills written for other agents

/// What a skill asks for that this app does differently.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Compat {
    /// Short notes for Settings and the install preview.
    pub notes: Vec<String>,
    /// A note for the model, put ahead of the skill's instructions.
    pub adapt: Option<String>,
}

/// Claude Code and Cursor tool names, and what to use here.
const TOOL_MAP: &[(&str, &str)] = &[
    ("Bash", "`run_shell`"),
    ("Read", "`read_file`"),
    ("Write", "`write_file`"),
    ("Edit", "`search_replace`"),
    ("MultiEdit", "`search_replace`, once per change"),
    ("Grep", "`grep`"),
    ("Glob", "`glob`"),
    ("LS", "`list_dir`"),
    ("WebSearch", "`web_search`, when it is offered"),
];

fn mentions(body: &str, word: &str) -> bool {
    let re = regex::Regex::new(&format!(
        r"(?:`{word}`|\b{word} tool|\b{word}\(|\buse {word}\b)"
    ))
    .ok();
    re.is_some_and(|re| re.is_match(body))
}

/// Looks for what a skill written for Claude Code, Cursor or Codex expects:
/// their tool names, shell lines they run when the skill loads, and files
/// their installers put under `~/.claude`.
pub fn compat(body: &str, tools: &[String], files: &[String]) -> Compat {
    let tool_base = |t: &str| t.split('(').next().unwrap_or(t).trim().to_string();
    let listed: HashSet<String> = tools.iter().map(|t| tool_base(t)).collect();
    let uses = |name: &str| listed.contains(name) || mentions(body, name);

    let mut notes = Vec::new();
    let mut adapt = Vec::new();

    let mapped: Vec<String> = TOOL_MAP
        .iter()
        .filter(|(from, _)| uses(from))
        .map(|(from, to)| format!("`{from}` → {to}"))
        .collect();
    if !mapped.is_empty() {
        adapt.push(format!(
            "Its tool names map to yours: {}.",
            mapped.join(", ")
        ));
    }
    let ask = uses("AskUserQuestion");
    if ask {
        adapt.push(
            "Where it says to use `AskUserQuestion`, ask the question in your reply and stop, so the user can answer.".into(),
        );
    }
    let agents =
        uses("Agent") || uses("Task") || body.contains("sub-agent") || body.contains("subagent");
    if agents {
        adapt.push(
            "Where it dispatches agents or sub-agents, use `delegate` if you have it; otherwise do those steps yourself, one after another.".into(),
        );
        notes.push("Asks for subagents: turn on Subagents in Settings, or the model does those steps itself.".into());
    }
    if uses("TodoWrite") {
        adapt.push(
            "Where it says `TodoWrite`, keep a short checklist in your reply instead.".into(),
        );
    }
    if uses("WebFetch") {
        adapt.push(
            "There is no `WebFetch` here; skip steps that need it, or say what you would fetch."
                .into(),
        );
    }
    let bang = body
        .lines()
        .filter(|l| l.trim_start().starts_with("!`"))
        .count();
    if bang > 0 {
        notes.push(format!(
            "Has {bang} shell {} that Claude Code runs as the skill loads (!`…`). OpenHarness shows {} as text and doesn't run {}.",
            if bang == 1 { "line" } else { "lines" },
            if bang == 1 { "it" } else { "them" },
            if bang == 1 { "it" } else { "them" },
        ));
        adapt.push("Lines that start with !` ran a command automatically in the agent this skill was written for. Nothing ran here; skip them unless you truly need their output.".into());
    }
    let installer = body.contains("~/.claude/")
        || body.contains("$HOME/.claude/")
        || body.contains("CLAUDE_PLUGIN_ROOT")
        || body.contains("${CLAUDE_CONFIG_DIR");
    if installer {
        notes.push(
            "Expects tools its own installer puts under ~/.claude. Steps that call them will fail; the model is told to skip them.".into(),
        );
        adapt.push("Paths under ~/.claude point at files this skill's own installer would have set up. Those that are this skill's files are given below as plain relative paths: read them with `load_skill` and `file`. Anything else there was not installed: skip steps that need it and say so briefly.".into());
    }
    let has_files = !files.is_empty();
    if has_files && !installer {
        adapt.push("Relative paths it mentions, such as `references/x.md`, are files of this skill: read them with `load_skill` and `file`, not `read_file`.".into());
    }
    let scripts: Vec<&String> = files.iter().filter(|f| is_script(f)).collect();
    if !scripts.is_empty() {
        notes.push(format!(
            "Comes with {} {} ({}). OpenHarness never runs {} by itself; the model can only run one through run_shell, with your approval.",
            scripts.len(),
            if scripts.len() == 1 { "script" } else { "scripts" },
            scripts
                .iter()
                .take(3)
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
                + if scripts.len() > 3 { ", …" } else { "" },
            if scripts.len() == 1 { "it" } else { "them" },
        ));
    }
    if ask && !agents && mapped.is_empty() && bang == 0 && !installer {
        // A lone AskUserQuestion still deserves a note in Settings.
        notes.push("Uses AskUserQuestion; the model asks in its reply instead.".into());
    }
    let written_elsewhere = !mapped.is_empty() || ask || agents || bang > 0 || installer;
    let adapt = (written_elsewhere || !adapt.is_empty()).then(|| {
        let mut text = String::from("Note: ");
        if written_elsewhere {
            text.push_str("This skill was written for another coding agent. ");
        }
        text.push_str(&adapt.join(" "));
        text
    });
    Compat { notes, adapt }
}

/// Rewrites paths that point into the skill's own folder as Claude Code
/// installs it (`~/.claude/skills/<pack>/<folder>/x.md`,
/// `${CLAUDE_SKILL_DIR}/x.md`) to plain relative paths, which `load_skill`
/// reads with `file`.
pub fn localize_paths(body: &str, folder: &str) -> String {
    let mut out = body
        .replace("${CLAUDE_SKILL_DIR}/", "")
        .replace("$CLAUDE_SKILL_DIR/", "");
    if !folder.is_empty()
        && let Ok(re) = regex::Regex::new(&format!(
            r"(?:~|\$HOME|\$\{{HOME\}})/\.claude/skills/(?:[\w.-]+/)?{}/",
            regex::escape(folder)
        ))
    {
        out = re.replace_all(&out, "").into_owned();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oh-packs-{label}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A tarball shaped like GitHub's: everything under `repo-sha/`.
    fn tarball(files: &[(&str, &[u8])], links: &[(&str, &str)]) -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());
        for (path, data) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, format!("repo-abc123/{path}"), *data)
                .unwrap();
        }
        for (path, target) in links {
            let mut header = tar::Header::new_gnu();
            header.set_entry_type(tar::EntryType::Symlink);
            header.set_size(0);
            builder
                .append_link(&mut header, format!("repo-abc123/{path}"), target)
                .unwrap();
        }
        let tar = builder.into_inner().unwrap();
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(&tar).unwrap();
        gz.finish().unwrap()
    }

    fn source(subpath: &str) -> PackSource {
        PackSource {
            owner: "someone".into(),
            repo: "stack".into(),
            git_ref: None,
            subpath: subpath.into(),
        }
    }

    #[test]
    fn parses_repo_names_and_links() {
        let s = parse_source("garrytan/gstack").unwrap();
        assert_eq!((s.owner.as_str(), s.repo.as_str()), ("garrytan", "gstack"));
        assert_eq!(s.git_ref, None);
        assert_eq!(s.id(), "garrytan-gstack");
        let s = parse_source("https://github.com/cursor/plugins/tree/main/pstack/").unwrap();
        assert_eq!(s.git_ref.as_deref(), Some("main"));
        assert_eq!(s.subpath, "pstack");
        assert_eq!(s.id(), "cursor-plugins-pstack");
        assert_eq!(
            s.url(),
            "https://github.com/cursor/plugins/tree/main/pstack"
        );
        let s = parse_source("github.com/mattpocock/skills.git").unwrap();
        assert_eq!(s.repo, "skills");
        assert_eq!(s.url(), "https://github.com/mattpocock/skills");
        let s = parse_source("mattpocock/skills@v2").unwrap();
        assert_eq!(s.git_ref.as_deref(), Some("v2"));
        let s = parse_source(
            "https://github.com/mattpocock/skills/blob/main/skills/engineering/tdd/SKILL.md",
        )
        .unwrap();
        assert_eq!(s.subpath, "skills/engineering/tdd");
        assert!(parse_source("gstack").is_err());
        assert!(parse_source("https://gitlab.com/a/b").is_err());
        assert!(parse_source("a/../b").is_err());
        assert!(parse_source("owner/repo/tree/main/../../etc").is_err());
    }

    #[test]
    fn stages_skills_and_commands_and_keeps_only_text() {
        let data = temp("stage");
        let skill = b"---\nname: review\ndescription: |\n  Review a diff\n  before it lands.\nallowed-tools:\n  - Bash\n  - Read\n  - AskUserQuestion\n---\n!`~/.claude/skills/stack/bin/load`\n\nRead `~/.claude/skills/stack/review/checklist.md` first.\n" as &[u8];
        let tar = tarball(
            &[
                ("README.md", b"# a pack"),
                ("plugin.json", br#"{"name":"stack","description":"A pack","author":{"name":"Someone"}}"#),
                ("review/SKILL.md", skill),
                ("review/checklist.md", b"- tests"),
                ("review/SKILL.md.tmpl", b"template"),
                ("review/bin/check.sh", b"echo hi"),
                ("review/logo.png", b"\x89PNG\x00\x01"),
                ("tdd/SKILL.md", b"---\nname: tdd\ndescription: Red green\ndisable-model-invocation: true\n---\nWrite the test first."),
                ("test/fixtures/x/SKILL.md", b"---\nname: fixture\ndescription: no\n---\n"),
                ("node_modules/dep/SKILL.md", b"---\nname: dep\ndescription: no\n---\n"),
                ("commands/ship.md", b"---\ndescription: Ship it\n---\nShip $ARGUMENTS now."),
                ("agents/helper.md", b"an agent"),
            ],
            &[("review/link.md", "/etc/passwd")],
        );
        let preview = stage(&data, &source(""), "main", "abc123", &tar, &[]).unwrap();
        let names: Vec<&str> = preview.skills.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["review", "tdd", "ship"]);
        assert_eq!(preview.name, "stack");
        assert_eq!(preview.author.as_deref(), Some("Someone"));
        assert_eq!(preview.agents, 1);
        assert!(
            preview
                .skipped
                .iter()
                .any(|s| s.starts_with("review/logo.png"))
        );
        assert!(
            preview
                .skipped
                .iter()
                .any(|s| s.starts_with("review/link.md"))
        );

        let review = &preview.skills[0];
        assert_eq!(review.description, "Review a diff before it lands.");
        assert_eq!(review.files, vec!["bin/check.sh", "checklist.md"]);
        assert_eq!(review.scripts, vec!["bin/check.sh"]);
        assert!(review.notes.iter().any(|n| n.contains("shell line")));
        assert!(review.notes.iter().any(|n| n.contains("~/.claude")));
        assert!(review.notes.iter().any(|n| n.contains("script")));
        assert!(preview.skills[1].slash_only);
        assert_eq!(preview.skills[2].kind, "command");

        // Reading a staged file stays inside the staging folder.
        assert!(
            read_staged(&data, &preview.staging, "review/SKILL.md")
                .unwrap()
                .contains("Review")
        );
        assert!(read_staged(&data, &preview.staging, "../preview.json").is_err());
        assert!(read_staged(&data, "../../x", "README.md").is_err());

        let manifest = install(
            &data,
            &preview.staging,
            &["review".into(), "ship".into(), "not-in-pack".into()],
        )
        .unwrap();
        assert_eq!(manifest.skills, vec!["review", "ship"]);
        assert_eq!(manifest.sha, "abc123");
        let root = pack_dir(&data, "someone-stack");
        assert!(root.join("review/checklist.md").is_file());
        assert!(!root.join("review/SKILL.md.tmpl").exists());
        assert!(!root.join("tdd").exists());
        let ship = std::fs::read_to_string(root.join("ship/SKILL.md")).unwrap();
        assert!(ship.contains("disable-model-invocation: true"));
        assert!(ship.contains("Ship $ARGUMENTS now."));
        // The staging folder is gone once installed.
        assert!(staging_dir(&data, &preview.staging).is_err());

        // Installed pack skills are found, start manual, and the slash
        // command fills in $ARGUMENTS.
        let conn = crate::db::open_in_memory().unwrap();
        let found = skills::discover(&conn, &data, None).unwrap();
        let review = found.iter().find(|s| s.name == "review").unwrap();
        assert_eq!(review.source, "pack");
        assert_eq!(review.pack.as_deref(), Some("someone-stack"));
        assert_eq!(review.invocation, skills::MANUAL);
        let text = skills::render(review);
        assert!(text.contains("This skill was written for another coding agent"));
        assert!(text.contains("`Bash` → `run_shell`"));
        assert!(text.contains("Read `checklist.md` first."), "{text}");
        let ship = found.iter().find(|s| s.name == "ship").unwrap();
        assert!(skills::invoked(ship, "v1.2").contains("Ship v1.2 now."));
        assert!(skills::catalog_note(&found).is_none());
        skills::set_invocation(&conn, "review", skills::AUTO).unwrap();
        let found = skills::discover(&conn, &data, None).unwrap();
        let note = skills::catalog_note(&found).unwrap();
        assert!(note.contains("`review`") && !note.contains("`ship`"));

        assert_eq!(list(&data).len(), 1);
        remove(&data, "someone-stack").unwrap();
        assert!(list(&data).is_empty());
        assert!(remove(&data, "../x").is_err());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_root_skill_keeps_only_its_own_files_and_updates_flag_new_skills() {
        let data = temp("root");
        let tar = tarball(
            &[
                (
                    "SKILL.md",
                    b"---\nname: stack\ndescription: The whole pack\n---\nbody",
                ),
                ("ETHOS.md", b"ethos"),
                (
                    "review/SKILL.md",
                    b"---\nname: review\ndescription: r\n---\nbody",
                ),
                ("review/notes.md", b"n"),
            ],
            &[],
        );
        let preview = stage(&data, &source(""), "main", "aaa111", &tar, &[]).unwrap();
        let root = preview.skills.iter().find(|c| c.name == "stack").unwrap();
        assert_eq!(root.path, "");
        assert_eq!(root.files, vec!["ETHOS.md"]);
        install(&data, &preview.staging, &["review".into()]).unwrap();

        // `stack` was left out on purpose, so the update leaves it unticked.
        let tar = tarball(
            &[
                (
                    "review/SKILL.md",
                    b"---\nname: review\ndescription: r2\n---\nbody",
                ),
                ("qa/SKILL.md", b"---\nname: qa\ndescription: q\n---\nbody"),
                (
                    "stack/SKILL.md",
                    b"---\nname: stack\ndescription: s\n---\nbody",
                ),
            ],
            &[],
        );
        let update = stage(&data, &source(""), "main", "bbb222", &tar, &[]).unwrap();
        assert_eq!(update.update_of.as_deref(), Some("aaa111"));
        let review = update.skills.iter().find(|c| c.name == "review").unwrap();
        assert!(review.installed && !review.new && review.selected);
        let qa = update.skills.iter().find(|c| c.name == "qa").unwrap();
        assert!(qa.new && qa.selected);
        let stack = update.skills.iter().find(|c| c.name == "stack").unwrap();
        assert!(!stack.new && !stack.selected);
        install(&data, &update.staging, &["review".into(), "qa".into()]).unwrap();
        assert_eq!(list(&data)[0].sha, "bbb222");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn subpath_limits_the_pack_and_clashes_are_named() {
        let data = temp("sub");
        let tar = tarball(
            &[
                (
                    "other/x/SKILL.md",
                    b"---\nname: other\ndescription: o\n---\n",
                ),
                (
                    "pstack/skills/tdd/SKILL.md",
                    b"---\nname: tdd\ndescription: t\n---\n",
                ),
            ],
            &[],
        );
        let existing = vec![skills::Skill {
            name: "tdd".into(),
            description: String::new(),
            source: "library".into(),
            dir: String::new(),
            files: Vec::new(),
            enabled: true,
            invocation: skills::AUTO.into(),
            pack: None,
            plugin: None,
            notes: Vec::new(),
            body: String::new(),
            tools: Vec::new(),
            manual_by_author: false,
        }];
        let preview = stage(&data, &source("pstack"), "main", "ccc", &tar, &existing).unwrap();
        assert_eq!(preview.id, "someone-stack-pstack");
        assert_eq!(preview.skills.len(), 1);
        assert!(
            preview.skills[0]
                .conflict
                .as_deref()
                .unwrap()
                .contains("library")
        );
        assert!(stage(&data, &source("missing"), "main", "ccc", &tar, &[]).is_err());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn compat_maps_tools_only_for_skills_written_elsewhere() {
        let plain = compat("Write release notes. Group by area.", &[], &[]);
        assert!(plain.notes.is_empty());
        assert!(plain.adapt.is_none());
        let cc = compat(
            "Use the Bash tool. Then call `AskUserQuestion`. Dispatch a sub-agent.",
            &["Bash(git diff:*)".into()],
            &[],
        );
        let adapt = cc.adapt.unwrap();
        assert!(adapt.contains("`Bash` → `run_shell`"));
        assert!(adapt.contains("ask the question in your reply"));
        assert!(adapt.contains("`delegate`"));
        assert!(cc.notes.iter().any(|n| n.contains("subagents")));
        assert_eq!(
            localize_paths(
                "Read ~/.claude/skills/gstack/review/sections/a.md and ${CLAUDE_SKILL_DIR}/b.md, not ~/.claude/skills/gstack/bin/x",
                "review"
            ),
            "Read sections/a.md and b.md, not ~/.claude/skills/gstack/bin/x"
        );
    }
}
