//! A finished invocation is not proof that its artifacts satisfy the task.
//! Only an app-run configured check can supply verification evidence.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Execution {
    #[default]
    Incomplete,
    Finished,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VerificationStatus {
    #[default]
    NotRun,
    Passed,
    Failed,
    Blocked,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Verification {
    pub status: VerificationStatus,
    pub command: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Completion {
    pub execution: Execution,
    pub verification: Verification,
    pub reason: Option<String>,
}

impl Completion {
    pub fn notice(&self) -> String {
        let run = match self.execution {
            Execution::Finished => "Run finished",
            Execution::Incomplete => "Run incomplete",
            Execution::Cancelled => "Run cancelled",
            Execution::Failed => "Run failed",
        };
        let check = match self.verification.status {
            VerificationStatus::NotRun => "result unverified",
            VerificationStatus::Passed => "configured check passed",
            VerificationStatus::Failed => "configured check failed",
            VerificationStatus::Blocked => "verification was blocked",
        };
        let mut text = format!("{run} · {check}.");
        if let Some(command) = &self.verification.command {
            text.push_str(&format!(" Check: `{command}`."));
        }
        if let Some(reason) = &self.reason {
            text.push_str(&format!(" {reason}"));
        }
        text
    }

    /// The notice for the chat. A failed run's reason follows as an error of
    /// its own, so it isn't said twice.
    pub fn chat_notice(&self) -> String {
        let reason = match self.execution {
            Execution::Failed => None,
            _ => self.reason.clone(),
        };
        Self {
            reason,
            ..self.clone()
        }
        .notice()
    }
}

#[derive(Default)]
pub struct Tracker {
    answered: bool,
    stopped: bool,
    by_roost: bool,
    verification: Verification,
}

impl Tracker {
    pub fn observe(&mut self, event: &crate::agent::ChatEvent) {
        use crate::agent::ChatEvent;
        match event {
            ChatEvent::Assistant { message } if message.model.is_some() => {
                self.answered = message.tool_calls.as_ref().is_none_or(Vec::is_empty)
                    && !crate::steplimit::is_empty_reply(&message.content);
            }
            // Any tool can have side effects (including a failing shell command
            // or an unknown MCP tool). A configured check emits fresh evidence
            // after its ToolResult; other tools cannot retain an earlier pass.
            ChatEvent::ToolResult { message } => {
                self.verification = Verification::default();
                // Roost gives the whole answer itself, so no model's follows.
                if message.tool_name.as_deref() == Some(crate::roost::ask::STEP) {
                    self.answered = true;
                    self.by_roost = true;
                }
            }
            ChatEvent::StepLimit { .. } => self.stopped = true,
            ChatEvent::Verification { verification } => self.verification = verification.clone(),
            _ => {}
        }
    }

    /// Nothing ran that could be verified: Roost said what it knows.
    pub fn by_roost(&self) -> bool {
        self.by_roost
    }

    pub fn finish(&self, cancelled: bool, error: Option<&crate::error::AppError>) -> Completion {
        use crate::error::AppError;
        let (execution, reason) = if cancelled {
            (
                Execution::Cancelled,
                Some("The run stopped before normal completion.".into()),
            )
        } else if let Some(
            AppError::IncompleteOutput(reason)
            | AppError::OutputLimit(reason)
            | AppError::ToolProtocol(reason),
        ) = error
        {
            (Execution::Incomplete, Some(reason.clone()))
        } else if let Some(error) = error {
            (Execution::Failed, Some(error.to_string()))
        } else if self.stopped {
            (
                Execution::Incomplete,
                Some("The step or loop limit was reached.".into()),
            )
        } else if !self.answered {
            (
                Execution::Incomplete,
                Some("No final answer was produced.".into()),
            )
        } else {
            (Execution::Finished, None)
        };
        Completion {
            execution,
            verification: self.verification.clone(),
            reason,
        }
    }
}

/// Finds standalone, unfenced native tool markup, never executes it.
/// With offered schemas, only advertised names are recognized. A final-answer
/// handoff offers no tools and rejects any such envelope instead.
pub fn native_fragment(text: &str, offered: Option<&[serde_json::Value]>) -> Option<String> {
    let mut fence: Option<char> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            let marker = line.chars().next().unwrap();
            if fence == Some(marker) {
                fence = None;
            } else if fence.is_none() {
                fence = Some(marker);
            }
            continue;
        }
        if fence.is_some() {
            continue;
        }
        if offered.is_none() && line == "<tool_call>" {
            return Some("tool_call".into());
        }
        let candidate = line
            .strip_prefix("<tool_call>")
            .unwrap_or(line)
            .trim_start();
        let Some(function) = candidate.strip_prefix("<function=") else {
            continue;
        };
        let Some((name, _)) = function.split_once('>') else {
            continue;
        };
        if offered.is_none_or(|tools| {
            tools
                .iter()
                .any(|t| t["function"]["name"].as_str() == Some(name))
        }) {
            return Some(name.to_string());
        }
    }
    None
}

pub fn incomplete_reason(reason: Option<&str>) -> Option<&'static str> {
    match reason {
        Some("length" | "max_tokens") => Some(
            "The model reached its output limit. The partial reply is not a completed result; pending tool calls were not executed.",
        ),
        Some("content_filter") => Some(
            "The server stopped generation with a content filter; pending tool calls were not executed.",
        ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordinary_completion_is_unverified_and_checks_have_narrow_scope() {
        let mut tracker = Tracker {
            answered: true,
            ..Default::default()
        };
        let completion = tracker.finish(false, None);
        assert_eq!(completion.execution, Execution::Finished);
        assert_eq!(completion.verification.status, VerificationStatus::NotRun);
        tracker.verification = Verification {
            status: VerificationStatus::Passed,
            command: Some("npm test".into()),
        };
        assert!(
            tracker
                .finish(false, None)
                .notice()
                .contains("configured check passed")
        );
        tracker.stopped = true;
        assert_eq!(tracker.finish(false, None).execution, Execution::Incomplete);
        assert_eq!(tracker.finish(true, None).execution, Execution::Cancelled);
    }
    #[test]
    fn later_tools_invalidate_check_evidence_even_when_the_tool_fails() {
        for tool in ["write_file", "run_shell", "delegate", "external_mcp_tool"] {
            let mut tracker = Tracker {
                answered: true,
                ..Default::default()
            };
            tracker.observe(&crate::agent::ChatEvent::Verification {
                verification: Verification {
                    status: VerificationStatus::Passed,
                    command: Some("check".into()),
                },
            });
            tracker.observe(&crate::agent::ChatEvent::ToolResult {
                message: crate::db::Message {
                    tool_name: Some(tool.into()),
                    tool_ok: Some(false),
                    ..Default::default()
                },
            });
            assert_eq!(
                tracker.finish(false, None).verification.status,
                VerificationStatus::NotRun
            );
            assert!(
                tracker
                    .finish(false, None)
                    .notice()
                    .contains("result unverified")
            );
        }
    }
    #[test]
    fn empty_and_truncated_replies_are_incomplete_even_after_a_check_passed() {
        let tracker = Tracker {
            verification: Verification {
                status: VerificationStatus::Passed,
                command: Some("check".into()),
            },
            ..Default::default()
        };
        assert_eq!(tracker.finish(false, None).execution, Execution::Incomplete);
        let error = crate::error::AppError::IncompleteOutput("output limit".into());
        assert_eq!(
            tracker.finish(false, Some(&error)).execution,
            Execution::Incomplete
        );
        assert!(incomplete_reason(Some("length")).is_some());
        assert!(incomplete_reason(Some("stop")).is_none());
        assert!(incomplete_reason(Some("tool_calls")).is_none());
    }
}
