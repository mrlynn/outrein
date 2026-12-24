//! Picks a fast or heavy model for each agent step.
//!
//! Profiles that only set `model` keep today's behaviour: every step uses the
//! chat's selected model. When a fast or heavy model is set, planning and
//! read-only exploration stay on the fast model, and edits, the step after
//! exploration, and retries of a failure move to the heavy model.

use crate::profiles::Profile;

pub const EXPLORE_TOOLS: &[&str] = &["list_dir", "glob", "grep", "search_code", "read_file"];
pub const EDIT_TOOLS: &[&str] = &["search_replace", "write_file"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteRole {
    /// The profile has no fast/heavy pair. The chat model runs every step.
    Default,
    Fast,
    Heavy,
}

impl RouteRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Fast => "fast",
            Self::Heavy => "heavy",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteReason {
    SingleModel,
    Planning,
    Exploration,
    AfterExploration,
    Edit,
    Retry,
    /// The user approved a plan. Carrying it out is the heavy model's job.
    AfterPlan,
}

impl RouteReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SingleModel => "singleModel",
            Self::Planning => "planning",
            Self::Exploration => "exploration",
            Self::AfterExploration => "afterExploration",
            Self::Edit => "edit",
            Self::Retry => "retry",
            Self::AfterPlan => "afterPlan",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteDecision {
    /// `backend::model` key passed to the client. For a single-model profile
    /// this is the chat model unchanged.
    pub model_key: String,
    pub role: RouteRole,
    pub reason: RouteReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriorTool {
    pub name: String,
    pub ok: bool,
}

pub fn is_explore(name: &str) -> bool {
    EXPLORE_TOOLS.contains(&name)
}

pub fn is_edit(name: &str) -> bool {
    EDIT_TOOLS.contains(&name)
}

fn nonempty(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

/// `ollama::name` and a bare Ollama name address the same model.
pub fn canonical_key(key: &str) -> String {
    let key = key.trim();
    if key.is_empty() || key.contains("::") {
        key.to_string()
    } else {
        format!("ollama::{key}")
    }
}

fn same_model(a: &str, b: &str) -> bool {
    canonical_key(a) == canonical_key(b)
}

/// Chooses the model for the next generation from what this turn has already done.
pub fn route_step(
    profile: Option<&Profile>,
    chat_model: &str,
    prior: &[PriorTool],
) -> RouteDecision {
    let Some(profile) = profile else {
        return single(chat_model);
    };
    let fast = nonempty(&profile.fast_model);
    let heavy = nonempty(&profile.heavy_model);
    if fast.is_none() && heavy.is_none() {
        return single(chat_model);
    }
    let fallback = nonempty(&profile.model).unwrap_or(chat_model);

    let last_failed = prior.last().is_some_and(|t| !t.ok);
    let edited = prior.iter().any(|t| is_edit(&t.name));
    let explored = prior.iter().any(|t| t.ok && is_explore(&t.name));
    let planned = prior
        .iter()
        .any(|t| t.ok && t.name == crate::plan::PLAN_TOOL);

    if last_failed {
        return heavy_decision(heavy, fallback, fast, RouteReason::Retry);
    }
    if edited {
        return heavy_decision(heavy, fallback, fast, RouteReason::Edit);
    }
    if planned {
        return heavy_decision(heavy, fallback, fast, RouteReason::AfterPlan);
    }
    if explored {
        return heavy_decision(heavy, fallback, fast, RouteReason::AfterExploration);
    }
    let reason = if prior.is_empty() {
        RouteReason::Planning
    } else {
        RouteReason::Exploration
    };
    fast_decision(fast, fallback, heavy, reason)
}

/// Plan mode: every planning step, reads included, stays on the fast model.
pub fn route_plan(profile: Option<&Profile>, chat_model: &str) -> RouteDecision {
    route_step(profile, chat_model, &[])
}

/// After the model answers, switch models when the reply shows the prediction was wrong.
/// A step that emits `search_replace` or `write_file` is re-run on the heavy model.
/// A step predicted as "after exploration" that only wants to keep reading is re-run
/// on the fast model. Nothing changes when both roles resolve to the same model.
pub fn reconcile(
    decision: &RouteDecision,
    profile: Option<&Profile>,
    chat_model: &str,
    proposed: &[&str],
) -> RouteDecision {
    if decision.role == RouteRole::Default {
        return decision.clone();
    }
    let Some(profile) = profile else {
        return decision.clone();
    };
    let proposes_edit = proposed.iter().copied().any(is_edit);
    let proposes_only_explore = !proposed.is_empty() && proposed.iter().copied().all(is_explore);

    let ideal = if proposes_edit && decision.role != RouteRole::Heavy {
        let prior = [PriorTool {
            name: "write_file".into(),
            ok: true,
        }];
        route_step(Some(profile), chat_model, &prior)
    } else if matches!(
        decision.reason,
        RouteReason::AfterExploration | RouteReason::AfterPlan
    ) && proposes_only_explore
        && decision.role == RouteRole::Heavy
    {
        // Keep exploring on the fast model. Drop the "already explored" signal
        // so the planner stays on the fast side.
        route_step(Some(profile), chat_model, &[])
    } else {
        return decision.clone();
    };

    // route_step for an edit prior returns reason Edit. For the empty prior it
    // returns Planning. Name the reconcile reason for what we actually saw.
    let ideal = if proposes_edit {
        RouteDecision {
            reason: RouteReason::Edit,
            ..ideal
        }
    } else {
        RouteDecision {
            role: RouteRole::Fast,
            reason: RouteReason::Exploration,
            ..ideal
        }
    };

    if same_model(&ideal.model_key, &decision.model_key) {
        decision.clone()
    } else {
        ideal
    }
}

fn single(chat_model: &str) -> RouteDecision {
    RouteDecision {
        model_key: chat_model.to_string(),
        role: RouteRole::Default,
        reason: RouteReason::SingleModel,
    }
}

fn fast_decision(
    fast: Option<&str>,
    fallback: &str,
    heavy: Option<&str>,
    reason: RouteReason,
) -> RouteDecision {
    let model_key = fast
        .or(Some(fallback).filter(|s| !s.is_empty()))
        .or(heavy)
        .unwrap_or(fallback)
        .to_string();
    RouteDecision {
        model_key,
        role: RouteRole::Fast,
        reason,
    }
}

fn heavy_decision(
    heavy: Option<&str>,
    fallback: &str,
    fast: Option<&str>,
    reason: RouteReason,
) -> RouteDecision {
    let model_key = heavy
        .or(Some(fallback).filter(|s| !s.is_empty()))
        .or(fast)
        .unwrap_or(fallback)
        .to_string();
    RouteDecision {
        model_key,
        role: RouteRole::Heavy,
        reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(model: Option<&str>, fast: Option<&str>, heavy: Option<&str>) -> Profile {
        Profile {
            id: "p".into(),
            name: "P".into(),
            system_prompt: String::new(),
            model: model.map(str::to_string),
            use_tools: true,
            allowed_tools: None,
            fast_model: fast.map(str::to_string),
            heavy_model: heavy.map(str::to_string),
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
        }
    }

    fn tool(name: &str, ok: bool) -> PriorTool {
        PriorTool {
            name: name.into(),
            ok,
        }
    }

    #[test]
    fn single_model_profile_always_uses_the_chat_model() {
        let p = profile(Some("ollama::only"), None, None);
        let d = route_step(Some(&p), "m", &[]);
        assert_eq!(d.role, RouteRole::Default);
        assert_eq!(d.reason, RouteReason::SingleModel);
        assert_eq!(d.model_key, "m");

        let edited = route_step(Some(&p), "m", &[tool("write_file", true)]);
        assert_eq!(edited.model_key, "m");
        assert_eq!(
            reconcile(&edited, Some(&p), "m", &["search_replace"]).model_key,
            "m"
        );

        let bare = route_step(None, "picked", &[tool("read_file", false)]);
        assert_eq!(bare.model_key, "picked");
        assert_eq!(bare.role, RouteRole::Default);
    }

    #[test]
    fn blank_router_fields_are_ignored() {
        let p = profile(None, Some("  "), Some(""));
        let d = route_step(Some(&p), "chat", &[]);
        assert_eq!(d.role, RouteRole::Default);
        assert_eq!(d.model_key, "chat");
    }

    #[test]
    fn planning_and_exploration_use_the_fast_model() {
        let p = profile(
            Some("ollama::base"),
            Some("ollama::fast"),
            Some("ollama::heavy"),
        );
        let plan = route_step(Some(&p), "ollama::base", &[]);
        assert_eq!(plan.role, RouteRole::Fast);
        assert_eq!(plan.reason, RouteReason::Planning);
        assert_eq!(plan.model_key, "ollama::fast");

        let shell = route_step(Some(&p), "ollama::base", &[tool("run_shell", true)]);
        assert_eq!(shell.reason, RouteReason::Exploration);
        assert_eq!(shell.model_key, "ollama::fast");
    }

    #[test]
    fn after_exploration_edits_and_retries_use_the_heavy_model() {
        let p = profile(None, Some("ollama::fast"), Some("ollama::heavy"));
        let after = route_step(Some(&p), "chat", &[tool("read_file", true)]);
        assert_eq!(after.reason, RouteReason::AfterExploration);
        assert_eq!(after.model_key, "ollama::heavy");

        let grep = route_step(Some(&p), "chat", &[tool("glob", true), tool("grep", true)]);
        assert_eq!(grep.model_key, "ollama::heavy");

        let edit = route_step(Some(&p), "chat", &[tool("search_replace", true)]);
        assert_eq!(edit.reason, RouteReason::Edit);
        assert_eq!(edit.model_key, "ollama::heavy");

        let retry = route_step(Some(&p), "chat", &[tool("write_file", false)]);
        assert_eq!(retry.reason, RouteReason::Retry);
        assert_eq!(retry.role, RouteRole::Heavy);

        let read_failed = route_step(Some(&p), "chat", &[tool("read_file", false)]);
        assert_eq!(read_failed.reason, RouteReason::Retry);
        assert_eq!(read_failed.model_key, "ollama::heavy");
    }

    #[test]
    fn missing_side_falls_back_to_the_profile_then_the_chat_model() {
        let only_fast = profile(Some("ollama::base"), Some("ollama::fast"), None);
        let edit = route_step(Some(&only_fast), "chat", &[tool("write_file", true)]);
        assert_eq!(edit.role, RouteRole::Heavy);
        assert_eq!(edit.model_key, "ollama::base");

        let only_heavy = profile(None, None, Some("heavy"));
        let plan = route_step(Some(&only_heavy), "chat", &[]);
        assert_eq!(plan.role, RouteRole::Fast);
        assert_eq!(plan.model_key, "chat");
        let edit = route_step(Some(&only_heavy), "chat", &[tool("write_file", true)]);
        assert_eq!(edit.model_key, "heavy");
    }

    #[test]
    fn reconcile_reruns_edits_on_the_heavy_model() {
        let p = profile(None, Some("ollama::fast"), Some("ollama::heavy"));
        let plan = route_step(Some(&p), "chat", &[]);
        assert_eq!(plan.model_key, "ollama::fast");

        let edit = reconcile(&plan, Some(&p), "chat", &["search_replace"]);
        assert_eq!(edit.role, RouteRole::Heavy);
        assert_eq!(edit.reason, RouteReason::Edit);
        assert_eq!(edit.model_key, "ollama::heavy");

        let mixed = reconcile(&plan, Some(&p), "chat", &["read_file", "write_file"]);
        assert_eq!(mixed.model_key, "ollama::heavy");

        let still_reading = reconcile(&plan, Some(&p), "chat", &["list_dir", "grep"]);
        assert_eq!(still_reading.model_key, "ollama::fast");
        assert_eq!(still_reading.reason, RouteReason::Planning);
    }

    #[test]
    fn reconcile_sends_further_reads_back_to_the_fast_model() {
        let p = profile(None, Some("ollama::fast"), Some("ollama::heavy"));
        let after = route_step(Some(&p), "chat", &[tool("read_file", true)]);
        assert_eq!(after.reason, RouteReason::AfterExploration);

        let more = reconcile(&after, Some(&p), "chat", &["read_file", "glob"]);
        assert_eq!(more.role, RouteRole::Fast);
        assert_eq!(more.reason, RouteReason::Exploration);
        assert_eq!(more.model_key, "ollama::fast");

        let answer = reconcile(&after, Some(&p), "chat", &[]);
        assert_eq!(answer.model_key, "ollama::heavy");
        assert_eq!(answer.reason, RouteReason::AfterExploration);

        let shell = reconcile(&after, Some(&p), "chat", &["run_shell"]);
        assert_eq!(shell.model_key, "ollama::heavy");
    }

    #[test]
    fn reconcile_does_not_switch_when_both_roles_share_a_model() {
        let p = profile(None, Some("m"), Some("ollama::m"));
        let plan = route_step(Some(&p), "m", &[]);
        let edit = reconcile(&plan, Some(&p), "m", &["write_file"]);
        assert_eq!(edit.model_key, plan.model_key);
        assert_eq!(edit.role, RouteRole::Fast);
        assert!(same_model("m", "ollama::m"));
    }

    #[test]
    fn plan_mode_plans_fast_and_executes_heavy() {
        let p = profile(
            Some("ollama::base"),
            Some("ollama::fast"),
            Some("ollama::heavy"),
        );
        let planning = route_plan(Some(&p), "chat");
        assert_eq!(planning.model_key, "ollama::fast");
        assert_eq!(planning.reason, RouteReason::Planning);

        let approved = [tool("read_file", true), tool(crate::plan::PLAN_TOOL, true)];
        let next = route_step(Some(&p), "chat", &approved);
        assert_eq!(next.model_key, "ollama::heavy");
        assert_eq!(next.reason, RouteReason::AfterPlan);

        let rejected = [tool(crate::plan::PLAN_TOOL, false)];
        assert_eq!(
            route_step(Some(&p), "chat", &rejected).reason,
            RouteReason::Retry
        );

        let rerouted = reconcile(&next, Some(&p), "chat", &["grep"]);
        assert_eq!(rerouted.model_key, "ollama::fast");
    }
}
