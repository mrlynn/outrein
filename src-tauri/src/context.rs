//! Context window budgeting. Local models often default to a few thousand
//! tokens and then truncate or error mid-loop, so each step estimates the
//! prompt, compacts older tool output, and tells the server the window size.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use crate::ollama::ChatMessage;

#[cfg(test)]
#[path = "context_regression_tests.rs"]
mod regression_tests;

/// Used when a model has no saved window. Large enough for a short agent run
/// on a laptop, small enough that an 8B model usually still fits.
pub const DEFAULT_NUM_CTX: u32 = 8192;
const CHARS_PER_TOKEN: usize = 4;
/// The largest window a person can pick, and the most the automatic choice uses.
pub const MAX_NUM_CTX: u32 = 131_072;

const GIB: u64 = 1 << 30;

#[cfg(test)]
tokio::task_local! {
    /// Lets a unit test exercise the automatic window against its fake server.
    pub static AUTO_CTX_IN_TESTS: bool;
}

/// The window to use when the person hasn't chosen one.
///
/// Agent runs need room: the system prompt and tool definitions alone take
/// about 5k tokens, and every file read and command output has to stay in
/// view or the model forgets it and reads it again. So the window follows
/// the memory left after the model's weights are loaded (the KV cache grows
/// with it), capped by what the model was trained for.
///
/// `model_max` is the model's trained context length, `ram` the Mac's memory
/// and `model_bytes` the model's size on disk, each when known.
pub fn auto_window(model_max: Option<u64>, ram: Option<u64>, model_bytes: Option<u64>) -> u32 {
    let spare = match (ram, model_bytes) {
        (Some(ram), Some(model)) => ram.saturating_sub(model),
        (Some(ram), None) => ram / 2,
        (None, _) => 0,
    };
    let by_memory: u32 = match spare {
        s if s >= 32 * GIB => 131_072,
        s if s >= 16 * GIB => 65_536,
        s if s >= 8 * GIB => 32_768,
        s if s >= 4 * GIB => 16_384,
        _ => DEFAULT_NUM_CTX,
    };
    match model_max {
        Some(max) if max >= 2048 => by_memory.min(max.min(u64::from(MAX_NUM_CTX)) as u32),
        _ => by_memory,
    }
}

/// What one completion asks of the model server.
#[derive(Debug, Clone)]
pub struct GenParams {
    pub num_ctx: u32,
    pub max_tokens: u32,
    pub temperature: Option<f32>,
    pub top_p: Option<f32>,
    pub top_k: Option<u32>,
    pub seed: Option<i64>,
    /// Ollama `options.num_predict`. Unset leaves the server's own default.
    pub num_predict: Option<u32>,
    pub think: Option<bool>,
    /// How long Ollama should keep the model loaded. Other servers ignore it.
    pub keep_alive: Option<crate::ollama::KeepAlive>,
    /// Ask the server for per-token log probabilities. Off skips the field.
    pub logprobs: bool,
    /// Structured output: a JSON schema, or the string "json" for any JSON
    /// object. Ollama's `format`; OpenAI-compatible servers get
    /// `response_format`. Unset leaves the reply free.
    pub format: Option<serde_json::Value>,
}

impl Default for GenParams {
    fn default() -> Self {
        Self {
            num_ctx: DEFAULT_NUM_CTX,
            max_tokens: 2048,
            temperature: None,
            top_p: None,
            top_k: None,
            seed: None,
            num_predict: None,
            think: None,
            keep_alive: None,
            logprobs: true,
            format: None,
        }
    }
}

impl GenParams {
    pub fn from_prefs(prefs: Prefs, input_tokens: u32) -> Self {
        let budget = prefs
            .num_predict
            .unwrap_or_else(|| completion_budget(prefs.num_ctx, input_tokens))
            .min(available_output(prefs.num_ctx, input_tokens));
        Self {
            num_ctx: prefs.num_ctx,
            max_tokens: budget,
            temperature: prefs.temperature,
            top_p: prefs.top_p,
            top_k: prefs.top_k,
            seed: prefs.seed,
            num_predict: prefs.num_predict.map(|_| budget),
            think: prefs.think,
            keep_alive: None,
            logprobs: true,
            format: None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Prefs {
    pub num_ctx: u32,
    /// No window was chosen for this model, so the harness picks one from the
    /// model's own limit and the Mac's memory (see [`auto_window`]).
    pub auto_ctx: bool,
    pub temperature: Option<f32>,
    pub top_p: Option<f32>,
    pub top_k: Option<u32>,
    pub seed: Option<i64>,
    pub num_predict: Option<u32>,
    pub think: Option<bool>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            num_ctx: DEFAULT_NUM_CTX,
            auto_ctx: true,
            temperature: None,
            top_p: None,
            top_k: None,
            seed: None,
            num_predict: None,
            think: None,
        }
    }
}

pub fn num_ctx_key(model: &str) -> String {
    format!("num_ctx.{model}")
}
pub fn temperature_key(model: &str) -> String {
    format!("temperature.{model}")
}
pub fn think_key(model: &str) -> String {
    format!("think.{model}")
}
pub fn top_p_key(model: &str) -> String {
    format!("top_p.{model}")
}
pub fn top_k_key(model: &str) -> String {
    format!("top_k.{model}")
}
pub fn seed_key(model: &str) -> String {
    format!("seed.{model}")
}
pub fn num_predict_key(model: &str) -> String {
    format!("num_predict.{model}")
}
/// Extra guidance for one model, added to the agent's system prompt. The
/// tune lane's main lever; also settable by hand.
pub fn model_note_key(model: &str) -> String {
    format!("model_note.{model}")
}
/// The longest model note the prompt takes.
pub const MODEL_NOTE_MAX: usize = 800;

/// The note for `model`, trimmed and capped, or `None`.
pub fn model_note(conn: &rusqlite::Connection, model: &str) -> Option<String> {
    let note = crate::db::get_setting(conn, &model_note_key(model)).ok()??;
    let note = note.trim();
    (!note.is_empty()).then(|| note.chars().take(MODEL_NOTE_MAX).collect())
}

/// Strings stored in settings. Missing fields stay at the model default.
#[derive(Clone, Copy, Default)]
pub struct StoredPrefs<'a> {
    pub num_ctx: Option<&'a str>,
    pub temperature: Option<&'a str>,
    pub think: Option<&'a str>,
    pub top_p: Option<&'a str>,
    pub top_k: Option<&'a str>,
    pub seed: Option<&'a str>,
    pub num_predict: Option<&'a str>,
}

pub fn valid_top_p(value: f32) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

pub fn valid_top_k(value: u32) -> bool {
    (1..=10_000).contains(&value)
}

pub fn valid_num_predict(value: u32) -> bool {
    (1..=131_072).contains(&value)
}

pub fn parse_prefs(stored: StoredPrefs<'_>) -> Prefs {
    let chosen = stored
        .num_ctx
        .and_then(|s| s.trim().parse::<u32>().ok())
        .map(|n| n.clamp(512, MAX_NUM_CTX));
    let auto_ctx = chosen.is_none();
    let num_ctx = chosen.unwrap_or(DEFAULT_NUM_CTX);
    let temperature = stored
        .temperature
        .and_then(|s| s.parse::<f32>().ok())
        .filter(|t| t.is_finite() && (0.0..=2.0).contains(t));
    let think = match stored.think.map(str::trim) {
        Some("on" | "true") => Some(true),
        Some("off" | "false") => Some(false),
        _ => None,
    };
    let top_p = stored
        .top_p
        .and_then(|s| s.parse::<f32>().ok())
        .filter(|value| valid_top_p(*value));
    let top_k = stored
        .top_k
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|value| valid_top_k(*value));
    let seed = stored.seed.and_then(|s| s.parse::<i64>().ok());
    let num_predict = stored
        .num_predict
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|value| valid_num_predict(*value));
    Prefs {
        num_ctx,
        auto_ctx,
        temperature,
        top_p,
        top_k,
        seed,
        num_predict,
        think,
    }
}

/// About how many characters fit in this many tokens.
pub fn chars_for(tokens: u32) -> usize {
    tokens as usize * CHARS_PER_TOKEN
}

pub fn estimate_tokens(text: &str) -> u32 {
    let chars = text.chars().count();
    if chars == 0 {
        0
    } else {
        chars.div_ceil(CHARS_PER_TOKEN) as u32
    }
}

/// How far [`estimate_tokens`] was off in a chat, by the server's own count.
/// 1.5 says a prompt takes half as much again as estimated.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drift(f32);

/// By chat and model, since both decide it. Kept until Outrein quits.
static DRIFT: LazyLock<Mutex<HashMap<(String, String), f32>>> = LazyLock::new(Default::default);

impl Drift {
    /// A larger one is a server that counts something else.
    const MOST: f32 = 2.5;
    /// Short prompts say little.
    const ENOUGH: u32 = 2_000;

    pub fn of(conv: &str, model: &str) -> Self {
        let known = DRIFT.lock().unwrap();
        let key = (conv.to_string(), model.to_string());
        Self(known.get(&key).copied().unwrap_or(1.0))
    }

    /// Takes in what a prompt really took. A count below the estimate is left
    /// out: some servers count only what they hadn't read before.
    pub fn learn(conv: &str, model: &str, estimated: u32, took: u64) {
        let off = took as f32 / estimated.max(1) as f32;
        if estimated >= Self::ENOUGH && off >= 1.0 {
            let key = (conv.to_string(), model.to_string());
            DRIFT.lock().unwrap().insert(key, off.min(Self::MOST));
        }
    }

    /// Real tokens as estimated ones.
    pub fn shrink(self, tokens: u32) -> u32 {
        (tokens as f32 / self.0) as u32
    }

    /// Estimated tokens as real ones.
    pub fn grow(self, tokens: u32) -> u32 {
        (tokens as f32 * self.0) as u32
    }
}

fn message_tokens(m: &ChatMessage) -> u32 {
    let mut n = 4 + estimate_tokens(&m.content);
    if let Some(images) = &m.images {
        n += images.len() as u32 * crate::vision::IMAGE_TOKENS;
    }
    if let Some(calls) = &m.tool_calls {
        for c in calls {
            n += 4 + estimate_tokens(&c.function.name);
            n += estimate_tokens(&c.function.arguments.to_string());
        }
    }
    n
}

pub fn estimate_messages(messages: &[ChatMessage]) -> u32 {
    messages.iter().map(message_tokens).sum()
}

/// Tokens reserved for the completion so the prompt is not the whole window.
pub fn input_budget(window: u32) -> u32 {
    let reserve = (window / 4).clamp(256, 2048);
    window.saturating_sub(reserve).max(256)
}

/// The most one agent step may write when the person set no limit, thinking
/// included, on every server: Ollama's `num_predict`, and `max_tokens` elsewhere
/// (see [`completion_budget`]). Without one, a model stuck repeating itself
/// could run a single step until the turn timed out. This is room for thinking
/// plus a large file written in one tool call; a step past it is a runaway.
pub const STEP_NUM_PREDICT: u32 = 12_288;

/// The `num_predict` for an agent step: the person's setting, or
/// [`STEP_NUM_PREDICT`].
pub fn step_num_predict(set: Option<u32>) -> Option<u32> {
    Some(set.unwrap_or(STEP_NUM_PREDICT))
}

/// Completion cap sent as OpenAI `max_tokens`. Shrinks when the prompt is large.
pub fn completion_budget(window: u32, input_tokens: u32) -> u32 {
    available_output(window, input_tokens).min(STEP_NUM_PREDICT)
}

/// Leave a small margin for estimation error; even a requested override must fit.
pub fn available_output(window: u32, input_tokens: u32) -> u32 {
    window
        .saturating_sub(input_tokens)
        .saturating_sub(128)
        .max(1)
}

/// Reserve room for a chosen output budget before compacting history.
pub fn input_budget_for(prefs: Prefs) -> u32 {
    match prefs.num_predict {
        Some(output) => prefs
            .num_ctx
            .saturating_sub(output.min(prefs.num_ctx / 2))
            .saturating_sub(128)
            .max(256),
        None => input_budget(prefs.num_ctx),
    }
}

pub(crate) fn is_tool_output(m: &ChatMessage) -> bool {
    m.role == "tool" || (m.role == "user" && m.content.contains("<tool_result"))
}

fn stub(original_len: usize, content: &str) -> String {
    let note = format!("[earlier output omitted to fit the context window; {original_len} bytes]");
    if let Some(nl) = content.find('\n')
        && content.starts_with("<tool_result")
    {
        let close = if content.trim_end().ends_with("</tool_result>") {
            "\n</tool_result>"
        } else {
            ""
        };
        format!("{}{note}{close}", &content[..=nl])
    } else {
        note
    }
}

/// Compacts older tool outputs until `messages` fits in `budget` tokens.
/// The system prompt and the latest user message stay. The newest tool output
/// is shortened only after older ones have been stubbed.
pub fn fit_messages(messages: &mut [ChatMessage], budget: u32) -> u32 {
    let mut used = estimate_messages(messages);
    if used <= budget {
        return used;
    }
    let last_tool = messages.iter().rposition(is_tool_output);
    let tool_idxs: Vec<usize> = messages
        .iter()
        .enumerate()
        .filter(|(i, m)| is_tool_output(m) && Some(*i) != last_tool)
        .map(|(i, _)| i)
        .collect();
    for i in tool_idxs {
        let len = messages[i].content.len();
        let content = stub(len, &messages[i].content);
        shorten_content(&mut messages[i], content, &mut used);
        if used <= budget {
            return used;
        }
    }
    if let Some(i) = last_tool
        && used > budget
    {
        truncate_to_budget(&mut messages[i], budget, &mut used);
    }
    if used > budget {
        drop_older_images(messages, budget, &mut used);
    }
    if used > budget {
        shorten_older_calls(messages, budget, &mut used);
    }
    if used > budget {
        stub_older_chat(messages, budget, &mut used);
    }
    used
}

/// Text in a tool call's arguments longer than this is left out of older calls.
const LONG_ARGUMENT_CHARS: usize = 200;

/// A call that wrote a file carries the whole file in its arguments. Long text
/// in older calls is replaced with a note; the call, its id, and short
/// arguments such as a path stay, so its result still has a call to answer.
/// The newest assistant message keeps its calls whole.
fn shorten_older_calls(messages: &mut [ChatMessage], budget: u32, used: &mut u32) {
    let last_assistant = messages.iter().rposition(|m| m.role == "assistant");
    for message in messages.iter_mut().take(last_assistant.unwrap_or(0)) {
        if *used <= budget {
            return;
        }
        if message.tool_calls.is_none() {
            continue;
        }
        let before = message_tokens(message);
        for call in message.tool_calls.iter_mut().flatten() {
            shorten_argument(&mut call.function.arguments);
        }
        *used = *used - before + message_tokens(message);
    }
}

fn shorten_argument(value: &mut serde_json::Value) {
    use serde_json::Value;
    match value {
        Value::String(s) if s.chars().nth(LONG_ARGUMENT_CHARS).is_some() => {
            *s = format!("[omitted to fit the context window; {} bytes]", s.len());
        }
        Value::Array(items) => items.iter_mut().for_each(shorten_argument),
        Value::Object(fields) => fields.values_mut().for_each(shorten_argument),
        _ => {}
    }
}

/// Count only the changed content, not every message and tool argument again.
/// A short result can cost less than the omission note: keep it in that case.
fn shorten_content(message: &mut ChatMessage, content: String, used: &mut u32) {
    let before = estimate_tokens(&message.content);
    let after = estimate_tokens(&content);
    if after < before {
        *used -= before - after;
        message.content = content;
    }
}

/// Images in earlier messages cost hundreds of tokens each. Before older text
/// goes, they are replaced with a note; the latest user message keeps its images.
fn drop_older_images(messages: &mut [ChatMessage], budget: u32, used: &mut u32) {
    let last_user = messages
        .iter()
        .rposition(|m| m.role == "user" && !is_tool_output(m));
    for i in 0..messages.len() {
        if *used <= budget {
            return;
        }
        if Some(i) != last_user && messages[i].images.as_ref().is_some_and(|i| !i.is_empty()) {
            let before = message_tokens(&messages[i]);
            crate::vision::strip_images(&mut messages[i..=i], "dropped to fit the context window");
            *used = *used - before + message_tokens(&messages[i]);
        }
    }
}

fn truncate_to_budget(message: &mut ChatMessage, budget: u32, used: &mut u32) {
    let original = message.content.len();
    let source = message.content.clone();
    // Prompt-mode results must remain a complete block after truncation.
    let (prefix, body, suffix) = if source.starts_with("<tool_result")
        && let Some((header, body)) = source.split_once('\n')
        && let Some(body) = body.trim_end().strip_suffix("\n</tool_result>")
    {
        (format!("{header}\n"), body, "\n</tool_result>")
    } else {
        (String::new(), source.as_str(), "")
    };
    let mut content = body.to_string();
    let mut chars = content.chars().count();
    // Drop from the end until the transcript fits or little remains.
    while *used > budget && chars > 240 {
        chars = (chars * 2 / 3).max(240);
        content = content.chars().take(chars).collect();
        let replacement = format!(
            "{prefix}{content}\n[truncated to fit the context window; original was {original} bytes]{suffix}"
        );
        shorten_content(message, replacement, used);
    }
}

fn stub_older_chat(messages: &mut [ChatMessage], budget: u32, used: &mut u32) {
    let last_user = messages
        .iter()
        .rposition(|m| m.role == "user" && !is_tool_output(m));
    let last_assistant = messages.iter().rposition(|m| m.role == "assistant");
    let mut i = 0;
    while i < messages.len() && *used > budget {
        let skip = messages[i].role == "system"
            || is_tool_output(&messages[i])
            || Some(i) == last_user
            || Some(i) == last_assistant
            || messages[i].content.chars().count() < 80;
        if !skip {
            let len = messages[i].content.len();
            let content =
                format!("[earlier message omitted to fit the context window; {len} bytes]");
            // Keep native call IDs and arguments paired with their tool results.
            shorten_content(&mut messages[i], content, used);
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ollama::{ToolCall, ToolCallFunction};
    use serde_json::json;

    #[test]
    fn a_prompt_that_took_more_than_estimated_leaves_less_room() {
        assert_eq!(Drift::of("drift", "m").shrink(1000), 1000);
        // The counts of a real chat full of Gmail ids.
        Drift::learn("drift", "m", 22_749, 34_538);
        let real = Drift::of("drift", "m");
        assert!((34_400..34_600).contains(&real.grow(22_749)));
        assert!((20_100..20_300).contains(&real.shrink(30_720)));
        // A server that counts only what is new doesn't undo it.
        Drift::learn("drift", "m", 22_749, 300);
        assert_eq!(Drift::of("drift", "m"), real);
        assert_eq!(Drift::of("other", "m").grow(10), 10);
    }

    #[test]
    fn agent_steps_get_a_token_cap() {
        assert_eq!(step_num_predict(None), Some(STEP_NUM_PREDICT));
        assert_eq!(step_num_predict(Some(512)), Some(512));
    }

    #[test]
    fn images_count_and_older_ones_go_first() {
        let img = || Some(vec!["iVBORw0KGgoAAAANSUhEUg".to_string()]);
        let mut msgs = vec![
            ChatMessage {
                images: img(),
                ..msg("user", "first picture")
            },
            msg("assistant", "a cat"),
            ChatMessage {
                images: img(),
                ..msg("user", "second picture")
            },
        ];
        let full = estimate_messages(&msgs);
        assert!(full > 2 * crate::vision::IMAGE_TOKENS);
        let used = fit_messages(&mut msgs, full - 10);
        assert!(used < full);
        assert!(msgs[0].images.is_none());
        assert!(msgs[0].content.contains("omitted"));
        assert!(msgs[2].images.is_some());
    }

    fn msg(role: &str, content: &str) -> ChatMessage {
        ChatMessage::text(role, content)
    }

    #[test]
    fn auto_window_follows_spare_memory_and_the_model_limit() {
        let gib = |n: u64| n * GIB;
        // 48 GB Mac with a 28 GB model: about 20 GB spare.
        assert_eq!(
            auto_window(Some(1_048_576), Some(gib(48)), Some(gib(28))),
            65_536
        );
        // A small model on a big Mac gets the most we use.
        assert_eq!(
            auto_window(Some(262_144), Some(gib(64)), Some(gib(5))),
            131_072
        );
        // The model's own limit wins.
        assert_eq!(
            auto_window(Some(32_768), Some(gib(64)), Some(gib(5))),
            32_768
        );
        // A tight fit stays at the old default.
        assert_eq!(
            auto_window(Some(131_072), Some(gib(16)), Some(gib(13))),
            DEFAULT_NUM_CTX
        );
        // Size unknown: half the memory is assumed free.
        assert_eq!(auto_window(None, Some(gib(16)), None), 32_768);
        assert_eq!(auto_window(None, None, None), DEFAULT_NUM_CTX);
        // No setting means automatic.
        assert!(parse_prefs(StoredPrefs::default()).auto_ctx);
        assert!(
            !parse_prefs(StoredPrefs {
                num_ctx: Some("16384"),
                ..StoredPrefs::default()
            })
            .auto_ctx
        );
    }

    #[test]
    fn estimates_about_four_chars_per_token() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcde"), 2);
    }

    fn stored<'a>(
        num_ctx: Option<&'a str>,
        temperature: Option<&'a str>,
        think: Option<&'a str>,
    ) -> StoredPrefs<'a> {
        StoredPrefs {
            num_ctx,
            temperature,
            think,
            ..StoredPrefs::default()
        }
    }

    #[test]
    fn prefs_parse_and_clamp() {
        let p = parse_prefs(StoredPrefs {
            num_ctx: Some("16384"),
            temperature: Some("0.2"),
            think: Some("off"),
            top_p: Some("0.9"),
            top_k: Some("40"),
            seed: Some("7"),
            num_predict: Some("128"),
        });
        assert_eq!(p.num_ctx, 16384);
        assert!((p.temperature.unwrap() - 0.2).abs() < 0.001);
        assert_eq!(p.think, Some(false));
        assert!((p.top_p.unwrap() - 0.9).abs() < 0.001);
        assert_eq!(p.top_k, Some(40));
        assert_eq!(p.seed, Some(7));
        assert_eq!(p.num_predict, Some(128));
        let d = parse_prefs(StoredPrefs::default());
        assert_eq!(d.num_ctx, DEFAULT_NUM_CTX);
        assert!(d.temperature.is_none() && d.think.is_none());
        assert!(d.top_p.is_none() && d.top_k.is_none() && d.seed.is_none());
        assert!(d.num_predict.is_none());
        assert_eq!(
            parse_prefs(stored(Some("10"), Some("9"), Some("maybe"))).num_ctx,
            512
        );
        assert!(
            parse_prefs(stored(Some("8192"), Some("9"), Some("maybe")))
                .temperature
                .is_none()
        );
        assert_eq!(
            parse_prefs(stored(None, None, Some("on"))).think,
            Some(true)
        );
        assert!(
            parse_prefs(StoredPrefs {
                top_p: Some("1.5"),
                top_k: Some("0"),
                num_predict: Some("0"),
                seed: Some("nope"),
                ..StoredPrefs::default()
            })
            .top_p
            .is_none()
        );
    }

    #[test]
    fn stubs_older_tool_output_and_keeps_the_latest() {
        let big = "x".repeat(8_000);
        let latest = "LATEST-OUTPUT ".repeat(40);
        let mut messages = vec![
            msg("system", "You are Outrein."),
            msg("user", "fix the bug"),
            msg("assistant", "reading"),
            msg("tool", &big),
            msg("assistant", "reading again"),
            msg("tool", &latest),
            msg("user", "and the tests"),
        ];
        messages[3].tool_name = Some("read_file".into());
        messages[5].tool_name = Some("read_file".into());
        let budget = 700;
        let used = fit_messages(&mut messages, budget);
        assert!(used <= budget, "used {used}");
        assert!(messages[0].content.contains("Outrein"));
        assert!(messages[1].content.contains("fix the bug"));
        assert!(messages[3].content.contains("omitted"));
        assert!(!messages[3].content.contains(&big));
        assert!(
            messages[5].content.contains("LATEST-OUTPUT"),
            "newest tool output should survive: {}",
            messages[5].content
        );
        assert!(messages[6].content.contains("tests"));
    }

    #[test]
    fn compacts_prompt_mode_tool_results() {
        let mut messages = vec![
            msg("system", "sys"),
            msg("user", "go"),
            msg(
                "user",
                &format!(
                    "<tool_result name=\"read_file\">\n{}\n</tool_result>",
                    "y".repeat(4000)
                ),
            ),
            msg(
                "user",
                "<tool_result name=\"grep\">\nfound it\n</tool_result>",
            ),
        ];
        let used = fit_messages(&mut messages, 400);
        assert!(used <= 400, "used {used}");
        assert!(
            messages[2].content.contains("omitted") || messages[2].content.contains("truncated")
        );
        assert!(messages[2].content.contains("<tool_result"));
        assert!(messages[3].content.contains("found it"));
    }

    #[test]
    fn leaves_a_short_transcript_alone() {
        let mut messages = vec![msg("user", "hi"), msg("assistant", "hello")];
        let used = fit_messages(&mut messages, 8192);
        assert_eq!(messages[1].content, "hello");
        assert_eq!(used, estimate_messages(&messages));
    }

    #[test]
    fn completion_budget_shrinks_with_the_prompt() {
        assert_eq!(completion_budget(8192, 1000), 7064);
        assert_eq!(completion_budget(65_536, 1000), STEP_NUM_PREDICT);
        assert_eq!(completion_budget(8192, 8000), 64);
        assert!(input_budget(8192) < 8192);
    }

    #[test]
    fn tool_call_arguments_count() {
        let m = ChatMessage {
            thinking: String::new(),
            role: "assistant".into(),
            content: String::new(),
            tool_calls: Some(vec![ToolCall {
                id: None,
                function: ToolCallFunction {
                    name: "read_file".into(),
                    arguments: json!({"path": "src/main.rs"}),
                },
                parse_error: None,
                raw: None,
            }]),
            tool_name: None,
            tool_call_id: None,
            images: None,
        };
        assert!(message_tokens(&m) > estimate_tokens("read_file"));
    }
    #[test]
    fn requested_output_reserves_prompt_space_and_never_exceeds_remaining_context() {
        let prefs = Prefs {
            num_ctx: 40960,
            num_predict: Some(8192),
            ..Default::default()
        };
        assert_eq!(GenParams::from_prefs(prefs, 3000).max_tokens, 8192);
        assert!(input_budget_for(prefs) <= 40960 - 8192);
        let clamped = GenParams::from_prefs(prefs, 40000);
        assert_eq!(clamped.max_tokens, 832);
        assert_eq!(clamped.num_predict, Some(832));
        assert_eq!(completion_budget(8192, 8192), 1);
    }
}
