//! Model library: installed Ollama models and Hugging Face cards, with a
//! SQLite cache so a card you have opened still opens offline.

use std::sync::Mutex;

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::huggingface::{self, BenchmarkClaim, GgufFile, Hub, HubModel, ModelConfig};
use crate::ollama::{self, OllamaShow, VramFit};

const SEARCH_TTL: i64 = 6 * 60 * 60;
const CARD_TTL: i64 = 24 * 60 * 60;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Explainer {
    pub id: String,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelCard {
    pub id: String,
    pub source: String,
    pub name: String,
    pub publisher: Option<String>,
    pub family: Option<String>,
    pub parameter_label: Option<String>,
    pub quantization: Option<String>,
    pub downloads: Option<u64>,
    pub likes: Option<u64>,
    pub fit: Option<VramFit>,
    pub installed: bool,
    pub pipeline: Option<String>,
    pub blurb: String,
    pub size_bytes: Option<u64>,
    pub context_length: Option<u64>,
    pub tool_calling: Option<String>,
    pub purpose: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceLink {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelProfile {
    pub id: String,
    pub source: String,
    pub name: String,
    pub publisher: Option<String>,
    pub family: Option<String>,
    pub architecture: Option<String>,
    pub parameter_count: Option<u64>,
    pub parameter_label: Option<String>,
    pub context_length: Option<u64>,
    pub quantization: Option<String>,
    pub quantization_note: String,
    pub license: Option<String>,
    pub chat_template: Option<String>,
    pub tool_calling: String,
    pub tool_calling_note: String,
    pub vram_bytes: Option<u64>,
    pub fit: Option<VramFit>,
    pub fit_note: String,
    pub benchmarks: Vec<BenchmarkClaim>,
    pub links: Vec<SourceLink>,
    pub summary: String,
    pub modelfile: Option<String>,
    pub parameters: Option<String>,
    pub gguf: Vec<GgufFile>,
    pub downloads: Option<u64>,
    pub likes: Option<u64>,
    pub base_model: Option<String>,
    pub tags: Vec<String>,
    pub pull_name: Option<String>,
    pub installed: bool,
    pub readme_excerpt: Option<String>,
    pub pipeline: Option<String>,
    pub cached: bool,
    pub explainers: Vec<Explainer>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecRow {
    pub key: String,
    pub label: String,
    pub values: Vec<String>,
    pub differs: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorePage {
    pub installed: Vec<ModelCard>,
    pub hub: Vec<ModelCard>,
    pub hub_error: Option<String>,
    pub hub_from_cache: bool,
    pub explainers: Vec<Explainer>,
    pub detected_vram_gb: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct LocalModel {
    pub key: String,
    pub name: String,
    pub size: u64,
    pub parameter_size: Option<String>,
    pub family: Option<String>,
    pub quantization: Option<String>,
    pub fit: Option<VramFit>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CacheEntry {
    pub body: String,
    pub fetched_at: String,
}

pub fn explainers() -> Vec<Explainer> {
    vec![
        Explainer {
            id: "quantization".into(),
            title: "Quantization".into(),
            body: "A model’s weights start as 16-bit numbers. Quantization stores each weight in fewer bits, such as 4, so the file and the memory it needs shrink. The model is usually a little less exact. Q4_K_M is a common laptop default: smaller than Q8, sharper than Q2.".into(),
        },
        Explainer {
            id: "context_window".into(),
            title: "Context window".into(),
            body: "The context window is how many tokens the model can see at once: the system prompt, the conversation, tool results, and the reply it is writing. Past that limit, something has to be dropped. A longer window is not free — the memory for that history grows with it.".into(),
        },
        Explainer {
            id: "chat_template".into(),
            title: "Chat template".into(),
            body: "A chat model was trained on a markup for roles, often ChatML or Llama’s header tags. The template is that markup. The harness sends a list of messages; the model server wraps them in the template before the model sees them. A mismatch here is a common reason a model ignores instructions.".into(),
        },
        Explainer {
            id: "tool_calling".into(),
            title: "Tool calling".into(),
            body: "Tool calling is how a model asks the harness to do something: read a file, run a command, fetch a page. Native tool calling sends a schema and gets structured calls back. Prompt tool calling writes the same schema into the system prompt and reads <tool_call> blocks out of the reply. OpenHarness can do either.".into(),
        },
        Explainer {
            id: "agent_loop".into(),
            title: "The agent loop".into(),
            body: "An agent loop is a conversation with a stopwatch. The harness sends the prompt and the tool list, the model replies, and if that reply asks for a tool the harness runs it and sends the result back. That repeats until the model answers in words, or a limit stops it. The inspector shows each of those steps.".into(),
        },
        Explainer {
            id: "gguf".into(),
            title: "GGUF".into(),
            body: "GGUF is a file format for running a model locally. One repo can publish several files of the same model at different quantizations. Ollama can install a GGUF from Hugging Face with a name like hf.co/org/name:Q4_K_M.".into(),
        },
        Explainer {
            id: "vram".into(),
            title: "VRAM fit".into(),
            body: "The fit label compares the model’s weight size with the VRAM budget in Settings. Fits is under 75% of the budget, Tight is under 100%, and Spill means some layers may run on the CPU and feel slow. The estimate is the weights, not the extra memory a long context window uses.".into(),
        },
    ]
}

pub fn cache_put(conn: &Connection, key: &str, body: &str) -> AppResult<()> {
    cache_put_at(conn, key, body, &Utc::now().to_rfc3339())
}

pub fn cache_put_at(conn: &Connection, key: &str, body: &str, fetched_at: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO hub_cache (key, body, fetched_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET body = excluded.body, fetched_at = excluded.fetched_at",
        params![key, body, fetched_at],
    )?;
    Ok(())
}

pub fn cache_get(conn: &Connection, key: &str) -> AppResult<Option<CacheEntry>> {
    conn.query_row(
        "SELECT body, fetched_at FROM hub_cache WHERE key = ?1",
        params![key],
        |r| {
            Ok(CacheEntry {
                body: r.get(0)?,
                fetched_at: r.get(1)?,
            })
        },
    )
    .optional()
    .map_err(AppError::from)
}

pub fn is_fresh(fetched_at: &str, ttl_secs: i64) -> bool {
    let Ok(then) = DateTime::parse_from_rfc3339(fetched_at) else {
        return false;
    };
    let age = Utc::now().signed_duration_since(then.with_timezone(&Utc));
    age.num_seconds() >= 0 && age.num_seconds() < ttl_secs
}

/// Uses the network body when the request worked, and the cached body when it
/// did not. The bool is true when the body came from the cache.
pub fn prefer_fresh(
    network: Result<String, String>,
    cached: Option<CacheEntry>,
) -> Result<(String, bool), String> {
    match network {
        Ok(body) => Ok((body, false)),
        Err(err) => match cached {
            Some(entry) => Ok((entry.body, true)),
            None => Err(err),
        },
    }
}

pub fn card_from_local(model: &LocalModel) -> ModelCard {
    let label = model
        .parameter_size
        .clone()
        .or_else(|| model.family.clone());
    let blurb = match (&model.parameter_size, &model.quantization) {
        (Some(p), Some(q)) => format!("{p} parameters, {q}"),
        (Some(p), None) => format!("{p} parameters"),
        (None, Some(q)) => q.clone(),
        (None, None) => "Installed model".into(),
    };
    ModelCard {
        id: model.key.clone(),
        source: "ollama".into(),
        name: model.name.clone(),
        publisher: Some(model.key.split("::").next().unwrap_or("Ollama").into()),
        family: model.family.clone(),
        parameter_label: label,
        quantization: model.quantization.clone(),
        downloads: None,
        likes: None,
        fit: model.fit,
        installed: true,
        pipeline: Some("text-generation".into()),
        blurb,
        size_bytes: (model.size > 0).then_some(model.size),
        context_length: None,
        tool_calling: None,
        purpose: None,
        updated_at: model.updated_at.clone(),
    }
}

pub fn card_from_summary(row: &huggingface::HubSummary, installed: bool) -> ModelCard {
    ModelCard {
        id: format!("hf:{}", row.id),
        source: "huggingface".into(),
        name: row.id.clone(),
        publisher: row.author.clone(),
        family: None,
        parameter_label: None,
        quantization: None,
        downloads: row.downloads,
        likes: row.likes,
        fit: None,
        installed,
        pipeline: row.pipeline.clone(),
        blurb: hub_blurb(row.pipeline.as_deref(), row.license.as_deref()),
        size_bytes: None,
        context_length: None,
        tool_calling: None,
        purpose: row.pipeline.as_ref().map(|p| p.replace('-', " ")),
        updated_at: None,
    }
}

pub fn profile_from_show(
    name: &str,
    show: &OllamaShow,
    file_size: Option<u64>,
    budget: Option<u64>,
) -> ModelProfile {
    let params = show.parameter_count.or_else(|| {
        show.parameter_size
            .as_deref()
            .and_then(parse_parameter_count)
    });
    let quant = show.quantization.clone();
    let bytes = weight_bytes(file_size, params, quant.as_deref());
    let fit = bytes.and_then(|b| budget.map(|budget| ollama::classify_fit(b, budget)));
    let tool = if show.capabilities.iter().any(|c| c == "tools") {
        "native"
    } else if name.to_ascii_lowercase().contains("instruct")
        || name.to_ascii_lowercase().contains("chat")
    {
        "unknown"
    } else {
        "prompt"
    };
    let architecture = show.architecture.clone().or_else(|| show.family.clone());
    let summary = plain_summary(SummaryFacts {
        name,
        architecture: architecture.as_deref(),
        params,
        parameter_label: show.parameter_size.as_deref(),
        context: show.context_length,
        quant: quant.as_deref(),
        license: show.license.as_deref(),
        tool,
        fit,
        bytes,
        budget,
    });
    ModelProfile {
        id: format!("ollama::{name}"),
        source: "ollama".into(),
        name: name.to_string(),
        publisher: Some("Ollama".into()),
        family: show.family.clone(),
        architecture,
        parameter_count: params,
        parameter_label: show
            .parameter_size
            .clone()
            .or_else(|| params.map(format_params)),
        context_length: show.context_length,
        quantization_note: quantization_note(quant.as_deref()),
        quantization: quant,
        license: show.license.clone(),
        chat_template: (!show.template.trim().is_empty()).then(|| show.template.clone()),
        tool_calling_note: tool_note(tool),
        tool_calling: tool.into(),
        fit_note: fit_note(fit, bytes, budget),
        vram_bytes: bytes,
        fit,
        benchmarks: Vec::new(),
        links: vec![SourceLink {
            label: "Ollama model".into(),
            url: format!(
                "https://ollama.com/library/{}",
                name.split(':').next().unwrap_or(name)
            ),
        }],
        summary,
        modelfile: (!show.modelfile.trim().is_empty()).then(|| show.modelfile.clone()),
        parameters: (!show.parameters.trim().is_empty()).then(|| show.parameters.clone()),
        gguf: Vec::new(),
        downloads: None,
        likes: None,
        base_model: show.parent_model.clone(),
        tags: show.capabilities.clone(),
        pull_name: Some(name.to_string()),
        installed: true,
        readme_excerpt: None,
        pipeline: Some("text-generation".into()),
        cached: false,
        explainers: explainers(),
    }
}

pub fn profile_from_hub(
    model: &HubModel,
    readme: &str,
    config: Option<&ModelConfig>,
    template: Option<&str>,
    budget: Option<u64>,
    installed: bool,
) -> ModelProfile {
    let quant = preferred_quant(&model.gguf).map(str::to_string);
    let params = None;
    let file_size = model
        .gguf
        .iter()
        .find(|f| quant.as_deref() == Some(f.quant.as_str()))
        .and_then(|f| f.size);
    let bytes = weight_bytes(file_size, params, quant.as_deref());
    let fit = bytes.and_then(|b| budget.map(|budget| ollama::classify_fit(b, budget)));
    let context = config.and_then(|c| c.max_position_embeddings);
    let architecture = config
        .and_then(|c| c.architectures.first().cloned())
        .or_else(|| config.and_then(|c| c.model_type.clone()));
    let tool = if model.tags.iter().any(|t| {
        let t = t.to_ascii_lowercase();
        t.contains("tool") || t.contains("function-calling")
    }) {
        "native"
    } else {
        "unknown"
    };
    let chat_template = template
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| config.and_then(|c| c.chat_template.clone()));
    let summary = plain_summary(SummaryFacts {
        name: &model.id,
        architecture: architecture.as_deref(),
        params,
        parameter_label: None,
        context,
        quant: quant.as_deref(),
        license: model.license.as_deref(),
        tool,
        fit,
        bytes,
        budget,
    });
    let pull_name = if model.gguf.is_empty() {
        Some(format!("hf.co/{}", model.id))
    } else {
        Some(match quant.as_deref() {
            Some(q) => format!("hf.co/{}:{q}", model.id),
            None => format!("hf.co/{}", model.id),
        })
    };
    ModelProfile {
        id: format!("hf:{}", model.id),
        source: "huggingface".into(),
        name: model.id.clone(),
        publisher: model.author.clone(),
        family: config.and_then(|c| c.model_type.clone()),
        architecture,
        parameter_count: params,
        parameter_label: None,
        context_length: context,
        quantization_note: quantization_note(quant.as_deref()),
        quantization: quant,
        license: model.license.clone(),
        chat_template,
        tool_calling_note: tool_note(tool),
        tool_calling: tool.into(),
        fit_note: fit_note(fit, bytes, budget),
        vram_bytes: bytes,
        fit,
        benchmarks: huggingface::parse_readme_benchmarks(readme, &model.id),
        links: vec![
            SourceLink {
                label: "Hugging Face".into(),
                url: format!("https://huggingface.co/{}", model.id),
            },
            SourceLink {
                label: "Model card".into(),
                url: format!("https://huggingface.co/{}/blob/main/README.md", model.id),
            },
        ],
        summary,
        modelfile: None,
        parameters: None,
        gguf: model.gguf.clone(),
        downloads: model.downloads,
        likes: model.likes,
        base_model: model.base_model.clone(),
        tags: model.tags.clone(),
        pull_name,
        installed,
        readme_excerpt: excerpt(readme),
        pipeline: model.pipeline.clone(),
        cached: false,
        explainers: explainers(),
    }
}

pub fn spec_rows(models: &[ModelProfile]) -> Vec<SpecRow> {
    fn row(key: &str, label: &str, values: Vec<String>) -> SpecRow {
        let differs = values_differ(&values);
        SpecRow {
            key: key.into(),
            label: label.into(),
            values,
            differs,
        }
    }
    let pick = |f: fn(&ModelProfile) -> String| models.iter().map(f).collect::<Vec<_>>();
    vec![
        row(
            "family",
            "Family",
            pick(|m| display_opt(m.family.as_deref())),
        ),
        row(
            "architecture",
            "Architecture",
            pick(|m| display_opt(m.architecture.as_deref())),
        ),
        row(
            "parameters",
            "Parameters",
            pick(|m| display_opt(m.parameter_label.as_deref())),
        ),
        row(
            "context",
            "Context",
            pick(|m| {
                m.context_length
                    .map(|n| format!("{n} tokens"))
                    .unwrap_or_else(|| "—".into())
            }),
        ),
        row(
            "quantization",
            "Quantization",
            pick(|m| display_opt(m.quantization.as_deref())),
        ),
        row(
            "vram",
            "Weights",
            pick(|m| m.vram_bytes.map(format_bytes).unwrap_or_else(|| "—".into())),
        ),
        row(
            "fit",
            "VRAM fit",
            pick(|m| m.fit.map(fit_word).unwrap_or_else(|| "—".into())),
        ),
        row(
            "license",
            "License",
            pick(|m| display_opt(m.license.as_deref())),
        ),
        row(
            "tools",
            "Tool calling",
            pick(|m| tool_label(&m.tool_calling)),
        ),
        row(
            "base",
            "Base model",
            pick(|m| display_opt(m.base_model.as_deref())),
        ),
    ]
}

pub fn values_differ(values: &[String]) -> bool {
    let meaningful: Vec<&str> = values
        .iter()
        .map(|v| v.trim())
        .filter(|v| !v.is_empty() && *v != "—")
        .collect();
    if meaningful.len() < 2 {
        return false;
    }
    let first = meaningful[0];
    meaningful.iter().any(|v| *v != first)
}

pub fn parse_parameter_count(raw: &str) -> Option<u64> {
    let s = raw.trim().replace(',', "");
    if s.is_empty() {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    let (num, mult) = if let Some(n) = lower.strip_suffix('b') {
        (n, 1_000_000_000.0)
    } else if let Some(n) = lower.strip_suffix('m') {
        (n, 1_000_000.0)
    } else if let Some(n) = lower.strip_suffix('k') {
        (n, 1_000.0)
    } else {
        return lower.parse::<u64>().ok();
    };
    let n: f64 = num.trim().parse().ok()?;
    (n.is_finite() && n > 0.0).then_some((n * mult).round() as u64)
}

pub fn quant_bits(quant: &str) -> Option<f64> {
    let q = quant.to_ascii_uppercase();
    if q.contains("IQ2") {
        Some(2.5)
    } else if q.contains("Q2") {
        Some(2.7)
    } else if q.contains("IQ3") {
        Some(3.3)
    } else if q.contains("Q3") {
        Some(3.5)
    } else if q.contains("IQ4") {
        Some(4.3)
    } else if q.contains("Q4") {
        Some(4.5)
    } else if q.contains("Q5") {
        Some(5.5)
    } else if q.contains("Q6") {
        Some(6.5)
    } else if q.contains("Q8") {
        Some(8.5)
    } else if q.contains("BF16") || q.contains("F16") || q.contains("FP16") {
        Some(16.0)
    } else if q.contains("F32") || q.contains("FP32") {
        Some(32.0)
    } else {
        None
    }
}

/// Weight bytes. A known file size wins; otherwise parameters times bits, plus
/// a little overhead. KV cache is not included.
pub fn weight_bytes(
    file_size: Option<u64>,
    params: Option<u64>,
    quant: Option<&str>,
) -> Option<u64> {
    if let Some(n) = file_size.filter(|n| *n > 0) {
        return Some(n);
    }
    let params = params?;
    let bits = quant.and_then(quant_bits).unwrap_or(16.0);
    Some(((params as f64) * bits / 8.0 * 1.05).round() as u64)
}

pub fn preferred_quant(files: &[GgufFile]) -> Option<&str> {
    const ORDER: &[&str] = &[
        "Q4_K_M", "Q5_K_M", "Q4_K_S", "Q6_K", "Q8_0", "Q4_0", "Q3_K_M",
    ];
    for q in ORDER {
        if let Some(f) = files.iter().find(|f| f.quant.eq_ignore_ascii_case(q)) {
            return Some(f.quant.as_str());
        }
    }
    files.first().map(|f| f.quant.as_str())
}

async fn cached_text(
    db: &Mutex<Connection>,
    hub_fetch: impl std::future::Future<Output = AppResult<String>>,
    key: &str,
    ttl: i64,
) -> AppResult<(String, bool)> {
    let cached = cache_get(&db.lock().unwrap(), key)?;
    if let Some(entry) = &cached
        && is_fresh(&entry.fetched_at, ttl)
    {
        return Ok((entry.body.clone(), true));
    }
    match hub_fetch.await {
        Ok(body) => {
            cache_put(&db.lock().unwrap(), key, &body)?;
            Ok((body, false))
        }
        Err(err) => {
            let (body, from_cache) =
                prefer_fresh(Err(err.to_string()), cached).map_err(AppError::Other)?;
            Ok((body, from_cache))
        }
    }
}

pub async fn search_hub(
    db: &Mutex<Connection>,
    hub: &Hub,
    query: &str,
) -> AppResult<(Vec<huggingface::HubSummary>, bool)> {
    let key = format!("search:{}", query.trim().to_ascii_lowercase());
    let (body, cached) = cached_text(db, hub.search(query), &key, SEARCH_TTL).await?;
    let rows = huggingface::parse_search(&body).map_err(AppError::Other)?;
    Ok((rows, cached))
}

pub async fn load_hub_profile(
    db: &Mutex<Connection>,
    hub: &Hub,
    repo: &str,
    budget: Option<u64>,
    installed: bool,
) -> AppResult<ModelProfile> {
    let (model_body, model_cached) =
        cached_text(db, hub.model(repo), &format!("model:{repo}"), CARD_TTL).await?;
    let model = huggingface::parse_model(&model_body).map_err(AppError::Other)?;
    let readme =
        match cached_optional(db, hub.readme(repo), &format!("readme:{repo}"), CARD_TTL).await {
            Ok(text) => text.unwrap_or_default(),
            Err(_) => String::new(),
        };
    let config_body = cached_optional(
        db,
        hub.config_json(repo),
        &format!("config:{repo}"),
        CARD_TTL,
    )
    .await
    .ok()
    .flatten();
    let config = config_body
        .as_deref()
        .and_then(|b| huggingface::parse_config(b).ok());
    let tokenizer = cached_optional(
        db,
        hub.tokenizer_config(repo),
        &format!("tokenizer:{repo}"),
        CARD_TTL,
    )
    .await
    .ok()
    .flatten();
    let template = tokenizer.as_deref().and_then(chat_template_from_tokenizer);
    let mut profile = profile_from_hub(
        &model,
        &readme,
        config.as_ref(),
        template.as_deref(),
        budget,
        installed,
    );
    profile.cached = model_cached;
    Ok(profile)
}

async fn cached_optional(
    db: &Mutex<Connection>,
    fetch: impl std::future::Future<Output = AppResult<Option<String>>>,
    key: &str,
    ttl: i64,
) -> AppResult<Option<String>> {
    let cached = cache_get(&db.lock().unwrap(), key)?;
    if let Some(entry) = &cached
        && is_fresh(&entry.fetched_at, ttl)
    {
        return Ok(empty_as_none(&entry.body));
    }
    match fetch.await {
        Ok(Some(body)) => {
            cache_put(&db.lock().unwrap(), key, &body)?;
            Ok(Some(body))
        }
        Ok(None) => {
            cache_put(&db.lock().unwrap(), key, "")?;
            Ok(None)
        }
        Err(err) => match cached {
            Some(entry) => Ok(empty_as_none(&entry.body)),
            None => Err(err),
        },
    }
}

fn empty_as_none(body: &str) -> Option<String> {
    if body.is_empty() {
        None
    } else {
        Some(body.to_string())
    }
}

fn chat_template_from_tokenizer(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    v.get("chat_template")
        .and_then(|t| t.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

struct SummaryFacts<'a> {
    name: &'a str,
    architecture: Option<&'a str>,
    params: Option<u64>,
    parameter_label: Option<&'a str>,
    context: Option<u64>,
    quant: Option<&'a str>,
    license: Option<&'a str>,
    tool: &'a str,
    fit: Option<VramFit>,
    bytes: Option<u64>,
    budget: Option<u64>,
}

fn plain_summary(facts: SummaryFacts<'_>) -> String {
    let mut parts = Vec::new();
    let size = facts
        .parameter_label
        .map(str::to_string)
        .or_else(|| facts.params.map(format_params));
    let arch = facts.architecture.unwrap_or("transformer");
    match size {
        Some(size) => parts.push(format!("{} is a {size} {arch} model.", facts.name)),
        None => parts.push(format!("{} is a {arch} model.", facts.name)),
    }
    parts.push(quantization_note(facts.quant));
    match facts.context {
        Some(n) => parts.push(format!(
            "Its context window is {} tokens.",
            format_grouped(n)
        )),
        None => parts.push("The context window was not listed.".into()),
    }
    parts.push(fit_note(facts.fit, facts.bytes, facts.budget));
    parts.push(tool_note(facts.tool));
    match facts.license {
        Some(l) => parts.push(format!("License: {l}.")),
        None => parts.push("No license was listed on the source card.".into()),
    }
    parts.join(" ")
}

fn quantization_note(quant: Option<&str>) -> String {
    match quant {
        None => "No quantization was listed. The weights may be full precision, or the source did not say.".into(),
        Some(q) => match quant_bits(q) {
            Some(bits) => format!(
                "{q} stores each weight in about {bits:.1} bits instead of 16, so the model is smaller and usually a little less exact."
            ),
            None => format!(
                "{q} is a quantized build: fewer bits per weight, less memory, and a small loss of exactness."
            ),
        },
    }
}

fn tool_note(tool: &str) -> String {
    match tool {
        "native" => "It advertises native tool calling, so the harness can send tool schemas and read structured tool calls.".into(),
        "prompt" => "It does not advertise native tool calling. OpenHarness can still describe tools in the prompt and read tool-call blocks from the reply.".into(),
        _ => "Tool calling was not declared. OpenHarness tries the native API first, then switches this model to the prompt format if the server refuses.".into(),
    }
}

fn fit_note(fit: Option<VramFit>, bytes: Option<u64>, budget: Option<u64>) -> String {
    let size = bytes
        .map(format_bytes)
        .unwrap_or_else(|| "an unknown size".into());
    match (fit, budget) {
        (Some(VramFit::Fits), Some(b)) => format!(
            "Estimated weights are {size}, which fits in the {} budget on this machine.",
            format_bytes(b)
        ),
        (Some(VramFit::Tight), Some(b)) => format!(
            "Estimated weights are {size}, close to the {} budget. It may load, with little room left for a long context.",
            format_bytes(b)
        ),
        (Some(VramFit::Spill), Some(b)) => format!(
            "Estimated weights are {size}, larger than the {} budget, so layers may spill to CPU.",
            format_bytes(b)
        ),
        _ => format!("Estimated weights are {size}. Fit depends on the VRAM budget in Settings."),
    }
}

fn fit_word(fit: VramFit) -> String {
    match fit {
        VramFit::Fits => "Fits".into(),
        VramFit::Tight => "Tight".into(),
        VramFit::Spill => "May spill".into(),
    }
}

fn tool_label(tool: &str) -> String {
    match tool {
        "native" => "Native".into(),
        "prompt" => "Prompt".into(),
        _ => "Not declared".into(),
    }
}

fn display_opt(v: Option<&str>) -> String {
    v.map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("—")
        .to_string()
}

fn hub_blurb(pipeline: Option<&str>, license: Option<&str>) -> String {
    let mut parts = Vec::new();
    if let Some(p) = pipeline {
        parts.push(p.replace('-', " "));
    }
    if let Some(l) = license {
        parts.push(l.to_string());
    }
    if parts.is_empty() {
        "Hugging Face model".into()
    } else {
        parts.join(" · ")
    }
}

pub fn format_bytes(n: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let n = n as f64;
    if n >= GB {
        format!("{:.1} GB", n / GB)
    } else if n >= MB {
        format!("{:.0} MB", n / MB)
    } else {
        format!("{n:.0} B")
    }
}

pub fn format_params(n: u64) -> String {
    if n >= 1_000_000_000 {
        let b = n as f64 / 1_000_000_000.0;
        if (b - b.round()).abs() < 0.05 {
            format!("{}B", b.round() as u64)
        } else {
            format!("{b:.1}B")
        }
    } else if n >= 1_000_000 {
        format!("{}M", (n as f64 / 1_000_000.0).round() as u64)
    } else {
        n.to_string()
    }
}

fn format_grouped(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out.chars().rev().collect()
}

fn excerpt(readme: &str) -> Option<String> {
    let body: String = readme
        .lines()
        .skip_while(|l| {
            l.trim() == "---" || l.starts_with("license:") || l.starts_with("base_model:")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let text = body.trim();
    if text.is_empty() {
        return None;
    }
    let clipped: String = text.chars().take(700).collect();
    Some(clipped)
}

pub fn installed_names_match(local_name: &str, pull_name: &str) -> bool {
    let local = local_name.trim();
    let pull = pull_name.trim();
    local.eq_ignore_ascii_case(pull)
        || pull
            .strip_prefix("hf.co/")
            .is_some_and(|rest| local.eq_ignore_ascii_case(rest) || local.contains(rest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn cache_roundtrip_and_stale_fallback() {
        let conn = db::open_in_memory().unwrap();
        cache_put(&conn, "model:Qwen/x", "{\"id\":\"Qwen/x\"}").unwrap();
        let hit = cache_get(&conn, "model:Qwen/x").unwrap().unwrap();
        assert!(hit.body.contains("Qwen/x"));
        assert!(is_fresh(&hit.fetched_at, 60));
        cache_put_at(&conn, "model:old", "stale-body", "2000-01-01T00:00:00Z").unwrap();
        let old = cache_get(&conn, "model:old").unwrap().unwrap();
        assert!(!is_fresh(&old.fetched_at, 60));
        let (body, from_cache) = prefer_fresh(Err("offline".into()), Some(old)).unwrap();
        assert!(from_cache);
        assert_eq!(body, "stale-body");
        let err = prefer_fresh(Err("offline".into()), None).unwrap_err();
        assert_eq!(err, "offline");
        let (fresh, from_cache) = prefer_fresh(Ok("live".into()), None).unwrap();
        assert!(!from_cache);
        assert_eq!(fresh, "live");
    }

    #[test]
    fn estimates_vram_with_the_phase3_fit_buckets() {
        let params = parse_parameter_count("7.6B").unwrap();
        assert_eq!(params, 7_600_000_000);
        let bytes = weight_bytes(None, Some(params), Some("Q4_K_M")).unwrap();
        let budget = 8 * 1024 * 1024 * 1024;
        assert_eq!(ollama::classify_fit(bytes, budget), VramFit::Fits);
        let spill = weight_bytes(None, Some(params), Some("F16")).unwrap();
        assert_eq!(ollama::classify_fit(spill, budget), VramFit::Spill);
        let show = ollama::parse_show(include_str!("../fixtures/ollama_show.json")).unwrap();
        let profile = profile_from_show("qwen2.5:7b", &show, Some(4_700_000_000), Some(budget));
        assert_eq!(profile.context_length, Some(32_768));
        assert_eq!(profile.quantization.as_deref(), Some("Q4_K_M"));
        assert_eq!(profile.tool_calling, "native");
        assert!(
            profile
                .chat_template
                .as_ref()
                .unwrap()
                .contains("<|im_start|>")
        );
        assert!(profile.summary.contains("qwen2.5:7b"));
        assert_eq!(profile.fit, Some(VramFit::Fits));
        assert!(profile.fit_note.contains("fits"));
    }

    #[test]
    fn hub_profile_cites_benchmarks_and_highlights_spec_differences() {
        let model = huggingface::parse_model(include_str!("../fixtures/hf_model.json")).unwrap();
        let config = huggingface::parse_config(include_str!("../fixtures/hf_config.json")).unwrap();
        let budget = 16 * 1024 * 1024 * 1024;
        let profile = profile_from_hub(
            &model,
            include_str!("../fixtures/hf_readme.md"),
            Some(&config),
            Some("{{ messages }}"),
            Some(budget),
            false,
        );
        assert_eq!(profile.architecture.as_deref(), Some("Qwen2ForCausalLM"));
        assert_eq!(profile.context_length, Some(32_768));
        assert_eq!(profile.license.as_deref(), Some("apache-2.0"));
        assert_eq!(profile.base_model.as_deref(), Some("Qwen/Qwen2.5-7B"));
        assert_eq!(profile.tool_calling, "native");
        assert_eq!(profile.chat_template.as_deref(), Some("{{ messages }}"));
        let mmlu = profile
            .benchmarks
            .iter()
            .find(|b| b.name == "MMLU")
            .unwrap();
        assert!(mmlu.source.contains("Model card README"));
        assert!(
            profile
                .pull_name
                .as_ref()
                .unwrap()
                .starts_with("hf.co/Qwen/")
        );
        assert!(explainers().iter().any(|e| e.id == "agent_loop"));

        let show = ollama::parse_show(include_str!("../fixtures/ollama_show.json")).unwrap();
        let local = profile_from_show("llama3.1:8b", &show, Some(4_000_000_000), Some(budget));
        let rows = spec_rows(&[profile, local]);
        let arch = rows.iter().find(|r| r.key == "architecture").unwrap();
        assert!(arch.differs, "{:?}", arch.values);
        let tools = rows.iter().find(|r| r.key == "tools").unwrap();
        assert!(!tools.differs, "{:?}", tools.values);
    }
}
