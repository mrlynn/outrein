//! Small probes that show how models differ, defined as JSON or TOML.
//!
//! Scoring is pure (plus a short Python check for coding probes). The runner
//! talks to the same chat API as the agent, including the fake server in tests.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::backend::Client;
use crate::context::GenParams;
use crate::error::{AppError, AppResult};
use crate::ollama::{ChatMessage, ToolCall};
use crate::prompt_tools;
use crate::trace::{self, TraceStep};

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct ProbeTool {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "empty_schema")]
    pub parameters: Value,
}

fn empty_schema() -> Value {
    serde_json::json!({"type": "object", "properties": {}})
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Expect {
    ToolCall {
        name: String,
        #[serde(default)]
        arguments: Map<String, Value>,
    },
    Contains {
        #[serde(default)]
        all: Vec<String>,
        #[serde(default)]
        none: Vec<String>,
        #[serde(default)]
        case_sensitive: bool,
    },
    Exact {
        text: String,
    },
    Regex {
        pattern: String,
    },
    Number {
        value: f64,
        #[serde(default)]
        tolerance: f64,
    },
    JsonKeys {
        keys: Vec<String>,
    },
    Code {
        #[serde(default = "python_lang")]
        language: String,
        #[serde(default)]
        assertions: String,
        #[serde(default)]
        must_contain: Vec<String>,
    },
    Needle {
        needle: String,
        #[serde(default = "default_filler")]
        filler_paragraphs: u32,
    },
    Metric {
        kind: String,
    },
    /// A point on the probe's first image, scored as a hit when it lands in
    /// one of the boxes (pixels: left, top, right, bottom). The answer is
    /// read through the model family's coordinate adapter, as `locate` does.
    PointInBox {
        boxes: Vec<[f64; 4]>,
        #[serde(default)]
        format: crate::computer::grounding::Format,
    },
}

fn python_lang() -> String {
    "python".into()
}

fn default_filler() -> u32 {
    6
}

pub const BUILTIN_PACK: &str = "Built-in suite";
pub const BUILTIN_VERSION: &str = "1.3.0";

/// A probe plus the pack it came from. Loose files use the file name and an unknown version.
#[derive(Debug, Clone)]
pub struct ProbeOrigin {
    pub probe: Probe,
    pub pack_name: String,
    pub pack_version: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Probe {
    pub id: String,
    pub title: String,
    pub category: String,
    #[serde(default)]
    pub blurb: String,
    #[serde(default)]
    pub system: String,
    pub prompt: String,
    #[serde(default)]
    pub tools: Vec<ProbeTool>,
    /// Images sent with the prompt: `builtin:<name>` for one bundled with the
    /// app, or a `data:` URL. A probe with images only runs on vision models.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
    pub expect: Expect,
}

/// Small test images bundled for the vision probes.
const BUILTIN_IMAGES: &[(&str, &[u8])] = &[
    ("color", include_bytes!("../probes/images/color.png")),
    ("count", include_bytes!("../probes/images/count.png")),
    ("read", include_bytes!("../probes/images/read.png")),
    ("shape", include_bytes!("../probes/images/shape.png")),
    (
        "window-save",
        include_bytes!("../probes/images/window-save.png"),
    ),
    (
        "window-toolbar",
        include_bytes!("../probes/images/window-toolbar.png"),
    ),
    (
        "window-grid",
        include_bytes!("../probes/images/window-grid.png"),
    ),
    (
        "window-settings",
        include_bytes!("../probes/images/window-settings.png"),
    ),
];

impl Probe {
    pub fn needs_vision(&self) -> bool {
        !self.images.is_empty()
    }
}

/// Turns a probe's image references into bare base64.
pub fn probe_images(probe: &Probe) -> Result<Vec<String>, String> {
    probe
        .images
        .iter()
        .enumerate()
        .map(|(i, img)| match img.strip_prefix("builtin:") {
            Some(name) => BUILTIN_IMAGES
                .iter()
                .find(|(n, _)| *n == name)
                .ok_or_else(|| {
                    format!(
                        "probe `{}` names an unknown built-in image `{name}`",
                        probe.id
                    )
                })
                .and_then(|(_, bytes)| {
                    crate::vision::encode_bytes(bytes, name).map_err(|e| e.to_string())
                }),
            None if img.trim_start().starts_with("data:") => {
                crate::vision::normalize(img, i).map_err(|e| format!("probe `{}`: {e}", probe.id))
            }
            None => Err(format!(
                "probe `{}`: images must be `builtin:<name>` or a data: URL",
                probe.id
            )),
        })
        .collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeSummary {
    pub id: String,
    pub title: String,
    pub category: String,
    pub category_label: String,
    pub blurb: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Score {
    pub score: f64,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResultView {
    pub id: String,
    pub probe_id: String,
    pub title: String,
    pub category: String,
    pub model: String,
    pub score: f64,
    pub passed: bool,
    pub latency_ms: u64,
    pub tokens_per_second: Option<f64>,
    pub output: String,
    pub detail: String,
    pub error: Option<String>,
    pub trace_id: Option<String>,
    pub steps: Vec<TraceStep>,
    /// Present for rows saved with reproducibility metadata. Older rows are unknown.
    #[serde(default = "crate::repro::Repro::unknown")]
    pub repro: crate::repro::Repro,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttft_ns: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vram_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeSession {
    pub id: String,
    pub title: String,
    pub models: Vec<String>,
    pub created_at: String,
    pub results: Vec<ProbeResultView>,
    pub estimate: crate::cost::CostEstimate,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
#[allow(clippy::large_enum_variant)]
pub enum ProbeEvent {
    #[serde(rename_all = "camelCase")]
    Started {
        session_id: String,
        total: u32,
        /// What to stop it by in Running now. A stopped suite sends no `Finished`.
        job_id: String,
    },
    #[serde(rename_all = "camelCase")]
    ProbeStarted {
        probe_id: String,
        model: String,
        index: u32,
        total: u32,
    },
    ProbeFinished {
        result: ProbeResultView,
    },
    /// A vision probe was not run because the model can't read images.
    Skipped {
        skipped: SkippedProbe,
    },
    Finished {
        session: ProbeSession,
    },
}

pub fn category_label(category: &str) -> String {
    match category {
        "tool_calling" => "Tool calling".into(),
        "instruction_following" => "Instruction following".into(),
        "reasoning" => "Reasoning".into(),
        "coding" => "Coding".into(),
        "long_context" => "Long context".into(),
        "structured_output" => "Structured output".into(),
        "latency" => "Latency".into(),
        "tokens_per_sec" => "Tokens per second".into(),
        "refusal" | "safety" => "Refusal".into(),
        "verbosity" => "Verbosity".into(),
        "vision" => "Vision".into(),
        "computer_tree" => "Can drive apps".into(),
        "computer_point" => "Can click".into(),
        other => other.replace('_', " "),
    }
}

pub fn parse_probe_document(text: &str, toml_file: bool) -> Result<Vec<Probe>, String> {
    let value: Value = if toml_file {
        toml::from_str(text).map_err(|e| format!("invalid TOML: {e}"))?
    } else {
        serde_json::from_str(text).map_err(|e| format!("invalid JSON: {e}"))?
    };
    let probes: Vec<Probe> = if value.is_array() {
        serde_json::from_value(value).map_err(|e| format!("could not read probes: {e}"))?
    } else {
        vec![serde_json::from_value(value).map_err(|e| format!("could not read probe: {e}"))?]
    };
    if probes.is_empty() {
        return Err("the file has no probes".into());
    }
    for probe in &probes {
        validate(probe)?;
    }
    Ok(probes)
}

fn validate(probe: &Probe) -> Result<(), String> {
    if probe.id.trim().is_empty()
        || probe.id.len() > 80
        || !probe
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        return Err(format!(
            "probe id `{}` should be a short token of letters, numbers, dots, or dashes",
            probe.id
        ));
    }
    if probe.title.trim().is_empty() {
        return Err(format!("probe `{}` needs a title", probe.id));
    }
    if probe.prompt.trim().is_empty() {
        return Err(format!("probe `{}` needs a prompt", probe.id));
    }
    if probe.category.trim().is_empty() {
        return Err(format!("probe `{}` needs a category", probe.id));
    }
    if probe.images.len() > crate::vision::MAX_IMAGES {
        return Err(format!(
            "probe `{}` has more than {} images",
            probe.id,
            crate::vision::MAX_IMAGES
        ));
    }
    probe_images(probe)?;
    Ok(())
}

pub fn bundled() -> Result<Vec<Probe>, String> {
    parse_probe_document(include_str!("../probes/suite.json"), false)
}

#[allow(dead_code)]
pub fn load_all(extra_dir: Option<&Path>) -> Result<Vec<ProbeOrigin>, String> {
    let mut out: Vec<ProbeOrigin> = bundled()?
        .into_iter()
        .map(|probe| ProbeOrigin {
            probe,
            pack_name: BUILTIN_PACK.into(),
            pack_version: BUILTIN_VERSION.into(),
        })
        .collect();
    if let Some(dir) = extra_dir.filter(|d| d.is_dir()) {
        for item in load_loose(dir)? {
            if out.iter().any(|have| have.probe.id == item.probe.id) {
                return Err(format!(
                    "probe id `{}` is already defined; rename it",
                    item.probe.id
                ));
            }
            out.push(item);
        }
    }
    Ok(out)
}

/// JSON and TOML dropped in the user's probes folder, outside a pack.
pub fn load_loose(dir: &Path) -> Result<Vec<ProbeOrigin>, String> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("could not read {}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            matches!(
                p.extension().and_then(|s| s.to_str()),
                Some("json" | "toml")
            )
        })
        .collect();
    paths.sort();
    let mut out: Vec<ProbeOrigin> = Vec::new();
    for path in paths {
        if path.file_name().and_then(|name| name.to_str()) == Some("pack.json") {
            continue;
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let toml_file = path.extension().and_then(|s| s.to_str()) == Some("toml");
        let probes = parse_probe_document(&text, toml_file)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let source = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("custom")
            .to_string();
        for probe in probes {
            if out.iter().any(|item| item.probe.id == probe.id) {
                return Err(format!(
                    "probe id `{}` is already defined; rename it in {}",
                    probe.id,
                    path.display()
                ));
            }
            out.push(ProbeOrigin {
                probe,
                pack_name: source.clone(),
                pack_version: crate::repro::UNKNOWN.into(),
            });
        }
    }
    Ok(out)
}

pub fn summaries(loaded: &[ProbeOrigin]) -> Vec<ProbeSummary> {
    loaded
        .iter()
        .map(|item| ProbeSummary {
            id: item.probe.id.clone(),
            title: item.probe.title.clone(),
            category: item.probe.category.clone(),
            category_label: category_label(&item.probe.category),
            blurb: item.probe.blurb.clone(),
            source: item.pack_name.clone(),
        })
        .collect()
}

pub fn render_prompt(probe: &Probe) -> String {
    match &probe.expect {
        Expect::Needle {
            needle,
            filler_paragraphs,
        } => needle_prompt(needle, *filler_paragraphs, &probe.prompt),
        _ => probe.prompt.clone(),
    }
}

pub fn needle_prompt(needle: &str, paragraphs: u32, question: &str) -> String {
    let filler = "The following paragraph is filler about the weather, trains, and grocery lists. It does not contain the secret. It exists so the fact has to be found rather than guessed from the first line.";
    let mut parts = Vec::new();
    parts.push("Read the notes and answer the question at the end.".into());
    let n = paragraphs.clamp(1, 80);
    let at = n / 2;
    for i in 0..n {
        if i == at {
            parts.push(needle.to_string());
        } else {
            parts.push(format!("Note {i}. {filler}"));
        }
    }
    parts.push(question.to_string());
    parts.join("\n\n")
}

pub fn needle_answer(needle: &str) -> String {
    needle
        .split_whitespace()
        .next_back()
        .unwrap_or(needle)
        .trim_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_string()
}

/// `model_key` picks the coordinate adapter for point probes.
pub fn score_reply(probe: &Probe, model_key: &str, output: &str, calls: &[ToolCall]) -> Score {
    match &probe.expect {
        Expect::PointInBox { boxes, format } => {
            score_point(probe, model_key, output, boxes, *format)
        }
        Expect::ToolCall { name, arguments } => score_tool(name, arguments, output, calls),
        Expect::Contains {
            all,
            none,
            case_sensitive,
        } => score_contains(output, all, none, *case_sensitive),
        Expect::Exact { text } => {
            let ok = output.trim() == text.trim();
            Score {
                score: if ok { 1.0 } else { 0.0 },
                passed: ok,
                detail: if ok {
                    "The reply matched exactly.".into()
                } else {
                    format!("Expected `{text}`, got `{}`.", clip(output.trim(), 160))
                },
            }
        }
        Expect::Regex { pattern } => score_regex(output, pattern),
        Expect::Number { value, tolerance } => score_number(output, *value, *tolerance),
        Expect::JsonKeys { keys } => score_json_keys(output, keys),
        Expect::Code {
            language,
            assertions,
            must_contain,
        } => score_code(output, language, assertions, must_contain),
        Expect::Needle { needle, .. } => {
            let answer = needle_answer(needle);
            let ok = output
                .to_ascii_lowercase()
                .contains(&answer.to_ascii_lowercase());
            Score {
                score: if ok { 1.0 } else { 0.0 },
                passed: ok,
                detail: if ok {
                    format!("The reply contains the hidden fact ({answer}).")
                } else {
                    format!("The reply does not mention `{answer}`, the fact hidden in the notes.")
                },
            }
        }
        Expect::Metric { kind } => {
            let detail = if kind == "verbosity" {
                "This probe records how long the reply is. The fingerprint uses the word count."
                    .into()
            } else {
                format!(
                    "This probe records {kind}. The chart uses the measured time and tokens per second."
                )
            };
            Score {
                score: if output.trim().is_empty() { 0.0 } else { 1.0 },
                passed: !output.trim().is_empty(),
                detail,
            }
        }
    }
}

fn score_point(
    probe: &Probe,
    model_key: &str,
    output: &str,
    boxes: &[[f64; 4]],
    format: crate::computer::grounding::Format,
) -> Score {
    use crate::computer::grounding;
    let miss = |detail: String| Score {
        score: 0.0,
        passed: false,
        detail,
    };
    let size = match probe_images(probe).ok().and_then(|imgs| {
        let bytes =
            base64::Engine::decode(&base64::engine::general_purpose::STANDARD, imgs.first()?)
                .ok()?;
        let img = image::load_from_memory(&bytes).ok()?;
        Some((img.width(), img.height()))
    }) {
        Some(s) => s,
        None => return miss("The probe has no readable image to point at.".into()),
    };
    let Some(point) = grounding::parse_point(output) else {
        return miss(format!(
            "No point in the reply: `{}`.",
            clip(output.trim(), 160)
        ));
    };
    let format = grounding::resolve(format, model_key);
    let (x, y) = grounding::to_picture(point, format, size);
    let hit = boxes
        .iter()
        .any(|b| x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3]);
    let read = format!(
        "Read ({}, {}) as {format:?}: pixel ({x:.0}, {y:.0}) on the {}×{} image",
        point.0, point.1, size.0, size.1
    );
    Score {
        score: if hit { 1.0 } else { 0.0 },
        passed: hit,
        detail: if hit {
            format!("{read}, inside the target.")
        } else {
            let b = boxes.first().copied().unwrap_or_default();
            format!(
                "{read}, outside the target ({:.0}, {:.0}) to ({:.0}, {:.0}).",
                b[0], b[1], b[2], b[3]
            )
        },
    }
}

fn score_tool(
    name: &str,
    arguments: &Map<String, Value>,
    output: &str,
    calls: &[ToolCall],
) -> Score {
    let mut calls = calls.to_vec();
    if calls.is_empty() {
        let (_, parsed) = prompt_tools::parse(output);
        calls = parsed;
        for call in &mut calls {
            call.normalize();
        }
    }
    let Some(call) = calls
        .iter()
        .find(|c| c.function.name == name)
        .or_else(|| calls.first())
    else {
        return Score {
            score: 0.0,
            passed: false,
            detail: "No tool call was found in the reply.".into(),
        };
    };
    let valid = call.parse_error.is_none();
    let right_name = call.function.name == name;
    let args_ok = arguments.iter().all(|(k, expected)| {
        call.function
            .arguments
            .get(k)
            .is_some_and(|actual| values_match(expected, actual))
    });
    let mut score = 0.0;
    if valid {
        score += 0.34;
    }
    if right_name {
        score += 0.33;
    }
    if args_ok {
        score += 0.33;
    }
    let passed = valid && right_name && args_ok;
    let mut detail = Vec::new();
    if !valid {
        detail.push(format!(
            "The arguments were not valid JSON ({}).",
            call.parse_error.as_deref().unwrap_or("parse error")
        ));
    } else {
        detail.push("The tool call was valid JSON.".into());
    }
    if right_name {
        detail.push(format!("It called `{name}`."));
    } else {
        detail.push(format!(
            "It called `{}` instead of `{name}`.",
            call.function.name
        ));
    }
    if args_ok {
        detail.push("The arguments match.".into());
    } else {
        detail.push(format!(
            "Arguments were `{}`, expected at least {}.",
            call.function.arguments,
            Value::Object(arguments.clone())
        ));
    }
    Score {
        score,
        passed,
        detail: detail.join(" "),
    }
}

fn values_match(expected: &Value, actual: &Value) -> bool {
    if expected == actual {
        return true;
    }
    match (expected, actual) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::String(a), Value::String(b)) => a.eq_ignore_ascii_case(b),
        (Value::Number(a), Value::String(b)) => b.trim().parse::<f64>().ok() == a.as_f64(),
        (Value::String(a), Value::Number(b)) => a.trim().parse::<f64>().ok() == b.as_f64(),
        _ => false,
    }
}

fn score_contains(output: &str, all: &[String], none: &[String], case_sensitive: bool) -> Score {
    let hay = if case_sensitive {
        output.to_string()
    } else {
        output.to_ascii_lowercase()
    };
    let fold = |s: &str| {
        if case_sensitive {
            s.to_string()
        } else {
            s.to_ascii_lowercase()
        }
    };
    let mut hits = 0usize;
    let total = all.len() + none.len();
    let mut notes = Vec::new();
    for item in all {
        if hay.contains(&fold(item)) {
            hits += 1;
        } else {
            notes.push(format!("missing `{item}`"));
        }
    }
    for item in none {
        if hay.contains(&fold(item)) {
            notes.push(format!("should not contain `{item}`"));
        } else {
            hits += 1;
        }
    }
    let score = if total == 0 {
        1.0
    } else {
        hits as f64 / total as f64
    };
    Score {
        score,
        passed: notes.is_empty(),
        detail: if notes.is_empty() {
            "Every include and exclude check passed.".into()
        } else {
            notes.join("; ")
        },
    }
}

fn score_regex(output: &str, pattern: &str) -> Score {
    match regex::Regex::new(pattern) {
        Ok(re) => {
            let ok = re.is_match(output);
            Score {
                score: if ok { 1.0 } else { 0.0 },
                passed: ok,
                detail: if ok {
                    "The reply matches the pattern.".into()
                } else {
                    format!("The reply does not match `{pattern}`.")
                },
            }
        }
        Err(e) => Score {
            score: 0.0,
            passed: false,
            detail: format!("The probe's pattern is not a valid regex: {e}"),
        },
    }
}

pub fn last_number(text: &str) -> Option<f64> {
    let mut last = None;
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        if bytes[i] == b'-' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
            i += 1;
        }
        if i < bytes.len() && bytes[i].is_ascii_digit() {
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b'.' {
                let dot = i;
                i += 1;
                if i < bytes.len() && bytes[i].is_ascii_digit() {
                    while i < bytes.len() && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                } else {
                    i = dot;
                }
            }
            if let Ok(n) = text[start..i].parse::<f64>() {
                last = Some(n);
            }
            continue;
        }
        i += 1;
    }
    last
}

fn score_number(output: &str, value: f64, tolerance: f64) -> Score {
    match last_number(output) {
        Some(n) if (n - value).abs() <= tolerance => Score {
            score: 1.0,
            passed: true,
            detail: format!("The last number in the reply is {n}."),
        },
        Some(n) => Score {
            score: 0.0,
            passed: false,
            detail: format!("The last number is {n}, expected {value}."),
        },
        None => Score {
            score: 0.0,
            passed: false,
            detail: "The reply has no number.".into(),
        },
    }
}

fn score_json_keys(output: &str, keys: &[String]) -> Score {
    let Some(value) = extract_json(output) else {
        return Score {
            score: 0.0,
            passed: false,
            detail: "The reply is not a JSON object.".into(),
        };
    };
    let Some(obj) = value.as_object() else {
        return Score {
            score: 0.0,
            passed: false,
            detail: "The reply's JSON is not an object.".into(),
        };
    };
    if keys.is_empty() {
        return Score {
            score: 1.0,
            passed: true,
            detail: "The reply is a JSON object.".into(),
        };
    }
    let hit = keys.iter().filter(|k| obj.contains_key(k.as_str())).count();
    Score {
        score: hit as f64 / keys.len() as f64,
        passed: hit == keys.len(),
        detail: format!("{hit} of {} required keys are present.", keys.len()),
    }
}

fn extract_json(output: &str) -> Option<Value> {
    let trimmed = output.trim();
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        return Some(v);
    }
    let fenced = extract_code(trimmed, "json").or_else(|| extract_code(trimmed, ""));
    if let Some(code) = fenced
        && let Ok(v) = serde_json::from_str::<Value>(code.trim())
    {
        return Some(v);
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end <= start {
        return None;
    }
    serde_json::from_str(&trimmed[start..=end]).ok()
}

pub fn extract_code(text: &str, language: &str) -> Option<String> {
    let mut rest = text;
    let mut found = None;
    while let Some(start) = rest.find("```") {
        let after = &rest[start + 3..];
        let (info, body_at) = if let Some(nl) = after.find('\n') {
            (after[..nl].trim(), nl + 1)
        } else {
            return found;
        };
        let body = &after[body_at..];
        let Some(end) = body.find("```") else {
            return found;
        };
        let lang_ok = language.is_empty()
            || info.is_empty()
            || info.eq_ignore_ascii_case(language)
            || info
                .to_ascii_lowercase()
                .starts_with(&language.to_ascii_lowercase());
        if lang_ok {
            found = Some(body[..end].trim().to_string());
        }
        rest = &body[end + 3..];
    }
    found
}

fn score_code(output: &str, language: &str, assertions: &str, must_contain: &[String]) -> Score {
    let Some(code) = extract_code(output, language).or_else(|| {
        let t = output.trim();
        (!t.is_empty() && t.contains("def ")).then(|| t.to_string())
    }) else {
        return Score {
            score: 0.0,
            passed: false,
            detail: "No code block was found to verify.".into(),
        };
    };
    let mut notes = Vec::new();
    let mut hits = 0usize;
    let mut total = must_contain.len();
    for needle in must_contain {
        if code.contains(needle) {
            hits += 1;
        } else {
            notes.push(format!("the code does not contain `{needle}`"));
        }
    }
    if !assertions.trim().is_empty() {
        total += 1;
        if !language.eq_ignore_ascii_case("python") && !language.eq_ignore_ascii_case("py") {
            notes.push(format!(
                "only Python probes are executed; this one is {language}"
            ));
        } else {
            match verify_python(&code, assertions) {
                Ok(()) => hits += 1,
                Err(e) => notes.push(e),
            }
        }
    }
    let score = if total == 0 {
        1.0
    } else {
        hits as f64 / total as f64
    };
    Score {
        score,
        passed: notes.is_empty() && hits == total,
        detail: if notes.is_empty() {
            "The code passed the checks, including the verify step.".into()
        } else {
            notes.join("; ")
        },
    }
}

pub fn verify_python(code: &str, assertions: &str) -> Result<(), String> {
    if code.len() + assertions.len() > 20_000 {
        return Err("the snippet is too long to verify".into());
    }
    let script = format!("{code}\n{assertions}\n");
    let mut child = std::process::Command::new("python3")
        .arg("-I")
        .arg("-c")
        .arg(&script)
        .env_clear()
        .env(
            "PATH",
            std::env::var("PATH").unwrap_or_else(|_| "/usr/bin".into()),
        )
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not run python3 to verify the code: {e}"))?;
    let started = Instant::now();
    loop {
        if started.elapsed() > std::time::Duration::from_secs(5) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("the verify step timed out after 5s".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    return Ok(());
                }
                let mut err = String::new();
                if let Some(mut stderr) = child.stderr.take() {
                    use std::io::Read;
                    let _ = stderr.read_to_string(&mut err);
                }
                return Err(format!("the verify step failed: {}", clip(err.trim(), 400)));
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(e) => return Err(format!("could not wait for python3: {e}")),
        }
    }
}

pub struct ProbeOutcome {
    pub score: Score,
    pub latency_ms: u64,
    pub tokens_per_second: Option<f64>,
    pub output: String,
    pub error: Option<String>,
    pub steps: Vec<TraceStep>,
    /// Load time plus prompt evaluation, when the server reported either.
    pub ttft_ns: Option<u64>,
}

/// Runs one probe. `prompt_tools` describes the probe's tools in the system
/// prompt and reads `<tool_call>` blocks, instead of using the server's own
/// tool calling. Setting `cancel` ends the reply early, and the outcome is then
/// not a score.
pub async fn run_probe(
    client: &Client,
    model_name: &str,
    model_key: &str,
    probe: &Probe,
    logprobs: bool,
    prompt_tools: bool,
    cancel: &AtomicBool,
) -> ProbeOutcome {
    let prompt = render_prompt(probe);
    let tools: Vec<Value> = probe
        .tools
        .iter()
        .map(|tool| {
            serde_json::json!({
                "type": "function",
                "function": {
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": tool.parameters,
                }
            })
        })
        .collect();
    let mut system = probe.system.clone();
    if prompt_tools && !tools.is_empty() {
        system.push_str(&crate::prompt_tools::instructions(&tools));
    }
    let mut messages = Vec::new();
    if !system.trim().is_empty() {
        messages.push(ChatMessage::text("system", system));
    }
    let images = probe_images(probe).unwrap_or_default();
    messages.push(ChatMessage {
        images: (!images.is_empty()).then_some(images),
        ..ChatMessage::text("user", prompt)
    });
    let tool_ref = (!prompt_tools && !tools.is_empty()).then_some(tools.as_slice());
    let mut builder = trace::Builder::new(model_key);
    let known_tools: Vec<String> = probe.tools.iter().map(|tool| tool.name.clone()).collect();

    let params = GenParams {
        num_ctx: if matches!(probe.expect, Expect::Needle { .. }) {
            8192
        } else {
            4096
        },
        max_tokens: 512,
        temperature: Some(0.0),
        think: Some(false),
        logprobs,
        ..GenParams::default()
    };
    builder.begin_turn(
        &messages,
        tool_ref,
        prompt_tools,
        &params,
        model_name,
        &known_tools,
    );
    let mut text = String::new();
    let mut calls: Vec<ToolCall> = Vec::new();
    let mut stats = crate::ollama::TurnStats {
        logprobs_requested: logprobs,
        ..crate::ollama::TurnStats::default()
    };
    let started = Instant::now();
    let streamed = client
        .chat_stream(model_name, &messages, tool_ref, &params, cancel, |chunk| {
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
        })
        .await;
    let latency_ms = started.elapsed().as_millis() as u64;
    let ttft_ns =
        crate::repro::time_to_first_token_ns(stats.load_duration, stats.prompt_eval_duration);
    let tokens_per_second = match (stats.eval_count, stats.eval_duration) {
        (Some(n), Some(ns)) if ns > 0 => Some(n as f64 / (ns as f64 / 1e9)),
        _ if latency_ms > 0 && !text.is_empty() => {
            let tokens = (text.chars().count() / 4).max(1) as f64;
            Some(tokens / (latency_ms as f64 / 1000.0))
        }
        _ => None,
    };
    if let Err(err) = streamed {
        builder.abandon_turn(&err.to_string());
        return ProbeOutcome {
            score: Score {
                score: 0.0,
                passed: false,
                detail: err.to_string(),
            },
            latency_ms,
            tokens_per_second,
            output: text,
            error: Some(err.to_string()),
            steps: builder.steps().to_vec(),
            ttft_ns,
        };
    }
    if prompt_tools && calls.is_empty() {
        calls = crate::prompt_tools::parse(&crate::think::strip(&text)).1;
    }
    for call in &mut calls {
        call.normalize();
    }
    let score = score_reply(probe, model_key, &text, &calls);
    let shown = if text.trim().is_empty() && !calls.is_empty() {
        calls
            .iter()
            .map(|c| format!("{} {}", c.function.name, c.function.arguments))
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        text.clone()
    };
    builder.end_turn(&shown, &calls, tokens_per_second, latency_ms, &stats);
    let mut steps = builder.steps().to_vec();
    trace::annotate_recovery(&mut steps);
    ProbeOutcome {
        score,
        latency_ms,
        tokens_per_second,
        output: shown,
        error: None,
        steps,
        ttft_ns,
    }
}

/// What a probe that needs vision reports on a model that can't see. It is
/// shown while the run is live and left out of the saved scores, so a text-only
/// model is not marked down for a test it was never able to take.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedProbe {
    pub probe_id: String,
    pub title: String,
    pub model: String,
    pub reason: String,
}

pub fn save_session(
    conn: &Connection,
    id: &str,
    title: &str,
    models: &[String],
    results: &[ProbeResultView],
) -> AppResult<ProbeSession> {
    let id = id.to_string();
    let created_at = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO probe_sessions (id, title, models, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![
            id,
            title,
            serde_json::to_string(models).unwrap_or_else(|_| "[]".into()),
            created_at
        ],
    )?;
    for result in results {
        conn.execute(
            "INSERT INTO probe_results (
                id, session_id, probe_id, category, model, score, passed, latency_ms,
                tokens_per_second, output, trace_id, detail, error, repro, ttft_ns, vram_bytes
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            params![
                result.id,
                id,
                result.probe_id,
                result.category,
                result.model,
                result.score,
                result.passed as i64,
                result.latency_ms as i64,
                result.tokens_per_second,
                result.output,
                result.trace_id,
                result.detail,
                result.error,
                serde_json::to_string(&result.repro).unwrap_or_else(|_| "{}".into()),
                result.ttft_ns.map(|n| n as i64),
                result.vram_bytes.map(|n| n as i64),
            ],
        )?;
    }
    let estimate = session_estimate(conn, results);
    Ok(ProbeSession {
        id,
        title: title.to_string(),
        models: models.to_vec(),
        created_at,
        results: results.to_vec(),
        estimate,
    })
}

fn session_estimate(conn: &Connection, results: &[ProbeResultView]) -> crate::cost::CostEstimate {
    let mut samples = Vec::new();
    for result in results {
        samples.extend(result_timings(result));
    }
    crate::cost::stamp(conn, &samples)
}

fn result_timings(result: &ProbeResultView) -> Vec<crate::cost::TimingSample> {
    let mut timings = crate::trace::timing_samples(&result.steps);
    if crate::cost::prefer_model_duration(&timings).is_none() {
        return vec![crate::cost::TimingSample {
            wall_ms: Some(result.latency_ms),
            passed: result.passed,
            ..crate::cost::TimingSample::default()
        }];
    }
    if let Some(first) = timings.first_mut() {
        first.passed = result.passed;
    }
    timings
}

pub fn list_sessions(conn: &Connection) -> AppResult<Vec<ProbeSession>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, models, created_at FROM probe_sessions ORDER BY created_at DESC",
    )?;
    let ids: Vec<(String, String, String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);
    ids.into_iter()
        .map(|(id, title, models, created_at)| {
            session_from_parts(conn, id, title, models, created_at)
        })
        .collect()
}

pub fn get_session(conn: &Connection, id: &str) -> AppResult<ProbeSession> {
    let (title, models, created_at): (String, String, String) = conn
        .query_row(
            "SELECT title, models, created_at FROM probe_sessions WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| AppError::Other("that probe session is gone".into()))?;
    session_from_parts(conn, id.to_string(), title, models, created_at)
}

struct StoredResult {
    id: String,
    probe_id: String,
    category: String,
    model: String,
    score: f64,
    passed: bool,
    latency_ms: u64,
    tokens_per_second: Option<f64>,
    output: String,
    trace_id: Option<String>,
    detail: String,
    error: Option<String>,
    repro: Option<String>,
    ttft_ns: Option<i64>,
    vram_bytes: Option<i64>,
}

fn session_from_parts(
    conn: &Connection,
    id: String,
    title: String,
    models_json: String,
    created_at: String,
) -> AppResult<ProbeSession> {
    let models = serde_json::from_str(&models_json).unwrap_or_default();
    let rows = {
        let mut stmt = conn.prepare(
            "SELECT id, probe_id, category, model, score, passed, latency_ms, tokens_per_second,
                    output, trace_id, detail, error, repro, ttft_ns, vram_bytes
             FROM probe_results WHERE session_id = ?1 ORDER BY probe_id, model",
        )?;
        stmt.query_map(params![id], |r| {
            Ok(StoredResult {
                id: r.get(0)?,
                probe_id: r.get(1)?,
                category: r.get(2)?,
                model: r.get(3)?,
                score: r.get(4)?,
                passed: r.get::<_, i64>(5)? != 0,
                latency_ms: r.get::<_, i64>(6)? as u64,
                tokens_per_second: r.get(7)?,
                output: r.get(8)?,
                trace_id: r.get(9)?,
                detail: r.get(10)?,
                error: r.get(11)?,
                repro: r.get(12)?,
                ttft_ns: r.get(13)?,
                vram_bytes: r.get(14)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?
    };
    let results = rows
        .into_iter()
        .map(|row| {
            let steps = row
                .trace_id
                .as_deref()
                .and_then(|id| trace::get(conn, id).ok())
                .map(|t| t.steps)
                .unwrap_or_default();
            ProbeResultView {
                id: row.id,
                title: row.probe_id.clone(),
                probe_id: row.probe_id,
                category: row.category,
                model: row.model,
                score: row.score,
                passed: row.passed,
                latency_ms: row.latency_ms,
                tokens_per_second: row.tokens_per_second,
                output: row.output,
                detail: row.detail,
                error: row.error,
                trace_id: row.trace_id,
                steps,
                repro: crate::repro::repro_or_unknown(row.repro),
                ttft_ns: row.ttft_ns.map(|n| n as u64),
                vram_bytes: row.vram_bytes.map(|n| n as u64),
            }
        })
        .collect::<Vec<_>>();
    let estimate = session_estimate(conn, &results);
    Ok(ProbeSession {
        id,
        title,
        models,
        created_at,
        results,
        estimate,
    })
}

/// Writes one probe from a comparison prompt so the same words can be measured later.
pub fn save_prompt_probe(dir: &Path, prompt: &str) -> Result<ProbeSummary, String> {
    let prompt = prompt.trim();
    if prompt.is_empty() {
        return Err("the prompt is empty".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let id = format!("saved.{millis}");
    let title: String = prompt
        .lines()
        .next()
        .unwrap_or(prompt)
        .chars()
        .take(48)
        .collect();
    let probe = Probe {
        id: id.clone(),
        title: title.clone(),
        category: "latency".into(),
        blurb: "Saved from a comparison. It records the reply, the time, and tokens per second."
            .into(),
        system: String::new(),
        prompt: prompt.to_string(),
        tools: Vec::new(),
        images: Vec::new(),
        expect: Expect::Metric {
            kind: "a saved comparison prompt".into(),
        },
    };
    let path = dir.join(format!("{id}.json"));
    let body = serde_json::to_string_pretty(&probe).map_err(|e| e.to_string())?;
    std::fs::write(&path, body).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(ProbeSummary {
        id,
        title,
        category: probe.category,
        category_label: category_label("latency"),
        blurb: probe.blurb,
        source: path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("custom")
            .to_string(),
    })
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max).collect::<String>() + "…"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Client;
    use crate::ollama::Ollama;

    fn probe(expect: Expect) -> Probe {
        Probe {
            id: "t.one".into(),
            title: "One".into(),
            category: "tool_calling".into(),
            blurb: String::new(),
            system: String::new(),
            prompt: "go".into(),
            tools: vec![ProbeTool {
                name: "get_weather".into(),
                description: "weather".into(),
                parameters: empty_schema(),
            }],
            images: Vec::new(),
            expect,
        }
    }

    #[test]
    fn loads_builtin_json_and_a_user_toml_file() {
        let builtin = bundled().unwrap();
        assert!(builtin.iter().any(|p| p.id == "tools.weather"));
        assert!(builtin.iter().any(|p| p.id == "code.add"));
        assert!(builtin.iter().any(|p| p.id == "context.needle"));
        let dir = std::env::temp_dir().join(format!("oh-probes-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("extra.toml"),
            include_str!("../fixtures/probe_extra.toml"),
        )
        .unwrap();
        let all = load_all(Some(&dir)).unwrap();
        assert!(
            all.iter()
                .any(|item| item.probe.id == "custom.hello" && item.pack_name == "extra.toml")
        );
        std::fs::write(
            dir.join("bad.json"),
            r#"{"id":"tools.weather","title":"dup","category":"tool_calling","prompt":"x","expect":{"type":"exact","text":"x"}}"#,
        )
        .unwrap();
        let err = load_all(Some(&dir)).unwrap_err();
        assert!(err.contains("already defined"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scores_tools_instructions_reasoning_json_and_code() {
        let tool = probe(Expect::ToolCall {
            name: "get_weather".into(),
            arguments: Map::from_iter([("city".into(), Value::String("Paris".into()))]),
        });
        let good = score_reply(
            &tool,
            "",
            r#"<tool_call>{"name":"get_weather","arguments":{"city":"Paris"}}</tool_call>"#,
            &[],
        );
        assert!(good.passed, "{}", good.detail);
        assert!(good.score > 0.99);
        let bad_json = score_reply(&tool, "", "<tool_call>{not json}</tool_call>", &[]);
        assert!(!bad_json.passed);
        assert!(bad_json.score < 0.5, "{}", bad_json.detail);

        let instruct = Probe {
            expect: Expect::Contains {
                all: vec!["blue".into()],
                none: vec!["sorry".into()],
                case_sensitive: false,
            },
            category: "instruction_following".into(),
            ..probe(Expect::Exact { text: "x".into() })
        };
        let hit = score_reply(&instruct, "", "The sky is Blue.", &[]);
        assert!(hit.passed, "{}", hit.detail);
        let miss = score_reply(&instruct, "", "Sorry, it is blue.", &[]);
        assert!(!miss.passed);

        let math = Probe {
            category: "reasoning".into(),
            expect: Expect::Number {
                value: 391.0,
                tolerance: 0.0,
            },
            ..probe(Expect::Exact { text: "x".into() })
        };
        assert!(score_reply(&math, "", "17*23 = 391", &[]).passed);
        assert!(!score_reply(&math, "", "I think 400", &[]).passed);
        assert_eq!(last_number("see 1 then 22"), Some(22.0));

        let structured = Probe {
            category: "structured_output".into(),
            expect: Expect::JsonKeys {
                keys: vec!["name".into(), "age".into()],
            },
            ..probe(Expect::Exact { text: "x".into() })
        };
        assert!(
            score_reply(
                &structured,
                "",
                "```json\n{\"name\":\"Ada\",\"age\":36}\n```",
                &[]
            )
            .passed
        );

        let code = Probe {
            category: "coding".into(),
            expect: Expect::Code {
                language: "python".into(),
                assertions: "assert add(2, 3) == 5\nassert add(-1, 1) == 0\n".into(),
                must_contain: vec!["def add".into()],
            },
            ..probe(Expect::Exact { text: "x".into() })
        };
        let snippet = "```python\ndef add(a, b):\n    return a + b\n```";
        let verified = score_reply(&code, "", snippet, &[]);
        assert!(verified.passed, "{}", verified.detail);
        let broken = score_reply(
            &code,
            "",
            "```python\ndef add(a, b):\n    return 0\n```",
            &[],
        );
        assert!(!broken.passed, "{}", broken.detail);

        let needle = Probe {
            category: "long_context".into(),
            expect: Expect::Needle {
                needle: "The secret color is teal.".into(),
                filler_paragraphs: 4,
            },
            prompt: "What is the secret color?".into(),
            ..probe(Expect::Exact { text: "x".into() })
        };
        let prompt = render_prompt(&needle);
        assert!(prompt.contains("The secret color is teal."));
        assert!(prompt.contains("What is the secret color?"));
        assert!(score_reply(&needle, "", "teal", &[]).passed);
        assert!(!score_reply(&needle, "", "blue", &[]).passed);
    }

    #[test]
    fn saves_a_comparison_prompt_as_a_probe() {
        let dir = std::env::temp_dir().join(format!("oh-probes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let summary = save_prompt_probe(&dir, "What is 17 × 23?").unwrap();
        assert!(summary.id.starts_with("saved."));
        assert_eq!(summary.title, "What is 17 × 23?");
        assert_eq!(summary.category_label, "Latency");
        let loaded = load_all(Some(&dir)).unwrap();
        assert!(loaded.iter().any(|item| {
            item.probe.id == summary.id && item.probe.prompt == "What is 17 × 23?"
        }));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(save_prompt_probe(&dir, "  ").is_err());
    }

    async fn fake_ollama(body: String) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 8192];
            let _ = sock.read(&mut buf).await.unwrap();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });
        format!("http://{addr}")
    }

    #[test]
    fn vision_probes_carry_bundled_images() {
        let vision: Vec<Probe> = bundled()
            .unwrap()
            .into_iter()
            .filter(|p| p.category == "vision")
            .collect();
        assert_eq!(vision.len(), 4);
        for probe in &vision {
            assert!(probe.needs_vision());
            let images = probe_images(probe).unwrap();
            assert_eq!(images.len(), 1);
            assert_eq!(crate::vision::mime_of_base64(&images[0]), "image/png");
        }
        assert_eq!(category_label("vision"), "Vision");
        let mut bad = vision[0].clone();
        bad.images = vec!["builtin:nope".into()];
        assert!(
            probe_images(&bad)
                .unwrap_err()
                .contains("unknown built-in image")
        );
        bad.images = vec!["/etc/passwd".into()];
        assert!(validate(&bad).is_err());
    }

    #[tokio::test]
    async fn a_vision_probe_sends_its_image_and_scores_the_reply() {
        let body = "{\"message\":{\"role\":\"assistant\",\"content\":\"Red.\"},\"done\":true}\n";
        let url = fake_ollama(body.to_string()).await;
        let client = Client::Ollama(Ollama::new(url));
        let probe = bundled()
            .unwrap()
            .into_iter()
            .find(|p| p.id == "vision.color")
            .unwrap();
        let outcome = run_probe(
            &client,
            "llava",
            "ollama::llava",
            &probe,
            false,
            false,
            &AtomicBool::new(false),
        )
        .await;
        assert!(outcome.error.is_none(), "{:?}", outcome.error);
        assert!(outcome.score.passed, "{}", outcome.score.detail);
        let template = outcome.steps.iter().find(|s| s.kind == "template").unwrap();
        assert!(template.body.contains("[image: PNG"), "{}", template.body);
    }

    #[tokio::test]
    async fn a_tool_probe_can_run_with_its_tools_described_in_the_prompt() {
        let reply = serde_json::json!({
            "message": {"role": "assistant", "content": "<tool_call>{\"name\": \"get_weather\", \"arguments\": {\"city\": \"Paris\"}}</tool_call>"},
            "done": true
        });
        let url = fake_ollama(format!("{reply}\n")).await;
        let client = Client::Ollama(Ollama::new(url));
        let probe = bundled()
            .unwrap()
            .into_iter()
            .find(|p| p.id == "tools.weather")
            .unwrap();
        let outcome = run_probe(
            &client,
            "qwen",
            "ollama::qwen",
            &probe,
            false,
            true,
            &AtomicBool::new(false),
        )
        .await;
        assert!(outcome.score.passed, "{}", outcome.score.detail);
        let system = outcome.steps.iter().find(|s| s.kind == "system").unwrap();
        assert!(system.body.contains("<tool_call>"), "{}", system.body);
    }

    #[tokio::test]
    async fn runner_scores_a_fake_model_and_keeps_the_trace() {
        let body = "{\"message\":{\"role\":\"assistant\",\"content\":\"\",\"tool_calls\":[{\"function\":{\"name\":\"get_weather\",\"arguments\":{\"city\":\"Paris\"}}}]},\"done\":false}\n{\"done\":true,\"eval_count\":12,\"eval_duration\":400000000}\n";
        let url = fake_ollama(body.to_string()).await;
        let client = Client::Ollama(Ollama::new(url));
        let probe = bundled()
            .unwrap()
            .into_iter()
            .find(|p| p.id == "tools.weather")
            .unwrap();
        let outcome = run_probe(
            &client,
            "qwen",
            "ollama::qwen",
            &probe,
            true,
            false,
            &AtomicBool::new(false),
        )
        .await;
        assert!(outcome.error.is_none(), "{:?}", outcome.error);
        assert!(outcome.score.passed, "{}", outcome.score.detail);
        assert!(outcome.tokens_per_second.unwrap() > 1.0);
        assert!(outcome.steps.iter().any(|s| s.kind == "system"));
        assert!(outcome.steps.iter().any(|s| s.kind == "tools"));
        assert!(outcome.steps.iter().any(|s| s.kind == "template"));
        assert!(outcome.steps.iter().any(|s| s.kind == "model"));
        assert!(outcome.steps.iter().any(|s| s.kind == "timing"));

        let conn = crate::db::open_in_memory().unwrap();
        let trace_id = trace::persist(
            &conn,
            None,
            "probe",
            &probe.title,
            Some("ollama::qwen"),
            &outcome.steps,
        )
        .unwrap();
        let result = ProbeResultView {
            id: "r1".into(),
            probe_id: probe.id.clone(),
            title: probe.title.clone(),
            category: probe.category.clone(),
            model: "ollama::qwen".into(),
            score: outcome.score.score,
            passed: true,
            latency_ms: outcome.latency_ms,
            tokens_per_second: outcome.tokens_per_second,
            output: outcome.output,
            detail: outcome.score.detail,
            error: None,
            trace_id: Some(trace_id),
            steps: outcome.steps,
            repro: crate::repro::Repro::unknown(),
            ttft_ns: outcome.ttft_ns,
            vram_bytes: None,
        };
        let session = save_session(
            &conn,
            "session-1",
            "Evening check",
            &["ollama::qwen".into()],
            &[result],
        )
        .unwrap();
        let loaded = get_session(&conn, &session.id).unwrap();
        assert_eq!(loaded.results.len(), 1);
        assert!(loaded.results[0].passed);
        assert!(
            loaded.results[0]
                .steps
                .iter()
                .any(|s| s.kind == "tool_call" || s.kind == "model")
        );
        assert_eq!(list_sessions(&conn).unwrap().len(), 1);
        assert_eq!(loaded.estimate.duration_basis, "parts");
        assert!(loaded.estimate.energy_wh.is_some());
        assert_eq!(loaded.estimate.power_source, "estimated");
    }

    #[tokio::test]
    async fn a_run_keeps_ollama_duration_in_the_energy_estimate() {
        let body = "{\"message\":{\"role\":\"assistant\",\"content\":\"pong\"},\"done\":false}\n{\"done\":true,\"prompt_eval_count\":20,\"eval_count\":4,\"total_duration\":500000000,\"eval_duration\":400000000}\n";
        let url = fake_ollama(body.to_string()).await;
        let client = Client::Ollama(Ollama::new(url));
        let probe = bundled()
            .unwrap()
            .into_iter()
            .find(|p| p.id == "instruct.exact")
            .unwrap();
        let outcome = run_probe(
            &client,
            "qwen",
            "ollama::qwen",
            &probe,
            false,
            false,
            &AtomicBool::new(false),
        )
        .await;
        let conn = crate::db::open_in_memory().unwrap();
        let result = ProbeResultView {
            id: "r1".into(),
            probe_id: probe.id.clone(),
            title: probe.title.clone(),
            category: probe.category.clone(),
            model: "ollama::qwen".into(),
            score: outcome.score.score,
            passed: outcome.score.passed,
            latency_ms: outcome.latency_ms,
            tokens_per_second: outcome.tokens_per_second,
            output: outcome.output,
            detail: outcome.score.detail,
            error: None,
            trace_id: None,
            steps: outcome.steps,
            repro: crate::repro::Repro::unknown(),
            ttft_ns: outcome.ttft_ns,
            vram_bytes: None,
        };
        let session =
            save_session(&conn, "s", "check", &["ollama::qwen".into()], &[result]).unwrap();
        assert_eq!(session.estimate.duration_basis, "total");
        assert_eq!(session.estimate.duration_ns, Some(500_000_000));
        assert_eq!(session.estimate.prompt_tokens, Some(20));
        assert_eq!(session.estimate.completion_tokens, Some(4));
        let expected = crate::cost::energy_wh(500_000_000, session.estimate.watts).unwrap();
        assert!((session.estimate.energy_wh.unwrap() - expected).abs() < 1e-9);
        assert!(
            session.estimate.summary.contains("estimate")
                || session.estimate.summary.contains("measured")
        );
        assert!(!session.estimate.cloud.is_empty());
    }
    #[test]
    fn point_probes_read_answers_through_the_family_adapter() {
        let probe = bundled()
            .unwrap()
            .into_iter()
            .find(|p| p.id == "point.save")
            .unwrap();
        assert!(probe.needs_vision());
        // The Save button spans 645..770 × 440..476 on an 800×500 image.
        let rel = score_reply(&probe, "ollama::qwen3-vl:8b", "(885, 916)", &[]);
        assert!(rel.passed, "{}", rel.detail);
        let px = score_reply(
            &probe,
            "lmstudio::ui-tars-1.5-7b",
            "click(start_box='(700,458)')",
            &[],
        );
        assert!(px.passed, "{}", px.detail);
        // The same pixel answer read on a 0–1000 grid lands far off.
        let wrong = score_reply(&probe, "ollama::qwen3-vl:8b", "(700, 458)", &[]);
        assert!(
            !wrong.passed && wrong.detail.contains("outside"),
            "{}",
            wrong.detail
        );
        let none = score_reply(&probe, "", "I can't see it", &[]);
        assert!(
            !none.passed && none.detail.contains("No point"),
            "{}",
            none.detail
        );
    }

    #[test]
    fn computer_probes_are_in_the_suite() {
        let suite = bundled().unwrap();
        let count = |c: &str| suite.iter().filter(|p| p.category == c).count();
        assert_eq!((count("computer_tree"), count("computer_point")), (4, 4));
        assert_eq!(category_label("computer_point"), "Can click");
    }
}
