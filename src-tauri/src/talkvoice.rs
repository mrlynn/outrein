//! The small model that answers Talk with Pip. It has an engine of its own,
//! the same bundled llama-server as chat, so it can stay warm beside the main
//! model and never shows up in the model picker.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde::Serialize;
use serde_json::json;

use crate::context::GenParams;
use crate::error::{AppError, AppResult};
use crate::llamaengine::{LlamaEngine, locate_binary};
use crate::llamamodels::{
    CANCELLED, Download, GgufRequest, HUB, Progress, is_installed, partial_bytes,
};
use crate::ollama::ChatMessage;
use crate::openai::OpenAiCompat;

/// About 0.5B, Q4_K_M. Not on the starter list: those start at 4B.
pub const NAME: &str = "Qwen2.5-0.5B-Instruct";
pub const LABEL: &str = "Qwen2.5 0.5B";
pub const REPO: &str = "Qwen/Qwen2.5-0.5B-Instruct-GGUF";
pub const FILE: &str = "qwen2.5-0.5b-instruct-q4_k_m.gguf";
/// Size of the Q4_K_M file on the Hub.
pub const BYTES: u64 = 491_400_032;
/// Loaded, with a short window, a little more than the file.
pub const MEMORY: u64 = 700_000_000;
const CONTEXT: u32 = 2048;
const GIB: u64 = 1024 * 1024 * 1024;

/// A voice model Talk can download and keep warm.
#[derive(Clone, Copy)]
pub struct Model {
    pub name: &'static str,
    pub label: &'static str,
    pub repo: &'static str,
    pub file: &'static str,
    pub bytes: u64,
    pub memory: u64,
}

pub const SMALL: Model = Model {
    name: NAME,
    label: LABEL,
    repo: REPO,
    file: FILE,
    bytes: BYTES,
    memory: MEMORY,
};
pub const MID: Model = Model {
    name: "Qwen2.5-1.5B-Instruct",
    label: "Qwen2.5 1.5B",
    repo: "Qwen/Qwen2.5-1.5B-Instruct-GGUF",
    file: "qwen2.5-1.5b-instruct-q4_k_m.gguf",
    bytes: 1_117_320_736,
    memory: 1_800_000_000,
};
/// Stronger small talk, still under half a second to the first sentence on the processor.
pub const LARGE: Model = Model {
    name: "Qwen2.5-3B-Instruct",
    label: "Qwen2.5 3B",
    repo: "Qwen/Qwen2.5-3B-Instruct-GGUF",
    file: "qwen2.5-3b-instruct-q4_k_m.gguf",
    bytes: 2_104_932_768,
    memory: 4_000_000_000,
};

static ENGINE: OnceLock<LlamaEngine> = OnceLock::new();
static CHOICE: Mutex<String> = Mutex::new(String::new());
static LOADED: Mutex<Option<&'static str>> = Mutex::new(None);

/// Remembers Auto, Off, or an explicit model name from Settings.
pub fn remember(choice: Option<&str>) {
    if let Some(choice) = choice {
        *CHOICE.lock().unwrap() = choice.to_string();
    }
}

fn choice() -> String {
    let saved = CHOICE.lock().unwrap().clone();
    if saved.is_empty() {
        "auto".into()
    } else {
        saved
    }
}

/// Auto: 0.5B under 32 GB, 3B from 32 GB up. An explicit name wins.
pub fn pick(ram: Option<u64>, choice: &str) -> Model {
    match choice {
        "Qwen2.5-0.5B-Instruct" => SMALL,
        "Qwen2.5-1.5B-Instruct" => MID,
        "Qwen2.5-3B-Instruct" => LARGE,
        _ => auto_model(ram),
    }
}

pub fn auto_model(ram: Option<u64>) -> Model {
    match ram {
        Some(ram) if ram >= 32 * GIB => LARGE,
        _ => SMALL,
    }
}

fn current() -> Model {
    pick(crate::imageengine::ram_bytes(), &choice())
}

/// The model Talk is set to use on this Mac.
pub fn current_name() -> &'static str {
    current().name
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub ready: bool,
    pub running: bool,
    pub warm: bool,
    pub done: u64,
    pub total: u64,
    pub bytes_per_sec: u64,
    pub error: Option<String>,
    pub together: bool,
    pub degrade: bool,
    pub model: &'static str,
    pub label: &'static str,
    pub bytes: u64,
    pub memory: u64,
    pub ram: Option<u64>,
}

#[derive(Default)]
struct Fetch {
    cancel: Option<Arc<AtomicBool>>,
    at: Option<Progress>,
    error: Option<String>,
}

static FETCH: Mutex<Fetch> = Mutex::new(Fetch {
    cancel: None,
    at: None,
    error: None,
});
static WARM: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
fn request() -> GgufRequest {
    request_for(SMALL)
}

fn request_for(model: Model) -> GgufRequest {
    GgufRequest {
        name: model.name.into(),
        repo: model.repo.into(),
        files: vec![model.file.into()],
        for_model: None,
    }
}

fn root(data_dir: &Path) -> PathBuf {
    data_dir.join("talk")
}

fn folder(data_dir: &Path) -> PathBuf {
    root(data_dir).join("models")
}

fn engine(data_dir: &Path) -> &'static LlamaEngine {
    ENGINE.get_or_init(|| {
        LlamaEngine::new(root(data_dir), locate_binary())
            .with_context(CONTEXT)
            .on_processor(true)
    })
}

fn is_here(data_dir: &Path) -> bool {
    is_installed(&folder(data_dir), &request_for(current()))
}

/// Auto keeps two models only when this Mac has more than 16 GB and room for both.
pub fn together(ram: Option<u64>, main_bytes: u64) -> bool {
    together_for(ram, main_bytes, auto_model(ram).memory, "auto")
}

fn together_for(ram: Option<u64>, main_bytes: u64, memory: u64, choice: &str) -> bool {
    let Some(ram) = ram else {
        return false;
    };
    if choice == "auto" && ram <= 16 * GIB {
        return false;
    }
    ram > main_bytes.saturating_add(memory).saturating_add(2 * GIB)
}

pub fn status(data_dir: &Path, main_bytes: u64) -> Status {
    let fetch = FETCH.lock().unwrap();
    let ready = is_here(data_dir);
    let model = current();
    let total = fetch.at.as_ref().map_or(model.bytes, |p| p.total);
    let done = match &fetch.at {
        _ if ready => total,
        Some(p) => p.done,
        None => partial_bytes(&folder(data_dir), &request_for(model)),
    };
    let ram = crate::imageengine::ram_bytes();
    let choice = choice();
    let together = if choice == "auto" {
        together(ram, main_bytes)
    } else {
        together_for(ram, main_bytes, model.memory, &choice)
    };
    Status {
        ready,
        running: fetch.cancel.is_some(),
        warm: WARM.load(Ordering::SeqCst) && *LOADED.lock().unwrap() == Some(model.name),
        done: done.min(total),
        total,
        bytes_per_sec: fetch.at.as_ref().map_or(0, |p| p.bytes_per_sec),
        error: fetch.error.clone(),
        together,
        degrade: !together,
        model: model.name,
        label: model.label,
        bytes: model.bytes,
        memory: model.memory,
        ram,
    }
}

pub async fn get(data_dir: &Path, hub: &reqwest::Client) -> Result<(), String> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut f = FETCH.lock().unwrap();
        if f.cancel.is_some() || is_here(data_dir) {
            return Ok(());
        }
        *f = Fetch {
            cancel: Some(cancel.clone()),
            ..Fetch::default()
        };
    }
    let models = folder(data_dir);
    let result = match std::fs::create_dir_all(&models) {
        Err(e) => Err(e.to_string()),
        Ok(()) => Download {
            http: hub,
            hub: HUB,
            models: &models,
            cancel: &cancel,
            free: crate::disk::available(&models),
        }
        .run(&request_for(current()), |p| {
            FETCH.lock().unwrap().at = Some(p);
        })
        .await
        .map(drop),
    };
    engine(data_dir).stop().await;
    WARM.store(false, Ordering::SeqCst);
    *LOADED.lock().unwrap() = None;
    *FETCH.lock().unwrap() = Fetch {
        error: result.as_ref().err().filter(|e| *e != CANCELLED).cloned(),
        ..Fetch::default()
    };
    result
}

/// Loads the voice model and leaves it in memory.
pub async fn warm(data_dir: &Path) -> AppResult<()> {
    if !is_here(data_dir) {
        return Err(AppError::Other(
            "The voice model isn't on this Mac yet.".into(),
        ));
    }
    let model = current();
    if *LOADED.lock().unwrap() != Some(model.name) {
        engine(data_dir).stop().await;
        WARM.store(false, Ordering::SeqCst);
    }
    let engine = engine(data_dir);
    let base = engine.ensure_running().await.map_err(AppError::Other)?;
    let client = OpenAiCompat::new(base, Some(engine.api_key()));
    let cancel = AtomicBool::new(false);
    let params = GenParams {
        num_ctx: CONTEXT,
        max_tokens: 8,
        temperature: Some(0.2),
        logprobs: false,
        ..GenParams::default()
    };
    client
        .chat_stream(
            model.name,
            &[ChatMessage::text("user", "Hi")],
            None,
            &params,
            &cancel,
            |_| Ok(()),
        )
        .await?;
    WARM.store(true, Ordering::SeqCst);
    *LOADED.lock().unwrap() = Some(model.name);
    Ok(())
}

pub async fn cool(data_dir: &Path) {
    WARM.store(false, Ordering::SeqCst);
    *LOADED.lock().unwrap() = None;
    engine(data_dir).stop().await;
}

fn params(max_tokens: u32, json_mode: bool) -> GenParams {
    GenParams {
        num_ctx: CONTEXT,
        max_tokens,
        temperature: Some(0.4),
        logprobs: false,
        format: json_mode.then_some(json!("json")),
        think: Some(false),
        ..GenParams::default()
    }
}

async fn complete(
    data_dir: &Path,
    messages: &[ChatMessage],
    max_tokens: u32,
    json_mode: bool,
    mut on_delta: impl FnMut(&str),
) -> AppResult<String> {
    let model = current();
    let warm_now = WARM.load(Ordering::SeqCst) && *LOADED.lock().unwrap() == Some(model.name);
    crate::talktime::voice_model(model.name, warm_now);
    if !warm_now {
        warm(data_dir).await?;
    }
    let engine = engine(data_dir);
    let base = engine.ensure_running().await.map_err(AppError::Other)?;
    let client = OpenAiCompat::new(base, Some(engine.api_key()));
    let cancel = AtomicBool::new(false);
    let mut out = String::new();
    client
        .chat_stream(
            model.name,
            messages,
            None,
            &params(max_tokens, json_mode),
            &cancel,
            |chunk| {
                if let Some(msg) = chunk.message
                    && !msg.content.is_empty()
                {
                    crate::talktime::voice_first();
                    on_delta(&msg.content);
                    out.push_str(&msg.content);
                }
                Ok(())
            },
        )
        .await?;
    Ok(out)
}

const VOICE_NOTE: &str = "You are Pip, talking. Answer in one to three short sentences, the way a person speaks. No lists, headings, tables, links or emoji. If you cannot do the thing they asked, say so briefly. If they ask what Outrein can do, do not invent a feature; say you are not sure of the details and they can ask in the chat.";

const ROUTE_NOTE: &str = "Decide how to handle a spoken request. Reply with JSON only: {\"route\":\"chat\"} for small talk, a clarifying question, or something you can answer without tools; {\"route\":\"work\"} for tools, files, research, code, calendar, or long reasoning; {\"route\":\"stop\"} to stop work already running; {\"route\":\"also\"} to add another task.";

/// A JSON route from the small model, for a turn the cheap rules could not place.
pub async fn route(data_dir: &Path, text: &str) -> AppResult<String> {
    complete(
        data_dir,
        &[
            ChatMessage::text("system", ROUTE_NOTE),
            ChatMessage::text("user", text),
        ],
        40,
        true,
        |_| {},
    )
    .await
}

pub async fn reply(
    data_dir: &Path,
    history: &[(String, String)],
    text: &str,
    kind: &str,
    on_delta: impl FnMut(&str),
) -> AppResult<String> {
    let mut messages = vec![ChatMessage::text("system", VOICE_NOTE)];
    for (role, content) in history.iter().rev().take(8).rev() {
        if role == "user" || role == "assistant" {
            messages.push(ChatMessage::text(role, content));
        }
    }
    let prompt = match kind {
        "ack" => format!(
            "The person asked: {text}\nSay one short sentence that you are starting that work. Do not do the work."
        ),
        "summary" => format!(
            "The work finished. Here is the result:\n{text}\nSay a short spoken summary in one or two sentences."
        ),
        _ => text.to_string(),
    };
    messages.push(ChatMessage::text("user", prompt));
    complete(data_dir, &messages, 60, false, on_delta).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sixteen_gigabyte_macs_keep_one_model() {
        assert!(!together(Some(16 * GIB), 3_000_000_000));
        assert!(!together(Some(10 * GIB), 0));
        assert!(!together(None, 0));
    }

    #[test]
    fn a_larger_mac_can_hold_the_voice_model_beside_the_main_one() {
        assert!(together(Some(48 * GIB), 8_000_000_000));
        assert!(together(Some(24 * GIB), 3_600_000_000));
        assert!(!together(Some(24 * GIB), 22 * GIB));
    }

    #[test]
    fn the_default_voice_model_is_the_small_instruct_gguf() {
        let req = request();
        assert_eq!(req.repo, REPO);
        assert_eq!(req.files, vec![FILE]);
        assert_eq!(BYTES, 491_400_032);
    }

    #[test]
    fn auto_scales_the_voice_model_with_memory() {
        assert_eq!(auto_model(Some(16 * GIB)).name, SMALL.name);
        assert_eq!(auto_model(Some(24 * GIB)).name, SMALL.name);
        assert_eq!(auto_model(Some(32 * GIB)).name, LARGE.name);
        assert_eq!(auto_model(Some(48 * GIB)).name, LARGE.name);
        assert_eq!(
            pick(Some(48 * GIB), "Qwen2.5-0.5B-Instruct").name,
            SMALL.name
        );
        assert_eq!(pick(Some(24 * GIB), "Qwen2.5-3B-Instruct").name, LARGE.name);
        assert_eq!(pick(Some(48 * GIB), "Qwen2.5-1.5B-Instruct").name, MID.name);
    }
}
