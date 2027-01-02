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
use crate::place::{self, Place};

const SETTING_BACKENDS: &str = "backends";
const LEGACY_OLLAMA_URL: &str = "ollama_base_url";
pub const KEY_SEP: &str = "::";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Ollama,
    /// Any server with OpenAI's `/models` and `/chat/completions`.
    OpenAi,
    /// OMLX uses the OpenAI transport with capability-aware discovery.
    Omlx,
    /// The built-in llama.cpp engine (llamaengine.rs). Its address is its own.
    Engine,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendConfig {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub base_url: String,
    /// A key on its way in: typed in Settings, or saved here by an older
    /// version. [`save`] and [`load`] move it to the Keychain.
    #[serde(default)]
    pub api_key: Option<String>,
    /// The Keychain account that holds this server's key.
    #[serde(default)]
    pub key_ref: Option<String>,
    pub enabled: bool,
    /// Built-in presets can be edited and disabled but not removed.
    #[serde(default)]
    pub builtin: bool,
    /// The person lets Outrein use this server by itself although it isn't on
    /// this Mac: Auto may pick it, and work nobody is watching may use it.
    #[serde(default)]
    pub auto: bool,
    /// Set for a cloud provider the person connected (hosted.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hosted: Option<crate::hosted::Hosted>,
}

impl BackendConfig {
    /// The models run on this Mac, so its memory is what limits them.
    pub fn is_on_this_mac(&self) -> bool {
        place::of_server(self) == Place::ThisMac
    }

    /// Whether Outrein may use this server without being asked each time.
    /// Never a provider that charges for it.
    fn may_use_by_itself(&self) -> bool {
        self.is_on_this_mac() || (self.auto && self.hosted.is_none())
    }

    pub(crate) fn key(&self) -> Option<String> {
        let typed = self.api_key.clone().filter(|k| !k.trim().is_empty());
        typed.or_else(|| crate::secrets::get(self.key_ref.as_deref()?))
    }
}

/// Why Auto leaves a model alone: using it would send the chat off this Mac.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Away {
    /// Its server is another computer, and nobody has let Auto use it.
    Server,
    /// Ollama passes it on to a cloud, whichever computer Ollama is on.
    Cloud,
}

fn away(cfg: &BackendConfig, model: &ollama::ModelInfo) -> Option<Away> {
    if model.cloud || ollama::named_as_cloud(&model.name) {
        Some(Away::Cloud)
    } else if cfg.may_use_by_itself() {
        None
    } else {
        Some(Away::Server)
    }
}

fn omlx_preset() -> BackendConfig {
    BackendConfig {
        id: "omlx".into(),
        name: "OMLX".into(),
        kind: Kind::Omlx,
        base_url: "http://localhost:8000/v1".into(),
        api_key: None,
        key_ref: None,
        enabled: false,
        builtin: true,
        auto: false,
        hosted: None,
    }
}

fn engine_preset() -> BackendConfig {
    BackendConfig {
        id: crate::llamaengine::BACKEND_ID.into(),
        name: "Built-in".into(),
        kind: Kind::Engine,
        base_url: String::new(),
        api_key: None,
        key_ref: None,
        enabled: true,
        builtin: true,
        auto: false,
        hosted: None,
    }
}

/// Names of the built-in model-server presets, for the user guide.
pub fn builtin_labels() -> Vec<String> {
    defaults(None)
        .into_iter()
        .map(|config| config.name)
        .collect()
}

fn defaults(ollama_url: Option<String>) -> Vec<BackendConfig> {
    vec![
        engine_preset(),
        BackendConfig {
            id: "ollama".into(),
            name: "Ollama".into(),
            kind: Kind::Ollama,
            base_url: ollama_url.unwrap_or_else(|| ollama::DEFAULT_BASE_URL.into()),
            api_key: None,
            key_ref: None,
            enabled: true,
            builtin: true,
            auto: false,
            hosted: None,
        },
        BackendConfig {
            id: "lmstudio".into(),
            name: "LM Studio".into(),
            kind: Kind::OpenAi,
            base_url: "http://localhost:1234/v1".into(),
            api_key: None,
            key_ref: None,
            enabled: true,
            builtin: true,
            auto: false,
            hosted: None,
        },
        BackendConfig {
            id: "mlx".into(),
            name: "MLX".into(),
            kind: Kind::OpenAi,
            base_url: "http://localhost:8080/v1".into(),
            api_key: None,
            key_ref: None,
            enabled: true,
            builtin: true,
            auto: false,
            hosted: None,
        },
        omlx_preset(),
    ]
}

pub fn load(conn: &Connection) -> AppResult<Vec<BackendConfig>> {
    if let Some(json) = db::get_setting(conn, SETTING_BACKENDS)?
        && let Ok(mut list) = serde_json::from_str::<Vec<BackendConfig>>(&json)
    {
        // Add the new opt-in preset without overwriting existing IDs, URLs,
        // credentials, disabled choices or custom OpenAI-compatible servers.
        if !list.iter().any(|c| c.id == "omlx") {
            list.push(omlx_preset());
        }
        for c in &mut list {
            c.api_key.take_if(|k| k.trim().is_empty());
        }
        // A Keychain that says no leaves the key where it was, still working.
        if list.iter().any(|c| c.api_key.is_some()) {
            let mut moved = list.clone();
            if keep_keys(&mut moved).is_ok() {
                list = moved;
                write(conn, &list)?;
            }
        }
        // The built-in engine goes first, on, for lists saved before it existed.
        if !list.iter().any(|c| c.kind == Kind::Engine) {
            list.insert(0, engine_preset());
        }
        return Ok(list);
    }
    Ok(defaults(db::get_setting(conn, LEGACY_OLLAMA_URL)?))
}

/// Moves typed keys to the Keychain. An empty one asks for the saved key to go.
fn keep_keys(list: &mut [BackendConfig]) -> AppResult<()> {
    for c in list {
        let Some(key) = c.api_key.take() else {
            continue;
        };
        if key.trim().is_empty() {
            c.key_ref = None;
            continue;
        }
        // Named by chance, not by server: every data folder on this Mac shares
        // one Keychain, and most of them have a server called `lmstudio`.
        let account = format!("server.{}", uuid::Uuid::new_v4());
        crate::secrets::set(&account, key.trim())?;
        c.key_ref = Some(account);
    }
    Ok(())
}

/// The servers with a key in the Keychain, by name, and its account.
pub fn saved_keys(conn: &Connection) -> AppResult<Vec<(String, String)>> {
    let saved = db::get_setting(conn, SETTING_BACKENDS)?;
    let list: Vec<BackendConfig> = saved
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    Ok(list
        .into_iter()
        .filter_map(|c| Some((c.name, c.key_ref?)))
        .collect())
}

/// What usage sharing calls each server, by its id. Never the name or the
/// address a person gave it.
pub fn public_labels(
    conn: &Connection,
) -> AppResult<std::collections::HashMap<String, &'static str>> {
    let mut labels = std::collections::HashMap::from([
        ("engine".to_string(), "built-in"),
        ("ollama".into(), "ollama"),
        ("lmstudio".into(), "lm studio"),
        ("mlx".into(), "mlx"),
        ("omlx".into(), "omlx"),
    ]);
    // Read as it is saved: `load` may stop at the Keychain.
    let saved: Vec<BackendConfig> = db::get_setting(conn, SETTING_BACKENDS)?
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    for c in saved.into_iter().filter(|c| c.hosted.is_some()) {
        labels.insert(c.id, "cloud");
    }
    Ok(labels)
}

pub fn save(conn: &Connection, list: &[BackendConfig]) -> AppResult<()> {
    let before = load(conn)?;
    let mut list = list.to_vec();
    keep_keys(&mut list)?;
    write(conn, &list)?;
    for old in before.iter().filter_map(|c| c.key_ref.as_ref()) {
        if !list.iter().any(|c| c.key_ref.as_ref() == Some(old)) {
            crate::secrets::delete(old);
        }
    }
    Ok(())
}

fn write(conn: &Connection, list: &[BackendConfig]) -> AppResult<()> {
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
            Kind::OpenAi => Client::OpenAi(OpenAiCompat::new(&c.base_url, c.key()).hosted(c)),
            Kind::Omlx => Client::OpenAi(OpenAiCompat::omlx(&c.base_url, c.key())),
            Kind::Engine => Client::OpenAi(OpenAiCompat::engine()),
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

    /// [`Client::for_config`] for asking what models there are. macOS can hold a
    /// Keychain read until the person answers its question, so the read happens
    /// off to the side, and the other servers' answers don't wait for it.
    async fn to_list(c: &BackendConfig) -> Self {
        // One question at a time, however often the list is asked for meanwhile.
        static READING: std::sync::LazyLock<std::sync::Arc<tokio::sync::Mutex<()>>> =
            std::sync::LazyLock::new(Default::default);
        if c.hosted.is_some() {
            // These are saved with the settings. Listing them needs no key.
            return Client::OpenAi(OpenAiCompat::new(&c.base_url, None).hosted(c));
        }
        if c.key_ref.is_none() {
            return Self::for_config(c);
        }
        let turn = READING.clone().lock_owned().await;
        let mut c = c.clone();
        let read = tokio::task::spawn_blocking(move || {
            let _turn = turn;
            c.api_key = c.key();
            c
        });
        Self::for_config(&read.await.expect("reading a key doesn't panic"))
    }

    async fn list_models(&self) -> AppResult<(Vec<ollama::ModelInfo>, Vec<String>)> {
        match self {
            Client::Ollama(c) => c.list_models().await.map(|m| (m, Vec::new())),
            Client::OpenAi(c) => c.list_models().await,
        }
    }
}

/// Advertised capabilities, never inferred from successful HTTP status or model size.
/// None means the server did not tell us; it does not mean unsupported.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelCapabilities {
    pub chat: Option<bool>,
    pub vision: Option<bool>,
    pub tools: Option<bool>,
    pub embeddings: Option<bool>,
    pub model_type: Option<String>,
    pub context_length: Option<u32>,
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
    /// True when this server reports the model loaded in memory.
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
    pub capabilities: ModelCapabilities,
    /// Where it runs, as the app shows it.
    pub place: Place,
    /// Set when Auto must not pick it by itself.
    pub away: Option<Away>,
    /// Whether work that goes on without the person may use it.
    pub unattended: bool,
    /// Set for a provider that charges for each reply.
    pub price: Option<crate::hosted::Price>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unreachable {
    pub backend_id: String,
    pub backend_name: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelList {
    pub models: Vec<ModelEntry>,
    pub unreachable: Vec<Unreachable>,
    pub warnings: Vec<String>,
}

/// Asks every enabled backend for its models at once. A backend that isn't
/// running is reported, not treated as an error.
pub async fn list_all(configs: Vec<BackendConfig>) -> ModelList {
    list_within(configs, std::time::Duration::from_secs(12)).await
}

/// [`list_all`] with less patience. A server that takes longer is reported.
pub async fn list_within(configs: Vec<BackendConfig>, limit: std::time::Duration) -> ModelList {
    let enabled: Vec<BackendConfig> = configs.into_iter().filter(|c| c.enabled).collect();
    let results = join_all(enabled.iter().map(|c| async move {
        tokio::time::timeout(limit, async {
            Client::to_list(c).await.list_models().await
        })
        .await
        .unwrap_or_else(|_| {
            Err(crate::error::AppError::Other(
                "Connection timed out. Check the server URL and that the server is running.".into(),
            ))
        })
    }))
    .await;
    let mut out = ModelList {
        models: Vec::new(),
        unreachable: Vec::new(),
        warnings: Vec::new(),
    };
    for (cfg, res) in enabled.iter().zip(results) {
        match res {
            Ok((models, warnings)) => {
                out.warnings
                    .extend(warnings.into_iter().map(|w| format!("{}: {w}", cfg.name)));
                out.models.extend(
                    models
                        .into_iter()
                        .map(|mut m| {
                            if ollama::never_chats(&m.name, m.family.as_deref()) {
                                m.capabilities.chat = Some(false);
                            }
                            m
                        })
                        .map(|mut m| {
                            let place = if m.cloud {
                                Place::Cloud
                            } else {
                                place::of_model(cfg, &m.name)
                            };
                            // Ollama gives the size of its pointer to the model, a few hundred bytes.
                            if place == Place::Cloud {
                                m.size = 0;
                            }
                            (m, place)
                        })
                        .map(|(m, place)| ModelEntry {
                            place,
                            away: away(cfg, &m),
                            unattended: place::unasked(|| place::check(cfg, &m.name).is_ok()),
                            price: m.price,
                            key: format!("{}{KEY_SEP}{}", cfg.id, m.name),
                            name: m.name,
                            backend_id: cfg.id.clone(),
                            backend_name: cfg.name.clone(),
                            size: m.size,
                            parameter_size: m.parameter_size,
                            quantization: m.quantization,
                            loaded: m.loaded,
                            size_vram: None,
                            expires_at: None,
                            fit: None,
                            modified_at: m.modified_at,
                            family: m.family,
                            capabilities: m.capabilities,
                        }),
                );
            }
            Err(e) => out.unreachable.push(Unreachable {
                backend_id: cfg.id.clone(),
                backend_name: cfg.name.clone(),
                error: e.to_string(),
            }),
        }
    }
    out
}

/// Marks Ollama models that are loaded and classifies each against the VRAM budget.
/// Other backends retain their own load metadata and are not assigned Ollama VRAM estimates.
pub fn annotate_runtime(
    list: &mut ModelList,
    ollama_ids: &std::collections::HashSet<String>,
    running: &[(String, ollama::RunningModel)],
    budget: Option<u64>,
) {
    for entry in &mut list.models {
        if !ollama_ids.contains(&entry.backend_id) {
            continue;
        }
        entry.loaded = false;
        entry.size_vram = None;
        entry.expires_at = None;
        entry.fit = None;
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
        assert_eq!(list[0].id, "engine");
        assert_eq!(list[1].base_url, "http://box:11434");
        assert_eq!(list.len(), 5);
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

    #[test]
    fn auto_keeps_to_this_mac_unless_told() {
        let conn = db::open_in_memory().unwrap();
        let mut cfg = load(&conn).unwrap().remove(1);
        let mut model = ollama::ModelInfo {
            name: "big:70b".into(),
            ..Default::default()
        };
        assert_eq!(away(&cfg, &model), None);
        for url in [
            "http://studio.local:11434",
            "http://192.168.1.20:11434",
            "http://localhost.example.com/v1",
            "https://api.example.com/v1",
            "not an address",
        ] {
            cfg.base_url = url.into();
            cfg.auto = false;
            assert_eq!(away(&cfg, &model), Some(Away::Server), "{url}");
            cfg.auto = true;
            assert_eq!(away(&cfg, &model), None, "{url}");
        }
        // Ollama on this Mac hands these on, so allowing a server isn't enough.
        cfg.base_url = "http://localhost:11434".into();
        model.cloud = true;
        assert_eq!(away(&cfg, &model), Some(Away::Cloud));
        model.cloud = false;
        for name in ["glm-5:cloud", "gpt-oss:120b-cloud"] {
            model.name = name.into();
            assert_eq!(away(&cfg, &model), Some(Away::Cloud), "{name}");
        }
        model.name = "cloudy:7b".into();
        assert_eq!(away(&cfg, &model), None);
    }

    #[test]
    fn servers_saved_before_the_auto_switch_start_with_it_off() {
        let old =
            r#"{"id":"box","name":"Box","kind":"openai","baseUrl":"http://box/v1","enabled":true}"#;
        assert!(!serde_json::from_str::<BackendConfig>(old).unwrap().auto);
    }

    #[tokio::test]
    async fn unreachable_backends_are_reported_not_fatal() {
        let list = list_all(vec![BackendConfig {
            id: "x".into(),
            name: "Nowhere".into(),
            kind: Kind::OpenAi,
            base_url: "http://127.0.0.1:9/v1".into(),
            api_key: None,
            key_ref: None,
            enabled: true,
            builtin: false,
            auto: false,
            hosted: None,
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
            capabilities: ModelCapabilities::default(),
            place: Place::ThisMac,
            away: None,
            unattended: true,
            price: None,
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
            warnings: Vec::new(),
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
    #[test]
    fn omlx_preset_migration_preserves_saved_servers_and_credentials() {
        let conn = db::open_in_memory().unwrap();
        let mut old = defaults(None);
        old.retain(|b| b.id != "omlx" && b.kind != Kind::Engine);
        old[2].base_url = "http://my-mlx:8080/v1".into();
        old[2].api_key = Some("saved-key".into());
        old[2].enabled = false;
        save(&conn, &old).unwrap();
        old[2].key_ref = load(&conn).unwrap()[3].key_ref.clone();
        old[2].api_key = None;
        let migrated = load(&conn).unwrap();
        // The built-in engine is added first, the OMLX preset last; the rest is untouched.
        assert_eq!(migrated[0], engine_preset());
        assert_eq!(&migrated[1..=old.len()], old.as_slice());
        let preset = migrated.last().unwrap();
        assert_eq!(preset.kind, Kind::Omlx);
        assert!(!preset.enabled);
        assert!(preset.api_key.is_none());
        save(&conn, &migrated).unwrap();
        assert_eq!(load(&conn).unwrap(), migrated);
        let mut existing = preset.clone();
        existing.kind = Kind::OpenAi;
        existing.base_url = "http://existing:9000/v1".into();
        existing.api_key = Some("existing-key".into());
        save(&conn, &[existing.clone()]).unwrap();
        let now = load(&conn).unwrap();
        assert_eq!(now[1].key().as_deref(), Some("existing-key"));
        existing.api_key = None;
        existing.key_ref.clone_from(&now[1].key_ref);
        assert_eq!(now, vec![engine_preset(), existing]);
    }

    #[test]
    fn server_keys_live_in_the_keychain() {
        let conn = db::open_in_memory().unwrap();
        let raw = || db::get_setting(&conn, SETTING_BACKENDS).unwrap().unwrap();
        // Saved in the settings by an older version.
        let old = r#"[{"id":"box","name":"Box","kind":"openai","baseUrl":"http://box/v1","apiKey":"old-key","enabled":true}]"#;
        db::set_setting(&conn, SETTING_BACKENDS, old).unwrap();
        let find = || {
            let list = load(&conn).unwrap();
            list.into_iter().find(|c| c.id == "box").unwrap()
        };
        let moved = find();
        assert_eq!(moved.key().as_deref(), Some("old-key"));
        assert!(moved.api_key.is_none() && !raw().contains("old-key"));

        // Saving the settings without typing a key keeps the one there is.
        save(&conn, &load(&conn).unwrap()).unwrap();
        assert_eq!(find(), moved);

        let mut list = load(&conn).unwrap();
        let at = list.iter().position(|c| c.id == "box").unwrap();
        list[at].api_key = Some(" new-key ".into());
        save(&conn, &list).unwrap();
        assert_eq!(find().key().as_deref(), Some("new-key"));
        assert!(!raw().contains("new-key"));
        let first = moved.key_ref.unwrap();
        assert!(crate::secrets::get(&first).is_none(), "the old key is left");

        // An empty key, or no server, takes the key away.
        let second = find().key_ref.unwrap();
        list = load(&conn).unwrap();
        list[at].api_key = Some(String::new());
        save(&conn, &list).unwrap();
        assert!(find().key().is_none() && crate::secrets::get(&second).is_none());
    }

    #[test]
    fn a_turned_off_engine_stays_off() {
        let conn = db::open_in_memory().unwrap();
        let mut list = load(&conn).unwrap();
        list[0].enabled = false;
        save(&conn, &list).unwrap();
        assert!(!load(&conn).unwrap()[0].enabled);
    }
    #[tokio::test]
    async fn discovery_has_a_deadline_even_when_a_server_never_sends_headers() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (_socket, _) = listener.accept().await.unwrap();
            tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        });
        let config = BackendConfig {
            id: "stalled".into(),
            name: "Stalled".into(),
            kind: Kind::Ollama,
            base_url: format!("http://{addr}"),
            api_key: None,
            key_ref: None,
            enabled: true,
            builtin: false,
            auto: false,
            hosted: None,
        };
        let limit = std::time::Duration::from_millis(500);
        let list = tokio::time::timeout(limit * 6, list_within(vec![config], limit))
            .await
            .unwrap();
        server.abort();
        assert!(list.models.is_empty());
        assert!(list.unreachable[0].error.contains("Connection timed out"));
    }

    /// macOS asks before a rebuilt app may read its keys. While that question
    /// waited, every local server used to time out, and only the models of a
    /// cloud provider were left.
    #[tokio::test]
    async fn a_slow_keychain_does_not_hide_the_local_servers() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let _ = socket.read(&mut [0; 2048]).await;
            let body = r#"{"models":[{"name":"qwen","size":5}]}"#;
            let reply = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(reply.as_bytes()).await.unwrap();
        });
        let server = |id: &str, kind, url: String| BackendConfig {
            id: id.into(),
            name: id.into(),
            kind,
            base_url: url,
            api_key: None,
            key_ref: None,
            enabled: true,
            builtin: false,
            auto: false,
            hosted: None,
        };
        let limit = std::time::Duration::from_millis(500);
        crate::secrets::answer_slowly("slow-cloud", limit * 3);
        crate::secrets::answer_slowly("slow-own", limit * 3);
        let mut cloud = server("cloud", Kind::OpenAi, "https://example.invalid/v1".into());
        cloud.key_ref = Some("slow-cloud".into());
        cloud.hosted = Some(crate::hosted::Hosted {
            provider: "openrouter".into(),
            limit: 5.0,
            memories: false,
            past_chats: false,
            offer: true,
            models: vec![crate::hosted::Model {
                id: "far".into(),
                name: "Far".into(),
                context: None,
                vision: false,
                prompt: 0.0,
                completion: 0.0,
            }],
        });
        let mut own = server("own", Kind::OpenAi, "http://127.0.0.1:9/v1".into());
        own.key_ref = Some("slow-own".into());
        let here = server("ollama", Kind::Ollama, format!("http://{addr}"));

        let list = list_within(vec![here, cloud, own], limit).await;
        let keys: Vec<_> = list.models.iter().map(|m| m.key.as_str()).collect();
        assert_eq!(keys, ["ollama::qwen", "cloud::far"]);
        // One that charges is never on offer for work without the person.
        let alone: Vec<_> = list.models.iter().map(|m| m.unattended).collect();
        assert_eq!(alone, [true, false]);
        assert!(list.models[0].price.is_none() && list.models[1].price.is_some());
        assert_eq!(list.unreachable[0].backend_id, "own");
    }
}
