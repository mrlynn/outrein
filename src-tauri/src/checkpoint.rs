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
    let already: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM checkpoints WHERE conversation_id = ?1 AND message_id = ?2 AND path = ?3 LIMIT 1",
            params![conversation_id, message_id, snap.relative],
            |r| r.get(0),
        )
        .optional()?;
    if already.is_some() {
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
    path: String,
    existed: bool,
    content: Option<Vec<u8>>,
}

/// Restores every file this turn changed back to its first snapshot.
pub fn revert_turn(
    conn: &Connection,
    conversation_id: &str,
    message_id: &str,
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
        "SELECT path, existed, content FROM checkpoints
         WHERE conversation_id = ?1 AND message_id = ?2 ORDER BY rowid ASC",
    )?;
    let rows = stmt.query_map(params![conversation_id, message_id], |r| {
        Ok(Row {
            path: r.get(0)?,
            existed: r.get(1)?,
            content: r.get(2)?,
        })
    })?;
    let mut report = RevertReport {
        restored: Vec::new(),
        removed: Vec::new(),
        skipped: Vec::new(),
        summary: String::new(),
    };
    let mut seen = Vec::new();
    let mut any = false;
    for row in rows {
        let row = row?;
        any = true;
        if seen.contains(&row.path) {
            continue;
        }
        seen.push(row.path.clone());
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
