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
use crate::error::{AppError, AppResult};
use crate::huggingface::{self, Hub, HubSummary};
use crate::ollama::{self, VramFit};
use crate::vetting;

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
    /// "huggingface" or "ollama".
    pub source: String,
    /// One line on what the release is for: the model card's opening, or Ollama's blurb.
    pub summary: Option<String>,
    /// For an Ollama library model, what `ollama pull` takes without a size tag.
    pub pull_name: Option<String>,
    /// Ollama library size tags, such as `8b` and `30b`.
    pub sizes: Vec<String>,
    /// The release's page on the web.
    pub url: String,
    /// uncensored, merge, finetune, base, instruct, tools. See `vetting::flags_of`.
    pub flags: Vec<String>,
    /// Ways to run it on a Mac that were found: gguf, mlx, ollama.
    pub formats: Vec<String>,
    /// True once the Hub was asked for GGUF and MLX versions.
    pub formats_checked: bool,
    /// Needs more than this Mac has for models at Q4_K_M, with cache.
    pub too_big: bool,
    /// Runs on this Mac and ranks among the picks: the ticker shows only these.
    pub featured: bool,
    /// Ranking score from `vetting::score`.
    pub score: i32,
    /// One line on why it is or is not featured.
    pub vetting: Option<String>,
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
    /// The memory picks must fit in, in GB.
    pub vet_budget_gb: f64,
    /// True when this Mac's memory is unknown and a typical 64 GB Mac stood in.
    pub vet_budget_typical: bool,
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
    watchlist: &[String],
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
                    let release = release_from(&row, source.trending, budget, watchlist);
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

pub fn on_watchlist(publisher: &str, watchlist: &[String]) -> bool {
    watchlist.iter().any(|w| w.eq_ignore_ascii_case(publisher))
}

/// The labs to follow: the person's list when it has valid names, else the default.
pub fn watchlist_or_default(custom: Option<Vec<String>>) -> Vec<String> {
    let mut seen = Vec::<String>::new();
    for name in custom.unwrap_or_default() {
        let name = name
            .trim()
            .trim_start_matches("https://huggingface.co/")
            .trim_matches('/')
            .to_string();
        if huggingface::valid_repo_id(&format!("{name}/x"))
            && !seen.iter().any(|s| s.eq_ignore_ascii_case(&name))
            && seen.len() < 40
        {
            seen.push(name);
        }
    }
    if seen.is_empty() {
        WATCHLIST.iter().map(|s| s.to_string()).collect()
    } else {
        seen
    }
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

pub(crate) fn repo_name(repo: &str) -> &str {
    repo.split_once('/').map_or(repo, |(_, n)| n)
}

fn name_parts(name: &str) -> impl Iterator<Item = &str> {
    name.split(['-', '_', '.']).filter(|p| !p.is_empty())
}

pub(crate) fn release_from(
    row: &HubSummary,
    trending: bool,
    budget: Option<u64>,
    watchlist: &[String],
) -> Release {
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
        community: !on_watchlist(&publisher, watchlist),
        license: row.license.clone(),
        source: "huggingface".into(),
        summary: None,
        pull_name: None,
        sizes: Vec::new(),
        url: format!("https://huggingface.co/{}", row.id),
        flags: vetting::flags_of(
            &publisher,
            &name,
            &row.tags,
            !on_watchlist(&publisher, watchlist),
        ),
        formats: Vec::new(),
        formats_checked: false,
        too_big: false,
        featured: false,
        score: 0,
        vetting: None,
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
pub async fn load_feed(
    db: &Mutex<Connection>,
    hub: &Hub,
    budget: Option<u64>,
    watchlist: &[String],
) -> ReleaseFeed {
    let authors = watchlist.iter().map(|author| async move {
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
    let library = catalog::cached_text(
        db,
        fetch_ollama_newest(),
        "releases:ollama:newest",
        TTL_SECS,
    );
    let (mut answers, more, library) = futures_util::future::join3(
        futures_util::future::join_all(authors),
        futures_util::future::join_all(trending),
        library,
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
    let mut releases = build_feed(&bodies, now, budget, watchlist);
    match &library {
        Ok((html, cached)) => {
            all_cached &= *cached;
            releases.extend(parse_ollama_search(html, now, budget));
            releases.sort_by(|a, b| {
                b.released_at
                    .cmp(&a.released_at)
                    .then_with(|| a.repo.cmp(&b.repo))
            });
        }
        Err(_) => failed.push("Ollama library".into()),
    }
    let (vet_budget, typical) = vetting::vet_budget(budget);
    add_sizes(db, hub, &mut releases, vet_budget).await;
    add_formats(db, hub, &mut releases, vet_budget).await;
    vetting::vet_all(&mut releases, vet_budget);
    add_summaries(db, hub, &mut releases).await;
    ReleaseFeed {
        releases,
        fetched_at: now.to_rfc3339(),
        from_cache: !bodies.is_empty() && all_cached,
        failed,
        detected_vram_gb: ollama::detect_vram_bytes().map(ollama::bytes_to_gb),
        vet_budget_gb: ollama::bytes_to_gb(vet_budget),
        vet_budget_typical: typical,
    }
}

/// How many releases with no size in their name get one from the Hub.
const SIZE_LIMIT: usize = 16;
/// How many releases get checked for GGUF and MLX versions.
const FORMAT_LIMIT: usize = 24;
const SIZE_TTL_SECS: i64 = 7 * 24 * 60 * 60;

/// Reads the parameter count from the Hub for releases whose name does not
/// carry one, such as `DeepSeek-V4.1-Flash`, so their size is known.
async fn add_sizes(db: &Mutex<Connection>, hub: &Hub, releases: &mut [Release], budget: u64) {
    let wanted: Vec<usize> =
        vetting::check_order(releases, u64::MAX, |r| r.estimate_bytes.is_none())
            .into_iter()
            .take(SIZE_LIMIT)
            .collect();
    let reads = wanted.iter().map(|&i| {
        let repo = releases[i].repo.clone();
        async move {
            let key = format!("releases:size:{repo}");
            (
                i,
                catalog::cached_text(db, hub.model(&repo), &key, SIZE_TTL_SECS).await,
            )
        }
    });
    for (i, answer) in futures_util::future::join_all(reads).await {
        let Ok((body, _)) = answer else { continue };
        let Some(params) = huggingface::parse_model(&body)
            .ok()
            .and_then(|m| m.parameter_count)
        else {
            continue;
        };
        let r = &mut releases[i];
        r.estimate_bytes = catalog::weight_bytes(None, Some(params), Some("Q4_K_M"));
        if r.parameter_label.is_none() {
            r.parameter_label = Some(param_label(params));
        }
        r.fit = r.estimate_bytes.map(|b| ollama::classify_fit(b, budget));
    }
}

/// "763B", "8B", "270M".
pub fn param_label(n: u64) -> String {
    if n >= 1_000_000_000 {
        let b = n as f64 / 1e9;
        if b >= 10.0 {
            format!("{b:.0}B")
        } else {
            format!("{b:.1}B").replace(".0B", "B")
        }
    } else {
        format!("{}M", n / 1_000_000)
    }
}

/// Asks the Hub for quantized versions of the releases that could be featured,
/// and keeps which formats turned up: GGUF for Ollama and llama.cpp, MLX.
async fn add_formats(db: &Mutex<Connection>, hub: &Hub, releases: &mut [Release], budget: u64) {
    let wanted: Vec<usize> = vetting::check_order(releases, budget, |r| r.estimate_bytes.is_some())
        .into_iter()
        .take(FORMAT_LIMIT)
        .collect();
    let reads = wanted.iter().map(|&i| {
        let repo = releases[i].repo.clone();
        async move {
            let key = format!("releases:formats:{repo}");
            (
                i,
                catalog::cached_text(db, hub.quantized_versions(&repo), &key, TTL_SECS).await,
            )
        }
    });
    for (i, answer) in futures_util::future::join_all(reads).await {
        let Ok((body, _)) = answer else { continue };
        let Ok(rows) = huggingface::parse_search(&body) else {
            continue;
        };
        releases[i].formats = formats_of(&rows);
        releases[i].formats_checked = true;
    }
}

pub fn formats_of(rows: &[HubSummary]) -> Vec<String> {
    vetting::formats_in(
        rows.iter()
            .map(|r| (r.tags.as_slice(), r.library.as_deref())),
    )
}

/// How many Hugging Face releases get a summary from their model card.
const SUMMARY_LIMIT: usize = 12;
const README_TTL_SECS: i64 = 7 * 24 * 60 * 60;

/// Reads the model cards of the newest Hugging Face releases for a one-line summary.
async fn add_summaries(db: &Mutex<Connection>, hub: &Hub, releases: &mut [Release]) {
    let wanted: Vec<usize> = releases
        .iter()
        .enumerate()
        .filter(|(_, r)| r.source == "huggingface" && r.summary.is_none())
        .map(|(i, _)| i)
        .take(SUMMARY_LIMIT)
        .collect();
    let reads = wanted.iter().map(|&i| {
        let repo = releases[i].repo.clone();
        async move {
            let key = format!("readme:{repo}");
            let fetch = async { hub.readme(&repo).await.map(Option::unwrap_or_default) };
            (
                i,
                catalog::cached_text(db, fetch, &key, README_TTL_SECS).await,
            )
        }
    });
    for (i, answer) in futures_util::future::join_all(reads).await {
        if let Ok((markdown, _)) = answer {
            releases[i].summary = first_paragraph(&markdown);
        }
    }
}

const OLLAMA_NEWEST: &str = "https://ollama.com/search?o=newest";

async fn fetch_ollama_newest() -> AppResult<String> {
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .connect_timeout(std::time::Duration::from_secs(8))
        .user_agent(concat!("Outrein/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| AppError::Other(format!("could not build the Ollama library client: {e}")))?;
    let res = http
        .get(OLLAMA_NEWEST)
        .send()
        .await
        .map_err(|e| AppError::Other(format!("Could not reach ollama.com: {e}")))?;
    if !res.status().is_success() {
        return Err(AppError::Other(format!(
            "ollama.com returned {}",
            res.status()
        )));
    }
    res.text()
        .await
        .map_err(|e| AppError::Other(format!("ollama.com answer was cut off: {e}")))
}

/// The opening prose of a model card: no front matter, headings, badges,
/// images, tables or HTML. Cut near 200 characters at a sentence end.
pub fn first_paragraph(markdown: &str) -> Option<String> {
    let mut text = markdown.trim_start();
    if let Some(rest) = text.strip_prefix("---") {
        text = rest.split_once("\n---").map_or("", |(_, after)| after);
    }
    let mut para = String::new();
    let mut in_fence = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let skip = line.starts_with('#')
            || line.starts_with('|')
            || line.starts_with('<')
            || line.starts_with("![")
            || line.starts_with("[![")
            || line.starts_with('>')
            || line.starts_with("- ")
            || line.starts_with("* ")
            || line.starts_with("---");
        if line.is_empty() || skip {
            if plain(&para).chars().count() >= 40 {
                break;
            }
            para.clear();
            continue;
        }
        if !para.is_empty() {
            para.push(' ');
        }
        para.push_str(line);
    }
    let out = plain(&para);
    if out.chars().count() < 40 {
        return None;
    }
    Some(clip_sentence(&out, 200))
}

/// Markdown links to their text, emphasis and code marks dropped, HTML tags removed.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '[' => {
                let mut label = String::new();
                for n in chars.by_ref() {
                    if n == ']' {
                        break;
                    }
                    label.push(n);
                }
                if chars.peek() == Some(&'(') {
                    for n in chars.by_ref() {
                        if n == ')' {
                            break;
                        }
                    }
                }
                out.push_str(&label);
            }
            '<' => {
                for n in chars.by_ref() {
                    if n == '>' {
                        break;
                    }
                }
            }
            '*' | '_' | '`' => {}
            _ => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clip_sentence(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max).collect();
    if let Some(end) = cut.rfind(". ").filter(|&i| i >= 60) {
        return cut[..=end].to_string();
    }
    let word = cut.rfind(' ').unwrap_or(cut.len());
    format!("{}…", cut[..word].trim_end_matches([',', ';', ':']))
}

/// Models from ollama.com's newest list. Each sits in an `<li x-test-model>`
/// with `x-test-search-response-title`, `x-test-capability`, `x-test-size`,
/// `x-test-pull-count` and `x-test-updated` parts.
pub fn parse_ollama_search(html: &str, now: DateTime<Utc>, budget: Option<u64>) -> Vec<Release> {
    let oldest = now - Duration::days(MAX_AGE_DAYS);
    let mut items: Vec<String> = Vec::new();
    for (i, chunk) in html.split("x-test-model").enumerate() {
        if i == 0 {
            continue;
        }
        // `x-test-model-name` and friends belong to the item before.
        match (chunk.starts_with('-'), items.last_mut()) {
            (true, Some(last)) => {
                last.push_str("x-test-model");
                last.push_str(chunk);
            }
            _ => items.push(chunk.to_string()),
        }
    }
    let mut out = Vec::new();
    for item in &items {
        let Some(slug) = tagged_texts(item, "x-test-search-response-title")
            .into_iter()
            .next()
        else {
            continue;
        };
        if !slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':'))
        {
            continue;
        }
        let capabilities: Vec<String> = tagged_texts(item, "x-test-capability")
            .into_iter()
            .map(|c| c.to_ascii_lowercase())
            .collect();
        if capabilities.iter().any(|c| c == "embedding") {
            continue;
        }
        let Some(updated) = ollama_date(item, now) else {
            continue;
        };
        if updated < oldest {
            continue;
        }
        let sizes: Vec<String> = tagged_texts(item, "x-test-size")
            .into_iter()
            .map(|s| s.to_ascii_lowercase())
            .collect();
        let counts: Vec<u64> = sizes.iter().filter_map(|s| size_count(s)).collect();
        let smallest = counts.iter().copied().min();
        let label = match (counts.iter().min(), counts.iter().max()) {
            (Some(lo), Some(hi)) if lo == hi => Some(sizes[0].to_ascii_uppercase()),
            (Some(_), Some(_)) => {
                let lo = sizes
                    .iter()
                    .min_by_key(|s| size_count(s).unwrap_or(u64::MAX))
                    .unwrap();
                let hi = sizes
                    .iter()
                    .max_by_key(|s| size_count(s).unwrap_or(0))
                    .unwrap();
                Some(format!(
                    "{}–{}",
                    lo.to_ascii_uppercase(),
                    hi.to_ascii_uppercase()
                ))
            }
            _ => None,
        };
        let summary = description_of(item);
        let estimate_bytes =
            smallest.and_then(|n| catalog::weight_bytes(None, Some(n), Some("Q4_K_M")));
        let href = attr_after(item, "href=\"")
            .filter(|h| h.starts_with('/'))
            .unwrap_or_else(|| format!("/library/{slug}"));
        let lower = format!("{slug} {}", summary.clone().unwrap_or_default()).to_ascii_lowercase();
        let mut kinds = Vec::new();
        if lower.contains("coder")
            || lower.contains("coding")
            || lower
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|w| w == "code")
        {
            kinds.push("coding".to_string());
        }
        if capabilities.iter().any(|c| c == "thinking") {
            kinds.push("reasoning".to_string());
        }
        if capabilities.iter().any(|c| c == "vision") {
            kinds.push("vision".to_string());
        }
        if smallest.is_some_and(|n| n <= 10_000_000_000) {
            kinds.push("small".to_string());
        }
        out.push(Release {
            id: format!("ollama-lib:{slug}"),
            repo: format!("ollama/{slug}"),
            publisher: "Ollama library".into(),
            name: slug.clone(),
            released_at: updated.to_rfc3339(),
            kinds,
            parameter_label: label,
            estimate_bytes,
            fit: match (estimate_bytes, budget) {
                (Some(bytes), Some(b)) => Some(ollama::classify_fit(bytes, b)),
                _ => None,
            },
            downloads: tagged_texts(item, "x-test-pull-count")
                .first()
                .and_then(|p| pull_count(p)),
            likes: None,
            trending: false,
            community: false,
            license: None,
            source: "ollama".into(),
            summary,
            pull_name: Some(slug.clone()),
            sizes,
            url: format!("https://ollama.com{href}"),
            flags: vetting::flags_of("ollama", &slug, &[], false),
            formats: vec!["ollama".into()],
            formats_checked: true,
            too_big: false,
            featured: false,
            score: 0,
            vetting: None,
        });
    }
    out
}

/// The text inside every element that carries `attr`.
fn tagged_texts(item: &str, attr: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = item;
    while let Some(at) = rest.find(attr) {
        rest = &rest[at + attr.len()..];
        let Some(open_end) = rest.find('>') else {
            break;
        };
        let after = &rest[open_end + 1..];
        let text = after.split('<').next().unwrap_or_default();
        let text = decode(text.trim());
        if !text.is_empty() {
            out.push(text);
        }
    }
    out
}

fn attr_after(item: &str, marker: &str) -> Option<String> {
    let at = item.find(marker)?;
    let rest = &item[at + marker.len()..];
    Some(rest.split('"').next()?.to_string())
}

fn description_of(item: &str) -> Option<String> {
    let at = item.find("break-words")?;
    let rest = &item[at..];
    let open_end = rest.find('>')?;
    let body = &rest[open_end + 1..];
    let text = body.split("</p>").next()?;
    let text = decode(&plain(text));
    (!text.is_empty()).then(|| clip_sentence(&text, 200))
}

fn decode(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

/// The date in the `x-test-updated` element: its `title` when it holds one,
/// else the relative text such as "3 days ago".
fn ollama_date(item: &str, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let at = item.find("x-test-updated")?;
    // The exact date sits in a title on the wrapper; the nearest one that parses wins.
    let before = &item[..at];
    let mut end = before.len();
    while let Some(i) = before[..end].rfind("title=\"") {
        if let Some(title) = attr_after(&before[i..], "title=\"")
            && let Ok(t) = chrono::NaiveDateTime::parse_from_str(
                title.trim_end_matches(" UTC"),
                "%b %d, %Y %I:%M %p",
            )
        {
            return Some(t.and_utc());
        }
        end = i;
    }
    let text = tagged_texts(item, "x-test-updated").into_iter().next()?;
    relative_date(&text, now)
}

/// "2 days ago", "yesterday", "a month ago" as a time before `now`.
pub fn relative_date(text: &str, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let t = text.trim().to_ascii_lowercase();
    if t == "today" || t == "just now" {
        return Some(now);
    }
    if t == "yesterday" {
        return Some(now - Duration::days(1));
    }
    let t = t.strip_suffix(" ago")?;
    let (n, unit) = t.split_once(' ')?;
    let n: i64 = match n {
        "a" | "an" => 1,
        _ => n.parse().ok()?,
    };
    let unit = unit.trim_end_matches('s');
    let span = match unit {
        "second" | "minute" | "hour" => Duration::zero(),
        "day" => Duration::days(n),
        "week" => Duration::days(7 * n),
        "month" => Duration::days(30 * n),
        "year" => Duration::days(365 * n),
        _ => return None,
    };
    Some(now - span)
}

/// "8b" → 8 billion, "0.6b", "e2b" (effective) → 2 billion, "16x17b" → 272 billion.
fn size_count(size: &str) -> Option<u64> {
    let s = size.trim().to_ascii_lowercase();
    let s = s.strip_prefix('e').unwrap_or(s.as_str());
    if let Some((experts, each)) = s.split_once('x') {
        return Some(experts.parse::<u64>().ok()? * size_token(each)?);
    }
    size_token(s)
}

/// "1.2M" → 1,200,000.
fn pull_count(text: &str) -> Option<u64> {
    let t = text
        .trim()
        .trim_end_matches(" Pulls")
        .trim_end_matches(" pulls")
        .replace(',', "");
    let (num, mult) = match t.chars().last()? {
        'K' | 'k' => (&t[..t.len() - 1], 1e3),
        'M' | 'm' => (&t[..t.len() - 1], 1e6),
        'B' | 'b' => (&t[..t.len() - 1], 1e9),
        _ => (t.as_str(), 1.0),
    };
    let n: f64 = num.trim().parse().ok()?;
    Some((n * mult).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../fixtures/hf_releases.json");

    const OLLAMA: &str = include_str!("../fixtures/ollama_newest.html");

    fn default_list() -> Vec<String> {
        watchlist_or_default(None)
    }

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
            &default_list(),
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
            &default_list(),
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
    fn finds_gguf_versions_and_labels_sizes() {
        let rows =
            huggingface::parse_search(include_str!("../fixtures/hf_variant_search.json")).unwrap();
        assert_eq!(formats_of(&rows), vec!["gguf".to_string()]);
        assert_eq!(param_label(763_200_000_000), "763B");
        assert_eq!(param_label(8_000_000_000), "8B");
        assert_eq!(param_label(1_500_000_000), "1.5B");
        assert_eq!(param_label(270_000_000), "270M");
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
            &default_list(),
        );
        assert!(rows.is_empty());
    }

    #[test]
    fn reads_the_ollama_newest_page() {
        let rows = parse_ollama_search(OLLAMA, now(), Some(22_000_000_000));
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        // The embedder and the year-old model are left out.
        assert_eq!(names, vec!["qwen4-coder", "gemma4", "tinyllm"]);
        let coder = &rows[0];
        assert_eq!(coder.source, "ollama");
        assert_eq!(coder.pull_name.as_deref(), Some("qwen4-coder"));
        assert_eq!(coder.sizes, vec!["8b", "30b"]);
        assert_eq!(coder.parameter_label.as_deref(), Some("8B–30B"));
        assert_eq!(coder.kinds, vec!["coding", "small"]);
        assert_eq!(coder.downloads, Some(12_300));
        assert_eq!(coder.url, "https://ollama.com/library/qwen4-coder");
        assert_eq!(coder.released_at, "2026-12-14T09:30:00+00:00");
        assert_eq!(
            coder.summary.as_deref(),
            Some("Qwen's newest coding model, with tools & long context.")
        );
        let gemma = &rows[1];
        assert_eq!(gemma.kinds, vec!["reasoning", "vision", "small"]);
        assert_eq!(gemma.parameter_label.as_deref(), Some("E2B–27B"));
        // Relative text when there is no exact date.
        assert_eq!(
            rows[2].released_at,
            (now() - Duration::days(3)).to_rfc3339()
        );
    }

    #[test]
    fn reads_relative_dates() {
        assert_eq!(
            relative_date("yesterday", now()),
            Some(now() - Duration::days(1))
        );
        assert_eq!(
            relative_date("2 weeks ago", now()),
            Some(now() - Duration::days(14))
        );
        assert_eq!(
            relative_date("a month ago", now()),
            Some(now() - Duration::days(30))
        );
        assert_eq!(relative_date("5 hours ago", now()), Some(now()));
        assert_eq!(relative_date("soon", now()), None);
    }

    #[test]
    fn keeps_a_valid_watchlist_or_falls_back() {
        assert_eq!(
            watchlist_or_default(Some(vec![
                " Qwen ".into(),
                "qwen".into(),
                "https://huggingface.co/google/".into(),
                "bad name!".into()
            ])),
            vec!["Qwen".to_string(), "google".to_string()]
        );
        assert_eq!(watchlist_or_default(Some(vec![])).len(), WATCHLIST.len());
        let rows = build_feed(
            &[SourceBody {
                trending: false,
                body: FIXTURE,
            }],
            now(),
            None,
            &["google".to_string()],
        );
        let qwen = rows.iter().find(|r| r.publisher == "Qwen").unwrap();
        assert!(qwen.community);
    }

    #[test]
    fn summarises_a_model_card() {
        let card = "---\nlicense: apache-2.0\n---\n# Qwen4-Coder\n\n[![badge](x.svg)](https://x)\n\n<p align=\"center\"><img src=\"a.png\"></p>\n\n## Introduction\n\n**Qwen4-Coder** is the newest [Qwen](https://qwenlm.ai) coding model. It handles agentic coding across whole repositories, with a 256K window and tool calling that works with most agent harnesses out of the box today.\n\nMore text.";
        assert_eq!(
            first_paragraph(card).as_deref(),
            Some(
                "Qwen4-Coder is the newest Qwen coding model. It handles agentic coding across whole repositories, with a 256K window and tool calling that works with most agent harnesses out of the box today."
            )
        );
        assert_eq!(first_paragraph("# Title\n\n| a | b |\n"), None);
    }
}
