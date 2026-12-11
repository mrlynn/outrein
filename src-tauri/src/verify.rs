//! Decides when a profile's verify command should run, and how much of a
//! failure is worth handing back to the model.

pub const DEFAULT_MAX_RETRIES: u32 = 2;
const MAX_OUTPUT: usize = 8 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    NoCommand,
    NoEdits,
    RetryCap,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyAction {
    Skip { reason: SkipReason },
    Run { command: String, attempt: u32 },
}

#[derive(Debug, Clone)]
pub struct VerifyState {
    pub command: Option<String>,
    pub max_retries: u32,
    /// True once this turn's `write_file` or `search_replace` succeeded.
    pub files_modified: bool,
    /// How many verify runs have already failed.
    pub failures: u32,
}

impl VerifyState {
    /// Attempts include the first run. `max_retries` is how many extra runs
    /// are allowed after failures, so the cap is `max_retries + 1` executions.
    pub fn max_attempts(&self) -> u32 {
        self.max_retries.saturating_add(1)
    }
}

pub fn next_action(state: &VerifyState) -> VerifyAction {
    let Some(command) = state
        .command
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return VerifyAction::Skip {
            reason: SkipReason::NoCommand,
        };
    };
    if !state.files_modified {
        return VerifyAction::Skip {
            reason: SkipReason::NoEdits,
        };
    }
    if state.failures > state.max_retries {
        return VerifyAction::Skip {
            reason: SkipReason::RetryCap,
        };
    }
    VerifyAction::Run {
        command: command.to_string(),
        attempt: state.failures + 1,
    }
}

/// Keeps the tail of each stream. Test failures are almost always at the end.
pub fn bound_output(stdout: &str, stderr: &str, code: &str) -> String {
    let stdout = tail(stdout, MAX_OUTPUT / 2);
    let stderr = tail(stderr, MAX_OUTPUT / 2);
    format!("exit code: {code}\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}")
}

fn tail(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut start = s.len() - max;
    while !s.is_char_boundary(start) {
        start += 1;
    }
    format!("… [earlier output omitted]\n{}", &s[start..])
}

pub fn present(ok: bool, command: &str, output: &str, attempt: u32, max_attempts: u32) -> String {
    if ok {
        format!("Verify passed (`{command}`, attempt {attempt} of {max_attempts}).\n{output}")
    } else {
        format!(
            "Verify failed (`{command}`, attempt {attempt} of {max_attempts}). \
             Fix the files you changed, then stop calling tools so the check can run again.\n{output}"
        )
    }
}

pub fn prompt_note(command: &str, retries: u32) -> String {
    let retry = if retries == 0 {
        "If it fails, you will not get another attempt.".to_string()
    } else {
        format!(
            "If it fails, the bounded output is given back to you. Fix the cause. You can try again up to {retries} times."
        )
    };
    format!(
        "\n\nAfter you modify files, OpenHarness runs `{command}` to verify the change. {retry}"
    )
}

pub fn cap_notice(attempts: u32) -> String {
    format!(
        "Verify failed after {attempts} attempts. The last output is above, and the retry limit has been reached."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(command: Option<&str>, modified: bool, failures: u32, retries: u32) -> VerifyState {
        VerifyState {
            command: command.map(str::to_string),
            max_retries: retries,
            files_modified: modified,
            failures,
        }
    }

    #[test]
    fn skips_without_a_command_or_edits() {
        assert!(matches!(
            next_action(&state(None, true, 0, 2)),
            VerifyAction::Skip {
                reason: SkipReason::NoCommand
            }
        ));
        assert!(matches!(
            next_action(&state(Some("  "), true, 0, 2)),
            VerifyAction::Skip {
                reason: SkipReason::NoCommand
            }
        ));
        assert!(matches!(
            next_action(&state(Some("npm test"), false, 0, 2)),
            VerifyAction::Skip {
                reason: SkipReason::NoEdits
            }
        ));
    }

    #[test]
    fn runs_then_stops_at_the_retry_cap() {
        let first = next_action(&state(Some(" npm test "), true, 0, 2));
        assert_eq!(
            first,
            VerifyAction::Run {
                command: "npm test".into(),
                attempt: 1
            }
        );
        // Two retries after the first failure: attempts 2 and 3 still run.
        let second = next_action(&state(Some("npm test"), true, 1, 2));
        assert!(matches!(second, VerifyAction::Run { attempt: 2, .. }));
        let third = next_action(&state(Some("npm test"), true, 2, 2));
        assert!(matches!(third, VerifyAction::Run { attempt: 3, .. }));
        assert!(matches!(
            next_action(&state(Some("npm test"), true, 3, 2)),
            VerifyAction::Skip {
                reason: SkipReason::RetryCap
            }
        ));
        // A cap of zero runs the command once and does not ask the model to try again.
        assert!(matches!(
            next_action(&state(Some("cargo test -q"), true, 1, 0)),
            VerifyAction::Skip {
                reason: SkipReason::RetryCap
            }
        ));
    }

    #[test]
    fn bounds_output_to_the_tail() {
        let stdout = format!("{}KEEP-OUT", "o".repeat(MAX_OUTPUT));
        let stderr = format!("{}KEEP-ERR", "e".repeat(MAX_OUTPUT));
        let text = bound_output(&stdout, &stderr, "1");
        assert!(text.contains("exit code: 1"));
        assert!(text.contains("KEEP-OUT"));
        assert!(text.contains("KEEP-ERR"));
        assert!(text.contains("earlier output omitted"));
        assert!(text.len() < MAX_OUTPUT * 2);
        let small = bound_output("ok\n", "warn\n", "0");
        assert!(small.contains("--- stdout ---\nok\n"));
        assert!(small.contains("--- stderr ---\nwarn\n"));
        assert!(!small.contains("omitted"));
    }

    #[test]
    fn failure_text_tells_the_model_to_fix() {
        let text = present(false, "npm test", "exit code: 1\nboom", 1, 3);
        assert!(text.contains("Verify failed"));
        assert!(text.contains("attempt 1 of 3"));
        assert!(text.contains("boom"));
        let ok = present(true, "npm test", "exit code: 0\n", 2, 3);
        assert!(ok.contains("Verify passed"));
    }
}
