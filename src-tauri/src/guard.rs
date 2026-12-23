//! Notices when a turn is stuck, and stops it calmly.
//!
//! Runs in every chat, goal, plan and headless run. It builds on
//! [`Repeats`](crate::steplimit::Repeats) (the same call with the same result)
//! and adds what small models also do: near-identical calls, going round in a
//! circle, one tool failing over and over, tool calls that can't be read, and
//! replies that run into the output limit. The model is warned in the tool
//! result first. If it carries on, the turn gets one last step with no tools
//! to say what it did and what is left.
//!
//! Work that moves is never counted: a result that changed (polling a build),
//! a successful edit, or the same tool on something new. Recipes keep their
//! own, tighter caps in [`RecipeTurn`](crate::steplimit::RecipeTurn).

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use serde::Serialize;
use serde_json::Value;

use crate::steplimit::{REPEAT_STOP, REPEAT_WARN, Repeats, repeat_note};

/// Model steps that made nearly the same call and got the same result.
const SIMILAR_WARN: u32 = 3;
const SIMILAR_STOP: u32 = 5;
/// Model steps in a row whose calls only brought back results already seen.
const CIRCLE_WARN: u32 = 4;
const CIRCLE_STOP: u32 = 6;
/// Model steps where one tool failed, with no success or edit in between.
const FAILING_WARN: u32 = 4;
const FAILING_STOP: u32 = 8;
/// Model steps in a row whose tool calls could not be run as written.
const MALFORMED_WARN: u32 = 3;
const MALFORMED_STOP: u32 = 5;

/// Why a turn was stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StuckKind {
    /// The same call, with the same result.
    Repeat,
    /// Nearly the same call, with the same result.
    Similar,
    /// A cycle of steps that brings back nothing new.
    Circle,
    /// One tool failing again and again.
    Failing,
    /// Tool calls the harness can't read or run.
    Malformed,
    /// Replies that keep running into the output limit.
    Runaway,
}

/// A stop, as the chat and headless runs see it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stuck {
    pub kind: StuckKind,
    /// One plain sentence on why the turn stopped.
    pub text: String,
}

impl StuckKind {
    /// What the person reads.
    pub fn notice(self) -> &'static str {
        match self {
            Self::Repeat | Self::Similar => "I stopped because the same step kept repeating.",
            Self::Circle => "I stopped because I was going in circles and learning nothing new.",
            Self::Failing => "I stopped because the same tool kept failing.",
            Self::Malformed => {
                "I stopped because my tool calls kept coming out in a form that can't be run."
            }
            Self::Runaway => "I stopped because my replies kept running on past the length limit.",
        }
    }

    fn trace_title(self) -> &'static str {
        match self {
            Self::Repeat => "Stopped: same call repeated",
            Self::Similar => "Stopped: nearly the same call repeated",
            Self::Circle => "Stopped: going in circles",
            Self::Failing => "Stopped: one tool kept failing",
            Self::Malformed => "Stopped: unusable tool calls",
            Self::Runaway => "Stopped: replies ran past the limit",
        }
    }

    fn what_happened(self) -> &'static str {
        match self {
            Self::Repeat | Self::Similar => {
                "You have been repeating the same tool calls and getting the same results"
            }
            Self::Circle => {
                "You have been going round the same tool calls without learning anything new"
            }
            Self::Failing => "The same tool has kept failing",
            Self::Malformed => "Your tool calls have kept coming out in a form that can't be run",
            Self::Runaway => "Your replies have kept running past the output limit",
        }
    }

    /// The system prompt's order for the last step, which offers no tools.
    pub fn nudge(self) -> String {
        format!(
            "\n\n{}, so tools are off for this step. \
             Reply to the user with a short summary under these headings: **Done** (what you did and found), \
             **Left to do** (what still isn't finished), and **Next** (the step you'd take first, different from what you were doing). \
             Keep it short, and say plainly what you could not find out.",
            self.what_happened()
        )
    }
}

/// Counts model steps rather than calls, so a batch of calls in one reply,
/// sent before the model saw any result, counts once.
#[derive(Default, Clone, Copy)]
struct Streak {
    count: u32,
    step: Option<usize>,
}

impl Streak {
    fn bump(&mut self, step: usize) -> u32 {
        if self.step != Some(step) {
            self.count += 1;
            self.step = Some(step);
        }
        self.count
    }
}

/// One finished tool call, as the guard sees it.
pub struct Call<'a> {
    pub name: &'a str,
    pub arguments: &'a Value,
    pub ok: bool,
    /// Changed a file. A successful edit is progress.
    pub edited: bool,
    /// The harness could not run the call as written.
    pub malformed: bool,
    pub output: &'a str,
}

/// What the guard made of one call.
pub struct Seen {
    /// How many times this exact call and result have come up in the turn.
    pub times: u32,
    /// Added to the tool result, so the model hears it before a stop.
    pub warning: Option<String>,
}

pub struct Guard {
    step: usize,
    repeats: Repeats,
    similar: HashMap<u64, Streak>,
    circle: Streak,
    failing: HashMap<String, Streak>,
    malformed: Streak,
    stopped: Option<(StuckKind, String)>,
    /// Baseline proof runs keep only the pre-PRD repeat stop.
    legacy: bool,
}

impl Default for Guard {
    fn default() -> Self {
        Self {
            step: 0,
            repeats: Repeats::default(),
            similar: HashMap::new(),
            circle: Streak::default(),
            failing: HashMap::new(),
            malformed: Streak::default(),
            stopped: None,
            legacy: crate::prove::legacy_guard(),
        }
    }
}

impl Guard {
    /// Call before each model step.
    pub fn begin_step(&mut self) {
        self.step += 1;
    }

    pub fn stuck(&self) -> Option<StuckKind> {
        self.stopped.as_ref().map(|(kind, _)| *kind)
    }

    /// The first reason wins: it is the one the model was warned about.
    fn stop(&mut self, kind: StuckKind, evidence: String) {
        self.stopped.get_or_insert((kind, evidence));
    }

    /// The retry after an over-long reply ran over too.
    pub fn runaway(&mut self) {
        if self.legacy {
            return;
        }
        self.stop(
            StuckKind::Runaway,
            "Two replies in this turn reached the output limit. Both were discarded and none of their tool calls ran.".into(),
        );
    }

    /// The server rejected a tool call, and the corrected one too.
    pub fn rejected(&mut self) {
        if self.legacy {
            return;
        }
        self.stop(
            StuckKind::Malformed,
            "The model server rejected two tool calls in this turn as malformed. Neither ran."
                .into(),
        );
    }

    /// Records one finished call.
    pub fn record(&mut self, call: &Call<'_>) -> Seen {
        let step = self.step;
        let times = self.repeats.record(call.name, call.arguments, call.output);
        let shape = similar_key(call);
        let known = self.similar.contains_key(&shape);
        let similar = self.similar.entry(shape).or_default().bump(step);
        let moved = call.ok && call.edited;

        let malformed = if call.malformed {
            self.malformed.bump(step)
        } else {
            self.malformed = Streak::default();
            0
        };
        // Anything not seen before is progress, even a new error.
        let circle = if known && !moved {
            self.circle.bump(step)
        } else {
            self.circle = Streak::default();
            0
        };
        if moved {
            self.failing.clear();
        } else if call.ok {
            self.failing.remove(call.name);
        }
        let failing = if call.ok {
            0
        } else {
            self.failing
                .entry(call.name.to_string())
                .or_default()
                .bump(step)
        };

        let name = call.name;
        if self.repeats.stuck() {
            self.stop(
                StuckKind::Repeat,
                format!("`{name}` was called {REPEAT_STOP} times with the same arguments and gave the same result each time."),
            );
        } else if self.legacy {
            // The older guard stopped only exact repeats.
        } else if malformed >= MALFORMED_STOP {
            self.stop(
                StuckKind::Malformed,
                format!("{malformed} steps in a row made tool calls that could not be run as written. The last was `{name}`."),
            );
        } else if similar >= SIMILAR_STOP && !moved {
            self.stop(
                StuckKind::Similar,
                format!("`{name}` was called in {similar} steps with nearly the same arguments and gave the same result each time."),
            );
        } else if circle >= CIRCLE_STOP {
            self.stop(
                StuckKind::Circle,
                format!("{circle} steps in a row only brought back results the turn already had. The last was `{name}`."),
            );
        } else if failing >= FAILING_STOP {
            self.stop(
                StuckKind::Failing,
                format!(
                    "`{name}` failed in {failing} steps with no success or file change in between."
                ),
            );
        }

        let warning = if times >= REPEAT_WARN {
            Some(repeat_note(times))
        } else if self.legacy {
            None
        } else if malformed >= MALFORMED_WARN {
            Some(note(
                "Your last few tool calls could not be run as written. Send one call, with a tool name from the list and every required argument, or answer without tools.",
            ))
        } else if similar >= SIMILAR_WARN && !moved {
            Some(note(
                "You keep making nearly the same call and getting this same result. Small changes to it won't help: use what you have, or try something different.",
            ))
        } else if circle >= CIRCLE_WARN {
            Some(note(
                "Your last few steps only brought back results you already had. Take a step you haven't tried, or answer with what you know.",
            ))
        } else if failing >= FAILING_WARN {
            Some(note(&format!(
                "`{name}` has kept failing. Read the errors, then try another way or another tool. If it can't be done, say so.",
            )))
        } else {
            None
        };
        Seen { times, warning }
    }

    /// Saves the stop in Runs.
    pub fn trace(&self, state: &crate::AppState, conv: &str) {
        if let Some((kind, evidence)) = &self.stopped {
            crate::trace::record_note(state, conv, "guard", kind.trace_title(), evidence);
        }
    }
}

fn note(text: &str) -> String {
    format!("\n\n[{text}]")
}

/// The call and its result, with case, punctuation and spacing in the
/// arguments ignored. Numbers and words stay, so reading on in a file or
/// trying another name is a different call.
fn similar_key(call: &Call<'_>) -> u64 {
    let arguments = call.arguments.to_string().to_lowercase();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    call.name.hash(&mut h);
    // Symbols alone can be the whole point ("+" or "-"), so keep those exact.
    let mut words = arguments
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .peekable();
    if words.peek().is_none() {
        arguments.hash(&mut h);
    }
    for word in words {
        word.hash(&mut h);
    }
    call.output.hash(&mut h);
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn call<'a>(name: &'a str, arguments: &'a Value, ok: bool, output: &'a str) -> Call<'a> {
        Call {
            name,
            arguments,
            ok,
            edited: false,
            malformed: false,
            output,
        }
    }

    /// One call per model step.
    fn step(g: &mut Guard, name: &str, args: Value, ok: bool, output: &str) -> Seen {
        g.begin_step();
        g.record(&call(name, &args, ok, output))
    }

    #[test]
    fn the_same_call_and_result_warns_then_stops() {
        let mut g = Guard::default();
        let read = |g: &mut Guard| step(g, "read_file", json!({"path": "a"}), true, "x");
        assert!(read(&mut g).warning.is_none());
        assert!(read(&mut g).warning.unwrap().contains("2 times"));
        read(&mut g);
        assert_eq!(g.stuck(), None);
        read(&mut g);
        assert_eq!(g.stuck(), Some(StuckKind::Repeat));
    }

    #[test]
    fn near_identical_calls_warn_then_stop() {
        let mut g = Guard::default();
        let tries = ["foo(", "foo", "Foo()", " foo ", "\"foo\""];
        for (i, query) in tries.iter().enumerate() {
            assert_eq!(g.stuck(), None);
            let seen = step(
                &mut g,
                "grep",
                json!({ "query": query }),
                true,
                "No matches",
            );
            assert_eq!(seen.warning.is_some(), i >= 2, "try {i}");
        }
        assert_eq!(g.stuck(), Some(StuckKind::Similar));
    }

    #[test]
    fn a_cycle_with_nothing_new_stops() {
        let mut g = Guard::default();
        let mut steps = 0;
        while g.stuck().is_none() {
            let path = ["a", "b", "c"][steps % 3];
            step(&mut g, "read_file", json!({ "path": path }), true, path);
            steps += 1;
            assert!(steps < 20);
        }
        assert_eq!(g.stuck(), Some(StuckKind::Circle));
        // Three new results, then six steps that brought back nothing.
        assert_eq!(steps, 9);
    }

    #[test]
    fn a_tool_that_keeps_failing_stops_even_when_the_error_changes() {
        let mut g = Guard::default();
        for i in 1..=8 {
            assert_eq!(g.stuck(), None);
            let seen = step(
                &mut g,
                "run_shell",
                json!({ "command": format!("try {i}") }),
                false,
                &format!("error {i}"),
            );
            assert_eq!(seen.warning.is_some(), i >= 4);
        }
        assert_eq!(g.stuck(), Some(StuckKind::Failing));
    }

    #[test]
    fn unusable_calls_stop_and_a_good_call_clears_them() {
        let mut g = Guard::default();
        let bad = |g: &mut Guard, i: usize| {
            g.begin_step();
            let args = json!({ "n": i });
            g.record(&Call {
                malformed: true,
                ..call("read_file", &args, false, &format!("Error {i}"))
            });
        };
        (0..4).for_each(|i| bad(&mut g, i));
        step(&mut g, "read_file", json!({"path": "a"}), true, "x");
        (10..14).for_each(|i| bad(&mut g, i));
        assert_eq!(g.stuck(), None);
        bad(&mut g, 14);
        assert_eq!(g.stuck(), Some(StuckKind::Malformed));
    }

    #[test]
    fn real_work_is_left_alone() {
        // Polling: the same call, with a result that moves.
        let mut g = Guard::default();
        for i in 0..40 {
            let seen = step(
                &mut g,
                "run_shell",
                json!({"command": "status"}),
                true,
                &format!("{i}% built"),
            );
            assert!(seen.warning.is_none());
        }
        // One tool on something new each time, and reading on in one file.
        for i in 0..40 {
            step(
                &mut g,
                "read_file",
                json!({"path": "a", "offset": i}),
                true,
                "same",
            );
            step(
                &mut g,
                "run_shell",
                json!({"command": format!("mkdir d{i}")}),
                true,
                "",
            );
        }
        // Fix and test again: each edit is progress, so failures start over.
        for i in 0..40 {
            step(
                &mut g,
                "run_shell",
                json!({"command": "test"}),
                false,
                &format!("fail {i}"),
            );
            g.begin_step();
            let args = json!({"path": "a", "replace": i});
            g.record(&Call {
                edited: true,
                ..call("search_replace", &args, true, "Replaced")
            });
        }
        assert_eq!(g.stuck(), None);
    }

    #[test]
    fn a_batch_in_one_reply_counts_as_one_step() {
        let mut g = Guard::default();
        g.begin_step();
        for i in 0..20 {
            let args = json!({"path": format!("missing-{i}")});
            let out = format!("no file {i}");
            assert!(
                g.record(&call("read_file", &args, false, &out))
                    .warning
                    .is_none()
            );
        }
        assert_eq!(g.stuck(), None);
    }

    #[test]
    fn notices_are_plain_and_the_first_reason_stays() {
        let mut g = Guard::default();
        g.runaway();
        g.rejected();
        assert_eq!(g.stuck(), Some(StuckKind::Runaway));
        for kind in [
            StuckKind::Repeat,
            StuckKind::Similar,
            StuckKind::Circle,
            StuckKind::Failing,
            StuckKind::Malformed,
            StuckKind::Runaway,
        ] {
            assert!(kind.notice().starts_with("I stopped because"));
            assert!(!kind.notice().chars().any(|c| c.is_ascii_digit()));
            assert!(kind.nudge().contains("Left to do"));
        }
    }
}
