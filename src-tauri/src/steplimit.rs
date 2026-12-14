//! How many tool steps one turn may take before the agent stops and asks
//! whether to continue. The cap keeps a model stuck in a loop from running
//! forever; it is a setting because real work (installing tools, refactors)
//! can take many more steps than a loop guard needs.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::db;
use crate::error::AppResult;

const KEY: &str = "max_tool_steps";
pub const DEFAULT: u32 = 50;
pub const MIN: u32 = 5;
pub const MAX: u32 = 500;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StepLimitSettings {
    /// Tool steps one turn may take before it stops without a final answer.
    pub max_steps: u32,
}

fn clamp(n: u32) -> u32 {
    n.clamp(MIN, MAX)
}

pub fn load(conn: &Connection) -> AppResult<StepLimitSettings> {
    let n = db::get_setting(conn, KEY)?
        .and_then(|v| v.trim().parse::<u32>().ok())
        .map(clamp)
        .unwrap_or(DEFAULT);
    Ok(StepLimitSettings { max_steps: n })
}

pub fn save(conn: &Connection, s: StepLimitSettings) -> AppResult<StepLimitSettings> {
    let s = StepLimitSettings {
        max_steps: clamp(s.max_steps),
    };
    db::set_setting(conn, KEY, &s.max_steps.to_string())?;
    Ok(s)
}

tokio::task_local! {
    /// A step limit for one run, whatever Settings say. The headless runner sets it.
    static OVERRIDE: u32;
}

/// Runs `fut` with the step limit forced to `n` (clamped to the usual range).
pub async fn with_max_steps<F: std::future::Future>(n: u32, fut: F) -> F::Output {
    OVERRIDE.scope(clamp(n), fut).await
}

/// The limit for the run in progress: the override if one is set, else Settings.
pub fn current(conn: &Connection) -> AppResult<usize> {
    if let Ok(n) = OVERRIDE.try_with(|v| *v) {
        return Ok(n as usize);
    }
    Ok(load(conn)?.max_steps as usize)
}

/// A reminder for the system prompt as the limit nears. With no steps left
/// the step offers no tools, and the model is asked for a summary instead.
pub fn nudge(steps_left: usize, max_steps: usize) -> Option<String> {
    match steps_left {
        0 => Some(format!(
            "\n\nYou have used all {max_steps} tool steps for this turn. No tools are available now. \
             Reply to the user with a short summary under these headings: **Done** (what you did and found), \
             **Left to do** (what still isn't finished), and **Next** (the step you'd take first). \
             The user can press Continue to give you more steps."
        )),
        1..=3 => Some(format!(
            "\n\nYou have {steps_left} tool step{} left in this turn. Finish the change in progress rather than starting something new; \
             when the steps run out you will be asked for a summary.",
            if steps_left == 1 { "" } else { "s" }
        )),
        _ => None,
    }
}

/// The note under a turn that used every step.
pub fn stop_notice(max_steps: usize, summarized: bool) -> String {
    if summarized {
        format!(
            "Used all {max_steps} tool steps for this turn, so the agent stopped and summarized where it got to."
        )
    } else {
        format!("Stopped after {max_steps} tool steps without a final answer.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> Connection {
        db::open_in_memory().unwrap()
    }

    #[test]
    fn defaults_to_fifty() {
        assert_eq!(load(&conn()).unwrap().max_steps, DEFAULT);
        assert_eq!(current(&conn()).unwrap(), 50);
    }

    #[test]
    fn saves_and_clamps() {
        let c = conn();
        assert_eq!(
            save(&c, StepLimitSettings { max_steps: 120 })
                .unwrap()
                .max_steps,
            120
        );
        assert_eq!(load(&c).unwrap().max_steps, 120);
        assert_eq!(
            save(&c, StepLimitSettings { max_steps: 1 })
                .unwrap()
                .max_steps,
            MIN
        );
        assert_eq!(
            save(&c, StepLimitSettings { max_steps: 99_999 })
                .unwrap()
                .max_steps,
            MAX
        );
        db::set_setting(&c, KEY, "junk").unwrap();
        assert_eq!(load(&c).unwrap().max_steps, DEFAULT);
    }

    #[test]
    fn nudges_only_near_the_end() {
        assert!(nudge(10, 50).is_none());
        assert!(nudge(4, 50).is_none());
        assert!(nudge(3, 50).unwrap().contains("3 tool steps left"));
        assert!(nudge(1, 50).unwrap().contains("1 tool step left"));
        let last = nudge(0, 50).unwrap();
        assert!(last.contains("No tools are available"));
        assert!(last.contains("Left to do"));
    }

    #[tokio::test]
    async fn override_wins() {
        let c = conn();
        let n = with_max_steps(7, async { current(&c).unwrap() }).await;
        assert_eq!(n, 7);
        assert_eq!(current(&c).unwrap(), 50);
    }
}
