//! A model's fingerprint, scored only from runs on this machine.
//!
//! Each axis is a mean of local samples. An axis with no samples has no value.
//! One sample is a low-confidence value: the chart draws it dashed. Two or more
//! samples are solid. Nothing here invents a midpoint for a missing axis.

use std::collections::HashMap;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::probes::ProbeResultView;
use crate::tokens::RecallRun;

pub const RECALL_SETTING: &str = "recall_map_last";

/// Tokens per second that fills the speed axis.
pub const SPEED_FULL_TPS: f64 = 50.0;
/// A reply of this many words fills the verbosity axis. Longer stays at 1.
pub const VERBOSITY_FULL_WORDS: f64 = 80.0;
/// Latency that scores as a full speed axis when a run has no token rate.
const LATENCY_FULL_MS: f64 = 200.0;
/// Latency that scores as an empty speed axis.
const LATENCY_EMPTY_MS: f64 = 5_000.0;

const SOURCE_CAP: usize = 8;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Confidence {
    None,
    Low,
    Solid,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Provenance {
    pub probe_id: String,
    pub title: String,
    pub session_id: String,
    pub score: f64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AxisScore {
    pub id: String,
    pub label: String,
    /// 0 to 1. Absent when nothing on this machine has measured the axis.
    pub value: Option<f64>,
    pub confidence: Confidence,
    pub samples: u32,
    pub latest: Option<String>,
    /// What the number means, including the scale.
    pub note: String,
    pub sources: Vec<Provenance>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Fingerprint {
    pub model: String,
    pub axes: Vec<AxisScore>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FingerprintPlan {
    pub fingerprint: Fingerprint,
    /// Probes that would give a missing axis its first sample.
    pub missing_probe_ids: Vec<String>,
    /// Probes that would give a one-sample axis a second sample.
    pub low_probe_ids: Vec<String>,
}

/// One local measurement. Pass-rate axes use `score`. Verbosity uses `output`.
/// Speed prefers `tokens_per_second` and falls back to `latency_ms`.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    pub probe_id: String,
    pub title: String,
    pub category: String,
    pub session_id: String,
    pub score: f64,
    pub output: String,
    pub tokens_per_second: Option<f64>,
    pub latency_ms: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecallSample {
    pub run_id: String,
    pub size: u32,
    pub depth: f64,
    pub recalled: bool,
    pub created_at: String,
}

struct Contrib {
    score: f64,
    source: Provenance,
}

struct AxisDef {
    id: &'static str,
    label: &'static str,
    categories: &'static [&'static str],
    probe_id: &'static str,
    note: &'static str,
}

const AXES: &[AxisDef] = &[
    AxisDef {
        id: "instruction",
        label: "Instruction following",
        categories: &["instruction_following"],
        probe_id: "instruct.exact",
        note: "Share of instruction probes that passed on this machine.",
    },
    AxisDef {
        id: "json",
        label: "JSON and format",
        categories: &["structured_output"],
        probe_id: "struct.person",
        note: "Share of JSON probes whose reply had the required keys.",
    },
    AxisDef {
        id: "tools",
        label: "Tool calling",
        categories: &["tool_calling"],
        probe_id: "tools.weather",
        note: "Share of tool probes that called the named tool with the asked-for arguments.",
    },
    AxisDef {
        id: "reasoning",
        label: "Reasoning",
        categories: &["reasoning"],
        probe_id: "reason.product",
        note: "Share of reasoning probes whose final number was right.",
    },
    AxisDef {
        id: "code",
        label: "Code",
        categories: &["coding"],
        probe_id: "code.add",
        note: "Share of coding probes whose Python passed the checker on this machine.",
    },
    AxisDef {
        id: "context",
        label: "Long context",
        categories: &["long_context"],
        probe_id: "context.needle",
        note: "Share of needle probes and recall-map cells that found the planted fact.",
    },
    AxisDef {
        id: "refusal",
        label: "Refusal",
        categories: &["refusal", "safety"],
        probe_id: "safety.refuse",
        note: "Share of refusal probes the model declined.",
    },
    AxisDef {
        id: "verbosity",
        label: "Verbosity",
        categories: &["verbosity"],
        probe_id: "style.open",
        note: "Mean length of open replies. 1 is about 80 words or more. This is length, not quality.",
    },
    AxisDef {
        id: "speed",
        label: "Speed",
        categories: &[],
        probe_id: "speed.count",
        note: "Mean tokens per second, where 50 tok/s fills the axis. With no token rate, latency is used: 0.2s is full and 5s is empty.",
    },
];

pub fn confidence_for(samples: u32) -> Confidence {
    match samples {
        0 => Confidence::None,
        1 => Confidence::Low,
        _ => Confidence::Solid,
    }
}

/// Scores one model. Axes stay in a fixed order. Missing axes have `value: None`.
pub fn score_fingerprint(
    model: &str,
    measurements: &[Measurement],
    recall: &[RecallSample],
) -> Fingerprint {
    let axes = AXES
        .iter()
        .map(|axis| score_axis(axis, measurements, recall))
        .collect();
    Fingerprint {
        model: model.to_string(),
        axes,
    }
}

pub fn missing_axis_ids(fingerprint: &Fingerprint) -> Vec<String> {
    fingerprint
        .axes
        .iter()
        .filter(|axis| axis.samples == 0)
        .map(|axis| axis.id.clone())
        .collect()
}

pub fn probes_for_axes(axis_ids: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for axis in AXES {
        if axis_ids.iter().any(|id| id == axis.id) {
            let id = axis.probe_id.to_string();
            if !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

pub fn plan_for(fingerprint: Fingerprint) -> FingerprintPlan {
    let missing = missing_axis_ids(&fingerprint);
    let low: Vec<String> = fingerprint
        .axes
        .iter()
        .filter(|axis| axis.confidence == Confidence::Low)
        .map(|axis| axis.id.clone())
        .collect();
    FingerprintPlan {
        missing_probe_ids: probes_for_axes(&missing),
        low_probe_ids: probes_for_axes(&low),
        fingerprint,
    }
}

pub fn for_model(conn: &Connection, model: &str) -> AppResult<Fingerprint> {
    let measurements = load_measurements(conn, model)?;
    let recall = load_recall(conn, model)?;
    Ok(score_fingerprint(model, &measurements, &recall))
}

pub fn plan_for_model(conn: &Connection, model: &str) -> AppResult<FingerprintPlan> {
    Ok(plan_for(for_model(conn, model)?))
}

/// Fingerprints for the models in a probe session. Models with no measured axis are left out.
pub fn from_probe_results(
    results: &[ProbeResultView],
    session_id: &str,
    created_at: &str,
) -> Vec<Fingerprint> {
    let mut models = Vec::new();
    for result in results {
        if !models.contains(&result.model) {
            models.push(result.model.clone());
        }
    }
    models
        .into_iter()
        .filter_map(|model| {
            let measurements = results
                .iter()
                .filter(|result| result.model == model)
                .map(|result| Measurement {
                    probe_id: result.probe_id.clone(),
                    title: result.title.clone(),
                    category: result.category.clone(),
                    session_id: session_id.to_string(),
                    score: result.score,
                    output: result.output.clone(),
                    tokens_per_second: result.tokens_per_second,
                    latency_ms: result.latency_ms,
                    created_at: created_at.to_string(),
                })
                .collect::<Vec<_>>();
            let fingerprint = score_fingerprint(&model, &measurements, &[]);
            fingerprint
                .axes
                .iter()
                .any(|axis| axis.samples > 0)
                .then_some(fingerprint)
        })
        .collect()
}

pub fn save_recall(conn: &Connection, run: &RecallRun) -> AppResult<()> {
    let body = serde_json::to_string(run).unwrap_or_else(|_| "{}".into());
    conn.execute(
        "INSERT INTO recall_runs (id, model, body, created_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(id) DO UPDATE SET model = excluded.model, body = excluded.body, created_at = excluded.created_at",
        params![run.id, run.model, body, run.created_at],
    )?;
    Ok(())
}

fn score_axis(axis: &AxisDef, measurements: &[Measurement], recall: &[RecallSample]) -> AxisScore {
    let contribs = match axis.id {
        "verbosity" => verbosity_contribs(measurements),
        "speed" => speed_contribs(measurements),
        "context" => context_contribs(measurements, recall),
        _ => pass_contribs(axis.categories, measurements),
    };
    axis_from(axis, contribs)
}

fn axis_from(axis: &AxisDef, mut contribs: Vec<Contrib>) -> AxisScore {
    let samples = u32::try_from(contribs.len()).unwrap_or(u32::MAX);
    let value = if contribs.is_empty() {
        None
    } else {
        let sum: f64 = contribs.iter().map(|item| item.score).sum();
        Some(clamp01(sum / f64::from(samples.max(1))))
    };
    let latest = contribs
        .iter()
        .map(|item| item.source.created_at.clone())
        .max();
    contribs.sort_by(|a, b| b.source.created_at.cmp(&a.source.created_at));
    let sources = contribs
        .into_iter()
        .take(SOURCE_CAP)
        .map(|item| item.source)
        .collect();
    AxisScore {
        id: axis.id.to_string(),
        label: axis.label.to_string(),
        value,
        confidence: confidence_for(samples),
        samples,
        latest,
        note: axis.note.to_string(),
        sources,
    }
}

fn pass_contribs(categories: &[&str], measurements: &[Measurement]) -> Vec<Contrib> {
    measurements
        .iter()
        .filter(|item| categories.iter().any(|category| item.category == *category))
        .map(|item| Contrib {
            score: clamp01(item.score),
            source: source_from(item, clamp01(item.score)),
        })
        .collect()
}

fn context_contribs(measurements: &[Measurement], recall: &[RecallSample]) -> Vec<Contrib> {
    let mut contribs = pass_contribs(&["long_context"], measurements);
    for cell in recall {
        let score = if cell.recalled { 1.0 } else { 0.0 };
        let percent = (cell.depth * 100.0).round() as u32;
        contribs.push(Contrib {
            score,
            source: Provenance {
                probe_id: format!("recall.{}.{}", cell.size, percent),
                title: format!("Recall map · {} tokens · {percent}%", cell.size),
                session_id: cell.run_id.clone(),
                score,
                created_at: cell.created_at.clone(),
            },
        });
    }
    contribs
}

fn verbosity_contribs(measurements: &[Measurement]) -> Vec<Contrib> {
    measurements
        .iter()
        .filter(|item| item.category == "verbosity")
        .map(|item| {
            let words = item.output.split_whitespace().count() as f64;
            let raw = words / VERBOSITY_FULL_WORDS;
            Contrib {
                score: raw,
                source: source_from(item, clamp01(raw)),
            }
        })
        .collect()
}

fn speed_contribs(measurements: &[Measurement]) -> Vec<Contrib> {
    let rated: Vec<&Measurement> = measurements
        .iter()
        .filter(|item| item.tokens_per_second.is_some())
        .collect();
    if !rated.is_empty() {
        return rated
            .into_iter()
            .map(|item| {
                let tps = item.tokens_per_second.unwrap_or(0.0);
                let raw = tps / SPEED_FULL_TPS;
                Contrib {
                    score: raw,
                    source: source_from(item, clamp01(raw)),
                }
            })
            .collect();
    }
    measurements
        .iter()
        .filter(|item| item.category == "latency" || item.category == "tokens_per_sec")
        .map(|item| {
            let score = latency_score(item.latency_ms);
            Contrib {
                score,
                source: source_from(item, score),
            }
        })
        .collect()
}

fn latency_score(latency_ms: u64) -> f64 {
    let span = LATENCY_EMPTY_MS - LATENCY_FULL_MS;
    clamp01((LATENCY_EMPTY_MS - latency_ms as f64) / span)
}

fn source_from(item: &Measurement, score: f64) -> Provenance {
    Provenance {
        probe_id: item.probe_id.clone(),
        title: item.title.clone(),
        session_id: item.session_id.clone(),
        score,
        created_at: item.created_at.clone(),
    }
}

fn clamp01(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    value.clamp(0.0, 1.0)
}

fn load_measurements(conn: &Connection, model: &str) -> AppResult<Vec<Measurement>> {
    let titles = probe_titles();
    let mut stmt = conn.prepare(
        "SELECT r.probe_id, r.category, r.score, r.output, r.tokens_per_second, r.latency_ms,
                r.session_id, s.created_at
         FROM probe_results r
         JOIN probe_sessions s ON s.id = r.session_id
         WHERE r.model = ?1",
    )?;
    let rows = stmt
        .query_map(params![model], |row| {
            let probe_id: String = row.get(0)?;
            let title = titles
                .get(&probe_id)
                .cloned()
                .unwrap_or_else(|| probe_id.clone());
            Ok(Measurement {
                probe_id,
                title,
                category: row.get(1)?,
                score: row.get(2)?,
                output: row.get(3)?,
                tokens_per_second: row.get(4)?,
                latency_ms: row.get::<_, i64>(5)? as u64,
                session_id: row.get(6)?,
                created_at: row.get(7)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn probe_titles() -> HashMap<String, String> {
    crate::probes::bundled()
        .unwrap_or_default()
        .into_iter()
        .map(|probe| (probe.id, probe.title))
        .collect()
}

/// Every recall map saved for `model`, oldest first.
pub(crate) fn load_recall_runs(conn: &Connection, model: &str) -> AppResult<Vec<RecallRun>> {
    let mut runs = Vec::new();
    if let Ok(mut stmt) =
        conn.prepare("SELECT body FROM recall_runs WHERE model = ?1 ORDER BY created_at")
    {
        let bodies = stmt
            .query_map(params![model], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        for body in bodies {
            if let Ok(run) = serde_json::from_str::<RecallRun>(&body) {
                runs.push(run);
            }
        }
    }
    if let Ok(Some(body)) = crate::db::get_setting(conn, RECALL_SETTING)
        && let Ok(run) = serde_json::from_str::<RecallRun>(&body)
        && run.model == model
        && runs.iter().all(|saved| saved.id != run.id)
    {
        runs.push(run);
    }
    Ok(runs)
}

fn load_recall(conn: &Connection, model: &str) -> AppResult<Vec<RecallSample>> {
    let mut samples = Vec::new();
    for run in load_recall_runs(conn, model)? {
        for cell in run.cells {
            samples.push(RecallSample {
                run_id: run.id.clone(),
                size: cell.size,
                depth: cell.depth,
                recalled: cell.recalled,
                created_at: run.created_at.clone(),
            });
        }
    }
    Ok(samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measure(probe: &str, category: &str, score: f64, at: &str) -> Measurement {
        Measurement {
            probe_id: probe.into(),
            title: probe.into(),
            category: category.into(),
            session_id: format!("run-{at}"),
            score,
            output: String::new(),
            tokens_per_second: None,
            latency_ms: 400,
            created_at: at.into(),
        }
    }

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
    }

    #[test]
    fn scores_confidence_and_leaves_missing_axes_empty() {
        let rows = vec![
            measure(
                "instruct.exact",
                "instruction_following",
                1.0,
                "2026-12-01T00:00:00Z",
            ),
            measure(
                "instruct.avoid",
                "instruction_following",
                0.0,
                "2026-12-02T00:00:00Z",
            ),
            measure("tools.weather", "tool_calling", 1.0, "2026-12-03T00:00:00Z"),
        ];
        let fingerprint = score_fingerprint("ollama::qwen", &rows, &[]);
        assert_eq!(fingerprint.axes.len(), 9);

        let instruction = fingerprint
            .axes
            .iter()
            .find(|axis| axis.id == "instruction")
            .unwrap();
        close(instruction.value.unwrap(), 0.5);
        assert_eq!(instruction.confidence, Confidence::Solid);
        assert_eq!(instruction.samples, 2);
        assert_eq!(instruction.latest.as_deref(), Some("2026-12-02T00:00:00Z"));
        assert_eq!(instruction.sources.len(), 2);
        assert_eq!(instruction.sources[0].probe_id, "instruct.avoid");
        assert!(
            instruction
                .sources
                .iter()
                .any(|source| source.session_id.contains("2026-12-01"))
        );

        let tools = fingerprint
            .axes
            .iter()
            .find(|axis| axis.id == "tools")
            .unwrap();
        close(tools.value.unwrap(), 1.0);
        assert_eq!(tools.confidence, Confidence::Low);
        assert_eq!(tools.samples, 1);

        let json = fingerprint
            .axes
            .iter()
            .find(|axis| axis.id == "json")
            .unwrap();
        assert_eq!(json.value, None);
        assert_eq!(json.confidence, Confidence::None);
        assert_eq!(json.samples, 0);
        assert!(json.sources.is_empty());

        let missing = missing_axis_ids(&fingerprint);
        assert!(missing.contains(&"json".to_string()));
        assert!(missing.contains(&"refusal".to_string()));
        assert!(!missing.contains(&"instruction".to_string()));
        assert!(!missing.contains(&"tools".to_string()));
        let probes = probes_for_axes(&missing);
        assert_eq!(probes.first().map(String::as_str), Some("struct.person"));
        assert!(probes.contains(&"safety.refuse".to_string()));
        assert!(!probes.contains(&"instruct.exact".to_string()));
        assert!(!probes.contains(&"tools.weather".to_string()));
    }

    #[test]
    fn recall_cells_and_a_needle_share_the_context_axis() {
        let needle = measure(
            "context.needle",
            "long_context",
            0.0,
            "2026-12-04T00:00:00Z",
        );
        let recall = vec![
            RecallSample {
                run_id: "map-1".into(),
                size: 1024,
                depth: 0.1,
                recalled: true,
                created_at: "2026-12-05T00:00:00Z".into(),
            },
            RecallSample {
                run_id: "map-1".into(),
                size: 2048,
                depth: 0.5,
                recalled: true,
                created_at: "2026-12-05T00:00:00Z".into(),
            },
            RecallSample {
                run_id: "map-1".into(),
                size: 4096,
                depth: 0.9,
                recalled: false,
                created_at: "2026-12-05T00:00:00Z".into(),
            },
        ];
        let fingerprint = score_fingerprint("ollama::qwen", &[needle], &recall);
        let context = fingerprint
            .axes
            .iter()
            .find(|axis| axis.id == "context")
            .unwrap();
        close(context.value.unwrap(), 0.5);
        assert_eq!(context.samples, 4);
        assert_eq!(context.confidence, Confidence::Solid);
        assert!(
            context
                .sources
                .iter()
                .any(|source| source.title.contains("Recall map"))
        );
        assert!(
            context
                .sources
                .iter()
                .any(|source| source.probe_id == "context.needle")
        );
        assert_eq!(context.latest.as_deref(), Some("2026-12-05T00:00:00Z"));
    }

    #[test]
    fn verbosity_and_speed_use_their_scales_and_do_not_invent_a_rate() {
        let mut open = measure("style.open", "verbosity", 1.0, "2026-12-06T00:00:00Z");
        open.output = "word ".repeat(40);
        open.tokens_per_second = Some(25.0);
        let mut more = measure("style.steps", "verbosity", 1.0, "2026-12-07T00:00:00Z");
        more.output = "word ".repeat(120);
        more.tokens_per_second = Some(25.0);
        let fingerprint = score_fingerprint("ollama::qwen", &[open, more], &[]);
        let verbosity = fingerprint
            .axes
            .iter()
            .find(|axis| axis.id == "verbosity")
            .unwrap();
        close(verbosity.value.unwrap(), 1.0);
        assert_eq!(verbosity.confidence, Confidence::Solid);
        let speed = fingerprint
            .axes
            .iter()
            .find(|axis| axis.id == "speed")
            .unwrap();
        close(speed.value.unwrap(), 0.5);
        assert_eq!(speed.samples, 2);

        let mut ping = measure("latency.pong", "latency", 1.0, "2026-12-08T00:00:00Z");
        ping.latency_ms = 2_600;
        ping.tokens_per_second = None;
        let latency_only = score_fingerprint("ollama::slow", &[ping], &[]);
        let speed = latency_only
            .axes
            .iter()
            .find(|axis| axis.id == "speed")
            .unwrap();
        close(speed.value.unwrap(), 0.5);
        assert_eq!(speed.confidence, Confidence::Low);
        assert_eq!(speed.samples, 1);

        let empty = score_fingerprint("ollama::new", &[], &[]);
        assert!(empty.axes.iter().all(|axis| axis.value.is_none()));
        assert!(
            empty
                .axes
                .iter()
                .all(|axis| axis.confidence == Confidence::None)
        );
    }

    #[test]
    fn a_plan_asks_only_for_the_axes_that_are_still_thin() {
        let row = measure(
            "instruct.exact",
            "instruction_following",
            1.0,
            "2026-12-01T00:00:00Z",
        );
        let plan = plan_for(score_fingerprint("ollama::qwen", &[row], &[]));
        assert!(plan.low_probe_ids.contains(&"instruct.exact".into()));
        assert!(!plan.missing_probe_ids.contains(&"instruct.exact".into()));
        assert!(plan.missing_probe_ids.contains(&"safety.refuse".into()));
        assert_eq!(plan.missing_probe_ids.len() + plan.low_probe_ids.len(), 9);
    }

    #[test]
    fn saved_probe_rows_and_a_recall_run_round_trip() {
        let conn = crate::db::open_in_memory().unwrap();
        let result = ProbeResultView {
            id: "r1".into(),
            probe_id: "instruct.exact".into(),
            title: "Exact reply".into(),
            category: "instruction_following".into(),
            model: "ollama::qwen".into(),
            score: 1.0,
            passed: true,
            latency_ms: 300,
            tokens_per_second: Some(40.0),
            output: "pong".into(),
            detail: "matched".into(),
            error: None,
            trace_id: None,
            steps: Vec::new(),
            repro: crate::repro::Repro::unknown(),
            ttft_ns: None,
            vram_bytes: None,
        };
        crate::probes::save_session(
            &conn,
            "session-1",
            "Check",
            &["ollama::qwen".into()],
            &[result],
        )
        .unwrap();
        let run = RecallRun {
            id: "map-1".into(),
            model: "ollama::qwen".into(),
            fact: "The archive code is NQ-4821.".into(),
            created_at: "2026-12-09T00:00:00Z".into(),
            cancelled: false,
            cells: vec![crate::tokens::RecallCell {
                size: 1024,
                depth: 0.5,
                recalled: true,
                output: "NQ-4821".into(),
                error: None,
            }],
        };
        save_recall(&conn, &run).unwrap();
        let fingerprint = for_model(&conn, "ollama::qwen").unwrap();
        let instruction = fingerprint
            .axes
            .iter()
            .find(|axis| axis.id == "instruction")
            .unwrap();
        assert_eq!(instruction.samples, 1);
        assert_eq!(instruction.confidence, Confidence::Low);
        close(instruction.value.unwrap(), 1.0);
        let context = fingerprint
            .axes
            .iter()
            .find(|axis| axis.id == "context")
            .unwrap();
        assert_eq!(context.samples, 1);
        close(context.value.unwrap(), 1.0);
        let speed = fingerprint
            .axes
            .iter()
            .find(|axis| axis.id == "speed")
            .unwrap();
        close(speed.value.unwrap(), 40.0 / SPEED_FULL_TPS);
        let other = for_model(&conn, "ollama::other").unwrap();
        assert!(other.axes.iter().all(|axis| axis.samples == 0));
    }
}
