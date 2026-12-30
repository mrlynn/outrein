//! Pending file edits. In review mode, `write_file` and `search_replace` update
//! an overlay instead of the workspace. Reads later in the turn see that
//! overlay. The user then applies or rejects the whole changeset, one file,
//! or individual hunks. Applied files are snapshotted in the checkpoint table
//! so "Revert this turn" can still undo them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::checkpoint::{self, Snapshot};
use crate::diff::{self, DiffHunk};
use crate::error::{AppError, AppResult};
use crate::profiles::Profile;
use crate::router;
use crate::tools::{self, ReadThrough, ShellPolicy};
use crate::verify;

/// Chat override wins. With no override, the profile decides. The default is off.
pub fn enabled(profile: Option<&Profile>, chat_override: Option<bool>) -> bool {
    match chat_override {
        Some(on) => on,
        None => profile.is_some_and(|p| p.review_edits),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedFile {
    pub relative: String,
    pub existed: bool,
    pub original: String,
    pub proposed: String,
    pub binary: bool,
    /// The copy no longer has this path (a bake-off run deleted it).
    pub deleted: bool,
}

/// Files a turn has edited but not written yet.
#[derive(Debug, Default, Clone)]
pub struct Overlay {
    files: BTreeMap<String, StagedFile>,
}

impl Overlay {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub fn clear(&mut self) {
        self.files.clear();
    }

    pub fn files(&self) -> impl Iterator<Item = &StagedFile> {
        self.files.values()
    }

    #[cfg(test)]
    pub fn get(&self, rel: &str) -> Option<&StagedFile> {
        self.files.get(rel)
    }

    /// Unified diff of the edit that is about to be staged, against the
    /// overlay when this path was already staged and against disk otherwise.
    pub fn preview(&self, workspace: &Path, tool: &str, args: &Value) -> Option<String> {
        if !router::is_edit(tool) {
            return None;
        }
        match self.plan(workspace, tool, args) {
            Ok(plan) => Some(plan.diff),
            Err(e) => Some(e),
        }
    }

    /// Records an edit. The workspace is not modified.
    pub fn stage(&mut self, workspace: &Path, tool: &str, args: &Value) -> Result<String, String> {
        let plan = self.plan(workspace, tool, args)?;
        if plan.unchanged {
            self.files.remove(&plan.file.relative);
            return Ok(plan.message);
        }
        let message = plan.message;
        self.files.insert(plan.file.relative.clone(), plan.file);
        Ok(message)
    }

    fn plan(&self, workspace: &Path, tool: &str, args: &Value) -> Result<Plan, String> {
        let path = arg_str(args, "path").ok_or_else(|| "edit is missing a `path`".to_string())?;
        let snap = checkpoint::capture(
            workspace,
            "write_file",
            &serde_json::json!({ "path": path }),
        )?
        .ok_or_else(|| "edit is missing a `path`".to_string())?;
        let prior = self.files.get(&snap.relative);
        let (existed, original, binary) = if let Some(prev) = prior {
            (prev.existed, prev.original.clone(), prev.binary)
        } else {
            decode_original(&snap)
        };
        let current = if let Some(prev) = prior {
            prev.proposed.clone()
        } else if binary {
            String::new()
        } else {
            original.clone()
        };
        let proposed = match tool {
            "write_file" => {
                let content = args
                    .get("content")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "needs a workspace, a `path` and `content`".to_string())?;
                content.to_string()
            }
            "search_replace" => {
                if binary {
                    return Err(format!(
                        "`{}` is a binary file and cannot be edited as text.",
                        snap.relative
                    ));
                }
                let on_overlay = prior.is_some();
                if !existed && !on_overlay {
                    return Err(format!(
                        "`{}` does not exist. Use write_file to create it.",
                        snap.relative
                    ));
                }
                let old = args
                    .get("old_string")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "needs `old_string` and `new_string`".to_string())?;
                let new = args
                    .get("new_string")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "needs `old_string` and `new_string`".to_string())?;
                replace_once(&snap.relative, &current, old, new)?
            }
            other => return Err(format!("`{other}` is not a file edit")),
        };
        let unchanged = !binary && proposed == original;
        let diff = if binary {
            format!(
                "`{}` is a binary file. The staged text is {} bytes.",
                snap.relative,
                proposed.len()
            )
        } else {
            diff::unified(&snap.relative, &original, &proposed, existed)
        };
        let kind = if existed { "edit to" } else { "new file" };
        let message = if unchanged {
            format!("No changes to `{}`.", snap.relative)
        } else {
            format!(
                "Staged {kind} `{}` for review ({} bytes). It is not on disk yet. Later reads in this turn see the staged file.",
                snap.relative,
                proposed.len()
            )
        };
        Ok(Plan {
            unchanged,
            message,
            diff,
            file: StagedFile {
                relative: snap.relative,
                existed,
                original,
                proposed,
                binary,
                deleted: false,
            },
        })
    }
}

struct Plan {
    unchanged: bool,
    message: String,
    diff: String,
    file: StagedFile,
}

impl ReadThrough for Overlay {
    fn staged(&self, rel: &str) -> Option<String> {
        self.files.get(rel).map(|f| f.proposed.clone())
    }

    fn staged_paths(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }
}

fn decode_original(snap: &Snapshot) -> (bool, String, bool) {
    if !snap.existed {
        return (false, String::new(), false);
    }
    match &snap.bytes {
        Some(bytes) => match String::from_utf8(bytes.clone()) {
            Ok(text) => (true, text, false),
            Err(_) => (true, String::new(), true),
        },
        None => (true, String::new(), false),
    }
}

fn replace_once(rel: &str, text: &str, old: &str, new: &str) -> Result<String, String> {
    if old.is_empty() {
        return Err("`old_string` is empty".into());
    }
    if old == new {
        return Err("`old_string` and `new_string` are the same".into());
    }
    match text.matches(old).count() {
        0 => Err(format!(
            "`old_string` was not found in `{rel}`. Read the file and copy the exact text, including spaces and line breaks."
        )),
        1 => Ok(text.replacen(old, new, 1)),
        n => Err(format!(
            "`old_string` matched {n} times in `{rel}`. Include more surrounding lines so the snippet is unique."
        )),
    }
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChangesetFileView {
    pub path: String,
    pub existed: bool,
    pub status: String,
    pub binary: bool,
    pub deleted: bool,
    pub additions: u32,
    pub deletions: u32,
    pub hunks: Vec<DiffHunk>,
    pub unified: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChangesetView {
    pub id: String,
    pub conversation_id: Option<String>,
    pub message_id: Option<String>,
    pub workspace: String,
    pub source: String,
    pub status: String,
    pub additions: u32,
    pub deletions: u32,
    pub files: Vec<ChangesetFileView>,
    pub verify_command: Option<String>,
    pub verify_ok: Option<bool>,
    pub verify_output: Option<String>,
    pub feedback: Option<String>,
    /// Short id of the commit made on apply.
    pub commit_sha: Option<String>,
    /// Why the commit on apply failed. The files were still written.
    pub commit_error: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileChoice {
    pub path: String,
    /// Hunk indexes to write. Omitted hunks are rejected.
    pub apply_hunks: Vec<u32>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChangesetDecision {
    pub files: Vec<FileChoice>,
    /// When set and the workspace is a git repository, the applied files are
    /// committed with this message. Nothing else that is staged is included.
    #[serde(default)]
    pub commit_message: Option<String>,
}

impl ChangesetDecision {
    pub fn reject_all() -> Self {
        Self {
            files: Vec::new(),
            commit_message: None,
        }
    }

    pub fn apply_all(view: &ChangesetView) -> Self {
        Self {
            files: view
                .files
                .iter()
                .map(|f| FileChoice {
                    path: f.path.clone(),
                    apply_hunks: f.hunks.iter().map(|h| h.index).collect(),
                })
                .collect(),
            commit_message: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveOutcome {
    pub view: ChangesetView,
    pub applied_any: bool,
    pub rejected_any: bool,
    /// Present when at least one hunk was rejected. The agent feeds this back.
    pub feedback: Option<String>,
}

struct RowFile {
    path: String,
    existed: bool,
    original: String,
    proposed: String,
    binary: bool,
    deleted: bool,
    status: String,
}

struct Header {
    id: String,
    conversation_id: Option<String>,
    message_id: Option<String>,
    workspace: String,
    source: String,
    status: String,
    verify_command: Option<String>,
    verify_ok: Option<bool>,
    verify_output: Option<String>,
    feedback: Option<String>,
    commit_sha: Option<String>,
    commit_error: Option<String>,
}

pub struct NewChangeset {
    pub conversation_id: Option<String>,
    pub message_id: Option<String>,
    pub workspace: String,
    pub source: String,
    pub bakeoff_run_id: Option<String>,
    pub verify_command: Option<String>,
    pub files: Vec<StagedFile>,
}

pub fn insert(conn: &Connection, cs: NewChangeset) -> AppResult<ChangesetView> {
    if cs.files.is_empty() {
        return Err(AppError::Other("the changeset has no files".into()));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO changesets (id, conversation_id, message_id, workspace, source, bakeoff_run_id, status, verify_command, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', ?7, ?8)",
        params![
            id,
            cs.conversation_id,
            cs.message_id,
            cs.workspace,
            cs.source,
            cs.bakeoff_run_id,
            cs.verify_command,
            now,
        ],
    )?;
    for file in &cs.files {
        conn.execute(
            "INSERT INTO changeset_files (id, changeset_id, path, existed, original, proposed, binary, deleted, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'pending')",
            params![
                uuid::Uuid::new_v4().to_string(),
                id,
                file.relative,
                file.existed,
                file.original,
                file.proposed,
                file.binary,
                file.deleted,
            ],
        )?;
    }
    load(conn, &id)
}

pub fn load(conn: &Connection, id: &str) -> AppResult<ChangesetView> {
    let header = header(conn, id)?;
    let files = files_of(conn, id)?;
    Ok(assemble(header, files))
}

pub fn pending_for(conn: &Connection, conversation_id: &str) -> AppResult<Option<ChangesetView>> {
    let id: Option<String> = conn
        .query_row(
            "SELECT id FROM changesets WHERE conversation_id = ?1 AND status = 'pending' ORDER BY created_at DESC LIMIT 1",
            params![conversation_id],
            |r| r.get(0),
        )
        .optional()?;
    match id {
        Some(id) => Ok(Some(load(conn, &id)?)),
        None => Ok(None),
    }
}

fn header(conn: &Connection, id: &str) -> AppResult<Header> {
    conn.query_row(
        "SELECT id, conversation_id, message_id, workspace, source, status, verify_command, verify_ok, verify_output, feedback,
                commit_sha, commit_error
         FROM changesets WHERE id = ?1",
        params![id],
        |r| {
            let verify_ok: Option<i64> = r.get(7)?;
            Ok(Header {
                id: r.get(0)?,
                conversation_id: r.get(1)?,
                message_id: r.get(2)?,
                workspace: r.get(3)?,
                source: r.get(4)?,
                status: r.get(5)?,
                verify_command: r.get(6)?,
                verify_ok: verify_ok.map(|n| n != 0),
                verify_output: r.get(8)?,
                feedback: r.get(9)?,
                commit_sha: r.get(10)?,
                commit_error: r.get(11)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| AppError::Other("no such changeset".into()))
}

fn files_of(conn: &Connection, id: &str) -> AppResult<Vec<RowFile>> {
    let mut stmt = conn.prepare(
        "SELECT path, existed, original, proposed, binary, deleted, status FROM changeset_files
         WHERE changeset_id = ?1 ORDER BY path ASC",
    )?;
    let rows = stmt.query_map(params![id], |r| {
        Ok(RowFile {
            path: r.get(0)?,
            existed: r.get(1)?,
            original: r.get(2)?,
            proposed: r.get(3)?,
            binary: r.get(4)?,
            deleted: r.get(5)?,
            status: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn assemble(header: Header, files: Vec<RowFile>) -> ChangesetView {
    let files: Vec<ChangesetFileView> = files.into_iter().map(file_view).collect();
    let additions = files.iter().map(|f| f.additions).sum();
    let deletions = files.iter().map(|f| f.deletions).sum();
    ChangesetView {
        id: header.id,
        conversation_id: header.conversation_id,
        message_id: header.message_id,
        workspace: header.workspace,
        source: header.source,
        status: header.status,
        additions,
        deletions,
        files,
        verify_command: header.verify_command,
        verify_ok: header.verify_ok,
        verify_output: header.verify_output,
        feedback: header.feedback,
        commit_sha: header.commit_sha,
        commit_error: header.commit_error,
    }
}

fn file_view(file: RowFile) -> ChangesetFileView {
    if file.binary {
        let additions = file.proposed.lines().count() as u32;
        return ChangesetFileView {
            path: file.path.clone(),
            existed: file.existed,
            status: file.status,
            binary: true,
            deleted: false,
            additions,
            deletions: 0,
            hunks: vec![DiffHunk {
                index: 0,
                header: "@@ binary @@".into(),
                body: format!(
                    "Binary file replaced with {} bytes of text.\n",
                    file.proposed.len()
                ),
                additions,
                deletions: 0,
            }],
            unified: format!(
                "`{}` is a binary file. Applying this replaces it with the staged text.",
                file.path
            ),
        };
    }
    let proposed = if file.deleted {
        String::new()
    } else {
        file.proposed.clone()
    };
    let diff = diff::file_diff(&file.path, &file.original, &proposed, file.existed);
    ChangesetFileView {
        path: file.path,
        existed: file.existed,
        status: file.status,
        binary: false,
        deleted: file.deleted,
        additions: diff.additions,
        deletions: diff.deletions,
        hunks: diff.hunks,
        unified: diff.unified,
    }
}

enum DiskChange {
    Leave,
    Replace(String),
    Remove,
}

struct Applied {
    status: String,
    write: DiskChange,
    rejected_hunks: Vec<DiffHunk>,
    unified: String,
}

fn decide_file(file: &RowFile, accept: &[u32]) -> Applied {
    let view = file_view(RowFile {
        path: file.path.clone(),
        existed: file.existed,
        original: file.original.clone(),
        proposed: file.proposed.clone(),
        binary: file.binary,
        deleted: file.deleted,
        status: file.status.clone(),
    });
    let chosen: Vec<u32> = accept
        .iter()
        .copied()
        .filter(|i| view.hunks.iter().any(|h| h.index == *i))
        .collect();
    let rejected_hunks: Vec<DiffHunk> = view
        .hunks
        .iter()
        .filter(|h| !chosen.contains(&h.index))
        .cloned()
        .collect();
    if file.binary {
        let write = if chosen.contains(&0) {
            DiskChange::Replace(file.proposed.clone())
        } else {
            DiskChange::Leave
        };
        let status = if chosen.contains(&0) {
            "applied"
        } else {
            "rejected"
        };
        return Applied {
            status: status.into(),
            write,
            rejected_hunks,
            unified: view.unified,
        };
    }
    let proposed = if file.deleted {
        ""
    } else {
        file.proposed.as_str()
    };
    if view.hunks.is_empty() {
        return Applied {
            status: "applied".into(),
            write: DiskChange::Leave,
            rejected_hunks,
            unified: view.unified,
        };
    }
    if chosen.is_empty() {
        return Applied {
            status: "rejected".into(),
            write: DiskChange::Leave,
            rejected_hunks,
            unified: view.unified,
        };
    }
    let text = diff::apply_hunks(&file.original, proposed, &chosen);
    let all = chosen.len() == view.hunks.len();
    if file.deleted && text.is_empty() {
        return Applied {
            status: "applied".into(),
            write: DiskChange::Remove,
            rejected_hunks,
            unified: view.unified,
        };
    }
    if text == file.original || (!file.existed && text.is_empty()) {
        return Applied {
            status: "rejected".into(),
            write: DiskChange::Leave,
            rejected_hunks,
            unified: view.unified,
        };
    }
    Applied {
        status: if all { "applied" } else { "partial" }.into(),
        write: DiskChange::Replace(text),
        rejected_hunks,
        unified: view.unified,
    }
}

/// Writes the accepted hunks and records what was rejected. Does not run verify.
pub fn resolve(
    conn: &Connection,
    id: &str,
    decision: &ChangesetDecision,
) -> AppResult<ResolveOutcome> {
    let header = header(conn, id)?;
    if header.status != "pending" {
        return Err(AppError::Other("this changeset is already resolved".into()));
    }
    let files = files_of(conn, id)?;
    let workspace = PathBuf::from(&header.workspace);
    let mut applied_any = false;
    let mut rejected_any = false;
    let mut notes = Vec::new();
    let mut written: Vec<String> = Vec::new();
    for file in &files {
        let accept = decision
            .files
            .iter()
            .find(|c| c.path == file.path)
            .map(|c| c.apply_hunks.clone())
            .unwrap_or_default();
        let applied = decide_file(file, &accept);
        if !applied.rejected_hunks.is_empty() {
            rejected_any = true;
            notes.push(reject_note(file, &applied));
        }
        match &applied.write {
            DiskChange::Leave => {}
            DiskChange::Replace(text) => {
                snapshot_then_write(conn, &header, &workspace, file, text)?;
                applied_any = true;
                written.push(file.path.clone());
            }
            DiskChange::Remove => {
                snapshot_then_remove(conn, &header, &workspace, file)?;
                applied_any = true;
                written.push(file.path.clone());
            }
        }
        let hunks_json = serde_json::to_string(&accept).unwrap_or_else(|_| "[]".into());
        let result = match &applied.write {
            DiskChange::Replace(text) => Some(text.clone()),
            _ => None,
        };
        conn.execute(
            "UPDATE changeset_files SET status = ?1, applied_hunks = ?2, result_text = ?3
             WHERE changeset_id = ?4 AND path = ?5",
            params![applied.status, hunks_json, result, id, file.path],
        )?;
    }
    let status = if !applied_any && rejected_any {
        "rejected"
    } else if applied_any && rejected_any {
        "partial"
    } else if applied_any {
        "applied"
    } else if rejected_any {
        "rejected"
    } else {
        "applied"
    };
    let feedback = if notes.is_empty() {
        None
    } else {
        Some(feedback_text(applied_any, &notes))
    };
    conn.execute(
        "UPDATE changesets SET status = ?1, feedback = ?2, resolved_at = ?3 WHERE id = ?4",
        params![status, feedback, chrono::Utc::now().to_rfc3339(), id],
    )?;
    if let Some(message) = decision
        .commit_message
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
        && !written.is_empty()
    {
        // A failed commit leaves the files written: say why, and go on.
        let (sha, error) = match crate::git::commit_paths(&workspace, &written, message) {
            Ok(sha) => (Some(sha), None),
            Err(err) => (None, Some(err)),
        };
        conn.execute(
            "UPDATE changesets SET commit_sha = ?1, commit_error = ?2 WHERE id = ?3",
            params![sha, error, id],
        )?;
    }
    let view = load(conn, id)?;
    Ok(ResolveOutcome {
        view,
        applied_any,
        rejected_any,
        feedback,
    })
}

fn reject_note(file: &RowFile, applied: &Applied) -> String {
    let mut text = format!("## {}\n", file.path);
    if applied.status == "rejected" {
        text.push_str("Rejected the whole file. It was not changed.\n");
        if !applied.unified.is_empty() {
            text.push_str(&applied.unified);
            if !applied.unified.ends_with('\n') {
                text.push('\n');
            }
        }
        return text;
    }
    text.push_str("Rejected these hunks (the rest was written):\n");
    for hunk in &applied.rejected_hunks {
        text.push_str(&hunk.header);
        text.push('\n');
        text.push_str(&hunk.body);
    }
    text
}

pub fn feedback_text(applied_any: bool, notes: &[String]) -> String {
    let lead = if applied_any {
        "The user reviewed your pending changeset. Some edits were applied to disk. \
         Rejected edits were not written. Revise the rejected parts, and do not repeat a rejected hunk unchanged."
    } else {
        "The user rejected this changeset. Nothing was written to disk. \
         Revise your approach, and do not repeat a rejected hunk unchanged."
    };
    let mut text = lead.to_string();
    text.push('\n');
    for note in notes {
        text.push('\n');
        text.push_str(note);
    }
    text
}

fn snapshot_then_write(
    conn: &Connection,
    header: &Header,
    workspace: &Path,
    file: &RowFile,
    text: &str,
) -> AppResult<()> {
    save_checkpoint(conn, header, workspace, file)?;
    let abs = tools::resolve(workspace, &file.path).map_err(AppError::Other)?;
    if let Some(parent) = abs.parent() {
        std::fs::create_dir_all(parent).map_err(|e| AppError::Other(e.to_string()))?;
    }
    std::fs::write(&abs, text).map_err(|e| AppError::Other(e.to_string()))?;
    record_after(conn, header, workspace, file)
}

/// Notes what the file looks like now, for "Revert this turn".
fn record_after(
    conn: &Connection,
    header: &Header,
    workspace: &Path,
    file: &RowFile,
) -> AppResult<()> {
    match (&header.conversation_id, &header.message_id) {
        (Some(conv), Some(msg)) => checkpoint::record_after(conn, conv, msg, workspace, &file.path),
        _ => Ok(()),
    }
}

fn snapshot_then_remove(
    conn: &Connection,
    header: &Header,
    workspace: &Path,
    file: &RowFile,
) -> AppResult<()> {
    save_checkpoint(conn, header, workspace, file)?;
    let abs = tools::resolve(workspace, &file.path).map_err(AppError::Other)?;
    match std::fs::remove_file(&abs) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(AppError::Other(e.to_string())),
    }
    record_after(conn, header, workspace, file)
}

fn save_checkpoint(
    conn: &Connection,
    header: &Header,
    workspace: &Path,
    file: &RowFile,
) -> AppResult<()> {
    let (Some(conv), Some(msg)) = (&header.conversation_id, &header.message_id) else {
        return Ok(());
    };
    // Capture from disk so a binary file keeps its original bytes.
    let snap = match checkpoint::capture(
        workspace,
        "write_file",
        &serde_json::json!({ "path": file.path }),
    ) {
        Ok(Some(snap)) => snap,
        Ok(None) => Snapshot {
            relative: file.path.clone(),
            existed: file.existed,
            bytes: if file.existed {
                Some(file.original.clone().into_bytes())
            } else {
                None
            },
        },
        Err(_) => Snapshot {
            relative: file.path.clone(),
            existed: file.existed,
            bytes: if file.existed {
                Some(file.original.clone().into_bytes())
            } else {
                None
            },
        },
    };
    checkpoint::save(conn, conv, msg, "changeset", &snap)
}

pub fn save_verify(conn: &Connection, id: &str, ok: bool, output: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE changesets SET verify_ok = ?1, verify_output = ?2 WHERE id = ?3",
        params![ok, output, id],
    )?;
    Ok(())
}

/// Runs the profile verify command in `workspace` and stores the result.
#[cfg(test)]
pub async fn verify_now(
    conn: &Connection,
    id: &str,
    shell: ShellPolicy,
) -> AppResult<Option<(bool, String)>> {
    let header = header(conn, id)?;
    let Some(command) = header
        .verify_command
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    let workspace = PathBuf::from(&header.workspace);
    let (ok, output) = run_verify_command(&workspace, command, shell).await;
    save_verify(conn, id, ok, &output)?;
    Ok(Some((ok, output)))
}

pub async fn run_verify_command(
    workspace: &Path,
    command: &str,
    shell: ShellPolicy,
) -> (bool, String) {
    let raw = tools::shell_raw_with(workspace, command, shell).await;
    if let Some(err) = raw.error {
        return (
            false,
            verify::present(false, command, &format!("Error: {err}"), 1, 1),
        );
    }
    let bounded = verify::bound_output(&raw.stdout, &raw.stderr, &raw.code);
    (raw.ok, verify::present(raw.ok, command, &bounded, 1, 1))
}

/// Puts applied files back to the bytes stored on the changeset.
pub fn revert(conn: &Connection, id: &str) -> AppResult<String> {
    let header = header(conn, id)?;
    if header.status == "pending" || header.status == "rejected" {
        return Err(AppError::Other(
            "only an applied changeset can be reverted".into(),
        ));
    }
    let files = files_of(conn, id)?;
    let workspace = PathBuf::from(&header.workspace);
    let mut n = 0usize;
    let mut stmt =
        conn.prepare("SELECT path, status, existed FROM changeset_files WHERE changeset_id = ?1")?;
    let rows = stmt.query_map(params![id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, bool>(2)?,
        ))
    })?;
    let saved: Vec<(String, String, bool)> = rows.collect::<Result<Vec<_>, _>>()?;
    drop(stmt);
    for (path, status, existed) in saved {
        if status == "rejected" || status == "pending" {
            continue;
        }
        let file = files.iter().find(|f| f.path == path);
        let Some(file) = file else { continue };
        if existed {
            let abs = tools::resolve(&workspace, &path).map_err(AppError::Other)?;
            if let Some(parent) = abs.parent() {
                std::fs::create_dir_all(parent).map_err(|e| AppError::Other(e.to_string()))?;
            }
            std::fs::write(&abs, &file.original).map_err(|e| AppError::Other(e.to_string()))?;
        } else if let Ok(abs) = tools::resolve(&workspace, &path) {
            let _ = std::fs::remove_file(abs);
        }
        n += 1;
    }
    conn.execute(
        "UPDATE changesets SET status = 'reverted', resolved_at = ?1 WHERE id = ?2",
        params![chrono::Utc::now().to_rfc3339(), id],
    )?;
    Ok(format!(
        "Reverted {n} {} from the changeset.",
        if n == 1 { "file" } else { "files" }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use serde_json::json;

    fn workspace() -> PathBuf {
        let d = std::env::temp_dir().join(format!("oh-cs-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn choice(path: &str, hunks: &[u32]) -> FileChoice {
        FileChoice {
            path: path.into(),
            apply_hunks: hunks.to_vec(),
        }
    }

    #[test]
    fn review_mode_is_off_unless_a_profile_or_chat_turns_it_on() {
        let profile = Profile {
            id: "p".into(),
            name: "P".into(),
            system_prompt: String::new(),
            model: None,
            fast_model: None,
            heavy_model: None,
            verify_command: None,
            verify_max_retries: None,
            review_edits: true,
            plan_first: false,
            icon: None,
            tagline: None,
            look: None,
            greeting: None,
            tone: Vec::new(),
            sample: None,
            kit: None,
            use_tools: true,
            allowed_tools: None,
        };
        assert!(!enabled(None, None));
        assert!(!enabled(None, Some(false)));
        assert!(enabled(None, Some(true)));
        assert!(enabled(Some(&profile), None));
        assert!(!enabled(Some(&profile), Some(false)));
        assert!(enabled(Some(&profile), Some(true)));
    }

    #[tokio::test]
    async fn stages_edits_and_reads_them_back_without_touching_disk() {
        let ws = workspace();
        std::fs::write(ws.join("keep.txt"), "alpha\nbeta\n").unwrap();
        let mut overlay = Overlay::new();
        let wrote = overlay
            .stage(
                &ws,
                "write_file",
                &json!({"path": "sub/new.txt", "content": "fresh\n"}),
            )
            .unwrap();
        assert!(wrote.contains("Staged new file"), "{wrote}");
        assert!(!ws.join("sub/new.txt").exists());
        let replaced = overlay
            .stage(
                &ws,
                "search_replace",
                &json!({"path": "keep.txt", "old_string": "beta", "new_string": "BETA"}),
            )
            .unwrap();
        assert!(replaced.contains("Staged edit"), "{replaced}");
        assert_eq!(
            std::fs::read_to_string(ws.join("keep.txt")).unwrap(),
            "alpha\nbeta\n"
        );

        assert_eq!(overlay.staged("sub/new.txt").as_deref(), Some("fresh\n"));
        assert_eq!(overlay.staged("keep.txt").as_deref(), Some("alpha\nBETA\n"));
        // A second edit sees the staged text, not the disk.
        overlay
            .stage(
                &ws,
                "search_replace",
                &json!({"path": "keep.txt", "old_string": "BETA", "new_string": "GAMMA"}),
            )
            .unwrap();
        assert_eq!(overlay.get("keep.txt").unwrap().original, "alpha\nbeta\n");
        assert_eq!(
            overlay.staged("keep.txt").as_deref(),
            Some("alpha\nGAMMA\n")
        );
        assert!(
            overlay
                .stage(
                    &ws,
                    "search_replace",
                    &json!({"path": "keep.txt", "old_string": "beta", "new_string": "nope"}),
                )
                .unwrap_err()
                .contains("was not found")
        );
        let preview = overlay
            .preview(
                &ws,
                "write_file",
                &json!({"path": "keep.txt", "content": "alpha\nGAMMA\n"}),
            )
            .unwrap();
        assert!(
            preview.contains("No changes") || preview.contains("-beta"),
            "{preview}"
        );

        let http = reqwest::Client::new();
        let shell = ShellPolicy::platform_default();
        let read = tools::execute_staged(
            "read_file",
            &json!({"path": "keep.txt"}),
            Some(&ws),
            &http,
            shell,
            Some(&overlay),
        )
        .await;
        assert!(read.ok, "{}", read.content);
        assert!(read.content.contains("GAMMA"), "{}", read.content);
        assert!(!read.content.contains("beta"), "{}", read.content);
        let found = tools::execute_staged(
            "grep",
            &json!({"path": ".", "pattern": "GAMMA"}),
            Some(&ws),
            &http,
            shell,
            Some(&overlay),
        )
        .await;
        assert!(found.content.contains("keep.txt"), "{}", found.content);
        let missed = tools::execute_staged(
            "grep",
            &json!({"path": ".", "pattern": "beta"}),
            Some(&ws),
            &http,
            shell,
            Some(&overlay),
        )
        .await;
        assert!(
            missed.content.contains("No matches"),
            "disk text must not leak through: {}",
            missed.content
        );
        let listed = tools::execute_staged(
            "list_dir",
            &json!({"path": "sub"}),
            Some(&ws),
            &http,
            shell,
            Some(&overlay),
        )
        .await;
        assert!(listed.content.contains("new.txt"), "{}", listed.content);
        assert!(!ws.join("sub").exists());
        let globbed = tools::execute_staged(
            "glob",
            &json!({"path": ".", "pattern": "**/*.txt"}),
            Some(&ws),
            &http,
            shell,
            Some(&overlay),
        )
        .await;
        assert!(
            globbed.content.contains("sub/new.txt"),
            "{}",
            globbed.content
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn apply_reject_file_and_hunk_and_feedback() {
        let ws = workspace();
        std::fs::write(ws.join("keep.txt"), "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\n").unwrap();
        let mut overlay = Overlay::new();
        overlay
            .stage(
                &ws,
                "write_file",
                &json!({"path": "new.txt", "content": "created\n"}),
            )
            .unwrap();
        overlay
            .stage(
                &ws,
                "search_replace",
                &json!({"path": "keep.txt", "old_string": "b", "new_string": "B"}),
            )
            .unwrap();
        overlay
            .stage(
                &ws,
                "search_replace",
                &json!({"path": "keep.txt", "old_string": "j", "new_string": "J"}),
            )
            .unwrap();
        let conn = db::open_in_memory().unwrap();
        let conv = db::create_conversation(&conn, None, Some(ws.to_string_lossy().into())).unwrap();
        let msg = db::insert_message(&conn, &conv.id, "user", "edit", None).unwrap();
        let view = insert(
            &conn,
            NewChangeset {
                conversation_id: Some(conv.id.clone()),
                message_id: Some(msg.id.clone()),
                workspace: ws.to_string_lossy().into(),
                source: "turn".into(),
                bakeoff_run_id: None,
                verify_command: Some("true".into()),
                files: overlay.files().cloned().collect(),
            },
        )
        .unwrap();
        assert_eq!(view.files.len(), 2);
        assert!(view.additions >= 2, "{view:?}");
        let keep = view.files.iter().find(|f| f.path == "keep.txt").unwrap();
        assert_eq!(keep.hunks.len(), 2, "{}", keep.unified);

        let decision = ChangesetDecision {
            files: vec![
                choice("new.txt", &[]),
                choice("keep.txt", &[keep.hunks[0].index]),
            ],
            commit_message: None,
        };
        let outcome = resolve(&conn, &view.id, &decision).unwrap();
        assert!(outcome.applied_any);
        assert!(outcome.rejected_any);
        assert_eq!(outcome.view.status, "partial");
        assert!(
            !ws.join("new.txt").exists(),
            "rejected file must stay off disk"
        );
        let body = std::fs::read_to_string(ws.join("keep.txt")).unwrap();
        assert!(body.contains("\nB\n"), "{body}");
        assert!(body.contains("\nj\n"), "{body}");
        assert!(!body.contains("\nJ\n"), "{body}");
        let feedback = outcome.feedback.unwrap();
        assert!(feedback.contains("Rejected the whole file"), "{feedback}");
        assert!(feedback.contains("new.txt"), "{feedback}");
        assert!(feedback.contains("keep.txt"), "{feedback}");
        assert!(feedback.contains("Rejected these hunks"), "{feedback}");

        let report = checkpoint::revert_turn(&conn, &conv.id, &msg.id).unwrap();
        assert_eq!(report.restored, vec!["keep.txt".to_string()]);
        assert_eq!(
            std::fs::read_to_string(ws.join("keep.txt")).unwrap(),
            "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\n"
        );
        assert!(resolve(&conn, &view.id, &ChangesetDecision::reject_all()).is_err());
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn reject_all_writes_nothing_and_apply_all_writes_everything() {
        let ws = workspace();
        std::fs::write(ws.join("a.txt"), "one\n").unwrap();
        let mut overlay = Overlay::new();
        overlay
            .stage(
                &ws,
                "search_replace",
                &json!({"path": "a.txt", "old_string": "one", "new_string": "two"}),
            )
            .unwrap();
        overlay
            .stage(
                &ws,
                "write_file",
                &json!({"path": "b.txt", "content": "bee\n"}),
            )
            .unwrap();
        let conn = db::open_in_memory().unwrap();
        let make = |files: Vec<StagedFile>| {
            insert(
                &conn,
                NewChangeset {
                    conversation_id: None,
                    message_id: None,
                    workspace: ws.to_string_lossy().into(),
                    source: "bakeoff".into(),
                    bakeoff_run_id: None,
                    verify_command: None,
                    files,
                },
            )
            .unwrap()
        };
        let pending = make(overlay.files().cloned().collect());
        let rejected = resolve(&conn, &pending.id, &ChangesetDecision::reject_all()).unwrap();
        assert!(!rejected.applied_any);
        assert!(rejected.rejected_any);
        assert_eq!(rejected.view.status, "rejected");
        assert!(rejected.feedback.unwrap().contains("Nothing was written"));
        assert_eq!(std::fs::read_to_string(ws.join("a.txt")).unwrap(), "one\n");
        assert!(!ws.join("b.txt").exists());

        let again = make(overlay.files().cloned().collect());
        let applied = resolve(&conn, &again.id, &ChangesetDecision::apply_all(&again)).unwrap();
        assert!(applied.applied_any);
        assert!(!applied.rejected_any);
        assert!(applied.feedback.is_none());
        assert_eq!(applied.view.status, "applied");
        assert_eq!(std::fs::read_to_string(ws.join("a.txt")).unwrap(), "two\n");
        assert_eq!(std::fs::read_to_string(ws.join("b.txt")).unwrap(), "bee\n");
        let note = revert(&conn, &again.id).unwrap();
        assert!(note.contains("Reverted"));
        assert_eq!(std::fs::read_to_string(ws.join("a.txt")).unwrap(), "one\n");
        assert!(!ws.join("b.txt").exists());
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[tokio::test]
    async fn verify_runs_after_apply_and_is_stored() {
        let ws = workspace();
        std::fs::write(ws.join("note.txt"), "old\n").unwrap();
        let mut overlay = Overlay::new();
        overlay
            .stage(
                &ws,
                "write_file",
                &json!({"path": "note.txt", "content": "ready\n"}),
            )
            .unwrap();
        let conn = db::open_in_memory().unwrap();
        let view = insert(
            &conn,
            NewChangeset {
                conversation_id: None,
                message_id: None,
                workspace: ws.to_string_lossy().into(),
                source: "turn".into(),
                bakeoff_run_id: None,
                verify_command: Some("grep -qx ready note.txt".into()),
                files: overlay.files().cloned().collect(),
            },
        )
        .unwrap();
        let outcome = resolve(&conn, &view.id, &ChangesetDecision::apply_all(&view)).unwrap();
        assert!(outcome.applied_any);
        let result = verify_now(&conn, &view.id, ShellPolicy::platform_default())
            .await
            .unwrap()
            .unwrap();
        assert!(result.0, "{}", result.1);
        assert!(result.1.contains("Verify passed"), "{}", result.1);
        let stored = load(&conn, &view.id).unwrap();
        assert_eq!(stored.verify_ok, Some(true));
        assert!(stored.verify_output.unwrap().contains("Verify passed"));

        // A failing command is recorded too.
        let mut overlay = Overlay::new();
        overlay
            .stage(
                &ws,
                "write_file",
                &json!({"path": "note.txt", "content": "nope\n"}),
            )
            .unwrap();
        let bad = insert(
            &conn,
            NewChangeset {
                conversation_id: None,
                message_id: None,
                workspace: ws.to_string_lossy().into(),
                source: "turn".into(),
                bakeoff_run_id: None,
                verify_command: Some("grep -qx ready note.txt".into()),
                files: overlay.files().cloned().collect(),
            },
        )
        .unwrap();
        resolve(&conn, &bad.id, &ChangesetDecision::apply_all(&bad)).unwrap();
        let failed = verify_now(&conn, &bad.id, ShellPolicy::platform_default())
            .await
            .unwrap()
            .unwrap();
        assert!(!failed.0, "{}", failed.1);
        assert!(failed.1.contains("Verify failed"), "{}", failed.1);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn apply_can_commit_the_applied_files() {
        let Some(ws) = crate::git::tests::repo() else {
            return;
        };
        let mut overlay = Overlay::new();
        overlay
            .stage(
                &ws,
                "write_file",
                &json!({"path": "c.txt", "content": "three\n"}),
            )
            .unwrap();
        overlay
            .stage(
                &ws,
                "search_replace",
                &json!({"path": "a.txt", "old_string": "one", "new_string": "ONE"}),
            )
            .unwrap();
        let conn = db::open_in_memory().unwrap();
        let view = insert(
            &conn,
            NewChangeset {
                conversation_id: None,
                message_id: None,
                workspace: ws.to_string_lossy().into(),
                source: "turn".into(),
                bakeoff_run_id: None,
                verify_command: None,
                files: overlay.files().cloned().collect(),
            },
        )
        .unwrap();
        let mut decision = ChangesetDecision::apply_all(&view);
        // Reject c.txt: only a.txt is written, so only a.txt is committed.
        decision.files.retain(|f| f.path == "a.txt");
        decision.commit_message = Some("Uppercase one".into());
        let outcome = resolve(&conn, &view.id, &decision).unwrap();
        let sha = outcome.view.commit_sha.clone().expect("a commit");
        assert!(outcome.view.commit_error.is_none());
        let shown = std::process::Command::new("git")
            .arg("-C")
            .arg(&ws)
            .args(["show", "--name-only", "--format=%s", &sha])
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&shown.stdout);
        assert!(shown.starts_with("Uppercase one"), "{shown}");
        assert!(
            shown.contains("a.txt") && !shown.contains("c.txt"),
            "{shown}"
        );
        assert_eq!(load(&conn, &view.id).unwrap().commit_sha, Some(sha));

        // Outside a repository the files are written and the error is kept.
        let plain = workspace();
        std::fs::write(plain.join("x.txt"), "x\n").unwrap();
        let mut overlay = Overlay::new();
        overlay
            .stage(
                &plain,
                "write_file",
                &json!({"path": "x.txt", "content": "y\n"}),
            )
            .unwrap();
        let view = insert(
            &conn,
            NewChangeset {
                conversation_id: None,
                message_id: None,
                workspace: plain.to_string_lossy().into(),
                source: "turn".into(),
                bakeoff_run_id: None,
                verify_command: None,
                files: overlay.files().cloned().collect(),
            },
        )
        .unwrap();
        let mut decision = ChangesetDecision::apply_all(&view);
        decision.commit_message = Some("x".into());
        let outcome = resolve(&conn, &view.id, &decision).unwrap();
        assert_eq!(std::fs::read_to_string(plain.join("x.txt")).unwrap(), "y\n");
        assert!(outcome.view.commit_sha.is_none());
        assert!(outcome.view.commit_error.is_some());
    }
}
