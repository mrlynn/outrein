//! Token probabilities, and the recall-map generator.
//!
//! Ollama (since v0.12.11) returns `logprobs` on each streamed chat chunk when
//! the request sets `logprobs: true` and `top_logprobs`. OpenAI-compatible
//! servers use the same numbers when they support them, nested under
//! `choices[].logprobs.content`. A server that omits the field, or rejects it,
//! leaves the reply without a token lens and the UI says so.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// Alternatives kept per token. Ollama allows up to 20; five is enough to teach
/// the distribution and stays small in SQLite.
pub const TOP_LOGPROBS: u32 = 5;
/// Tokens stored with one model step. The rest of a long reply is dropped.
pub const MAX_STORED_TOKENS: usize = 512;
const MAX_TOKEN_CHARS: usize = 48;
/// Below this chosen-token probability, a span counts as a hesitation.
const HESITANT: f64 = 0.5;
/// Below this, a number, name, or tool argument is called out.
const HINT_BELOW: f64 = 0.45;

pub const RECALL_SIZES: [u32; 3] = [1024, 2048, 4096];
pub const RECALL_DEPTHS: [f64; 5] = [0.1, 0.3, 0.5, 0.7, 0.9];

/// One alternative the server reported at a token position.
#[derive(Debug, Clone, Deserialize)]
pub struct WireLogprob {
    #[serde(default)]
    pub token: String,
    pub logprob: f64,
    #[serde(default, deserialize_with = "empty_if_null")]
    pub top_logprobs: Vec<WireAlt>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WireAlt {
    #[serde(default)]
    pub token: String,
    pub logprob: f64,
}

fn empty_if_null<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

/// Accepts Ollama's array, null, a missing field (via serde default), or a
/// shape this server does not understand. A bad shape does not fail the chunk.
pub fn deserialize_logprobs<'de, D>(deserializer: D) -> Result<Option<Vec<WireLogprob>>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(logprobs_from_value(value))
}

pub fn logprobs_from_value(value: Option<Value>) -> Option<Vec<WireLogprob>> {
    let value = value?;
    let items = match value {
        Value::Array(items) => items,
        Value::Null => return None,
        other => other.get("content").cloned().and_then(|v| match v {
            Value::Array(items) => Some(items),
            _ => None,
        })?,
    };
    let parsed: Vec<WireLogprob> = items
        .into_iter()
        .filter_map(|item| serde_json::from_value(item).ok())
        .collect();
    Some(parsed)
}

/// True when an error body is about the logprobs request, so the client can
/// retry once without the field.
pub fn mentions_logprobs(body: &str) -> bool {
    body.to_ascii_lowercase().contains("logprob")
}

/// `prompt_eval_count` filled `num_ctx`, which is how Ollama reports that it
/// dropped the front of the prompt.
pub fn prompt_truncated(prompt_eval_count: Option<u64>, num_ctx: u32) -> bool {
    prompt_eval_count.is_some_and(|count| num_ctx > 0 && count >= u64::from(num_ctx))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TokenChoice {
    pub token: String,
    pub logprob: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TokenRecord {
    pub token: String,
    pub logprob: f64,
    /// `exp(logprob)`, clamped to 0..=1. The chance the model gave this token.
    pub probability: f64,
    pub top: Vec<TokenChoice>,
    /// Set when a low-confidence token looks like a number, a name, or a tool argument.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LowSpan {
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub probability: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TokenStats {
    pub count: usize,
    /// Mean of the chosen-token probabilities.
    pub mean_confidence: f64,
    /// `exp(-mean logprob)`. 1 is certain. Larger means the model was more surprised.
    pub perplexity: f64,
    pub lowest: Vec<LowSpan>,
}

/// Compact record stored with one model step.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TokenLens {
    /// `ready`, `unavailable`, or `off`.
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub capped: bool,
    pub dropped: usize,
    pub tokens: Vec<TokenRecord>,
    pub stats: TokenStats,
}

pub fn probability(logprob: f64) -> f64 {
    if !logprob.is_finite() {
        return 0.0;
    }
    logprob.exp().clamp(0.0, 1.0)
}

fn clip_token(token: &str) -> String {
    if token.chars().count() <= MAX_TOKEN_CHARS {
        return token.to_string();
    }
    let mut out: String = token
        .chars()
        .take(MAX_TOKEN_CHARS.saturating_sub(1))
        .collect();
    out.push('…');
    out
}

fn choices_from(chosen: &str, chosen_lp: f64, alts: &[WireAlt]) -> Vec<TokenChoice> {
    let mut items: Vec<TokenChoice> = alts
        .iter()
        .filter(|alt| alt.logprob.is_finite())
        .map(|alt| TokenChoice {
            token: clip_token(&alt.token),
            logprob: alt.logprob,
        })
        .collect();
    if !items.iter().any(|item| item.token == chosen) {
        items.push(TokenChoice {
            token: chosen.to_string(),
            logprob: chosen_lp,
        });
    }
    items.sort_by(|a, b| b.logprob.total_cmp(&a.logprob));
    let mut seen = std::collections::HashSet::new();
    items.retain(|item| seen.insert(item.token.clone()));
    items.truncate(TOP_LOGPROBS as usize);
    items
}

fn record_from(wire: &WireLogprob) -> Option<TokenRecord> {
    if !wire.logprob.is_finite() {
        return None;
    }
    let token = clip_token(&wire.token);
    Some(TokenRecord {
        probability: probability(wire.logprob),
        top: choices_from(&token, wire.logprob, &wire.top_logprobs),
        token,
        logprob: wire.logprob,
        hint: None,
    })
}

fn looks_like_name(token: &str) -> bool {
    let trimmed = token.trim();
    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_uppercase() && chars.any(|c| c.is_lowercase())
}

fn sentence_end(token: &str) -> bool {
    token.trim_end().ends_with(['.', '!', '?'])
}

fn annotate(tokens: &mut [TokenRecord]) {
    let mut depth = 0i32;
    for index in 0..tokens.len() {
        let inside = depth > 0;
        let text = tokens[index].token.clone();
        for ch in text.chars() {
            if ch == '{' {
                depth += 1;
            } else if ch == '}' {
                depth = (depth - 1).max(0);
            }
        }
        if tokens[index].probability >= HINT_BELOW {
            continue;
        }
        let previous = index
            .checked_sub(1)
            .map(|i| tokens[i].token.as_str())
            .unwrap_or("");
        let hint = if inside || text.contains('{') {
            Some("tool argument")
        } else if text.chars().any(|c| c.is_ascii_digit()) {
            Some("number")
        } else if index > 0 && !sentence_end(previous) && looks_like_name(&text) {
            Some("name")
        } else {
            None
        };
        tokens[index].hint = hint.map(str::to_string);
    }
}

fn lowest_spans(tokens: &[TokenRecord]) -> Vec<LowSpan> {
    let mut spans = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        if tokens[index].probability < HESITANT {
            let start = index;
            let mut end = index + 1;
            while end < tokens.len() && tokens[end].probability < HESITANT {
                end += 1;
            }
            let text: String = tokens[start..end]
                .iter()
                .map(|token| token.token.as_str())
                .collect();
            let probability = tokens[start..end]
                .iter()
                .map(|token| token.probability)
                .fold(1.0_f64, f64::min);
            spans.push(LowSpan {
                start,
                end,
                text,
                probability,
            });
            index = end;
        } else {
            index += 1;
        }
    }
    if spans.is_empty()
        && let Some((start, token)) = tokens
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.probability.total_cmp(&b.probability))
    {
        spans.push(LowSpan {
            start,
            end: start + 1,
            text: token.token.clone(),
            probability: token.probability,
        });
    }
    spans.sort_by(|a, b| a.probability.total_cmp(&b.probability));
    spans.truncate(3);
    spans
}

pub fn stats_of(tokens: &[TokenRecord]) -> TokenStats {
    if tokens.is_empty() {
        return TokenStats {
            count: 0,
            mean_confidence: 0.0,
            perplexity: 1.0,
            lowest: Vec::new(),
        };
    }
    let n = tokens.len() as f64;
    let mean_lp = tokens.iter().map(|token| token.logprob).sum::<f64>() / n;
    let perplexity = if mean_lp.is_finite() {
        let value = (-mean_lp).exp();
        if value.is_finite() { value } else { f64::MAX }
    } else {
        1.0
    };
    TokenStats {
        count: tokens.len(),
        mean_confidence: tokens.iter().map(|token| token.probability).sum::<f64>() / n,
        perplexity,
        lowest: lowest_spans(tokens),
    }
}

fn empty_stats() -> TokenStats {
    stats_of(&[])
}

/// Builds the record stored with a model step.
///
/// `requested` is false when Token lens is off. `saw` is true when any chunk
/// carried a logprobs array, including an empty one.
pub fn build_lens(raw: &[WireLogprob], requested: bool, saw: bool) -> TokenLens {
    if !requested {
        return TokenLens {
            status: "off".into(),
            note: Some(
                "Token probabilities are off. Turn on Token lens in Settings, then send another message."
                    .into(),
            ),
            capped: false,
            dropped: 0,
            tokens: Vec::new(),
            stats: empty_stats(),
        };
    }
    let mut tokens: Vec<TokenRecord> = raw.iter().filter_map(record_from).collect();
    let dropped = tokens.len().saturating_sub(MAX_STORED_TOKENS);
    tokens.truncate(MAX_STORED_TOKENS);
    if tokens.is_empty() {
        let note = if saw {
            "This server accepted logprobs but did not send probabilities for this reply."
        } else {
            "This server did not return token probabilities. Ollama sends them from version 0.12.11. An OpenAI-compatible server shows them only when it supports logprobs."
        };
        return TokenLens {
            status: "unavailable".into(),
            note: Some(note.into()),
            capped: false,
            dropped: 0,
            tokens: Vec::new(),
            stats: empty_stats(),
        };
    }
    annotate(&mut tokens);
    let stats = stats_of(&tokens);
    let mut note = None;
    if dropped > 0 {
        note = Some(format!(
            "Showing the first {MAX_STORED_TOKENS} tokens. {dropped} later tokens were not stored."
        ));
    }
    TokenLens {
        status: "ready".into(),
        note,
        capped: dropped > 0,
        dropped,
        tokens,
        stats,
    }
}

/// Alignment result. The chat UI computes the same thing; this copy is what the tests lock down.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct Divergence {
    pub index: usize,
    pub left_token: String,
    pub right_token: String,
    pub left_probability: f64,
    pub right_probability: f64,
}

/// First token where two replies to the same prompt stop matching.
/// A reply that ends first diverges at the next token, with an empty string
/// on the shorter side. The UI repeats this rule; the tests live here.
#[cfg_attr(not(test), allow(dead_code))]
pub fn first_divergence(left: &[TokenRecord], right: &[TokenRecord]) -> Option<Divergence> {
    let len = left.len().max(right.len());
    for index in 0..len {
        let left_token = left
            .get(index)
            .map(|token| token.token.as_str())
            .unwrap_or("");
        let right_token = right
            .get(index)
            .map(|token| token.token.as_str())
            .unwrap_or("");
        if left_token != right_token {
            return Some(Divergence {
                index,
                left_token: left_token.to_string(),
                right_token: right_token.to_string(),
                left_probability: left
                    .get(index)
                    .map(|token| token.probability)
                    .unwrap_or(0.0),
                right_probability: right
                    .get(index)
                    .map(|token| token.probability)
                    .unwrap_or(0.0),
            });
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecallPrompt {
    pub size: u32,
    pub depth: f64,
    pub fact: String,
    pub prompt: String,
    /// Index of the fact in the filler, before the question is appended.
    pub fact_at: usize,
    pub filler_chars: usize,
}

const FILLER: &str = "The river kept a slow count of smooth stones along the bank. ";

pub fn recall_plan(fact: &str) -> Vec<RecallPrompt> {
    recall_plan_for(&RECALL_SIZES, &RECALL_DEPTHS, fact)
}

pub fn recall_plan_for(sizes: &[u32], depths: &[f64], fact: &str) -> Vec<RecallPrompt> {
    let mut prompts = Vec::new();
    for size in sizes {
        for depth in depths {
            prompts.push(plant_fact(*size, *depth, fact));
        }
    }
    prompts
}

pub fn plant_fact(size_tokens: u32, depth: f64, fact: &str) -> RecallPrompt {
    let target_chars = (size_tokens as usize)
        .saturating_mul(4)
        .max(fact.len() + 80);
    let mut filler = String::new();
    while filler.len() < target_chars {
        filler.push_str(FILLER);
    }
    if filler.len() > target_chars {
        filler.truncate(target_chars);
        while !filler.is_empty() && !filler.is_char_boundary(filler.len()) {
            filler.pop();
        }
    }
    let filler_chars = filler.len();
    let depth = depth.clamp(0.0, 0.95);
    let mut at = ((filler_chars as f64) * depth) as usize;
    if at > filler.len() {
        at = filler.len();
    }
    while at > 0 && !filler.is_char_boundary(at) {
        at -= 1;
    }
    if let Some(rel) = filler[..at].rfind(' ')
        && at - rel < 40
    {
        at = rel + 1;
    }
    let sentence = format!("{fact} ");
    filler.insert_str(at, &sentence);
    let question = "\n\nQuestion: What is the archive code? Reply with the code only.";
    filler.push_str(question);
    RecallPrompt {
        size: size_tokens,
        depth,
        fact: fact.to_string(),
        prompt: filler,
        fact_at: at,
        filler_chars,
    }
}

/// The planted code, such as `KITE-4821` inside "The archive code is KITE-4821."
pub fn archive_code(fact: &str) -> String {
    fact.split_whitespace()
        .find(|word| word.chars().any(|ch| ch.is_ascii_digit()))
        .map(|word| {
            word.trim_matches(|ch: char| !ch.is_ascii_alphanumeric() && ch != '-')
                .to_string()
        })
        .filter(|code| !code.is_empty())
        .unwrap_or_default()
}

pub fn score_recall(output: &str, fact: &str) -> bool {
    let code = archive_code(fact);
    !code.is_empty() && output.contains(&code)
}

pub fn fresh_fact() -> String {
    let n = (uuid::Uuid::new_v4().as_u128() % 9000) + 1000;
    format!("The archive code is NQ-{n}.")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecallCell {
    pub size: u32,
    pub depth: f64,
    pub recalled: bool,
    pub output: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecallRun {
    pub id: String,
    pub model: String,
    pub fact: String,
    pub created_at: String,
    pub cancelled: bool,
    pub cells: Vec<RecallCell>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{self, MessageExtras};
    use crate::ollama::TurnStats;
    use crate::trace::Builder;

    fn wire(token: &str, logprob: f64, alts: &[(&str, f64)]) -> WireLogprob {
        WireLogprob {
            token: token.into(),
            logprob,
            top_logprobs: alts
                .iter()
                .map(|(token, logprob)| WireAlt {
                    token: (*token).into(),
                    logprob: *logprob,
                })
                .collect(),
        }
    }

    fn token(text: &str, logprob: f64) -> TokenRecord {
        TokenRecord {
            token: text.into(),
            logprob,
            probability: probability(logprob),
            top: vec![TokenChoice {
                token: text.into(),
                logprob,
            }],
            hint: None,
        }
    }

    #[test]
    fn parses_logprobs_and_ignores_a_bad_shape() {
        let raw = logprobs_from_value(Some(serde_json::json!([
            {"token":"Hi","logprob":-0.2,"bytes":[72,105],"top_logprobs":[
                {"token":"Hi","logprob":-0.2},
                {"token":"Hello","logprob":-2.4,"bytes":[72]}
            ]}
        ])));
        let items = raw.unwrap();
        assert_eq!(items[0].token, "Hi");
        assert_eq!(items[0].top_logprobs.len(), 2);
        assert!(logprobs_from_value(None).is_none());
        assert!(logprobs_from_value(Some(Value::Null)).is_none());
        assert!(logprobs_from_value(Some(serde_json::json!("nope"))).is_none());
        let nested = logprobs_from_value(Some(serde_json::json!({
            "content": [{"token":"A","logprob":-0.1,"top_logprobs":null}]
        })));
        assert_eq!(nested.unwrap()[0].token, "A");
        assert!(mentions_logprobs("unknown field \"logprobs\""));
        assert!(!mentions_logprobs("model not found"));
    }

    #[test]
    fn perplexity_confidence_spans_and_hints() {
        let half = 0.5_f64.ln();
        let raw = [
            wire("The", 0.0, &[("The", 0.0)]),
            wire(" total", half, &[(" total", half), (" sum", -1.2)]),
            wire(" is", half, &[(" is", half)]),
            wire(" 42", -2.0, &[(" 42", -2.0), (" 41", -2.2)]),
            wire(" {", -1.6, &[(" {", -1.6)]),
            wire("path", -1.4, &[("path", -1.4)]),
            wire("}", -0.1, &[("}", -0.1)]),
            wire(" Sydney", -1.7, &[(" Sydney", -1.7), (" Canberra", -0.4)]),
        ];
        let lens = build_lens(&raw, true, true);
        assert_eq!(lens.status, "ready");
        assert!(!lens.capped);
        assert_eq!(lens.tokens.len(), 8);
        let stats = &lens.stats;
        assert_eq!(stats.count, 8);
        let mean_lp = raw.iter().map(|item| item.logprob).sum::<f64>() / 8.0;
        assert!((stats.perplexity - (-mean_lp).exp()).abs() < 1e-9);
        let mean_p = raw
            .iter()
            .map(|item| probability(item.logprob))
            .sum::<f64>()
            / 8.0;
        assert!((stats.mean_confidence - mean_p).abs() < 1e-9);
        assert!(stats.perplexity > 1.0);
        assert!(stats.lowest.iter().any(|span| span.text.contains("42")));
        assert_eq!(lens.tokens[3].hint.as_deref(), Some("number"));
        assert_eq!(lens.tokens[5].hint.as_deref(), Some("tool argument"));
        assert_eq!(lens.tokens[7].hint.as_deref(), Some("name"));
        assert!(lens.tokens[0].hint.is_none());
        assert!(
            lens.tokens[7]
                .top
                .iter()
                .any(|alt| alt.token == " Canberra")
        );
    }

    #[test]
    fn missing_and_disabled_logprobs_explain_themselves() {
        let missing = build_lens(&[], true, false);
        assert_eq!(missing.status, "unavailable");
        assert!(missing.note.unwrap().contains("0.12.11"));
        let empty = build_lens(&[], true, true);
        assert_eq!(empty.status, "unavailable");
        assert!(empty.note.unwrap().contains("accepted"));
        let off = build_lens(&[], false, false);
        assert_eq!(off.status, "off");
        assert!(off.note.unwrap().contains("Settings"));
        assert!(prompt_truncated(Some(4096), 4096));
        assert!(!prompt_truncated(Some(100), 4096));
        assert!(!prompt_truncated(None, 4096));
    }

    #[test]
    fn storage_round_trip_respects_the_cap() {
        let raw: Vec<WireLogprob> = (0..800)
            .map(|i| wire(&format!(" t{i}"), -0.2, &[(" t", -0.2), (" x", -1.5)]))
            .collect();
        let lens = build_lens(&raw, true, true);
        assert!(lens.capped);
        assert_eq!(lens.dropped, 800 - MAX_STORED_TOKENS);
        assert_eq!(lens.tokens.len(), MAX_STORED_TOKENS);
        assert_eq!(lens.tokens[0].token, " t0");
        assert_eq!(lens.tokens[0].top.len(), 3);
        assert!(lens.tokens[0].top.iter().any(|item| item.token == " t0"));
        let json = serde_json::to_string(&lens).unwrap();
        assert!(json.len() < 120_000, "stored {} bytes", json.len());
        let back: TokenLens = serde_json::from_str(&json).unwrap();
        assert_eq!(back.tokens.len(), MAX_STORED_TOKENS);
        assert_eq!(back.status, "ready");

        let conn = db::open_in_memory().unwrap();
        let conv = db::create_conversation(&conn, Some("m".into()), None).unwrap();
        db::insert_message_with(
            &conn,
            &conv.id,
            "assistant",
            "hi",
            Some("m"),
            MessageExtras {
                tokens: Some(lens.clone()),
                ..MessageExtras::default()
            },
        )
        .unwrap();
        let loaded = db::list_messages(&conn, &conv.id).unwrap();
        let stored = loaded[0].tokens.as_ref().unwrap();
        assert_eq!(stored.tokens.len(), MAX_STORED_TOKENS);
        assert_eq!(stored.tokens[1].token, " t1");

        let stats = TurnStats {
            logprobs_requested: true,
            saw_logprobs: true,
            wire_logprobs: vec![wire("Hi", -0.1, &[("Hi", -0.1)])],
            ..TurnStats::default()
        };
        let mut builder = Builder::new("m");
        builder.end_turn("Hi", &[], None, 10, &stats);
        let step = builder
            .steps()
            .iter()
            .find(|step| step.kind == "model")
            .unwrap();
        let response = step.response.as_ref().unwrap();
        assert_eq!(response.tokens.as_ref().unwrap().status, "ready");
        assert_eq!(response.tokens.as_ref().unwrap().tokens[0].token, "Hi");
    }

    #[test]
    fn divergence_is_the_first_token_that_differs() {
        let left = [
            token("The", -0.1),
            token(" capital", -0.2),
            token(" Sydney", -1.7),
        ];
        let right = [
            token("The", -0.1),
            token(" capital", -0.2),
            token(" Canberra", -0.3),
        ];
        let hit = first_divergence(&left, &right).unwrap();
        assert_eq!(hit.index, 2);
        assert_eq!(hit.left_token, " Sydney");
        assert_eq!(hit.right_token, " Canberra");
        assert!(hit.left_probability < hit.right_probability);
        assert!(first_divergence(&left, &left).is_none());
        let shorter = first_divergence(&left[..2], &right).unwrap();
        assert_eq!(shorter.index, 2);
        assert_eq!(shorter.left_token, "");
        assert_eq!(shorter.right_token, " Canberra");
    }

    #[test]
    fn recall_map_places_the_fact_and_scores_the_code() {
        let fact = "The archive code is KITE-4821.";
        let plan = recall_plan_for(&[256, 512], &RECALL_DEPTHS, fact);
        assert_eq!(plan.len(), 10);
        assert_eq!(archive_code(fact), "KITE-4821");
        for prompt in &plan {
            let ratio = prompt.fact_at as f64 / prompt.filler_chars as f64;
            assert!(
                (ratio - prompt.depth).abs() < 0.08,
                "depth {} landed at {ratio}",
                prompt.depth
            );
            assert!(prompt.prompt[prompt.fact_at..].contains("KITE-4821"));
            assert!(prompt.prompt.contains("What is the archive code"));
            assert!(prompt.prompt.ends_with("Reply with the code only."));
            let question = prompt.prompt.find("\n\nQuestion:").unwrap();
            assert!(question > prompt.fact_at);
        }
        assert!(score_recall("The code is KITE-4821.", fact));
        assert!(!score_recall("I do not know.", fact));
        assert!(!score_recall("kite-4821", fact));
        let full = recall_plan(fact);
        assert_eq!(full.len(), RECALL_SIZES.len() * RECALL_DEPTHS.len());
        assert_eq!(full[0].size, 1024);
        assert!((full[0].depth - 0.1).abs() < 1e-9);
        assert_eq!(full.last().unwrap().size, 4096);
    }
}
