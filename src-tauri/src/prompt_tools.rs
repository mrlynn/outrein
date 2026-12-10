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
        if let Some(call) = parse_call(body) {
            calls.push(call);
        }
        rest = next;
    }
    text.push_str(rest);
    (text.trim().to_string(), calls)
}

fn parse_call(body: &str) -> Option<ToolCall> {
    let body = body
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let v: Value = serde_json::from_str(body).ok()?;
    let name = v.get("name")?.as_str()?.to_string();
    let arguments = match v.get("arguments").or_else(|| v.get("parameters")) {
        // Some models send arguments as a JSON string.
        Some(Value::String(s)) => {
            serde_json::from_str(s).unwrap_or(Value::Object(Default::default()))
        }
        Some(a) => a.clone(),
        None => Value::Object(Default::default()),
    };
    Some(ToolCall {
        id: None,
        function: ToolCallFunction { name, arguments },
    })
}

/// How much of the streamed reply can be shown without leaking the start of a
/// `<tool_call>` block (including a partial tag at the very end).
pub fn visible_len(reply: &str) -> usize {
    if let Some(i) = reply.find(OPEN) {
        return i;
    }
    for k in (1..OPEN.len()).rev() {
        if reply.ends_with(&OPEN[..k]) {
            return reply.len() - k;
        }
    }
    reply.len()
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
            _ => ChatMessage::text(&m.role, m.content),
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
    fn ignores_garbage_and_handles_unclosed() {
        let (_, calls) = parse("<tool_call>not json</tool_call>");
        assert!(calls.is_empty());
        let (text, calls) = parse("x <tool_call>{\"name\":\"list_dir\",\"arguments\":{}}");
        assert_eq!(text, "x");
        assert_eq!(calls.len(), 1);
        let (text, calls) = parse("plain answer");
        assert_eq!((text.as_str(), calls.len()), ("plain answer", 0));
    }

    #[test]
    fn hides_partial_tags_while_streaming() {
        assert_eq!(visible_len("hello <tool"), 6);
        assert_eq!(visible_len("hello <tool_call>{"), 6);
        assert_eq!(visible_len("a < b"), 5);
        assert_eq!(visible_len("ends with <"), 10);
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
