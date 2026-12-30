//! Model bake-off. One prompt is run against two or more local models, each in
//! its own temporary copy of the workspace, one model at a time so VRAM and
//! `keep_alive` are not shared. Scores and diffs are kept in SQLite. Applying
//! a winner goes through the changeset review flow.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;
use tauri::ipc::{Channel, InvokeResponseBody};

use crate::AppState;
use crate::agent::{self, RunArgs};
use crate::changeset::{self, StagedFile};
use crate::db::{self, Message};
use crate::diff;
use crate::error::{AppError, AppResult};

const MAX_DIFF: usize = 80_000;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
#[allow(clippy::large_enum_variant)]
pub enum BakeoffEvent {
    #[serde(rename_all = "camelCase")]
    Started {
        bakeoff_id: String,
        total: u32,
        /// What to stop it by in Running now. A stopped bake-off sends no `Finished`.
        job_id: String,
    },
    #[serde(rename_all = "camelCase")]
    RunStarted {
        model: String,
        index: u32,
        total: u32,
    },
    RunFinished {
        run: BakeoffRunView,
    },
    Finished {
        bakeoff: BakeoffDetail,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BakeoffRunView {
    pub id: String,
    pub model: String,
    pub ordinal: u32,
    pub verify_ok: Option<bool>,
    pub steps: u32,
    pub tool_calls: u32,
    pub additions: u32,
    pub deletions: u32,
    pub tokens_per_second: Option<f64>,
    pub wall_ms: u64,
    pub errors: u32,
    pub json_repairs: u32,
    pub diff: String,
    pub error: Option<String>,
    #[serde(default = "crate::repro::Repro::unknown")]
    pub repro: crate::repro::Repro,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BakeoffDetail {
    pub id: String,
    pub prompt: String,
    pub workspace: String,
    pub profile_id: Option<String>,
    pub created_at: String,
    pub runs: Vec<BakeoffRunView>,
    pub estimate: crate::cost::CostEstimate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Score {
    pub steps: u32,
    pub tool_calls: u32,
    pub errors: u32,
    pub json_repairs: u32,
    pub verify_ok: Option<bool>,
}

pub struct Spec {
    pub prompt: String,
    pub workspace: PathBuf,
    pub profile_id: Option<String>,
    pub models: Vec<String>,
    pub use_tools: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeDiff {
    pub additions: u32,
    pub deletions: u32,
    pub unified: String,
    pub files: Vec<StagedFile>,
}

/// Copies `src` to `dst`, skipping `.git` and symlinks so the copy cannot write
/// back through a link.
pub fn copy_workspace(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.is_dir() {
        return Err("workspace is not a folder".into());
    }
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    copy_dir(src, src, dst)
}

fn copy_dir(root: &Path, dir: &Path, dst_root: &Path) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        if name == ".git" {
            continue;
        }
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        if ft.is_symlink() {
            continue;
        }
        let path = entry.path();
        let rel = rel_path(root, &path);
        let target = dst_root.join(&rel);
        if ft.is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            copy_dir(root, &path, dst_root)?;
        } else if ft.is_file() {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::copy(&path, &target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub struct TempCopy {
    pub path: PathBuf,
}

impl TempCopy {
    pub fn create(src: &Path) -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!("oh-bake-{}", uuid::Uuid::new_v4()));
        if let Err(e) = copy_workspace(src, &path) {
            let _ = std::fs::remove_dir_all(&path);
            return Err(e);
        }
        Ok(Self { path })
    }
}

impl Drop for TempCopy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

pub fn diff_trees(before: &Path, after: &Path) -> Result<TreeDiff, String> {
    let old = list_files(before)?;
    let new = list_files(after)?;
    let mut paths: Vec<String> = old.keys().chain(new.keys()).cloned().collect();
    paths.sort();
    paths.dedup();
    let mut files = Vec::new();
    let mut parts = Vec::new();
    let mut additions = 0u32;
    let mut deletions = 0u32;
    for path in paths {
        match (old.get(&path), new.get(&path)) {
            (Some(a), Some(b)) if a == b => {}
            (before, after) => {
                let old_bytes = before.cloned().unwrap_or_default();
                let new_bytes = after.cloned().unwrap_or_default();
                let existed = before.is_some();
                let deleted = after.is_none();
                match (as_text(&old_bytes), as_text(&new_bytes)) {
                    (Some(old_text), Some(new_text)) => {
                        let shown = if deleted {
                            String::new()
                        } else {
                            new_text.clone()
                        };
                        let file = diff::file_diff(&path, &old_text, &shown, existed);
                        additions += file.additions;
                        deletions += file.deletions;
                        parts.push(file.unified);
                        files.push(StagedFile {
                            relative: path,
                            existed,
                            original: old_text,
                            proposed: new_text,
                            binary: false,
                            deleted,
                        });
                    }
                    _ => {
                        additions += 1;
                        deletions += 1;
                        parts.push(format!(
                            "`{path}` is a binary file and is not part of the patch."
                        ));
                    }
                }
            }
        }
    }
    let mut unified = parts.join("\n");
    if unified.len() > MAX_DIFF {
        let mut end = MAX_DIFF;
        while !unified.is_char_boundary(end) {
            end -= 1;
        }
        unified.truncate(end);
        unified.push_str("\n… [diff truncated]");
    }
    if unified.is_empty() {
        unified = "No file changes.".into();
    }
    Ok(TreeDiff {
        additions,
        deletions,
        unified,
        files,
    })
}

fn as_text(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return Some(String::new());
    }
    String::from_utf8(bytes.to_vec()).ok()
}

fn list_files(root: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut out = BTreeMap::new();
    if root.is_dir() {
        walk_files(root, root, &mut out)?;
    }
    Ok(out)
}

fn walk_files(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_name() == ".git" {
            continue;
        }
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        if ft.is_symlink() {
            continue;
        }
        let path = entry.path();
        if ft.is_dir() {
            walk_files(root, &path, out)?;
        } else if ft.is_file() {
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            out.insert(rel_path(root, &path), bytes);
        }
    }
    Ok(())
}

fn rel_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Counts model steps, tool calls, failed tools, JSON repairs, and the last verify.
pub fn score_transcript(messages: &[Message]) -> Score {
    let mut steps = 0u32;
    let mut tool_calls = 0u32;
    let mut errors = 0u32;
    let mut json_repairs = 0u32;
    let mut verify_ok = None;
    for message in messages {
        if message.role == "assistant" {
            let only_verify = message
                .tool_calls
                .as_ref()
                .is_some_and(|calls| !calls.is_empty() && calls.iter().all(|c| c.name == "verify"));
            if !only_verify {
                steps += 1;
            }
            if let Some(calls) = &message.tool_calls {
                json_repairs += calls.iter().filter(|c| c.parse_error.is_some()).count() as u32;
            }
        }
        if message.role == "tool" {
            if message.tool_name.as_deref() == Some("verify") {
                verify_ok = message.tool_ok;
                continue;
            }
            tool_calls += 1;
            if message.tool_ok == Some(false) {
                errors += 1;
            }
        }
    }
    Score {
        steps,
        tool_calls,
        errors,
        json_repairs,
        verify_ok,
    }
}

fn send(ch: &Channel<BakeoffEvent>, ev: BakeoffEvent) -> AppResult<()> {
    ch.send(ev)
        .map_err(|e| AppError::Other(format!("UI channel closed: {e}")))
}

/// Runs the prompt on each model in turn and saves the bake-off. `None` when
/// `cancel` was set, by Stop or by the caller: some of the models is not a
/// comparison, so nothing of it is kept.
pub async fn execute(
    state: &AppState,
    spec: Spec,
    on_event: &Channel<BakeoffEvent>,
    cancel: Arc<AtomicBool>,
) -> AppResult<Option<BakeoffDetail>> {
    let prompt = spec.prompt.trim().to_string();
    if prompt.is_empty() {
        return Err(AppError::Other("enter a prompt to bake off".into()));
    }
    if spec.models.len() < 2 {
        return Err(AppError::Other(
            "pick at least two models to bake off".into(),
        ));
    }
    if !spec.workspace.is_dir() {
        return Err(AppError::Other(
            "choose a workspace folder for the bake-off".into(),
        ));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let created = chrono::Utc::now().to_rfc3339();
    {
        let conn = state.db.lock().unwrap();
        conn.execute(
            "INSERT INTO bakeoffs (id, prompt, workspace, profile_id, use_tools, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                prompt,
                spec.workspace.to_string_lossy(),
                spec.profile_id,
                spec.use_tools,
                created,
            ],
        )?;
    }
    let total = spec.models.len() as u32;
    let listed = crate::activity::begin(crate::activity::Kind::Bakeoff, "Model bake-off")
        .stop_flag(cancel.clone());
    listed.detail(crate::goal::short_title(&prompt));
    send(
        on_event,
        BakeoffEvent::Started {
            bakeoff_id: id.clone(),
            total,
            job_id: listed.id(),
        },
    )?;
    let stopped = || cancel.load(Ordering::SeqCst);
    for (index, model) in spec.models.iter().enumerate() {
        if stopped() {
            break;
        }
        listed.on_model(model);
        listed.progress(index as u64, u64::from(total));
        send(
            on_event,
            BakeoffEvent::RunStarted {
                model: model.clone(),
                index: index as u32,
                total,
            },
        )?;
        let mut run = run_one(state, &spec, &id, model, index as u32, &cancel).await;
        if stopped() {
            break;
        }
        run.repro = repro_for(state, model, &spec).await;
        {
            let conn = state.db.lock().unwrap();
            save_run(&conn, &id, &run)?;
        }
        send(on_event, BakeoffEvent::RunFinished { run })?;
    }
    if stopped() {
        discard(&state.db.lock().unwrap(), &id)?;
        return Ok(None);
    }
    let detail = {
        let conn = state.db.lock().unwrap();
        load(&conn, &id)?
    };
    send(
        on_event,
        BakeoffEvent::Finished {
            bakeoff: detail.clone(),
        },
    )?;
    Ok(Some(detail))
}

/// Takes back what a stopped bake-off wrote.
fn discard(conn: &Connection, id: &str) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM bakeoff_files WHERE run_id IN
            (SELECT id FROM bakeoff_runs WHERE bakeoff_id = ?1)",
        params![id],
    )?;
    tx.execute(
        "DELETE FROM bakeoff_runs WHERE bakeoff_id = ?1",
        params![id],
    )?;
    tx.execute("DELETE FROM bakeoffs WHERE id = ?1", params![id])?;
    tx.commit()?;
    Ok(())
}

/// Stops the turn in `conv_id` once `cancel` is set. It repeats, because a turn
/// can only be stopped after it has registered itself.
async fn pass_stop_on(state: &AppState, conv_id: &str, cancel: &AtomicBool) -> Infallible {
    crate::ollama::wait_cancelled(cancel).await;
    loop {
        crate::stop_chat(state, conv_id);
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

async fn run_one(
    state: &AppState,
    spec: &Spec,
    _bakeoff_id: &str,
    model: &str,
    ordinal: u32,
    cancel: &AtomicBool,
) -> BakeoffRunView {
    let id = uuid::Uuid::new_v4().to_string();
    let copy = match TempCopy::create(&spec.workspace) {
        Ok(copy) => copy,
        Err(e) => return failed(id, model, ordinal, e),
    };
    let conv_id = {
        let conn = state.db.lock().unwrap();
        match db::create_conversation(
            &conn,
            Some(model.to_string()),
            Some(copy.path.to_string_lossy().into_owned()),
        ) {
            Ok(c) => {
                if let Some(profile) = &spec.profile_id {
                    let _ = crate::profiles::set_for_conversation(&conn, &c.id, Some(profile));
                }
                // The copy is disposable. Review mode would wait for a person.
                let _ = db::set_review_edits(&conn, &c.id, Some(false));
                c.id
            }
            Err(e) => return failed(id, model, ordinal, e.to_string()),
        }
    };
    let (ch, tps) = tps_channel();
    let started = Instant::now();
    let turn = agent::run_unattended(
        state,
        RunArgs {
            conversation_id: conv_id.clone(),
            model: model.to_string(),
            content: spec.prompt.clone(),
            use_tools: spec.use_tools,
            images: Vec::new(),
            attachments: Vec::new(),
        },
        agent::Unattended::BAKEOFF,
        &ch,
    );
    // The turn ends by itself after a stop, so its tools are not cut off midway.
    let run_result = tokio::select! {
        biased;
        result = turn => result,
        never = pass_stop_on(state, &conv_id, cancel) => match never {},
    };
    let wall_ms = started.elapsed().as_millis() as u64;
    let (messages, agent_error) = {
        let conn = state.db.lock().unwrap();
        let messages = db::list_messages(&conn, &conv_id).unwrap_or_default();
        let _ = db::delete_conversation(&conn, &conv_id);
        (messages, run_result.err().map(|e| e.to_string()))
    };
    if cancel.load(Ordering::SeqCst) {
        return failed(id, model, ordinal, "stopped".into());
    }
    let score = score_transcript(&messages);
    let tree = diff_trees(&spec.workspace, &copy.path).unwrap_or_else(|e| TreeDiff {
        additions: 0,
        deletions: 0,
        unified: format!("Could not diff the copy: {e}"),
        files: Vec::new(),
    });
    {
        let conn = state.db.lock().unwrap();
        let _ = store_files(&conn, &id, &tree.files);
    }
    drop(copy);
    BakeoffRunView {
        id,
        model: model.to_string(),
        ordinal,
        verify_ok: score.verify_ok,
        steps: score.steps,
        tool_calls: score.tool_calls,
        additions: tree.additions,
        deletions: tree.deletions,
        tokens_per_second: *tps.lock().unwrap(),
        wall_ms,
        errors: score.errors,
        json_repairs: score.json_repairs,
        diff: tree.unified,
        error: agent_error,
        repro: crate::repro::Repro::unknown(),
    }
}

fn failed(id: String, model: &str, ordinal: u32, error: String) -> BakeoffRunView {
    BakeoffRunView {
        id,
        model: model.to_string(),
        ordinal,
        verify_ok: None,
        steps: 0,
        tool_calls: 0,
        additions: 0,
        deletions: 0,
        tokens_per_second: None,
        wall_ms: 0,
        errors: 1,
        json_repairs: 0,
        diff: String::new(),
        error: Some(error),
        repro: crate::repro::Repro::unknown(),
    }
}

fn tps_channel() -> (Channel<crate::agent::ChatEvent>, Arc<Mutex<Option<f64>>>) {
    let tps = Arc::new(Mutex::new(None));
    let slot = tps.clone();
    let ch = Channel::new(move |body| {
        if let InvokeResponseBody::Json(text) = body
            && let Ok(value) = serde_json::from_str::<Value>(&text)
            && value["event"] == "finished"
            && let Some(n) = value["data"]["tokensPerSecond"].as_f64()
        {
            *slot.lock().unwrap() = Some(n);
        }
        Ok(())
    });
    (ch, tps)
}

fn save_run(conn: &Connection, bakeoff_id: &str, run: &BakeoffRunView) -> AppResult<()> {
    let repro = serde_json::to_string(&run.repro).unwrap_or_else(|_| "{}".into());
    conn.execute(
        "INSERT INTO bakeoff_runs (id, bakeoff_id, model, ordinal, verify_ok, steps, tool_calls,
            additions, deletions, tokens_per_second, wall_ms, errors, json_repairs, diff, error, created_at, repro)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
        params![
            run.id,
            bakeoff_id,
            run.model,
            run.ordinal,
            run.verify_ok.map(|ok| if ok { 1 } else { 0 }),
            run.steps,
            run.tool_calls,
            run.additions,
            run.deletions,
            run.tokens_per_second,
            run.wall_ms as i64,
            run.errors,
            run.json_repairs,
            run.diff,
            run.error,
            chrono::Utc::now().to_rfc3339(),
            repro,
        ],
    )?;
    Ok(())
}

async fn repro_for(state: &AppState, model_key: &str, spec: &Spec) -> crate::repro::Repro {
    let url = {
        let conn = state.db.lock().unwrap();
        crate::repro::ollama_base(&conn, model_key)
    };
    let facts = match url {
        Some(url) => {
            let (_, name) = crate::backend::split_key(model_key);
            crate::repro::gather_ollama(&url, name).await
        }
        None => crate::repro::OllamaFacts::default(),
    };
    let prompt: String = spec.prompt.chars().take(80).collect();
    crate::repro::assemble(
        &facts,
        &crate::repro::current_machine(),
        crate::repro::Stamp {
            harness_variant: "bakeoff".into(),
            harness_options: serde_json::json!({
                "useTools": spec.use_tools,
                "profileId": spec.profile_id,
            }),
            pack_name: crate::repro::UNKNOWN.into(),
            pack_version: crate::repro::UNKNOWN.into(),
            probe_name: prompt,
        },
    )
}

/// Stores the winning tree as bakeoff_files. Called from `run_one` before the
/// copy is dropped — the view's diff is text, so the files are saved separately.
pub fn store_files(conn: &Connection, run_id: &str, files: &[StagedFile]) -> AppResult<()> {
    for file in files {
        conn.execute(
            "INSERT INTO bakeoff_files (id, run_id, path, existed, original, proposed, binary, deleted)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                uuid::Uuid::new_v4().to_string(),
                run_id,
                file.relative,
                file.existed,
                file.original,
                file.proposed,
                file.binary,
                file.deleted,
            ],
        )?;
    }
    Ok(())
}

pub fn list_summaries(conn: &Connection) -> AppResult<Vec<BakeoffDetail>> {
    let mut stmt = conn.prepare("SELECT id FROM bakeoffs ORDER BY created_at DESC")?;
    let ids: Vec<String> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);
    ids.into_iter().map(|id| load(conn, &id)).collect()
}

pub fn load(conn: &Connection, id: &str) -> AppResult<BakeoffDetail> {
    let (prompt, workspace, profile_id, created_at): (String, String, Option<String>, String) =
        conn.query_row(
            "SELECT prompt, workspace, profile_id, created_at FROM bakeoffs WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::Other("no such bake-off".into()))?;
    let mut stmt = conn.prepare(
        "SELECT id, model, ordinal, verify_ok, steps, tool_calls, additions, deletions,
                tokens_per_second, wall_ms, errors, json_repairs, diff, error, repro
         FROM bakeoff_runs WHERE bakeoff_id = ?1 ORDER BY ordinal ASC",
    )?;
    let runs = stmt.query_map(params![id], |r| {
        let verify: Option<i64> = r.get(3)?;
        Ok(BakeoffRunView {
            id: r.get(0)?,
            model: r.get(1)?,
            ordinal: r.get::<_, i64>(2)? as u32,
            verify_ok: verify.map(|n| n != 0),
            steps: r.get::<_, i64>(4)? as u32,
            tool_calls: r.get::<_, i64>(5)? as u32,
            additions: r.get::<_, i64>(6)? as u32,
            deletions: r.get::<_, i64>(7)? as u32,
            tokens_per_second: r.get(8)?,
            wall_ms: r.get::<_, i64>(9)? as u64,
            errors: r.get::<_, i64>(10)? as u32,
            json_repairs: r.get::<_, i64>(11)? as u32,
            diff: r.get(12)?,
            error: r.get(13)?,
            repro: crate::repro::repro_or_unknown(r.get(14)?),
        })
    })?;
    let runs = runs.collect::<Result<Vec<_>, _>>()?;
    let samples: Vec<crate::cost::TimingSample> = runs
        .iter()
        .map(|run| crate::cost::TimingSample {
            wall_ms: Some(run.wall_ms),
            passed: run.verify_ok == Some(true),
            ..crate::cost::TimingSample::default()
        })
        .collect();
    let estimate = crate::cost::stamp(conn, &samples);
    Ok(BakeoffDetail {
        id: id.to_string(),
        prompt,
        workspace,
        profile_id,
        created_at,
        runs,
        estimate,
    })
}

/// Turns a finished run into a pending changeset against the real workspace.
pub fn stage_winner(conn: &Connection, run_id: &str) -> AppResult<changeset::ChangesetView> {
    let (bakeoff_id, model): (String, String) = conn
        .query_row(
            "SELECT bakeoff_id, model FROM bakeoff_runs WHERE id = ?1",
            params![run_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::Other("no such bake-off run".into()))?;
    let (workspace, profile_id): (String, Option<String>) = conn.query_row(
        "SELECT workspace, profile_id FROM bakeoffs WHERE id = ?1",
        params![bakeoff_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let verify = match profile_id.as_deref() {
        Some(id) => crate::profiles::get(conn, id)?.and_then(|p| p.verify_command),
        None => None,
    };
    let mut stmt = conn.prepare(
        "SELECT path, existed, original, proposed, binary, deleted FROM bakeoff_files WHERE run_id = ?1 ORDER BY path",
    )?;
    let files = stmt.query_map(params![run_id], |r| {
        Ok(StagedFile {
            relative: r.get(0)?,
            existed: r.get(1)?,
            original: r.get(2)?,
            proposed: r.get(3)?,
            binary: r.get(4)?,
            deleted: r.get(5)?,
        })
    })?;
    let files: Vec<StagedFile> = files.collect::<Result<Vec<_>, _>>()?;
    if files.is_empty() {
        return Err(AppError::Other(format!(
            "{model} did not change any text files"
        )));
    }
    changeset::insert(
        conn,
        changeset::NewChangeset {
            conversation_id: None,
            message_id: None,
            workspace,
            source: "bakeoff".into(),
            bakeoff_run_id: Some(run_id.to_string()),
            verify_command: verify,
            files,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changeset::ChangesetDecision;
    use crate::db::{self, Message, StoredToolCall};
    use crate::profiles::{self, Profile};
    use crate::tools::ShellPolicy;
    use std::collections::HashMap;
    use std::os::unix::fs::symlink;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn message(
        role: &str,
        content: &str,
        tool_name: Option<&str>,
        tool_ok: Option<bool>,
        calls: Option<Vec<StoredToolCall>>,
    ) -> Message {
        Message {
            attachments: None,
            speaker: None,
            id: "m".into(),
            conversation_id: "c".into(),
            role: role.into(),
            content: content.into(),
            model: None,
            created_at: String::new(),
            tool_calls: calls,
            tool_call_id: None,
            tool_name: tool_name.map(str::to_string),
            tool_ok,
            route: None,
            tokens: None,
            images: None,
        }
    }

    fn call(name: &str, parse_error: Option<&str>) -> StoredToolCall {
        StoredToolCall {
            id: "call".into(),
            name: name.into(),
            arguments: serde_json::json!({}),
            parse_error: parse_error.map(str::to_string),
            diff: None,
            note: None,
        }
    }

    #[test]
    fn copy_skips_symlinks_and_drop_removes_the_copy() {
        let src = std::env::temp_dir().join(format!("oh-src-{}", uuid::Uuid::new_v4()));
        let outside = std::env::temp_dir().join(format!("oh-out-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("keep.txt"), "stay\n").unwrap();
        std::fs::write(&outside, "secret\n").unwrap();
        symlink(&outside, src.join("link.txt")).unwrap();
        std::fs::create_dir_all(src.join(".git")).unwrap();
        std::fs::write(src.join(".git").join("HEAD"), "ref: refs/heads/main\n").unwrap();

        let copy = TempCopy::create(&src).unwrap();
        let copied = copy.path.clone();
        assert!(copied.join("keep.txt").is_file());
        assert!(!copied.join("link.txt").exists());
        assert!(!copied.join(".git").exists());
        std::fs::write(copied.join("keep.txt"), "changed\n").unwrap();
        assert_eq!(
            std::fs::read_to_string(src.join("keep.txt")).unwrap(),
            "stay\n"
        );
        drop(copy);
        assert!(!copied.exists());

        let _ = std::fs::remove_dir_all(&src);
        let _ = std::fs::remove_file(&outside);
    }

    #[test]
    fn score_counts_steps_repairs_and_ignores_verify() {
        let messages = vec![
            message("user", "do it", None, None, None),
            message(
                "assistant",
                "",
                None,
                None,
                Some(vec![call("write_file", Some("bad json"))]),
            ),
            message(
                "tool",
                "Error: parse",
                Some("write_file"),
                Some(false),
                None,
            ),
            message(
                "assistant",
                "",
                None,
                None,
                Some(vec![call("verify", None)]),
            ),
            message("tool", "Verify failed", Some("verify"), Some(false), None),
            message("assistant", "done", None, None, None),
        ];
        let score = score_transcript(&messages);
        assert_eq!(score.steps, 2);
        assert_eq!(score.tool_calls, 1);
        assert_eq!(score.errors, 1);
        assert_eq!(score.json_repairs, 1);
        assert_eq!(score.verify_ok, Some(false));
    }

    async fn fake_ollama(bodies: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen2 = seen.clone();
        tokio::spawn(async move {
            let mut bodies = bodies.into_iter();
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = Vec::new();
                let mut chunk = [0u8; 8192];
                let mut header_end = None;
                loop {
                    let n = sock.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf).to_string();
                    if let Some(h) = text.find("\r\n\r\n") {
                        let len = text[..h]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if buf.len() >= h + 4 + len {
                            header_end = Some(h);
                            break;
                        }
                    }
                }
                let Some(h) = header_end else { break };
                let head = String::from_utf8_lossy(&buf[..h]).to_string();
                let path = head.lines().next().unwrap_or("");
                let meta = if path.contains("/api/version") {
                    Some(r#"{"version":"0.5.4"}"#.to_string())
                } else if path.contains("/api/show") {
                    Some(
                        r#"{"digest":"sha256:bake","details":{"quantization_level":"Q4_K_M"},"model_info":{}}"#
                            .to_string(),
                    )
                } else if path.contains("/api/ps") {
                    Some(r#"{"models":[]}"#.to_string())
                } else {
                    None
                };
                let body = if let Some(meta) = meta {
                    meta
                } else {
                    let Some(body) = bodies.next() else { break };
                    seen2
                        .lock()
                        .unwrap()
                        .push(String::from_utf8_lossy(&buf[h + 4..]).to_string());
                    body
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });
        (format!("http://{addr}"), seen)
    }

    fn step(path: &str, content: &str) -> String {
        format!(
            "{{\"message\":{{\"role\":\"assistant\",\"content\":\"\",\"tool_calls\":[{{\"function\":{{\"name\":\"write_file\",\"arguments\":{{\"path\":\"{path}\",\"content\":\"{content}\"}}}}}}]}},\"done\":true}}\n"
        )
    }

    fn answer() -> String {
        "{\"message\":{\"role\":\"assistant\",\"content\":\"wrote it\"},\"done\":false}\n{\"done\":true,\"eval_count\":4,\"eval_duration\":1000000000}\n".into()
    }

    #[tokio::test]
    async fn bakeoff_isolates_scores_and_applies_the_winner() {
        let (url, seen) = fake_ollama(vec![
            step("out.txt", "ok\\n"),
            answer(),
            step("out.txt", "no\\n"),
            answer(),
        ])
        .await;
        let conn = db::open_in_memory().unwrap();
        db::set_setting(&conn, "ollama_base_url", &url).unwrap();
        let state = AppState {
            db: Mutex::new(conn),
            http: reqwest::Client::new(),
            running: Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
            reviews: Mutex::new(HashMap::new()),
            plans: Mutex::new(HashMap::new()),
            mcp: crate::mcp::McpManager::default(),
            data_dir: std::env::temp_dir(),
            trace_logs: Mutex::new(HashMap::new()),
            vision_caps: Mutex::new(HashMap::new()),
            ctx_windows: Mutex::new(HashMap::new()),
            tool_images: Mutex::new(HashMap::new()),
            image_engine: crate::imageengine::ImageEngine::new(&std::env::temp_dir()),
            engine_cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            backup_cancel: std::sync::atomic::AtomicBool::new(false),
            _in_use: None,
        };
        let ws = std::env::temp_dir().join(format!("oh-bake-src-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("keep.txt"), "stay\n").unwrap();
        let profile = {
            let conn = state.db.lock().unwrap();
            profiles::save(
                &conn,
                Profile {
                    id: "check".into(),
                    name: "Check".into(),
                    system_prompt: String::new(),
                    model: None,
                    fast_model: None,
                    heavy_model: None,
                    verify_command: Some("grep -qx ok out.txt".into()),
                    verify_max_retries: Some(0),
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
                },
            )
            .unwrap()
        };
        let events = Arc::new(Mutex::new(Vec::new()));
        let ev2 = events.clone();
        let ch = Channel::new(move |body| {
            if let InvokeResponseBody::Json(text) = body {
                ev2.lock().unwrap().push(text);
            }
            Ok(())
        });
        let detail = execute(
            &state,
            Spec {
                prompt: "write out.txt".into(),
                workspace: ws.clone(),
                profile_id: Some(profile.id),
                models: vec!["winner".into(), "loser".into()],
                use_tools: true,
            },
            &ch,
            Arc::new(AtomicBool::new(false)),
        )
        .await
        .unwrap()
        .unwrap();

        assert!(!ws.join("out.txt").exists());
        assert_eq!(
            std::fs::read_to_string(ws.join("keep.txt")).unwrap(),
            "stay\n"
        );
        assert!(
            db::list_conversations(&state.db.lock().unwrap())
                .unwrap()
                .is_empty()
        );

        {
            let reqs = seen.lock().unwrap();
            assert_eq!(reqs.len(), 4);
            assert!(reqs[0].contains("\"model\":\"winner\""));
            assert!(reqs[1].contains("\"model\":\"winner\""));
            assert!(reqs[2].contains("\"model\":\"loser\""));
            assert!(reqs[3].contains("\"model\":\"loser\""));
        }

        assert_eq!(detail.runs.len(), 2);
        let winner = &detail.runs[0];
        let loser = &detail.runs[1];
        assert_eq!(winner.model, "winner");
        assert_eq!(winner.verify_ok, Some(true));
        assert_eq!(winner.steps, 2);
        assert_eq!(winner.tool_calls, 1);
        assert!(winner.additions >= 1);
        assert_eq!(winner.errors, 0);
        assert_eq!(winner.json_repairs, 0);
        assert_eq!(winner.tokens_per_second, Some(4.0));
        assert!(winner.diff.contains("out.txt"));
        assert!(winner.error.is_none());
        assert_eq!(loser.verify_ok, Some(false));
        assert!(loser.diff.contains("no"));

        let stored = {
            let conn = state.db.lock().unwrap();
            let listed = list_summaries(&conn).unwrap();
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].id, detail.id);
            load(&conn, &detail.id).unwrap()
        };
        assert_eq!(stored.runs[0].verify_ok, Some(true));

        let view = {
            let conn = state.db.lock().unwrap();
            stage_winner(&conn, &winner.id).unwrap()
        };
        assert_eq!(view.source, "bakeoff");
        assert_eq!(view.workspace.as_str(), ws.to_string_lossy().as_ref());
        assert!(view.verify_command.as_deref().unwrap().contains("grep"));
        assert!(!ws.join("out.txt").exists());
        {
            let conn = state.db.lock().unwrap();
            changeset::resolve(&conn, &view.id, &ChangesetDecision::apply_all(&view)).unwrap();
        }
        assert_eq!(std::fs::read_to_string(ws.join("out.txt")).unwrap(), "ok\n");
        let checked = changeset::run_verify_command(
            &ws,
            "grep -qx ok out.txt",
            ShellPolicy::platform_default(),
        )
        .await;
        assert!(checked.0, "{}", checked.1);
        {
            let conn = state.db.lock().unwrap();
            changeset::save_verify(&conn, &view.id, checked.0, &checked.1).unwrap();
            let saved = changeset::load(&conn, &view.id).unwrap();
            assert_eq!(saved.verify_ok, Some(true));
        }

        assert!(
            events
                .lock()
                .unwrap()
                .iter()
                .any(|e| e.contains("finished"))
        );
        let _ = std::fs::remove_dir_all(&ws);
    }
}
