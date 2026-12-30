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

/// Chosen folder for each data directory that has loaded the setting.
/// Tests open many temp stores at once, so this is keyed by data folder.
static STATE: LazyLock<Mutex<HashMap<PathBuf, Option<PathBuf>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static MOVE_CANCEL: AtomicBool = AtomicBool::new(false);
static MOVING: AtomicBool = AtomicBool::new(false);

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
    STATE
        .lock()
        .unwrap()
        .insert(data_dir.to_path_buf(), parse_setting(&raw));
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
    STATE.lock().unwrap().insert(data_dir.to_path_buf(), path);
}

/// Folder that holds model weights for this data directory.
///
/// When no folder is chosen, this is `data_dir`. When one is chosen, this is
/// that folder even if it is missing: callers must not invent a fallback.
/// The setting applies to the data folder that loaded it, so a test with
/// another temp folder keeps the default layout.
pub fn home_for(data_dir: &Path) -> PathBuf {
    match STATE.lock().unwrap().get(data_dir) {
        Some(Some(custom)) => custom.clone(),
        _ => data_dir.to_path_buf(),
    }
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
    matches!(STATE.lock().unwrap().get(data_dir), Some(Some(_)))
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
        .filter(|s| !s.trim().is_empty());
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
        moving: MOVING.load(Ordering::SeqCst),
    }
}

pub fn preview(data_dir: &Path, dest: Option<&Path>) -> MovePreview {
    let from = home_for(data_dir);
    let to = dest
        .map(Path::to_path_buf)
        .unwrap_or_else(|| data_dir.to_path_buf());
    let dest_available = dest_ok(&to, data_dir);
    let bytes = if from.is_dir() { tree_bytes(&from) } else { 0 };
    let free = disk::available(&to);
    let enough = match free {
        Some(f) => f >= bytes.saturating_add(SPARE) || same_volume_enough(&from, &to, bytes, f),
        None => true,
    };
    let needs_move = bytes > 0 && from != to;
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

fn dest_ok(dest: &Path, data_dir: &Path) -> bool {
    if dest == data_dir {
        return dest.is_dir();
    }
    dest.is_dir()
}

fn same_volume_enough(from: &Path, to: &Path, bytes: u64, free: u64) -> bool {
    // Copying onto the same volume still needs room for the new files until
    // the old ones are removed.
    let _ = (from, to, bytes);
    free >= bytes.saturating_add(SPARE)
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

/// Copies model trees from the current home to `dest`, verifies every file,
/// then writes the setting. On failure or cancel the old files stay, the
/// setting stays, and copies made at the destination are removed.
pub fn move_to(
    data_dir: &Path,
    conn: &Connection,
    dest: Option<&Path>,
    mut progress: impl FnMut(MoveEvent),
) -> AppResult<Option<PathBuf>> {
    if MOVING.swap(true, Ordering::SeqCst) {
        return Err(AppError::Other("A move is already under way.".into()));
    }
    let result = move_to_inner(data_dir, conn, dest, &mut progress);
    MOVING.store(false, Ordering::SeqCst);
    result
}

fn move_to_inner(
    data_dir: &Path,
    conn: &Connection,
    dest: Option<&Path>,
    progress: &mut impl FnMut(MoveEvent),
) -> AppResult<Option<PathBuf>> {
    let from = home_for(data_dir);
    let to = dest
        .map(Path::to_path_buf)
        .unwrap_or_else(|| data_dir.to_path_buf());
    if dest.is_some() && !to.is_dir() {
        return Err(AppError::Other(unavailable_message(&to)));
    }
    if dest.is_none() {
        std::fs::create_dir_all(&to)?;
    }
    // The chosen drive is unplugged: switch to another folder that is here,
    // without trying to copy files that can't be read.
    if using_custom(data_dir) && !from.is_dir() {
        save_setting(data_dir, conn, dest)?;
        progress(MoveEvent::Finished {
            pending_remove: None,
        });
        return Ok(None);
    }
    if from == to {
        save_setting(data_dir, conn, dest)?;
        return Ok(None);
    }
    if dest_has_foreign_models(&to, &from)? {
        return Err(AppError::Other(
            "That folder already holds other model files. Choose an empty folder, or one that already has these models.".into(),
        ));
    }

    let bytes = tree_bytes(&from);
    if bytes > 0
        && let Some(free) = disk::available(&to)
        && free < bytes.saturating_add(SPARE)
    {
        return Err(AppError::Other(format!(
            "The destination needs about {} free, and it doesn't have that much.",
            format_bytes(bytes.saturating_add(SPARE))
        )));
    }

    let already = trees_match(&from, &to)?;
    if !already && bytes > 0 {
        if let Err(e) = copy_trees(&from, &to, bytes, progress) {
            let _ = remove_copied(&to, &from);
            return Err(e);
        }
        if let Err(e) = verify_trees(&from, &to, progress) {
            let _ = remove_copied(&to, &from);
            return Err(e);
        }
    }

    save_setting(data_dir, conn, dest)?;
    let pending = if bytes > 0 && from != to {
        db::set_setting(conn, PENDING_REMOVE, &from.to_string_lossy())?;
        Some(from)
    } else {
        None
    };
    progress(MoveEvent::Finished {
        pending_remove: pending.as_ref().map(|p| p.to_string_lossy().into_owned()),
    });
    Ok(pending)
}

fn dest_has_foreign_models(to: &Path, from: &Path) -> AppResult<bool> {
    if tree_bytes(to) == 0 {
        return Ok(false);
    }
    Ok(!trees_match(from, to)?)
}

fn trees_match(from: &Path, to: &Path) -> AppResult<bool> {
    if tree_bytes(from) == 0 {
        return Ok(tree_bytes(to) == 0);
    }
    if tree_bytes(to) == 0 {
        return Ok(false);
    }
    for rel in TREES {
        if !tree_equal(&from.join(rel), &to.join(rel))? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn tree_equal(a: &Path, b: &Path) -> AppResult<bool> {
    let a_exists = a.exists() || a.symlink_metadata().is_ok();
    let b_exists = b.exists() || b.symlink_metadata().is_ok();
    if !a_exists && !b_exists {
        return Ok(true);
    }
    if a_exists != b_exists {
        return Ok(false);
    }
    let files_a = list_files(a)?;
    let files_b = list_files(b)?;
    if files_a.len() != files_b.len() {
        return Ok(false);
    }
    for (rel, _) in &files_a {
        let pa = a.join(rel);
        let pb = b.join(rel);
        if !file_equal(&pa, &pb)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn file_equal(a: &Path, b: &Path) -> AppResult<bool> {
    let ma = std::fs::symlink_metadata(a)?;
    let mb = match std::fs::symlink_metadata(b) {
        Ok(m) => m,
        Err(_) => return Ok(false),
    };
    if ma.file_type().is_symlink() || mb.file_type().is_symlink() {
        return Ok(std::fs::read_link(a).ok() == std::fs::read_link(b).ok());
    }
    if ma.len() != mb.len() {
        return Ok(false);
    }
    Ok(hash_file(a)? == hash_file(b)?)
}

fn copy_trees(
    from: &Path,
    to: &Path,
    total: u64,
    progress: &mut impl FnMut(MoveEvent),
) -> AppResult<()> {
    let mut done = 0u64;
    for rel in TREES {
        let src = from.join(rel);
        if !src.exists() && src.symlink_metadata().is_err() {
            continue;
        }
        copy_tree(&src, &to.join(rel), total, &mut done, progress)?;
    }
    Ok(())
}

fn copy_tree(
    src: &Path,
    dest: &Path,
    total: u64,
    done: &mut u64,
    progress: &mut impl FnMut(MoveEvent),
) -> AppResult<()> {
    check_cancel()?;
    let meta = std::fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let target = std::fs::read_link(src)?;
        let _ = std::fs::remove_file(dest);
        std::os::unix::fs::symlink(&target, dest)?;
        *done += meta.len();
        progress(MoveEvent::Progress {
            label: dest
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            done: *done,
            total,
        });
        return Ok(());
    }
    if meta.is_file() {
        copy_file(src, dest, total, done, progress)?;
        return Ok(());
    }
    std::fs::create_dir_all(dest)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        copy_tree(
            &entry.path(),
            &dest.join(entry.file_name()),
            total,
            done,
            progress,
        )?;
    }
    Ok(())
}

fn copy_file(
    src: &Path,
    dest: &Path,
    total: u64,
    done: &mut u64,
    progress: &mut impl FnMut(MoveEvent),
) -> AppResult<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let part = dest.with_extension(format!(
        "{}.moving",
        dest.extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default()
    ));
    let mut input = File::open(src)?;
    let mut output = File::create(&part)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; HASH_BUF];
    let mut written = 0u64;
    loop {
        check_cancel()?;
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        output.write_all(&buf[..n])?;
        written += n as u64;
        *done += n as u64;
        progress(MoveEvent::Progress {
            label: src
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            done: *done,
            total,
        });
    }
    output.sync_all()?;
    drop(output);
    let src_len = std::fs::metadata(src)?.len();
    if written != src_len {
        let _ = std::fs::remove_file(&part);
        return Err(AppError::Other(format!(
            "The copy of {} is a different size from the original.",
            src.display()
        )));
    }
    let src_hash = hash_file(src)?;
    let dest_hash = {
        let got = format!("{:x}", hasher.finalize());
        let again = hash_file(&part)?;
        if got != again {
            let _ = std::fs::remove_file(&part);
            return Err(AppError::Other(format!(
                "The copy of {} did not match while it was written.",
                src.display()
            )));
        }
        again
    };
    if src_hash != dest_hash {
        let _ = std::fs::remove_file(&part);
        return Err(AppError::Other(format!(
            "The copy of {} did not match the original.",
            src.display()
        )));
    }
    std::fs::rename(&part, dest)?;
    Ok(())
}

fn verify_trees(from: &Path, to: &Path, progress: &mut impl FnMut(MoveEvent)) -> AppResult<()> {
    progress(MoveEvent::Progress {
        label: "Checking the copies".into(),
        done: 0,
        total: 1,
    });
    if !trees_match(from, to)? {
        return Err(AppError::Other(
            "The copies did not match the originals, so the models were left where they were."
                .into(),
        ));
    }
    progress(MoveEvent::Progress {
        label: "Checking the copies".into(),
        done: 1,
        total: 1,
    });
    Ok(())
}

fn remove_copied(to: &Path, from: &Path) -> AppResult<()> {
    // Only remove trees at the destination that we were copying into, and
    // never the source.
    if to == from {
        return Ok(());
    }
    for rel in TREES {
        let dest = to.join(rel);
        if dest.exists() || dest.symlink_metadata().is_ok() {
            remove_path(&dest)?;
        }
    }
    Ok(())
}

/// Removes the old copies after the person confirms. The current home is
/// left alone.
pub fn remove_pending(data_dir: &Path, conn: &Connection) -> AppResult<()> {
    let Some(old) = db::get_setting(conn, PENDING_REMOVE)? else {
        return Ok(());
    };
    let old = PathBuf::from(old);
    let current = home_for(data_dir);
    if old == current {
        db::delete_setting(conn, PENDING_REMOVE)?;
        return Ok(());
    }
    if old.is_dir() {
        for rel in TREES {
            let path = old.join(rel);
            if path.exists() || path.symlink_metadata().is_ok() {
                remove_path(&path)?;
            }
        }
    }
    db::delete_setting(conn, PENDING_REMOVE)?;
    Ok(())
}

pub fn keep_pending(conn: &Connection) -> AppResult<()> {
    db::delete_setting(conn, PENDING_REMOVE)?;
    Ok(())
}

fn remove_path(path: &Path) -> AppResult<()> {
    let meta = std::fs::symlink_metadata(path)?;
    if meta.is_dir() && !meta.file_type().is_symlink() {
        std::fs::remove_dir_all(path)?;
    } else {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

fn list_files(root: &Path) -> AppResult<Vec<(PathBuf, u64)>> {
    let mut out = Vec::new();
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, u64)>) -> AppResult<()> {
        let meta = match std::fs::symlink_metadata(dir) {
            Ok(m) => m,
            Err(_) => return Ok(()),
        };
        if meta.file_type().is_symlink() || meta.is_file() {
            let rel = dir.strip_prefix(root).unwrap_or(dir).to_path_buf();
            out.push((rel, meta.len()));
            return Ok(());
        }
        if !meta.is_dir() {
            return Ok(());
        }
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            walk(root, &entry.path(), out)?;
        }
        Ok(())
    }
    if root.exists() || root.symlink_metadata().is_ok() {
        // Files are listed relative to `root`. A single file tree uses its parent
        // so the name is kept.
        if root.is_file() || root.symlink_metadata()?.file_type().is_symlink() {
            out.push((
                PathBuf::from(root.file_name().unwrap()),
                root.symlink_metadata()?.len(),
            ));
        } else {
            walk(root, root, &mut out)?;
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

fn hash_file(path: &Path) -> AppResult<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; HASH_BUF];
    loop {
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
        Err(AppError::Other(
            "The move was stopped. The models are still in the old folder.".into(),
        ))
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
    MOVING.store(false, Ordering::SeqCst);
}

/// Test helper: bind a data folder and optionally choose another.
#[cfg(test)]
pub fn bind_for_test(data_dir: &Path, custom: Option<PathBuf>) {
    STATE.lock().unwrap().insert(data_dir.to_path_buf(), custom);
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
        let err = move_to(&data.0, &conn, Some(&dest.0), |_| {}).unwrap_err();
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
        let pending = move_to(&data.0, &conn, Some(&dest.0), |_| {}).unwrap();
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
        let err = move_to(&data.0, &conn, Some(&dest.0), |_| {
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
        move_to(&data.0, &conn, None, |_| {}).unwrap();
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
}
