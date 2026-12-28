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
use crate::ratchet_log::{self, CycleLog};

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
    /// Your own project: the draft pull request a kept change opened.
    pub pr_url: Option<String>,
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

const CUT_OFF: &str = "The run ended before this cycle finished.";

/// Cycles left `running` by a run that died are marked stopped.
pub fn settle_stale(conn: &Connection, project: &str) -> AppResult<usize> {
    let mut n = 0;
    for mut c in cycles(conn, project)?
        .into_iter()
        .filter(|c| c.status == RUNNING)
    {
        c.status = STOPPED.into();
        c.result = CUT_OFF.into();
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

/// Holds `run.lock` while a run goes on.
///
/// The lock belongs to the open file, which a child process started by any
/// thread shares until it has finished launching. Closing our copy alone would
/// leave the lock held for that long, so it is given up outright.
#[derive(Debug)]
struct RunLock(std::fs::File);

impl Drop for RunLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn run_lock(data_dir: &Path) -> AppResult<RunLock> {
    let dir = data_dir.join("ratchet");
    std::fs::create_dir_all(&dir)?;
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("run.lock"))?;
    match f.try_lock() {
        Ok(()) => Ok(RunLock(f)),
        Err(std::fs::TryLockError::WouldBlock) => Err(AppError::Other(
            "A Ratchet run is already going. `outrein ratchet stop` ends it.".into(),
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
    match f.try_lock() {
        Ok(()) => {
            drop(RunLock(f));
            false
        }
        Err(e) => matches!(e, std::fs::TryLockError::WouldBlock),
    }
}

fn run_project_file(data_dir: &Path) -> PathBuf {
    data_dir.join("ratchet").join("run.project")
}

/// The project the run going on now belongs to, also between its cycles.
pub fn run_project(data_dir: &Path) -> Option<String> {
    if !run_active(data_dir) {
        return None;
    }
    let id = std::fs::read_to_string(run_project_file(data_dir)).ok()?;
    Some(id.trim().to_string()).filter(|id| !id.is_empty())
}

/// Every run's cycle still marked running is over, except the newest one of
/// the project that is running now. Those read as stopped.
pub fn settle_view(all: &mut [Cycle], data_dir: &Path) {
    let active = run_active(data_dir);
    let project = run_project(data_dir);
    let mut live = active;
    for c in all.iter_mut().filter(|c| c.status == RUNNING) {
        if live && project.as_ref().is_none_or(|p| *p == c.project_id) {
            live = false;
            continue;
        }
        c.status = STOPPED.into();
        c.result = CUT_OFF.into();
    }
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
    let own_project = charter.target == crate::ratchet_project::TARGET_PROJECT;
    let p = crate::projects::get(&state.db.lock().unwrap(), project)?
        .ok_or_else(|| AppError::Other("That project no longer exists.".into()))?;
    // The project's own bench if it has one (an Outrein checkout), else
    // the one bundled with the app: the tune lane works in any project.
    // Your own project's code is judged by its commands, not the bench.
    let bench_root = opts
        .bench
        .clone()
        .or(p.workspace.clone().map(PathBuf::from));
    let held_out = held_out_dir(&state.data_dir);
    let bench = if own_project && !charter.lanes.iter().any(|l| l == "tune") {
        None
    } else {
        Some(fitness::Bench::find(bench_root.as_deref(), held_out)?)
    };
    let bin = match opts.bin.clone() {
        Some(b) => b,
        None => std::env::current_exe()?,
    };
    // One run at a time. The lock goes when the process does, so a run
    // that died leaves nothing to clean up.
    let _lock = run_lock(&state.data_dir)?;
    let _ = std::fs::write(run_project_file(&state.data_dir), project);
    // A fresh run: an old STOP file would end it at once.
    let _ = std::fs::remove_file(stop_file(&state.data_dir));
    settle_stale(&state.db.lock().unwrap(), project)?;
    ratchet_log::prune(&state.data_dir);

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
    let git_root = p
        .workspace
        .as_deref()
        .and_then(|f| crate::git::info(Path::new(f)).root);
    let repo = !own_project
        && git_root
            .as_deref()
            .is_some_and(|r| Path::new(r).join("src-tauri").join("Cargo.toml").is_file());
    let mut lanes: Vec<&str> = Vec::new();
    if bench.is_some() {
        lanes.push("tune");
    }
    if own_project {
        if git_root.is_none() {
            return Err(AppError::Other(
                "The project's folder isn't a git repository, so there's nowhere to branch from. Run `git init` and commit first.".into(),
            ));
        }
        if worker.is_none() {
            return Err(AppError::Other(
                "Runs on your project need a model to do the work: add one to the charter's budget.".into(),
            ));
        }
        lanes.extend(["fix", "tidy", "tests", "perf"]);
    }
    if repo && worker.is_some() {
        // Bench drafts need only a model: nothing is built or measured.
        // They land in a checkout's bench/tasks, so only there.
        lanes.push("bench");
    }
    if repo && worker.is_some() {
        lanes.extend(["fix", "tool"]);
    }
    if repo || own_project {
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
        let c = if own_project && item.lane != "tune" {
            let w = worker.as_deref().unwrap_or_default();
            project_cycle(state, &charter, &p, w, &item).await?
        } else if item.lane == "bench" {
            let w = worker.as_deref().unwrap_or_default();
            bench_cycle(state, w, &item).await?
        } else if item.lane == "tune" {
            let Some(bench) = bench.as_ref() else {
                report.ended = "The tune lane needs the bench.".into();
                break;
            };
            cycle(
                state,
                &charter,
                bench,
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
            let Some(bench) = bench.as_ref() else {
                report.ended = "Code lanes need the bench.".into();
                break;
            };
            code_cycle(state, &charter, bench, &p, w, &item, &opts).await?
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

/// The last line of a cycle's log: how it ended, and why.
fn closing(c: &Cycle) -> String {
    let word = status_word(&c.status);
    let mut out: String = word.chars().take(1).flat_map(char::to_uppercase).collect();
    out.extend(word.chars().skip(1));
    if c.result.is_empty() {
        out
    } else {
        format!("{out}. {}", c.result)
    }
}

/// Why these models can't be measured by a run nobody is watching.
fn off_limits(state: &crate::AppState, models: &[String]) -> Option<String> {
    let refused = models.iter().find_map(|m| state.check_place(m).err())?;
    Some(refused.to_string())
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
    let log = CycleLog::open(&state.data_dir, &c.id);
    let finish = |c: &mut Cycle, status: &str, result: String| -> AppResult<()> {
        c.status = status.into();
        c.result = result;
        c.finished_at = Some(now());
        c.seconds = started.elapsed().as_secs();
        log.note(&closing(c));
        save_cycle(&state.db.lock().unwrap(), c)
    };
    save_cycle(&state.db.lock().unwrap(), &c)?;
    if let Some(why) = off_limits(state, &models) {
        finish(&mut c, FAILED, why)?;
        return Ok(c);
    }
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
    log.stage("Choosing a change to try");
    if let Some(w) = worker {
        let name = crate::backend::split_key(w).1;
        log.start("propose", &format!("Asking {name} for a settings change"));
    }
    let proposed = propose(state, worker, item, &models, &current, &tried).await;
    log.end("propose", None, "");
    let Some(proposal) = proposed else {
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
    if c.proposed_by == "rules" && worker.is_some() {
        log.note(
            "The model had no new idea that could be used, so a built-in rule proposes this one.",
        );
    }
    log.note(&c.hypothesis);
    for (k, v) in &c.changes {
        log.note(&format!("Trying {} → {v}", k.replace('_', " ")));
    }

    let mut candidate = current.clone();
    candidate.extend(c.settings.clone());
    let dir = state.data_dir.join("ratchet").join("overlays");
    let base_file = write_overlay(&dir, &format!("{}-baseline.json", c.id), &current)?;
    let cand_file = write_overlay(&dir, &format!("{}-candidate.json", c.id), &candidate)?;
    let builds = model_builds(state, &models).await;
    let (top, tiers) = tiers_for(bench, opts);
    let titles = ratchet_log::task_titles(&bench.dir);
    let progress = |p: fitness::Progress<'_>| log.bench(top, &titles, p);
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
        progress: Some(&progress),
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
    let log = CycleLog::open(&state.data_dir, &c.id);
    let finish = |c: &mut Cycle, status: &str, result: String| -> AppResult<()> {
        c.status = status.into();
        c.result = result;
        c.finished_at = Some(now());
        c.seconds = started.elapsed().as_secs();
        log.note(&closing(c));
        save_cycle(&state.db.lock().unwrap(), c)
    };
    save_cycle(&state.db.lock().unwrap(), &c)?;
    if let Some(why) = off_limits(state, &models) {
        finish(&mut c, FAILED, why)?;
        return Ok(c);
    }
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
        // A cycle measures and judges the change itself.
        self_review: false,
        allow_ask: false,
        worktree: true,
        folder: None,
        protected: protected(charter),
        keep_passing: false,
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
    let ran = Box::pin(crate::goal::run(
        state,
        &g.id,
        crate::goal::RunOptions {
            model: worker.to_string(),
            plan_by_person: false,
            more_turns: None,
        },
        log.goal(),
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
        log.stage("Building both versions of the app");
        log.start("build-now", "Building what you have now");
        let base_bin = baseline_build(&state.data_dir, &repo, &base_sha, &stop);
        log.end("build-now", Some(base_bin.is_ok()), "");
        let base_bin = base_bin?;
        log.start("build-change", "Building the change");
        let cand_bin = build(&tree, &target_dir(&state.data_dir), &out, &stop);
        log.end("build-change", Some(cand_bin.is_ok()), "");
        Ok::<_, AppError>((base_bin, cand_bin?))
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
    let titles = ratchet_log::task_titles(&bench.dir);
    let progress = |p: fitness::Progress<'_>| log.bench(top, &titles, p);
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
        progress: Some(&progress),
    };
    let outcome = tokio::task::block_in_place(|| fitness::run_tiers(&state.db, &req));
    let _ = overlay.map(std::fs::remove_file);
    // The candidate binary is only for measuring; the branch is what's kept.
    let _ = std::fs::remove_dir_all(&out);
    settle(&mut c, outcome, top, &finish)?;
    Ok(c)
}

/// The command a tests or perf item is judged by: its target, which must be
/// one of the charter's commands, read a number, and not be held out.
pub fn target_command<'a>(
    item: &Item,
    charter: &'a Charter,
) -> Result<&'a charter::ProjectCommand, String> {
    let id = item
        .target
        .as_deref()
        .and_then(|t| t.strip_prefix(crate::ratchet_project::CMD_PREFIX))
        .ok_or("Pick the command whose number it should move.")?;
    let k = charter
        .commands
        .iter()
        .find(|k| k.id == id)
        .ok_or_else(|| format!("The charter has no command \"{id}\"."))?;
    if k.hidden {
        return Err(format!(
            "{} is held out, so the worker can't be told to move it.",
            k.name
        ));
    }
    if k.pattern.trim().is_empty() {
        return Err(format!(
            "{} doesn't read a number, so there's nothing to move. Give it a pattern.",
            k.name
        ));
    }
    Ok(k)
}

/// What the Goal is asked to do for an item in your own project. `now` is
/// the target's latest reading, for the tests and perf lanes.
pub fn project_objective(item: &Item, charter: &Charter, now: Option<f64>) -> String {
    let target = target_command(item, charter).ok();
    let reading = |k: &charter::ProjectCommand| match now {
        Some(v) => format!("{} reads {} now", k.name, v),
        None => k.name.clone(),
    };
    let lane = match (item.lane.as_str(), target) {
        ("tidy", _) => {
            "Fix what this check reports, in the code itself. Don't silence it: no disable comments, no ignores, no changes to its config.".to_string()
        }
        ("tests", Some(k)) => format!(
            "Add tests for code that has none. Only add new test files: don't change the code under test or any existing test. {} (`{}`), and it must go up, with every test passing.",
            reading(k),
            k.run
        ),
        ("perf", Some(k)) => format!(
            "Make this number {}: {} (`{}`). It is measured several times, so the change must be clear, not noise. Keep behaviour the same and every check passing.",
            if k.better == "lower" { "lower" } else { "higher" },
            reading(k),
            k.run
        ),
        _ => {
            "Fix this. If a test can show the problem, add a new test file for it first, then make the smallest change that fixes it.".to_string()
        }
    };
    let mut out = format!("{lane}\n\n{}", item.title);
    if !item.why.trim().is_empty() {
        out.push_str(&format!("\n\nEvidence: {}", item.why.trim()));
    }
    if !charter.mission.trim().is_empty() {
        out.push_str(&format!("\n\nThe wider aim: {}", charter.mission.trim()));
    }
    out.push_str(
        "\n\nKeep it to one small change. Never edit or delete existing tests (you may add new ones), and leave CI, lockfiles, package.json and tool config alone. Don't refactor or restyle anything else.",
    );
    out
}

/// One cycle in your own project: a Goal makes the change on its own
/// branch, then the charter's commands run on the change and on its base,
/// and [`crate::ratchet_project::judge`] decides. A kept change waits for
/// review, as a draft pull request when the charter says so.
async fn project_cycle(
    state: &crate::AppState,
    charter: &Charter,
    project: &crate::projects::Project,
    worker: &str,
    item: &Item,
) -> AppResult<Cycle> {
    use crate::ratchet_project as rp;
    let started = std::time::Instant::now();
    let mut c = Cycle {
        id: uuid::Uuid::new_v4().to_string(),
        project_id: item.project_id.clone(),
        item_id: Some(item.id.clone()),
        item_title: item.title.clone(),
        lane: item.lane.clone(),
        status: RUNNING.into(),
        models: vec![worker.to_string()],
        proposed_by: "goal".into(),
        hypothesis: item.why.clone(),
        started_at: now(),
        ..Cycle::default()
    };
    let log = CycleLog::open(&state.data_dir, &c.id);
    let finish = |c: &mut Cycle, status: &str, result: String| -> AppResult<()> {
        c.status = status.into();
        c.result = result;
        c.finished_at = Some(now());
        c.seconds = started.elapsed().as_secs();
        log.note(&closing(c));
        save_cycle(&state.db.lock().unwrap(), c)
    };
    save_cycle(&state.db.lock().unwrap(), &c)?;
    let Some(folder) = project.workspace.clone() else {
        finish(&mut c, FAILED, "The project has no folder.".into())?;
        return Ok(c);
    };
    let repo = crate::git::info(Path::new(&folder))
        .root
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(&folder));
    let base = base_ref(&repo);
    let base_name = if base == "HEAD" {
        crate::git::info(&repo)
            .branch
            .unwrap_or_else(|| "main".into())
    } else {
        base.to_string()
    };
    let base_sha_now = crate::git::rev_parse(&repo, base).unwrap_or_default();
    let protected = rp::protected_paths(&repo, charter, &base_sha_now);
    let targeted = charter::TARGETED_LANES.contains(&item.lane.as_str());
    let target = if targeted {
        match target_command(item, charter) {
            Ok(k) => Some(k.clone()),
            Err(why) => {
                finish(&mut c, FAILED, why)?;
                return Ok(c);
            }
        }
    } else {
        None
    };
    let now_reading = target.as_ref().and_then(|k| {
        rp::last(&state.data_dir, &project.id)
            .and_then(|m| m.results.into_iter().find(|r| r.id == k.id))
            .and_then(|r| r.value)
    });
    // Tests and perf: the target command is the finish line when the item
    // has no check of its own, and it passes already: it must keep passing.
    let check = match &target {
        Some(k) if item.check.trim().is_empty() => k.run.clone(),
        _ => item.check.clone(),
    };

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
        objective: project_objective(item, charter, now_reading),
        check_command: check,
        setup_command: Some(charter.setup.clone()).filter(|s| !s.trim().is_empty()),
        max_turns: GOAL_TURNS,
        max_minutes: GOAL_MINUTES,
        max_tokens: None,
        stuck_turns: 3,
        check_timeout_secs: 30 * 60,
        plan_first: true,
        // A cycle measures and judges the change itself.
        self_review: false,
        allow_ask: false,
        worktree: true,
        folder: None,
        protected: protected.clone(),
        keep_passing: targeted,
    };
    let name = format!("ratchet {}", crate::goal::short_title(&item.title));
    let g = match crate::goal::create_named(state, &goal.id, spec, &name, Some(base)) {
        Ok(g) => g,
        Err(e) => {
            finish(&mut c, FAILED, format!("Could not start the Goal: {e}"))?;
            return Ok(c);
        }
    };
    rp::copy_env(&repo, Path::new(&g.workspace));
    c.goal_id = Some(g.id.clone());
    c.branch = g.branch.clone();
    c.base_sha = g.base_sha.clone();
    save_cycle(&state.db.lock().unwrap(), &c)?;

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
    let ran = Box::pin(crate::goal::run(
        state,
        &g.id,
        crate::goal::RunOptions {
            model: worker.to_string(),
            plan_by_person: false,
            more_turns: None,
        },
        log.goal(),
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

    // 2. The diff: something changed, nothing protected, nothing silenced.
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
    if let Some((file, pattern)) = c.files.iter().find_map(|f| {
        protected
            .iter()
            .find(|p| backlog::path_matches(p, f))
            .map(|p| (f.clone(), p.clone()))
    }) {
        let why = if file == pattern && rp::is_test_path(&file) {
            format!("It changed {file}, an existing test. Not measured.")
        } else {
            format!("It changed {file}, which is off limits ({pattern}). Not measured.")
        };
        finish(&mut c, REJECTED, why)?;
        return Ok(c);
    }
    if item.lane == "tests"
        && let Some(f) = c.files.iter().find(|f| !rp::is_test_path(f)).cloned()
    {
        finish(
            &mut c,
            REJECTED,
            format!(
                "It changed {f}, which isn't a test. The tests lane only adds tests. Not measured."
            ),
        )?;
        return Ok(c);
    }
    let silenced = rp::suppressions(&repo, &base_sha, &branch);
    if !silenced.is_empty() {
        finish(
            &mut c,
            REJECTED,
            format!(
                "It silenced a check instead of fixing it ({}). Not measured.",
                silenced.into_iter().take(2).collect::<Vec<_>>().join("; ")
            ),
        )?;
        return Ok(c);
    }
    save_cycle(&state.db.lock().unwrap(), &c)?;

    // 3. Measure both sides with the charter's commands.
    let data_dir = state.data_dir.clone();
    let stop = move || stop_requested(&data_dir);
    let project_id = project.id.clone();
    let measured = tokio::task::block_in_place(|| {
        log.stage(&format!("Measuring {base_name}, to compare with"));
        let before = rp::baseline_for(
            &state.data_dir,
            &project_id,
            &repo,
            charter,
            &base_sha,
            &stop,
            &|k, r| log.command("now", &k.name, &k.run, r),
        )?;
        log.stage("Measuring the change");
        let after = rp::measure_tree(
            &project_id,
            Path::new(&g.workspace),
            &branch,
            charter,
            &stop,
            &|k, r| log.command("change", &k.name, &k.run, r),
        )?;
        Ok::<_, AppError>((before, after))
    });
    let (before, after) = match measured {
        Ok(m) => m,
        Err(e) if e.to_string() == rp::STOPPED => {
            finish(&mut c, STOPPED, "Stopped while measuring.".into())?;
            return Ok(c);
        }
        Err(e) => {
            finish(&mut c, FAILED, e.to_string())?;
            return Ok(c);
        }
    };
    if before.setup.as_ref().is_some_and(|s| !s.passed) {
        finish(
            &mut c,
            FAILED,
            "Setup failed on main, so nothing could be compared.".into(),
        )?;
        return Ok(c);
    }
    let j = rp::judge(
        charter,
        &before,
        &after,
        !targeted && !item.check.trim().is_empty(),
        item.target.as_deref().filter(|_| targeted),
    );
    c.fitness = serde_json::json!({ "kind": "commands", "deltas": j.deltas });
    if !j.keep {
        finish(&mut c, REJECTED, j.text)?;
        return Ok(c);
    }

    // 4. A draft pull request, when the charter asks for one.
    let mut text = j.text.clone();
    if charter.review.mode == "draftPr" {
        let lines: Vec<String> = j.deltas.iter().map(|d| format!("- {}", d.text)).collect();
        let body = format!(
            "{}\n\n{}\n\n**Measured:**\n{}\n\n_Made by Outrein's Ratchet on its own branch, measured against `{}` with the project's commands. Review it like any other change._",
            item.title,
            if item.why.trim().is_empty() {
                String::new()
            } else {
                format!("Why: {}", item.why.trim())
            },
            lines.join("\n"),
            base_name
        );
        let title = format!("Ratchet: {}", item.title);
        let pushed =
            tokio::task::block_in_place(|| rp::draft_pr(&repo, &branch, &base_name, &title, &body));
        match pushed {
            Ok(url) => c.pr_url = Some(url),
            Err(e) => text.push_str(&format!(
                " The draft pull request wasn't opened ({e}); the branch is local."
            )),
        }
    }
    finish(&mut c, KEPT, text)?;
    Ok(c)
}

// ---- Ideas from the worker model (tests and perf lanes) ----

/// One idea the worker model suggests for your project.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Idea {
    pub lane: String,
    pub title: String,
    pub why: String,
    pub target: String,
}

fn ideas_schema() -> Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "ideas": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "lane": {"type": "string"},
                        "title": {"type": "string"},
                        "why": {"type": "string"},
                        "target": {"type": "string"}
                    },
                    "required": ["lane", "title", "why", "target"]
                }
            }
        },
        "required": ["ideas"]
    })
}

/// What the worker sees: the mission, the commands it may move (held-out
/// ones left out) with their latest readings, and the files, marked where
/// they are tests.
pub fn ideas_prompt(
    charter: &Charter,
    readings: &BTreeMap<String, f64>,
    files: &[String],
) -> String {
    let lanes: Vec<&str> = charter::TARGETED_LANES
        .iter()
        .copied()
        .filter(|l| charter.lanes.iter().any(|x| x == l))
        .collect();
    let mut out = format!(
        "You suggest work for a loop that improves a software project one small change at a time. Lanes you may use: {}.\n- tests: add tests for code that has none. Its target is the test command's count, which must go up.\n- perf: make a measured number better (size, time). Its target is that number's command.\n\nMission: {}\n\nCommands that read a number (target them as cmd:<id>):\n",
        lanes.join(", "),
        if charter.mission.trim().is_empty() {
            "(none given)"
        } else {
            charter.mission.trim()
        }
    );
    for k in charter
        .commands
        .iter()
        .filter(|k| !k.hidden && !k.pattern.trim().is_empty())
    {
        let now = readings
            .get(&k.id)
            .map(|v| format!(", now {v}"))
            .unwrap_or_default();
        out.push_str(&format!(
            "- cmd:{} ({}): `{}`, {} is better{now}\n",
            k.id, k.name, k.run, k.better
        ));
    }
    if !charter.non_goals.is_empty() {
        out.push_str(&format!("\nNever: {}\n", charter.non_goals.join("; ")));
    }
    out.push_str("\nFiles (tests marked [test]):\n");
    for f in files.iter().take(400) {
        if crate::ratchet_project::is_test_path(f) {
            out.push_str(&format!("- {f} [test]\n"));
        } else {
            out.push_str(&format!("- {f}\n"));
        }
    }
    out.push_str(
        "\nSuggest up to 5 ideas, each one small change. Name real files from the list in the title (\"Add tests for src/lib/zeta.ts\"). Prefer code that has no test next to it. Answer with JSON only: {\"ideas\": [{\"lane\": \"tests\", \"title\": \"...\", \"why\": \"...\", \"target\": \"cmd:tests\"}]}",
    );
    out
}

/// The model's ideas that fit the charter, as backlog candidates.
pub fn vet_ideas(reply: &str, charter: &Charter) -> Vec<backlog::Candidate> {
    let Some(v) = crate::llmjson::extract(reply, &["ideas"]) else {
        return Vec::new();
    };
    let list: Vec<Idea> = crate::llmjson::field(&v, "ideas", &["items", "suggestions"])
        .and_then(|x| serde_json::from_value(x.clone()).ok())
        .unwrap_or_default();
    let mut out: Vec<backlog::Candidate> = Vec::new();
    for idea in list.into_iter().take(5) {
        let lane = idea.lane.trim().to_lowercase();
        let title: String = idea.title.trim().chars().take(120).collect();
        if title.is_empty()
            || !charter::TARGETED_LANES.contains(&lane.as_str())
            || !charter.lanes.iter().any(|l| l == &lane)
        {
            continue;
        }
        let target = idea.target.trim().to_string();
        let probe = Item {
            lane: lane.clone(),
            target: Some(target.clone()),
            ..Item::default()
        };
        if target_command(&probe, charter).is_err() {
            continue;
        }
        let slug: String = title
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        let dedupe = format!("model:{lane}:{slug}");
        if out.iter().any(|c| c.dedupe == dedupe) {
            continue;
        }
        out.push(backlog::Candidate {
            dedupe,
            title,
            lane,
            why: idea.why.trim().chars().take(400).collect(),
            check: String::new(),
            target: Some(target),
            source: "model".into(),
            model: None,
            evidence: 1,
            change: None,
        });
    }
    out
}

/// Suggest Ideas: the worker model reads the project and proposes tests
/// and perf items. They arrive proposed; you approve each before it runs.
pub async fn suggest_ideas(state: &crate::AppState, project: &str) -> AppResult<backlog::Backlog> {
    let (charter, folder, fallback) = {
        let conn = state.db.lock().unwrap();
        let c = crate::charter::get(&conn, project)?
            .and_then(|r| r.charter)
            .ok_or_else(|| AppError::Other("Write the charter first.".into()))?;
        let p = crate::projects::get(&conn, project)?
            .ok_or_else(|| AppError::Other("That project no longer exists.".into()))?;
        (c, p.workspace, p.model)
    };
    if charter.target != crate::ratchet_project::TARGET_PROJECT {
        return Err(AppError::Other(
            "Ideas from the model are for your own project's tests and perf lanes.".into(),
        ));
    }
    if !charter
        .lanes
        .iter()
        .any(|l| charter::TARGETED_LANES.contains(&l.as_str()))
    {
        return Err(AppError::Other(
            "Turn on the tests or perf lane in the charter first.".into(),
        ));
    }
    let worker = charter
        .budget
        .models
        .first()
        .cloned()
        .or(fallback)
        .filter(|m| state.client_for(m).is_ok())
        .ok_or_else(|| AppError::Other("Add a model to the charter's budget first.".into()))?;
    let folder = folder.ok_or_else(|| AppError::Other("Set the project's folder first.".into()))?;
    let files: Vec<String> = std::process::Command::new("git")
        .args(["ls-files"])
        .current_dir(&folder)
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let readings: BTreeMap<String, f64> = crate::ratchet_project::last(&state.data_dir, project)
        .map(|m| {
            m.results
                .into_iter()
                .filter_map(|r| r.value.map(|v| (r.id, v)))
                .collect()
        })
        .unwrap_or_default();
    let prompt = ideas_prompt(&charter, &readings, &files);
    let (client, name) = state.client_for(&worker)?;
    let num_ctx = crate::effective_prefs(state, &worker)
        .await
        .map(|p| p.num_ctx)
        .unwrap_or(crate::context::DEFAULT_NUM_CTX);
    let reply = charter::ask_turn(
        &client,
        &name,
        num_ctx,
        &[ChatMessage::text("user", prompt)],
        &ideas_schema(),
        1200,
    )
    .await?;
    let found = vet_ideas(&reply, &charter);
    if found.is_empty() {
        return Err(AppError::Other(format!(
            "{worker} didn't suggest anything usable. Try again, or add an idea yourself."
        )));
    }
    let conn = state.db.lock().unwrap();
    let report = backlog::merge(&conn, project, Some(&charter), found)?;
    backlog::with_report(&conn, project, report)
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
    if c.lane == "bench" && c.status == KEPT {
        let _ = std::fs::remove_dir_all(bench_draft_dir(&state.data_dir, &c.id));
    }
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

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectRef {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// A run holds the lock (here or in a terminal).
    pub active: bool,
    /// That run is another project's: only one goes at a time.
    pub elsewhere: Option<ProjectRef>,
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
    let elsewhere = match run_project(&state.data_dir).filter(|id| id != project) {
        Some(id) => Some(ProjectRef {
            name: crate::projects::get(&conn, &id)?
                .map(|p| p.name)
                .unwrap_or_else(|| "another project".into()),
            id,
        }),
        None => None,
    };
    let here = active && elsewhere.is_none();
    Ok(Status {
        active,
        elsewhere,
        // A cycle left running by a run that died isn't running.
        running: all
            .iter()
            .find(|c| c.status == RUNNING)
            .filter(|_| here)
            .cloned(),
        stop_requested: stop_requested(&state.data_dir),
        review: all.iter().filter(|c| c.status == KEPT).cloned().collect(),
        counts,
        paused: charter.as_ref().and_then(|ch| pause_reason(&all, ch)),
        recent: all.into_iter().take(10).collect(),
    })
}

// ---- Nights: runs on the charter's nights, taking turns with Sleep ----

const NIGHTLY_KEY: &str = "ratchet_nightly.";
const NIGHT_LAST_KEY: &str = "ratchet_night_last.";
/// A night run starts only after this long with no use of the app.
pub const QUIET_MINUTES: i64 = 15;
/// When Sleep has no schedule, nights start at this time.
pub const DEFAULT_NIGHT_START: &str = "02:00";

pub fn nightly(conn: &Connection, project: &str) -> AppResult<bool> {
    Ok(crate::db::get_setting(conn, &format!("{NIGHTLY_KEY}{project}"))?.as_deref() == Some("on"))
}

pub fn set_nightly(conn: &Connection, project: &str, on: bool) -> AppResult<()> {
    crate::db::set_setting(
        conn,
        &format!("{NIGHTLY_KEY}{project}"),
        if on { "on" } else { "off" },
    )
}

fn last_night(
    conn: &Connection,
    project: &str,
) -> AppResult<Option<chrono::DateTime<chrono::Local>>> {
    Ok(
        crate::db::get_setting(conn, &format!("{NIGHT_LAST_KEY}{project}"))?
            .and_then(|r| chrono::DateTime::parse_from_rfc3339(&r).ok())
            .map(|d| d.with_timezone(&chrono::Local)),
    )
}

fn night_run() -> &'static std::sync::Mutex<Option<chrono::DateTime<chrono::Local>>> {
    static NIGHT: std::sync::OnceLock<std::sync::Mutex<Option<chrono::DateTime<chrono::Local>>>> =
        std::sync::OnceLock::new();
    NIGHT.get_or_init(Default::default)
}

/// A night run started (or, with false, ended) in this process.
pub fn set_night_running(on: bool) {
    *night_run().lock().unwrap() = on.then(chrono::Local::now);
}

/// A night run gives the model back when the person starts chatting: any
/// chat message newer than the run's start stops it (the branch is kept).
pub fn yield_to_person(conn: &Connection, data_dir: &Path) -> AppResult<bool> {
    let Some(started) = *night_run().lock().unwrap() else {
        return Ok(false);
    };
    let Some(last) = crate::sleepwhen::last_message(conn)? else {
        return Ok(false);
    };
    if last > started && !stop_requested(data_dir) && run_active(data_dir) {
        request_stop(data_dir)?;
        return Ok(true);
    }
    Ok(false)
}

pub fn mark_night(conn: &Connection, project: &str) -> AppResult<()> {
    crate::db::set_setting(
        conn,
        &format!("{NIGHT_LAST_KEY}{project}"),
        &chrono::Local::now().to_rfc3339(),
    )
}

/// When and how long a project's nights run.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NightPlan {
    pub enabled: bool,
    /// Local `HH:MM`: Sleep's scheduled time, or 02:00.
    pub start: String,
    /// 0 = Sunday.
    pub nights: Vec<u8>,
    pub hours: f32,
    pub ac_only: bool,
    /// Sleep is scheduled too, so the run waits for Sleep's night first.
    pub after_sleep: bool,
}

pub fn night_plan(conn: &Connection, project: &str, charter: &Charter) -> AppResult<NightPlan> {
    let sleep = crate::night::load_settings(conn)?;
    let after_sleep = sleep.schedule && !sleep.model.is_empty();
    Ok(NightPlan {
        enabled: nightly(conn, project)?,
        start: if after_sleep {
            sleep.schedule_time.clone()
        } else {
            DEFAULT_NIGHT_START.into()
        },
        nights: charter.budget.nights.clone(),
        hours: charter.budget.hours_per_night,
        ac_only: charter.budget.ac_only,
        after_sleep: after_sleep
            && charter
                .budget
                .nights
                .iter()
                .any(|d| sleep.schedule_days.contains(d)),
    })
}

/// Whether a night run should start now, from the times alone.
pub fn night_due(
    plan: &NightPlan,
    sleep_days: &[u8],
    now: chrono::DateTime<chrono::Local>,
    last_run: Option<chrono::DateTime<chrono::Local>>,
    last_sleep: Option<chrono::DateTime<chrono::Local>>,
    last_used: chrono::DateTime<chrono::Local>,
) -> bool {
    if !plan.enabled {
        return false;
    }
    let Some(start) = crate::sleepwhen::window_start(&plan.nights, &plan.start, now) else {
        return false;
    };
    if last_run.is_some_and(|r| r >= start) {
        return false;
    }
    // Sleep goes first on a night it is scheduled for.
    if plan.after_sleep
        && crate::sleepwhen::window_start(sleep_days, &plan.start, now).is_some()
        && last_sleep.is_none_or(|n| n < start)
    {
        return false;
    }
    now - last_used >= chrono::Duration::minutes(QUIET_MINUTES)
}

/// The project whose night run should start now, checked once a minute by
/// the app. Never while a run or Sleep is going, or on battery when the
/// charter says so.
pub fn check_nights(conn: &Connection, data_dir: &Path) -> AppResult<Option<String>> {
    if run_active(data_dir) || crate::night::status().state != "awake" {
        return Ok(None);
    }
    let sleep = crate::night::load_settings(conn)?;
    let now = chrono::Local::now();
    let used = crate::sleepwhen::last_used(conn)?;
    let slept = crate::sleepwhen::last_night_start(conn)?;
    for p in crate::projects::list(conn)? {
        if !nightly(conn, &p.id)? {
            continue;
        }
        let Some(r) = charter::get(conn, &p.id)? else {
            continue;
        };
        if !charter::runnable(&r) {
            continue;
        }
        let ch = r.charter.clone().unwrap_or_default();
        let plan = night_plan(conn, &p.id, &ch)?;
        if !night_due(
            &plan,
            &sleep.schedule_days,
            now,
            last_night(conn, &p.id)?,
            slept,
            used,
        ) {
            continue;
        }
        if plan.ac_only && crate::night::on_battery() {
            continue;
        }
        return Ok(Some(p.id));
    }
    Ok(None)
}

// ---- The weekly digest ----

const DIGEST_LAST_KEY: &str = "ratchet_digest_last.";
pub const DIGEST_PAGE_DIR: &str = "pages/ratchet";

/// What a project's loop did over `days`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Digest {
    pub days: u32,
    pub since: String,
    pub cycles: u32,
    pub waiting: u32,
    pub applied: u32,
    pub discarded: u32,
    pub rejected: u32,
    pub failed: u32,
    pub stopped: u32,
    pub minutes: u64,
    /// Per model: the baseline at the start and the end of the window.
    pub trend: Vec<String>,
    /// Items it keeps failing at: two or more tries without a kept change.
    pub stuck: Vec<String>,
    /// Applied changes, by title.
    pub merged: Vec<String>,
    /// One line, for a card.
    pub line: String,
    /// Your own project: each command's latest reading, such as "Unit
    /// tests 44" or "Type check passing" (held-out commands left out).
    pub numbers: Vec<String>,
}

fn baseline_of(c: &Cycle) -> Vec<(String, u64, u64, u64)> {
    let Some(last) = c.fitness.as_array().and_then(|t| t.last()) else {
        return Vec::new();
    };
    let level = last["tier"]["level"].as_u64().unwrap_or(0);
    last["comparison"]["models"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| {
            (
                m["model"].as_str().unwrap_or("").to_string(),
                level,
                m["baseline"]["passed"].as_u64().unwrap_or(0),
                m["baseline"]["runs"].as_u64().unwrap_or(0),
            )
        })
        .collect()
}

pub fn digest_of(all: &[Cycle], days: u32, now: chrono::DateTime<chrono::Utc>) -> Digest {
    let since = (now - chrono::Duration::days(days as i64)).to_rfc3339();
    // Oldest first.
    let mut window: Vec<&Cycle> = all
        .iter()
        .filter(|c| c.started_at.as_str() >= since.as_str())
        .collect();
    window.sort_by(|a, b| a.started_at.cmp(&b.started_at));
    let mut d = Digest {
        days,
        since,
        cycles: window.len() as u32,
        ..Digest::default()
    };
    for c in &window {
        match c.status.as_str() {
            KEPT => d.waiting += 1,
            APPLIED => {
                d.applied += 1;
                d.merged.push(c.item_title.clone());
            }
            DISCARDED => d.discarded += 1,
            REJECTED => d.rejected += 1,
            FAILED => d.failed += 1,
            STOPPED => d.stopped += 1,
            _ => {}
        }
        d.minutes += c.seconds / 60;
    }
    // Baseline trend per model, at the deepest tier seen.
    let mut first: BTreeMap<String, (u64, u64, u64)> = BTreeMap::new();
    let mut last: BTreeMap<String, (u64, u64, u64)> = BTreeMap::new();
    for c in &window {
        for (m, level, passed, runs) in baseline_of(c) {
            if runs == 0 {
                continue;
            }
            let deeper = |e: &(u64, u64, u64)| level >= e.0;
            if first.get(&m).is_none_or(|e| level > e.0) {
                first.insert(m.clone(), (level, passed, runs));
            }
            if last.get(&m).is_none_or(deeper) {
                last.insert(m, (level, passed, runs));
            }
        }
    }
    for (m, (lv, p0, r0)) in &first {
        let (lv1, p1, r1) = last[m];
        let short = m.split_once("::").map(|(_, n)| n).unwrap_or(m);
        if lv1 == *lv && (p0, r0) != (&p1, &r1) {
            d.trend.push(format!("{short} {p0}/{r0} → {p1}/{r1}"));
        } else {
            d.trend.push(format!("{short} {p1}/{r1}, no change"));
        }
    }
    // Stuck: items tried twice or more without anything kept.
    let mut tries: BTreeMap<String, (String, u32, bool)> = BTreeMap::new();
    for c in &window {
        let Some(item) = &c.item_id else { continue };
        let e = tries
            .entry(item.clone())
            .or_insert((c.item_title.clone(), 0, false));
        e.1 += 1;
        e.2 |= matches!(c.status.as_str(), KEPT | APPLIED);
    }
    d.stuck = tries
        .into_values()
        .filter(|(_, n, kept)| *n as usize >= TRIES_PER_ITEM && !kept)
        .map(|(t, _, _)| t)
        .collect();
    d.line = if d.cycles == 0 {
        format!("Nothing ran in the last {days} days.")
    } else {
        let mut parts = vec![format!(
            "{} cycle{} in {days} days",
            d.cycles,
            if d.cycles == 1 { "" } else { "s" }
        )];
        if d.applied > 0 {
            parts.push(format!("{} applied", d.applied));
        }
        if d.waiting > 0 {
            parts.push(format!("{} waiting for you", d.waiting));
        }
        parts.push(format!("{} not kept", d.rejected + d.failed));
        let mut line = parts.join(", ") + ".";
        if !d.stuck.is_empty() {
            line.push_str(&format!(" Stuck on: {}.", d.stuck.join("; ")));
        }
        line
    };
    d
}

pub fn digest(conn: &Connection, data_dir: &Path, project: &str, days: u32) -> AppResult<Digest> {
    let mut d = digest_of(
        &cycles(conn, project)?,
        days.clamp(1, 90),
        chrono::Utc::now(),
    );
    if let Some(c) = charter::get(conn, project)?.and_then(|r| r.charter)
        && c.target == crate::ratchet_project::TARGET_PROJECT
        && let Some(m) = crate::ratchet_project::last(data_dir, project)
    {
        d.numbers = project_numbers(&c, &m);
    }
    Ok(d)
}

/// Each command's latest reading in words, in the charter's order.
pub fn project_numbers(c: &Charter, m: &crate::ratchet_project::Measurement) -> Vec<String> {
    c.commands
        .iter()
        .filter(|k| !k.hidden)
        .filter_map(|k| {
            let r = m.results.iter().find(|r| r.id == k.id)?;
            Some(match (r.passed, r.value) {
                (true, Some(v)) => format!("{} {}", k.name, v),
                (true, None) => format!("{} passing", k.name),
                (false, _) => format!("{} failing", k.name),
            })
        })
        .collect()
}

pub fn digest_markdown(d: &Digest, project: &str) -> String {
    let mut out = format!(
        "# Ratchet: the week to {}\n\n_{}_\n\n{}\n",
        chrono::Local::now().format("%B %-d, %Y"),
        project,
        d.line
    );
    if !d.numbers.is_empty() {
        out.push_str("\n## Your project now\n\n");
        for t in &d.numbers {
            out.push_str(&format!("- {t}\n"));
        }
    }
    if !d.trend.is_empty() {
        out.push_str("\n## Bench, baseline at the start and end\n\n");
        for t in &d.trend {
            out.push_str(&format!("- {t}\n"));
        }
    }
    if !d.merged.is_empty() {
        out.push_str("\n## Applied\n\n");
        for t in &d.merged {
            out.push_str(&format!("- {t}\n"));
        }
    }
    if !d.stuck.is_empty() {
        out.push_str("\n## Stuck on\n\n");
        for t in &d.stuck {
            out.push_str(&format!("- {t}\n"));
        }
    }
    out.push_str(&format!(
        "\n{} cycles, {} minutes of work. Not kept: {} rejected, {} failed, {} stopped. Discarded by you: {}.\n",
        d.cycles, d.minutes, d.rejected, d.failed, d.stopped, d.discarded
    ));
    out
}

/// Writes this week's digest to the project's wiki when the last one is
/// six days old or more. Returns the page written.
pub fn weekly_digest(state: &crate::AppState, project: &str) -> AppResult<Option<String>> {
    let conn = state.db.lock().unwrap();
    let key = format!("{DIGEST_LAST_KEY}{project}");
    let last = crate::db::get_setting(&conn, &key)?
        .and_then(|r| chrono::DateTime::parse_from_rfc3339(&r).ok());
    if last.is_some_and(|l| {
        chrono::Utc::now() - l.with_timezone(&chrono::Utc) < chrono::Duration::days(6)
    }) {
        return Ok(None);
    }
    if !crate::wiki::enabled(&conn, project)? {
        return Ok(None);
    }
    let d = digest(&conn, &state.data_dir, project, 7)?;
    if d.cycles == 0 {
        return Ok(None);
    }
    let name = crate::projects::get(&conn, project)?
        .map(|p| p.name)
        .unwrap_or_default();
    let page = format!(
        "{DIGEST_PAGE_DIR}/week-{}.md",
        chrono::Local::now().format("%Y-%m-%d")
    );
    let dir = crate::wiki::dir(&state.data_dir, project)?;
    crate::wiki::write_page(
        &dir,
        &page,
        &digest_markdown(&d, &name),
        "Ratchet weekly digest",
        "",
        "replace",
    )
    .map_err(AppError::Other)?;
    crate::db::set_setting(&conn, &key, &chrono::Utc::now().to_rfc3339())?;
    Ok(Some(page))
}

// ---- The bench lane: draft tasks from real failures ----

/// What the worker model drafts for a new bench task.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BenchDraft {
    pub title: String,
    /// fix, add, test, refactor, answer, organize, convert, edit, docs
    pub kind: String,
    /// What the agent is told, as in a bench task's task.json.
    pub prompt: String,
    /// The files the task's fixture folder needs, in a few sentences.
    pub fixture: String,
    /// How check.mjs should decide pass or fail.
    pub check: String,
}

const BENCH_KINDS: [&str; 9] = [
    "fix", "add", "test", "refactor", "answer", "organize", "convert", "edit", "docs",
];

pub fn bench_draft_dir(data_dir: &Path, cycle: &str) -> PathBuf {
    data_dir.join("ratchet").join("bench-drafts").join(cycle)
}

pub fn bench_prompt(item: &Item) -> String {
    format!(
        "Outrein is a local AI coding agent. It has a bench: small, self-contained tasks in a fixture folder, each with a prompt and a check script that decides pass or fail from the files the agent leaves.\n\n\
A real failure suggests a new bench task:\n{}\nEvidence: {}\n\n\
Draft one bench task that would catch this kind of failure. Keep it small: a fixture of a few short files, a task an agent can finish in under 30 steps, and a check that looks only at files, never at what the agent says.\n\
Answer with JSON: {{\"title\": short title, \"kind\": one of {}, \"prompt\": what the agent is told (2 to 5 sentences, naming the files), \"fixture\": the files the fixture needs and what is wrong in them, \"check\": how the check script decides pass or fail}}.",
        item.title,
        if item.why.trim().is_empty() {
            "none written down"
        } else {
            item.why.trim()
        },
        BENCH_KINDS.join(", "),
    )
}

fn bench_schema() -> Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "title": {"type": "string"},
            "kind": {"type": "string", "enum": BENCH_KINDS},
            "prompt": {"type": "string"},
            "fixture": {"type": "string"},
            "check": {"type": "string"}
        },
        "required": ["title", "kind", "prompt", "fixture", "check"]
    })
}

/// A usable draft from a model's reply, or None.
pub fn parse_bench_draft(reply: &str) -> Option<BenchDraft> {
    let v = crate::llmjson::extract(reply, &["prompt", "fixture"])?;
    let mut d: BenchDraft = serde_json::from_value(v).ok()?;
    d.title = d.title.trim().chars().take(80).collect();
    d.prompt = d.prompt.trim().to_string();
    if d.title.is_empty() || d.prompt.len() < 20 {
        return None;
    }
    if !BENCH_KINDS.contains(&d.kind.as_str()) {
        d.kind = "fix".into();
    }
    Some(d)
}

/// When no model draft is usable: the item itself, with the gaps named.
pub fn rule_bench_draft(item: &Item) -> BenchDraft {
    BenchDraft {
        title: item.title.chars().take(80).collect(),
        kind: "fix".into(),
        prompt: format!(
            "{} Leave the fixed files in place; say what you changed in one sentence.",
            item.title.trim_end_matches('.')
        ),
        fixture: format!(
            "Not drafted: the model's answer couldn't be used. Build a fixture that reproduces this: {}",
            item.why.trim()
        ),
        check: "Not drafted. Write check.mjs to pass only when the files show the problem is gone."
            .into(),
    }
}

/// Writes the draft as a bench task folder to copy in: task.json and a
/// README with what is still to do.
pub fn write_bench_draft(dir: &Path, d: &BenchDraft, item: &Item) -> AppResult<Vec<String>> {
    std::fs::create_dir_all(dir)?;
    let task = serde_json::json!({
        "title": d.title,
        "kind": d.kind,
        "prompt": d.prompt,
        "maxSteps": 30,
        "timeoutSecs": 600,
    });
    std::fs::write(
        dir.join("task.json"),
        serde_json::to_string_pretty(&task).unwrap_or_default() + "\n",
    )?;
    let readme = format!(
        "# Draft bench task: {}\n\n\
A draft from self-improvement, not a finished task. The loop never adds bench tasks itself: the bench is how its work is judged.\n\n\
## Why\n\n{}\n\n{}\n\n\
## Fixture to build\n\n{}\n\n\
## Check to write\n\n{}\n\n\
## To add it\n\n\
1. Copy this folder to `bench/tasks/NN-short-name/`.\n\
2. Add `fixture/` and `check.mjs` (see the other tasks), and `solution/` if you can.\n\
3. Run `node bench/run.mjs --self-test` until it passes.\n",
        d.title,
        item.title,
        item.why.trim(),
        d.fixture.trim(),
        d.check.trim(),
    );
    std::fs::write(dir.join("README.md"), readme)?;
    Ok(vec![
        dir.join("task.json").display().to_string(),
        dir.join("README.md").display().to_string(),
    ])
}

async fn ask_bench(
    state: &crate::AppState,
    worker: &str,
    item: &Item,
) -> Option<(BenchDraft, &'static str)> {
    let (client, name) = state.client_for(worker).ok()?;
    let num_ctx = crate::effective_prefs(state, worker)
        .await
        .map(|p| p.num_ctx)
        .unwrap_or(crate::context::DEFAULT_NUM_CTX);
    let schema = bench_schema();
    let prompt = bench_prompt(item);
    let first = [ChatMessage::text("user", prompt.as_str())];
    let reply = charter::ask_turn(&client, &name, num_ctx, &first, &schema, 900)
        .await
        .ok()?;
    if let Some(d) = parse_bench_draft(&reply) {
        return Some((d, "model"));
    }
    let said: String = crate::llmjson::strip_reasoning(&reply)
        .chars()
        .take(3_000)
        .collect();
    let turn = [
        ChatMessage::text("user", prompt.as_str()),
        ChatMessage::text("assistant", said),
        ChatMessage::text(
            "user",
            crate::llmjson::repair_prompt(
                r#"{"title": "...", "kind": "fix", "prompt": "...", "fixture": "...", "check": "..."}"#,
            ),
        ),
    ];
    let again = charter::ask_turn(&client, &name, num_ctx, &turn, &schema, 900)
        .await
        .ok()?;
    parse_bench_draft(&again).map(|d| (d, "repaired"))
}

/// A bench item: draft a task folder for the person to finish and add.
/// Nothing is measured; the draft waits for review like a kept change.
async fn bench_cycle(state: &crate::AppState, worker: &str, item: &Item) -> AppResult<Cycle> {
    let started = std::time::Instant::now();
    let mut c = Cycle {
        id: uuid::Uuid::new_v4().to_string(),
        project_id: item.project_id.clone(),
        item_id: Some(item.id.clone()),
        item_title: item.title.clone(),
        lane: "bench".into(),
        status: RUNNING.into(),
        hypothesis: item.why.clone(),
        started_at: now(),
        ..Cycle::default()
    };
    let log = CycleLog::open(&state.data_dir, &c.id);
    save_cycle(&state.db.lock().unwrap(), &c)?;
    let name = crate::backend::split_key(worker).1;
    log.start("draft", &format!("Asking {name} to draft a bench task"));
    let drafted = ask_bench(state, worker, item).await;
    log.end("draft", None, "");
    let (draft, by) = match drafted {
        Some(d) => d,
        None => (rule_bench_draft(item), "rules"),
    };
    c.proposed_by = by.into();
    let dir = bench_draft_dir(&state.data_dir, &c.id);
    match write_bench_draft(&dir, &draft, item) {
        Ok(files) => {
            c.files = files;
            c.status = KEPT.into();
            c.result = format!(
                "A draft task “{}” is in {}. Finish its fixture and check, then copy it into bench/tasks.",
                draft.title,
                dir.display()
            );
        }
        Err(e) => {
            c.status = FAILED.into();
            c.result = format!("The draft couldn't be written: {e}");
        }
    }
    c.finished_at = Some(now());
    c.seconds = started.elapsed().as_secs();
    log.note(&closing(&c));
    save_cycle(&state.db.lock().unwrap(), &c)?;
    Ok(c)
}

// ---- The logbook ----

pub const LOG_PAGE: &str = "pages/ratchet/log.md";

/// "5/8 → 7/8" per model, from a cycle's last fitness tier.
pub fn score_lines(c: &Cycle) -> Vec<String> {
    if c.fitness["kind"] == "commands" {
        return c.fitness["deltas"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|d| d["text"].as_str().map(str::to_string))
            .collect();
    }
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
        "# Ratchet logbook\n\n_Written by the app after every cycle. Editing it here changes nothing._\n",
    );
    for c in all.iter().take(50) {
        text.push('\n');
        text.push_str(&log_entry(c));
    }
    crate::wiki::write_page(&dir, LOG_PAGE, &text, "Ratchet logbook", "", "replace")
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
    let project = run_project(data_dir);
    let running = all
        .iter()
        .filter(|c| project.as_ref().is_none_or(|p| *p == c.project_id))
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
        running_project: project
            .as_deref()
            .or(running.as_ref().map(|c| c.project_id.as_str()))
            .map(name),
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
            let project = o.running_project.as_deref().unwrap_or("a project");
            let project: String = project.chars().take(32).collect();
            format!("Trying in {project}: {title}")
        };
        out.push((what, String::new()));
        if !o.stop_requested {
            out.push(("Stop Ratchet".into(), "tray:ratchet:stop".into()));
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

    fn local(d: u32, h: u32, m: u32) -> chrono::DateTime<chrono::Local> {
        use chrono::TimeZone;
        // December 2026: the 16th is a Wednesday.
        chrono::Local
            .with_ymd_and_hms(2026, 12, d, h, m, 0)
            .unwrap()
    }

    fn site_charter() -> Charter {
        let k = |id: &str, name: &str, run: &str, pattern: &str, better: &str| {
            charter::ProjectCommand {
                id: id.into(),
                name: name.into(),
                run: run.into(),
                pattern: pattern.into(),
                better: better.into(),
                ..Default::default()
            }
        };
        let mut secret = k(
            "e2e",
            "End to end",
            "npm run e2e",
            r"(\d+) passed",
            "higher",
        );
        secret.hidden = true;
        Charter {
            target: crate::ratchet_project::TARGET_PROJECT.into(),
            mission: "Keep the site fast.".into(),
            commands: vec![
                k(
                    "tests",
                    "Unit tests",
                    "npm test",
                    r"Tests\s+(\d+) passed",
                    "higher",
                ),
                k("build", "Build", "npm run build", "", "higher"),
                k("size", "Bundle size", "du -sk .next", r"(\d+)", "lower"),
                secret,
            ],
            lanes: vec!["fix".into(), "tests".into(), "perf".into()],
            ..Default::default()
        }
    }

    #[test]
    fn ideas_leave_out_held_out_commands_and_mark_tests() {
        let c = site_charter();
        let mut now = BTreeMap::new();
        now.insert("tests".to_string(), 41.0);
        let p = ideas_prompt(
            &c,
            &now,
            &["src/zeta.ts".into(), "test/zeta.test.ts".into()],
        );
        assert!(p.contains("cmd:tests (Unit tests): `npm test`, higher is better, now 41"));
        assert!(p.contains("cmd:size"));
        assert!(!p.contains("e2e"), "held out: {p}");
        assert!(!p.contains("cmd:build"), "reads no number");
        assert!(p.contains("- test/zeta.test.ts [test]"));
    }

    #[test]
    fn only_ideas_that_fit_the_charter_are_kept() {
        let c = site_charter();
        let reply = r#"{"ideas": [
            {"lane": "tests", "title": "Add tests for src/zeta.ts", "why": "no test", "target": "cmd:tests"},
            {"lane": "tests", "title": "Add tests for src/zeta.ts", "why": "again", "target": "cmd:tests"},
            {"lane": "perf", "title": "Split the big chunk", "why": "size", "target": "cmd:size"},
            {"lane": "perf", "title": "Game the e2e", "why": "", "target": "cmd:e2e"},
            {"lane": "perf", "title": "Faster build", "why": "", "target": "cmd:build"},
            {"lane": "feature", "title": "Dark mode", "why": "", "target": "cmd:tests"}
        ]}"#;
        let got = vet_ideas(reply, &c);
        let titles: Vec<&str> = got.iter().map(|x| x.title.as_str()).collect();
        assert_eq!(titles, ["Add tests for src/zeta.ts", "Split the big chunk"]);
        assert_eq!(got[0].source, "model");
        assert_eq!(got[1].target.as_deref(), Some("cmd:size"));
    }

    #[test]
    fn targeted_objectives_name_the_number() {
        let c = site_charter();
        let item = Item {
            lane: "tests".into(),
            title: "Add tests for src/zeta.ts".into(),
            target: Some("cmd:tests".into()),
            ..Item::default()
        };
        let o = project_objective(&item, &c, Some(41.0));
        assert!(o.contains("Unit tests reads 41 now (`npm test`)"), "{o}");
        assert!(o.contains("Only add new test files"));
        let perf = Item {
            lane: "perf".into(),
            target: Some("cmd:size".into()),
            ..item.clone()
        };
        assert!(project_objective(&perf, &c, None).contains("Make this number lower"));
        let hidden = Item {
            target: Some("cmd:e2e".into()),
            ..perf
        };
        assert!(
            target_command(&hidden, &c)
                .unwrap_err()
                .contains("held out")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_finished_run_frees_its_lock_while_a_child_still_has_the_file() {
        use std::os::fd::AsRawFd;
        let dir = std::env::temp_dir().join(format!("ratchet-lock-{}", uuid::Uuid::new_v4()));
        let held = run_lock(&dir).unwrap();
        // What a child has between fork and exec, held long enough to see.
        unsafe { libc::fcntl(held.0.as_raw_fd(), libc::F_SETFD, 0) };
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        assert!(run_active(&dir));
        drop(held);
        let again = run_lock(&dir).map(drop);
        let _ = child.kill();
        let _ = child.wait();
        again.unwrap();
        assert!(!run_active(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nights_start_on_the_charters_nights_after_sleep() {
        let plan = NightPlan {
            enabled: true,
            start: "02:00".into(),
            nights: vec![3], // Wednesday
            hours: 6.0,
            ac_only: true,
            after_sleep: false,
        };
        let quiet = local(15, 20, 0);
        // Wednesday 02:30, nothing run yet tonight.
        assert!(night_due(&plan, &[], local(16, 2, 30), None, None, quiet));
        // Not before the start, not after the grace hours, not on Thursday.
        assert!(!night_due(&plan, &[], local(16, 1, 59), None, None, quiet));
        assert!(!night_due(&plan, &[], local(16, 5, 30), None, None, quiet));
        assert!(!night_due(&plan, &[], local(17, 2, 30), None, None, quiet));
        // Once a night.
        assert!(!night_due(
            &plan,
            &[],
            local(16, 2, 30),
            Some(local(16, 2, 1)),
            None,
            quiet
        ));
        // Not while the person is using the app.
        assert!(!night_due(
            &plan,
            &[],
            local(16, 2, 30),
            None,
            None,
            local(16, 2, 20)
        ));
        // Off is off.
        let off = NightPlan {
            enabled: false,
            ..plan.clone()
        };
        assert!(!night_due(&off, &[], local(16, 2, 30), None, None, quiet));
        // With Sleep scheduled tonight, wait for its night to start first.
        let after = NightPlan {
            after_sleep: true,
            ..plan
        };
        assert!(!night_due(
            &after,
            &[3],
            local(16, 2, 30),
            None,
            Some(local(15, 2, 0)),
            quiet
        ));
        assert!(night_due(
            &after,
            &[3],
            local(16, 2, 30),
            None,
            Some(local(16, 2, 0)),
            quiet
        ));
        // Sleep not scheduled tonight: go ahead.
        assert!(night_due(&after, &[4], local(16, 2, 30), None, None, quiet));
    }

    #[test]
    fn the_digest_counts_the_week_and_names_what_is_stuck() {
        let t = chrono::Utc::now();
        let at = |h: i64| (t - chrono::Duration::hours(h)).to_rfc3339();
        let fit = |p: u64| {
            serde_json::json!([{"tier": {"level": 2}, "comparison": {"models": [{
                "model": "ollama::qwen4", "baseline": {"passed": p, "runs": 60}, "candidate": {"passed": p, "runs": 60}
            }]}}])
        };
        let mut a = cyc("i1", REJECTED);
        a.started_at = at(100);
        a.item_title = "Faster reads".into();
        a.fitness = fit(41);
        a.seconds = 600;
        let mut b = cyc("i1", REJECTED);
        b.started_at = at(50);
        b.item_title = "Faster reads".into();
        let mut c = cyc("i2", APPLIED);
        c.started_at = at(40);
        c.item_title = "Strip fences".into();
        c.fitness = fit(49);
        let mut d = cyc("i3", KEPT);
        d.started_at = at(10);
        let mut old = cyc("i4", APPLIED);
        old.started_at = at(24 * 9);
        let g = digest_of(&[d, c, b, a, old], 7, t);
        assert_eq!((g.cycles, g.applied, g.waiting, g.rejected), (4, 1, 1, 2));
        assert_eq!(g.minutes, 10);
        assert_eq!(g.trend, vec!["qwen4 41/60 → 49/60".to_string()]);
        assert_eq!(g.stuck, vec!["Faster reads".to_string()]);
        assert_eq!(g.merged, vec!["Strip fences".to_string()]);
        assert_eq!(
            g.line,
            "4 cycles in 7 days, 1 applied, 1 waiting for you, 2 not kept. Stuck on: Faster reads."
        );
        let md = digest_markdown(&g, "Outrein");
        assert!(md.contains("## Stuck on\n\n- Faster reads"));
        assert_eq!(digest_of(&[], 7, t).line, "Nothing ran in the last 7 days.");
    }

    #[test]
    fn bench_drafts_come_from_the_model_or_the_item() {
        let mut it = item("bench-goal:g1", "goals");
        it.lane = "bench".into();
        it.title = "Turn a goal that ended stuck into a bench task: Fix the INI parser".into();
        it.why = "No progress in 3 turns.".into();
        assert!(bench_prompt(&it).contains("Evidence: No progress in 3 turns."));
        let reply = "<think>ok</think>{\"title\": \"Parse INI sections\", \"kind\": \"weird\", \"prompt\": \"src/ini.js drops the last section. Fix it so every section is parsed.\", \"fixture\": \"src/ini.js and a sample.ini\", \"check\": \"node -e parse sample.ini has 3 sections\"}";
        let d = parse_bench_draft(reply).unwrap();
        assert_eq!(
            (d.title.as_str(), d.kind.as_str()),
            ("Parse INI sections", "fix")
        );
        assert!(parse_bench_draft("{\"title\": \"x\", \"prompt\": \"short\"}").is_none());
        let r = rule_bench_draft(&it);
        assert!(r.fixture.starts_with("Not drafted"));
        let dir = std::env::temp_dir().join(format!("oh-bench-{}", uuid::Uuid::new_v4()));
        let files = write_bench_draft(&dir, &d, &it).unwrap();
        assert_eq!(files.len(), 2);
        let task: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("task.json")).unwrap()).unwrap();
        assert_eq!(task["maxSteps"], 30);
        assert_eq!(task["title"], "Parse INI sections");
        let readme = std::fs::read_to_string(dir.join("README.md")).unwrap();
        assert!(readme.contains("The loop never adds bench tasks itself"));
        assert!(readme.contains("## Fixture to build\n\nsrc/ini.js and a sample.ini"));
        let _ = std::fs::remove_dir_all(&dir);
    }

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
        assert_eq!(o.running_project.as_deref(), Some("Outrein"));
        // Another project's run: this project's leftover cycle isn't live.
        std::fs::write(run_project_file(&dir), "other").unwrap();
        assert!(overview(&conn, &dir).unwrap().running.is_none());
        let mut seen = all_cycles(&conn, 10).unwrap();
        settle_view(&mut seen, &dir);
        assert!(seen.iter().all(|c| c.status != RUNNING));
        std::fs::write(run_project_file(&dir), &p.id).unwrap();
        let mut seen = all_cycles(&conn, 10).unwrap();
        settle_view(&mut seen, &dir);
        assert_eq!(seen.iter().filter(|c| c.status == RUNNING).count(), 1);
        let lines = menu_lines(&o);
        assert!(lines[0].0.starts_with("Trying in Outrein: "), "{lines:?}");
        assert_eq!(
            lines[1],
            ("Stop Ratchet".to_string(), "tray:ratchet:stop".to_string())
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
        let root = std::env::temp_dir().join(format!("oh-build-{}", uuid::Uuid::new_v4()));
        let src = root.join("src");
        std::fs::create_dir_all(src.join("src-tauri")).unwrap();
        std::fs::write(src.join("src-tauri/Cargo.toml"), "[package]\n").unwrap();
        let fake = |name: &str, body: &str| {
            let p = root.join(name);
            crate::testscript::write(&p, body);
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
const list = only.length ? only : tasks;
for (const t of list)
  for (let i = 0; i < k; i++) {
    const pass = good || t === "01";
    results.push({ task: t, model: get("-m"), pass, seconds: 5 });
    process.stderr.write(`[${results.length}/${list.length * k}] ${t} · ${get("-m")} … `);
    process.stderr.write(`${pass ? "pass" : "fail"} in 5s, 2 steps\n`);
  }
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
        // Its log has every bench run on both sides, all ended, and the verdict.
        let log = ratchet_log::read(&state.data_dir, &c.id);
        let steps: Vec<_> = log.iter().filter(|l| l.kind == "step").collect();
        assert_eq!(steps.len(), 2 * 6 + 2 * 40, "{log:?}");
        assert!(steps.iter().all(|l| l.ended_at.is_some()));
        assert_eq!(steps[0].state, "ok");
        assert_eq!(steps[1].state, "bad");
        assert_eq!(steps[1].detail, "fail in 5s, 2 steps");
        let stages = log.iter().filter(|l| l.kind == "stage").count();
        assert_eq!(stages, 5, "choosing, then two tiers of two sides");
        assert!(
            log.last()
                .unwrap()
                .text
                .starts_with("Kept, waiting for you. ")
        );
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

        // While one project runs, another's page says where.
        let held = run_lock(&state.data_dir).unwrap();
        assert!(status(&state, "p1").unwrap().elsewhere.is_none());
        let other = status(&state, "p2").unwrap().elsewhere.unwrap();
        assert_eq!((other.id.as_str(), other.name.as_str()), ("p1", "P"));
        drop(held);
        assert!(status(&state, "p2").unwrap().elsewhere.is_none());

        // A stop file before the next run's cycle ends it at once.
        request_stop(&state.data_dir).unwrap();
        assert!(stop_requested(&state.data_dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
