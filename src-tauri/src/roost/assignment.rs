//! Assignment is data, never authority. Resolve before preparing a launch and
//! compare the same versioned selection again at confirmation.
use super::{board, start, store, tools};
use crate::error::{AppError, AppResult};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolution {
    pub candidates: Vec<String>,
    pub versions: Vec<String>,
    pub source: String,
}

/// task override -> initiative default -> global default. Empty overrides stop
/// inheritance; malformed legacy choices fail closed rather than becoming empty.
pub fn resolve(
    conn: &Connection,
    task: Option<&str>,
    initiative: Option<&str>,
    job: &str,
) -> AppResult<Resolution> {
    let role = if job == "fix" { "build" } else { job };
    if !matches!(role, "build" | "test" | "review") {
        return Err(AppError::Other("Unknown Roost role.".into()));
    }
    let mut scopes = Vec::new();
    if let Some(id) = task {
        scopes.push(("task", store::AssignmentScope::Task(id)));
    }
    if let Some(id) = initiative {
        scopes.push(("initiative", store::AssignmentScope::Initiative(id)));
    }
    scopes.push(("global", store::AssignmentScope::Global));
    let mut versions = Vec::new();
    for (source, scope) in scopes {
        if let Some(a) = store::assignment(conn, &scope, role)? {
            versions.push(format!("{}:{}", a.id, a.version));
            match a.selection {
                store::Selection::Inherit => {}
                store::Selection::Override { agent_ids } => {
                    return Ok(Resolution {
                        candidates: agent_ids,
                        versions,
                        source: source.into(),
                    });
                }
                store::Selection::LegacyUnknown { .. } => {
                    return Err(AppError::Other(
                        "Choose the agents again: the saved assignment cannot be read.".into(),
                    ));
                }
            }
        }
    }
    Ok(Resolution {
        candidates: Vec::new(),
        versions,
        source: "global".into(),
    })
}

pub fn for_card(conn: &Connection, card: &str, job: &str) -> AppResult<Resolution> {
    let task = if card.is_empty() {
        None
    } else {
        store::legacy_task(conn, card)?
    };
    resolve(conn, task.as_ref().map(|t| t.id.as_str()), None, job)
}

/// The chosen agent must be capable and, except for Fix, assigned when candidates exist.
/// Fix uses builder assignments as suggestions, never as a restriction.
/// An explicit choice is still required when there is no default.
pub fn validate<'a>(
    resolved: &Resolution,
    caps: &'a [tools::Capability],
    selected: &str,
    job: &str,
) -> AppResult<&'a tools::Capability> {
    if job != "fix"
        && !resolved.candidates.is_empty()
        && !resolved.candidates.iter().any(|id| id == selected)
    {
        return Err(AppError::Other(
            "That agent is not assigned to this role. Change the assignment first.".into(),
        ));
    }
    let cap = caps
        .iter()
        .find(|c| c.agent_id == selected)
        .filter(|c| {
            c.version == 1
                && c.enabled
                && c.availability == "available"
                && c.start_jobs.iter().any(|j| j == job)
        })
        .ok_or_else(|| {
            AppError::Other(
                "That agent cannot start this job. Check Connections, or copy the task to it."
                    .into(),
            )
        })?;
    Ok(cap)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prepared {
    #[serde(flatten)]
    pub plan: start::Plan,
    pub assignment: Resolution,
    pub capability: tools::Capability,
}

pub fn prepare(
    conn: &Connection,
    card: &board::Card,
    job: &str,
    tool: tools::Tool,
    caps: &[tools::Capability],
) -> AppResult<Prepared> {
    let assignment = for_card(conn, &card.id, job)?;
    let capability = validate(&assignment, caps, tool.id(), job)?.clone();
    Ok(Prepared {
        plan: start::plan(conn, card, job, tool)?,
        assignment,
        capability,
    })
}

#[cfg(test)]
#[path = "assignment_tests.rs"]
mod tests;
