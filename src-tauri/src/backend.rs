//! Model backends. Ollama speaks its own API; LM Studio, MLX (`mlx_lm.server`)
//! and anything else OpenAI-compatible go through `openai.rs`. Models are
//! addressed as `<backend id>::<model name>` so one picker can span them all.

use futures_util::future::join_all;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db;
use crate::error::AppResult;
use crate::ollama::{self, ChatChunk, ChatMessage, Ollama};
use crate::openai::OpenAiCompat;

const SETTING_BACKENDS: &str = "backends";
const LEGACY_OLLAMA_URL: &str = "ollama_base_url";
pub const KEY_SEP: &str = "::";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Ollama,
    /// Any server with OpenAI's `/models` and `/chat/completions`.
    OpenAi,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendConfig {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub base_url: String,
    #[serde(default)]
    pub api_key: Option<String>,
    pub enabled: bool,
    /// Built-in presets can be edited and disabled but not removed.
    #[serde(default)]
    pub builtin: bool,
}

fn defaults(ollama_url: Option<String>) -> Vec<BackendConfig> {
    vec![
        BackendConfig {
            id: "ollama".into(),
            name: "Ollama".into(),
            kind: Kind::Ollama,
            base_url: ollama_url.unwrap_or_else(|| ollama::DEFAULT_BASE_URL.into()),
            api_key: None,
            enabled: true,
            builtin: true,
        },
        BackendConfig {
            id: "lmstudio".into(),
            name: "LM Studio".into(),
            kind: Kind::OpenAi,
            base_url: "http://localhost:1234/v1".into(),
            api_key: None,
            enabled: true,
            builtin: true,
        },
        BackendConfig {
            id: "mlx".into(),
            name: "MLX".into(),
            kind: Kind::OpenAi,
            base_url: "http://localhost:8080/v1".into(),
            api_key: None,
            enabled: true,
            builtin: true,
        },
    ]
}

pub fn load(conn: &Connection) -> AppResult<Vec<BackendConfig>> {
    if let Some(json) = db::get_setting(conn, SETTING_BACKENDS)?
        && let Ok(list) = serde_json::from_str(&json)
    {
        return Ok(list);
    }
    Ok(defaults(db::get_setting(conn, LEGACY_OLLAMA_URL)?))
}

pub fn save(conn: &Connection, list: &[BackendConfig]) -> AppResult<()> {
    let json = serde_json::to_string(list).unwrap_or_default();
    db::set_setting(conn, SETTING_BACKENDS, &json)
}

/// Splits `backend::model`. Keys saved before backends existed are Ollama models.
pub fn split_key(key: &str) -> (&str, &str) {
    key.split_once(KEY_SEP).unwrap_or(("ollama", key))
}

pub enum Client {
    Ollama(Ollama),
    OpenAi(OpenAiCompat),
}

impl Client {
    pub fn for_config(c: &BackendConfig) -> Self {
        match c.kind {
            Kind::Ollama => Client::Ollama(Ollama::new(&c.base_url)),
            Kind::OpenAi => Client::OpenAi(OpenAiCompat::new(&c.base_url, c.api_key.clone())),
        }
    }

    pub async fn chat_stream<F>(
        &self,
        model: &str,
        messages: &[ChatMessage],
        tools: Option<&[Value]>,
        params: &crate::context::GenParams,
        cancel: &std::sync::atomic::AtomicBool,
        on_chunk: F,
    ) -> AppResult<()>
    where
        F: FnMut(ChatChunk) -> AppResult<()>,
    {
        match self {
            Client::Ollama(c) => {
                c.chat_stream(model, messages, tools, params, cancel, on_chunk)
                    .await
            }
            Client::OpenAi(c) => {
                c.chat_stream(model, messages, tools, params, cancel, on_chunk)
                    .await
            }
        }
    }

    async fn list_models(&self) -> AppResult<Vec<ollama::ModelInfo>> {
        match self {
            Client::Ollama(c) => c.list_models().await,
            Client::OpenAi(c) => c.list_models().await,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelEntry {
    /// `backend::model`, what the UI and conversations store.
    pub key: String,
    pub name: String,
    pub backend_id: String,
    pub backend_name: String,
    pub size: u64,
    pub parameter_size: Option<String>,
    pub quantization: Option<String>,
    /// True when this Ollama model is currently loaded in memory.
    pub loaded: bool,
    /// Bytes of the loaded copy that Ollama reports are in VRAM.
    pub size_vram: Option<u64>,
    /// When Ollama plans to unload the model. Null when it is not loaded.
    pub expires_at: Option<String>,
    /// How `size` compares with the configured VRAM budget. Null for non-Ollama
    /// models and when no budget is known.
    pub fit: Option<ollama::VramFit>,
    /// Ollama's `modified_at` for this model, when the server sent one.
    pub modified_at: Option<String>,
    /// Model family from the server, used to group the library.
    pub family: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unreachable {
    pub backend_name: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelList {
    pub models: Vec<ModelEntry>,
    pub unreachable: Vec<Unreachable>,
}

/// Asks every enabled backend for its models at once. A backend that isn't
/// running is reported, not treated as an error.
pub async fn list_all(configs: Vec<BackendConfig>) -> ModelList {
    let enabled: Vec<BackendConfig> = configs.into_iter().filter(|c| c.enabled).collect();
    let results = join_all(
        enabled
            .iter()
            .map(|c| async move { Client::for_config(c).list_models().await }),
    )
    .await;
    let mut out = ModelList {
        models: Vec::new(),
        unreachable: Vec::new(),
    };
    for (cfg, res) in enabled.iter().zip(results) {
        match res {
            Ok(models) => out.models.extend(models.into_iter().map(|m| ModelEntry {
                key: format!("{}{KEY_SEP}{}", cfg.id, m.name),
                name: m.name,
                backend_id: cfg.id.clone(),
                backend_name: cfg.name.clone(),
                size: m.size,
                parameter_size: m.parameter_size,
                quantization: m.quantization,
                loaded: false,
                size_vram: None,
                expires_at: None,
                fit: None,
                modified_at: m.modified_at,
                family: m.family,
            })),
            Err(e) => out.unreachable.push(Unreachable {
                backend_name: cfg.name.clone(),
                error: e.to_string(),
            }),
        }
    }
    out
}

/// Marks Ollama models that are loaded and classifies each against the VRAM budget.
/// Other backends are left without a loaded flag or a fit, so the picker can hide both.
pub fn annotate_runtime(
    list: &mut ModelList,
    ollama_ids: &std::collections::HashSet<String>,
    running: &[(String, ollama::RunningModel)],
    budget: Option<u64>,
) {
    for entry in &mut list.models {
        entry.loaded = false;
        entry.size_vram = None;
        entry.expires_at = None;
        entry.fit = None;
        if !ollama_ids.contains(&entry.backend_id) {
            continue;
        }
        if let Some((_, live)) = running.iter().find(|(id, live)| {
            id == &entry.backend_id && ollama::same_model(&entry.name, &live.name)
        }) {
            entry.loaded = true;
            entry.size_vram = Some(live.size_vram);
            entry.expires_at = live.expires_at.clone();
        }
        if let Some(budget) = budget.filter(|n| *n > 0)
            && entry.size > 0
        {
            entry.fit = Some(ollama::classify_fit(entry.size, budget));
        }
    }
}

/// Whether an error means "this model/server can't do native tool calls".
pub fn is_tools_unsupported(err: &crate::error::AppError) -> bool {
    let s = err.to_string().to_ascii_lowercase();
    s.contains("does not support tools")
        || (s.contains("tool") && (s.contains("not supported") || s.contains("unsupported")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AppError;

    #[test]
    fn keys() {
        assert_eq!(
            split_key("lmstudio::qwen/qwen3-8b"),
            ("lmstudio", "qwen/qwen3-8b")
        );
        assert_eq!(split_key("llama3.1:8b"), ("ollama", "llama3.1:8b"));
    }

    #[test]
    fn defaults_carry_old_ollama_url() {
        let conn = db::open_in_memory().unwrap();
        db::set_setting(&conn, LEGACY_OLLAMA_URL, "http://box:11434").unwrap();
        let list = load(&conn).unwrap();
        assert_eq!(list[0].base_url, "http://box:11434");
        assert_eq!(list.len(), 3);
        let mut edited = list.clone();
        edited[1].enabled = false;
        save(&conn, &edited).unwrap();
        assert_eq!(load(&conn).unwrap(), edited);
    }

    #[test]
    fn detects_unsupported_tools() {
        assert!(is_tools_unsupported(&AppError::Other(
            "Ollama returned 400: registry.ollama.ai/library/gemma:2b does not support tools"
                .into()
        )));
        assert!(is_tools_unsupported(&AppError::Other(
            "tool calling is not supported for this model".into()
        )));
        assert!(!is_tools_unsupported(&AppError::Other(
            "model not found".into()
        )));
    }

    #[tokio::test]
    async fn unreachable_backends_are_reported_not_fatal() {
        let list = list_all(vec![BackendConfig {
            id: "x".into(),
            name: "Nowhere".into(),
            kind: Kind::OpenAi,
            base_url: "http://127.0.0.1:9/v1".into(),
            api_key: None,
            enabled: true,
            builtin: false,
        }])
        .await;
        assert!(list.models.is_empty());
        assert_eq!(list.unreachable[0].backend_name, "Nowhere");
    }

    fn entry(backend: &str, name: &str, size: u64) -> ModelEntry {
        ModelEntry {
            key: format!("{backend}::{name}"),
            name: name.into(),
            backend_id: backend.into(),
            backend_name: backend.into(),
            size,
            parameter_size: None,
            quantization: None,
            loaded: false,
            size_vram: None,
            expires_at: None,
            fit: None,
            modified_at: None,
            family: None,
        }
    }

    #[test]
    fn annotates_loaded_ollama_models_and_leaves_other_backends_alone() {
        let gb = 1024u64 * 1024 * 1024;
        let mut list = ModelList {
            models: vec![
                entry("ollama", "qwen2.5:7b", 4 * gb),
                entry("ollama", "llama3", 20 * gb),
                entry("ollama", "tiny", 0),
                entry("lmstudio", "qwen2.5:7b", 4 * gb),
            ],
            unreachable: Vec::new(),
        };
        let ids = std::collections::HashSet::from(["ollama".to_string()]);
        let running = [(
            "ollama".into(),
            ollama::RunningModel {
                name: "llama3:latest".into(),
                size: 20 * gb,
                size_vram: 12 * gb,
                expires_at: Some("2026-12-11T01:00:00Z".into()),
            },
        )];
        annotate_runtime(&mut list, &ids, &running, Some(16 * gb));
        assert!(!list.models[0].loaded);
        assert_eq!(list.models[0].fit, Some(ollama::VramFit::Fits));
        assert!(list.models[1].loaded);
        assert_eq!(list.models[1].size_vram, Some(12 * gb));
        assert_eq!(
            list.models[1].expires_at.as_deref(),
            Some("2026-12-11T01:00:00Z")
        );
        assert_eq!(list.models[1].fit, Some(ollama::VramFit::Spill));
        assert!(list.models[2].fit.is_none(), "unknown size has no fit");
        assert!(!list.models[3].loaded);
        assert!(list.models[3].fit.is_none());

        annotate_runtime(&mut list, &ids, &[], None);
        assert!(list.models.iter().all(|m| !m.loaded && m.fit.is_none()));
    }
}
