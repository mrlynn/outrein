//! New open-weight releases: the newest repos from a watchlist of labs plus what
//! the Hub ranks as trending, cleaned up so one release is one row.
//!
//! Everything here except `load_feed` is pure, so tests feed it fixture JSON.

use std::collections::HashMap;
use std::sync::Mutex;

use chrono::{DateTime, Duration, Utc};
use rusqlite::Connection;
use serde::Serialize;

use crate::catalog;
use crate::huggingface::{self, Hub, HubSummary};
use crate::ollama::{self, VramFit};

/// Labs that publish open weights. The feed asks each for its newest repos.
pub const WATCHLIST: &[&str] = &[
    "Qwen",
    "deepseek-ai",
    "mistralai",
    "meta-llama",
    "google",
    "microsoft",
    "ibm-granite",
    "nvidia",
    "allenai",
    "openai",
    "zai-org",
    "moonshotai",
    "MiniMaxAI",
    "LiquidAI",
    "HuggingFaceTB",
    "tencent",
    "baidu",
    "ByteDance-Seed",
    "internlm",
    "stepfun-ai",
    "inclusionAI",
];

/// Trending lists the feed reads, by Hub pipeline.
pub const TRENDING: &[&str] = &["text-generation", "image-text-to-text"];

/// How far back the feed reaches.
pub const MAX_AGE_DAYS: i64 = 60;

const TTL_SECS: i64 = 6 * 60 * 60;

/// Pipelines that are chat or agent models. Embedders, speech and image
/// generators are left out.
const CHAT_PIPELINES: &[&str] = &["text-generation", "image-text-to-text", "any-to-any"];

/// Name parts that mark a re-packaged copy of a release rather than the release.
const DERIVED_MARKERS: &[&str] = &[
    "gguf", "awq", "gptq", "fp8", "int4", "int8", "w4a16", "w8a8", "mlx", "bnb", "4bit", "8bit",
    "nvfp4", "mxfp4", "exl2", "exl3", "onnx", "eagle", "eagle3", "lora",
];

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    /// The id the model card opens with, `hf:<repo>`.
    pub id: String,
    pub repo: String,
    pub publisher: String,
    pub name: String,
    pub released_at: String,
    /// coding, reasoning, vision, small. In that order when present.
    pub kinds: Vec<String>,
    pub parameter_label: Option<String>,
    /// Weights at Q4_K_M, estimated from the parameter count in the name.
    pub estimate_bytes: Option<u64>,
    pub fit: Option<VramFit>,
    pub downloads: Option<u64>,
    pub likes: Option<u64>,
    pub trending: bool,
    /// Not from a lab on the watchlist: it showed up because it trends.
    pub community: bool,
    pub license: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseFeed {
    pub releases: Vec<Release>,
    pub fetched_at: String,
    /// True when every source answered from the saved copy.
    pub from_cache: bool,
    /// Sources that could not be read, such as `Qwen` or `trending`.
    pub failed: Vec<String>,
    pub detected_vram_gb: Option<f64>,
}

/// One answer from the Hub, before cleanup.
pub struct SourceBody<'a> {
    pub trending: bool,
    pub body: &'a str,
}

pub fn build_feed(
    sources: &[SourceBody<'_>],
    now: DateTime<Utc>,
    budget: Option<u64>,
) -> Vec<Release> {
    let oldest = now - Duration::days(MAX_AGE_DAYS);
    let mut by_repo: HashMap<String, Release> = HashMap::new();
    for source in sources {
        let Ok(rows) = huggingface::parse_search(source.body) else {
            continue;
        };
        for row in rows {
            let Some(created) = row.created_at.as_deref().and_then(parse_time) else {
                continue;
            };
            if created < oldest || created > now + Duration::days(1) || !is_release(&row) {
                continue;
            }
            match by_repo.get_mut(&row.id) {
                Some(seen) => seen.trending |= source.trending,
                None => {
                    let release = release_from(&row, source.trending, budget);
                    by_repo.insert(row.id.clone(), release);
                }
            }
        }
    }
    let mut out: Vec<Release> = by_repo.into_values().collect();
    drop_base_twins(&mut out);
    out.sort_by(|a, b| {
        b.released_at
            .cmp(&a.released_at)
            .then_with(|| a.repo.cmp(&b.repo))
    });
    out
}

fn parse_time(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

pub fn on_watchlist(publisher: &str) -> bool {
    WATCHLIST.iter().any(|w| w.eq_ignore_ascii_case(publisher))
}

/// True for an original chat or agent model, false for quantized copies,
/// adapters, merges and non-chat pipelines.
pub fn is_release(row: &HubSummary) -> bool {
    let chat = match row.pipeline.as_deref() {
        Some(p) => CHAT_PIPELINES.contains(&p),
        None => row
            .tags
            .iter()
            .any(|t| t == "conversational" || t == "text-generation"),
    };
    if !chat {
        return false;
    }
    if row.tags.iter().any(|t| {
        let t = t.to_ascii_lowercase();
        t == "gguf"
            || t == "mlx"
            || t.starts_with("base_model:adapter:")
            || t.starts_with("base_model:quantized:")
            || t.starts_with("base_model:merge:")
    }) {
        return false;
    }
    let name = repo_name(&row.id).to_ascii_lowercase();
    !name_parts(&name).any(|part| DERIVED_MARKERS.contains(&part))
}

fn repo_name(repo: &str) -> &str {
    repo.split_once('/').map_or(repo, |(_, n)| n)
}

fn name_parts(name: &str) -> impl Iterator<Item = &str> {
    name.split(['-', '_', '.']).filter(|p| !p.is_empty())
}

fn release_from(row: &HubSummary, trending: bool, budget: Option<u64>) -> Release {
    let publisher = row
        .author
        .clone()
        .unwrap_or_else(|| row.id.split('/').next().unwrap_or_default().to_string());
    let name = repo_name(&row.id).to_string();
    let params = parameter_size(&name);
    let estimate_bytes = params
        .as_ref()
        .map(|(n, _)| *n)
        .and_then(|n| catalog::weight_bytes(None, Some(n), Some("Q4_K_M")));
    Release {
        id: format!("hf:{}", row.id),
        repo: row.id.clone(),
        kinds: kinds_of(&name, row, params.as_ref().map(|(n, _)| *n)),
        parameter_label: params.map(|(_, label)| label),
        fit: match (estimate_bytes, budget) {
            (Some(bytes), Some(b)) => Some(ollama::classify_fit(bytes, b)),
            _ => None,
        },
        estimate_bytes,
        downloads: row.downloads,
        likes: row.likes,
        trending,
        community: !on_watchlist(&publisher),
        license: row.license.clone(),
        released_at: row.created_at.clone().unwrap_or_default(),
        publisher,
        name,
    }
}

/// The total parameter count and its label from a repo name: `Qwen3-30B-A3B`
/// gives 30 billion and "30B-A3B"; `gemma-3-270m` gives 270 million.
pub fn parameter_size(name: &str) -> Option<(u64, String)> {
    let parts: Vec<&str> = name.split(['-', '_']).collect();
    for (i, part) in parts.iter().enumerate() {
        let lower = part.to_ascii_lowercase();
        // "8x7b" mixtures.
        let (experts, rest) = match lower.split_once('x') {
            Some((e, r)) if e.parse::<u64>().is_ok() && !r.is_empty() => {
                (e.parse::<u64>().ok(), r.to_string())
            }
            _ => (None, lower.clone()),
        };
        let Some(count) = size_token(&rest) else {
            continue;
        };
        let total = experts.map_or(count, |e| e * count);
        let mut label = part.to_ascii_uppercase();
        if let Some(next) = parts.get(i + 1) {
            let n = next.to_ascii_lowercase();
            if n.starts_with('a') && size_token(&n[1..]).is_some() {
                label = format!("{label}-{}", next.to_ascii_uppercase());
            }
        }
        return Some((total, label));
    }
    None
}

fn size_token(t: &str) -> Option<u64> {
    let unit = t.chars().last()?;
    if unit != 'b' && unit != 'm' {
        return None;
    }
    let num = &t[..t.len() - 1];
    if num.is_empty()
        || !num.chars().all(|c| c.is_ascii_digit() || c == '.')
        || !num.starts_with(|c: char| c.is_ascii_digit())
    {
        return None;
    }
    catalog::parse_parameter_count(t)
}

pub fn kinds_of(name: &str, row: &HubSummary, params: Option<u64>) -> Vec<String> {
    let lower = name.to_ascii_lowercase();
    let parts: Vec<&str> = name_parts(&lower).collect();
    let mut kinds = Vec::new();
    let coding = [
        "coder",
        "code",
        "devstral",
        "codestral",
        "starcoder",
        "starcoder2",
        "codegen",
        "swe",
        "codegemma",
    ];
    if parts
        .iter()
        .any(|p| coding.contains(p) || p.starts_with("coder") || p.ends_with("coder"))
        || lower.contains("devstral")
        || lower.contains("codestral")
        || row.tags.iter().any(|t| t == "code")
    {
        kinds.push("coding".to_string());
    }
    if parts
        .iter()
        .any(|p| matches!(*p, "thinking" | "reasoning" | "reasoner" | "r1" | "think"))
        || lower.contains("reason")
    {
        kinds.push("reasoning".to_string());
    }
    if row.pipeline.as_deref() == Some("image-text-to-text")
        || parts.iter().any(|p| matches!(*p, "vl" | "vision" | "omni"))
    {
        kinds.push("vision".to_string());
    }
    if params.is_some_and(|n| n <= 10_000_000_000) {
        kinds.push("small".to_string());
    }
    kinds
}

/// A lab often ships `X-Base` beside `X`. Keep the one people chat with.
fn drop_base_twins(rows: &mut Vec<Release>) {
    let names: Vec<String> = rows.iter().map(|r| r.repo.to_ascii_lowercase()).collect();
    rows.retain(|r| {
        let lower = r.repo.to_ascii_lowercase();
        match lower.strip_suffix("-base") {
            Some(stem) => !names
                .iter()
                .any(|n| n != &lower && (n == stem || n.starts_with(&format!("{stem}-")))),
            None => true,
        }
    });
}

/// Reads every source through the saved-copy cache, then builds the feed.
pub async fn load_feed(db: &Mutex<Connection>, hub: &Hub, budget: Option<u64>) -> ReleaseFeed {
    let authors = WATCHLIST.iter().map(|author| async move {
        let key = format!("releases:author:{}", author.to_ascii_lowercase());
        (
            author.to_string(),
            false,
            catalog::cached_text(db, hub.newest_by(author), &key, TTL_SECS).await,
        )
    });
    let trending = TRENDING.iter().map(|pipeline| async move {
        let key = format!("releases:trending:{pipeline}");
        (
            format!("trending {pipeline}"),
            true,
            catalog::cached_text(db, hub.trending(pipeline), &key, TTL_SECS).await,
        )
    });
    let (mut answers, more) = futures_util::future::join(
        futures_util::future::join_all(authors),
        futures_util::future::join_all(trending),
    )
    .await;
    answers.extend(more);

    let mut failed = Vec::new();
    let mut bodies = Vec::new();
    let mut all_cached = true;
    for (source, trending, answer) in &answers {
        match answer {
            Ok((body, cached)) => {
                all_cached &= *cached;
                bodies.push(SourceBody {
                    trending: *trending,
                    body: body.as_str(),
                });
            }
            Err(_) => failed.push(source.clone()),
        }
    }
    let now = Utc::now();
    ReleaseFeed {
        releases: build_feed(&bodies, now, budget),
        fetched_at: now.to_rfc3339(),
        from_cache: !bodies.is_empty() && all_cached,
        failed,
        detected_vram_gb: ollama::detect_vram_bytes().map(ollama::bytes_to_gb),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../fixtures/hf_releases.json");

    fn now() -> DateTime<Utc> {
        parse_time("2026-12-16T12:00:00Z").unwrap()
    }

    fn feed() -> Vec<Release> {
        build_feed(
            &[SourceBody {
                trending: false,
                body: FIXTURE,
            }],
            now(),
            Some(22_000_000_000),
        )
    }

    fn repos(rows: &[Release]) -> Vec<&str> {
        rows.iter().map(|r| r.repo.as_str()).collect()
    }

    #[test]
    fn keeps_releases_newest_first() {
        let rows = feed();
        assert_eq!(
            repos(&rows),
            vec![
                "Qwen/Qwen4-Coder-30B-A3B-Instruct",
                "someone/Tiny-Reasoner-3B",
                "mistralai/Devstral-Small-2-24B",
                "google/gemma-4-12b-it",
            ]
        );
    }

    #[test]
    fn drops_copies_old_repos_and_non_chat_models() {
        let rows = feed();
        let names = repos(&rows);
        assert!(
            !names
                .iter()
                .any(|n| n.contains("GGUF") || n.contains("FP8"))
        );
        assert!(!names.contains(&"Qwen/Qwen4-Embedding-4B"));
        assert!(!names.contains(&"meta-llama/Llama-3.1-8B-Instruct"));
        assert!(!names.contains(&"someone/lora-adapter"));
        assert!(!names.contains(&"Qwen/Qwen4-Coder-30B-A3B-Base"));
    }

    #[test]
    fn classifies_and_estimates() {
        let rows = feed();
        let coder = &rows[0];
        assert_eq!(coder.parameter_label.as_deref(), Some("30B-A3B"));
        assert_eq!(coder.kinds, vec!["coding"]);
        assert!(!coder.community);
        assert_eq!(coder.fit, Some(VramFit::Tight));
        let tiny = rows
            .iter()
            .find(|r| r.repo == "someone/Tiny-Reasoner-3B")
            .unwrap();
        assert_eq!(tiny.kinds, vec!["reasoning", "small"]);
        assert!(tiny.community);
        let gemma = rows
            .iter()
            .find(|r| r.repo == "google/gemma-4-12b-it")
            .unwrap();
        assert_eq!(gemma.kinds, vec!["vision"]);
        assert_eq!(gemma.parameter_label.as_deref(), Some("12B"));
        let devstral = rows.iter().find(|r| r.repo.contains("Devstral")).unwrap();
        assert!(devstral.kinds.contains(&"coding".to_string()));
    }

    #[test]
    fn trending_marks_merge_into_one_row() {
        let trending = r#"[{"id":"Qwen/Qwen4-Coder-30B-A3B-Instruct","pipeline_tag":"text-generation","tags":[],"createdAt":"2026-12-14T08:00:00.000Z","trendingScore":900}]"#;
        let rows = build_feed(
            &[
                SourceBody {
                    trending: false,
                    body: FIXTURE,
                },
                SourceBody {
                    trending: true,
                    body: trending,
                },
            ],
            now(),
            None,
        );
        let hits: Vec<_> = rows
            .iter()
            .filter(|r| r.repo == "Qwen/Qwen4-Coder-30B-A3B-Instruct")
            .collect();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].trending);
        assert_eq!(hits[0].fit, None);
    }

    #[test]
    fn reads_parameter_sizes() {
        assert_eq!(
            parameter_size("Qwen3-30B-A3B-Instruct-2507"),
            Some((30_000_000_000, "30B-A3B".into()))
        );
        assert_eq!(
            parameter_size("gemma-3-270m-it"),
            Some((270_000_000, "270M".into()))
        );
        assert_eq!(
            parameter_size("Mixtral-8x7B-Instruct-v0.1"),
            Some((56_000_000_000, "8X7B".into()))
        );
        assert_eq!(parameter_size("Phi-4-mini-instruct"), None);
        assert_eq!(
            parameter_size("Qwen2.5-Coder-1.5B"),
            Some((1_500_000_000, "1.5B".into()))
        );
    }

    #[test]
    fn a_bad_body_is_skipped() {
        let rows = build_feed(
            &[SourceBody {
                trending: false,
                body: "<html>",
            }],
            now(),
            None,
        );
        assert!(rows.is_empty());
    }
}
