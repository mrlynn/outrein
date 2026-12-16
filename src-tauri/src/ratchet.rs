//! The self-improvement cycle (plan §4) and its first lane, **tune**.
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
//!
//! The fix and tool lanes (code changes, built candidates) come next.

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
    Ok(())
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

/// The next item to work on: approved, in the tune lane, with no change
/// already waiting for review. Returns items to park on the way (tried
/// [`TRIES_PER_ITEM`] times without a kept change).
pub fn pick(items: &[Item], all: &[Cycle]) -> (Option<Item>, Vec<Item>) {
    let mut park = Vec::new();
    for item in items.iter().filter(|i| i.state == backlog::APPROVED) {
        if item.lane != "tune" {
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
        let (item, park) = pick(&items, &all);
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
            report.ended =
                "Nothing approved in the tune lane is left to try. Approve more in the backlog."
                    .into();
            break;
        };
        let c = cycle(
            state,
            &charter,
            &bench,
            &bin,
            worker.as_deref(),
            &item,
            &all,
            &opts,
        )
        .await?;
        let stopped = c.status == STOPPED;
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
    let has_held_out = bench.held_out.is_some();
    // Tier 3 needs held-out tasks; without them the gate stops at tier 2.
    let top = if has_held_out {
        opts.tier.clamp(1, 3)
    } else {
        opts.tier.clamp(1, 2)
    };
    let tiers: Vec<fitness::Tier> = (1..=top).map(|l| fitness::tier(l, opts.repeat)).collect();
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
    match outcome {
        Ok(results) => {
            c.fitness = serde_json::to_value(&results).unwrap_or(Value::Null);
            let last = results.last();
            let finished = last.is_some_and(|t| t.tier.level == top);
            let verdict = last.map(|t| t.comparison.verdict.clone());
            match verdict {
                Some(v) if v.keep && finished => finish(&mut c, KEPT, v.text)?,
                Some(v) => {
                    let level = last.map(|t| t.tier.level).unwrap_or(1);
                    finish(&mut c, REJECTED, format!("Tier {level}: {}", v.text))?
                }
                None => finish(&mut c, FAILED, "No tier ran.".into())?,
            }
        }
        Err(e) if e.to_string().contains(fitness::STOPPED) => {
            finish(&mut c, STOPPED, "Stopped during the bench run.".into())?
        }
        Err(e) => finish(&mut c, FAILED, e.to_string())?,
    }
    Ok(c)
}

// ---- The person's decisions ----

/// Writes a kept change into the person's settings and marks its item done.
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
    if let Some(item) = &c.item_id
        && let Ok(mut it) = backlog::get(conn, item)
    {
        it.state = backlog::DONE.into();
        it.note = Some(format!("Applied: {}", c.result));
        it.updated_at = now();
        backlog::save(conn, &it)?;
    }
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
    Ok(Status {
        running: all.iter().find(|c| c.status == RUNNING).cloned(),
        stop_requested: stop_requested(&state.data_dir),
        review: all.iter().filter(|c| c.status == KEPT).cloned().collect(),
        counts,
        paused: charter.as_ref().and_then(|ch| pause_reason(&all, ch)),
        recent: all.into_iter().take(10).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let (next, park) = pick(&[a, b, c, d], &all);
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
