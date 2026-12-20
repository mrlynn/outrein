use super::screen::safe_text;
use crate::db::{Message, StoredToolCall};

pub(super) struct Card {
    pub id: String,
    pub name: String,
    pub details: String,
    pub status: &'static str,
}
fn shorten(text: &str, limit: usize) -> String {
    let text = safe_text(text);
    let mut short: String = text.chars().take(limit).collect();
    if text.chars().count() > limit {
        short.push_str(" …");
    }
    short
}
impl Card {
    pub fn call(call: &StoredToolCall) -> Self {
        Self {
            id: call.id.clone(),
            name: call.name.clone(),
            status: "requested",
            details: format!(
                "{}\nCall: {}\n\nArguments\n{}\n\n{}",
                call.name,
                call.id,
                serde_json::to_string_pretty(&call.arguments).unwrap_or_default(),
                format_args!(
                    "{}\n{}",
                    call.note.as_deref().unwrap_or(""),
                    call.diff.as_deref().unwrap_or("")
                )
            ),
        }
    }
    pub fn summary(call: &StoredToolCall) -> String {
        let target = call
            .arguments
            .get("command")
            .or_else(|| call.arguments.get("path"))
            .and_then(|v| v.as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| call.arguments.to_string());
        format!(
            "\n┌ {} · requested\n│ {}\n└ Ctrl+O for arguments and details\n",
            call.name,
            shorten(&target.replace('\n', " "), 160)
        )
    }
    pub fn result(&mut self, message: &Message) {
        self.status = match message.tool_ok {
            Some(false) => "failed",
            Some(true) => "completed",
            None => "returned",
        };
        self.details.push_str(&format!(
            "\n\nResult · {}\n{}",
            self.status, message.content
        ));
    }
    pub fn result_summary(message: &Message) -> String {
        let status = match message.tool_ok {
            Some(false) => "failed",
            Some(true) => "completed",
            None => "returned",
        };
        let preview = message
            .content
            .lines()
            .take(3)
            .map(|line| format!("│ {}", shorten(line, 160)))
            .collect::<Vec<_>>()
            .join("\n");
        let more = if message.content.lines().count() > 3 || message.content.chars().count() > 480 {
            " · more in Ctrl+O"
        } else {
            ""
        };
        format!(
            "\n┌ {} · {status}\n{preview}\n└ Result{more}\n",
            message.tool_name.as_deref().unwrap_or("Tool")
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_is_compact_but_details_retain_full_result() {
        let call = StoredToolCall {
            id: "a".into(),
            name: "run_shell".into(),
            arguments: serde_json::json!({"command":"cargo test"}),
            parse_error: None,
            diff: None,
            note: None,
        };
        let message = Message {
            content: "one\ntwo\nthree\nfour".into(),
            tool_ok: Some(false),
            ..Default::default()
        };
        let mut card = Card::call(&call);
        card.result(&message);
        assert!(card.details.contains("four"));
        let preview = Card::result_summary(&message);
        assert!(!preview.contains("four"));
        assert!(preview.contains("failed"));
        assert!(preview.contains("Ctrl+O"));
    }
}
