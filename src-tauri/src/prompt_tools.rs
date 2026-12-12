//! Tool calling for models without native support: describe the tools in the
//! system prompt, ask for `<tool_call>{json}</tool_call>` blocks, and parse them
//! out of the reply. The tag format matches what Qwen/Hermes-style models are
//! trained on, so many models follow it without extra coaxing.

use serde_json::Value;

use crate::ollama::{ChatMessage, ToolCall, ToolCallFunction};

const OPEN: &str = "<tool_call>";
const CLOSE: &str = "</tool_call>";

/// Extra system-prompt text listing the tools and the calling convention.
pub fn instructions(tool_defs: &[Value]) -> String {
    let mut out = String::from(
        "\n\n# Tools\n\nYou can call these tools. Each is given as a JSON function definition:\n\n",
    );
    for def in tool_defs {
        out.push_str(&def["function"].to_string());
        out.push('\n');
    }
    out.push_str(
        "\nTo call a tool, reply with one or more blocks in exactly this form and nothing after them:\n\
         <tool_call>{\"name\": \"tool_name\", \"arguments\": {\"arg\": \"value\"}}</tool_call>\n\
         You will get each result back in a <tool_result> block. \
         When you don't need a tool, answer normally without any <tool_call> block.",
    );
    out
}

/// Splits a reply into the visible text and any tool calls it contains.
pub fn parse(reply: &str) -> (String, Vec<ToolCall>) {
    let mut text = String::new();
    let mut calls = Vec::new();
    let mut rest = reply;
    while let Some(start) = rest.find(OPEN) {
        text.push_str(&rest[..start]);
        let after = &rest[start + OPEN.len()..];
        let (body, next) = match after.find(CLOSE) {
            Some(end) => (&after[..end], &after[end + CLOSE.len()..]),
            // Unclosed block at the end of the reply: take what's there.
            None => (after, ""),
        };
        match parse_call(body) {
            Ok(call) => calls.push(call),
            Err(e) => calls.push(invalid_call(body, e)),
        }
        rest = next;
    }
    text.push_str(rest);
    (text.trim().to_string(), calls)
}

fn invalid_call(body: &str, error: String) -> ToolCall {
    let raw = body.trim();
    let shown: String = raw.chars().take(180).collect();
    ToolCall {
        id: None,
        function: ToolCallFunction {
            name: "_invalid".into(),
            arguments: Value::Object(Default::default()),
        },
        parse_error: Some(format!("{error}; raw: {shown}")),
        raw: Some(raw.to_string()),
    }
}

fn parse_call(body: &str) -> Result<ToolCall, String> {
    let body = body
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    if body.is_empty() {
        return Err("empty tool call".into());
    }
    let v: Value = serde_json::from_str(body).map_err(|e| format!("invalid JSON: {e}"))?;
    let name = v
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "tool call JSON needs a string \"name\"".to_string())?
        .to_string();
    let arguments = match v.get("arguments").or_else(|| v.get("parameters")) {
        // Some models send arguments as a JSON string.
        Some(Value::String(s)) => {
            serde_json::from_str(s).map_err(|e| format!("invalid JSON arguments: {e}"))?
        }
        Some(a) => a.clone(),
        None => Value::Object(Default::default()),
    };
    Ok(ToolCall {
        id: None,
        function: ToolCallFunction { name, arguments },
        parse_error: None,
        raw: Some(body.to_string()),
    })
}

/// Rewrites history for a model without tool roles: calls become `<tool_call>`
/// text on the assistant turn, and results become user turns.
pub fn to_plain_history(messages: Vec<ChatMessage>) -> Vec<ChatMessage> {
    messages
        .into_iter()
        .map(|m| match m.role.as_str() {
            "assistant" if m.tool_calls.is_some() => {
                let mut content = m.content.clone();
                for c in m.tool_calls.iter().flatten() {
                    if !content.is_empty() {
                        content.push('\n');
                    }
                    content.push_str(&format!(
                        "{OPEN}{}{CLOSE}",
                        serde_json::json!({"name": c.function.name, "arguments": c.function.arguments})
                    ));
                }
                ChatMessage::text("assistant", content)
            }
            "tool" => ChatMessage::text(
                "user",
                format!(
                    "<tool_result name=\"{}\">\n{}\n</tool_result>",
                    m.tool_name.unwrap_or_default(),
                    m.content
                ),
            ),
            _ => ChatMessage {
                images: m.images,
                ..ChatMessage::text(&m.role, m.content)
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_calls_and_keeps_text() {
        let (text, calls) = parse(
            "I'll check.\n<tool_call>{\"name\": \"read_file\", \"arguments\": {\"path\": \"a\"}}</tool_call>\n\
             <tool_call>\n```json\n{\"name\": \"list_dir\", \"parameters\": \"{\\\"path\\\": \\\".\\\"}\"}\n```\n</tool_call>",
        );
        assert_eq!(text, "I'll check.");
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].function.arguments["path"], "a");
        assert_eq!(calls[1].function.name, "list_dir");
        assert_eq!(calls[1].function.arguments["path"], ".");
    }

    #[test]
    fn broken_json_is_a_call_with_a_parse_error() {
        let (text, calls) = parse("Trying. <tool_call>not json</tool_call>");
        assert_eq!(text, "Trying.");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].function.name, "_invalid");
        assert!(
            calls[0]
                .parse_error
                .as_ref()
                .unwrap()
                .contains("invalid JSON")
        );
        let (_, calls) = parse("<tool_call>{\"arguments\": {}}</tool_call>");
        assert!(calls[0].parse_error.as_ref().unwrap().contains("name"));
    }

    #[test]
    fn ignores_nothing_and_handles_unclosed() {
        let (text, calls) = parse("x <tool_call>{\"name\":\"list_dir\",\"arguments\":{}}");
        assert_eq!(text, "x");
        assert_eq!(calls.len(), 1);
        assert!(calls[0].parse_error.is_none());
        let (text, calls) = parse("plain answer");
        assert_eq!((text.as_str(), calls.len()), ("plain answer", 0));
    }

    #[test]
    fn hides_partial_tags_while_streaming() {
        let shown = |s: &str| crate::think::stream_view(s, true).visible;
        assert_eq!(shown("hello <tool"), "hello ");
        assert_eq!(shown("hello <tool_call>{"), "hello ");
        assert_eq!(shown("a < b"), "a < b");
        assert_eq!(shown("ends with <"), "ends with ");
    }

    #[test]
    fn rewrites_history() {
        let msgs = vec![
            ChatMessage {
                role: "assistant".into(),
                tool_calls: Some(vec![ToolCall {
                    id: None,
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
                tool_name: Some("list_dir".into()),
                ..ChatMessage::text("tool", "a.txt")
            },
        ];
        let out = to_plain_history(msgs);
        assert!(
            out[0].content.contains(
                "<tool_call>{\"arguments\":{\"path\":\".\"},\"name\":\"list_dir\"}</tool_call>"
            ) || out[0].content.contains("\"name\":\"list_dir\"")
        );
        assert!(out[0].tool_calls.is_none());
        assert_eq!(out[1].role, "user");
        assert!(out[1].content.contains("<tool_result name=\"list_dir\">"));
    }

    #[test]
    fn instructions_list_tools() {
        let s = instructions(&[json!({"type": "function", "function": {"name": "read_file"}})]);
        assert!(s.contains("read_file") && s.contains("<tool_call>"));
    }
}
