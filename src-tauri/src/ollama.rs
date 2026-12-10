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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub name: String,
    pub size: u64,
    pub parameter_size: Option<String>,
    pub family: Option<String>,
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
}

#[derive(Deserialize)]
struct TagDetails {
    parameter_size: Option<String>,
    family: Option<String>,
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
    options: ChatOptions,
}

#[derive(Serialize)]
struct ChatOptions {
    num_ctx: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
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
                name: m.name,
                size: m.size,
                parameter_size: m.details.as_ref().and_then(|d| d.parameter_size.clone()),
                family: m.details.and_then(|d| d.family),
            })
            .collect())
    }

    /// Streams a chat completion, calling `on_chunk` for each parsed line.
    /// Returns when the backend reports `done`, the stream ends, or `cancel` is set.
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
        let request = self
            .http
            .post(format!("{}/api/chat", self.base_url))
            .json(&ChatRequest {
                model,
                messages,
                stream: true,
                tools,
                think: params.think,
                options: ChatOptions {
                    num_ctx: params.num_ctx,
                    temperature: params.temperature,
                },
            })
            .send();
        tokio::pin!(request);
        let res = tokio::select! {
            biased;
            _ = wait_cancelled(cancel) => return Err(cancelled()),
            res = &mut request => res?,
        };
        if !res.status().is_success() {
            let status = res.status();
            let body = res.text().await.unwrap_or_default();
            return Err(AppError::Other(format!("Ollama returned {status}: {body}")));
        }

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
                let chunk = parse_line(&line)?;
                let done = chunk.done;
                on_chunk(chunk)?;
                if done {
                    return Ok(());
                }
            }
        }
        if !buf.iter().all(u8::is_ascii_whitespace) {
            on_chunk(parse_line(&buf)?)?;
        }
        Ok(())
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
}
