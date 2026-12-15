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
}

#[derive(Deserialize)]
struct ModelsResponse {
    data: Vec<ModelEntry>,
}

#[derive(Deserialize)]
struct ModelEntry {
    id: String,
}

#[derive(Deserialize, Debug)]
struct StreamChunk {
    #[serde(default)]
    choices: Vec<StreamChoice>,
    #[serde(default)]
    usage: Option<Usage>,
    #[serde(default)]
    error: Option<Value>,
}

#[derive(Deserialize, Debug)]
struct StreamChoice {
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
}

#[derive(Default)]
struct PartialCall {
    id: Option<String>,
    name: String,
    args: String,
}

impl OpenAiCompat {
    pub fn new(base_url: impl Into<String>, api_key: Option<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            api_key: api_key.filter(|k| !k.is_empty()),
            http: reqwest::Client::new(),
        }
    }

    fn req(&self, rb: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.api_key {
            Some(k) => rb.bearer_auth(k),
            None => rb,
        }
    }

    pub async fn list_models(&self) -> AppResult<Vec<ModelInfo>> {
        let res: ModelsResponse = self
            .req(self.http.get(format!("{}/models", self.base_url)))
            .timeout(std::time::Duration::from_secs(5))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(res
            .data
            .into_iter()
            // LM Studio lists embedding models too; they can't chat.
            .filter(|m| !m.id.to_ascii_lowercase().contains("embed"))
            .map(|m| ModelInfo {
                name: m.id,
                size: 0,
                parameter_size: None,
                family: None,
                quantization: None,
                modified_at: None,
            })
            .collect())
    }

    /// Streams a completion, translating it into the same chunk shape the
    /// Ollama client produces so the agent loop doesn't care which it talks to.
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
        if cancel.load(Ordering::SeqCst) {
            return Err(ollama::cancelled());
        }
        let mut use_logprobs = params.logprobs;
        let mut allow_retry = params.logprobs;
        let mut response_format = params.format.as_ref().and_then(response_format);
        let started = Instant::now();
        let res = loop {
            let mut body = json!({
                "model": model,
                "messages": to_openai_messages(messages),
                "stream": true,
                "stream_options": { "include_usage": true },
                "max_tokens": params.num_predict.unwrap_or(params.max_tokens),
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
            if let Some(think) = params.think {
                body["chat_template_kwargs"] = json!({ "enable_thinking": think });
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
            let request = self
                .req(
                    self.http
                        .post(format!("{}/chat/completions", self.base_url)),
                )
                .json(&body)
                .send();
            tokio::pin!(request);
            let res = tokio::select! {
                biased;
                _ = ollama::wait_cancelled(cancel) => return Err(ollama::cancelled()),
                res = &mut request => res?,
            };
            if !res.status().is_success() {
                let status = res.status();
                let text = res.text().await.unwrap_or_default();
                if allow_retry && crate::tokens::mentions_logprobs(&text) {
                    use_logprobs = false;
                    allow_retry = false;
                    continue;
                }
                // A server without structured output still answers; the
                // caller reads JSON out of free text.
                if response_format.is_some() && status.is_client_error() {
                    response_format = None;
                    continue;
                }
                return Err(AppError::Other(format!("server returned {status}: {text}")));
            }
            break res;
        };

        let mut calls: BTreeMap<usize, PartialCall> = BTreeMap::new();
        let mut completion_tokens = None;
        let mut prompt_tokens = None;
        let mut done_reason = None;
        let mut buf: Vec<u8> = Vec::new();
        let mut stream = res.bytes_stream();
        'outer: loop {
            let next = tokio::select! {
                biased;
                _ = ollama::wait_cancelled(cancel) => return Err(ollama::cancelled()),
                next = stream.next() => next,
            };
            let Some(bytes) = next else { break };
            buf.extend_from_slice(&bytes?);
            while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = buf.drain(..=pos).collect();
                let line = String::from_utf8_lossy(&line);
                let Some(data) = line.trim().strip_prefix("data:") else {
                    continue;
                };
                let data = data.trim();
                if data == "[DONE]" {
                    break 'outer;
                }
                let chunk: StreamChunk = serde_json::from_str(data)
                    .map_err(|e| AppError::Other(format!("bad stream chunk: {e}")))?;
                if let Some(err) = chunk.error {
                    let msg = err
                        .get("message")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    return Err(AppError::Other(msg.unwrap_or_else(|| err.to_string())));
                }
                if let Some(u) = chunk.usage {
                    completion_tokens = u.completion_tokens.or(completion_tokens);
                    prompt_tokens = u.prompt_tokens.or(prompt_tokens);
                }
                for choice in chunk.choices {
                    let text = choice.delta.content.filter(|t| !t.is_empty());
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
                        done_reason = Some(reason);
                    }
                }
            }
        }

        let tool_calls: Vec<ToolCall> = calls
            .into_values()
            .filter(|p| !p.name.is_empty() || !p.args.trim().is_empty())
            .map(|p| {
                let (arguments, parse_error) = assemble_arguments(&p.args);
                let name = if p.name.is_empty() {
                    "_invalid".to_string()
                } else {
                    p.name
                };
                ToolCall {
                    id: p.id,
                    function: ToolCallFunction { name, arguments },
                    parse_error,
                    raw: (!p.args.trim().is_empty()).then(|| p.args.clone()),
                }
            })
            .collect();
        let elapsed = started.elapsed();
        on_chunk(ChatChunk {
            message: (!tool_calls.is_empty()).then(|| ChatMessage {
                role: "assistant".into(),
                tool_calls: Some(tool_calls),
                ..Default::default()
            }),
            done: true,
            eval_count: completion_tokens,
            eval_duration: completion_tokens.map(|_| elapsed.as_nanos() as u64),
            prompt_eval_count: prompt_tokens,
            done_reason,
            ..Default::default()
        })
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
                json!({ "role": "assistant", "content": m.content, "tool_calls": calls })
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
}
