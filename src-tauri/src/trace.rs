//! A timeline of one harness run: what was sent, what came back, and how long
//! it took. New chats record this as they run. Older chats are rebuilt from
//! the saved transcript.

use std::time::Instant;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::context::GenParams;
use crate::db::{self, Message};
use crate::error::{AppError, AppResult};
use crate::failures::{self, FailureKind, FailureRecord};
use crate::ollama::{ChatMessage, KeepAlive, ToolCall, TurnStats};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceStep {
    pub kind: String,
    pub title: String,
    pub body: String,
    pub at_ms: u64,
    pub duration_ms: Option<u64>,
    /// The exact chat request for a model turn: messages, tools, and options.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<StepRequest>,
    /// Usage and the reply text from the model server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response: Option<StepResponse>,
    /// System, tools, history, and reply against `num_ctx`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<ContextFill>,
    /// Set on a repair step that names one failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<FailureRecord>,
    /// Raw tool-call text, kept even when parsing failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    /// A subagent's own run, nested under the step that started it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<TraceStep>,
    /// Small JPEG thumbnails (base64) of images a tool made in this step.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
}

/// Messages, tool schemas, and options sent for one model turn.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepRequest {
    pub model_key: String,
    pub model: String,
    pub messages: Vec<ChatMessage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<Value>>,
    pub options: RequestOptions,
    #[serde(default)]
    pub known_tools: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestOptions {
    pub num_ctx: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub num_predict: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub think: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_alive: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
}

impl RequestOptions {
    pub fn from_params(params: &GenParams) -> Self {
        Self {
            num_ctx: params.num_ctx,
            temperature: params.temperature,
            top_p: params.top_p,
            top_k: params.top_k,
            seed: params.seed,
            num_predict: params.num_predict,
            think: params.think,
            keep_alive: params.keep_alive.as_ref().map(keep_alive_label),
            max_tokens: Some(params.max_tokens),
        }
    }

    pub fn to_params(&self) -> GenParams {
        let max_tokens = self.num_predict.or(self.max_tokens).unwrap_or(2048);
        GenParams {
            num_ctx: self.num_ctx,
            max_tokens,
            temperature: self.temperature,
            top_p: self.top_p,
            top_k: self.top_k,
            seed: self.seed,
            num_predict: self.num_predict,
            think: self.think,
            keep_alive: self
                .keep_alive
                .as_deref()
                .map(|value| crate::ollama::keep_alive_from_setting(Some(value))),
            logprobs: true,
            format: None,
        }
    }
}

fn keep_alive_label(value: &KeepAlive) -> String {
    match value {
        KeepAlive::Seconds(n) => n.to_string(),
        KeepAlive::Duration(text) => text.clone(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepResponse {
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
    /// Dollars, when a cloud provider charged for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    pub content: String,
    /// Compact token probabilities, when this step asked for them or the server sent them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<crate::tokens::TokenLens>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextFill {
    pub system: u64,
    pub tools: u64,
    pub history: u64,
    pub reply: u64,
    pub num_ctx: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_eval_count: Option<u64>,
    /// Ollama filled the window, so part of the prompt was dropped.
    pub truncated: bool,
    /// The harness shortened older tool output before sending.
    pub compacted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchLink {
    pub id: String,
    pub title: String,
    pub fork_step: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForkFile {
    pub path: String,
    pub existed: bool,
    pub original: String,
    pub proposed: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureHit {
    pub trace_id: String,
    pub title: String,
    pub model: Option<String>,
    pub step_index: usize,
    pub kind: String,
    pub label: String,
    pub excerpt: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceView {
    pub id: String,
    pub conversation_id: Option<String>,
    pub source: String,
    pub title: String,
    pub model: Option<String>,
    pub created_at: String,
    pub steps: Vec<TraceStep>,
    /// `recorded` when a model step kept its full request, otherwise `rebuilt`.
    pub origin: String,
    /// False for a transcript rebuild and for runs saved before requests were stored.
    pub replayable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_title: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parent_steps: Vec<TraceStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fork_step: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub branches: Vec<BranchLink>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fork_files: Vec<ForkFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fork_workspace: Option<String>,
    /// Local energy and hosted-price estimate. Absent only before it is attached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate: Option<crate::cost::CostEstimate>,
}

/// Totals over every model step of a run, subagents included.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub model_steps: u32,
    pub prompt_tokens: u64,
    pub reply_tokens: u64,
}

impl Usage {
    pub fn add(&mut self, other: Usage) {
        self.model_steps += other.model_steps;
        self.prompt_tokens += other.prompt_tokens;
        self.reply_tokens += other.reply_tokens;
    }
}

pub fn usage(steps: &[TraceStep]) -> Usage {
    let mut total = Usage::default();
    for sample in timing_samples(steps) {
        total.model_steps += 1;
        total.prompt_tokens += sample.prompt_tokens.unwrap_or(0);
        total.reply_tokens += sample.completion_tokens.unwrap_or(0);
    }
    total
}

/// Model steps become timing samples. A pass flag is applied by the caller so
/// a multi-step run counts as one probe, not one pass per step.
pub fn timing_samples(steps: &[TraceStep]) -> Vec<crate::cost::TimingSample> {
    // A subagent's model steps cost the same as the main agent's.
    let mut flat: Vec<&TraceStep> = Vec::new();
    fn walk<'a>(steps: &'a [TraceStep], out: &mut Vec<&'a TraceStep>) {
        for step in steps {
            out.push(step);
            walk(&step.children, out);
        }
    }
    walk(steps, &mut flat);
    flat.into_iter()
        .filter(|step| step.kind == "model")
        .filter_map(|step| {
            let response = step.response.as_ref()?;
            Some(crate::cost::TimingSample {
                load_ns: response.load_duration,
                prompt_eval_ns: response.prompt_eval_duration,
                eval_ns: response.eval_duration,
                total_ns: response.total_duration,
                wall_ms: step.duration_ms,
                prompt_tokens: response.prompt_eval_count,
                completion_tokens: response.eval_count,
                passed: false,
            })
        })
        .collect()
}

pub struct Builder {
    pub model: String,
    started: Instant,
    steps: Vec<TraceStep>,
    pending: Option<StepRequest>,
}

impl Builder {
    pub fn new(model: &str) -> Self {
        Self {
            model: model.to_string(),
            started: Instant::now(),
            steps: Vec::new(),
            pending: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    pub fn elapsed(&self) -> std::time::Duration {
        self.started.elapsed()
    }

    /// What the turn is on right now, in a few words.
    pub fn doing(&self) -> String {
        let turns = self.count_kind("model");
        if self.count_kind("template") > turns || turns == 0 {
            return "Thinking".into();
        }
        // The calls of the last reply run in order; the first one without a
        // result is under way.
        let since = self
            .steps
            .iter()
            .rposition(|s| s.kind == "model")
            .unwrap_or(0);
        let of = |kind: &'static str| self.steps[since..].iter().filter(move |s| s.kind == kind);
        let Some(call) = of("tool_call").nth(of("tool_result").count()) else {
            return "Finishing up".into();
        };
        let name = call.title.trim_start_matches("Tool call · ");
        let args: Value = serde_json::from_str(&call.body).unwrap_or_default();
        let label =
            crate::ratchet_log::call_label(&serde_json::json!({ "name": name, "arguments": args }));
        format!("Using {}", label.replace('`', ""))
    }

    pub fn has_kind(&self, kind: &str) -> bool {
        self.steps.iter().any(|s| s.kind == kind)
    }

    pub fn count_kind(&self, kind: &str) -> usize {
        self.steps.iter().filter(|s| s.kind == kind).count()
    }

    pub fn step(
        &mut self,
        kind: &str,
        title: impl Into<String>,
        body: impl Into<String>,
        duration_ms: Option<u64>,
    ) {
        self.steps.push(blank_step(
            kind,
            title,
            body,
            self.started.elapsed().as_millis() as u64,
            duration_ms,
        ));
    }

    /// Remembers the exact request, and writes the setup steps the first time.
    pub fn begin_turn(
        &mut self,
        messages: &[ChatMessage],
        tools: Option<&[Value]>,
        prompt_mode: bool,
        params: &GenParams,
        model_name: &str,
        known_tools: &[String],
    ) {
        if !self.has_kind("system") {
            let system = messages
                .iter()
                .find(|m| m.role == "system")
                .map(|m| m.content.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "No system prompt on this turn.".into());
            self.step("system", "System prompt", system, None);
            let tools_body = if let Some(tools) = tools {
                serde_json::to_string_pretty(tools).unwrap_or_else(|_| "[]".into())
            } else if prompt_mode {
                "Prompt mode: the tool schemas are written into the system prompt, not sent as an API tools array.".into()
            } else {
                "Tools are off, so this turn is a plain chat.".into()
            };
            self.step("tools", "Tool schemas", tools_body, None);
        }
        let n = self.count_kind("template") + 1;
        self.step(
            "template",
            format!("Messages sent · turn {n}"),
            render_chat(messages),
            None,
        );
        self.pending = Some(StepRequest {
            model_key: self.model.clone(),
            model: model_name.to_string(),
            messages: without_images(messages),
            tools: tools.map(|tools| tools.to_vec()),
            options: RequestOptions::from_params(params),
            known_tools: known_tools.to_vec(),
        });
    }

    /// Attaches the pending request and names any failure in this model turn.
    pub fn end_turn(
        &mut self,
        answer: &str,
        calls: &[ToolCall],
        tps: Option<f64>,
        duration_ms: u64,
        stats: &TurnStats,
    ) {
        let request = self.pending.clone();
        let n = self.count_kind("model") + 1;
        let body = if answer.trim().is_empty() {
            "(no text — the model asked for tools)".to_string()
        } else {
            answer.to_string()
        };
        let mut model = blank_step(
            "model",
            format!("Model turn {n}"),
            body,
            self.started.elapsed().as_millis() as u64,
            Some(duration_ms),
        );
        model.request = request.clone();
        model.response = Some(response_from(answer, stats));
        model.context = request.as_ref().map(|req| context_fill(req, answer, stats));
        self.steps.push(model);
        let system = request
            .as_ref()
            .and_then(|req| {
                req.messages
                    .iter()
                    .find(|m| m.role == "system")
                    .map(|m| m.content.clone())
            })
            .unwrap_or_default();
        let user = request
            .as_ref()
            .and_then(|req| {
                req.messages
                    .iter()
                    .rev()
                    .find(|message| {
                        message.role == "user" && !message.content.contains("<tool_result")
                    })
                    .map(|message| message.content.clone())
            })
            .unwrap_or_default();
        let instructions = format!("{system}\n{user}");
        let known = request
            .as_ref()
            .map(|req| req.known_tools.clone())
            .unwrap_or_default();
        let tools = request.as_ref().and_then(|req| req.tools.clone());
        let failures = failures::classify(&failures::ClassifyInput {
            answer,
            calls,
            known_tools: &known,
            tools: tools.as_deref(),
            stats,
            system: &instructions,
        });
        for failure in failures {
            let mut repair = blank_step(
                "repair",
                format!("Repair · {}", failure.label),
                failure.why.clone(),
                self.started.elapsed().as_millis() as u64,
                None,
            );
            repair.raw = Some(failure.raw.clone());
            repair.failure = Some(failure);
            self.steps.push(repair);
        }
        for call in calls {
            let args = serde_json::to_string_pretty(&call.function.arguments)
                .unwrap_or_else(|_| call.function.arguments.to_string());
            let kind = if call.function.name == "verify" {
                "verify"
            } else {
                "tool_call"
            };
            let mut step = blank_step(
                kind,
                format!("Tool call · {}", call.function.name),
                args,
                self.started.elapsed().as_millis() as u64,
                None,
            );
            step.raw = call.raw.clone();
            self.steps.push(step);
        }
        let timing = match tps {
            Some(tps) => format!("This turn took {duration_ms} ms, about {tps:.1} tokens/sec."),
            None => format!("This turn took {duration_ms} ms."),
        };
        self.step("timing", "Timing", timing, Some(duration_ms));
    }

    /// Keeps the request when the model server fails before a reply.
    pub fn abandon_turn(&mut self, error: &str) {
        let mut step = blank_step(
            "repair",
            "The model request failed",
            error,
            self.started.elapsed().as_millis() as u64,
            None,
        );
        step.request = self.pending.clone();
        self.steps.push(step);
    }

    pub fn steps(&self) -> &[TraceStep] {
        &self.steps
    }

    /// Adds a step that carries another run's steps, such as a subagent's.
    pub fn nest(
        &mut self,
        kind: &str,
        title: impl Into<String>,
        body: impl Into<String>,
        duration_ms: Option<u64>,
        children: Vec<TraceStep>,
    ) {
        self.step(kind, title, body, duration_ms);
        if let Some(last) = self.steps.last_mut() {
            last.children = children;
        }
    }
}

pub fn begin(state: &crate::AppState, conv: &str, model: &str) {
    state
        .trace_logs
        .lock()
        .unwrap()
        .insert(conv.to_string(), Builder::new(model));
}

#[allow(clippy::too_many_arguments)]
pub fn record_request(
    state: &crate::AppState,
    conv: &str,
    messages: &[ChatMessage],
    tools: Option<&[Value]>,
    prompt_mode: bool,
    params: &GenParams,
    model_name: &str,
    known_tools: &[String],
) {
    let mut logs = state.trace_logs.lock().unwrap();
    let Some(builder) = logs.get_mut(conv) else {
        return;
    };
    builder.begin_turn(
        messages,
        tools,
        prompt_mode,
        params,
        model_name,
        known_tools,
    );
}

pub fn record_model(
    state: &crate::AppState,
    conv: &str,
    answer: &str,
    calls: &[ToolCall],
    tps: Option<f64>,
    duration_ms: u64,
    stats: &TurnStats,
) {
    let mut logs = state.trace_logs.lock().unwrap();
    let Some(builder) = logs.get_mut(conv) else {
        return;
    };
    builder.end_turn(answer, calls, tps, duration_ms, stats);
}

pub fn record_abandoned(state: &crate::AppState, conv: &str, error: &str) {
    let mut logs = state.trace_logs.lock().unwrap();
    let Some(builder) = logs.get_mut(conv) else {
        return;
    };
    builder.abandon_turn(error);
}

pub fn record_tool_result(
    state: &crate::AppState,
    conv: &str,
    name: &str,
    ok: bool,
    output: &str,
    duration_ms: Option<u64>,
) {
    let mut logs = state.trace_logs.lock().unwrap();
    let Some(builder) = logs.get_mut(conv) else {
        return;
    };
    builder.tool_result(name, ok, output, duration_ms);
}

impl Builder {
    pub fn tool_result(&mut self, name: &str, ok: bool, output: &str, duration_ms: Option<u64>) {
        let status = if ok { "ok" } else { "failed" };
        let kind = if name == "verify" {
            "verify"
        } else {
            "tool_result"
        };
        let title = if name == "verify" {
            format!("Verify · {status}")
        } else {
            format!("Tool result · {name} · {status}")
        };
        self.step(kind, title, clip(output, 8000), duration_ms);
        if !ok {
            confirm_sent_back(&mut self.steps, name, output);
        }
    }
}

/// Adds thumbnails of a tool's images to the latest step, which is its result.
pub fn attach_images(state: &crate::AppState, conv: &str, images: &[String]) {
    let thumbs: Vec<String> = images
        .iter()
        .filter_map(|b64| crate::imagegen::thumbnail(b64))
        .collect();
    if thumbs.is_empty() {
        return;
    }
    let mut logs = state.trace_logs.lock().unwrap();
    if let Some(step) = logs.get_mut(conv).and_then(|b| b.steps.last_mut()) {
        step.images.extend(thumbs);
    }
}

pub fn record_note(state: &crate::AppState, conv: &str, kind: &str, title: &str, body: &str) {
    let mut logs = state.trace_logs.lock().unwrap();
    let Some(builder) = logs.get_mut(conv) else {
        return;
    };
    builder.step(kind, title, body, None);
}

/// Like [`record_note`], with how long the step took.
pub fn record_step(
    state: &crate::AppState,
    conv: &str,
    kind: &str,
    title: &str,
    body: &str,
    duration_ms: Option<u64>,
) {
    let mut logs = state.trace_logs.lock().unwrap();
    let Some(builder) = logs.get_mut(conv) else {
        return;
    };
    builder.step(kind, title, body, duration_ms);
}

/// Starts a separate timeline under `key`, for a subagent of the run at `conv`.
pub fn begin_child(state: &crate::AppState, key: &str, model: &str) {
    begin(state, key, model);
}

/// Ends the timeline at `key` and nests its steps under one step of the run at `parent`.
pub fn finish_child(
    state: &crate::AppState,
    key: &str,
    parent: &str,
    title: &str,
    body: &str,
    duration_ms: u64,
) {
    let mut logs = state.trace_logs.lock().unwrap();
    let Some(child) = logs.remove(key) else {
        return;
    };
    let mut steps = child.steps;
    annotate_recovery(&mut steps);
    if let Some(builder) = logs.get_mut(parent) {
        builder.nest("subagent", title, body, Some(duration_ms), steps);
    }
}

pub fn finish(state: &crate::AppState, conv: &str, title: &str) {
    let builder = state.trace_logs.lock().unwrap().remove(conv);
    let Some(builder) = builder else {
        return;
    };
    if builder.is_empty() {
        return;
    }
    let mut steps = builder.steps.clone();
    annotate_recovery(&mut steps);
    let conn = state.db.lock().unwrap();
    let _ = persist(
        &conn,
        Some(conv),
        "chat",
        title,
        Some(&builder.model),
        &steps,
    );
}

pub struct ForkSave {
    pub parent_id: String,
    pub fork_step: u64,
    pub edits: String,
    pub files: Vec<ForkFile>,
    pub workspace: Option<String>,
}

pub fn persist(
    conn: &Connection,
    conversation_id: Option<&str>,
    source: &str,
    title: &str,
    model: Option<&str>,
    steps: &[TraceStep],
) -> AppResult<String> {
    persist_row(conn, conversation_id, source, title, model, steps, None)
}

pub fn persist_fork(
    conn: &Connection,
    title: &str,
    model: Option<&str>,
    steps: &[TraceStep],
    fork: ForkSave,
) -> AppResult<String> {
    persist_row(conn, None, "fork", title, model, steps, Some(fork))
}

fn persist_row(
    conn: &Connection,
    conversation_id: Option<&str>,
    source: &str,
    title: &str,
    model: Option<&str>,
    steps: &[TraceStep],
    fork: Option<ForkSave>,
) -> AppResult<String> {
    let id = uuid::Uuid::new_v4().to_string();
    let steps_json = serde_json::to_string(steps).unwrap_or_else(|_| "[]".into());
    let (parent_id, fork_step, edits, files, workspace) = match fork {
        Some(fork) => (
            Some(fork.parent_id),
            Some(fork.fork_step as i64),
            Some(fork.edits),
            Some(serde_json::to_string(&fork.files).unwrap_or_else(|_| "[]".into())),
            fork.workspace,
        ),
        None => (None, None, None, None, None),
    };
    conn.execute(
        "INSERT INTO harness_traces (
            id, conversation_id, source, title, model, created_at, steps,
            parent_id, fork_step, fork_edits, fork_files, fork_workspace
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            id,
            conversation_id,
            source,
            title,
            model,
            chrono::Utc::now().to_rfc3339(),
            steps_json,
            parent_id,
            fork_step,
            edits,
            files,
            workspace,
        ],
    )?;
    Ok(id)
}

pub fn latest_for_conversation(
    conn: &Connection,
    conversation_id: &str,
) -> AppResult<Option<TraceView>> {
    let row = conn
        .query_row(
            &format!("{TRACE_SQL} WHERE conversation_id = ?1 ORDER BY created_at DESC LIMIT 1"),
            params![conversation_id],
            read_row,
        )
        .optional()?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(finish_view(conn, row, true)?))
}

/// The chat's timeline saved just before `id`.
pub fn before(conn: &Connection, conversation_id: &str, id: &str) -> AppResult<Option<TraceView>> {
    let found: Option<String> = conn
        .query_row(
            "SELECT id FROM harness_traces WHERE conversation_id = ?1 AND rowid <
                 (SELECT rowid FROM harness_traces WHERE id = ?2)
             ORDER BY rowid DESC LIMIT 1",
            params![conversation_id, id],
            |r| r.get(0),
        )
        .optional()?;
    found.map(|id| get(conn, &id)).transpose()
}

pub fn get(conn: &Connection, id: &str) -> AppResult<TraceView> {
    get_inner(conn, id, true)
}

fn get_inner(conn: &Connection, id: &str, family: bool) -> AppResult<TraceView> {
    let row = conn
        .query_row(&format!("{TRACE_SQL} WHERE id = ?1"), params![id], read_row)
        .optional()?
        .ok_or_else(|| AppError::Other("that harness trace is gone".into()))?;
    finish_view(conn, row, family)
}

const TRACE_SQL: &str = "SELECT id, conversation_id, source, title, model, created_at, steps, \
     parent_id, fork_step, fork_files, fork_workspace FROM harness_traces";

struct TraceRow {
    id: String,
    conversation_id: Option<String>,
    source: String,
    title: String,
    model: Option<String>,
    created_at: String,
    steps: Vec<TraceStep>,
    parent_id: Option<String>,
    fork_step: Option<i64>,
    fork_files: Vec<ForkFile>,
    fork_workspace: Option<String>,
}

fn read_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<TraceRow> {
    let steps_json: String = row.get(6)?;
    let files_json: Option<String> = row.get(9)?;
    Ok(TraceRow {
        id: row.get(0)?,
        conversation_id: row.get(1)?,
        source: row.get(2)?,
        title: row.get(3)?,
        model: row.get(4)?,
        created_at: row.get(5)?,
        steps: serde_json::from_str(&steps_json).unwrap_or_default(),
        parent_id: row.get(7)?,
        fork_step: row.get(8)?,
        fork_files: files_json
            .as_deref()
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default(),
        fork_workspace: row.get(10)?,
    })
}

fn finish_view(conn: &Connection, row: TraceRow, family: bool) -> AppResult<TraceView> {
    let replayable = row.steps.iter().any(|step| step.request.is_some());
    let mut view = TraceView {
        id: row.id.clone(),
        conversation_id: row.conversation_id,
        source: row.source,
        title: row.title,
        model: row.model,
        created_at: row.created_at,
        steps: row.steps,
        origin: if replayable { "recorded" } else { "rebuilt" }.into(),
        replayable,
        parent_id: row.parent_id.clone(),
        parent_title: None,
        parent_steps: Vec::new(),
        fork_step: row.fork_step.map(|n| n as u64),
        branches: Vec::new(),
        fork_files: row.fork_files,
        fork_workspace: row.fork_workspace,
        estimate: None,
    };
    view.estimate = Some(crate::cost::stamp(conn, &timing_samples(&view.steps)));
    if family {
        if let Some(parent) = row.parent_id.as_deref()
            && let Ok(parent_view) = get_inner(conn, parent, false)
        {
            view.parent_title = Some(parent_view.title);
            view.parent_steps = parent_view.steps;
        }
        view.branches = list_branches(conn, &row.id)?;
    }
    Ok(view)
}

pub fn list_branches(conn: &Connection, parent_id: &str) -> AppResult<Vec<BranchLink>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, fork_step FROM harness_traces WHERE parent_id = ?1 ORDER BY created_at",
    )?;
    let rows = stmt.query_map(params![parent_id], |row| {
        let step: Option<i64> = row.get(2)?;
        Ok(BranchLink {
            id: row.get(0)?,
            title: row.get(1)?,
            fork_step: step.map(|n| n as u64),
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

/// A saved turn of one chat, without its steps, so Runs can list every turn
/// and load only the one the person opens.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceHead {
    pub id: String,
    pub title: String,
    pub model: Option<String>,
    pub created_at: String,
}

/// Headlines for every saved turn of a chat, oldest first. Does not load steps.
pub fn list_conversation_traces(
    conn: &Connection,
    conversation_id: &str,
) -> AppResult<Vec<TraceHead>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, model, created_at FROM harness_traces
         WHERE conversation_id = ?1 ORDER BY created_at ASC, id ASC",
    )?;
    let rows = stmt.query_map(params![conversation_id], |row| {
        Ok(TraceHead {
            id: row.get(0)?,
            title: row.get(1)?,
            model: row.get(2)?,
            created_at: row.get(3)?,
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

/// Pretty JSON of the same view Runs loads for one trace.
pub fn export_json(conn: &Connection, id: &str) -> AppResult<String> {
    let view = get(conn, id)?;
    serde_json::to_string_pretty(&view).map_err(|e| AppError::Other(e.to_string()))
}

/// A trace row without its steps, for lists that only need the headline.
#[derive(Debug, Clone)]
pub struct SourceHead {
    pub id: String,
    pub title: String,
    pub model: Option<String>,
    pub created_at: String,
}

/// Headlines for traces of one source. Does not load step bodies.
pub fn list_source_heads(conn: &Connection, source: &str) -> AppResult<Vec<SourceHead>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, model, created_at FROM harness_traces WHERE source = ?1 ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map(params![source], |row| {
        Ok(SourceHead {
            id: row.get(0)?,
            title: row.get(1)?,
            model: row.get(2)?,
            created_at: row.get(3)?,
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

pub fn list_forks(conn: &Connection) -> AppResult<Vec<TraceView>> {
    let mut stmt = conn.prepare(&format!(
        "{TRACE_SQL} WHERE source = 'fork' ORDER BY created_at DESC"
    ))?;
    let rows = stmt.query_map([], read_row)?;
    rows.map(|row| finish_view(conn, row?, false)).collect()
}

/// The saved request for step `index`, which is what a replay resends.
pub fn replay_request(steps: &[TraceStep], index: usize) -> AppResult<StepRequest> {
    let step = steps
        .get(index)
        .ok_or_else(|| AppError::Other("that step is not in this run".into()))?;
    if step.kind != "model" {
        return Err(AppError::Other(
            "fork from a model turn. Other steps do not have a request to resend.".into(),
        ));
    }
    step.request.clone().ok_or_else(|| {
        AppError::Other(
            "this run was saved before each step kept its full request, so it cannot be replayed exactly".into(),
        )
    })
}

pub fn list_failures(conn: &Connection) -> AppResult<Vec<FailureHit>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, model, created_at, steps FROM harness_traces ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
        ))
    })?;
    let mut hits = Vec::new();
    for row in rows {
        let (id, title, model, created_at, steps_json) = row?;
        let steps: Vec<TraceStep> = serde_json::from_str(&steps_json).unwrap_or_default();
        for (index, step) in steps.iter().enumerate() {
            if let Some(failure) = &step.failure {
                hits.push(FailureHit {
                    trace_id: id.clone(),
                    title: title.clone(),
                    model: model.clone(),
                    step_index: index,
                    kind: failure_kind_name(failure.kind).into(),
                    label: failure.label.clone(),
                    excerpt: clip(&failure.raw, 180),
                    created_at: created_at.clone(),
                });
            } else if step.kind == "repair" {
                hits.push(FailureHit {
                    trace_id: id.clone(),
                    title: title.clone(),
                    model: model.clone(),
                    step_index: index,
                    kind: "repair".into(),
                    label: step.title.clone(),
                    excerpt: clip(&step.body, 180),
                    created_at: created_at.clone(),
                });
            }
        }
    }
    Ok(hits)
}

fn failure_kind_name(kind: FailureKind) -> &'static str {
    match kind {
        FailureKind::InvalidJson => "invalid_json",
        FailureKind::UnknownTool => "unknown_tool",
        FailureKind::BadArguments => "bad_arguments",
        FailureKind::Truncation => "truncation",
        FailureKind::Repetition => "repetition",
        FailureKind::IgnoredInstructions => "ignored_instructions",
    }
}

/// Shows the message list the way a chat template would, and says that the
/// model server applies the model's own template on top.
/// Traces keep a short note in place of each image, so a step does not store
/// megabytes of base64 every time it is recorded. The chat keeps the images.
fn without_images(messages: &[ChatMessage]) -> Vec<ChatMessage> {
    let mut out = messages.to_vec();
    crate::vision::strip_images(&mut out, crate::vision::TRACE_NOTE);
    out
}

pub fn render_chat(messages: &[ChatMessage]) -> String {
    let mut out = String::from(
        "The harness sends these messages in order. The model server then applies this model's chat template. Outrein does not rewrite that template.\n\n",
    );
    for message in messages {
        out.push_str(&format!("<|{}|>\n{}\n", message.role, message.content));
        for image in message.images.iter().flatten() {
            out.push_str(&format!("[image: {}]\n", crate::vision::describe(image)));
        }
        if let Some(calls) = &message.tool_calls {
            for call in calls {
                out.push_str(&format!(
                    "tool_call {} {}\n",
                    call.function.name, call.function.arguments
                ));
            }
        }
        out.push('\n');
    }
    out
}

pub fn reconstruct(messages: &[Message], title: &str, model: Option<&str>) -> TraceView {
    let mut steps = Vec::new();
    steps.push(blank_step(
        "system",
        "Rebuilt from the transcript",
        "This run was saved before the harness recorded each exchange. The timeline below is the messages that were kept: user turns, model turns, tool calls, repairs, and tool results. It cannot be replayed exactly.",
        0,
        None,
    ));
    for (index, message) in messages.iter().enumerate() {
        let at = (index as u64) + 1;
        match message.role.as_str() {
            "user" => steps.push(blank_step(
                "request",
                "User",
                message.content.clone(),
                at,
                None,
            )),
            "assistant" => {
                steps.push(blank_step(
                    "model",
                    "Model turn",
                    if message.content.is_empty() {
                        "(no text)".into()
                    } else {
                        message.content.clone()
                    },
                    at,
                    None,
                ));
                if let Some(calls) = &message.tool_calls {
                    for call in calls {
                        if let Some(err) = &call.parse_error {
                            steps.push(blank_step(
                                "repair",
                                format!("Repair · {}", call.name),
                                err.clone(),
                                at,
                                None,
                            ));
                        }
                        steps.push(blank_step(
                            "tool_call",
                            format!("Tool call · {}", call.name),
                            serde_json::to_string_pretty(&call.arguments)
                                .unwrap_or_else(|_| call.arguments.to_string()),
                            at,
                            None,
                        ));
                    }
                }
            }
            "tool" => {
                let failed = message.tool_ok == Some(false);
                let kind = if message.tool_name.as_deref() == Some("verify") {
                    "verify"
                } else {
                    "tool_result"
                };
                steps.push(blank_step(
                    kind,
                    format!(
                        "Tool result · {} · {}",
                        message.tool_name.as_deref().unwrap_or("tool"),
                        if failed { "failed" } else { "ok" }
                    ),
                    message.content.clone(),
                    at,
                    None,
                ));
            }
            _ => {}
        }
    }
    if steps.len() == 1 {
        steps.push(blank_step(
            "timing",
            "Nothing recorded yet",
            "Send a message, or run a probe. The timeline fills in as the harness works.",
            0,
            None,
        ));
    }
    TraceView {
        id: "rebuilt".into(),
        conversation_id: messages.first().map(|m| m.conversation_id.clone()),
        source: "chat".into(),
        title: title.to_string(),
        model: model.map(str::to_string),
        created_at: messages
            .last()
            .map(|m| m.created_at.clone())
            .unwrap_or_default(),
        steps,
        origin: "rebuilt".into(),
        replayable: false,
        parent_id: None,
        parent_title: None,
        parent_steps: Vec::new(),
        fork_step: None,
        branches: Vec::new(),
        fork_files: Vec::new(),
        fork_workspace: None,
        estimate: None,
    }
}

pub fn inspect_conversation(conn: &Connection, conversation_id: &str) -> AppResult<TraceView> {
    if let Some(trace) = latest_for_conversation(conn, conversation_id)? {
        return Ok(trace);
    }
    let messages = db::list_messages(conn, conversation_id)?;
    let title = conn
        .query_row(
            "SELECT title, model FROM conversations WHERE id = ?1",
            params![conversation_id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)),
        )
        .optional()?
        .unwrap_or_else(|| ("Run".into(), None));
    let mut view = reconstruct(&messages, &title.0, title.1.as_deref());
    view.estimate = Some(crate::cost::stamp(conn, &timing_samples(&view.steps)));
    Ok(view)
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    s.chars().take(max).collect::<String>() + "…"
}

fn blank_step(
    kind: &str,
    title: impl Into<String>,
    body: impl Into<String>,
    at_ms: u64,
    duration_ms: Option<u64>,
) -> TraceStep {
    TraceStep {
        kind: kind.to_string(),
        title: title.into(),
        body: body.into(),
        at_ms,
        duration_ms,
        request: None,
        response: None,
        context: None,
        failure: None,
        raw: None,
        children: Vec::new(),
        images: Vec::new(),
    }
}

fn response_from(answer: &str, stats: &TurnStats) -> StepResponse {
    StepResponse {
        prompt_eval_count: stats.prompt_eval_count,
        prompt_eval_duration: stats.prompt_eval_duration,
        load_duration: stats.load_duration,
        total_duration: stats.total_duration,
        eval_count: stats.eval_count,
        eval_duration: stats.eval_duration,
        done_reason: stats.done_reason.clone(),
        cost: stats.cost,
        content: answer.to_string(),
        tokens: Some(crate::tokens::build_lens(
            &stats.wire_logprobs,
            stats.logprobs_requested,
            stats.saw_logprobs,
        )),
    }
}

fn context_fill(request: &StepRequest, answer: &str, stats: &TurnStats) -> ContextFill {
    let mut system = 0u64;
    let mut history = 0u64;
    for message in &request.messages {
        let tokens = crate::context::estimate_tokens(&message.content) as u64;
        if message.role == "system" {
            system += tokens;
        } else {
            history += tokens;
        }
    }
    let tools = request
        .tools
        .as_ref()
        .map(|tools| {
            crate::context::estimate_tokens(&serde_json::to_string(tools).unwrap_or_default())
                as u64
        })
        .unwrap_or(0);
    let estimated = system + tools + history;
    let prompt = stats.prompt_eval_count.unwrap_or(estimated);
    let (system, tools, history) = if estimated > 0 && stats.prompt_eval_count.is_some() {
        let scale = prompt as f64 / estimated as f64;
        (
            (system as f64 * scale).round() as u64,
            (tools as f64 * scale).round() as u64,
            (history as f64 * scale).round() as u64,
        )
    } else {
        (system, tools, history)
    };
    let reply = stats
        .eval_count
        .unwrap_or(crate::context::estimate_tokens(answer) as u64);
    let truncated =
        crate::tokens::prompt_truncated(stats.prompt_eval_count, request.options.num_ctx);
    let compacted = request.messages.iter().any(|message| {
        message
            .content
            .contains("omitted to fit the context window")
            || message
                .content
                .contains("truncated to fit the context window")
    });
    ContextFill {
        system,
        tools,
        history,
        reply,
        num_ctx: request.options.num_ctx,
        prompt_eval_count: stats.prompt_eval_count,
        truncated,
        compacted,
    }
}

fn confirm_sent_back(steps: &mut [TraceStep], tool: &str, output: &str) {
    let Some(step) = steps.iter_mut().rev().find(|step| {
        step.failure.as_ref().is_some_and(|failure| {
            !failure.confirmed
                && matches!(
                    failure.kind,
                    FailureKind::InvalidJson | FailureKind::UnknownTool | FailureKind::BadArguments
                )
                && failure.tool.as_deref().is_none_or(|name| name == tool)
        })
    }) else {
        return;
    };
    if let Some(failure) = &mut step.failure {
        failure.sent_back = clip(output, 4000);
        failure.confirmed = true;
    }
}

/// A failure recovered when a later model turn did not repeat that kind.
pub fn annotate_recovery(steps: &mut [TraceStep]) {
    let starts: Vec<usize> = steps
        .iter()
        .enumerate()
        .filter(|(_, step)| step.kind == "model")
        .map(|(index, _)| index)
        .collect();
    if starts.is_empty() {
        return;
    }
    let mut ranges = Vec::new();
    for (index, start) in starts.iter().enumerate() {
        let end = starts.get(index + 1).copied().unwrap_or(steps.len());
        ranges.push((*start, end));
    }
    let kinds: Vec<Vec<FailureKind>> = ranges
        .iter()
        .map(|(start, end)| {
            steps[*start..*end]
                .iter()
                .filter_map(|step| step.failure.as_ref().map(|failure| failure.kind))
                .collect()
        })
        .collect();
    for (turn, (start, end)) in ranges.iter().enumerate() {
        for step in &mut steps[*start..*end] {
            let Some(failure) = &mut step.failure else {
                continue;
            };
            let kind = failure.kind;
            let recovered = kinds[turn + 1..].iter().any(|later| !later.contains(&kind));
            failure.recovered = Some(recovered);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{MessageExtras, StoredToolCall};

    fn model_step(prompt: u64, reply: u64, children: Vec<TraceStep>) -> TraceStep {
        TraceStep {
            kind: "model".into(),
            title: "Model turn".into(),
            body: String::new(),
            at_ms: 0,
            duration_ms: Some(10),
            request: None,
            response: Some(StepResponse {
                prompt_eval_count: Some(prompt),
                prompt_eval_duration: None,
                load_duration: None,
                total_duration: None,
                eval_count: Some(reply),
                eval_duration: None,
                done_reason: None,
                cost: None,
                content: String::new(),
                tokens: None,
            }),
            context: None,
            failure: None,
            raw: None,
            children,
            images: Vec::new(),
        }
    }

    #[test]
    fn usage_counts_model_steps_and_subagents() {
        let mut tool = model_step(0, 0, vec![model_step(50, 5, vec![])]);
        tool.kind = "subagent".into();
        tool.response = None;
        let steps = vec![
            model_step(100, 10, vec![]),
            tool,
            model_step(200, 20, vec![]),
        ];
        assert_eq!(
            usage(&steps),
            Usage {
                model_steps: 3,
                prompt_tokens: 350,
                reply_tokens: 35
            }
        );
    }

    #[test]
    fn records_a_round_trip_and_rebuilds_when_nothing_was_saved() {
        let conn = db::open_in_memory().unwrap();
        let mut builder = Builder::new("ollama::qwen");
        builder.step("system", "System prompt", "You are Outrein.", None);
        builder.step("tools", "Tool schemas", "[{\"name\":\"read_file\"}]", None);
        builder.step(
            "template",
            "Messages sent · turn 1",
            render_chat(&[ChatMessage::text("user", "hi")]),
            None,
        );
        builder.step("model", "Model turn 1", "hello", Some(120));
        builder.step("repair", "Repair", "invalid JSON arguments", None);
        let id = persist(
            &conn,
            Some("conv-1"),
            "chat",
            "hi",
            Some("ollama::qwen"),
            builder.steps(),
        )
        .unwrap();
        let loaded = get(&conn, &id).unwrap();
        assert_eq!(loaded.origin, "rebuilt");
        assert!(!loaded.replayable);
        assert_eq!(loaded.steps.len(), 5);
        assert_eq!(loaded.steps[0].kind, "system");
        assert!(loaded.steps[2].body.contains("<|user|>"));
        assert!(inspect_conversation(&conn, "conv-1").unwrap().steps.len() >= 5);
        let turns = list_conversation_traces(&conn, "conv-1").unwrap();
        assert_eq!(turns.len(), 1);
        assert_eq!(turns[0].id, id);

        let conv = db::create_conversation(&conn, Some("ollama::qwen".into()), None).unwrap();
        db::insert_message(&conn, &conv.id, "user", "read the file", None).unwrap();
        db::insert_message_with(
            &conn,
            &conv.id,
            "assistant",
            "",
            Some("ollama::qwen"),
            MessageExtras {
                tool_calls: Some(vec![StoredToolCall {
                    id: "c1".into(),
                    name: "read_file".into(),
                    arguments: serde_json::json!({"path": "a.rs"}),
                    parse_error: Some("invalid JSON".into()),
                    diff: None,
                    note: None,
                }]),
                ..Default::default()
            },
        )
        .unwrap();
        db::insert_message_with(
            &conn,
            &conv.id,
            "tool",
            "fixed",
            None,
            MessageExtras {
                tool_name: Some("read_file".into()),
                tool_ok: Some(false),
                tool_call_id: Some("c1".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let rebuilt = inspect_conversation(&conn, &conv.id).unwrap();
        assert_eq!(rebuilt.origin, "rebuilt");
        assert!(!rebuilt.replayable);
        assert!(rebuilt.steps.iter().any(|s| s.kind == "repair"));
        assert!(rebuilt.steps.iter().any(|s| s.kind == "tool_result"));
        assert!(rebuilt.steps.iter().any(|s| s.kind == "model"));
    }

    #[test]
    fn full_request_persists_and_replays_up_to_that_step() {
        let conn = db::open_in_memory().unwrap();
        let mut builder = Builder::new("ollama::qwen");
        let first = vec![
            ChatMessage::text("system", "Be brief."),
            ChatMessage::text("user", "What is 17 × 23?"),
        ];
        let params = GenParams {
            num_ctx: 4096,
            temperature: Some(0.2),
            ..GenParams::default()
        };
        let tools = vec![serde_json::json!({"type":"function","function":{"name":"add"}})];
        builder.begin_turn(
            &first,
            Some(&tools),
            false,
            &params,
            "qwen",
            &["add".into()],
        );
        let stats = TurnStats {
            prompt_eval_count: Some(40),
            prompt_eval_duration: Some(11),
            load_duration: Some(22),
            total_duration: Some(33),
            eval_count: Some(4),
            eval_duration: Some(100),
            done_reason: Some("stop".into()),
            ..TurnStats::default()
        };
        builder.end_turn("391", &[], Some(40.0), 100, &stats);
        let second = vec![
            ChatMessage::text("system", "Be brief."),
            ChatMessage::text("user", "What is 17 × 23?"),
            ChatMessage::text("assistant", "391"),
            ChatMessage::text("user", "And plus 1?"),
        ];
        builder.begin_turn(
            &second,
            Some(&tools),
            false,
            &params,
            "qwen",
            &["add".into()],
        );
        builder.end_turn("392", &[], None, 80, &stats);
        let id = persist(
            &conn,
            Some("conv-req"),
            "chat",
            "math",
            Some("ollama::qwen"),
            builder.steps(),
        )
        .unwrap();
        let loaded = get(&conn, &id).unwrap();
        assert!(loaded.replayable);
        assert_eq!(loaded.origin, "recorded");
        let model_steps: Vec<_> = loaded
            .steps
            .iter()
            .enumerate()
            .filter(|(_, step)| step.kind == "model")
            .collect();
        assert_eq!(model_steps.len(), 2);
        let replay = replay_request(&loaded.steps, model_steps[1].0).unwrap();
        assert_eq!(replay.messages.len(), 4);
        assert_eq!(replay.messages[3].content, "And plus 1?");
        assert_eq!(replay.options.num_ctx, 4096);
        assert_eq!(replay.options.temperature, Some(0.2));
        assert_eq!(replay.tools.as_ref().unwrap()[0]["function"]["name"], "add");
        let response = model_steps[0].1.response.as_ref().unwrap();
        assert_eq!(response.prompt_eval_count, Some(40));
        assert_eq!(response.load_duration, Some(22));
        assert_eq!(response.done_reason.as_deref(), Some("stop"));
        assert!(
            model_steps[0]
                .1
                .context
                .as_ref()
                .unwrap()
                .prompt_eval_count
                .is_some()
        );
        assert!(replay_request(&loaded.steps, 0).is_err());
    }

    #[test]
    fn lists_every_saved_turn_and_loads_one_at_a_time() {
        let conn = db::open_in_memory().unwrap();
        let first = persist(
            &conn,
            Some("conv-turns"),
            "chat",
            "First prompt",
            Some("ollama::qwen"),
            &[blank_step("model", "Model turn 1", "one", 10, Some(8))],
        )
        .unwrap();
        let second = persist(
            &conn,
            Some("conv-turns"),
            "chat",
            "Follow-up",
            Some("ollama::qwen"),
            &[blank_step("model", "Model turn 1", "two", 12, Some(9))],
        )
        .unwrap();
        let turns = list_conversation_traces(&conn, "conv-turns").unwrap();
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0].id, first);
        assert_eq!(turns[0].title, "First prompt");
        assert_eq!(turns[1].id, second);
        assert_eq!(turns[1].title, "Follow-up");
        let opened = get(&conn, &first).unwrap();
        assert_eq!(opened.steps.len(), 1);
        assert_eq!(opened.steps[0].body, "one");
        let latest = inspect_conversation(&conn, "conv-turns").unwrap();
        assert_eq!(latest.id, second);
        assert_eq!(latest.steps[0].body, "two");
        let exported = export_json(&conn, &first).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&exported).unwrap();
        assert_eq!(parsed["id"], first);
        assert_eq!(parsed["steps"][0]["body"], "one");
        assert!(parsed.get("parentSteps").is_none());
    }

    #[test]
    fn tool_result_keeps_the_execution_duration() {
        let mut builder = Builder::new("m");
        builder.tool_result("read_file", true, "hello", Some(42));
        builder.tool_result("run_shell", false, "denied", Some(3));
        assert_eq!(builder.steps()[0].kind, "tool_result");
        assert_eq!(builder.steps()[0].duration_ms, Some(42));
        assert_eq!(builder.steps()[1].duration_ms, Some(3));
    }

    #[test]
    fn migration_keeps_an_old_trace_and_marks_it_rebuilt() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::migrate_to(&conn, 11).unwrap();
        conn.execute(
            "INSERT INTO harness_traces (id, conversation_id, source, title, model, created_at, steps)
             VALUES ('old', NULL, 'chat', 'Old run', 'm', '2026-01-01T00:00:00Z', ?1)",
            params![r#"[{"kind":"model","title":"Model turn","body":"hi","atMs":10,"durationMs":8}]"#],
        )
        .unwrap();
        db::migrate(&conn).unwrap();
        let loaded = get(&conn, "old").unwrap();
        assert_eq!(loaded.origin, "rebuilt");
        assert!(!loaded.replayable);
        assert!(loaded.parent_id.is_none());
        assert_eq!(loaded.steps[0].body, "hi");
        assert!(loaded.steps[0].request.is_none());
        let child = persist_fork(
            &conn,
            "Fork · Old run",
            Some("m"),
            &loaded.steps,
            ForkSave {
                parent_id: "old".into(),
                fork_step: 0,
                edits: "{}".into(),
                files: Vec::new(),
                workspace: None,
            },
        )
        .unwrap();
        let fork = get(&conn, &child).unwrap();
        assert_eq!(fork.parent_id.as_deref(), Some("old"));
        assert_eq!(fork.fork_step, Some(0));
        assert_eq!(fork.parent_title.as_deref(), Some("Old run"));
        let parent = get(&conn, "old").unwrap();
        assert_eq!(parent.branches.len(), 1);
        assert_eq!(parent.branches[0].id, child);
    }

    #[test]
    fn recovery_follows_a_later_clean_turn() {
        let mut builder = Builder::new("m");
        let messages = vec![ChatMessage::text("user", "go")];
        let params = GenParams::default();
        builder.begin_turn(&messages, None, false, &params, "m", &[]);
        let mut bad = ToolCall::ok("read_file", serde_json::json!("{"));
        bad.normalize();
        builder.end_turn("", &[bad], None, 10, &TurnStats::default());
        builder.begin_turn(&messages, None, false, &params, "m", &[]);
        builder.end_turn("fixed", &[], None, 10, &TurnStats::default());
        let mut steps = builder.steps().to_vec();
        annotate_recovery(&mut steps);
        let repair = steps.iter().find(|step| step.failure.is_some()).unwrap();
        assert_eq!(repair.failure.as_ref().unwrap().recovered, Some(true));
    }
}
