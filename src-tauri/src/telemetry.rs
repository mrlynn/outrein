//! Usage sharing: off until the person turns it on.
//!
//! A Mac that shares sends one small report for each day Outrein was used. It
//! holds counts and names from fixed lists in this file, never text a person or
//! a model wrote: no messages, titles, paths, project names, or the names people
//! gave their own models, tools and servers. A random number stands for the Mac,
//! so its reports can be followed over time and deleted by the person. The site
//! works out the country from the connection and doesn't keep the address.
//!
//! The report shown in Settings is made by the same function as the one sent.
//! docs/usage-sharing.md is the promise in words. Change both together.

use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::Duration;

use chrono::{DateTime, Days, NaiveDate, SecondsFormat, Utc};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::AppState;
use crate::db;
use crate::error::{AppError, AppResult};

pub const SETTING: &str = "usage_sharing";
/// Where a released app sends its reports.
const HOME: &str = "https://outrein.com/api/usage";
/// Points any build somewhere else, for testing.
const HOME_VAR: &str = "OUTREIN_USAGE_URL";
const FORMAT: u32 = 1;
const LAUNCH_DELAY: Duration = Duration::from_secs(60);
const EVERY: Duration = Duration::from_secs(30 * 60);
/// Days a Mac that was offline catches up on.
const CATCH_UP: u64 = 7;
/// Models listed in one report.
const MOST_MODELS: usize = 12;

/// Model families anyone can download. A name that holds none of them is sent
/// as "other", because it may be one a person made up.
const FAMILIES: &[&str] = &[
    "codegemma",
    "codellama",
    "codestral",
    "command-r",
    "deepseek",
    "devstral",
    "dolphin",
    "ernie",
    "exaone",
    "falcon",
    "gemma",
    "glm",
    "gpt-oss",
    "granite",
    "hermes",
    "hunyuan",
    "internlm",
    "kimi",
    "lfm",
    "llama",
    "llava",
    "magistral",
    "mimo",
    "minicpm",
    "minimax",
    "ministral",
    "mistral",
    "mixtral",
    "nemotron",
    "olmo",
    "openhermes",
    "phi",
    "qwen",
    "qwq",
    "seed-oss",
    "smollm",
    "solar",
    "starcoder",
    "step",
    "tinyllama",
    "vicuna",
    "yi",
];

/// Everything a report says about one day.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub format: u32,
    pub install: String,
    /// The day in UTC, such as 2026-12-26.
    pub day: String,
    pub app: String,
    /// The first number of the macOS version.
    pub macos: String,
    pub chip: String,
    pub memory_gb: u32,
    pub chats: u32,
    pub messages: u32,
    pub tokens: u64,
    pub tool_errors: u32,
    pub tools: BTreeMap<String, u32>,
    pub features: BTreeMap<String, u32>,
    pub servers: BTreeMap<String, u32>,
    pub models: Vec<ModelUse>,
}

impl Report {
    /// Outrein was only open that day, or not even that.
    fn is_quiet(&self) -> bool {
        self.messages == 0 && self.features.is_empty() && self.models.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelUse {
    pub name: String,
    pub steps: u32,
    /// The middle writing speed that day.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens_per_second: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    pub at: String,
    pub report: Report,
}

/// What is kept on this Mac about sharing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    enabled: bool,
    /// The random number. Kept when sharing is turned off, because deleting
    /// what was sent needs it.
    install: Option<String>,
    /// Nothing from before this moment is ever counted.
    since: Option<String>,
    /// The last finished day that is dealt with.
    finished: Option<NaiveDate>,
    /// The day an early report went out for, while it was still going.
    early: Option<NaiveDate>,
    last: Option<Sent>,
    /// The person asked for everything to be deleted, and the site hasn't
    /// confirmed it yet.
    forget: bool,
    /// They answered the question on Home, or used the switch.
    asked: bool,
}

fn load(conn: &Connection) -> AppResult<Saved> {
    Ok(db::get_setting(conn, SETTING)?
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default())
}

fn save(conn: &Connection, saved: &Saved) -> AppResult<()> {
    let json = serde_json::to_string(saved).map_err(|e| AppError::Other(e.to_string()))?;
    db::set_setting(conn, SETTING, &json)
}

/// A yes belongs to one Mac. A backup that is opened on another one mustn't
/// answer for it, or make two Macs look like one.
pub fn leave_out(copy: &Connection) -> AppResult<()> {
    db::delete_setting(copy, SETTING)
}

/// Keeps this Mac's own answer when a backup takes the place of its data.
pub fn carry_over(restored: &Connection, live: &Connection) -> AppResult<()> {
    match db::get_setting(live, SETTING)? {
        Some(own) => db::set_setting(restored, SETTING, &own),
        None => leave_out(restored),
    }
}

fn turn(conn: &Connection, on: bool, now: DateTime<Utc>) -> AppResult<()> {
    let mut s = load(conn)?;
    s.asked = true;
    if on && !s.enabled {
        // A number that is about to be deleted isn't used again.
        if s.forget {
            return Err(AppError::Other(
                "Outrein is still deleting what this Mac sent before. Try again once that is done."
                    .into(),
            ));
        }
        if s.install.is_none() {
            s.install = Some(uuid::Uuid::new_v4().to_string());
        }
        s.since = Some(now.to_rfc3339_opts(SecondsFormat::Secs, true));
        s.finished = None;
        s.early = None;
    }
    s.enabled = on;
    save(conn, &s)
}

fn ask_to_forget(conn: &Connection) -> AppResult<()> {
    let mut s = load(conn)?;
    s.enabled = false;
    s.asked = true;
    s.forget = s.install.is_some();
    s.last = None;
    save(conn, &s)
}

/// `qwen3 8b` for `hf.co/someone/Qwen3-8B-GGUF:Q4_K_M`. Only a known family
/// and two numbers come through, so nothing a person typed can.
fn public_name(model: &str) -> String {
    let (_, name) = crate::backend::split_key(model);
    let name = name.to_lowercase();
    // A repository's owner can be a person.
    let name = name.rsplit('/').next().unwrap_or_default();
    let Some((at, family)) = FAMILIES
        .iter()
        .filter_map(|f| Some((name.find(f)?, *f)))
        .min_by_key(|(at, f)| (*at, std::cmp::Reverse(f.len())))
    else {
        return "other".into();
    };
    let rest = &name[at + family.len()..];
    static VERSION: OnceLock<regex::Regex> = OnceLock::new();
    static SIZE: OnceLock<regex::Regex> = OnceLock::new();
    let version = VERSION
        .get_or_init(|| regex::Regex::new(r"^[-_ ]?v?(\d{1,2}(?:\.\d{1,2})?)(?:[^\db]|$)").unwrap())
        .captures(rest)
        .map(|c| c[1].to_string())
        .unwrap_or_default();
    let size = SIZE
        .get_or_init(|| {
            regex::Regex::new(r"(?:^|[^\d.])(\d{1,3}(?:\.\d)?)b(?:[^a-z\d]|$)").unwrap()
        })
        .captures(rest)
        .map(|c| format!(" {}b", &c[1]))
        .unwrap_or_default();
    format!("{family}{version}{size}")
}

/// The kind of tool, never its name: a connected server's tools are named by
/// whoever wrote it.
fn tool_group(tool: &str) -> &'static str {
    match tool {
        "list_dir" | "glob" | "grep" | "search_code" | "read_file" | "search_replace"
        | "write_file" => "files",
        "run_shell" => "shell",
        "fetch_url" | "web_search" => "web",
        "git_status" | "git_diff" | "git_log" | "git_commit" | "git_push" | "open_pull_request" => {
            "git"
        }
        "image_generate" | "image_edit" | "transform_image" => "images",
        "ui_read" | "ui_click" | "ui_type" | "ui_key" | "ui_scroll" | "ui_menu" | "open_app"
        | "ui_screenshot" | "click_at" | "locate" => "computer",
        "wiki_read" | "wiki_search" | "wiki_write" | "library_search" | "library_read"
        | "library_save" | "library_copy" | "remember" | "dream_journal" | "past_chats" => {
            "knowledge"
        }
        "load_skill" => "skills",
        "delegate" => "subagents",
        _ => "apps",
    }
}

/// The features listed, by the kind of job Activity keeps. Others aren't sent.
fn feature(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "recipe" => "recipes",
        "goal" => "goals",
        "ratchet" => "ratchet",
        "sleep" => "sleep",
        "call" => "calls",
        "kits" | "probes" => "job tests",
        "lab" => "lab",
        "bakeoff" => "comparisons",
        "quickAsk" => "quick ask",
        "assistant" => "inbox",
        _ => return None,
    })
}

fn chip_name(chip: &str) -> String {
    static APPLE: OnceLock<regex::Regex> = OnceLock::new();
    let apple = APPLE
        .get_or_init(|| regex::Regex::new(r"^Apple M\d{1,2}(?: (?:Pro|Max|Ultra))?$").unwrap());
    if apple.is_match(chip) {
        chip.into()
    } else if chip.contains("Intel") {
        "Intel".into()
    } else {
        "other".into()
    }
}

/// What a report says about the Mac itself.
#[derive(Debug, Clone, PartialEq)]
struct Mac {
    macos: String,
    chip: String,
    memory_gb: u32,
}

impl Mac {
    fn from(facts: &crate::repro::MachineFacts) -> Self {
        let macos = facts
            .os_version
            .strip_prefix("macOS ")
            .and_then(|v| v.split('.').next())
            .filter(|v| !v.is_empty() && v.len() <= 2 && v.bytes().all(|b| b.is_ascii_digit()))
            .unwrap_or("other");
        Self {
            macos: macos.into(),
            chip: chip_name(&facts.chip),
            memory_gb: facts
                .memory_bytes
                .map_or(0, |b| (b as f64 / (1u64 << 30) as f64).round() as u32),
        }
    }

    fn this() -> Self {
        static THIS: OnceLock<Mac> = OnceLock::new();
        THIS.get_or_init(|| Self::from(&crate::repro::current_machine()))
            .clone()
    }
}

type Tally = BTreeMap<String, u32>;

fn add(tally: &mut Tally, name: &str, n: u32) {
    if n > 0 {
        *tally.entry(name.into()).or_default() += n;
    }
}

/// The report for `day`, counting nothing from before `since`.
fn build(
    conn: &Connection,
    mac: &Mac,
    install: &str,
    day: NaiveDate,
    since: Option<&str>,
) -> AppResult<Report> {
    // Times are saved in UTC as RFC 3339, so they sort as text.
    let start = format!("{day}T00:00:00");
    let end = format!("{}T00:00:00", day + Days::new(1));
    let start = match since {
        // Without its zone, so it sorts before the fractions of its own second.
        Some(s) => start.max(s.trim_end_matches('Z').to_string()),
        None => start,
    };
    let count = |sql: &str| -> AppResult<u32> {
        Ok(conn.query_row(sql, params![start, end], |r| r.get(0))?)
    };
    let tallies = |sql: &str| -> AppResult<Vec<(String, u32)>> {
        let mut st = conn.prepare(sql)?;
        let rows = st.query_map(params![start, end], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    };

    let chats = count(
        "SELECT count(*) FROM conversations WHERE created_at >= ?1 AND created_at < ?2
         AND import_source IS NULL AND id NOT LIKE 'kit-%'",
    )?;
    let messages = count(
        "SELECT count(*) FROM messages m JOIN conversations c ON c.id = m.conversation_id
         WHERE m.role = 'user' AND m.created_at >= ?1 AND m.created_at < ?2
         AND c.import_source IS NULL AND c.id NOT LIKE 'kit-%'",
    )?;
    let tool_errors = count(
        "SELECT count(*) FROM messages WHERE role = 'tool' AND tool_ok = 0
         AND created_at >= ?1 AND created_at < ?2",
    )?;

    let mut tools = Tally::new();
    for (name, n) in tallies(
        "SELECT tool_name, count(*) FROM messages WHERE role = 'tool' AND tool_name IS NOT NULL
         AND created_at >= ?1 AND created_at < ?2 GROUP BY tool_name",
    )? {
        add(&mut tools, tool_group(&name), n);
    }

    let mut features = Tally::new();
    {
        let ms = |t: &str| {
            chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S")
                .map(|t| t.and_utc().timestamp_millis())
                .unwrap_or(i64::MAX)
        };
        let mut st = conn.prepare(
            "SELECT kind, count(*) FROM activity_log WHERE started_at >= ?1 AND started_at < ?2 GROUP BY kind",
        )?;
        let rows = st.query_map(params![ms(&start), ms(&end)], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?))
        })?;
        for row in rows {
            let (kind, n) = row?;
            if let Some(name) = feature(&kind) {
                add(&mut features, name, n);
            }
        }
    }
    add(
        &mut features,
        "assistants",
        count(
            "SELECT count(*) FROM messages WHERE role = 'assistant' AND speaker_id IS NOT NULL
             AND created_at >= ?1 AND created_at < ?2",
        )?,
    );
    add(
        &mut features,
        "project chats",
        count(
            "SELECT count(*) FROM conversations WHERE project_id IS NOT NULL AND import_source IS NULL
             AND created_at >= ?1 AND created_at < ?2",
        )?,
    );
    add(
        &mut features,
        "auto",
        count(
            "SELECT count(*) FROM auto_choices WHERE mode = 'auto' AND created_at >= ?1 AND created_at < ?2",
        )?,
    );

    let labels = crate::backend::public_labels(conn)?;
    let mut servers = Tally::new();
    let mut models: BTreeMap<String, (u32, Vec<f64>)> = BTreeMap::new();
    let mut tokens = 0u64;
    let mut st = conn.prepare(
        "SELECT model, coalesce(output_tokens, 0), output_ms FROM usage
         WHERE created_at >= ?1 AND created_at < ?2",
    )?;
    let rows = st.query_map(params![start, end], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, Option<i64>>(2)?,
        ))
    })?;
    for row in rows {
        let (model, written, ms) = row?;
        let written = written.max(0) as u64;
        tokens += written;
        let (server, _) = crate::backend::split_key(&model);
        add(
            &mut servers,
            labels.get(server).copied().unwrap_or("other"),
            1,
        );
        let entry = models.entry(public_name(&model)).or_default();
        entry.0 += 1;
        // Too short a reply says little about speed.
        if let Some(ms) = ms.filter(|ms| *ms > 0 && written >= 16) {
            entry.1.push(written as f64 * 1000.0 / ms as f64);
        }
    }
    let mut models: Vec<ModelUse> = models
        .into_iter()
        .map(|(name, (steps, mut speeds))| {
            speeds.sort_by(f64::total_cmp);
            ModelUse {
                name,
                steps,
                tokens_per_second: speeds.get(speeds.len() / 2).map(|s| s.round() as u32),
            }
        })
        .collect();
    models.sort_by(|a, b| b.steps.cmp(&a.steps).then(a.name.cmp(&b.name)));
    models.truncate(MOST_MODELS);

    Ok(Report {
        format: FORMAT,
        install: install.into(),
        day: day.to_string(),
        app: env!("CARGO_PKG_VERSION").into(),
        macos: mac.macos.clone(),
        chip: mac.chip.clone(),
        memory_gb: mac.memory_gb,
        chats,
        messages,
        tokens,
        tool_errors,
        tools,
        features,
        servers,
        models,
    })
}

/// The next day that is owed a report, and whether that day is over. Finished
/// days come first. Today gets one early report, so a Mac shows up the same day.
fn next_due(s: &Saved, today: NaiveDate) -> Option<(NaiveDate, bool)> {
    if !s.enabled || s.forget || s.install.is_none() {
        return None;
    }
    let since = s.since.as_deref()?;
    let first = DateTime::parse_from_rfc3339(since).ok()?.date_naive();
    let day = first
        .max(today - Days::new(CATCH_UP))
        .max(s.finished.map_or(NaiveDate::MIN, |d| d + Days::new(1)));
    if day < today {
        Some((day, true))
    } else if day == today && s.early != Some(today) {
        Some((today, false))
    } else {
        None
    }
}

fn endpoint() -> Option<String> {
    match std::env::var(HOME_VAR) {
        Ok(url) if !url.trim().is_empty() => Some(url.trim().into()),
        // A build someone is working on isn't a person using Outrein.
        _ if cfg!(debug_assertions) => None,
        _ => Some(HOME.into()),
    }
}

/// Sends what is owed, or deletes what was sent. Anything that fails is tried
/// again at the next look.
async fn catch_up(
    http: &reqwest::Client,
    db: &std::sync::Mutex<Connection>,
    mac: &Mac,
    url: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    // One at a time, so a report can't land after the delete that follows it.
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let today = now.date_naive();

    let saved = load(&db.lock().unwrap())?;
    if saved.forget {
        if let Some(install) = &saved.install {
            http.delete(url)
                .timeout(Duration::from_secs(20))
                .json(&serde_json::json!({ "install": install }))
                .send()
                .await?
                .error_for_status()?;
        }
        let conn = db.lock().unwrap();
        return save(
            &conn,
            &Saved {
                asked: true,
                ..Default::default()
            },
        );
    }

    loop {
        let (day, over, report) = {
            let conn = db.lock().unwrap();
            let mut s = load(&conn)?;
            let Some((day, over)) = next_due(&s, today) else {
                return Ok(());
            };
            let install = s.install.clone().unwrap_or_default();
            let report = build(&conn, mac, &install, day, s.since.as_deref())?;
            if report.is_quiet() {
                if !over {
                    return Ok(());
                }
                s.finished = Some(day);
                save(&conn, &s)?;
                continue;
            }
            (day, over, report)
        };
        let status = http
            .post(url)
            .timeout(Duration::from_secs(20))
            .json(&report)
            .send()
            .await?
            .status();
        // A report the site can't read won't be better next time.
        let refused = matches!(status.as_u16(), 400 | 413 | 422);
        if !status.is_success() && !refused {
            return Err(AppError::Other(format!("The site answered {status}")));
        }
        let conn = db.lock().unwrap();
        let mut s = load(&conn)?;
        if s.install.as_deref() != Some(report.install.as_str()) {
            return Ok(());
        }
        if over {
            s.finished = Some(day);
        } else {
            s.early = Some(day);
        }
        if !refused && !s.forget {
            s.last = Some(Sent {
                at: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
                report,
            });
        }
        save(&conn, &s)?;
    }
}

async fn look(app: &AppHandle) {
    let Some(url) = endpoint() else { return };
    let state = app.state::<AppState>();
    if let Err(e) = catch_up(&state.http, &state.db, &Mac::this(), &url, Utc::now()).await {
        eprintln!("usage sharing: {e}");
    }
}

pub fn start_background(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(LAUNCH_DELAY).await;
        loop {
            look(&app).await;
            tokio::time::sleep(EVERY).await;
        }
    });
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub enabled: bool,
    /// False in a development build, which never sends.
    pub sends: bool,
    /// Home may ask once.
    pub ask: bool,
    /// Today's report as it stands, made whether or not sharing is on.
    pub next: Report,
    pub last: Option<Sent>,
    /// Something was sent, or may have been, and can be deleted.
    pub can_forget: bool,
    pub forgetting: bool,
}

/// Days of use before Home asks.
const DAYS_BEFORE_ASKING: u32 = 3;

fn view(conn: &Connection, mac: &Mac, sends: bool, now: DateTime<Utc>) -> AppResult<View> {
    let s = load(conn)?;
    let ask = !s.enabled && !s.asked && {
        let days: u32 = conn.query_row(
            "SELECT count(DISTINCT substr(created_at, 1, 10)) FROM conversations
             WHERE import_source IS NULL AND id NOT LIKE 'kit-%'",
            [],
            |r| r.get(0),
        )?;
        days >= DAYS_BEFORE_ASKING
    };
    let install = s
        .install
        .as_deref()
        .unwrap_or("a random number, made when you turn this on");
    let since = s.since.as_deref().filter(|_| s.enabled);
    Ok(View {
        enabled: s.enabled,
        sends,
        ask,
        next: build(conn, mac, install, now.date_naive(), since)?,
        can_forget: s.install.is_some(),
        forgetting: s.forget,
        last: s.last,
    })
}

fn view_now(state: &AppState) -> AppResult<View> {
    // Reads the machine first, so the database isn't held meanwhile.
    let mac = Mac::this();
    view(
        &state.db.lock().unwrap(),
        &mac,
        endpoint().is_some(),
        Utc::now(),
    )
}

#[tauri::command]
pub async fn get_usage_sharing(state: State<'_, AppState>) -> AppResult<View> {
    view_now(&state)
}

#[tauri::command]
pub async fn set_usage_sharing(state: State<'_, AppState>, on: bool) -> AppResult<View> {
    turn(&state.db.lock().unwrap(), on, Utc::now())?;
    view_now(&state)
}

/// Turns sharing off and deletes everything this Mac sent.
#[tauri::command]
pub async fn forget_usage(app: AppHandle, state: State<'_, AppState>) -> AppResult<View> {
    ask_to_forget(&state.db.lock().unwrap())?;
    look(&app).await;
    view_now(&state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};

    const ID: &str = "3f0f6f0e-6a55-4a7c-9d3c-2f5f0c7a1b11";

    fn mac() -> Mac {
        Mac {
            macos: "26".into(),
            chip: "Apple M4 Pro".into(),
            memory_gb: 48,
        }
    }

    fn at(t: &str) -> DateTime<Utc> {
        t.parse().unwrap()
    }

    fn day(d: &str) -> NaiveDate {
        d.parse().unwrap()
    }

    /// A day of work with something private in every place text can be.
    fn busy(conn: &Connection) {
        conn.execute_batch(
            r#"
            INSERT INTO projects (id, name, created_at, updated_at) VALUES ('p', 'SECRET project', '2026-12-20', '2026-12-20');
            INSERT INTO conversations (id, title, model, workspace, created_at, updated_at, project_id)
              VALUES ('c', 'SECRET title', 'ollama::SECRET-qwen3-8b', '/Users/SECRET/code', '2026-12-26T09:00:00.5+00:00', '2026-12-26', 'p');
            INSERT INTO conversations (id, title, model, created_at, updated_at, import_source)
              VALUES ('i', 'SECRET import', 'gpt', '2026-12-26T09:00:00+00:00', '2026-12-26', 'chatgpt');
            INSERT INTO messages (id, conversation_id, role, content, created_at) VALUES
              ('m0', 'c', 'user', 'SECRET yesterday', '2026-12-25T23:59:59.9+00:00'),
              ('m1', 'c', 'user', 'SECRET', '2026-12-26T09:00:01+00:00'),
              ('m2', 'c', 'user', 'SECRET', '2026-12-26T09:05:00+00:00'),
              ('m3', 'i', 'user', 'SECRET', '2026-12-26T09:05:00+00:00');
            INSERT INTO messages (id, conversation_id, role, content, tool_name, tool_ok, created_at) VALUES
              ('t1', 'c', 'tool', 'SECRET', 'read_file', 1, '2026-12-26T09:01:00+00:00'),
              ('t2', 'c', 'tool', 'SECRET', 'run_shell', 0, '2026-12-26T09:02:00+00:00'),
              ('t3', 'c', 'tool', 'SECRET', 'SECRET_server__lookup', 1, '2026-12-26T09:03:00+00:00');
            INSERT INTO usage (conversation_id, model, output_tokens, output_ms, wall_ms, created_at) VALUES
              ('c', 'ollama::SECRET-qwen3-8b', 200, 5000, 1, '2026-12-26T09:01:00+00:00'),
              ('c', 'ollama::SECRET-qwen3-8b', 300, 5000, 1, '2026-12-26T09:02:00+00:00'),
              ('c', 'SECRET::SECRET-tune', 10, 100, 1, '2026-12-26T09:03:00+00:00');
            "#,
        )
        .unwrap();
        let ms = at("2026-12-26T10:00:00Z").timestamp_millis();
        for (id, kind) in [
            ("a", "goal"),
            ("b", "goal"),
            ("c", "backup"),
            ("d", "SECRET"),
        ] {
            conn.execute(
                "INSERT INTO activity_log (id, kind, title, started_at, state) VALUES (?1, ?2, 'SECRET', ?3, 'done')",
                params![id, kind, ms],
            )
            .unwrap();
        }
    }

    #[test]
    fn a_report_counts_the_day_and_says_nothing_private() {
        let conn = db::open_in_memory().unwrap();
        busy(&conn);
        let mut report = build(&conn, &mac(), ID, day("2026-12-26"), None).unwrap();
        let json = serde_json::to_string(&report).unwrap();
        assert!(!json.to_lowercase().contains("secret"), "{json}");
        // The site's tests read the same file, so the two sides can't drift apart.
        report.app = "0.6.0".into();
        let example: Report =
            serde_json::from_str(include_str!("../../site/src/lib/usage/example.json")).unwrap();
        assert_eq!(report, example, "{json}");
    }

    #[test]
    fn nothing_from_before_the_yes_is_counted() {
        let conn = db::open_in_memory().unwrap();
        busy(&conn);
        let r = build(
            &conn,
            &mac(),
            ID,
            day("2026-12-26"),
            Some("2026-12-26T09:03:00Z"),
        )
        .unwrap();
        assert_eq!((r.chats, r.messages, r.tokens), (0, 1, 10));
        let late = build(
            &conn,
            &mac(),
            ID,
            day("2026-12-26"),
            Some("2026-12-26T12:00:00Z"),
        )
        .unwrap();
        assert!(late.is_quiet());
    }

    #[test]
    fn model_names_are_a_family_and_numbers() {
        for (model, name) in [
            ("ollama::qwen3:8b", "qwen3 8b"),
            ("qwen4:latest", "qwen4"),
            (
                "engine::hf.co/jane-doe/Qwen3.5-4B-Instruct-GGUF:Q4_K_M",
                "qwen3.5 4b",
            ),
            ("ollama::llama3.2:3b", "llama3.2 3b"),
            ("lmstudio::meta/llama-3.3-70b", "llama3.3 70b"),
            ("ollama::mistral-7b-instruct-v0.3", "mistral 7b"),
            ("ollama::gpt-oss:20b", "gpt-oss 20b"),
            ("openrouter::z-ai/glm-5.3-flash", "glm5.3"),
            ("ollama::deepseek-r1:8b", "deepseek 8b"),
            ("ollama::codellama:13b", "codellama 13b"),
            ("ollama::acme-qwen3-layoffs-2026-12b", "qwen3 12b"),
            ("ollama::janes-private-model", "other"),
            ("ollama::", "other"),
        ] {
            assert_eq!(public_name(model), name, "{model}");
        }
    }

    #[test]
    fn the_site_knows_every_name() {
        #[derive(Deserialize)]
        struct Names {
            families: Vec<String>,
            servers: Vec<String>,
            features: Vec<String>,
            tools: Vec<String>,
        }
        let names: Names =
            serde_json::from_str(include_str!("../../site/src/lib/usage/names.json")).unwrap();
        assert_eq!(names.families, FAMILIES);
        for t in ["read_file", "run_shell", "web_search", "git_log", "locate"]
            .into_iter()
            .chain(["image_edit", "remember", "load_skill", "delegate", "x"])
        {
            assert!(names.tools.iter().any(|n| n == tool_group(t)), "{t}");
        }
        for k in ["recipe", "goal", "ratchet", "sleep", "call", "kits"]
            .into_iter()
            .chain(["probes", "lab", "bakeoff", "quickAsk", "assistant"])
        {
            let name = feature(k).unwrap();
            assert!(names.features.iter().any(|n| n == name), "{k}");
        }
        let conn = db::open_in_memory().unwrap();
        for label in crate::backend::public_labels(&conn).unwrap().values() {
            assert!(names.servers.iter().any(|n| n == label), "{label}");
        }
    }

    #[test]
    fn a_mac_is_described_coarsely() {
        assert_eq!(chip_name("Apple M4 Max"), "Apple M4 Max");
        assert_eq!(chip_name("Intel(R) Core(TM) i7-8700B CPU"), "Intel");
        assert_eq!(chip_name("Jane's machine"), "other");
        let facts = crate::repro::MachineFacts {
            chip: "Apple M1".into(),
            memory_bytes: Some(16 << 30),
            memory_label: String::new(),
            os_version: "macOS 15.3.1".into(),
        };
        let m = Mac::from(&facts);
        assert_eq!((m.macos.as_str(), m.memory_gb), ("15", 16));
    }

    #[test]
    fn it_is_off_until_someone_says_yes() {
        let conn = db::open_in_memory().unwrap();
        let now = at("2026-12-26T12:00:00Z");
        let v = view(&conn, &mac(), true, now).unwrap();
        assert!(!v.enabled && !v.ask && !v.can_forget);
        assert_eq!(next_due(&load(&conn).unwrap(), now.date_naive()), None);
        // Asked after three days of use, and not again after a no.
        for d in 1..=3 {
            conn.execute(
                "INSERT INTO conversations (id, title, model, created_at, updated_at) VALUES (?1, '', '', ?2, ?2)",
                params![d.to_string(), format!("2026-12-0{d}T08:00:00+00:00")],
            )
            .unwrap();
        }
        assert!(view(&conn, &mac(), true, now).unwrap().ask);
        turn(&conn, false, now).unwrap();
        let v = view(&conn, &mac(), true, now).unwrap();
        assert!(!v.ask && !v.can_forget);
    }

    #[test]
    fn finished_days_come_first_and_only_a_week_back() {
        let s = |since: &str, finished: Option<&str>, early: Option<&str>| Saved {
            enabled: true,
            install: Some(ID.into()),
            since: Some(since.into()),
            finished: finished.map(day),
            early: early.map(day),
            ..Default::default()
        };
        let today = day("2026-12-26");
        assert_eq!(
            next_due(&s("2026-12-26T09:00:00Z", None, None), today),
            Some((today, false))
        );
        assert_eq!(
            next_due(&s("2026-12-26T09:00:00Z", None, Some("2026-12-26")), today),
            None
        );
        assert_eq!(
            next_due(&s("2026-12-24T09:00:00Z", Some("2026-12-24"), None), today),
            Some((day("2026-12-25"), true))
        );
        assert_eq!(
            next_due(&s("2026-01-01T09:00:00Z", None, None), today),
            Some((day("2026-12-19"), true))
        );
    }

    /// Answers each request with the next status, and keeps what it was sent.
    fn site(statuses: &'static [u16]) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let heard = Arc::new(Mutex::new(Vec::new()));
        let log = heard.clone();
        std::thread::spawn(move || {
            for status in statuses {
                let (mut stream, _) = listener.accept().unwrap();
                let mut got = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = stream.read(&mut buf).unwrap();
                    got.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&got).to_string();
                    let Some((head, body)) = text.split_once("\r\n\r\n") else {
                        continue;
                    };
                    let want: usize = head
                        .lines()
                        .find_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length: ")?
                                .parse()
                                .ok()
                        })
                        .unwrap_or(0);
                    if n == 0 || body.len() >= want {
                        let verb = head.split(' ').next().unwrap();
                        log.lock().unwrap().push(format!("{verb} {body}"));
                        break;
                    }
                }
                write!(
                    stream,
                    "HTTP/1.1 {status} X\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                )
                .unwrap();
            }
        });
        (url, heard)
    }

    #[tokio::test]
    async fn reports_go_out_once_and_can_be_deleted() {
        let conn = db::open_in_memory().unwrap();
        busy(&conn);
        let now = at("2026-12-26T12:00:00Z");
        turn(&conn, true, at("2026-12-25T08:00:00Z")).unwrap();
        let db = Mutex::new(conn);
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let (url, heard) = site(&[204, 503, 204, 500, 204]);
        let this = mac();
        let go = || catch_up(&http, &db, &this, &url, now);

        // Yesterday goes out; today fails, and is tried again at the next look.
        assert!(go().await.is_err());
        go().await.unwrap();
        // Nothing is owed any more, so this makes no request.
        go().await.unwrap();
        {
            let heard = heard.lock().unwrap();
            assert_eq!(heard.len(), 3);
            assert!(heard[0].contains("2026-12-25") && heard[1].contains("2026-12-26"));
        }
        let last = load(&db.lock().unwrap()).unwrap().last.unwrap();
        assert_eq!(last.report.day, "2026-12-26");

        // The site is down when they ask to delete: sharing is off at once, the
        // number is kept for the next try, and then it is gone.
        ask_to_forget(&db.lock().unwrap()).unwrap();
        assert!(go().await.is_err());
        let s = load(&db.lock().unwrap()).unwrap();
        assert!(!s.enabled && s.forget && s.install.is_some() && s.last.is_none());
        assert!(turn(&db.lock().unwrap(), true, now).is_err());
        go().await.unwrap();
        let s = load(&db.lock().unwrap()).unwrap();
        assert!(s.install.is_none() && !s.forget && s.asked);
        assert!(heard.lock().unwrap()[4].starts_with("DELETE {\"install\":"));
    }

    #[tokio::test]
    async fn a_mac_that_never_said_yes_makes_no_request() {
        let conn = db::open_in_memory().unwrap();
        busy(&conn);
        let db = Mutex::new(conn);
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let (url, heard) = site(&[204]);
        catch_up(&http, &db, &mac(), &url, at("2026-12-26T12:00:00Z"))
            .await
            .unwrap();
        assert!(heard.lock().unwrap().is_empty());
    }

    #[test]
    fn a_backup_never_answers_for_another_mac() {
        let live = db::open_in_memory().unwrap();
        let copy = db::open_in_memory().unwrap();
        turn(&copy, true, at("2026-12-26T12:00:00Z")).unwrap();
        carry_over(&copy, &live).unwrap();
        assert_eq!(load(&copy).unwrap(), Saved::default());
        turn(&live, true, at("2026-12-26T12:00:00Z")).unwrap();
        carry_over(&copy, &live).unwrap();
        assert_eq!(load(&copy).unwrap(), load(&live).unwrap());
    }
}
