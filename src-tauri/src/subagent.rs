//! Subagents: the main agent hands a self-contained task to a helper that
//! starts with a clean context.
//!
//! A subagent sees only its own system prompt and the brief the main agent
//! wrote, never the chat. It can be pinned to the profile's fast or heavy
//! model and limited to a tool allow-list, such as the read-only explorer.
//! Its final reply is the only thing the main agent gets back, so a long
//! exploration costs the main agent one short tool result instead of every
//! file it read. That is the point for small-window local models.
//!
//! Every tool call a subagent makes goes through the same permission chain as
//! the main agent's: profile, then hooks, then command rules, then the tool
//! setting. The loop lives in `agent.rs` next to that chain.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db;
use crate::error::{AppError, AppResult};
use crate::profiles::Profile;

/// The tool the main agent calls to delegate.
pub const DELEGATE_TOOL: &str = "delegate";
pub const SETTING_SUBAGENTS: &str = "subagents";
pub const SETTING_SUBAGENTS_ENABLED: &str = "subagents_enabled";
/// A subagent that keeps calling tools is stopped after this many model steps.
pub const MAX_SUBAGENT_STEPS: usize = 8;
/// The longest report handed back to the main agent, in characters.
pub const MAX_REPORT_CHARS: usize = 4_000;
const MAX_NAME_CHARS: usize = 32;

/// Read-only tools: what the built-in explorer may use.
pub const READ_ONLY_TOOLS: &[&str] = &["list_dir", "glob", "grep", "search_code", "read_file"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentDef {
    /// What the main agent passes as `agent`: lowercase letters, digits, `-` and `_`.
    pub name: String,
    /// Shown to the main agent in the delegate tool's description.
    pub description: String,
    /// Added to the subagent's system prompt.
    #[serde(default)]
    pub instructions: String,
    /// `""` for the chat's model, `fast` or `heavy` for the profile's routed
    /// models (falling back to the chat model), or a `backend::model` key.
    #[serde(default)]
    pub model: String,
    /// Tools it may call. Empty means every tool the main agent has, except delegate.
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentSettings {
    pub enabled: bool,
    pub agents: Vec<SubagentDef>,
}

/// The two agents a fresh install starts with.
pub fn builtin() -> Vec<SubagentDef> {
    vec![
        SubagentDef {
            name: "explorer".into(),
            description: "Read-only. Searches and reads the workspace, then reports what it found with file paths and line numbers. Use it to answer a question about the code without filling your own context.".into(),
            instructions: "You can only read. Search widely, read only the parts you need, and report facts with file paths and line numbers. Do not paste whole files.".into(),
            model: "fast".into(),
            tools: READ_ONLY_TOOLS.iter().map(|s| s.to_string()).collect(),
            enabled: true,
        },
        SubagentDef {
            name: "worker".into(),
            description: "Carries out one self-contained change with the same tools you have, then reports what it changed. Give it the files, the goal and how to check the result.".into(),
            instructions: "Make the change you were asked for and nothing else. Read a file before you edit it. Report each file you changed and how you checked it.".into(),
            model: "heavy".into(),
            tools: Vec::new(),
            enabled: true,
        },
    ]
}

pub fn list(conn: &Connection) -> AppResult<Vec<SubagentDef>> {
    match db::get_setting(conn, SETTING_SUBAGENTS)? {
        Some(raw) => Ok(serde_json::from_str(&raw).unwrap_or_else(|_| builtin())),
        None => Ok(builtin()),
    }
}

/// The master switch. Off until the user turns it on, so the main agent's
/// tool list stays as it was.
pub fn enabled(conn: &Connection) -> AppResult<bool> {
    Ok(db::get_setting(conn, SETTING_SUBAGENTS_ENABLED)?.as_deref() == Some("true"))
}

pub fn set_enabled(conn: &Connection, on: bool) -> AppResult<()> {
    db::set_setting(
        conn,
        SETTING_SUBAGENTS_ENABLED,
        if on { "true" } else { "false" },
    )
}

pub fn settings(conn: &Connection) -> AppResult<SubagentSettings> {
    Ok(SubagentSettings {
        enabled: enabled(conn)?,
        agents: list(conn)?,
    })
}

/// Checks and stores the whole list. Names must be unique.
pub fn save_all(conn: &Connection, agents: Vec<SubagentDef>) -> AppResult<Vec<SubagentDef>> {
    let mut clean = Vec::with_capacity(agents.len());
    for mut agent in agents {
        agent.name = agent.name.trim().to_lowercase();
        agent.description = agent.description.trim().to_string();
        agent.instructions = agent.instructions.trim().to_string();
        agent.model = agent.model.trim().to_string();
        agent.tools = agent
            .tools
            .into_iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty() && t != DELEGATE_TOOL)
            .collect();
        agent.tools.dedup();
        validate_name(&agent.name)?;
        if agent.description.is_empty() {
            return Err(AppError::Other(format!(
                "give `{}` a description, so the main agent knows when to use it",
                agent.name
            )));
        }
        if clean.iter().any(|a: &SubagentDef| a.name == agent.name) {
            return Err(AppError::Other(format!(
                "two subagents are named `{}`",
                agent.name
            )));
        }
        clean.push(agent);
    }
    db::set_setting(
        conn,
        SETTING_SUBAGENTS,
        &serde_json::to_string(&clean).unwrap_or_else(|_| "[]".into()),
    )?;
    Ok(clean)
}

fn validate_name(name: &str) -> AppResult<()> {
    let ok = !name.is_empty()
        && name.chars().count() <= MAX_NAME_CHARS
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(AppError::Other(format!(
            "`{name}` is not a usable subagent name: use up to {MAX_NAME_CHARS} lowercase letters, digits, - or _"
        )))
    }
}

/// The agents a run can delegate to: the switch is on and the agent is enabled.
#[cfg(test)]
pub fn active(conn: &Connection, run_override: Option<bool>) -> AppResult<Vec<SubagentDef>> {
    active_with(conn, run_override, Vec::new())
}

/// As `active`, plus agents from plugins. A plugin agent never replaces one
/// of the person's own with the same name.
pub fn active_with(
    conn: &Connection,
    run_override: Option<bool>,
    plugin_agents: Vec<SubagentDef>,
) -> AppResult<Vec<SubagentDef>> {
    let on = match run_override {
        Some(on) => on,
        None => enabled(conn)?,
    };
    if !on {
        return Ok(Vec::new());
    }
    let mut out: Vec<SubagentDef> = list(conn)?.into_iter().filter(|a| a.enabled).collect();
    for a in plugin_agents {
        if !out.iter().any(|o| o.name == a.name) {
            out.push(a);
        }
    }
    Ok(out)
}

/// The delegate tool, listing the agents in its description and as an enum.
pub fn delegate_def(agents: &[SubagentDef]) -> Value {
    let roster = agents
        .iter()
        .map(|a| format!("`{}`: {}", a.name, a.description))
        .collect::<Vec<_>>()
        .join(" ");
    let names: Vec<&str> = agents.iter().map(|a| a.name.as_str()).collect();
    json!({
        "type": "function",
        "function": {
            "name": DELEGATE_TOOL,
            "description": format!(
                "Hand a self-contained task to a subagent. It starts with a clean context: it cannot see this conversation, only the task you write, so name the files, the goal and the constraints. It works with its own tools and returns a short report, which is all you get back. Use it for exploration or a side task that would otherwise fill your context. Agents: {roster}"
            ),
            "parameters": {
                "type": "object",
                "required": ["agent", "task"],
                "properties": {
                    "agent": {
                        "type": "string",
                        "enum": names,
                        "description": "Which subagent to use"
                    },
                    "task": {
                        "type": "string",
                        "description": "A complete brief: what to do or find, where to look, and what to report back"
                    }
                }
            }
        }
    })
}

/// When the user's message carries images, the delegate tool offers to pass
/// them along. A subagent otherwise sees only the brief, so it would be told
/// about a screenshot it can never look at.
pub fn offer_images(def: &mut Value, count: usize) {
    if count == 0 {
        return;
    }
    def["function"]["parameters"]["properties"]["images"] = json!({
        "type": "boolean",
        "description": format!(
            "Set true to give the subagent the {count} image(s) the user attached to this message. It cannot see them otherwise."
        )
    });
}

/// Whether a delegate call asked for the user's images.
pub fn wants_images(arguments: &Value) -> bool {
    match arguments.get("images") {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

/// The agent and the brief from a delegate call, or a message for the model.
pub fn parse_call<'a>(
    agents: &'a [SubagentDef],
    arguments: &Value,
) -> Result<(&'a SubagentDef, String), String> {
    let task = arguments
        .get("task")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if task.is_empty() {
        return Err(
            "Error: `task` is empty. Write the subagent a complete brief: it cannot see this conversation."
                .into(),
        );
    }
    let wanted = arguments
        .get("agent")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_lowercase())
        .unwrap_or_default();
    let names = agents
        .iter()
        .map(|a| format!("`{}`", a.name))
        .collect::<Vec<_>>()
        .join(", ");
    let agent = if wanted.is_empty() && agents.len() == 1 {
        &agents[0]
    } else {
        agents.iter().find(|a| a.name == wanted).ok_or_else(|| {
            format!("Error: there is no subagent named `{wanted}`. Use one of {names}.")
        })?
    };
    Ok((agent, task.to_string()))
}

/// Which model runs the subagent.
pub fn resolve_model(agent: &SubagentDef, profile: Option<&Profile>, chat_model: &str) -> String {
    let pick = |value: &Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let fast = profile.and_then(|p| pick(&p.fast_model));
    let heavy = profile.and_then(|p| pick(&p.heavy_model));
    match agent.model.as_str() {
        "" => chat_model.to_string(),
        "fast" => fast.or(heavy).unwrap_or_else(|| chat_model.to_string()),
        "heavy" => heavy.or(fast).unwrap_or_else(|| chat_model.to_string()),
        key => key.to_string(),
    }
}

/// The main agent's tools, narrowed to the agent's allow-list. Never delegate.
pub fn tools_for(agent: &SubagentDef, parent_defs: &[Value]) -> Vec<Value> {
    parent_defs
        .iter()
        .filter(|d| {
            d["function"]["name"]
                .as_str()
                .is_some_and(|name| allows(agent, name))
        })
        .cloned()
        .collect()
}

pub fn allows(agent: &SubagentDef, tool: &str) -> bool {
    tool != DELEGATE_TOOL && (agent.tools.is_empty() || agent.tools.iter().any(|t| t == tool))
}

/// The subagent's whole system prompt. No repo map and no chat: a clean context.
pub fn system_prompt(
    agent: &SubagentDef,
    workspace: Option<&str>,
    project_instructions: Option<&str>,
) -> String {
    let ws = match workspace {
        Some(w) => {
            format!("The workspace folder is `{w}`. File paths in tool calls are relative to it.")
        }
        None => "No workspace folder is set, so file and shell tools will fail.".into(),
    };
    let mut prompt = format!(
        "You are `{}`, a subagent of Outrein running locally on the user's Mac. \
         The main agent gave you one task. You cannot see its conversation, only the task below. \
         {ws} Use your tools to do the task, then reply without calling a tool. \
         That reply is your report, and it is the only thing the main agent sees: keep it under 250 words, \
         lead with the answer, and name files with line numbers where they matter. \
         If a tool call is denied, do not retry it; report what you could not do.",
        agent.name
    );
    if !agent.instructions.trim().is_empty() {
        prompt.push_str("\n\n# Your role\n\n");
        prompt.push_str(agent.instructions.trim());
    }
    if let Some(extra) = project_instructions {
        prompt.push_str("\n\n# Project instructions\n\n");
        prompt.push_str(extra);
    }
    prompt
}

/// What the main agent receives as the delegate tool's result.
pub fn report(agent: &str, report: &str, tool_calls: usize, steps: usize) -> String {
    let mut text = report.trim().to_string();
    if text.chars().count() > MAX_REPORT_CHARS {
        text = text.chars().take(MAX_REPORT_CHARS).collect();
        text.push_str("\n… [report cut]");
    }
    if text.is_empty() {
        text = "(The subagent finished without a report.)".into();
    }
    let calls = match tool_calls {
        1 => "1 tool call".to_string(),
        n => format!("{n} tool calls"),
    };
    let steps = match steps {
        1 => "1 step".to_string(),
        n => format!("{n} steps"),
    };
    format!("Report from subagent `{agent}` ({calls}, {steps}):\n\n{text}")
}

/// What the main agent receives when a subagent runs out of steps.
pub fn out_of_steps(agent: &str, last_text: &str) -> String {
    let last = last_text.trim();
    let tail = if last.is_empty() {
        String::new()
    } else {
        format!(" Its last words were:\n\n{last}")
    };
    format!("Subagent `{agent}` stopped after {MAX_SUBAGENT_STEPS} steps without a report.{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defs(names: &[&str]) -> Vec<Value> {
        names
            .iter()
            .map(|n| json!({"type": "function", "function": {"name": n}}))
            .collect()
    }

    fn names(defs: &[Value]) -> Vec<String> {
        defs.iter()
            .map(|d| d["function"]["name"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn explorer_is_read_only_and_nobody_can_delegate() {
        let agents = builtin();
        let parent = defs(&["read_file", "grep", "write_file", "run_shell", "delegate"]);
        let explorer = &agents[0];
        assert_eq!(names(&tools_for(explorer, &parent)), ["read_file", "grep"]);
        let worker = &agents[1];
        assert_eq!(
            names(&tools_for(worker, &parent)),
            ["read_file", "grep", "write_file", "run_shell"]
        );
        assert!(!allows(worker, DELEGATE_TOOL));
    }

    #[test]
    fn fast_and_heavy_fall_back_to_the_chat_model() {
        let mut agent = builtin().remove(0);
        assert_eq!(resolve_model(&agent, None, "ollama::chat"), "ollama::chat");
        let profile = Profile {
            id: "p".into(),
            name: "P".into(),
            system_prompt: String::new(),
            model: None,
            use_tools: true,
            allowed_tools: None,
            fast_model: Some("ollama::small".into()),
            heavy_model: None,
            verify_command: None,
            verify_max_retries: None,
            review_edits: false,
            plan_first: false,
            icon: None,
            tagline: None,
            look: None,
            greeting: None,
            tone: Vec::new(),
            sample: None,
            kit: None,
        };
        assert_eq!(
            resolve_model(&agent, Some(&profile), "ollama::chat"),
            "ollama::small"
        );
        agent.model = "heavy".into();
        // No heavy model: the fast one is the closest thing.
        assert_eq!(
            resolve_model(&agent, Some(&profile), "ollama::chat"),
            "ollama::small"
        );
        agent.model = "lmstudio::qwen".into();
        assert_eq!(
            resolve_model(&agent, Some(&profile), "ollama::chat"),
            "lmstudio::qwen"
        );
        agent.model = String::new();
        assert_eq!(
            resolve_model(&agent, Some(&profile), "ollama::chat"),
            "ollama::chat"
        );
    }

    #[test]
    fn parses_calls_and_explains_mistakes() {
        let agents = builtin();
        let (agent, task) = parse_call(
            &agents,
            &json!({"agent": "Explorer", "task": " find main "}),
        )
        .unwrap();
        assert_eq!(
            (agent.name.as_str(), task.as_str()),
            ("explorer", "find main")
        );
        let err = parse_call(&agents, &json!({"agent": "boss", "task": "x"})).unwrap_err();
        assert!(err.contains("`explorer`, `worker`"), "{err}");
        let err = parse_call(&agents, &json!({"agent": "explorer"})).unwrap_err();
        assert!(err.contains("cannot see this conversation"), "{err}");
        let one = &agents[..1];
        assert_eq!(
            parse_call(one, &json!({"task": "x"})).unwrap().0.name,
            "explorer"
        );
    }

    #[test]
    fn settings_round_trip_and_reject_bad_names() {
        let conn = db::open_in_memory().unwrap();
        assert!(!enabled(&conn).unwrap());
        assert!(active(&conn, None).unwrap().is_empty());
        assert_eq!(active(&conn, Some(true)).unwrap().len(), 2);
        set_enabled(&conn, true).unwrap();
        let mut agents = builtin();
        agents[1].enabled = false;
        agents[0].tools.push("delegate".into());
        save_all(&conn, agents).unwrap();
        let active_now = active(&conn, None).unwrap();
        assert_eq!(active_now.len(), 1);
        assert!(!active_now[0].tools.iter().any(|t| t == "delegate"));
        assert!(active(&conn, Some(false)).unwrap().is_empty());

        let mut bad = builtin();
        bad[0].name = "Has Space".into();
        assert!(save_all(&conn, bad).is_err());
        let mut twice = builtin();
        twice[1].name = "explorer".into();
        assert!(save_all(&conn, twice).is_err());
    }

    #[test]
    fn delegate_offers_images_only_when_there_are_some() {
        let mut def = delegate_def(&builtin());
        offer_images(&mut def, 0);
        assert!(
            def["function"]["parameters"]["properties"]
                .get("images")
                .is_none()
        );
        offer_images(&mut def, 2);
        let prop = &def["function"]["parameters"]["properties"]["images"];
        assert_eq!(prop["type"], "boolean");
        assert!(prop["description"].as_str().unwrap().contains("2 image(s)"));
        assert!(wants_images(&json!({"images": true})));
        assert!(wants_images(&json!({"images": "True"})));
        assert!(!wants_images(&json!({"images": false})));
        assert!(!wants_images(&json!({})));
    }

    #[test]
    fn delegate_def_lists_the_agents() {
        let def = delegate_def(&builtin());
        assert_eq!(def["function"]["name"], "delegate");
        assert_eq!(
            def["function"]["parameters"]["properties"]["agent"]["enum"],
            json!(["explorer", "worker"])
        );
        assert!(
            def["function"]["description"]
                .as_str()
                .unwrap()
                .contains("`explorer`: Read-only")
        );
    }

    #[test]
    fn reports_are_labelled_and_capped() {
        let long = "x".repeat(MAX_REPORT_CHARS + 50);
        let text = report("explorer", &long, 3, 1);
        assert!(text.starts_with("Report from subagent `explorer` (3 tool calls, 1 step):"));
        assert!(text.ends_with("[report cut]"));
        assert!(report("w", "  ", 0, 2).contains("without a report"));
    }
}
