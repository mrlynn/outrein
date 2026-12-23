//! An experiment card is a result someone can open later and run again.
//! A match is called similar. The same numbers on another machine are not
//! identical: temperature 0 and a fixed seed can still diverge across hardware.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::bakeoff::BakeoffDetail;
use crate::error::{AppError, AppResult};
use crate::fingerprint::{self, Fingerprint, Measurement};
use crate::lab::ExperimentView;
use crate::probes::ProbeSession;
use crate::repro::{self, Repro};

pub const CARD_SCHEMA: u32 = 1;

pub const SIMILAR_NOTE: &str = "Outputs can differ across hardware even at temperature 0 with a fixed seed. A match here is similar, not identical.";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentCard {
    pub schema: u32,
    pub id: String,
    pub kind: CardKind,
    pub title: String,
    pub question: String,
    pub created_at: String,
    pub dials: Vec<CardDial>,
    pub verdict: String,
    pub chart: Vec<ChartBar>,
    pub repro: Repro,
    pub models: Vec<CardModel>,
    pub points: Vec<ScorePoint>,
    pub rerun: RerunRecipe,
    pub note: String,
    /// Local fingerprint when any axis was measured. Older cards omit it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprints: Option<Vec<Fingerprint>>,
    /// Energy and hosted-price estimate from the run that made the card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate: Option<crate::cost::CostEstimate>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CardKind {
    Probe,
    Bakeoff,
    Lab,
    Prove,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CardDial {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChartBar {
    pub label: String,
    pub model: String,
    pub value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CardModel {
    pub model: String,
    pub digest: String,
    pub quantization: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ScorePoint {
    pub probe_id: String,
    pub label: String,
    pub model: String,
    pub score: f64,
    pub passed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RerunRecipe {
    #[serde(rename_all = "camelCase")]
    Probes {
        probe_ids: Vec<String>,
        models: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    Bakeoff {
        prompt: String,
        models: Vec<String>,
        use_tools: bool,
        workspace: String,
        profile_id: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Lab {
        model: String,
        probe_ids: Vec<String>,
        variant_a: Value,
        variant_b: Value,
        repetitions: u32,
    },
    #[serde(rename_all = "camelCase")]
    Prove {
        models: Vec<String>,
        suite: String,
        repetitions: u32,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CardSummary {
    pub id: String,
    pub kind: CardKind,
    pub title: String,
    pub question: String,
    pub verdict: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ComparisonRow {
    pub label: String,
    pub model: String,
    pub card_passed: bool,
    pub local_passed: bool,
    pub card_score: f64,
    pub local_score: f64,
    /// `similar` when the pass or fail agrees, `different` when it does not.
    /// The word identical is never used.
    pub relation: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub rows: Vec<ComparisonRow>,
    pub summary: String,
    pub note: String,
}

pub fn parse_card(text: &str) -> Result<ExperimentCard, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|err| format!("card is not JSON: {err}"))?;
    let obj = value.as_object().ok_or("a card is a JSON object")?;
    let schema = obj
        .get("schema")
        .and_then(Value::as_u64)
        .ok_or("card is missing schema")?;
    if schema != u64::from(CARD_SCHEMA) {
        return Err(format!(
            "this card uses schema {schema}; this app reads schema {CARD_SCHEMA}"
        ));
    }
    for key in [
        "id",
        "kind",
        "title",
        "question",
        "createdAt",
        "dials",
        "verdict",
        "chart",
        "repro",
        "models",
        "points",
        "rerun",
        "note",
    ] {
        if !obj.contains_key(key) {
            return Err(format!("card is missing {key}"));
        }
    }
    let card: ExperimentCard = serde_json::from_value(value)
        .map_err(|err| format!("card does not match the schema: {err}"))?;
    if card.title.trim().is_empty() || card.question.trim().is_empty() {
        return Err("a card needs a title and a question".into());
    }
    if card.points.is_empty() {
        return Err("a card needs at least one result".into());
    }
    if card.note.trim().is_empty() {
        return Err("a card needs the note about similar results".into());
    }
    Ok(card)
}

pub fn export_json(card: &ExperimentCard) -> Result<String, String> {
    serde_json::to_string_pretty(card).map_err(|err| err.to_string())
}

/// Side-by-side comparison. Equal scores are still "similar".
pub fn compare_points(card: &[ScorePoint], fresh: &[ScorePoint]) -> Comparison {
    let mut rows = Vec::new();
    for point in card {
        let local = fresh
            .iter()
            .find(|item| item.probe_id == point.probe_id && item.model == point.model);
        let (local_passed, local_score, relation) = match local {
            Some(item) if item.passed == point.passed => (item.passed, item.score, "similar"),
            Some(item) => (item.passed, item.score, "different"),
            None => (false, 0.0, "different"),
        };
        rows.push(ComparisonRow {
            label: point.label.clone(),
            model: point.model.clone(),
            card_passed: point.passed,
            local_passed,
            card_score: point.score,
            local_score,
            relation: relation.to_string(),
        });
    }
    let similar = rows.iter().filter(|row| row.relation == "similar").count();
    let summary = if rows.is_empty() {
        "Nothing to compare.".into()
    } else if similar == rows.len() {
        format!("{similar} of {} are similar.", rows.len())
    } else {
        format!("{similar} of {} are similar. The rest differ.", rows.len())
    };
    Comparison {
        rows,
        summary,
        note: SIMILAR_NOTE.to_string(),
    }
}

pub fn from_probe_session(session: &ProbeSession) -> ExperimentCard {
    let points: Vec<ScorePoint> = session
        .results
        .iter()
        .map(|result| ScorePoint {
            probe_id: result.probe_id.clone(),
            label: result.title.clone(),
            model: result.model.clone(),
            score: result.score,
            passed: result.passed,
        })
        .collect();
    let models = model_lines(
        &session
            .results
            .iter()
            .map(|result| {
                (
                    result.model.clone(),
                    result.repro.digest.clone(),
                    result.repro.quantization.clone(),
                )
            })
            .collect::<Vec<_>>(),
    );
    let repro = session
        .results
        .first()
        .map(|result| result.repro.clone())
        .unwrap_or_else(Repro::unknown);
    let question = question_from_titles(
        &session
            .results
            .iter()
            .map(|result| result.title.clone())
            .collect::<Vec<_>>(),
    );
    let verdict = verdict_from(&points);
    ExperimentCard {
        schema: CARD_SCHEMA,
        id: uuid::Uuid::new_v4().to_string(),
        kind: CardKind::Probe,
        title: session.title.clone(),
        question,
        created_at: session.created_at.clone(),
        dials: dials_from(&repro),
        verdict: verdict.clone(),
        chart: chart_from(&points),
        repro,
        models,
        rerun: RerunRecipe::Probes {
            probe_ids: unique_ids(session.results.iter().map(|result| result.probe_id.clone())),
            models: session.models.clone(),
        },
        points,
        note: SIMILAR_NOTE.into(),
        fingerprints: probe_fingerprints(session),
        estimate: Some(session.estimate.clone()),
    }
}

pub fn from_bakeoff(detail: &BakeoffDetail) -> ExperimentCard {
    let points: Vec<ScorePoint> = detail
        .runs
        .iter()
        .map(|run| ScorePoint {
            probe_id: "bakeoff".into(),
            label: "Bake-off".into(),
            model: run.model.clone(),
            score: if run.verify_ok == Some(true) {
                1.0
            } else {
                0.0
            },
            passed: run.error.is_none() && run.verify_ok != Some(false),
        })
        .collect();
    let repro = detail
        .runs
        .first()
        .map(|run| run.repro.clone())
        .unwrap_or_else(Repro::unknown);
    let models = model_lines(
        &detail
            .runs
            .iter()
            .map(|run| {
                (
                    run.model.clone(),
                    run.repro.digest.clone(),
                    run.repro.quantization.clone(),
                )
            })
            .collect::<Vec<_>>(),
    );
    let question = detail.prompt.chars().take(280).collect::<String>();
    ExperimentCard {
        schema: CARD_SCHEMA,
        id: uuid::Uuid::new_v4().to_string(),
        kind: CardKind::Bakeoff,
        title: "Bake-off".into(),
        question,
        created_at: detail.created_at.clone(),
        dials: {
            let mut dials = dials_from(&repro);
            dials.insert(
                0,
                CardDial {
                    name: "Workspace".into(),
                    value: detail.workspace.clone(),
                },
            );
            dials
        },
        verdict: verdict_from(&points),
        chart: chart_from(&points),
        repro,
        models,
        rerun: RerunRecipe::Bakeoff {
            prompt: detail.prompt.clone(),
            models: detail.runs.iter().map(|run| run.model.clone()).collect(),
            use_tools: detail
                .runs
                .first()
                .and_then(|run| run.repro.harness_options.get("useTools"))
                .and_then(Value::as_bool)
                .unwrap_or(true),
            workspace: detail.workspace.clone(),
            profile_id: detail.profile_id.clone(),
        },
        points,
        note: SIMILAR_NOTE.into(),
        fingerprints: bakeoff_fingerprints(detail),
        estimate: Some(detail.estimate.clone()),
    }
}

pub fn from_experiment(experiment: &ExperimentView) -> ExperimentCard {
    let mut buckets: Vec<(ScorePoint, u32)> = Vec::new();
    for trial in &experiment.trials {
        let label = format!("{} · {}", trial.title, trial.variant.to_uppercase());
        if let Some((existing, count)) = buckets
            .iter_mut()
            .find(|(point, _)| point.probe_id == trial.probe_id && point.model == trial.variant)
        {
            *count += 1;
            existing.score += trial.score;
            existing.passed = existing.passed && trial.passed;
        } else {
            buckets.push((
                ScorePoint {
                    probe_id: trial.probe_id.clone(),
                    label,
                    model: trial.variant.clone(),
                    score: trial.score,
                    passed: trial.passed,
                },
                1,
            ));
        }
    }
    let buckets: Vec<ScorePoint> = buckets
        .into_iter()
        .map(|(mut point, count)| {
            point.score /= f64::from(count);
            point
        })
        .collect();
    let repro = experiment.repro.clone();
    let question = format!(
        "What changes when {} moves, on {}?",
        experiment
            .dial
            .map(|dial| dial.label().to_string())
            .unwrap_or_else(|| "one dial".into()),
        experiment.model
    );
    ExperimentCard {
        schema: CARD_SCHEMA,
        id: uuid::Uuid::new_v4().to_string(),
        kind: CardKind::Lab,
        title: experiment.title.clone(),
        question,
        created_at: experiment.created_at.clone(),
        dials: dials_from(&repro),
        verdict: verdict_from(&buckets),
        chart: chart_from(&buckets),
        repro,
        models: vec![CardModel {
            model: experiment.model.clone(),
            digest: experiment
                .model_digest
                .clone()
                .unwrap_or_else(|| repro::UNKNOWN.into()),
            quantization: experiment.repro.quantization.clone(),
        }],
        rerun: RerunRecipe::Lab {
            model: experiment.model.clone(),
            probe_ids: experiment.probe_ids.clone(),
            variant_a: serde_json::to_value(&experiment.variant_a).unwrap_or(json!({})),
            variant_b: serde_json::to_value(&experiment.variant_b).unwrap_or(json!({})),
            repetitions: experiment.repetitions,
        },
        points: buckets,
        note: SIMILAR_NOTE.into(),
        fingerprints: lab_fingerprints(experiment),
        estimate: Some(experiment.estimate.clone()),
    }
}

fn nonempty(items: Vec<Fingerprint>) -> Option<Vec<Fingerprint>> {
    (!items.is_empty()).then_some(items)
}

fn probe_fingerprints(session: &ProbeSession) -> Option<Vec<Fingerprint>> {
    nonempty(fingerprint::from_probe_results(
        &session.results,
        &session.id,
        &session.created_at,
    ))
}

fn bakeoff_fingerprints(detail: &BakeoffDetail) -> Option<Vec<Fingerprint>> {
    let mut models = Vec::new();
    for run in &detail.runs {
        if !models.contains(&run.model) {
            models.push(run.model.clone());
        }
    }
    nonempty(
        models
            .into_iter()
            .filter_map(|model| {
                let measurements: Vec<Measurement> = detail
                    .runs
                    .iter()
                    .filter(|run| run.model == model)
                    .filter_map(|run| {
                        run.tokens_per_second.map(|rate| Measurement {
                            probe_id: "bakeoff".into(),
                            title: "Bake-off".into(),
                            category: "tokens_per_sec".into(),
                            session_id: detail.id.clone(),
                            score: 1.0,
                            output: String::new(),
                            tokens_per_second: Some(rate),
                            latency_ms: run.wall_ms,
                            created_at: detail.created_at.clone(),
                        })
                    })
                    .collect();
                let fingerprint = fingerprint::score_fingerprint(&model, &measurements, &[]);
                fingerprint
                    .axes
                    .iter()
                    .any(|axis| axis.samples > 0)
                    .then_some(fingerprint)
            })
            .collect(),
    )
}

fn lab_fingerprints(experiment: &ExperimentView) -> Option<Vec<Fingerprint>> {
    let measurements: Vec<Measurement> = experiment
        .trials
        .iter()
        .map(|trial| Measurement {
            probe_id: trial.probe_id.clone(),
            title: format!("{} · {}", trial.title, trial.variant),
            category: trial.category.clone(),
            session_id: experiment.id.clone(),
            score: trial.score,
            output: String::new(),
            tokens_per_second: trial.tokens_per_second,
            latency_ms: trial.latency_ms,
            created_at: experiment.created_at.clone(),
        })
        .collect();
    let fingerprint = fingerprint::score_fingerprint(&experiment.model, &measurements, &[]);
    fingerprint
        .axes
        .iter()
        .any(|axis| axis.samples > 0)
        .then(|| vec![fingerprint])
}

fn question_from_titles(titles: &[String]) -> String {
    let mut unique = Vec::new();
    for title in titles {
        if !unique.iter().any(|have| have == title) {
            unique.push(title.clone());
        }
    }
    match unique.as_slice() {
        [] => "How do these models do?".into(),
        [one] => format!("How do these models do on {one}?"),
        [first, second] => format!("How do these models do on {first} and {second}?"),
        _ => format!(
            "How do these models do on {}, {}, and {} more?",
            unique[0],
            unique[1],
            unique.len() - 2
        ),
    }
}

fn unique_ids(ids: impl Iterator<Item = String>) -> Vec<String> {
    let mut out = Vec::new();
    for id in ids {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

fn model_lines(rows: &[(String, String, String)]) -> Vec<CardModel> {
    let mut out = Vec::new();
    for (model, digest, quant) in rows {
        if out.iter().any(|item: &CardModel| item.model == *model) {
            continue;
        }
        out.push(CardModel {
            model: model.clone(),
            digest: digest.clone(),
            quantization: quant.clone(),
        });
    }
    out
}

fn dials_from(repro: &Repro) -> Vec<CardDial> {
    let mut dials = vec![
        CardDial {
            name: "Harness".into(),
            value: repro.harness_variant.clone(),
        },
        CardDial {
            name: "Pack".into(),
            value: format!("{} {}", repro.pack_name, repro.pack_version),
        },
    ];
    if let Some(obj) = repro.harness_options.as_object() {
        for (key, value) in obj {
            let shown = match value {
                Value::Null => "not set".to_string(),
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            dials.push(CardDial {
                name: key.clone(),
                value: shown,
            });
        }
    }
    dials
}

fn chart_from(points: &[ScorePoint]) -> Vec<ChartBar> {
    let mut models = Vec::new();
    for point in points {
        if !models.contains(&point.model) {
            models.push(point.model.clone());
        }
    }
    models
        .into_iter()
        .map(|model| {
            let scores: Vec<f64> = points
                .iter()
                .filter(|point| point.model == model)
                .map(|point| point.score)
                .collect();
            let value = if scores.is_empty() {
                0.0
            } else {
                scores.iter().sum::<f64>() / scores.len() as f64
            };
            ChartBar {
                label: model.clone(),
                model,
                value,
            }
        })
        .collect()
}

fn verdict_from(points: &[ScorePoint]) -> String {
    let mut models = Vec::new();
    for point in points {
        if !models.contains(&point.model) {
            models.push(point.model.clone());
        }
    }
    let mut best: Option<(String, f64)> = None;
    let mut tie = false;
    for model in &models {
        let scores: Vec<f64> = points
            .iter()
            .filter(|point| &point.model == model)
            .map(|point| point.score)
            .collect();
        if scores.is_empty() {
            continue;
        }
        let mean = scores.iter().sum::<f64>() / scores.len() as f64;
        match &best {
            Some((_, score)) if (mean - score).abs() < 0.001 => tie = true,
            Some((_, score)) if mean > *score => {
                best = Some((model.clone(), mean));
                tie = false;
            }
            None => best = Some((model.clone(), mean)),
            _ => {}
        }
    }
    match best {
        Some((model, score)) if tie => {
            format!(
                "{model} is level with another result, around {}.",
                percent(score)
            )
        }
        Some((model, score)) => format!("{model} leads, with a mean of {}.", percent(score)),
        None => "No scored results.".into(),
    }
}

fn percent(score: f64) -> String {
    format!("{}%", (score.clamp(0.0, 1.0) * 100.0).round() as i64)
}

pub fn insert_card(conn: &Connection, card: &ExperimentCard) -> AppResult<()> {
    let body = serde_json::to_string(card).map_err(|err| AppError::Other(err.to_string()))?;
    conn.execute(
        "INSERT INTO experiment_cards (id, kind, title, body, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            card.id,
            kind_token(card.kind),
            card.title,
            body,
            card.created_at
        ],
    )?;
    Ok(())
}

pub fn list_cards(conn: &Connection) -> AppResult<Vec<CardSummary>> {
    let mut stmt = conn.prepare("SELECT body FROM experiment_cards ORDER BY created_at DESC")?;
    let bodies: Vec<String> = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(bodies
        .into_iter()
        .filter_map(|body| serde_json::from_str::<ExperimentCard>(&body).ok())
        .map(|card| CardSummary {
            id: card.id,
            kind: card.kind,
            title: card.title,
            question: card.question,
            verdict: card.verdict,
            created_at: card.created_at,
        })
        .collect())
}

pub fn get_card(conn: &Connection, id: &str) -> AppResult<ExperimentCard> {
    let body: String = conn
        .query_row(
            "SELECT body FROM experiment_cards WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(|| AppError::Other("that card is not in the library".into()))?;
    serde_json::from_str(&body)
        .map_err(|err| AppError::Other(format!("stored card is unreadable: {err}")))
}

pub fn delete_card(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM experiment_cards WHERE id = ?1", params![id])?;
    Ok(())
}

fn kind_token(kind: CardKind) -> &'static str {
    match kind {
        CardKind::Probe => "probe",
        CardKind::Bakeoff => "bakeoff",
        CardKind::Lab => "lab",
        CardKind::Prove => "prove",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probes::ProbeResultView;
    use crate::repro::Repro;

    fn point(probe: &str, model: &str, passed: bool) -> ScorePoint {
        ScorePoint {
            probe_id: probe.into(),
            label: probe.into(),
            model: model.into(),
            score: if passed { 1.0 } else { 0.0 },
            passed,
        }
    }

    fn sample_card() -> ExperimentCard {
        let mut repro = Repro::unknown();
        repro.digest = "sha256:abc".into();
        repro.quantization = "Q4_K_M".into();
        repro.harness_variant = "probe".into();
        repro.pack_name = "Built-in suite".into();
        repro.pack_version = "1.0.0".into();
        repro.ollama_version = "0.5.4".into();
        repro.chip = "Apple M3".into();
        repro.memory_label = "16 GB".into();
        repro.os_version = "macOS 15.2".into();
        ExperimentCard {
            schema: CARD_SCHEMA,
            id: "card-1".into(),
            kind: CardKind::Probe,
            title: "Evening check".into(),
            question: "How do these models do on Exact reply?".into(),
            created_at: "2026-12-11T08:00:00Z".into(),
            dials: vec![CardDial {
                name: "temperature".into(),
                value: "0".into(),
            }],
            verdict: "qwen leads, with a mean of 100%.".into(),
            chart: vec![ChartBar {
                label: "qwen".into(),
                model: "qwen".into(),
                value: 1.0,
            }],
            repro,
            models: vec![CardModel {
                model: "qwen".into(),
                digest: "sha256:abc".into(),
                quantization: "Q4_K_M".into(),
            }],
            points: vec![point("instruct.exact", "qwen", true)],
            rerun: RerunRecipe::Probes {
                probe_ids: vec!["instruct.exact".into()],
                models: vec!["qwen".into()],
            },
            note: SIMILAR_NOTE.into(),
            fingerprints: None,
            estimate: None,
        }
    }

    #[test]
    fn export_and_import_round_trip_and_bad_schema_is_rejected() {
        let card = sample_card();
        let json = export_json(&card).unwrap();
        let parsed = parse_card(&json).unwrap();
        assert_eq!(parsed, card);
        assert!(parsed.note.contains("similar"));
        assert!(parsed.note.contains("not identical"));

        let err = parse_card(r#"{"schema":2}"#).unwrap_err();
        assert!(err.contains("schema 2"), "{err}");
        let err = parse_card(r#"{"title":"no schema"}"#).unwrap_err();
        assert!(err.contains("schema"), "{err}");
        let mut broken = serde_json::to_value(&card).unwrap();
        broken.as_object_mut().unwrap().remove("question");
        let err = parse_card(&broken.to_string()).unwrap_err();
        assert!(err.contains("question"), "{err}");
    }

    #[test]
    fn re_run_comparison_says_similar_even_when_the_scores_match() {
        let card = vec![
            point("a", "qwen", true),
            point("b", "qwen", false),
            point("a", "llama", false),
        ];
        let fresh = vec![
            point("a", "qwen", true),
            point("b", "qwen", false),
            point("a", "llama", true),
        ];
        let comparison = compare_points(&card, &fresh);
        assert_eq!(comparison.rows[0].relation, "similar");
        assert_eq!(comparison.rows[1].relation, "similar");
        assert_eq!(comparison.rows[2].relation, "different");
        assert!(comparison.rows[0].card_score == comparison.rows[0].local_score);
        assert!(
            comparison
                .rows
                .iter()
                .all(|row| row.relation != "identical")
        );
        assert!(comparison.summary.contains("similar"));
        assert!(
            !comparison
                .summary
                .to_ascii_lowercase()
                .contains("identical")
        );
        assert!(comparison.note.contains("temperature 0"));
        assert!(comparison.note.contains("not identical"));
    }

    #[test]
    fn a_probe_session_becomes_a_card_with_its_metadata() {
        let mut repro = Repro::unknown();
        repro.digest = "sha256:abc".into();
        repro.ollama_version = "0.5.4".into();
        repro.chip = "Apple M3".into();
        let session = ProbeSession {
            id: "s".into(),
            title: "1 probe · 1 model".into(),
            models: vec!["ollama::qwen".into()],
            created_at: "2026-12-11T08:00:00Z".into(),
            results: vec![ProbeResultView {
                id: "r".into(),
                probe_id: "instruct.exact".into(),
                title: "Exact reply".into(),
                category: "instruction_following".into(),
                model: "ollama::qwen".into(),
                score: 1.0,
                passed: true,
                latency_ms: 10,
                tokens_per_second: Some(20.0),
                output: "pong".into(),
                detail: "matched".into(),
                error: None,
                trace_id: None,
                steps: Vec::new(),
                repro: repro.clone(),
                ttft_ns: Some(1_500_000_000),
                vram_bytes: Some(100),
            }],
            estimate: crate::cost::stamp(&crate::db::open_in_memory().unwrap(), &[]),
        };
        let card = from_probe_session(&session);
        assert!(card.question.contains("Exact reply"));
        assert_eq!(card.repro.digest, "sha256:abc");
        assert_eq!(card.models[0].digest, "sha256:abc");
        let conn = crate::db::open_in_memory().unwrap();
        insert_card(&conn, &card).unwrap();
        let loaded = get_card(&conn, &card.id).unwrap();
        assert_eq!(loaded.question, card.question);
        assert_eq!(list_cards(&conn).unwrap().len(), 1);
    }
}
