//! A personal leaderboard: speed, time to first token, memory, and probe score
//! from runs on this machine. Nothing is uploaded.

use rusqlite::Connection;
use serde::Serialize;

use crate::error::AppResult;
use crate::repro::{self, Repro};

#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub model: String,
    pub quant: String,
    pub tokens_per_second: Option<f64>,
    pub ttft_ns: Option<u64>,
    pub vram_bytes: Option<u64>,
    pub score: f64,
    pub at: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BoardRow {
    pub model: String,
    pub quant: String,
    pub tokens_per_second: Option<f64>,
    pub ttft_ms: Option<f64>,
    pub memory_bytes: Option<u64>,
    pub probe_score: f64,
    pub runs: u32,
    pub last_run: String,
    pub fits: bool,
}

/// Groups one machine's history by model and quant.
/// `budget_bytes` is the memory this machine can give a model. A row fits when
/// Ollama reported VRAM at or under that budget.
pub fn aggregate(samples: &[Sample], budget_bytes: Option<u64>) -> Vec<BoardRow> {
    let mut groups: Vec<Vec<&Sample>> = Vec::new();
    for sample in samples {
        if let Some(group) = groups
            .iter_mut()
            .find(|group| group[0].model == sample.model && group[0].quant == sample.quant)
        {
            group.push(sample);
        } else {
            groups.push(vec![sample]);
        }
    }
    let mut rows: Vec<BoardRow> = groups
        .into_iter()
        .map(|group| row_from(&group, budget_bytes))
        .collect();
    rows.sort_by(|a, b| {
        b.probe_score
            .partial_cmp(&a.probe_score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.model.cmp(&b.model))
            .then_with(|| a.quant.cmp(&b.quant))
    });
    rows
}

fn row_from(group: &[&Sample], budget_bytes: Option<u64>) -> BoardRow {
    let mean = |values: &[f64]| {
        if values.is_empty() {
            None
        } else {
            Some(values.iter().sum::<f64>() / values.len() as f64)
        }
    };
    let tps = mean(
        &group
            .iter()
            .filter_map(|sample| sample.tokens_per_second)
            .collect::<Vec<_>>(),
    );
    let ttft_ns = mean(
        &group
            .iter()
            .filter_map(|sample| sample.ttft_ns.map(|ns| ns as f64))
            .collect::<Vec<_>>(),
    );
    let mut memory: Option<u64> = None;
    let mut memory_at = String::new();
    for sample in group {
        if let Some(bytes) = sample.vram_bytes
            && sample.at.as_str() >= memory_at.as_str()
        {
            memory = Some(bytes);
            memory_at = sample.at.clone();
        }
    }
    let score = group.iter().map(|sample| sample.score).sum::<f64>() / group.len() as f64;
    let last_run = group
        .iter()
        .map(|sample| sample.at.as_str())
        .max()
        .unwrap_or("")
        .to_string();
    let fits = match (memory, budget_bytes) {
        (Some(used), Some(budget)) => used > 0 && used <= budget,
        _ => false,
    };
    BoardRow {
        model: group[0].model.clone(),
        quant: group[0].quant.clone(),
        tokens_per_second: tps,
        ttft_ms: ttft_ns.map(repro::ns_to_ms),
        memory_bytes: memory,
        probe_score: score,
        runs: group.len() as u32,
        last_run,
        fits,
    }
}

/// `min_score` is 0 to 1. When `fits` is set, only rows that fit this machine remain.
pub fn filter_rows(rows: &[BoardRow], fits: bool, min_score: Option<f64>) -> Vec<BoardRow> {
    rows.iter()
        .filter(|row| {
            if fits && !row.fits {
                return false;
            }
            if let Some(min) = min_score
                && row.probe_score + f64::EPSILON < min
            {
                return false;
            }
            true
        })
        .cloned()
        .collect()
}

pub fn load_samples(conn: &Connection) -> AppResult<Vec<Sample>> {
    let mut samples = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT r.model, r.score, r.tokens_per_second, r.ttft_ns, r.vram_bytes, r.repro, s.created_at
         FROM probe_results r
         JOIN probe_sessions s ON s.id = r.session_id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, f64>(1)?,
            row.get::<_, Option<f64>>(2)?,
            row.get::<_, Option<i64>>(3)?,
            row.get::<_, Option<i64>>(4)?,
            row.get::<_, Option<String>>(5)?,
            row.get::<_, String>(6)?,
        ))
    })?;
    for row in rows {
        let (model, score, tps, ttft, vram, repro_json, at) = row?;
        let repro = repro::repro_or_unknown(repro_json);
        samples.push(sample_from(model, repro, score, tps, ttft, vram, at));
    }
    drop(stmt);
    let mut stmt = conn.prepare(
        "SELECT e.model, t.score, t.tokens_per_second, e.repro, e.updated_at
         FROM lab_trials t
         JOIN lab_experiments e ON e.id = t.experiment_id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, f64>(1)?,
            row.get::<_, Option<f64>>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, String>(4)?,
        ))
    })?;
    for row in rows {
        let (model, score, tps, repro_json, at) = row?;
        let repro = repro::repro_or_unknown(repro_json);
        samples.push(sample_from(model, repro, score, tps, None, None, at));
    }
    Ok(samples)
}

fn sample_from(
    model: String,
    repro: Repro,
    score: f64,
    tps: Option<f64>,
    ttft: Option<i64>,
    vram: Option<i64>,
    at: String,
) -> Sample {
    Sample {
        model,
        quant: if repro.quantization.is_empty() {
            repro::UNKNOWN.into()
        } else {
            repro.quantization
        },
        tokens_per_second: tps,
        ttft_ns: ttft.and_then(|n| (n >= 0).then_some(n as u64)),
        vram_bytes: vram.and_then(|n| (n > 0).then_some(n as u64)),
        score,
        at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(
        model: &str,
        quant: &str,
        tps: f64,
        ttft_ns: u64,
        vram: u64,
        score: f64,
        at: &str,
    ) -> Sample {
        Sample {
            model: model.into(),
            quant: quant.into(),
            tokens_per_second: Some(tps),
            ttft_ns: Some(ttft_ns),
            vram_bytes: Some(vram),
            score,
            at: at.into(),
        }
    }

    #[test]
    fn aggregation_averages_speed_and_computes_ttft() {
        let rows = aggregate(
            &[
                sample(
                    "qwen",
                    "Q4_K_M",
                    40.0,
                    1_000_000_000,
                    4_000_000_000,
                    1.0,
                    "2026-12-01T00:00:00Z",
                ),
                sample(
                    "qwen",
                    "Q4_K_M",
                    20.0,
                    500_000_000,
                    4_200_000_000,
                    0.0,
                    "2026-12-11T00:00:00Z",
                ),
                sample(
                    "llama",
                    "Q8_0",
                    10.0,
                    2_000_000_000,
                    9_000_000_000,
                    0.5,
                    "2026-12-10T00:00:00Z",
                ),
            ],
            Some(8_000_000_000),
        );
        assert_eq!(rows.len(), 2);
        let qwen = rows.iter().find(|row| row.model == "qwen").unwrap();
        assert_eq!(qwen.quant, "Q4_K_M");
        assert!((qwen.tokens_per_second.unwrap() - 30.0).abs() < 0.001);
        assert!((qwen.ttft_ms.unwrap() - 750.0).abs() < 0.001);
        assert_eq!(qwen.memory_bytes, Some(4_200_000_000));
        assert!((qwen.probe_score - 0.5).abs() < 0.001);
        assert_eq!(qwen.last_run, "2026-12-11T00:00:00Z");
        assert!(qwen.fits);
        let llama = rows.iter().find(|row| row.model == "llama").unwrap();
        assert!(!llama.fits);
        assert_eq!(rows[0].model, "llama");
    }

    #[test]
    fn fits_and_score_filter() {
        let rows = aggregate(
            &[
                sample(
                    "qwen",
                    "Q4_K_M",
                    40.0,
                    1,
                    4_000,
                    0.9,
                    "2026-12-11T00:00:00Z",
                ),
                sample(
                    "llama",
                    "Q4_K_M",
                    10.0,
                    1,
                    4_000,
                    0.4,
                    "2026-12-11T00:00:00Z",
                ),
                sample("big", "Q8_0", 10.0, 1, 20_000, 0.95, "2026-12-11T00:00:00Z"),
            ],
            Some(8_000),
        );
        let kept = filter_rows(&rows, true, Some(0.8));
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].model, "qwen");
    }

    #[test]
    fn missing_metadata_is_unknown_and_does_not_count_as_a_fit() {
        let rows = aggregate(
            &[Sample {
                model: "old".into(),
                quant: repro::UNKNOWN.into(),
                tokens_per_second: None,
                ttft_ns: None,
                vram_bytes: None,
                score: 1.0,
                at: "2026-01-01T00:00:00Z".into(),
            }],
            Some(8_000),
        );
        assert_eq!(rows[0].quant, "unknown");
        assert!(rows[0].ttft_ms.is_none());
        assert!(!rows[0].fits);
    }
}
