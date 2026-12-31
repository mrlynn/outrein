//! Ollama client: list local models and stream a chat completion.
//! OpenAI-compatible servers go through `openai.rs`; `backend.rs` picks which.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::context::GenParams;
use crate::error::{AppError, AppResult};

pub const DEFAULT_BASE_URL: &str = "http://localhost:11434";
/// Sent when the user has not chosen a duration. Long enough to cover a
/// multi-step agent run, short enough to free memory afterwards.
pub const DEFAULT_KEEP_ALIVE: &str = "15m";
pub const DEFAULT_VRAM_BUDGET: &str = "auto";

/// How long Ollama should leave the model loaded after a request.
/// A duration string is serialized as a string; `-1` is a JSON number.
#[derive(Debug, Clone, PartialEq)]
pub enum KeepAlive {
    Seconds(i64),
    Duration(String),
}

impl Serialize for KeepAlive {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            KeepAlive::Seconds(n) => serializer.serialize_i64(*n),
            KeepAlive::Duration(s) => serializer.serialize_str(s),
        }
    }
}

/// A model Ollama currently has in memory, from `GET /api/ps`.
#[derive(Debug, Clone, PartialEq)]
pub struct RunningModel {
    pub name: String,
    pub size: u64,
    pub size_vram: u64,
    pub expires_at: Option<String>,
}

/// How an Ollama model's on-disk size compares with the VRAM budget.
/// `Fits` is under 75%, `Tight` is under 100%, `Spill` is at or over the budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VramFit {
    Fits,
    Tight,
    Spill,
}

pub fn validate_keep_alive(raw: &str) -> Result<(), String> {
    let raw = raw.trim();
    if raw == "-1" {
        return Ok(());
    }
    let lower = raw.to_ascii_lowercase();
    let Some(unit) = lower.chars().next_back() else {
        return Err("keep_alive is empty".into());
    };
    if !matches!(unit, 's' | 'm' | 'h') {
        return Err(
            "keep_alive must be a duration like 15m, or -1 to keep the model loaded".into(),
        );
    }
    let n: u64 = lower[..lower.len() - 1].parse().map_err(|_| {
        "keep_alive must be a duration like 15m, or -1 to keep the model loaded".to_string()
    })?;
    let ok = match unit {
        's' => (1..=86_400).contains(&n),
        'm' => (1..=1_440).contains(&n),
        'h' => (1..=48).contains(&n),
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err("keep_alive duration is out of range".into())
    }
}

pub fn validate_vram_budget(raw: &str) -> Result<(), String> {
    let raw = raw.trim();
    if raw.eq_ignore_ascii_case("auto") {
        return Ok(());
    }
    let gb: f64 = raw
        .parse()
        .map_err(|_| "VRAM budget must be \"auto\" or a number of GB".to_string())?;
    if gb.is_finite() && (0.5..=512.0).contains(&gb) {
        Ok(())
    } else {
        Err("VRAM budget must be between 0.5 and 512 GB".into())
    }
}

/// Uses the saved value when it is valid, otherwise the 15 minute default.
pub fn keep_alive_from_setting(raw: Option<&str>) -> KeepAlive {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return KeepAlive::Duration(DEFAULT_KEEP_ALIVE.into());
    };
    if validate_keep_alive(raw).is_err() {
        return KeepAlive::Duration(DEFAULT_KEEP_ALIVE.into());
    }
    if raw == "-1" {
        KeepAlive::Seconds(-1)
    } else {
        KeepAlive::Duration(raw.to_ascii_lowercase())
    }
}

/// Bytes of the configured budget. `auto` uses a detected GPU size when we have one.
pub fn budget_bytes(setting: &str, detected: Option<u64>) -> Option<u64> {
    let setting = setting.trim();
    if setting.is_empty() || setting.eq_ignore_ascii_case("auto") {
        return detected.filter(|n| *n > 0);
    }
    let gb: f64 = setting.parse().ok()?;
    if !gb.is_finite() || gb <= 0.0 {
        return None;
    }
    Some((gb * 1024.0 * 1024.0 * 1024.0).round() as u64)
}

/// Whether the budget is worked out from this Mac, not set by the person.
pub fn is_auto_budget(setting: &str) -> bool {
    let setting = setting.trim();
    setting.is_empty() || setting.eq_ignore_ascii_case("auto")
}

pub fn effective_budget_bytes(setting: &str) -> Option<u64> {
    budget_bytes(setting, detect_vram_bytes())
}

pub fn classify_fit(model_bytes: u64, budget_bytes: u64) -> VramFit {
    if budget_bytes == 0 || (model_bytes as u128) >= budget_bytes as u128 {
        VramFit::Spill
    } else if (model_bytes as u128) * 100 >= (budget_bytes as u128) * 75 {
        VramFit::Tight
    } else {
        VramFit::Fits
    }
}

/// `llama3:latest` and `llama3` are the same model. Different tags are not.
pub fn same_model(listed: &str, running: &str) -> bool {
    fn norm(s: &str) -> &str {
        let s = s.trim();
        s.strip_suffix(":latest").unwrap_or(s)
    }
    let listed = listed.trim();
    let running = running.trim();
    !listed.is_empty() && (listed == running || norm(listed) == norm(running))
}

/// True when Ollama reports the model can embed text.
pub fn is_embedding_capability(capabilities: &[String]) -> bool {
    capabilities
        .iter()
        .any(|c| c.eq_ignore_ascii_case("embedding"))
}

/// Ollama's own tags for models that run in its cloud: `:cloud`, `:120b-cloud`.
pub fn named_as_cloud(name: &str) -> bool {
    name.rsplit_once(':')
        .is_some_and(|(_, tag)| tag == "cloud" || tag.ends_with("-cloud"))
}

/// What Ollama says a model can do. Older versions say nothing in their list,
/// and then neither does this. An image generator has no `completion`.
fn advertised(capabilities: &[String]) -> crate::backend::ModelCapabilities {
    let has =
        |name: &str| (!capabilities.is_empty()).then(|| capabilities.iter().any(|c| c == name));
    crate::backend::ModelCapabilities {
        chat: has("completion"),
        vision: has("vision"),
        tools: has("tools"),
        embeddings: has("embedding"),
        ..Default::default()
    }
}

/// Models that never hold a conversation, whatever their server says: they turn
/// text into numbers or into speech.
pub fn never_chats(name: &str, family: Option<&str>) -> bool {
    let base = name.rsplit('/').next().unwrap_or(name);
    let speech = |s: &str| {
        s.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| word.ends_with("tts"))
    };
    name_looks_like_embedder(base) || speech(base) || family.is_some_and(speech)
}

/// Name heuristic for Ollama builds that omit `capabilities` on `/api/tags`.
pub fn name_looks_like_embedder(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    let base = n.split(':').next().unwrap_or(&n);
    base.contains("embed")
        || base.contains("minilm")
        || base.starts_with("bge-")
        || base.starts_with("e5-")
        || base.contains("arctic-embed")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogModel {
    pub name: String,
    pub capabilities: Vec<String>,
}

/// Picks embedding models. A model that declares capabilities is included only
/// when those include `embedding`. A model with no capabilities falls back to its name.
pub fn select_embedders(models: &[CatalogModel]) -> Vec<String> {
    let mut names: Vec<String> = models
        .iter()
        .filter(|m| {
            if m.capabilities.is_empty() {
                name_looks_like_embedder(&m.name)
            } else {
                is_embedding_capability(&m.capabilities)
            }
        })
        .map(|m| m.name.clone())
        .collect();
    names.sort();
    names.dedup();
    names
}

pub fn parse_embeddings(body: &str) -> AppResult<Vec<Vec<f32>>> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| AppError::Other(format!("bad response from Ollama /api/embed: {e}")))?;
    if let Some(err) = v.get("error").and_then(Value::as_str) {
        return Err(AppError::Other(err.to_string()));
    }
    let Some(rows) = v.get("embeddings").and_then(Value::as_array) else {
        return Err(AppError::Other(
            "Ollama /api/embed did not return embeddings".into(),
        ));
    };
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(nums) = row.as_array() else {
            return Err(AppError::Other(
                "Ollama /api/embed returned a non-array embedding".into(),
            ));
        };
        let mut vec = Vec::with_capacity(nums.len());
        for n in nums {
            let Some(f) = n.as_f64() else {
                return Err(AppError::Other(
                    "Ollama /api/embed returned a non-numeric value".into(),
                ));
            };
            vec.push(f as f32);
        }
        out.push(vec);
    }
    Ok(out)
}

/// What `POST /api/show` says about one installed model.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OllamaShow {
    pub modelfile: String,
    pub parameters: String,
    pub template: String,
    pub family: Option<String>,
    pub families: Vec<String>,
    pub parameter_size: Option<String>,
    pub quantization: Option<String>,
    pub format: Option<String>,
    pub parent_model: Option<String>,
    pub parameter_count: Option<u64>,
    pub context_length: Option<u64>,
    pub architecture: Option<String>,
    pub embedding_length: Option<u64>,
    pub block_count: Option<u64>,
    pub capabilities: Vec<String>,
    pub license: Option<String>,
    /// Content digest Ollama reports for this model, when the server sends one.
    pub digest: Option<String>,
}

fn json_u64(v: &Value) -> Option<u64> {
    if let Some(n) = v.as_u64() {
        return Some(n);
    }
    let n = v.as_f64()?;
    (n.is_finite() && n >= 0.0).then_some(n.round() as u64)
}

fn info_u64(info: &serde_json::Map<String, Value>, suffix: &str) -> Option<u64> {
    let dotted = format!(".{suffix}");
    info.iter()
        .find(|(k, _)| k.as_str() == suffix || k.ends_with(&dotted))
        .and_then(|(_, v)| json_u64(v))
}

fn info_str(info: &serde_json::Map<String, Value>, key: &str) -> Option<String> {
    info.iter()
        .find(|(k, _)| k.as_str() == key || k.ends_with(&format!(".{key}")))
        .and_then(|(_, v)| v.as_str().map(str::to_string))
        .filter(|s| !s.is_empty())
}

/// Parses an Ollama `/api/show` body. `model_info` keys are namespaced
/// (`qwen2.context_length`), so numeric facts are matched by suffix.
pub fn parse_show(body: &str) -> AppResult<OllamaShow> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| AppError::Other(format!("bad response from Ollama /api/show: {e}")))?;
    if let Some(err) = v.get("error").and_then(Value::as_str) {
        return Err(AppError::Other(err.to_string()));
    }
    let details = v.get("details");
    let info = v
        .get("model_info")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let families = details
        .and_then(|d| d.get("families"))
        .and_then(Value::as_array)
        .map(|xs| {
            xs.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let capabilities = v
        .get("capabilities")
        .and_then(Value::as_array)
        .map(|xs| {
            xs.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    Ok(OllamaShow {
        modelfile: v
            .get("modelfile")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        parameters: v
            .get("parameters")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        template: v
            .get("template")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        family: details
            .and_then(|d| d.get("family"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .filter(|s| !s.is_empty()),
        families,
        parameter_size: details
            .and_then(|d| d.get("parameter_size"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .filter(|s| !s.is_empty()),
        quantization: details
            .and_then(|d| d.get("quantization_level"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .filter(|s| !s.is_empty()),
        format: details
            .and_then(|d| d.get("format"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .filter(|s| !s.is_empty()),
        parent_model: details
            .and_then(|d| d.get("parent_model"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .filter(|s| !s.is_empty()),
        parameter_count: info_u64(&info, "parameter_count"),
        context_length: info_u64(&info, "context_length"),
        architecture: info_str(&info, "architecture"),
        embedding_length: info_u64(&info, "embedding_length"),
        block_count: info_u64(&info, "block_count"),
        capabilities,
        license: v
            .get("license")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        digest: v
            .get("digest")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
    })
}

/// Parses `GET /api/version`, which is `{"version":"0.5.1"}`.
pub fn parse_version(body: &str) -> AppResult<String> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| AppError::Other(format!("bad response from Ollama /api/version: {e}")))?;
    if let Some(err) = v.get("error").and_then(Value::as_str) {
        return Err(AppError::Other(err.to_string()));
    }
    v.get("version")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| AppError::Other("Ollama /api/version did not include a version".into()))
}

/// One NDJSON line from `POST /api/pull`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullProgress {
    pub status: String,
    pub completed: Option<u64>,
    pub total: Option<u64>,
    pub done: bool,
}

pub fn parse_pull_line(line: &str) -> AppResult<PullProgress> {
    let line = line.trim();
    if line.is_empty() {
        return Err(AppError::Other("empty pull status from Ollama".into()));
    }
    let v: Value = serde_json::from_str(line)
        .map_err(|e| AppError::Other(format!("bad pull status from Ollama: {e}")))?;
    if let Some(err) = v.get("error").and_then(Value::as_str) {
        return Err(AppError::Other(err.to_string()));
    }
    let status = v
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("working")
        .to_string();
    let done = status.eq_ignore_ascii_case("success");
    Ok(PullProgress {
        status,
        completed: v.get("completed").and_then(json_u64),
        total: v.get("total").and_then(json_u64),
        done,
    })
}

/// A pull failure rewritten for the model page. `raw` is what Ollama sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullFailure {
    pub message: String,
    pub next: String,
    pub raw: String,
}

impl PullFailure {
    pub fn format(&self) -> String {
        format!(
            "{}\n\n{}\n\nDetails:\n{}",
            self.message, self.next, self.raw
        )
    }
}

pub fn explain_pull_error(raw: &str) -> PullFailure {
    let raw = raw.trim();
    let lower = raw.to_ascii_lowercase();
    let (message, next) = if lower.contains("not gguf")
        || lower.contains("not compatible with llama.cpp")
    {
        (
            "This repo is not a GGUF build, so Ollama cannot install it.",
            "Choose a GGUF version of the model. The model page lists any that Hugging Face has.",
        )
    } else if lower.contains("not found") || lower.contains("404") || lower.contains("no such file")
    {
        (
            "Ollama could not find that model.",
            "Check the name, or search Hugging Face for a GGUF repo that is still published.",
        )
    } else if lower.contains("no space left")
        || lower.contains("disk full")
        || lower.contains("not enough space")
        || lower.contains("enospc")
    {
        (
            "There is not enough free disk to finish this install.",
            "Free some space, then try again. A smaller quantization uses less disk.",
        )
    } else if lower.contains("401")
        || lower.contains("403")
        || lower.contains("unauthorized")
        || lower.contains("forbidden")
        || lower.contains("gated")
        || lower.contains("invalid username or password")
        || lower.contains("authentication required")
        || lower.contains("access is restricted")
        || lower.contains("is restricted")
    {
        (
            "This repo is gated, or Ollama needs a Hugging Face login.",
            "Accept the license on the model page, sign in to Hugging Face, and try the install again.",
        )
    } else if lower.contains("could not reach")
        || lower.contains("connection refused")
        || lower.contains("connection reset")
        || lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("offline")
        || lower.contains("failed to connect")
        || lower.contains("network is unreachable")
        || lower.contains("dns")
        || lower.contains("temporarily unavailable")
    {
        (
            "Outrein could not reach Ollama.",
            "Check that Ollama is running and that this machine is online, then try again.",
        )
    } else {
        (
            "Ollama could not install this model.",
            "The details below are what Ollama sent back.",
        )
    };
    PullFailure {
        message: message.into(),
        next: next.into(),
        raw: raw.into(),
    }
}

pub fn parse_show_capabilities(body: &str) -> AppResult<Vec<String>> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| AppError::Other(format!("bad response from Ollama /api/show: {e}")))?;
    if let Some(err) = v.get("error").and_then(Value::as_str) {
        return Err(AppError::Other(err.to_string()));
    }
    Ok(v.get("capabilities")
        .and_then(Value::as_array)
        .map(|caps| {
            caps.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default())
}

pub fn parse_catalog(body: &str) -> AppResult<Vec<CatalogModel>> {
    #[derive(Deserialize)]
    struct Tags {
        #[serde(default)]
        models: Vec<Tag>,
    }
    #[derive(Deserialize)]
    struct Tag {
        #[serde(default)]
        name: String,
        #[serde(default)]
        capabilities: Vec<String>,
    }
    let tags: Tags = serde_json::from_str(body)
        .map_err(|e| AppError::Other(format!("bad response from Ollama /api/tags: {e}")))?;
    Ok(tags
        .models
        .into_iter()
        .filter(|m| !m.name.is_empty())
        .map(|m| CatalogModel {
            name: m.name,
            capabilities: m.capabilities,
        })
        .collect())
}

pub fn validate_embedding_model(raw: &str) -> Result<(), String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(());
    }
    if raw.len() > 128 || raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("embedding model name must be a single token, at most 128 characters".into());
    }
    Ok(())
}

pub fn parse_ps(json: &str) -> AppResult<Vec<RunningModel>> {
    let res: PsResponse = serde_json::from_str(json)
        .map_err(|e| AppError::Other(format!("bad response from Ollama /api/ps: {e}")))?;
    Ok(res
        .models
        .into_iter()
        .filter_map(RunningModel::from_ps)
        .collect())
}

pub fn bytes_to_gb(bytes: u64) -> f64 {
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    (gb * 10.0).round() / 10.0
}

/// Two thirds of physical memory. Apple Silicon shares RAM with the GPU, so
/// this is the auto budget when no discrete GPU reports a size.
pub fn unified_budget(ram_bytes: u64) -> u64 {
    ram_bytes.saturating_mul(2) / 3
}

pub fn parse_vram_sysfs(text: &str) -> Option<u64> {
    let n: u64 = text.split_whitespace().next()?.parse().ok()?;
    (n > 0).then_some(n)
}

pub fn detect_vram_bytes() -> Option<u64> {
    static CACHE: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    *CACHE.get_or_init(probe_vram_bytes)
}

fn probe_vram_bytes() -> Option<u64> {
    if let Some(bytes) = discrete_gpu_vram() {
        return Some(bytes);
    }
    host_memory().map(unified_budget)
}

fn host_memory() -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        String::from_utf8(out.stdout).ok()?.trim().parse().ok()
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

fn discrete_gpu_vram() -> Option<u64> {
    let entries = std::fs::read_dir("/sys/class/drm").ok()?;
    let mut best: Option<u64> = None;
    for entry in entries.flatten() {
        let path = entry.path().join("device/mem_info_vram_total");
        let Some(n) = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| parse_vram_sysfs(&text))
        else {
            continue;
        };
        best = Some(best.unwrap_or(0).max(n));
    }
    best.filter(|n| *n > 0)
}

#[derive(Deserialize)]
struct PsResponse {
    #[serde(default)]
    models: Vec<PsModel>,
}

#[derive(Deserialize)]
struct PsModel {
    #[serde(default)]
    name: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    size_vram: u64,
    #[serde(default)]
    expires_at: Option<String>,
}

impl RunningModel {
    fn from_ps(m: PsModel) -> Option<Self> {
        let name = if m.name.is_empty() { m.model } else { m.name };
        if name.is_empty() {
            return None;
        }
        Some(Self {
            name,
            size: m.size,
            size_vram: m.size_vram,
            expires_at: m.expires_at,
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub name: String,
    pub size: u64,
    pub parameter_size: Option<String>,
    pub family: Option<String>,
    pub quantization: Option<String>,
    pub modified_at: Option<String>,
    #[serde(default)]
    pub capabilities: crate::backend::ModelCapabilities,
    #[serde(default)]
    pub loaded: bool,
    /// Ollama lists it here but runs it on another host.
    #[serde(default)]
    pub cloud: bool,
    /// What a connected provider charges.
    #[serde(default)]
    pub price: Option<crate::hosted::Price>,
}

#[derive(Deserialize)]
struct TagsResponse {
    models: Vec<TagModel>,
}

#[derive(Deserialize)]
struct TagModel {
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    details: Option<TagDetails>,
    #[serde(default)]
    modified_at: Option<String>,
    #[serde(default)]
    remote_host: Option<String>,
    #[serde(default)]
    capabilities: Vec<String>,
}

#[derive(Deserialize)]
struct TagDetails {
    #[serde(default)]
    parameter_size: Option<String>,
    #[serde(default)]
    family: Option<String>,
    #[serde(default)]
    quantization_level: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    #[serde(default)]
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
    /// Set on `role: "tool"` messages: which tool produced this result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
    /// Set on `role: "tool"` messages for OpenAI-style APIs. Ollama doesn't use it.
    #[serde(skip)]
    pub tool_call_id: Option<String>,
    /// Images on a user message, as bare base64. Ollama reads this field as is;
    /// `openai.rs` turns it into `image_url` content parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub images: Option<Vec<String>>,
    /// The model's thinking, which Ollama sends beside the reply. Read only.
    #[serde(default, skip_serializing)]
    pub thinking: String,
}

impl ChatMessage {
    pub fn text(role: &str, content: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: content.into(),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    /// Call id for OpenAI-style APIs. Ollama doesn't use it.
    #[serde(skip)]
    pub id: Option<String>,
    pub function: ToolCallFunction,
    /// Set when the model emitted a tool call we could not parse. The loop
    /// reports it back instead of running the tool.
    #[serde(skip)]
    pub parse_error: Option<String>,
    /// The argument text, or the whole tool-call body, before it was parsed.
    /// Kept so a repair can show what the model actually wrote.
    #[serde(default, skip)]
    pub raw: Option<String>,
}

impl ToolCall {
    #[cfg(test)]
    pub fn ok(name: impl Into<String>, arguments: Value) -> Self {
        Self {
            id: None,
            function: ToolCallFunction {
                name: name.into(),
                arguments,
            },
            parse_error: None,
            raw: None,
        }
    }

    /// Turns argument strings into objects, and flags JSON that is not empty
    /// and not valid so the agent can hand the error back.
    pub fn normalize(&mut self) {
        if self.parse_error.is_some() {
            return;
        }
        let Value::String(raw) = &self.function.arguments else {
            return;
        };
        let raw = raw.trim().to_string();
        if raw.is_empty() {
            self.function.arguments = json!({});
            return;
        }
        self.raw = Some(raw.clone());
        match serde_json::from_str::<Value>(&raw) {
            Ok(v) => self.function.arguments = v,
            Err(e) => {
                self.parse_error = Some(format!(
                    "invalid JSON arguments: {e}; raw: {}",
                    clip(&raw, 180)
                ));
                self.function.arguments = json!({});
            }
        }
    }
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    s.chars().take(max).collect::<String>() + "…"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallFunction {
    pub name: String,
    #[serde(default)]
    pub arguments: serde_json::Value,
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: &'a [ChatMessage],
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<&'a [serde_json::Value]>,
    /// Ask reasoning models to think, or not. Omitted when the user left it on the model default.
    #[serde(skip_serializing_if = "Option::is_none")]
    think: Option<bool>,
    /// Omitted when unset, so a caller that does not care keeps Ollama's own default.
    #[serde(skip_serializing_if = "Option::is_none")]
    keep_alive: Option<&'a KeepAlive>,
    /// Top-level, not inside `options`. Omitted when Token lens is off.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    logprobs: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    top_logprobs: Option<u32>,
    /// Structured output: a JSON schema or "json". Omitted when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<&'a serde_json::Value>,
    options: ChatOptions,
}

#[derive(Serialize)]
struct ChatOptions {
    num_ctx: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    top_p: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    top_k: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    seed: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    num_predict: Option<u32>,
}

/// One line of Ollama's NDJSON chat stream.
#[derive(Debug, Default, Deserialize)]
pub struct ChatChunk {
    #[serde(default)]
    pub message: Option<ChatMessage>,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub eval_count: Option<u64>,
    #[serde(default)]
    pub eval_duration: Option<u64>,
    /// Tokens in the prompt after the server's own truncation.
    #[serde(default)]
    pub prompt_eval_count: Option<u64>,
    /// Nanoseconds spent evaluating the prompt.
    #[serde(default)]
    pub prompt_eval_duration: Option<u64>,
    /// Nanoseconds spent loading the model.
    #[serde(default)]
    pub load_duration: Option<u64>,
    /// Nanoseconds for the whole request.
    #[serde(default)]
    pub total_duration: Option<u64>,
    /// Why the server stopped. `length` means the reply was cut off.
    #[serde(default)]
    pub done_reason: Option<String>,
    /// Dollars, from a cloud provider that charges.
    #[serde(default)]
    pub cost: Option<f64>,
    /// Present when the server honored `logprobs`. A missing or odd shape stays `None`.
    #[serde(default, deserialize_with = "crate::tokens::deserialize_logprobs")]
    pub logprobs: Option<Vec<crate::tokens::WireLogprob>>,
}

/// Usage fields gathered across the streamed chunks of one model turn.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnStats {
    /// Physical chat requests attempted, including provider retries. Unknown for
    /// callers that have not enabled request accounting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_requests: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_eval_count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_eval_duration: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_duration: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_duration: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eval_count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eval_duration: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    /// Token probabilities from this turn. Kept off the serialized stats object.
    #[serde(skip)]
    pub wire_logprobs: Vec<crate::tokens::WireLogprob>,
    #[serde(skip)]
    pub saw_logprobs: bool,
    /// False when Token lens was turned off for this request.
    #[serde(skip)]
    pub logprobs_requested: bool,
}

impl TurnStats {
    pub fn observe(&mut self, chunk: &ChatChunk) {
        copy_some(&mut self.prompt_eval_count, chunk.prompt_eval_count);
        copy_some(&mut self.prompt_eval_duration, chunk.prompt_eval_duration);
        copy_some(&mut self.load_duration, chunk.load_duration);
        copy_some(&mut self.total_duration, chunk.total_duration);
        copy_some(&mut self.eval_count, chunk.eval_count);
        copy_some(&mut self.eval_duration, chunk.eval_duration);
        self.cost = chunk.cost.or(self.cost);
        if let Some(items) = &chunk.logprobs {
            self.saw_logprobs = true;
            self.wire_logprobs.extend(items.iter().cloned());
        }
        if let Some(reason) = chunk.done_reason.as_ref().filter(|s| !s.is_empty()) {
            self.done_reason = Some(reason.clone());
        }
    }
}

fn copy_some(slot: &mut Option<u64>, value: Option<u64>) {
    if value.is_some() {
        *slot = value;
    }
}

pub struct Ollama {
    base_url: String,
    http: reqwest::Client,
}

impl Ollama {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            http: reqwest::Client::new(),
        }
    }

    pub async fn list_models(&self) -> AppResult<Vec<ModelInfo>> {
        let res: TagsResponse = self
            .http
            .get(format!("{}/api/tags", self.base_url))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(res
            .models
            .into_iter()
            .map(|m| ModelInfo {
                cloud: m.remote_host.is_some_and(|h| !h.is_empty()),
                name: m.name,
                size: m.size,
                parameter_size: m.details.as_ref().and_then(|d| d.parameter_size.clone()),
                quantization: m
                    .details
                    .as_ref()
                    .and_then(|d| d.quantization_level.clone())
                    .filter(|q| !q.is_empty()),
                family: m.details.and_then(|d| d.family),
                modified_at: m.modified_at,
                capabilities: advertised(&m.capabilities),
                loaded: false,
                price: None,
            })
            .collect())
    }

    /// Models Ollama has installed, including capability tags when the server sends them.
    pub async fn catalog(&self) -> AppResult<Vec<CatalogModel>> {
        let text = self
            .http
            .get(format!("{}/api/tags", self.base_url))
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        parse_catalog(&text)
    }

    async fn show_raw(&self, model: &str) -> AppResult<String> {
        let res = self
            .http
            .post(format!("{}/api/show", self.base_url))
            .timeout(Duration::from_secs(15))
            .json(&json!({ "model": model }))
            .send()
            .await;
        let res = match res {
            Ok(r) => r,
            Err(e) if e.is_timeout() => {
                return Err(AppError::Other(format!(
                    "Ollama did not answer /api/show for {model} within 15s"
                )));
            }
            Err(e) if e.is_connect() => {
                return Err(AppError::Other(format!(
                    "Could not reach Ollama at {}: {e}",
                    self.base_url
                )));
            }
            Err(e) => return Err(e.into()),
        };
        if !res.status().is_success() {
            let status = res.status();
            let body = res.text().await.unwrap_or_default();
            return Err(AppError::Other(format!(
                "Ollama /api/show returned {status}: {body}"
            )));
        }
        Ok(res.text().await?)
    }

    async fn show_capabilities(&self, model: &str) -> AppResult<Vec<String>> {
        parse_show_capabilities(&self.show_raw(model).await?)
    }

    /// Modelfile, template, parameters, and architecture facts for one model.
    pub async fn show(&self, model: &str) -> AppResult<OllamaShow> {
        parse_show(&self.show_raw(model).await?)
    }

    /// The content digest Ollama reports for an installed model, when it sends one.
    pub async fn model_digest(&self, model: &str) -> AppResult<Option<String>> {
        Ok(self.show(model).await?.digest)
    }

    /// `GET /api/version`.
    pub async fn server_version(&self) -> AppResult<String> {
        let text = self
            .http
            .get(format!("{}/api/version", self.base_url))
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        parse_version(&text)
    }

    /// Streams `POST /api/pull`. Calls `on_progress` for each status line.
    /// Known failures are rewritten into a short message; the raw text stays under Details.
    pub async fn pull<F>(&self, model: &str, on_progress: F) -> AppResult<()>
    where
        F: FnMut(PullProgress) -> AppResult<()>,
    {
        self.pull_lines(model, on_progress)
            .await
            .map_err(|err| AppError::Other(explain_pull_error(&err.to_string()).format()))
    }

    async fn pull_lines<F>(&self, model: &str, mut on_progress: F) -> AppResult<()>
    where
        F: FnMut(PullProgress) -> AppResult<()>,
    {
        let res = self
            .http
            .post(format!("{}/api/pull", self.base_url))
            .json(&json!({ "name": model, "stream": true }))
            .send()
            .await;
        let res = match res {
            Ok(r) => r,
            Err(e) if e.is_connect() => {
                return Err(AppError::Other(format!(
                    "Could not reach Ollama at {} to install {model}: {e}",
                    self.base_url
                )));
            }
            Err(e) => return Err(e.into()),
        };
        if !res.status().is_success() {
            let status = res.status();
            let body = res.text().await.unwrap_or_default();
            return Err(AppError::Other(format!(
                "Ollama /api/pull returned {status}: {body}"
            )));
        }
        let mut stream = res.bytes_stream();
        let mut buf: Vec<u8> = Vec::new();
        let mut saw_success = false;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            buf.extend_from_slice(&chunk);
            while let Some(pos) = buf.iter().position(|b| *b == b'\n') {
                let line = buf.drain(..=pos).collect::<Vec<_>>();
                let line = String::from_utf8_lossy(&line);
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let progress = parse_pull_line(line)?;
                saw_success = saw_success || progress.done;
                on_progress(progress)?;
            }
        }
        if !buf.is_empty() {
            let line = String::from_utf8_lossy(&buf);
            let line = line.trim();
            if !line.is_empty() {
                let progress = parse_pull_line(line)?;
                saw_success = saw_success || progress.done;
                on_progress(progress)?;
            }
        }
        if !saw_success {
            return Err(AppError::Other(format!(
                "Ollama stopped pulling {model} before it reported success"
            )));
        }
        Ok(())
    }

    /// Asks for a model to be taken out of memory. One that is answering
    /// finishes first.
    pub async fn unload(&self, model: &str) -> AppResult<()> {
        let body = serde_json::json!({ "model": model, "keep_alive": 0 });
        self.http
            .post(format!("{}/api/generate", self.base_url))
            .timeout(std::time::Duration::from_secs(10))
            .json(&body)
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }

    /// Deletes a model. It is unloaded first, because its space isn't free
    /// while it is still in memory.
    pub async fn delete(&self, model: &str) -> AppResult<()> {
        let _ = self.unload(model).await;
        let res = self
            .http
            .delete(format!("{}/api/delete", self.base_url))
            .json(&serde_json::json!({ "model": model }))
            .send()
            .await?;
        // Already gone is what was asked for.
        if res.status().is_success() || res.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(());
        }
        let status = res.status();
        let body = read_error_body(res, &AtomicBool::new(false)).await?;
        Err(AppError::Other(format!(
            "Ollama couldn't delete {model} ({status}): {body}"
        )))
    }

    /// Installed embedding models. Uses `/api/tags` capabilities when Ollama
    /// sends them, and `/api/show` for older servers that only name the model.
    pub async fn embedding_models(&self) -> AppResult<Vec<String>> {
        let models = self.catalog().await?;
        let mut names = select_embedders(&models);
        if models.iter().all(|m| m.capabilities.is_empty()) {
            for model in &models {
                if names.iter().any(|n| n == &model.name) {
                    continue;
                }
                if let Ok(caps) = self.show_capabilities(&model.name).await
                    && is_embedding_capability(&caps)
                {
                    names.push(model.name.clone());
                }
            }
            names.sort();
            names.dedup();
        }
        Ok(names)
    }

    /// Embeds a batch of strings with `POST /api/embed`.
    pub async fn embed(
        &self,
        model: &str,
        input: &[String],
        keep_alive: Option<&KeepAlive>,
    ) -> AppResult<Vec<Vec<f32>>> {
        if input.is_empty() {
            return Ok(Vec::new());
        }
        let mut body = json!({
            "model": model,
            "input": input,
        });
        if let Some(keep) = keep_alive {
            body["keep_alive"] = serde_json::to_value(keep).unwrap_or(Value::Null);
        }
        let text = self
            .http
            .post(format!("{}/api/embed", self.base_url))
            .json(&body)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        let vectors = parse_embeddings(&text)?;
        if vectors.len() != input.len() {
            return Err(AppError::Other(format!(
                "Ollama /api/embed returned {} vectors for {} inputs",
                vectors.len(),
                input.len()
            )));
        }
        Ok(vectors)
    }

    /// Models currently loaded in memory. Fails when Ollama is not running.
    pub async fn ps(&self) -> AppResult<Vec<RunningModel>> {
        let text = self
            .http
            .get(format!("{}/api/ps", self.base_url))
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        parse_ps(&text)
    }

    /// Streams a chat completion, calling `on_chunk` for each parsed line.
    /// Requires a `done` chunk. A premature EOF or cancellation is an error.
    pub async fn chat_stream<F>(
        &self,
        model: &str,
        messages: &[ChatMessage],
        tools: Option<&[serde_json::Value]>,
        params: &GenParams,
        cancel: &AtomicBool,
        mut on_chunk: F,
    ) -> AppResult<()>
    where
        F: FnMut(ChatChunk) -> AppResult<()>,
    {
        if cancel.load(Ordering::SeqCst) {
            return Err(cancelled());
        }
        let mut use_logprobs = params.logprobs;
        let mut allow_retry = params.logprobs;
        let mut retry_count = 0u32;
        let res = loop {
            if cancel.load(Ordering::SeqCst) {
                return Err(cancelled());
            }
            let request = self
                .http
                .post(format!("{}/api/chat", self.base_url))
                .json(&ChatRequest {
                    model,
                    messages,
                    stream: true,
                    tools,
                    think: params.think,
                    keep_alive: params.keep_alive.as_ref(),
                    logprobs: use_logprobs,
                    top_logprobs: use_logprobs.then_some(crate::tokens::TOP_LOGPROBS),
                    format: params.format.as_ref(),
                    options: ChatOptions {
                        num_ctx: params.num_ctx,
                        temperature: params.temperature,
                        top_p: params.top_p,
                        top_k: params.top_k,
                        seed: params.seed,
                        num_predict: params.num_predict,
                    },
                })
                .send();
            let request = async {
                crate::usage::request_started();
                request.await
            };
            tokio::pin!(request);
            let res = tokio::select! {
                biased;
                _ = wait_cancelled(cancel) => return Err(cancelled()),
                res = &mut request => res?,
            };
            if res.status().is_success() {
                break res;
            }
            let status = res.status();
            let body = read_error_body(res, cancel).await?;
            if allow_retry && crate::tokens::mentions_logprobs(&body) {
                use_logprobs = false;
                allow_retry = false;
                continue;
            }
            // Retry transient errors (503, model busy, model loading conflicts)
            // with exponential backoff. This lets compare-models panes wait for
            // the server to free up without blocking the other panes.
            if is_transient(&status, &body) && retry_count < MAX_RETRIES {
                let delay = Duration::from_millis(BASE_RETRY_DELAY_MS * (1 << retry_count));
                retry_count += 1;
                tokio::select! {
                    biased;
                    _ = wait_cancelled(cancel) => return Err(cancelled()),
                    () = tokio::time::sleep(delay) => {},
                }
                continue;
            }
            return Err(AppError::Other(format!("Ollama returned {status}: {body}")));
        };

        let mut stream = res.bytes_stream();
        let mut buf: Vec<u8> = Vec::new();
        loop {
            let next = tokio::select! {
                biased;
                _ = wait_cancelled(cancel) => return Err(cancelled()),
                next = stream.next() => next,
            };
            let Some(bytes) = next else { break };
            buf.extend_from_slice(&bytes?);
            for line in drain_lines(&mut buf) {
                let chunk = parse_line_observed(&line, &mut on_chunk)?;
                let done = chunk.done;
                on_chunk(chunk)?;
                if done {
                    return Ok(());
                }
            }
        }
        if !buf.iter().all(u8::is_ascii_whitespace) {
            let chunk = parse_line_observed(&buf, &mut on_chunk)?;
            let done = chunk.done;
            on_chunk(chunk)?;
            if done {
                return Ok(());
            }
        }
        Err(AppError::Other(
            "Ollama stream ended before a done chunk".into(),
        ))
    }
}

pub fn cancelled() -> AppError {
    AppError::Other("cancelled".into())
}

/// Resolves once `cancel` is set. Dropping the HTTP future aborts the request.
pub async fn wait_cancelled(cancel: &AtomicBool) {
    while !cancel.load(Ordering::SeqCst) {
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// Error responses can stall too. Bound both their size and duration, while
/// allowing Stop to interrupt the body read just like a successful stream.
pub(crate) async fn read_error_body(
    response: reqwest::Response,
    cancel: &AtomicBool,
) -> AppResult<String> {
    const LIMIT: usize = 16 * 1024;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    let mut stream = response.bytes_stream();
    let mut body = Vec::new();
    let suffix = loop {
        let next = tokio::select! {
            biased;
            _ = wait_cancelled(cancel) => return Err(cancelled()),
            _ = tokio::time::sleep_until(deadline) => break " [error body timed out]",
            next = stream.next() => next,
        };
        let Some(bytes) = next else { break "" };
        let bytes = match bytes {
            Ok(bytes) => bytes,
            Err(_) => break " [error body interrupted]",
        };
        let remaining = LIMIT - body.len();
        body.extend_from_slice(&bytes[..bytes.len().min(remaining)]);
        if body.len() == LIMIT {
            break " [error body truncated]";
        }
    };
    Ok(format!("{}{suffix}", String::from_utf8_lossy(&body)))
}

/// How many times `chat_stream` retries a request Ollama turned away as busy.
const MAX_RETRIES: u32 = 3;
/// First retry waits this long; each later one doubles it (0.5 s, 1 s, 2 s).
const BASE_RETRY_DELAY_MS: u64 = 500;

/// True when Ollama refused a request for a reason that should clear up on
/// its own: the server is busy or overloaded (e.g. `OLLAMA_MAX_QUEUE` reached
/// while several compare panes hit it at once), or a gateway in front of it
/// hiccuped. Errors like a missing model or a bad request are not retried.
fn is_transient(status: &reqwest::StatusCode, body: &str) -> bool {
    use reqwest::StatusCode;
    if matches!(
        *status,
        StatusCode::TOO_MANY_REQUESTS
            | StatusCode::BAD_GATEWAY
            | StatusCode::SERVICE_UNAVAILABLE
            | StatusCode::GATEWAY_TIMEOUT
    ) {
        return true;
    }
    let body = body.to_ascii_lowercase();
    status.is_server_error() && (body.contains("server busy") || body.contains("try again"))
}

/// Removes every complete newline-terminated line from `buf` and returns them.
fn drain_lines(buf: &mut Vec<u8>) -> Vec<Vec<u8>> {
    let mut lines = Vec::new();
    while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
        let line: Vec<u8> = buf.drain(..=pos).collect();
        if line.iter().any(|b| !b.is_ascii_whitespace()) {
            lines.push(line);
        }
    }
    lines
}

/// An error chunk can still carry usage. Publish only that metadata before
/// returning the error; never expose its text or pending tools as a reply.
fn parse_line_observed<F>(line: &[u8], on_chunk: &mut F) -> AppResult<ChatChunk>
where
    F: FnMut(ChatChunk) -> AppResult<()>,
{
    let parsed = parse_line(line);
    if parsed.is_err()
        && let Ok(mut chunk) = serde_json::from_slice::<ChatChunk>(line)
        && chunk.error.is_some()
    {
        chunk.message = None;
        chunk.error = None;
        chunk.done = false;
        on_chunk(chunk)?;
    }
    parsed
}

fn parse_line(line: &[u8]) -> AppResult<ChatChunk> {
    let chunk: ChatChunk = serde_json::from_slice(line)
        .map_err(|e| AppError::Other(format!("bad chunk from Ollama: {e}")))?;
    if let Some(err) = &chunk.error {
        return Err(AppError::Other(err.clone()));
    }
    Ok(chunk)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_model_does_comes_from_ollama_when_it_says() {
        let list = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let image = advertised(&list(&["image"]));
        assert_eq!((image.chat, image.tools), (Some(false), Some(false)));
        let chat = advertised(&list(&["completion", "vision"]));
        assert_eq!(
            (chat.chat, chat.vision, chat.tools),
            (Some(true), Some(true), Some(false))
        );
        assert_eq!(advertised(&[]).chat, None);
        for name in [
            "unsloth/bge-small-en-v1.5-GGUF:F16",
            "someone/Qwen3-TTS:latest",
        ] {
            assert!(never_chats(name, None), "{name}");
        }
        assert!(never_chats("voice", Some("qwen3tts")));
        assert!(!never_chats("qwen4:latest", Some("qwen4_moe")));
    }

    #[test]
    fn transient_errors_are_retried_and_others_are_not() {
        use reqwest::StatusCode;
        let busy = "server busy, please try again.  maximum pending requests exceeded";
        assert!(is_transient(&StatusCode::SERVICE_UNAVAILABLE, busy));
        assert!(is_transient(&StatusCode::TOO_MANY_REQUESTS, ""));
        assert!(is_transient(&StatusCode::BAD_GATEWAY, ""));
        assert!(is_transient(
            &StatusCode::INTERNAL_SERVER_ERROR,
            "Server busy"
        ));
        assert!(!is_transient(
            &StatusCode::NOT_FOUND,
            "model \"x\" not found, try pulling it first"
        ));
        assert!(!is_transient(&StatusCode::BAD_REQUEST, "try again"));
        assert!(!is_transient(
            &StatusCode::INTERNAL_SERVER_ERROR,
            "llama runner process has terminated"
        ));
    }

    #[test]
    fn splits_partial_lines() {
        let mut buf = b"{\"a\":1}\n{\"b\"".to_vec();
        let lines = drain_lines(&mut buf);
        assert_eq!(lines.len(), 1);
        assert_eq!(buf, b"{\"b\"");
        buf.extend_from_slice(b":2}\n\n");
        assert_eq!(drain_lines(&mut buf).len(), 1);
        assert!(buf.is_empty());
    }

    #[test]
    fn parses_content_and_done() {
        let c = parse_line(
            br#"{"model":"x","message":{"role":"assistant","content":"Hi"},"done":false}"#,
        )
        .unwrap();
        assert_eq!(c.message.unwrap().content, "Hi");
        let d = parse_line(br#"{"model":"x","done":true,"eval_count":10,"eval_duration":1000}"#)
            .unwrap();
        assert!(d.done);
        assert_eq!(d.eval_count, Some(10));
        assert!(d.prompt_eval_count.is_none());
        assert!(d.done_reason.is_none());
    }

    #[test]
    fn parses_logprobs_and_tolerates_a_missing_or_odd_field() {
        let line = parse_line(
            br#"{"message":{"role":"assistant","content":"Hi"},"logprobs":[{"token":"Hi","logprob":-0.2,"bytes":[72,105],"top_logprobs":[{"token":"Hi","logprob":-0.2},{"token":"Hello","logprob":-2.4}]}],"done":false}"#,
        )
        .unwrap();
        let items = line.logprobs.as_ref().unwrap();
        assert_eq!(items[0].token, "Hi");
        assert_eq!(items[0].top_logprobs.len(), 2);
        let mut stats = TurnStats::default();
        stats.observe(&line);
        assert!(stats.saw_logprobs);
        assert_eq!(stats.wire_logprobs.len(), 1);

        let missing =
            parse_line(br#"{"message":{"role":"assistant","content":"Hi"},"done":false}"#).unwrap();
        assert!(missing.logprobs.is_none());
        let odd = parse_line(
            br#"{"message":{"role":"assistant","content":"Hi"},"logprobs":"nope","done":false}"#,
        )
        .unwrap();
        assert!(odd.logprobs.is_none());
        let empty = parse_line(br#"{"done":true,"logprobs":[]}"#).unwrap();
        assert!(empty.logprobs.as_ref().unwrap().is_empty());
    }

    #[test]
    fn parses_prompt_usage_and_done_reason() {
        let d = parse_line(
            br#"{"done":true,"done_reason":"length","prompt_eval_count":128,"prompt_eval_duration":200,"load_duration":300,"total_duration":9000,"eval_count":10,"eval_duration":1000}"#,
        )
        .unwrap();
        assert_eq!(d.done_reason.as_deref(), Some("length"));
        assert_eq!(d.prompt_eval_count, Some(128));
        assert_eq!(d.prompt_eval_duration, Some(200));
        assert_eq!(d.load_duration, Some(300));
        assert_eq!(d.total_duration, Some(9000));
        assert_eq!(d.eval_count, Some(10));
        let mut stats = TurnStats::default();
        stats.observe(&d);
        assert_eq!(stats.done_reason.as_deref(), Some("length"));
        assert_eq!(stats.prompt_eval_count, Some(128));
    }

    #[test]
    fn parses_tool_calls() {
        let c = parse_line(br#"{"message":{"role":"assistant","content":"","tool_calls":[{"function":{"index":0,"name":"read_file","arguments":{"path":"a.txt"}}}]},"done":false}"#).unwrap();
        let calls = c.message.unwrap().tool_calls.unwrap();
        assert_eq!(calls[0].function.name, "read_file");
        assert_eq!(calls[0].function.arguments["path"], "a.txt");
    }

    #[test]
    fn tool_result_serializes_tool_name() {
        let m = ChatMessage {
            tool_name: Some("read_file".into()),
            ..ChatMessage::text("tool", "x")
        };
        let v = serde_json::to_value(&m).unwrap();
        assert_eq!(v["tool_name"], "read_file");
        assert!(v.get("tool_calls").is_none());
    }

    #[test]
    fn surfaces_backend_errors() {
        assert!(parse_line(br#"{"error":"model not found"}"#).is_err());
    }

    /// Spins up a fake Ollama on a random port and checks that streaming
    /// stitches the chunks back together and stops at `done`.
    #[tokio::test]
    async fn streams_from_fake_server() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut req = [0u8; 4096];
            let _ = sock.read(&mut req).await.unwrap();
            let body = concat!(
                "{\"message\":{\"role\":\"assistant\",\"content\":\"Hel\"},\"done\":false}\n",
                "{\"message\":{\"role\":\"assistant\",\"content\":\"lo\"},\"done\":false}\n",
                "{\"done\":true,\"eval_count\":2,\"eval_duration\":1000000000}\n",
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });

        let client = Ollama::new(format!("http://{addr}"));
        let mut text = String::new();
        let mut done = false;
        let cancel = std::sync::atomic::AtomicBool::new(false);
        client
            .chat_stream(
                "m",
                &[],
                None,
                &crate::context::GenParams::default(),
                &cancel,
                |c| {
                    if let Some(m) = c.message {
                        text.push_str(&m.content);
                    }
                    done |= c.done;
                    Ok(())
                },
            )
            .await
            .unwrap();
        assert_eq!(text, "Hello");
        assert!(done);
    }

    /// The fake server returns the usage fields Ollama adds on the final chunk.
    #[tokio::test]
    async fn streams_usage_fields_from_fake_server() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut req = [0u8; 4096];
            let _ = sock.read(&mut req).await.unwrap();
            let body = concat!(
                "{\"message\":{\"role\":\"assistant\",\"content\":\"Hi\"},\"done\":false}\n",
                "{\"done\":true,\"done_reason\":\"stop\",\"prompt_eval_count\":40,\"prompt_eval_duration\":11,\"load_duration\":22,\"total_duration\":33,\"eval_count\":2,\"eval_duration\":44}\n",
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });
        let client = Ollama::new(format!("http://{addr}"));
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let mut stats = TurnStats::default();
        client
            .chat_stream(
                "m",
                &[],
                None,
                &crate::context::GenParams::default(),
                &cancel,
                |c| {
                    stats.observe(&c);
                    Ok(())
                },
            )
            .await
            .unwrap();
        assert_eq!(stats.done_reason.as_deref(), Some("stop"));
        assert_eq!(stats.prompt_eval_count, Some(40));
        assert_eq!(stats.prompt_eval_duration, Some(11));
        assert_eq!(stats.load_duration, Some(22));
        assert_eq!(stats.total_duration, Some(33));
        assert_eq!(stats.eval_count, Some(2));
        assert_eq!(stats.eval_duration, Some(44));
    }

    #[test]
    fn normalize_flags_broken_argument_json() {
        use serde_json::json;
        let mut ok = ToolCall::ok("read_file", json!("{\"path\":\"a.txt\"}"));
        ok.normalize();
        assert!(ok.parse_error.is_none());
        assert_eq!(ok.function.arguments["path"], "a.txt");

        let mut empty = ToolCall::ok("list_dir", json!("  "));
        empty.normalize();
        assert!(empty.parse_error.is_none());
        assert_eq!(empty.function.arguments, json!({}));

        let mut bad = ToolCall::ok("read_file", json!("{nope"));
        bad.normalize();
        assert!(bad.parse_error.as_ref().unwrap().contains("invalid JSON"));
        assert_eq!(bad.raw.as_deref(), Some("{nope"));
    }

    /// A server that accepts the request and then never replies. Stop must
    /// return without waiting out that stall.
    #[tokio::test]
    async fn cancel_aborts_a_stalled_request() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::Duration;
        use tokio::io::AsyncReadExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let _ = sock.read(&mut buf).await;
            tokio::time::sleep(Duration::from_secs(30)).await;
        });
        let client = Ollama::new(format!("http://{addr}"));
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(80)).await;
            flag.store(true, Ordering::SeqCst);
        });
        let started = std::time::Instant::now();
        let err = client
            .chat_stream(
                "m",
                &[],
                None,
                &crate::context::GenParams::default(),
                &cancel,
                |_| Ok(()),
            )
            .await
            .unwrap_err();
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "elapsed {:?}",
            started.elapsed()
        );
        assert!(err.to_string().contains("cancelled"));
    }

    #[tokio::test]
    async fn eof_requires_done_even_without_a_trailing_newline() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        for (body, valid) in [
            (
                "{\"message\":{\"role\":\"assistant\",\"content\":\"partial\"},\"done\":false}\n",
                false,
            ),
            (
                "{\"message\":{\"role\":\"assistant\",\"content\":\"partial\"},\"done\":false}",
                false,
            ),
            ("{\"done\":true,\"eval_count\":1}", true),
        ] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = [0u8; 4096];
                let _read = socket.read(&mut request).await.unwrap();
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            });
            let mut completed = false;
            let result = Ollama::new(format!("http://{addr}"))
                .chat_stream(
                    "m",
                    &[],
                    None,
                    &GenParams::default(),
                    &AtomicBool::new(false),
                    |chunk| {
                        completed |= chunk.done;
                        Ok(())
                    },
                )
                .await;
            assert_eq!(result.is_ok(), valid);
            assert_eq!(completed, valid);
            if !valid {
                assert!(
                    result
                        .unwrap_err()
                        .to_string()
                        .contains("before a done chunk")
                );
            }
        }
    }

    #[tokio::test]
    async fn error_body_is_bounded() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0u8; 4096];
            let _read = socket.read(&mut request).await.unwrap();
            let body = "x".repeat(32 * 1024);
            let response = format!(
                "HTTP/1.1 400 Bad Request\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(response.as_bytes()).await;
        });
        let response = reqwest::get(format!("http://{addr}")).await.unwrap();
        let body = read_error_body(response, &AtomicBool::new(false))
            .await
            .unwrap();
        assert!(body.ends_with(" [error body truncated]"));
        assert_eq!(body.len(), 16 * 1024 + " [error body truncated]".len());
    }

    #[tokio::test]
    async fn a_busy_server_is_retried_until_it_answers() {
        use std::sync::atomic::AtomicBool;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let busy = "server busy, please try again.";
            let ok = "{\"message\":{\"role\":\"assistant\",\"content\":\"hi\"},\"done\":true}\n";
            for reply in [(503, busy), (200, ok)] {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 4096];
                let _ = sock.read(&mut buf).await;
                let head = format!(
                    "HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    reply.0,
                    reply.1.len()
                );
                sock.write_all(head.as_bytes()).await.unwrap();
                sock.write_all(reply.1.as_bytes()).await.unwrap();
                sock.shutdown().await.unwrap();
            }
        });
        let client = Ollama::new(format!("http://{addr}"));
        let cancel = AtomicBool::new(false);
        let mut text = String::new();
        client
            .chat_stream(
                "m",
                &[],
                None,
                &crate::context::GenParams::default(),
                &cancel,
                |c| {
                    if let Some(m) = c.message {
                        text.push_str(&m.content);
                    }
                    Ok(())
                },
            )
            .await
            .unwrap();
        assert_eq!(text, "hi");
    }

    #[test]
    fn keep_alive_serializes_as_a_duration_or_a_number() {
        let duration = KeepAlive::Duration("15m".into());
        let forever = KeepAlive::Seconds(-1);
        let with_duration = chat_json(Some(&duration));
        assert_eq!(with_duration["keep_alive"], "15m");
        assert_eq!(with_duration["options"]["num_ctx"], 8192);
        assert!(with_duration.get("tools").is_none());
        assert!(with_duration["options"].get("temperature").is_none());

        let with_forever = chat_json(Some(&forever));
        assert_eq!(with_forever["keep_alive"], -1);

        let omitted = chat_json(None);
        assert!(omitted.get("keep_alive").is_none());
        assert!(omitted.get("logprobs").is_none());
        assert!(omitted.get("top_logprobs").is_none());
        assert!(omitted["options"].get("top_p").is_none());
        assert!(omitted["options"].get("top_k").is_none());
        assert!(omitted["options"].get("seed").is_none());
        assert!(omitted["options"].get("num_predict").is_none());
    }

    #[test]
    fn sampling_options_are_serialized_when_set() {
        let body = serde_json::to_value(&ChatRequest {
            model: "m",
            messages: &[],
            stream: true,
            tools: None,
            think: Some(true),
            keep_alive: None,
            logprobs: true,
            top_logprobs: Some(crate::tokens::TOP_LOGPROBS),
            format: None,
            options: ChatOptions {
                num_ctx: 4096,
                temperature: Some(0.2),
                top_p: Some(0.9),
                top_k: Some(40),
                seed: Some(7),
                num_predict: Some(128),
            },
        })
        .unwrap();
        // f32 does not round-trip through JSON as the same bits as an f64 literal.
        let close = |value: &serde_json::Value, expected: f64| {
            let got = value.as_f64().expect("number");
            assert!((got - expected).abs() < 1e-5, "{got} vs {expected}");
        };
        close(&body["options"]["top_p"], 0.9);
        assert_eq!(body["options"]["top_k"], 40);
        assert_eq!(body["options"]["seed"], 7);
        assert_eq!(body["options"]["num_predict"], 128);
        close(&body["options"]["temperature"], 0.2);
        assert_eq!(body["think"], true);
        assert_eq!(body["logprobs"], true);
        assert_eq!(body["top_logprobs"], 5);
    }

    fn chat_json(keep_alive: Option<&KeepAlive>) -> Value {
        serde_json::to_value(&ChatRequest {
            model: "m",
            messages: &[],
            stream: true,
            tools: None,
            think: None,
            keep_alive,
            logprobs: false,
            top_logprobs: None,
            format: None,
            options: ChatOptions {
                num_ctx: 8192,
                temperature: None,
                top_p: None,
                top_k: None,
                seed: None,
                num_predict: None,
            },
        })
        .unwrap()
    }

    #[test]
    fn parses_ps_and_ignores_unknown_fields() {
        let models = parse_ps(
            r#"{"models":[{"name":"qwen2.5:7b","model":"qwen2.5:7b","size":4000000000,"size_vram":3800000000,"expires_at":"2026-12-11T01:00:00Z","digest":"abc","details":{"parameter_size":"7B"}}]}"#,
        )
        .unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].name, "qwen2.5:7b");
        assert_eq!(models[0].size, 4_000_000_000);
        assert_eq!(models[0].size_vram, 3_800_000_000);
        assert_eq!(
            models[0].expires_at.as_deref(),
            Some("2026-12-11T01:00:00Z")
        );

        let from_model_field =
            parse_ps(r#"{"models":[{"model":"llama3:latest","size":10}]}"#).unwrap();
        assert_eq!(from_model_field[0].name, "llama3:latest");
        assert_eq!(from_model_field[0].size_vram, 0);
        assert!(from_model_field[0].expires_at.is_none());

        assert!(parse_ps("{}").unwrap().is_empty());
        assert!(parse_ps(r#"{"models":[{"size":1}]}"#).unwrap().is_empty());
        assert!(parse_ps("not json").is_err());
    }

    #[test]
    fn classifies_vram_fit_at_the_boundaries() {
        let gb = 1024u64 * 1024 * 1024;
        let budget = 16 * gb;
        assert_eq!(classify_fit(4 * gb, budget), VramFit::Fits);
        assert_eq!(classify_fit(budget * 75 / 100 - 1, budget), VramFit::Fits);
        assert_eq!(classify_fit(budget * 75 / 100, budget), VramFit::Tight);
        assert_eq!(classify_fit(budget - 1, budget), VramFit::Tight);
        assert_eq!(classify_fit(budget, budget), VramFit::Spill);
        assert_eq!(classify_fit(budget + gb, budget), VramFit::Spill);
        assert_eq!(classify_fit(1, 0), VramFit::Spill);
    }

    #[test]
    fn keep_alive_and_budget_settings_parse() {
        assert_eq!(
            keep_alive_from_setting(None),
            KeepAlive::Duration("15m".into())
        );
        assert_eq!(
            keep_alive_from_setting(Some("10m")),
            KeepAlive::Duration("10m".into())
        );
        assert_eq!(
            keep_alive_from_setting(Some("30M")),
            KeepAlive::Duration("30m".into())
        );
        assert_eq!(keep_alive_from_setting(Some("-1")), KeepAlive::Seconds(-1));
        assert_eq!(
            keep_alive_from_setting(Some("nope")),
            KeepAlive::Duration("15m".into())
        );
        assert!(validate_keep_alive("15m").is_ok());
        assert!(validate_keep_alive("-1").is_ok());
        assert!(validate_keep_alive("0m").is_err());
        assert!(validate_keep_alive("15").is_err());

        assert!(validate_vram_budget("auto").is_ok());
        assert!(validate_vram_budget("16").is_ok());
        assert!(validate_vram_budget("7.5").is_ok());
        assert!(validate_vram_budget("0").is_err());
        assert!(validate_vram_budget("lots").is_err());

        assert_eq!(budget_bytes("auto", None), None);
        assert_eq!(
            budget_bytes("auto", Some(8 * 1024 * 1024 * 1024)),
            Some(8 * 1024 * 1024 * 1024)
        );
        assert_eq!(budget_bytes("16", Some(1)), Some(16 * 1024 * 1024 * 1024));
        assert_eq!(budget_bytes("", None), None);
    }

    #[test]
    fn model_names_match_with_or_without_latest() {
        assert!(same_model("llama3", "llama3:latest"));
        assert!(same_model("llama3:latest", "llama3"));
        assert!(same_model("qwen2.5:7b", "qwen2.5:7b"));
        assert!(!same_model("qwen2.5:7b", "qwen2.5:14b"));
        assert!(!same_model("", "llama3"));
    }

    #[test]
    fn parses_sysfs_vram_and_unified_memory_share() {
        assert_eq!(parse_vram_sysfs("17179869184\n"), Some(17_179_869_184));
        assert_eq!(parse_vram_sysfs("0\n"), None);
        assert_eq!(parse_vram_sysfs("nope"), None);
        assert_eq!(
            unified_budget(24 * 1024 * 1024 * 1024),
            16 * 1024 * 1024 * 1024
        );
        assert_eq!(bytes_to_gb(16 * 1024 * 1024 * 1024), 16.0);
        let _ = detect_vram_bytes();
    }

    #[test]
    fn parses_ollama_show_modelfile_template_and_architecture() {
        let body = include_str!("../fixtures/ollama_show.json");
        let show = parse_show(body).unwrap();
        assert!(show.modelfile.contains("PARAMETER temperature"));
        assert!(show.template.contains("<|im_start|>system"));
        assert_eq!(show.parameters, "temperature 0.7");
        assert_eq!(show.family.as_deref(), Some("qwen2"));
        assert_eq!(show.families, vec!["qwen2".to_string()]);
        assert_eq!(show.parameter_size.as_deref(), Some("7.6B"));
        assert_eq!(show.quantization.as_deref(), Some("Q4_K_M"));
        assert_eq!(show.format.as_deref(), Some("gguf"));
        assert_eq!(show.parameter_count, Some(7_615_616_512));
        assert_eq!(show.context_length, Some(32_768));
        assert_eq!(show.architecture.as_deref(), Some("qwen2"));
        assert_eq!(show.embedding_length, Some(3584));
        assert_eq!(show.block_count, Some(28));
        assert!(show.capabilities.iter().any(|c| c == "tools"));
        assert_eq!(show.license.as_deref(), Some("Apache 2.0"));
    }

    #[test]
    fn show_and_pull_errors_are_explicit() {
        let err = parse_show(r#"{"error":"model 'missing' not found"}"#).unwrap_err();
        assert!(err.to_string().contains("not found"), "{err}");
        assert!(parse_show("not json").is_err());
        let line =
            parse_pull_line(r#"{"status":"downloading","completed":50,"total":100}"#).unwrap();
        assert_eq!(line.status, "downloading");
        assert_eq!(line.completed, Some(50));
        assert_eq!(line.total, Some(100));
        assert!(!line.done);
        assert!(parse_pull_line(r#"{"status":"success"}"#).unwrap().done);
        let err = parse_pull_line(r#"{"error":"disk full"}"#).unwrap_err();
        assert!(err.to_string().contains("disk full"), "{err}");
    }

    #[test]
    fn pull_errors_map_to_a_next_step_and_keep_the_raw_text() {
        let cases = [
            (
                r#"pull model manifest: 400: {"error":"Repository is not GGUF or is not compatible with llama.cpp"}"#,
                "not a GGUF build",
                "GGUF version",
            ),
            (
                r#"pull model manifest: 404: {"error":"The requested URL returned error: 404"}"#,
                "could not find",
                "still published",
            ),
            (
                "model 'hf.co/missing/repo' not found",
                "could not find",
                "still published",
            ),
            (
                "write /Users/me/.ollama/models/blobs/sha256-abc: no space left on device",
                "not enough free disk",
                "Free some space",
            ),
            (
                r#"pull model manifest: 401: {"error":"Invalid username or password."}"#,
                "gated",
                "sign in to Hugging Face",
            ),
            (
                "pull model manifest: 403: {\"error\":\"Access to model org/name is restricted and you are not in the authorized list.\"}",
                "gated",
                "sign in to Hugging Face",
            ),
            (
                "Could not reach Ollama at http://127.0.0.1:11434 to install qwen: connection refused",
                "could not reach Ollama",
                "Ollama is running",
            ),
            (
                "something unexpected from the server",
                "could not install",
                "what Ollama sent back",
            ),
        ];
        for (raw, message, next) in cases {
            let explained = explain_pull_error(raw);
            assert!(
                explained
                    .message
                    .to_ascii_lowercase()
                    .contains(&message.to_ascii_lowercase()),
                "{raw} -> {}",
                explained.message
            );
            assert!(explained.next.contains(next), "{raw} -> {}", explained.next);
            let formatted = explained.format();
            assert!(formatted.contains("Details:\n"));
            assert!(formatted.contains(raw));
        }
    }

    #[tokio::test]
    async fn pull_from_a_fake_server_rewrites_a_non_gguf_manifest_error() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await.unwrap();
            let body = r#"{"error":"Repository is not GGUF or is not compatible with llama.cpp"}"#;
            let resp = format!(
                "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });
        let client = Ollama::new(format!("http://{addr}"));
        let err = client
            .pull("hf.co/deepseek-ai/DeepSeek-V3.2", |_| Ok(()))
            .await
            .unwrap_err();
        let text = err.to_string();
        assert!(text.contains("not a GGUF build"), "{text}");
        assert!(text.contains("Details:"));
        assert!(text.contains("not compatible with llama.cpp"), "{text}");
    }

    /// Answers each request in turn with a status, and keeps what was asked.
    async fn answering(
        statuses: &'static [&'static str],
    ) -> (String, tokio::task::JoinHandle<Vec<String>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let asked = tokio::spawn(async move {
            let mut asked = Vec::new();
            for status in statuses {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut req = String::new();
                while !req.ends_with('}') {
                    let mut buf = [0u8; 4096];
                    let n = sock.read(&mut buf).await.unwrap();
                    assert!(n > 0, "cut short: {req}");
                    req.push_str(&String::from_utf8_lossy(&buf[..n]));
                }
                asked.push(req);
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
            asked
        });
        (url, asked)
    }

    #[tokio::test]
    async fn delete_unloads_first_and_takes_gone_for_done() {
        let (url, asked) = answering(&["200 OK", "200 OK"]).await;
        Ollama::new(url).delete("gemma3:4b").await.unwrap();
        let asked = asked.await.unwrap();
        assert!(asked[0].starts_with("POST /api/generate"));
        assert!(asked[0].contains(r#""keep_alive":0"#));
        assert!(asked[1].starts_with("DELETE /api/delete"));
        assert!(asked[1].contains(r#""model":"gemma3:4b""#));

        let (url, _) = answering(&["404 Not Found", "404 Not Found"]).await;
        Ollama::new(url).delete("gone").await.unwrap();
        let (url, _) = answering(&["200 OK", "500 Internal Server Error"]).await;
        let err = Ollama::new(url).delete("m").await.unwrap_err();
        assert!(err.to_string().contains("couldn't delete m"), "{err}");
    }

    /// The chat POST carries keep_alive so a later step does not reload the model.
    #[tokio::test]
    async fn chat_request_sends_keep_alive() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let seen2 = seen.clone();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 8192];
            let n = sock.read(&mut buf).await.unwrap();
            *seen2.lock().unwrap() = String::from_utf8_lossy(&buf[..n]).into_owned();
            let body = "{\"done\":true}\n";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });
        let client = Ollama::new(format!("http://{addr}"));
        let params = crate::context::GenParams {
            keep_alive: Some(KeepAlive::Duration("30m".into())),
            ..crate::context::GenParams::default()
        };
        let cancel = std::sync::atomic::AtomicBool::new(false);
        client
            .chat_stream("m", &[], None, &params, &cancel, |_| Ok(()))
            .await
            .unwrap();
        let req = seen.lock().unwrap().clone();
        assert!(req.contains("\"keep_alive\":\"30m\""), "{req}");
    }

    fn http_reply(status: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    /// The fake Ollama used by the agent tests, extended to emit logprobs.
    #[tokio::test]
    async fn fake_server_emits_logprobs() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let seen2 = seen.clone();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 8192];
            let n = sock.read(&mut buf).await.unwrap();
            *seen2.lock().unwrap() = String::from_utf8_lossy(&buf[..n]).into_owned();
            let body = concat!(
                "{\"message\":{\"role\":\"assistant\",\"content\":\"Hi\"},\"logprobs\":[{\"token\":\"Hi\",\"logprob\":-0.25,\"top_logprobs\":[{\"token\":\"Hi\",\"logprob\":-0.25},{\"token\":\"Hello\",\"logprob\":-2.1}]}],\"done\":false}\n",
                "{\"done\":true,\"done_reason\":\"stop\",\"prompt_eval_count\":12,\"eval_count\":1,\"eval_duration\":1000}\n",
            );
            sock.write_all(http_reply("200 OK", body).as_bytes())
                .await
                .unwrap();
        });
        let client = Ollama::new(format!("http://{addr}"));
        let mut stats = TurnStats::default();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        client
            .chat_stream(
                "m",
                &[],
                None,
                &crate::context::GenParams::default(),
                &cancel,
                |chunk| {
                    stats.observe(&chunk);
                    Ok(())
                },
            )
            .await
            .unwrap();
        let req = seen.lock().unwrap().clone();
        assert!(req.contains("\"logprobs\":true"), "{req}");
        assert!(req.contains("\"top_logprobs\":5"), "{req}");
        assert!(stats.saw_logprobs);
        assert_eq!(stats.wire_logprobs.len(), 1);
        assert_eq!(stats.wire_logprobs[0].token, "Hi");
        assert_eq!(stats.wire_logprobs[0].top_logprobs.len(), 2);
        assert_eq!(stats.prompt_eval_count, Some(12));
        assert_eq!(stats.done_reason.as_deref(), Some("stop"));
    }

    #[tokio::test]
    async fn fake_server_without_logprobs_is_a_clean_miss_and_a_refusal_retries() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let seen2 = seen.clone();
        tokio::spawn(async move {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 8192];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                let refused = req.contains("\"logprobs\":true");
                seen2.lock().unwrap().push(req);
                let (status, body) = if refused {
                    ("400 Bad Request", "{\"error\":\"unknown field logprobs\"}")
                } else {
                    (
                        "200 OK",
                        "{\"message\":{\"role\":\"assistant\",\"content\":\"Ok\"},\"done\":true}\n",
                    )
                };
                let _ = sock.write_all(http_reply(status, body).as_bytes()).await;
                if !refused {
                    break;
                }
            }
        });
        let client = Ollama::new(format!("http://{addr}"));
        let mut text = String::new();
        let mut stats = TurnStats::default();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        client
            .chat_stream(
                "m",
                &[],
                None,
                &crate::context::GenParams::default(),
                &cancel,
                |chunk| {
                    stats.observe(&chunk);
                    if let Some(message) = chunk.message {
                        text.push_str(&message.content);
                    }
                    Ok(())
                },
            )
            .await
            .unwrap();
        assert_eq!(text, "Ok");
        assert!(!stats.saw_logprobs);
        let requests = seen.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[0].contains("\"logprobs\":true"));
        assert!(!requests[1].contains("logprobs"), "{}", requests[1]);
    }

    #[test]
    fn embedding_selection_prefers_capabilities_then_names() {
        let models = vec![
            CatalogModel {
                name: "llama3".into(),
                capabilities: vec!["completion".into()],
            },
            CatalogModel {
                name: "custom-vectors".into(),
                capabilities: vec!["embedding".into()],
            },
            CatalogModel {
                name: "nomic-embed-text:latest".into(),
                capabilities: vec![],
            },
        ];
        assert_eq!(
            select_embedders(&models),
            vec![
                "custom-vectors".to_string(),
                "nomic-embed-text:latest".to_string()
            ]
        );
        let unnamed = vec![CatalogModel {
            name: "mxbai-embed-large".into(),
            capabilities: vec![],
        }];
        assert_eq!(
            select_embedders(&unnamed),
            vec!["mxbai-embed-large".to_string()]
        );
        assert!(is_embedding_capability(&["embedding".into()]));
        assert!(!is_embedding_capability(&["completion".into()]));
        assert!(!name_looks_like_embedder("llama3:latest"));
        assert!(parse_embeddings(r#"{"embeddings":[[0.1,0.2]]}"#).unwrap()[0].len() == 2);
        assert!(parse_embeddings(r#"{"embeddings":[]}"#).unwrap().is_empty());
        assert!(parse_embeddings(r#"{"error":"model not found"}"#).is_err());
        assert!(parse_embeddings("{}").is_err());
        assert_eq!(
            parse_show_capabilities(r#"{"capabilities":["embedding"]}"#).unwrap(),
            vec!["embedding".to_string()]
        );
        assert!(validate_embedding_model("nomic-embed-text").is_ok());
        assert!(validate_embedding_model("has space").is_err());
    }

    #[tokio::test]
    async fn embedding_models_asks_show_when_tags_omit_capabilities() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let body = if req.contains("/api/show") {
                        r#"{"capabilities":["embedding"]}"#
                    } else {
                        r#"{"models":[{"name":"odd-model","capabilities":[]}]}"#
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                });
            }
        });
        let client = Ollama::new(format!("http://{addr}"));
        let names = client.embedding_models().await.unwrap();
        assert_eq!(names, vec!["odd-model".to_string()]);
        let vectors = client
            .embed(
                "odd-model",
                &["hello".into()],
                Some(&KeepAlive::Duration("5m".into())),
            )
            .await;
        // The one-shot server above answers /api/embed with the tags payload, which has no vectors.
        assert!(vectors.is_err());
    }
}
