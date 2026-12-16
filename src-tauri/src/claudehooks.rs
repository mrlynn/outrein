//! Runs hooks written for Claude Code. A plugin's `hooks/hooks.json` uses
//! Claude's event names, stdin shape and output fields; this adapter turns
//! this app's hook input into Claude's and reads Claude's answer back into a
//! `HookReply`, so the hooks in hooks.rs run them like any other hook.
//!
//! | Claude event       | Here          |
//! |--------------------|---------------|
//! | `PreToolUse`       | `preToolUse`  |
//! | `PostToolUse`      | `postToolUse` |
//! | `UserPromptSubmit` | `turnStart`   |
//! | `Stop`             | `turnStop`    |
//!
//! Other events are listed as "won't run here" when a plugin is installed.

use serde_json::{Map, Value, json};

use crate::hooks::{HookEnv, HookEvent, HookReply};
use crate::plugins::claude_tool_name;
use crate::tools::Permission;

fn event_name(event: HookEvent) -> &'static str {
    match event {
        HookEvent::PreToolUse => "PreToolUse",
        HookEvent::PostToolUse => "PostToolUse",
        HookEvent::TurnStart => "UserPromptSubmit",
        HookEvent::TurnStop => "Stop",
    }
}

/// Claude's file tools say `file_path` where this app says `path`.
fn to_claude_args(args: &Value) -> Value {
    let mut args = args.clone();
    if let Some(obj) = args.as_object_mut()
        && !obj.contains_key("file_path")
        && let Some(path) = obj.remove("path")
    {
        obj.insert("file_path".into(), path);
    }
    args
}

fn from_claude_args(args: &Value) -> Value {
    let mut args = args.clone();
    if let Some(obj) = args.as_object_mut()
        && !obj.contains_key("path")
        && let Some(path) = obj.remove("file_path")
    {
        obj.insert("path".into(), path);
    }
    args
}

/// Claude's stdin for one hook, from the input this app builds.
pub fn input(event: HookEvent, env: &HookEnv<'_>, ours: &Value) -> Value {
    let mut m = Map::new();
    m.insert("session_id".into(), json!(env.conversation_id));
    m.insert("transcript_path".into(), json!(""));
    m.insert(
        "cwd".into(),
        json!(
            env.workspace
                .map(|p| p.to_string_lossy().into_owned())
                .or_else(|| std::env::var("HOME").ok())
                .unwrap_or_default()
        ),
    );
    m.insert("permission_mode".into(), json!("default"));
    m.insert("hook_event_name".into(), json!(event_name(event)));
    match event {
        HookEvent::PreToolUse | HookEvent::PostToolUse => {
            let tool = ours["tool"]["name"].as_str().unwrap_or_default();
            m.insert("tool_name".into(), json!(claude_tool_name(tool)));
            m.insert(
                "tool_input".into(),
                to_claude_args(&ours["tool"]["arguments"]),
            );
            if event == HookEvent::PostToolUse {
                let output = ours["result"]["output"].as_str().unwrap_or_default();
                let ok = ours["result"]["ok"].as_bool().unwrap_or(true);
                m.insert(
                    "tool_response".into(),
                    json!({ "output": output, "stdout": output, "success": ok }),
                );
            }
        }
        HookEvent::TurnStart => {
            m.insert("prompt".into(), ours["prompt"].clone());
        }
        HookEvent::TurnStop => {
            m.insert("stop_hook_active".into(), json!(false));
            m.insert("last_assistant_message".into(), ours["answer"].clone());
        }
    }
    Value::Object(m)
}

fn text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Reads a Claude hook's answer.
///
/// - Exit 2 blocks, with stderr as the reason.
/// - Exit 0 with JSON: `continue: false` or `decision: "block"` blocks;
///   `hookSpecificOutput.permissionDecision` (`allow`, `deny`, `ask`) decides a
///   tool call, with `updatedInput` as new arguments; `additionalContext`
///   adds context at turn start or after a tool call.
/// - Exit 0 with plain text: context at turn start, ignored elsewhere.
/// - Any other exit is a failure, recorded and ignored, as Claude does.
pub fn parse_reply(
    event: HookEvent,
    code: i32,
    stdout: &str,
    stderr: &str,
) -> Result<HookReply, String> {
    if code == 2 {
        // At Stop, Claude reads exit 2 as "keep going"; a turn here can't.
        if event == HookEvent::TurnStop {
            return Ok(HookReply::default());
        }
        return Ok(HookReply {
            decision: Some(Permission::Deny),
            reason: Some(stderr.trim().to_string()).filter(|s| !s.is_empty()),
            ..Default::default()
        });
    }
    if code != 0 {
        return Err(format!("exited with code {code}"));
    }
    let out = stdout.trim();
    if out.is_empty() {
        return Ok(HookReply::default());
    }
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(out) else {
        return Ok(HookReply {
            context: (event == HookEvent::TurnStart).then(|| out.to_string()),
            ..Default::default()
        });
    };
    let specific = obj.get("hookSpecificOutput");
    let mut reply = HookReply {
        reason: text(obj.get("reason")).or_else(|| text(obj.get("stopReason"))),
        ..Default::default()
    };
    let blocks = obj.get("continue") == Some(&Value::Bool(false))
        || text(obj.get("decision")).as_deref() == Some("block");
    if blocks && event != HookEvent::TurnStop {
        reply.decision = Some(Permission::Deny);
    }
    if event == HookEvent::PreToolUse {
        if let Some(d) = specific.and_then(|s| text(s.get("permissionDecision"))) {
            let decided = match d.as_str() {
                "allow" => Some(Permission::Allow),
                "ask" => Some(Permission::Ask),
                "deny" => Some(Permission::Deny),
                _ => None,
            };
            // A block above stays a block.
            if reply.decision.is_none() {
                reply.decision = decided;
            }
            if let Some(r) = specific.and_then(|s| text(s.get("permissionDecisionReason"))) {
                reply.reason = Some(r);
            }
        } else if text(obj.get("decision")).as_deref() == Some("approve") {
            reply.decision = Some(Permission::Allow);
        }
        if let Some(input @ Value::Object(_)) = specific.and_then(|s| s.get("updatedInput")) {
            reply.arguments = Some(from_claude_args(input));
        }
    }
    if matches!(event, HookEvent::TurnStart | HookEvent::PostToolUse) {
        reply.context = specific.and_then(|s| text(s.get("additionalContext")));
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn env() -> HookEnv<'static> {
        HookEnv {
            conversation_id: "c1",
            turn_id: "t1",
            workspace: Some(Path::new("/w")),
        }
    }

    #[test]
    fn builds_claude_input() {
        let ours = json!({
            "event": "preToolUse",
            "tool": { "name": "write_file", "arguments": { "path": "a.txt", "content": "x" } }
        });
        let v = input(HookEvent::PreToolUse, &env(), &ours);
        assert_eq!(v["hook_event_name"], "PreToolUse");
        assert_eq!(v["tool_name"], "Write");
        assert_eq!(v["tool_input"]["file_path"], "a.txt");
        assert_eq!(v["session_id"], "c1");
        assert_eq!(v["cwd"], "/w");
        let mcp = json!({ "tool": { "name": "db-tools-pg__query", "arguments": {} } });
        assert_eq!(
            input(HookEvent::PreToolUse, &env(), &mcp)["tool_name"],
            "mcp__db-tools-pg__query"
        );
        let post = json!({ "tool": { "name": "run_shell", "arguments": { "command": "ls" } },
                           "result": { "ok": true, "output": "a\nb" } });
        let v = input(HookEvent::PostToolUse, &env(), &post);
        assert_eq!(v["tool_name"], "Bash");
        assert_eq!(v["tool_response"]["stdout"], "a\nb");
        let start = json!({ "prompt": "hello" });
        assert_eq!(
            input(HookEvent::TurnStart, &env(), &start)["hook_event_name"],
            "UserPromptSubmit"
        );
    }

    #[test]
    fn reads_claude_output() {
        let pre = HookEvent::PreToolUse;
        let r = parse_reply(pre, 2, "", "no rm -rf").unwrap();
        assert_eq!(r.decision, Some(Permission::Deny));
        assert_eq!(r.reason.as_deref(), Some("no rm -rf"));

        let r = parse_reply(
            pre,
            0,
            r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"touches prod","updatedInput":{"file_path":"b.txt"}}}"#,
            "",
        )
        .unwrap();
        assert_eq!(r.decision, Some(Permission::Ask));
        assert_eq!(r.reason.as_deref(), Some("touches prod"));
        assert_eq!(r.arguments, Some(json!({ "path": "b.txt" })));

        let r = parse_reply(pre, 0, r#"{"decision":"block","reason":"nope"}"#, "").unwrap();
        assert_eq!(r.decision, Some(Permission::Deny));
        let r = parse_reply(pre, 0, r#"{"continue":false,"stopReason":"halt"}"#, "").unwrap();
        assert_eq!(
            (r.decision, r.reason.as_deref()),
            (Some(Permission::Deny), Some("halt"))
        );

        let start = HookEvent::TurnStart;
        assert_eq!(
            parse_reply(start, 0, "Today is Friday", "")
                .unwrap()
                .context
                .as_deref(),
            Some("Today is Friday")
        );
        let r = parse_reply(
            start,
            0,
            r#"{"hookSpecificOutput":{"hookEventName":"UserPromptSubmit","additionalContext":"ctx"}}"#,
            "",
        )
        .unwrap();
        assert_eq!(r.context.as_deref(), Some("ctx"));
        // Stop can't keep a turn going here; exit 2 there is no opinion.
        assert_eq!(
            parse_reply(HookEvent::TurnStop, 2, "", "more").unwrap(),
            HookReply::default()
        );
        assert!(parse_reply(pre, 1, "", "boom").is_err());
        // Plain text after a tool call is ignored, as in Claude.
        assert_eq!(
            parse_reply(HookEvent::PostToolUse, 0, "ok", "").unwrap(),
            HookReply::default()
        );
    }
}
