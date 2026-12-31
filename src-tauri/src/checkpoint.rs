//! Snapshots of files before `write_file` and `search_replace` change them,
//! and the restore path for "Revert this turn". Snapshots live in SQLite and
//! do not depend on git.

use std::path::{Component, Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::router;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// Workspace-relative path using `/`.
    pub relative: String,
    pub existed: bool,
    pub bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TurnEdit {
    pub message_id: String,
    pub files: Vec<String>,
    pub reverted: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RevertReport {
    pub restored: Vec<String>,
    pub removed: Vec<String>,
    pub skipped: Vec<String>,
    /// Files that changed after this turn. When there are any, nothing was
    /// restored: the person has to say that losing those changes is fine.
    pub changed: Vec<String>,
    pub summary: String,
}

/// Reads the file an edit tool is about to change. `Ok(None)` for other tools.
pub fn capture(workspace: &Path, tool: &str, args: &Value) -> Result<Option<Snapshot>, String> {
    if !router::is_edit(tool) {
        return Ok(None);
    }
    let path = args
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "edit is missing a `path`".to_string())?;
    let abs = crate::tools::resolve(workspace, path)?;
    let root = workspace
        .canonicalize()
        .map_err(|e| format!("workspace folder is not accessible: {e}"))?;
    let relative = crate::ignore::rel_path(&root, &abs);
    if relative.is_empty() || relative == "." {
        return Err("refusing to snapshot the workspace folder itself".into());
    }
    match std::fs::symlink_metadata(&abs) {
        Ok(meta) if meta.file_type().is_symlink() => {
            Err(format!("`{relative}` is a symlink; not snapshotted"))
        }
        Ok(meta) if meta.is_dir() => Err(format!("`{relative}` is a directory")),
        Ok(_) => {
            let bytes = std::fs::read(&abs).map_err(|e| e.to_string())?;
            Ok(Some(Snapshot {
                relative,
                existed: true,
                bytes: Some(bytes),
            }))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Some(Snapshot {
            relative,
            existed: false,
            bytes: None,
        })),
        Err(e) => Err(e.to_string()),
    }
}

/// Stores the first snapshot of `path` in this turn. Later edits keep the original bytes.
pub fn save(
    conn: &Connection,
    conversation_id: &str,
    message_id: &str,
    tool_call_id: &str,
    snap: &Snapshot,
) -> AppResult<()> {
    let already: Option<Option<String>> = conn
        .query_row(
            "SELECT after_hash FROM checkpoints WHERE conversation_id = ?1 AND message_id = ?2 AND path = ?3 LIMIT 1",
            params![conversation_id, message_id, snap.relative],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(after) = already {
        // Someone else changed the file between two edits of this turn.
        if after.is_some_and(|h| h != look_of(snap.bytes.as_deref())) {
            conn.execute(
                "UPDATE checkpoints SET after_hash = ?4
                 WHERE conversation_id = ?1 AND message_id = ?2 AND path = ?3",
                params![conversation_id, message_id, snap.relative, MIXED],
            )?;
        }
        return Ok(());
    }
    conn.execute(
        "INSERT INTO checkpoints (id, conversation_id, message_id, tool_call_id, path, existed, content, reverted, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8)",
        params![
            uuid::Uuid::new_v4().to_string(),
            conversation_id,
            message_id,
            tool_call_id,
            snap.relative,
            snap.existed,
            snap.bytes,
            chrono::Utc::now().to_rfc3339(),
        ],
    )?;
    Ok(())
}

/// `after_hash` for a file that others changed while the turn was running.
const MIXED: &str = "mixed";

/// A short stand-in for a file's contents, or for there being no file.
fn look_of(bytes: Option<&[u8]>) -> String {
    use sha2::{Digest, Sha256};
    bytes.map_or_else(|| "gone".into(), |b| format!("{:x}", Sha256::digest(b)))
}

/// [`look_of`] the file on disk. Anything that isn't a plain file, or can't be
/// read, looks like nothing a turn leaves behind.
fn look_at(workspace: &Path, relative: &str) -> String {
    let Ok(target) = safe_target(workspace, relative) else {
        return "unreadable".into();
    };
    match std::fs::symlink_metadata(&target) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => look_of(None),
        Ok(meta) if meta.is_file() => {
            std::fs::read(&target).map_or_else(|_| "unreadable".into(), |b| look_of(Some(&b)))
        }
        _ => "unreadable".into(),
    }
}

/// Notes what `relative` looks like after an edit, so a later revert can tell
/// whether it has changed since.
pub fn record_after(
    conn: &Connection,
    conversation_id: &str,
    message_id: &str,
    workspace: &Path,
    relative: &str,
) -> AppResult<()> {
    conn.execute(
        "UPDATE checkpoints SET after_hash = ?4
         WHERE conversation_id = ?1 AND message_id = ?2 AND path = ?3
           AND (after_hash IS NULL OR after_hash != ?5)",
        params![
            conversation_id,
            message_id,
            relative,
            look_at(workspace, relative),
            MIXED
        ],
    )?;
    Ok(())
}

pub fn list_turns(conn: &Connection, conversation_id: &str) -> AppResult<Vec<TurnEdit>> {
    let mut stmt = conn.prepare(
        "SELECT message_id, path, reverted FROM checkpoints WHERE conversation_id = ?1 ORDER BY rowid ASC",
    )?;
    let rows = stmt.query_map(params![conversation_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, bool>(2)?,
        ))
    })?;
    let mut turns: Vec<TurnEdit> = Vec::new();
    for row in rows {
        let (message_id, path, reverted) = row?;
        if let Some(turn) = turns.iter_mut().find(|t| t.message_id == message_id) {
            turn.reverted &= reverted;
            if !turn.files.contains(&path) {
                turn.files.push(path);
            }
        } else {
            turns.push(TurnEdit {
                message_id,
                files: vec![path],
                reverted,
            });
        }
    }
    Ok(turns)
}

struct Row {
    rowid: i64,
    after: Option<String>,
    path: String,
    existed: bool,
    content: Option<Vec<u8>>,
}

/// Whether restoring `row` would lose changes made after its turn.
fn changed_since(
    conn: &Connection,
    conversation_id: &str,
    message_id: &str,
    workspace: &Path,
    row: &Row,
) -> AppResult<bool> {
    let now = look_at(workspace, &row.path);
    let restored = look_of(row.existed.then(|| row.content.as_deref().unwrap_or(&[])));
    if now == restored {
        return Ok(false);
    }
    if let Some(after) = &row.after {
        return Ok(*after != now);
    }
    // Saved before the app kept `after_hash`: a later turn's edit still shows.
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM checkpoints
         WHERE conversation_id = ?1 AND message_id != ?2 AND path = ?3
           AND rowid > ?4 AND reverted = 0)",
        params![conversation_id, message_id, row.path, row.rowid],
        |r| r.get(0),
    )?)
}

/// [`revert_turn_with`] as the app first asks for it.
#[cfg(test)]
pub fn revert_turn(
    conn: &Connection,
    conversation_id: &str,
    message_id: &str,
) -> AppResult<RevertReport> {
    revert_turn_with(conn, conversation_id, message_id, false)
}

/// Restores every file this turn changed back to its first snapshot. When any
/// of them has changed since, it changes nothing and lists those, unless
/// `overwrite` says that losing the later changes is fine.
pub fn revert_turn_with(
    conn: &Connection,
    conversation_id: &str,
    message_id: &str,
    overwrite: bool,
) -> AppResult<RevertReport> {
    let role: Option<String> = conn
        .query_row(
            "SELECT role FROM messages WHERE id = ?1 AND conversation_id = ?2",
            params![message_id, conversation_id],
            |r| r.get(0),
        )
        .optional()?;
    if role.as_deref() != Some("user") {
        return Err(AppError::Other(
            "that message is not a turn in this chat".into(),
        ));
    }
    let workspace: Option<String> = conn
        .query_row(
            "SELECT workspace FROM conversations WHERE id = ?1",
            params![conversation_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let Some(workspace) = workspace else {
        return Err(AppError::Other(
            "this chat has no workspace folder to restore into".into(),
        ));
    };
    let workspace = PathBuf::from(workspace);
    let mut stmt = conn.prepare(
        "SELECT path, existed, content, rowid, after_hash FROM checkpoints
         WHERE conversation_id = ?1 AND message_id = ?2 ORDER BY rowid ASC",
    )?;
    let rows = stmt.query_map(params![conversation_id, message_id], |r| {
        Ok(Row {
            path: r.get(0)?,
            existed: r.get(1)?,
            content: r.get(2)?,
            rowid: r.get(3)?,
            after: r.get(4)?,
        })
    })?;
    let mut report = RevertReport {
        restored: Vec::new(),
        removed: Vec::new(),
        skipped: Vec::new(),
        changed: Vec::new(),
        summary: String::new(),
    };
    let mut files: Vec<Row> = Vec::new();
    for row in rows {
        let row = row?;
        if files.iter().any(|f| f.path == row.path) {
            continue;
        }
        if !overwrite && changed_since(conn, conversation_id, message_id, &workspace, &row)? {
            report.changed.push(row.path.clone());
        }
        files.push(row);
    }
    if !report.changed.is_empty() {
        report.summary = format!(
            "Nothing was restored. Changed since this turn: {}.",
            report.changed.join(", ")
        );
        return Ok(report);
    }
    let any = !files.is_empty();
    for row in files {
        match apply(&workspace, &row) {
            Ok(Change::Restored) => {
                mark(conn, conversation_id, message_id, &row.path)?;
                report.restored.push(row.path);
            }
            Ok(Change::Removed) => {
                mark(conn, conversation_id, message_id, &row.path)?;
                report.removed.push(row.path);
            }
            Err(e) => report.skipped.push(format!("{}: {e}", row.path)),
        }
    }
    report.summary = if !any {
        "This turn did not change any files.".into()
    } else {
        summary(&report)
    };
    Ok(report)
}

fn summary(report: &RevertReport) -> String {
    let mut parts = Vec::new();
    if !report.restored.is_empty() {
        let n = report.restored.len();
        parts.push(format!(
            "restored {n} {}",
            if n == 1 { "file" } else { "files" }
        ));
    }
    if !report.removed.is_empty() {
        let n = report.removed.len();
        parts.push(format!(
            "removed {n} new {}",
            if n == 1 { "file" } else { "files" }
        ));
    }
    if !report.skipped.is_empty() {
        let n = report.skipped.len();
        parts.push(format!(
            "skipped {n} {}",
            if n == 1 { "path" } else { "paths" }
        ));
    }
    if parts.is_empty() {
        return "Nothing to restore.".into();
    }
    let mut text = parts.join(" and ");
    if let Some(first) = text.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    text.push('.');
    text
}

fn mark(conn: &Connection, conversation_id: &str, message_id: &str, path: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE checkpoints SET reverted = 1
         WHERE conversation_id = ?1 AND message_id = ?2 AND path = ?3",
        params![conversation_id, message_id, path],
    )?;
    Ok(())
}

enum Change {
    Restored,
    Removed,
}

fn apply(workspace: &Path, row: &Row) -> Result<Change, String> {
    let target = safe_target(workspace, &row.path)?;
    if row.existed {
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if let Ok(meta) = std::fs::symlink_metadata(&target)
            && meta.file_type().is_symlink()
        {
            std::fs::remove_file(&target).map_err(|e| e.to_string())?;
        }
        std::fs::write(&target, row.content.as_deref().unwrap_or(&[]))
            .map_err(|e| e.to_string())?;
        Ok(Change::Restored)
    } else {
        match std::fs::symlink_metadata(&target) {
            Ok(meta) if meta.is_file() || meta.file_type().is_symlink() => {
                std::fs::remove_file(&target).map_err(|e| e.to_string())?;
                Ok(Change::Removed)
            }
            Ok(_) => Err("expected a file".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Change::Removed),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Joins `rel` onto the workspace and refuses absolute paths, `..`, and
/// intermediate symlinks. A symlink at the final component is returned as the
/// link itself so the caller can remove it without touching the target.
fn safe_target(workspace: &Path, rel: &str) -> Result<PathBuf, String> {
    if rel.is_empty() || rel.contains('\0') {
        return Err("empty path".into());
    }
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        return Err("absolute paths are not restored".into());
    }
    let parts: Vec<Component> = rel_path.components().collect();
    if parts.is_empty() {
        return Err("empty path".into());
    }
    for c in &parts {
        match c {
            Component::Normal(_) | Component::CurDir => {}
            _ => return Err("path leaves the workspace".into()),
        }
    }
    let root = workspace
        .canonicalize()
        .map_err(|e| format!("workspace folder is not accessible: {e}"))?;
    let mut acc = root.clone();
    for (i, c) in parts.iter().enumerate() {
        let Component::Normal(part) = c else {
            continue;
        };
        let next = acc.join(part);
        let is_last = i + 1 == parts.len();
        match std::fs::symlink_metadata(&next) {
            Ok(meta) if meta.file_type().is_symlink() => {
                if !is_last {
                    return Err("path goes through a symlink".into());
                }
                if !next.starts_with(&root) {
                    return Err("path leaves the workspace".into());
                }
                return Ok(next);
            }
            Ok(meta) if meta.is_dir() => {
                if is_last {
                    return Err("path is a directory".into());
                }
                acc = next;
            }
            Ok(_) => {
                if !is_last {
                    return Err("path is not a directory".into());
                }
                acc = next;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                acc = next;
                for c in &parts[i + 1..] {
                    let Component::Normal(part) = c else {
                        continue;
                    };
                    acc = acc.join(part);
                }
                break;
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    if acc.starts_with(&root) {
        Ok(acc)
    } else {
        Err("path leaves the workspace".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{self, MessageExtras};
    use serde_json::json;

    fn workspace() -> PathBuf {
        let d = std::env::temp_dir().join(format!("oh-ck-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn turn(conn: &Connection, ws: &Path) -> (String, String) {
        let c = db::create_conversation(conn, None, Some(ws.to_string_lossy().into())).unwrap();
        let m = db::insert_message(conn, &c.id, "user", "edit it", None).unwrap();
        (c.id, m.id)
    }

    #[test]
    fn snapshots_modified_and_new_files_and_reverts_them() {
        let ws = workspace();
        std::fs::write(ws.join("keep.txt"), b"original").unwrap();
        let conn = db::open_in_memory().unwrap();
        let (conv, msg) = turn(&conn, &ws);

        let existing = capture(&ws, "search_replace", &json!({"path": "keep.txt"}))
            .unwrap()
            .unwrap();
        assert!(existing.existed);
        assert_eq!(existing.bytes.as_deref(), Some(&b"original"[..]));
        save(&conn, &conv, &msg, "c1", &existing).unwrap();

        std::fs::write(ws.join("keep.txt"), b"changed").unwrap();
        // A second edit in the same turn must keep the original bytes.
        let again = capture(&ws, "write_file", &json!({"path": "./keep.txt"}))
            .unwrap()
            .unwrap();
        save(&conn, &conv, &msg, "c2", &again).unwrap();

        let created = capture(&ws, "write_file", &json!({"path": "sub/new.txt"}))
            .unwrap()
            .unwrap();
        assert!(!created.existed);
        assert!(created.bytes.is_none());
        save(&conn, &conv, &msg, "c3", &created).unwrap();
        std::fs::create_dir_all(ws.join("sub")).unwrap();
        std::fs::write(ws.join("sub/new.txt"), b"brand new").unwrap();

        assert!(
            capture(&ws, "read_file", &json!({"path": "keep.txt"}))
                .unwrap()
                .is_none()
        );

        let report = revert_turn(&conn, &conv, &msg).unwrap();
        assert_eq!(std::fs::read(ws.join("keep.txt")).unwrap(), b"original");
        assert!(!ws.join("sub/new.txt").exists());
        assert_eq!(report.restored, vec!["keep.txt".to_string()]);
        assert_eq!(report.removed, vec!["sub/new.txt".to_string()]);
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        assert!(report.summary.contains("Restored 1 file"));
        assert!(report.summary.contains("removed 1 new file"));

        let turns = list_turns(&conn, &conv).unwrap();
        assert_eq!(turns.len(), 1);
        assert!(turns[0].reverted);
        assert_eq!(turns[0].files.len(), 2);

        // Restoring again is safe once the new file is already gone.
        let again = revert_turn(&conn, &conv, &msg).unwrap();
        assert_eq!(std::fs::read(ws.join("keep.txt")).unwrap(), b"original");
        assert!(again.removed.contains(&"sub/new.txt".to_string()));

        let _ = std::fs::remove_dir_all(&ws);
    }

    /// One edit of a turn, the way the agent makes it.
    fn edit(conn: &Connection, ws: &Path, conv: &str, msg: &str, path: &str, text: &str) {
        let snap = capture(ws, "write_file", &json!({"path": path}))
            .unwrap()
            .unwrap();
        save(conn, conv, msg, "c", &snap).unwrap();
        std::fs::write(ws.join(path), text).unwrap();
        record_after(conn, conv, msg, ws, path).unwrap();
    }

    #[test]
    fn asks_before_losing_changes_made_after_the_turn() {
        let ws = workspace();
        let read = |p: &str| std::fs::read_to_string(ws.join(p)).unwrap();
        std::fs::write(ws.join("a.txt"), "original").unwrap();
        std::fs::write(ws.join("b.txt"), "original").unwrap();
        let conn = db::open_in_memory().unwrap();
        let (conv, msg) = turn(&conn, &ws);
        for path in ["a.txt", "b.txt", "new.txt"] {
            edit(&conn, &ws, &conv, &msg, path, "agent");
        }
        std::fs::write(ws.join("a.txt"), "mine").unwrap();
        std::fs::write(ws.join("new.txt"), "mine too").unwrap();

        // Nothing moves, not even the file that is as the turn left it.
        let report = revert_turn(&conn, &conv, &msg).unwrap();
        assert_eq!(report.changed, ["a.txt", "new.txt"]);
        assert!(report.restored.is_empty() && report.removed.is_empty());
        assert_eq!(
            (read("a.txt"), read("b.txt"), read("new.txt")),
            ("mine".into(), "agent".into(), "mine too".into())
        );
        assert!(!list_turns(&conn, &conv).unwrap()[0].reverted);

        let report = revert_turn_with(&conn, &conv, &msg, true).unwrap();
        assert!(report.changed.is_empty());
        assert_eq!(read("a.txt"), "original");
        assert!(!ws.join("new.txt").exists());
        // Already as it was: nothing to lose, so nothing to ask.
        assert!(revert_turn(&conn, &conv, &msg).unwrap().changed.is_empty());
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn a_later_turn_counts_as_a_change_even_for_old_snapshots() {
        for old in [false, true] {
            let ws = workspace();
            std::fs::write(ws.join("a.txt"), "original").unwrap();
            let conn = db::open_in_memory().unwrap();
            let (conv, first) = turn(&conn, &ws);
            edit(&conn, &ws, &conv, &first, "a.txt", "one");
            let second = db::insert_message(&conn, &conv, "user", "more", None).unwrap();
            edit(&conn, &ws, &conv, &second.id, "a.txt", "two");
            if old {
                conn.execute("UPDATE checkpoints SET after_hash = NULL", [])
                    .unwrap();
            }
            let report = revert_turn(&conn, &conv, &first).unwrap();
            assert_eq!(report.changed, ["a.txt"]);
            // Newest first needs no question.
            for msg in [&second.id, &first] {
                let report = revert_turn(&conn, &conv, msg).unwrap();
                assert!(report.changed.is_empty(), "{report:?}");
            }
            assert_eq!(
                std::fs::read_to_string(ws.join("a.txt")).unwrap(),
                "original"
            );
            let _ = std::fs::remove_dir_all(&ws);
        }
    }

    #[test]
    fn snapshots_from_before_the_upgrade_still_revert() {
        let ws = workspace();
        std::fs::write(ws.join("a.txt"), "agent").unwrap();
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::migrate_to(&conn, 56).unwrap();
        let (conv, msg) = turn(&conn, &ws);
        let snap = Snapshot {
            relative: "a.txt".into(),
            existed: true,
            bytes: Some(b"original".to_vec()),
        };
        conn.execute(
            "INSERT INTO checkpoints (id, conversation_id, message_id, tool_call_id, path, existed, content, reverted, created_at)
             VALUES ('k', ?1, ?2, 'c', ?3, 1, ?4, 0, 'then')",
            params![conv, msg, snap.relative, snap.bytes],
        )
        .unwrap();
        db::migrate(&conn).unwrap();
        let report = revert_turn(&conn, &conv, &msg).unwrap();
        assert_eq!(report.restored, ["a.txt"]);
        assert_eq!(
            std::fs::read_to_string(ws.join("a.txt")).unwrap(),
            "original"
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn an_edit_of_yours_during_the_turn_is_not_lost_silently() {
        let ws = workspace();
        std::fs::write(ws.join("a.txt"), "original").unwrap();
        let conn = db::open_in_memory().unwrap();
        let (conv, msg) = turn(&conn, &ws);
        edit(&conn, &ws, &conv, &msg, "a.txt", "one");
        std::fs::write(ws.join("a.txt"), "one and mine").unwrap();
        edit(&conn, &ws, &conv, &msg, "a.txt", "two and mine");
        let report = revert_turn(&conn, &conv, &msg).unwrap();
        assert_eq!(report.changed, ["a.txt"]);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn refuses_paths_that_leave_the_workspace() {
        let ws = workspace();
        let outside = std::env::temp_dir().join(format!("oh-ck-out-{}", uuid::Uuid::new_v4()));
        std::fs::write(&outside, b"secret").unwrap();
        let conn = db::open_in_memory().unwrap();
        let (conv, msg) = turn(&conn, &ws);
        conn.execute(
            "INSERT INTO checkpoints (id, conversation_id, message_id, tool_call_id, path, existed, content, reverted, created_at)
             VALUES ('x', ?1, ?2, 't', '../secret', 1, ?3, 0, 'now')",
            params![conv, msg, b"pwned".to_vec()],
        )
        .unwrap();
        // The stored path is relative to the workspace, but also plant an absolute one.
        conn.execute(
            "INSERT INTO checkpoints (id, conversation_id, message_id, tool_call_id, path, existed, content, reverted, created_at)
             VALUES ('y', ?1, ?2, 't', ?3, 1, ?4, 0, 'now')",
            params![conv, msg, outside.to_string_lossy().to_string(), b"pwned".to_vec()],
        )
        .unwrap();

        let report = revert_turn(&conn, &conv, &msg).unwrap();
        assert_eq!(std::fs::read(&outside).unwrap(), b"secret");
        assert_eq!(report.skipped.len(), 2, "{:?}", report.skipped);
        assert!(report.restored.is_empty());
        let turns = list_turns(&conn, &conv).unwrap();
        assert!(!turns[0].reverted);

        let other = db::insert_message_with(
            &conn,
            &conv,
            "assistant",
            "no",
            None,
            MessageExtras::default(),
        )
        .unwrap();
        assert!(revert_turn(&conn, &conv, &other.id).is_err());

        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_file(&outside);
    }

    #[cfg(unix)]
    #[test]
    fn replaces_an_escaping_symlink_without_writing_through_it() {
        let ws = workspace();
        let outside = std::env::temp_dir().join(format!("oh-ck-link-{}", uuid::Uuid::new_v4()));
        std::fs::write(&outside, b"untouched").unwrap();
        std::os::unix::fs::symlink(&outside, ws.join("link.txt")).unwrap();
        let conn = db::open_in_memory().unwrap();
        let (conv, msg) = turn(&conn, &ws);
        save(
            &conn,
            &conv,
            &msg,
            "c",
            &Snapshot {
                relative: "link.txt".into(),
                existed: true,
                bytes: Some(b"restored".to_vec()),
            },
        )
        .unwrap();
        let report = revert_turn(&conn, &conv, &msg).unwrap();
        assert_eq!(report.restored, vec!["link.txt".to_string()]);
        assert_eq!(std::fs::read(&outside).unwrap(), b"untouched");
        assert_eq!(std::fs::read(ws.join("link.txt")).unwrap(), b"restored");
        assert!(
            !std::fs::symlink_metadata(ws.join("link.txt"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_file(&outside);
    }
}
