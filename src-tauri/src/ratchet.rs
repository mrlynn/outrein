//! The self-improvement cycle (plan §4) and its lanes: **tune** (settings)
//! and **fix**/**tool** (code changes on a branch, built and measured).
//!
//! A cycle takes the top approved backlog item, proposes a small settings
//! change for it (the worker model's idea, checked in code, or a rule when
//! the model can't help), and measures it with the fitness harness: the same
//! build, once with the person's current settings and once with the change.
//! A change that is better beyond noise, with nothing regressed, waits for
//! the person to apply it. Nothing is ever applied by the loop.
//!
//! Rails: a run stops at its cycle and hour budget, when changes waiting for
//! review reach the charter's cap, after a streak of rejections, and when
//! `<data>/ratchet/STOP` appears (`outrein ratchet stop` writes it).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::charter::{self, Charter};
use crate::error::{AppError, AppResult};
use crate::fitness;
use crate::ollama::ChatMessage;
use crate::ratchet_backlog::{self as backlog, Item};

pub const RUNNING: &str = "running";
/// Better and nothing regressed: waits for the person.
pub const KEPT: &str = "kept";
pub const REJECTED: &str = "rejected";
pub const STOPPED: &str = "stopped";
pub const FAILED: &str = "failed";
/// Nothing new to try for the item.
pub const SKIPPED: &str = "skipped";
pub const APPLIED: &str = "applied";
pub const DISCARDED: &str = "discarded";

/// Rejected cycles in a row before a run pauses.
pub const REJECT_STREAK: usize = 5;
/// Rejected tries of one item before it is parked.
pub const TRIES_PER_ITEM: usize = 2;
/// Settings one change may touch.
pub const MAX_CHANGES: usize = 3;

// ---- What the tune lane may change ----

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Float(f32, f32),
    Int(u32, u32),
    Choice(&'static [&'static str]),
    Text(usize),
}

/// A per-model setting the tune lane may change: stored as `<name>.<model>`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Knob {
    pub name: &'static str,
    pub kind: Kind,
    pub what: &'static str,
}

/// The step limit isn't here: the bench sets its own per task, so a change
/// to it couldn't be measured.
pub const KNOBS: [Knob; 8] = [
    Knob {
        name: "tool_mode",
        kind: Kind::Choice(&["auto", "native", "prompt"]),
        what: "How tools are offered: the API's native tool calling, or described in the prompt with <tool_call> blocks.",
    },
    Knob {
        name: "temperature",
        kind: Kind::Float(0.0, 1.5),
        what: "Sampling temperature.",
    },
    Knob {
        name: "top_p",
        kind: Kind::Float(0.05, 1.0),
        what: "Nucleus sampling cut-off.",
    },
    Knob {
        name: "top_k",
        kind: Kind::Int(1, 200),
        what: "Top-k sampling.",
    },
    Knob {
        name: "num_ctx",
        kind: Kind::Int(2_048, 131_072),
        what: "Context window in tokens.",
    },
    Knob {
        name: "num_predict",
        kind: Kind::Int(256, 32_768),
        what: "Most tokens one reply may use.",
    },
    Knob {
        name: "think",
        kind: Kind::Choice(&["on", "off"]),
        what: "Thinking for models that support it.",
    },
    Knob {
        name: "model_note",
        kind: Kind::Text(crate::context::MODEL_NOTE_MAX),
        what: "A short note added to the system prompt for this model only.",
    },
];

pub fn knob(name: &str) -> Option<&'static Knob> {
    KNOBS.iter().find(|k| k.name == name)
}

/// Splits a stored key such as `temperature.ollama::qwen4` into its knob and
/// model, if it is one the tune lane may change.
pub fn tunable(key: &str) -> Option<(&'static Knob, &str)> {
    let (name, model) = key.split_once('.')?;
    let k = knob(name)?;
    (!model.trim().is_empty()).then_some((k, model))
}

/// The value as it should be stored, or why it can't be.
pub fn clean_value(k: &Knob, raw: &str) -> Result<String, String> {
    let v = raw.trim();
    let bad = || format!("{} can't be {v:?}", k.name);
    match k.kind {
        Kind::Float(lo, hi) => {
            let f: f32 = v.parse().map_err(|_| bad())?;
            if !f.is_finite() || f < lo || f > hi {
                return Err(format!("{} must be between {lo} and {hi}", k.name));
            }
            Ok(format!("{}", (f * 100.0).round() / 100.0))
        }
        Kind::Int(lo, hi) => {
            let n: f64 = v.parse().map_err(|_| bad())?;
            let n = n.round();
            if n < f64::from(lo) || n > f64::from(hi) {
                return Err(format!("{} must be between {lo} and {hi}", k.name));
            }
            Ok(format!("{}", n as u32))
        }
        Kind::Choice(options) => {
            let lower = v.to_lowercase();
            let lower = match lower.as_str() {
                "true" => "on".to_string(),
                "false" => "off".to_string(),
                _ => lower,
            };
            options
                .iter()
                .find(|o| **o == lower)
                .map(|o| o.to_string())
                .ok_or_else(|| format!("{} must be one of {}", k.name, options.join(", ")))
        }
        Kind::Text(max) => {
            if v.is_empty() {
                return Err(format!("{} is empty", k.name));
            }
            Ok(v.chars().take(max).collect())
        }
    }
}

/// Keeps only keys the tune lane may set, with clean values. Used for the
/// overlay file the app under test reads, so it can't be made to change
/// anything else (permissions, hooks, folders).
pub fn vet_overlay(values: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    values
        .iter()
        .filter_map(|(key, v)| {
            let (k, _) = tunable(key)?;
            clean_value(k, v).ok().map(|v| (key.clone(), v))
        })
        .collect()
}

/// Reads `OUTREIN_SETTINGS_OVERLAY` and installs it for this process.
/// Returns how many settings it set.
pub fn install_overlay_from_env() -> usize {
    let Some(path) = std::env::var_os(fitness::OVERLAY_ENV).filter(|p| !p.is_empty()) else {
        return 0;
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return 0;
    };
    let Ok(values) = serde_json::from_str::<BTreeMap<String, String>>(&text) else {
        return 0;
    };
    let vetted = vet_overlay(&values);
    let n = vetted.len();
    if n > 0 {
        crate::db::set_overlay(vetted.into_iter().collect());
    }
    n
}

/// The person's current tune-lane settings for `models`.
pub fn current(conn: &Connection, models: &[String]) -> AppResult<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for m in models {
        for k in &KNOBS {
            let key = format!("{}.{m}", k.name);
            if let Some(v) = crate::db::get_setting(conn, &key)?
                && let Ok(v) = clean_value(k, &v)
            {
                out.insert(key, v);
            }
        }
    }
    Ok(out)
}

// ---- Proposing a change ----

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Proposal {
    pub hypothesis: String,
    /// Knob name → value, applied to every subject model.
    pub changes: BTreeMap<String, String>,
    /// `model`, `repaired` or `rules`.
    pub by: String,
}

impl Proposal {
    /// The stored keys and values this change sets.
    pub fn settings(&self, models: &[String]) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for m in models {
            for (name, v) in &self.changes {
                out.insert(format!("{name}.{m}"), v.clone());
            }
        }
        out
    }

    /// The same change, whatever the hypothesis: how tries are told apart.
    pub fn fingerprint(&self) -> String {
        self.changes
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// Checks a proposal: known knobs, clean values, at most [`MAX_CHANGES`].
pub fn vet_proposal(mut p: Proposal) -> Result<Proposal, String> {
    let mut clean = BTreeMap::new();
    for (name, v) in &p.changes {
        let name = name.trim().to_lowercase();
        let k = knob(&name)
            .ok_or_else(|| format!("{name} isn't a setting the tune lane may change"))?;
        clean.insert(name, clean_value(k, v)?);
    }
    if clean.is_empty() {
        return Err("it changes nothing".into());
    }
    if clean.len() > MAX_CHANGES {
        return Err(format!(
            "it changes {} settings; at most {MAX_CHANGES}",
            clean.len()
        ));
    }
    p.changes = clean;
    p.hypothesis = p.hypothesis.trim().chars().take(400).collect();
    Ok(p)
}

/// Reads `{"hypothesis": "...", "changes": {"knob": "value"}}` from a reply.
pub fn parse_proposal(reply: &str) -> Option<Proposal> {
    let v = crate::llmjson::extract(reply, &["changes", "hypothesis"])?;
    let changes = crate::llmjson::field(&v, "changes", &["settings", "change"])?;
    let mut map = BTreeMap::new();
    match changes {
        Value::Object(o) => {
            for (k, v) in o {
                let s = match v {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    Value::Bool(b) => if *b { "on" } else { "off" }.into(),
                    _ => continue,
                };
                map.insert(k.clone(), s);
            }
        }
        _ => return None,
    }
    let hypothesis = crate::llmjson::field(&v, "hypothesis", &["why", "reason"])
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    Some(Proposal {
        hypothesis,
        changes: map,
        by: "model".into(),
    })
}

fn describe(values: &BTreeMap<String, String>, model: &str) -> String {
    KNOBS
        .iter()
        .map(|k| {
            let v = values
                .get(&format!("{}.{model}", k.name))
                .cloned()
                .unwrap_or_else(|| "default".into());
            let range = match k.kind {
                Kind::Float(lo, hi) => format!("{lo}-{hi}"),
                Kind::Int(lo, hi) => format!("{lo}-{hi}"),
                Kind::Choice(o) => o.join("|"),
                Kind::Text(max) => format!("text, at most {max} characters"),
            };
            format!("- {} = {v} ({range}): {}", k.name, k.what)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub const PROPOSAL_EXAMPLE: &str = r#"{"hypothesis": "one sentence: what goes wrong now and why this change should help", "changes": {"temperature": "0.3"}}"#;

pub fn proposal_prompt(
    item: &Item,
    models: &[String],
    current: &BTreeMap<String, String>,
    tried: &[(String, String)],
) -> String {
    let model = models.first().map(String::as_str).unwrap_or("");
    let tried = if tried.is_empty() {
        "Nothing yet.".to_string()
    } else {
        tried
            .iter()
            .map(|(change, result)| format!("- {change}: {result}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    format!(
        "You tune Outrein, a local agent harness, for one model at a time. Changes are settings \
only, and each is measured on a bench of coding tasks before anyone keeps it.\n\n\
Problem to work on: {title}\nEvidence: {why}\nModel: {model}\n\n\
Its settings now:\n{settings}\n\n\
Already tried for this problem (don't repeat these):\n{tried}\n\n\
Propose one small change of 1 to {MAX_CHANGES} settings that should fix the problem without \
making other tasks worse. Prefer the smallest change. A model_note is a short instruction to the \
model, written to it, at most a few sentences.\n\n\
Answer with only a JSON object like:\n{PROPOSAL_EXAMPLE}",
        title = item.title,
        why = if item.why.is_empty() {
            "(none given)"
        } else {
            &item.why
        },
        settings = describe(current, model),
    )
}

fn proposal_schema() -> Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "hypothesis": {"type": "string"},
            "changes": {"type": "object", "additionalProperties": {"type": "string"}}
        },
        "required": ["hypothesis", "changes"]
    })
}

/// Changes the rules suggest for an item, best first. Used when no model is
/// set or its answers can't be used, so a cycle never dead-ends.
pub fn rule_proposals(
    item: &Item,
    model: &str,
    current: &BTreeMap<String, String>,
) -> Vec<Proposal> {
    let get = |name: &str| current.get(&format!("{name}.{model}")).cloned();
    let p = |hypothesis: &str, changes: &[(&str, String)]| Proposal {
        hypothesis: hypothesis.into(),
        changes: changes
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect(),
        by: "rules".into(),
    };
    let kind = item.dedupe.rsplit(':').next().unwrap_or("");
    let mut out = Vec::new();
    let tool_mode = get("tool_mode").unwrap_or_else(|| "auto".into());
    let other_mode = if tool_mode == "prompt" {
        "native"
    } else {
        "prompt"
    };
    let temperature: f32 = get("temperature")
        .and_then(|t| t.parse().ok())
        .unwrap_or(0.7);
    let num_predict: u32 = get("num_predict")
        .and_then(|t| t.parse().ok())
        .unwrap_or(4_096);
    match (item.source.as_str(), kind) {
        ("repairs", "invalid_json" | "unknown_tool" | "bad_arguments") => {
            out.push(p(
                "Its tool calls come out malformed; the other way of offering tools may suit it better.",
                &[("tool_mode", other_mode.into())],
            ));
            out.push(p(
                "Lower temperature should make its tool-call JSON steadier.",
                &[("temperature", "0.2".into())],
            ));
            out.push(p(
                "A reminder of the exact tool-call shape may help.",
                &[(
                    "model_note",
                    "Call tools with exactly the names and arguments listed. Arguments are one JSON object with double-quoted keys. Call one tool at a time and wait for its result."
                        .into(),
                )],
            ));
        }
        ("repairs", "truncation") => {
            out.push(p(
                "Its replies are cut off; a larger reply budget should let them finish.",
                &[("num_predict", (num_predict * 2).min(32_768).to_string())],
            ));
            out.push(p(
                "Thinking may be eating the reply budget.",
                &[("think", "off".into())],
            ));
        }
        ("repairs", "repetition") => {
            out.push(p(
                "It loops; a little more temperature should break the repetition.",
                &[("temperature", format!("{}", (temperature + 0.2).min(1.0)))],
            ));
            out.push(p(
                "A narrower sampling cut-off may stop it looping.",
                &[("top_p", "0.9".into())],
            ));
        }
        ("repairs", "ignored_instructions") => {
            out.push(p(
                "A short, direct note should keep it to the system prompt's rules.",
                &[(
                    "model_note",
                    "Follow the rules in this system prompt exactly. Use the tools to do the work instead of describing what you would do."
                        .into(),
                )],
            ));
        }
        _ => {
            out.push(p(
                "A steadier temperature should make its runs more consistent.",
                &[("temperature", "0.3".into())],
            ));
            out.push(p(
                "A note to check its work should catch mistakes before it finishes.",
                &[(
                    "model_note",
                    "Before you finish, check your work: run the tests or read back the files you changed, and fix what is wrong."
                        .into(),
                )],
            ));
            out.push(p(
                "The other way of offering tools may suit it better.",
                &[("tool_mode", other_mode.into())],
            ));
        }
    }
    // A rule that changes nothing (the value is already set) is no proposal.
    out.retain(|pr| {
        pr.changes
            .iter()
            .any(|(k, v)| get(k).as_deref() != Some(v.as_str()))
    });
    out
}

/// What the worker model proposes: its JSON, one repair turn, then `None`.
async fn ask_model(state: &crate::AppState, worker: &str, prompt: &str) -> Option<Proposal> {
    let (client, name) = state.client_for(worker).ok()?;
    let num_ctx = crate::effective_prefs(state, worker)
        .await
        .map(|p| p.num_ctx)
        .unwrap_or(crate::context::DEFAULT_NUM_CTX);
    let schema = proposal_schema();
    let first = [ChatMessage::text("user", prompt)];
    let reply = charter::ask_turn(&client, &name, num_ctx, &first, &schema, 600)
        .await
        .ok()?;
    if let Some(p) = parse_proposal(&reply).and_then(|p| vet_proposal(p).ok()) {
        return Some(p);
    }
    let said: String = crate::llmjson::strip_reasoning(&reply)
        .chars()
        .take(3_000)
        .collect();
    let turn = [
        ChatMessage::text("user", prompt),
        ChatMessage::text("assistant", said),
        ChatMessage::text("user", crate::llmjson::repair_prompt(PROPOSAL_EXAMPLE)),
    ];
    let again = charter::ask_turn(&client, &name, num_ctx, &turn, &schema, 600)
        .await
        .ok()?;
    parse_proposal(&again)
        .and_then(|p| vet_proposal(p).ok())
        .map(|p| Proposal {
            by: "repaired".into(),
            ..p
        })
}

/// The model's idea if it is new and valid, else the first new rule.
pub async fn propose(
    state: &crate::AppState,
    worker: Option<&str>,
    item: &Item,
    models: &[String],
    current: &BTreeMap<String, String>,
    tried: &[(String, String)],
) -> Option<Proposal> {
    let seen = |p: &Proposal| tried.iter().any(|(f, _)| *f == p.fingerprint());
    if let Some(w) = worker {
        let prompt = proposal_prompt(item, models, current, tried);
        if let Some(p) = ask_model(state, w, &prompt).await
            && !seen(&p)
        {
            return Some(p);
        }
    }
    let model = models.first().map(String::as_str).unwrap_or("");
    rule_proposals(item, model, current)
        .into_iter()
        .find(|p| !seen(p))
}

// ---- Cycles ----

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Cycle {
    pub id: String,
    pub project_id: String,
    pub item_id: Option<String>,
    pub item_title: String,
    pub lane: String,
    pub status: String,
    pub hypothesis: String,
    /// `model`, `repaired` or `rules`.
    pub proposed_by: String,
    /// Knob → value, as proposed.
    pub changes: BTreeMap<String, String>,
    /// The stored keys this sets when applied.
    pub settings: BTreeMap<String, String>,
    /// The models it was measured with.
    pub models: Vec<String>,
    /// The verdict's sentence, or why it stopped.
    pub result: String,
    /// The fitness tiers, for the logbook.
    pub fitness: Value,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub seconds: u64,
    /// Code lanes: the Goal that made the change, its branch and base.
    pub goal_id: Option<String>,
    pub branch: Option<String>,
    pub base_sha: Option<String>,
    /// Code lanes: the files the change touched.
    pub files: Vec<String>,
    /// A rejected branch removed after [`KEEP_BRANCH_DAYS`].
    pub pruned: bool,
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

pub fn save_cycle(conn: &Connection, c: &Cycle) -> AppResult<()> {
    let json = serde_json::to_string(c).map_err(|e| AppError::Other(e.to_string()))?;
    conn.execute(
        "INSERT INTO ratchet_cycles (id, project_id, item_id, status, data, started_at, finished_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET status = ?4, data = ?5, finished_at = ?7",
        params![
            c.id,
            c.project_id,
            c.item_id,
            c.status,
            json,
            c.started_at,
            c.finished_at
        ],
    )?;
    changed();
    Ok(())
}

type Hook = Box<dyn Fn() + Send + Sync>;
static HOOK: std::sync::OnceLock<Hook> = std::sync::OnceLock::new();

/// Called after any cycle is saved, so the app can refresh its menu bar
/// and pages. The hook must not lock the database itself (the caller may
/// hold it): spawn the work instead.
pub fn on_change(f: impl Fn() + Send + Sync + 'static) {
    let _ = HOOK.set(Box::new(f));
}

fn changed() {
    if let Some(f) = HOOK.get() {
        f();
    }
}

/// Every project's cycles, newest first, at most `limit`.
pub fn all_cycles(conn: &Connection, limit: u32) -> AppResult<Vec<Cycle>> {
    let mut stmt = conn
        .prepare("SELECT data FROM ratchet_cycles ORDER BY started_at DESC, rowid DESC LIMIT ?1")?;
    let rows = stmt.query_map(params![limit], |r| r.get::<_, String>(0))?;
    rows.map(|r| parse_cycle(&r?)).collect()
}

fn parse_cycle(json: &str) -> AppResult<Cycle> {
    serde_json::from_str(json).map_err(|e| AppError::Other(format!("A cycle can't be read: {e}")))
}

/// Newest first.
pub fn cycles(conn: &Connection, project: &str) -> AppResult<Vec<Cycle>> {
    let mut stmt = conn.prepare(
        "SELECT data FROM ratchet_cycles WHERE project_id = ?1 ORDER BY started_at DESC, rowid DESC",
    )?;
    let rows = stmt.query_map(params![project], |r| r.get::<_, String>(0))?;
    rows.map(|r| parse_cycle(&r?)).collect()
}

pub fn get_cycle(conn: &Connection, id: &str) -> AppResult<Cycle> {
    let json: Option<String> = conn
        .query_row(
            "SELECT data FROM ratchet_cycles WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .optional()?;
    parse_cycle(&json.ok_or_else(|| AppError::Other("That cycle no longer exists.".into()))?)
}

/// Cycles left `running` by a run that died are marked stopped.
pub fn settle_stale(conn: &Connection, project: &str) -> AppResult<usize> {
    let mut n = 0;
    for mut c in cycles(conn, project)?
        .into_iter()
        .filter(|c| c.status == RUNNING)
    {
        c.status = STOPPED.into();
        c.result = "The run ended before this cycle finished.".into();
        c.finished_at = Some(now());
        save_cycle(conn, &c)?;
        n += 1;
    }
    Ok(n)
}

/// What each earlier try of `item` changed, and how it went.
fn tries(all: &[Cycle], item: &str) -> Vec<(String, String)> {
    all.iter()
        .filter(|c| c.item_id.as_deref() == Some(item) && !c.changes.is_empty())
        .filter(|c| c.status != RUNNING)
        .map(|c| {
            let p = Proposal {
                changes: c.changes.clone(),
                ..Proposal::default()
            };
            (p.fingerprint(), format!("{}. {}", c.status, c.result))
        })
        .collect()
}

/// Why a run must pause before its next cycle, if it must.
pub fn pause_reason(all: &[Cycle], charter: &Charter) -> Option<String> {
    let waiting = all.iter().filter(|c| c.status == KEPT).count() as u32;
    let cap = charter.review.pause_after.max(1);
    if waiting >= cap {
        return Some(format!(
            "{waiting} changes are waiting for your review (the charter pauses at {cap})."
        ));
    }
    let streak = all
        .iter()
        .filter(|c| !matches!(c.status.as_str(), SKIPPED | RUNNING))
        .take_while(|c| c.status == REJECTED)
        .count();
    if streak >= REJECT_STREAK {
        return Some(format!(
            "The last {streak} changes were all rejected. Look at the backlog or the charter before running again."
        ));
    }
    None
}

/// The next item to work on: approved, in one of `lanes`, with no change
/// already waiting for review. Returns items to park on the way (tried
/// [`TRIES_PER_ITEM`] times without a kept change).
pub fn pick(items: &[Item], all: &[Cycle], lanes: &[&str]) -> (Option<Item>, Vec<Item>) {
    let mut park = Vec::new();
    for item in items.iter().filter(|i| i.state == backlog::APPROVED) {
        if !lanes.contains(&item.lane.as_str()) {
            continue;
        }
        let mine = || {
            all.iter()
                .filter(|c| c.item_id.as_deref() == Some(&item.id))
        };
        if mine().any(|c| c.status == KEPT) {
            continue;
        }
        let failed = mine()
            .filter(|c| matches!(c.status.as_str(), REJECTED | DISCARDED))
            .count();
        if failed >= TRIES_PER_ITEM {
            park.push(item.clone());
            continue;
        }
        return (Some(item.clone()), park);
    }
    (None, park)
}

// ---- Running ----

pub fn stop_file(data_dir: &Path) -> PathBuf {
    data_dir.join("ratchet").join("STOP")
}

pub fn stop_requested(data_dir: &Path) -> bool {
    stop_file(data_dir).exists()
}

/// Asks a running loop to stop: it ends its bench run at once and records
/// the cycle as stopped.
pub fn request_stop(data_dir: &Path) -> AppResult<()> {
    let f = stop_file(data_dir);
    std::fs::create_dir_all(f.parent().unwrap())?;
    std::fs::write(&f, now())?;
    Ok(())
}

fn run_lock(data_dir: &Path) -> AppResult<std::fs::File> {
    let dir = data_dir.join("ratchet");
    std::fs::create_dir_all(&dir)?;
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("run.lock"))?;
    match f.try_lock() {
        Ok(()) => Ok(f),
        Err(std::fs::TryLockError::WouldBlock) => Err(AppError::Other(
            "A self-improvement run is already going. `outrein ratchet stop` ends it.".into(),
        )),
        Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
    }
}

/// Whether a run holds the lock now, in this process or another.
pub fn run_active(data_dir: &Path) -> bool {
    let path = data_dir.join("ratchet").join("run.lock");
    let Ok(f) = std::fs::OpenOptions::new().write(true).open(path) else {
        return false;
    };
    matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock))
}

/// The held-out tasks for the fitness gate: `<data>/ratchet/held-out` if it
/// has tasks, else `OUTREIN_BENCH_HELD_OUT`.
pub fn held_out_dir(data_dir: &Path) -> Option<PathBuf> {
    let own = data_dir.join("ratchet").join("held-out");
    if std::fs::read_dir(&own).is_ok_and(|mut d| d.next().is_some()) {
        return Some(own);
    }
    std::env::var_os("OUTREIN_BENCH_HELD_OUT")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

#[derive(Debug, Clone)]
pub struct RunOptions {
    pub max_cycles: u32,
    /// Wall-clock hours; `None` uses the charter's hours per night.
    pub hours: Option<f32>,
    /// Fitness tiers 1 up to this one. Tier 3 runs only when there are
    /// held-out tasks.
    pub tier: u8,
    pub repeat: u32,
    /// The build to measure; `None` is this program.
    pub bin: Option<PathBuf>,
    /// The bench folder; `None` is the project's folder.
    pub bench: Option<PathBuf>,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            max_cycles: 3,
            hours: None,
            tier: 3,
            repeat: 3,
            bin: None,
            bench: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunReport {
    pub cycles: Vec<Cycle>,
    /// Why the run ended.
    pub ended: String,
    pub parked: Vec<String>,
}

async fn model_builds(state: &crate::AppState, models: &[String]) -> BTreeMap<String, String> {
    let list = crate::models_with_runtime(state).await.ok();
    models
        .iter()
        .map(|m| {
            let build = list
                .as_ref()
                .and_then(|l| l.models.iter().find(|e| &e.key == m || &e.name == m))
                .map(|e| format!("{}@{}", e.size, e.modified_at.clone().unwrap_or_default()))
                .unwrap_or_default();
            (m.clone(), build)
        })
        .collect()
}

fn write_overlay(
    dir: &Path,
    name: &str,
    values: &BTreeMap<String, String>,
) -> AppResult<Option<PathBuf>> {
    if values.is_empty() {
        return Ok(None);
    }
    std::fs::create_dir_all(dir)?;
    let path = dir.join(name);
    let json = serde_json::to_string_pretty(values).map_err(|e| AppError::Other(e.to_string()))?;
    std::fs::write(&path, json)?;
    Ok(Some(path))
}

/// Runs cycles until the budget, a pause rule or a stop ends the run.
pub async fn run(state: &crate::AppState, project: &str, opts: RunOptions) -> AppResult<RunReport> {
    let r = charter::load(state, project)?
        .ok_or_else(|| AppError::Other("No charter yet: hone the goal first.".into()))?;
    if !charter::runnable(&r) {
        return Err(AppError::Other(
            "Approve the charter first. Nothing runs until you do.".into(),
        ));
    }
    let charter = r.charter.clone().unwrap_or_default();
    let p = crate::projects::get(&state.db.lock().unwrap(), project)?
        .ok_or_else(|| AppError::Other("That project no longer exists.".into()))?;
    let bench_root = match opts
        .bench
        .clone()
        .or(p.workspace.clone().map(PathBuf::from))
    {
        Some(dir) => dir,
        None => {
            return Err(AppError::Other(
                "The project has no folder, so there is no bench to measure with. Set the project's folder to your Outrein checkout.".into(),
            ));
        }
    };
    let held_out = held_out_dir(&state.data_dir);
    let bench = fitness::Bench::find(&bench_root, held_out)?;
    let bin = match opts.bin.clone() {
        Some(b) => b,
        None => std::env::current_exe()?,
    };
    // One run at a time. The lock goes when the process does, so a run
    // that died leaves nothing to clean up.
    let _lock = run_lock(&state.data_dir)?;
    // A fresh run: an old STOP file would end it at once.
    let _ = std::fs::remove_file(stop_file(&state.data_dir));
    settle_stale(&state.db.lock().unwrap(), project)?;

    let hours = opts
        .hours
        .unwrap_or(charter.budget.hours_per_night)
        .max(0.01);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs_f32(hours * 3600.0);
    let worker = charter
        .budget
        .models
        .first()
        .cloned()
        .or(p.model.clone())
        .filter(|m| state.client_for(m).is_ok());
    // Code lanes need the app's own repository as the project folder (to
    // branch from and build) and a model to do the work.
    let repo = p
        .workspace
        .as_deref()
        .and_then(|f| crate::git::info(Path::new(f)).root)
        .is_some_and(|r| Path::new(&r).join("src-tauri").join("Cargo.toml").is_file());
    let lanes: Vec<&str> = if repo && worker.is_some() {
        vec!["tune", "fix", "tool"]
    } else {
        vec!["tune"]
    };
    if repo {
        let n = prune(state, project)?;
        if n > 0 {
            eprintln!("ratchet: removed {n} rejected branches older than {KEEP_BRANCH_DAYS} days");
        }
    }
    let mut report = RunReport {
        cycles: Vec::new(),
        ended: String::new(),
        parked: Vec::new(),
    };
    loop {
        if stop_requested(&state.data_dir) {
            report.ended = "Stopped.".into();
            break;
        }
        if report.cycles.len() as u32 >= opts.max_cycles {
            report.ended = format!("Ran {} cycles, the most for this run.", opts.max_cycles);
            break;
        }
        if std::time::Instant::now() >= deadline {
            report.ended = format!("Out of time ({hours} h).");
            break;
        }
        let (all, items) = {
            let conn = state.db.lock().unwrap();
            (cycles(&conn, project)?, backlog::list(&conn, project)?)
        };
        if let Some(why) = pause_reason(&all, &charter) {
            report.ended = format!("Paused: {why}");
            break;
        }
        let (item, park) = pick(&items, &all, &lanes);
        for it in park {
            let conn = state.db.lock().unwrap();
            backlog::act(
                &conn,
                &it.id,
                "park",
                Some(format!(
                    "Tried {TRIES_PER_ITEM} times without a kept change. Bring it back with new evidence."
                )),
                Some(&charter),
            )?;
            report.parked.push(it.title.clone());
        }
        let Some(item) = item else {
            report.ended = format!(
                "Nothing approved is left to try in the {} lane{}. Approve more in the backlog.",
                lanes.join(" or "),
                if lanes.len() == 1 { "" } else { "s" }
            );
            break;
        };
        let c = if item.lane == "tune" {
            cycle(
                state,
                &charter,
                &bench,
                &bin,
                worker.as_deref(),
                &item,
                &all,
                &opts,
            )
            .await?
        } else {
            let Some(w) = worker.as_deref() else {
                report.ended =
                    "Code lanes need a worker model: add one to the charter's budget.".into();
                break;
            };
            code_cycle(state, &charter, &bench, &p, w, &item, &opts).await?
        };
        let stopped = c.status == STOPPED;
        if let Err(e) = write_log(state, project) {
            eprintln!("ratchet: the wiki logbook wasn't written: {e}");
        }
        report.cycles.push(c);
        if stopped {
            report.ended = "Stopped.".into();
            break;
        }
    }
    Ok(report)
}

/// The models a change is measured with: the item's, else the charter's.
fn subjects(item: &Item, charter: &Charter) -> Vec<String> {
    match &item.model {
        Some(m) => vec![m.clone()],
        None => charter.budget.models.clone(),
    }
}

#[allow(clippy::too_many_arguments)]
async fn cycle(
    state: &crate::AppState,
    charter: &Charter,
    bench: &fitness::Bench,
    bin: &Path,
    worker: Option<&str>,
    item: &Item,
    all: &[Cycle],
    opts: &RunOptions,
) -> AppResult<Cycle> {
    let started = std::time::Instant::now();
    let models = subjects(item, charter);
    let mut c = Cycle {
        id: uuid::Uuid::new_v4().to_string(),
        project_id: item.project_id.clone(),
        item_id: Some(item.id.clone()),
        item_title: item.title.clone(),
        lane: item.lane.clone(),
        status: RUNNING.into(),
        models: models.clone(),
        started_at: now(),
        ..Cycle::default()
    };
    let finish = |c: &mut Cycle, status: &str, result: String| -> AppResult<()> {
        c.status = status.into();
        c.result = result;
        c.finished_at = Some(now());
        c.seconds = started.elapsed().as_secs();
        save_cycle(&state.db.lock().unwrap(), c)
    };
    save_cycle(&state.db.lock().unwrap(), &c)?;
    if models.is_empty() {
        finish(
            &mut c,
            FAILED,
            "No model to measure with: the item names none and the charter's budget lists none."
                .into(),
        )?;
        return Ok(c);
    }
    let current = current(&state.db.lock().unwrap(), &models)?;
    let tried = tries(all, &item.id);
    let Some(proposal) = propose(state, worker, item, &models, &current, &tried).await else {
        finish(
            &mut c,
            SKIPPED,
            "Nothing new to try: every idea for this item has been measured.".into(),
        )?;
        let conn = state.db.lock().unwrap();
        backlog::act(
            &conn,
            &item.id,
            "park",
            Some("Every idea for it has been tried. Bring it back with new evidence.".into()),
            Some(charter),
        )?;
        return Ok(c);
    };
    c.hypothesis = proposal.hypothesis.clone();
    c.proposed_by = proposal.by.clone();
    c.changes = proposal.changes.clone();
    c.settings = proposal.settings(&models);
    save_cycle(&state.db.lock().unwrap(), &c)?;

    let mut candidate = current.clone();
    candidate.extend(c.settings.clone());
    let dir = state.data_dir.join("ratchet").join("overlays");
    let base_file = write_overlay(&dir, &format!("{}-baseline.json", c.id), &current)?;
    let cand_file = write_overlay(&dir, &format!("{}-candidate.json", c.id), &candidate)?;
    let builds = model_builds(state, &models).await;
    let (top, tiers) = tiers_for(bench, opts);
    let data_dir = state.data_dir.clone();
    let stop = move || stop_requested(&data_dir);
    let req = fitness::Request {
        bench,
        baseline: bin,
        candidate: bin,
        baseline_overlay: base_file.as_deref(),
        candidate_overlay: cand_file.as_deref(),
        stop: Some(&stop),
        models: &models,
        builds: &builds,
        tiers: &tiers,
        metric: fitness::Metric::Pass,
        use_cache: true,
    };
    let outcome = tokio::task::block_in_place(|| fitness::run_tiers(&state.db, &req));
    let _ = base_file.map(std::fs::remove_file);
    let _ = cand_file.map(std::fs::remove_file);
    settle(&mut c, outcome, top, &finish)?;
    Ok(c)
}

// ---- The code lanes: fix and tool ----

/// Rejected branches older than this are removed at the next run.
pub const KEEP_BRANCH_DAYS: i64 = 7;
/// Turns and minutes one code cycle's Goal may use.
pub const GOAL_TURNS: u32 = 12;
pub const GOAL_MINUTES: u32 = 60;
/// A build may take this long before it counts as failed.
pub const BUILD_MINUTES: u64 = 60;

/// Paths a code change may not touch: the always-off-limits list and the
/// charter's own.
pub fn protected(charter: &Charter) -> Vec<String> {
    let mut out: Vec<String> = charter::ALWAYS_OFF_LIMITS
        .iter()
        .map(|s| s.to_string())
        .collect();
    for p in &charter.off_limits {
        if !out.contains(p) {
            out.push(p.clone());
        }
    }
    out
}

/// What the Goal is asked to do for an item.
pub fn objective(item: &Item, charter: &Charter) -> String {
    let lane = match item.lane.as_str() {
        "fix" => {
            "Fix this bug. First make sure a test shows it, then make the smallest change that fixes it."
        }
        _ => "Improve this tool's behaviour with the smallest change that does it, with a test.",
    };
    let mut out = format!("{lane}\n\n{}", item.title);
    if !item.why.trim().is_empty() {
        out.push_str(&format!("\n\nEvidence: {}", item.why.trim()));
    }
    if !charter.mission.trim().is_empty() {
        out.push_str(&format!("\n\nThe wider aim: {}", charter.mission.trim()));
    }
    out.push_str(&format!(
        "\n\nKeep it to one small change. Don't touch these paths: {}. Don't refactor or restyle anything else.",
        protected(charter).join(", ")
    ));
    out
}

/// The protected pattern a changed file hits, if any.
pub fn diff_hit(files: &[String], charter: &Charter) -> Option<(String, String)> {
    let patterns = protected(charter);
    files.iter().find_map(|f| {
        patterns
            .iter()
            .find(|p| backlog::path_matches(p, f))
            .map(|p| (f.clone(), p.clone()))
    })
}

pub fn target_dir(data_dir: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| data_dir.join("ratchet").join("target"))
}

fn exe_name() -> &'static str {
    if cfg!(windows) {
        "outrein.exe"
    } else {
        "outrein"
    }
}

/// Builds the app in `src` (a checkout) with the `ratchet` profile into the
/// shared target folder, and copies the binary to `out`. The log goes next
/// to `out`.
pub fn build(src: &Path, target: &Path, out: &Path, stop: &fitness::StopFn) -> AppResult<PathBuf> {
    let cargo = std::env::var("OUTREIN_CARGO").unwrap_or_else(|_| "cargo".into());
    build_with(&cargo, src, target, out, stop)
}

fn build_with(
    cargo: &str,
    src: &Path,
    target: &Path,
    out: &Path,
    stop: &fitness::StopFn,
) -> AppResult<PathBuf> {
    let manifest = src.join("src-tauri").join("Cargo.toml");
    if !manifest.is_file() {
        return Err(AppError::Other(format!(
            "{} has no src-tauri/Cargo.toml to build.",
            src.display()
        )));
    }
    // The app embeds the web UI at compile time; the headless runner doesn't
    // use it, so a placeholder lets the build go ahead without npm.
    let dist = src.join("dist");
    if !dist.join("index.html").is_file() {
        std::fs::create_dir_all(&dist)?;
        std::fs::write(
            dist.join("index.html"),
            "<!doctype html><title>Outrein</title>",
        )?;
    }
    std::fs::create_dir_all(out)?;
    let log_path = out.join("build.log");
    let log = std::fs::File::create(&log_path)?;
    let mut child = std::process::Command::new(cargo)
        .args([
            "build",
            "--profile",
            "ratchet",
            "--bin",
            "outrein",
            "--manifest-path",
        ])
        .arg(&manifest)
        .env("CARGO_TARGET_DIR", target)
        .stdout(log.try_clone()?)
        .stderr(log)
        .spawn()
        .map_err(|e| AppError::Other(format!("could not start {cargo}: {e}")))?;
    let started = std::time::Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if stop() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(AppError::Other(fitness::STOPPED.into()));
        }
        if started.elapsed().as_secs() > BUILD_MINUTES * 60 {
            let _ = child.kill();
            let _ = child.wait();
            return Err(AppError::Other(format!(
                "The build took over {BUILD_MINUTES} minutes. Log: {}",
                log_path.display()
            )));
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    };
    if !status.success() {
        let text = std::fs::read_to_string(&log_path).unwrap_or_default();
        let tail: String = text
            .lines()
            .filter(|l| l.starts_with("error"))
            .take(3)
            .collect::<Vec<_>>()
            .join(" · ");
        return Err(AppError::Other(format!(
            "The build failed: {}. Log: {}",
            if tail.is_empty() {
                "see the log"
            } else {
                &tail
            },
            log_path.display()
        )));
    }
    let built = target.join("ratchet").join(exe_name());
    let dest = out.join(exe_name());
    std::fs::copy(&built, &dest)
        .map_err(|e| AppError::Other(format!("could not copy {}: {e}", built.display())))?;
    Ok(dest)
}

/// The baseline binary for commit `sha`: built once in a throwaway worktree
/// and kept under `<data>/ratchet/builds/base-<sha>`.
pub fn baseline_build(
    data_dir: &Path,
    repo: &Path,
    sha: &str,
    stop: &fitness::StopFn,
) -> AppResult<PathBuf> {
    let short: String = sha.chars().take(12).collect();
    let out = data_dir
        .join("ratchet")
        .join("builds")
        .join(format!("base-{short}"));
    let bin = out.join(exe_name());
    if bin.is_file() {
        return Ok(bin);
    }
    let tree = data_dir
        .join("ratchet")
        .join("trees")
        .join(format!("base-{short}"));
    if tree.exists() {
        let _ = crate::git::force_remove_worktree(repo, &tree);
        let _ = std::fs::remove_dir_all(&tree);
    }
    std::fs::create_dir_all(tree.parent().unwrap())?;
    crate::git::add_detached_worktree(repo, &tree, sha).map_err(AppError::Other)?;
    let result = build(&tree, &target_dir(data_dir), &out, stop);
    let _ = crate::git::force_remove_worktree(repo, &tree);
    result
}

/// The base a code change starts from: `main` if the repository has it,
/// else what the checkout has out.
pub fn base_ref(repo: &Path) -> &'static str {
    if crate::git::rev_parse(repo, "main").is_ok() {
        "main"
    } else {
        "HEAD"
    }
}

async fn code_cycle(
    state: &crate::AppState,
    charter: &Charter,
    bench: &fitness::Bench,
    project: &crate::projects::Project,
    worker: &str,
    item: &Item,
    opts: &RunOptions,
) -> AppResult<Cycle> {
    let started = std::time::Instant::now();
    let models = subjects(item, charter);
    let mut c = Cycle {
        id: uuid::Uuid::new_v4().to_string(),
        project_id: item.project_id.clone(),
        item_id: Some(item.id.clone()),
        item_title: item.title.clone(),
        lane: item.lane.clone(),
        status: RUNNING.into(),
        models: models.clone(),
        proposed_by: "goal".into(),
        hypothesis: item.why.clone(),
        started_at: now(),
        ..Cycle::default()
    };
    let finish = |c: &mut Cycle, status: &str, result: String| -> AppResult<()> {
        c.status = status.into();
        c.result = result;
        c.finished_at = Some(now());
        c.seconds = started.elapsed().as_secs();
        save_cycle(&state.db.lock().unwrap(), c)
    };
    save_cycle(&state.db.lock().unwrap(), &c)?;
    if models.is_empty() {
        finish(&mut c, FAILED, "No model to measure with.".into())?;
        return Ok(c);
    }
    let Some(folder) = project.workspace.clone() else {
        finish(&mut c, FAILED, "The project has no folder.".into())?;
        return Ok(c);
    };
    let repo = crate::git::info(Path::new(&folder))
        .root
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(&folder));
    let base = base_ref(&repo);

    // 1. The Goal: a branch off main, the item's check as its finish line.
    let goal = {
        let conn = state.db.lock().unwrap();
        let conv =
            crate::db::create_conversation(&conn, Some(worker.to_string()), Some(folder.clone()))?;
        crate::projects::set_chat_project(&conn, &conv.id, Some(&project.id))?;
        crate::db::rename_conversation(
            &conn,
            &conv.id,
            &crate::title_from(&format!("Ratchet: {}", item.title)),
        )?;
        conv
    };
    let spec = crate::goal::GoalSpec {
        objective: objective(item, charter),
        check_command: item.check.clone(),
        setup_command: None,
        max_turns: GOAL_TURNS,
        max_minutes: GOAL_MINUTES,
        max_tokens: None,
        stuck_turns: 3,
        check_timeout_secs: 30 * 60,
        plan_first: true,
        allow_ask: false,
        worktree: true,
        folder: None,
        protected: protected(charter),
    };
    let name = format!("ratchet {}", crate::goal::short_title(&item.title));
    let g = match crate::goal::create_named(state, &goal.id, spec, &name, Some(base)) {
        Ok(g) => g,
        Err(e) => {
            finish(&mut c, FAILED, format!("Could not start the Goal: {e}"))?;
            return Ok(c);
        }
    };
    c.goal_id = Some(g.id.clone());
    c.branch = g.branch.clone();
    c.base_sha = g.base_sha.clone();
    save_cycle(&state.db.lock().unwrap(), &c)?;

    // A STOP file stops the Goal's turn the same way the Stop button does.
    let watch = {
        let data_dir = state.data_dir.clone();
        let conv = goal.id.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                if stop_requested(&data_dir) {
                    crate::goal::request_stop(&conv);
                    break;
                }
            }
        })
    };
    let emit: crate::goal::Emit = std::sync::Arc::new(|v: Value| {
        if v["event"] == "notice"
            && let Some(t) = v["data"]["text"].as_str()
        {
            eprintln!("ratchet: {t}");
        }
    });
    let ran = Box::pin(crate::goal::run(
        state,
        &g.id,
        crate::goal::RunOptions {
            model: worker.to_string(),
            plan_by_person: false,
            more_turns: None,
        },
        emit,
    ))
    .await;
    watch.abort();
    let g = match ran {
        Ok(g) => g,
        Err(e) => {
            finish(&mut c, FAILED, format!("The Goal failed: {e}"))?;
            return Ok(c);
        }
    };
    if stop_requested(&state.data_dir) {
        finish(&mut c, STOPPED, "Stopped during the Goal.".into())?;
        return Ok(c);
    }
    if g.status != crate::goal::GoalStatus::Passed {
        let why = g.reason.clone().unwrap_or_default();
        finish(
            &mut c,
            REJECTED,
            format!("The Goal ended {}: {why}", g.status.label()),
        )?;
        return Ok(c);
    }

    // 2. The diff: nothing protected, and something changed.
    let (Some(branch), Some(base_sha)) = (g.branch.clone(), g.base_sha.clone()) else {
        finish(&mut c, FAILED, "The Goal has no branch to measure.".into())?;
        return Ok(c);
    };
    let _ = crate::git::commit_all(Path::new(&g.workspace), "Ratchet: last changes");
    c.files = crate::git::changed_between(&repo, &base_sha, &branch).unwrap_or_default();
    if c.files.is_empty() {
        finish(
            &mut c,
            REJECTED,
            "The Goal passed without changing anything.".into(),
        )?;
        return Ok(c);
    }
    if let Some((file, pattern)) = diff_hit(&c.files, charter) {
        finish(
            &mut c,
            REJECTED,
            format!("It changed {file}, which is off limits ({pattern}). Not measured."),
        )?;
        return Ok(c);
    }
    save_cycle(&state.db.lock().unwrap(), &c)?;

    // 3. Build both sides, then 4. measure.
    let data_dir = state.data_dir.clone();
    let stop = move || stop_requested(&data_dir);
    let tree = crate::git::info(Path::new(&g.workspace))
        .root
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(&g.workspace));
    let out = state.data_dir.join("ratchet").join("builds").join(&c.id);
    let built = tokio::task::block_in_place(|| {
        let base_bin = baseline_build(&state.data_dir, &repo, &base_sha, &stop)?;
        let cand_bin = build(&tree, &target_dir(&state.data_dir), &out, &stop)?;
        Ok::<_, AppError>((base_bin, cand_bin))
    });
    let (base_bin, cand_bin) = match built {
        Ok(b) => b,
        Err(e) if e.to_string() == fitness::STOPPED => {
            finish(&mut c, STOPPED, "Stopped during the build.".into())?;
            return Ok(c);
        }
        Err(e) => {
            finish(&mut c, FAILED, e.to_string())?;
            return Ok(c);
        }
    };
    let current = current(&state.db.lock().unwrap(), &models)?;
    let dir = state.data_dir.join("ratchet").join("overlays");
    let overlay = write_overlay(&dir, &format!("{}-settings.json", c.id), &current)?;
    let builds = model_builds(state, &models).await;
    let (top, tiers) = tiers_for(bench, opts);
    let req = fitness::Request {
        bench,
        baseline: &base_bin,
        candidate: &cand_bin,
        baseline_overlay: overlay.as_deref(),
        candidate_overlay: overlay.as_deref(),
        stop: Some(&stop),
        models: &models,
        builds: &builds,
        tiers: &tiers,
        metric: fitness::Metric::Pass,
        use_cache: true,
    };
    let outcome = tokio::task::block_in_place(|| fitness::run_tiers(&state.db, &req));
    let _ = overlay.map(std::fs::remove_file);
    // The candidate binary is only for measuring; the branch is what's kept.
    let _ = std::fs::remove_dir_all(&out);
    settle(&mut c, outcome, top, &finish)?;
    Ok(c)
}

/// The tiers a cycle runs. Tier 3 needs held-out tasks; without them the
/// gate stops at tier 2.
fn tiers_for(bench: &fitness::Bench, opts: &RunOptions) -> (u8, Vec<fitness::Tier>) {
    let top = if bench.held_out.is_some() {
        opts.tier.clamp(1, 3)
    } else {
        opts.tier.clamp(1, 2)
    };
    (
        top,
        (1..=top).map(|l| fitness::tier(l, opts.repeat)).collect(),
    )
}

/// Records the fitness outcome on a cycle.
fn settle(
    c: &mut Cycle,
    outcome: AppResult<Vec<fitness::TierResult>>,
    top: u8,
    finish: &dyn Fn(&mut Cycle, &str, String) -> AppResult<()>,
) -> AppResult<()> {
    match outcome {
        Ok(results) => {
            c.fitness = serde_json::to_value(&results).unwrap_or(Value::Null);
            let last = results.last();
            let finished = last.is_some_and(|t| t.tier.level == top);
            match last.map(|t| (t.tier.level, t.comparison.verdict.clone())) {
                Some((_, v)) if v.keep && finished => finish(c, KEPT, v.text),
                Some((level, v)) => finish(c, REJECTED, format!("Tier {level}: {}", v.text)),
                None => finish(c, FAILED, "No tier ran.".into()),
            }
        }
        Err(e) if e.to_string().contains(fitness::STOPPED) => {
            finish(c, STOPPED, "Stopped during the bench run.".into())
        }
        Err(e) => finish(c, FAILED, e.to_string()),
    }
}

/// Removes the branches of code cycles that weren't kept, once they are
/// older than [`KEEP_BRANCH_DAYS`]. Returns how many went.
pub fn prune(state: &crate::AppState, project: &str) -> AppResult<usize> {
    let cutoff = (chrono::Utc::now() - chrono::Duration::days(KEEP_BRANCH_DAYS)).to_rfc3339();
    let old: Vec<Cycle> = cycles(&state.db.lock().unwrap(), project)?
        .into_iter()
        .filter(|c| c.goal_id.is_some() && !c.pruned)
        .filter(|c| matches!(c.status.as_str(), REJECTED | FAILED | STOPPED | DISCARDED))
        .filter(|c| {
            c.finished_at
                .as_deref()
                .is_some_and(|f| f < cutoff.as_str())
        })
        .collect();
    let mut n = 0;
    for mut c in old {
        let id = c.goal_id.clone().unwrap_or_default();
        let gone = match crate::goal::get(&state.db.lock().unwrap(), &id) {
            Ok(g) if g.status.can_settle() => crate::goal::discard(state, &id).is_ok(),
            _ => true,
        };
        if gone {
            c.pruned = true;
            save_cycle(&state.db.lock().unwrap(), &c)?;
            n += 1;
        }
    }
    Ok(n)
}

// ---- The person's decisions ----

/// Applies a kept change: a tune change goes into your settings; a code
/// change's branch is merged into your checkout (which must be on the branch
/// it started from). Marks the item done.
pub fn apply_saved(state: &crate::AppState, id: &str) -> AppResult<Cycle> {
    let c = get_cycle(&state.db.lock().unwrap(), id)?;
    let Some(goal) = c.goal_id.clone() else {
        return apply(&state.db.lock().unwrap(), id);
    };
    if c.status != KEPT {
        return Err(AppError::Other(format!(
            "Only a kept change can be applied; this one is {}.",
            c.status
        )));
    }
    let g = crate::goal::merge(state, &goal)?;
    let conn = state.db.lock().unwrap();
    let mut c = c;
    c.status = APPLIED.into();
    c.result = format!("{} {}", c.result, g.reason.unwrap_or_default());
    save_cycle(&conn, &c)?;
    finish_item(&conn, &c)?;
    Ok(c)
}

/// Turns down a kept change; a code change's branch and worktree go.
pub fn discard_saved(state: &crate::AppState, id: &str) -> AppResult<Cycle> {
    let c = get_cycle(&state.db.lock().unwrap(), id)?;
    if let Some(goal) = &c.goal_id
        && c.status == KEPT
    {
        crate::goal::discard(state, goal)?;
        let mut c = c;
        c.pruned = true;
        c.status = DISCARDED.into();
        save_cycle(&state.db.lock().unwrap(), &c)?;
        return Ok(c);
    }
    discard(&state.db.lock().unwrap(), id)
}

fn finish_item(conn: &Connection, c: &Cycle) -> AppResult<()> {
    if let Some(item) = &c.item_id
        && let Ok(mut it) = backlog::get(conn, item)
    {
        it.state = backlog::DONE.into();
        it.note = Some(format!("Applied: {}", c.result));
        it.updated_at = now();
        backlog::save(conn, &it)?;
    }
    Ok(())
}

pub fn apply(conn: &Connection, id: &str) -> AppResult<Cycle> {
    let mut c = get_cycle(conn, id)?;
    if c.status != KEPT {
        return Err(AppError::Other(format!(
            "Only a kept change can be applied; this one is {}.",
            c.status
        )));
    }
    // Vetted again: only tune-lane settings are ever written.
    let vetted = vet_overlay(&c.settings);
    if vetted.len() != c.settings.len() {
        return Err(AppError::Other(
            "This change names settings the tune lane may not set.".into(),
        ));
    }
    for (k, v) in &vetted {
        crate::db::set_setting(conn, k, v)?;
    }
    c.status = APPLIED.into();
    save_cycle(conn, &c)?;
    finish_item(conn, &c)?;
    Ok(c)
}

/// Turns down a kept change. It counts as a try of its item.
pub fn discard(conn: &Connection, id: &str) -> AppResult<Cycle> {
    let mut c = get_cycle(conn, id)?;
    if c.status != KEPT {
        return Err(AppError::Other(format!(
            "Only a kept change can be discarded; this one is {}.",
            c.status
        )));
    }
    c.status = DISCARDED.into();
    save_cycle(conn, &c)?;
    Ok(c)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// A run holds the lock (here or in a terminal).
    pub active: bool,
    pub running: Option<Cycle>,
    pub stop_requested: bool,
    /// Kept changes waiting for the person.
    pub review: Vec<Cycle>,
    pub counts: BTreeMap<String, u32>,
    pub recent: Vec<Cycle>,
    pub paused: Option<String>,
}

pub fn status(state: &crate::AppState, project: &str) -> AppResult<Status> {
    let conn = state.db.lock().unwrap();
    let all = cycles(&conn, project)?;
    let charter = charter::get(&conn, project)?.and_then(|r| r.charter);
    let mut counts = BTreeMap::new();
    for c in &all {
        *counts.entry(c.status.clone()).or_default() += 1;
    }
    let active = run_active(&state.data_dir);
    Ok(Status {
        active,
        // A cycle left running by a run that died isn't running.
        running: all
            .iter()
            .find(|c| c.status == RUNNING)
            .filter(|_| active)
            .cloned(),
        stop_requested: stop_requested(&state.data_dir),
        review: all.iter().filter(|c| c.status == KEPT).cloned().collect(),
        counts,
        paused: charter.as_ref().and_then(|ch| pause_reason(&all, ch)),
        recent: all.into_iter().take(10).collect(),
    })
}

// ---- The logbook ----

pub const LOG_PAGE: &str = "pages/ratchet/log.md";

/// "5/8 → 7/8" per model, from a cycle's last fitness tier.
pub fn score_lines(c: &Cycle) -> Vec<String> {
    let Some(last) = c.fitness.as_array().and_then(|t| t.last()) else {
        return Vec::new();
    };
    let tier = last["tier"]["level"].as_u64().unwrap_or(0);
    let mut out = Vec::new();
    for m in last["comparison"]["models"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let model = m["model"].as_str().unwrap_or("");
        let short = model.split_once("::").map(|(_, n)| n).unwrap_or(model);
        let side = |k: &str| {
            format!(
                "{}/{}",
                m[k]["passed"].as_u64().unwrap_or(0),
                m[k]["runs"].as_u64().unwrap_or(0)
            )
        };
        let mut line = format!(
            "{short} {} → {} (tier {tier})",
            side("baseline"),
            side("candidate")
        );
        if let Some(h) = m.get("heldOut").filter(|h| !h.is_null()) {
            line.push_str(if h["ok"].as_bool().unwrap_or(true) {
                ". Held-out: no regression"
            } else {
                ". Held-out: worse"
            });
        }
        out.push(line);
    }
    out
}

fn status_word(status: &str) -> &str {
    match status {
        KEPT => "kept, waiting for you",
        APPLIED => "applied",
        DISCARDED => "discarded",
        REJECTED => "not kept",
        STOPPED => "stopped",
        FAILED => "failed",
        RUNNING => "running",
        other => other,
    }
}

/// One logbook entry in Markdown, as the plan's §9 shows it.
pub fn log_entry(c: &Cycle) -> String {
    let day = chrono::DateTime::parse_from_rfc3339(&c.started_at)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%a %b %-d, %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| c.started_at.clone());
    let mut out = format!(
        "### {day} · {}\n\n*{}* ({})\n",
        status_word(&c.status),
        c.item_title,
        c.lane
    );
    if !c.hypothesis.trim().is_empty() {
        out.push_str(&format!("\nHypothesis: {}\n", c.hypothesis.trim()));
    }
    if !c.changes.is_empty() {
        let changes: Vec<String> = c
            .changes
            .iter()
            .map(|(k, v)| format!("{k} = {v}"))
            .collect();
        out.push_str(&format!("\nChanged: {}.\n", changes.join(", ")));
    }
    if !c.files.is_empty() {
        let branch = c
            .branch
            .as_deref()
            .map(|b| format!(" Branch `{b}`."))
            .unwrap_or_default();
        out.push_str(&format!(
            "\nChanged {} file{}: {}.{branch}\n",
            c.files.len(),
            if c.files.len() == 1 { "" } else { "s" },
            c.files.join(", ")
        ));
    }
    let scores = score_lines(c);
    if !scores.is_empty() {
        out.push_str(&format!("\n{}.\n", scores.join(". ")));
    }
    if !c.result.trim().is_empty() {
        out.push_str(&format!("\n{}\n", c.result.trim()));
    }
    if c.seconds > 0 {
        out.push_str(&format!("\n{} min.\n", c.seconds.div_ceil(60)));
    }
    out
}

/// Rewrites the project's wiki logbook page (newest 50 cycles), when the
/// project has a wiki.
pub fn write_log(state: &crate::AppState, project: &str) -> AppResult<()> {
    let conn = state.db.lock().unwrap();
    if !crate::wiki::enabled(&conn, project)? {
        return Ok(());
    }
    let all = cycles(&conn, project)?;
    let dir = crate::wiki::dir(&state.data_dir, project)?;
    let mut text = String::from(
        "# Self-improvement logbook\n\n_Written by the app after every cycle. Editing it here changes nothing._\n",
    );
    for c in all.iter().take(50) {
        text.push('\n');
        text.push_str(&log_entry(c));
    }
    crate::wiki::write_page(
        &dir,
        LOG_PAGE,
        &text,
        "Self-improvement logbook",
        "",
        "replace",
    )
    .map_err(AppError::Other)?;
    Ok(())
}

/// Kept changes waiting in one project.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectReview {
    pub project_id: String,
    pub project_name: String,
    pub count: u32,
}

/// Across projects, for Home and the menu bar.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub active: bool,
    pub stop_requested: bool,
    /// The cycle running now, if any.
    pub running: Option<Cycle>,
    pub running_project: Option<String>,
    pub review: Vec<ProjectReview>,
    /// Cycles that finished in the last 24 hours, and how many were kept.
    pub recent: u32,
    pub recent_kept: u32,
    /// The project of the newest cycle, to open from Home.
    pub latest_project: Option<String>,
}

pub fn overview(conn: &Connection, data_dir: &Path) -> AppResult<Overview> {
    let all = all_cycles(conn, 500)?;
    if all.is_empty() {
        return Ok(Overview::default());
    }
    let names: BTreeMap<String, String> = crate::projects::list(conn)?
        .into_iter()
        .map(|p| (p.id, p.name))
        .collect();
    let name = |id: &str| names.get(id).cloned().unwrap_or_else(|| "A project".into());
    let active = run_active(data_dir);
    let running = all
        .iter()
        .find(|c| c.status == RUNNING)
        .filter(|_| active)
        .cloned();
    let mut review: Vec<ProjectReview> = Vec::new();
    for c in all.iter().filter(|c| c.status == KEPT) {
        match review.iter_mut().find(|r| r.project_id == c.project_id) {
            Some(r) => r.count += 1,
            None => review.push(ProjectReview {
                project_id: c.project_id.clone(),
                project_name: name(&c.project_id),
                count: 1,
            }),
        }
    }
    let day_ago = (chrono::Utc::now() - chrono::Duration::hours(24)).to_rfc3339();
    let recent: Vec<&Cycle> = all
        .iter()
        .filter(|c| {
            c.finished_at
                .as_deref()
                .is_some_and(|f| f >= day_ago.as_str())
        })
        .collect();
    Ok(Overview {
        active,
        stop_requested: stop_requested(data_dir),
        running_project: running.as_ref().map(|c| name(&c.project_id)),
        running,
        review,
        recent: recent.len() as u32,
        recent_kept: recent
            .iter()
            .filter(|c| matches!(c.status.as_str(), KEPT | APPLIED))
            .count() as u32,
        latest_project: all.first().map(|c| c.project_id.clone()),
    })
}

/// The menu bar's lines for self-improvement: (text, action id), where an
/// empty id is a label.
pub fn menu_lines(o: &Overview) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(c) = &o.running {
        let title: String = c.item_title.chars().take(40).collect();
        let what = if o.stop_requested {
            "Stopping…".to_string()
        } else {
            format!("Trying: {title}")
        };
        out.push((what, String::new()));
        if !o.stop_requested {
            out.push(("Stop Self-improvement".into(), "tray:ratchet:stop".into()));
        }
    }
    for r in o.review.iter().take(3) {
        let name: String = r.project_name.chars().take(32).collect();
        out.push((
            format!("{name}\t{} to review", r.count),
            format!("tray:ratchet:{}", r.project_id),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logbook_entries_lead_with_the_numbers() {
        let c = Cycle {
            item_title: "Strip code fences around tool calls".into(),
            lane: "fix".into(),
            status: KEPT.into(),
            started_at: "2026-12-18T02:10:00+00:00".into(),
            hypothesis: "Small models wrap calls in fences.".into(),
            files: vec!["src-tauri/src/prompt_tools.rs".into()],
            branch: Some("outrein/ratchet-strip-fences".into()),
            result: "qwen did better on 2 tasks and worse on 0 (p≈0.25)".into(),
            seconds: 2280,
            fitness: serde_json::json!([{
                "tier": {"level": 2},
                "comparison": {"models": [{
                    "model": "ollama::qwen3.5:9b",
                    "baseline": {"passed": 15, "runs": 24},
                    "candidate": {"passed": 21, "runs": 24},
                    "heldOut": {"ok": true}
                }]}
            }]),
            ..Cycle::default()
        };
        let e = log_entry(&c);
        assert!(e.contains("· kept, waiting for you"), "{e}");
        assert!(e.contains("*Strip code fences around tool calls* (fix)"));
        assert!(e.contains("qwen3.5:9b 15/24 → 21/24 (tier 2). Held-out: no regression."));
        assert!(e.contains(
            "Changed 1 file: src-tauri/src/prompt_tools.rs. Branch `outrein/ratchet-strip-fences`."
        ));
        assert!(e.contains("38 min."));
        assert!(score_lines(&Cycle::default()).is_empty());
    }

    #[test]
    fn the_overview_counts_reviews_and_the_last_day() {
        let conn = crate::db::open_in_memory().unwrap();
        let p = crate::projects::create(
            &conn,
            crate::projects::ProjectDraft {
                name: "Outrein".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let dir = std::env::temp_dir().join(format!("oh-ov-{}", uuid::Uuid::new_v4()));
        assert_eq!(overview(&conn, &dir).unwrap().recent, 0);
        let mut a = cyc("i1", KEPT);
        a.project_id = p.id.clone();
        a.started_at = now();
        a.finished_at = Some(now());
        save_cycle(&conn, &a).unwrap();
        let mut b = cyc("i2", REJECTED);
        b.project_id = p.id.clone();
        b.started_at = now();
        b.finished_at = Some(now());
        save_cycle(&conn, &b).unwrap();
        // Running in the table, but no run holds the lock: not running.
        let mut r = cyc("i3", RUNNING);
        r.project_id = p.id.clone();
        r.started_at = now();
        save_cycle(&conn, &r).unwrap();
        let o = overview(&conn, &dir).unwrap();
        assert!(!o.active);
        assert!(o.running.is_none());
        assert_eq!((o.recent, o.recent_kept), (2, 1));
        assert_eq!(o.review.len(), 1);
        assert_eq!(o.review[0].project_name, "Outrein");
        assert_eq!(
            menu_lines(&o),
            vec![(
                "Outrein\t1 to review".to_string(),
                format!("tray:ratchet:{}", p.id)
            )]
        );
        // With the lock held, the running cycle shows, with Stop.
        let _lock = run_lock(&dir).unwrap();
        assert!(run_active(&dir));
        let o = overview(&conn, &dir).unwrap();
        assert_eq!(
            o.running.as_ref().map(|c| c.id.as_str()),
            Some(r.id.as_str())
        );
        let lines = menu_lines(&o);
        assert_eq!(
            lines[1],
            (
                "Stop Self-improvement".to_string(),
                "tray:ratchet:stop".to_string()
            )
        );
        drop(_lock);
        assert!(!run_active(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn code_changes_may_not_touch_the_yardstick() {
        let charter = Charter {
            mission: "Be a better local agent".into(),
            off_limits: vec!["docs/**".into()],
            ..Charter::default()
        };
        let p = protected(&charter);
        assert!(p.contains(&"bench/**".to_string()));
        assert!(p.contains(&"docs/**".to_string()));
        let files = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            diff_hit(&files(&["src-tauri/src/agent.rs"]), &charter),
            None
        );
        assert_eq!(
            diff_hit(
                &files(&["src/App.tsx", "bench/tasks/01/check.mjs"]),
                &charter
            ),
            Some(("bench/tasks/01/check.mjs".into(), "bench/**".into()))
        );
        assert_eq!(
            diff_hit(&files(&["src-tauri/src/ratchet_backlog.rs"]), &charter).map(|h| h.1),
            Some("src-tauri/src/ratchet*.rs".into())
        );
        assert!(diff_hit(&files(&["docs/x.md"]), &charter).is_some());

        let mut it = item("repair:x", "repairs");
        it.lane = "fix".into();
        it.why = "12 repair steps in 14 days".into();
        let o = objective(&it, &charter);
        assert!(o.starts_with("Fix this bug."));
        assert!(o.contains("Evidence: 12 repair steps"));
        assert!(o.contains("The wider aim: Be a better local agent"));
        assert!(o.contains("bench/**"));
    }

    #[cfg(unix)]
    #[test]
    fn a_build_copies_the_binary_and_reports_failures() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("oh-build-{}", uuid::Uuid::new_v4()));
        let src = root.join("src");
        std::fs::create_dir_all(src.join("src-tauri")).unwrap();
        std::fs::write(src.join("src-tauri/Cargo.toml"), "[package]\n").unwrap();
        let fake = |name: &str, body: &str| {
            let p = root.join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p.to_string_lossy().to_string()
        };
        let ok = fake(
            "cargo-ok",
            "echo \"$@\"; mkdir -p \"$CARGO_TARGET_DIR/ratchet\"; echo bin > \"$CARGO_TARGET_DIR/ratchet/outrein\"",
        );
        let bad = fake("cargo-bad", "echo 'error[E0425]: nope'; exit 101");
        let never = || false;
        let target = root.join("target");

        let out = root.join("out");
        let bin = build_with(&ok, &src, &target, &out, &never).unwrap();
        assert_eq!(bin, out.join("outrein"));
        assert_eq!(std::fs::read_to_string(&bin).unwrap(), "bin\n");
        assert!(src.join("dist/index.html").is_file());
        let log = std::fs::read_to_string(out.join("build.log")).unwrap();
        assert!(log.contains("--profile ratchet --bin outrein"));

        let err = build_with(&bad, &src, &target, &root.join("out2"), &never)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("The build failed: error[E0425]: nope"),
            "{err}"
        );

        let slow = fake("cargo-slow", "sleep 30");
        let stop = || true;
        let err = build_with(&slow, &src, &target, &root.join("out3"), &stop)
            .unwrap_err()
            .to_string();
        assert_eq!(err, fitness::STOPPED);

        let none = build_with(&ok, &root.join("nowhere"), &target, &out, &never);
        assert!(none.is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn code_changes_start_from_main_when_there_is_one() {
        let Some(repo) = crate::git::tests::repo() else {
            return;
        };
        assert_eq!(base_ref(&repo), "main");
        let _ = std::process::Command::new("git")
            .args(["branch", "-m", "main", "trunk"])
            .current_dir(&repo)
            .output();
        assert_eq!(base_ref(&repo), "HEAD");
        let _ = std::fs::remove_dir_all(&repo);
    }

    fn item(dedupe: &str, source: &str) -> Item {
        Item {
            id: "i1".into(),
            project_id: "p1".into(),
            dedupe: dedupe.into(),
            title: "Stop it".into(),
            source: source.into(),
            lane: "tune".into(),
            state: backlog::APPROVED.into(),
            model: Some("ollama::m".into()),
            ..Item::default()
        }
    }

    fn cyc(item: &str, status: &str) -> Cycle {
        Cycle {
            id: uuid::Uuid::new_v4().to_string(),
            item_id: Some(item.into()),
            status: status.into(),
            ..Cycle::default()
        }
    }

    #[test]
    fn only_tune_settings_pass_and_values_are_cleaned() {
        assert!(tunable("temperature.ollama::qwen4").is_some());
        assert!(tunable("permission.run_shell").is_none());
        assert!(tunable("hooks").is_none());
        assert!(tunable("temperature.").is_none());
        let t = knob("temperature").unwrap();
        assert_eq!(clean_value(t, "0.333").unwrap(), "0.33");
        assert!(clean_value(t, "3").is_err());
        assert_eq!(clean_value(knob("think").unwrap(), "false").unwrap(), "off");
        assert_eq!(
            clean_value(knob("num_predict").unwrap(), "8192.4").unwrap(),
            "8192"
        );
        assert!(clean_value(knob("tool_mode").unwrap(), "magic").is_err());
        let mut raw = BTreeMap::new();
        raw.insert("temperature.m".to_string(), "0.5".to_string());
        raw.insert("permission.run_shell".to_string(), "allow".to_string());
        raw.insert("top_k.m".to_string(), "99999".to_string());
        let vetted = vet_overlay(&raw);
        assert_eq!(vetted.len(), 1);
        assert_eq!(vetted["temperature.m"], "0.5");
    }

    #[test]
    fn proposals_are_parsed_and_vetted() {
        let reply = "<think>hmm</think>```json\n{\"hypothesis\": \"Cooler sampling\", \"changes\": {\"temperature\": 0.2, \"think\": false}}\n```";
        let p = vet_proposal(parse_proposal(reply).unwrap()).unwrap();
        assert_eq!(p.changes["temperature"], "0.2");
        assert_eq!(p.changes["think"], "off");
        assert_eq!(p.fingerprint(), "temperature=0.2; think=off");
        let s = p.settings(&["ollama::a".into(), "ollama::b".into()]);
        assert_eq!(s.len(), 4);
        assert!(s.contains_key("think.ollama::b"));
        let bad = Proposal {
            changes: [("max_tool_steps".to_string(), "9".to_string())].into(),
            ..Proposal::default()
        };
        assert!(vet_proposal(bad).unwrap_err().contains("isn't a setting"));
        let many = Proposal {
            changes: KNOBS
                .iter()
                .take(4)
                .map(|k| (k.name.to_string(), "1".to_string()))
                .collect(),
            ..Proposal::default()
        };
        assert!(vet_proposal(many).is_err());
    }

    #[test]
    fn rules_cover_each_repair_and_skip_what_is_already_set() {
        let mut current = BTreeMap::new();
        let p = rule_proposals(
            &item("repairs:ollama::m:invalid_json", "repairs"),
            "ollama::m",
            &current,
        );
        assert_eq!(p[0].changes["tool_mode"], "prompt");
        current.insert("tool_mode.ollama::m".to_string(), "prompt".to_string());
        let p = rule_proposals(
            &item("repairs:ollama::m:invalid_json", "repairs"),
            "ollama::m",
            &current,
        );
        assert_eq!(p[0].changes["tool_mode"], "native");
        current.insert("num_predict.ollama::m".to_string(), "6000".to_string());
        let p = rule_proposals(
            &item("repairs:ollama::m:truncation", "repairs"),
            "ollama::m",
            &current,
        );
        assert_eq!(p[0].changes["num_predict"], "12000");
        let p = rule_proposals(&item("person:1", "person"), "ollama::m", &BTreeMap::new());
        assert!(!p.is_empty());
        current.insert("temperature.ollama::m".to_string(), "0.3".to_string());
        let p = rule_proposals(&item("person:1", "person"), "ollama::m", &current);
        assert!(
            p.iter()
                .all(|p| p.changes.get("temperature").map(String::as_str) != Some("0.3"))
        );
    }

    #[test]
    fn pick_skips_other_lanes_waiting_items_and_parks_twice_failed() {
        let mut a = item("a", "person");
        a.id = "a".into();
        a.lane = "fix".into();
        let mut b = item("b", "person");
        b.id = "b".into();
        let mut c = item("c", "person");
        c.id = "c".into();
        let mut d = item("d", "person");
        d.id = "d".into();
        let all = vec![cyc("b", KEPT), cyc("c", REJECTED), cyc("c", DISCARDED)];
        let (next, park) = pick(&[a, b, c, d], &all, &["tune"]);
        assert_eq!(next.unwrap().id, "d");
        assert_eq!(park.len(), 1);
        assert_eq!(park[0].id, "c");
    }

    #[test]
    fn pauses_on_review_cap_and_reject_streak() {
        let charter = Charter::default();
        let kept: Vec<Cycle> = (0..5).map(|_| cyc("x", KEPT)).collect();
        assert!(
            pause_reason(&kept, &charter)
                .unwrap()
                .contains("waiting for your review")
        );
        let mut rejected: Vec<Cycle> = (0..5).map(|_| cyc("x", REJECTED)).collect();
        assert!(
            pause_reason(&rejected, &charter)
                .unwrap()
                .contains("rejected")
        );
        // A newer applied change breaks the streak.
        rejected.insert(0, cyc("x", APPLIED));
        assert!(pause_reason(&rejected, &charter).is_none());
    }

    #[test]
    fn apply_writes_only_tune_settings_and_finishes_the_item() {
        let conn = crate::db::open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO projects (id, name, instructions, files, created_at, updated_at) VALUES ('p1', 'P', '', '[]', 'x', 'x')",
            [],
        )
        .unwrap();
        let it = backlog::add(
            &conn,
            "p1",
            None,
            backlog::Input {
                title: "Cooler".into(),
                ..backlog::Input::default()
            },
        )
        .unwrap();
        let mut c = cyc(&it.id, KEPT);
        c.project_id = "p1".into();
        c.started_at = now();
        c.settings = [("temperature.ollama::m".to_string(), "0.2".to_string())].into();
        save_cycle(&conn, &c).unwrap();
        let done = apply(&conn, &c.id).unwrap();
        assert_eq!(done.status, APPLIED);
        assert_eq!(
            crate::db::get_setting(&conn, "temperature.ollama::m")
                .unwrap()
                .as_deref(),
            Some("0.2")
        );
        assert_eq!(backlog::get(&conn, &it.id).unwrap().state, backlog::DONE);
        assert!(apply(&conn, &c.id).is_err());

        let mut sneaky = cyc(&it.id, KEPT);
        sneaky.project_id = "p1".into();
        sneaky.started_at = now();
        sneaky.settings = [("permission.run_shell".to_string(), "allow".to_string())].into();
        save_cycle(&conn, &sneaky).unwrap();
        assert!(apply(&conn, &sneaky.id).is_err());
        assert!(
            crate::db::get_setting(&conn, "permission.run_shell")
                .unwrap()
                .is_none()
        );
        assert_eq!(discard(&conn, &sneaky.id).unwrap().status, DISCARDED);
    }

    /// A whole run against a stand-in bench: the candidate passes only when
    /// its overlay sets temperature, which the rules propose first for a
    /// person's item. Skipped when node isn't installed.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_run_keeps_a_better_setting_and_waits_for_review() {
        if std::process::Command::new("node")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let dir = std::env::temp_dir().join(format!("ratchet-e2e-{}", uuid::Uuid::new_v4()));
        let bench = dir.join("checkout").join("bench");
        std::fs::create_dir_all(bench.join("tasks/01-a")).unwrap();
        std::fs::write(bench.join("tasks/01-a/task.json"), "{}").unwrap();
        std::fs::write(
            bench.join("run.mjs"),
            r#"
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
const a = process.argv.slice(2);
const get = (f) => a[a.indexOf(f) + 1];
const out = get("--out"), k = Number(get("--repeat"));
const o = process.env.OUTREIN_SETTINGS_OVERLAY;
const good = o ? readFileSync(o, "utf8").includes("temperature") : false;
const tasks = ["01","02","03","04","05","06","07","08","09","10","11","12","13","14","15","16","17","18","19","20"];
const only = a.flatMap((x, i) => (x === "-t" ? [a[i + 1]] : []));
const results = [];
for (const t of only.length ? only : tasks)
  for (let i = 0; i < k; i++)
    results.push({ task: t, model: get("-m"), pass: good || t === "01", seconds: 5 });
mkdirSync(out, { recursive: true });
writeFileSync(out + "/results.json", JSON.stringify({ results }));
"#,
        )
        .unwrap();
        let bin = dir.join("outrein-bin");
        std::fs::write(&bin, "bin").unwrap();
        let state = crate::AppState::open(dir.join("data")).unwrap();
        {
            let conn = state.db.lock().unwrap();
            conn.execute(
                "INSERT INTO projects (id, name, instructions, files, created_at, updated_at, workspace) VALUES ('p1', 'P', '', '[]', 'x', 'x', ?1)",
                params![dir.join("checkout").to_string_lossy()],
            )
            .unwrap();
            let mut r = charter::start("p1", "Better", None);
            let mut ch = Charter {
                lanes: vec!["tune".into()],
                ..Charter::default()
            };
            ch.budget.models = vec!["nobackend::m".into()];
            r.charter = Some(ch);
            r.version = 1;
            r.state = charter::APPROVED.into();
            r.approved_version = Some(1);
            charter::save(&conn, &r).unwrap();
            let it = backlog::add(
                &conn,
                "p1",
                None,
                backlog::Input {
                    title: "Make runs steadier".into(),
                    ..backlog::Input::default()
                },
            )
            .unwrap();
            backlog::act(&conn, &it.id, "approve", None, None).unwrap();
        }
        let opts = RunOptions {
            max_cycles: 2,
            repeat: 2,
            bin: Some(bin),
            ..RunOptions::default()
        };
        let report = run(&state, "p1", opts).await.unwrap();
        assert_eq!(report.cycles.len(), 1, "{report:?}");
        let c = &report.cycles[0];
        assert_eq!(c.status, KEPT, "{}", c.result);
        assert_eq!(c.proposed_by, "rules");
        assert_eq!(c.settings["temperature.nobackend::m"], "0.3");
        assert!(
            report.ended.contains("Nothing approved"),
            "{}",
            report.ended
        );
        let s = status(&state, "p1").unwrap();
        assert_eq!(s.review.len(), 1);
        assert!(s.running.is_none());

        // One run at a time.
        let held = run_lock(&state.data_dir).unwrap();
        assert!(
            run_lock(&state.data_dir)
                .unwrap_err()
                .to_string()
                .contains("already going")
        );
        drop(held);
        assert!(run_lock(&state.data_dir).is_ok());

        // A stop file before the next run's cycle ends it at once.
        request_stop(&state.data_dir).unwrap();
        assert!(stop_requested(&state.data_dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
