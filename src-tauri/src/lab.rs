//! Harness A/B lab. Two variants of one model differ in one dial, then the same
//! probes run under both. The scorecard reports the mean, the spread, and
//! whether the gap is larger than that spread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::backend::Client;
use crate::context::{self, GenParams};
use crate::error::{AppError, AppResult};
use crate::ollama::{ChatMessage, ToolCall};
use crate::probes::{self, Probe, ProbeTool};
use crate::prompt_tools;
use crate::subagent::{self, SubagentDef};
use crate::trace::{self, StepRequest, TraceStep};

const MIN_REPS: u32 = 1;
const MAX_REPS: u32 = 20;
pub const DEFAULT_REPS: u32 = 3;
/// Shared starting seed when the variant leaves seed unset and seed is not the dial.
const SEED_BASE: i64 = 10_001;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Dial {
    SystemPrompt,
    ToolMode,
    SchemaVerbosity,
    Temperature,
    TopP,
    TopK,
    Seed,
    NumPredict,
    NumCtx,
    Think,
    PlanFirst,
    Delegate,
    Skill,
}

impl Dial {
    pub fn label(self) -> &'static str {
        match self {
            Dial::SystemPrompt => "system prompt",
            Dial::ToolMode => "tool mode",
            Dial::SchemaVerbosity => "tool-schema verbosity",
            Dial::Temperature => "temperature",
            Dial::TopP => "top_p",
            Dial::TopK => "top_k",
            Dial::Seed => "seed",
            Dial::NumPredict => "num_predict",
            Dial::NumCtx => "context size",
            Dial::Think => "thinking",
            Dial::PlanFirst => "plan first",
            Dial::Delegate => "subagent",
            Dial::Skill => "skill",
        }
    }

    fn token(self) -> &'static str {
        match self {
            Dial::SystemPrompt => "systemPrompt",
            Dial::ToolMode => "toolMode",
            Dial::SchemaVerbosity => "schemaVerbosity",
            Dial::Temperature => "temperature",
            Dial::TopP => "topP",
            Dial::TopK => "topK",
            Dial::Seed => "seed",
            Dial::NumPredict => "numPredict",
            Dial::NumCtx => "numCtx",
            Dial::Think => "think",
            Dial::PlanFirst => "planFirst",
            Dial::Delegate => "delegate",
            Dial::Skill => "skill",
        }
    }

    fn parse(token: &str) -> Option<Self> {
        Some(match token {
            "systemPrompt" => Dial::SystemPrompt,
            "toolMode" => Dial::ToolMode,
            "schemaVerbosity" => Dial::SchemaVerbosity,
            "temperature" => Dial::Temperature,
            "topP" => Dial::TopP,
            "topK" => Dial::TopK,
            "seed" => Dial::Seed,
            "numPredict" => Dial::NumPredict,
            "numCtx" => Dial::NumCtx,
            "think" => Dial::Think,
            "planFirst" => Dial::PlanFirst,
            "delegate" => Dial::Delegate,
            "skill" => Dial::Skill,
            _ => return None,
        })
    }
}

const DIAL_ORDER: [Dial; 13] = [
    Dial::SystemPrompt,
    Dial::ToolMode,
    Dial::SchemaVerbosity,
    Dial::Temperature,
    Dial::TopP,
    Dial::TopK,
    Dial::Seed,
    Dial::NumPredict,
    Dial::NumCtx,
    Dial::Think,
    Dial::PlanFirst,
    Dial::Delegate,
    Dial::Skill,
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Variant {
    /// Empty keeps the probe's own system prompt.
    #[serde(default)]
    pub system_prompt: String,
    /// `native` or `prompt` (the `<tool_call>` format).
    #[serde(default = "native_mode")]
    pub tool_mode: String,
    /// `full` or `minimal`.
    #[serde(default = "full_schema")]
    pub schema_verbosity: String,
    #[serde(default)]
    pub temperature: f32,
    #[serde(default)]
    pub top_p: Option<f32>,
    #[serde(default)]
    pub top_k: Option<u32>,
    #[serde(default)]
    pub seed: Option<i64>,
    #[serde(default)]
    pub num_predict: Option<u32>,
    #[serde(default = "default_ctx")]
    pub num_ctx: u32,
    /// `None` leaves thinking to the model.
    #[serde(default = "think_off")]
    pub think: Option<bool>,
    /// Ask for a plan first, approve it as written, then run the probe.
    /// Off keeps the single-turn probe.
    #[serde(default)]
    pub plan_first: bool,
    /// Single agent (off) or delegating (on): the main model must hand the
    /// probe to a subagent that sees only its brief, in a clean context.
    #[serde(default)]
    pub delegate: bool,
    /// A library skill whose instructions join the system prompt. Empty
    /// means none. The A/B question: does this skill help this model?
    #[serde(default)]
    pub skill: String,
    /// The skill's text as it was when the experiment ran, so a re-run
    /// uses the same instructions even if the skill has changed since.
    #[serde(default)]
    pub skill_text: String,
}

fn native_mode() -> String {
    "native".into()
}
fn full_schema() -> String {
    "full".into()
}
fn default_ctx() -> u32 {
    4096
}
fn think_off() -> Option<bool> {
    Some(false)
}

impl Default for Variant {
    fn default() -> Self {
        Self {
            system_prompt: String::new(),
            tool_mode: native_mode(),
            schema_verbosity: full_schema(),
            temperature: 0.0,
            top_p: None,
            top_k: None,
            seed: None,
            num_predict: None,
            num_ctx: default_ctx(),
            think: think_off(),
            plan_first: false,
            delegate: false,
            skill: String::new(),
            skill_text: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Pairing {
    pub dial: Option<Dial>,
    pub differing: Vec<Dial>,
    pub confounded: bool,
}

impl Pairing {
    pub fn seed_is_dial(&self) -> bool {
        self.differing.contains(&Dial::Seed)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabSpec {
    #[serde(default)]
    pub id: Option<String>,
    pub model: String,
    pub variant_a: Variant,
    pub variant_b: Variant,
    #[serde(default)]
    pub allow_confounded: bool,
    #[serde(default = "default_reps")]
    pub repetitions: u32,
    pub probe_ids: Vec<String>,
    #[serde(default)]
    pub title: Option<String>,
}

fn default_reps() -> u32 {
    DEFAULT_REPS
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloneEdits {
    #[serde(default)]
    pub variant_a: Option<Variant>,
    #[serde(default)]
    pub variant_b: Option<Variant>,
    #[serde(default)]
    pub allow_confounded: Option<bool>,
    #[serde(default)]
    pub repetitions: Option<u32>,
    #[serde(default)]
    pub probe_ids: Option<Vec<String>>,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrialView {
    pub id: String,
    pub variant: String,
    pub probe_id: String,
    pub title: String,
    pub category: String,
    pub repetition: u32,
    pub passed: bool,
    pub score: f64,
    pub repair_rate: Option<f64>,
    pub tokens_per_second: Option<f64>,
    pub latency_ms: u64,
    pub prompt_tokens: Option<u64>,
    pub steps: u32,
    pub trace_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<StepRequest>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentView {
    pub id: String,
    pub title: String,
    pub model: String,
    pub model_digest: Option<String>,
    pub dial: Option<Dial>,
    pub differing: Vec<Dial>,
    pub confounded: bool,
    pub repetitions: u32,
    pub variant_a: Variant,
    pub variant_b: Variant,
    pub probe_ids: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    pub trials: Vec<TrialView>,
    #[serde(default = "crate::repro::Repro::unknown")]
    pub repro: crate::repro::Repro,
    pub estimate: crate::cost::CostEstimate,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentSummary {
    pub id: String,
    pub title: String,
    pub model: String,
    pub model_digest: Option<String>,
    pub dial: Option<Dial>,
    pub confounded: bool,
    pub repetitions: u32,
    pub created_at: String,
    pub updated_at: String,
    pub trial_count: u32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
#[allow(clippy::large_enum_variant)]
pub enum LabEvent {
    #[serde(rename_all = "camelCase")]
    Started {
        experiment_id: String,
        total: u32,
        /// What to stop it by in Running now. A stopped run sends no `Finished`.
        job_id: String,
    },
    TrialFinished {
        trial: TrialView,
    },
    Finished {
        experiment: ExperimentView,
    },
}

/// Mean and sample standard deviation. Spread is `None` when there is one value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spread {
    pub mean: f64,
    pub spread: Option<f64>,
    pub n: u32,
}

/// A cell is within noise when the mean ± spread ranges overlap, or when either
/// side has fewer than two repetitions. One run cannot show a spread.
pub fn within_noise(a: &[f64], b: &[f64]) -> (bool, &'static str) {
    if a.is_empty() || b.is_empty() {
        return (true, "no_data");
    }
    if a.len() < 2 || b.len() < 2 {
        return (true, "too_few");
    }
    let left = summarize(a);
    let right = summarize(b);
    let left_spread = left.spread.unwrap_or(0.0);
    let right_spread = right.spread.unwrap_or(0.0);
    let overlap = (left.mean - left_spread) <= (right.mean + right_spread)
        && (right.mean - right_spread) <= (left.mean + left_spread);
    if overlap {
        (true, "overlap")
    } else {
        (false, "clear")
    }
}

pub fn summarize(values: &[f64]) -> Spread {
    let n = values.len() as u32;
    if n == 0 {
        return Spread {
            mean: 0.0,
            spread: None,
            n: 0,
        };
    }
    let mean = values.iter().sum::<f64>() / f64::from(n);
    let spread = if n < 2 {
        None
    } else {
        let var = values
            .iter()
            .map(|value| {
                let d = value - mean;
                d * d
            })
            .sum::<f64>()
            / f64::from(n - 1);
        Some(var.sqrt())
    };
    Spread { mean, spread, n }
}

#[cfg(test)]
pub fn delta(a: &Spread, b: &Spread) -> Option<f64> {
    (a.n > 0 && b.n > 0).then_some(b.mean - a.mean)
}

#[cfg(test)]
#[derive(Debug, Clone)]
pub struct TrialSample {
    pub variant: String,
    pub probe_id: String,
    pub title: String,
    pub category: String,
    pub passed: bool,
    pub repair_rate: Option<f64>,
    pub tokens_per_second: Option<f64>,
    pub latency_ms: u64,
    pub prompt_tokens: Option<u64>,
    pub steps: u32,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MetricCell {
    pub mean_a: Option<f64>,
    pub spread_a: Option<f64>,
    pub n_a: u32,
    pub mean_b: Option<f64>,
    pub spread_b: Option<f64>,
    pub n_b: u32,
    pub delta: Option<f64>,
    pub within_noise: bool,
    /// `overlap`, `too_few`, `no_data`, or `clear`.
    pub noise: String,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreRow {
    pub id: String,
    pub title: String,
    /// `probe`, `category`, or `overall`.
    pub kind: String,
    pub pass_rate: MetricCell,
    pub repair_rate: MetricCell,
    pub tokens_per_second: MetricCell,
    pub latency_ms: MetricCell,
    pub prompt_tokens: MetricCell,
    pub steps: MetricCell,
}

#[cfg(test)]
pub fn scorecard(trials: &[TrialSample], probe_order: &[String]) -> Vec<ScoreRow> {
    let mut rows = Vec::new();
    let mut seen_probes = Vec::new();
    for id in probe_order {
        if trials.iter().any(|trial| &trial.probe_id == id) && !seen_probes.contains(id) {
            seen_probes.push(id.clone());
        }
    }
    for trial in trials {
        if !seen_probes.contains(&trial.probe_id) {
            seen_probes.push(trial.probe_id.clone());
        }
    }
    for id in &seen_probes {
        let title = trials
            .iter()
            .find(|trial| &trial.probe_id == id)
            .map(|trial| trial.title.clone())
            .unwrap_or_else(|| id.clone());
        rows.push(row_for(id, &title, "probe", trials, |trial| {
            &trial.probe_id == id
        }));
    }
    let mut categories = Vec::new();
    for trial in trials {
        if !categories.contains(&trial.category) {
            categories.push(trial.category.clone());
        }
    }
    for category in &categories {
        let title = probes::category_label(category);
        rows.push(row_for(
            &format!("category:{category}"),
            &title,
            "category",
            trials,
            |trial| &trial.category == category,
        ));
    }
    if !trials.is_empty() {
        rows.push(row_for("overall", "Overall", "overall", trials, |_| true));
    }
    rows
}

#[cfg(test)]
fn row_for(
    id: &str,
    title: &str,
    kind: &str,
    trials: &[TrialSample],
    keep: impl Fn(&TrialSample) -> bool,
) -> ScoreRow {
    let picked: Vec<&TrialSample> = trials.iter().filter(|trial| keep(trial)).collect();
    ScoreRow {
        id: id.to_string(),
        title: title.to_string(),
        kind: kind.to_string(),
        pass_rate: metric(&picked, |trial| Some(if trial.passed { 1.0 } else { 0.0 })),
        repair_rate: metric(&picked, |trial| trial.repair_rate),
        tokens_per_second: metric(&picked, |trial| trial.tokens_per_second),
        latency_ms: metric(&picked, |trial| Some(trial.latency_ms as f64)),
        prompt_tokens: metric(&picked, |trial| trial.prompt_tokens.map(|n| n as f64)),
        steps: metric(&picked, |trial| Some(f64::from(trial.steps))),
    }
}

#[cfg(test)]
fn metric(trials: &[&TrialSample], value: impl Fn(&TrialSample) -> Option<f64>) -> MetricCell {
    let a = side(trials, "a", &value);
    let b = side(trials, "b", &value);
    let (within, noise) = within_noise(&a, &b);
    let left = summarize(&a);
    let right = summarize(&b);
    MetricCell {
        mean_a: (left.n > 0).then_some(left.mean),
        spread_a: left.spread,
        n_a: left.n,
        mean_b: (right.n > 0).then_some(right.mean),
        spread_b: right.spread,
        n_b: right.n,
        delta: delta(&left, &right),
        within_noise: within,
        noise: noise.to_string(),
    }
}

#[cfg(test)]
fn side(
    trials: &[&TrialSample],
    variant: &str,
    value: &impl Fn(&TrialSample) -> Option<f64>,
) -> Vec<f64> {
    trials
        .iter()
        .filter(|trial| trial.variant == variant)
        .filter_map(|trial| value(trial))
        .collect()
}

pub fn differing_dials(a: &Variant, b: &Variant) -> Vec<Dial> {
    DIAL_ORDER
        .into_iter()
        .filter(|dial| !same_dial(*dial, a, b))
        .collect()
}

fn same_dial(dial: Dial, a: &Variant, b: &Variant) -> bool {
    match dial {
        Dial::SystemPrompt => a.system_prompt == b.system_prompt,
        Dial::ToolMode => a.tool_mode == b.tool_mode,
        Dial::SchemaVerbosity => a.schema_verbosity == b.schema_verbosity,
        Dial::Temperature => float_eq(a.temperature, b.temperature),
        Dial::TopP => float_opt_eq(a.top_p, b.top_p),
        Dial::TopK => a.top_k == b.top_k,
        Dial::Seed => a.seed == b.seed,
        Dial::NumPredict => a.num_predict == b.num_predict,
        Dial::NumCtx => a.num_ctx == b.num_ctx,
        Dial::Think => a.think == b.think,
        Dial::PlanFirst => a.plan_first == b.plan_first,
        Dial::Delegate => a.delegate == b.delegate,
        Dial::Skill => a.skill == b.skill,
    }
}

fn float_eq(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

fn float_opt_eq(a: Option<f32>, b: Option<f32>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(left), Some(right)) => float_eq(left, right),
        _ => false,
    }
}

pub fn validate_variant(variant: &Variant) -> AppResult<()> {
    if variant.tool_mode != "native" && variant.tool_mode != "prompt" {
        return Err(AppError::Other("tool mode must be native or prompt".into()));
    }
    if variant.schema_verbosity != "full" && variant.schema_verbosity != "minimal" {
        return Err(AppError::Other(
            "tool-schema verbosity must be full or minimal".into(),
        ));
    }
    if !variant.temperature.is_finite() || !(0.0..=2.0).contains(&variant.temperature) {
        return Err(AppError::Other(
            "temperature must be between 0 and 2".into(),
        ));
    }
    if let Some(value) = variant.top_p
        && !context::valid_top_p(value)
    {
        return Err(AppError::Other("top_p must be between 0 and 1".into()));
    }
    if let Some(value) = variant.top_k
        && !context::valid_top_k(value)
    {
        return Err(AppError::Other("top_k must be between 1 and 10000".into()));
    }
    if let Some(value) = variant.num_predict
        && !context::valid_num_predict(value)
    {
        return Err(AppError::Other(
            "num_predict must be between 1 and 131072".into(),
        ));
    }
    if !(512..=131_072).contains(&variant.num_ctx) {
        return Err(AppError::Other(
            "context size must be between 512 and 131072".into(),
        ));
    }
    if variant.system_prompt.chars().count() > 20_000 {
        return Err(AppError::Other("the system prompt is too long".into()));
    }
    if !variant.skill.is_empty() && variant.skill_text.trim().is_empty() {
        return Err(AppError::Other(format!(
            "the skill `{}` has no instructions. Pick a skill from the library.",
            variant.skill
        )));
    }
    if variant.skill_text.chars().count() > crate::skills::MAX_BODY_CHARS {
        return Err(AppError::Other(
            "the skill's instructions are too long".into(),
        ));
    }
    if variant.plan_first && variant.delegate {
        return Err(AppError::Other(
            "plan first and subagent cannot both be on in one variant".into(),
        ));
    }
    Ok(())
}

pub fn validate_pair(a: &Variant, b: &Variant, allow_confounded: bool) -> AppResult<Pairing> {
    validate_variant(a)?;
    validate_variant(b)?;
    let differing = differing_dials(a, b);
    if differing.is_empty() {
        return Err(AppError::Other(
            "A and B are the same. Change one dial so there is something to measure.".into(),
        ));
    }
    if differing.len() == 1 {
        return Ok(Pairing {
            dial: Some(differing[0]),
            differing,
            confounded: false,
        });
    }
    if allow_confounded {
        return Ok(Pairing {
            dial: None,
            differing,
            confounded: true,
        });
    }
    let names = differing
        .iter()
        .map(|dial| dial.label())
        .collect::<Vec<_>>()
        .join(", ");
    Err(AppError::Other(format!(
        "A and B differ in {names}. Change only one dial, so a result can be attributed to it. The confounded override allows more than one, and labels the result as confounded."
    )))
}

pub fn check_repetitions(repetitions: u32) -> AppResult<u32> {
    if !(MIN_REPS..=MAX_REPS).contains(&repetitions) {
        return Err(AppError::Other(format!(
            "repetitions must be between {MIN_REPS} and {MAX_REPS}"
        )));
    }
    Ok(repetitions)
}

/// When seed is the dial, each variant keeps the seed it was given.
/// Otherwise every repetition gets a different seed, and A and B share it.
pub fn repetition_seed(
    variant_seed: Option<i64>,
    repetition: u32,
    seed_is_dial: bool,
) -> Option<i64> {
    if seed_is_dial {
        return variant_seed;
    }
    Some(
        variant_seed
            .unwrap_or(SEED_BASE)
            .saturating_add(i64::from(repetition)),
    )
}

pub struct PreparedTurn {
    pub messages: Vec<ChatMessage>,
    pub tools: Option<Vec<Value>>,
    pub prompt_mode: bool,
    pub params: GenParams,
}

/// The probe's system prompt (or the variant's), with the variant's skill.
fn base_system(probe: &Probe, variant: &Variant) -> String {
    let mut system = if variant.system_prompt.trim().is_empty() {
        probe.system.clone()
    } else {
        variant.system_prompt.clone()
    };
    if !variant.skill.is_empty() && !variant.skill_text.trim().is_empty() {
        let section = format!(
            "# Skill: {}\n\n{}",
            variant.skill,
            variant.skill_text.trim()
        );
        system = if system.trim().is_empty() {
            section
        } else {
            format!("{}\n\n{section}", system.trim_end())
        };
    }
    system
}

/// Fills in each variant's skill text from the library. A spec that already
/// carries the text, such as a re-run, keeps it.
pub fn resolve_skills(spec: &mut LabSpec, data_dir: &std::path::Path) -> AppResult<()> {
    for variant in [&mut spec.variant_a, &mut spec.variant_b] {
        variant.skill = variant.skill.trim().to_string();
        if variant.skill.is_empty() {
            variant.skill_text.clear();
            continue;
        }
        if variant.skill_text.trim().is_empty() {
            variant.skill_text =
                crate::skills::library_body(data_dir, &variant.skill).ok_or_else(|| {
                    AppError::Other(format!(
                        "there is no skill named `{}` in the skills library",
                        variant.skill
                    ))
                })?;
        }
    }
    Ok(())
}

pub fn apply_variant(
    probe: &Probe,
    variant: &Variant,
    repetition: u32,
    seed_is_dial: bool,
) -> AppResult<PreparedTurn> {
    validate_variant(variant)?;
    let prompt_mode = variant.tool_mode == "prompt";
    let schemas = probe
        .tools
        .iter()
        .map(|tool| tool_schema(tool, &variant.schema_verbosity))
        .collect::<Vec<_>>();
    let mut system = base_system(probe, variant);
    if prompt_mode && !schemas.is_empty() {
        system.push_str(&prompt_tools::instructions(&schemas));
    }
    let mut messages = Vec::new();
    if !system.trim().is_empty() {
        messages.push(ChatMessage::text("system", system));
    }
    let images = probes::probe_images(probe).unwrap_or_default();
    messages.push(ChatMessage {
        images: (!images.is_empty()).then_some(images),
        ..ChatMessage::text("user", probes::render_prompt(probe))
    });
    let tools = if prompt_mode || schemas.is_empty() {
        None
    } else {
        Some(schemas)
    };
    let num_predict = variant.num_predict;
    let params = GenParams {
        num_ctx: variant.num_ctx,
        max_tokens: num_predict.unwrap_or(512),
        temperature: Some(variant.temperature),
        top_p: variant.top_p,
        top_k: variant.top_k,
        seed: repetition_seed(variant.seed, repetition, seed_is_dial),
        num_predict,
        think: variant.think,
        keep_alive: None,
        logprobs: true,
        format: None,
    };
    Ok(PreparedTurn {
        messages,
        tools,
        prompt_mode,
        params,
    })
}

fn tool_schema(tool: &ProbeTool, verbosity: &str) -> Value {
    let (description, parameters) = if verbosity == "minimal" {
        (String::new(), minify_parameters(&tool.parameters))
    } else {
        (tool.description.clone(), tool.parameters.clone())
    };
    serde_json::json!({
        "type": "function",
        "function": {
            "name": tool.name,
            "description": description,
            "parameters": parameters,
        }
    })
}

fn minify_parameters(params: &Value) -> Value {
    let Some(obj) = params.as_object() else {
        return serde_json::json!({"type": "object", "properties": {}});
    };
    let mut next = Map::new();
    if let Some(kind) = obj.get("type") {
        next.insert("type".into(), kind.clone());
    }
    if let Some(required) = obj.get("required") {
        next.insert("required".into(), required.clone());
    }
    if let Some(props) = obj.get("properties").and_then(Value::as_object) {
        let mut kept = Map::new();
        for (name, schema) in props {
            let mut prop = Map::new();
            if let Some(kind) = schema.get("type") {
                prop.insert("type".into(), kind.clone());
            }
            if let Some(choices) = schema.get("enum") {
                prop.insert("enum".into(), choices.clone());
            }
            kept.insert(name.clone(), Value::Object(prop));
        }
        next.insert("properties".into(), Value::Object(kept));
    }
    Value::Object(next)
}

pub struct TrialDraft {
    pub variant: String,
    pub probe_id: String,
    pub title: String,
    pub category: String,
    pub repetition: u32,
    pub passed: bool,
    pub score: f64,
    pub repair_rate: Option<f64>,
    pub tokens_per_second: Option<f64>,
    pub latency_ms: u64,
    pub prompt_tokens: Option<u64>,
    pub steps: u32,
    pub trace_steps: Vec<TraceStep>,
    pub request: Option<StepRequest>,
}

pub struct TrialInput<'a> {
    pub client: &'a Client,
    pub model_name: &'a str,
    pub model_key: &'a str,
    pub probe: &'a Probe,
    pub variant_label: &'a str,
    pub variant: &'a Variant,
    pub repetition: u32,
    pub seed_is_dial: bool,
    pub logprobs: bool,
}

/// Plan-first dial: the extra turn that asks for a plan before the probe runs.
pub const PLAN_REQUEST_PROMPT: &str =
    "Before you act, reply with a short numbered plan for this task. Do not call any tool yet.";
/// Plan-first dial: the Lab approves every plan as written, like an unattended run.
pub const PLAN_APPROVED_PROMPT: &str = "The plan is approved. Carry it out now.";

struct TurnOutput {
    result: AppResult<()>,
    text: String,
    calls: Vec<ToolCall>,
    stats: crate::ollama::TurnStats,
    latency_ms: u64,
    tokens_per_second: Option<f64>,
}

async fn stream_turn(
    input: &TrialInput<'_>,
    messages: &[ChatMessage],
    tools: Option<&[Value]>,
    params: &GenParams,
    prompt_mode: bool,
) -> TurnOutput {
    let cancel = AtomicBool::new(false);
    let mut text = String::new();
    let mut calls: Vec<ToolCall> = Vec::new();
    let mut stats = crate::ollama::TurnStats {
        logprobs_requested: params.logprobs,
        ..crate::ollama::TurnStats::default()
    };
    let started = Instant::now();
    let result = input
        .client
        .chat_stream(
            input.model_name,
            messages,
            tools,
            params,
            &cancel,
            |chunk| {
                if cancel.load(Ordering::SeqCst) {
                    return Err(AppError::Other("cancelled".into()));
                }
                stats.observe(&chunk);
                if let Some(message) = chunk.message {
                    if !message.content.is_empty() {
                        text.push_str(&message.content);
                    }
                    if let Some(more) = message.tool_calls {
                        calls.extend(more);
                    }
                }
                Ok(())
            },
        )
        .await;
    let latency_ms = started.elapsed().as_millis() as u64;
    let tokens_per_second = match (stats.eval_count, stats.eval_duration) {
        (Some(n), Some(ns)) if ns > 0 => Some(n as f64 / (ns as f64 / 1e9)),
        _ if latency_ms > 0 && !text.is_empty() => {
            let tokens = (text.chars().count() / 4).max(1) as f64;
            Some(tokens / (latency_ms as f64 / 1000.0))
        }
        _ => None,
    };
    if prompt_mode {
        let (_, parsed) = prompt_tools::parse(&text);
        if calls.is_empty() {
            calls = parsed;
        }
    }
    for call in &mut calls {
        call.normalize();
    }
    TurnOutput {
        result,
        text,
        calls,
        stats,
        latency_ms,
        tokens_per_second,
    }
}

fn abandoned_draft(
    input: &TrialInput<'_>,
    mut builder: trace::Builder,
    error: &str,
    tokens_per_second: Option<f64>,
    latency_ms: u64,
    prompt_tokens: u64,
) -> TrialDraft {
    builder.abandon_turn(error);
    let mut steps = builder.steps().to_vec();
    trace::annotate_recovery(&mut steps);
    let request = steps.iter().rev().find_map(|step| step.request.clone());
    TrialDraft {
        variant: input.variant_label.to_string(),
        probe_id: input.probe.id.clone(),
        title: input.probe.title.clone(),
        category: input.probe.category.clone(),
        repetition: input.repetition,
        passed: false,
        score: 0.0,
        repair_rate: None,
        tokens_per_second,
        latency_ms,
        prompt_tokens: Some(prompt_tokens),
        steps: 0,
        trace_steps: steps,
        request,
    }
}

pub async fn run_trial(input: TrialInput<'_>) -> TrialDraft {
    let prepared = match apply_variant(
        input.probe,
        input.variant,
        input.repetition,
        input.seed_is_dial,
    ) {
        Ok(prepared) => prepared,
        Err(err) => return failed_draft(&input, &err.to_string()),
    };
    let mut prepared = prepared;
    prepared.params.logprobs = input.logprobs;
    if input.variant.delegate {
        return run_delegated(&input, prepared).await;
    }
    let known: Vec<String> = input
        .probe
        .tools
        .iter()
        .map(|tool| tool.name.clone())
        .collect();
    let mut builder = trace::Builder::new(input.model_key);
    let tool_ref = prepared.tools.as_deref();
    let mut plan_latency = 0u64;
    let mut plan_tokens = 0u64;
    if input.variant.plan_first {
        // Plan, approve as written, execute. The planning turn has no tools, so
        // the only thing that differs from the plain run is the plan in history.
        let mut plan_messages = prepared.messages.clone();
        plan_messages.push(ChatMessage::text("user", PLAN_REQUEST_PROMPT));
        builder.begin_turn(
            &plan_messages,
            None,
            prepared.prompt_mode,
            &prepared.params,
            input.model_name,
            &known,
        );
        let planned = stream_turn(&input, &plan_messages, None, &prepared.params, false).await;
        plan_latency = planned.latency_ms;
        plan_tokens = prompt_tokens(&planned.stats, &plan_messages, None);
        if let Err(err) = planned.result {
            return abandoned_draft(
                &input,
                builder,
                &err.to_string(),
                planned.tokens_per_second,
                plan_latency,
                plan_tokens,
            );
        }
        let plan = crate::think::strip(&planned.text).trim().to_string();
        builder.end_turn(
            &plan,
            &[],
            planned.tokens_per_second,
            planned.latency_ms,
            &planned.stats,
        );
        prepared.messages = plan_messages;
        prepared.messages.push(ChatMessage::text("assistant", plan));
        prepared
            .messages
            .push(ChatMessage::text("user", PLAN_APPROVED_PROMPT));
    }
    builder.begin_turn(
        &prepared.messages,
        tool_ref,
        prepared.prompt_mode,
        &prepared.params,
        input.model_name,
        &known,
    );
    let run = stream_turn(
        &input,
        &prepared.messages,
        tool_ref,
        &prepared.params,
        prepared.prompt_mode,
    )
    .await;
    let latency_ms = plan_latency + run.latency_ms;
    let total_prompt_tokens = plan_tokens + prompt_tokens(&run.stats, &prepared.messages, tool_ref);
    if let Err(err) = run.result {
        return abandoned_draft(
            &input,
            builder,
            &err.to_string(),
            run.tokens_per_second,
            latency_ms,
            total_prompt_tokens,
        );
    }
    let calls = run.calls;
    let text = run.text;
    let score = probes::score_reply(input.probe, input.model_key, &text, &calls);
    let shown = if text.trim().is_empty() && !calls.is_empty() {
        calls
            .iter()
            .map(|call| format!("{} {}", call.function.name, call.function.arguments))
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        text
    };
    builder.end_turn(
        &shown,
        &calls,
        run.tokens_per_second,
        run.latency_ms,
        &run.stats,
    );
    let mut steps = builder.steps().to_vec();
    trace::annotate_recovery(&mut steps);
    let (failures, recovered) = repair_counts(&steps);
    let request = steps.iter().rev().find_map(|step| step.request.clone());
    TrialDraft {
        variant: input.variant_label.to_string(),
        probe_id: input.probe.id.clone(),
        title: input.probe.title.clone(),
        category: input.probe.category.clone(),
        repetition: input.repetition,
        passed: score.passed,
        score: score.score,
        repair_rate: (failures > 0).then_some(recovered as f64 / failures as f64),
        tokens_per_second: run.tokens_per_second,
        latency_ms,
        prompt_tokens: Some(total_prompt_tokens),
        steps: steps.iter().filter(|step| step.kind == "model").count() as u32,
        trace_steps: steps,
        request,
    }
}

/// Subagent dial: added to the main model's system prompt when it must delegate.
pub const DELEGATE_NOTE: &str = "\n\nYou work with a helper subagent. Do not answer and do not call any other tool yourself: hand the whole task to the helper with the delegate tool. The helper cannot see this conversation, only your brief, so put every detail it needs in the task: quote the text, numbers and constraints it must use, and say what form the answer should take.";

/// The one subagent the Lab offers: it gets the probe's tools.
fn lab_helper() -> SubagentDef {
    SubagentDef {
        name: "helper".into(),
        description: "Does the task you hand it, with the tools the task needs, and reports back."
            .into(),
        instructions: String::new(),
        model: String::new(),
        tools: Vec::new(),
        enabled: true,
    }
}

/// Subagent dial, on: the main model writes a brief with the delegate tool, a
/// helper answers from that brief alone (the probe's system prompt and tools,
/// none of the conversation), and then:
/// - if the helper called a tool, that call is scored, because in a real run
///   the helper is the one who acts;
/// - otherwise its report goes back to the main model, whose final answer is scored.
///
/// A main model that answers without delegating is scored on that answer.
async fn run_delegated(input: &TrialInput<'_>, prepared: PreparedTurn) -> TrialDraft {
    let probe = input.probe;
    let prompt_mode = prepared.prompt_mode;
    let params = prepared.params.clone();
    let helper = lab_helper();
    let helpers = std::slice::from_ref(&helper);
    let delegate_defs = vec![subagent::delegate_def(helpers)];

    let base = base_system(probe, input.variant);
    let mut main_system = format!("{}{DELEGATE_NOTE}", base.trim_end())
        .trim_start()
        .to_string();
    if prompt_mode {
        main_system.push_str(&prompt_tools::instructions(&delegate_defs));
    }
    let user = prepared
        .messages
        .iter()
        .find(|m| m.role == "user")
        .cloned()
        .unwrap_or_else(|| ChatMessage::text("user", probes::render_prompt(probe)));
    let main_messages = vec![ChatMessage::text("system", main_system), user];
    let main_tools = (!prompt_mode).then_some(delegate_defs.as_slice());
    let mut builder = trace::Builder::new(input.model_key);
    builder.begin_turn(
        &main_messages,
        main_tools,
        prompt_mode,
        &params,
        input.model_name,
        &[subagent::DELEGATE_TOOL.to_string()],
    );
    let first = stream_turn(input, &main_messages, main_tools, &params, prompt_mode).await;
    let mut latency = first.latency_ms;
    let mut tokens = prompt_tokens(&first.stats, &main_messages, main_tools);
    if let Err(err) = first.result {
        return abandoned_draft(
            input,
            builder,
            &err.to_string(),
            first.tokens_per_second,
            latency,
            tokens,
        );
    }
    builder.end_turn(
        &first.text,
        &first.calls,
        first.tokens_per_second,
        first.latency_ms,
        &first.stats,
    );
    let Some(call) = first
        .calls
        .iter()
        .find(|c| c.function.name == subagent::DELEGATE_TOOL)
        .cloned()
    else {
        builder.step(
            "subagent",
            "Did not delegate",
            "The main model answered without calling delegate, so its own reply is scored.",
            None,
        );
        return finished_draft(
            input,
            builder,
            &first.text,
            &first.calls,
            first.tokens_per_second,
            latency,
            tokens,
        );
    };
    let task = match subagent::parse_call(helpers, &call.function.arguments) {
        Ok((_, task)) => task,
        Err(message) => {
            builder.step("repair", "The delegate call was not usable", message, None);
            return finished_draft(input, builder, "", &[], None, latency, tokens);
        }
    };

    // The helper: the probe's own system prompt and tools, and the brief. Nothing else.
    let mut sub_messages: Vec<ChatMessage> = prepared
        .messages
        .iter()
        .filter(|m| m.role == "system")
        .cloned()
        .collect();
    sub_messages.push(ChatMessage::text("user", task.clone()));
    let sub_tools = prepared.tools.as_deref();
    let known: Vec<String> = probe.tools.iter().map(|t| t.name.clone()).collect();
    let mut sub_builder = trace::Builder::new(input.model_key);
    sub_builder.begin_turn(
        &sub_messages,
        sub_tools,
        prompt_mode,
        &params,
        input.model_name,
        &known,
    );
    let sub = stream_turn(input, &sub_messages, sub_tools, &params, prompt_mode).await;
    latency += sub.latency_ms;
    tokens += prompt_tokens(&sub.stats, &sub_messages, sub_tools);
    let sub_failed = sub.result.as_ref().err().map(|e| e.to_string());
    match &sub_failed {
        Some(err) => sub_builder.abandon_turn(err),
        None => sub_builder.end_turn(
            &sub.text,
            &sub.calls,
            sub.tokens_per_second,
            sub.latency_ms,
            &sub.stats,
        ),
    }
    let mut sub_steps = sub_builder.steps().to_vec();
    trace::annotate_recovery(&mut sub_steps);
    builder.nest(
        "subagent",
        "Subagent · helper",
        format!("Task:\n{task}"),
        Some(sub.latency_ms),
        sub_steps,
    );
    if let Some(err) = sub_failed {
        let mut steps = builder.steps().to_vec();
        trace::annotate_recovery(&mut steps);
        let mut draft = failed_draft(input, &err);
        draft.trace_steps = steps;
        draft.latency_ms = latency;
        draft.prompt_tokens = Some(tokens);
        return draft;
    }
    if !sub.calls.is_empty() {
        return finished_draft(
            input,
            builder,
            &sub.text,
            &sub.calls,
            sub.tokens_per_second,
            latency,
            tokens,
        );
    }

    // The report goes back to the main model, which gives the final answer.
    let report = subagent::report(&helper.name, &crate::think::strip(&sub.text), 0, 1);
    let mut relay = main_messages.clone();
    relay.push(ChatMessage {
        role: "assistant".into(),
        content: crate::think::strip(&first.text),
        tool_calls: Some(vec![call.clone()]),
        ..Default::default()
    });
    relay.push(ChatMessage {
        role: "tool".into(),
        content: report,
        tool_name: Some(subagent::DELEGATE_TOOL.into()),
        tool_call_id: call.id.clone(),
        ..Default::default()
    });
    let relay = if prompt_mode {
        prompt_tools::to_plain_history(relay)
    } else {
        relay
    };
    builder.begin_turn(&relay, None, false, &params, input.model_name, &[]);
    let last = stream_turn(input, &relay, None, &params, false).await;
    latency += last.latency_ms;
    tokens += prompt_tokens(&last.stats, &relay, None);
    if let Err(err) = last.result {
        return abandoned_draft(
            input,
            builder,
            &err.to_string(),
            last.tokens_per_second,
            latency,
            tokens,
        );
    }
    builder.end_turn(
        &last.text,
        &last.calls,
        last.tokens_per_second,
        last.latency_ms,
        &last.stats,
    );
    finished_draft(
        input,
        builder,
        &last.text,
        &last.calls,
        last.tokens_per_second,
        latency,
        tokens,
    )
}

/// Scores a reply whose turns are already in `builder`.
fn finished_draft(
    input: &TrialInput<'_>,
    builder: trace::Builder,
    text: &str,
    calls: &[ToolCall],
    tokens_per_second: Option<f64>,
    latency_ms: u64,
    prompt_tokens: u64,
) -> TrialDraft {
    let score = probes::score_reply(input.probe, input.model_key, text, calls);
    let mut steps = builder.steps().to_vec();
    trace::annotate_recovery(&mut steps);
    let (failures, recovered) = repair_counts(&steps);
    let request = steps.iter().rev().find_map(|step| step.request.clone());
    let model_steps = steps
        .iter()
        .map(|step| {
            u32::from(step.kind == "model")
                + step.children.iter().filter(|c| c.kind == "model").count() as u32
        })
        .sum();
    TrialDraft {
        variant: input.variant_label.to_string(),
        probe_id: input.probe.id.clone(),
        title: input.probe.title.clone(),
        category: input.probe.category.clone(),
        repetition: input.repetition,
        passed: score.passed,
        score: score.score,
        repair_rate: (failures > 0).then_some(recovered as f64 / failures as f64),
        tokens_per_second,
        latency_ms,
        prompt_tokens: Some(prompt_tokens),
        steps: model_steps,
        trace_steps: steps,
        request,
    }
}

fn failed_draft(input: &TrialInput<'_>, detail: &str) -> TrialDraft {
    let mut builder = trace::Builder::new(input.model_key);
    builder.step("repair", "The variant could not be applied", detail, None);
    TrialDraft {
        variant: input.variant_label.to_string(),
        probe_id: input.probe.id.clone(),
        title: input.probe.title.clone(),
        category: input.probe.category.clone(),
        repetition: input.repetition,
        passed: false,
        score: 0.0,
        repair_rate: None,
        tokens_per_second: None,
        latency_ms: 0,
        prompt_tokens: None,
        steps: 0,
        trace_steps: builder.steps().to_vec(),
        request: None,
    }
}

fn repair_counts(steps: &[TraceStep]) -> (u32, u32) {
    let mut failures = 0u32;
    let mut recovered = 0u32;
    for step in steps {
        if let Some(failure) = &step.failure {
            failures += 1;
            if failure.recovered == Some(true) {
                recovered += 1;
            }
        }
    }
    (failures, recovered)
}

fn prompt_tokens(
    stats: &crate::ollama::TurnStats,
    messages: &[ChatMessage],
    tools: Option<&[Value]>,
) -> u64 {
    if let Some(count) = stats.prompt_eval_count {
        return count;
    }
    let mut tokens = u64::from(context::estimate_messages(messages));
    if let Some(tools) = tools {
        tokens += u64::from(context::estimate_tokens(
            &serde_json::to_string(tools).unwrap_or_default(),
        ));
    }
    tokens
}

struct StoredExperiment {
    id: String,
    title: String,
    model: String,
    model_digest: Option<String>,
    dial: Option<Dial>,
    differing: Vec<Dial>,
    confounded: bool,
    repetitions: u32,
    variant_a: Variant,
    variant_b: Variant,
    probe_ids: Vec<String>,
    created_at: String,
    updated_at: String,
    repro: crate::repro::Repro,
}

#[allow(clippy::too_many_arguments)]
pub fn insert_experiment(
    conn: &Connection,
    id: &str,
    title: &str,
    model: &str,
    digest: Option<&str>,
    pairing: &Pairing,
    repetitions: u32,
    variant_a: &Variant,
    variant_b: &Variant,
    probe_ids: &[String],
) -> AppResult<()> {
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO lab_experiments (
            id, title, model, model_digest, dial, differing, confounded, repetitions,
            variant_a, variant_b, probe_ids, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            id,
            title,
            model,
            digest,
            pairing.dial.map(Dial::token),
            serde_json::to_string(
                &pairing
                    .differing
                    .iter()
                    .map(|dial| dial.token())
                    .collect::<Vec<_>>()
            )
            .unwrap_or_else(|_| "[]".into()),
            pairing.confounded as i64,
            repetitions,
            serde_json::to_string(variant_a).unwrap_or_else(|_| "{}".into()),
            serde_json::to_string(variant_b).unwrap_or_else(|_| "{}".into()),
            serde_json::to_string(probe_ids).unwrap_or_else(|_| "[]".into()),
            now,
            now,
        ],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn update_spec(
    conn: &Connection,
    id: &str,
    title: &str,
    digest: Option<&str>,
    pairing: &Pairing,
    repetitions: u32,
    variant_a: &Variant,
    variant_b: &Variant,
    probe_ids: &[String],
) -> AppResult<()> {
    let trial_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM lab_trials WHERE experiment_id = ?1",
        params![id],
        |row| row.get(0),
    )?;
    if trial_count > 0 {
        return Err(AppError::Other(
            "this experiment already has results. Clone it to change the dial, or rerun it as it is.".into(),
        ));
    }
    let now = chrono::Utc::now().to_rfc3339();
    let changed = conn.execute(
        "UPDATE lab_experiments SET title = ?2, model_digest = COALESCE(?3, model_digest),
            dial = ?4, differing = ?5, confounded = ?6, repetitions = ?7,
            variant_a = ?8, variant_b = ?9, probe_ids = ?10, updated_at = ?11
         WHERE id = ?1",
        params![
            id,
            title,
            digest,
            pairing.dial.map(Dial::token),
            serde_json::to_string(
                &pairing
                    .differing
                    .iter()
                    .map(|dial| dial.token())
                    .collect::<Vec<_>>()
            )
            .unwrap_or_else(|_| "[]".into()),
            pairing.confounded as i64,
            repetitions,
            serde_json::to_string(variant_a).unwrap_or_else(|_| "{}".into()),
            serde_json::to_string(variant_b).unwrap_or_else(|_| "{}".into()),
            serde_json::to_string(probe_ids).unwrap_or_else(|_| "[]".into()),
            now,
        ],
    )?;
    if changed == 0 {
        return Err(AppError::Other("that experiment is gone".into()));
    }
    Ok(())
}

pub fn insert_trial(conn: &Connection, experiment_id: &str, trial: &TrialView) -> AppResult<()> {
    conn.execute(
        "INSERT INTO lab_trials (
            id, experiment_id, variant, probe_id, title, category, repetition, passed, score,
            repair_rate, tokens_per_second, latency_ms, prompt_tokens, steps, trace_id
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            trial.id,
            experiment_id,
            trial.variant,
            trial.probe_id,
            trial.title,
            trial.category,
            trial.repetition,
            trial.passed as i64,
            trial.score,
            trial.repair_rate,
            trial.tokens_per_second,
            trial.latency_ms as i64,
            trial.prompt_tokens.map(|n| n as i64),
            trial.steps,
            trial.trace_id,
        ],
    )?;
    Ok(())
}

pub fn clear_trials(conn: &Connection, experiment_id: &str) -> AppResult<()> {
    conn.execute(
        "DELETE FROM lab_trials WHERE experiment_id = ?1",
        params![experiment_id],
    )?;
    conn.execute(
        "UPDATE lab_experiments SET updated_at = ?2 WHERE id = ?1",
        params![experiment_id, chrono::Utc::now().to_rfc3339()],
    )?;
    Ok(())
}

/// Takes back what a stopped run wrote: its trials and their traces, and the
/// experiment too when that run made it.
pub fn discard_run(conn: &Connection, experiment_id: &str, made_here: bool) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM harness_traces WHERE id IN
            (SELECT trace_id FROM lab_trials WHERE experiment_id = ?1)",
        params![experiment_id],
    )?;
    tx.execute(
        "DELETE FROM lab_trials WHERE experiment_id = ?1",
        params![experiment_id],
    )?;
    if made_here {
        tx.execute(
            "DELETE FROM lab_experiments WHERE id = ?1",
            params![experiment_id],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Puts an experiment's results back as they were before a rerun that was stopped.
pub fn put_back(conn: &Connection, before: &ExperimentView) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    for trial in &before.trials {
        insert_trial(&tx, &before.id, trial)?;
    }
    set_repro(&tx, &before.id, &before.repro)?;
    tx.execute(
        "UPDATE lab_experiments SET model_digest = ?2, updated_at = ?3 WHERE id = ?1",
        params![before.id, before.model_digest, before.updated_at],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn experiment_title(model: &str, pairing: &Pairing) -> String {
    let name = model.rsplit("::").next().unwrap_or(model);
    if pairing.confounded {
        format!(
            "{name} · confounded ({})",
            pairing
                .differing
                .iter()
                .map(|dial| dial.label())
                .collect::<Vec<_>>()
                .join(", ")
        )
    } else if let Some(dial) = pairing.dial {
        format!("{name} · {}", dial.label())
    } else {
        name.to_string()
    }
}

pub fn list_experiments(conn: &Connection) -> AppResult<Vec<ExperimentSummary>> {
    let mut stmt = conn.prepare(
        "SELECT e.id, e.title, e.model, e.model_digest, e.dial, e.confounded, e.repetitions,
                e.created_at, e.updated_at, COUNT(t.id)
         FROM lab_experiments e
         LEFT JOIN lab_trials t ON t.experiment_id = e.id
         GROUP BY e.id
         ORDER BY e.updated_at DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        let dial: Option<String> = row.get(4)?;
        let confounded: i64 = row.get(5)?;
        let count: i64 = row.get(9)?;
        Ok(ExperimentSummary {
            id: row.get(0)?,
            title: row.get(1)?,
            model: row.get(2)?,
            model_digest: row.get(3)?,
            dial: dial.as_deref().and_then(Dial::parse),
            confounded: confounded != 0,
            repetitions: row.get::<_, i64>(6)? as u32,
            created_at: row.get(7)?,
            updated_at: row.get(8)?,
            trial_count: count as u32,
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

/// What one experiment found about a single dial.
#[derive(Debug, Clone)]
pub struct Comparison {
    pub dial: Dial,
    pub variant_a: Variant,
    pub variant_b: Variant,
    /// Whether each test that ran passed.
    pub passed_a: Vec<bool>,
    pub passed_b: Vec<bool>,
}

/// A model's experiments that changed one dial and nothing else, newest first.
pub fn comparisons(conn: &Connection, model: &str) -> AppResult<Vec<Comparison>> {
    let mut stmt = conn.prepare(
        "SELECT id, dial, variant_a, variant_b FROM lab_experiments
         WHERE model = ?1 AND confounded = 0 ORDER BY updated_at DESC",
    )?;
    let rows = stmt.query_map(params![model], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
        ))
    })?;
    // A trial with no steps never reached the model.
    let mut trials = conn
        .prepare("SELECT variant, passed FROM lab_trials WHERE experiment_id = ?1 AND steps > 0")?;
    let mut out = Vec::new();
    for row in rows {
        let (id, dial, a, b) = row?;
        let (Some(dial), Ok(variant_a), Ok(variant_b)) = (
            dial.as_deref().and_then(Dial::parse),
            serde_json::from_str(&a),
            serde_json::from_str(&b),
        ) else {
            continue;
        };
        let (mut passed_a, mut passed_b) = (Vec::new(), Vec::new());
        let results = trials.query_map(params![id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?))
        })?;
        for result in results {
            let (variant, passed) = result?;
            if variant == "a" {
                passed_a.push(passed);
            } else {
                passed_b.push(passed);
            }
        }
        out.push(Comparison {
            dial,
            variant_a,
            variant_b,
            passed_a,
            passed_b,
        });
    }
    Ok(out)
}

pub fn get_experiment(conn: &Connection, id: &str) -> AppResult<ExperimentView> {
    let stored = load_row(conn, id)?;
    let trials = load_trials(conn, id)?;
    let estimate = experiment_estimate(conn, &trials);
    Ok(view_from(stored, trials, estimate))
}

fn experiment_estimate(conn: &Connection, trials: &[TrialView]) -> crate::cost::CostEstimate {
    let mut samples = Vec::new();
    for trial in trials {
        let steps = trial
            .trace_id
            .as_deref()
            .and_then(|id| crate::trace::get(conn, id).ok())
            .map(|view| view.steps)
            .unwrap_or_default();
        let mut timings = crate::trace::timing_samples(&steps);
        if crate::cost::prefer_model_duration(&timings).is_none() {
            samples.push(crate::cost::TimingSample {
                wall_ms: Some(trial.latency_ms),
                prompt_tokens: trial.prompt_tokens,
                passed: trial.passed,
                ..crate::cost::TimingSample::default()
            });
        } else {
            if let Some(first) = timings.first_mut() {
                first.passed = trial.passed;
                if first.prompt_tokens.is_none() {
                    first.prompt_tokens = trial.prompt_tokens;
                }
            }
            samples.extend(timings);
        }
    }
    crate::cost::stamp(conn, &samples)
}

pub fn clone_experiment(
    conn: &Connection,
    id: &str,
    edits: &CloneEdits,
) -> AppResult<ExperimentView> {
    let stored = load_row(conn, id)?;
    let variant_a = edits.variant_a.clone().unwrap_or(stored.variant_a);
    let variant_b = edits.variant_b.clone().unwrap_or(stored.variant_b);
    let allow = edits.allow_confounded.unwrap_or(stored.confounded);
    let pairing = validate_pair(&variant_a, &variant_b, allow)?;
    let repetitions = check_repetitions(edits.repetitions.unwrap_or(stored.repetitions))?;
    let probe_ids = edits.probe_ids.clone().unwrap_or(stored.probe_ids);
    if probe_ids.is_empty() {
        return Err(AppError::Other("pick at least one probe".into()));
    }
    let new_id = uuid::Uuid::new_v4().to_string();
    let title = edits
        .title
        .clone()
        .unwrap_or_else(|| experiment_title(&stored.model, &pairing));
    insert_experiment(
        conn,
        &new_id,
        &title,
        &stored.model,
        stored.model_digest.as_deref(),
        &pairing,
        repetitions,
        &variant_a,
        &variant_b,
        &probe_ids,
    )?;
    set_repro(conn, &new_id, &stored.repro)?;
    get_experiment(conn, &new_id)
}

fn load_row(conn: &Connection, id: &str) -> AppResult<StoredExperiment> {
    conn.query_row(
        "SELECT id, title, model, model_digest, dial, differing, confounded, repetitions,
                variant_a, variant_b, probe_ids, created_at, updated_at, repro
         FROM lab_experiments WHERE id = ?1",
        params![id],
        |row| {
            let dial: Option<String> = row.get(4)?;
            let differing: String = row.get(5)?;
            let confounded: i64 = row.get(6)?;
            let variant_a: String = row.get(8)?;
            let variant_b: String = row.get(9)?;
            let probe_ids: String = row.get(10)?;
            Ok(StoredExperiment {
                id: row.get(0)?,
                title: row.get(1)?,
                model: row.get(2)?,
                model_digest: row.get(3)?,
                dial: dial.as_deref().and_then(Dial::parse),
                differing: serde_json::from_str::<Vec<String>>(&differing)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|token| Dial::parse(token))
                    .collect(),
                confounded: confounded != 0,
                repetitions: row.get::<_, i64>(7)? as u32,
                variant_a: serde_json::from_str(&variant_a).unwrap_or_default(),
                variant_b: serde_json::from_str(&variant_b).unwrap_or_default(),
                probe_ids: serde_json::from_str(&probe_ids).unwrap_or_default(),
                created_at: row.get(11)?,
                updated_at: row.get(12)?,
                repro: crate::repro::repro_or_unknown(row.get(13)?),
            })
        },
    )
    .optional()?
    .ok_or_else(|| AppError::Other("that experiment is gone".into()))
}

fn load_trials(conn: &Connection, experiment_id: &str) -> AppResult<Vec<TrialView>> {
    let mut stmt = conn.prepare(
        "SELECT id, variant, probe_id, title, category, repetition, passed, score, repair_rate,
                tokens_per_second, latency_ms, prompt_tokens, steps, trace_id
         FROM lab_trials WHERE experiment_id = ?1
         ORDER BY probe_id, repetition, variant",
    )?;
    let rows = stmt.query_map(params![experiment_id], |row| {
        let prompt: Option<i64> = row.get(11)?;
        let trace_id: Option<String> = row.get(13)?;
        Ok(TrialView {
            id: row.get(0)?,
            variant: row.get(1)?,
            probe_id: row.get(2)?,
            title: row.get(3)?,
            category: row.get(4)?,
            repetition: row.get::<_, i64>(5)? as u32,
            passed: row.get::<_, i64>(6)? != 0,
            score: row.get(7)?,
            repair_rate: row.get(8)?,
            tokens_per_second: row.get(9)?,
            latency_ms: row.get::<_, i64>(10)? as u64,
            prompt_tokens: prompt.map(|n| n as u64),
            steps: row.get::<_, i64>(12)? as u32,
            trace_id,
            request: None,
        })
    })?;
    let mut trials = rows.collect::<Result<Vec<_>, _>>()?;
    for trial in &mut trials {
        trial.request = trial
            .trace_id
            .as_deref()
            .and_then(|id| trace::get(conn, id).ok())
            .and_then(|view| {
                view.steps
                    .into_iter()
                    .find(|step| step.kind == "model")
                    .and_then(|step| step.request)
            });
    }
    Ok(trials)
}

fn view_from(
    stored: StoredExperiment,
    trials: Vec<TrialView>,
    estimate: crate::cost::CostEstimate,
) -> ExperimentView {
    ExperimentView {
        id: stored.id,
        title: stored.title,
        model: stored.model,
        model_digest: stored.model_digest,
        dial: stored.dial,
        differing: stored.differing,
        confounded: stored.confounded,
        repetitions: stored.repetitions,
        variant_a: stored.variant_a,
        variant_b: stored.variant_b,
        probe_ids: stored.probe_ids,
        created_at: stored.created_at,
        updated_at: stored.updated_at,
        trials,
        repro: stored.repro,
        estimate,
    }
}

pub fn set_repro(conn: &Connection, id: &str, repro: &crate::repro::Repro) -> AppResult<()> {
    let body = serde_json::to_string(repro).unwrap_or_else(|_| "{}".into());
    conn.execute(
        "UPDATE lab_experiments SET repro = ?2 WHERE id = ?1",
        params![id, body],
    )?;
    Ok(())
}

pub fn draft_view(_experiment_id: &str, draft: &TrialDraft, trace_id: Option<String>) -> TrialView {
    TrialView {
        id: uuid::Uuid::new_v4().to_string(),
        variant: draft.variant.clone(),
        probe_id: draft.probe_id.clone(),
        title: draft.title.clone(),
        category: draft.category.clone(),
        repetition: draft.repetition,
        passed: draft.passed,
        score: draft.score,
        repair_rate: draft.repair_rate,
        tokens_per_second: draft.tokens_per_second,
        latency_ms: draft.latency_ms,
        prompt_tokens: draft.prompt_tokens,
        steps: draft.steps,
        trace_id,
        request: draft.request.clone(),
    }
}

pub fn trace_title(variant: &str, probe_title: &str, repetition: u32) -> String {
    let side = if variant == "a" { "A" } else { "B" };
    format!("{side} · {probe_title} · rep {}", repetition + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ollama::Ollama;

    fn weather() -> Probe {
        probes::bundled()
            .unwrap()
            .into_iter()
            .find(|probe| probe.id == "tools.weather")
            .unwrap()
    }

    fn changed(dial: Dial) -> Variant {
        let mut variant = Variant::default();
        match dial {
            Dial::SystemPrompt => variant.system_prompt = "Answer in one word.".into(),
            Dial::ToolMode => variant.tool_mode = "prompt".into(),
            Dial::SchemaVerbosity => variant.schema_verbosity = "minimal".into(),
            Dial::Temperature => variant.temperature = 0.8,
            Dial::TopP => variant.top_p = Some(0.9),
            Dial::TopK => variant.top_k = Some(20),
            Dial::Seed => variant.seed = Some(42),
            Dial::NumPredict => variant.num_predict = Some(64),
            Dial::NumCtx => variant.num_ctx = 2048,
            Dial::Think => variant.think = Some(true),
            Dial::PlanFirst => variant.plan_first = true,
            Dial::Delegate => variant.delegate = true,
            Dial::Skill => {
                variant.skill = "terse".into();
                variant.skill_text = "Answer in as few words as you can.".into();
            }
        }
        variant
    }

    #[test]
    fn one_dial_is_required_unless_the_run_is_marked_confounded() {
        let a = Variant::default();
        let same = a.clone();
        assert!(validate_pair(&a, &same, false).is_err());
        let b = changed(Dial::Temperature);
        let pairing = validate_pair(&a, &b, false).unwrap();
        assert_eq!(pairing.dial, Some(Dial::Temperature));
        assert!(!pairing.confounded);
        let mut both = b.clone();
        both.top_p = Some(0.5);
        let err = validate_pair(&a, &both, false).unwrap_err();
        assert!(err.to_string().contains("only one dial"), "{err}");
        let mixed = validate_pair(&a, &both, true).unwrap();
        assert!(mixed.confounded);
        assert!(mixed.dial.is_none());
        assert_eq!(mixed.differing.len(), 2);
    }

    #[test]
    fn repetitions_share_a_seed_unless_seed_is_the_dial() {
        assert_eq!(repetition_seed(None, 0, false), Some(SEED_BASE));
        assert_eq!(repetition_seed(None, 1, false), Some(SEED_BASE + 1));
        assert_eq!(repetition_seed(Some(7), 2, false), Some(9));
        assert_eq!(
            repetition_seed(None, 1, false),
            repetition_seed(None, 1, false)
        );
        assert_eq!(repetition_seed(Some(42), 2, true), Some(42));
        assert_eq!(repetition_seed(None, 2, true), None);
        assert!(check_repetitions(0).is_err());
        assert_eq!(check_repetitions(3).unwrap(), 3);
    }

    #[test]
    fn aggregation_reports_mean_spread_delta_and_overlap() {
        let latency = |variant: &str, value: u64| TrialSample {
            variant: variant.into(),
            probe_id: "latency.one".into(),
            title: "Latency".into(),
            category: "latency".into(),
            passed: true,
            repair_rate: None,
            tokens_per_second: Some(10.0),
            latency_ms: value,
            prompt_tokens: Some(80),
            steps: 1,
        };
        let mut trials = vec![
            latency("a", 100),
            latency("a", 110),
            latency("a", 90),
            latency("b", 200),
            latency("b", 210),
            latency("b", 190),
        ];
        let rows = scorecard(&trials, &["latency.one".into()]);
        let overall = rows.iter().find(|row| row.kind == "overall").unwrap();
        let cell = &overall.latency_ms;
        assert!((cell.mean_a.unwrap() - 100.0).abs() < 1e-9);
        assert!((cell.spread_a.unwrap() - 10.0).abs() < 1e-9);
        assert!((cell.mean_b.unwrap() - 200.0).abs() < 1e-9);
        assert!((cell.delta.unwrap() - 100.0).abs() < 1e-9);
        assert!(!cell.within_noise);
        assert_eq!(cell.noise, "clear");

        trials.push(TrialSample {
            variant: "a".into(),
            probe_id: "tools.weather".into(),
            title: "Weather".into(),
            category: "tool_calling".into(),
            passed: true,
            repair_rate: Some(1.0),
            tokens_per_second: None,
            latency_ms: 1,
            prompt_tokens: Some(40),
            steps: 1,
        });
        let pass = vec![
            pass_trial("a", true),
            pass_trial("a", true),
            pass_trial("a", false),
            pass_trial("b", true),
            pass_trial("b", true),
            pass_trial("b", true),
        ];
        let card = scorecard(&pass, &["tools.weather".into()]);
        let probe = card.iter().find(|row| row.id == "tools.weather").unwrap();
        assert!((probe.pass_rate.mean_a.unwrap() - (2.0 / 3.0)).abs() < 1e-9);
        assert!((probe.pass_rate.mean_b.unwrap() - 1.0).abs() < 1e-9);
        assert!((probe.pass_rate.spread_a.unwrap() - (1.0_f64 / 3.0).sqrt()).abs() < 1e-9);
        assert!(probe.pass_rate.within_noise);
        assert_eq!(probe.pass_rate.noise, "overlap");
        let one = scorecard(
            &[pass[0].clone(), pass[3].clone()],
            &["tools.weather".into()],
        );
        let single = one.iter().find(|row| row.id == "tools.weather").unwrap();
        assert_eq!(single.pass_rate.n_a, 1);
        assert_eq!(single.pass_rate.n_b, 1);
        assert_eq!(single.pass_rate.noise, "too_few");
        assert!(single.pass_rate.within_noise);
    }

    fn pass_trial(variant: &str, passed: bool) -> TrialSample {
        TrialSample {
            variant: variant.into(),
            probe_id: "tools.weather".into(),
            title: "Weather".into(),
            category: "tool_calling".into(),
            passed,
            repair_rate: None,
            tokens_per_second: None,
            latency_ms: 10,
            prompt_tokens: Some(20),
            steps: 1,
        }
    }

    #[test]
    fn experiments_persist_and_clone_can_swap_the_dial() {
        let conn = crate::db::open_in_memory().unwrap();
        let a = Variant::default();
        let b = changed(Dial::Temperature);
        let pairing = validate_pair(&a, &b, false).unwrap();
        insert_experiment(
            &conn,
            "exp-1",
            "qwen · temperature",
            "ollama::qwen",
            Some("sha256:abc"),
            &pairing,
            3,
            &a,
            &b,
            &["tools.weather".into()],
        )
        .unwrap();
        insert_trial(
            &conn,
            "exp-1",
            &TrialView {
                id: "t1".into(),
                variant: "a".into(),
                probe_id: "tools.weather".into(),
                title: "Call the weather tool".into(),
                category: "tool_calling".into(),
                repetition: 0,
                passed: true,
                score: 1.0,
                repair_rate: None,
                tokens_per_second: Some(12.0),
                latency_ms: 40,
                prompt_tokens: Some(30),
                steps: 1,
                trace_id: None,
                request: None,
            },
        )
        .unwrap();
        let loaded = get_experiment(&conn, "exp-1").unwrap();
        assert_eq!(loaded.model_digest.as_deref(), Some("sha256:abc"));
        assert_eq!(loaded.dial, Some(Dial::Temperature));
        assert_eq!(loaded.trials.len(), 1);
        assert_eq!(loaded.repetitions, 3);
        let mut swapped = b.clone();
        swapped.temperature = 0.2;
        let clone = clone_experiment(
            &conn,
            "exp-1",
            &CloneEdits {
                variant_b: Some(swapped),
                title: Some("qwen · temperature 0.2".into()),
                ..CloneEdits::default()
            },
        )
        .unwrap();
        assert_ne!(clone.id, "exp-1");
        assert!(clone.trials.is_empty());
        assert!((clone.variant_b.temperature - 0.2).abs() < 1e-4);
        assert_eq!(clone.model_digest.as_deref(), Some("sha256:abc"));
        assert_eq!(get_experiment(&conn, "exp-1").unwrap().trials.len(), 1);
        clear_trials(&conn, "exp-1").unwrap();
        assert!(get_experiment(&conn, "exp-1").unwrap().trials.is_empty());
        assert_eq!(list_experiments(&conn).unwrap().len(), 2);
    }

    async fn fake_ollama() -> (String, std::sync::Arc<std::sync::Mutex<String>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let seen2 = seen.clone();
        tokio::spawn(async move {
            loop {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 16384];
                loop {
                    let n = sock.read(&mut chunk).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf);
                    if let Some(header) = text.find("\r\n\r\n") {
                        let len = text[..header]
                            .lines()
                            .find_map(|line| {
                                line.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|value| value.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if buf.len() >= header + 4 + len {
                            *seen2.lock().unwrap() =
                                String::from_utf8_lossy(&buf[header + 4..header + 4 + len])
                                    .into_owned();
                            break;
                        }
                    }
                }
                let body = "{\"message\":{\"role\":\"assistant\",\"content\":\"ok\",\"tool_calls\":[{\"function\":{\"name\":\"get_weather\",\"arguments\":{\"city\":\"Paris\"}}}]},\"done\":true,\"eval_count\":8,\"eval_duration\":200000000,\"prompt_eval_count\":55}\n";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
        });
        (format!("http://{addr}"), seen)
    }

    #[tokio::test]
    async fn every_dial_changes_the_request_the_fake_server_receives() {
        let probe = weather();
        let base = Variant::default();
        for dial in DIAL_ORDER {
            let variant = changed(dial);
            let pairing = validate_pair(&base, &variant, false).unwrap();
            assert_eq!(pairing.dial, Some(dial));
            let (url, seen) = fake_ollama().await;
            let client = Client::Ollama(Ollama::new(url));
            let draft = run_trial(TrialInput {
                client: &client,
                model_name: "qwen",
                model_key: "ollama::qwen",
                probe: &probe,
                variant_label: "b",
                variant: &variant,
                repetition: 0,
                seed_is_dial: pairing.seed_is_dial(),
                logprobs: true,
            })
            .await;
            assert!(draft.request.is_some(), "{dial:?}");
            let body: Value = serde_json::from_str(&seen.lock().unwrap()).unwrap();
            match dial {
                Dial::SystemPrompt => {
                    assert_eq!(body["messages"][0]["content"], "Answer in one word.");
                }
                Dial::ToolMode => {
                    assert!(body.get("tools").is_none(), "{body}");
                    let system = body["messages"][0]["content"].as_str().unwrap();
                    assert!(system.contains("<tool_call>"), "{system}");
                }
                Dial::SchemaVerbosity => {
                    let tools = body["tools"].to_string();
                    assert!(!tools.contains("Look up the current weather"), "{tools}");
                    assert!(tools.contains("get_weather"));
                }
                Dial::Temperature => assert_eq!(body["options"]["temperature"], 0.8),
                Dial::TopP => assert_eq!(body["options"]["top_p"], 0.9),
                Dial::TopK => assert_eq!(body["options"]["top_k"], 20),
                Dial::Seed => assert_eq!(body["options"]["seed"], 42),
                Dial::NumPredict => assert_eq!(body["options"]["num_predict"], 64),
                Dial::NumCtx => assert_eq!(body["options"]["num_ctx"], 2048),
                Dial::Think => assert_eq!(body["think"], true),
                Dial::PlanFirst => {
                    let messages = body["messages"].as_array().unwrap();
                    let roles: Vec<&str> = messages
                        .iter()
                        .map(|m| m["role"].as_str().unwrap())
                        .collect();
                    assert_eq!(roles[roles.len() - 3..], ["user", "assistant", "user"]);
                    assert_eq!(messages.last().unwrap()["content"], PLAN_APPROVED_PROMPT);
                    assert!(body.get("tools").is_some(), "{body}");
                    assert_eq!(draft.steps, 2);
                }
                Dial::Delegate => {
                    // The fake model never delegates, so its own reply is scored.
                    let tools = body["tools"].to_string();
                    assert!(tools.contains("\"delegate\""), "{tools}");
                    assert!(!tools.contains("get_weather"), "{tools}");
                    let system = body["messages"][0]["content"].as_str().unwrap();
                    assert!(system.contains(DELEGATE_NOTE.trim()), "{system}");
                    assert_eq!(draft.steps, 1);
                }
                Dial::Skill => {
                    let system = body["messages"][0]["content"].as_str().unwrap();
                    assert!(system.contains("# Skill: terse"), "{system}");
                }
            }
            if dial != Dial::Seed {
                assert_eq!(body["options"]["seed"], SEED_BASE);
            }
            assert!(draft.request.is_some());
        }
    }

    #[test]
    fn minimal_schemas_drop_descriptions_and_keep_types() {
        let probe = weather();
        let variant = Variant {
            schema_verbosity: "minimal".into(),
            ..Variant::default()
        };
        let prepared = apply_variant(&probe, &variant, 0, false).unwrap();
        let tools = prepared.tools.unwrap();
        assert_eq!(tools[0]["function"]["description"], "");
        assert_eq!(
            tools[0]["function"]["parameters"]["properties"]["city"]["type"],
            "string"
        );
        assert!(
            tools[0]["function"]["parameters"]["properties"]["city"]
                .get("description")
                .is_none()
        );
    }
    async fn fake_ollama_seq(
        bodies: Vec<String>,
    ) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen2 = seen.clone();
        tokio::spawn(async move {
            for body in bodies {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 16384];
                loop {
                    let n = sock.read(&mut chunk).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf);
                    if let Some(header) = text.find("\r\n\r\n") {
                        let len = text[..header]
                            .lines()
                            .find_map(|line| {
                                line.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|value| value.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if buf.len() >= header + 4 + len {
                            seen2.lock().unwrap().push(
                                String::from_utf8_lossy(&buf[header + 4..header + 4 + len])
                                    .into_owned(),
                            );
                            break;
                        }
                    }
                }
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
        });
        (format!("http://{addr}"), seen)
    }

    fn call_body(name: &str, args: Value) -> String {
        let body = serde_json::json!({
            "message": {"role": "assistant", "content": "", "tool_calls": [{"function": {"name": name, "arguments": args}}]},
            "done": true,
            "prompt_eval_count": 40
        });
        format!("{body}\n")
    }

    fn text_body(text: &str) -> String {
        let body = serde_json::json!({"message": {"role": "assistant", "content": text}, "done": true, "prompt_eval_count": 30});
        format!("{body}\n")
    }

    async fn delegated_trial(probe: &Probe, bodies: Vec<String>) -> (TrialDraft, Vec<String>) {
        let (url, seen) = fake_ollama_seq(bodies).await;
        let client = Client::Ollama(Ollama::new(url));
        let variant = Variant {
            delegate: true,
            ..Variant::default()
        };
        let draft = run_trial(TrialInput {
            client: &client,
            model_name: "qwen",
            model_key: "ollama::qwen",
            probe,
            variant_label: "b",
            variant: &variant,
            repetition: 0,
            seed_is_dial: false,
            logprobs: false,
        })
        .await;
        let seen = seen.lock().unwrap().clone();
        (draft, seen)
    }

    #[tokio::test]
    async fn a_delegated_tool_probe_scores_the_helpers_call() {
        let probe = weather();
        let (draft, seen) = delegated_trial(
            &probe,
            vec![
                call_body(
                    "delegate",
                    serde_json::json!({"agent": "helper", "task": "Look up the current weather in Paris with get_weather."}),
                ),
                call_body("get_weather", serde_json::json!({"city": "Paris"})),
            ],
        )
        .await;
        assert_eq!(seen.len(), 2);
        let helper: Value = serde_json::from_str(&seen[1]).unwrap();
        let user = helper["messages"].as_array().unwrap().last().unwrap()["content"]
            .as_str()
            .unwrap()
            .to_string();
        // Clean context: the brief, not the probe's own prompt.
        assert_eq!(
            user,
            "Look up the current weather in Paris with get_weather."
        );
        assert!(helper["tools"].to_string().contains("get_weather"));
        assert!(!helper["tools"].to_string().contains("delegate"));
        assert!(
            draft.passed,
            "{:?}",
            draft.trace_steps.last().map(|s| &s.body)
        );
        assert_eq!(draft.steps, 2);
        assert_eq!(draft.prompt_tokens, Some(80));
        let nested = draft
            .trace_steps
            .iter()
            .find(|s| s.kind == "subagent")
            .unwrap();
        assert_eq!(
            nested.children.iter().filter(|s| s.kind == "model").count(),
            1
        );
    }

    #[tokio::test]
    async fn a_delegated_text_probe_relays_the_report_and_scores_the_main_answer() {
        let probe = probes::bundled()
            .unwrap()
            .into_iter()
            .find(|p| matches!(p.expect, probes::Expect::Number { .. }))
            .unwrap();
        let probes::Expect::Number { value, .. } = probe.expect else {
            unreachable!()
        };
        let (draft, seen) = delegated_trial(
            &probe,
            vec![
                call_body(
                    "delegate",
                    serde_json::json!({"task": "Work this out and give the number."}),
                ),
                text_body(&format!("The answer is {value}.")),
                text_body(&format!("{value}")),
            ],
        )
        .await;
        assert_eq!(seen.len(), 3);
        assert!(
            seen[2].contains("Report from subagent `helper`"),
            "{}",
            seen[2]
        );
        let last: Value = serde_json::from_str(&seen[2]).unwrap();
        assert!(last.get("tools").is_none());
        assert!(draft.passed);
        assert_eq!(draft.steps, 3);
    }

    #[test]
    fn plan_first_and_subagent_cannot_share_a_variant() {
        let both = Variant {
            plan_first: true,
            delegate: true,
            ..Variant::default()
        };
        assert!(validate_variant(&both).is_err());
    }

    #[test]
    fn the_skill_dial_adds_the_skill_to_the_system_prompt() {
        let probe = weather();
        let plain = apply_variant(&probe, &Variant::default(), 0, false).unwrap();
        let skilled = apply_variant(&probe, &changed(Dial::Skill), 0, false).unwrap();
        let sys = |p: &PreparedTurn| {
            p.messages
                .iter()
                .find(|m| m.role == "system")
                .map(|m| m.content.clone())
                .unwrap_or_default()
        };
        assert!(!sys(&plain).contains("# Skill: terse"));
        assert!(sys(&skilled).contains("# Skill: terse\n\nAnswer in as few words"));
        assert!(sys(&skilled).starts_with(sys(&plain).trim_end()));
        let pairing = validate_pair(&Variant::default(), &changed(Dial::Skill), false).unwrap();
        assert_eq!(pairing.dial, Some(Dial::Skill));
        let empty = Variant {
            skill: "missing".into(),
            ..Variant::default()
        };
        assert!(validate_variant(&empty).is_err());
    }

    #[test]
    fn resolve_skills_reads_the_library_and_keeps_saved_text() {
        let data = std::env::temp_dir().join(format!("oh-lab-skill-{}", uuid::Uuid::new_v4()));
        crate::skills::create(&data, "terse", "Be brief", "Short answers only.").unwrap();
        let mut spec = LabSpec {
            id: None,
            model: "ollama::m".into(),
            variant_a: Variant::default(),
            variant_b: Variant {
                skill: "terse".into(),
                ..Variant::default()
            },
            allow_confounded: false,
            repetitions: 2,
            probe_ids: vec![],
            title: None,
        };
        resolve_skills(&mut spec, &data).unwrap();
        assert_eq!(spec.variant_b.skill_text, "Short answers only.");
        spec.variant_b.skill_text = "Saved earlier.".into();
        resolve_skills(&mut spec, &data).unwrap();
        assert_eq!(spec.variant_b.skill_text, "Saved earlier.");
        spec.variant_a.skill = "nope".into();
        assert!(resolve_skills(&mut spec, &data).is_err());
        let _ = std::fs::remove_dir_all(&data);
    }
}
