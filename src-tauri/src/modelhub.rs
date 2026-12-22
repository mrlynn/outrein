//! The model hub's Discover list: GGUF repos on Hugging Face, sized and vetted
//! for this Mac before they reach the screen.
//!
//! Everything here except `search` is pure, so tests feed it fixture JSON.

use std::collections::HashSet;
use std::sync::Mutex;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::catalog;
use crate::error::{AppError, AppResult};
use crate::huggingface::{self, Hub, HubSummary};
use crate::ollama::{self, VramFit};
use crate::releases;
use crate::vetting;

const TTL_SECS: i64 = 6 * 60 * 60;

/// Pipelines a chat engine can run. Image, speech and embedding GGUFs are left out.
const CHAT_PIPELINES: &[&str] = &["text-generation", "image-text-to-text", "any-to-any"];

/// People who repackage other labs' models as GGUF and are widely relied on.
/// Their uploads rank as the lab's own; everyone else's rank as community ones.
const PACKAGERS: &[&str] = &["unsloth", "ggml-org", "bartowski", "lmstudio-community"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    /// Ranked by `vetting::score`: runs well here, popular, from a known publisher.
    Recommended,
    Trending,
    Downloads,
    Likes,
    Newest,
}

impl Sort {
    /// The Hub's sort key. The newest GGUF uploads are mostly noise, so without
    /// a search Newest reorders what is trending instead.
    fn hub_key(self, searching: bool) -> &'static str {
        match self {
            Sort::Recommended | Sort::Trending => "trendingScore",
            Sort::Downloads => "downloads",
            Sort::Likes => "likes",
            Sort::Newest if searching => "createdAt",
            Sort::Newest => "trendingScore",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubRow {
    /// The id the model card opens with, `hf:<repo>`.
    pub id: String,
    pub repo: String,
    /// The repo name without its `-GGUF` ending.
    pub name: String,
    pub publisher: String,
    pub base_model: Option<String>,
    pub downloads: Option<u64>,
    pub likes: Option<u64>,
    pub created_at: Option<String>,
    pub license: Option<String>,
    pub parameter_label: Option<String>,
    pub context_length: Option<u64>,
    /// Weights at Q4_K_M, estimated from the parameter count.
    pub estimate_bytes: Option<u64>,
    pub fit: Option<VramFit>,
    /// Needs more than this Mac has for models at Q4_K_M, with cache.
    pub too_big: bool,
    /// tools, vision, reasoning, coding. In that order when present.
    pub capabilities: Vec<String>,
    /// uncensored, merge, finetune, base, instruct, tools. See `vetting::flags_of`.
    pub flags: Vec<String>,
    pub installed: bool,
    /// Passed every vetting gate for this Mac.
    pub featured: bool,
    /// One line on why it is or is not a pick.
    pub vetting: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubPage {
    pub rows: Vec<HubRow>,
    pub from_cache: bool,
    /// The memory a model must fit in, in GB.
    pub budget_gb: f64,
    /// True when this Mac's memory is unknown and a typical 64 GB Mac stood in.
    pub budget_typical: bool,
}

fn chats(row: &HubSummary) -> bool {
    // An adapter, or a repo whose GGUF the Hub could not read as a model.
    if row.gguf.is_none()
        || row
            .tags
            .iter()
            .any(|t| t.starts_with("base_model:adapter:"))
    {
        return false;
    }
    match row.pipeline.as_deref() {
        Some(p) => CHAT_PIPELINES.contains(&p),
        None => !row.tags.iter().any(|t| {
            matches!(
                t.as_str(),
                "feature-extraction" | "sentence-similarity" | "text-to-image" | "text-ranking"
            )
        }),
    }
}

/// `Qwen/Qwen3-8B` from a base model entry, which may read `quantized:Qwen/Qwen3-8B`.
fn base_repo(raw: &str) -> &str {
    raw.rsplit(':').next().unwrap_or(raw)
}

fn short_name(repo: &str) -> &str {
    let name = releases::repo_name(repo);
    let cut = name.len().saturating_sub("-gguf".len());
    match name.get(cut..) {
        Some(end) if cut > 0 && end.eq_ignore_ascii_case("-gguf") => &name[..cut],
        _ => name,
    }
}

/// True when a server or the built-in engine already lists some version of `repo`.
/// The engine names a model after its file: `Qwen3-8B-Q4_K_M`.
fn is_installed(repo: &str, installed: &[String]) -> bool {
    let pull = format!("hf.co/{repo}");
    let prefix = format!("{}-", short_name(repo).to_ascii_lowercase());
    installed.iter().any(|name| {
        catalog::installed_names_match(name, &pull)
            || name
                .to_ascii_lowercase()
                .strip_prefix(&prefix)
                .is_some_and(|rest| {
                    huggingface::quant_from_filename(rest)
                        .is_some_and(|q| q.eq_ignore_ascii_case(rest))
                })
    })
}

fn row_from(
    row: &HubSummary,
    budget: u64,
    watchlist: &[String],
    installed: &[String],
) -> (HubRow, i32) {
    let mut release = releases::release_from(row, false, Some(budget), watchlist);
    if PACKAGERS.contains(&release.publisher.to_ascii_lowercase().as_str()) {
        release.community = false;
        release.flags.retain(|f| f != "finetune");
    }
    let meta = row.gguf.clone().unwrap_or_default();
    // The header of a split model can count one shard only, so the larger of the
    // header's count and the name's wins: a guess that is too small does harm here.
    let named = releases::parameter_size(&release.name).map(|(n, _)| n);
    // Without a context length the header came from a side file (vision, draft),
    // so the size is not known, and a name alone is too weak to say it fits.
    let params = meta.context_length.and_then(|_| meta.parameters.max(named));
    release.estimate_bytes = catalog::weight_bytes(None, params, Some("Q4_K_M"));
    release.fit = release
        .estimate_bytes
        .map(|b| ollama::classify_fit(b, budget));
    release.parameter_label = release
        .parameter_label
        .or_else(|| params.map(releases::param_label));
    release.formats = vec!["gguf".into()];
    release.formats_checked = true;
    vetting::vet(&mut release, budget);

    let has_kind = |k: &str| release.kinds.iter().any(|x| x == k);
    let mut capabilities = Vec::new();
    if meta.takes_tools() || release.flags.iter().any(|f| f == "tools") {
        capabilities.push("tools".to_string());
    }
    if has_kind("vision") {
        capabilities.push("vision".into());
    }
    if meta.thinks() || has_kind("reasoning") {
        capabilities.push("reasoning".into());
    }
    if has_kind("coding") {
        capabilities.push("coding".into());
    }
    let score = release.score;
    let out = HubRow {
        name: short_name(&row.id).to_string(),
        installed: is_installed(&row.id, installed),
        base_model: row.base_model.as_deref().map(|b| base_repo(b).to_string()),
        created_at: row.created_at.clone(),
        context_length: meta.context_length,
        id: release.id,
        repo: release.repo,
        publisher: release.publisher,
        downloads: release.downloads,
        likes: release.likes,
        license: release.license,
        parameter_label: release.parameter_label,
        estimate_bytes: release.estimate_bytes,
        fit: release.fit,
        too_big: release.too_big,
        flags: release.flags,
        featured: release.featured,
        vetting: release.vetting,
        capabilities,
    };
    (out, score)
}

/// Turns the Hub's answer into rows for this Mac. Without a search the list is
/// ours to curate: uncensored re-uploads, merges and models whose size can't be
/// read are left out, and each model shows once, from the best-ranked packager. A search shows everything it
/// found, with those marked and, under Recommended, ranked last.
pub fn build_rows(
    rows: &[HubSummary],
    sort: Sort,
    searching: bool,
    budget: u64,
    watchlist: &[String],
    installed: &[String],
) -> Vec<HubRow> {
    let mut out: Vec<(HubRow, i32)> = rows
        .iter()
        .filter(|r| chats(r))
        .map(|r| row_from(r, budget, watchlist, installed))
        .collect();
    if !searching {
        out.retain(|(r, _)| {
            r.context_length.is_some() && !r.flags.iter().any(|f| f == "uncensored" || f == "merge")
        });
        let mut ranked: Vec<usize> = (0..out.len()).collect();
        ranked.sort_by_key(|&i| std::cmp::Reverse(out[i].1));
        let mut seen = HashSet::new();
        let keep: HashSet<usize> = ranked
            .into_iter()
            .filter(|&i| {
                let row = &out[i].0;
                let model = row.base_model.as_deref().unwrap_or(&row.repo);
                seen.insert(short_name(model).to_ascii_lowercase())
            })
            .collect();
        let mut i = 0;
        out.retain(|_| {
            i += 1;
            keep.contains(&(i - 1))
        });
    }
    match sort {
        // Models that don't fit score low already; the gate keeps every pick on top.
        Sort::Recommended => out.sort_by_key(|(r, score)| std::cmp::Reverse((r.featured, *score))),
        Sort::Newest => out.sort_by(|a, b| b.0.created_at.cmp(&a.0.created_at)),
        Sort::Trending | Sort::Downloads | Sort::Likes => {}
    }
    out.into_iter().map(|(r, _)| r).collect()
}

pub async fn search(
    db: &Mutex<Connection>,
    hub: &Hub,
    query: &str,
    sort: Sort,
    refresh: bool,
    budget: Option<u64>,
    installed: &[String],
) -> AppResult<HubPage> {
    let query = query.trim();
    let searching = !query.is_empty();
    let hub_sort = sort.hub_key(searching);
    let key = format!("hub:{hub_sort}:{}", query.to_ascii_lowercase());
    let ttl = if refresh { 0 } else { TTL_SECS };
    let (body, from_cache) =
        catalog::cached_text(db, hub.gguf_repos(query, hub_sort), &key, ttl).await?;
    let found = huggingface::parse_search(&body).map_err(AppError::Other)?;
    let (budget, typical) = vetting::vet_budget(budget);
    let watchlist = releases::watchlist_or_default(None);
    Ok(HubPage {
        rows: build_rows(&found, sort, searching, budget, &watchlist, installed),
        from_cache,
        budget_gb: ollama::bytes_to_gb(budget),
        budget_typical: typical,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1024 * 1024 * 1024;

    fn rows(sort: Sort, searching: bool, budget_gb: u64, installed: &[&str]) -> Vec<HubRow> {
        let found =
            huggingface::parse_search(include_str!("../fixtures/hf_gguf_search.json")).unwrap();
        let installed: Vec<String> = installed.iter().map(|s| s.to_string()).collect();
        let watchlist = releases::watchlist_or_default(None);
        build_rows(
            &found,
            sort,
            searching,
            budget_gb * GB,
            &watchlist,
            &installed,
        )
    }

    fn names(rows: &[HubRow]) -> Vec<&str> {
        rows.iter().map(|r| r.repo.as_str()).collect()
    }

    #[test]
    fn browsing_hides_uncensored_uploads_and_repeats() {
        assert_eq!(
            names(&rows(Sort::Trending, false, 32, &[])),
            ["unsloth/Qwen4-30B-A3B-GGUF", "google/gemma-4-12b-it-GGUF"]
        );
    }

    #[test]
    fn a_search_shows_them_marked_and_last() {
        let found = rows(Sort::Recommended, true, 32, &[]);
        assert_eq!(found.len(), 5, "only the image model is left out");
        assert!(found[..3].iter().all(|r| r.featured), "{found:?}");
        let last = &found[3..];
        assert!(last.iter().all(|r| !r.featured));
        assert!(
            last.iter()
                .all(|r| r.flags.contains(&"uncensored".to_string()))
        );
        assert!(last.iter().any(|r| r.too_big));
    }

    #[test]
    fn a_small_mac_gets_the_model_that_fits_first() {
        let found = rows(Sort::Recommended, false, 11, &[]);
        assert_eq!(found[0].repo, "google/gemma-4-12b-it-GGUF");
        assert!(found[1].too_big);
        assert!(found[1].vetting.as_deref().unwrap().contains("Too big"));
    }

    #[test]
    fn rows_carry_size_context_and_capabilities() {
        let found = rows(Sort::Newest, false, 32, &["Qwen4-30B-A3B-Q4_K_M"]);
        let qwen = &found[0];
        assert_eq!(qwen.name, "Qwen4-30B-A3B");
        assert_eq!(qwen.parameter_label.as_deref(), Some("30B-A3B"));
        assert_eq!(qwen.context_length, Some(262_144));
        assert_eq!(qwen.base_model.as_deref(), Some("Qwen/Qwen4-30B-A3B"));
        assert_eq!(qwen.capabilities, ["tools", "reasoning"]);
        assert!(qwen.installed);
        assert_eq!(found[1].capabilities, ["vision"]);
        assert!(!found[1].installed);
    }

    #[test]
    fn installed_means_this_model_not_one_that_starts_alike() {
        let have = |names: &[&str]| {
            let names: Vec<String> = names.iter().map(|s| s.to_string()).collect();
            is_installed("unsloth/Qwen3-8B-GGUF", &names)
        };
        assert!(have(&["Qwen3-8B-UD-Q4_K_XL"]));
        assert!(have(&["hf.co/unsloth/Qwen3-8B-GGUF:Q4_K_M"]));
        assert!(!have(&["Qwen3-8B-Coder-Q4_K_M"]));
    }

    #[test]
    fn a_side_file_header_never_says_a_model_fits() {
        let body = r#"[{"id":"someone/Qwen4-35B-A3B-Tuned-GGUF","tags":["gguf"],
            "pipeline_tag":"text-generation","downloads":90000,"likes":900,
            "gguf":{"total":4521984,"architecture":"qwen4exp"}}]"#;
        let found = huggingface::parse_search(body).unwrap();
        let build = |searching| build_rows(&found, Sort::Recommended, searching, 32 * GB, &[], &[]);
        assert!(build(false).is_empty());
        let row = &build(true)[0];
        assert!(!row.featured);
        assert_eq!((row.estimate_bytes, row.fit), (None, None));
    }

    /// Prints what the hub would show, from the real Hub. Skipped unless
    /// OUTREIN_LIVE_HUB is set to a search ("-" browses).
    #[tokio::test]
    async fn searches_the_real_hub() {
        let Ok(query) = std::env::var("OUTREIN_LIVE_HUB") else {
            return;
        };
        let query = if query == "-" { "" } else { query.as_str() };
        let db = Mutex::new(crate::db::open_in_memory().unwrap());
        let hub = Hub::new().unwrap();
        let budget = Some(32 * GB);
        let page = search(&db, &hub, query, Sort::Recommended, false, budget, &[])
            .await
            .unwrap();
        assert!(!page.rows.is_empty());
        for r in &page.rows {
            let gb = r.estimate_bytes.unwrap_or(0) as f64 / GB as f64;
            println!(
                "{} {gb:>6.1} GB {} {:?} {:?}",
                if r.featured { "*" } else { " " },
                r.repo,
                r.capabilities,
                r.vetting
            );
        }
    }
}
