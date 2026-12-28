//! Export a chat as Markdown, to share a run or keep it next to the code.
//!
//! The transcript keeps what a reader needs to follow the run: each message,
//! which model wrote it (and the fast or heavy route), and every tool call
//! with its arguments and result, folded in `<details>` so the conversation
//! stays readable on GitHub. Images become a one-line note; the export stays
//! a text file.

use std::collections::HashMap;

use serde::Deserialize;

use crate::db::{Conversation, Message};

/// Tool results longer than this are cut, with a note saying how much.
pub const DEFAULT_MAX_RESULT_CHARS: usize = 4_000;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptOptions {
    /// Include tool calls and results. Off keeps only what was said.
    #[serde(default = "yes")]
    pub include_tools: bool,
    /// Longest tool result kept, in characters. 0 keeps them whole.
    #[serde(default = "default_max")]
    pub max_result_chars: usize,
}

fn yes() -> bool {
    true
}

fn default_max() -> usize {
    DEFAULT_MAX_RESULT_CHARS
}

impl Default for TranscriptOptions {
    fn default() -> Self {
        Self {
            include_tools: true,
            max_result_chars: DEFAULT_MAX_RESULT_CHARS,
        }
    }
}

/// The model's name without the backend, as the chat shows it.
fn short_model(key: &str) -> &str {
    key.split_once("::").map(|(_, name)| name).unwrap_or(key)
}

/// A code fence longer than any run of backticks in `text`.
fn fence(text: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in text.chars() {
        if c == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    "`".repeat((longest + 1).max(3))
}

fn block(lang: &str, text: &str) -> String {
    let f = fence(text);
    format!("{f}{lang}\n{}\n{f}\n", text.trim_end_matches('\n'))
}

fn cut(text: &str, max: usize) -> String {
    let total = text.chars().count();
    if max == 0 || total <= max {
        return text.to_string();
    }
    let kept: String = text.chars().take(max).collect();
    format!("{kept}\n… [{} more characters not exported]", total - max)
}

/// Escapes text for an HTML `<summary>` line.
fn summary_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A safe file name for the export, from the chat's title.
pub fn file_name(title: &str) -> String {
    let mut name: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    name = name.chars().take(80).collect::<String>().trim().to_string();
    if name.is_empty() {
        name = "Chat".into();
    }
    format!("{name}.md")
}

pub fn render(
    conv: &Conversation,
    messages: &[Message],
    profile: Option<&str>,
    exported_at: &str,
    opts: &TranscriptOptions,
) -> String {
    let mut out = format!("# {}\n\n", conv.title.trim());
    if let Some(model) = &conv.model {
        out.push_str(&format!("- Model: `{model}`\n"));
    }
    if let Some(ws) = &conv.workspace {
        out.push_str(&format!("- Workspace: `{ws}`\n"));
    }
    if let Some(name) = profile {
        out.push_str(&format!("- Profile: {name}\n"));
    }
    out.push_str(&format!("- Started: {}\n", conv.created_at));
    out.push_str(&format!("- Exported from Outrein: {exported_at}\n"));
    if !opts.include_tools {
        out.push_str("- Tool calls are left out of this export.\n");
    }
    out.push_str("\n---\n");

    let results: HashMap<&str, &Message> = messages
        .iter()
        .filter(|m| m.role == "tool")
        .filter_map(|m| m.tool_call_id.as_deref().map(|id| (id, m)))
        .collect();
    let mut last_speaker: Option<String> = None;

    for message in messages {
        match message.role.as_str() {
            "user" => {
                out.push_str("\n## You\n\n");
                last_speaker = None;
                if !message.content.trim().is_empty() {
                    out.push_str(message.content.trim_end());
                    out.push('\n');
                }
                if let Some(images) = message.images.as_ref().filter(|i| !i.is_empty()) {
                    let list = images
                        .iter()
                        .map(|i| crate::vision::describe(i))
                        .collect::<Vec<_>>()
                        .join("; ");
                    out.push_str(&format!(
                        "\n_{} image(s) attached: {list}. Images are not included in the export._\n",
                        images.len()
                    ));
                }
                if let Some(files) = message.attachments.as_ref().filter(|f| !f.is_empty()) {
                    let list = files
                        .iter()
                        .map(|f| format!("`{}`", f.name.replace('`', "'")))
                        .collect::<Vec<_>>()
                        .join(", ");
                    out.push_str(&format!(
                        "\n_Attached: {list}. File contents are not included in the export._\n"
                    ));
                }
            }
            "assistant" => {
                let calls = message.tool_calls.as_deref().unwrap_or_default();
                let has_text = !message.content.trim().is_empty();
                if !has_text && (calls.is_empty() || !opts.include_tools) {
                    continue;
                }
                let mut speaker = message
                    .model
                    .as_deref()
                    .map(short_model)
                    .unwrap_or("Assistant")
                    .to_string();
                if let Some(route) = &message.route {
                    speaker.push_str(&format!(" · {route} route"));
                }
                if last_speaker.as_deref() != Some(speaker.as_str()) {
                    out.push_str(&format!("\n## {speaker}\n"));
                    last_speaker = Some(speaker);
                }
                if has_text {
                    out.push('\n');
                    out.push_str(message.content.trim_end());
                    out.push('\n');
                }
                if !opts.include_tools {
                    continue;
                }
                for call in calls {
                    let result = results.get(call.id.as_str());
                    let status = match result.and_then(|r| r.tool_ok) {
                        Some(true) => "ok",
                        Some(false) => "failed",
                        None if result.is_some() => "done",
                        None => "no result",
                    };
                    let note = call
                        .note
                        .as_deref()
                        .map(|n| format!(" · {n}"))
                        .unwrap_or_default();
                    out.push_str(&format!(
                        "\n<details>\n<summary>Tool: {} · {status}{}</summary>\n\n",
                        summary_text(&call.name),
                        summary_text(&note)
                    ));
                    let args = serde_json::to_string_pretty(&call.arguments)
                        .unwrap_or_else(|_| call.arguments.to_string());
                    out.push_str(&block("json", &args));
                    if let Some(diff) = &call.diff {
                        out.push('\n');
                        out.push_str(&block("diff", diff));
                    }
                    if let Some(result) = result {
                        out.push_str("\nResult:\n\n");
                        out.push_str(&block("", &cut(&result.content, opts.max_result_chars)));
                    }
                    out.push_str("\n</details>\n");
                }
            }
            // Tool results are shown under their call. A result with no
            // matching call (older chats) is shown on its own.
            "tool" => {
                let matched = message.tool_call_id.as_deref().is_some_and(|id| {
                    messages.iter().any(|m| {
                        m.tool_calls
                            .as_deref()
                            .unwrap_or_default()
                            .iter()
                            .any(|c| c.id == id)
                    })
                });
                if matched || !opts.include_tools {
                    continue;
                }
                let name = message.tool_name.as_deref().unwrap_or("tool");
                out.push_str(&format!(
                    "\n<details>\n<summary>Tool result: {}</summary>\n\n",
                    summary_text(name)
                ));
                out.push_str(&block("", &cut(&message.content, opts.max_result_chars)));
                out.push_str("\n</details>\n");
            }
            _ => {
                if message.content.trim().is_empty() {
                    continue;
                }
                out.push_str(&format!(
                    "\n> **{}:** {}\n",
                    message.role,
                    message.content.trim()
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::StoredToolCall;
    use serde_json::json;

    fn conv() -> Conversation {
        Conversation {
            auto_model: false,
            id: "c".into(),
            title: "Fix the parser".into(),
            pinned_at: None,
            archived_at: None,
            model: Some("ollama::qwen3:8b".into()),
            workspace: Some("/tmp/app".into()),
            profile_id: None,
            compare_group: None,
            review_edits: None,
            plan_first: None,
            project_id: None,
            import_source: None,
            meeting: false,
            created_at: "2026-12-12T10:00:00Z".into(),
            updated_at: "2026-12-12T10:05:00Z".into(),
        }
    }

    fn msg(id: &str, role: &str, content: &str) -> Message {
        Message {
            attachments: None,
            speaker: None,
            id: id.into(),
            conversation_id: "c".into(),
            role: role.into(),
            content: content.into(),
            model: None,
            created_at: "2026-12-12T10:00:00Z".into(),
            tool_calls: None,
            tool_call_id: None,
            tool_name: None,
            tool_ok: None,
            route: None,
            tokens: None,
            images: None,
        }
    }

    fn chat() -> Vec<Message> {
        let mut user = msg("1", "user", "Why does it fail?");
        user.images = Some(vec![
            "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==".into(),
        ]);
        let mut call = msg("2", "assistant", "Let me look.");
        call.model = Some("ollama::qwen3:8b".into());
        call.route = Some("fast".into());
        call.tool_calls = Some(vec![StoredToolCall {
            id: "t1".into(),
            name: "read_file".into(),
            arguments: json!({"path": "src/parse.rs"}),
            parse_error: None,
            diff: None,
            note: None,
        }]);
        let mut result = msg("3", "tool", "fn parse() {\n```\n}\n");
        result.tool_call_id = Some("t1".into());
        result.tool_name = Some("read_file".into());
        result.tool_ok = Some(true);
        let mut answer = msg("4", "assistant", "The loop exits early.");
        answer.model = Some("ollama::qwen3:8b".into());
        vec![user, call, result, answer]
    }

    #[test]
    fn renders_messages_tools_and_metadata() {
        let md = render(
            &conv(),
            &chat(),
            Some("Coder"),
            "2026-12-12T11:00:00Z",
            &TranscriptOptions::default(),
        );
        assert!(md.starts_with("# Fix the parser\n"));
        assert!(md.contains("- Model: `ollama::qwen3:8b`"));
        assert!(md.contains("- Profile: Coder"));
        assert!(md.contains("## You\n\nWhy does it fail?"));
        assert!(md.contains("1 image(s) attached: PNG, 1 KB"));
        assert!(md.contains("## qwen3:8b · fast route"));
        assert!(md.contains("<summary>Tool: read_file · ok</summary>"));
        assert!(md.contains("\"path\": \"src/parse.rs\""));
        // The result holds a ``` fence, so the export uses a longer one.
        assert!(md.contains("````\nfn parse() {\n```\n}\n````"), "{md}");
        assert!(md.contains("## qwen3:8b\n\nThe loop exits early."));
        assert!(!md.contains("iVBORw0KGgo"));
    }

    #[test]
    fn can_leave_tools_out_and_cut_long_results() {
        let md = render(
            &conv(),
            &chat(),
            None,
            "now",
            &TranscriptOptions {
                include_tools: false,
                max_result_chars: 0,
            },
        );
        assert!(!md.contains("<details>"));
        assert!(md.contains("Let me look."));
        assert!(md.contains("Tool calls are left out"));
        assert_eq!(cut("abcdef", 3), "abc\n… [3 more characters not exported]");
        assert_eq!(cut("abc", 0), "abc");
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name("Fix: the/parser?"), "Fix the parser.md");
        assert_eq!(file_name("///"), "Chat.md");
    }
}
