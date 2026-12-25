//! Sleep mode, Phase 1: real nights. See `docs/prd-sleep-mode.md`.
//!
//! A night runs the pipeline in [`crate::sleep`] and then acts on it:
//! - Wiki facts for projects whose wiki is on are written straight away
//!   through [`crate::wiki::write_page`]. A new page is created; a page that
//!   already exists only gets a dated section appended, so nothing a person
//!   wrote is ever rewritten. Each wiki is copied before the night's first
//!   write, so "Undo this night" can put pages back.
//! - Wiki facts for projects without a wiki, or chats outside any project,
//!   are held until the person files them from the Dream Journal.
//! - Memory changes are never applied during the night. They wait in
//!   Morning review until the person keeps, edits or rejects each one.
//!
//! Only one night runs at a time. The app shows the Sleep screen while one
//! runs, and waking stops the model call in flight.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::AppState;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::sleep::{self, Inputs, Options, Report};

pub const SETTING: &str = "sleep";
const WATERMARK: &str = "sleep.watermark";
/// Memory proposals rejected as wrong that later nights are told about.
const REMEMBER_WRONG: usize = 20;

// ---------------------------------------------------------------- settings

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SleepSettings {
    /// backend::model that sleeps. Empty: the person picks one when going to sleep.
    pub model: String,
    /// Optional second model for the verify step.
    pub verify_model: String,
    /// Optional smaller model for the per-chat digests, the longest stage.
    pub digest_model: String,
    /// Ollama embedding model. Empty: pick one that is installed. `off`: none.
    pub embed_model: String,
    /// Longest a night may run, in minutes. 0: until done.
    pub max_minutes: u64,
    /// Don't start on battery (macOS).
    pub only_on_ac: bool,
    /// Minutes to wait for running chats before skipping the night.
    pub wind_down_minutes: u64,
    /// How far back the first night reads, in days.
    pub first_night_days: u32,
    /// `direct` writes wiki pages during the night; `propose` holds them for the journal.
    pub wiki_writes: String,
    /// Chats left out of every night.
    pub excluded_chats: Vec<String>,
    /// Projects left out of every night.
    pub excluded_projects: Vec<String>,
    /// Include chats with no project and no folder.
    pub include_scratch: bool,
    /// Sleep at `schedule_time` on `schedule_days`.
    pub schedule: bool,
    /// Local time, `HH:MM`.
    pub schedule_time: String,
    /// Days of the week, 0 = Sunday.
    pub schedule_days: Vec<u8>,
    /// Sleep after `idle_minutes` with no use of the app.
    pub idle: bool,
    pub idle_minutes: u64,
}

impl Default for SleepSettings {
    fn default() -> Self {
        Self {
            model: String::new(),
            verify_model: String::new(),
            digest_model: String::new(),
            embed_model: String::new(),
            max_minutes: 0,
            only_on_ac: true,
            wind_down_minutes: 10,
            first_night_days: 7,
            wiki_writes: "direct".into(),
            excluded_chats: Vec::new(),
            excluded_projects: Vec::new(),
            include_scratch: true,
            schedule: false,
            schedule_time: "02:00".into(),
            schedule_days: (0..7).collect(),
            idle: false,
            idle_minutes: 60,
        }
    }
}

pub fn load_settings(conn: &Connection) -> AppResult<SleepSettings> {
    Ok(db::get_setting(conn, SETTING)?
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default())
}

pub fn save_settings(conn: &Connection, s: &SleepSettings) -> AppResult<SleepSettings> {
    let mut s = s.clone();
    s.model = s.model.trim().to_string();
    s.verify_model = s.verify_model.trim().to_string();
    s.digest_model = s.digest_model.trim().to_string();
    s.embed_model = s.embed_model.trim().to_string();
    if s.wiki_writes != "propose" {
        s.wiki_writes = "direct".into();
    }
    s.excluded_chats.sort();
    s.excluded_chats.dedup();
    s.excluded_projects.sort();
    s.excluded_projects.dedup();
    if crate::sleepwhen::parse_time(&s.schedule_time).is_none() {
        return Err(AppError::Other(
            "Write the sleep time as HH:MM, such as 02:00.".into(),
        ));
    }
    s.schedule_days.retain(|d| *d < 7);
    s.schedule_days.sort();
    s.schedule_days.dedup();
    s.idle_minutes = s.idle_minutes.clamp(5, 24 * 60);
    let raw = serde_json::to_string(&s).map_err(|e| AppError::Other(e.to_string()))?;
    db::set_setting(conn, SETTING, &raw)?;
    Ok(s)
}

/// "Don't dream about this chat".
pub fn set_chat_excluded(
    conn: &Connection,
    chat: &str,
    excluded: bool,
) -> AppResult<SleepSettings> {
    let mut s = load_settings(conn)?;
    s.excluded_chats.retain(|c| c != chat);
    if excluded {
        s.excluded_chats.push(chat.to_string());
    }
    save_settings(conn, &s)
}

// ---------------------------------------------------------------- runtime

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StageSpan {
    pub stage: String,
    pub started_at: String,
    pub ended_at: Option<String>,
}

/// What the Sleep screen shows. Sent as the `sleep-state` event.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// awake, drowsy, asleep or waking.
    pub state: String,
    pub night_id: Option<String>,
    pub started_at: Option<String>,
    /// settle, sort, consolidate, verify or wake.
    pub stage: Option<String>,
    /// What is being worked on: a chat title or a project name.
    pub detail: Option<String>,
    pub n: Option<usize>,
    pub of: Option<usize>,
    pub hypnogram: Vec<StageSpan>,
    /// Project names, and how many chats each has tonight, for the night sky.
    pub projects: Vec<SkyProject>,
    /// Chats waiting to finish before sleep starts.
    pub waiting_for: usize,
    /// The night that just ended, when awake.
    pub last_night: Option<String>,
    /// Why the night ended early or failed, when it did.
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SkyProject {
    pub id: String,
    pub name: String,
    pub chats: usize,
}

struct Runtime {
    status: Status,
    cancel: Option<Arc<AtomicBool>>,
}

fn runtime() -> &'static Mutex<Runtime> {
    static R: OnceLock<Mutex<Runtime>> = OnceLock::new();
    R.get_or_init(|| {
        Mutex::new(Runtime {
            status: Status {
                state: "awake".into(),
                ..Default::default()
            },
            cancel: None,
        })
    })
}

pub fn status() -> Status {
    runtime().lock().unwrap().status.clone()
}

/// Wakes the app: the model call in flight stops, and the night saves what
/// it has.
pub fn wake() -> bool {
    let mut rt = runtime().lock().unwrap();
    match &rt.cancel {
        Some(c) => {
            c.store(true, Ordering::Relaxed);
            rt.status.state = "waking".into();
            true
        }
        None => false,
    }
}

type Emit<'a> = &'a (dyn Fn(&Status) + Sync);

fn update(emit: Emit, f: impl FnOnce(&mut Status)) {
    let snapshot = {
        let mut rt = runtime().lock().unwrap();
        f(&mut rt.status);
        rt.status.clone()
    };
    emit(&snapshot);
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// Opens a new stage on the hypnogram, closing the one before.
fn enter_stage(status: &mut Status, stage: &str) {
    if status.stage.as_deref() == Some(stage) {
        return;
    }
    let t = now();
    if let Some(last) = status.hypnogram.last_mut().filter(|l| l.ended_at.is_none()) {
        last.ended_at = Some(t.clone());
    }
    status.hypnogram.push(StageSpan {
        stage: stage.into(),
        started_at: t,
        ended_at: None,
    });
    status.stage = Some(stage.into());
    status.detail = None;
    status.n = None;
    status.of = None;
}

/// True when this Mac runs on battery or in Low Power Mode.
pub fn on_battery() -> bool {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("pmset")
            .args(["-g", "batt"])
            .output();
        if let Ok(o) = out {
            let text = String::from_utf8_lossy(&o.stdout);
            if text.contains("'Battery Power'") {
                return true;
            }
        }
        let out = std::process::Command::new("pmset").arg("-g").output();
        if let Ok(o) = out {
            let text = String::from_utf8_lossy(&o.stdout);
            if text.lines().any(|l| {
                let mut w = l.split_whitespace();
                w.next() == Some("lowpowermode") && w.next() == Some("1")
            }) {
                return true;
            }
        }
    }
    false
}

/// Keeps the Mac from idle-sleeping (the display may still sleep) until dropped.
struct KeepAwake(Option<std::process::Child>);

impl KeepAwake {
    fn start() -> Self {
        #[cfg(target_os = "macos")]
        {
            let pid = std::process::id().to_string();
            return KeepAwake(
                std::process::Command::new("caffeinate")
                    .args(["-i", "-w", &pid])
                    .spawn()
                    .ok(),
            );
        }
        #[allow(unreachable_code)]
        KeepAwake(None)
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        if let Some(c) = &mut self.0 {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

// ---------------------------------------------------------------- a night

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StartOptions {
    /// Overrides the settings' model.
    pub model: Option<String>,
    /// Overrides the settings' limit.
    pub max_minutes: Option<u64>,
    /// Only these projects (ids).
    pub projects: Vec<String>,
    /// Start even with chats still running (they keep running).
    pub force: bool,
    /// Start on battery anyway.
    pub allow_battery: bool,
    /// manual, schedule, nap or headless.
    pub trigger: Option<String>,
    /// Read from here instead of the watermark (tests, headless --since).
    pub since: Option<String>,
    /// Override the settings' verify, digest and embedding models
    /// (headless). "off" turns embeddings off.
    pub verify_model: Option<String>,
    pub digest_model: Option<String>,
    pub embed_model: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NightSummary {
    pub id: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub trigger: String,
    /// drowsy, asleep, done, woken, skipped, failed.
    pub status: String,
    pub model: String,
    pub summary: String,
    pub error: Option<String>,
    pub pending: usize,
    pub seen: bool,
    /// Chats, messages and items from the saved report, when the night wrote one.
    pub chats: Option<usize>,
    pub messages: Option<usize>,
    pub items: Option<usize>,
}

fn report_stat(report: &Option<String>, key: &str) -> Option<usize> {
    let raw = report.as_ref()?;
    let value: Value = serde_json::from_str(raw).ok()?;
    value
        .get("stats")
        .and_then(|stats| stats.get(key))
        .and_then(Value::as_u64)
        .map(|n| n as usize)
}

fn summary_row(r: &rusqlite::Row) -> rusqlite::Result<NightSummary> {
    let report: Option<String> = r.get(10)?;
    Ok(NightSummary {
        id: r.get(0)?,
        started_at: r.get(1)?,
        ended_at: r.get(2)?,
        trigger: r.get(3)?,
        status: r.get(4)?,
        model: r.get(5)?,
        summary: r.get(6)?,
        error: r.get(7)?,
        pending: r.get::<_, i64>(8)? as usize,
        seen: r.get::<_, Option<String>>(9)?.is_some(),
        chats: report_stat(&report, "chats"),
        messages: report_stat(&report, "messages"),
        items: report_stat(&report, "items"),
    })
}

const SUMMARY_SQL: &str = "SELECT n.id, n.started_at, n.ended_at, n.trigger, n.status, n.model, n.summary, n.error,
        (SELECT COUNT(*) FROM sleep_proposals p WHERE p.night_id = n.id AND p.status IN ('pending', 'held')),
        n.seen_at, n.report
     FROM sleep_nights n";

pub fn list_nights(conn: &Connection) -> AppResult<Vec<NightSummary>> {
    let mut stmt = conn.prepare(&format!(
        "{SUMMARY_SQL} ORDER BY n.started_at DESC LIMIT 60"
    ))?;
    let rows = stmt.query_map([], summary_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Complete lightweight history for the grouped archive. Details remain loaded on selection.
pub fn archive_nights(conn: &Connection) -> AppResult<Vec<NightSummary>> {
    let mut stmt = conn.prepare(&format!(
        "{SUMMARY_SQL} ORDER BY n.started_at DESC, n.id DESC"
    ))?;
    let rows = stmt.query_map([], summary_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Memory proposals and held wiki pages waiting on the person, across nights.
pub fn pending_count(conn: &Connection) -> AppResult<usize> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sleep_proposals WHERE status IN ('pending', 'held')",
        [],
        |r| r.get(0),
    )?;
    Ok(n as usize)
}

fn rejected_texts(conn: &Connection) -> AppResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT payload FROM sleep_proposals WHERE target = 'memory' AND status = 'wrong'
         ORDER BY decided_at DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![REMEMBER_WRONG as i64], |r| r.get::<_, String>(0))?;
    Ok(rows
        .filter_map(|r| r.ok())
        .filter_map(|p| serde_json::from_str::<Value>(&p).ok())
        .filter_map(|v| v.get("text").and_then(Value::as_str).map(str::to_string))
        .collect())
}

#[allow(clippy::too_many_arguments)]
fn set_night(
    conn: &Connection,
    id: &str,
    status: &str,
    summary: Option<&str>,
    error: Option<&str>,
    stages: &[StageSpan],
    report: Option<&Value>,
    ended: bool,
) -> AppResult<()> {
    conn.execute(
        "UPDATE sleep_nights SET status = ?2,
            summary = COALESCE(?3, summary), error = COALESCE(?4, error),
            stages = ?5, report = COALESCE(?6, report),
            ended_at = CASE WHEN ?7 THEN ?8 ELSE ended_at END
         WHERE id = ?1",
        params![
            id,
            status,
            summary,
            error,
            serde_json::to_string(stages).unwrap_or_else(|_| "[]".into()),
            report.map(|r| r.to_string()),
            ended,
            now(),
        ],
    )?;
    Ok(())
}

/// Runs a night from start to end. Only one runs at a time; `emit` gets
/// every status change.
pub async fn run(state: &AppState, start: StartOptions, emit: Emit<'_>) -> AppResult<NightSummary> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut rt = runtime().lock().unwrap();
        if rt.cancel.is_some() {
            return Err(AppError::Other("Outrein is already asleep.".into()));
        }
        rt.cancel = Some(cancel.clone());
    }
    let result = run_inner(state, start, emit, cancel).await;
    let last = result.as_ref().ok().map(|n| n.id.clone());
    let note = match &result {
        Ok(n) if n.status == "skipped" || n.status == "failed" => n.error.clone(),
        Ok(_) => None,
        Err(e) => Some(e.to_string()),
    };
    {
        let mut rt = runtime().lock().unwrap();
        rt.cancel = None;
    }
    update(emit, |s| {
        *s = Status {
            state: "awake".into(),
            last_night: last,
            note,
            ..Default::default()
        };
    });
    result
}

async fn run_inner(
    state: &AppState,
    start: StartOptions,
    emit: Emit<'_>,
    cancel: Arc<AtomicBool>,
) -> AppResult<NightSummary> {
    let (mut settings, watermark, rejected) = {
        let conn = state.db.lock().unwrap();
        (
            load_settings(&conn)?,
            db::get_setting(&conn, WATERMARK)?,
            rejected_texts(&conn)?,
        )
    };
    let model = start
        .model
        .clone()
        .filter(|m| !m.trim().is_empty())
        .or_else(|| Some(settings.model.clone()).filter(|m| !m.is_empty()))
        .ok_or_else(|| AppError::Other("Pick a model to sleep with.".into()))?;
    state.check_place(&model)?;
    if settings.only_on_ac && !start.allow_battery && on_battery() {
        return Err(AppError::Other(
            "This Mac is on battery, so Outrein won't sleep. Plug it in, or allow sleeping on battery.".into(),
        ));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let started_at = now();
    let trigger = start.trigger.clone().unwrap_or_else(|| "manual".into());
    let since = start.since.clone().or(watermark).unwrap_or_else(|| {
        (chrono::Utc::now() - chrono::Duration::days(i64::from(settings.first_night_days.max(1))))
            .to_rfc3339()
    });
    state.db.lock().unwrap().execute(
        "INSERT INTO sleep_nights (id, started_at, trigger, status, model, since) VALUES (?1, ?2, ?3, 'drowsy', ?4, ?5)",
        params![id, started_at, trigger, model, since],
    )?;

    // Drowsy: let running chats finish first.
    update(emit, |s| {
        s.state = "drowsy".into();
        s.night_id = Some(id.clone());
        s.started_at = Some(started_at.clone());
        s.note = None;
        s.last_night = None;
    });
    let wind_down = Duration::from_secs(settings.wind_down_minutes * 60);
    let waited = Instant::now();
    loop {
        let running = state.running.lock().unwrap().len();
        update(emit, |s| s.waiting_for = running);
        if running == 0 || start.force {
            break;
        }
        if cancel.load(Ordering::Relaxed) || waited.elapsed() >= wind_down {
            let why = if cancel.load(Ordering::Relaxed) {
                "Woken before falling asleep."
            } else {
                "Chats were still running, so this night was skipped."
            };
            set_night(
                &state.db.lock().unwrap(),
                &id,
                "skipped",
                Some(why),
                Some(why),
                &[],
                None,
                true,
            )?;
            return night_summary(state, &id);
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }

    let _awake = KeepAwake::start();
    let (inputs, sky) = {
        let conn = state.db.lock().unwrap();
        let folders: HashMap<String, Option<String>> = crate::projects::list(&conn)?
            .into_iter()
            .map(|p| (p.id, p.workspace))
            .collect();
        crate::facts::backfill(&conn, &folders)?;
        let opts = Options {
            since: Some(since.clone()),
            projects: start.projects.clone(),
            include_scratch: settings.include_scratch,
            excluded_chats: settings.excluded_chats.clone(),
            excluded_projects: settings.excluded_projects.clone(),
            incremental: true,
            ..Default::default()
        };
        let inputs = sleep::gather(&conn, &state.data_dir, &opts)?;
        let sky = sky_for(&inputs);
        (inputs, sky)
    };
    set_night(
        &state.db.lock().unwrap(),
        &id,
        "asleep",
        None,
        None,
        &[],
        None,
        false,
    )?;
    update(emit, |s| {
        s.state = "asleep".into();
        s.waiting_for = 0;
        s.projects = sky;
        enter_stage(s, "settle");
    });

    for (set, over) in [
        (&mut settings.verify_model, &start.verify_model),
        (&mut settings.digest_model, &start.digest_model),
        (&mut settings.embed_model, &start.embed_model),
    ] {
        if let Some(m) = over {
            *set = m.trim().to_string();
        }
    }
    let embed_model = embedder(state, &settings).await;
    let opts = Options {
        model: model.clone(),
        verify_model: Some(settings.verify_model.clone()).filter(|m| !m.is_empty()),
        digest_model: Some(settings.digest_model.clone()).filter(|m| !m.is_empty()),
        embed_model,
        since: Some(since.clone()),
        max_minutes: start
            .max_minutes
            .or(Some(settings.max_minutes))
            .filter(|m| *m > 0),
        verify: true,
        rejected,
        cancel: cancel.clone(),
        ..Default::default()
    };
    let progress = |v: Value| {
        let stage = v
            .get("stage")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let detail = v
            .get("title")
            .or_else(|| v.get("project"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let n = v.get("n").and_then(Value::as_u64).map(|n| n as usize);
        let of = v.get("of").and_then(Value::as_u64).map(|n| n as usize);
        update(emit, |s| {
            if !stage.is_empty() {
                enter_stage(s, &stage);
            }
            if detail.is_some() {
                s.detail = detail;
            }
            if n.is_some() {
                s.n = n;
                s.of = of;
            }
        });
    };
    let synthesis_started = Instant::now();
    let allowed: Vec<String> = inputs
        .projects
        .iter()
        .filter(|p| {
            !settings.excluded_projects.contains(&p.id)
                && (start.projects.is_empty()
                    || start.projects.iter().any(|want| {
                        want.eq_ignore_ascii_case(&p.id) || want.eq_ignore_ascii_case(&p.name)
                    }))
        })
        .map(|p| p.id.clone())
        .collect();
    let report = match sleep::dry_run(state, inputs, &opts, &progress).await {
        Ok(r) => r,
        Err(e) => {
            let stages = status().hypnogram;
            set_night(
                &state.db.lock().unwrap(),
                &id,
                "failed",
                Some("The night failed."),
                Some(&e.to_string()),
                &stages,
                None,
                true,
            )?;
            return night_summary(state, &id);
        }
    };

    let woken = cancel.load(Ordering::Relaxed);
    let applied = apply(state, &id, &report, &settings)?;
    let mut synthesis_count = 0;
    let mut synthesis_error = None;
    if !woken && !report.stopped_early {
        let remaining = opts
            .max_minutes
            .map(|m| (m * 60).saturating_sub(synthesis_started.elapsed().as_secs()))
            .unwrap_or(90);
        if allowed.len() > 1 && remaining > 0 {
            update(emit, |s| enter_stage(s, "synthesize"));
            match crate::synthesis::run(
                state,
                &id,
                &opts,
                &allowed,
                &settings.excluded_chats,
                remaining,
            )
            .await
            {
                Ok(count) => synthesis_count = count,
                Err(e) => synthesis_error = Some(e.to_string()),
            }
        }
    }
    update(emit, |s| enter_stage(s, "wake"));
    let woken = woken || cancel.load(Ordering::Relaxed);
    let mut stages = status().hypnogram;
    if let Some(last) = stages.last_mut() {
        last.ended_at.get_or_insert_with(now);
    }
    let status_word = if woken || report.stopped_early {
        "woken"
    } else {
        "done"
    };
    let mut summary = summary_line(&report, &applied, status_word == "woken");
    if synthesis_count > 0 {
        summary.push_str(&format!(
            " Found {synthesis_count} cross-project idea(s) for review."
        ));
    }
    if synthesis_error.is_some() {
        summary.push_str(
            " Cross-project synthesis could not finish; the night's other work was saved.",
        );
    }
    let mut stored = serde_json::to_value(&report).unwrap_or(Value::Null);
    if let Some(o) = stored.as_object_mut() {
        o.remove("raw");
        o.insert(
            "synthesis".into(),
            serde_json::json!({"saved":synthesis_count,"error":synthesis_error}),
        );
        o.insert(
            "applied".into(),
            serde_json::to_value(&applied).unwrap_or(Value::Null),
        );
    }
    {
        let conn = state.db.lock().unwrap();
        set_night(
            &conn,
            &id,
            status_word,
            Some(&summary),
            None,
            &stages,
            Some(&stored),
            true,
        )?;
        // Only a whole night moves the watermark, so a woken night is read again next time.
        if status_word == "done" {
            db::set_setting(&conn, WATERMARK, &started_at)?;
        }
    }
    night_summary(state, &id)
}

/// The embedding model a night uses: the one set for Sleep, else the one
/// set for code search, else an installed one (nomic-embed-text first).
pub async fn embedder(state: &AppState, settings: &SleepSettings) -> Option<String> {
    let set = settings.embed_model.trim();
    if set.eq_ignore_ascii_case("off") {
        return None;
    }
    if !set.is_empty() {
        return Some(set.to_string());
    }
    let (saved, base) = {
        let conn = state.db.lock().unwrap();
        (
            db::get_setting(&conn, db::SETTING_EMBEDDING_MODEL)
                .ok()
                .flatten()
                .unwrap_or_default(),
            crate::index::ollama_base_url(&conn).ok()?,
        )
    };
    if !saved.trim().is_empty() {
        return Some(saved.trim().to_string());
    }
    let found = crate::ollama::Ollama::new(base)
        .embedding_models()
        .await
        .ok()?;
    found
        .iter()
        .find(|m| m.starts_with("nomic-embed-text:") || m.as_str() == "nomic-embed-text")
        .or_else(|| found.first())
        .cloned()
}

fn sky_for(inputs: &Inputs) -> Vec<SkyProject> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for c in &inputs.chats {
        *counts
            .entry(c.project_id.clone().unwrap_or_default())
            .or_default() += 1;
    }
    let mut sky: Vec<SkyProject> = counts
        .into_iter()
        .map(|(id, chats)| SkyProject {
            name: inputs
                .projects
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "Other chats".into()),
            id,
            chats,
        })
        .collect();
    sky.sort_by_key(|p| std::cmp::Reverse(p.chats));
    sky
}

fn night_summary(state: &AppState, id: &str) -> AppResult<NightSummary> {
    let conn = state.db.lock().unwrap();
    conn.query_row(
        &format!("{SUMMARY_SQL} WHERE n.id = ?1"),
        params![id],
        summary_row,
    )
    .map_err(AppError::from)
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    pub memory_proposals: usize,
    pub pages_created: usize,
    pub pages_updated: usize,
    pub facts_filed: usize,
    pub held: usize,
    /// New facts in the graph.
    pub facts_new: usize,
    /// Known facts seen again.
    pub facts_confirmed: usize,
    /// Known facts replaced by newer ones.
    pub facts_superseded: usize,
    /// Known facts the code shows are out of date.
    pub facts_outdated: usize,
    pub facts_faded: usize,
    /// Wiki lines struck as out of date.
    pub lines_struck: usize,
}

fn summary_line(r: &Report, a: &Applied, woken: bool) -> String {
    let pages = a.pages_created + a.pages_updated;
    let mut parts = vec![if r.stats.chats == 0 {
        "Nothing new to read".to_string()
    } else {
        format!(
            "Read {} chat{}",
            r.stats.chats,
            if r.stats.chats == 1 { "" } else { "s" }
        )
    }];
    if pages > 0 {
        parts.push(format!(
            "filed {} fact{} on {pages} wiki page{}",
            a.facts_filed,
            if a.facts_filed == 1 { "" } else { "s" },
            if pages == 1 { "" } else { "s" }
        ));
    }
    if a.memory_proposals > 0 {
        parts.push(format!(
            "{} memor{} to review",
            a.memory_proposals,
            if a.memory_proposals == 1 { "y" } else { "ies" }
        ));
    }
    if a.held > 0 {
        parts.push(format!(
            "{} fact{} waiting for a wiki",
            a.held,
            if a.held == 1 { "" } else { "s" }
        ));
    }
    if a.facts_confirmed > 0 {
        parts.push(format!(
            "{} known fact{} seen again",
            a.facts_confirmed,
            if a.facts_confirmed == 1 { "" } else { "s" }
        ));
    }
    let old = a.facts_outdated + a.facts_superseded;
    if old > 0 {
        parts.push(format!(
            "{old} out-of-date fact{} retired",
            if old == 1 { "" } else { "s" }
        ));
    }
    let mut line = parts.join(", ");
    line.push('.');
    if woken {
        line.push_str(" Woken before the end; the rest is read again next night.");
    }
    line
}

/// Where a fact came from, for the page and for the journal.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SourceChat {
    pub id: String,
    pub title: String,
    pub date: String,
}

fn source_chats(report: &Report, items: &[String]) -> Vec<SourceChat> {
    let mut out: Vec<SourceChat> = Vec::new();
    for e in &report.episodes {
        for it in &e.items {
            if items.contains(&it.id) && !out.iter().any(|c| c.id == e.chat_id) {
                out.push(SourceChat {
                    id: e.chat_id.clone(),
                    title: e.title.clone(),
                    date: it.date.clone(),
                });
            }
        }
    }
    out
}

/// Saves the night's proposals and writes the wiki pages it may.
fn apply(
    state: &AppState,
    night: &str,
    report: &Report,
    settings: &SleepSettings,
) -> AppResult<Applied> {
    let conn = state.db.lock().unwrap();
    let mut applied = Applied::default();
    let pending: Vec<String> = {
        let mut stmt = conn.prepare(
            "SELECT payload FROM sleep_proposals WHERE target = 'memory' AND status = 'pending'",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        rows.filter_map(|r| r.ok())
            .filter_map(|p| serde_json::from_str::<Value>(&p).ok())
            .filter_map(|v| {
                v.get("text")
                    .and_then(Value::as_str)
                    .map(|t| t.to_lowercase())
            })
            .collect()
    };
    let stamp = now();
    // Where each chat was read to, so the next night starts after it.
    for e in &report.episodes {
        if e.error.is_none() && !e.last_message_id.is_empty() {
            sleep::save_progress(
                &conn,
                &e.chat_id,
                &e.last_message_id,
                &e.prefix_hash,
                &e.summary,
            )?;
        }
    }
    for (id, v) in &report.fact_embeddings {
        conn.execute(
            "UPDATE sleep_facts SET embedding = ?2, embed_model = ?3 WHERE id = ?1",
            params![id, crate::facts::to_blob(v), report.embed_model],
        )?;
    }
    let mut strike: Vec<(String, String)> = Vec::new();
    for p in &report.proposals {
        let chats = source_chats(report, &p.items);
        let mut payload = serde_json::to_value(p).unwrap_or(Value::Null);
        payload["chats"] = serde_json::to_value(&chats).unwrap_or(Value::Null);
        if p.target == "wiki" {
            let fact_id = uuid::Uuid::new_v4().to_string();
            payload["factId"] = Value::String(fact_id.clone());
            crate::facts::insert(
                &conn,
                &crate::facts::Fact {
                    id: fact_id.clone(),
                    project_id: p.project_id.clone().unwrap_or_default(),
                    page: p.page.clone(),
                    title: p.title.clone(),
                    kind: "fact".into(),
                    text: p.text.clone(),
                    confidence: 0.7,
                    first_seen: stamp.clone(),
                    last_seen: stamp.clone(),
                    seen_count: 1,
                    status: "active".into(),
                    sources: p.sources.clone(),
                    chats: chats
                        .iter()
                        .map(|c| crate::facts::ChatRef {
                            id: c.id.clone(),
                            title: c.title.clone(),
                            date: c.date.clone(),
                        })
                        .collect(),
                    files: p.files.clone(),
                    checked_at: (!p.files.is_empty()).then(|| stamp.clone()),
                    night_id: Some(night.to_string()),
                    embedding: p.embedding.clone(),
                    embed_model: p.embedding.as_ref().and(report.embed_model.clone()),
                    ..Default::default()
                },
            )?;
            applied.facts_new += 1;
            for old in &p.supersedes {
                crate::facts::set_status(
                    &conn,
                    old,
                    "superseded",
                    Some(&format!("replaced: {}", p.text)),
                    Some(&fact_id),
                )?;
                applied.facts_superseded += 1;
                strike.push((old.clone(), format!("now: {}", p.text)));
            }
        }
        let status = if p.target == "memory" {
            // An earlier night may already be asking the same thing.
            if !p.text.is_empty() && pending.contains(&p.text.to_lowercase()) {
                continue;
            }
            applied.memory_proposals += 1;
            "pending"
        } else {
            "held"
        };
        conn.execute(
            "INSERT INTO sleep_proposals (id, night_id, target, op, project_id, payload, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                uuid::Uuid::new_v4().to_string(),
                night,
                p.target,
                p.op,
                p.project_id.as_deref().filter(|s| !s.is_empty()),
                payload.to_string(),
                status,
                now(),
            ],
        )?;
    }
    if settings.wiki_writes == "direct" {
        let projects: Vec<String> = {
            let mut stmt = conn.prepare(
                "SELECT DISTINCT project_id FROM sleep_proposals WHERE night_id = ?1 AND status = 'held' AND project_id IS NOT NULL",
            )?;
            let rows = stmt.query_map(params![night], |r| r.get::<_, String>(0))?;
            rows.filter_map(|r| r.ok()).collect()
        };
        for pid in projects {
            if crate::wiki::enabled(&conn, &pid)? {
                let done = file_project(&conn, &state.data_dir, night, &pid)?;
                applied.pages_created += done.created;
                applied.pages_updated += done.updated;
                applied.facts_filed += done.facts;
            }
        }
    }
    applied.held = conn.query_row(
        "SELECT COUNT(*) FROM sleep_proposals WHERE night_id = ?1 AND status = 'held'",
        params![night],
        |r| r.get::<_, i64>(0),
    )? as usize;

    // Known facts seen again.
    for c in &report.confirmations {
        let chats: Vec<crate::facts::ChatRef> = source_chats(report, &c.items)
            .into_iter()
            .map(|c| crate::facts::ChatRef {
                id: c.id,
                title: c.title,
                date: c.date,
            })
            .collect();
        if crate::facts::confirm(&conn, &c.fact_id, &c.sources, &chats, &stamp)? {
            applied.facts_confirmed += 1;
        }
    }
    // Known facts checked against files that changed.
    for r in &report.rechecks {
        match r.verdict.as_str() {
            "outdated" | "gone" => {
                crate::facts::set_status(&conn, &r.fact_id, "stale", Some(&r.reason), None)?;
                applied.facts_outdated += 1;
                strike.push((r.fact_id.clone(), r.reason.clone()));
            }
            "skipped" => {}
            verdict => {
                let factor = if verdict == "unsure" { 0.85 } else { 1.0 };
                conn.execute(
                    "UPDATE sleep_facts SET files = ?2, checked_at = ?3, confidence = confidence * ?4 WHERE id = ?1",
                    params![
                        r.fact_id,
                        serde_json::to_string(&r.files).unwrap_or_else(|_| "[]".into()),
                        stamp,
                        factor
                    ],
                )?;
            }
        }
    }
    // Retired facts are struck through where a night filed them.
    for (id, why) in strike {
        let Some(f) = crate::facts::get(&conn, &id)? else {
            continue;
        };
        let Some(page) = f.page.as_deref().filter(|_| f.filed) else {
            continue;
        };
        if f.project_id.is_empty() || !crate::wiki::enabled(&conn, &f.project_id)? {
            continue;
        }
        let wiki = crate::wiki::dir(&state.data_dir, &f.project_id)?;
        snapshot(&state.data_dir, night, &f.project_id, &wiki)?;
        if crate::facts::strike_in_wiki(&wiki, page, &f.text, &why)? {
            applied.lines_struck += 1;
            let path = format!("pages/{page}.md");
            let text = std::fs::read_to_string(wiki.join(&path)).unwrap_or_default();
            conn.execute(
                "INSERT OR IGNORE INTO sleep_wiki_writes (night_id, project_id, path, hash, existed) VALUES (?1, ?2, ?3, ?4, 1)",
                params![night, f.project_id, path, hash(&text)],
            )?;
            conn.execute(
                "UPDATE sleep_wiki_writes SET hash = ?4 WHERE night_id = ?1 AND project_id = ?2 AND path = ?3",
                params![night, f.project_id, path, hash(&text)],
            )?;
        }
    }
    applied.facts_faded = crate::facts::fade(&conn, chrono::Utc::now())?;
    Ok(applied)
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Filed {
    pub created: usize,
    pub updated: usize,
    pub facts: usize,
}

fn dreams_dir(data_dir: &Path, night: &str) -> PathBuf {
    data_dir.join("dreams").join(night)
}

fn hash(text: &str) -> String {
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    format!("{:x}", h.finalize())
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Copies a wiki (without `sources/`) before a night's first write to it.
fn snapshot(data_dir: &Path, night: &str, project: &str, wiki: &Path) -> AppResult<()> {
    let to = dreams_dir(data_dir, night)
        .join("wiki-before")
        .join(project);
    if to.exists() {
        return Ok(());
    }
    let io =
        |e: std::io::Error| AppError::Other(format!("couldn't copy the wiki before writing: {e}"));
    std::fs::create_dir_all(&to).map_err(io)?;
    if wiki.join("pages").is_dir() {
        copy_dir(&wiki.join("pages"), &to.join("pages")).map_err(io)?;
    }
    for f in ["index.md", "log.md"] {
        if wiki.join(f).exists() {
            std::fs::copy(wiki.join(f), to.join(f)).map_err(io)?;
        }
    }
    Ok(())
}

fn cite(chats: &[SourceChat]) -> String {
    match chats {
        [] => String::new(),
        [c] => format!(" _(from “{}”, {})_", c.title, c.date),
        [c, rest @ ..] => format!(
            " _(from “{}”, {}, and {} more)_",
            c.title,
            c.date,
            rest.len()
        ),
    }
}

/// Writes a project's held wiki facts, page by page.
pub fn file_project(
    conn: &Connection,
    data_dir: &Path,
    night: &str,
    project: &str,
) -> AppResult<Filed> {
    let wiki = crate::wiki::dir(data_dir, project)?;
    let rows: Vec<(String, Value)> = {
        let mut stmt = conn.prepare(
            "SELECT id, payload FROM sleep_proposals
             WHERE night_id = ?1 AND project_id = ?2 AND target = 'wiki' AND status = 'held'
             ORDER BY rowid",
        )?;
        let rows = stmt.query_map(params![night, project], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        rows.filter_map(|r| r.ok())
            .filter_map(|(id, p)| serde_json::from_str(&p).ok().map(|v| (id, v)))
            .collect()
    };
    let mut filed = Filed::default();
    if rows.is_empty() {
        return Ok(filed);
    }
    snapshot(data_dir, night, project, &wiki)?;
    let mut pages: BTreeMap<String, Vec<&(String, Value)>> = BTreeMap::new();
    for row in &rows {
        let page = row
            .1
            .get("page")
            .and_then(Value::as_str)
            .unwrap_or("notes")
            .to_string();
        pages.entry(page).or_default().push(row);
    }
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    for (page, facts) in pages {
        let path = format!("pages/{page}.md");
        let full = wiki.join(&path);
        let existed = full.exists();
        let first = &facts[0].1;
        let title = first
            .get("title")
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
            .unwrap_or(&page)
            .to_string();
        let category = first
            .get("category")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let bullets: Vec<String> = facts
            .iter()
            .map(|(_, v)| {
                let chats: Vec<SourceChat> = v
                    .get("chats")
                    .cloned()
                    .and_then(|c| serde_json::from_value(c).ok())
                    .unwrap_or_default();
                format!(
                    "- {}{}",
                    v.get("text").and_then(Value::as_str).unwrap_or(""),
                    cite(&chats)
                )
            })
            .collect();
        let (content, mode, summary) = if existed {
            (
                format!("## Learned while asleep, {today}\n\n{}", bullets.join("\n")),
                "append",
                String::new(),
            )
        } else {
            let summary: String = facts[0]
                .1
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .chars()
                .take(120)
                .collect();
            (
                format!("# {title}\n\n{}", bullets.join("\n")),
                "replace",
                summary,
            )
        };
        match crate::wiki::write_page(&wiki, &path, &content, &summary, &category, mode) {
            Ok(_) => {
                let text = std::fs::read_to_string(&full).unwrap_or_default();
                conn.execute(
                    "INSERT OR REPLACE INTO sleep_wiki_writes (night_id, project_id, path, hash, existed) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![night, project, path, hash(&text), existed],
                )?;
                for (id, v) in &facts {
                    conn.execute(
                        "UPDATE sleep_proposals SET status = 'applied', decided_at = ?2 WHERE id = ?1",
                        params![id, now()],
                    )?;
                    if let Some(fact) = v.get("factId").and_then(Value::as_str) {
                        conn.execute(
                            "UPDATE sleep_facts SET filed = 1, page = ?2 WHERE id = ?1",
                            params![fact, page],
                        )?;
                    }
                }
                filed.facts += facts.len();
                if existed {
                    filed.updated += 1;
                } else {
                    filed.created += 1;
                }
            }
            Err(e) => {
                // A full page or a bad name leaves these facts held, with the reason.
                for (id, _) in &facts {
                    conn.execute(
                        "UPDATE sleep_proposals SET payload = json_set(payload, '$.error', ?2) WHERE id = ?1",
                        params![id, e],
                    )?;
                }
            }
        }
    }
    let short: String = night.chars().take(8).collect();
    let _ = crate::wiki::log_event(
        &wiki,
        "sleep",
        &format!(
            "night {short}: {} facts, {} pages created, {} updated",
            filed.facts, filed.created, filed.updated
        ),
    );
    Ok(filed)
}

/// Turns a project's wiki on (if needed) and files what a night held for it.
pub fn file_held(
    conn: &Connection,
    data_dir: &Path,
    night: &str,
    project: &str,
) -> AppResult<Filed> {
    if !crate::wiki::enabled(conn, project)? {
        crate::wiki::set_enabled(conn, data_dir, project, true)?;
    }
    file_project(conn, data_dir, night, project)
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Undone {
    pub restored: Vec<String>,
    /// Pages changed since the night, left alone.
    pub skipped: Vec<String>,
}

/// Puts back the pages a night wrote in a project (or every project), except
/// pages that changed since.
pub fn undo(
    conn: &Connection,
    data_dir: &Path,
    night: &str,
    project: Option<&str>,
) -> AppResult<Undone> {
    let rows: Vec<(String, String, String, bool)> = {
        let mut stmt = conn.prepare(
            "SELECT project_id, path, hash, existed FROM sleep_wiki_writes
             WHERE night_id = ?1 AND undone_at IS NULL AND (?2 IS NULL OR project_id = ?2)",
        )?;
        let rows = stmt.query_map(params![night, project], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?;
        rows.filter_map(|r| r.ok()).collect()
    };
    let mut out = Undone::default();
    let mut touched: HashMap<String, usize> = HashMap::new();
    for (pid, path, written, existed) in rows {
        let wiki = crate::wiki::dir(data_dir, &pid)?;
        let current = std::fs::read_to_string(wiki.join(&path)).unwrap_or_default();
        if hash(&current) != written {
            out.skipped.push(path);
            continue;
        }
        if existed {
            let before = dreams_dir(data_dir, night)
                .join("wiki-before")
                .join(&pid)
                .join(&path);
            std::fs::copy(&before, wiki.join(&path))
                .map_err(|e| AppError::Other(format!("couldn't restore {path}: {e}")))?;
        } else {
            crate::wiki::delete_page(&wiki, &path)?;
        }
        conn.execute(
            "UPDATE sleep_wiki_writes SET undone_at = ?4 WHERE night_id = ?1 AND project_id = ?2 AND path = ?3",
            params![night, pid, path, now()],
        )?;
        conn.execute(
            "UPDATE sleep_proposals SET status = 'undone' WHERE night_id = ?1 AND project_id = ?2 AND status = 'applied' AND json_extract(payload, '$.page') = ?3",
            params![night, pid, path.trim_start_matches("pages/").trim_end_matches(".md")],
        )?;
        *touched.entry(pid).or_default() += 1;
        out.restored.push(path);
    }
    let short: String = night.chars().take(8).collect();
    for (pid, n) in touched {
        if let Ok(wiki) = crate::wiki::dir(data_dir, &pid) {
            let _ = crate::wiki::log_event(
                &wiki,
                "sleep",
                &format!("undid night {short}: {n} pages put back"),
            );
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- the journal

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalView {
    pub id: String,
    pub night_id: String,
    pub target: String,
    pub op: String,
    pub project_id: Option<String>,
    pub status: String,
    pub text: String,
    pub page: Option<String>,
    pub title: Option<String>,
    pub reason: Option<String>,
    pub verdict: Option<String>,
    pub error: Option<String>,
    /// The saved memories it changes, as they read now.
    pub memories: Vec<MemoryRef>,
    pub chats: Vec<SourceChat>,
    /// Message ids behind it, for "open the chat at this message".
    pub sources: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryRef {
    pub id: String,
    /// None when the memory is gone.
    pub text: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WikiWrite {
    pub project_id: String,
    pub path: String,
    pub existed: bool,
    pub undone: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NightDetail {
    pub night: NightSummary,
    pub since: Option<String>,
    pub stages: Vec<StageSpan>,
    pub stats: Value,
    pub applied: Value,
    pub dropped: usize,
    pub proposals: Vec<ProposalView>,
    pub writes: Vec<WikiWrite>,
    /// Project id → name, for every project the night touched.
    pub projects: BTreeMap<String, String>,
}

fn strs(v: &Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn opt_str(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn night_detail(conn: &Connection, id: &str) -> AppResult<NightDetail> {
    let night = conn
        .query_row(
            &format!("{SUMMARY_SQL} WHERE n.id = ?1"),
            params![id],
            summary_row,
        )
        .optional()?
        .ok_or_else(|| AppError::Other("That night is gone.".into()))?;
    let (since, stages, report): (Option<String>, String, Option<String>) = conn.query_row(
        "SELECT since, stages, report FROM sleep_nights WHERE id = ?1",
        params![id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let report: Value = report
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or(Value::Null);
    let memories: HashMap<String, String> = crate::memory::list(conn)?
        .into_iter()
        .map(|m| (m.id, m.text))
        .collect();
    let mut proposals = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT id, target, op, project_id, status, payload FROM sleep_proposals WHERE night_id = ?1 ORDER BY rowid",
        )?;
        let rows = stmt.query_map(params![id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
            ))
        })?;
        for row in rows {
            let (pid, target, op, project_id, status, payload) = row?;
            let v: Value = serde_json::from_str(&payload).unwrap_or(Value::Null);
            proposals.push(ProposalView {
                id: pid,
                night_id: id.to_string(),
                target,
                op,
                project_id,
                status,
                text: opt_str(&v, "text").unwrap_or_default(),
                page: opt_str(&v, "page"),
                title: opt_str(&v, "title"),
                reason: opt_str(&v, "reason"),
                verdict: opt_str(&v, "verdict"),
                error: opt_str(&v, "error"),
                memories: strs(&v, "memories")
                    .into_iter()
                    .map(|m| MemoryRef {
                        text: memories.get(&m).cloned(),
                        id: m,
                    })
                    .collect(),
                chats: v
                    .get("chats")
                    .cloned()
                    .and_then(|c| serde_json::from_value(c).ok())
                    .unwrap_or_default(),
                sources: strs(&v, "sources"),
            });
        }
    }
    let writes: Vec<WikiWrite> = {
        let mut stmt = conn.prepare(
            "SELECT project_id, path, existed, undone_at FROM sleep_wiki_writes WHERE night_id = ?1 ORDER BY project_id, path",
        )?;
        let rows = stmt.query_map(params![id], |r| {
            Ok(WikiWrite {
                project_id: r.get(0)?,
                path: r.get(1)?,
                existed: r.get(2)?,
                undone: r.get::<_, Option<String>>(3)?.is_some(),
            })
        })?;
        rows.collect::<Result<_, _>>()?
    };
    let mut projects = BTreeMap::new();
    for p in crate::projects::list(conn)? {
        if proposals
            .iter()
            .any(|x| x.project_id.as_deref() == Some(&p.id))
            || writes.iter().any(|w| w.project_id == p.id)
        {
            projects.insert(p.id, p.name);
        }
    }
    Ok(NightDetail {
        night,
        since,
        stages: serde_json::from_str(&stages).unwrap_or_default(),
        stats: report.get("stats").cloned().unwrap_or(Value::Null),
        applied: report.get("applied").cloned().unwrap_or(Value::Null),
        dropped: report
            .get("dropped")
            .and_then(Value::as_array)
            .map_or(0, Vec::len),
        proposals,
        writes,
        projects,
    })
}

pub fn mark_seen(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE sleep_nights SET seen_at = ?2 WHERE id = ?1 AND seen_at IS NULL",
        params![id, now()],
    )?;
    Ok(())
}

pub fn delete_night(conn: &Connection, data_dir: &Path, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM sleep_nights WHERE id = ?1", params![id])?;
    let _ = std::fs::remove_dir_all(dreams_dir(data_dir, id));
    Ok(())
}

/// The person's answer to a memory proposal in Morning review.
/// `keep` applies it, `edit` applies `text` instead, `reject` says no, and
/// `wrong` says no and teaches later nights not to suggest it again.
pub fn decide(conn: &Connection, id: &str, action: &str, text: Option<&str>) -> AppResult<String> {
    let (target, op, status, payload): (String, String, String, String) = conn
        .query_row(
            "SELECT target, op, status, payload FROM sleep_proposals WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::Other("That suggestion is gone.".into()))?;
    if status != "pending" {
        return Err(AppError::Other(
            "That suggestion was already answered.".into(),
        ));
    }
    if target != "memory" {
        return Err(AppError::Other(
            "Only memory suggestions are answered one by one.".into(),
        ));
    }
    let v: Value = serde_json::from_str(&payload).unwrap_or(Value::Null);
    let new_status = match action {
        "keep" | "edit" => {
            let body = match action {
                "edit" => text
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .ok_or_else(|| AppError::Other("Write the memory first.".into()))?
                    .to_string(),
                _ => opt_str(&v, "text").unwrap_or_default(),
            };
            let mems = strs(&v, "memories");
            let chat = v
                .get("chats")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(|c| c.get("id"))
                .and_then(Value::as_str)
                .map(str::to_string);
            match op.as_str() {
                "add" => {
                    crate::memory::add(conn, &body, Some(chat.as_deref().unwrap_or("sleep")))?;
                }
                "update" => {
                    let m = mems
                        .first()
                        .ok_or_else(|| AppError::Other("No memory to update.".into()))?;
                    crate::memory::update(conn, m, &body)?;
                }
                "merge" => {
                    let (first, rest) = mems
                        .split_first()
                        .ok_or_else(|| AppError::Other("No memories to merge.".into()))?;
                    crate::memory::update(conn, first, &body)?;
                    for m in rest {
                        crate::memory::delete(conn, m)?;
                    }
                }
                "retire" => {
                    for m in &mems {
                        crate::memory::delete(conn, m)?;
                    }
                }
                other => return Err(AppError::Other(format!("Unknown change `{other}`."))),
            }
            if action == "edit" { "edited" } else { "kept" }
        }
        "reject" => "rejected",
        "wrong" => "wrong",
        other => return Err(AppError::Other(format!("Unknown answer `{other}`."))),
    };
    conn.execute(
        "UPDATE sleep_proposals SET status = ?2, decided_at = ?3,
            payload = CASE WHEN ?4 IS NULL THEN payload ELSE json_set(payload, '$.text', ?4) END
         WHERE id = ?1",
        params![
            id,
            new_status,
            now(),
            if action == "edit" {
                text.map(str::trim)
            } else {
                None
            }
        ],
    )?;
    Ok(new_status.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sleep::{Episode, Item, Proposal, Stats};

    #[test]
    fn archive_keeps_nights_beyond_the_recent_limit() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        for i in 0..75 {
            conn.execute("INSERT INTO sleep_nights (id,started_at,trigger,status,model,summary) VALUES (?1,?2,'manual','done','model','')",
                params![format!("night-{i}"), format!("2025-{:02}-01T12:00:00Z", i % 12 + 1)]).unwrap();
        }
        assert_eq!(list_nights(&conn).unwrap().len(), 60);
        assert_eq!(archive_nights(&conn).unwrap().len(), 75);
    }

    #[test]
    fn archive_includes_read_counts_from_the_saved_report() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        conn.execute(
            "INSERT INTO sleep_nights (id,started_at,trigger,status,model,summary,report) VALUES ('quiet','2026-12-22T03:13:00Z','idle','done','model','Nothing new to read.','{\"stats\":{\"chats\":0,\"messages\":0,\"items\":0}}')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sleep_nights (id,started_at,trigger,status,model,summary,report) VALUES ('busy','2026-12-22T04:21:00Z','manual','done','model','Read 12 chats.','{\"stats\":{\"chats\":12,\"messages\":640,\"items\":41}}')",
            [],
        )
        .unwrap();
        let nights = archive_nights(&conn).unwrap();
        let busy = nights.iter().find(|n| n.id == "busy").unwrap();
        let quiet = nights.iter().find(|n| n.id == "quiet").unwrap();
        assert_eq!(
            (busy.chats, busy.messages, busy.items),
            (Some(12), Some(640), Some(41))
        );
        assert_eq!(
            (quiet.chats, quiet.messages, quiet.items),
            (Some(0), Some(0), Some(0))
        );
    }

    fn temp_dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("oh-night-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn proposal(
        target: &str,
        op: &str,
        text: &str,
        project: Option<&str>,
        page: Option<&str>,
        memories: &[&str],
    ) -> Proposal {
        Proposal {
            target: target.into(),
            op: op.into(),
            text: text.into(),
            memories: memories.iter().map(|m| m.to_string()).collect(),
            project_id: project.map(str::to_string),
            page: page.map(str::to_string),
            title: page.map(|p| format!("Title of {p}")),
            category: Some("Code".into()),
            reason: None,
            items: vec!["i1".into()],
            sources: vec!["m1".into()],
            verdict: Some("ok".into()),
            supersedes: Vec::new(),
            named_files: Vec::new(),
            files: Vec::new(),
            embedding: None,
        }
    }

    fn report(proposals: Vec<Proposal>) -> Report {
        Report {
            dry_run: false,
            model: "m".into(),
            verify_model: None,
            window: 8192,
            since: None,
            started_at: now(),
            ended_at: now(),
            seconds: 1.0,
            stopped_early: false,
            stats: Stats::default(),
            episodes: vec![Episode {
                chat_id: "c1".into(),
                title: "Levels".into(),
                project_id: Some("p1".into()),
                summary: String::new(),
                items: vec![Item {
                    id: "i1".into(),
                    kind: "fact".into(),
                    scope: "project".into(),
                    text: "t".into(),
                    sources: vec!["m1".into()],
                    chat_id: "c1".into(),
                    date: "2026-12-14".into(),
                }],
                chunks: 1,
                error: None,
                last_message_id: String::new(),
                prefix_hash: String::new(),
                skipped: 0,
            }],
            proposals,
            dropped: Vec::new(),
            raw: Vec::new(),
            confirmations: Vec::new(),
            rechecks: Vec::new(),
            digest_model: None,
            embed_model: None,
            fact_embeddings: Vec::new(),
        }
    }

    fn setup() -> (Connection, PathBuf, String) {
        let conn = db::open_in_memory().unwrap();
        let data = temp_dir();
        let p = crate::projects::create(
            &conn,
            crate::projects::ProjectDraft {
                name: "Breakout".into(),
                ..Default::default()
            },
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sleep_nights (id, started_at, trigger, status, model) VALUES ('n1', ?1, 'manual', 'asleep', 'm')",
            params![now()],
        )
        .unwrap();
        (conn, data, p.id)
    }

    fn state_with(conn: Connection, data: PathBuf) -> AppState {
        AppState {
            db: Mutex::new(conn),
            http: reqwest::Client::new(),
            running: Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
            reviews: Mutex::new(HashMap::new()),
            plans: Mutex::new(HashMap::new()),
            mcp: crate::mcp::McpManager::default(),
            data_dir: data.clone(),
            trace_logs: Mutex::new(HashMap::new()),
            vision_caps: Mutex::new(HashMap::new()),
            ctx_windows: Mutex::new(HashMap::new()),
            tool_images: Mutex::new(HashMap::new()),
            image_engine: crate::imageengine::ImageEngine::new(&data),
            engine_cancel: Arc::new(AtomicBool::new(false)),
            backup_cancel: std::sync::atomic::AtomicBool::new(false),
            _in_use: None,
        }
    }

    #[test]
    fn wiki_facts_are_filed_for_wikis_that_are_on_and_held_for_the_rest() {
        let (conn, data, pid) = setup();
        crate::wiki::set_enabled(&conn, &data, &pid, true).unwrap();
        let state = state_with(conn, data.clone());
        let r = report(vec![
            proposal(
                "wiki",
                "create",
                "Levels live in src/levels.json.",
                Some(&pid),
                Some("levels"),
                &[],
            ),
            proposal(
                "wiki",
                "create",
                "Run npm run test:levels after edits.",
                Some(&pid),
                Some("levels"),
                &[],
            ),
            proposal("wiki", "create", "Unfiled fact.", None, Some("misc"), &[]),
            proposal("memory", "add", "Prefers short answers.", None, None, &[]),
        ]);
        let applied = apply(&state, "n1", &r, &SleepSettings::default()).unwrap();
        assert_eq!(
            (
                applied.pages_created,
                applied.facts_filed,
                applied.memory_proposals,
                applied.held
            ),
            (1, 2, 1, 1)
        );
        let wiki = crate::wiki::dir(&data, &pid).unwrap();
        let page = std::fs::read_to_string(wiki.join("pages/levels.md")).unwrap();
        assert!(page.starts_with("# Title of levels\n\n- Levels live in src/levels.json. _(from “Levels”, 2026-12-14)_"), "{page}");
        assert!(
            std::fs::read_to_string(wiki.join("index.md"))
                .unwrap()
                .contains("pages/levels.md")
        );
        assert!(
            std::fs::read_to_string(wiki.join("log.md"))
                .unwrap()
                .contains("sleep | night n1: 2 facts, 1 pages created")
        );
        assert!(
            data.join("dreams/n1/wiki-before")
                .join(&pid)
                .join("index.md")
                .exists()
        );

        // The same memory isn't proposed twice while the first still waits.
        let applied = apply(&state, "n1", &r, &SleepSettings::default()).unwrap();
        assert_eq!(applied.memory_proposals, 0);
    }

    #[test]
    fn existing_pages_only_get_a_dated_section_and_undo_skips_hand_edits() {
        let (conn, data, pid) = setup();
        crate::wiki::set_enabled(&conn, &data, &pid, true).unwrap();
        let wiki = crate::wiki::dir(&data, &pid).unwrap();
        crate::wiki::write_page(
            &wiki,
            "pages/levels.md",
            "# Levels\n\nWritten by hand.",
            "Levels",
            "Code",
            "replace",
        )
        .unwrap();
        crate::wiki::write_page(
            &wiki,
            "pages/build.md",
            "# Build\n\nAlso by hand.",
            "Build",
            "Setup",
            "replace",
        )
        .unwrap();
        let state = state_with(conn, data.clone());
        let r = report(vec![
            proposal(
                "wiki",
                "update",
                "Levels live in src/levels.json.",
                Some(&pid),
                Some("levels"),
                &[],
            ),
            proposal(
                "wiki",
                "update",
                "Build with npm run build.",
                Some(&pid),
                Some("build"),
                &[],
            ),
            proposal(
                "wiki",
                "create",
                "Brand new page fact.",
                Some(&pid),
                Some("physics"),
                &[],
            ),
        ]);
        apply(&state, "n1", &r, &SleepSettings::default()).unwrap();
        let levels = std::fs::read_to_string(wiki.join("pages/levels.md")).unwrap();
        assert!(
            levels.starts_with("# Levels\n\nWritten by hand.\n\n## Learned while asleep, "),
            "{levels}"
        );
        assert!(levels.contains("- Levels live in src/levels.json."));

        // The person edits one page after the night.
        std::fs::write(
            wiki.join("pages/build.md"),
            "# Build\n\nEdited again by hand.\n",
        )
        .unwrap();
        let conn = state.db.lock().unwrap();
        let undone = undo(&conn, &data, "n1", None).unwrap();
        assert_eq!(undone.skipped, ["pages/build.md"]);
        assert_eq!(undone.restored.len(), 2);
        assert_eq!(
            std::fs::read_to_string(wiki.join("pages/levels.md")).unwrap(),
            "# Levels\n\nWritten by hand.\n"
        );
        assert!(!wiki.join("pages/physics.md").exists());
        assert!(
            !std::fs::read_to_string(wiki.join("index.md"))
                .unwrap()
                .contains("physics")
        );
        assert_eq!(
            std::fs::read_to_string(wiki.join("pages/build.md")).unwrap(),
            "# Build\n\nEdited again by hand.\n"
        );
    }

    #[test]
    fn held_facts_are_filed_once_the_wiki_is_turned_on() {
        let (conn, data, pid) = setup();
        let state = state_with(conn, data.clone());
        let r = report(vec![proposal(
            "wiki",
            "create",
            "Levels live in src/levels.json.",
            Some(&pid),
            Some("levels"),
            &[],
        )]);
        let applied = apply(&state, "n1", &r, &SleepSettings::default()).unwrap();
        assert_eq!((applied.held, applied.pages_created), (1, 0));
        let conn = state.db.lock().unwrap();
        assert_eq!(pending_count(&conn).unwrap(), 1);
        let filed = file_held(&conn, &data, "n1", &pid).unwrap();
        assert_eq!(filed.created, 1);
        assert!(crate::wiki::enabled(&conn, &pid).unwrap());
        assert_eq!(pending_count(&conn).unwrap(), 0);
    }

    #[test]
    fn morning_review_applies_memory_changes_only_when_kept() {
        let (conn, data, _) = setup();
        let a = crate::memory::add(&conn, "Prefers TypeScript.", Some("c0")).unwrap();
        let b = crate::memory::add(&conn, "Likes TypeScript.", Some("c0")).unwrap();
        let old = crate::memory::add(&conn, "Uses VS Code.", Some("c0")).unwrap();
        let state = state_with(conn, data);
        let r = report(vec![
            proposal(
                "memory",
                "merge",
                "Prefers TypeScript over JavaScript.",
                None,
                None,
                &[&a.id, &b.id],
            ),
            proposal("memory", "update", "Uses Zed.", None, None, &[&old.id]),
            proposal("memory", "add", "Prefers short answers.", None, None, &[]),
            proposal("memory", "add", "Likes pineapple.", None, None, &[]),
        ]);
        apply(&state, "n1", &r, &SleepSettings::default()).unwrap();
        let conn = state.db.lock().unwrap();
        assert_eq!(
            crate::memory::list(&conn).unwrap().len(),
            3,
            "nothing changes during the night"
        );
        let detail = night_detail(&conn, "n1").unwrap();
        let ids: Vec<String> = detail.proposals.iter().map(|p| p.id.clone()).collect();
        assert_eq!(
            detail.proposals[1].memories[0].text.as_deref(),
            Some("Uses VS Code.")
        );
        assert_eq!(detail.proposals[0].chats[0].title, "Levels");

        assert_eq!(decide(&conn, &ids[0], "keep", None).unwrap(), "kept");
        assert_eq!(
            decide(&conn, &ids[1], "edit", Some("Uses Zed, not VS Code.")).unwrap(),
            "edited"
        );
        assert_eq!(decide(&conn, &ids[2], "reject", None).unwrap(), "rejected");
        assert_eq!(decide(&conn, &ids[3], "wrong", None).unwrap(), "wrong");
        assert!(
            decide(&conn, &ids[3], "keep", None).is_err(),
            "answered once"
        );

        let texts: Vec<String> = crate::memory::list(&conn)
            .unwrap()
            .into_iter()
            .map(|m| m.text)
            .collect();
        assert!(texts.contains(&"Prefers TypeScript over JavaScript.".to_string()));
        assert!(texts.contains(&"Uses Zed, not VS Code.".to_string()));
        assert_eq!(texts.len(), 2, "{texts:?}");
        assert_eq!(rejected_texts(&conn).unwrap(), ["Likes pineapple."]);
        assert_eq!(
            night_detail(&conn, "n1").unwrap().proposals[1].text,
            "Uses Zed, not VS Code."
        );
    }

    #[test]
    fn excluded_chats_toggle_and_settings_round_trip() {
        let conn = db::open_in_memory().unwrap();
        set_chat_excluded(&conn, "c1", true).unwrap();
        set_chat_excluded(&conn, "c2", true).unwrap();
        let s = set_chat_excluded(&conn, "c1", false).unwrap();
        assert_eq!(s.excluded_chats, ["c2"]);
        assert!(s.only_on_ac);
        let mut s = load_settings(&conn).unwrap();
        s.wiki_writes = "nonsense".into();
        assert_eq!(save_settings(&conn, &s).unwrap().wiki_writes, "direct");
    }

    #[test]
    fn stages_build_a_hypnogram() {
        let mut s = Status::default();
        enter_stage(&mut s, "settle");
        enter_stage(&mut s, "sort");
        enter_stage(&mut s, "sort");
        enter_stage(&mut s, "verify");
        let names: Vec<_> = s.hypnogram.iter().map(|h| h.stage.as_str()).collect();
        assert_eq!(names, ["settle", "sort", "verify"]);
        assert!(s.hypnogram[0].ended_at.is_some() && s.hypnogram[2].ended_at.is_none());
    }

    #[test]
    fn summary_lines_read_naturally() {
        let mut r = report(Vec::new());
        r.stats.chats = 14;
        let a = Applied {
            memory_proposals: 1,
            pages_created: 2,
            pages_updated: 1,
            facts_filed: 9,
            held: 0,
            ..Default::default()
        };
        assert_eq!(
            summary_line(&r, &a, false),
            "Read 14 chats, filed 9 facts on 3 wiki pages, 1 memory to review."
        );
        assert!(summary_line(&r, &Applied::default(), true).ends_with("read again next night."));
    }

    /// Nights share the app-wide sleep state, so tests run one at a time.
    static ONE_NIGHT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    #[tokio::test]
    async fn a_night_files_the_wiki_moves_the_watermark_and_wakes_up() {
        let _one = ONE_NIGHT.lock().await;
        use serde_json::json;
        let replies = vec![
            json!({"summary": "Moved levels.", "items": [
                {"kind": "decision", "scope": "project", "text": "Levels live in src/levels.json.", "sources": ["m2"]}
            ]})
            .to_string(),
            json!({"pages": [{"page": "levels", "title": "Levels", "category": "Code", "op": "create",
                "facts": [{"text": "Levels live in src/levels.json.", "items": ["i1"]}]}]})
            .to_string(),
            "SUPPORTED: m2 says so.".into(),
        ];
        let (url, _) = crate::sleep::tests::fake_ollama(replies).await;
        let mut state = crate::sleep::tests::state_for(&url);
        let data = temp_dir();
        state.data_dir = data.clone();
        let pid = {
            let conn = state.db.lock().unwrap();
            let p = crate::projects::create(
                &conn,
                crate::projects::ProjectDraft {
                    name: "Breakout".into(),
                    ..Default::default()
                },
            )
            .unwrap();
            crate::wiki::set_enabled(&conn, &data, &p.id, true).unwrap();
            let c = db::create_conversation(&conn, Some("ollama::fake".into()), None).unwrap();
            crate::projects::set_chat_project(&conn, &c.id, Some(&p.id)).unwrap();
            db::insert_message(
                &conn,
                &c.id,
                "user",
                "Move the levels out of main.js.",
                None,
            )
            .unwrap();
            db::insert_message(
                &conn,
                &c.id,
                "assistant",
                "Moved them to src/levels.json.",
                None,
            )
            .unwrap();
            p.id
        };
        let seen = Mutex::new(Vec::new());
        let emit = |s: &Status| seen.lock().unwrap().push(s.state.clone());
        let start = StartOptions {
            model: Some("ollama::fake".into()),
            allow_battery: true,
            ..Default::default()
        };
        let night = run(&state, start, &emit).await.unwrap();
        assert_eq!(night.status, "done", "{night:?}");
        assert_eq!(night.summary, "Read 1 chat, filed 1 fact on 1 wiki page.");
        let page = std::fs::read_to_string(
            crate::wiki::dir(&data, &pid)
                .unwrap()
                .join("pages/levels.md"),
        )
        .unwrap();
        assert!(page.contains("Levels live in src/levels.json."));
        let states = seen.lock().unwrap().clone();
        assert_eq!(states.first().map(String::as_str), Some("drowsy"));
        assert!(states.contains(&"asleep".to_string()));
        assert_eq!(states.last().map(String::as_str), Some("awake"));
        assert_eq!(status().last_night.as_deref(), Some(night.id.as_str()));
        {
            let conn = state.db.lock().unwrap();
            assert!(db::get_setting(&conn, WATERMARK).unwrap().is_some());
            let detail = night_detail(&conn, &night.id).unwrap();
            assert_eq!(detail.writes.len(), 1);
            let stages: Vec<_> = detail.stages.iter().map(|s| s.stage.as_str()).collect();
            assert_eq!(stages, ["settle", "sort", "consolidate", "verify", "wake"]);
            // The fact is in the graph, filed, and the chat's progress is kept.
            let facts = crate::facts::list(&conn, Some(&pid), &["active"]).unwrap();
            assert_eq!(facts.len(), 1);
            assert!(facts[0].filed);
            assert_eq!(facts[0].text, "Levels live in src/levels.json.");
            let read_to: i64 = conn
                .query_row("SELECT COUNT(*) FROM sleep_chats", [], |r| r.get(0))
                .unwrap();
            assert_eq!(read_to, 1);
        }

        // A second night with nothing new reads nothing and calls no model.
        let (url2, calls) = crate::sleep::tests::fake_ollama(Vec::new()).await;
        {
            let conn = state.db.lock().unwrap();
            db::set_setting(&conn, "ollama_base_url", &url2).unwrap();
        }
        let start = StartOptions {
            model: Some("ollama::fake".into()),
            allow_battery: true,
            force: true,
            ..Default::default()
        };
        let again = run(&state, start, &emit).await.unwrap();
        assert_eq!(again.status, "done", "{again:?}");
        let chats = calls
            .lock()
            .unwrap()
            .iter()
            .filter(|b| b.contains("\"messages\""))
            .count();
        assert_eq!(chats, 0, "{again:?}");
        assert_eq!(again.summary, "Nothing new to read.");
    }

    #[tokio::test]
    async fn a_fact_whose_file_changed_is_rechecked_and_retired() {
        let _one = ONE_NIGHT.lock().await;
        let replies = vec!["OUTDATED: LEVELS is defined on line 1 now.".to_string()];
        let (url, _) = crate::sleep::tests::fake_ollama(replies).await;
        let mut state = crate::sleep::tests::state_for(&url);
        let data = temp_dir();
        state.data_dir = data.clone();
        let folder = temp_dir();
        std::fs::create_dir_all(folder.join("lib")).unwrap();
        std::fs::write(folder.join("lib/game.js"), "const LEVELS = [];\n").unwrap();
        let text = "LEVELS is undefined in lib/game.js, so the game crashes.";
        let pid = {
            let conn = state.db.lock().unwrap();
            let p = crate::projects::create(
                &conn,
                crate::projects::ProjectDraft {
                    name: "Breakout".into(),
                    workspace: Some(folder.to_string_lossy().into()),
                    ..Default::default()
                },
            )
            .unwrap();
            crate::wiki::set_enabled(&conn, &data, &p.id, true).unwrap();
            let wiki = crate::wiki::dir(&data, &p.id).unwrap();
            std::fs::create_dir_all(wiki.join("pages")).unwrap();
            std::fs::write(wiki.join("pages/bugs.md"), format!("# Bugs\n\n- {text}\n")).unwrap();
            crate::facts::insert(
                &conn,
                &crate::facts::Fact {
                    id: "f1".into(),
                    project_id: p.id.clone(),
                    page: Some("bugs".into()),
                    text: text.into(),
                    confidence: 0.7,
                    status: "active".into(),
                    filed: true,
                    files: vec![crate::facts::FileRef {
                        path: "lib/game.js".into(),
                        hash: "old".into(),
                    }],
                    ..Default::default()
                },
            )
            .unwrap();
            p.id
        };
        let start = StartOptions {
            model: Some("ollama::fake".into()),
            allow_battery: true,
            ..Default::default()
        };
        let night = run(&state, start, &|_: &Status| {}).await.unwrap();
        assert_eq!(night.status, "done", "{night:?}");
        assert!(
            night.summary.contains("1 out-of-date fact retired"),
            "{}",
            night.summary
        );
        let conn = state.db.lock().unwrap();
        let f = crate::facts::get(&conn, "f1").unwrap().unwrap();
        assert_eq!(f.status, "stale");
        assert!(f.reason.unwrap_or_default().contains("line 1"));
        let page =
            std::fs::read_to_string(crate::wiki::dir(&data, &pid).unwrap().join("pages/bugs.md"))
                .unwrap();
        assert!(
            page.contains(&format!("- ~~{text}~~ _(out of date:")),
            "{page}"
        );
    }
}
