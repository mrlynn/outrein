//! Client for OpenAI-compatible chat servers: LM Studio, `mlx_lm.server`,
//! llama.cpp's server, vLLM and others. Streams `/chat/completions` over SSE and
//! reassembles tool-call argument fragments.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::context::GenParams;
use crate::error::{AppError, AppResult};
use crate::ollama::{self, ChatChunk, ChatMessage, ModelInfo, ToolCall, ToolCallFunction};

pub struct OpenAiCompat {
    base_url: String,
    api_key: Option<String>,
    http: reqwest::Client,
    omlx: bool,
    /// The built-in engine: the address and key come from `llamaengine`,
    /// which starts the router on first use.
    engine: bool,
    /// Ask for hosts that keep nothing of what they are sent.
    private: bool,
    /// A cloud provider the person connected, and the Keychain account of its
    /// key, which its spending is counted under.
    hosted: Option<(crate::hosted::Hosted, String)>,
}

#[derive(Deserialize)]
struct ModelsResponse {
    data: Vec<ModelEntry>,
}

#[derive(Deserialize)]
struct ModelEntry {
    id: String,
    #[serde(default)]
    owned_by: Option<String>,
    #[serde(default)]
    model_type: Option<String>,
    #[serde(default)]
    max_model_len: Option<u64>,
    /// llama.cpp's router: the per-request window of the instance.
    #[serde(default)]
    context_length: Option<u64>,
    /// llama.cpp's router: whether the model is in memory. Other servers may
    /// put anything here, so an odd shape is ignored.
    #[serde(default)]
    status: Option<Value>,
    /// llama.cpp's router: what the model takes in, read from its file.
    #[serde(default)]
    architecture: Option<Value>,
}

impl ModelEntry {
    /// A sleeping model has given its memory back, so it isn't loaded.
    fn loaded(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s["value"] == "loaded")
    }

    /// Only a yes counts. The router also says "text" when it couldn't read
    /// the file.
    fn sees(&self) -> bool {
        self.architecture
            .as_ref()
            .and_then(|a| a["input_modalities"].as_array())
            .is_some_and(|kinds| kinds.iter().any(|k| k == "image"))
    }
}

#[derive(Deserialize)]
struct ModelStatuses {
    models: Vec<ModelStatus>,
}

#[derive(Deserialize)]
struct ModelStatus {
    id: String,
    #[serde(default)]
    model_type: Option<String>,
    #[serde(default)]
    engine_type: Option<String>,
    #[serde(default)]
    max_context_window: Option<u64>,
    #[serde(default)]
    model_context_length: Option<u64>,
    #[serde(default)]
    loaded: bool,
    #[serde(default)]
    estimated_size: u64,
    #[serde(default)]
    config_model_type: Option<String>,
}

fn advertised_context(limits: &[Option<u64>]) -> Option<u32> {
    limits
        .iter()
        .flatten()
        .copied()
        .filter(|n| *n > 0)
        .min()
        .map(|n| n.min(u64::from(u32::MAX)) as u32)
}

fn capabilities(
    model_type: Option<&str>,
    context_length: Option<u32>,
) -> crate::backend::ModelCapabilities {
    let (chat, vision, embeddings) = match model_type {
        Some("llm") => (Some(true), Some(false), Some(false)),
        Some("vlm") => (Some(true), Some(true), Some(false)),
        Some("embedding" | "embeddings") => (Some(false), Some(false), Some(true)),
        Some("reranker" | "audio_tts" | "audio_stt" | "audio_sts") => {
            (Some(false), Some(false), Some(false))
        }
        _ => (None, None, None),
    };
    crate::backend::ModelCapabilities {
        chat,
        vision,
        embeddings,
        tools: None,
        model_type: model_type.map(str::to_owned),
        context_length,
    }
}

/// What the person reads when llama.cpp can't parse what a model wrote.
pub const UNREADABLE_REPLY: &str = "The engine couldn't read the model's reply, most likely a garbled tool request. Nothing in it was run. Send the message again, or try another model.";

/// llama.cpp reads tool calls out of the model's text with a grammar, and ends
/// the request when the text doesn't fit it ("...does not match the expected
/// peg-native format"). That is the model's slip, not the server's, so a run
/// can ask again. The error reaches us from any server built on llama.cpp.
fn unreadable_reply(error: &str) -> Option<AppError> {
    error
        .contains("The model produced output that does not match the expected")
        .then(|| AppError::ToolProtocol(UNREADABLE_REPLY.into()))
}

/// What the person reads when the model ran out of graphics memory.
pub const OUT_OF_GRAPHICS_MEMORY: &str = "This Mac ran out of graphics memory while the model was working, so Outrein restarted its engine. Close other apps that run models or heavy graphics, or choose a smaller model, then send the message again.";

/// llama.cpp's answer once the graphics chip has refused a step. From then on
/// that model answers every request this way until it is loaded again.
fn is_compute_error(e: &AppError) -> bool {
    matches!(e, AppError::Other(m) if m.contains("Compute error"))
}

#[derive(Deserialize, Debug)]
struct StreamChunk {
    #[serde(default)]
    choices: Vec<StreamChoice>,
    #[serde(default)]
    usage: Option<Usage>,
    /// llama.cpp's own timings, on the last chunk.
    #[serde(default)]
    timings: Option<Timings>,
    #[serde(default)]
    error: Option<Value>,
}

#[derive(Deserialize, Debug, Clone, Copy)]
struct Timings {
    #[serde(default)]
    prompt_ms: Option<f64>,
    #[serde(default)]
    predicted_ms: Option<f64>,
}

/// A wait this long before the first word, beyond reading the prompt, means
/// the server was loading the model.
const LOADING: std::time::Duration = std::time::Duration::from_millis(750);

fn nanos(ms: Option<f64>) -> Option<u64> {
    ms.filter(|ms| ms.is_finite() && *ms >= 0.0)
        .map(|ms| (ms * 1e6) as u64)
}

/// How long the model took to load, for a server that times the prompt but not
/// the load.
fn load_time(first_word: Option<std::time::Duration>, prompt_ns: Option<u64>) -> Option<u64> {
    let gap = first_word?.checked_sub(std::time::Duration::from_nanos(prompt_ns?))?;
    (gap >= LOADING).then_some(gap.as_nanos() as u64)
}

#[derive(Deserialize, Debug)]
struct StreamChoice {
    // This harness consumes one completion. Older compatible servers omit
    // the choice index; keep treating those responses as choice zero.
    #[serde(default)]
    index: Option<usize>,
    #[serde(default)]
    delta: Delta,
    #[serde(default)]
    finish_reason: Option<String>,
    /// OpenAI nests tokens under `content`. A missing or odd shape stays empty.
    #[serde(default, deserialize_with = "crate::tokens::deserialize_logprobs")]
    logprobs: Option<Vec<crate::tokens::WireLogprob>>,
}

#[derive(Deserialize, Debug, Default)]
struct Delta {
    #[serde(default)]
    content: Option<String>,
    /// The model's thinking, from servers that keep it apart (llama.cpp does).
    #[serde(default)]
    reasoning_content: Option<String>,
    /// What OpenRouter and vLLM call it.
    #[serde(default)]
    reasoning: Option<String>,
    #[serde(default)]
    tool_calls: Option<Vec<DeltaToolCall>>,
}

#[derive(Deserialize, Debug)]
struct DeltaToolCall {
    #[serde(default)]
    index: Option<usize>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    function: Option<DeltaFunction>,
}

#[derive(Deserialize, Debug)]
struct DeltaFunction {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    arguments: Option<String>,
}

#[derive(Deserialize, Debug)]
struct Usage {
    #[serde(default)]
    completion_tokens: Option<u64>,
    #[serde(default)]
    prompt_tokens: Option<u64>,
    /// Dollars, from providers that charge.
    #[serde(default)]
    cost: Option<f64>,
}

/// Settles what a request cost, however it ended. One that broke off has no
/// cost, and then the provider is asked before the next.
struct Bill<'a> {
    account: &'a str,
    cost: Option<f64>,
}

impl Drop for Bill<'_> {
    fn drop(&mut self) {
        crate::hosted::add_cost(self.account, self.cost);
    }
}

#[derive(Default)]
struct PartialCall {
    id: Option<String>,
    name: String,
    args: String,
}

/// Qwen3-Coder on OMLX can emit `ggrep`/`gglob` in raw generation.
/// Advertise unambiguous wire names instead of repairing unknown returned names.
/// Keep this request-scoped: custom tools with a conflicting name win unchanged.
fn tool_wire_names(omlx: bool, model: &str, tools: Option<&[Value]>) -> BTreeMap<String, String> {
    let mut names = BTreeMap::new();
    if !omlx || !model.to_ascii_lowercase().contains("qwen3-coder") {
        return names;
    }
    let offered: Vec<&str> = tools
        .into_iter()
        .flatten()
        .filter_map(|t| t["function"]["name"].as_str())
        .collect();
    for (local, wire) in [("grep", "search_text"), ("glob", "find_paths")] {
        if offered.contains(&local) && !offered.contains(&wire) {
            names.insert(local.into(), wire.into());
        }
    }
    names
}

fn apply_tool_wire_names(body: &mut Value, names: &BTreeMap<String, String>) {
    fn rename(function: &mut Value, names: &BTreeMap<String, String>) {
        if let Some(wire) = function["name"].as_str().and_then(|name| names.get(name)) {
            function["name"] = json!(wire);
        }
    }
    if names.is_empty() {
        return;
    }
    if let Some(tools) = body["tools"].as_array_mut() {
        for tool in tools {
            rename(&mut tool["function"], names);
        }
    }
    if let Some(messages) = body["messages"].as_array_mut() {
        for message in messages.iter_mut() {
            if let Some(calls) = message.get_mut("tool_calls").and_then(Value::as_array_mut) {
                for call in calls {
                    rename(&mut call["function"], names);
                }
            }
        }
        let note = tool_wire_note(names);
        if let Some(content) = messages
            .first_mut()
            .filter(|m| m["role"] == "system")
            .and_then(|m| m["content"].as_str().map(str::to_owned))
        {
            messages[0]["content"] = json!(format!("{content}\n\n{note}"));
        } else {
            messages.insert(0, json!({"role": "system", "content": note}));
        }
    }
}

fn tool_wire_note(names: &BTreeMap<String, String>) -> String {
    let aliases = names
        .iter()
        .map(|(local, wire)| format!("{wire} for {local}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "For tool calls in this session, use the advertised function names: {aliases}. These names refer to the same file tools described elsewhere in the instructions."
    )
}

/// Qwen3-Coder uses XML inside the server's native tool protocol. This is
/// format guidance, not permission to parse or execute XML found in prose.
fn native_tool_note(tools: Option<&[Value]>) -> String {
    let mut note = "Native tool-call format: every call must start with <tool_call>, contain <function=NAME> and complete <parameter=KEY>VALUE</parameter> elements, then close </function> and </tool_call>. Use the exact advertised function and parameter names and provide every required argument. Do not emit <name=...> tags or omit the > after a parameter name.".to_string();
    if tools
        .into_iter()
        .flatten()
        .any(|t| t["function"]["name"] == "list_dir")
    {
        note.push_str(" For example, to list the workspace:\n<tool_call>\n<function=list_dir>\n<parameter=path>\n.\n</parameter>\n</function>\n</tool_call>");
    }
    note
}

/// SSE assembly -> schema / unexecuted-markup check -> dispatch OR retry.
/// Never reconstruct missing values, close partial envelopes, or execute text.
fn native_protocol_problem(text: &str, calls: &[ToolCall], tools: &[Value]) -> Option<String> {
    for call in calls {
        if let Some(error) = &call.parse_error {
            return Some(format!(
                "Native tool `{}` has malformed arguments: {error}",
                call.function.name
            ));
        }
        if let Some(problem) = crate::failures::argument_problem(
            &call.function.name,
            &call.function.arguments,
            Some(tools),
        ) {
            return Some(format!(
                "Native tool `{}` has invalid arguments: {problem}. Supply the required values from the advertised schema.",
                call.function.name
            ));
        }
    }
    crate::completion::native_fragment(text, Some(tools)).map(|name| format!(
        "The server returned an unexecuted native tool-call fragment for `{name}` as answer text. No call in this response was executed. Send one complete native tool call with its required arguments; do not describe or quote the call."
    ))
}

impl OpenAiCompat {
    pub fn new(base_url: impl Into<String>, api_key: Option<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            api_key: api_key
                .map(|k| k.trim().to_string())
                .filter(|k| !k.is_empty()),
            http: reqwest::Client::new(),
            omlx: false,
            engine: false,
            private: false,
            hosted: None,
        }
    }

    /// Adds the rules for a cloud provider, when that is what `cfg` is.
    pub(crate) fn hosted(mut self, cfg: &crate::backend::BackendConfig) -> Self {
        self.private = cfg.hosted.is_some() || crate::hosted::known_address(&cfg.base_url);
        self.hosted = cfg.hosted.clone().zip(cfg.key_ref.clone());
        self
    }

    /// The built-in llama.cpp engine (see llamaengine.rs).
    pub fn engine() -> Self {
        let key = crate::llamaengine::get().map(|e| e.api_key());
        Self {
            engine: true,
            ..Self::new("", key)
        }
    }

    /// The built-in engine's behaviour against a stand-in server.
    #[cfg(test)]
    pub(crate) fn engine_at(base_url: impl Into<String>) -> Self {
        Self {
            engine: true,
            ..Self::new(base_url, None)
        }
    }

    /// Where requests go. For the built-in engine that starts it if needed.
    async fn base(&self) -> AppResult<String> {
        // Only tests give the built-in engine an address.
        if !self.engine || !self.base_url.is_empty() {
            return Ok(self.base_url.clone());
        }
        let engine = crate::llamaengine::get()
            .ok_or_else(|| AppError::Other("The built-in engine isn't set up.".into()))?;
        engine.ensure_running().await.map_err(AppError::Other)
    }

    fn req(&self, rb: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.api_key {
            Some(k) => rb.bearer_auth(k),
            None => rb,
        }
    }

    pub fn omlx(base_url: impl Into<String>, api_key: Option<String>) -> Self {
        Self {
            omlx: true,
            ..Self::new(base_url, api_key)
        }
    }

    async fn discovery_json<T: serde::de::DeserializeOwned>(&self, path: &str) -> AppResult<T> {
        let base = self.base().await?;
        let res = self
            .req(self.http.get(format!("{base}/{path}")))
            .timeout(std::time::Duration::from_secs(5))
            .send()
            .await?;
        if matches!(res.status().as_u16(), 401 | 403) {
            return Err(AppError::Other("Authentication rejected. Enter the server's API key in Settings → Models and test again.".into()));
        }
        Ok(res.error_for_status()?.json().await?)
    }

    /// Ordinary OpenAI servers need only /models. OMLX metadata is optional:
    /// /models (identity) -> /models/status (type + effective limits) -> chat catalog.
    pub async fn list_models(&self) -> AppResult<(Vec<ModelInfo>, Vec<String>)> {
        // The person chose these when they connected it, so listing them doesn't
        // go online.
        if let Some((hosted, _)) = &self.hosted {
            return Ok((
                hosted
                    .models
                    .iter()
                    .map(crate::hosted::Model::info)
                    .collect(),
                Vec::new(),
            ));
        }
        // The engine with nothing downloaded has nothing to list: don't start it.
        let local = if self.engine {
            let engine = crate::llamaengine::get()
                .ok_or_else(|| AppError::Other("The built-in engine isn't set up.".into()))?;
            let local = engine.models();
            if local.is_empty() {
                return Ok((Vec::new(), Vec::new()));
            }
            local
        } else {
            Vec::new()
        };
        let res: ModelsResponse = self.discovery_json("models").await?;
        let is_omlx = self.omlx
            || res
                .data
                .iter()
                .any(|m| m.owned_by.as_deref() == Some("omlx"));
        let mut warnings = Vec::new();
        let statuses = if is_omlx {
            match self.discovery_json::<ModelStatuses>("models/status").await {
                Ok(s) => s.models,
                Err(_) => {
                    warnings.push("OMLX capability details are unavailable. Check the API key and server version. Model types are unknown unless advertised; chat filtering and context limits may be incomplete.".into());
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };
        let models = res
            .data
            .into_iter()
            .filter_map(|m| {
                let status = statuses.iter().find(|s| s.id == m.id);
                let model_type = status
                    .and_then(|s| s.model_type.as_deref())
                    .or(m.model_type.as_deref())
                    .or_else(|| status.and_then(|s| s.engine_type.as_deref()));
                let (in_memory, sees) = (m.loaded(), m.sees());
                let mut caps = capabilities(
                    model_type,
                    advertised_context(&[
                        m.max_model_len,
                        m.context_length,
                        status.and_then(|s| s.max_context_window),
                        status.and_then(|s| s.model_context_length),
                    ]),
                );
                if caps.vision.is_none() && sees {
                    caps.vision = Some(true);
                }
                // Preserve the generic adapter's legacy embedding filter only when
                // the server has not positively identified a chat model.
                if caps.chat == Some(false)
                    || (caps.chat.is_none() && m.id.to_ascii_lowercase().contains("embed"))
                {
                    return None;
                }
                let on_disk = local.iter().find(|l| l.name == m.id).map(|l| l.size);
                Some(ModelInfo {
                    name: m.id,
                    size: on_disk.unwrap_or_else(|| status.map_or(0, |s| s.estimated_size)),
                    parameter_size: None,
                    family: status.and_then(|s| s.config_model_type.clone()),
                    quantization: None,
                    modified_at: None,
                    loaded: status.map_or(in_memory, |s| s.loaded),
                    capabilities: caps,
                    cloud: false,
                    price: None,
                })
            })
            .collect();
        Ok((models, warnings))
    }

    /// Streams a completion, translating it into the same chunk shape the
    /// Ollama client produces so the agent loop doesn't care which it talks to.
    ///
    /// When the built-in engine runs out of graphics memory it is restarted,
    /// and the request is sent once more if none of the reply had arrived.
    pub async fn chat_stream<F>(
        &self,
        model: &str,
        messages: &[ChatMessage],
        tools: Option<&[Value]>,
        params: &GenParams,
        cancel: &AtomicBool,
        mut on_chunk: F,
    ) -> AppResult<()>
    where
        F: FnMut(ChatChunk) -> AppResult<()>,
    {
        let mut may_retry = self.engine;
        loop {
            // The engine this request goes to, started now if it wasn't running.
            // Only that one may be stopped below.
            let address = if self.engine && !cancel.load(Ordering::SeqCst) {
                Some(self.base().await?)
            } else {
                None
            };
            let mut heard = false;
            let result = self
                .stream_once(model, messages, tools, params, cancel, |chunk| {
                    heard = true;
                    on_chunk(chunk)
                })
                .await;
            match result {
                Err(e) if self.engine && is_compute_error(&e) => {
                    if let (Some(engine), Some(address)) = (crate::llamaengine::get(), address) {
                        engine.stop_if_at(&address).await;
                    }
                    if heard || !may_retry || cancel.load(Ordering::SeqCst) {
                        return Err(AppError::Other(OUT_OF_GRAPHICS_MEMORY.into()));
                    }
                    may_retry = false;
                }
                other => return other,
            }
        }
    }

    async fn stream_once<F>(
        &self,
        model: &str,
        messages: &[ChatMessage],
        tools: Option<&[Value]>,
        params: &GenParams,
        cancel: &AtomicBool,
        mut on_chunk: F,
    ) -> AppResult<()>
    where
        F: FnMut(ChatChunk) -> AppResult<()>,
    {
        if cancel.load(Ordering::SeqCst) {
            return Err(ollama::cancelled());
        }
        let mut use_logprobs = params.logprobs;
        let mut allow_retry = params.logprobs;
        let mut response_format = params.format.as_ref().and_then(response_format);
        let mut send_think = true;
        let started = Instant::now();
        let wire_names = tool_wire_names(self.omlx, model, tools);
        let check_protocol = self.omlx
            && model.to_ascii_lowercase().contains("qwen3-coder")
            && tools.is_some_and(|t| !t.is_empty());
        let format_note = check_protocol.then(|| native_tool_note(tools));
        let input_tokens = crate::context::estimate_messages(messages)
            .saturating_add(
                tools
                    .map(|t| {
                        crate::context::estimate_tokens(
                            &serde_json::to_string(t).unwrap_or_default(),
                        )
                    })
                    .unwrap_or(0),
            )
            .saturating_add(if wire_names.is_empty() {
                0
            } else {
                crate::context::estimate_tokens(&tool_wire_note(&wire_names)) + 32
            });
        let input_tokens = input_tokens.saturating_add(
            format_note
                .as_deref()
                .map(crate::context::estimate_tokens)
                .unwrap_or(0)
                + if format_note.is_some() { 32 } else { 0 },
        );
        let output_tokens =
            params
                .num_predict
                .unwrap_or(params.max_tokens)
                .min(crate::context::available_output(
                    params.num_ctx,
                    input_tokens,
                ));
        // Tells a stop halfway from a reply whose cost is known.
        let mut bill = None;
        if let Some((hosted, account)) = &self.hosted {
            let key = self.api_key.as_deref().ok_or_else(|| {
                AppError::Other(
                    "Outrein has no key for this provider on this Mac. Connect it again in Settings › Models.".into(),
                )
            })?;
            tokio::select! {
                biased;
                _ = ollama::wait_cancelled(cancel) => return Err(ollama::cancelled()),
                ok = crate::hosted::allow(&self.base_url, key, account, hosted) => ok?,
            }
            bill = Some(Bill {
                account,
                cost: None,
            });
        }
        let res = loop {
            let mut body = json!({
                "model": model,
                "messages": to_openai_messages(messages),
                "stream": true,
                "stream_options": { "include_usage": true },
                "max_tokens": output_tokens,
            });
            if let Some(t) = params.temperature {
                body["temperature"] = json!(t);
            }
            if let Some(top_p) = params.top_p {
                body["top_p"] = json!(top_p);
            }
            if let Some(top_k) = params.top_k {
                body["top_k"] = json!(top_k);
            }
            if let Some(seed) = params.seed {
                body["seed"] = json!(seed);
            }
            // llama.cpp and MLX read this; servers that ignore unknown fields leave thinking alone.
            if let Some(think) = params.think.filter(|_| send_think) {
                if self.private {
                    body["reasoning"] = json!({ "enabled": think });
                } else {
                    body["chat_template_kwargs"] = json!({ "enable_thinking": think });
                }
            }
            if self.private {
                body["provider"] = crate::hosted::privacy();
            }
            if use_logprobs {
                body["logprobs"] = json!(true);
                body["top_logprobs"] = json!(crate::tokens::TOP_LOGPROBS);
            }
            if let Some(t) = tools {
                body["tools"] = Value::from(t.to_vec());
            }
            if let Some(f) = &response_format {
                body["response_format"] = f.clone();
            }
            apply_tool_wire_names(&mut body, &wire_names);
            if let Some(note) = &format_note {
                if body["messages"][0]["role"] == "system" {
                    let content = body["messages"][0]["content"].as_str().unwrap_or("");
                    body["messages"][0]["content"] = json!(format!("{content}\n\n{note}"));
                } else if let Some(messages) = body["messages"].as_array_mut() {
                    messages.insert(0, json!({"role":"system","content":note}));
                }
            }
            let request = self
                .req(
                    self.http
                        .post(format!("{}/chat/completions", self.base().await?)),
                )
                .json(&body)
                .send();
            let request = async {
                crate::usage::request_started();
                request.await
            };
            tokio::pin!(request);
            let res = tokio::select! {
                biased;
                _ = ollama::wait_cancelled(cancel) => return Err(ollama::cancelled()),
                res = &mut request => res?,
            };
            if !res.status().is_success() {
                let status = res.status();
                let text = ollama::read_error_body(res, cancel).await?;
                if allow_retry && crate::tokens::mentions_logprobs(&text) {
                    use_logprobs = false;
                    allow_retry = false;
                    continue;
                }
                // A server without structured output still answers; the
                // caller reads JSON out of free text.
                if response_format.is_some() && matches!(status.as_u16(), 400 | 404 | 422) {
                    response_format = None;
                    continue;
                }
                if self.engine
                    && text.contains("failed to load")
                    && let Some(engine) = crate::llamaengine::get()
                {
                    let name = body["model"].as_str().unwrap_or_default();
                    return Err(AppError::Other(engine.explain_failed_load(name)));
                }
                // Some models always think, and refuse to be told not to.
                if self.private
                    && status.as_u16() == 400
                    && body.get("reasoning").is_some()
                    && text.to_lowercase().contains("reasoning")
                {
                    send_think = false;
                    continue;
                }
                if let Some((hosted, _)) = &self.hosted
                    && let Some(e) = crate::hosted::explain(hosted.name(), status.as_u16(), &text)
                {
                    return Err(e);
                }
                if let Some(e) = unreadable_reply(&text) {
                    return Err(e);
                }
                return Err(AppError::Other(format!("server returned {status}: {text}")));
            }
            break res;
        };

        let mut calls: BTreeMap<usize, PartialCall> = BTreeMap::new();
        let mut response_text = String::new();
        let mut completion_tokens = None;
        let mut prompt_tokens = None;
        let mut cost = None;
        let mut timings: Option<Timings> = None;
        let mut first_word = None;
        let mut done_reason = None;
        let mut completed = false;
        let mut buf: Vec<u8> = Vec::new();
        let mut stream = res.bytes_stream();
        'outer: loop {
            let next = tokio::select! {
                biased;
                _ = ollama::wait_cancelled(cancel) => return Err(ollama::cancelled()),
                next = stream.next() => next,
            };
            let Some(bytes) = next else {
                // A finish reason does not make a partial trailing SSE line
                // safe to ignore: it may contain an error or more tool data.
                if !buf.iter().all(u8::is_ascii_whitespace) {
                    return Err(AppError::Other(
                        "server stream ended with an unterminated line".into(),
                    ));
                }
                break;
            };
            buf.extend_from_slice(&bytes?);
            while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = buf.drain(..=pos).collect();
                // Never repair wire bytes inside text or tool arguments: a
                // replacement character could turn corruption into a valid call.
                let line = std::str::from_utf8(&line)
                    .map_err(|e| AppError::Other(format!("invalid UTF-8 in server stream: {e}")))?;
                let Some(data) = line.trim().strip_prefix("data:") else {
                    continue;
                };
                let data = data.trim();
                if data == "[DONE]" {
                    completed = true;
                    break 'outer;
                }
                let chunk: StreamChunk = serde_json::from_str(data)
                    .map_err(|e| AppError::Other(format!("bad stream chunk: {e}")))?;
                first_word.get_or_insert_with(|| started.elapsed());
                timings = chunk.timings.or(timings);
                // Usage is cumulative, so publish the latest snapshot before
                // handling an error or EOF rather than waiting for completion.
                if let Some(u) = chunk.usage {
                    completion_tokens = u.completion_tokens.or(completion_tokens);
                    prompt_tokens = u.prompt_tokens.or(prompt_tokens);
                    cost = u.cost.or(cost);
                    on_chunk(ChatChunk {
                        eval_count: completion_tokens,
                        prompt_eval_count: prompt_tokens,
                        cost,
                        ..Default::default()
                    })?;
                }
                if let Some(err) = chunk.error {
                    let msg = err
                        .get("message")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    let msg = msg.unwrap_or_else(|| err.to_string());
                    return Err(unreadable_reply(&msg).unwrap_or(AppError::Other(msg)));
                }
                for choice in chunk.choices {
                    if choice.index.unwrap_or(0) != 0 {
                        continue;
                    }
                    if let Some(thinking) = choice
                        .delta
                        .reasoning_content
                        .or(choice.delta.reasoning)
                        .filter(|t| !t.is_empty())
                    {
                        on_chunk(ChatChunk {
                            message: Some(ChatMessage {
                                role: "assistant".into(),
                                thinking,
                                ..Default::default()
                            }),
                            ..Default::default()
                        })?;
                    }
                    let text = choice.delta.content.filter(|t| !t.is_empty());
                    if check_protocol && let Some(text) = &text {
                        response_text.push_str(text);
                    }
                    if text.is_some() || choice.logprobs.is_some() {
                        on_chunk(ChatChunk {
                            message: text.map(|text| ChatMessage::text("assistant", text)),
                            logprobs: choice.logprobs.clone(),
                            ..Default::default()
                        })?;
                    }
                    for (i, tc) in choice.delta.tool_calls.into_iter().flatten().enumerate() {
                        let p = calls.entry(tc.index.unwrap_or(i)).or_default();
                        if tc.id.is_some() {
                            p.id = tc.id;
                        }
                        if let Some(f) = tc.function {
                            if let Some(n) = f.name {
                                p.name.push_str(&n);
                            }
                            if let Some(a) = f.arguments {
                                p.args.push_str(&a);
                            }
                        }
                    }
                    if let Some(reason) = choice.finish_reason.filter(|s| !s.is_empty()) {
                        completed = true;
                        // A later parser-generated finish marker cannot undo
                        // an explicit output limit, even without usage data.
                        if done_reason.as_deref() != Some("length") {
                            done_reason = Some(reason);
                        }
                    }
                }
            }
        }

        // A transport EOF is not a model completion. In particular, never
        // dispatch assembled tool calls from an interrupted response.
        if !completed {
            return Err(AppError::Other(
                "server stream ended before a completion marker".into(),
            ));
        }

        // Some compatible servers overwrite `length` with `tool_calls` after
        // parsing a truncated tool envelope. Usage at the requested cap is
        // conservative evidence of exhaustion, regardless of that label.
        if done_reason.as_deref() == Some("length")
            || completion_tokens.is_some_and(|used| used >= u64::from(output_tokens))
        {
            done_reason = Some("length".into());
            calls.clear();
        }

        let mut tool_calls: Vec<ToolCall> = calls
            .into_values()
            .filter(|p| !p.name.is_empty() || !p.args.trim().is_empty())
            .map(|p| {
                let (arguments, parse_error) = assemble_arguments(&p.args);
                let name = if p.name.is_empty() {
                    "_invalid".to_string()
                } else {
                    wire_names
                        .iter()
                        .find(|(_, wire)| **wire == p.name)
                        .map(|(local, _)| local.clone())
                        .unwrap_or(p.name)
                };
                ToolCall {
                    id: p.id,
                    function: ToolCallFunction { name, arguments },
                    parse_error,
                    raw: (!p.args.trim().is_empty()).then(|| p.args.clone()),
                }
            })
            .collect();
        let protocol_problem = if check_protocol && done_reason.as_deref() != Some("length") {
            for call in &mut tool_calls {
                call.normalize();
            }
            // The response text still uses advertised wire names.
            let wire_tools: Vec<Value> = tools
                .unwrap()
                .iter()
                .cloned()
                .map(|mut t| {
                    if let Some(wire) = t["function"]["name"]
                        .as_str()
                        .and_then(|n| wire_names.get(n))
                    {
                        t["function"]["name"] = json!(wire);
                    }
                    t
                })
                .collect();
            native_protocol_problem("", &tool_calls, tools.unwrap())
                .or_else(|| native_protocol_problem(&response_text, &[], &wire_tools))
        } else {
            None
        };
        if protocol_problem.is_some() {
            tool_calls.clear();
            done_reason = Some("tool_protocol_error".into());
        }
        if let Some(bill) = &mut bill {
            bill.cost = cost;
        }
        let elapsed = started.elapsed();
        let prompt_eval_duration = nanos(timings.and_then(|t| t.prompt_ms));
        let wrote = nanos(timings.and_then(|t| t.predicted_ms)).filter(|ns| *ns > 0);
        on_chunk(ChatChunk {
            message: (!tool_calls.is_empty()).then(|| ChatMessage {
                role: "assistant".into(),
                tool_calls: Some(tool_calls),
                ..Default::default()
            }),
            done: true,
            eval_count: completion_tokens,
            // Without timings this counts loading and reading as writing.
            eval_duration: completion_tokens.map(|_| wrote.unwrap_or(elapsed.as_nanos() as u64)),
            prompt_eval_duration,
            load_duration: load_time(first_word, prompt_eval_duration),
            prompt_eval_count: prompt_tokens,
            done_reason,
            cost,
            ..Default::default()
        })?;
        if let Some(reason) = protocol_problem {
            return Err(AppError::ToolProtocol(reason));
        }
        Ok(())
    }
}

/// Empty argument text is a no-arg tool. Anything else must be JSON; a broken
/// fragment is reported instead of being run as `{}`.
fn assemble_arguments(raw: &str) -> (Value, Option<String>) {
    let raw = raw.trim();
    if raw.is_empty() {
        return (json!({}), None);
    }
    match serde_json::from_str::<Value>(raw) {
        Ok(v) => (v, None),
        Err(e) => (
            json!({}),
            Some(format!(
                "invalid JSON arguments: {e}; raw: {}",
                raw.chars().take(180).collect::<String>()
            )),
        ),
    }
}

/// Converts our messages into OpenAI's format, which needs call ids tying each
/// tool result to the call it answers.
fn to_openai_messages(messages: &[ChatMessage]) -> Vec<Value> {
    messages
        .iter()
        .map(|m| match m.role.as_str() {
            "tool" => json!({
                "role": "tool",
                "tool_call_id": m.tool_call_id.clone().unwrap_or_default(),
                "content": m.content,
            }),
            "assistant" if m.tool_calls.as_ref().is_some_and(|c| !c.is_empty()) => {
                let calls: Vec<Value> = m
                    .tool_calls
                    .iter()
                    .flatten()
                    .map(|c| {
                        json!({
                            "id": c.id.clone().unwrap_or_default(),
                            "type": "function",
                            "function": {
                                "name": c.function.name,
                                "arguments": c.function.arguments.to_string(),
                            }
                        })
                    })
                    .collect();
                let mut out =
                    json!({ "role": "assistant", "content": m.content, "tool_calls": calls });
                // Only set for a server that sent it (see `replay_thoughts`).
                if !m.thinking.is_empty() {
                    out["reasoning_content"] = json!(m.thinking);
                }
                out
            }
            _ => match m.images.as_ref().filter(|i| !i.is_empty()) {
                // OpenAI's vision format: text and images as content parts.
                Some(images) => {
                    let mut parts = Vec::with_capacity(images.len() + 1);
                    if !m.content.is_empty() {
                        parts.push(json!({ "type": "text", "text": m.content }));
                    }
                    parts.extend(images.iter().map(|b64| {
                        json!({
                            "type": "image_url",
                            "image_url": { "url": crate::vision::data_url(b64) },
                        })
                    }));
                    json!({ "role": m.role, "content": parts })
                }
                None => json!({ "role": m.role, "content": m.content }),
            },
        })
        .collect()
}

/// OpenAI's `response_format` for a structured-output setting: a schema
/// becomes `json_schema` (LM Studio, llama.cpp, MLX servers that support it).
/// Plain "json" sends nothing, since several local servers reject
/// `json_object`; the caller reads JSON out of the text instead.
fn response_format(format: &Value) -> Option<Value> {
    format.is_object().then(|| {
        json!({
            "type": "json_schema",
            "json_schema": { "name": "reply", "strict": false, "schema": format },
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn wire_names_are_scoped_collision_safe_and_preserve_history_ids() {
        let tools = vec![
            json!({"type":"function","function":{"name":"grep","parameters":{"type":"object"}}}),
            json!({"type":"function","function":{"name":"glob"}}),
        ];
        assert!(tool_wire_names(false, "Qwen3-Coder", Some(&tools)).is_empty());
        assert!(tool_wire_names(true, "Qwen3-8B", Some(&tools)).is_empty());
        assert!(tool_wire_names(true, "Qwen3-Coder", None).is_empty());
        let names = tool_wire_names(
            true,
            "mlx-community/Qwen3-Coder-30B-A3B-Instruct-4bit",
            Some(&tools),
        );
        let mut body = json!({"tools":tools,"messages":[
            {"role":"system","content":"Use grep to search."},
            {"role":"assistant","tool_calls":[{"id":"call1","function":{"name":"grep","arguments":"{\"pattern\":\"glob\"}"}},
                {"id":"call2","function":{"name":"verify","arguments":"{}"}}]},
            {"role":"tool","tool_call_id":"call1","content":"grep matched"}
        ]});
        apply_tool_wire_names(&mut body, &names);
        assert_eq!(body["tools"][0]["function"]["name"], "search_text");
        assert_eq!(body["tools"][1]["function"]["name"], "find_paths");
        assert_eq!(
            body["tools"][0]["function"]["parameters"],
            tools[0]["function"]["parameters"]
        );
        assert!(
            body["messages"][0]["content"]
                .as_str()
                .unwrap()
                .starts_with("Use grep to search.")
        );
        assert_eq!(
            body["messages"][1]["tool_calls"][0]["function"]["name"],
            "search_text"
        );
        assert_eq!(
            body["messages"][1]["tool_calls"][0]["function"]["arguments"],
            "{\"pattern\":\"glob\"}"
        );
        assert_eq!(
            body["messages"][1]["tool_calls"][1]["function"]["name"],
            "verify"
        );
        assert_eq!(
            body["messages"][2],
            json!({"role":"tool","tool_call_id":"call1","content":"grep matched"})
        );
        let mut conflicting = tools.clone();
        conflicting.push(json!({"function":{"name":"search_text"}}));
        let collision = tool_wire_names(true, "Qwen3-Coder", Some(&conflicting));
        assert!(!collision.contains_key("grep"));
        assert_eq!(collision.get("glob").unwrap(), "find_paths");
    }

    #[tokio::test]
    async fn omlx_maps_only_exact_advertised_names_after_fragment_assembly() {
        let body = concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"a\",\"function\":{\"name\":\"search_\",\"arguments\":\"{}\"}},{\"index\":1,\"function\":{\"name\":\"ggrep\",\"arguments\":\"{}\"}},{\"index\":2,\"function\":{\"name\":\"find_paths\",\"arguments\":\"{}\"}}]}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"text\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\ndata: [DONE]\n\n"
        );
        for offered in [true, false] {
            let url = serve_once(body).await;
            let tools = vec![
                json!({"function":{"name":"grep"}}),
                json!({"function":{"name":"glob"}}),
            ];
            let mut calls = Vec::new();
            OpenAiCompat::omlx(url, None)
                .chat_stream(
                    "Qwen3-Coder-30B-A3B-Instruct-4bit",
                    &[],
                    offered.then_some(tools.as_slice()),
                    &GenParams::default(),
                    &AtomicBool::new(false),
                    |ch| {
                        if let Some(m) = ch.message {
                            calls.extend(m.tool_calls.unwrap_or_default());
                        }
                        Ok(())
                    },
                )
                .await
                .unwrap();
            assert_eq!(
                calls[0].function.name,
                if offered { "grep" } else { "search_text" }
            );
            assert_eq!(calls[0].id.as_deref(), Some("a"));
            assert_eq!(calls[1].function.name, "ggrep");
            assert_eq!(
                calls[2].function.name,
                if offered { "glob" } else { "find_paths" }
            );
        }
    }

    async fn serve_once(body: &'static str) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut req = [0u8; 16384];
            let _ = sock.read(&mut req).await.unwrap();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });
        format!("http://{addr}/v1")
    }

    /// Answers each connection with the next reply, and counts them.
    async fn serve_each(
        replies: Vec<(u16, &'static str)>,
    ) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let served = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = served.clone();
        tokio::spawn(async move {
            for (status, body) in replies {
                let (mut sock, _) = listener.accept().await.unwrap();
                count.fetch_add(1, Ordering::SeqCst);
                let mut req = [0u8; 16384];
                let _ = sock.read(&mut req).await.unwrap();
                let resp = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
        });
        (format!("http://{addr}/v1"), served)
    }

    #[tokio::test]
    async fn out_of_graphics_memory_gets_one_fresh_start() {
        const REFUSED: (u16, &str) = (
            500,
            r#"{"error":{"code":500,"message":"Compute error.","type":"server_error"}}"#,
        );
        const GOOD: (u16, &str) = (
            200,
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
        );
        const HALFWAY: (u16, &str) = (
            200,
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\ndata: {\"error\":{\"message\":\"Compute error.\"}}\n\n",
        );
        // (the built-in engine, replies, requests made, how it ends)
        for (builtin, replies, requests, ends) in [
            (true, vec![REFUSED, GOOD], 2, None),
            (
                true,
                vec![REFUSED, REFUSED, GOOD],
                2,
                Some(OUT_OF_GRAPHICS_MEMORY),
            ),
            // Sending it again would show the start of the reply twice.
            (true, vec![HALFWAY, GOOD], 1, Some(OUT_OF_GRAPHICS_MEMORY)),
            // Someone else's server isn't ours to restart.
            (false, vec![REFUSED, GOOD], 1, Some("Compute error")),
        ] {
            let (url, served) = serve_each(replies).await;
            let client = if builtin {
                OpenAiCompat::engine_at(url)
            } else {
                OpenAiCompat::new(url, None)
            };
            let mut text = String::new();
            let result = client
                .chat_stream(
                    "m",
                    &[ChatMessage::text("user", "hi")],
                    None,
                    &GenParams::default(),
                    &AtomicBool::new(false),
                    |ch| {
                        text.push_str(&ch.message.map(|m| m.content).unwrap_or_default());
                        Ok(())
                    },
                )
                .await;
            assert_eq!(served.load(Ordering::SeqCst), requests);
            match ends {
                None => {
                    result.unwrap();
                    assert_eq!(text, "Hi");
                }
                Some(why) => assert!(result.unwrap_err().to_string().contains(why)),
            }
        }
    }

    #[tokio::test]
    async fn usage_at_output_cap_withholds_calls_even_when_server_says_tool_calls() {
        for (used, reason, expected_length) in [
            (Some(31), "tool_calls", false),
            (Some(32), "tool_calls", true),
            (Some(33), "tool_calls", true),
            (Some(32), "stop", true),
            (None, "length", true),
            (None, "tool_calls", false),
        ] {
            let body = format!(
                "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
                json!({
                    "choices": [{"delta": {"tool_calls": [{"index": 0, "id": "c", "function": {"name": "write_file", "arguments": "{}"}}]}, "finish_reason": reason}]
                }),
                json!({"choices":[], "usage": {"completion_tokens": used}})
            );
            let url = serve_once(Box::leak(body.into_boxed_str())).await;
            let c = OpenAiCompat::new(url, None);
            let params = crate::context::GenParams {
                num_predict: Some(32),
                ..Default::default()
            };
            let cancel = std::sync::atomic::AtomicBool::new(false);
            let mut calls = Vec::new();
            let mut reason = None;
            c.chat_stream(
                "m",
                &[ChatMessage::text("user", "hi")],
                Some(&[]),
                &params,
                &cancel,
                |ch| {
                    if let Some(m) = ch.message {
                        calls.extend(m.tool_calls.unwrap_or_default());
                    }
                    if ch.done {
                        reason = ch.done_reason;
                    }
                    Ok(())
                },
            )
            .await
            .unwrap();
            assert_eq!(
                reason.as_deref(),
                Some(if expected_length {
                    "length"
                } else {
                    "tool_calls"
                })
            );
            assert_eq!(calls.is_empty(), expected_length);
        }
    }

    #[tokio::test]
    async fn reassembles_streamed_tool_calls() {
        let url = serve_once(concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Let me look.\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"function\":{\"name\":\"read_file\",\"arguments\":\"{\\\"pa\"}}]}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"th\\\": \\\"a.txt\\\"}\"}}]}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}],\"usage\":{\"completion_tokens\":12}}\n\n",
            "data: [DONE]\n\n",
        ))
        .await;
        let c = OpenAiCompat::new(url, None);
        let mut text = String::new();
        let mut calls = Vec::new();
        let mut done = false;
        let cancel = std::sync::atomic::AtomicBool::new(false);
        c.chat_stream(
            "m",
            &[ChatMessage::text("user", "hi")],
            Some(&[]),
            &crate::context::GenParams::default(),
            &cancel,
            |ch| {
                if let Some(m) = ch.message {
                    text.push_str(&m.content);
                    calls.extend(m.tool_calls.unwrap_or_default());
                }
                done |= ch.done;
                Ok(())
            },
        )
        .await
        .unwrap();
        assert_eq!(text, "Let me look.");
        assert!(done);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].id.as_deref(), Some("call_1"));
        assert_eq!(calls[0].function.arguments["path"], "a.txt");
    }

    #[tokio::test]
    async fn surfaces_stream_errors() {
        let url = serve_once("data: {\"error\":{\"message\":\"model not loaded\"}}\n\n").await;
        let err = OpenAiCompat::new(url, None)
            .chat_stream(
                "m",
                &[],
                None,
                &crate::context::GenParams::default(),
                &std::sync::atomic::AtomicBool::new(false),
                |_| Ok(()),
            )
            .await
            .unwrap_err();
        assert!(err.to_string().contains("model not loaded"));
    }

    #[tokio::test]
    async fn premature_eof_never_completes_or_dispatches_tools() {
        for body in [
            "data: {\"choices\":[{\"delta\":{\"content\":\"Partial\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"write_file\",\"arguments\":\"{\\\"path\\\":\\\"a\\\",\\\"content\\\":\\\"b\\\"}\"}}]}}]}\n\n",
        ] {
            let url = serve_once(body).await;
            let mut completed = false;
            let mut calls = Vec::new();
            let err = OpenAiCompat::new(url, None)
                .chat_stream(
                    "m",
                    &[],
                    None,
                    &GenParams::default(),
                    &AtomicBool::new(false),
                    |chunk| {
                        completed |= chunk.done;
                        if let Some(message) = chunk.message {
                            calls.extend(message.tool_calls.unwrap_or_default());
                        }
                        Ok(())
                    },
                )
                .await
                .unwrap_err();
            assert!(err.to_string().contains("completion marker"));
            assert!(!completed);
            assert!(calls.is_empty());
        }
    }

    #[tokio::test]
    async fn explicit_finish_reason_is_a_completion_without_done_sentinel() {
        let url = serve_once(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Done\"},\"finish_reason\":\"stop\"}]}\n\n",
        ).await;
        let mut completed = false;
        OpenAiCompat::new(url, None)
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
            .await
            .unwrap();
        assert!(completed);
    }

    #[tokio::test]
    async fn cancellation_interrupts_a_stalled_http_error_body() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (ready, received) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0u8; 4096];
            let _read = socket.read(&mut request).await.unwrap();
            socket
                .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 1000\r\n\r\npartial error")
                .await
                .unwrap();
            let _ = ready.send(());
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        });
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        tokio::spawn(async move {
            received.await.unwrap();
            // Let the client consume the headers and block on the body, so
            // this exercises body cancellation rather than header cancellation.
            tokio::time::sleep(std::time::Duration::from_millis(80)).await;
            flag.store(true, Ordering::SeqCst);
        });
        let client = OpenAiCompat::new(format!("http://{addr}/v1"), None);
        let params = GenParams::default();
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            client.chat_stream("m", &[], None, &params, &cancel, |_| Ok(())),
        )
        .await
        .expect("Stop must not wait for the error body");
        assert!(result.unwrap_err().to_string().contains("cancelled"));
    }

    #[test]
    fn broken_argument_json_is_reported() {
        let (value, err) = assemble_arguments("{");
        assert_eq!(value, json!({}));
        assert!(err.unwrap().contains("invalid JSON"));
        let (value, err) = assemble_arguments("");
        assert!(err.is_none());
        assert_eq!(value, json!({}));
        let (value, err) = assemble_arguments("{\"path\":\"a\"}");
        assert!(err.is_none());
        assert_eq!(value["path"], "a");
    }

    #[test]
    fn images_become_content_parts() {
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        let msgs = vec![
            ChatMessage {
                images: Some(vec![png.into()]),
                ..ChatMessage::text("user", "What color?")
            },
            ChatMessage::text("assistant", "Red."),
        ];
        let v = to_openai_messages(&msgs);
        assert_eq!(v[0]["content"][0]["type"], "text");
        assert_eq!(v[0]["content"][0]["text"], "What color?");
        assert_eq!(v[0]["content"][1]["type"], "image_url");
        assert!(
            v[0]["content"][1]["image_url"]["url"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,iVBOR")
        );
        assert_eq!(v[1]["content"], "Red.");
    }

    #[test]
    fn converts_tool_messages_with_ids() {
        let msgs = vec![
            ChatMessage {
                role: "assistant".into(),
                tool_calls: Some(vec![ToolCall {
                    id: Some("c1".into()),
                    function: ToolCallFunction {
                        name: "list_dir".into(),
                        arguments: json!({"path": "."}),
                    },
                    parse_error: None,
                    raw: None,
                }]),
                ..Default::default()
            },
            ChatMessage {
                tool_call_id: Some("c1".into()),
                ..ChatMessage::text("tool", "a.txt")
            },
        ];
        let v = to_openai_messages(&msgs);
        assert_eq!(v[0]["tool_calls"][0]["id"], "c1");
        assert_eq!(
            v[0]["tool_calls"][0]["function"]["arguments"],
            "{\"path\":\".\"}"
        );
        assert_eq!(v[1]["tool_call_id"], "c1");
    }
    async fn discovery_server(
        responses: Vec<(&str, u16, String)>,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let responses: Vec<_> = responses
            .into_iter()
            .map(|(p, s, b)| (p.to_owned(), s, b))
            .collect();
        let task = tokio::spawn(async move {
            for (path, status, body) in responses {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                loop {
                    let mut chunk = [0; 4096];
                    let n = socket.read(&mut chunk).await.unwrap();
                    assert!(n > 0);
                    request.extend_from_slice(&chunk[..n]);
                    if request.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                let request = String::from_utf8(request).unwrap();
                assert!(request.starts_with(&format!("GET /v1/{path} ")));
                assert!(
                    request
                        .to_ascii_lowercase()
                        .contains("authorization: bearer test-key\r\n")
                );
                let response = format!(
                    "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            }
        });
        (format!("http://{addr}/v1"), task)
    }

    #[tokio::test]
    async fn omlx_discovery_filters_modalities_and_respects_effective_context() {
        let models = json!({"data": [
            {"id":"text", "max_model_len":40960}, {"id":"eyes"},
            {"id":"voice"}, {"id":"ears"}, {"id":"vectors"}, {"id":"rank"},
            {"id":"future"}, {"id":"embed-in-chat-name"}
        ]});
        let status = json!({"models": [
            {"id":"text", "model_type":"llm", "loaded":true, "estimated_size":1000, "max_context_window":16384, "model_context_length":40960},
            {"id":"eyes", "model_type":"vlm", "model_context_length":32768},
            {"id":"voice", "model_type":"audio_tts"}, {"id":"ears", "model_type":"audio_stt"},
            {"id":"vectors", "model_type":"embedding"}, {"id":"rank", "model_type":"reranker"},
            {"id":"future", "model_type":"new-type"}, {"id":"embed-in-chat-name", "model_type":"llm"}
        ]});
        let (url, task) = discovery_server(vec![
            ("models", 200, models.to_string()),
            ("models/status", 200, status.to_string()),
        ])
        .await;
        let mut list = crate::backend::list_all(vec![crate::backend::BackendConfig {
            id: "omlx".into(),
            name: "OMLX".into(),
            kind: crate::backend::Kind::Omlx,
            base_url: url,
            api_key: Some(" test-key ".into()),
            key_ref: None,
            enabled: true,
            builtin: true,
            auto: false,
            hosted: None,
        }])
        .await;
        task.await.unwrap();
        assert!(list.unreachable.is_empty());
        assert!(list.warnings.is_empty());
        assert_eq!(
            list.models
                .iter()
                .map(|m| m.name.as_str())
                .collect::<Vec<_>>(),
            ["text", "eyes", "future", "embed-in-chat-name"]
        );
        assert_eq!(list.models[0].capabilities.context_length, Some(16384));
        assert_eq!(list.models[0].capabilities.vision, Some(false));
        assert_eq!(list.models[1].capabilities.vision, Some(true));
        assert_eq!(list.models[2].capabilities.chat, None);
        assert!(list.models.iter().all(|m| m.capabilities.tools.is_none()));
        crate::backend::annotate_runtime(&mut list, &Default::default(), &[], None);
        assert!(
            list.models[0].loaded,
            "Ollama annotations must preserve OMLX runtime metadata"
        );
    }

    #[tokio::test]
    async fn generic_discovery_does_not_require_omlx_endpoints() {
        let (url, task) = discovery_server(vec![(
            "models",
            200,
            json!({"data":[{"id":"plain","max_model_len":8192},{"id":"embed-small"}]}).to_string(),
        )])
        .await;
        let (models, warnings) = OpenAiCompat::new(url, Some("test-key".into()))
            .list_models()
            .await
            .unwrap();
        task.await.unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].capabilities.chat, None);
        assert_eq!(models[0].capabilities.context_length, Some(8192));
        assert!(warnings.is_empty());
    }

    #[tokio::test]
    async fn custom_omlx_discovery_warns_on_missing_or_unreadable_metadata() {
        for (status, body) in [(404, "{}"), (403, "{}"), (200, "invalid json")] {
            let (url, task) = discovery_server(vec![
                (
                    "models",
                    200,
                    json!({"data":[{"id":"model","owned_by":"omlx","max_model_len":40960}]})
                        .to_string(),
                ),
                ("models/status", status, body.into()),
            ])
            .await;
            let (models, warnings) = OpenAiCompat::new(url, Some("test-key".into()))
                .list_models()
                .await
                .unwrap();
            task.await.unwrap();
            assert_eq!(models.len(), 1);
            assert_eq!(models[0].capabilities.chat, None);
            assert_eq!(models[0].capabilities.context_length, Some(40960));
            assert_eq!(warnings.len(), 1);
            assert!(!warnings[0].contains("test-key"));
        }
    }

    #[tokio::test]
    async fn discovery_authentication_error_is_actionable_and_does_not_echo_credentials() {
        let (url, task) = discovery_server(vec![("models", 401, "test-key".into())]).await;
        let error = OpenAiCompat::omlx(url, Some("test-key".into()))
            .list_models()
            .await
            .unwrap_err()
            .to_string();
        task.await.unwrap();
        assert!(error.contains("API key"));
        assert!(!error.contains("test-key"));
    }

    #[test]
    fn context_metadata_ignores_unknown_limits_and_never_exceeds_a_known_limit() {
        assert_eq!(advertised_context(&[None, Some(0)]), None);
        assert_eq!(
            advertised_context(&[Some(40960), Some(8192), Some(0)]),
            Some(8192)
        );
        assert_eq!(advertised_context(&[Some(u64::MAX)]), Some(u32::MAX));
        assert_eq!(advertised_context(&[Some(1024)]), Some(1024));
    }

    fn protocol_tools() -> Vec<Value> {
        vec![
            json!({"function":{"name":"read_file","parameters":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}}}),
            json!({"function":{"name":"write_file","parameters":{"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"}},"required":["path","content"]}}}),
            json!({"function":{"name":"ping","parameters":{"type":"object","properties":{}}}}),
        ]
    }

    #[test]
    fn native_protocol_validates_required_arguments_without_reconstructing_them() {
        let tools = protocol_tools();
        for args in [
            json!({}),
            json!({"path":null}),
            json!({"path":3}),
            json!([]),
        ] {
            let calls = vec![ToolCall::ok("read_file", args)];
            assert!(native_protocol_problem("", &calls, &tools).is_some());
        }
        assert!(
            native_protocol_problem(
                "",
                &[ToolCall::ok("read_file", json!({"path":"TASK.md"}))],
                &tools
            )
            .is_none()
        );
        assert!(native_protocol_problem("", &[ToolCall::ok("ping", json!({}))], &tools).is_none());
        let mut broken = ToolCall::ok("read_file", json!({}));
        broken.parse_error = Some("invalid JSON".into());
        assert!(
            native_protocol_problem("", &[broken], &tools)
                .unwrap()
                .contains("malformed")
        );
    }

    #[test]
    fn native_protocol_rejects_unexecuted_markup_but_preserves_documentation() {
        let tools = protocol_tools();
        let fragment = "<function=read_file>\n<parameter=path>\nTASK.md\n</parameter>\n</function>\n</tool_call>";
        for text in [
            fragment.to_string(),
            format!("I will read the task.\n\n{fragment}"),
            format!("<tool_call>\n{fragment}"),
        ] {
            assert!(native_protocol_problem(&text, &[], &tools).is_some());
        }
        for text in [
            format!("Here is an example:\n```xml\n{fragment}\n```"),
            format!("~~~xml\n{fragment}\n~~~"),
            "The `<function=read_file>` tag names the function.".into(),
            "<function=not_offered> is documentation.".into(),
            "Done. The tests passed.".into(),
        ] {
            assert!(
                native_protocol_problem(&text, &[], &tools).is_none(),
                "{text}"
            );
        }
        assert!(!native_tool_note(Some(&tools)).contains("<function=list_dir>"));
    }

    #[tokio::test]
    async fn omlx_rejects_an_entire_malformed_batch_before_dispatch_and_retains_usage() {
        let body = concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"write_file\",\"arguments\":\"{\\\"path\\\":\\\"forbidden.txt\\\",\\\"content\\\":\\\"no\\\"}\"}},{\"index\":1,\"function\":{\"name\":\"read_file\",\"arguments\":\"{}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n",
            "data: {\"usage\":{\"completion_tokens\":23,\"prompt_tokens\":50}}\n\ndata: [DONE]\n\n"
        );
        let mut calls = Vec::new();
        let mut stats = crate::ollama::TurnStats::default();
        let result = OpenAiCompat::omlx(serve_once(body).await, None)
            .chat_stream(
                "Qwen3-Coder",
                &[],
                Some(&protocol_tools()),
                &GenParams::default(),
                &AtomicBool::new(false),
                |chunk| {
                    stats.observe(&chunk);
                    if let Some(m) = chunk.message {
                        calls.extend(m.tool_calls.unwrap_or_default());
                    }
                    Ok(())
                },
            )
            .await;
        assert!(
            matches!(result, Err(AppError::ToolProtocol(ref why)) if why.contains("missing `path`"))
        );
        assert!(calls.is_empty());
        assert_eq!(stats.eval_count, Some(23));
        assert_eq!(stats.done_reason.as_deref(), Some("tool_protocol_error"));
    }

    #[tokio::test]
    async fn omlx_markup_check_is_scoped_and_never_overrides_output_exhaustion() {
        let body = "data: {\"choices\":[{\"delta\":{\"content\":\"<function=read_file>\\n<parameter=path>\\nTASK.md\\n</parameter>\\n</function>\\n</tool_call>\"},\"finish_reason\":\"stop\"}],\"usage\":{\"completion_tokens\":32}}\n\ndata: [DONE]\n\n";
        for (omlx, offered, cap, rejected) in [
            (true, true, 64, true),
            (false, true, 64, false),
            (true, false, 64, false),
            (true, true, 32, false),
        ] {
            let url = serve_once(body).await;
            let client = if omlx {
                OpenAiCompat::omlx(url, None)
            } else {
                OpenAiCompat::new(url, None)
            };
            let mut done = None;
            let tools = protocol_tools();
            let result = client
                .chat_stream(
                    "Qwen3-Coder",
                    &[],
                    offered.then_some(tools.as_slice()),
                    &GenParams {
                        num_predict: Some(cap),
                        ..Default::default()
                    },
                    &AtomicBool::new(false),
                    |chunk| {
                        if chunk.done {
                            done = chunk.done_reason;
                        }
                        Ok(())
                    },
                )
                .await;
            assert_eq!(matches!(result, Err(AppError::ToolProtocol(_))), rejected);
            if cap == 32 {
                assert_eq!(done.as_deref(), Some("length"));
            }
        }
    }
    #[tokio::test]
    async fn later_finish_marker_cannot_erase_stream_output_limit() {
        for later in ["stop", "tool_calls"] {
            for used in [None, Some(3)] {
                let body = format!(
                    "data: {}\n\ndata: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
                    json!({"choices":[{"delta":{},"finish_reason":"length"}]}),
                    json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"write","function":{"name":"write_file","arguments":"{}"}}]},"finish_reason":later}]}),
                    json!({"choices":[],"usage":{"prompt_tokens":10,"completion_tokens":used}})
                );
                let url = serve_once(Box::leak(body.into_boxed_str())).await;
                let mut calls = Vec::new();
                let mut stats = crate::ollama::TurnStats::default();
                OpenAiCompat::new(url, None)
                    .chat_stream(
                        "m",
                        &[],
                        None,
                        &GenParams {
                            num_predict: Some(32),
                            ..Default::default()
                        },
                        &AtomicBool::new(false),
                        |chunk| {
                            stats.observe(&chunk);
                            if let Some(m) = chunk.message {
                                calls.extend(m.tool_calls.unwrap_or_default());
                            }
                            Ok(())
                        },
                    )
                    .await
                    .unwrap();
                assert_eq!(stats.done_reason.as_deref(), Some("length"));
                assert!(
                    calls.is_empty(),
                    "truncated calls must never leave the client"
                );
                assert_eq!(stats.prompt_eval_count, Some(10));
                assert_eq!(stats.eval_count, used);
            }
        }
    }
    // Use raw bytes: a String fixture would hide the malformed wire encoding.
    async fn serve_raw_stream(body: Vec<u8>) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut req = [0u8; 16384];
            assert!(sock.read(&mut req).await.unwrap() > 0);
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            sock.write_all(header.as_bytes()).await.unwrap();
            sock.write_all(&body).await.unwrap();
        });
        format!("http://{addr}/v1")
    }

    #[tokio::test]
    async fn malformed_utf8_aborts_stream_and_withholds_all_pending_calls() {
        for invalid in [vec![0xff], vec![0xc3], vec![0xe2, 0x28, 0xa1]] {
            for in_tool in [true, false] {
                let prefix = format!(
                    "data: {}\n\ndata: {}\n\n",
                    json!({"choices":[],"usage":{"prompt_tokens":12,"completion_tokens":3}}),
                    json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"first","function":{"name":"write_file","arguments":"{\"path\":\"first.txt\",\"content\":\"valid\"}"}}]}}]})
                );
                let mut body = prefix.into_bytes();
                let corrupt = if in_tool {
                    json!({"choices":[{"delta":{"tool_calls":[{"index":1,"id":"second","function":{"name":"write_file","arguments":"{\"path\":\"second.txt\",\"content\":\"WIRE_MARKER\"}"}}]},"finish_reason":"tool_calls"}]})
                } else {
                    json!({"choices":[{"delta":{"content":"WIRE_MARKER"},"finish_reason":"tool_calls"}]})
                };
                let line = format!("data: {corrupt}\n\ndata: [DONE]\n\n");
                let (before, after) = line.split_once("WIRE_MARKER").unwrap();
                body.extend_from_slice(before.as_bytes());
                body.extend_from_slice(&invalid);
                body.extend_from_slice(after.as_bytes());
                let url = serve_raw_stream(body).await;
                let mut calls = Vec::new();
                let mut text = String::new();
                let mut completed = false;
                let mut stats = crate::ollama::TurnStats::default();
                let result = OpenAiCompat::new(url, None)
                    .chat_stream(
                        "m",
                        &[],
                        None,
                        &GenParams::default(),
                        &AtomicBool::new(false),
                        |chunk| {
                            stats.observe(&chunk);
                            completed |= chunk.done;
                            if let Some(m) = chunk.message {
                                calls.extend(m.tool_calls.unwrap_or_default());
                                text.push_str(&m.content);
                            }
                            Ok(())
                        },
                    )
                    .await;
                assert!(
                    result.is_err(),
                    "malformed encoding must not become executable JSON"
                );
                assert!(result.unwrap_err().to_string().contains("UTF-8"));
                assert!(
                    calls.is_empty(),
                    "even earlier valid calls must stay withheld"
                );
                assert!(text.is_empty(), "do not publish silently repaired text");
                assert!(!completed);
                assert_eq!(stats.prompt_eval_count, Some(12));
                assert_eq!(stats.eval_count, Some(3));
            }
        }
    }

    #[tokio::test]
    async fn valid_unicode_and_literal_replacement_character_are_preserved() {
        let expected = "café 日本語 🐧 �";
        let arguments = json!({"path":"unicode.txt","content":expected}).to_string();
        let body = format!(
            "data: {}\n\ndata: [DONE]\n\n",
            json!({"choices":[{"delta":{
            "content":expected,"tool_calls":[{"index":0,"id":"unicode","function":{"name":"write_file","arguments":arguments}}]
        },"finish_reason":"tool_calls"}]})
        );
        let url = serve_raw_stream(body.into_bytes()).await;
        let mut calls = Vec::new();
        let mut text = String::new();
        OpenAiCompat::new(url, None)
            .chat_stream(
                "m",
                &[],
                None,
                &GenParams::default(),
                &AtomicBool::new(false),
                |chunk| {
                    if let Some(m) = chunk.message {
                        text.push_str(&m.content);
                        calls.extend(m.tool_calls.unwrap_or_default());
                    }
                    Ok(())
                },
            )
            .await
            .unwrap();
        assert_eq!(text, expected);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].function.arguments["content"], expected);
    }
    #[tokio::test]
    async fn eof_with_unterminated_tail_withholds_calls_despite_finish_reason() {
        for tail in [
            b"data: {\"error\":{\"message\":\"failed\"}}".as_slice(),
            b"data: {\"choices\":[",
            b"data: [DONE]",
            b"data: \xff",
        ] {
            let prefix = format!(
                "data: {}\n\n",
                json!({
                    "choices":[{"delta":{"tool_calls":[{"index":0,"id":"pending","function":{"name":"write_file","arguments":"{}"}}]},"finish_reason":"tool_calls"}],
                    "usage":{"prompt_tokens":17,"completion_tokens":4}
                })
            );
            let mut body = prefix.into_bytes();
            body.extend_from_slice(tail);
            let url = serve_raw_stream(body).await;
            let mut calls = Vec::new();
            let mut completed = false;
            let mut stats = crate::ollama::TurnStats::default();
            let result = OpenAiCompat::new(url, None)
                .chat_stream(
                    "m",
                    &[],
                    None,
                    &GenParams::default(),
                    &AtomicBool::new(false),
                    |chunk| {
                        stats.observe(&chunk);
                        completed |= chunk.done;
                        if let Some(m) = chunk.message {
                            calls.extend(m.tool_calls.unwrap_or_default());
                        }
                        Ok(())
                    },
                )
                .await;
            assert!(
                result.is_err(),
                "a finish reason cannot hide an unterminated tail"
            );
            assert!(result.unwrap_err().to_string().contains("unterminated"));
            assert!(calls.is_empty());
            assert!(!completed);
            assert_eq!(stats.prompt_eval_count, Some(17));
            assert_eq!(stats.eval_count, Some(4));
        }
    }

    #[tokio::test]
    async fn complete_finish_with_clean_eof_still_dispatches_calls() {
        for (tail, expected_tokens) in [
            ("", None),
            (" \t\r", None),
            (
                "data: {\"choices\":[],\"usage\":{\"completion_tokens\":5}}\n\n",
                Some(5),
            ),
            ("data: [DONE]\n\n", None),
        ] {
            let body = format!(
                "data: {}\n\n{tail}",
                json!({"choices":[{"delta":{
                "tool_calls":[{"index":0,"id":"complete","function":{"name":"write_file","arguments":"{}"}}]
            },"finish_reason":"tool_calls"}]})
            );
            let url = serve_raw_stream(body.into_bytes()).await;
            let mut calls = Vec::new();
            let mut completed = false;
            let mut stats = crate::ollama::TurnStats::default();
            OpenAiCompat::new(url, None)
                .chat_stream(
                    "m",
                    &[],
                    None,
                    &GenParams::default(),
                    &AtomicBool::new(false),
                    |chunk| {
                        stats.observe(&chunk);
                        completed |= chunk.done;
                        if let Some(m) = chunk.message {
                            calls.extend(m.tool_calls.unwrap_or_default());
                        }
                        Ok(())
                    },
                )
                .await
                .unwrap();
            assert!(completed);
            assert_eq!(calls.len(), 1);
            assert_eq!(stats.eval_count, expected_tokens);
        }
    }
    #[tokio::test]
    async fn alternate_choices_do_not_contaminate_selected_response() {
        let body = format!(
            "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
            json!({"choices":[
                {"index":1,"delta":{"content":"wrong","reasoning_content":"wrong reasoning","tool_calls":[{"index":0,"id":"other","function":{"name":"write_file","arguments":"{}"}}]},"finish_reason":"length"},
                {"index":0,"delta":{"content":"Selected","reasoning_content":"selected reasoning","tool_calls":[{"index":0,"id":"selected","function":{"name":"read_","arguments":"{\"path\":"}}]}}
            ]}),
            json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"name":"file","arguments":"\"a.txt\"}"}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":17,"completion_tokens":5}})
        );
        let url = serve_raw_stream(body.into_bytes()).await;
        let mut text = String::new();
        let mut thinking = String::new();
        let mut calls = Vec::new();
        let mut stats = crate::ollama::TurnStats::default();
        OpenAiCompat::new(url, None)
            .chat_stream(
                "m",
                &[],
                None,
                &GenParams::default(),
                &AtomicBool::new(false),
                |chunk| {
                    stats.observe(&chunk);
                    if let Some(m) = chunk.message {
                        text.push_str(&m.content);
                        thinking.push_str(&m.thinking);
                        calls.extend(m.tool_calls.unwrap_or_default());
                    }
                    Ok(())
                },
            )
            .await
            .unwrap();
        assert_eq!(text, "Selected");
        assert_eq!(thinking, "selected reasoning");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].id.as_deref(), Some("selected"));
        assert_eq!(calls[0].function.name, "read_file");
        assert_eq!(calls[0].function.arguments, json!({"path":"a.txt"}));
        assert_eq!(stats.done_reason.as_deref(), Some("tool_calls"));
        assert_eq!(stats.prompt_eval_count, Some(17));
        assert_eq!(stats.eval_count, Some(5));
    }

    #[tokio::test]
    async fn alternate_choice_finish_cannot_complete_interrupted_primary() {
        let body = format!(
            "data: {}\n\ndata: {}\n\n",
            json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"pending","function":{"name":"write_file","arguments":"{}"}}]}}]}),
            json!({"choices":[{"index":1,"delta":{},"finish_reason":"stop"}]})
        );
        let url = serve_raw_stream(body.into_bytes()).await;
        let mut completed = false;
        let mut calls = Vec::new();
        let result = OpenAiCompat::new(url, None)
            .chat_stream(
                "m",
                &[],
                None,
                &GenParams::default(),
                &AtomicBool::new(false),
                |chunk| {
                    completed |= chunk.done;
                    if let Some(m) = chunk.message {
                        calls.extend(m.tool_calls.unwrap_or_default());
                    }
                    Ok(())
                },
            )
            .await;
        assert!(
            result.is_err(),
            "another choice cannot finish the primary response"
        );
        assert!(calls.is_empty());
        assert!(!completed);
    }
}
