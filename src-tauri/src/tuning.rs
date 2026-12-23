//! Settings tuned to each model, worked out from what was measured here.
//!
//! [`tune`] is a pure function: the same measurements always give the same
//! dials. A dial moves off its default only on repeated measurements, so one
//! sample never changes how a model is run. A value the person chose always
//! wins and is shown as Custom. See `docs/adaptive-harness/tuning.md`.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::agent::{ToolMode, tool_mode_key};
use crate::context::{num_ctx_key, temperature_key};
use crate::db;
use crate::error::{AppError, AppResult};
use crate::fingerprint::Confidence;
use crate::tokens::RecallRun;

/// Raised when the rules change, so stored dials are worked out again.
const RULES: u32 = 3;

/// Below this share of passes, a model counts as weak at following instructions.
const WEAK_INSTRUCTIONS: f64 = 0.6;
/// Below this share, a model looks over its answer before the turn ends.
const MISSES_SOME: f64 = 0.8;
/// Below this share, a model is offered fewer tools.
const WEAK_TOOLS: f64 = 0.7;
/// Below this share, replies are kept steady with a low temperature.
const SHAKY: f64 = 0.8;
/// How much better one way of calling tools must do before it is preferred.
const CLEAR_GAP: f64 = 0.25;
/// A prompt length where fewer facts than this come back is too long.
const RECALL_OK: f64 = 0.7;
const STEADY_TEMPERATURE: f32 = 0.2;
/// The earliest point at which older messages are summarized. A summary is
/// itself up to 1,500 tokens, so an earlier point would summarize every step.
pub const EARLY_HISTORY: u32 = 4_608;

/// Tools a weak tool caller does without: grep, run_shell or doing the work
/// itself stands in for each. Tools that a note in the system prompt tells the
/// model to use, such as the wiki's, are never on this list.
const EXTRA_TOOLS: [&str; 3] = [
    "search_code",
    crate::gitops::LOG_TOOL,
    crate::subagent::DELEGATE_TOOL,
];

/// Whether the "fewer" setting leaves this tool out.
pub fn is_extra_tool(name: &str) -> bool {
    EXTRA_TOOLS.contains(&name)
}

/// The tools a weak tool caller sees. Editing pictures has the longest
/// definition of all, so it is offered only in a chat that has some.
pub fn essentials(defs: &[Value], has_images: bool) -> Vec<Value> {
    defs.iter()
        .filter(|d| {
            let name = d["function"]["name"].as_str().unwrap_or("");
            !EXTRA_TOOLS.contains(&name) && (has_images || name != crate::imageops::TRANSFORM_TOOL)
        })
        .cloned()
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DialId {
    ToolMode,
    PromptStyle,
    Context,
    ToolSet,
    Temperature,
    SelfCheck,
    Handoff,
}

const DIAL_COUNT: usize = 7;

impl DialId {
    /// The name used in saved data, such as `toolMode`.
    pub fn key(self) -> String {
        match serde_json::to_value(self) {
            Ok(Value::String(s)) => s,
            _ => String::new(),
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            DialId::ToolMode => "Tools",
            DialId::PromptStyle => "Instructions",
            DialId::Context => "Long chats",
            DialId::ToolSet => "Tools on offer",
            DialId::Temperature => "Temperature",
            DialId::SelfCheck => "Self-check",
            DialId::Handoff => "Bigger models",
        }
    }

    fn default_value(self) -> &'static str {
        match self {
            DialId::ToolMode => "native",
            DialId::PromptStyle => "full",
            DialId::Context => "full",
            DialId::ToolSet => "all",
            DialId::Temperature => "default",
            DialId::SelfCheck => "off",
            DialId::Handoff => "ask",
        }
    }

    /// The values the panel offers. Others may still be in use, such as a
    /// temperature typed elsewhere.
    fn choices(self) -> &'static [&'static str] {
        match self {
            DialId::ToolMode => &["native", "prompt"],
            DialId::PromptStyle => &["full", "short"],
            DialId::Context => &["full", "4608"],
            DialId::ToolSet => &["all", "fewer"],
            DialId::Temperature => &["default", "0", "0.2", "0.7", "1"],
            DialId::SelfCheck => &["off", "on"],
            DialId::Handoff => &["ask", "off"],
        }
    }

    fn accepts(self, value: &str) -> bool {
        self.choices().contains(&value)
            || match self {
                DialId::Context => value
                    .parse::<u32>()
                    .is_ok_and(|n| (EARLY_HISTORY..=crate::context::MAX_NUM_CTX).contains(&n)),
                DialId::Temperature => value.parse::<f32>().is_ok_and(|t| (0.0..=2.0).contains(&t)),
                _ => false,
            }
    }

    pub fn label(self, value: &str) -> String {
        match (self, value) {
            (DialId::ToolMode, "prompt") => "Described in the prompt".into(),
            (DialId::ToolMode, _) => "Built-in tool calling".into(),
            (DialId::PromptStyle, "short") => "Short, with fewer rules".into(),
            (DialId::PromptStyle, _) => "Full".into(),
            (DialId::Context, "full") => "Use the whole context window".into(),
            (DialId::Context, n) => format!(
                "Summarize older messages after about {} tokens",
                thousands(n.parse().unwrap_or(EARLY_HISTORY))
            ),
            (DialId::ToolSet, "fewer") => "The essentials".into(),
            (DialId::ToolSet, _) => "All of them".into(),
            (DialId::Temperature, "default") => "The model's own default".into(),
            (DialId::Temperature, t) => t.to_string(),
            (DialId::SelfCheck, "on") => "Checks its answer once before finishing".into(),
            (DialId::SelfCheck, _) => "Off".into(),
            (DialId::Handoff, "off") => "Never suggest one".into(),
            (DialId::Handoff, _) => "Suggest one when it could help".into(),
        }
    }
}

/// Rounded to the nearest hundred, with a separator: 4,600.
fn thousands(n: u32) -> String {
    let n = (n + 50) / 100 * 100;
    if n < 1_000 {
        n.to_string()
    } else {
        format!("{},{:03}", n / 1_000, n % 1_000)
    }
}

/// Passes out of the runs that got an answer. A run that failed to reach the
/// model says nothing about it, so it isn't counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tally {
    pub passed: u32,
    pub total: u32,
}

impl Tally {
    pub fn rate(self) -> f64 {
        if self.total == 0 {
            return 0.0;
        }
        f64::from(self.passed) / f64::from(self.total)
    }

    pub fn solid(self) -> bool {
        confidence(self.total) == Confidence::Solid
    }

    pub fn weak(self, below: f64) -> bool {
        self.solid() && self.rate() < below
    }
}

fn confidence(samples: u32) -> Confidence {
    crate::fingerprint::confidence_for(samples)
}

/// How often a planted fact came back from prompts of one length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecallAt {
    pub size: u32,
    pub runs: u32,
    pub recalled: u32,
    pub cells: u32,
}

/// Everything the rules look at.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inputs {
    pub native_tools: Tally,
    pub prompt_tools: Tally,
    /// The server last said this model has no built-in tool calling.
    pub native_refused: bool,
    pub instruction: Tally,
    pub json: Tally,
    /// By prompt length, shortest first.
    pub recall: Vec<RecallAt>,
}

impl Inputs {
    fn measured(&self) -> bool {
        self.native_refused
            || self.native_tools.total
                + self.prompt_tools.total
                + self.instruction.total
                + self.json.total
                > 0
            || !self.recall.is_empty()
    }
}

/// One dial as the rules set it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tuned {
    pub id: DialId,
    pub value: String,
    pub reason: String,
    pub evidence: String,
    pub confidence: Confidence,
    pub samples: u32,
}

fn tuned(id: DialId, value: impl Into<String>, reason: impl Into<String>, samples: u32) -> Tuned {
    Tuned {
        id,
        value: value.into(),
        reason: reason.into(),
        evidence: evidence(samples),
        confidence: confidence(samples),
        samples,
    }
}

fn evidence(samples: u32) -> String {
    match samples {
        0 => "Not measured".into(),
        1 => "Measured once".into(),
        2 => "Measured twice".into(),
        n => format!("Measured {n} times"),
    }
}

/// Turns measurements into dials, one for each [`DialId`], in order.
pub fn tune(inputs: &Inputs) -> Vec<Tuned> {
    let mode = tool_format(inputs);
    let calls = if mode.value == "prompt" {
        inputs.prompt_tools
    } else {
        inputs.native_tools
    };
    vec![
        mode,
        prompt_style(inputs.instruction),
        long_chats(&inputs.recall),
        tool_set(calls),
        temperature(calls, inputs.json),
        self_check(inputs.instruction, inputs.json),
        handoff(),
    ]
}

/// Always asks, whatever was measured: the measurements decide when, not
/// whether, a bigger model is suggested.
fn handoff() -> Tuned {
    Tuned {
        evidence: String::new(),
        ..tuned(
            DialId::Handoff,
            DialId::Handoff.default_value(),
            "If a turn gets stuck, or needs something this model measured as weak at, the chat may offer a bigger model you have. Nothing switches without a yes.",
            0,
        )
    }
}

/// How the model did with the way of calling tools it uses here.
pub fn tool_calls(conn: &Connection, model: &str) -> AppResult<Tally> {
    let inputs = gather(conn, model)?;
    Ok(if active(conn, model)?.tool_mode == ToolMode::Prompt {
        inputs.prompt_tools
    } else {
        inputs.native_tools
    })
}

fn tool_format(i: &Inputs) -> Tuned {
    let id = DialId::ToolMode;
    let (native, prompt) = (i.native_tools, i.prompt_tools);
    let samples = native.total + prompt.total;
    if i.native_refused {
        return tuned(
            id,
            "prompt",
            "The server says this model has no built-in tool calling, so tools are described in the prompt.",
            samples.max(1),
        );
    }
    let missed = native.weak(SHAKY);
    if missed && prompt.solid() && prompt.rate() - native.rate() >= CLEAR_GAP {
        return tuned(
            id,
            "prompt",
            "It missed built-in tool calls in its probes, and did better with tools described in the prompt.",
            samples,
        );
    }
    let reason = match (native.total, missed) {
        (0, _) => "Tool calls haven't been measured, so this is the usual choice.",
        (_, true) if !prompt.solid() => {
            "It missed some built-in tool calls. The other way hasn't been measured enough to switch."
        }
        (_, true) => {
            "It missed some built-in tool calls, and describing tools in the prompt didn't clearly help."
        }
        (1, _) => "One probe isn't enough to change this, so this is the usual choice.",
        _ => "It made its built-in tool calls correctly in its probes.",
    };
    tuned(id, id.default_value(), reason, samples)
}

fn prompt_style(t: Tally) -> Tuned {
    let id = DialId::PromptStyle;
    if t.weak(WEAK_INSTRUCTIONS) {
        return tuned(
            id,
            "short",
            "It missed instructions in its probes, so it gets fewer and more direct rules.",
            t.total,
        );
    }
    let reason = match t.total {
        0 => "Following instructions hasn't been measured, so it gets the usual instructions.",
        1 => "One probe isn't enough to change this, so it gets the usual instructions.",
        _ => "It followed instructions well enough in its probes to use them all.",
    };
    tuned(id, id.default_value(), reason, t.total)
}

fn long_chats(recall: &[RecallAt]) -> Tuned {
    let id = DialId::Context;
    let share = |r: &RecallAt| f64::from(r.recalled) / f64::from(r.cells.max(1));
    if let Some(lost) = recall
        .iter()
        .find(|r| confidence(r.runs) == Confidence::Solid && share(r) < RECALL_OK)
    {
        return tuned(
            id,
            lost.size.max(EARLY_HISTORY).to_string(),
            format!(
                "It lost facts in prompts of about {} tokens, so older messages are summarized sooner.",
                thousands(lost.size)
            ),
            lost.runs,
        );
    }
    let runs = recall.iter().map(|r| r.runs).max().unwrap_or(0);
    let reason = match runs {
        0 => "How much it remembers hasn't been measured. A recall map in Lab measures it.".into(),
        1 => "One recall map isn't enough to change this.".into(),
        _ => format!(
            "It kept hold of facts in prompts of up to about {} tokens, the longest tried.",
            thousands(recall.last().map_or(0, |r| r.size))
        ),
    };
    tuned(id, id.default_value(), reason, runs)
}

fn tool_set(calls: Tally) -> Tuned {
    let id = DialId::ToolSet;
    if calls.weak(WEAK_TOOLS) {
        return tuned(
            id,
            "fewer",
            "It missed tool calls in its probes, so it has fewer tools to choose between.",
            calls.total,
        );
    }
    let reason = match calls.total {
        0 => "Tool calls haven't been measured, so it sees every tool.",
        1 => "One probe isn't enough to change this, so it sees every tool.",
        _ => "It called tools well enough in its probes to choose from them all.",
    };
    tuned(id, id.default_value(), reason, calls.total)
}

fn temperature(calls: Tally, json: Tally) -> Tuned {
    let id = DialId::Temperature;
    if calls.weak(SHAKY) || json.weak(SHAKY) {
        let (what, samples) = if calls.weak(SHAKY) {
            ("tool calls", calls.total)
        } else {
            ("the format it was asked for", json.total)
        };
        return tuned(
            id,
            STEADY_TEMPERATURE.to_string(),
            format!(
                "It missed {what} in its probes, so its replies are kept steadier when it uses tools."
            ),
            samples,
        );
    }
    let samples = calls.total.max(json.total);
    let reason = match samples {
        0 => "Nothing measured calls for a change.",
        1 => "One probe isn't enough to change this.",
        _ => "Its probes didn't call for a change.",
    };
    tuned(id, id.default_value(), reason, samples)
}

fn self_check(instruction: Tally, json: Tally) -> Tuned {
    let id = DialId::SelfCheck;
    let weak = [instruction, json]
        .into_iter()
        .find(|t| t.weak(MISSES_SOME));
    if let Some(t) = weak {
        return tuned(
            id,
            "on",
            "It missed some of what was asked in its probes, so it looks over its answer once. Answers take a little longer.",
            t.total,
        );
    }
    let samples = instruction.total.max(json.total);
    let reason = match samples {
        0 => "Following instructions hasn't been measured, so answers aren't held up for a check.",
        1 => "One probe isn't enough to change this.",
        _ => "It did what was asked in its probes, so a check would only cost time.",
    };
    tuned(id, id.default_value(), reason, samples)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub value: String,
    pub label: String,
}

/// One row of the panel.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dial {
    pub id: DialId,
    pub title: &'static str,
    pub value: String,
    pub label: String,
    pub reason: String,
    /// How much this rests on, in words. Empty for a value the person chose.
    pub evidence: String,
    pub confidence: Confidence,
    pub samples: u32,
    /// The person chose this value.
    pub custom: bool,
    /// What Reset goes back to.
    pub auto_label: String,
    pub choices: Vec<Choice>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelTuning {
    pub model: String,
    /// Something about this model has been measured on this machine.
    pub measured: bool,
    pub enabled: bool,
    /// Measurements moved at least one dial that is in use.
    pub tuned: bool,
    pub computed_at: String,
    pub dials: Vec<Dial>,
}

/// What a turn uses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Active {
    pub tool_mode: ToolMode,
    pub short_prompt: bool,
    pub fewer_tools: bool,
    /// Older messages are summarized once they pass this many tokens.
    pub history: Option<u32>,
    pub temperature: Option<f32>,
    /// Look over the answer once before the turn ends.
    pub self_check: bool,
    /// A bigger model may be suggested when this one falls short.
    pub handoff: bool,
}

struct Stored {
    enabled: bool,
    overrides: BTreeMap<DialId, String>,
    dials: Vec<Tuned>,
    measured: bool,
    source: String,
    computed_at: String,
}

fn load_stored(conn: &Connection, model: &str) -> AppResult<Option<Stored>> {
    Ok(conn
        .query_row(
            "SELECT enabled, overrides, dials, measured, source, computed_at
             FROM model_tuning WHERE model = ?1",
            params![model],
            |r| {
                Ok(Stored {
                    enabled: r.get(0)?,
                    overrides: serde_json::from_str(&r.get::<_, String>(1)?).unwrap_or_default(),
                    dials: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(),
                    measured: r.get(3)?,
                    source: r.get(4)?,
                    computed_at: r.get(5)?,
                })
            },
        )
        .optional()?)
}

/// The key that remembers a server refusing built-in tool calls. It is apart
/// from the person's own tool mode, so a fallback never looks like a choice.
fn refused_key(model: &str) -> String {
    format!("tool_mode_refused.{model}")
}

/// Records that the server refused built-in tool calls for `model`.
pub fn note_refusal(conn: &Connection, model: &str) -> AppResult<()> {
    db::set_setting(conn, &refused_key(model), "1")
}

/// Whether built-in tool calls were last refused, in a chat or in a probe.
pub fn native_refused(conn: &Connection, model: &str) -> AppResult<bool> {
    Ok(gather(conn, model)?.native_refused)
}

/// The person's tool mode, or the fallback a refusal left. Tuning aside.
pub fn chosen_tool_mode(conn: &Connection, model: &str) -> AppResult<ToolMode> {
    let saved = db::get_setting(conn, &tool_mode_key(model))?
        .and_then(|v| serde_json::from_value(Value::String(v)).ok())
        .unwrap_or(ToolMode::Auto);
    if saved == ToolMode::Auto && db::get_setting(conn, &refused_key(model))?.is_some() {
        return Ok(ToolMode::Prompt);
    }
    Ok(saved)
}

/// Saves the person's tool mode. Auto clears it, and tries built-in calls again.
pub fn choose_tool_mode(conn: &Connection, model: &str, mode: ToolMode) -> AppResult<()> {
    db::delete_setting(conn, &refused_key(model))?;
    let value = match mode {
        ToolMode::Auto => return db::delete_setting(conn, &tool_mode_key(model)),
        ToolMode::Native => "native",
        ToolMode::Prompt => "prompt",
    };
    db::set_setting(conn, &tool_mode_key(model), value)
}

/// Changes whenever the measurements behind a model's dials do.
fn source_stamp(conn: &Connection, model: &str) -> AppResult<String> {
    let count = |sql: &str| conn.query_row(sql, params![model], |r| r.get::<_, i64>(0));
    let probes = count("SELECT COUNT(*) FROM probe_results WHERE model = ?1")?;
    let prompt = count("SELECT COUNT(*) FROM prompt_tool_results WHERE model = ?1")?;
    let recall = count("SELECT COUNT(*) FROM recall_runs WHERE model = ?1")?;
    let refused = db::get_setting(conn, &refused_key(model))?.is_some();
    Ok(format!(
        "rules {RULES}, probes {probes}, prompt tool probes {prompt}, recall maps {recall}, refused {refused}"
    ))
}

fn gather(conn: &Connection, model: &str) -> AppResult<Inputs> {
    let mut inputs = Inputs {
        native_refused: db::get_setting(conn, &refused_key(model))?.is_some(),
        ..Inputs::default()
    };
    let mut stmt = conn.prepare(
        "SELECT r.category, r.passed, r.error FROM probe_results r
         JOIN probe_sessions s ON s.id = r.session_id
         WHERE r.model = ?1 AND r.category IN ('tool_calling', 'instruction_following', 'structured_output')
         ORDER BY s.created_at, r.rowid",
    )?;
    let rows = stmt.query_map(params![model], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, bool>(1)?,
            r.get::<_, Option<String>>(2)?,
        ))
    })?;
    // The latest tool probe settles it: a newer server may have learned to.
    let mut last_refused = None;
    for row in rows {
        let (category, passed, error) = row?;
        let tools = category == "tool_calling";
        if let Some(error) = error {
            if tools && crate::backend::is_tools_unsupported(&AppError::Other(error)) {
                last_refused = Some(true);
            }
            continue;
        }
        let tally = match category.as_str() {
            "tool_calling" => &mut inputs.native_tools,
            "instruction_following" => &mut inputs.instruction,
            _ => &mut inputs.json,
        };
        tally.total += 1;
        tally.passed += u32::from(passed);
        if tools {
            last_refused = Some(false);
        }
    }
    inputs.native_refused |= last_refused == Some(true);
    let (total, passed): (u32, u32) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(passed), 0) FROM prompt_tool_results
         WHERE model = ?1 AND error IS NULL",
        params![model],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    inputs.prompt_tools = Tally { passed, total };
    inputs.recall = recall_by_size(&crate::fingerprint::load_recall_runs(conn, model)?);
    Ok(inputs)
}

fn recall_by_size(runs: &[RecallRun]) -> Vec<RecallAt> {
    let sizes: BTreeSet<u32> = runs.iter().flat_map(|r| &r.cells).map(|c| c.size).collect();
    sizes
        .into_iter()
        .filter_map(|size| {
            let mut at = RecallAt {
                size,
                runs: 0,
                recalled: 0,
                cells: 0,
            };
            for run in runs {
                let cells: Vec<_> = run
                    .cells
                    .iter()
                    .filter(|c| c.size == size && c.error.is_none())
                    .collect();
                // A map stopped partway says too little about this length.
                if cells.len() < 3 {
                    continue;
                }
                at.runs += 1;
                at.cells += cells.len() as u32;
                at.recalled += cells.iter().filter(|c| c.recalled).count() as u32;
            }
            (at.runs > 0).then_some(at)
        })
        .collect()
}

/// The stored row, worked out again when the measurements have changed.
fn current(conn: &Connection, model: &str) -> AppResult<Stored> {
    let source = source_stamp(conn, model)?;
    let (enabled, overrides) = match load_stored(conn, model)? {
        Some(row) if row.source == source && row.dials.len() == DIAL_COUNT => return Ok(row),
        Some(row) => (row.enabled, row.overrides),
        None => (true, BTreeMap::new()),
    };
    let inputs = gather(conn, model)?;
    let fresh = Stored {
        enabled,
        overrides,
        dials: tune(&inputs),
        measured: inputs.measured(),
        source,
        computed_at: chrono::Utc::now().to_rfc3339(),
    };
    save(conn, model, &fresh)?;
    Ok(fresh)
}

fn save(conn: &Connection, model: &str, row: &Stored) -> AppResult<()> {
    conn.execute(
        "INSERT INTO model_tuning (model, enabled, overrides, dials, measured, source, computed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(model) DO UPDATE SET enabled = excluded.enabled, overrides = excluded.overrides,
            dials = excluded.dials, measured = excluded.measured, source = excluded.source,
            computed_at = excluded.computed_at",
        params![
            model,
            row.enabled,
            serde_json::to_string(&row.overrides).unwrap_or_else(|_| "{}".into()),
            serde_json::to_string(&row.dials).unwrap_or_else(|_| "[]".into()),
            row.measured,
            row.source,
            row.computed_at,
        ],
    )?;
    Ok(())
}

/// The value the person chose for a dial, whichever control they used.
fn chosen(conn: &Connection, model: &str, id: DialId, row: &Stored) -> AppResult<Option<String>> {
    if let Some(value) = row.overrides.get(&id) {
        return Ok(Some(value.clone()));
    }
    Ok(match id {
        DialId::ToolMode => {
            db::get_setting(conn, &tool_mode_key(model))?.filter(|v| DialId::ToolMode.accepts(v))
        }
        DialId::Temperature => db::get_setting(conn, &temperature_key(model))?
            .filter(|v| DialId::Temperature.accepts(v)),
        // A window set by hand is a choice about long chats, so the whole of
        // it is used.
        DialId::Context => db::get_setting(conn, &num_ctx_key(model))?.map(|_| "full".to_string()),
        DialId::PromptStyle | DialId::ToolSet | DialId::SelfCheck | DialId::Handoff => None,
    })
}

fn default_for(conn: &Connection, model: &str, id: DialId) -> AppResult<&'static str> {
    if id == DialId::ToolMode && db::get_setting(conn, &refused_key(model))?.is_some() {
        return Ok("prompt");
    }
    Ok(id.default_value())
}

pub fn view(conn: &Connection, model: &str) -> AppResult<ModelTuning> {
    let row = current(conn, model)?;
    let mut dials = Vec::new();
    let mut moved = false;
    for auto in &row.dials {
        let id = auto.id;
        let usual = default_for(conn, model, id)?;
        let auto_value = if row.enabled {
            auto.value.as_str()
        } else {
            usual
        };
        let picked = chosen(conn, model, id, &row)?;
        let custom = picked.is_some();
        let value = picked.unwrap_or_else(|| auto_value.to_string());
        moved |= !custom && row.enabled && value != id.default_value();
        let (reason, evidence) = if custom {
            ("You chose this.".to_string(), String::new())
        } else if row.enabled {
            (auto.reason.clone(), auto.evidence.clone())
        } else {
            (
                "Tuning is off, so this is the usual choice.".to_string(),
                String::new(),
            )
        };
        dials.push(Dial {
            id,
            title: id.title(),
            label: id.label(&value),
            value,
            reason,
            evidence,
            confidence: auto.confidence,
            samples: auto.samples,
            custom,
            auto_label: id.label(auto_value),
            choices: id
                .choices()
                .iter()
                .map(|v| Choice {
                    value: (*v).into(),
                    label: id.label(v),
                })
                .collect(),
        });
    }
    Ok(ModelTuning {
        model: model.to_string(),
        measured: row.measured,
        enabled: row.enabled,
        tuned: moved,
        computed_at: row.computed_at,
        dials,
    })
}

pub fn active(conn: &Connection, model: &str) -> AppResult<Active> {
    if crate::prove::baseline_arm() {
        return crate::prove::baseline_active(conn, model);
    }
    let row = current(conn, model)?;
    let value = |id: DialId| -> AppResult<String> {
        if let Some(v) = chosen(conn, model, id, &row)? {
            return Ok(v);
        }
        Ok(match row.dials.iter().find(|d| d.id == id) {
            Some(d) if row.enabled => d.value.clone(),
            _ => default_for(conn, model, id)?.to_string(),
        })
    };
    // Built-in calls picked by the rules stay on Auto, which can still fall
    // back when a server refuses them. Only the person's choice pins them.
    let tool_mode = match chosen_tool_mode(conn, model)? {
        ToolMode::Auto if value(DialId::ToolMode)? == "prompt" => ToolMode::Prompt,
        mode => mode,
    };
    Ok(Active {
        tool_mode,
        short_prompt: value(DialId::PromptStyle)? == "short",
        fewer_tools: value(DialId::ToolSet)? == "fewer",
        history: value(DialId::Context)?.parse().ok(),
        temperature: value(DialId::Temperature)?.parse().ok(),
        self_check: value(DialId::SelfCheck)? == "on",
        handoff: value(DialId::Handoff)? != "off",
    })
}

/// Sets a dial by hand, or gives it back to tuning with `None`. Dials that
/// already had a setting keep using it, so every control shows the same value.
pub fn set_dial(conn: &Connection, model: &str, id: DialId, value: Option<&str>) -> AppResult<()> {
    if let Some(v) = value
        && !id.accepts(v)
    {
        return Err(AppError::Other(format!(
            "{} can't be set to `{v}`",
            id.title()
        )));
    }
    let mut row = current(conn, model)?;
    row.overrides.remove(&id);
    match (id, value) {
        (DialId::ToolMode, v) => {
            let mode = match v {
                Some("prompt") => ToolMode::Prompt,
                Some(_) => ToolMode::Native,
                None => ToolMode::Auto,
            };
            choose_tool_mode(conn, model, mode)?;
        }
        (DialId::Temperature, Some("default")) => {
            db::delete_setting(conn, &temperature_key(model))?;
            row.overrides.insert(id, "default".into());
        }
        (DialId::Temperature, Some(t)) => db::set_setting(conn, &temperature_key(model), t)?,
        (DialId::Temperature, None) => db::delete_setting(conn, &temperature_key(model))?,
        (DialId::Context, None) => db::delete_setting(conn, &num_ctx_key(model))?,
        (_, Some(v)) => {
            row.overrides.insert(id, v.into());
        }
        (_, None) => {}
    }
    save(conn, model, &row)
}

pub fn set_enabled(conn: &Connection, model: &str, enabled: bool) -> AppResult<()> {
    let mut row = current(conn, model)?;
    row.enabled = enabled;
    save(conn, model, &row)
}

/// One tool probe run with the tools described in the prompt. Kept apart from
/// `probe_results`, so it doesn't count in the leaderboard or the fingerprint.
pub struct PromptToolResult {
    pub model: String,
    pub probe_id: String,
    pub passed: bool,
    pub detail: String,
    pub error: Option<String>,
}

pub fn save_prompt_results(
    conn: &Connection,
    session_id: &str,
    results: &[PromptToolResult],
) -> AppResult<()> {
    let now = chrono::Utc::now().to_rfc3339();
    for r in results {
        conn.execute(
            "INSERT INTO prompt_tool_results (id, session_id, model, probe_id, passed, detail, error, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                uuid::Uuid::new_v4().to_string(),
                session_id,
                r.model,
                r.probe_id,
                r.passed,
                r.detail,
                r.error,
                now
            ],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::RecallCell;

    const M: &str = "ollama::small";

    fn t(passed: u32, total: u32) -> Tally {
        Tally { passed, total }
    }

    fn values(inputs: &Inputs) -> Vec<String> {
        tune(inputs).into_iter().map(|d| d.value).collect()
    }

    fn dial(conn: &Connection, id: DialId) -> Dial {
        view(conn, M)
            .unwrap()
            .dials
            .into_iter()
            .find(|d| d.id == id)
            .unwrap()
    }

    fn probe(conn: &Connection, category: &str, passed: bool, error: Option<&str>) {
        let id = uuid::Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO probe_sessions (id, title, models, created_at) VALUES (?1, 't', '[]', ?2)",
            params![id, chrono::Utc::now().to_rfc3339()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO probe_results (id, session_id, probe_id, category, model, score, passed, latency_ms, output, detail, error)
             VALUES (?1, ?1, 'p', ?2, ?3, ?4, ?4, 1, '', '', ?5)",
            params![id, category, M, passed, error],
        )
        .unwrap();
    }

    fn prompt_probe(conn: &Connection, passed: bool) {
        save_prompt_results(
            conn,
            "s",
            &[PromptToolResult {
                model: M.into(),
                probe_id: "p".into(),
                passed,
                detail: String::new(),
                error: None,
            }],
        )
        .unwrap();
    }

    const DEFAULTS: [&str; 7] = ["native", "full", "full", "all", "default", "off", "ask"];

    #[test]
    fn unmeasured_and_strong_models_keep_the_defaults() {
        assert_eq!(values(&Inputs::default()), DEFAULTS);
        let strong = Inputs {
            native_tools: t(4, 4),
            prompt_tools: t(4, 4),
            instruction: t(3, 3),
            json: t(2, 2),
            recall: vec![RecallAt {
                size: 4096,
                runs: 2,
                recalled: 10,
                cells: 10,
            }],
            ..Inputs::default()
        };
        assert_eq!(values(&strong), DEFAULTS);
        assert_eq!(tune(&strong), tune(&strong));
    }

    #[test]
    fn one_sample_never_moves_a_dial() {
        let once = Inputs {
            native_tools: t(0, 1),
            prompt_tools: t(1, 1),
            instruction: t(0, 1),
            json: t(0, 1),
            recall: vec![RecallAt {
                size: 1024,
                runs: 1,
                recalled: 0,
                cells: 5,
            }],
            ..Inputs::default()
        };
        assert_eq!(values(&once), DEFAULTS);
        assert_eq!(tune(&once)[1].evidence, "Measured once");
    }

    #[test]
    fn a_weak_model_gets_gentler_settings_with_reasons() {
        let weak = Inputs {
            native_tools: t(0, 2),
            prompt_tools: t(1, 2),
            instruction: t(1, 3),
            json: t(2, 2),
            recall: vec![
                RecallAt {
                    size: 2048,
                    runs: 2,
                    recalled: 9,
                    cells: 10,
                },
                RecallAt {
                    size: 4096,
                    runs: 2,
                    recalled: 4,
                    cells: 10,
                },
            ],
            ..Inputs::default()
        };
        let dials = tune(&weak);
        assert_eq!(
            values(&weak),
            ["prompt", "short", "4608", "fewer", "0.2", "on", "ask"].map(String::from)
        );
        assert!(
            dials[2].reason.contains("4,100 tokens"),
            "{}",
            dials[2].reason
        );
        assert_eq!(dials[1].evidence, "Measured 3 times");
    }

    #[test]
    fn prompt_tools_need_a_clear_win_over_measured_native_calls() {
        let mode = |native, prompt| {
            values(&Inputs {
                native_tools: native,
                prompt_tools: prompt,
                ..Inputs::default()
            })
            .remove(0)
        };
        assert_eq!(mode(t(0, 2), t(0, 0)), "native");
        assert_eq!(mode(t(0, 2), t(0, 2)), "native");
        assert_eq!(mode(t(0, 2), t(1, 1)), "native");
        assert_eq!(mode(t(7, 8), t(8, 8)), "native");
        assert_eq!(mode(t(1, 2), t(2, 2)), "prompt");
    }

    #[test]
    fn a_steady_prompt_caller_is_not_treated_as_weak_at_tools() {
        let v = values(&Inputs {
            native_tools: t(0, 4),
            prompt_tools: t(4, 4),
            ..Inputs::default()
        });
        assert_eq!(
            v,
            ["prompt", "full", "full", "all", "default", "off", "ask"]
        );
    }

    #[test]
    fn dials_follow_new_measurements_and_skip_runs_that_failed_to_start() {
        let conn = db::open_in_memory().unwrap();
        assert!(!view(&conn, M).unwrap().measured);
        for _ in 0..3 {
            probe(
                &conn,
                "instruction_following",
                false,
                Some("connection refused"),
            );
        }
        assert!(!view(&conn, M).unwrap().measured);
        probe(&conn, "instruction_following", false, None);
        assert_eq!(dial(&conn, DialId::PromptStyle).value, "full");
        probe(&conn, "instruction_following", false, None);
        let now = view(&conn, M).unwrap();
        assert!(now.measured && now.tuned);
        assert!(active(&conn, M).unwrap().short_prompt);
    }

    #[test]
    fn a_refusal_is_not_the_persons_choice_and_a_later_success_clears_it() {
        let conn = db::open_in_memory().unwrap();
        probe(
            &conn,
            "tool_calling",
            false,
            Some("m does not support tools"),
        );
        assert_eq!(active(&conn, M).unwrap().tool_mode, ToolMode::Prompt);
        assert!(!dial(&conn, DialId::ToolMode).custom);
        probe(&conn, "tool_calling", true, None);
        assert_eq!(active(&conn, M).unwrap().tool_mode, ToolMode::Auto);

        note_refusal(&conn, M).unwrap();
        assert_eq!(chosen_tool_mode(&conn, M).unwrap(), ToolMode::Prompt);
        assert!(!dial(&conn, DialId::ToolMode).custom);
        set_enabled(&conn, M, false).unwrap();
        assert_eq!(active(&conn, M).unwrap().tool_mode, ToolMode::Prompt);
        assert_eq!(dial(&conn, DialId::ToolMode).value, "prompt");
        choose_tool_mode(&conn, M, ToolMode::Auto).unwrap();
        assert_eq!(chosen_tool_mode(&conn, M).unwrap(), ToolMode::Auto);
    }

    #[test]
    fn saved_settings_win_and_show_as_custom() {
        let conn = db::open_in_memory().unwrap();
        for _ in 0..2 {
            probe(&conn, "tool_calling", false, None);
            prompt_probe(&conn, true);
            probe(&conn, "structured_output", false, None);
        }
        let auto = active(&conn, M).unwrap();
        assert_eq!(auto.tool_mode, ToolMode::Prompt);
        assert_eq!(auto.temperature, Some(0.2));

        db::set_setting(&conn, &temperature_key(M), "0.9").unwrap();
        db::set_setting(&conn, &tool_mode_key(M), "native").unwrap();
        let mine = active(&conn, M).unwrap();
        assert_eq!(mine.temperature, Some(0.9));
        assert_eq!(mine.tool_mode, ToolMode::Native);
        let shown = dial(&conn, DialId::Temperature);
        assert!(shown.custom);
        assert_eq!(
            (shown.label.as_str(), shown.auto_label.as_str()),
            ("0.9", "0.2")
        );

        set_dial(&conn, M, DialId::Temperature, Some("default")).unwrap();
        assert_eq!(active(&conn, M).unwrap().temperature, None);
        assert!(dial(&conn, DialId::Temperature).custom);
        set_dial(&conn, M, DialId::Temperature, None).unwrap();
        set_dial(&conn, M, DialId::ToolMode, None).unwrap();
        assert_eq!(active(&conn, M).unwrap(), auto);
        assert!(set_dial(&conn, M, DialId::ToolMode, Some("loud")).is_err());
    }

    #[test]
    fn a_window_set_by_hand_is_used_whole() {
        let conn = db::open_in_memory().unwrap();
        for n in 0..2 {
            let cells = crate::tokens::RECALL_DEPTHS
                .iter()
                .map(|depth| RecallCell {
                    size: 4096,
                    depth: *depth,
                    recalled: false,
                    output: String::new(),
                    error: None,
                })
                .collect();
            let run = RecallRun {
                id: format!("r{n}"),
                model: M.into(),
                fact: "f".into(),
                created_at: "2026-12-01T00:00:00Z".into(),
                cancelled: false,
                cells,
            };
            crate::fingerprint::save_recall(&conn, &run).unwrap();
        }
        assert_eq!(active(&conn, M).unwrap().history, Some(EARLY_HISTORY));
        db::set_setting(&conn, &num_ctx_key(M), "32768").unwrap();
        assert_eq!(active(&conn, M).unwrap().history, None);
        assert!(dial(&conn, DialId::Context).custom);
    }

    #[test]
    fn turning_tuning_off_keeps_the_persons_dials() {
        let conn = db::open_in_memory().unwrap();
        for _ in 0..2 {
            probe(&conn, "instruction_following", false, None);
            probe(&conn, "tool_calling", false, None);
        }
        set_dial(&conn, M, DialId::ToolSet, Some("fewer")).unwrap();
        set_enabled(&conn, M, false).unwrap();
        let now = active(&conn, M).unwrap();
        assert!(!now.short_prompt && now.fewer_tools);
        assert!(!view(&conn, M).unwrap().tuned);
    }
}
