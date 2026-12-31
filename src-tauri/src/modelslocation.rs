//! Where Outrein keeps the models it stores itself.
//!
//! The database, settings, chats and the image engine's own runtime stay in
//! the app data folder. Model weights can live somewhere else: an external
//! disk, for example. The setting is a path in the `settings` table. An empty
//! value means the default, which is the data folder.
//!
//! Trees that move with the setting:
//! - `llm/models`: GGUF files for the built-in chat engine
//! - `llm/tables`: lookup tables some of those models need
//! - `voice/models`: Pip's natural voice
//! - `speech/models` and `speech/voices`: listening models
//! - `engine/models`: image-model weights
//!
//! Runtime files stay put: `llm/api-key`, logs, pids, `engine/` Python and
//! the venv, speech locks. Ollama, LM Studio and other servers keep their
//! own folders.
//!
//! If a chosen folder is missing (the disk is unplugged), Outrein does not
//! fall back to the default and does not create the path on the boot disk.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use rusqlite::Connection;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::db;
use crate::disk;
use crate::error::{AppError, AppResult};

/// Setting key: absolute folder, or empty for the default.
pub const SETTING: &str = "models_location";
/// After a move, the folder the old copies still sit in, until the person
/// confirms they can go.
pub const PENDING_REMOVE: &str = "models_location_pending_remove";

/// Relative folders of model weights, under the models home.
pub const TREES: &[&str] = &[
    "llm/models",
    "llm/tables",
    "voice/models",
    "speech/models",
    "speech/voices",
    "engine/models",
];

/// Left free on the destination after a move, so the disk is not filled.
const SPARE: u64 = 500_000_000;
const HASH_BUF: usize = 1024 * 1024;
/// Time between two progress messages.
const TELL_EVERY: Duration = Duration::from_millis(150);

/// What is known about each data directory that has loaded the setting.
/// Tests open many temp stores at once, so this is keyed by data folder.
#[derive(Default)]
struct Place {
    custom: Option<PathBuf>,
    /// Downloads and other changes under way in the models folder.
    changes: usize,
    moving: bool,
}
static STATE: LazyLock<Mutex<HashMap<PathBuf, Place>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static MOVE_CANCEL: AtomicBool = AtomicBool::new(false);

const STOPPED: &str = "The move was stopped. The models are still in the old folder.";

/// Held while something is added to the models folder, so a move can't start
/// and leave it behind.
#[derive(Debug)]
pub struct Change(PathBuf);

impl Drop for Change {
    fn drop(&mut self) {
        if let Some(place) = STATE.lock().unwrap().get_mut(&self.0) {
            place.changes = place.changes.saturating_sub(1);
        }
    }
}

/// Held for a whole move. Nothing is added to the models folder, and no
/// engine starts from it, until this is dropped.
#[derive(Debug)]
pub struct Move(PathBuf);

impl Drop for Move {
    fn drop(&mut self) {
        if let Some(place) = STATE.lock().unwrap().get_mut(&self.0) {
            place.moving = false;
        }
    }
}

/// Says that a download or another change is starting. Fails when the chosen
/// folder is missing or the models are being moved.
pub fn begin_change(data_dir: &Path) -> Result<Change, String> {
    require(data_dir)?;
    let mut state = STATE.lock().unwrap();
    let place = state.entry(data_dir.to_path_buf()).or_default();
    if place.moving {
        return Err(MOVING.into());
    }
    place.changes += 1;
    Ok(Change(data_dir.to_path_buf()))
}

/// Starts a move, unless there is one or a download is under way.
pub fn begin_move(data_dir: &Path) -> AppResult<Move> {
    let mut state = STATE.lock().unwrap();
    let place = state.entry(data_dir.to_path_buf()).or_default();
    if place.moving {
        return Err(AppError::Other("A move is already under way.".into()));
    }
    if place.changes > 0 {
        return Err(AppError::Other(
            "A model is still downloading. Wait for it or stop it, then move the models.".into(),
        ));
    }
    place.moving = true;
    Ok(Move(data_dir.to_path_buf()))
}

pub fn moving(data_dir: &Path) -> bool {
    STATE
        .lock()
        .unwrap()
        .get(data_dir)
        .is_some_and(|p| p.moving)
}

pub const MOVING: &str =
    "Outrein is moving its models to another folder. Try again when that's done.";

/// What Settings shows for the models location.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LocationStatus {
    /// Folder that currently holds (or should hold) the weights.
    pub path: String,
    /// The app data folder, used when no other folder is chosen.
    pub default_path: String,
    pub custom: bool,
    pub available: bool,
    /// Calm explanation when the chosen folder is missing.
    pub message: Option<String>,
    /// Bytes of model files in the current home, when it can be read.
    pub bytes: u64,
    /// Old folder whose copies can be removed after a successful move.
    pub pending_remove: Option<String>,
    pub moving: bool,
}

/// What a proposed folder would involve, without changing anything.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MovePreview {
    pub from: String,
    pub to: String,
    pub bytes: u64,
    pub free_bytes: Option<u64>,
    pub enough_space: bool,
    pub needs_move: bool,
    pub dest_available: bool,
    pub message: Option<String>,
}

/// Progress of a move, sent to the window.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
pub enum MoveEvent {
    #[serde(rename_all = "camelCase")]
    Progress {
        label: String,
        done: u64,
        total: u64,
    },
    Waiting {
        message: String,
    },
    Finished {
        pending_remove: Option<String>,
    },
}

/// Remembers the data folder and reads the setting.
pub fn load(data_dir: &Path, conn: &Connection) -> AppResult<()> {
    let raw = db::get_setting(conn, SETTING)?.unwrap_or_default();
    set_custom(data_dir, parse_setting(&raw));
    Ok(())
}

fn parse_setting(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

fn set_custom(data_dir: &Path, path: Option<PathBuf>) {
    STATE
        .lock()
        .unwrap()
        .entry(data_dir.to_path_buf())
        .or_default()
        .custom = path;
}

/// Folder that holds model weights for this data directory.
///
/// When no folder is chosen, this is `data_dir`. When one is chosen, this is
/// that folder even if it is missing: callers must not invent a fallback.
/// The setting applies to the data folder that loaded it, so a test with
/// another temp folder keeps the default layout.
pub fn home_for(data_dir: &Path) -> PathBuf {
    STATE
        .lock()
        .unwrap()
        .get(data_dir)
        .and_then(|p| p.custom.clone())
        .unwrap_or_else(|| data_dir.to_path_buf())
}

/// Image-engine folder whose `models/` holds weights. Runtime stays at
/// `engine_root`. Tests that pass a folder not named `engine` are unchanged.
pub fn image_weights_root(engine_root: &Path) -> PathBuf {
    if engine_root.file_name().and_then(|s| s.to_str()) == Some("engine")
        && let Some(data) = engine_root.parent()
    {
        return home_for(data).join("engine");
    }
    engine_root.to_path_buf()
}

/// True when the models home can be read and written.
pub fn available(data_dir: &Path) -> bool {
    let home = home_for(data_dir);
    if !using_custom(data_dir) {
        return true;
    }
    home.is_dir()
}

fn using_custom(data_dir: &Path) -> bool {
    STATE
        .lock()
        .unwrap()
        .get(data_dir)
        .is_some_and(|p| p.custom.is_some())
}

/// The models home, or a clear error when a chosen folder is missing.
pub fn require(data_dir: &Path) -> Result<PathBuf, String> {
    let home = home_for(data_dir);
    if using_custom(data_dir) && !home.is_dir() {
        return Err(unavailable_message(&home));
    }
    Ok(home)
}

pub fn unavailable_message(path: &Path) -> String {
    format!(
        "Models are expected in {}, which isn't available. Connect the drive, choose another folder, or go back to the default. Outrein won't download models into the default folder while this one is chosen.",
        path.display()
    )
}

/// Creates `dir` only when the models home is available. Never creates a
/// missing custom folder: that would put files on the boot disk at a mount
/// point such as `/Volumes/…`.
pub fn ensure_dir(data_dir: &Path, dir: &Path) -> Result<(), String> {
    require(data_dir)?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())
}

pub fn status(data_dir: &Path, conn: &Connection) -> LocationStatus {
    let home = home_for(data_dir);
    let custom = using_custom(data_dir);
    let available = available(data_dir);
    let pending = db::get_setting(conn, PENDING_REMOVE)
        .ok()
        .flatten()
        .filter(|s| !s.trim().is_empty())
        // Back in that folder, its files are the ones in use.
        .filter(|s| !same_place(Path::new(s), &home));
    LocationStatus {
        path: home.to_string_lossy().into_owned(),
        default_path: data_dir.to_string_lossy().into_owned(),
        custom,
        available,
        message: if available {
            None
        } else {
            Some(unavailable_message(&home))
        },
        bytes: if available { tree_bytes(&home) } else { 0 },
        pending_remove: pending,
        moving: moving(data_dir),
    }
}

pub fn preview(data_dir: &Path, dest: Option<&Path>) -> MovePreview {
    let from = home_for(data_dir);
    let to = dest
        .map(Path::to_path_buf)
        .unwrap_or_else(|| data_dir.to_path_buf());
    let dest_available = to.is_dir();
    let bytes = if from.is_dir() && !same_place(&from, &to) {
        tree_bytes(&from)
    } else {
        0
    };
    let free = disk::available(&to);
    let enough = match free {
        // Models already there aren't copied again.
        Some(f) => f >= bytes.saturating_sub(tree_bytes(&to)).saturating_add(SPARE),
        None => true,
    };
    let needs_move = bytes > 0;
    let message = if !dest_available {
        Some(unavailable_message(&to))
    } else if needs_move && !enough {
        Some(format!(
            "The destination needs about {} free, and it doesn't have that much.",
            format_bytes(bytes.saturating_add(SPARE))
        ))
    } else {
        None
    };
    MovePreview {
        from: from.to_string_lossy().into_owned(),
        to: to.to_string_lossy().into_owned(),
        bytes,
        free_bytes: free,
        enough_space: enough,
        needs_move,
        dest_available,
        message,
    }
}

/// Bytes of every model tree under `home`.
pub fn tree_bytes(home: &Path) -> u64 {
    TREES.iter().map(|rel| folder_bytes(&home.join(rel))).sum()
}

fn folder_bytes(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.file_type().is_symlink() {
        return meta.len();
    }
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let mut total = 0;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            total += folder_bytes(&entry.path());
        }
    }
    total
}

/// Saves the setting. Does not move files.
pub fn save_setting(data_dir: &Path, conn: &Connection, dest: Option<&Path>) -> AppResult<()> {
    match dest {
        Some(path) => {
            db::set_setting(conn, SETTING, &path.to_string_lossy())?;
            set_custom(data_dir, Some(path.to_path_buf()));
        }
        None => {
            db::set_setting(conn, SETTING, "")?;
            set_custom(data_dir, None);
        }
    }
    Ok(())
}

pub fn cancel_move() {
    MOVE_CANCEL.store(true, Ordering::SeqCst);
}

pub fn clear_cancel() {
    MOVE_CANCEL.store(false, Ordering::SeqCst);
}

pub fn cancelled() -> bool {
    MOVE_CANCEL.load(Ordering::SeqCst)
}

/// Copies model trees from the current home to `dest`, checks every file,
/// then writes the setting. Models `dest` already has stay, and the ones that
/// are the same aren't copied again. On failure or cancel the old files stay,
/// the setting stays, and only the copies this move made are removed.
pub fn move_to(
    held: &Move,
    conn: &Connection,
    dest: Option<&Path>,
    mut progress: impl FnMut(MoveEvent),
) -> AppResult<Option<PathBuf>> {
    let data_dir = held.0.as_path();
    let from = home_for(data_dir);
    let to = dest.unwrap_or(data_dir).to_path_buf();
    if !to.is_dir() {
        return Err(AppError::Other(unavailable_message(&to)));
    }
    // The chosen drive is unplugged: switch to another folder that is here,
    // without trying to copy files that can't be read. The same folder by
    // another name has nothing to copy either.
    if !from.is_dir() || same_place(&from, &to) {
        save_setting(data_dir, conn, dest)?;
        progress(MoveEvent::Finished {
            pending_remove: None,
        });
        return Ok(None);
    }
    if inside_a_tree(&to, &from) || inside_a_tree(&from, &to) {
        return Err(AppError::Other(
            "That folder is inside a models folder. Choose one outside it.".into(),
        ));
    }
    // Only one old folder is remembered. Forgetting another would leave its
    // copies on the disk with nothing to say so.
    if let Some(old) = db::get_setting(conn, PENDING_REMOVE)?.filter(|s| !s.trim().is_empty())
        && !same_place(Path::new(&old), &from)
        && !same_place(Path::new(&old), &to)
    {
        return Err(AppError::Other(format!(
            "The last move left copies in {old}. Remove or keep those first."
        )));
    }

    let found = tree_files(&from, &to)?;
    let todo = still_to_copy(&from, &to, &found)?;
    let bytes: u64 = todo.iter().map(|f| f.len).sum();
    if let Some(free) = disk::available(&to)
        && bytes > 0
        && free < bytes.saturating_add(SPARE)
    {
        return Err(AppError::Other(format!(
            "The destination needs about {} free, and it doesn't have that much.",
            format_bytes(bytes.saturating_add(SPARE))
        )));
    }

    let mut made = Made::default();
    let copied = copy_all(&from, &to, &todo, bytes, &mut made, &mut progress)
        .and_then(|()| save_setting(data_dir, conn, dest));
    if let Err(e) = copied {
        made.undo();
        return Err(e);
    }
    let pending = (!found.is_empty()).then_some(from);
    match &pending {
        Some(old) => db::set_setting(conn, PENDING_REMOVE, &old.to_string_lossy())?,
        None => db::delete_setting(conn, PENDING_REMOVE)?,
    };
    progress(MoveEvent::Finished {
        pending_remove: pending.as_ref().map(|p| p.to_string_lossy().into_owned()),
    });
    Ok(pending)
}

/// True when both paths lead to one folder, whatever they are called: a link
/// or another spelling must never make the only copy look like a spare.
fn same_place(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) => x.dev() == y.dev() && x.ino() == y.ino(),
        _ => a == b,
    }
}

/// True when `path` is one of `home`'s model trees, or somewhere inside one.
fn inside_a_tree(path: &Path, home: &Path) -> bool {
    let Ok(path) = path.canonicalize() else {
        return false;
    };
    path.ancestors()
        .any(|p| TREES.iter().any(|rel| same_place(p, &home.join(rel))))
}

/// A file or link in a model tree, by its path under the models home.
struct Found {
    rel: PathBuf,
    len: u64,
    link: bool,
}

/// Every file in `from`'s model trees, without the trees that are the same
/// folder in `to` (somebody linked them there by hand).
fn tree_files(from: &Path, to: &Path) -> AppResult<Vec<Found>> {
    fn walk(home: &Path, rel: &Path, out: &mut Vec<Found>) -> AppResult<()> {
        for entry in std::fs::read_dir(home.join(rel))? {
            let entry = entry?;
            let name = entry.file_name();
            if finder_file(&name) {
                continue;
            }
            let rel = rel.join(&name);
            let meta = std::fs::symlink_metadata(entry.path())?;
            if meta.is_dir() {
                walk(home, &rel, out)?;
            } else {
                out.push(Found {
                    rel,
                    len: meta.len(),
                    link: meta.is_symlink(),
                });
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    for rel in TREES {
        let tree = from.join(rel);
        if tree.is_dir() && !same_place(&tree, &to.join(rel)) {
            walk(from, Path::new(rel), &mut out)?;
        }
    }
    Ok(out)
}

/// What Finder leaves in folders it has shown.
fn finder_file(name: &std::ffi::OsStr) -> bool {
    name == ".DS_Store" || name.to_string_lossy().starts_with("._")
}

/// The files `to` doesn't have yet. A different file with the same name stops
/// the move before anything is copied, unless it is part of a download.
fn still_to_copy<'a>(from: &Path, to: &Path, found: &'a [Found]) -> AppResult<Vec<&'a Found>> {
    let mut todo = Vec::new();
    for f in found {
        check_cancel()?;
        let (a, b) = (from.join(&f.rel), to.join(&f.rel));
        if b.symlink_metadata().is_err() {
            todo.push(f);
        } else if !f.rel.iter().any(|p| p == crate::llamamodels::STAGING)
            && !(same_size(&a, &b)? && (f.link || hash_file(&a)? == hash_file(&b)?))
        {
            return Err(AppError::Other(format!(
                "That folder already has a different {}. Choose another folder, or move that file away first.",
                f.rel.display()
            )));
        }
    }
    Ok(todo)
}

/// True when both are links to one target, or files of one size.
fn same_size(a: &Path, b: &Path) -> AppResult<bool> {
    let (ma, mb) = (std::fs::symlink_metadata(a)?, std::fs::symlink_metadata(b)?);
    if ma.is_symlink() || mb.is_symlink() {
        return Ok(ma.is_symlink()
            && mb.is_symlink()
            && std::fs::read_link(a)? == std::fs::read_link(b)?);
    }
    Ok(ma.is_file() && mb.is_file() && ma.len() == mb.len())
}

/// What a move has put in the new folder, so it can take back exactly that.
#[derive(Default)]
struct Made {
    folders: Vec<PathBuf>,
    files: Vec<PathBuf>,
}

impl Made {
    fn folder(&mut self, dir: &Path) -> std::io::Result<()> {
        if dir.is_dir() {
            return Ok(());
        }
        if let Some(parent) = dir.parent() {
            self.folder(parent)?;
        }
        std::fs::create_dir(dir)?;
        self.folders.push(dir.to_path_buf());
        Ok(())
    }

    fn undo(&self) {
        for file in &self.files {
            let _ = std::fs::remove_file(file);
        }
        // Innermost first. One that has something else in it stays.
        for dir in self.folders.iter().rev() {
            let _ = std::fs::remove_dir(dir);
        }
    }
}

fn copy_all(
    from: &Path,
    to: &Path,
    todo: &[&Found],
    total: u64,
    made: &mut Made,
    progress: &mut impl FnMut(MoveEvent),
) -> AppResult<()> {
    let mut done = 0;
    for f in todo {
        check_cancel()?;
        let (src, dest) = (from.join(&f.rel), to.join(&f.rel));
        if let Some(parent) = dest.parent() {
            made.folder(parent)?;
        }
        if f.link {
            std::os::unix::fs::symlink(std::fs::read_link(&src)?, &dest)?;
            made.files.push(dest);
            done += f.len;
        } else {
            copy_file(&src, &dest, total, &mut done, made, progress)?;
        }
    }
    Ok(())
}

/// Copies under another name, reads the copy back to check it, and only then
/// gives it its own name.
fn copy_file(
    src: &Path,
    dest: &Path,
    total: u64,
    done: &mut u64,
    made: &mut Made,
    progress: &mut impl FnMut(MoveEvent),
) -> AppResult<()> {
    let label = src
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let part = dest.with_file_name(format!("{label}.moving"));
    let mut input = File::open(src)?;
    let mut output = File::create(&part)?;
    made.files.push(part.clone());
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; HASH_BUF];
    let mut told: Option<Instant> = None;
    loop {
        // Often enough for a smooth bar, without a message for every megabyte.
        if told.is_none_or(|t| t.elapsed() >= TELL_EVERY) {
            told = Some(Instant::now());
            progress(MoveEvent::Progress {
                label: label.clone(),
                done: *done,
                total,
            });
        }
        check_cancel()?;
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        output.write_all(&buf[..n])?;
        *done += n as u64;
    }
    output.sync_all()?;
    drop(output);
    if format!("{:x}", hasher.finalize()) != hash_file(&part)? {
        return Err(AppError::Other(format!(
            "The copy of {} did not match the original, so the models were left where they were.",
            src.display()
        )));
    }
    std::fs::rename(&part, dest)?;
    made.files.push(dest.to_path_buf());
    Ok(())
}

/// Removes the old copies after the person confirms. Only a file the current
/// folder also has is a copy; anything else stays, and the error says so.
pub fn remove_pending(data_dir: &Path, conn: &Connection) -> AppResult<()> {
    let Some(old) = db::get_setting(conn, PENDING_REMOVE)?.filter(|s| !s.trim().is_empty()) else {
        return Ok(());
    };
    let old = PathBuf::from(old);
    let current = require(data_dir).map_err(AppError::Other)?;
    if moving(data_dir) {
        return Err(AppError::Other(MOVING.into()));
    }
    let mut kept = 0;
    if !same_place(&old, &current) {
        for f in tree_files(&old, &current)? {
            let (a, b) = (old.join(&f.rel), current.join(&f.rel));
            if b.symlink_metadata().is_ok() && !same_file(&a, &b) && same_size(&a, &b)? {
                std::fs::remove_file(&a)?;
            } else {
                kept += 1;
            }
        }
        for rel in TREES {
            if !same_place(&old.join(rel), &current.join(rel)) {
                remove_empty(&old.join(rel));
            }
        }
    }
    db::delete_setting(conn, PENDING_REMOVE)?;
    if kept > 0 {
        return Err(AppError::Other(format!(
            "The copies are gone. {kept} {} in {} stayed, because the new folder doesn't have the same.",
            if kept == 1 { "file" } else { "files" },
            old.display()
        )));
    }
    Ok(())
}

/// One file under two paths, not a copy. Links are looked at, not followed.
fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y && !a.symlink_metadata().is_ok_and(|m| m.is_symlink()),
        _ => false,
    }
}

/// Removes a folder and the ones in it, as far as they are empty.
fn remove_empty(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let entries: Vec<_> = entries.flatten().collect();
    for entry in &entries {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            remove_empty(&entry.path());
        }
    }
    if std::fs::read_dir(dir)
        .is_ok_and(|mut left| left.all(|e| e.is_ok_and(|e| finder_file(&e.file_name()))))
    {
        for entry in &entries {
            if finder_file(&entry.file_name()) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        let _ = std::fs::remove_dir(dir);
    }
}

pub fn keep_pending(conn: &Connection) -> AppResult<()> {
    db::delete_setting(conn, PENDING_REMOVE)?;
    Ok(())
}

fn hash_file(path: &Path) -> AppResult<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; HASH_BUF];
    loop {
        check_cancel()?;
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn check_cancel() -> AppResult<()> {
    if MOVE_CANCEL.load(Ordering::SeqCst) {
        Err(AppError::Other(STOPPED.into()))
    } else {
        Ok(())
    }
}

fn format_bytes(n: u64) -> String {
    const GB: f64 = 1_000_000_000.0;
    if n >= 1_000_000_000 {
        format!("{:.1} GB", n as f64 / GB)
    } else if n >= 1_000_000 {
        format!("{:.0} MB", n as f64 / 1_000_000.0)
    } else {
        format!("{n} bytes")
    }
}

/// Test helper: forget the chosen folder.
#[cfg(test)]
pub fn reset_for_test() {
    STATE.lock().unwrap().clear();
    MOVE_CANCEL.store(false, Ordering::SeqCst);
}

/// Test helper: bind a data folder and optionally choose another.
#[cfg(test)]
pub fn bind_for_test(data_dir: &Path, custom: Option<PathBuf>) {
    set_custom(data_dir, custom);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use std::sync::Mutex;

    static LOCK: Mutex<()> = Mutex::new(());

    struct Dir(PathBuf);
    impl Dir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("oh-models-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn put(&self, rel: &str, body: &[u8]) {
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            reset_for_test();
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn go(
        data_dir: &Path,
        conn: &Connection,
        dest: Option<&Path>,
        progress: impl FnMut(MoveEvent),
    ) -> AppResult<Option<PathBuf>> {
        move_to(&begin_move(data_dir)?, conn, dest, progress)
    }

    fn conn() -> Connection {
        db::open_in_memory().unwrap()
    }

    #[test]
    fn path_resolution_uses_the_setting() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let data = Dir::new();
        let disk = Dir::new();
        bind_for_test(&data.0, None);
        assert_eq!(home_for(&data.0), data.0);
        bind_for_test(&data.0, Some(disk.0.clone()));
        assert_eq!(home_for(&data.0), disk.0);
        assert_eq!(
            home_for(&data.0).join("llm/models"),
            disk.0.join("llm/models")
        );
        assert_eq!(
            image_weights_root(&data.0.join("engine")),
            disk.0.join("engine")
        );
    }

    #[test]
    fn an_unavailable_folder_is_an_error_not_a_fallback() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let data = Dir::new();
        data.put("llm/models/keep.gguf", b"weights");
        let missing = data.0.join("no-such-drive");
        bind_for_test(&data.0, Some(missing.clone()));
        let err = require(&data.0).unwrap_err();
        assert!(err.contains("isn't available"), "{err}");
        assert!(err.contains(&missing.display().to_string()), "{err}");
        assert!(!err.to_lowercase().contains("falling"));
        // The default folder is not used, and the missing path is not created.
        assert_eq!(home_for(&data.0), missing);
        assert!(!missing.exists());
        assert!(data.0.join("llm/models/keep.gguf").is_file());
        let engine = crate::llamaengine::LlamaEngine::new(data.0.join("llm"), None)
            .follow_location(data.0.clone(), "llm/models", Some("llm/tables"));
        assert_eq!(engine.models_dir(), missing.join("llm/models"));
        assert!(engine.ensure_models_dir().is_err());
        assert!(!missing.join("llm/models").exists());
    }

    #[test]
    fn a_failed_copy_leaves_the_old_models_in_place() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let data = Dir::new();
        data.put("llm/models/keep.gguf", b"original-weights");
        let dest = Dir::new();
        // `llm` as a file makes creating `llm/models` fail mid-copy.
        std::fs::write(dest.0.join("llm"), b"not-a-folder").unwrap();
        let conn = conn();
        load(&data.0, &conn).unwrap();
        let err = go(&data.0, &conn, Some(&dest.0), |_| {}).unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("Not a directory")
                || msg.contains("not a directory")
                || msg.contains("File exists")
                || msg.contains("failed")
                || msg.contains("Could not")
                || msg.contains("os error"),
            "{msg}"
        );
        assert!(data.0.join("llm/models/keep.gguf").is_file());
        assert_eq!(
            std::fs::read(data.0.join("llm/models/keep.gguf")).unwrap(),
            b"original-weights"
        );
        assert!(!using_custom(&data.0));
        assert_eq!(home_for(&data.0), data.0);
    }

    #[test]
    fn a_successful_move_copies_verifies_and_switches() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let data = Dir::new();
        data.put("llm/models/keep.gguf", b"original-weights");
        data.put("llm/tables/table.gguf", b"table-bytes");
        data.put("voice/models/voice.gguf", b"voice");
        let dest = Dir::new();
        let conn = conn();
        load(&data.0, &conn).unwrap();
        let pending = go(&data.0, &conn, Some(&dest.0), |_| {}).unwrap();
        assert_eq!(pending.as_deref(), Some(data.0.as_path()));
        assert_eq!(
            std::fs::read(dest.0.join("llm/models/keep.gguf")).unwrap(),
            b"original-weights"
        );
        assert_eq!(
            std::fs::read(dest.0.join("llm/tables/table.gguf")).unwrap(),
            b"table-bytes"
        );
        // Old files stay until the person confirms.
        assert!(data.0.join("llm/models/keep.gguf").is_file());
        assert_eq!(home_for(&data.0), dest.0);
        remove_pending(&data.0, &conn).unwrap();
        assert!(!data.0.join("llm/models/keep.gguf").exists());
        assert!(dest.0.join("llm/models/keep.gguf").is_file());
    }

    #[test]
    fn cancel_during_copy_leaves_the_old_place() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let data = Dir::new();
        data.put("llm/models/keep.gguf", b"original-weights");
        let dest = Dir::new();
        let conn = conn();
        load(&data.0, &conn).unwrap();
        let err = go(&data.0, &conn, Some(&dest.0), |_| {
            cancel_move();
        })
        .unwrap_err();
        assert!(err.to_string().contains("stopped"), "{}", err);
        assert!(data.0.join("llm/models/keep.gguf").is_file());
        assert!(!using_custom(&data.0));
        assert!(!dest.0.join("llm/models/keep.gguf").exists());
    }

    #[test]
    fn a_missing_folder_can_switch_back_to_the_default() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let data = Dir::new();
        data.put("llm/models/keep.gguf", b"original-weights");
        let missing = data.0.join("no-such-drive");
        let conn = conn();
        load(&data.0, &conn).unwrap();
        save_setting(&data.0, &conn, Some(&missing)).unwrap();
        assert!(require(&data.0).is_err());
        go(&data.0, &conn, None, |_| {}).unwrap();
        assert_eq!(home_for(&data.0), data.0);
        assert!(data.0.join("llm/models/keep.gguf").is_file());
        assert!(!missing.exists());
    }

    #[test]
    fn llama_server_args_use_the_chosen_directory() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let data = Dir::new();
        let disk = Dir::new();
        std::fs::create_dir_all(disk.0.join("llm/models")).unwrap();
        bind_for_test(&data.0, Some(disk.0.clone()));
        let engine = crate::llamaengine::LlamaEngine::new(data.0.join("llm"), None)
            .follow_location(data.0.clone(), "llm/models", Some("llm/tables"));
        let models = engine.models_dir();
        assert_eq!(models, disk.0.join("llm/models"));
        let args = crate::llamaengine::server_args(9, &models, None, "k", 8192, 0).join(" ");
        assert!(
            args.contains(&format!(
                "--models-dir {}",
                disk.0.join("llm/models").display()
            )),
            "{args}"
        );
        assert!(!args.contains(&data.0.join("llm/models").display().to_string()));
    }

    fn read(dir: &Dir, rel: &str) -> Vec<u8> {
        std::fs::read(dir.0.join(rel)).unwrap()
    }

    #[test]
    fn the_same_folder_by_another_name_is_never_a_spare_copy() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let (data, links) = (Dir::new(), Dir::new());
        data.put("llm/models/only.gguf", b"the only copy");
        let link = links.0.join("models");
        std::os::unix::fs::symlink(&data.0, &link).unwrap();
        let conn = conn();
        load(&data.0, &conn).unwrap();
        assert_eq!(go(&data.0, &conn, Some(&link), |_| {}).unwrap(), None);
        // Even if an older setting says otherwise.
        db::set_setting(&conn, PENDING_REMOVE, &data.0.to_string_lossy()).unwrap();
        assert_eq!(status(&data.0, &conn).pending_remove, None);
        remove_pending(&data.0, &conn).unwrap();
        assert_eq!(read(&data, "llm/models/only.gguf"), b"the only copy");
    }

    #[test]
    fn a_tree_linked_into_the_new_folder_keeps_its_files() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let (data, disk) = (Dir::new(), Dir::new());
        // The usual workaround before this setting existed.
        disk.put("llm/models/big.gguf", b"the only copy");
        std::fs::create_dir_all(data.0.join("llm")).unwrap();
        std::os::unix::fs::symlink(disk.0.join("llm/models"), data.0.join("llm/models")).unwrap();
        data.put("voice/models/voice.gguf", b"voice");
        let conn = conn();
        load(&data.0, &conn).unwrap();
        go(&data.0, &conn, Some(&disk.0), |_| {}).unwrap();
        remove_pending(&data.0, &conn).unwrap();
        assert_eq!(read(&disk, "llm/models/big.gguf"), b"the only copy");
        assert_eq!(read(&disk, "voice/models/voice.gguf"), b"voice");
    }

    #[test]
    fn a_folder_inside_the_models_is_refused() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let data = Dir::new();
        data.put("llm/models/big/a.gguf", b"weights");
        let conn = conn();
        load(&data.0, &conn).unwrap();
        for inside in ["llm/models", "llm/models/big"] {
            let err = go(&data.0, &conn, Some(&data.0.join(inside)), |_| {}).unwrap_err();
            assert!(err.to_string().contains("inside a models folder"), "{err}");
        }
        assert_eq!(home_for(&data.0), data.0);
        assert_eq!(read(&data, "llm/models/big/a.gguf"), b"weights");
    }

    #[test]
    fn models_already_there_are_joined_and_you_can_go_back() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let (data, disk) = (Dir::new(), Dir::new());
        data.put("llm/models/a.gguf", b"aaa");
        disk.put("llm/models/b.gguf", b"bbb");
        disk.put("llm/models/.DS_Store", b"finder");
        let conn = conn();
        load(&data.0, &conn).unwrap();
        go(&data.0, &conn, Some(&disk.0), |_| {}).unwrap();
        assert_eq!(read(&disk, "llm/models/a.gguf"), b"aaa");
        assert_eq!(read(&disk, "llm/models/b.gguf"), b"bbb");
        // The spare stays, a model is added, and then back to the default.
        keep_pending(&conn).unwrap();
        disk.put("llm/models/c.gguf", b"ccc");
        go(&data.0, &conn, None, |_| {}).unwrap();
        assert_eq!(home_for(&data.0), data.0);
        for (name, body) in [("a", b"aaa"), ("b", b"bbb"), ("c", b"ccc")] {
            assert_eq!(read(&data, &format!("llm/models/{name}.gguf")), body);
        }
        remove_pending(&data.0, &conn).unwrap();
        assert!(!disk.0.join("llm").join("models").exists());
    }

    #[test]
    fn models_on_a_disk_can_be_used_again_after_a_fresh_start() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let (data, disk) = (Dir::new(), Dir::new());
        disk.put("llm/models/b.gguf", b"bbb");
        let conn = conn();
        load(&data.0, &conn).unwrap();
        assert_eq!(go(&data.0, &conn, Some(&disk.0), |_| {}).unwrap(), None);
        assert_eq!(home_for(&data.0), disk.0);
        assert_eq!(read(&disk, "llm/models/b.gguf"), b"bbb");
    }

    #[test]
    fn a_different_file_with_the_same_name_stops_the_move() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let (data, disk) = (Dir::new(), Dir::new());
        data.put("llm/models/a.gguf", b"mine");
        data.put("llm/models/new.gguf", b"new");
        disk.put("llm/models/a.gguf", b"them");
        let conn = conn();
        load(&data.0, &conn).unwrap();
        let err = go(&data.0, &conn, Some(&disk.0), |_| {}).unwrap_err();
        assert!(err.to_string().contains("a.gguf"), "{err}");
        assert_eq!(read(&disk, "llm/models/a.gguf"), b"them");
        assert!(!disk.0.join("llm/models/new.gguf").exists());
        assert_eq!(home_for(&data.0), data.0);
    }

    #[test]
    fn stopping_takes_back_only_what_this_move_copied() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let (data, disk) = (Dir::new(), Dir::new());
        data.put("llm/models/a.gguf", b"aaa");
        data.put("voice/models/v.gguf", b"voice");
        disk.put("llm/models/b.gguf", b"bbb");
        let conn = conn();
        load(&data.0, &conn).unwrap();
        go(&data.0, &conn, Some(&disk.0), |e| {
            if matches!(&e, MoveEvent::Progress { label, .. } if label == "v.gguf") {
                cancel_move();
            }
        })
        .unwrap_err();
        assert_eq!(read(&disk, "llm/models/b.gguf"), b"bbb");
        assert!(!disk.0.join("llm/models/a.gguf").exists());
        assert!(!disk.0.join("voice").exists());
        assert_eq!(read(&data, "llm/models/a.gguf"), b"aaa");
    }

    #[test]
    fn removing_old_copies_keeps_what_the_new_folder_lacks() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let (data, disk) = (Dir::new(), Dir::new());
        data.put("llm/models/a.gguf", b"aaa");
        data.put("llm/models/b.gguf", b"bbb");
        let conn = conn();
        load(&data.0, &conn).unwrap();
        go(&data.0, &conn, Some(&disk.0), |_| {}).unwrap();
        // The drive is away: nothing goes until it is back.
        let away = disk.0.with_extension("away");
        std::fs::rename(&disk.0, &away).unwrap();
        assert!(remove_pending(&data.0, &conn).is_err());
        assert_eq!(read(&data, "llm/models/a.gguf"), b"aaa");
        std::fs::rename(&away, &disk.0).unwrap();
        std::fs::remove_file(disk.0.join("llm/models/b.gguf")).unwrap();
        let err = remove_pending(&data.0, &conn).unwrap_err();
        assert!(err.to_string().contains("1 file in"), "{err}");
        assert!(!data.0.join("llm/models/a.gguf").exists());
        assert_eq!(read(&data, "llm/models/b.gguf"), b"bbb");
    }

    #[test]
    fn a_second_move_waits_for_the_first_ones_old_copies() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let (data, one, two) = (Dir::new(), Dir::new(), Dir::new());
        data.put("llm/models/a.gguf", b"aaa");
        let conn = conn();
        load(&data.0, &conn).unwrap();
        go(&data.0, &conn, Some(&one.0), |_| {}).unwrap();
        assert!(go(&data.0, &conn, Some(&two.0), |_| {}).is_err());
        keep_pending(&conn).unwrap();
        go(&data.0, &conn, Some(&two.0), |_| {}).unwrap();
        assert_eq!(home_for(&data.0), two.0);
    }

    #[test]
    fn downloads_and_moves_keep_out_of_each_others_way() {
        let _g = LOCK.lock().unwrap();
        reset_for_test();
        let data = Dir::new();
        let change = begin_change(&data.0).unwrap();
        assert!(begin_move(&data.0).is_err());
        drop(change);
        let held = begin_move(&data.0).unwrap();
        assert!(begin_change(&data.0).is_err());
        let engine = crate::llamaengine::LlamaEngine::new(data.0.join("llm"), None)
            .follow_location(data.0.clone(), "llm/models", None);
        assert_eq!(engine.ensure_models_dir().unwrap_err(), MOVING);
        drop(held);
        assert!(begin_change(&data.0).is_ok());
    }
}
