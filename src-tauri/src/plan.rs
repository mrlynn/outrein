//! Plan mode: plan, approve, execute.
//!
//! When plan-first is on, a turn starts with a planning phase. The model may
//! only call the read-only exploration tools, and must end with a numbered
//! plan. The user then approves the plan (optionally after editing it), asks
//! for a revision, or rejects it. Only an approved plan unlocks the full tool
//! set. Unattended runs (bake-off copies) approve the plan as written.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::oneshot;

use crate::profiles::Profile;
use crate::router;

/// Name of the synthetic tool call that carries the user's plan decision back
/// to the model, the same way a changeset review does.
pub const PLAN_TOOL: &str = "plan";

/// Longest plan the model may hand back, in characters. Longer plans are cut.
pub const MAX_PLAN_CHARS: usize = 8_000;

/// Added to the system prompt during the planning phase only.
pub const PLAN_NOTE: &str = "\n\n# Plan mode\n\nYou are in plan mode. Before anything is changed, the user wants to see and approve a plan. \
Use only the read-only tools (list_dir, glob, grep, search_code, read_file) to understand the task. \
Do not try to edit files or run commands: those tools are locked until the plan is approved. \
When you understand enough, reply without calling a tool. That reply is the plan: a short numbered list of concrete steps, \
naming the files you expect to change and how you will check the result. Keep it under 15 steps.";

/// Read steps a planning round gets at most, whatever the tool step limit.
/// Planning only reads; a model that is still reading after this many steps
/// is looping, and each step resends the whole context.
pub const MAX_PLAN_STEPS: usize = 20;

/// Read steps before the plan is due: the tool step limit, capped.
pub fn step_budget(max_tool_steps: usize) -> usize {
    max_tool_steps.clamp(1, MAX_PLAN_STEPS)
}

/// A reminder for the system prompt once few read steps are left, and the
/// order to write the plan on the last step, which offers no tools.
pub fn nudge(steps_left: usize) -> Option<String> {
    match steps_left {
        0 => Some(
            "\n\nYou have used every read step. No tools are available now. Reply with your plan, \
             based on what you have read so far. If something is still unclear, make the first step of the plan to check it."
                .into(),
        ),
        1..=3 => Some(format!(
            "\n\nYou have {steps_left} read step{} left. Stop exploring soon and reply with the plan, without calling a tool.",
            if steps_left == 1 { "" } else { "s" }
        )),
        _ => None,
    }
}

/// Sent as the last message when the model was asked for its plan and gave
/// none. At the end of a long run of reads, a model often answers with yet
/// another read, whatever the system prompt says.
pub const ASK_AGAIN: &str = "Stop reading now: no tool can be called in this reply. \
Write the plan from what you have read so far, as a numbered list of concrete steps, and nothing else. \
If something is still unclear, make checking it the first step.";

/// True when the text has at least one list item, so it can be a plan and
/// not a remark like "Let me check one more file".
pub fn has_steps(text: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim_start().trim_start_matches(['#', '*', ' ']);
        let line = line.strip_prefix("Step ").unwrap_or(line);
        let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        (digits > 0 && line[digits..].starts_with(['.', ')', ':']))
            || line.starts_with("- ")
            || line.starts_with("• ")
    }) || text.lines().any(|line| line.trim_start().starts_with("* "))
}

/// Chat override wins. With no override, the profile decides. The default is off.
pub fn enabled(profile: Option<&Profile>, chat_override: Option<bool>) -> bool {
    match chat_override {
        Some(on) => on,
        None => profile.is_some_and(|p| p.plan_first),
    }
}

/// Tools the model may call while it plans.
pub fn allowed_while_planning(name: &str) -> bool {
    router::is_explore(name)
        || crate::library::TOOLS.contains(&name)
        || crate::connect::READ_TOOLS.contains(&name)
}

/// Keeps only the read-only tool definitions.
pub fn planning_tools(defs: &[Value]) -> Vec<Value> {
    defs.iter()
        .filter(|d| {
            d["function"]["name"]
                .as_str()
                .is_some_and(allowed_while_planning)
        })
        .cloned()
        .collect()
}

/// Tool result for a call the model is not allowed to make yet.
pub fn locked_message(name: &str) -> String {
    format!(
        "Error: `{name}` is locked in plan mode. Only list_dir, glob, grep, search_code and read_file may run until the user approves a plan. Reply with the plan when you are ready."
    )
}

/// What the user decided about a proposed plan.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", tag = "action")]
pub enum PlanDecision {
    /// Run the plan. `plan` is the text the user approved, possibly edited.
    Approve { plan: String },
    /// Plan again, taking this feedback into account.
    Revise { feedback: String },
    /// Stop the turn without changing anything.
    Reject,
}

/// A plan the agent loop is blocked on.
pub struct PlanWait {
    pub conversation_id: String,
    pub tx: oneshot::Sender<PlanDecision>,
}

/// How a plan round ended, as shown on the plan card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PlanStatus {
    Pending,
    Approved,
    Edited,
    Revise,
    Rejected,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanView {
    pub id: String,
    pub plan: String,
    pub status: PlanStatus,
    /// Which planning round this is, from 1. Revisions add rounds.
    pub round: u32,
}

/// Trims the model's reply into a plan, removing reasoning and capping length.
pub fn clean_plan(answer: &str) -> String {
    let text = crate::think::strip(answer);
    let text = text.trim();
    if text.chars().count() <= MAX_PLAN_CHARS {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(MAX_PLAN_CHARS).collect();
    cut.push_str("\n… [plan truncated]");
    cut
}

/// The tool-result text the model sees once the user has decided.
pub fn decision_message(decision: &PlanDecision, proposed: &str) -> String {
    match decision {
        PlanDecision::Approve { plan } => {
            let edited = plan.trim() != proposed.trim();
            let lead = if edited {
                "The user edited and approved this plan. Follow the edited version, not your draft."
            } else {
                "The user approved this plan."
            };
            format!(
                "{lead} Plan mode is over: every tool is available again, with the usual permissions. Carry out the plan step by step, then reply with a short summary of what you did.\n\n{}",
                plan.trim()
            )
        }
        PlanDecision::Revise { feedback } => format!(
            "The user wants a different plan. You are still in plan mode, so only read-only tools may run. Their feedback:\n\n{}\n\nReply with a revised plan.",
            feedback.trim()
        ),
        PlanDecision::Reject => {
            "The user rejected the plan. Nothing was changed. Do not carry it out.".into()
        }
    }
}

pub fn status_for(decision: &PlanDecision, proposed: &str) -> PlanStatus {
    match decision {
        PlanDecision::Approve { plan } if plan.trim() != proposed.trim() => PlanStatus::Edited,
        PlanDecision::Approve { .. } => PlanStatus::Approved,
        PlanDecision::Revise { .. } => PlanStatus::Revise,
        PlanDecision::Reject => PlanStatus::Rejected,
    }
}

/// Revisions allowed in one turn before the loop stops asking.
pub const MAX_REVISIONS: u32 = 5;

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(plan_first: bool) -> Profile {
        Profile {
            id: "p".into(),
            name: "P".into(),
            system_prompt: String::new(),
            model: None,
            fast_model: None,
            heavy_model: None,
            verify_command: None,
            verify_max_retries: None,
            review_edits: false,
            plan_first,
            icon: None,
            tagline: None,
            look: None,
            greeting: None,
            tone: Vec::new(),
            sample: None,
            kit: None,
            use_tools: true,
            allowed_tools: None,
        }
    }

    #[test]
    fn planning_has_its_own_step_budget_and_a_deadline() {
        assert_eq!(step_budget(50), MAX_PLAN_STEPS);
        assert_eq!(step_budget(8), 8);
        assert_eq!(step_budget(0), 1);
        assert!(nudge(10).is_none());
        assert!(nudge(3).unwrap().contains("3 read steps left"));
        assert!(nudge(1).unwrap().contains("1 read step left"));
        assert!(nudge(0).unwrap().contains("No tools are available"));
    }

    #[test]
    fn chat_override_wins_over_profile() {
        assert!(!enabled(None, None));
        assert!(enabled(Some(&profile(true)), None));
        assert!(!enabled(Some(&profile(true)), Some(false)));
        assert!(enabled(Some(&profile(false)), Some(true)));
        assert!(enabled(None, Some(true)));
    }

    #[test]
    fn planning_keeps_read_only_tools() {
        let defs: Vec<Value> = [
            "list_dir",
            "glob",
            "grep",
            "search_code",
            "read_file",
            "write_file",
            "search_replace",
            "run_shell",
            "fetch_url",
            "github__create_issue",
        ]
        .iter()
        .map(|n| serde_json::json!({"type": "function", "function": {"name": n}}))
        .collect();
        let kept: Vec<String> = planning_tools(&defs)
            .iter()
            .map(|d| d["function"]["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            kept,
            vec!["list_dir", "glob", "grep", "search_code", "read_file"]
        );
        assert!(!allowed_while_planning("run_shell"));
        assert!(locked_message("write_file").contains("locked in plan mode"));
    }

    #[test]
    fn a_plan_has_steps_and_a_remark_has_none() {
        for plan in [
            "1. Fix a.txt",
            "Plan:\n\n**1. Fix a.txt**",
            "### Step 1: read",
            "2) Test",
            "- Fix a.txt",
            "* Fix a.txt",
        ] {
            assert!(has_steps(plan), "{plan}");
        }
        for remark in [
            "",
            "Let me quickly confirm the test.",
            "**Next** I read a.txt",
            "3 files use it.",
        ] {
            assert!(!has_steps(remark), "{remark}");
        }
    }

    #[test]
    fn clean_plan_drops_reasoning_and_caps_length() {
        assert_eq!(
            clean_plan("<think>hmm</think>\n1. Read x\n2. Edit y\n"),
            "1. Read x\n2. Edit y"
        );
        let long = "a".repeat(MAX_PLAN_CHARS + 10);
        let cut = clean_plan(&long);
        assert!(cut.ends_with("[plan truncated]"));
    }

    #[test]
    fn decisions_explain_themselves_to_the_model() {
        let proposed = "1. Read a\n2. Edit b";
        let same = PlanDecision::Approve {
            plan: proposed.into(),
        };
        assert_eq!(status_for(&same, proposed), PlanStatus::Approved);
        assert!(decision_message(&same, proposed).starts_with("The user approved"));

        let edited = PlanDecision::Approve {
            plan: "1. Read a\n2. Edit c".into(),
        };
        assert_eq!(status_for(&edited, proposed), PlanStatus::Edited);
        let msg = decision_message(&edited, proposed);
        assert!(msg.contains("edited and approved"));
        assert!(msg.contains("Edit c"));

        let revise = PlanDecision::Revise {
            feedback: "Add tests".into(),
        };
        assert_eq!(status_for(&revise, proposed), PlanStatus::Revise);
        assert!(decision_message(&revise, proposed).contains("Add tests"));

        assert_eq!(
            status_for(&PlanDecision::Reject, proposed),
            PlanStatus::Rejected
        );
    }

    #[test]
    fn decision_parses_from_the_ui() {
        let d: PlanDecision =
            serde_json::from_str(r#"{"action":"approve","plan":"1. x"}"#).unwrap();
        assert_eq!(
            d,
            PlanDecision::Approve {
                plan: "1. x".into()
            }
        );
        let d: PlanDecision =
            serde_json::from_str(r#"{"action":"revise","feedback":"more"}"#).unwrap();
        assert_eq!(
            d,
            PlanDecision::Revise {
                feedback: "more".into()
            }
        );
        let d: PlanDecision = serde_json::from_str(r#"{"action":"reject"}"#).unwrap();
        assert_eq!(d, PlanDecision::Reject);
    }
}
