//! Hugging Face Hub client and parsers.
//!
//! Tests use the JSON fixtures under `src-tauri/fixtures` and never open a socket.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, AppResult};

const HUB: &str = "https://huggingface.co";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubSummary {
    pub id: String,
    pub author: Option<String>,
    pub downloads: Option<u64>,
    pub likes: Option<u64>,
    pub pipeline: Option<String>,
    pub library: Option<String>,
    pub tags: Vec<String>,
    pub license: Option<String>,
    pub base_model: Option<String>,
    /// When the repo was created, as the Hub writes it (RFC 3339).
    pub created_at: Option<String>,
    pub trending_score: Option<f64>,
    /// What the Hub read from the GGUF header, for GGUF repos.
    pub gguf: Option<GgufMeta>,
}

/// The facts the Hub reads out of a repo's GGUF header.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GgufMeta {
    /// Parameters, not bytes.
    pub parameters: Option<u64>,
    pub architecture: Option<String>,
    pub context_length: Option<u64>,
    pub chat_template: Option<String>,
}

impl GgufMeta {
    /// True when the chat template has a slot for tools.
    pub fn takes_tools(&self) -> bool {
        self.chat_template
            .as_deref()
            .is_some_and(|t| t.contains("tools"))
    }

    /// True when the chat template marks out a thinking section.
    pub fn thinks(&self) -> bool {
        self.chat_template
            .as_deref()
            .is_some_and(|t| t.contains("<think>") || t.contains("enable_thinking"))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GgufFile {
    pub filename: String,
    pub size: Option<u64>,
    pub quant: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubModel {
    pub id: String,
    pub author: Option<String>,
    pub downloads: Option<u64>,
    pub likes: Option<u64>,
    pub pipeline: Option<String>,
    pub library: Option<String>,
    pub tags: Vec<String>,
    pub license: Option<String>,
    pub base_model: Option<String>,
    pub gguf: Vec<GgufFile>,
    pub gguf_meta: Option<GgufMeta>,
    pub siblings: Vec<String>,
    /// From `safetensors.total`, when the model payload includes it.
    pub parameter_count: Option<u64>,
    /// Sum of `.safetensors` sibling sizes.
    pub safetensors_bytes: Option<u64>,
    /// Bits per weight in the stored files. 16 for BF16/F16, 32 for F32.
    pub stored_bits: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelConfig {
    pub architectures: Vec<String>,
    pub model_type: Option<String>,
    pub hidden_size: Option<u64>,
    pub num_hidden_layers: Option<u64>,
    pub num_attention_heads: Option<u64>,
    pub num_key_value_heads: Option<u64>,
    pub max_position_embeddings: Option<u64>,
    pub vocab_size: Option<u64>,
    pub torch_dtype: Option<String>,
    pub chat_template: Option<String>,
    pub parameter_count: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkClaim {
    pub name: String,
    pub score: String,
    /// Where the number came from. Always the model card, never a private eval.
    pub source: String,
    pub excerpt: String,
}

pub struct Hub {
    http: reqwest::Client,
    base: String,
}

impl Hub {
    pub fn new() -> AppResult<Self> {
        Self::with_base(HUB)
    }

    pub(crate) fn with_base(base: impl Into<String>) -> AppResult<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(8))
            .user_agent(concat!("Outrein/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| {
                AppError::Other(format!("could not build the Hugging Face client: {e}"))
            })?;
        Ok(Self {
            http,
            base: base.into().trim_end_matches('/').to_string(),
        })
    }

    /// GGUF repos for the model hub, with what the Hub read from their headers.
    /// `sort` is the Hub's own key: `trendingScore`, `downloads`, `likes` or `createdAt`.
    pub async fn gguf_repos(&self, query: &str, sort: &str) -> AppResult<String> {
        let mut url = format!(
            "{}/api/models?filter=gguf&limit=100&sort={}&direction=-1",
            self.base,
            encode_query(sort)
        );
        for field in [
            "author",
            "createdAt",
            "downloads",
            "gguf",
            "library_name",
            "likes",
            "pipeline_tag",
            "tags",
            "trendingScore",
        ] {
            url.push_str("&expand=");
            url.push_str(field);
        }
        let query = query.trim();
        if !query.is_empty() {
            url.push_str("&search=");
            url.push_str(&encode_query(query));
        }
        self.get_text(&url).await
    }

    pub async fn search(&self, query: &str) -> AppResult<String> {
        let mut url = format!(
            "{}/api/models?limit=24&sort=downloads&direction=-1",
            self.base
        );
        let query = query.trim();
        if query.is_empty() {
            url.push_str("&pipeline_tag=text-generation");
        } else {
            url.push_str("&search=");
            url.push_str(&encode_query(query));
        }
        self.get_text(&url).await
    }

    /// Newest repos from one publisher, such as `Qwen`.
    pub async fn newest_by(&self, author: &str) -> AppResult<String> {
        if !valid_repo_id(&format!("{author}/x")) {
            return Err(AppError::Other(format!(
                "`{author}` is not a Hugging Face user or org"
            )));
        }
        let url = format!(
            "{}/api/models?author={}&sort=createdAt&direction=-1&limit=12",
            self.base,
            encode_query(author)
        );
        self.get_text(&url).await
    }

    /// What the Hub ranks as trending for one pipeline, such as `text-generation`.
    pub async fn trending(&self, pipeline: &str) -> AppResult<String> {
        let url = format!(
            "{}/api/models?pipeline_tag={}&sort=trendingScore&direction=-1&limit=60",
            self.base,
            encode_query(pipeline)
        );
        self.get_text(&url).await
    }

    /// One repo's card. `blobs` makes the Hub list every file's size.
    pub async fn model(&self, id: &str) -> AppResult<String> {
        let id = check_repo_id(id)?;
        self.get_text(&format!("{}/api/models/{id}?blobs=true", self.base))
            .await
    }

    /// GGUF repos Hugging Face links with `base_model:quantized:<id>`.
    pub async fn quantized_relatives(&self, id: &str) -> AppResult<String> {
        let id = check_repo_id(id)?;
        let filter = encode_query(&format!("base_model:quantized:{id}"));
        let url = format!(
            "{}/api/models?limit=6&sort=downloads&direction=-1&filter=gguf&filter={filter}",
            self.base
        );
        self.get_text(&url).await
    }

    /// Every quantized version Hugging Face links with `base_model:quantized:<id>`,
    /// GGUF and MLX alike, most downloaded first.
    pub async fn quantized_versions(&self, id: &str) -> AppResult<String> {
        let id = check_repo_id(id)?;
        let filter = encode_query(&format!("base_model:quantized:{id}"));
        let url = format!(
            "{}/api/models?limit=40&sort=downloads&direction=-1&filter={filter}",
            self.base
        );
        self.get_text(&url).await
    }

    pub async fn readme(&self, id: &str) -> AppResult<Option<String>> {
        let id = check_repo_id(id)?;
        self.get_optional(&format!("{}/{id}/raw/main/README.md", self.base))
            .await
    }

    pub async fn config_json(&self, id: &str) -> AppResult<Option<String>> {
        let id = check_repo_id(id)?;
        self.get_optional(&format!("{}/{id}/resolve/main/config.json", self.base))
            .await
    }

    pub async fn tokenizer_config(&self, id: &str) -> AppResult<Option<String>> {
        let id = check_repo_id(id)?;
        self.get_optional(&format!(
            "{}/{id}/resolve/main/tokenizer_config.json",
            self.base
        ))
        .await
    }

    async fn get_text(&self, url: &str) -> AppResult<String> {
        let res = self.http.get(url).send().await.map_err(hub_err)?;
        let status = res.status();
        if !status.is_success() {
            let body = res.text().await.unwrap_or_default();
            return Err(AppError::Other(format!(
                "Hugging Face returned {status} for {url}: {}",
                clip(&body, 240)
            )));
        }
        res.text().await.map_err(hub_err)
    }

    async fn get_optional(&self, url: &str) -> AppResult<Option<String>> {
        let res = self.http.get(url).send().await.map_err(hub_err)?;
        let status = res.status();
        if status.as_u16() == 404 {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(AppError::Other(format!(
                "Hugging Face returned {status} for {url}"
            )));
        }
        Ok(Some(res.text().await.map_err(hub_err)?))
    }
}

fn hub_err(e: reqwest::Error) -> AppError {
    if e.is_timeout() {
        AppError::Other(
            "Hugging Face did not respond within 20s. Cards you have opened before still load from the cache."
                .into(),
        )
    } else if e.is_connect() {
        AppError::Other(
            "Could not reach Hugging Face. Check the network, or open a model that is already cached."
                .into(),
        )
    } else {
        AppError::Other(format!("Hugging Face request failed: {e}"))
    }
}

pub fn valid_repo_id(id: &str) -> bool {
    let mut parts = id.split('/');
    let Some(owner) = parts.next() else {
        return false;
    };
    let Some(name) = parts.next() else {
        return false;
    };
    parts.next().is_none()
        && !owner.is_empty()
        && !name.is_empty()
        && owner != "."
        && owner != ".."
        && name != "."
        && name != ".."
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'))
}

fn check_repo_id(id: &str) -> AppResult<&str> {
    let id = id.trim();
    if valid_repo_id(id) {
        Ok(id)
    } else {
        Err(AppError::Other(format!(
            "`{id}` is not a Hugging Face repo id like `org/name`"
        )))
    }
}

fn encode_query(q: &str) -> String {
    let mut out = String::new();
    for b in q.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'/' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn parse_search(body: &str) -> Result<Vec<HubSummary>, String> {
    let v: Value =
        serde_json::from_str(body).map_err(|e| format!("Hugging Face search was not JSON: {e}"))?;
    let rows = v
        .as_array()
        .or_else(|| v.get("models").and_then(Value::as_array))
        .ok_or_else(|| "Hugging Face search did not return a list of models".to_string())?;
    Ok(rows.iter().filter_map(summary_from).collect())
}

pub fn parse_model(body: &str) -> Result<HubModel, String> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| format!("Hugging Face model card was not JSON: {e}"))?;
    if let Some(err) = v.get("error").and_then(Value::as_str) {
        return Err(err.to_string());
    }
    let id = v
        .get("id")
        .or_else(|| v.get("modelId"))
        .and_then(Value::as_str)
        .filter(|s| valid_repo_id(s))
        .ok_or_else(|| "Hugging Face model card has no repo id".to_string())?
        .to_string();
    let tags = string_list(v.get("tags"));
    let siblings = v
        .get("siblings")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let gguf = gguf_files(&siblings);
    let sibling_names = siblings
        .iter()
        .filter_map(|s| {
            s.get("rfilename")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .collect();
    Ok(HubModel {
        author: v
            .get("author")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| id.split('/').next().map(str::to_string)),
        downloads: v.get("downloads").and_then(json_u64),
        likes: v.get("likes").and_then(json_u64),
        pipeline: v
            .get("pipeline_tag")
            .and_then(Value::as_str)
            .map(str::to_string),
        library: v
            .get("library_name")
            .and_then(Value::as_str)
            .map(str::to_string),
        license: license_of(&v, &tags),
        base_model: base_model_of(&v, &tags),
        tags,
        gguf,
        gguf_meta: gguf_meta_of(&v),
        parameter_count: parameter_count_of(&v),
        safetensors_bytes: safetensors_bytes_of(&siblings),
        stored_bits: stored_bits_of(&v),
        siblings: sibling_names,
        id,
    })
}

/// True when a sibling is a `.gguf` file. A `gguf` tag alone is not enough:
/// Ollama rejects a repo that does not actually contain GGUF weights.
pub fn repo_is_pullable(model: &HubModel) -> bool {
    model
        .siblings
        .iter()
        .any(|name| name.to_ascii_lowercase().ends_with(".gguf"))
        || model
            .gguf
            .iter()
            .any(|file| file.filename.to_ascii_lowercase().ends_with(".gguf"))
}

pub fn parse_config(body: &str) -> Result<ModelConfig, String> {
    let v: Value =
        serde_json::from_str(body).map_err(|e| format!("config.json was not JSON: {e}"))?;
    let architectures = v
        .get("architectures")
        .and_then(Value::as_array)
        .map(|xs| {
            xs.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    Ok(ModelConfig {
        architectures,
        model_type: v
            .get("model_type")
            .and_then(Value::as_str)
            .map(str::to_string),
        hidden_size: v.get("hidden_size").and_then(json_u64),
        num_hidden_layers: v.get("num_hidden_layers").and_then(json_u64),
        num_attention_heads: v.get("num_attention_heads").and_then(json_u64),
        num_key_value_heads: v.get("num_key_value_heads").and_then(json_u64),
        max_position_embeddings: v.get("max_position_embeddings").and_then(json_u64),
        vocab_size: v.get("vocab_size").and_then(json_u64),
        torch_dtype: v
            .get("torch_dtype")
            .and_then(Value::as_str)
            .map(str::to_string),
        chat_template: v
            .get("chat_template")
            .and_then(Value::as_str)
            .map(str::to_string)
            .filter(|s| !s.trim().is_empty()),
        parameter_count: named_param_count(Some(&v)),
    })
}

/// Pulls benchmark numbers out of a model-card README and cites that README.
pub fn parse_readme_benchmarks(markdown: &str, repo: &str) -> Vec<BenchmarkClaim> {
    let source = format!("Model card README ({repo})");
    let mut claims = Vec::new();
    let mut header: Vec<String> = Vec::new();
    for raw in markdown.lines() {
        let line = raw.trim();
        if line.starts_with('|') {
            let cells: Vec<String> = line
                .trim_matches('|')
                .split('|')
                .map(|c| c.trim().to_string())
                .collect();
            if cells
                .iter()
                .all(|c| c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')))
            {
                continue;
            }
            if header.is_empty() {
                header = cells;
                continue;
            }
            if let Some(claim) = claim_from_row(&header, &cells, &source, line) {
                push_claim(&mut claims, claim);
            }
            continue;
        }
        header.clear();
        if let Some(claim) = claim_from_prose(line, &source) {
            push_claim(&mut claims, claim);
        }
    }
    claims
}

const BENCHMARKS: &[&str] = &[
    "MMLU-Pro",
    "MMLU",
    "HumanEval",
    "GSM8K",
    "MATH",
    "GPQA",
    "BBH",
    "HellaSwag",
    "ARC-Challenge",
    "ARC",
    "IFEval",
    "MT-Bench",
    "LiveCodeBench",
    "AIME",
    "MBPP",
    "TruthfulQA",
    "Winogrande",
];

fn claim_from_row(
    header: &[String],
    cells: &[String],
    source: &str,
    excerpt: &str,
) -> Option<BenchmarkClaim> {
    if cells.len() < 2 {
        return None;
    }
    let name_idx = header
        .iter()
        .position(|h| {
            let h = h.to_ascii_lowercase();
            h.contains("benchmark") || h.contains("task") || h == "name" || h.contains("dataset")
        })
        .unwrap_or(0);
    let score_idx = header
        .iter()
        .position(|h| {
            let h = h.to_ascii_lowercase();
            h.contains("score") || h.contains("acc") || h == "%" || h.contains("result")
        })
        .unwrap_or(1);
    let name = cells.get(name_idx)?.trim();
    let score = cells.get(score_idx)?.trim();
    let name = canonical_benchmark(name)?;
    if !looks_like_score(score) {
        return None;
    }
    Some(BenchmarkClaim {
        name,
        score: score.to_string(),
        source: source.to_string(),
        excerpt: excerpt.to_string(),
    })
}

fn claim_from_prose(line: &str, source: &str) -> Option<BenchmarkClaim> {
    let cleaned = line
        .trim_start_matches(['-', '*', '•'])
        .trim()
        .trim_start_matches("**")
        .trim();
    let (name, rest) = cleaned.split_once(':')?;
    let name = name.trim().trim_matches('*').trim();
    let name = canonical_benchmark(name)?;
    let score = rest
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches('*')
        .trim_end_matches('.')
        .trim_end_matches(',');
    if !looks_like_score(score) {
        return None;
    }
    Some(BenchmarkClaim {
        name,
        score: score.to_string(),
        source: source.to_string(),
        excerpt: line.to_string(),
    })
}

fn canonical_benchmark(name: &str) -> Option<String> {
    let trimmed = name.trim().trim_matches('*').trim();
    if trimmed.is_empty() {
        return None;
    }
    BENCHMARKS
        .iter()
        .find_map(|b| trimmed.eq_ignore_ascii_case(b).then(|| (*b).to_string()))
}

fn looks_like_score(score: &str) -> bool {
    let s = score.trim().trim_end_matches('%');
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '-')
        && s.chars().any(|c| c.is_ascii_digit())
}

fn push_claim(out: &mut Vec<BenchmarkClaim>, claim: BenchmarkClaim) {
    if out.iter().any(|c| c.name == claim.name) {
        return;
    }
    out.push(claim);
}

pub fn gguf_files(siblings: &[Value]) -> Vec<GgufFile> {
    let mut files = Vec::new();
    for s in siblings {
        let Some(name) = s.get("rfilename").and_then(Value::as_str) else {
            continue;
        };
        if !name.to_ascii_lowercase().ends_with(".gguf") {
            continue;
        }
        let Some(quant) = quant_from_filename(name) else {
            continue;
        };
        files.push(GgufFile {
            filename: name.to_string(),
            size: s.get("size").and_then(json_u64),
            quant,
        });
    }
    files.sort_by(|a, b| a.quant.cmp(&b.quant));
    files
}

/// The quantization in a GGUF file name: `Q4_K_M` from `model-Q4_K_M.gguf`,
/// `UD-Q4_K_XL` from Unsloth's dynamic files, and the same for one shard of a
/// split model (`model-Q8_0-00001-of-00002.gguf`).
pub fn quant_from_filename(name: &str) -> Option<String> {
    let upper = name.rsplit('/').next().unwrap_or(name).to_ascii_uppercase();
    let stem = upper.strip_suffix(".GGUF").unwrap_or(&upper);
    let parts: Vec<&str> = stem.split(['-', '.']).collect();
    for (i, part) in parts.iter().enumerate().rev() {
        let Some(quant) = quant_token(part) else {
            continue;
        };
        return Some(if i > 0 && parts[i - 1] == "UD" {
            format!("UD-{quant}")
        } else {
            quant.to_string()
        });
    }
    None
}

/// The quant at the end of one dash-separated part: `Q4_K_M`, `IQ2_XXS`, `BF16`.
/// Names that join with underscores (`model_Q4_0`) work too.
fn quant_token(part: &str) -> Option<&str> {
    let starts = std::iter::once(0).chain(part.match_indices('_').map(|(i, _)| i + 1));
    starts.map(|at| &part[at..]).find(|t| is_quant(t))
}

fn is_quant(token: &str) -> bool {
    if matches!(token, "F16" | "BF16" | "F32" | "MXFP4" | "NVFP4") {
        return true;
    }
    let mut words = token.split('_');
    let head = words.next().unwrap_or_default();
    let bits = head
        .strip_prefix("IQ")
        .or_else(|| head.strip_prefix("TQ"))
        .or_else(|| head.strip_prefix('Q'));
    bits.is_some_and(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()))
        && words.all(|w| {
            matches!(
                w,
                "0" | "1" | "K" | "S" | "M" | "L" | "XS" | "XXS" | "XL" | "XXL" | "NL"
            )
        })
}

fn summary_from(v: &Value) -> Option<HubSummary> {
    let id = v
        .get("id")
        .or_else(|| v.get("modelId"))
        .and_then(Value::as_str)?;
    if !valid_repo_id(id) {
        return None;
    }
    let tags = string_list(v.get("tags"));
    Some(HubSummary {
        id: id.to_string(),
        author: v
            .get("author")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| id.split('/').next().map(str::to_string)),
        downloads: v.get("downloads").and_then(json_u64),
        likes: v.get("likes").and_then(json_u64),
        pipeline: v
            .get("pipeline_tag")
            .and_then(Value::as_str)
            .map(str::to_string),
        library: v
            .get("library_name")
            .and_then(Value::as_str)
            .map(str::to_string),
        license: license_of(v, &tags),
        base_model: base_model_of(v, &tags),
        created_at: v
            .get("createdAt")
            .and_then(Value::as_str)
            .map(str::to_string),
        trending_score: v.get("trendingScore").and_then(Value::as_f64),
        gguf: gguf_meta_of(v),
        tags,
    })
}

fn gguf_meta_of(v: &Value) -> Option<GgufMeta> {
    let g = v.get("gguf").filter(|g| g.is_object())?;
    let text = |key: &str| {
        g.get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .filter(|s| !s.trim().is_empty())
    };
    let count = |key: &str| g.get(key).and_then(json_u64).filter(|n| *n > 0);
    Some(GgufMeta {
        parameters: count("total"),
        architecture: text("architecture"),
        context_length: count("context_length"),
        chat_template: text("chat_template"),
    })
}

fn license_of(v: &Value, tags: &[String]) -> Option<String> {
    card(v)
        .and_then(|c| c.get("license"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            tags.iter().find_map(|t| {
                t.strip_prefix("license:")
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            })
        })
}

fn base_model_of(v: &Value, tags: &[String]) -> Option<String> {
    let from_card = card(v)
        .and_then(|c| c.get("base_model"))
        .and_then(first_string);
    if from_card.is_some() {
        return from_card;
    }
    tags.iter().find_map(|t| {
        t.strip_prefix("base_model:")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    })
}

fn card(v: &Value) -> Option<&Value> {
    v.get("cardData").filter(|c| c.is_object())
}

fn first_string(v: &Value) -> Option<String> {
    if let Some(s) = v.as_str() {
        let s = s.trim();
        return (!s.is_empty()).then(|| s.to_string());
    }
    v.as_array()?
        .iter()
        .find_map(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn string_list(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|xs| {
            xs.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn parameter_count_of(v: &Value) -> Option<u64> {
    v.get("safetensors")
        .and_then(|s| s.get("total"))
        .and_then(json_u64)
        .or_else(|| named_param_count(v.get("config")))
}

fn named_param_count(v: Option<&Value>) -> Option<u64> {
    let v = v?;
    for key in ["num_parameters", "num_params", "n_params"] {
        if let Some(n) = v.get(key).and_then(json_u64).filter(|n| *n > 0) {
            return Some(n);
        }
    }
    None
}

fn safetensors_bytes_of(siblings: &[Value]) -> Option<u64> {
    let mut sum = 0u64;
    let mut any = false;
    for sibling in siblings {
        let Some(name) = sibling.get("rfilename").and_then(Value::as_str) else {
            continue;
        };
        if !name.to_ascii_lowercase().ends_with(".safetensors") {
            continue;
        }
        if let Some(n) = sibling.get("size").and_then(json_u64).filter(|n| *n > 0) {
            sum = sum.saturating_add(n);
            any = true;
        }
    }
    any.then_some(sum)
}

fn stored_bits_of(v: &Value) -> f64 {
    let Some(obj) = v
        .get("safetensors")
        .and_then(|s| s.get("parameters"))
        .and_then(Value::as_object)
    else {
        return 16.0;
    };
    let mut bits16 = 0u64;
    let mut bits32 = 0u64;
    for (key, val) in obj {
        let n = json_u64(val).unwrap_or(0);
        if key.to_ascii_uppercase().contains("32") {
            bits32 = bits32.saturating_add(n);
        } else {
            bits16 = bits16.saturating_add(n);
        }
    }
    if bits32 > bits16 { 32.0 } else { 16.0 }
}

fn json_u64(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| v.as_i64().filter(|n| *n >= 0).map(|n| n as u64))
        .or_else(|| {
            v.as_f64()
                .filter(|n| n.is_finite() && *n >= 0.0)
                .map(|n| n.round() as u64)
        })
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    s.chars().take(max).collect::<String>() + "…"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_search_results_including_gguf_siblings() {
        let rows = parse_search(include_str!("../fixtures/hf_search.json")).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "Qwen/Qwen2.5-7B-Instruct");
        assert_eq!(rows[0].license.as_deref(), Some("apache-2.0"));
        assert_eq!(rows[0].base_model.as_deref(), Some("Qwen/Qwen2.5-7B"));
        assert_eq!(rows[0].downloads, Some(4_200_000));
        assert_eq!(rows[1].author.as_deref(), Some("bartowski"));
        let model = parse_model(
            &serde_json::to_string(&serde_json::json!({
                "id": "bartowski/Qwen2.5-7B-Instruct-GGUF",
                "siblings": [
                    {"rfilename": "Qwen2.5-7B-Instruct-Q4_K_M.gguf", "size": 4683070000u64},
                    {"rfilename": "README.md", "size": 10}
                ],
                "tags": ["gguf", "license:apache-2.0"]
            }))
            .unwrap(),
        )
        .unwrap();
        assert_eq!(model.gguf.len(), 1);
        assert_eq!(model.gguf[0].quant, "Q4_K_M");
        assert_eq!(model.gguf[0].size, Some(4_683_070_000));
    }

    #[test]
    fn parses_model_card_config_and_cited_benchmarks() {
        let model = parse_model(include_str!("../fixtures/hf_model.json")).unwrap();
        assert_eq!(model.id, "Qwen/Qwen2.5-7B-Instruct");
        assert_eq!(model.author.as_deref(), Some("Qwen"));
        assert_eq!(model.pipeline.as_deref(), Some("text-generation"));
        assert_eq!(model.license.as_deref(), Some("apache-2.0"));
        assert_eq!(model.base_model.as_deref(), Some("Qwen/Qwen2.5-7B"));
        assert!(model.tags.iter().any(|t| t == "tool-use"));
        assert!(model.gguf.is_empty());
        assert!(model.siblings.iter().any(|s| s == "config.json"));

        let cfg = parse_config(include_str!("../fixtures/hf_config.json")).unwrap();
        assert_eq!(cfg.architectures, vec!["Qwen2ForCausalLM".to_string()]);
        assert_eq!(cfg.model_type.as_deref(), Some("qwen2"));
        assert_eq!(cfg.hidden_size, Some(3584));
        assert_eq!(cfg.num_hidden_layers, Some(28));
        assert_eq!(cfg.num_attention_heads, Some(28));
        assert_eq!(cfg.num_key_value_heads, Some(4));
        assert_eq!(cfg.max_position_embeddings, Some(32_768));
        assert_eq!(cfg.vocab_size, Some(152_064));
        assert_eq!(cfg.torch_dtype.as_deref(), Some("bfloat16"));

        let claims = parse_readme_benchmarks(
            include_str!("../fixtures/hf_readme.md"),
            "Qwen/Qwen2.5-7B-Instruct",
        );
        let mmlu = claims.iter().find(|c| c.name == "MMLU").unwrap();
        assert_eq!(mmlu.score, "74.2");
        assert!(
            mmlu.source.contains("Qwen/Qwen2.5-7B-Instruct"),
            "{}",
            mmlu.source
        );
        assert!(mmlu.excerpt.contains("74.2"));
        assert!(
            claims
                .iter()
                .any(|c| c.name == "HumanEval" && c.score == "57.9")
        );
        assert!(claims.iter().any(|c| c.name == "GSM8K"));
        assert!(claims.iter().any(|c| c.name == "GPQA" && c.score == "36.4"));
        assert!(
            claims
                .iter()
                .any(|c| c.name == "IFEval" && c.score == "72.1")
        );
        assert!(
            claims
                .iter()
                .all(|c| c.source.starts_with("Model card README"))
        );
    }

    #[test]
    fn reads_quants_from_file_names() {
        for (file, quant) in [
            ("Qwen2.5-7B-Instruct-Q4_K_M.gguf", Some("Q4_K_M")),
            ("qwen2.5-7b-instruct-q8_0.gguf", Some("Q8_0")),
            ("Qwen3-30B-A3B-UD-Q4_K_XL.gguf", Some("UD-Q4_K_XL")),
            ("Qwen3-8B-UD-IQ1_S.gguf", Some("UD-IQ1_S")),
            ("BF16/M-BF16-00001-of-00002.gguf", Some("BF16")),
            ("Q8_0/M-Q8_0-00001-of-00003.gguf", Some("Q8_0")),
            ("model.IQ2_XXS.gguf", Some("IQ2_XXS")),
            ("model_Q4_0.gguf", Some("Q4_0")),
            ("gpt-oss-20b-mxfp4.gguf", Some("MXFP4")),
            ("Qwen3-8B.gguf", None),
        ] {
            assert_eq!(quant_from_filename(file).as_deref(), quant, "{file}");
        }
    }

    #[test]
    fn reads_the_gguf_header_facts() {
        let rows = parse_search(include_str!("../fixtures/hf_gguf_search.json")).unwrap();
        let meta = rows[0].gguf.as_ref().unwrap();
        assert_eq!(meta.parameters, Some(30_532_122_624));
        assert_eq!(meta.context_length, Some(262_144));
        assert!(meta.takes_tools() && meta.thinks());
    }

    #[test]
    fn rejects_a_bad_repo_id_and_a_broken_payload() {
        assert!(!valid_repo_id("no-slash"));
        assert!(!valid_repo_id("a/b/c"));
        assert!(!valid_repo_id("../etc"));
        assert!(valid_repo_id("Qwen/Qwen2.5-7B-Instruct"));
        assert!(parse_search("{").is_err());
        assert!(parse_model(r#"{"error":"not found"}"#).is_err());
        assert!(parse_config("[]").is_ok());
    }
}
