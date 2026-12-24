//! How many tool steps one turn may take, and how a turn stuck in a loop is
//! stopped.
//!
//! In the app there is no step limit by default: a turn runs until the model
//! answers, like Claude Code and Codex, and the person has Stop and approval
//! cards. What ends a stuck turn instead is [`Guard`](crate::guard::Guard),
//! which counts repeats with [`Repeats`] here and other loops of its own. Unattended runs (Goal mode, headless)
//! have nobody to press Stop, so they keep a budget.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::db;
use crate::error::AppResult;

const KEY: &str = "max_tool_steps";
/// No limit: the turn runs until the model answers or the person stops it.
pub const NO_LIMIT: u32 = 0;
pub const DEFAULT: u32 = NO_LIMIT;
/// The budget per turn for a run with nobody watching, when Settings say no limit.
pub const UNATTENDED_DEFAULT: u32 = 50;
pub const MIN: u32 = 5;
pub const MAX: u32 = 500;
/// An identical call with an identical result this many times in one turn gets a warning.
pub const REPEAT_WARN: u32 = 2;
/// ...and this many times ends the turn with a summary.
pub const REPEAT_STOP: u32 = 4;
/// Recipe runs keep a per-turn tool budget so a stage cannot scan forever.
pub const RECIPE_TOOL_BUDGET: u32 = 12;
/// The same recipe tool this many times in one turn ends the turn.
pub const RECIPE_SAME_TOOL: u32 = 3;
/// Meter scans in one recipe turn. After this the person sees the draft.
pub const RECIPE_METER_SCANS: u32 = 2;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StepLimitSettings {
    /// Tool steps one turn may take before it stops without a final answer.
    /// 0 means no limit.
    pub max_steps: u32,
}

fn clamp(n: u32) -> u32 {
    if n == NO_LIMIT {
        NO_LIMIT
    } else {
        n.clamp(MIN, MAX)
    }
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

/// The limit for the run in progress: the override if one is set, else
/// Settings. `None` is no limit, which an unattended run only gets when
/// the run itself asks for it.
pub fn current(conn: &Connection, unattended: bool) -> AppResult<Option<usize>> {
    // A limit given for this run, 0 included, is taken as asked.
    if let Ok(n) = OVERRIDE.try_with(|v| *v) {
        return Ok((n != NO_LIMIT).then_some(n as usize));
    }
    Ok(match load(conn)?.max_steps {
        NO_LIMIT if unattended => Some(UNATTENDED_DEFAULT as usize),
        NO_LIMIT => None,
        n => Some(n as usize),
    })
}

/// Counts identical tool calls with identical results in one turn. A model
/// that has lost track reads the same file or runs the same listing over and
/// over; a build run again after a fix gives a different result and isn't
/// counted as a repeat.
#[derive(Default)]
pub struct Repeats {
    seen: std::collections::HashMap<u64, u32>,
    worst: u32,
}

impl Repeats {
    /// Records one call and returns how many times this exact call and result have now been seen.
    pub fn record(&mut self, name: &str, arguments: &serde_json::Value, output: &str) -> u32 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        name.hash(&mut h);
        arguments.to_string().hash(&mut h);
        output.hash(&mut h);
        let n = self.seen.entry(h.finish()).or_default();
        *n += 1;
        self.worst = self.worst.max(*n);
        *n
    }

    /// The turn is stuck: some call came back the same [`REPEAT_STOP`] times.
    pub fn stuck(&self) -> bool {
        self.worst >= REPEAT_STOP
    }
}

/// Caps a recipe turn: total tools, repeats of one tool, and near-identical scans.
#[derive(Default)]
pub struct RecipeTurn {
    pub calls: u32,
    by_tool: std::collections::HashMap<String, u32>,
    fingerprints: std::collections::HashMap<String, u32>,
    pub stopped: bool,
}

impl RecipeTurn {
    /// Records one call. Returns a stop reason when the turn should end.
    pub fn record(&mut self, name: &str, arguments: &serde_json::Value) -> Option<&'static str> {
        self.calls += 1;
        let n = self.by_tool.entry(name.to_string()).or_default();
        *n += 1;
        let print = fingerprint(name, arguments);
        let same = self.fingerprints.entry(print).or_default();
        *same += 1;
        if name == "analyze_meter" && (*n > RECIPE_METER_SCANS || *same >= 2) {
            self.stopped = true;
            return Some("meter");
        }
        if *n > RECIPE_SAME_TOOL || *same >= 2 {
            self.stopped = true;
            return Some("repeat");
        }
        if self.calls > RECIPE_TOOL_BUDGET {
            self.stopped = true;
            return Some("budget");
        }
        None
    }
}

fn fingerprint(name: &str, arguments: &serde_json::Value) -> String {
    if name == "analyze_meter" {
        let mut lines: Vec<String> = arguments
            .get("lines")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str())
                    .flat_map(|s| s.lines())
                    .map(|l| {
                        l.chars()
                            .filter(|c| c.is_ascii_alphanumeric() || c.is_whitespace())
                            .collect::<String>()
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ")
                            .to_ascii_lowercase()
                    })
                    .filter(|l| !l.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        if lines.is_empty()
            && let Some(s) = arguments.get("lines").and_then(|v| v.as_str())
        {
            lines = s
                .lines()
                .map(|l| l.trim().to_ascii_lowercase())
                .filter(|l| !l.is_empty())
                .collect();
        }
        return format!("analyze_meter:{}", lines.join("|"));
    }
    format!("{name}:{}", arguments)
}

/// User-facing note when a recipe turn stops itself.
pub fn recipe_stop_notice(reason: &str) -> String {
    match reason {
        "meter" => "I stopped checking the rhythm so this would not keep going. The best draft is on the work surface. You can keep this version, ask for a rewrite, or change the form.".into(),
        "repeat" => "I stopped because the same step kept repeating. The work so far is still here. You can keep it, ask for a change, or try a different next step.".into(),
        _ => "I stopped this turn so the recipe would not run on. The work so far is still here. You can keep it or say what to try next.".into(),
    }
}

/// Prompt order after a recipe turn hits its cap.
pub fn recipe_loop_nudge() -> String {
    "\n\nThis recipe turn has done enough tool work. Tools are off. Tell the person plainly that you stopped, that the draft is on the work surface, and that they can keep it, ask for a rewrite, or change the form. Do not call another tool.".into()
}

/// Added to a tool result the model has already seen in this turn.
pub fn repeat_note(times: u32) -> String {
    format!(
        "\n\n[You have made this exact call {times} times in this turn and got this same result each time. \
         Don't make it again: use what it returned and take the next step toward the task.]"
    )
}

/// One failed syntax command is remembered across reads, but not across edits
/// or another successful operation that may have changed the workspace.
/// Suppression is a failed attempt, not a successful cached tool execution.
#[derive(Default)]
pub struct ShellRecovery {
    failed: Option<(serde_json::Value, String)>,
}

impl ShellRecovery {
    pub fn previous_failure(&self, name: &str, arguments: &serde_json::Value) -> Option<&str> {
        self.failed
            .as_ref()
            .filter(|(args, _)| name == "run_shell" && args == arguments)
            .map(|(_, output)| output.as_str())
    }

    pub fn observe(&mut self, name: &str, args: &serde_json::Value, ok: bool, output: &str) {
        if name == "run_shell" && !ok && output.contains(crate::tools::SHELL_SYNTAX_NOTE) {
            self.failed = Some((args.clone(), output.to_owned()));
        } else if ok
            && !matches!(
                name,
                "read_file" | "list_dir" | "grep" | "glob" | "search_code"
            )
        {
            self.failed = None;
        }
    }
}

/// A recovery asks for one small call; it must not get another full-size loop.
pub const RECOVERY_OUTPUT_LIMIT: u32 = 2048;

pub fn generation_recovery_nudge() -> String {
    "\n\nYour previous response exhausted its output budget. Its text and all proposed tool calls were discarded; none of those calls executed. Resume from the last confirmed tool results. This recovery response has at most 2,048 output tokens (or your lower configured limit). Take one small step: emit exactly one tool call, then wait for its result. Do not generate a batch or repeat calls within the response. If the task is already complete, give a concise final answer. Completion still requires the configured acceptance check.".into()
}

/// The system prompt's order after a step that came back with no text and
/// no tool call. A small model sometimes ends a turn that way, which would
/// leave the person (or a headless run) with an empty answer.
pub fn empty_nudge() -> String {
    "\n\nYour last reply was empty: no text and no tool call. \
     If the task isn't finished, call a tool for the next step. \
     If it is, reply to the user with what you did and what you found."
        .into()
}

/// The most characters of its own thinking a model gets back, from the end.
const NOTES_CHARS: usize = 8000;

/// The order after an empty reply from a model that did think. It gets its
/// own notes back and answers from them, because it often worked out the
/// whole answer there and then stopped.
pub fn notes_nudge(thinking: &str) -> String {
    let thinking = thinking.trim();
    let skip = thinking.chars().count().saturating_sub(NOTES_CHARS);
    let notes: String = thinking.chars().skip(skip).collect();
    format!(
        "\n\nYour last reply was empty: you stopped after thinking, and the user can't see your thinking. \
         These are your own notes from that step:\n<notes>\n{notes}\n</notes>\n\
         If the notes say a tool is still needed, call it. If the work is done, write the final reply now, \
         using what the notes worked out, in exactly the form the user asked for."
    )
}

/// True when a step's reply, with any thinking removed, says nothing.
pub fn is_empty_reply(answer: &str) -> bool {
    crate::think::strip(answer).trim().is_empty()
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

    #[test]
    fn empty_reply_ignores_thinking_and_whitespace() {
        assert!(is_empty_reply(""));
        assert!(is_empty_reply("  \n "));
        assert!(is_empty_reply("<think>I should answer</think>\n"));
        assert!(!is_empty_reply("<think>x</think>Done: fixed the test."));
        assert!(empty_nudge().contains("empty"));
    }

    fn conn() -> Connection {
        db::open_in_memory().unwrap()
    }

    #[test]
    fn no_limit_by_default_except_unattended() {
        assert_eq!(load(&conn()).unwrap().max_steps, NO_LIMIT);
        assert_eq!(current(&conn(), false).unwrap(), None);
        assert_eq!(current(&conn(), true).unwrap(), Some(50));
        let c = conn();
        save(&c, StepLimitSettings { max_steps: 30 }).unwrap();
        assert_eq!(current(&c, false).unwrap(), Some(30));
        assert_eq!(current(&c, true).unwrap(), Some(30));
    }

    #[test]
    fn recipe_turn_stops_repeated_meter_scans() {
        let mut turn = RecipeTurn::default();
        let args = serde_json::json!({"lines": ["A short synthetic line"]});
        assert!(turn.record("analyze_meter", &args).is_none());
        assert!(
            turn.record(
                "analyze_meter",
                &serde_json::json!({"lines": ["A second synthetic line"]})
            )
            .is_none()
        );
        assert_eq!(
            turn.record(
                "analyze_meter",
                &serde_json::json!({"lines": ["A third synthetic line"]})
            ),
            Some("meter")
        );
        assert!(turn.stopped);
        assert!(recipe_stop_notice("meter").contains("work surface"));
        assert!(
            !recipe_stop_notice("meter")
                .chars()
                .any(|c| c.is_ascii_digit())
        );
    }

    #[test]
    fn recipe_turn_treats_near_identical_scans_as_repeats() {
        let mut turn = RecipeTurn::default();
        let a = serde_json::json!({"lines": ["Still holds the turning tide"]});
        let b = serde_json::json!({"lines": ["Still holds the turning tide."]});
        assert!(turn.record("analyze_meter", &a).is_none());
        assert_eq!(turn.record("analyze_meter", &b), Some("meter"));
    }

    #[test]
    fn repeats_count_same_call_and_result_only() {
        let mut r = Repeats::default();
        let args = serde_json::json!({"path": "a.js"});
        assert_eq!(r.record("read_file", &args, "x"), 1);
        assert_eq!(r.record("read_file", &args, "x"), 2);
        // Same command, new output (a build after a fix): not a repeat.
        assert_eq!(r.record("read_file", &args, "y"), 1);
        assert!(!r.stuck());
        r.record("read_file", &args, "x");
        assert_eq!(r.record("read_file", &args, "x"), 4);
        assert!(r.stuck());
    }

    #[test]
    fn syntax_recovery_requires_changed_command_or_workspace() {
        let mut r = ShellRecovery::default();
        let args = serde_json::json!({"command":"python3 -c broken"});
        r.observe("run_shell", &args, false, "test failed");
        assert!(r.previous_failure("run_shell", &args).is_none());
        r.observe("run_shell", &args, false, crate::tools::SHELL_SYNTAX_NOTE);
        r.observe(
            "read_file",
            &serde_json::json!({"path":"x.py"}),
            true,
            "source",
        );
        assert!(r.previous_failure("run_shell", &args).is_some());
        assert!(
            r.previous_failure(
                "run_shell",
                &serde_json::json!({"command":"python3 fixed.py"})
            )
            .is_none()
        );
        assert!(r.previous_failure("other", &args).is_none());
        r.observe(
            "write_file",
            &serde_json::json!({"path":"x.py"}),
            false,
            "denied",
        );
        assert!(r.previous_failure("run_shell", &args).is_some());
        r.observe(
            "write_file",
            &serde_json::json!({"path":"x.py"}),
            true,
            "written",
        );
        assert!(r.previous_failure("run_shell", &args).is_none());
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
        assert_eq!(
            save(&c, StepLimitSettings { max_steps: 0 })
                .unwrap()
                .max_steps,
            NO_LIMIT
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
        let n = with_max_steps(7, async { current(&c, false).unwrap() }).await;
        assert_eq!(n, Some(7));
        assert_eq!(current(&c, false).unwrap(), None);
    }
}
