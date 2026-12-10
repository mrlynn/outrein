//! `<think>` blocks from reasoning models (Qwen3, DeepSeek-R1, and others).
//! Streaming hides a partial tag, the folded reasoning is kept for the UI, and
//! history sent back to the model has the blocks removed.

const OPEN: &str = "<think>";
const CLOSE: &str = "</think>";
const TOOL_OPEN: &str = "<tool_call>";
const TOOL_CLOSE: &str = "</tool_call>";

pub struct StreamView {
    /// Answer text that is safe to show. In prompt mode this excludes tool-call blocks.
    pub visible: String,
    pub reasoning: String,
}

/// Splits a growing reply. A tag is only committed once it is complete, so a
/// chunk that ends in `<thi` does not flash into the answer.
pub fn stream_view(reply: &str, hide_tool_calls: bool) -> StreamView {
    let mut visible = String::new();
    let mut reasoning = String::new();
    let mut i = 0;
    let mut in_think = false;
    let mut in_tool = false;
    while i < reply.len() {
        let rest = &reply[i..];
        if in_think {
            if rest.starts_with(CLOSE) {
                i += CLOSE.len();
                in_think = false;
                continue;
            }
            if is_partial_tag(rest, CLOSE) {
                break;
            }
            let ch = rest.chars().next().unwrap();
            reasoning.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if in_tool {
            if rest.starts_with(TOOL_CLOSE) {
                i += TOOL_CLOSE.len();
                in_tool = false;
                continue;
            }
            if is_partial_tag(rest, TOOL_CLOSE) {
                break;
            }
            let ch = rest.chars().next().unwrap();
            i += ch.len_utf8();
            continue;
        }
        if rest.starts_with(OPEN) {
            i += OPEN.len();
            in_think = true;
            continue;
        }
        if hide_tool_calls && rest.starts_with(TOOL_OPEN) {
            i += TOOL_OPEN.len();
            in_tool = true;
            continue;
        }
        if is_partial_tag(rest, OPEN) || (hide_tool_calls && is_partial_tag(rest, TOOL_OPEN)) {
            break;
        }
        let ch = rest.chars().next().unwrap();
        visible.push(ch);
        i += ch.len_utf8();
    }
    StreamView { visible, reasoning }
}

fn is_partial_tag(rest: &str, tag: &str) -> bool {
    !rest.is_empty() && rest.len() < tag.len() && tag.starts_with(rest)
}

/// Answer text with reasoning removed. Used when a turn is sent back to the model.
pub fn strip(content: &str) -> String {
    stream_view(content, false).visible.trim().to_string()
}

/// Stores reasoning in the saved message so the UI can fold it, without the
/// `<tool_call>` blocks (those become tool-call cards).
pub fn wrap(reasoning: &str, answer: &str) -> String {
    let reasoning = reasoning.trim();
    let answer = answer.trim();
    if reasoning.is_empty() {
        return answer.to_string();
    }
    if answer.is_empty() {
        return format!("{OPEN}{reasoning}{CLOSE}");
    }
    format!("{OPEN}{reasoning}{CLOSE}\n{answer}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_closed_blocks_and_keeps_answer() {
        let v = stream_view("Hello <think>secret plan</think> there", false);
        assert_eq!(v.visible, "Hello  there");
        assert_eq!(v.reasoning, "secret plan");
        assert_eq!(
            strip("Hello <think>secret plan</think> there"),
            "Hello  there"
        );
    }

    #[test]
    fn holds_partial_open_tag() {
        let v = stream_view("hello <thi", false);
        assert_eq!(v.visible, "hello ");
        assert!(v.reasoning.is_empty());
        let v = stream_view("hello <think>ab", false);
        assert_eq!(v.visible, "hello ");
        assert_eq!(v.reasoning, "ab");
        let v = stream_view("hello <think>ab</thi", false);
        assert_eq!(v.reasoning, "ab");
        assert_eq!(v.visible, "hello ");
    }

    #[test]
    fn unclosed_think_stays_out_of_the_answer() {
        let v = stream_view("<think>still working", false);
        assert!(v.visible.is_empty());
        assert_eq!(v.reasoning, "still working");
    }

    #[test]
    fn prompt_mode_hides_tool_calls_but_not_their_answer() {
        let raw = "Checking <tool_call>{\"name\":\"read_file\"}</tool_call>";
        let hidden = stream_view(raw, true);
        assert_eq!(hidden.visible, "Checking ");
        let shown = stream_view(raw, false);
        assert!(shown.visible.contains("<tool_call>"));
        let partial = stream_view("Checking <tool_c", true);
        assert_eq!(partial.visible, "Checking ");
    }

    #[test]
    fn tool_call_inside_think_is_reasoning_only() {
        let raw = "<think>maybe <tool_call>{\"name\":\"write_file\"}</tool_call></think>Done";
        let v = stream_view(raw, false);
        assert_eq!(v.visible.trim(), "Done");
        assert!(v.reasoning.contains("write_file"));
        assert!(!strip(raw).contains("write_file"));
    }

    #[test]
    fn wrap_roundtrips_through_strip() {
        let saved = wrap("because", "The file is empty.");
        assert!(saved.starts_with("<think>because</think>"));
        assert_eq!(strip(&saved), "The file is empty.");
        assert_eq!(wrap("", "just text"), "just text");
        assert_eq!(wrap("only", ""), "<think>only</think>");
    }

    #[test]
    fn growing_stream_only_appends() {
        let steps = [
            "Hel",
            "Hello <th",
            "Hello <think>x",
            "Hello <think>xy</think>!",
        ];
        let mut prev_v = String::new();
        let mut prev_r = String::new();
        for step in steps {
            let v = stream_view(step, false);
            assert!(
                v.visible.starts_with(&prev_v),
                "visible shrunk: {prev_v:?} -> {:?}",
                v.visible
            );
            assert!(
                v.reasoning.starts_with(&prev_r),
                "reasoning shrunk: {prev_r:?} -> {:?}",
                v.reasoning
            );
            prev_v = v.visible;
            prev_r = v.reasoning;
        }
        assert_eq!(prev_v, "Hello !");
        assert_eq!(prev_r, "xy");
    }
}
