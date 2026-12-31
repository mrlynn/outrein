use super::*;
use crate::ollama::{ToolCall, ToolCallFunction};
use serde_json::json;

#[test]
fn context_fitting_preserves_native_call_result_pairs() {
    let call = ToolCall {
        id: Some("read-1".into()),
        function: ToolCallFunction {
            name: "read_file".into(),
            arguments: json!({"path": "src/main.rs"}),
        },
        parse_error: None,
        raw: None,
    };
    let mut assistant = ChatMessage::text("assistant", "Reading the file. ".repeat(500));
    assistant.tool_calls = Some(vec![call]);
    let mut result = ChatMessage::text("tool", "file contents");
    result.tool_call_id = Some("read-1".into());
    result.tool_name = Some("read_file".into());
    let mut messages = vec![
        ChatMessage::text("user", "Inspect the file"),
        assistant,
        result,
        ChatMessage::text("assistant", "Read it."),
        ChatMessage::text("user", "Continue"),
    ];
    let used = fit_messages(&mut messages, 250);
    assert!(used <= 250);
    assert_eq!(used, estimate_messages(&messages));
    let calls = messages[1].tool_calls.as_ref().expect("retain tool calls");
    assert_eq!(calls[0].id, messages[2].tool_call_id);
    assert_eq!(calls[0].function.arguments, json!({"path": "src/main.rs"}));
}

#[test]
fn context_fitting_keeps_prompt_result_delimiters() {
    let mut messages = vec![
        ChatMessage::text("user", "Read the file"),
        ChatMessage::text(
            "user",
            format!(
                "<tool_result name=\"read_file\">\n{}\n</tool_result>",
                "界".repeat(8000)
            ),
        ),
    ];
    let used = fit_messages(&mut messages, 200);
    assert!(used <= 200);
    assert_eq!(used, estimate_messages(&messages));
    assert!(
        messages[1]
            .content
            .starts_with("<tool_result name=\"read_file\">\n")
    );
    assert!(messages[1].content.ends_with("\n</tool_result>"));
    assert!(messages[1].content.contains("truncated"));
}

#[test]
fn context_fitting_does_not_expand_small_tool_results() {
    let mut messages = vec![
        ChatMessage::text("system", "Instructions ".repeat(100)),
        ChatMessage::text("user", "Continue"),
        ChatMessage::text("tool", "ok"),
        ChatMessage::text("tool", "done"),
    ];
    let before = estimate_messages(&messages);
    let used = fit_messages(&mut messages, 100);
    assert_eq!(messages[2].content, "ok");
    assert_eq!(used, before);
    assert_eq!(used, estimate_messages(&messages));
}

#[test]
fn incremental_counts_match_full_counts_across_fitting_stages() {
    let mut old_image = ChatMessage::text("user", "Previous request ".repeat(100));
    old_image.images = Some(vec!["old-image".into()]);
    let mut latest = ChatMessage::text("user", "Keep this request and image");
    latest.images = Some(vec!["latest-image".into()]);
    let original = vec![
        ChatMessage::text("system", "System instructions"),
        old_image,
        ChatMessage::text("assistant", "Earlier explanation ".repeat(100)),
        ChatMessage::text("tool", "界".repeat(4000)),
        ChatMessage::text("assistant", "Reading more"),
        ChatMessage::text("tool", "é".repeat(8000)),
        latest,
    ];
    let before = estimate_messages(&original);
    for budget in [0, 100, 1000, 2000, 4000, before, before + 1] {
        let mut messages = original.clone();
        let used = fit_messages(&mut messages, budget);
        assert_eq!(used, estimate_messages(&messages), "budget {budget}");
        assert!(used <= before);
        assert_eq!(messages[0].content, original[0].content);
        assert_eq!(messages[6].content, original[6].content);
        assert_eq!(messages[6].images, original[6].images);
        if budget == 1000 {
            assert!(messages[1].images.is_none());
        }
    }
}

#[test]
fn tight_budgets_do_not_strip_prompt_result_wrappers_in_later_passes() {
    let mut messages = vec![
        ChatMessage::text("system", "Required instructions ".repeat(100)),
        ChatMessage::text("user", "Continue"),
        ChatMessage::text(
            "user",
            format!(
                "<tool_result name=\"read_file\">\n{}\n</tool_result>",
                "x".repeat(4000)
            ),
        ),
        ChatMessage::text("user", "<tool_result name=\"grep\">\nDone\n</tool_result>"),
    ];
    let used = fit_messages(&mut messages, 100);
    assert_eq!(used, estimate_messages(&messages));
    for result in &messages[2..] {
        assert!(result.content.starts_with("<tool_result"));
        assert!(result.content.ends_with("</tool_result>"));
    }
}

#[test]
fn large_arguments_of_older_calls_are_shortened_and_stay_paired() {
    let write = |id: &str, said: &str| {
        let mut m = ChatMessage::text("assistant", said);
        m.tool_calls = Some(vec![ToolCall {
            id: Some(id.into()),
            function: ToolCallFunction {
                name: "write_file".into(),
                arguments: json!({
                    "path": "src/a.rs",
                    "content": "let x = 1;\n".repeat(4000),
                    "edits": [{"new": "\u{754c}".repeat(4000)}],
                }),
            },
            parse_error: None,
            raw: None,
        }]);
        m
    };
    let result = |id: &str| {
        let mut m = ChatMessage::text("tool", "Wrote src/a.rs");
        m.tool_call_id = Some(id.into());
        m
    };
    // Models often call a tool without saying anything.
    for said in ["", &"Writing the file. ".repeat(20)] {
        let original = vec![
            ChatMessage::text("system", "Instructions"),
            ChatMessage::text("user", "Write the file twice"),
            write("w1", said),
            result("w1"),
            write("w2", said),
            result("w2"),
        ];
        let newest = message_tokens(&original[4]);
        let budget = newest + 1000;
        let mut messages = original.clone();
        let used = fit_messages(&mut messages, budget);
        assert!(used <= budget, "{used} of {budget}");
        assert_eq!(used, estimate_messages(&messages));

        let call = &messages[2].tool_calls.as_ref().unwrap()[0];
        assert_eq!(call.id, messages[3].tool_call_id);
        let args = &call.function.arguments;
        assert_eq!(args["path"], "src/a.rs");
        assert!(args["content"].as_str().unwrap().contains("44000 bytes"));
        assert!(
            args["edits"][0]["new"]
                .as_str()
                .unwrap()
                .contains("omitted")
        );

        let kept = &messages[4].tool_calls.as_ref().unwrap()[0];
        let whole = &original[4].tool_calls.as_ref().unwrap()[0];
        assert_eq!(kept.function.arguments, whole.function.arguments);
    }
}
