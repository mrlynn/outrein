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
    /// True when the model can read images. Null when nothing says either way.
    pub vision: Option<bool>,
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
pub struct QuantEstimate {
    pub quant: String,
    pub bytes: u64,
    pub fit: Option<VramFit>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GgufVariant {
    pub id: String,
    pub publisher: Option<String>,
    pub pull_name: String,
    pub quant: String,
    pub size_bytes: Option<u64>,
    pub fit: Option<VramFit>,
    pub files: Vec<GgufFile>,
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
    /// Whether the model can read images.
    pub vision: bool,
    pub vision_note: String,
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
    pub pullable: bool,
    pub pull_note: Option<String>,
    pub quant_estimates: Vec<QuantEstimate>,
    pub variants: Vec<GgufVariant>,
    pub variants_note: Option<String>,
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
    pub vision: Option<bool>,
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
            body: "Tool calling is how a model asks the harness to do something: read a file, run a command, fetch a page. Native tool calling sends a schema and gets structured calls back. Prompt tool calling writes the same schema into the system prompt and reads <tool_call> blocks out of the reply. Outrein can do either.".into(),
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

/// Hugging Face marks vision-language models with the `image-text-to-text`
/// pipeline. Older cards leave it out, so the name and tags count too.
pub fn hub_vision(pipeline: Option<&str>, tags: &[String], id: &str) -> bool {
    matches!(
        pipeline,
        Some("image-text-to-text" | "visual-question-answering" | "image-to-text")
    ) || tags
        .iter()
        .any(|t| t == "image-text-to-text" || t == "vision" || t == "multimodal")
        || crate::vision::name_suggests_vision(id)
}

pub fn vision_note(supported: bool, from_server: bool) -> String {
    match (supported, from_server) {
        (true, true) => "Reads images: the server lists vision among this model's capabilities. Paste or drop an image into a chat to use it, or run the Vision probes.".into(),
        (true, false) => "Probably reads images: its name or card marks it as a vision model. Run the Vision probes to check.".into(),
        (false, true) => "Text only: the server does not list vision for this model. Images sent to it are refused.".into(),
        (false, false) => "Text only, as far as its name and card say. If it can see, choose \"This model can see\" when you attach an image in a chat.".into(),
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
        vision: model.vision,
        purpose: None,
        updated_at: model.updated_at.clone(),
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
    let vision = crate::vision::resolve(
        crate::vision::VisionMode::Auto,
        Some(&show.capabilities),
        name,
    );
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
        fit_sentence: None,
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
        vision: vision.supported,
        vision_note: vision_note(
            vision.supported,
            vision.source == crate::vision::VisionSource::Server,
        ),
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
        pullable: true,
        pull_note: None,
        quant_estimates: Vec::new(),
        variants: Vec::new(),
        variants_note: None,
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
    let pullable = huggingface::repo_is_pullable(model);
    let quant = preferred_quant(&model.gguf).map(str::to_string);
    // GGUF repos rarely carry a config.json; the Hub reads these from the file itself.
    let meta = model.gguf_meta.as_ref();
    let params = model
        .parameter_count
        .or_else(|| config.and_then(|c| c.parameter_count))
        .or_else(|| meta.and_then(|m| m.parameters));
    let parameter_label = params.map(format_params);
    let file_size = model
        .gguf
        .iter()
        .find(|f| quant.as_deref() == Some(f.quant.as_str()))
        .and_then(|f| f.size);
    let stored = model.safetensors_bytes.filter(|n| *n > 0);
    let estimates = if pullable {
        Vec::new()
    } else {
        quant_estimates(params, stored, model.stored_bits, budget)
    };
    let q4 = estimates
        .iter()
        .find(|row| row.quant == "Q4_K_M")
        .map(|row| row.bytes);
    let bytes = if pullable {
        weight_bytes(file_size, params, quant.as_deref())
    } else {
        q4.or(stored)
    };
    let fit = bytes.and_then(|b| budget.map(|budget| ollama::classify_fit(b, budget)));
    let honesty = if pullable {
        None
    } else {
        weight_honesty(params, stored, &estimates, budget)
    };
    let context = config
        .and_then(|c| c.max_position_embeddings)
        .or_else(|| meta.and_then(|m| m.context_length));
    let architecture = config
        .and_then(|c| c.architectures.first().cloned())
        .or_else(|| config.and_then(|c| c.model_type.clone()))
        .or_else(|| meta.and_then(|m| m.architecture.clone()));
    let tool = if meta.is_some_and(|m| m.takes_tools())
        || model.tags.iter().any(|t| {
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
        .or_else(|| config.and_then(|c| c.chat_template.clone()))
        .or_else(|| meta.and_then(|m| m.chat_template.clone()));
    let summary = plain_summary(SummaryFacts {
        name: &model.id,
        architecture: architecture.as_deref(),
        params,
        parameter_label: parameter_label.as_deref(),
        context,
        quant: quant.as_deref(),
        license: model.license.as_deref(),
        tool,
        fit,
        bytes,
        budget,
        fit_sentence: honesty.as_deref(),
    });
    let pull_name = if pullable {
        Some(match quant.as_deref() {
            Some(q) => format!("hf.co/{}:{q}", model.id),
            None => format!("hf.co/{}", model.id),
        })
    } else {
        None
    };
    ModelProfile {
        id: format!("hf:{}", model.id),
        source: "huggingface".into(),
        name: model.id.clone(),
        publisher: model.author.clone(),
        family: config.and_then(|c| c.model_type.clone()),
        architecture,
        parameter_count: params,
        parameter_label,
        context_length: context,
        quantization_note: quantization_note(quant.as_deref()),
        quantization: quant,
        license: model.license.clone(),
        chat_template,
        tool_calling_note: tool_note(tool),
        tool_calling: tool.into(),
        vision: hub_vision(model.pipeline.as_deref(), &model.tags, &model.id),
        vision_note: vision_note(
            hub_vision(model.pipeline.as_deref(), &model.tags, &model.id),
            model.pipeline.is_some(),
        ),
        fit_note: honesty
            .clone()
            .unwrap_or_else(|| fit_note(fit, bytes, budget)),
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
        pullable,
        pull_note: pull_block_note(model),
        quant_estimates: estimates,
        variants: Vec::new(),
        variants_note: None,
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

/// A vision model's image encoder, published beside its weights.
fn is_projector(filename: &str) -> bool {
    filename
        .rsplit('/')
        .next()
        .is_some_and(|n| n.to_ascii_lowercase().starts_with("mmproj"))
}

/// A draft model that speeds up the main one (`MTP/mtp-….gguf`) and can't chat
/// alone. Same rule as `isDraft` in engineGguf.ts.
fn is_draft(filename: &str) -> bool {
    let path = filename.to_ascii_lowercase();
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", &path));
    dir.split('/').any(|d| d == "mtp")
        || ["mtp-", "dspark-", "dflash-"]
            .iter()
            .any(|p| name.starts_with(p))
        || name.contains("-draft")
}

/// The model itself, not a file that goes with it.
fn is_weights(file: &GgufFile) -> bool {
    !is_projector(&file.filename) && !is_draft(&file.filename)
}

pub fn preferred_quant(files: &[GgufFile]) -> Option<&str> {
    const ORDER: &[&str] = &[
        "Q4_K_M",
        "UD-Q4_K_XL",
        "Q5_K_M",
        "Q4_K_S",
        "Q6_K",
        "Q8_0",
        "Q4_0",
        "Q3_K_M",
    ];
    let weights = || files.iter().filter(|f| is_weights(f));
    for q in ORDER {
        if let Some(f) = weights().find(|f| f.quant.eq_ignore_ascii_case(q)) {
            return Some(f.quant.as_str());
        }
    }
    weights().next().map(|f| f.quant.as_str())
}

const ESTIMATE_QUANTS: &[&str] = &["Q2_K", "Q3_K_M", "Q4_K_M", "Q5_K_M", "Q6_K", "Q8_0"];

const VARIANT_LIMIT: usize = 3;

pub fn quant_estimates(
    params: Option<u64>,
    stored_bytes: Option<u64>,
    stored_bits: f64,
    budget: Option<u64>,
) -> Vec<QuantEstimate> {
    ESTIMATE_QUANTS
        .iter()
        .filter_map(|quant| {
            let bytes = estimate_quant_bytes(params, stored_bytes, stored_bits, quant)?;
            let fit = budget.map(|b| ollama::classify_fit(bytes, b));
            Some(QuantEstimate {
                quant: (*quant).to_string(),
                bytes,
                fit,
            })
        })
        .collect()
}

pub fn estimate_quant_bytes(
    params: Option<u64>,
    stored_bytes: Option<u64>,
    stored_bits: f64,
    quant: &str,
) -> Option<u64> {
    if params.is_some_and(|n| n > 0) {
        return weight_bytes(None, params, Some(quant));
    }
    let stored = stored_bytes.filter(|n| *n > 0)?;
    let bits = quant_bits(quant)?;
    let from = if stored_bits.is_finite() && stored_bits > 0.0 {
        stored_bits
    } else {
        16.0
    };
    Some(((stored as f64) * (bits / from)).round() as u64)
}

fn weight_honesty(
    params: Option<u64>,
    stored: Option<u64>,
    estimates: &[QuantEstimate],
    budget: Option<u64>,
) -> Option<String> {
    if estimates.is_empty() {
        return None;
    }
    let original = if let Some(n) = stored.filter(|n| *n > 0) {
        format!("The original weights are about {}.", format_bytes(n))
    } else if let Some(n) = params {
        format!("This model is about {} parameters.", format_params(n))
    } else {
        "The weight size was estimated from the card.".into()
    };
    let smallest = estimates.iter().min_by_key(|row| row.bytes)?;
    if let Some(b) = budget.filter(|b| *b > 0)
        && estimates.iter().all(|row| row.bytes >= b)
    {
        return Some(format!(
            "{original} Even {} ({}) is larger than the {} budget on this machine, so it will not fit in VRAM at any common quantization.",
            smallest.quant,
            format_bytes(smallest.bytes),
            format_bytes(b),
        ));
    }
    let q4 = estimates
        .iter()
        .find(|row| row.quant == "Q4_K_M")
        .unwrap_or(smallest);
    let fit_clause = match (q4.fit, budget) {
        (Some(VramFit::Fits), Some(b)) => format!("which fits in the {} budget", format_bytes(b)),
        (Some(VramFit::Tight), Some(b)) => {
            format!("which is close to the {} budget", format_bytes(b))
        }
        (Some(VramFit::Spill), Some(b)) => {
            format!("which is larger than the {} budget", format_bytes(b))
        }
        _ => "and fit depends on the VRAM budget in Settings".into(),
    };
    Some(format!(
        "{original} A {} build is about {}, {fit_clause}.",
        q4.quant,
        format_bytes(q4.bytes),
    ))
}

fn pull_block_note(model: &HubModel) -> Option<String> {
    if huggingface::repo_is_pullable(model) {
        return None;
    }
    let tagged = model.tags.iter().any(|tag| {
        let tag = tag.to_ascii_lowercase();
        tag == "gguf" || tag.starts_with("gguf-")
    });
    if model.siblings.is_empty() {
        if tagged {
            Some(
                "This repo is tagged as GGUF, but the file list did not load. Open it again when Hugging Face is reachable."
                    .into(),
            )
        } else {
            Some(
                "The file list did not load, so Outrein cannot tell whether Ollama can install this repo. Open it again when Hugging Face is reachable."
                    .into(),
            )
        }
    } else {
        Some("This repo has the original weights only. Ollama needs a GGUF version.".into())
    }
}

struct VariantSearch {
    variants: Vec<GgufVariant>,
    note: Option<String>,
}

fn summary_is_gguf(row: &huggingface::HubSummary) -> bool {
    row.tags.iter().any(|tag| tag.eq_ignore_ascii_case("gguf"))
        || row.id.to_ascii_lowercase().contains("gguf")
}

fn variant_from(model: &HubModel, budget: Option<u64>) -> Option<GgufVariant> {
    let file = choose_gguf_file(&model.gguf, budget)?;
    let fit = file
        .size
        .and_then(|size| budget.map(|b| ollama::classify_fit(size, b)));
    let quant = file.quant.clone();
    Some(GgufVariant {
        pull_name: format!("hf.co/{}:{quant}", model.id),
        id: model.id.clone(),
        publisher: model.author.clone(),
        quant,
        size_bytes: file.size,
        fit,
        files: model.gguf.clone(),
    })
}

fn choose_gguf_file(files: &[GgufFile], budget: Option<u64>) -> Option<&GgufFile> {
    let files: Vec<&GgufFile> = files.iter().filter(|f| is_weights(f)).collect();
    if files.is_empty() {
        return None;
    }
    let fitting: Vec<&GgufFile> = files
        .iter()
        .copied()
        .filter(|file| match (file.size, budget) {
            (Some(size), Some(b)) => ollama::classify_fit(size, b) != VramFit::Spill,
            _ => false,
        })
        .collect();
    if !fitting.is_empty() {
        return preferred_file(&fitting);
    }
    if budget.is_some() && files.iter().any(|file| file.size.is_some()) {
        return files
            .into_iter()
            .min_by_key(|file| file.size.unwrap_or(u64::MAX));
    }
    preferred_file(&files)
}

fn preferred_file<'a>(files: &[&'a GgufFile]) -> Option<&'a GgufFile> {
    const ORDER: &[&str] = &[
        "Q4_K_M",
        "UD-Q4_K_XL",
        "Q5_K_M",
        "Q4_K_S",
        "Q6_K",
        "Q8_0",
        "Q4_0",
        "Q3_K_M",
        "Q2_K",
    ];
    for quant in ORDER {
        if let Some(file) = files
            .iter()
            .find(|file| file.quant.eq_ignore_ascii_case(quant))
        {
            return Some(*file);
        }
    }
    files.first().copied()
}

async fn discover_variants(
    db: &Mutex<Connection>,
    hub: &Hub,
    repo: &str,
    budget: Option<u64>,
) -> AppResult<VariantSearch> {
    let offline =
        "GGUF versions could not be loaded. Open this card again when Hugging Face is reachable.";
    let relation = cached_text(
        db,
        hub.quantized_relatives(repo),
        &format!("gguf-rel:{repo}"),
        SEARCH_TTL,
    )
    .await;
    let mut rows = match &relation {
        Ok((body, _)) => huggingface::parse_search(body).unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    rows.retain(|row| row.id != repo && summary_is_gguf(row));
    if rows.is_empty() {
        let name = repo.rsplit('/').next().unwrap_or(repo);
        match search_hub(db, hub, &format!("{name} GGUF")).await {
            Ok((found, _)) => {
                rows = found;
                rows.retain(|row| row.id != repo && summary_is_gguf(row));
            }
            Err(_) => {
                return Ok(VariantSearch {
                    variants: Vec::new(),
                    note: Some(offline.into()),
                });
            }
        }
    }
    rows.truncate(VARIANT_LIMIT + 2);
    let mut variants = Vec::new();
    let mut failed = 0u32;
    for row in rows {
        if variants.len() >= VARIANT_LIMIT {
            break;
        }
        match cached_text(
            db,
            hub.model(&row.id),
            &format!("model:{}", row.id),
            CARD_TTL,
        )
        .await
        {
            Ok((body, _)) => match huggingface::parse_model(&body) {
                Ok(model) => {
                    if let Some(variant) = variant_from(&model, budget) {
                        variants.push(variant);
                    }
                }
                Err(_) => failed += 1,
            },
            Err(_) => failed += 1,
        }
    }
    let note = if variants.is_empty() && failed > 0 {
        Some(offline.into())
    } else if variants.is_empty() {
        Some("No GGUF version of this model showed up on Hugging Face.".into())
    } else {
        None
    };
    Ok(VariantSearch { variants, note })
}

pub(crate) async fn cached_text(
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
    let mut model = huggingface::parse_model(&model_body).map_err(AppError::Other)?;
    let mut model_cached = model_cached;
    // Cards saved before file sizes were asked for list GGUF files without them.
    if model_cached
        && !model.gguf.is_empty()
        && model.gguf.iter().all(|f| f.size.is_none())
        && let Ok((body, cached)) =
            cached_text(db, hub.model(repo), &format!("model:{repo}"), 0).await
        && let Ok(fresh) = huggingface::parse_model(&body)
    {
        model = fresh;
        model_cached = cached;
    }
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
    if !profile.pullable {
        match discover_variants(db, hub, repo, budget).await {
            Ok(found) => {
                profile.variants = found.variants;
                profile.variants_note = found.note;
            }
            Err(_) => {
                profile.variants_note = Some(
                    "GGUF versions could not be loaded. Open this card again when Hugging Face is reachable."
                        .into(),
                );
            }
        }
    }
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
    fit_sentence: Option<&'a str>,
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
    parts.push(
        facts
            .fit_sentence
            .map(str::to_string)
            .unwrap_or_else(|| fit_note(facts.fit, facts.bytes, facts.budget)),
    );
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
        "prompt" => "It does not advertise native tool calling. Outrein can still describe tools in the prompt and read tool-call blocks from the reply.".into(),
        _ => "Tool calling was not declared. Outrein tries the native API first, then switches this model to the prompt format if the server refuses.".into(),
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
async fn spawn_hub(handler: impl Fn(&str) -> (u16, String) + Send + Sync + 'static) -> String {
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handler = Arc::new(handler);
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let handler = handler.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 1024];
                loop {
                    let Ok(n) = sock.read(&mut tmp).await else {
                        return;
                    };
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 32_768 {
                        break;
                    }
                }
                let req = String::from_utf8_lossy(&buf);
                let path = req
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("");
                let (status, body) = handler(path);
                let reason = match status {
                    200 => "OK",
                    404 => "Not Found",
                    _ => "Error",
                };
                let resp = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });
    format!("http://{addr}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn draft_models_are_never_the_version_offered() {
        let file = |name: &str, gb: u64, quant: &str| GgufFile {
            filename: name.into(),
            size: Some(gb * 1_000_000_000),
            quant: quant.into(),
        };
        let files = [
            file("MTP/dflash-m-Q4_K_M.gguf", 1, "Q4_K_M"),
            file("MTP/mtp-m-Q8_0.gguf", 2, "Q8_0"),
            file("m-UD-Q4_K_XL.gguf", 12, "UD-Q4_K_XL"),
        ];
        assert_eq!(preferred_quant(&files), Some("UD-Q4_K_XL"));
        let chosen = choose_gguf_file(&files, Some(32_000_000_000)).unwrap();
        assert_eq!(chosen.filename, "m-UD-Q4_K_XL.gguf");
        assert!(choose_gguf_file(&files[..2], Some(32_000_000_000)).is_none());
    }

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
        assert!(profile.pull_name.is_none());
        assert!(!profile.pullable);
        assert!(
            profile
                .pull_note
                .as_deref()
                .is_some_and(|note| note.contains("original weights"))
        );
        assert!(!profile.fit_note.contains("unknown size"));
        assert!(!profile.summary.contains("unknown size"));
        assert!(explainers().iter().any(|e| e.id == "agent_loop"));

        let show = ollama::parse_show(include_str!("../fixtures/ollama_show.json")).unwrap();
        let local = profile_from_show("llama3.1:8b", &show, Some(4_000_000_000), Some(budget));
        let rows = spec_rows(&[profile, local]);
        let arch = rows.iter().find(|r| r.key == "architecture").unwrap();
        assert!(arch.differs, "{:?}", arch.values);
        let tools = rows.iter().find(|r| r.key == "tools").unwrap();
        assert!(!tools.differs, "{:?}", tools.values);
    }

    #[test]
    fn gguf_detection_size_estimates_and_a_plain_block() {
        let safe = huggingface::parse_model(include_str!("../fixtures/hf_deepseek.json")).unwrap();
        assert!(!huggingface::repo_is_pullable(&safe));
        assert_eq!(safe.parameter_count, Some(685_000_000_000));
        assert_eq!(safe.safetensors_bytes, Some(1_370_000_000_000));
        assert_eq!(safe.stored_bits, 16.0);
        assert!(safe.gguf.is_empty());

        let gguf = huggingface::parse_model(include_str!("../fixtures/hf_gguf_repo.json")).unwrap();
        assert!(huggingface::repo_is_pullable(&gguf));
        assert_eq!(gguf.gguf.len(), 2);
        assert!(gguf.gguf.iter().any(|file| file.quant == "Q2_K"));

        let budget = 24 * 1024 * 1024 * 1024;
        let profile = profile_from_hub(&safe, "", None, None, Some(budget), false);
        assert!(!profile.pullable);
        assert!(profile.pull_name.is_none());
        assert_eq!(profile.parameter_count, Some(685_000_000_000));
        assert_eq!(profile.parameter_label.as_deref(), Some("685B"));
        assert!(profile.fit_note.contains("will not fit"));
        assert!(profile.fit_note.contains("Q2_K"));
        assert!(!profile.fit_note.contains("unknown size"));
        let q2 = profile
            .quant_estimates
            .iter()
            .find(|row| row.quant == "Q2_K")
            .unwrap();
        assert_eq!(q2.bytes, 242_746_875_000);
        assert_eq!(q2.fit, Some(VramFit::Spill));
        assert!(
            profile
                .quant_estimates
                .iter()
                .all(|row| row.fit == Some(VramFit::Spill))
        );

        let summed = estimate_quant_bytes(None, Some(16_000_000_000), 16.0, "Q4_K_M").unwrap();
        assert_eq!(summed, 4_500_000_000);
        let from_params = estimate_quant_bytes(Some(7_000_000_000), None, 16.0, "Q4_K_M").unwrap();
        assert_eq!(from_params, 4_134_375_000);

        let config =
            huggingface::parse_config(include_str!("../fixtures/hf_config_params.json")).unwrap();
        assert_eq!(config.parameter_count, Some(7_000_000_000));
        let bare = huggingface::parse_model(
            r#"{"id":"org/Counted","siblings":[{"rfilename":"model.safetensors"}],"tags":["safetensors"]}"#,
        )
        .unwrap();
        let counted = profile_from_hub(&bare, "", Some(&config), None, Some(budget), false);
        assert_eq!(counted.parameter_count, Some(7_000_000_000));
        assert!(counted.fit_note.contains("7B"));
        assert!(!counted.pullable);
        assert!(
            counted
                .pull_note
                .as_deref()
                .unwrap()
                .contains("original weights")
        );

        let missing =
            huggingface::parse_model(r#"{"id":"org/Mystery","tags":["text-generation"]}"#).unwrap();
        let missing_profile = profile_from_hub(&missing, "", None, None, Some(budget), false);
        assert!(
            missing_profile
                .pull_note
                .as_deref()
                .unwrap()
                .contains("file list did not load")
        );
        assert!(missing_profile.fit_note.contains("unknown size"));
        assert!(missing_profile.quant_estimates.is_empty());

        let tagged = huggingface::parse_model(r#"{"id":"org/Maybe","tags":["gguf"]}"#).unwrap();
        let tagged_profile = profile_from_hub(&tagged, "", None, None, Some(budget), false);
        assert!(!tagged_profile.pullable);
        assert!(tagged_profile.pull_name.is_none());
        assert!(
            tagged_profile
                .pull_note
                .as_deref()
                .unwrap()
                .contains("tagged as GGUF")
        );

        let own = profile_from_hub(&gguf, "", None, None, Some(budget), false);
        assert!(own.pullable);
        assert_eq!(
            own.pull_name.as_deref(),
            Some("hf.co/bartowski/DeepSeek-V3.2-GGUF:Q4_K_M")
        );
        assert!(own.pull_note.is_none());
    }

    #[tokio::test]
    async fn variant_discovery_reads_quantized_relatives_from_a_fake_server() {
        let base = super::spawn_hub(|path| {
            if path.contains("filter=gguf") {
                return (
                    200,
                    include_str!("../fixtures/hf_variant_search.json").to_string(),
                );
            }
            if path.contains("bartowski/") {
                return (
                    200,
                    include_str!("../fixtures/hf_gguf_repo.json").to_string(),
                );
            }
            if path.contains("unsloth/") {
                return (
                    200,
                    include_str!("../fixtures/hf_gguf_unsloth.json").to_string(),
                );
            }
            if path.contains("/api/models/deepseek-ai/") {
                return (
                    200,
                    include_str!("../fixtures/hf_deepseek.json").to_string(),
                );
            }
            (404, String::new())
        })
        .await;
        let hub = huggingface::Hub::with_base(base).unwrap();
        let db = Mutex::new(db::open_in_memory().unwrap());
        let budget = 24 * 1024 * 1024 * 1024;
        let profile = load_hub_profile(&db, &hub, "deepseek-ai/DeepSeek-V3.2", Some(budget), false)
            .await
            .unwrap();
        assert!(!profile.pullable);
        assert!(profile.pull_name.is_none());
        assert_eq!(profile.variants.len(), 2);
        assert_eq!(profile.variants[0].publisher.as_deref(), Some("bartowski"));
        assert_eq!(profile.variants[0].quant, "Q2_K");
        assert_eq!(profile.variants[0].size_bytes, Some(228_000_000_000));
        assert_eq!(profile.variants[0].fit, Some(VramFit::Spill));
        assert!(
            profile.variants[0]
                .pull_name
                .ends_with("bartowski/DeepSeek-V3.2-GGUF:Q2_K")
        );
        assert!(profile.variants[0].files.len() >= 2);
        assert_eq!(profile.variants[1].publisher.as_deref(), Some("unsloth"));
        assert!(profile.variants_note.is_none());
        assert!(profile.fit_note.contains("will not fit"));
    }

    #[tokio::test]
    async fn variant_discovery_falls_back_to_a_name_search() {
        let base = super::spawn_hub(|path| {
            if path.contains("filter=gguf") {
                return (200, "[]".to_string());
            }
            if path.contains("search=") {
                return (
                    200,
                    serde_json::json!([{
                        "id": "Qwen/Qwen2.5-7B-Instruct-GGUF",
                        "author": "Qwen",
                        "tags": ["gguf", "base_model:quantized:Qwen/Qwen2.5-7B-Instruct"],
                        "downloads": 10
                    }])
                    .to_string(),
                );
            }
            if path.contains("Qwen2.5-7B-Instruct-GGUF") {
                return (
                    200,
                    include_str!("../fixtures/hf_gguf_small.json").to_string(),
                );
            }
            if path.contains("/api/models/Qwen/") {
                return (200, include_str!("../fixtures/hf_model.json").to_string());
            }
            (404, String::new())
        })
        .await;
        let hub = huggingface::Hub::with_base(base).unwrap();
        let db = Mutex::new(db::open_in_memory().unwrap());
        let budget = 8 * 1024 * 1024 * 1024;
        let profile = load_hub_profile(&db, &hub, "Qwen/Qwen2.5-7B-Instruct", Some(budget), false)
            .await
            .unwrap();
        assert!(!profile.pullable);
        assert_eq!(profile.variants.len(), 1);
        assert_eq!(profile.variants[0].quant, "Q4_K_M");
        assert_eq!(profile.variants[0].fit, Some(VramFit::Fits));
        assert_eq!(
            profile.variants[0].pull_name,
            "hf.co/Qwen/Qwen2.5-7B-Instruct-GGUF:Q4_K_M"
        );
        assert!(profile.fit_note.contains("fits"));
    }

    #[tokio::test]
    async fn missing_variant_metadata_stays_calm_when_the_hub_errors() {
        let base = super::spawn_hub(|path| {
            if path.contains("filter=") || path.contains("search=") {
                return (500, r#"{"error":"unavailable"}"#.to_string());
            }
            if path.contains("/api/models/deepseek-ai/") {
                return (
                    200,
                    include_str!("../fixtures/hf_deepseek.json").to_string(),
                );
            }
            (404, String::new())
        })
        .await;
        let hub = huggingface::Hub::with_base(base).unwrap();
        let db = Mutex::new(db::open_in_memory().unwrap());
        let profile = load_hub_profile(&db, &hub, "deepseek-ai/DeepSeek-V3.2", None, false)
            .await
            .unwrap();
        assert!(!profile.pullable);
        assert!(profile.variants.is_empty());
        assert!(
            profile
                .variants_note
                .as_deref()
                .unwrap()
                .contains("could not be loaded")
        );
        assert!(profile.fit_note.contains("685B") || profile.fit_note.contains("original weights"));
        assert!(!profile.fit_note.contains("unknown size"));
    }
}
