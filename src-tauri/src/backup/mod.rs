//! One file that holds everything Outrein keeps for a person: chats, projects,
//! memory, assistants, settings, wikis, plugins and the files chats made.
//!
//! The file is a zip. `outrein.db` is a snapshot of the database taken while
//! the app runs, `files/` is the rest of the data folder, `interface.json` is
//! what the window remembers for itself, and `outrein-backup.json` lists every
//! entry with its size and SHA-256.
//!
//! Three things stay out. Models can be downloaded again, so they are only
//! named. Saved keys are blanked (`keys.rs`). Threads' working copies belong to
//! the project's own git repository; the ones with uncommitted changes are
//! named, so nobody finds out later.
//!
//! A backup gets its final name only after [`read`] has gone through all of it
//! and opened the database inside. Restoring and starting fresh never delete
//! anything: see `switch.rs`.

mod keys;
pub mod switch;

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::db;
use crate::error::{AppError, AppResult};
use crate::rename::DB_FILE;
pub use keys::KeyGap;

const FORMAT: u32 = 1;
const MANIFEST: &str = "outrein-backup.json";
/// What the window keeps in localStorage. In the data folder it is there only
/// until the window has taken it over.
pub const INTERFACE: &str = "interface.json";
const FILES: &str = "files/";
/// A manifest is a list of files; anything bigger isn't one.
const MAX_MANIFEST: u64 = 512 * 1024 * 1024;
/// Left free on the disk after a backup or a restore.
const SPARE: u64 = 500_000_000;

/// Folders of downloaded models, inside the data folder.
pub const MODELS: &[&str] = &["llm/models", "engine", "speech", "voice"];
/// Threads' working copies. The projects' repositories know them by path.
pub const WORKING_COPIES: &str = "worktrees";

/// Top-level names that aren't backed up: models and what runs them, things
/// that only matter while something runs, keys, and what this module adds
/// itself.
const LEFT_OUT: &[&str] = &[
    "engine",
    "llm",
    "speech",
    "voice",
    WORKING_COPIES,
    "activity",
    // What other tools say they need can hold a secret (roost/notes.rs).
    "roost",
    "session-locks",
    "secrets.json",
    switch::LOCK,
    switch::REPORT,
    switch::CHECKED,
    INTERFACE,
];
/// The same, inside `ratchet/`: checkouts and builds it makes again.
const RATCHET_LEFT_OUT: &[&str] = &[
    "worktrees",
    "trees",
    "builds",
    "target",
    "run.lock",
    "run.project",
    "STOP",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub chats: u64,
    pub messages: u64,
    pub projects: u64,
    pub memories: u64,
    pub assistants: u64,
}

/// A model to download again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelNote {
    /// `backend::model`, or `images::id` and `calls::id` for the others.
    pub key: String,
    pub name: String,
    pub source: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    name: String,
    bytes: u64,
    sha256: String,
    mode: u32,
    /// Unix milliseconds.
    modified: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LinkEntry {
    path: String,
    target: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    format: u32,
    app_version: String,
    /// The database's version.
    schema: usize,
    created_at: String,
    /// Where the data folder was. Saved paths start with it.
    data_dir: String,
    counts: Counts,
    models: Vec<ModelNote>,
    keys: Vec<KeyGap>,
    unsaved_work: Vec<String>,
    /// Files that couldn't be stored, such as links out of the data folder.
    skipped: Vec<String>,
    entries: Vec<Entry>,
    links: Vec<LinkEntry>,
    empty_dirs: Vec<String>,
}

/// What a person sees about a backup.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub path: String,
    pub bytes: u64,
    pub created_at: String,
    pub app_version: String,
    pub counts: Counts,
    pub files: usize,
    pub models: Vec<ModelNote>,
    /// Names of what had a key that was left out.
    pub keys: Vec<String>,
    /// Working copies with changes that aren't committed.
    pub unsaved_work: Vec<String>,
    pub skipped: Vec<String>,
}

impl Summary {
    fn of(path: &Path, m: &Manifest) -> Self {
        Self {
            path: path.display().to_string(),
            bytes: std::fs::metadata(path).map(|f| f.len()).unwrap_or(0),
            created_at: m.created_at.clone(),
            app_version: m.app_version.clone(),
            counts: m.counts.clone(),
            files: m.entries.len(),
            models: m.models.clone(),
            keys: m.keys.iter().map(|k| k.label.clone()).collect(),
            unsaved_work: m.unsaved_work.clone(),
            skipped: m.skipped.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Copying,
    Checking,
    Restoring,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub phase: Phase,
    pub done: u64,
    pub total: u64,
}

/// How a long step says how far it is, and hears that it should stop.
pub struct Watch<'a> {
    pub cancel: &'a AtomicBool,
    pub on: &'a mut dyn FnMut(Progress),
}

impl Watch<'_> {
    fn at(&mut self, phase: Phase, done: u64, total: u64) -> AppResult<()> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err(other("Stopped. Nothing was changed."));
        }
        (self.on)(Progress { phase, done, total });
        Ok(())
    }
}

fn other(text: impl Into<String>) -> AppError {
    AppError::Other(text.into())
}

fn at_path(path: &Path) -> impl Fn(std::io::Error) -> AppError + '_ {
    move |e| other(format!("{}: {e}", path.display()))
}

/// A folder that goes away with this value.
struct Temp(PathBuf);

impl Temp {
    fn new(data_dir: &Path) -> AppResult<Self> {
        let dir = switch::saved_dir(data_dir).join(format!("tmp-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).map_err(at_path(&dir))?;
        Ok(Self(dir))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// ---------------------------------------------------------------- what goes in

/// Whether a path inside the data folder stays out of a backup.
fn left_out(rel: &Path) -> bool {
    let mut parts = rel.components().map(|c| c.as_os_str().to_string_lossy());
    let top = parts.next().unwrap_or_default().to_lowercase();
    let second = parts.next().unwrap_or_default();
    LEFT_OUT.contains(&top.as_str())
        || top.starts_with(DB_FILE)
        || top.starts_with(crate::rename::OLD_DB_FILE)
        || (top == "ratchet" && RATCHET_LEFT_OUT.contains(&second.as_ref()))
        || second == ".staging"
        || rel.file_name().is_some_and(|n| n == ".DS_Store")
}

#[derive(Default)]
struct Found {
    files: Vec<(String, u64)>,
    links: Vec<LinkEntry>,
    empty_dirs: Vec<String>,
    skipped: Vec<String>,
}

fn collect(root: &Path, dir: &Path, found: &mut Found) -> AppResult<()> {
    let mut empty = true;
    let list = match std::fs::read_dir(dir) {
        Ok(list) => list,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(at_path(dir)(e)),
    };
    for item in list {
        let path = item.map_err(at_path(dir))?.path();
        let rel = path.strip_prefix(root).unwrap_or(&path);
        if left_out(rel) {
            continue;
        }
        empty = false;
        let Some(name) = rel.to_str().map(str::to_string) else {
            found.skipped.push(rel.to_string_lossy().into_owned());
            continue;
        };
        let meta = match std::fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(at_path(&path)(e)),
        };
        if meta.is_dir() {
            collect(root, &path, found)?;
        } else if meta.is_file() {
            found.files.push((name, meta.len()));
        } else if meta.is_symlink() {
            match std::fs::read_link(&path)
                .ok()
                .and_then(|t| t.to_str().map(str::to_string))
            {
                Some(target) if stays_inside(&name, &target) => {
                    found.links.push(LinkEntry { path: name, target });
                }
                _ => found.skipped.push(name),
            }
        }
    }
    if empty && dir != root {
        found.empty_dirs.extend(
            dir.strip_prefix(root)
                .ok()
                .and_then(Path::to_str)
                .map(str::to_string),
        );
    }
    Ok(())
}

/// Whether a link at `path` leads somewhere inside the data folder: only `..`
/// that stay in it, and only at the start.
fn stays_inside(path: &str, target: &str) -> bool {
    let depth = Path::new(path).components().count().saturating_sub(1);
    let mut up = 0;
    let mut down = false;
    for part in Path::new(target).components() {
        match part {
            Component::ParentDir if !down => up += 1,
            Component::Normal(_) => down = true,
            Component::CurDir => {}
            _ => return false,
        }
    }
    down && up <= depth
}

/// A path from a backup that may be written inside the data folder.
fn safe(rel: &str) -> bool {
    let path = Path::new(rel);
    !rel.is_empty()
        && !rel.contains('\\')
        && path.components().all(|c| matches!(c, Component::Normal(_)))
        && !left_out(path)
}

fn count(conn: &Connection, table: &str) -> AppResult<u64> {
    let n: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?;
    Ok(n.max(0) as u64)
}

pub fn counts(conn: &Connection) -> AppResult<Counts> {
    Ok(Counts {
        chats: count(conn, "conversations")?,
        messages: count(conn, "messages")?,
        projects: count(conn, "projects")?,
        memories: count(conn, "memories")?,
        assistants: count(conn, "profiles")?,
    })
}

fn schema(conn: &Connection) -> AppResult<usize> {
    let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    Ok(v.max(0) as usize)
}

/// Threads whose working copy has changes that aren't committed.
fn unsaved_work(data_dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(data_dir.join(WORKING_COPIES))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| crate::git::info(&e.path()).changed > 0)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn need_room(dir: &Path, bytes: u64) -> AppResult<()> {
    match crate::disk::available(dir) {
        Some(free) if free < bytes + SPARE => Err(other(format!(
            "Not enough disk space. This needs up to {:.1} GB, and {:.1} GB is free.",
            (bytes + SPARE) as f64 / 1e9,
            free as f64 / 1e9
        ))),
        _ => Ok(()),
    }
}

// ---------------------------------------------------------------- saving

/// The database as it is now, without keys, in a file of its own.
fn snapshot(data_dir: &Path, to: &Path) -> AppResult<Vec<KeyGap>> {
    let live = data_dir.join(DB_FILE);
    let size = std::fs::metadata(&live).map(|m| m.len()).unwrap_or(0);
    need_room(data_dir, size * 2)?;
    let conn = Connection::open(&live)?;
    conn.busy_timeout(Duration::from_secs(30))?;
    conn.execute("VACUUM INTO ?1", [to.to_string_lossy()])?;
    drop(conn);
    let copy = Connection::open(to)?;
    copy.execute_batch("PRAGMA journal_mode = DELETE; PRAGMA secure_delete = ON;")?;
    let gaps = keys::leave_out(&copy, data_dir)?;
    // Blanked values linger in free pages until the file is written anew.
    copy.execute_batch("VACUUM;")?;
    Ok(gaps)
}

/// Copies `from` to `to`, counting and hashing what goes by.
fn pour(
    from: &mut impl Read,
    to: &mut impl Write,
    mut step: impl FnMut(u64) -> AppResult<()>,
) -> AppResult<(u64, String)> {
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut n = 0u64;
    loop {
        let got = from.read(&mut buf)?;
        if got == 0 {
            return Ok((n, format!("{:x}", hash.finalize())));
        }
        hash.update(&buf[..got]);
        to.write_all(&buf[..got])?;
        n += got as u64;
        step(got as u64)?;
    }
}

fn modified_ms(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

#[cfg(unix)]
fn mode_of(meta: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o777
}
#[cfg(not(unix))]
fn mode_of(_: &std::fs::Metadata) -> u32 {
    0o644
}

/// Writes a backup of `data_dir` to `dest` and checks it. `interface` is what
/// the window keeps for itself, when a window asks.
pub fn save(
    data_dir: &Path,
    dest: &Path,
    interface: Option<&serde_json::Value>,
    models: Vec<ModelNote>,
    watch: &mut Watch,
) -> AppResult<Summary> {
    let folder = dest
        .parent()
        .filter(|p| p.is_dir())
        .ok_or_else(|| other("Choose a folder that exists for the backup."))?;
    let file_name = dest
        .file_name()
        .ok_or_else(|| other("Choose a name for the backup."))?;
    if dest.is_dir() {
        return Err(other("There is a folder with that name. Choose another."));
    }
    let real = folder.canonicalize().map_err(at_path(folder))?;
    for ours in [data_dir.to_path_buf(), switch::saved_dir(data_dir)] {
        if ours.canonicalize().is_ok_and(|o| real.starts_with(o)) {
            return Err(other(
                "Choose a place outside Outrein's own folder, so the backup doesn't go with it.",
            ));
        }
    }
    let temp = Temp::new(data_dir)?;
    let db_copy = temp.0.join(DB_FILE);
    let gaps = snapshot(data_dir, &db_copy)?;
    let (counts, schema) = {
        let conn = Connection::open(&db_copy)?;
        (counts(&conn)?, schema(&conn)?)
    };
    let mut found = Found::default();
    collect(data_dir, data_dir, &mut found)?;
    let db_bytes = std::fs::metadata(&db_copy)?.len();
    let total = db_bytes + found.files.iter().map(|f| f.1).sum::<u64>();
    need_room(folder, total)?;

    let partial = folder.join(format!(".{}.partial", file_name.to_string_lossy()));
    let written = (|| -> AppResult<Manifest> {
        let mut zip = ZipWriter::new(File::create(&partial).map_err(at_path(&partial))?);
        let mut entries = Vec::new();
        let mut done = 0u64;
        let mut sources = vec![(DB_FILE.to_string(), db_copy.clone())];
        if let Some(value) = interface {
            let path = temp.0.join(INTERFACE);
            std::fs::write(&path, value.to_string())?;
            sources.push((INTERFACE.into(), path));
        }
        for (rel, _) in &found.files {
            sources.push((format!("{FILES}{rel}"), data_dir.join(rel)));
        }
        for (name, path) in sources {
            let mut from = match File::open(&path) {
                Ok(f) => f,
                // Something running took it away since the folder was listed.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(at_path(&path)(e)),
            };
            let meta = from.metadata().map_err(at_path(&path))?;
            let mode = mode_of(&meta);
            let options = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .large_file(meta.len() > 2_000_000_000)
                .unix_permissions(mode);
            zip.start_file(name.as_str(), options)
                .map_err(|e| other(e.to_string()))?;
            let (bytes, sha256) = pour(&mut from, &mut zip, |n| {
                done += n;
                watch.at(Phase::Copying, done.min(total), total)
            })?;
            entries.push(Entry {
                name,
                bytes,
                sha256,
                mode,
                modified: modified_ms(&meta),
            });
        }
        let manifest = Manifest {
            format: FORMAT,
            app_version: env!("CARGO_PKG_VERSION").into(),
            schema,
            created_at: chrono::Utc::now().to_rfc3339(),
            data_dir: data_dir.display().to_string(),
            counts,
            models,
            keys: gaps,
            unsaved_work: unsaved_work(data_dir),
            skipped: found.skipped,
            entries,
            links: found.links,
            empty_dirs: found.empty_dirs,
        };
        zip.start_file(MANIFEST, SimpleFileOptions::default().large_file(false))
            .map_err(|e| other(e.to_string()))?;
        zip.write_all(&serde_json::to_vec(&manifest).map_err(|e| other(e.to_string()))?)?;
        zip.finish().map_err(|e| other(e.to_string()))?.sync_all()?;
        read(&partial, data_dir, None, watch)?;
        std::fs::rename(&partial, dest).map_err(at_path(dest))?;
        Ok(manifest)
    })();
    let manifest = written.inspect_err(|_| {
        let _ = std::fs::remove_file(&partial);
    })?;
    switch::remember_checked(data_dir, dest, &db_copy)?;
    Ok(Summary::of(dest, &manifest))
}

// ---------------------------------------------------------------- reading

/// Reads a whole backup and compares it with its own list, then opens the
/// database inside. Any difference is an error.
pub fn check(path: &Path, data_dir: &Path, watch: &mut Watch) -> AppResult<Summary> {
    let manifest = read(path, data_dir, None, watch)?;
    Ok(Summary::of(path, &manifest))
}

const DAMAGED: &str = "This backup is damaged";

/// [`check`], and with `into` everything is written there too, as a data
/// folder. `into` must be empty; on an error it is left half-written.
fn read(
    path: &Path,
    data_dir: &Path,
    into: Option<&Path>,
    watch: &mut Watch,
) -> AppResult<Manifest> {
    const NOT_OURS: &str = "This isn't an Outrein backup, or it is damaged.";
    let file = File::open(path).map_err(at_path(path))?;
    let mut zip = ZipArchive::new(file).map_err(|_| other(NOT_OURS))?;
    let manifest: Manifest = {
        let entry = zip.by_name(MANIFEST).map_err(|_| other(NOT_OURS))?;
        let raw: serde_json::Value =
            serde_json::from_reader(entry.take(MAX_MANIFEST)).map_err(|_| other(NOT_OURS))?;
        if raw["format"]
            .as_u64()
            .is_some_and(|f| f > u64::from(FORMAT))
            || raw["schema"]
                .as_u64()
                .is_some_and(|s| s as usize > db::MIGRATIONS.len())
        {
            return Err(other(format!(
                "This backup was made by a newer Outrein ({}). Update Outrein, then try again.",
                raw["appVersion"].as_str().unwrap_or("unknown version")
            )));
        }
        serde_json::from_value(raw).map_err(|_| other(NOT_OURS))?
    };
    let listed: BTreeSet<&str> = manifest
        .entries
        .iter()
        .map(|e| e.name.as_str())
        .chain([MANIFEST])
        .collect();
    if listed.len() != manifest.entries.len() + 1
        || zip.len() != listed.len()
        || !listed.contains(DB_FILE)
        || !zip.file_names().all(|n| listed.contains(n))
    {
        return Err(other(format!("{DAMAGED}: its files don't match its list.")));
    }
    let bad_name = |name: &str| other(format!("{DAMAGED}: it holds an unexpected file, {name}."));
    let total: u64 = manifest.entries.iter().map(|e| e.bytes).sum();
    let temp = Temp::new(data_dir)?;
    if let Some(into) = into {
        need_room(into, total)?;
    }
    let phase = if into.is_some() {
        Phase::Restoring
    } else {
        Phase::Checking
    };
    let mut done = 0u64;
    for e in &manifest.entries {
        let rel = match e.name.strip_prefix(FILES) {
            Some(rel) if safe(rel) => rel,
            None if e.name == DB_FILE || e.name == INTERFACE => e.name.as_str(),
            _ => return Err(bad_name(&e.name)),
        };
        // The database is written out either way, because it gets opened.
        let target = match into {
            Some(into) => Some(into.join(rel)),
            None if e.name == DB_FILE => Some(temp.0.join(DB_FILE)),
            None => None,
        };
        let entry = zip
            .by_name(&e.name)
            .map_err(|err| other(format!("{DAMAGED}: {err}")))?;
        // One byte more than promised is enough to notice.
        let mut from = entry.take(e.bytes.saturating_add(1));
        let step = |n| {
            done += n;
            watch.at(phase, done.min(total), total)
        };
        let got = match &target {
            Some(target) => {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(at_path(parent))?;
                }
                let mut out = File::create_new(target).map_err(at_path(target))?;
                let got = pour(&mut from, &mut out, step);
                finish_file(&out, e);
                got
            }
            None => pour(&mut from, &mut std::io::sink(), step),
        };
        let (bytes, sha256) = got.map_err(|err| match err {
            AppError::Io(io) if io.kind() != std::io::ErrorKind::StorageFull => {
                other(format!("{DAMAGED}: {} can't be read ({io}).", e.name))
            }
            err => err,
        })?;
        if bytes != e.bytes || sha256 != e.sha256 {
            return Err(other(format!(
                "{DAMAGED}: {} has changed since it was saved.",
                e.name
            )));
        }
    }
    check_db(&into.unwrap_or(&temp.0).join(DB_FILE), &manifest)?;
    if let Some(into) = into {
        for dir in &manifest.empty_dirs {
            if !safe(dir) {
                return Err(bad_name(dir));
            }
            std::fs::create_dir_all(into.join(dir))?;
        }
        for link in &manifest.links {
            make_link(into, link).ok_or_else(|| bad_name(&link.path))??;
        }
    }
    Ok(manifest)
}

fn finish_file(out: &File, e: &Entry) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = (e.mode & 0o777) | 0o600;
        let _ = out.set_permissions(std::fs::Permissions::from_mode(mode));
    }
    let _ = out.set_modified(SystemTime::UNIX_EPOCH + Duration::from_millis(e.modified));
}

/// `None` when the link isn't one a backup may hold.
fn make_link(root: &Path, link: &LinkEntry) -> Option<std::io::Result<()>> {
    if !safe(&link.path) || !stays_inside(&link.path, &link.target) {
        return None;
    }
    let at = root.join(&link.path);
    let parent = at.parent()?;
    if let Err(e) = std::fs::create_dir_all(parent) {
        return Some(Err(e));
    }
    // Not through another link.
    let rel = Path::new(&link.path).parent()?;
    if parent.canonicalize().ok()? != root.canonicalize().ok()?.join(rel) {
        return None;
    }
    #[cfg(unix)]
    return Some(std::os::unix::fs::symlink(&link.target, at));
    #[cfg(not(unix))]
    Some(Ok(()))
}

fn check_db(path: &Path, m: &Manifest) -> AppResult<()> {
    let bad = |why: String| other(format!("{DAMAGED}: its database {why}."));
    let conn = Connection::open(path)?;
    let state: String = conn
        .query_row("PRAGMA integrity_check(1)", [], |r| r.get(0))
        .map_err(|e| bad(format!("can't be read ({e})")))?;
    if state != "ok" {
        return Err(bad(format!("has errors ({state})")));
    }
    if schema(&conn)? != m.schema || counts(&conn)? != m.counts {
        return Err(bad("doesn't hold what the backup says".into()));
    }
    Ok(())
}

/// Image and call models in the data folder. The others come from the servers.
pub fn other_models(data_dir: &Path) -> Vec<ModelNote> {
    let mut out = Vec::new();
    let images = crate::imagemodels::models_dir(&crate::imageengine::root(data_dir));
    for dir in std::fs::read_dir(images).into_iter().flatten().flatten() {
        let id = dir.file_name().to_string_lossy().into_owned();
        if crate::imageengine::model_ready(data_dir, &id) {
            out.push(ModelNote {
                key: format!("images::{id}"),
                name: id,
                source: "Images".into(),
                bytes: switch::folder_bytes(&dir.path()),
            });
        }
    }
    for kind in crate::listen::models::ALL {
        if kind.is_here(data_dir) {
            out.push(ModelNote {
                key: format!("calls::{}", kind.name()),
                name: kind.name().into(),
                source: "Calls".into(),
                bytes: std::fs::metadata(kind.path(data_dir)).map_or(0, |m| m.len()),
            });
        }
    }
    if crate::speak::natural::state(data_dir).ready {
        out.push(ModelNote {
            key: "voice::natural".into(),
            name: "Pip's natural voice".into(),
            source: "Voice".into(),
            bytes: crate::speak::natural::on_disk(data_dir)
                .iter()
                .map(|p| switch::folder_bytes(p))
                .sum(),
        });
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    out
}

#[cfg(test)]
mod tests;
