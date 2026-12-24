//! Re-run a saved model turn as a new branch.
//!
//! Ollama's chat endpoint is stateless, so a fork resends the messages that
//! were stored with that step. Tool calls run against a temporary copy of the
//! workspace, the same way a bake-off does. The original folder changes only
//! when the user applies the resulting changeset.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::changeset::{self, Overlay};
use crate::db;
use crate::error::{AppError, AppResult};
use crate::failures;
use crate::ollama::{ChatMessage, ToolCall, TurnStats};
use crate::profiles;
use crate::router;
use crate::tools::{self, Permission, ReadThrough};
use crate::trace::{self, ForkFile, ForkSave, StepRequest, TraceView};

const FORK_STEPS: usize = 8;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForkEdits {
    #[serde(default)]
    pub system_prompt: Option<String>,
    #[serde(default)]
    pub message_index: Option<usize>,
    #[serde(default)]
    pub message_content: Option<String>,
    #[serde(default)]
    pub tool_message_index: Option<usize>,
    #[serde(default)]
    pub tool_result: Option<String>,
    #[serde(default)]
    pub temperature: Option<f32>,
    #[serde(default)]
    pub top_p: Option<f32>,
    #[serde(default)]
    pub clear_top_p: bool,
    #[serde(default)]
    pub top_k: Option<u32>,
    #[serde(default)]
    pub clear_top_k: bool,
    #[serde(default)]
    pub seed: Option<i64>,
    #[serde(default)]
    pub clear_seed: bool,
    #[serde(default)]
    pub num_predict: Option<u32>,
    #[serde(default)]
    pub clear_num_predict: bool,
}

pub fn apply_edits(mut request: StepRequest, edits: &ForkEdits) -> AppResult<StepRequest> {
    if let Some(prompt) = &edits.system_prompt {
        match request
            .messages
            .iter_mut()
            .find(|message| message.role == "system")
        {
            Some(message) => message.content = prompt.clone(),
            None => request
                .messages
                .insert(0, ChatMessage::text("system", prompt.clone())),
        }
    }
    if let Some(content) = &edits.message_content {
        let index = edits
            .message_index
            .ok_or_else(|| AppError::Other("choose which message to replace".into()))?;
        let message = request
            .messages
            .get_mut(index)
            .ok_or_else(|| AppError::Other("that message is not in the saved request".into()))?;
        message.content = content.clone();
    }
    if let Some(content) = &edits.tool_result {
        let index = edits
            .tool_message_index
            .ok_or_else(|| AppError::Other("choose which tool result to replace".into()))?;
        let message = request.messages.get_mut(index).ok_or_else(|| {
            AppError::Other("that tool result is not in the saved request".into())
        })?;
        let is_tool = message.role == "tool" || message.content.contains("<tool_result");
        if !is_tool {
            return Err(AppError::Other("that message is not a tool result".into()));
        }
        message.content = content.clone();
    }
    if let Some(temperature) = edits.temperature {
        if !temperature.is_finite() || !(0.0..=2.0).contains(&temperature) {
            return Err(AppError::Other(
                "temperature must be between 0 and 2".into(),
            ));
        }
        request.options.temperature = Some(temperature);
    }
    apply_sampling(&mut request, edits)?;
    Ok(request)
}

fn apply_sampling(request: &mut StepRequest, edits: &ForkEdits) -> AppResult<()> {
    if edits.clear_top_p {
        request.options.top_p = None;
    } else if let Some(value) = edits.top_p {
        if !crate::context::valid_top_p(value) {
            return Err(AppError::Other("top_p must be between 0 and 1".into()));
        }
        request.options.top_p = Some(value);
    }
    if edits.clear_top_k {
        request.options.top_k = None;
    } else if let Some(value) = edits.top_k {
        if !crate::context::valid_top_k(value) {
            return Err(AppError::Other("top_k must be between 1 and 10000".into()));
        }
        request.options.top_k = Some(value);
    }
    if edits.clear_seed {
        request.options.seed = None;
    } else if let Some(value) = edits.seed {
        request.options.seed = Some(value);
    }
    if edits.clear_num_predict {
        request.options.num_predict = None;
    } else if let Some(value) = edits.num_predict {
        if !crate::context::valid_num_predict(value) {
            return Err(AppError::Other(
                "num_predict must be between 1 and 131072".into(),
            ));
        }
        request.options.num_predict = Some(value);
        request.options.max_tokens = Some(value);
    }
    Ok(())
}

pub async fn run(
    state: &AppState,
    trace_id: &str,
    step_index: usize,
    edits: ForkEdits,
) -> AppResult<TraceView> {
    let (parent_title, mut request, workspace, review, lost) = {
        let conn = state.db.lock().unwrap();
        let parent = trace::get(&conn, trace_id)?;
        if !parent.replayable {
            return Err(AppError::Other(
                "this run cannot be replayed exactly. It was saved before each step kept its full request.".into(),
            ));
        }
        let mut request = trace::replay_request(&parent.steps, step_index)?;
        let stored = parent
            .conversation_id
            .as_deref()
            .and_then(|id| db::list_messages(&conn, id).ok())
            .unwrap_or_default();
        let lost = restore_images(&mut request.messages, &stored);
        let mut request = apply_edits(request, &edits)?;
        drop_image_notes(&mut request.messages);
        let workspace = parent
            .conversation_id
            .as_deref()
            .and_then(|id| {
                crate::scratch::existing(&conn, &state.data_dir, id)
                    .ok()
                    .flatten()
            })
            .filter(|path| path.is_dir());
        let review = parent
            .conversation_id
            .as_deref()
            .is_some_and(|id| review_enabled(&conn, id));
        (parent.title, request, workspace, review, lost)
    };
    let (client, model_name) = state.client_for(&request.model_key)?;
    let mut image_note = None;
    if crate::vision::has_images(&request.messages) {
        let vision = crate::vision::detect(state, &request.model_key).await?;
        if !vision.supported {
            crate::vision::strip_images(&mut request.messages, "this model can't read images");
            image_note = Some("The saved request had images, but this model can't read them, so it gets a note in their place.".to_string());
        }
    }
    if lost > 0 {
        image_note = Some(format!(
            "{lost} image(s) from the saved request could not be found in the chat, which may have been deleted, so this branch runs without them."
        ));
    }
    let copy = match workspace.as_ref() {
        Some(path) => Some(crate::bakeoff::TempCopy::create(path).map_err(AppError::Other)?),
        None => None,
    };
    let work = copy.as_ref().map(|copy| copy.path.clone());
    let hook_list = crate::hooks::for_run(state, None)?;
    let shell = shell_policy(state);
    let mut overlay = Overlay::new();
    let mut messages = request.messages.clone();
    let tools = request.tools.clone();
    let mut params = request.options.to_params();
    params.logprobs = {
        let conn = state.db.lock().unwrap();
        db::runtime_prefs(&conn)
            .map(|prefs| db::token_lens_enabled(&prefs.token_lens))
            .unwrap_or(true)
    };
    let mut builder = trace::Builder::new(&request.model_key);
    builder.step(
        "request",
        "Fork",
        "This branch resends the saved messages up to the chosen step, including your edits. \
         Tools run on a temporary copy of the workspace, so the original folder is not modified. \
         Tools set to Ask are allowed, as they are in a bake-off. Deny still blocks. \
         File edits reach the real folder only when you apply them through changeset review.",
        None,
    );
    if let Some(note) = image_note {
        builder.step("request", "Images", note, None);
    }
    let cancel = AtomicBool::new(false);
    for _ in 0..FORK_STEPS {
        builder.begin_turn(
            &messages,
            tools.as_deref(),
            false,
            &params,
            &model_name,
            &request.known_tools,
        );
        let mut text = String::new();
        let mut calls: Vec<ToolCall> = Vec::new();
        let mut stats = TurnStats {
            logprobs_requested: params.logprobs,
            ..TurnStats::default()
        };
        let started = std::time::Instant::now();
        let streamed = client
            .chat_stream(
                &model_name,
                &messages,
                tools.as_deref(),
                &params,
                &cancel,
                |chunk| {
                    stats.observe(&chunk);
                    if let Some(message) = chunk.message {
                        if !message.content.is_empty() {
                            text.push_str(&message.content);
                        }
                        if let Some(more) = message.tool_calls {
                            calls.extend(more);
                        }
                    }
                    Ok(())
                },
            )
            .await;
        if let Err(err) = streamed {
            builder.abandon_turn(&err.to_string());
            break;
        }
        for call in &mut calls {
            call.normalize();
        }
        let duration = started.elapsed().as_millis() as u64;
        let tps = match (stats.eval_count, stats.eval_duration) {
            (Some(n), Some(ns)) if ns > 0 => Some(n as f64 / (ns as f64 / 1e9)),
            _ => None,
        };
        builder.end_turn(&text, &calls, tps, duration, &stats);
        if calls.is_empty() {
            break;
        }
        let mut assistant = ChatMessage::text("assistant", text);
        assistant.tool_calls = Some(calls.clone());
        messages.push(assistant);
        for call in &calls {
            let started_tool = std::time::Instant::now();
            let (ok, output) = run_hooked(
                state,
                &hook_list,
                &mut builder,
                call,
                work.as_deref(),
                shell,
                review,
                &mut overlay,
            )
            .await;
            builder.tool_result(
                &call.function.name,
                ok,
                &output,
                Some(started_tool.elapsed().as_millis() as u64),
            );
            let mut tool_message = ChatMessage::text("tool", output);
            tool_message.tool_name = Some(call.function.name.clone());
            messages.push(tool_message);
        }
    }
    let files = fork_files(workspace.as_deref(), copy.as_ref(), review, &overlay);
    drop(copy);
    let mut steps = builder.steps().to_vec();
    trace::annotate_recovery(&mut steps);
    let edits_json = serde_json::to_string(&edits).unwrap_or_else(|_| "{}".into());
    let id = {
        let conn = state.db.lock().unwrap();
        trace::persist_fork(
            &conn,
            &format!("Fork · {parent_title}"),
            Some(&request.model_key),
            &steps,
            ForkSave {
                parent_id: trace_id.to_string(),
                fork_step: step_index as u64,
                edits: edits_json,
                files,
                workspace: workspace.map(|path| path.to_string_lossy().into_owned()),
            },
        )?
    };
    let conn = state.db.lock().unwrap();
    trace::get(&conn, &id)
}

/// A trace stores a note in place of each user message's images. A fork puts
/// the images back from the chat, matching user messages in order by their
/// text, so a step that had images replays with them. Returns how many images
/// could not be found.
fn restore_images(messages: &mut [ChatMessage], stored: &[db::Message]) -> usize {
    let pool: Vec<&db::Message> = stored
        .iter()
        .filter(|m| m.role == "user" && m.images.as_ref().is_some_and(|i| !i.is_empty()))
        .collect();
    let mut next = 0;
    let mut lost = 0;
    for message in messages.iter_mut().filter(|m| m.role == "user") {
        let Some((text, count)) =
            crate::vision::split_omitted(&message.content, crate::vision::TRACE_NOTE)
        else {
            continue;
        };
        let hit = pool[next.min(pool.len())..]
            .iter()
            .position(|m| m.content.trim_end() == text)
            .map(|i| next + i);
        match hit.map(|i| (i, pool[i])) {
            Some((i, found)) => {
                next = i + 1;
                message.content = found.content.clone();
                message.images = found.images.clone();
            }
            None => lost += count,
        }
    }
    lost
}

/// An edit may keep the omission note in a message whose images came back.
fn drop_image_notes(messages: &mut [ChatMessage]) {
    for message in messages {
        if message.images.as_ref().is_some_and(|i| !i.is_empty())
            && let Some((text, _)) =
                crate::vision::split_omitted(&message.content, crate::vision::TRACE_NOTE)
        {
            message.content = text;
        }
    }
}

/// Opens the fork's file changes as a changeset against the real workspace.
pub fn stage(conn: &rusqlite::Connection, trace_id: &str) -> AppResult<changeset::ChangesetView> {
    let trace = trace::get(conn, trace_id)?;
    let workspace = trace
        .fork_workspace
        .clone()
        .ok_or_else(|| AppError::Other("this fork has no workspace to apply onto".into()))?;
    if trace.fork_files.is_empty() {
        return Err(AppError::Other("this fork did not change any files".into()));
    }
    let files = trace
        .fork_files
        .iter()
        .map(|file| changeset::StagedFile {
            relative: file.path.clone(),
            existed: file.existed,
            original: file.original.clone(),
            proposed: file.proposed.clone(),
            binary: false,
            deleted: file.deleted,
        })
        .collect();
    changeset::insert(
        conn,
        changeset::NewChangeset {
            conversation_id: None,
            message_id: None,
            workspace,
            source: "fork".into(),
            bakeoff_run_id: None,
            verify_command: None,
            files,
        },
    )
}

fn review_enabled(conn: &rusqlite::Connection, conversation_id: &str) -> bool {
    let chat = db::review_edits(conn, conversation_id).ok().flatten();
    let profile = profiles::for_conversation(conn, conversation_id)
        .ok()
        .flatten();
    changeset::enabled(profile.as_ref(), chat)
}

fn shell_policy(state: &AppState) -> tools::ShellPolicy {
    let raw = state.db.lock().ok().and_then(|conn| {
        db::get_setting(&conn, db::SETTING_SHELL_SANDBOX)
            .ok()
            .flatten()
    });
    tools::ShellPolicy::from_setting(raw.as_deref())
}

/// Runs a call with the same before and after hooks as a chat run, so a fork
/// cannot get past a hook that would have blocked the call. Hook runs go into
/// the fork's own trace.
#[allow(clippy::too_many_arguments)]
async fn run_hooked(
    state: &AppState,
    hook_list: &[crate::hooks::Hook],
    builder: &mut trace::Builder,
    call: &ToolCall,
    workspace: Option<&Path>,
    shell: tools::ShellPolicy,
    review: bool,
    overlay: &mut Overlay,
) -> (bool, String) {
    if hook_list.is_empty() || call.parse_error.is_some() {
        return run_tool(state, call, workspace, shell, review, overlay).await;
    }
    let env = crate::hooks::HookEnv {
        conversation_id: "fork",
        turn_id: "fork",
        workspace,
    };
    let name = call.function.name.as_str();
    let pre = crate::hooks::pre_tool(hook_list, &env, name, &call.function.arguments).await;
    for run in &pre.runs {
        builder.step("hook", run.title(), run.body(), run.duration());
    }
    if pre.decision == Some(Permission::Deny) {
        let why = pre.reason().unwrap_or_else(|| "no reason given".into());
        return (false, format!("A hook blocked this call: {why}."));
    }
    let mut call = call.clone();
    if let Some(arguments) = pre.arguments {
        call.function.arguments = arguments;
    }
    let (ok, output) = run_tool(state, &call, workspace, shell, review, overlay).await;
    let post =
        crate::hooks::post_tool(hook_list, &env, name, &call.function.arguments, ok, output).await;
    for run in &post.runs {
        builder.step("hook", run.title(), run.body(), run.duration());
    }
    (post.ok, post.output)
}

async fn run_tool(
    state: &AppState,
    call: &ToolCall,
    workspace: Option<&Path>,
    shell: tools::ShellPolicy,
    review: bool,
    overlay: &mut Overlay,
) -> (bool, String) {
    if let Some(err) = &call.parse_error {
        return (false, failures::invalid_json_sent_back(err));
    }
    let name = call.function.name.as_str();
    let web = name == crate::websearch::WEB_SEARCH_TOOL;
    let image = crate::imagegen::is_image_tool(name) || name == crate::imageops::TRANSFORM_TOOL;
    let builtin =
        name == "verify" || web || image || tools::specs().iter().any(|spec| spec.name == name);
    if !builtin {
        return (false, failures::unknown_tool_sent_back(name));
    }
    let perm_name = if name == "verify" { "run_shell" } else { name };
    let mut rule_decided = false;
    if perm_name == "run_shell"
        && let Some(cmd) = call
            .function
            .arguments
            .get("command")
            .and_then(|v| v.as_str())
    {
        match crate::rules::evaluate(&state.db.lock().unwrap(), cmd) {
            Ok(Some(m)) if m.action == Permission::Deny => {
                return (
                    false,
                    format!(
                        "The user has blocked commands matching `{}`. Do not run this command again.",
                        m.patterns.join("`, `")
                    ),
                );
            }
            // A matching allow or ask rule overrides a per-tool Deny, as in a chat run.
            Ok(Some(_)) => rule_decided = true,
            Ok(None) => {}
            Err(err) => return (false, err.to_string()),
        }
    }
    match crate::agent::permission_for(state, perm_name) {
        Ok(Permission::Deny) if !rule_decided => {
            return (
                false,
                format!("The user has blocked the `{name}` tool. Do not call it again."),
            );
        }
        Ok(_) => {}
        Err(err) => return (false, err.to_string()),
    }
    if web {
        let settings = match crate::websearch::load(&state.db.lock().unwrap()) {
            Ok(s) => s,
            Err(err) => return (false, err.to_string()),
        };
        return crate::websearch::run(&state.http, &settings, &call.function.arguments).await;
    }
    if image {
        // A fork runs on a copy and keeps no chat, so an edit needs `path`.
        let settings = match crate::imagegen::load(&state.db.lock().unwrap()) {
            Ok(s) => s,
            Err(err) => return (false, err.to_string()),
        };
        let env = crate::imagegen::Env {
            http: &state.http,
            settings: &settings,
            workspace,
            data_dir: &state.data_dir,
            latest_image: None,
            engine: Some(&state.image_engine),
        };
        let out = if name == crate::imageops::TRANSFORM_TOOL {
            crate::imageops::run(&env, &call.function.arguments)
        } else {
            crate::imagegen::run(&env, name, &call.function.arguments).await
        };
        return (out.ok, out.text);
    }
    if review && router::is_edit(name) {
        let Some(workspace) = workspace else {
            return (
                false,
                "Error: no workspace folder is set for this chat".into(),
            );
        };
        return match overlay.stage(workspace, name, &call.function.arguments) {
            Ok(message) => (true, message),
            Err(err) => (false, format!("Error: {err}")),
        };
    }
    let staged: Option<&dyn ReadThrough> = review.then_some(overlay);
    let out = tools::execute_staged(
        name,
        &call.function.arguments,
        workspace,
        &state.http,
        shell,
        staged,
    )
    .await;
    (out.ok, out.content)
}

fn fork_files(
    original: Option<&Path>,
    copy: Option<&crate::bakeoff::TempCopy>,
    review: bool,
    overlay: &Overlay,
) -> Vec<ForkFile> {
    if review {
        return overlay
            .files()
            .map(|file| ForkFile {
                path: file.relative.clone(),
                existed: file.existed,
                original: file.original.clone(),
                proposed: file.proposed.clone(),
                deleted: file.deleted,
            })
            .collect();
    }
    let (Some(original), Some(copy)) = (original, copy) else {
        return Vec::new();
    };
    crate::bakeoff::diff_trees(original, &copy.path)
        .map(|diff| {
            diff.files
                .into_iter()
                .map(|file| ForkFile {
                    path: file.relative,
                    existed: file.existed,
                    original: file.original,
                    proposed: file.proposed,
                    deleted: file.deleted,
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::GenParams;
    use crate::trace::Builder;
    use std::sync::{Arc, Mutex};

    fn edits(system: &str, temperature: f32) -> ForkEdits {
        ForkEdits {
            system_prompt: Some(system.into()),
            temperature: Some(temperature),
            ..ForkEdits::default()
        }
    }

    #[test]
    fn edits_replace_the_saved_system_prompt_and_a_tool_result() {
        let request = StepRequest {
            model_key: "ollama::m".into(),
            model: "m".into(),
            messages: vec![
                ChatMessage::text("system", "old"),
                ChatMessage::text("user", "go"),
                ChatMessage::text("tool", "before"),
            ],
            tools: None,
            options: crate::trace::RequestOptions::from_params(&GenParams::default()),
            known_tools: Vec::new(),
        };
        let request_edits = ForkEdits {
            tool_message_index: Some(2),
            tool_result: Some("after".into()),
            ..edits("new", 0.4)
        };
        let edited = apply_edits(request, &request_edits).unwrap();
        assert_eq!(edited.messages[0].content, "new");
        assert_eq!(edited.messages[2].content, "after");
        assert_eq!(edited.options.temperature, Some(0.4));
    }

    #[test]
    fn fork_applies_sampling_options_and_can_clear_them() {
        let mut request = StepRequest {
            model_key: "ollama::m".into(),
            model: "m".into(),
            messages: vec![ChatMessage::text("user", "go")],
            tools: None,
            options: crate::trace::RequestOptions::from_params(&GenParams {
                top_p: Some(0.9),
                seed: Some(3),
                ..GenParams::default()
            }),
            known_tools: Vec::new(),
        };
        request.options.num_predict = None;
        let edited = apply_edits(
            request.clone(),
            &ForkEdits {
                top_k: Some(20),
                seed: Some(11),
                num_predict: Some(64),
                clear_top_p: true,
                ..ForkEdits::default()
            },
        )
        .unwrap();
        assert!(edited.options.top_p.is_none());
        assert_eq!(edited.options.top_k, Some(20));
        assert_eq!(edited.options.seed, Some(11));
        assert_eq!(edited.options.num_predict, Some(64));
        assert_eq!(edited.options.max_tokens, Some(64));
        assert!(
            apply_edits(
                request,
                &ForkEdits {
                    top_p: Some(2.0),
                    ..ForkEdits::default()
                },
            )
            .is_err()
        );
    }

    async fn fake_ollama(bodies: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen2 = seen.clone();
        tokio::spawn(async move {
            for body in bodies {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 8192];
                loop {
                    let n = sock.read(&mut chunk).await.unwrap();
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf).to_string();
                    if let Some(h) = text.find("\r\n\r\n") {
                        let len = text[..h]
                            .lines()
                            .find_map(|line| {
                                line.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|value| value.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if buf.len() >= h + 4 + len {
                            seen2.lock().unwrap().push(
                                String::from_utf8_lossy(&buf[h + 4..h + 4 + len]).into_owned(),
                            );
                            break;
                        }
                    }
                    if n == 0 {
                        break;
                    }
                }
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
        });
        (format!("http://{addr}"), seen)
    }

    fn state_for(url: &str) -> AppState {
        let conn = db::open_in_memory().unwrap();
        db::set_setting(&conn, "ollama_base_url", url).unwrap();
        AppState {
            db: std::sync::Mutex::new(conn),
            http: reqwest::Client::new(),
            running: std::sync::Mutex::new(std::collections::HashMap::new()),
            pending: std::sync::Mutex::new(std::collections::HashMap::new()),
            reviews: std::sync::Mutex::new(std::collections::HashMap::new()),
            plans: std::sync::Mutex::new(std::collections::HashMap::new()),
            mcp: crate::mcp::McpManager::default(),
            data_dir: std::env::temp_dir(),
            trace_logs: std::sync::Mutex::new(std::collections::HashMap::new()),
            vision_caps: std::sync::Mutex::new(std::collections::HashMap::new()),
            ctx_windows: std::sync::Mutex::new(std::collections::HashMap::new()),
            tool_images: std::sync::Mutex::new(std::collections::HashMap::new()),
            image_engine: crate::imageengine::ImageEngine::new(&std::env::temp_dir()),
            engine_cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            backup_cancel: std::sync::atomic::AtomicBool::new(false),
            _in_use: None,
        }
    }

    fn parent_trace(state: &AppState, workspace: &str, review: bool) -> (String, usize) {
        let conv = {
            let conn = state.db.lock().unwrap();
            let conv =
                db::create_conversation(&conn, Some("ollama::m".into()), Some(workspace.into()))
                    .unwrap();
            if review {
                db::set_review_edits(&conn, &conv.id, Some(true)).unwrap();
            }
            conv
        };
        let mut builder = Builder::new("ollama::m");
        let messages = vec![
            ChatMessage::text("system", "ORIGINAL"),
            ChatMessage::text("user", "update the note"),
        ];
        let params = GenParams {
            num_ctx: 2048,
            temperature: Some(0.0),
            ..GenParams::default()
        };
        builder.begin_turn(&messages, None, false, &params, "m", &[]);
        builder.end_turn("I will.", &[], None, 20, &TurnStats::default());
        let steps = builder.steps().to_vec();
        let model_index = steps.iter().position(|step| step.kind == "model").unwrap();
        let id = {
            let conn = state.db.lock().unwrap();
            trace::persist(
                &conn,
                Some(&conv.id),
                "chat",
                "update the note",
                Some("ollama::m"),
                &steps,
            )
            .unwrap()
        };
        (id, model_index)
    }

    #[tokio::test]
    async fn fork_links_to_its_parent_and_leaves_the_workspace_alone() {
        let (url, seen) = fake_ollama(vec![
            "{\"message\":{\"role\":\"assistant\",\"content\":\"\",\"tool_calls\":[{\"function\":{\"name\":\"write_file\",\"arguments\":{\"path\":\"note.txt\",\"content\":\"changed\"}}}]},\"done\":true,\"done_reason\":\"stop\",\"prompt_eval_count\":12,\"eval_count\":4,\"eval_duration\":1000000000}\n".into(),
            "{\"message\":{\"role\":\"assistant\",\"content\":\"Updated the note.\"},\"done\":true,\"done_reason\":\"stop\",\"eval_count\":3,\"eval_duration\":500000000}\n".into(),
        ])
        .await;
        let state = state_for(&url);
        let dir = std::env::temp_dir().join(format!("oh-fork-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("note.txt"), "original").unwrap();
        let (id, step) = parent_trace(&state, dir.to_str().unwrap(), false);
        let fork = run(&state, &id, step, edits("EDITED system", 0.7))
            .await
            .unwrap();
        assert_eq!(fork.parent_id.as_deref(), Some(id.as_str()));
        assert_eq!(fork.fork_step, Some(step as u64));
        assert_eq!(fork.source, "fork");
        assert!(fork.parent_steps.iter().any(|s| s.kind == "model"));
        let parent = trace::get(&state.db.lock().unwrap(), &id).unwrap();
        assert_eq!(parent.branches[0].id, fork.id);
        assert_eq!(
            std::fs::read_to_string(dir.join("note.txt")).unwrap(),
            "original"
        );
        assert!(
            fork.fork_files
                .iter()
                .any(|file| file.path == "note.txt" && file.proposed.contains("changed")),
            "{:?}",
            fork.fork_files
        );
        let sent = seen.lock().unwrap();
        assert!(sent[0].contains("EDITED system"), "{}", sent[0]);
        assert!(sent[0].contains("update the note"));
        assert!(sent[0].contains("0.7"), "{}", sent[0]);
        assert!(!sent[0].contains("ORIGINAL"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn fork_review_stages_on_the_copy_and_not_the_original() {
        let (url, _) = fake_ollama(vec![
            "{\"message\":{\"role\":\"assistant\",\"content\":\"\",\"tool_calls\":[{\"function\":{\"name\":\"write_file\",\"arguments\":{\"path\":\"note.txt\",\"content\":\"staged\"}}}]},\"done\":true}\n".into(),
            "{\"message\":{\"role\":\"assistant\",\"content\":\"Staged.\"},\"done\":true}\n".into(),
        ])
        .await;
        let state = state_for(&url);
        let dir = std::env::temp_dir().join(format!("oh-fork-review-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("note.txt"), "original").unwrap();
        let (id, step) = parent_trace(&state, dir.to_str().unwrap(), true);
        let fork = run(&state, &id, step, edits("EDITED", 0.0)).await.unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("note.txt")).unwrap(),
            "original"
        );
        assert!(
            fork.fork_files
                .iter()
                .any(|file| file.proposed.contains("staged") && file.original.contains("original")),
            "{:?}",
            fork.fork_files
        );
        let view = stage(&state.db.lock().unwrap(), &fork.id).unwrap();
        assert_eq!(view.workspace, dir.to_string_lossy());
        assert_eq!(
            std::fs::read_to_string(dir.join("note.txt")).unwrap(),
            "original"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restores_images_from_the_chat_in_order() {
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        let conn = db::open_in_memory().unwrap();
        let conv = db::create_conversation(&conn, Some("ollama::m".into()), None).unwrap();
        let with = |content: &str| db::MessageExtras {
            images: Some(vec![format!("{png}{content}")]),
            ..Default::default()
        };
        db::insert_message_with(&conn, &conv.id, "user", "look", None, with("")).unwrap();
        db::insert_message(&conn, &conv.id, "assistant", "ok", None).unwrap();
        db::insert_message_with(&conn, &conv.id, "user", "look", None, with("A")).unwrap();
        db::insert_message_with(&conn, &conv.id, "user", "", None, with("B")).unwrap();
        let stored = db::list_messages(&conn, &conv.id).unwrap();

        let mut sent = vec![
            ChatMessage::text("system", "s"),
            ChatMessage::text("user", "look"),
            ChatMessage::text("assistant", "ok"),
            ChatMessage::text("user", "look"),
            ChatMessage::text("user", ""),
            ChatMessage::text("user", "gone"),
            ChatMessage::text("user", "plain"),
        ];
        for (i, m) in sent.iter_mut().enumerate() {
            if m.role == "user" && i != 6 {
                m.images = Some(vec![png.to_string()]);
            }
        }
        crate::vision::strip_images(&mut sent, crate::vision::TRACE_NOTE);
        assert!(sent[1].content.contains("omitted"));
        let lost = restore_images(&mut sent, &stored);
        assert_eq!(lost, 1);
        assert_eq!(sent[1].content, "look");
        assert_eq!(sent[1].images.as_ref().unwrap()[0], png);
        assert_eq!(sent[3].images.as_ref().unwrap()[0], format!("{png}A"));
        assert_eq!(sent[4].content, "");
        assert_eq!(sent[4].images.as_ref().unwrap()[0], format!("{png}B"));
        assert!(sent[5].images.is_none());
        assert!(sent[5].content.contains("omitted"));
        assert_eq!(sent[6].content, "plain");
    }

    #[test]
    fn an_edit_that_keeps_the_note_loses_it_once_images_are_back() {
        let mut m = ChatMessage::text(
            "user",
            "edited\n\n[1 image(s) omitted (PNG, 1 KB): kept in the chat, not in the trace]",
        );
        m.images = Some(vec!["x".into()]);
        let mut list = vec![m];
        drop_image_notes(&mut list);
        assert_eq!(list[0].content, "edited");
    }
}
