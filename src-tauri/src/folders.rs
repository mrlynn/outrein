//! Folders a chat may use besides its own folder, like Claude Code's `--add-dir`.
//!
//! A chat works in one folder (its workspace, or its scratch folder). The file
//! tools refuse paths outside it, and on macOS the Seatbelt profile around
//! `run_shell` lets a command write only there and in the temp folders. This
//! module widens that on purpose, one folder at a time:
//!
//! - **Chat folders** are kept per chat (table `chat_folders`, migration v22).
//! - **Always-allowed folders** are kept in the `allowed_dirs` setting (JSON).
//! - When a file tool names a path outside every allowed folder, or a sandboxed
//!   command is denied a write, the agent loop asks the person: allow once, for
//!   this chat, always, or deny. Goal mode and unattended runs never ask.
//!
//! Some places can never be granted ([`refusal`]): the whole disk, the home
//! folder itself and its parents, system folders, credential and shell startup
//! files, `~/Library`, and the app's own data folder. The Seatbelt profile also
//! denies writes to the most sensitive of them ([`seatbelt_denies`]), even when
//! the chat's own folder contains them.
//!
//! This governs writes while the shell sandbox is on, and every path the file
//! tools take. It does not limit what a shell command reads, and with the
//! sandbox off a command can do anything the user can.

use std::path::{Component, Path, PathBuf};

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::db;
use crate::error::{AppError, AppResult};

/// Setting key: JSON array of folders every chat may use.
pub const ALLOWED_DIRS_KEY: &str = "allowed_dirs";

/// The file tools whose `path` argument can name a folder outside the chat's.
pub const PATH_TOOLS: &[&str] = &[
    "list_dir",
    "glob",
    "grep",
    "read_file",
    "write_file",
    "search_replace",
];

/// Folders under the home folder that are never granted.
const HOME_SENSITIVE: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".aws",
    ".azure",
    ".kube",
    ".docker",
    ".config",
    ".netrc",
    ".npmrc",
    ".pypirc",
    ".git-credentials",
    ".gitconfig",
    ".local/bin",
    ".cargo/bin",
    "Library",
    ".zshrc",
    ".zprofile",
    ".zshenv",
    ".zlogin",
    ".bashrc",
    ".bash_profile",
    ".profile",
];

/// System folders that are never granted.
const SYSTEM_ROOTS: &[&str] = &[
    "/System",
    "/usr",
    "/bin",
    "/sbin",
    "/etc",
    "/var",
    "/private",
    "/Library",
    "/Applications",
    "/opt",
    "/dev",
    "/cores",
    "/boot",
    "/proc",
    "/sys",
    "/root",
];

/// The user's home folder.
pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

/// Expands a leading `~`, `$HOME` or `${HOME}`.
pub fn expand(raw: &str, home: &Path) -> PathBuf {
    let raw = raw.trim();
    for prefix in ["${HOME}", "$HOME", "~"] {
        if let Some(rest) = raw.strip_prefix(prefix)
            && (rest.is_empty() || rest.starts_with('/'))
        {
            return home.join(rest.trim_start_matches('/'));
        }
    }
    PathBuf::from(raw)
}

/// Whether a tool path names a place by itself (absolute or from home)
/// rather than relative to the chat's folder.
pub fn is_rooted(raw: &str) -> bool {
    let raw = raw.trim();
    raw.starts_with('/')
        || raw == "~"
        || raw.starts_with("~/")
        || raw.starts_with("$HOME")
        || raw.starts_with("${HOME}")
}

/// Removes `.` and `..` without touching the disk, then resolves symlinks in
/// the deepest part that exists, so a path that is about to be created can be
/// compared with folders that already exist.
pub fn normalize(path: &Path) -> PathBuf {
    let mut lexical = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                lexical.pop();
            }
            Component::CurDir => {}
            other => lexical.push(other),
        }
    }
    let mut existing = lexical.clone();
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
    let mut real = existing.canonicalize().unwrap_or(existing);
    for part in rest.into_iter().rev() {
        real.push(part);
    }
    real
}

/// Both spellings of a folder: as given and with symlinks resolved
/// (`/tmp` is `/private/tmp` on macOS).
fn spellings(p: &Path) -> Vec<PathBuf> {
    let mut out = vec![p.to_path_buf()];
    let n = normalize(p);
    if n != p {
        out.push(n);
    }
    out
}

fn overlaps(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

/// The places the rules are measured against.
#[derive(Debug, Clone)]
pub struct Places {
    pub home: PathBuf,
    pub data_dir: PathBuf,
    /// Temp folders, which every sandboxed command may already write.
    pub temps: Vec<PathBuf>,
}

impl Places {
    pub fn current(data_dir: &Path) -> Self {
        let mut temps = vec![PathBuf::from("/tmp"), PathBuf::from("/private/tmp")];
        temps.push(std::env::temp_dir());
        if let Some(t) = std::env::var_os("TMPDIR") {
            temps.push(PathBuf::from(t));
        }
        Self {
            home: home(),
            data_dir: data_dir.to_path_buf(),
            temps,
        }
    }

    fn is_temp(&self, path: &Path) -> bool {
        self.temps
            .iter()
            .flat_map(|t| spellings(t))
            .any(|t| path.starts_with(&t))
    }
}

/// Why `path` can never be granted, or `None` if it can be.
pub fn refusal(path: &Path, places: &Places) -> Option<String> {
    let (home, data_dir) = (&places.home, &places.data_dir);
    let path = normalize(path);
    if !path.is_absolute() {
        return Some("it is not an absolute path".into());
    }
    if path.parent().is_none() {
        return Some("that is the whole disk".into());
    }
    if places.is_temp(&path) {
        return None;
    }
    for h in spellings(home) {
        if h.starts_with(&path) {
            return Some("that would open your whole home folder".into());
        }
        // A folder that merely holds one of these (such as `~/.local`, which
        // holds `~/.local/bin`) can be allowed: the sandbox and the file
        // tools still keep the sensitive part closed.
        for s in HOME_SENSITIVE {
            if path.starts_with(h.join(s)) {
                return Some(format!(
                    "`~/{s}` holds credentials, settings or startup files"
                ));
            }
        }
        if let Some(users) = h.parent()
            && users.parent().is_some()
            && path.starts_with(users)
            && !path.starts_with(&h)
        {
            return Some("it is in another user's home folder".into());
        }
    }
    for d in spellings(data_dir) {
        if overlaps(&path, &d) {
            return Some("it holds OpenHarness's own data and settings".into());
        }
    }
    // A home folder may sit under a system folder (root's is `/root`).
    if spellings(home).iter().any(|h| path.starts_with(h)) {
        return None;
    }
    for root in SYSTEM_ROOTS {
        if path.starts_with(root) {
            return Some(format!("`{root}` is a system folder"));
        }
    }
    None
}

/// Caches that package managers and build tools write while they install or
/// build: npm, pnpm, Yarn, Bun, Cargo's registry, pip, uv, Go and the like.
/// Sandboxed commands may write them, so `npm ci` or `cargo build` works in a
/// goal's worktree. None holds credentials or startup files; `~/.npmrc`,
/// `~/.cargo/bin` and `~/.cargo/config.toml` stay closed.
pub fn package_caches(home: &Path) -> Vec<PathBuf> {
    [
        ".npm",
        ".node-gyp",
        ".cache",
        ".pnpm-store",
        ".yarn/berry/cache",
        ".bun/install/cache",
        ".cargo/registry",
        ".cargo/git",
        "go/pkg/mod",
        ".gradle/caches",
        ".m2/repository",
        "Library/pnpm",
        "Library/Caches/pnpm",
        "Library/Caches/Yarn",
        "Library/Caches/node-gyp",
        "Library/Caches/ms-playwright",
        "Library/Caches/Cypress",
        "Library/Caches/pip",
        "Library/Caches/pypoetry",
        "Library/Caches/go-build",
        "Library/Caches/deno",
        "Library/Caches/typescript",
    ]
    .iter()
    .map(|d| home.join(d))
    .collect()
}

static APP_DATA_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Records the app's data folder, which sits in `~/Library` on macOS.
pub fn set_app_data_dir(dir: &Path) {
    let _ = APP_DATA_DIR.set(dir.to_path_buf());
}

/// The app's data folder, once the app or the headless runner has opened it.
// Only the secrets.json fallback (off macOS, outside tests) reads it.
#[cfg_attr(any(test, target_os = "macos"), allow(dead_code))]
pub fn app_data_dir() -> Option<PathBuf> {
    APP_DATA_DIR.get().cloned()
}

/// Folders inside the app's data folder that commands may write when they are
/// a chat's workspace: goal worktrees and scratch folders. They sit under
/// `~/Library`, which the profile otherwise denies.
pub fn app_workspace_roots() -> Vec<PathBuf> {
    match APP_DATA_DIR.get() {
        Some(d) => ["worktrees", "scratch"].iter().map(|s| d.join(s)).collect(),
        None => Vec::new(),
    }
}

/// Whether `path` is inside one of `roots`, under either spelling of each.
pub fn inside_any(path: &Path, roots: &[PathBuf]) -> bool {
    let path = normalize(path);
    let canon = path.canonicalize().ok();
    roots
        .iter()
        .flat_map(|r| {
            let mut all = spellings(r);
            all.extend(r.canonicalize().ok());
            all
        })
        .any(|r| path.starts_with(&r) || canon.as_ref().is_some_and(|c| c.starts_with(&r)))
}

/// Paths the Seatbelt profile denies writes to, even inside an allowed folder
/// (`~/.local` may be allowed, `~/.local/bin` never). `subpath` matches a file too.
pub fn seatbelt_denies(home: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for h in spellings(home) {
        for d in HOME_SENSITIVE
            .iter()
            .chain(["Library/Keychains", "Library/LaunchAgents"].iter())
        {
            out.push(h.join(d).to_string_lossy().into_owned());
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Why a file tool may not touch `target` even inside an allowed folder:
/// it is one of the sensitive places under the home folder.
pub fn protected_target(target: &Path, places: &Places) -> Option<String> {
    let target = normalize(target);
    for h in spellings(&places.home) {
        for s in HOME_SENSITIVE {
            if target.starts_with(h.join(s)) {
                return Some(format!(
                    "`~/{s}` holds credentials, settings or startup files"
                ));
            }
        }
    }
    None
}

/// Whether a name looks like a file rather than a folder: a short extension
/// of letters and digits, as in `node.tar.gz` but not `node-v22.14.0-darwin-arm64`.
fn looks_like_file_name(name: &str) -> bool {
    match name.rsplit_once('.') {
        Some((stem, ext)) => {
            !stem.is_empty()
                && (1..=6).contains(&ext.len())
                && ext.chars().all(|c| c.is_ascii_alphanumeric())
                && ext.chars().any(|c| c.is_ascii_alphabetic())
        }
        None => false,
    }
}

/// `~/code` for a folder in the home folder, the full path otherwise.
pub fn display(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.to_string_lossy()),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

/// Whether `path` is inside one of `roots`.
pub fn within(roots: &[PathBuf], path: &Path) -> bool {
    let path = normalize(path);
    roots
        .iter()
        .flat_map(|r| spellings(r))
        .any(|r| path.starts_with(&r))
}

/// The folder to grant for a target path: an existing folder itself; for a
/// file, its folder; and for a path that does not exist yet, the first missing
/// folder on the way to it, so `mkdir -p ~/code/game/src` grants `~/code/game`.
pub fn folder_for(target: &Path) -> PathBuf {
    let target = normalize(target);
    if target.is_dir() {
        return target;
    }
    let looks_like_file = target.is_file()
        || (!target.exists()
            && target
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(looks_like_file_name));
    let mut dir = if looks_like_file {
        target.parent().map(Path::to_path_buf).unwrap_or(target)
    } else {
        target
    };
    while let Some(parent) = dir.parent() {
        if parent.exists() {
            break;
        }
        dir = parent.to_path_buf();
    }
    dir
}

/// A folder a tool call wants, and what to tell the person about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderAsk {
    /// The first folder, absolute.
    pub path: String,
    /// Every folder this ask opens, absolute. A shell command can need several.
    pub paths: Vec<String>,
    /// The folders as the person reads them, such as `~/code/breakout`.
    pub display: String,
    /// `write` when the sandbox blocked a write, `use` for a file tool's path.
    pub reason: String,
}

/// For a file tool's `path`: the folder to ask for when the path is outside
/// the chat's folder and every allowed folder. `Err` when it can never be granted.
pub fn tool_path_ask(
    raw: &str,
    workspace: &Path,
    extra: &[PathBuf],
    places: &Places,
) -> Option<Result<FolderAsk, String>> {
    let home = &places.home;
    let expanded = expand(raw, home);
    let target = if expanded.is_absolute() {
        expanded
    } else {
        workspace.join(expanded)
    };
    let target = normalize(&target);
    if within(std::slice::from_ref(&workspace.to_path_buf()), &target) {
        return None;
    }
    if let Some(why) = protected_target(&target, places) {
        return Some(Err(format!(
            "`{}` can't be opened from a chat: {why}.",
            display(&target, home)
        )));
    }
    if within(extra, &target) {
        return None;
    }
    let folder = folder_for(&target);
    let shown = display(&folder, home);
    Some(match refusal(&folder, places) {
        Some(why) => Err(format!("`{shown}` can't be opened from a chat: {why}.")),
        None => Ok(FolderAsk {
            path: folder.to_string_lossy().into_owned(),
            paths: vec![folder.to_string_lossy().into_owned()],
            display: shown,
            reason: "use".into(),
        }),
    })
}

/// Whether a command's output looks like a Seatbelt write denial.
pub fn sandbox_denied(output: &str) -> bool {
    output.contains("Operation not permitted")
}

/// The folders a shell command whose write was denied may need: every token
/// that starts at `/`, `~` or `$HOME`, or climbs out with `..`, and lands
/// outside the chat's folder, the allowed folders and the temp folders.
/// Nested folders collapse into the outer one, so one ask covers the whole
/// command. Returns the ask, if any folder can be granted, and the reasons
/// any were refused.
pub fn shell_candidates(
    command: &str,
    workspace: &Path,
    extra: &[PathBuf],
    places: &Places,
) -> (Option<FolderAsk>, Vec<String>) {
    let (folders, refused) = shell_folders(command, workspace, extra, places);
    if folders.is_empty() {
        return (None, refused);
    }
    let paths: Vec<String> = folders
        .iter()
        .map(|f| f.to_string_lossy().into_owned())
        .collect();
    let shown = folders
        .iter()
        .map(|f| display(f, &places.home))
        .collect::<Vec<_>>()
        .join(", ");
    (
        Some(FolderAsk {
            path: paths[0].clone(),
            paths,
            display: shown,
            reason: "write".into(),
        }),
        refused,
    )
}

fn shell_folders(
    command: &str,
    workspace: &Path,
    extra: &[PathBuf],
    places: &Places,
) -> (Vec<PathBuf>, Vec<String>) {
    let home = &places.home;
    let mut asks: Vec<PathBuf> = Vec::new();
    let mut refused = Vec::new();
    let separators = |c: char| c.is_whitespace() || ";&|<>()`".contains(c);
    for raw in command.split(separators) {
        let token = raw.trim_matches(|c| c == '"' || c == '\'' || c == ',');
        // `--out=/x` and `DEST=~/x` name a path after the `=`.
        let token = token.rsplit_once('=').map_or(token, |(_, v)| v);
        let token = token.trim_matches(|c| c == '"' || c == '\'');
        if token.is_empty() || token.starts_with("/dev/") || token.contains("://") {
            continue;
        }
        let candidate = if is_rooted(token) {
            expand(token, home)
        } else if token.split('/').any(|part| part == "..") {
            workspace.join(token)
        } else {
            continue;
        };
        let candidate = normalize(&candidate);
        if places.is_temp(&candidate)
            || within(std::slice::from_ref(&workspace.to_path_buf()), &candidate)
            || within(extra, &candidate)
        {
            continue;
        }
        let folder = folder_for(&candidate);
        let shown = display(&folder, home);
        match refusal(&folder, places) {
            Some(why) => refused.push(format!("`{shown}`: {why}")),
            None => {
                if !asks.contains(&folder) {
                    asks.push(folder);
                }
            }
        }
    }
    // Keep only the outermost folders: `~/.local` covers `~/.local/node`.
    let all = asks.clone();
    asks.retain(|a| !all.iter().any(|b| b != a && a.starts_with(b)));
    refused.sort();
    refused.dedup();
    (asks, refused)
}

/// One allowed folder, for the UI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FolderView {
    pub path: String,
    pub display: String,
    /// `chat` for this chat only, `always` for every chat.
    pub scope: String,
    /// False when the folder is gone from disk.
    pub exists: bool,
}

fn view(path: &str, scope: &str, home: &Path) -> FolderView {
    FolderView {
        path: path.to_string(),
        display: display(Path::new(path), home),
        scope: scope.into(),
        exists: Path::new(path).is_dir(),
    }
}

/// Checks a folder someone asked to allow, and returns it absolute.
pub fn checked(raw: &str, places: &Places) -> AppResult<PathBuf> {
    let p = normalize(&expand(raw, &places.home));
    if !p.is_absolute() {
        return Err(AppError::Other(format!("`{raw}` is not an absolute path.")));
    }
    if let Some(why) = refusal(&p, places) {
        return Err(AppError::Other(format!(
            "`{}` can't be allowed: {why}.",
            display(&p, &places.home)
        )));
    }
    Ok(p)
}

pub fn list_always(conn: &Connection) -> AppResult<Vec<String>> {
    Ok(db::get_setting(conn, ALLOWED_DIRS_KEY)?
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or_default())
}

fn save_always(conn: &Connection, dirs: &[String]) -> AppResult<()> {
    db::set_setting(
        conn,
        ALLOWED_DIRS_KEY,
        &serde_json::to_string(dirs).map_err(|e| AppError::Other(e.to_string()))?,
    )
}

pub fn add_always(conn: &Connection, path: &Path) -> AppResult<()> {
    let mut dirs = list_always(conn)?;
    let s = path.to_string_lossy().into_owned();
    if !dirs.contains(&s) {
        dirs.push(s);
        save_always(conn, &dirs)?;
    }
    Ok(())
}

pub fn remove_always(conn: &Connection, path: &str) -> AppResult<()> {
    let mut dirs = list_always(conn)?;
    dirs.retain(|d| d != path);
    save_always(conn, &dirs)
}

pub fn list_chat(conn: &Connection, conv: &str) -> AppResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT path FROM chat_folders WHERE conversation_id = ?1 ORDER BY created_at, path",
    )?;
    let rows = stmt.query_map(params![conv], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn add_chat(conn: &Connection, conv: &str, path: &Path) -> AppResult<()> {
    conn.execute(
        "INSERT OR IGNORE INTO chat_folders (conversation_id, path, created_at) VALUES (?1, ?2, ?3)",
        params![
            conv,
            path.to_string_lossy().into_owned(),
            chrono::Utc::now().to_rfc3339()
        ],
    )?;
    Ok(())
}

pub fn remove_chat(conn: &Connection, conv: &str, path: &str) -> AppResult<()> {
    conn.execute(
        "DELETE FROM chat_folders WHERE conversation_id = ?1 AND path = ?2",
        params![conv, path],
    )?;
    Ok(())
}

/// The chat's folders, then the always-allowed ones, for the UI.
pub fn views(conn: &Connection, conv: Option<&str>) -> AppResult<Vec<FolderView>> {
    let home = home();
    let mut out: Vec<FolderView> = match conv {
        Some(c) => list_chat(conn, c)?
            .iter()
            .map(|p| view(p, "chat", &home))
            .collect(),
        None => Vec::new(),
    };
    for p in list_always(conn)? {
        if !out.iter().any(|v| v.path == p) {
            out.push(view(&p, "always", &home));
        }
    }
    Ok(out)
}

/// Every folder this chat may use besides its own, skipping any that a
/// tightened rule would now refuse.
pub fn effective(conn: &Connection, conv: &str, data_dir: &Path) -> AppResult<Vec<PathBuf>> {
    let places = Places::current(data_dir);
    let mut out: Vec<PathBuf> = Vec::new();
    for p in list_chat(conn, conv)?.into_iter().chain(list_always(conn)?) {
        let p = PathBuf::from(p);
        if refusal(&p, &places).is_none() && !out.contains(&p) {
            out.push(p);
        }
    }
    Ok(out)
}

/// The system prompt's sentences about other folders.
pub fn prompt_note(extra: &[PathBuf], asking: bool) -> String {
    let home = home();
    let mut note = String::new();
    if !extra.is_empty() {
        let list = extra
            .iter()
            .map(|p| format!("`{}`", display(p, &home)))
            .collect::<Vec<_>>()
            .join(", ");
        note.push_str(&format!(
            "You may also read and write in these folders: {list}. Use an absolute or `~/` path for them in tool calls and shell commands."
        ));
    }
    if asking {
        if !note.is_empty() {
            note.push(' ');
        }
        note.push_str(
            "If the user asks for work in another folder, go ahead and use its absolute or `~/` path: the app asks the user whether to allow that folder, and if they do, your call goes through. Don't tell the user you can't reach it before trying.",
        );
    }
    note
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("oh-folders-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d.canonicalize().unwrap()
    }

    /// A home folder on disk, with no temp folders counted as always allowed.
    fn places() -> Places {
        let root = tmp();
        let home = root.join("Users/tester");
        std::fs::create_dir_all(home.join("code")).unwrap();
        std::fs::create_dir_all(root.join("Users/other/code")).unwrap();
        Places {
            data_dir: home.join("Library/Application Support/openharness"),
            home,
            temps: Vec::new(),
        }
    }

    #[test]
    fn expands_home_forms() {
        let h = PathBuf::from("/Users/tester");
        assert_eq!(expand("~", &h), h);
        assert_eq!(expand("~/code/x", &h), h.join("code/x"));
        assert_eq!(expand("$HOME/code", &h), h.join("code"));
        assert_eq!(expand("${HOME}/code", &h), h.join("code"));
        assert_eq!(expand("~other/x", &h), PathBuf::from("~other/x"));
        assert!(is_rooted("~/x") && is_rooted("/x") && !is_rooted("x/~"));
    }

    #[test]
    fn refuses_the_dangerous_places_and_allows_project_folders() {
        let pl = places();
        let h = pl.home.clone();
        let refused = |p: PathBuf| refusal(&p, &pl);
        assert!(refused("/".into()).is_some());
        assert!(refused(h.parent().unwrap().to_path_buf()).is_some());
        assert!(refused(h.clone()).is_some());
        assert!(refused(h.join(".ssh")).is_some());
        assert!(refused(h.join(".ssh/keys")).is_some());
        assert!(refused(h.join(".zshrc")).is_some());
        assert!(refused(h.join("Library/Preferences")).is_some());
        assert!(
            refused(h.join(".local")).is_none(),
            "the sandbox keeps .local/bin closed"
        );
        assert!(refused(h.join(".local/bin")).is_some());
        assert!(refused(h.parent().unwrap().join("other/code")).is_some());
        assert!(refused("/System/Library".into()).is_some());
        assert!(refused("/usr/local/bin".into()).is_some());
        assert!(refused("/etc".into()).is_some());
        assert!(refused(h.join("code")).is_none());
        assert!(refused(h.join("code/breakout")).is_none());
        assert!(refused("/Volumes/Work/site".into()).is_none());
        let elsewhere = Places {
            data_dir: PathBuf::from("/srv/oh-data"),
            ..pl.clone()
        };
        assert!(refusal(Path::new("/srv/oh-data/scratch/x"), &elsewhere).is_some());
        assert!(refusal(Path::new("/srv"), &elsewhere).is_some());
        // Temp folders are always fine.
        let with_temp = Places {
            temps: vec![h.join("tmp")],
            ..pl.clone()
        };
        assert!(refusal(&h.join("tmp/x"), &with_temp).is_none());
    }

    #[test]
    fn grants_the_first_missing_folder_for_a_new_path() {
        let base = tmp();
        assert_eq!(folder_for(&base.join("game/src/assets")), base.join("game"));
        assert_eq!(folder_for(&base.join("game/index.html")), base.join("game"));
        assert_eq!(folder_for(&base.join("notes.md")), base);
        std::fs::create_dir_all(base.join("existing")).unwrap();
        assert_eq!(folder_for(&base.join("existing")), base.join("existing"));
        std::fs::write(base.join("existing/a.txt"), "x").unwrap();
        assert_eq!(
            folder_for(&base.join("existing/a.txt")),
            base.join("existing")
        );
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn finds_the_folder_a_blocked_command_wanted() {
        let pl = places();
        let h = pl.home.clone();
        let ws = pl.data_dir.join("scratch/c1");
        std::fs::create_dir_all(&ws).unwrap();
        let (ask, refused) = shell_candidates("mkdir -p ~/code/breakout", &ws, &[], &pl);
        assert!(refused.is_empty(), "{refused:?}");
        let ask = ask.unwrap();
        assert_eq!(ask.display, "~/code/breakout");
        assert_eq!(ask.paths.len(), 1);
        assert_eq!(ask.reason, "write");

        let (ask, _) = shell_candidates(
            "cd ~/code/breakout && echo hi > \"$HOME/code/breakout/a.txt\"; cp a ~/notes/x /dev/null",
            &ws,
            &[],
            &pl,
        );
        let ask = ask.unwrap();
        assert_eq!(ask.paths.len(), 2, "{ask:?}");
        assert_eq!(ask.display, "~/code/breakout, ~/notes");

        let (ask, refused) = shell_candidates("echo x >> ~/.zshrc", &ws, &[], &pl);
        assert!(ask.is_none());
        assert_eq!(refused.len(), 1);

        let extra = vec![h.join("code/breakout")];
        let (ask, _) = shell_candidates("touch ~/code/breakout/x", &ws, &extra, &pl);
        assert!(ask.is_none(), "already allowed");

        let (ask, _) = shell_candidates("curl -o out.html https://example.com/a/b", &ws, &[], &pl);
        assert!(ask.is_none());
        let (ask, _) = shell_candidates("cp a.txt ../../elsewhere/", &ws, &[], &pl);
        assert!(ask.is_none(), "lands in the data folder, which is refused");
    }

    #[test]
    fn one_ask_covers_every_folder_an_install_writes() {
        // The command from the first try on a Mac: tar extracts a versioned
        // folder into ~/.local, then mv renames it. The old rule asked only
        // for ~/.local/node, so tar was still blocked.
        let pl = places();
        let ws = pl.data_dir.join("scratch/c2");
        std::fs::create_dir_all(&ws).unwrap();
        let cmd = "curl -fsSL https://nodejs.org/dist/v22.14.0/node-v22.14.0-darwin-arm64.tar.gz -o /oh-tmp/node.tar.gz && mkdir -p ~/.local && tar -xzf /oh-tmp/node.tar.gz -C ~/.local && mv ~/.local/node-v22.14.0-darwin-arm64 ~/.local/node && ~/.local/node/bin/node --version";
        let with_temp = Places {
            // The test's home is under the real /tmp, so stand in another temp folder.
            temps: vec![PathBuf::from("/oh-tmp")],
            ..pl.clone()
        };
        let (ask, refused) = shell_candidates(cmd, &ws, &[], &with_temp);
        assert!(refused.is_empty(), "{refused:?}");
        let ask = ask.unwrap();
        assert_eq!(ask.display, "~/.local");
        assert_eq!(
            ask.paths,
            vec![pl.home.join(".local").to_string_lossy().into_owned()]
        );
        // ~/.local can be allowed, but ~/.local/bin stays closed.
        assert!(refusal(&pl.home.join(".local"), &pl).is_none());
        assert!(refusal(&pl.home.join(".local/bin"), &pl).is_some());
        assert!(protected_target(&pl.home.join(".local/bin/node"), &pl).is_some());
        assert!(protected_target(&pl.home.join(".local/node/bin/node"), &pl).is_none());
    }

    #[test]
    fn versioned_folder_names_are_folders_not_files() {
        let base = tmp();
        assert_eq!(
            folder_for(&base.join("node-v22.14.0-darwin-arm64")),
            base.join("node-v22.14.0-darwin-arm64")
        );
        assert_eq!(folder_for(&base.join("x/node.tar.gz")), base.join("x"));
        assert_eq!(folder_for(&base.join("lib.d")), base);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn a_file_tool_path_outside_asks_for_its_folder() {
        let pl = places();
        let ws = pl.home.join("code/project");
        let other = pl.home.join("code/other");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        assert!(tool_path_ask("src/a.rs", &ws, &[], &pl).is_none());
        assert!(tool_path_ask(&ws.join("a").to_string_lossy(), &ws, &[], &pl).is_none());
        let target = other.join("site/index.html");
        let ask = tool_path_ask(&target.to_string_lossy(), &ws, &[], &pl)
            .unwrap()
            .unwrap();
        assert_eq!(PathBuf::from(&ask.path), other.join("site"));
        assert_eq!(ask.display, "~/code/other/site");
        assert!(
            tool_path_ask(
                &target.to_string_lossy(),
                &ws,
                std::slice::from_ref(&other),
                &pl
            )
            .is_none()
        );
        assert!(
            tool_path_ask("~/.ssh/id_rsa", &ws, &[], &pl)
                .unwrap()
                .is_err()
        );
        assert!(
            tool_path_ask("../../../..", &ws, &[], &pl)
                .unwrap()
                .is_err()
        );
    }

    #[test]
    fn chat_and_always_folders_round_trip() {
        let conn = db::open_in_memory().unwrap();
        let c = db::create_conversation(&conn, None, None).unwrap();
        let data = PathBuf::from("/nowhere/oh-data");
        let a = home().join("code/oh-test-a");
        let b = home().join("code/oh-test-b");
        add_chat(&conn, &c.id, &a).unwrap();
        add_chat(&conn, &c.id, &a).unwrap();
        add_always(&conn, &b).unwrap();
        assert_eq!(
            effective(&conn, &c.id, &data).unwrap(),
            vec![a.clone(), b.clone()]
        );
        let v = views(&conn, Some(&c.id)).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].scope, "chat");
        assert_eq!(v[1].scope, "always");
        remove_chat(&conn, &c.id, &a.to_string_lossy()).unwrap();
        remove_always(&conn, &b.to_string_lossy()).unwrap();
        assert!(effective(&conn, &c.id, &data).unwrap().is_empty());
        // Folders go with their chat.
        add_chat(&conn, &c.id, &a).unwrap();
        db::delete_conversation(&conn, &c.id).unwrap();
        assert!(list_chat(&conn, &c.id).unwrap().is_empty());
    }

    #[test]
    fn prompt_note_lists_folders_and_invites_asking() {
        let note = prompt_note(&[home().join("code/x")], true);
        assert!(note.contains("~/code/x"));
        assert!(note.contains("asks the user"));
        assert!(prompt_note(&[], false).is_empty());
    }
}
