//! Image generation and editing through a local image backend. The agent gets
//! `image_generate` and, where the backend can edit, `image_edit`. Off until a
//! backend is set up in Settings → Images.
//!
//! Backends:
//! - `openai`: an OpenAI-compatible `/v1/images/generations` endpoint, such as
//!   LocalAI or stable-diffusion.cpp's sd-server. Ollama had one while its
//!   experimental image generation lasted, and removed it in 0.32.6; a 404
//!   from Ollama is reported as that, not as an outage.
//! - `drawthings`: Draw Things' HTTP API server (Automatic1111-style
//!   `/sdapi/v1/txt2img` and `/img2img`).
//! - `comfyui`: a ComfyUI workflow exported in API format, with `{{prompt}}`,
//!   `{{negative}}`, `{{seed}}`, `{{width}}`, `{{height}}` and (for editing)
//!   `{{image}}` where the values go.
//!
//! Images are saved as files (in the workspace's `images/` folder, or the
//! app's own when a chat has none) and shown in the chat. They are not
//! staged for review, because review compares text.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db;
use crate::error::{AppError, AppResult};

pub const GENERATE_TOOL: &str = "image_generate";
pub const EDIT_TOOL: &str = "image_edit";
pub const SETTING_IMAGE_GEN: &str = "image_gen";
const TIMEOUT: Duration = Duration::from_secs(600);
const MAX_SIDE: u32 = 2048;
const THUMB_SIDE: u32 = 320;

pub fn is_image_tool(name: &str) -> bool {
    name == GENERATE_TOOL || name == EDIT_TOOL
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImageGenSettings {
    /// `off`, `openai`, `drawthings` or `comfyui`.
    pub provider: String,
    pub url: String,
    /// The model name, for the OpenAI-compatible backend.
    pub model: String,
    /// Sent as a bearer token when set (OpenAI-compatible only).
    pub api_key: String,
    pub width: u32,
    pub height: u32,
    /// Sampler steps for Draw Things; 0 uses the app's setting.
    pub steps: u32,
    /// ComfyUI workflow in API format, for generating.
    pub workflow: String,
    /// ComfyUI workflow in API format, for editing. Empty means no image_edit.
    pub edit_workflow: String,
    /// Have a vision model check each image and say whether to try again.
    pub review: bool,
    /// The model key that checks images. Empty uses the chat's own model.
    pub review_model: String,
    /// How many times in one turn the agent may redo an image the review rejected.
    pub review_retries: u32,
    /// Catalog id of the built-in engine's model (imagemodels.rs).
    pub engine_model: String,
    /// Minutes the built-in engine stays loaded with no work; 0 keeps it.
    pub idle_minutes: u32,
    /// The model for `/v1/images/edits`, for the OpenAI-compatible backend.
    /// Empty means that backend offers no image_edit.
    pub edit_model: String,
}

impl Default for ImageGenSettings {
    fn default() -> Self {
        Self {
            provider: "off".into(),
            url: String::new(),
            model: String::new(),
            api_key: String::new(),
            width: 1024,
            height: 1024,
            steps: 0,
            workflow: String::new(),
            edit_workflow: String::new(),
            review: false,
            review_model: String::new(),
            review_retries: 2,
            engine_model: String::new(),
            idle_minutes: 10,
            edit_model: String::new(),
        }
    }
}

impl ImageGenSettings {
    pub fn label(&self) -> &'static str {
        match self.provider.as_str() {
            "builtin" => "the built-in image engine",
            "openai" => "the OpenAI-compatible image server",
            "drawthings" => "Draw Things",
            "comfyui" => "ComfyUI",
            _ => "no backend",
        }
    }

    pub fn can_generate(&self) -> bool {
        if self.provider == "builtin" {
            return !self.engine_model.is_empty();
        }
        if self.url.trim().is_empty() {
            return false;
        }
        match self.provider.as_str() {
            "openai" => !self.model.trim().is_empty(),
            "drawthings" => true,
            "comfyui" => !self.workflow.trim().is_empty(),
            _ => false,
        }
    }

    pub fn can_edit(&self) -> bool {
        if self.provider == "builtin" {
            return crate::imagemodels::find(&self.engine_model).is_some_and(|m| m.edit);
        }
        if self.url.trim().is_empty() {
            return false;
        }
        match self.provider.as_str() {
            "openai" => !self.edit_model.trim().is_empty(),
            "drawthings" => true,
            "comfyui" => !self.edit_workflow.trim().is_empty(),
            _ => false,
        }
    }
}

pub fn load(conn: &Connection) -> AppResult<ImageGenSettings> {
    Ok(db::get_setting(conn, SETTING_IMAGE_GEN)?
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default())
}

fn check_workflow(text: &str, label: &str, needs: &[&str]) -> AppResult<()> {
    if text.trim().is_empty() {
        return Ok(());
    }
    let parsed: Value = serde_json::from_str(text)
        .map_err(|e| AppError::Other(format!("the {label} workflow is not JSON: {e}")))?;
    if !parsed.is_object() || parsed.get("nodes").is_some() {
        return Err(AppError::Other(format!(
            "the {label} workflow must be in API format: in ComfyUI use Workflow → Export (API)"
        )));
    }
    for need in needs {
        if !text.contains(need) {
            return Err(AppError::Other(format!(
                "the {label} workflow needs {need} where that value goes"
            )));
        }
    }
    Ok(())
}

pub fn save(conn: &Connection, mut s: ImageGenSettings) -> AppResult<ImageGenSettings> {
    s.provider = s.provider.trim().to_lowercase();
    s.url = s.url.trim().trim_end_matches('/').to_string();
    s.model = s.model.trim().to_string();
    s.edit_model = s.edit_model.trim().to_string();
    s.api_key = s.api_key.trim().to_string();
    s.width = s.width.clamp(64, MAX_SIDE);
    s.height = s.height.clamp(64, MAX_SIDE);
    s.steps = s.steps.min(150);
    s.review_model = s.review_model.trim().to_string();
    s.review_retries = s.review_retries.min(5);
    s.idle_minutes = s.idle_minutes.min(240);
    s.engine_model = s.engine_model.trim().to_string();
    if !matches!(
        s.provider.as_str(),
        "off" | "builtin" | "openai" | "drawthings" | "comfyui"
    ) {
        return Err(AppError::Other(format!(
            "`{}` is not an image backend: use off, builtin, openai, drawthings or comfyui",
            s.provider
        )));
    }
    if !s.engine_model.is_empty() && crate::imagemodels::find(&s.engine_model).is_none() {
        return Err(AppError::Other(format!(
            "`{}` is not a built-in image model",
            s.engine_model
        )));
    }
    if !s.url.is_empty() && !(s.url.starts_with("http://") || s.url.starts_with("https://")) {
        return Err(AppError::Other(
            "the address must start with http:// or https://".into(),
        ));
    }
    check_workflow(&s.workflow, "generate", &["{{prompt}}"])?;
    check_workflow(&s.edit_workflow, "edit", &["{{prompt}}", "{{image}}"])?;
    db::set_setting(
        conn,
        SETTING_IMAGE_GEN,
        &serde_json::to_string(&s).unwrap_or_else(|_| "{}".into()),
    )?;
    Ok(s)
}

/// The image tools to offer. `builtin_ready` says whether the built-in
/// engine and its model are installed (see `imageengine::model_ready`); the
/// tools are only offered when they can work.
pub fn tool_defs(s: &ImageGenSettings, builtin_ready: bool) -> Vec<Value> {
    let mut defs = Vec::new();
    if s.provider == "builtin" {
        if builtin_ready && s.can_generate() {
            defs.push(builtin_generate_def(s));
            if s.can_edit() {
                defs.push(builtin_edit_def(s));
            }
        }
        return defs;
    }
    if s.can_generate() {
        defs.push(json!({
            "type": "function",
            "function": {
                "name": GENERATE_TOOL,
                "description": format!(
                    "Make an image from a text description with {}. The image is saved as a file and shown to the user. Describe the subject, style, lighting and composition in the prompt.",
                    s.label()
                ),
                "parameters": {
                    "type": "object",
                    "required": ["prompt"],
                    "properties": {
                        "prompt": { "type": "string", "description": "What the image shows" },
                        "negative_prompt": { "type": "string", "description": "What to keep out of the image" },
                        "width": { "type": "integer", "description": format!("Pixels. Default {}.", s.width) },
                        "height": { "type": "integer", "description": format!("Pixels. Default {}.", s.height) },
                        "seed": { "type": "integer", "description": "Repeat a seed to repeat an image" },
                        "file": { "type": "string", "description": "File name to save as, such as logo.png. Optional." }
                    }
                }
            }
        }));
    }
    if s.can_edit() {
        // Only Draw Things and ComfyUI have a strength dial.
        let strength = s.provider != "openai";
        let mut def = json!({
            "type": "function",
            "function": {
                "name": EDIT_TOOL,
                "description": format!(
                    "Change an existing image with {}, following an instruction. With no path it edits the latest image in this chat, whether the user attached it or a tool made it. The result is saved as a new file and shown to the user.",
                    s.label()
                ),
                "parameters": {
                    "type": "object",
                    "required": ["prompt"],
                    "properties": {
                        "prompt": { "type": "string", "description": "The change to make, or the image to aim for" },
                        "path": { "type": "string", "description": "An image file in the workspace. Optional." },
                        "strength": { "type": "number", "description": "0 to 1: how far to move from the original. Default 0.6." },
                        "negative_prompt": { "type": "string" },
                        "seed": { "type": "integer" },
                        "file": { "type": "string", "description": "File name to save as. Optional." }
                    }
                }
            }
        });
        if !strength
            && let Some(props) = def["function"]["parameters"]["properties"].as_object_mut()
        {
            props.remove("strength");
        }
        defs.push(def);
    }
    defs
}

/// image_edit for the built-in engine. FLUX.2 Klein edits by following the
/// instruction with the source as a reference, so there is no strength dial.
fn builtin_edit_def(s: &ImageGenSettings) -> Value {
    let name = crate::imagemodels::find(&s.engine_model)
        .map(|m| m.label())
        .unwrap_or_else(|| "the selected model".into());
    json!({
        "type": "function",
        "function": {
            "name": EDIT_TOOL,
            "description": format!(
                "Change an existing image with the built-in image engine ({name}), following an instruction such as `make the fox blue` or `add a hat`. With no path it edits the latest image in this chat, whether the user attached it or a tool made it. The result is saved as a new file and shown to the user; the original is kept."
            ),
            "parameters": {
                "type": "object",
                "required": ["prompt"],
                "properties": {
                    "prompt": { "type": "string", "description": "The change to make, said as an instruction" },
                    "path": { "type": "string", "description": "An image file in the workspace. Optional." },
                    "steps": { "type": "integer", "description": "Denoising steps, 1 to 50. Optional." },
                    "seed": { "type": "integer" },
                    "file": { "type": "string", "description": "File name to save as. Optional." }
                }
            }
        }
    })
}

/// image_generate for the built-in engine: no negative prompt (neither FLUX.2
/// Klein nor Z-Image Turbo uses one), and a steps dial.
fn builtin_generate_def(s: &ImageGenSettings) -> Value {
    let model = crate::imagemodels::find(&s.engine_model);
    let (name, steps) = model
        .as_ref()
        .map(|m| (m.label(), m.steps))
        .unwrap_or_else(|| ("the selected model".into(), 4));
    json!({
        "type": "function",
        "function": {
            "name": GENERATE_TOOL,
            "description": format!(
                "Make an image from a text description with the built-in image engine ({name}), on this Mac. The image is saved as a file and shown to the user. Describe the subject, style, lighting and composition in the prompt; say what to leave out in words, since there is no negative prompt. The first image after a pause takes longer while the model loads."
            ),
            "parameters": {
                "type": "object",
                "required": ["prompt"],
                "properties": {
                    "prompt": { "type": "string", "description": "What the image shows" },
                    "width": { "type": "integer", "description": format!("Pixels, rounded to a multiple of 16. Default {}.", s.width) },
                    "height": { "type": "integer", "description": format!("Pixels, rounded to a multiple of 16. Default {}.", s.height) },
                    "steps": { "type": "integer", "description": format!("Denoising steps, 1 to 50. Default {steps}; more is slower, not always better.") },
                    "seed": { "type": "integer", "description": "Repeat a seed to repeat an image" },
                    "file": { "type": "string", "description": "File name to save as, such as logo.png. Optional." }
                }
            }
        }
    })
}

/// A finished tool call: text for the model, and the image for the chat.
pub struct Outcome {
    pub ok: bool,
    pub text: String,
    /// Base64 of the saved image.
    pub images: Vec<String>,
}

impl Outcome {
    fn fail(text: impl Into<String>) -> Self {
        Self {
            ok: false,
            text: format!("Error: {}", text.into()),
            images: Vec::new(),
        }
    }
}

pub struct Env<'a> {
    pub http: &'a reqwest::Client,
    pub settings: &'a ImageGenSettings,
    pub workspace: Option<&'a Path>,
    pub data_dir: &'a Path,
    /// The latest image in the chat, for an edit with no path.
    pub latest_image: Option<String>,
    /// The built-in engine, when the caller has one.
    pub engine: Option<&'a crate::imageengine::ImageEngine>,
}

/// Width and height of encoded image bytes.
pub fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

/// A small JPEG of the image, as base64, for the run trace.
pub fn thumbnail(b64: &str) -> Option<String> {
    let bytes = STANDARD.decode(b64.trim()).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let small = img.thumbnail(THUMB_SIDE, THUMB_SIDE).to_rgb8();
    let mut out = Cursor::new(Vec::new());
    small.write_to(&mut out, image::ImageFormat::Jpeg).ok()?;
    Some(STANDARD.encode(out.into_inner()))
}

pub(crate) fn extension(bytes: &[u8]) -> &'static str {
    match crate::vision::sniff_mime(bytes) {
        Some("image/jpeg") => "jpg",
        Some("image/webp") => "webp",
        Some("image/gif") => "gif",
        _ => "png",
    }
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 40 {
            break;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() { "image".into() } else { out }
}

/// Where a new image goes: `images/` in the workspace, or in the app's folder.
/// Returns the full path and the name to show.
pub(crate) fn destination(
    env: &Env<'_>,
    requested: Option<&str>,
    prompt: &str,
    ext: &str,
) -> Result<(PathBuf, String), String> {
    let (root, shown_root) = match env.workspace {
        Some(ws) => (ws.to_path_buf(), String::new()),
        None => (
            env.data_dir.to_path_buf(),
            format!("{}/", env.data_dir.display()),
        ),
    };
    let stem_and_ext = |name: &str| -> (String, String) {
        let p = Path::new(name);
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .map(slug)
            .unwrap_or_else(|| slug(prompt));
        (stem, ext.to_string())
    };
    let (dir_rel, stem, ext) = match requested.map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) => {
            let p = Path::new(name);
            if p.is_absolute()
                || p.components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                return Err(format!("`{name}` must be a file name inside the workspace"));
            }
            let dir = p
                .parent()
                .map(|d| d.to_string_lossy().to_string())
                .filter(|d| !d.is_empty())
                .unwrap_or_else(|| "images".into());
            let (stem, ext) = stem_and_ext(name);
            (dir, stem, ext)
        }
        None => ("images".to_string(), slug(prompt), ext.to_string()),
    };
    let dir = root.join(&dir_rel);
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create {dir_rel}: {e}"))?;
    let mut name = format!("{stem}.{ext}");
    let mut n = 2;
    while dir.join(&name).exists() {
        name = format!("{stem}-{n}.{ext}");
        n += 1;
    }
    Ok((dir.join(&name), format!("{shown_root}{dir_rel}/{name}")))
}

pub(crate) fn str_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub(crate) fn num_arg(args: &Value, key: &str) -> Option<f64> {
    args.get(key).and_then(|v| {
        v.as_f64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
    })
}

/// The input image for an edit: a workspace file, or the chat's latest image.
pub(crate) fn source_image(env: &Env<'_>, args: &Value) -> Result<(Vec<u8>, String), String> {
    if let Some(path) = str_arg(args, "path") {
        let Some(ws) = env.workspace else {
            return Err("no workspace folder is set, so `path` cannot be read. Leave it out to edit the latest image in the chat.".into());
        };
        let p = Path::new(path);
        if p.components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(format!("`{path}` is outside the workspace"));
        }
        let full = if p.is_absolute() {
            p.to_path_buf()
        } else {
            ws.join(p)
        };
        if !full.starts_with(ws) {
            return Err(format!("`{path}` is outside the workspace"));
        }
        let bytes = std::fs::read(&full).map_err(|e| format!("could not read {path}: {e}"))?;
        if crate::vision::sniff_mime(&bytes).is_none() {
            return Err(format!("{path} is not a PNG, JPEG, WebP or GIF image"));
        }
        return Ok((bytes, path.to_string()));
    }
    let Some(b64) = &env.latest_image else {
        return Err("there is no image in this chat yet. Attach one, make one with image_generate, or give `path`.".into());
    };
    let bytes = STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("the chat's latest image could not be read: {e}"))?;
    Ok((bytes, "the latest image in the chat".into()))
}

struct Request<'a> {
    prompt: &'a str,
    negative: &'a str,
    width: u32,
    height: u32,
    seed: Option<i64>,
    /// For an edit: the input image and how far to move from it.
    input: Option<(&'a [u8], f64)>,
    /// The call gave a width or height (an edit otherwise keeps the source's).
    sized: bool,
}

fn random_seed() -> i64 {
    let id = uuid::Uuid::new_v4();
    i64::from(u32::from_le_bytes(id.as_bytes()[..4].try_into().unwrap_or([7; 4])) >> 1)
}

/// Marks an error the user has to fix in setup. Retrying the call cannot help.
const SETUP: &str = "[setup] ";
/// Marks an error where the backend could not be reached at all.
const UNREACHABLE: &str = "[unreachable] ";

/// Ollama removed its experimental image generation in 0.32.6 (August 2026).
fn ollama_note(version: Option<&str>, url: &str) -> String {
    let which = version
        .map(|v| format!("Ollama {v}"))
        .unwrap_or_else(|| "Ollama".into());
    format!(
        "{SETUP}{which} at {url} cannot make images: Ollama removed its experimental image generation in 0.32.6. \
         Choose Draw Things or ComfyUI in Settings → Images, or point this backend at a server that has /v1/images/generations, such as LocalAI or stable-diffusion.cpp's sd-server."
    )
}

/// Asks `/api/version`, which only Ollama answers. Returns its version.
async fn ollama_version(http: &reqwest::Client, root: &str) -> Option<String> {
    let res = http
        .get(format!("{root}/api/version"))
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .ok()?;
    let value: Value = res.json().await.ok()?;
    value["version"].as_str().map(str::to_string)
}

async fn json_or_error(res: reqwest::Response, who: &str) -> Result<Value, String> {
    let status = res.status();
    if !status.is_success() {
        let body = res.text().await.unwrap_or_default();
        let body: String = body.chars().take(300).collect();
        let kind = if status.is_client_error() && status.as_u16() != 408 && status.as_u16() != 429 {
            SETUP
        } else {
            ""
        };
        return Err(format!("{kind}{who} answered HTTP {status}: {body}"));
    }
    res.json()
        .await
        .map_err(|e| format!("{who}'s answer was not JSON: {e}"))
}

fn first_b64(value: Option<&Value>, who: &str) -> Result<Vec<u8>, String> {
    let b64 = value
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{who} answered without an image"))?;
    let b64 = b64.split_once("base64,").map_or(b64, |(_, rest)| rest);
    STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("{who} sent an image that is not base64: {e}"))
}

async fn openai(env: &Env<'_>, req: &Request<'_>) -> Result<Vec<u8>, String> {
    if let Some((bytes, _)) = req.input {
        return openai_edit(env, req, bytes).await;
    }
    let s = env.settings;
    let base = if s.url.ends_with("/v1") {
        s.url.clone()
    } else {
        format!("{}/v1", s.url)
    };
    let mut body = json!({
        "model": s.model,
        "prompt": req.prompt,
        "size": format!("{}x{}", req.width, req.height),
        "n": 1,
        "response_format": "b64_json",
    });
    if let Some(seed) = req.seed {
        body["seed"] = json!(seed);
    }
    let mut call = env
        .http
        .post(format!("{base}/images/generations"))
        .timeout(TIMEOUT)
        .json(&body);
    if !s.api_key.is_empty() {
        call = call.bearer_auth(&s.api_key);
    }
    let res = call
        .send()
        .await
        .map_err(|e| format!("{UNREACHABLE}nothing answered at {}: {e}", s.url))?;
    let status = res.status();
    if status.as_u16() == 404 || status.as_u16() == 400 {
        let body = res.text().await.unwrap_or_default();
        let lower = body.to_lowercase();
        let root = base.trim_end_matches("/v1");
        if lower.contains("image generation models are not currently supported") {
            return Err(ollama_note(None, &s.url));
        }
        if let Some(version) = ollama_version(env.http, root).await {
            return Err(ollama_note(Some(&version), &s.url));
        }
        if lower.contains("model") && lower.contains("not found") {
            return Err(format!(
                "{SETUP}the server at {} has no model named `{}`. Check the model name in Settings → Images, or install it on that server.",
                s.url, s.model
            ));
        }
        let body: String = body.chars().take(200).collect();
        return Err(format!(
            "{SETUP}{} answered HTTP {status} for {base}/images/generations: {body}. Check the address and model in Settings → Images.",
            s.url
        ));
    }
    let value = json_or_error(res, s.label()).await?;
    first_b64(value["data"][0].get("b64_json"), s.label())
}

/// `POST /v1/images/edits`, multipart as OpenAI defines it: `image`, `prompt`,
/// `model`, `n`, `response_format`, and `size` only when the call asked for
/// one (servers such as mlx-openai-server accept only a few fixed sizes).
async fn openai_edit(env: &Env<'_>, req: &Request<'_>, bytes: &[u8]) -> Result<Vec<u8>, String> {
    let s = env.settings;
    let base = if s.url.ends_with("/v1") {
        s.url.clone()
    } else {
        format!("{}/v1", s.url)
    };
    let ext = extension(bytes);
    let mime = crate::vision::sniff_mime(bytes).unwrap_or("image/png");
    let part = reqwest::multipart::Part::bytes(bytes.to_vec())
        .file_name(format!("image.{ext}"))
        .mime_str(mime)
        .map_err(|e| e.to_string())?;
    let mut form = reqwest::multipart::Form::new()
        .part("image", part)
        .text("prompt", req.prompt.to_string())
        .text("model", s.edit_model.clone())
        .text("n", "1")
        .text("response_format", "b64_json");
    if req.sized {
        form = form.text("size", format!("{}x{}", req.width, req.height));
    }
    if let Some(seed) = req.seed {
        form = form.text("seed", seed.to_string());
    }
    if !req.negative.is_empty() {
        form = form.text("negative_prompt", req.negative.to_string());
    }
    let mut call = env
        .http
        .post(format!("{base}/images/edits"))
        .timeout(TIMEOUT)
        .multipart(form);
    if !s.api_key.is_empty() {
        call = call.bearer_auth(&s.api_key);
    }
    let res = call
        .send()
        .await
        .map_err(|e| format!("{UNREACHABLE}nothing answered at {}: {e}", s.url))?;
    if res.status().as_u16() == 404 {
        return Err(format!(
            "{SETUP}{} has no /v1/images/edits, so it can't edit images. Clear the edit model in Settings → Images, or use a server that has that route, such as mlx-openai-server",
            s.url
        ));
    }
    let value = json_or_error(res, s.label()).await?;
    first_b64(value["data"][0].get("b64_json"), s.label())
}

async fn drawthings(env: &Env<'_>, req: &Request<'_>) -> Result<Vec<u8>, String> {
    let s = env.settings;
    let mut body = json!({
        "prompt": req.prompt,
        "negative_prompt": req.negative,
        "width": req.width,
        "height": req.height,
        "seed": req.seed.unwrap_or(-1),
    });
    if s.steps > 0 {
        body["steps"] = json!(s.steps);
    }
    let endpoint = match req.input {
        Some((bytes, strength)) => {
            body["init_images"] = json!([STANDARD.encode(bytes)]);
            body["strength"] = json!(strength);
            body["denoising_strength"] = json!(strength);
            "img2img"
        }
        None => "txt2img",
    };
    let res = env
        .http
        .post(format!("{}/sdapi/v1/{endpoint}", s.url))
        .timeout(TIMEOUT)
        .json(&body)
        .send()
        .await
        .map_err(|e| {
            format!(
                "{UNREACHABLE}Draw Things did not answer at {}: {e}. In Draw Things, turn on Settings → API Server (HTTP)",
                s.url
            )
        })?;
    let value = json_or_error(res, "Draw Things").await?;
    first_b64(value["images"].get(0), "Draw Things")
}

/// Puts values where a ComfyUI workflow has `{{name}}`. A string that is only
/// a placeholder becomes the value itself, so numbers stay numbers.
pub fn fill_workflow(workflow: &Value, vars: &[(&str, Value)]) -> Value {
    match workflow {
        Value::String(text) => {
            for (name, value) in vars {
                if text == &format!("{{{{{name}}}}}") {
                    return value.clone();
                }
            }
            let mut out = text.clone();
            for (name, value) in vars {
                let shown = match value {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                out = out.replace(&format!("{{{{{name}}}}}"), &shown);
            }
            Value::String(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(|v| fill_workflow(v, vars)).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), fill_workflow(v, vars)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// The first image a finished ComfyUI prompt saved: (filename, subfolder, type).
pub fn comfy_output(history: &Value, prompt_id: &str) -> Option<(String, String, String)> {
    let outputs = history.get(prompt_id)?.get("outputs")?.as_object()?;
    let mut found = None;
    for node in outputs.values() {
        for img in node
            .get("images")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let entry = (
                img["filename"].as_str()?.to_string(),
                img["subfolder"].as_str().unwrap_or_default().to_string(),
                img["type"].as_str().unwrap_or("output").to_string(),
            );
            if entry.2 == "output" {
                return Some(entry);
            }
            found.get_or_insert(entry);
        }
    }
    found
}

async fn comfyui(env: &Env<'_>, req: &Request<'_>) -> Result<Vec<u8>, String> {
    let s = env.settings;
    let base = &s.url;
    let not_reached =
        |e: reqwest::Error| format!("{UNREACHABLE}ComfyUI did not answer at {base}: {e}");
    let mut vars: Vec<(&str, Value)> = vec![
        ("prompt", json!(req.prompt)),
        ("negative", json!(req.negative)),
        ("seed", json!(req.seed.unwrap_or_else(random_seed))),
        ("width", json!(req.width)),
        ("height", json!(req.height)),
    ];
    let template = match req.input {
        Some((bytes, strength)) => {
            let part = reqwest::multipart::Part::bytes(bytes.to_vec())
                .file_name(format!("openharness-input.{}", extension(bytes)));
            let form = reqwest::multipart::Form::new()
                .part("image", part)
                .text("overwrite", "true");
            let res = env
                .http
                .post(format!("{base}/upload/image"))
                .timeout(TIMEOUT)
                .multipart(form)
                .send()
                .await
                .map_err(not_reached)?;
            let up = json_or_error(res, "ComfyUI").await?;
            let name = up["name"].as_str().unwrap_or("openharness-input.png");
            let name = match up["subfolder"].as_str().filter(|s| !s.is_empty()) {
                Some(sub) => format!("{sub}/{name}"),
                None => name.to_string(),
            };
            vars.push(("image", json!(name)));
            vars.push(("strength", json!(strength)));
            &s.edit_workflow
        }
        None => &s.workflow,
    };
    let workflow: Value = serde_json::from_str(template)
        .map_err(|e| format!("the ComfyUI workflow is not JSON: {e}"))?;
    let filled = fill_workflow(&workflow, &vars);
    let res = env
        .http
        .post(format!("{base}/prompt"))
        .timeout(Duration::from_secs(30))
        .json(&json!({ "prompt": filled, "client_id": "openharness" }))
        .send()
        .await
        .map_err(not_reached)?;
    let queued = json_or_error(res, "ComfyUI").await?;
    let prompt_id = queued["prompt_id"]
        .as_str()
        .ok_or_else(|| format!("ComfyUI did not queue the workflow: {queued}"))?
        .to_string();
    let started = Instant::now();
    let (filename, subfolder, kind) = loop {
        if started.elapsed() > TIMEOUT {
            return Err("ComfyUI did not finish within 10 minutes".into());
        }
        tokio::time::sleep(Duration::from_millis(700)).await;
        let res = env
            .http
            .get(format!("{base}/history/{prompt_id}"))
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(not_reached)?;
        let history = json_or_error(res, "ComfyUI").await?;
        if let Some(status) = history[&prompt_id]["status"]["status_str"].as_str()
            && status == "error"
        {
            return Err(
                "ComfyUI reported an error running the workflow. Its console says why.".into(),
            );
        }
        if let Some(found) = comfy_output(&history, &prompt_id) {
            break found;
        }
        if history[&prompt_id]["status"]["completed"].as_bool() == Some(true) {
            return Err("the workflow finished without saving an image. It needs a SaveImage or PreviewImage node.".into());
        }
    };
    let mut url = reqwest::Url::parse(&format!("{base}/view"))
        .map_err(|e| format!("bad ComfyUI address: {e}"))?;
    url.query_pairs_mut()
        .append_pair("filename", &filename)
        .append_pair("subfolder", &subfolder)
        .append_pair("type", &kind);
    let res = env
        .http
        .get(url)
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .map_err(not_reached)?;
    if !res.status().is_success() {
        return Err(format!(
            "ComfyUI answered HTTP {} for the image",
            res.status()
        ));
    }
    res.bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|e| format!("could not download the image from ComfyUI: {e}"))
}

fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9)
}

/// The built-in engine. Returns the image and a note for the result text:
/// model, seed, steps, load time and peak memory, so runs can be compared.
async fn builtin(
    env: &Env<'_>,
    req: &Request<'_>,
    steps: Option<f64>,
) -> Result<(Vec<u8>, String), String> {
    use crate::imageengine::{self, SETUP};
    let s = env.settings;
    let Some(engine) = env.engine else {
        return Err(format!(
            "{SETUP}the built-in image engine is not available here"
        ));
    };
    if let Some(reason) = engine.unsupported() {
        return Err(format!("{SETUP}{reason}"));
    }
    let Some(model) = crate::imagemodels::find(&s.engine_model) else {
        return Err(format!(
            "{SETUP}no built-in image model is chosen. Tell the user to pick one in Settings → Images"
        ));
    };
    if !imageengine::is_installed(engine.root())
        || !crate::imagemodels::is_installed(engine.root(), &model.id)
    {
        return Err(format!(
            "{SETUP}the built-in image engine or {} isn't set up yet. Tell the user to open Settings → Images and press Set up",
            model.label()
        ));
    }
    if req.input.is_some() && !model.edit {
        return Err(format!(
            "{SETUP}{} can only create images. Tell the user to choose a model that can edit, such as FLUX.2 Klein 4B, in Settings → Images",
            model.label()
        ));
    }
    // The helper reads the source from a file next to its results.
    let staged = match req.input {
        Some((bytes, _)) => {
            let dir = engine.root().join("out");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let path = dir.join(format!(
                "src-{}.{}",
                uuid::Uuid::new_v4().simple(),
                extension(bytes)
            ));
            std::fs::write(&path, bytes).map_err(|e| format!("could not stage the image: {e}"))?;
            Some(path)
        }
        None => None,
    };
    let cap = crate::imagemodels::side_cap(imageengine::ram_bytes());
    let fit = |n: u32| (n.min(cap) / 16 * 16).max(16);
    engine.set_idle_minutes(s.idle_minutes);
    let job = imageengine::Job {
        steps: steps
            .map(|n| (n as u32).clamp(1, 50))
            .unwrap_or(if s.steps > 0 { s.steps } else { model.steps }),
        width: fit(req.width),
        height: fit(req.height),
        seed: req.seed.unwrap_or_else(random_seed),
        prompt: req.prompt.to_string(),
        image_path: staged.clone(),
        model,
    };
    let done = engine.generate(&job, |_, _| {}).await;
    if let Some(path) = &staged {
        let _ = std::fs::remove_file(path);
    }
    let done = done?;
    let load = if done.load_seconds >= 0.1 {
        format!(", model load {:.1} s", done.load_seconds)
    } else {
        String::new()
    };
    let peak = if done.peak_bytes > 0 {
        format!(", peak memory {}", gb(done.peak_bytes))
    } else {
        String::new()
    };
    Ok((
        done.bytes,
        format!(
            " ({}; seed {}, {} steps{load}{peak})",
            job.model.label(),
            done.seed,
            done.steps
        ),
    ))
}

/// Turns a backend error into text the agent can act on: a setup problem
/// says not to retry, so the agent tells the user instead of calling it an outage.
pub fn explain(err: &str) -> String {
    if let Some(rest) = err.strip_prefix(SETUP) {
        format!(
            "{rest}\nThis is a setup problem, not an outage: calling the tool again will fail the same way. Tell the user what to change, and don't retry."
        )
    } else if let Some(rest) = err.strip_prefix(UNREACHABLE) {
        format!(
            "the image backend is not running or the address is wrong ({rest}). Ask the user to start it or fix the address in Settings → Images, and don't retry until they have."
        )
    } else {
        err.to_string()
    }
}

/// A quick look at the backend for Settings: reachable, and able to make images.
pub async fn check(
    http: &reqwest::Client,
    s: &ImageGenSettings,
    engine_root: Option<&Path>,
) -> Result<String, String> {
    if s.provider == "builtin" {
        return check_builtin(s, engine_root);
    }
    let url = s.url.trim_end_matches('/');
    if url.is_empty() {
        return Err("enter the backend's address first".into());
    }
    let get = |path: String| http.get(path).timeout(Duration::from_secs(8)).send();
    let unreachable = |e: reqwest::Error| format!("nothing answered at {url}: {e}");
    match s.provider.as_str() {
        "openai" => {
            let root = url.trim_end_matches("/v1");
            if let Some(version) = ollama_version(http, root).await {
                return Err(explain(&ollama_note(Some(&version), url)));
            }
            let res = get(format!("{root}/v1/models"))
                .await
                .map_err(unreachable)?;
            if !res.status().is_success() {
                return Err(format!(
                    "{url} answered HTTP {} for /v1/models",
                    res.status()
                ));
            }
            let models: Value = res.json().await.unwrap_or_default();
            let names: Vec<&str> = models["data"]
                .as_array()
                .map(|d| d.iter().filter_map(|m| m["id"].as_str()).collect())
                .unwrap_or_default();
            for wanted in [&s.model, &s.edit_model] {
                if !wanted.is_empty() && !names.is_empty() && !names.contains(&wanted.as_str()) {
                    return Err(format!(
                        "{url} is up, but has no model `{wanted}`. It has: {}",
                        names.join(", ")
                    ));
                }
            }
            Ok(format!("{url} is up."))
        }
        "drawthings" => {
            get(format!("{url}/")).await.map_err(|e| {
                format!(
                    "{}. In Draw Things, turn on Settings → API Server (HTTP).",
                    unreachable(e)
                )
            })?;
            Ok(format!("Draw Things answered at {url}."))
        }
        "comfyui" => {
            let res = get(format!("{url}/system_stats"))
                .await
                .map_err(unreachable)?;
            if !res.status().is_success() {
                return Err(format!(
                    "{url} answered HTTP {}; is this ComfyUI?",
                    res.status()
                ));
            }
            Ok(format!("ComfyUI answered at {url}."))
        }
        _ => Err("choose a backend first".into()),
    }
}

fn check_builtin(s: &ImageGenSettings, engine_root: Option<&Path>) -> Result<String, String> {
    use crate::imageengine;
    if let Some(reason) = imageengine::this_mac_unsupported() {
        return Err(reason);
    }
    let Some(root) = engine_root else {
        return Err("the built-in engine is not available here".into());
    };
    if !imageengine::is_installed(root) {
        return Err("The built-in engine isn't set up yet. Press Set up.".into());
    }
    let Some(model) = crate::imagemodels::find(&s.engine_model) else {
        return Err("Choose a model below.".into());
    };
    if !crate::imagemodels::is_installed(root, &model.id) {
        return Err(format!("{} isn't downloaded yet.", model.label()));
    }
    Ok(format!(
        "The built-in engine is set up with {}. It starts when the agent asks for an image; use Make a test image to try it now.",
        model.label()
    ))
}

/// Runs an `image_generate` or `image_edit` call.
pub async fn run(env: &Env<'_>, name: &str, args: &Value) -> Outcome {
    let s = env.settings;
    let editing = name == EDIT_TOOL;
    let ready = if editing {
        s.can_edit()
    } else {
        s.can_generate()
    };
    if !ready {
        return Outcome::fail(if editing {
            "image editing is not set up. In Settings → Images, choose the built-in engine with a model that can edit, Draw Things, ComfyUI with an edit workflow, or an OpenAI-compatible server with an edit model."
        } else {
            "image generation is not set up. Choose a backend in Settings → Images."
        });
    }
    let Some(prompt) = str_arg(args, "prompt") else {
        return Outcome::fail("`prompt` is empty");
    };
    let side = |key: &str, default: u32| {
        num_arg(args, key)
            .map(|n| (n as u32).clamp(64, MAX_SIDE))
            .unwrap_or(default)
    };
    let source = if editing {
        match source_image(env, args) {
            Ok(found) => Some(found),
            Err(err) => return Outcome::fail(err),
        }
    } else {
        None
    };
    // An edit keeps the source's size unless the call asks for another.
    let (default_w, default_h) = source
        .as_ref()
        .and_then(|(bytes, _)| dimensions(bytes))
        .map(|(w, h)| (w.min(MAX_SIDE), h.min(MAX_SIDE)))
        .unwrap_or((s.width, s.height));
    let strength = num_arg(args, "strength").unwrap_or(0.6).clamp(0.0, 1.0);
    // mflux works in multiples of 16; the others in multiples of 8.
    let multiple = if s.provider == "builtin" { 16 } else { 8 };
    let req = Request {
        prompt,
        negative: str_arg(args, "negative_prompt").unwrap_or_default(),
        width: (side("width", default_w) / multiple * multiple).max(multiple),
        height: (side("height", default_h) / multiple * multiple).max(multiple),
        seed: num_arg(args, "seed").map(|n| n as i64),
        input: source
            .as_ref()
            .map(|(bytes, _)| (bytes.as_slice(), strength)),
        sized: num_arg(args, "width").is_some() || num_arg(args, "height").is_some(),
    };
    let started = Instant::now();
    let plain = |r: Result<Vec<u8>, String>| r.map(|b| (b, String::new()));
    let made = match s.provider.as_str() {
        "builtin" => builtin(env, &req, num_arg(args, "steps")).await,
        "openai" => plain(openai(env, &req).await),
        "drawthings" => plain(drawthings(env, &req).await),
        "comfyui" => plain(comfyui(env, &req).await),
        other => Err(format!("`{other}` is not an image backend")),
    };
    let (bytes, detail) = match made {
        Ok(found) => found,
        Err(err) => return Outcome::fail(explain(&err)),
    };
    if crate::vision::sniff_mime(&bytes).is_none() {
        return Outcome::fail(format!("{} sent something that is not an image", s.label()));
    }
    let ext = extension(&bytes);
    let (path, shown) = match destination(env, str_arg(args, "file"), prompt, ext) {
        Ok(found) => found,
        Err(err) => return Outcome::fail(err),
    };
    if let Err(err) = std::fs::write(&path, &bytes) {
        return Outcome::fail(format!("could not save {shown}: {err}"));
    }
    let size = dimensions(&bytes)
        .map(|(w, h)| format!("{w}×{h}, "))
        .unwrap_or_default();
    let kb = bytes.len().div_ceil(1024);
    let secs = started.elapsed().as_secs_f32();
    let from = match &source {
        Some((_, what)) => format!(", edited from {what}"),
        None => String::new(),
    };
    Outcome {
        ok: true,
        text: format!(
            "Saved {shown} ({size}{kb} KB) with {}{detail} in {secs:.1} s{from}. The user can see it in the chat.",
            s.label()
        ),
        images: vec![STANDARD.encode(&bytes)],
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("oh-img-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb([200, 40, 90]));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    /// Answers each request in turn with (content type, body); returns the
    /// request lines and bodies it saw.
    async fn fake_server(
        replies: Vec<(&'static str, Vec<u8>)>,
    ) -> (String, tokio::task::JoinHandle<Vec<String>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let mut seen = Vec::new();
            for (kind, body) in replies {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 65536];
                loop {
                    let n = sock.read(&mut chunk).await.unwrap();
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf).to_string();
                    if let Some(h) = text.find("\r\n\r\n") {
                        let len = text[..h]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if buf.len() >= h + 4 + len || n == 0 {
                            break;
                        }
                    }
                    if n == 0 {
                        break;
                    }
                }
                seen.push(String::from_utf8_lossy(&buf).to_string());
                // A kind such as "404 text/plain" sends that status.
                let (status, kind) = match kind.split_once(' ') {
                    Some((code, rest)) if code.parse::<u16>().is_ok() => (code, rest),
                    _ => ("200", kind),
                };
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                sock.write_all(head.as_bytes()).await.unwrap();
                sock.write_all(&body).await.unwrap();
            }
            seen
        });
        (format!("http://{addr}"), handle)
    }

    fn env<'a>(
        http: &'a reqwest::Client,
        settings: &'a ImageGenSettings,
        ws: &'a Path,
        latest: Option<String>,
    ) -> Env<'a> {
        Env {
            http,
            settings,
            workspace: Some(ws),
            data_dir: ws,
            latest_image: latest,
            engine: None,
        }
    }

    #[test]
    fn settings_validate_and_say_which_tools_are_offered() {
        let conn = db::open_in_memory().unwrap();
        assert_eq!(load(&conn).unwrap().provider, "off");
        assert!(tool_defs(&load(&conn).unwrap(), false).is_empty());
        let saved = save(
            &conn,
            ImageGenSettings {
                provider: "DrawThings".into(),
                url: "http://127.0.0.1:7860/".into(),
                width: 9000,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(saved.url, "http://127.0.0.1:7860");
        assert_eq!(saved.width, MAX_SIDE);
        let names: Vec<_> = tool_defs(&saved, false)
            .iter()
            .map(|d| d["function"]["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(names, [GENERATE_TOOL, EDIT_TOOL]);

        let openai = ImageGenSettings {
            provider: "openai".into(),
            url: "http://localhost:11434".into(),
            model: "x/z-image-turbo".into(),
            ..Default::default()
        };
        assert!(openai.can_generate() && !openai.can_edit());

        let bad = ImageGenSettings {
            provider: "comfyui".into(),
            url: "http://127.0.0.1:8188".into(),
            workflow: r#"{"nodes": []}"#.into(),
            ..Default::default()
        };
        assert!(
            save(&conn, bad)
                .unwrap_err()
                .to_string()
                .contains("API format")
        );
        let missing = ImageGenSettings {
            provider: "comfyui".into(),
            url: "http://127.0.0.1:8188".into(),
            workflow: r#"{"6": {"inputs": {"text": "{{prompt}}"}}}"#.into(),
            edit_workflow: r#"{"6": {"inputs": {"text": "{{prompt}}"}}}"#.into(),
            ..Default::default()
        };
        assert!(
            save(&conn, missing)
                .unwrap_err()
                .to_string()
                .contains("{{image}}")
        );
    }

    #[test]
    fn fills_comfy_placeholders_and_finds_the_output() {
        let wf = json!({
            "3": {"inputs": {"seed": "{{seed}}", "steps": 20}},
            "6": {"inputs": {"text": "a photo of {{prompt}}, sharp"}},
            "10": {"inputs": {"image": "{{image}}"}}
        });
        let filled = fill_workflow(
            &wf,
            &[
                ("seed", json!(42)),
                ("prompt", json!("a fox")),
                ("image", json!("in.png")),
            ],
        );
        assert_eq!(filled["3"]["inputs"]["seed"], 42);
        assert_eq!(filled["6"]["inputs"]["text"], "a photo of a fox, sharp");
        assert_eq!(filled["10"]["inputs"]["image"], "in.png");

        let history = json!({"abc": {"outputs": {
            "8": {"images": [{"filename": "tmp.png", "subfolder": "", "type": "temp"}]},
            "9": {"images": [{"filename": "ComfyUI_0001.png", "subfolder": "", "type": "output"}]}
        }}});
        assert_eq!(comfy_output(&history, "abc").unwrap().0, "ComfyUI_0001.png");
        assert!(comfy_output(&json!({}), "abc").is_none());
    }

    #[test]
    fn names_files_inside_the_workspace() {
        let dir = TempDir::new();
        let http = reqwest::Client::new();
        let s = ImageGenSettings::default();
        let e = env(&http, &s, dir.path(), None);
        let (path, shown) = destination(&e, None, "A Red Fox, at dawn!", "png").unwrap();
        assert_eq!(shown, "images/a-red-fox-at-dawn.png");
        std::fs::write(&path, b"x").unwrap();
        let (_, shown) = destination(&e, None, "A Red Fox, at dawn!", "png").unwrap();
        assert_eq!(shown, "images/a-red-fox-at-dawn-2.png");
        let (_, shown) = destination(&e, Some("art/Logo.jpg"), "x", "png").unwrap();
        assert_eq!(shown, "art/logo.png");
        assert!(destination(&e, Some("../escape.png"), "x", "png").is_err());
        assert!(destination(&e, Some("/etc/x.png"), "x", "png").is_err());
    }

    #[test]
    fn makes_a_small_thumbnail() {
        let b64 = STANDARD.encode(png(1024, 512));
        let thumb = thumbnail(&b64).unwrap();
        let bytes = STANDARD.decode(thumb).unwrap();
        assert_eq!(dimensions(&bytes), Some((320, 160)));
    }

    #[test]
    fn builtin_needs_no_address_and_is_offered_only_when_ready() {
        let conn = db::open_in_memory().unwrap();
        // Settings saved before the built-in engine existed still load.
        db::set_setting(
            &conn,
            SETTING_IMAGE_GEN,
            r#"{"provider":"drawthings","url":"http://127.0.0.1:7860"}"#,
        )
        .unwrap();
        let old = load(&conn).unwrap();
        assert_eq!((old.idle_minutes, old.engine_model.as_str()), (10, ""));

        let saved = save(
            &conn,
            ImageGenSettings {
                provider: "builtin".into(),
                engine_model: "flux2-klein-4b-q4".into(),
                idle_minutes: 9999,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(saved.idle_minutes, 240);
        assert!(saved.can_generate() && saved.can_edit());
        assert!(tool_defs(&saved, false).is_empty(), "not installed");
        let defs = tool_defs(&saved, true);
        assert_eq!(defs.len(), 2);
        let edit = &defs[1]["function"];
        assert_eq!(edit["name"], EDIT_TOOL);
        assert!(edit["parameters"]["properties"].get("strength").is_none());
        assert!(
            edit["parameters"]["properties"]
                .get("negative_prompt")
                .is_none()
        );
        let create_only = ImageGenSettings {
            engine_model: "z-image-turbo-q4".into(),
            ..saved.clone()
        };
        assert!(!create_only.can_edit());
        assert_eq!(
            tool_defs(&create_only, true).len(),
            1,
            "no image_edit for a create-only model"
        );
        let def = &defs[0]["function"];
        assert_eq!(def["name"], GENERATE_TOOL);
        assert!(
            def["description"]
                .as_str()
                .unwrap()
                .contains("FLUX.2 Klein 4B q4")
        );
        let props = &def["parameters"]["properties"];
        assert!(props.get("steps").is_some());
        assert!(
            props.get("negative_prompt").is_none(),
            "no dial that does nothing"
        );

        let unknown = ImageGenSettings {
            provider: "builtin".into(),
            engine_model: "sdxl".into(),
            ..Default::default()
        };
        assert!(
            save(&conn, unknown)
                .unwrap_err()
                .to_string()
                .contains("built-in image model")
        );
        let none = ImageGenSettings {
            provider: "builtin".into(),
            ..Default::default()
        };
        assert!(tool_defs(&none, true).is_empty(), "no model chosen");
    }

    #[tokio::test]
    async fn generates_with_the_builtin_engine() {
        let tmp = TempDir::new();
        let engine = crate::imageengine::ImageEngine::new(tmp.path());
        let http = reqwest::Client::new();
        let settings = ImageGenSettings {
            provider: "builtin".into(),
            engine_model: "flux2-klein-4b-q4".into(),
            ..Default::default()
        };
        let mut e = env(&http, &settings, tmp.path(), None);
        e.engine = Some(&engine);
        engine.set_launch(crate::imageengine::tests::fake_launch(engine.root(), &[]));

        // Not set up yet: a setup error, not an outage.
        let out = run(&e, GENERATE_TOOL, &json!({ "prompt": "a fox" })).await;
        assert!(!out.ok);
        assert!(
            out.text.contains("Set up") && out.text.contains("don't retry"),
            "{}",
            out.text
        );

        crate::imageengine::tests::mark_ready(engine.root(), "flux2-klein-4b-q4");
        let out = run(
            &e,
            GENERATE_TOOL,
            &json!({ "prompt": "a red fox in snow", "width": 100, "height": 70, "seed": 7, "steps": 2 }),
        )
        .await;
        assert!(out.ok, "{}", out.text);
        assert!(
            out.text
                .starts_with("Saved images/a-red-fox-in-snow.png (96×64, "),
            "{}",
            out.text
        );
        assert!(
            out.text
                .contains("with the built-in image engine (FLUX.2 Klein 4B q4; seed 7, 2 steps"),
            "{}",
            out.text
        );
        assert!(out.text.contains("peak memory 0.1 GB"), "{}", out.text);
        assert!(tmp.path().join("images/a-red-fox-in-snow.png").is_file());

        let out = run(
            &e,
            EDIT_TOOL,
            &json!({ "prompt": "make the fox blue", "path": "images/a-red-fox-in-snow.png" }),
        )
        .await;
        assert!(out.ok, "{}", out.text);
        assert!(
            out.text
                .starts_with("Saved images/make-the-fox-blue.png (96×64, "),
            "keeps the source size: {}",
            out.text
        );
        assert!(
            out.text
                .contains("edited from images/a-red-fox-in-snow.png"),
            "{}",
            out.text
        );
        assert!(
            tmp.path().join("images/a-red-fox-in-snow.png").is_file(),
            "original kept"
        );
        let staged: Vec<_> = std::fs::read_dir(engine.root().join("out"))
            .unwrap()
            .collect();
        assert!(staged.is_empty(), "staged source removed");
        engine.stop().await;

        // A create-only model says so instead of failing oddly.
        crate::imageengine::tests::mark_ready(engine.root(), "z-image-turbo-q4");
        let create_only = ImageGenSettings {
            engine_model: "z-image-turbo-q4".into(),
            ..settings.clone()
        };
        let mut e = env(
            &http,
            &create_only,
            tmp.path(),
            Some(STANDARD.encode(png(32, 32))),
        );
        e.engine = Some(&engine);
        let out = run(&e, EDIT_TOOL, &json!({ "prompt": "x" })).await;
        assert!(!out.ok);
        assert!(out.text.contains("not set up"), "{}", out.text);
    }

    #[tokio::test]
    async fn generates_with_an_openai_compatible_server() {
        let reply = json!({"created": 1, "data": [{"b64_json": STANDARD.encode(png(64, 48))}]});
        let (url, seen) =
            fake_server(vec![("application/json", reply.to_string().into_bytes())]).await;
        let dir = TempDir::new();
        let http = reqwest::Client::new();
        let s = ImageGenSettings {
            provider: "openai".into(),
            url,
            model: "x/z-image-turbo".into(),
            ..Default::default()
        };
        let out = run(
            &env(&http, &s, dir.path(), None),
            GENERATE_TOOL,
            &json!({"prompt": "a lighthouse", "width": 512, "height": 384}),
        )
        .await;
        assert!(out.ok, "{}", out.text);
        assert!(
            out.text.contains("Saved images/a-lighthouse.png (64×48"),
            "{}",
            out.text
        );
        assert!(dir.path().join("images/a-lighthouse.png").exists());
        assert_eq!(out.images.len(), 1);
        let req = &seen.await.unwrap()[0];
        assert!(req.starts_with("POST /v1/images/generations"), "{req}");
        assert!(req.contains(r#""size":"512x384""#), "{req}");

        let refused = run(
            &env(&http, &s, dir.path(), None),
            EDIT_TOOL,
            &json!({"prompt": "x"}),
        )
        .await;
        assert!(!refused.ok && refused.text.contains("not set up"));
    }

    #[tokio::test]
    async fn edits_with_an_openai_compatible_server() {
        let reply = json!({"created": 1, "data": [{"b64_json": STANDARD.encode(png(40, 30))}]});
        let (url, seen) =
            fake_server(vec![("application/json", reply.to_string().into_bytes())]).await;
        let dir = TempDir::new();
        let http = reqwest::Client::new();
        let s = ImageGenSettings {
            provider: "openai".into(),
            url,
            model: "flux2-klein-4b".into(),
            edit_model: "flux2-klein-edit-4b".into(),
            ..Default::default()
        };
        assert!(s.can_edit());
        let defs = tool_defs(&s, false);
        let edit = defs
            .iter()
            .find(|d| d["function"]["name"] == EDIT_TOOL)
            .unwrap();
        assert!(
            edit["function"]["parameters"]["properties"]
                .get("strength")
                .is_none(),
            "no strength dial for /images/edits"
        );
        let out = run(
            &env(&http, &s, dir.path(), Some(STANDARD.encode(png(40, 30)))),
            EDIT_TOOL,
            &json!({"prompt": "make it blue", "seed": 3}),
        )
        .await;
        assert!(out.ok, "{}", out.text);
        assert!(
            out.text
                .contains("edited from the latest image in the chat"),
            "{}",
            out.text
        );
        let req = &seen.await.unwrap()[0];
        assert!(req.starts_with("POST /v1/images/edits"), "{req}");
        assert!(
            req.to_lowercase()
                .contains("content-type: multipart/form-data; boundary="),
            "{req}"
        );
        assert!(
            req.contains("name=\"image\"; filename=\"image.png\"")
                && req.contains("Content-Type: image/png"),
            "{req}"
        );
        for (field, value) in [
            ("prompt", "make it blue"),
            ("model", "flux2-klein-edit-4b"),
            ("n", "1"),
            ("response_format", "b64_json"),
            ("seed", "3"),
        ] {
            assert!(
                req.contains(&format!("name=\"{field}\"\r\n\r\n{value}\r\n")),
                "{field}: {req}"
            );
        }
        assert!(
            !req.contains("name=\"size\""),
            "keeps the source size: {req}"
        );
    }

    #[tokio::test]
    async fn says_when_a_server_has_no_edit_route() {
        let (url, _) = fake_server(vec![("404 text/plain", b"Not Found".to_vec())]).await;
        let dir = TempDir::new();
        let http = reqwest::Client::new();
        let s = ImageGenSettings {
            provider: "openai".into(),
            url,
            model: "m".into(),
            edit_model: "e".into(),
            ..Default::default()
        };
        let out = run(
            &env(&http, &s, dir.path(), Some(STANDARD.encode(png(16, 16)))),
            EDIT_TOOL,
            &json!({"prompt": "x", "width": 512, "height": 512}),
        )
        .await;
        assert!(!out.ok);
        assert!(
            out.text.contains("has no /v1/images/edits") && out.text.contains("don't retry"),
            "{}",
            out.text
        );
    }

    #[tokio::test]
    async fn says_ollama_removed_image_generation_instead_of_calling_it_an_outage() {
        let (url, seen) = fake_server(vec![
            ("404 text/plain", b"404 page not found".to_vec()),
            ("application/json", br#"{"version":"0.40.19"}"#.to_vec()),
        ])
        .await;
        let dir = TempDir::new();
        let http = reqwest::Client::new();
        let s = ImageGenSettings {
            provider: "openai".into(),
            url: url.clone(),
            model: "x/z-image-turbo".into(),
            ..Default::default()
        };
        let out = run(
            &env(&http, &s, dir.path(), None),
            GENERATE_TOOL,
            &json!({"prompt": "a portrait"}),
        )
        .await;
        assert!(!out.ok);
        assert!(out.text.contains("Ollama 0.40.19"), "{}", out.text);
        assert!(
            out.text
                .contains("removed its experimental image generation in 0.32.6")
        );
        assert!(out.text.contains("not an outage") && out.text.contains("don't retry"));
        let seen = seen.await.unwrap();
        assert!(seen[1].starts_with("GET /api/version"), "{}", seen[1]);

        // Another server: a missing model is named, and also marked as setup.
        let (url, _) = fake_server(vec![
            (
                "404 application/json",
                br#"{"error":{"message":"model 'sdxl' not found"}}"#.to_vec(),
            ),
            ("404 text/plain", b"404 page not found".to_vec()),
        ])
        .await;
        let s = ImageGenSettings {
            url,
            model: "sdxl".into(),
            ..s
        };
        let out = run(
            &env(&http, &s, dir.path(), None),
            GENERATE_TOOL,
            &json!({"prompt": "x"}),
        )
        .await;
        assert!(
            out.text.contains("has no model named `sdxl`"),
            "{}",
            out.text
        );
        assert!(out.text.contains("don't retry"));

        // Nothing listening: ask the user to start it.
        let s = ImageGenSettings {
            url: "http://127.0.0.1:9".into(),
            ..s
        };
        let out = run(
            &env(&http, &s, dir.path(), None),
            GENERATE_TOOL,
            &json!({"prompt": "x"}),
        )
        .await;
        assert!(
            out.text.contains("not running or the address is wrong"),
            "{}",
            out.text
        );
    }

    #[tokio::test]
    async fn check_spots_ollama_and_a_missing_model() {
        let http = reqwest::Client::new();
        let (url, _) = fake_server(vec![(
            "application/json",
            br#"{"version":"0.40.19"}"#.to_vec(),
        )])
        .await;
        let s = ImageGenSettings {
            provider: "openai".into(),
            url,
            model: "x/z-image-turbo".into(),
            ..Default::default()
        };
        let err = check(&http, &s, None).await.unwrap_err();
        assert!(
            err.contains("Ollama 0.40.19") && err.contains("0.32.6"),
            "{err}"
        );

        let (url, _) = fake_server(vec![
            ("404 text/plain", b"404 page not found".to_vec()),
            (
                "application/json",
                br#"{"data":[{"id":"sd-turbo"}]}"#.to_vec(),
            ),
        ])
        .await;
        let s = ImageGenSettings { url, ..s };
        let err = check(&http, &s, None).await.unwrap_err();
        assert!(
            err.contains("no model `x/z-image-turbo`. It has: sd-turbo"),
            "{err}"
        );
    }

    #[tokio::test]
    async fn edits_the_latest_chat_image_with_draw_things() {
        let reply = json!({"images": [STANDARD.encode(png(96, 64))]});
        let (url, seen) =
            fake_server(vec![("application/json", reply.to_string().into_bytes())]).await;
        let dir = TempDir::new();
        let http = reqwest::Client::new();
        let s = ImageGenSettings {
            provider: "drawthings".into(),
            url,
            ..Default::default()
        };
        let latest = STANDARD.encode(png(96, 64));
        let out = run(
            &env(&http, &s, dir.path(), Some(latest.clone())),
            EDIT_TOOL,
            &json!({"prompt": "make it blue", "strength": 0.4, "file": "blue.png"}),
        )
        .await;
        assert!(out.ok, "{}", out.text);
        assert!(out.text.contains("images/blue.png"), "{}", out.text);
        assert!(
            out.text
                .contains("edited from the latest image in the chat")
        );
        let req = &seen.await.unwrap()[0];
        assert!(req.starts_with("POST /sdapi/v1/img2img"), "{req}");
        assert!(req.contains(r#""strength":0.4"#), "{req}");
        assert!(req.contains(r#""width":96"#), "{req}");
        assert!(req.contains(&latest), "the source image is sent");

        let none = run(
            &env(&http, &s, dir.path(), None),
            EDIT_TOOL,
            &json!({"prompt": "x"}),
        )
        .await;
        assert!(!none.ok && none.text.contains("no image in this chat"));
    }

    #[tokio::test]
    async fn runs_a_comfyui_workflow() {
        let image = png(32, 32);
        let (url, seen) = fake_server(vec![
            ("application/json", br#"{"prompt_id": "p1"}"#.to_vec()),
            ("application/json", br#"{}"#.to_vec()),
            (
                "application/json",
                json!({"p1": {"status": {"completed": true}, "outputs": {"9": {"images": [
                    {"filename": "ComfyUI_00001_.png", "subfolder": "", "type": "output"}
                ]}}}})
                .to_string()
                .into_bytes(),
            ),
            ("image/png", image),
        ])
        .await;
        let dir = TempDir::new();
        let http = reqwest::Client::new();
        let s = ImageGenSettings {
            provider: "comfyui".into(),
            url,
            workflow: r#"{"3": {"inputs": {"seed": "{{seed}}"}}, "6": {"inputs": {"text": "{{prompt}}"}}}"#.into(),
            ..Default::default()
        };
        let out = run(
            &env(&http, &s, dir.path(), None),
            GENERATE_TOOL,
            &json!({"prompt": "a teapot", "seed": 7}),
        )
        .await;
        assert!(out.ok, "{}", out.text);
        let seen = seen.await.unwrap();
        assert!(seen[0].starts_with("POST /prompt"));
        assert!(
            seen[0].contains(r#""seed":7"#) && seen[0].contains(r#""text":"a teapot""#),
            "{}",
            seen[0]
        );
        assert!(seen[1].starts_with("GET /history/p1"));
        assert!(
            seen[3].starts_with("GET /view?filename=ComfyUI_00001_.png"),
            "{}",
            seen[3]
        );
    }
}
