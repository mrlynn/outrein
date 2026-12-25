//! A scratch folder for every chat. When the user has not chosen a workspace
//! folder, the agent still needs somewhere to write: the chat gets its own
//! folder under the app's data directory (`scratch/<chat id>`), which every
//! file, shell and image tool uses as its workspace. The user can open the
//! files, save one elsewhere, or move them all into a real folder, which then
//! becomes the chat's workspace.
//!
//! Scratch lives in Application Support rather than Caches, because macOS may
//! empty Caches on its own and these are files the user asked for. A scratch
//! folder goes with its chat, and an age limit in Settings can clear old ones.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::db;
use crate::error::{AppError, AppResult};

const DIR: &str = "scratch";
/// Days after which an untouched scratch folder is removed. 0 keeps them.
const RETENTION_KEY: &str = "scratch_retention_days";

/// `<data dir>/scratch`.
pub fn root(data_dir: &Path) -> PathBuf {
    data_dir.join(DIR)
}

/// A chat id is a UUID; anything else must not become a path.
fn safe_id(conv: &str) -> AppResult<&str> {
    if !conv.is_empty()
        && conv.len() <= 64
        && conv
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Ok(conv)
    } else {
        Err(AppError::Other(format!("`{conv}` is not a chat id")))
    }
}

/// The chat's scratch folder, whether or not it exists yet.
pub fn dir(data_dir: &Path, conv: &str) -> AppResult<PathBuf> {
    Ok(root(data_dir).join(safe_id(conv)?))
}

/// The chat's scratch folder, created if needed.
pub fn ensure(data_dir: &Path, conv: &str) -> AppResult<PathBuf> {
    let d = dir(data_dir, conv)?;
    std::fs::create_dir_all(&d)
        .map_err(|e| AppError::Other(format!("could not create {}: {e}", d.display())))?;
    Ok(d)
}

/// Whether `path` is a scratch folder (or inside one).
pub fn is_scratch(data_dir: &Path, path: &Path) -> bool {
    path.starts_with(root(data_dir))
}

/// Where a chat's tools work: the folder the user chose, or else its scratch
/// folder (created). The flag is true for scratch.
pub fn effective(conn: &Connection, data_dir: &Path, conv: &str) -> AppResult<(String, bool)> {
    match db::get_workspace(conn, conv)? {
        Some(ws) => Ok((ws, false)),
        None => Ok((ensure(data_dir, conv)?.to_string_lossy().into_owned(), true)),
    }
}

/// Like [`effective`], but never creates the scratch folder: for readers such
/// as a fork replay, which should only see what is already there.
pub fn existing(conn: &Connection, data_dir: &Path, conv: &str) -> AppResult<Option<PathBuf>> {
    if let Some(ws) = db::get_workspace(conn, conv)? {
        return Ok(Some(PathBuf::from(ws)));
    }
    let d = dir(data_dir, conv)?;
    Ok(d.is_dir().then_some(d))
}

/// The system prompt's sentence about where files go, for a scratch folder.
pub fn prompt_note(path: &str) -> String {
    format!(
        "The user has not chosen a workspace folder for this chat, so you have a private scratch folder at `{path}`. \
         File paths in tool calls are relative to it, and run_shell starts there. \
         The user reads your reply, not that folder. When they ask for words, an answer or a few lines of code, write all of it in your reply and don't save it. \
         When they ask for a file, or for something to open or run (a web page, a drawing, a script), save it there once with your tools: \
         the app shows what you saved right under your reply, so say in a sentence what it is instead of pasting it again. \
         Do not ask the user to choose a folder just to save something. Only ask for one when they want you to work on files they already have."
    )
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    /// Path relative to the scratch folder, with `/` separators.
    pub path: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScratchInfo {
    pub path: String,
    pub exists: bool,
    /// Files in the folder, newest first, at most [`LIST_LIMIT`].
    pub files: Vec<FileEntry>,
    pub file_count: usize,
    pub bytes: u64,
}

const LIST_LIMIT: usize = 50;

fn walk(dir: &Path, base: &Path, out: &mut Vec<(PathBuf, u64, SystemTime)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let Ok(meta) = e.metadata() else { continue };
        let p = e.path();
        if meta.is_dir() {
            walk(&p, base, out);
        } else if meta.is_file() {
            let rel = p.strip_prefix(base).unwrap_or(&p).to_path_buf();
            out.push((
                rel,
                meta.len(),
                meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            ));
        }
    }
}

pub fn info(data_dir: &Path, conv: &str) -> AppResult<ScratchInfo> {
    let d = dir(data_dir, conv)?;
    let mut all = Vec::new();
    walk(&d, &d, &mut all);
    all.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    let bytes = all.iter().map(|f| f.1).sum();
    let file_count = all.len();
    let files = all
        .into_iter()
        .take(LIST_LIMIT)
        .map(|(p, bytes, _)| FileEntry {
            path: p.to_string_lossy().replace('\\', "/"),
            bytes,
        })
        .collect();
    Ok(ScratchInfo {
        path: d.to_string_lossy().into_owned(),
        exists: d.is_dir(),
        files,
        file_count,
        bytes,
    })
}

/// A free name for `name` in `dir`: `name`, then `name 2`, `name 3`…
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(name);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
    let ext = p.extension().and_then(|s| s.to_str());
    (2..)
        .map(|n| match ext {
            Some(ext) => dir.join(format!("{stem} {n}.{ext}")),
            None => dir.join(format!("{stem} {n}")),
        })
        .find(|c| !c.exists())
        .expect("an unbounded range finds a free name")
}

fn move_path(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    // Across volumes rename fails: copy, then remove the original.
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            move_path(&e.path(), &to.join(e.file_name()))?;
        }
        std::fs::remove_dir(from)
    } else {
        std::fs::copy(from, to)?;
        std::fs::remove_file(from)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Promoted {
    pub workspace: String,
    pub moved: usize,
    /// Names that already existed in the folder, as `old → new`.
    pub renamed: Vec<String>,
}

/// Moves everything in the chat's scratch folder into `dest` (top-level
/// entries keep their names unless taken, then get " 2"), removes the scratch
/// folder, and makes `dest` the chat's workspace.
pub fn promote(conn: &Connection, data_dir: &Path, conv: &str, dest: &Path) -> AppResult<Promoted> {
    let src = dir(data_dir, conv)?;
    if !dest.is_dir() {
        return Err(AppError::Other(format!(
            "{} is not a folder",
            dest.display()
        )));
    }
    if is_scratch(data_dir, dest) {
        return Err(AppError::Other(
            "choose a folder outside the scratch area".into(),
        ));
    }
    let mut moved = 0;
    let mut renamed = Vec::new();
    if src.is_dir() {
        for e in std::fs::read_dir(&src)? {
            let e = e?;
            let name = e.file_name().to_string_lossy().into_owned();
            let target = free_name(dest, &name);
            let target_name = target
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            move_path(&e.path(), &target)
                .map_err(|err| AppError::Other(format!("could not move {name}: {err}")))?;
            if target_name != name {
                renamed.push(format!("{name} → {target_name}"));
            }
            moved += 1;
        }
        let _ = std::fs::remove_dir_all(&src);
    }
    let workspace = dest.to_string_lossy().into_owned();
    db::set_workspace(conn, conv, Some(&workspace))?;
    Ok(Promoted {
        workspace,
        moved,
        renamed,
    })
}

/// Resolves a path the UI names (relative to the chat's folder, or absolute
/// inside it) and refuses anything outside the chat's workspace or scratch.
pub fn resolve_file(
    conn: &Connection,
    data_dir: &Path,
    conv: &str,
    path: &str,
) -> AppResult<PathBuf> {
    let root = existing(conn, data_dir, conv)?
        .ok_or_else(|| AppError::Other("this chat has no files yet".into()))?;
    let p = Path::new(path);
    let full = if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    };
    let canon_root = root.canonicalize()?;
    let canon = full
        .canonicalize()
        .map_err(|_| AppError::Other(format!("{path} does not exist")))?;
    if !canon.starts_with(&canon_root) {
        return Err(AppError::Other(format!(
            "{path} is outside this chat's folder"
        )));
    }
    Ok(canon)
}

/// The most text the artifacts panel reads from one file.
pub const MAX_PANEL_BYTES: u64 = 2 * 1024 * 1024;

/// Reads one of the chat's text files for the artifacts panel: inside the
/// chat's folder only, at most [`MAX_PANEL_BYTES`], and UTF-8 only.
pub fn read_text(conn: &Connection, data_dir: &Path, conv: &str, path: &str) -> AppResult<String> {
    let full = resolve_file(conn, data_dir, conv, path)?;
    let meta = std::fs::metadata(&full)?;
    if !meta.is_file() {
        return Err(AppError::Other(format!("{path} is not a file")));
    }
    if meta.len() > MAX_PANEL_BYTES {
        return Err(AppError::Other(format!(
            "{path} is too large to show here ({} MB)",
            meta.len() / (1024 * 1024)
        )));
    }
    let bytes = std::fs::read(&full)?;
    String::from_utf8(bytes).map_err(|_| AppError::Other(format!("{path} is not a text file")))
}

/// The most bytes the files pane reads from one image.
pub const MAX_PANEL_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

/// The MIME type of an image the files pane can show, from its extension.
pub fn image_mime(path: &str) -> Option<&'static str> {
    let ext = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        _ => return None,
    })
}

/// Reads one of the chat's images for the files pane as a data URL: inside
/// the chat's folder only, at most [`MAX_PANEL_IMAGE_BYTES`].
pub fn read_image(conn: &Connection, data_dir: &Path, conv: &str, path: &str) -> AppResult<String> {
    use base64::Engine;
    let mime = image_mime(path)
        .ok_or_else(|| AppError::Other(format!("{path} is not an image the app can show")))?;
    let full = resolve_file(conn, data_dir, conv, path)?;
    let meta = std::fs::metadata(&full)?;
    if !meta.is_file() {
        return Err(AppError::Other(format!("{path} is not a file")));
    }
    if meta.len() > MAX_PANEL_IMAGE_BYTES {
        return Err(AppError::Other(format!(
            "{path} is too large to show here ({} MB)",
            meta.len() / (1024 * 1024)
        )));
    }
    let bytes = std::fs::read(&full)?;
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// Copies one of the chat's files to `dest` (from a Save dialog).
pub fn save_copy(
    conn: &Connection,
    data_dir: &Path,
    conv: &str,
    path: &str,
    dest: &Path,
) -> AppResult<()> {
    let src = resolve_file(conn, data_dir, conv, path)?;
    if !src.is_file() {
        return Err(AppError::Other(format!("{path} is not a file")));
    }
    std::fs::copy(&src, dest)?;
    Ok(())
}

/// Removes a chat's scratch folder, when the chat goes.
pub fn remove(data_dir: &Path, conv: &str) {
    if let Ok(d) = dir(data_dir, conv) {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScratchSettings {
    /// Remove scratch folders untouched for this many days. 0 keeps them.
    pub retention_days: u32,
}

pub fn load(conn: &Connection) -> AppResult<ScratchSettings> {
    let days = db::get_setting(conn, RETENTION_KEY)?
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0);
    Ok(ScratchSettings {
        retention_days: days,
    })
}

pub fn save(conn: &Connection, s: ScratchSettings) -> AppResult<ScratchSettings> {
    let s = ScratchSettings {
        retention_days: s.retention_days.min(3650),
    };
    db::set_setting(conn, RETENTION_KEY, &s.retention_days.to_string())?;
    Ok(s)
}

fn newest_mtime(dir: &Path) -> SystemTime {
    let mut files = Vec::new();
    walk(dir, dir, &mut files);
    let own = std::fs::metadata(dir)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    files.into_iter().map(|f| f.2).fold(own, SystemTime::max)
}

/// Clears scratch folders whose chat is gone, empty ones, and (with a
/// retention limit) ones untouched for longer than it. Returns how many went.
/// Never touches a folder the user chose: only `<data dir>/scratch/*`.
pub fn prune(conn: &Connection, data_dir: &Path, now: SystemTime) -> AppResult<usize> {
    let settings = load(conn)?;
    let Ok(entries) = std::fs::read_dir(root(data_dir)) else {
        return Ok(0);
    };
    let max_age = (settings.retention_days > 0)
        .then(|| Duration::from_secs(u64::from(settings.retention_days) * 86_400));
    let mut removed = 0;
    for e in entries.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let id = e.file_name().to_string_lossy().into_owned();
        let chat_exists = db::conversation_exists(conn, &id)?;
        let empty = std::fs::read_dir(&p)
            .map(|mut d| d.next().is_none())
            .unwrap_or(false);
        let stale = max_age.is_some_and(|age| {
            now.duration_since(newest_mtime(&p))
                .is_ok_and(|elapsed| elapsed > age)
        });
        if (!chat_exists || empty || stale) && std::fs::remove_dir_all(&p).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);
    impl TempDir {
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn tempdir() -> TempDir {
        let d = std::env::temp_dir().join(format!("oh-scratch-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        TempDir(d)
    }

    fn setup() -> (TempDir, Connection, String) {
        let dir = tempdir();
        let conn = db::open_in_memory().unwrap();
        let c = db::create_conversation(&conn, Some("m".into()), None).unwrap();
        (dir, conn, c.id)
    }

    #[test]
    fn a_chat_without_a_folder_gets_scratch() {
        let (dir, conn, id) = setup();
        let (ws, scratch) = effective(&conn, dir.path(), &id).unwrap();
        assert!(scratch);
        assert!(Path::new(&ws).is_dir());
        assert!(is_scratch(dir.path(), Path::new(&ws)));
        db::set_workspace(&conn, &id, Some("/tmp/mine")).unwrap();
        assert_eq!(
            effective(&conn, dir.path(), &id).unwrap(),
            ("/tmp/mine".into(), false)
        );
    }

    #[test]
    fn refuses_ids_that_are_paths() {
        let dir = tempdir();
        assert!(dir_of(dir.path(), "../etc").is_err());
        assert!(dir_of(dir.path(), "a/b").is_err());
        assert!(dir_of(dir.path(), "").is_err());
    }

    fn dir_of(d: &Path, id: &str) -> AppResult<PathBuf> {
        dir(d, id)
    }

    #[test]
    fn lists_files_newest_first() {
        let (dir, conn, id) = setup();
        let (ws, _) = effective(&conn, dir.path(), &id).unwrap();
        std::fs::create_dir_all(Path::new(&ws).join("images")).unwrap();
        std::fs::write(Path::new(&ws).join("a.svg"), "<svg/>").unwrap();
        std::fs::write(Path::new(&ws).join("images/b.png"), "png!").unwrap();
        let i = info(dir.path(), &id).unwrap();
        assert!(i.exists);
        assert_eq!(i.file_count, 2);
        assert_eq!(i.bytes, 10);
        let mut names: Vec<_> = i.files.iter().map(|f| f.path.as_str()).collect();
        names.sort();
        assert_eq!(names, ["a.svg", "images/b.png"]);
    }

    #[test]
    fn promote_moves_files_and_sets_the_workspace() {
        let (dir, conn, id) = setup();
        let (ws, _) = effective(&conn, dir.path(), &id).unwrap();
        std::fs::write(Path::new(&ws).join("robot.svg"), "<svg/>").unwrap();
        std::fs::create_dir_all(Path::new(&ws).join("images")).unwrap();
        std::fs::write(Path::new(&ws).join("images/x.png"), "png").unwrap();
        let dest = tempdir();
        std::fs::write(dest.path().join("robot.svg"), "theirs").unwrap();
        let out = promote(&conn, dir.path(), &id, dest.path()).unwrap();
        assert_eq!(out.moved, 2);
        assert_eq!(out.renamed, ["robot.svg → robot 2.svg"]);
        assert_eq!(
            std::fs::read_to_string(dest.path().join("robot.svg")).unwrap(),
            "theirs"
        );
        assert_eq!(
            std::fs::read_to_string(dest.path().join("robot 2.svg")).unwrap(),
            "<svg/>"
        );
        assert!(dest.path().join("images/x.png").exists());
        assert!(!Path::new(&ws).exists());
        assert_eq!(
            db::get_workspace(&conn, &id).unwrap().as_deref(),
            Some(dest.path().to_string_lossy().as_ref())
        );
    }

    #[test]
    fn promote_refuses_the_scratch_area() {
        let (dir, conn, id) = setup();
        let (ws, _) = effective(&conn, dir.path(), &id).unwrap();
        assert!(promote(&conn, dir.path(), &id, Path::new(&ws)).is_err());
    }

    #[test]
    fn resolve_file_stays_inside_the_chat_folder() {
        let (dir, conn, id) = setup();
        let (ws, _) = effective(&conn, dir.path(), &id).unwrap();
        std::fs::write(Path::new(&ws).join("a.txt"), "x").unwrap();
        assert!(resolve_file(&conn, dir.path(), &id, "a.txt").is_ok());
        assert!(resolve_file(&conn, dir.path(), &id, "../../t.db").is_err());
        let abs = Path::new(&ws).join("a.txt");
        assert!(resolve_file(&conn, dir.path(), &id, &abs.to_string_lossy()).is_ok());
        let out = dir.path().join("copy.txt");
        save_copy(&conn, dir.path(), &id, "a.txt", &out).unwrap();
        assert_eq!(std::fs::read_to_string(out).unwrap(), "x");
    }

    #[test]
    fn read_text_reads_text_inside_the_folder_only() {
        let (dir, conn, id) = setup();
        let (ws, _) = effective(&conn, dir.path(), &id).unwrap();
        std::fs::write(Path::new(&ws).join("page.html"), "<h1>Hi</h1>").unwrap();
        std::fs::write(Path::new(&ws).join("blob.bin"), [0xff, 0xfe, 0x00]).unwrap();
        std::fs::create_dir(Path::new(&ws).join("sub")).unwrap();
        assert_eq!(
            read_text(&conn, dir.path(), &id, "page.html").unwrap(),
            "<h1>Hi</h1>"
        );
        assert!(read_text(&conn, dir.path(), &id, "blob.bin").is_err());
        assert!(read_text(&conn, dir.path(), &id, "sub").is_err());
        assert!(read_text(&conn, dir.path(), &id, "../../t.db").is_err());
    }

    #[test]
    fn prune_clears_orphans_empties_and_old_folders() {
        let (dir, conn, id) = setup();
        let keep = db::create_conversation(&conn, Some("m".into()), None)
            .unwrap()
            .id;
        let (ws, _) = effective(&conn, dir.path(), &id).unwrap();
        std::fs::write(Path::new(&ws).join("a.txt"), "x").unwrap();
        let (kws, _) = effective(&conn, dir.path(), &keep).unwrap();
        std::fs::write(Path::new(&kws).join("b.txt"), "y").unwrap();
        let empty = db::create_conversation(&conn, Some("m".into()), None)
            .unwrap()
            .id;
        ensure(dir.path(), &empty).unwrap();
        ensure(dir.path(), "gone-chat").unwrap();
        std::fs::write(dir_of(dir.path(), "gone-chat").unwrap().join("z"), "z").unwrap();

        let now = SystemTime::now();
        assert_eq!(prune(&conn, dir.path(), now).unwrap(), 2);
        assert!(Path::new(&ws).exists() && Path::new(&kws).exists());

        save(&conn, ScratchSettings { retention_days: 7 }).unwrap();
        assert_eq!(prune(&conn, dir.path(), now).unwrap(), 0);
        let later = now + Duration::from_secs(8 * 86_400);
        assert_eq!(prune(&conn, dir.path(), later).unwrap(), 2);
        assert!(!Path::new(&ws).exists());
    }

    #[test]
    fn image_mime_by_extension() {
        assert_eq!(image_mime("out/cat.PNG"), Some("image/png"));
        assert_eq!(image_mime("a.jpeg"), Some("image/jpeg"));
        assert_eq!(image_mime("notes.md"), None);
        assert_eq!(image_mime("noext"), None);
    }

    #[test]
    fn read_image_is_a_data_url_inside_the_folder_only() {
        let (dir, conn, id) = setup();
        let (ws, _) = effective(&conn, dir.path(), &id).unwrap();
        std::fs::write(Path::new(&ws).join("dot.png"), [0x89, b'P', b'N', b'G']).unwrap();
        std::fs::write(Path::new(&ws).join("notes.md"), "# hi").unwrap();
        assert_eq!(
            read_image(&conn, dir.path(), &id, "dot.png").unwrap(),
            "data:image/png;base64,iVBORw=="
        );
        assert!(read_image(&conn, dir.path(), &id, "notes.md").is_err());
        assert!(read_image(&conn, dir.path(), &id, "../../x.png").is_err());
    }
}
