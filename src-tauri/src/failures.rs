//! Names the ways a model turn goes wrong, and what the harness said about it.
//!
//! A repair step keeps the raw model text, the first character that made the
//! tool call illegal, the schema that was expected, and the message that went
//! back to the model.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ollama::{ToolCall, TurnStats};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    InvalidJson,
    UnknownTool,
    BadArguments,
    Truncation,
    Repetition,
    IgnoredInstructions,
}

impl FailureKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::InvalidJson => "Invalid JSON",
            Self::UnknownTool => "Unknown tool",
            Self::BadArguments => "Bad arguments",
            Self::Truncation => "Truncated",
            Self::Repetition => "Repetition loop",
            Self::IgnoredInstructions => "Ignored instructions",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureRecord {
    pub kind: FailureKind,
    pub label: String,
    /// The raw model text this failure is about.
    pub raw: String,
    /// Char index of the first bad character, when the text itself is illegal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bad_at: Option<usize>,
    pub expected: String,
    pub sent_back: String,
    /// `Some(true)` when a later model turn did not repeat this failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovered: Option<bool>,
    /// Plain-language note for the third pane.
    pub why: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// Set once the real tool-result text replaces the predicted message.
    #[serde(default, skip)]
    pub confirmed: bool,
}

pub struct ClassifyInput<'a> {
    pub answer: &'a str,
    pub calls: &'a [ToolCall],
    pub known_tools: &'a [String],
    pub tools: Option<&'a [Value]>,
    pub stats: &'a TurnStats,
    pub system: &'a str,
}

pub fn classify(input: &ClassifyInput<'_>) -> Vec<FailureRecord> {
    let mut out = Vec::new();
    for call in input.calls {
        if let Some(err) = &call.parse_error {
            let raw = call
                .raw
                .clone()
                .unwrap_or_else(|| raw_from_error(err).unwrap_or_else(|| err.clone()));
            out.push(record(
                FailureKind::InvalidJson,
                raw.clone(),
                first_bad_json_char(&raw),
                "A tool call is one JSON object with a name and an arguments object, for example {\"name\": \"read_file\", \"arguments\": {\"path\": \"notes.txt\"}}.".into(),
                invalid_json_sent_back(err),
                "The harness did not run this call. It sent the error back so the model can try again with one JSON object.",
                Some(call.function.name.clone()),
            ));
            continue;
        }
        if !input.known_tools.is_empty()
            && !input
                .known_tools
                .iter()
                .any(|name| name == &call.function.name)
        {
            let raw = call
                .raw
                .clone()
                .unwrap_or_else(|| call.function.arguments.to_string());
            out.push(record(
                FailureKind::UnknownTool,
                format!("{} {raw}", call.function.name),
                None,
                offered_tools(input.known_tools),
                unknown_tool_sent_back(&call.function.name),
                "The name is not in the tool list that was sent with this turn, so the harness refused the call and said so.",
                Some(call.function.name.clone()),
            ));
            continue;
        }
        if let Some(problem) =
            argument_problem(&call.function.name, &call.function.arguments, input.tools)
        {
            let raw = call
                .raw
                .clone()
                .unwrap_or_else(|| call.function.arguments.to_string());
            out.push(record(
                FailureKind::BadArguments,
                raw,
                None,
                expected_schema(&call.function.name, input.tools),
                bad_arguments_sent_back(&call.function.name, &problem),
                "The JSON parsed, but it does not match the schema. The harness sent that problem back instead of guessing.",
                Some(call.function.name.clone()),
            ));
        }
    }
    if input.stats.done_reason.as_deref() == Some("length") {
        out.push(record(
            FailureKind::Truncation,
            input.answer.to_string(),
            None,
            "The server stops with done_reason \"stop\" when the model finishes, and \"length\" when the reply hits the length limit.".into(),
            "The harness did not send a repair. The reply stopped because it hit the length limit, so the answer is incomplete.".into(),
            "Ollama set done_reason to length. The model was cut off before it finished, which is different from a tool-call repair.",
            None,
        ));
    }
    if is_repetition(input.answer) {
        out.push(record(
            FailureKind::Repetition,
            input.answer.to_string(),
            None,
            "A reply should move forward. The same phrase three times in a row, or the same line four times, is a loop.".into(),
            "The harness did not send a repair for this. The loop is named here so you can see it.".into(),
            "The reply repeats itself. Small local models do this when they lose the thread.",
            None,
        ));
    }
    if let Some(detail) = ignored_instruction(input.system, input.answer, !input.calls.is_empty()) {
        out.push(record(
            FailureKind::IgnoredInstructions,
            input.answer.to_string(),
            None,
            detail.clone(),
            "The harness did not send a repair for this. It is named here because the reply missed a checkable instruction.".into(),
            "Where the instruction is checkable — an exact phrase, or a ban on tools — the reply does not follow it.",
            None,
        ));
    }
    out
}

fn record(
    kind: FailureKind,
    raw: String,
    bad_at: Option<usize>,
    expected: String,
    sent_back: String,
    why: &str,
    tool: Option<String>,
) -> FailureRecord {
    FailureRecord {
        label: kind.label().to_string(),
        kind,
        raw,
        bad_at,
        expected,
        sent_back,
        recovered: None,
        why: why.to_string(),
        tool,
        confirmed: false,
    }
}

pub fn invalid_json_sent_back(err: &str) -> String {
    format!(
        "Error: could not parse this tool call ({err}). Call it again with one JSON object, \
         shaped like {{\"name\": \"tool_name\", \"arguments\": {{...}}}}."
    )
}

pub fn unknown_tool_sent_back(name: &str) -> String {
    format!("Error: there is no tool named `{name}`.")
}

pub fn bad_arguments_sent_back(name: &str, problem: &str) -> String {
    format!(
        "Error: the arguments for `{name}` do not match the schema ({problem}). \
         Call it again with arguments that match the schema."
    )
}

/// Char index of the first character serde rejected, when `raw` is not JSON.
pub fn first_bad_json_char(raw: &str) -> Option<usize> {
    let err = serde_json::from_str::<Value>(raw).err()?;
    let line_no = err.line();
    let col = err.column().saturating_sub(1);
    let mut index = 0usize;
    for (i, line) in raw.split('\n').enumerate() {
        if i + 1 == line_no {
            let count = line.chars().count();
            if count == 0 {
                return Some(index);
            }
            return Some(index + col.min(count - 1));
        }
        index += line.chars().count() + 1;
    }
    let count = raw.chars().count();
    (count > 0).then_some(count - 1)
}

/// A line repeated four times, a short block repeated back to back, or the
/// reply duplicated end to end.
pub fn is_repetition(text: &str) -> bool {
    let text = text.trim();
    let chars: Vec<char> = text.chars().take(4_000).collect();
    if chars.len() < 36 {
        return false;
    }
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| line.chars().count() >= 8)
        .collect();
    if lines.len() >= 4 {
        let mut run = 1u32;
        for pair in lines.windows(2) {
            if pair[0] == pair[1] {
                run += 1;
                if run >= 4 {
                    return true;
                }
            } else {
                run = 1;
            }
        }
    }
    if chars.len().is_multiple_of(2) {
        let half = chars.len() / 2;
        if chars[..half] == chars[half..] {
            return true;
        }
    }
    repeated_block(&chars)
}

/// True when some phrase of 4 to 80 characters repeats at least three times
/// back to back and the copies cover 36 characters or more.
fn repeated_block(chars: &[char]) -> bool {
    let n = chars.len();
    let max_period = (n / 3).min(80);
    for period in 4..=max_period {
        let phases = period.min(8);
        for phase in 0..phases {
            if phase + period * 3 > n {
                break;
            }
            let block = &chars[phase..phase + period];
            if block.iter().all(|ch| ch.is_whitespace()) {
                continue;
            }
            let mut count = 1usize;
            let mut at = phase + period;
            while at + period <= n && &chars[at..at + period] == block {
                count += 1;
                at += period;
            }
            if count >= 3 && count * period >= 36 {
                return true;
            }
        }
    }
    false
}

/// Exact-phrase instructions and explicit bans on tools. Anything subtler is
/// left unnamed rather than guessed.
pub fn ignored_instruction(system: &str, reply: &str, called_tool: bool) -> Option<String> {
    let lower = system.to_lowercase();
    let forbids_tools = [
        "do not use tools",
        "don't use tools",
        "do not call a tool",
        "do not call any tool",
        "without calling a tool",
        "without using tools",
        "no tool calls",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase));
    if called_tool && forbids_tools {
        return Some("The instructions said not to call a tool, and the model called one.".into());
    }
    let phrase = exact_phrase(system)?;
    if phrase.is_empty() || reply.contains(phrase) {
        return None;
    }
    Some(format!(
        "The instructions asked for the exact text \"{phrase}\", and the reply does not contain it."
    ))
}

fn exact_phrase(system: &str) -> Option<&str> {
    let lower = system.to_lowercase();
    let keys = [
        "reply with exactly",
        "respond with exactly",
        "say exactly",
        "answer with exactly",
    ];
    let start = keys
        .iter()
        .find_map(|key| lower.find(key).map(|index| index + key.len()))?;
    let rest = system.get(start..)?.trim_start();
    let mut chars = rest.chars();
    let open = chars.next()?;
    let close = match open {
        '"' | '\'' => open,
        '“' => '”',
        _ => return None,
    };
    let body = chars.as_str();
    let end = body.find(close)?;
    let phrase = body[..end].trim();
    if phrase.is_empty() {
        None
    } else {
        Some(phrase)
    }
}

pub fn argument_problem(name: &str, args: &Value, tools: Option<&[Value]>) -> Option<String> {
    let schema = schema_for(name, tools)?;
    let object = args.as_object();
    if let Some(required) = schema.get("required").and_then(Value::as_array) {
        for key in required {
            let Some(key) = key.as_str() else { continue };
            let missing = object
                .map(|obj| obj.get(key).is_none_or(Value::is_null))
                .unwrap_or(true);
            if missing {
                return Some(format!("missing `{key}`"));
            }
        }
    }
    let properties = schema.get("properties").and_then(Value::as_object)?;
    let Some(object) = object else {
        return Some("arguments should be an object".into());
    };
    for (key, value) in object {
        let Some(expected) = properties
            .get(key)
            .and_then(|prop| prop.get("type"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        let ok = match expected {
            "string" => value.is_string(),
            "number" | "integer" => value.is_number(),
            "boolean" => value.is_boolean(),
            "array" => value.is_array(),
            "object" => value.is_object(),
            _ => true,
        };
        if !ok {
            return Some(format!("`{key}` should be a {expected}"));
        }
    }
    None
}

fn schema_for<'a>(name: &str, tools: Option<&'a [Value]>) -> Option<&'a Value> {
    tools?.iter().find_map(|tool| {
        let function = tool.get("function")?;
        (function.get("name").and_then(Value::as_str) == Some(name))
            .then(|| function.get("parameters"))
            .flatten()
    })
}

fn expected_schema(name: &str, tools: Option<&[Value]>) -> String {
    match schema_for(name, tools) {
        Some(schema) => {
            let pretty =
                serde_json::to_string_pretty(schema).unwrap_or_else(|_| schema.to_string());
            format!("The tool `{name}` expects arguments that match this schema:\n{pretty}")
        }
        None => format!(
            "The tool `{name}` was called with arguments that do not match the schema sent on this turn."
        ),
    }
}

fn offered_tools(names: &[String]) -> String {
    if names.is_empty() {
        return "This turn did not offer any tools.".into();
    }
    format!("This turn offered: {}.", names.join(", "))
}

fn raw_from_error(err: &str) -> Option<String> {
    err.split("raw:").nth(1).map(|rest| rest.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ollama::ToolCall;
    use serde_json::json;

    fn stats_with(reason: Option<&str>) -> TurnStats {
        TurnStats {
            done_reason: reason.map(str::to_string),
            ..TurnStats::default()
        }
    }

    fn input<'a>(
        answer: &'a str,
        calls: &'a [ToolCall],
        known: &'a [String],
        tools: Option<&'a [Value]>,
        stats: &'a TurnStats,
        system: &'a str,
    ) -> ClassifyInput<'a> {
        ClassifyInput {
            answer,
            calls,
            known_tools: known,
            tools,
            stats,
            system,
        }
    }

    #[test]
    fn names_invalid_json_and_marks_the_first_bad_character() {
        let mut call = ToolCall::ok("read_file", json!("{nope"));
        call.normalize();
        let stats = stats_with(None);
        let found = classify(&input("", &[call], &[], None, &stats, ""));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, FailureKind::InvalidJson);
        assert_eq!(found[0].raw, "{nope");
        assert!(found[0].bad_at.is_some());
        assert!(found[0].sent_back.contains("could not parse"));
        assert!(found[0].why.contains("did not run"));
    }

    #[test]
    fn names_an_unknown_tool_and_bad_arguments() {
        let tools = vec![json!({
            "type": "function",
            "function": {
                "name": "read_file",
                "parameters": {
                    "type": "object",
                    "required": ["path"],
                    "properties": { "path": { "type": "string" } }
                }
            }
        })];
        let known = vec!["read_file".into()];
        let unknown = ToolCall::ok("nope", json!({}));
        let bad = ToolCall::ok("read_file", json!({}));
        let stats = stats_with(None);
        let found = classify(&input(
            "",
            &[unknown, bad],
            &known,
            Some(&tools),
            &stats,
            "",
        ));
        assert_eq!(found[0].kind, FailureKind::UnknownTool);
        assert!(found[0].expected.contains("read_file"));
        assert_eq!(found[1].kind, FailureKind::BadArguments);
        assert!(found[1].sent_back.contains("missing `path`"));
        assert!(found[1].expected.contains("\"path\""));
    }

    #[test]
    fn names_truncation_repetition_and_ignored_instructions() {
        let looped = "The capital is Paris. ".repeat(6);
        let stats = stats_with(Some("length"));
        let system = "Reply with exactly \"teal\" and do not use tools.";
        let call = ToolCall::ok("read_file", json!({"path": "a.txt"}));
        let known = vec!["read_file".into()];
        let found = classify(&input(&looped, &[call], &known, None, &stats, system));
        let kinds: Vec<_> = found.iter().map(|f| f.kind).collect();
        assert!(kinds.contains(&FailureKind::Truncation), "{kinds:?}");
        assert!(kinds.contains(&FailureKind::Repetition), "{kinds:?}");
        assert!(
            kinds.contains(&FailureKind::IgnoredInstructions),
            "{kinds:?}"
        );
        let ignored = found
            .iter()
            .find(|f| f.kind == FailureKind::IgnoredInstructions)
            .unwrap();
        assert!(ignored.expected.contains("teal") || ignored.expected.contains("tool"));
    }

    #[test]
    fn a_normal_reply_is_not_a_failure() {
        let stats = stats_with(Some("stop"));
        let found = classify(&input(
            "17 × 23 is 391.",
            &[],
            &[],
            None,
            &stats,
            "You are careful.",
        ));
        assert!(found.is_empty());
    }

    #[test]
    fn repetition_ignores_a_short_answer() {
        assert!(!is_repetition("hello hello"));
        assert!(is_repetition(&"abc def ghi. ".repeat(8)));
    }
}
