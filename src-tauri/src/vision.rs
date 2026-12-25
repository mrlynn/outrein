//! Image input. Decides whether a model can see, turns pasted or loaded images
//! into the base64 the backends expect, and keeps images away from models that
//! would only fail on them.
//!
//! Ollama reports `vision` among a model's capabilities, so that is the first
//! answer. OMLX reports model types; other OpenAI-compatible servers without
//! capability metadata fall back to a name check. A per-model setting (`vision.<model key>`) overrides both.

use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::AppState;
use crate::backend::Client;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::ollama::ChatMessage;

/// Most images one message can carry.
pub const MAX_IMAGES: usize = 8;
/// Largest image accepted, before base64.
pub const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
/// Rough prompt cost of one image. Real counts depend on the model's encoder
/// and the image size; this keeps the context meter from ignoring images.
pub const IMAGE_TOKENS: u32 = 768;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VisionMode {
    /// Ask the server, then fall back to the name.
    #[default]
    Auto,
    /// The user says this model can see.
    On,
    /// The user says it can't, whatever the server claims.
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VisionSource {
    /// The server advertised whether the model supports vision.
    Server,
    /// Guessed from the model name.
    Name,
    /// The per-model setting.
    Setting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Vision {
    pub supported: bool,
    pub source: VisionSource,
    pub mode: VisionMode,
}

pub fn mode_key(model_key: &str) -> String {
    format!("vision.{model_key}")
}

pub fn mode(state: &AppState, model_key: &str) -> AppResult<VisionMode> {
    let conn = state.db.lock().unwrap();
    Ok(db::get_setting(&conn, &mode_key(model_key))?
        .and_then(|v| serde_json::from_value(Value::String(v)).ok())
        .unwrap_or_default())
}

pub fn has_vision_capability(capabilities: &[String]) -> bool {
    capabilities
        .iter()
        .any(|c| c.eq_ignore_ascii_case("vision"))
}

/// Name check for servers that do not report capabilities. It errs toward
/// "no": a false yes sends images a model cannot read, which some servers
/// reject and others silently ignore.
pub fn name_suggests_vision(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    // Drop a publisher prefix such as `hf.co/org/` or `mlx-community/`.
    let base = n.rsplit('/').next().unwrap_or(&n);
    let base = base.split(':').next().unwrap_or(base);
    const MARKERS: &[&str] = &[
        "llava",
        "bakllava",
        "vision",
        "moondream",
        "minicpm-v",
        "minicpm-o",
        "pixtral",
        "qwen2-vl",
        "qwen2.5-vl",
        "qwen2.5vl",
        "qwen3-vl",
        "qwen3vl",
        "qwen-vl",
        "internvl",
        "smolvlm",
        "idefics",
        "paligemma",
        "molmo",
        "granite3.2-vision",
        "phi-3.5-vision",
        "phi4-multimodal",
        "phi-4-multimodal",
        "mistral-small3.1",
        "mistral-small3.2",
        "mistral-small-3.1",
        "mistral-small-3.2",
        "llama4",
        "llama-4",
        "gemma3n",
        "-vl-",
        "-vlm",
        "glm-4v",
        "glm4v",
        "cogvlm",
        "deepseek-vl",
        "kimi-vl",
    ];
    if MARKERS.iter().any(|m| base.contains(m)) || base.ends_with("-vl") {
        return true;
    }
    // Gemma 3 sees from 4B up. The 1B and 270M builds are text only.
    if base.starts_with("gemma3") || base.starts_with("gemma-3") {
        let tag = n.split(':').nth(1).unwrap_or("");
        let small = |s: &str| s.contains("1b") || s.contains("270m");
        return !small(base) && !small(tag);
    }
    false
}

/// Resolves vision support from what is known, without touching the network.
pub fn resolve(mode: VisionMode, capabilities: Option<&[String]>, name: &str) -> Vision {
    match mode {
        VisionMode::On => Vision {
            supported: true,
            source: VisionSource::Setting,
            mode,
        },
        VisionMode::Off => Vision {
            supported: false,
            source: VisionSource::Setting,
            mode,
        },
        VisionMode::Auto => match capabilities.filter(|c| !c.is_empty()) {
            Some(caps) => Vision {
                supported: has_vision_capability(caps),
                source: VisionSource::Server,
                mode,
            },
            None => Vision {
                supported: name_suggests_vision(name),
                source: VisionSource::Name,
                mode,
            },
        },
    }
}

/// Whether `model_key` can see images. Ollama answers are cached per key for
/// the life of the app, since `/api/show` costs a round trip.
pub async fn detect(state: &AppState, model_key: &str) -> AppResult<Vision> {
    let mode = mode(state, model_key)?;
    let (client, name) = state.client_about(model_key)?;
    if mode != VisionMode::Auto {
        return Ok(resolve(mode, None, &name));
    }
    let caps = match &client {
        Client::Ollama(ollama) => {
            let cached = state.vision_caps.lock().unwrap().get(model_key).cloned();
            match cached {
                Some(caps) => Some(caps),
                None => match ollama.show(&name).await {
                    Ok(show) => {
                        state
                            .vision_caps
                            .lock()
                            .unwrap()
                            .insert(model_key.to_string(), show.capabilities.clone());
                        Some(show.capabilities)
                    }
                    Err(_) => None,
                },
            }
        }
        Client::OpenAi(server) => {
            let supported = server
                .list_models()
                .await
                .ok()
                .and_then(|(models, _)| models.into_iter().find(|m| m.name == name))
                .and_then(|m| m.capabilities.vision);
            if let Some(supported) = supported {
                return Ok(Vision {
                    supported,
                    source: VisionSource::Server,
                    mode,
                });
            }
            None
        }
    };
    Ok(resolve(mode, caps.as_deref(), &name))
}

/// The sentence shown when a message with images goes to a model that can't see.
pub fn refusal(model_key: &str, vision: &Vision) -> String {
    let name = crate::backend::split_key(model_key).1;
    let why = match vision.source {
        VisionSource::Server => "its server does not list vision among its capabilities",
        VisionSource::Name => "nothing about it says it can read images",
        VisionSource::Setting => "image input is turned off for it in Settings",
    };
    format!(
        "{name} can't read images: {why}. Pick a vision model, such as llama3.2-vision, gemma3 or qwen2.5vl, or remove the images. If this model can see, choose \"This model can see\" under the images in the app's composer."
    )
}

/// Image types every vision backend we know of accepts.
pub fn sniff_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Checks raw bytes and returns them as plain base64.
pub fn encode_bytes(bytes: &[u8], label: &str) -> AppResult<String> {
    if bytes.is_empty() {
        return Err(AppError::Other(format!("{label} is empty")));
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(AppError::Other(format!(
            "{label} is {:.1} MB; images can be at most {} MB",
            bytes.len() as f64 / 1_048_576.0,
            MAX_IMAGE_BYTES / 1_048_576
        )));
    }
    if sniff_mime(bytes).is_none() {
        return Err(AppError::Other(format!(
            "{label} is not a PNG, JPEG, GIF or WebP image"
        )));
    }
    Ok(STANDARD.encode(bytes))
}

/// Accepts what the composer sends: a `data:` URL or bare base64. Returns bare base64.
pub fn normalize(input: &str, index: usize) -> AppResult<String> {
    let label = format!("Image {}", index + 1);
    let raw = input.trim();
    let b64 = match raw.strip_prefix("data:") {
        Some(rest) => rest
            .split_once(";base64,")
            .map(|(_, data)| data)
            .ok_or_else(|| AppError::Other(format!("{label} is not a base64 data URL")))?,
        None => raw,
    };
    let bytes = STANDARD
        .decode(b64.trim())
        .map_err(|_| AppError::Other(format!("{label} is not valid base64")))?;
    encode_bytes(&bytes, &label)
}

/// Checks a message's images and returns them as bare base64.
pub fn normalize_all(images: &[String]) -> AppResult<Vec<String>> {
    if images.len() > MAX_IMAGES {
        return Err(AppError::Other(format!(
            "a message can carry at most {MAX_IMAGES} images; this one has {}",
            images.len()
        )));
    }
    images
        .iter()
        .enumerate()
        .map(|(i, img)| normalize(img, i))
        .collect()
}

/// Reads an image file for the headless runner.
pub fn load_file(path: &Path) -> AppResult<String> {
    let bytes = std::fs::read(path)
        .map_err(|e| AppError::Other(format!("could not read {}: {e}", path.display())))?;
    encode_bytes(&bytes, &path.display().to_string())
}

pub fn mime_of_base64(b64: &str) -> &'static str {
    // 16 base64 characters decode to 12 bytes, enough for every signature above.
    let head: String = b64.chars().take(16).collect();
    STANDARD
        .decode(head)
        .ok()
        .and_then(|b| sniff_mime(&b))
        .unwrap_or("image/png")
}

pub fn data_url(b64: &str) -> String {
    format!("data:{};base64,{b64}", mime_of_base64(b64))
}

/// Size of the decoded image, from its base64 length.
pub fn decoded_len(b64: &str) -> usize {
    let pad = b64.bytes().rev().take_while(|&b| b == b'=').count();
    (b64.len() / 4 * 3).saturating_sub(pad)
}

/// A short stand-in for an image, for traces and for models that can't see.
pub fn describe(b64: &str) -> String {
    let kind = mime_of_base64(b64)
        .trim_start_matches("image/")
        .to_uppercase();
    let kb = decoded_len(b64).div_ceil(1024);
    format!("{kind}, {kb} KB")
}

pub fn has_images(messages: &[ChatMessage]) -> bool {
    messages
        .iter()
        .any(|m| m.images.as_ref().is_some_and(|i| !i.is_empty()))
}

/// Replaces images with a note, so a model that can't see is told an image was
/// there instead of getting bytes it would reject or ignore.
pub fn strip_images(messages: &mut [ChatMessage], note: &str) {
    for m in messages {
        if let Some(images) = m.images.take().filter(|i| !i.is_empty()) {
            let list = images
                .iter()
                .map(|i| describe(i))
                .collect::<Vec<_>>()
                .join("; ");
            let line = format!("[{} image(s) omitted ({list}): {note}]", images.len());
            if m.content.is_empty() {
                m.content = line;
            } else {
                m.content = format!("{}\n\n{line}", m.content);
            }
        }
    }
}

/// The note a trace keeps in place of each message's images.
pub const TRACE_NOTE: &str = "kept in the chat, not in the trace";

/// Undoes [`strip_images`] on one message's text: when `content` ends with the
/// omission line for `note`, returns the text before it and the image count.
pub fn split_omitted(content: &str, note: &str) -> Option<(String, usize)> {
    let tail = format!("): {note}]");
    let trimmed = content.trim_end();
    if !trimmed.ends_with(&tail) {
        return None;
    }
    let start = trimmed.rfind("[")?;
    // The image list contains no brackets, so the last "[" opens the line.
    let line = &trimmed[start..];
    let count = line
        .strip_prefix('[')?
        .split_once(" image(s) omitted (")?
        .0
        .parse::<usize>()
        .ok()?;
    let before = trimmed[..start].trim_end().to_string();
    Some((before, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG_1X1: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

    #[test]
    fn names_that_see() {
        for name in [
            "llava:7b",
            "llama3.2-vision:11b",
            "qwen2.5vl:7b",
            "hf.co/Qwen/Qwen2.5-VL-7B-Instruct-GGUF",
            "mlx-community/Qwen2-VL-2B-Instruct-4bit",
            "gemma3:4b",
            "gemma3:27b",
            "minicpm-v:8b",
            "moondream",
            "mistral-small3.1:24b",
            "granite3.2-vision",
        ] {
            assert!(
                name_suggests_vision(name),
                "{name} should look like a vision model"
            );
        }
    }

    #[test]
    fn names_that_do_not() {
        for name in [
            "qwen2.5:7b",
            "llama3.1:8b",
            "gemma3:1b",
            "gemma3:270m",
            "mistral:7b",
            "deepseek-r1:8b",
            "nomic-embed-text",
            "devstral",
        ] {
            assert!(
                !name_suggests_vision(name),
                "{name} should not look like a vision model"
            );
        }
    }

    #[test]
    fn server_capabilities_beat_the_name() {
        let caps = vec!["completion".to_string(), "tools".to_string()];
        let v = resolve(VisionMode::Auto, Some(&caps), "llava:7b");
        assert!(!v.supported);
        assert_eq!(v.source, VisionSource::Server);
        let caps = vec!["completion".to_string(), "vision".to_string()];
        assert!(resolve(VisionMode::Auto, Some(&caps), "mystery").supported);
    }

    #[test]
    fn empty_capabilities_fall_back_to_the_name() {
        let v = resolve(VisionMode::Auto, Some(&[]), "llava");
        assert!(v.supported);
        assert_eq!(v.source, VisionSource::Name);
    }

    #[test]
    fn the_setting_wins() {
        let caps = vec!["vision".to_string()];
        assert!(!resolve(VisionMode::Off, Some(&caps), "llava").supported);
        assert!(resolve(VisionMode::On, None, "qwen2.5:7b").supported);
    }

    #[test]
    fn data_urls_and_bare_base64_normalize_to_bare_base64() {
        let url = format!("data:image/png;base64,{PNG_1X1}");
        assert_eq!(normalize(&url, 0).unwrap(), PNG_1X1);
        assert_eq!(normalize(PNG_1X1, 0).unwrap(), PNG_1X1);
        assert_eq!(mime_of_base64(PNG_1X1), "image/png");
        assert_eq!(data_url(PNG_1X1), url);
        assert_eq!(describe(PNG_1X1), "PNG, 1 KB");
    }

    #[test]
    fn rejects_what_is_not_an_image() {
        let text = STANDARD.encode(b"hello, this is not an image");
        let err = normalize(&text, 1).unwrap_err().to_string();
        assert!(err.contains("Image 2"), "{err}");
        assert!(normalize("data:image/png;base64,@@@", 0).is_err());
        let too_many = vec![PNG_1X1.to_string(); MAX_IMAGES + 1];
        assert!(normalize_all(&too_many).is_err());
    }

    #[test]
    fn stripping_leaves_a_note() {
        let mut msgs = vec![ChatMessage {
            role: "user".into(),
            content: "What is this?".into(),
            images: Some(vec![PNG_1X1.into()]),
            ..Default::default()
        }];
        strip_images(&mut msgs, "this model can't read images");
        assert!(msgs[0].images.is_none());
        assert!(
            msgs[0]
                .content
                .starts_with("What is this?\n\n[1 image(s) omitted (PNG")
        );
    }
}
