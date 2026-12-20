//! Presentation state driven by real agent events, with time-based animation.
use super::pip::State;
use crate::agent::ChatEvent;
use std::time::{Duration, Instant};

pub(super) struct Activity {
    pub label: String,
    pub pip_state: State,
    started: Option<Instant>,
    completed: Option<Duration>,
    pending_tools: std::collections::HashSet<String>,
}
impl Default for Activity {
    fn default() -> Self {
        Self {
            label: "Ready when you are".into(),
            pip_state: State::Idle,
            started: None,
            completed: None,
            pending_tools: Default::default(),
        }
    }
}
impl Activity {
    pub fn begin(&mut self, label: &str) {
        self.label = label.into();
        self.started = Some(Instant::now());
        self.pip_state = State::Working;
        self.completed = None;
        self.pending_tools.clear();
    }
    pub fn event(&mut self, event: &ChatEvent) {
        match event {
            ChatEvent::Assistant { message } => {
                if let Some(calls) = &message.tool_calls {
                    self.pending_tools
                        .extend(calls.iter().map(|call| call.id.clone()));
                }
            }
            ChatEvent::ToolResult { message } => {
                if let Some(id) = &message.tool_call_id {
                    self.pending_tools.remove(id);
                }
            }
            ChatEvent::Step { .. } | ChatEvent::Finished { .. } => self.pending_tools.clear(),
            _ => {}
        }
        self.pip_state = match event {
            ChatEvent::Started { .. }
            | ChatEvent::Step { .. }
            | ChatEvent::ThinkDelta { .. }
            | ChatEvent::Delta { .. }
            | ChatEvent::Suggesting => State::Thinking,
            ChatEvent::Assistant { message }
                if message
                    .tool_calls
                    .as_ref()
                    .is_some_and(|calls| !calls.is_empty()) =>
            {
                State::Working
            }
            ChatEvent::ToolResult { .. } if !self.pending_tools.is_empty() => State::Working,
            ChatEvent::ToolResult { .. } => State::Thinking,
            ChatEvent::ChangesetResolved { .. } | ChatEvent::PlanResolved { .. } => State::Working,
            ChatEvent::ApprovalNeeded { .. }
            | ChatEvent::PlanReady { .. }
            | ChatEvent::ChangesetReady { .. } => State::Listening,
            ChatEvent::Finished { .. } => State::Idle,
            _ => self.pip_state,
        };
        let label = match event {
            ChatEvent::Started { .. } => "Getting the model ready",
            ChatEvent::Step { .. } => "Waiting for the model",
            ChatEvent::ThinkDelta { .. } => "Thinking",
            ChatEvent::Delta { .. } => "Writing a reply",
            ChatEvent::Assistant { message }
                if message.tool_calls.as_ref().is_some_and(|c| !c.is_empty()) =>
            {
                "Working with tools"
            }
            ChatEvent::ToolResult { .. } if !self.pending_tools.is_empty() => "Working with tools",
            ChatEvent::ToolResult { .. } => "Preparing the next step",
            ChatEvent::ChangesetResolved { .. } => "Checking the result",
            ChatEvent::PlanResolved { .. } => "Continuing",
            ChatEvent::Suggesting => "Considering a next step",
            ChatEvent::Finished { .. } => "Finishing up",
            _ => return,
        };
        self.label = label.into();
    }
    pub fn resume_work(&mut self) {
        self.label = "Continuing".into();
        self.pip_state = State::Working;
    }
    pub fn finish(&mut self, label: &str) {
        self.label = label.into();
        self.completed = Some(self.elapsed());
        self.pending_tools.clear();
        self.pip_state = State::Idle;
    }
    pub fn elapsed(&self) -> Duration {
        self.completed
            .unwrap_or_else(|| self.started.map(|s| s.elapsed()).unwrap_or_default())
    }
    pub fn line(&self, active: bool, waiting: Option<&str>, cancelling: bool) -> String {
        let elapsed = self.elapsed();
        let label = if cancelling {
            "Stopping — Esc again to stop waiting"
        } else {
            waiting.unwrap_or(&self.label)
        };
        let symbol = if active && waiting.is_none() {
            spinner(elapsed)
        } else if waiting.is_some() {
            "◇"
        } else {
            "·"
        };
        let time = if self.started.is_some() {
            format!("  {}:{:02}", elapsed.as_secs() / 60, elapsed.as_secs() % 60)
        } else {
            String::new()
        };
        format!("{symbol} {label}{time}")
    }
}
fn spinner(elapsed: Duration) -> &'static str {
    const FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    FRAMES[(elapsed.as_millis() / 100 % FRAMES.len() as u128) as usize]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tool_batches_stay_working_until_the_last_result() {
        let mut activity = Activity::default();
        activity.begin("Tools");
        activity.pending_tools.extend(["a".into(), "b".into()]);
        for (id, expected) in [
            ("a", State::Working),
            ("a", State::Working),
            ("b", State::Thinking),
        ] {
            activity.event(&ChatEvent::ToolResult {
                message: crate::db::Message {
                    tool_call_id: Some(id.into()),
                    ..Default::default()
                },
            });
            assert_eq!(activity.pip_state, expected);
        }
    }
    #[test]
    fn pip_follows_events_not_status_label_text() {
        let mut activity = Activity::default();
        assert_eq!(activity.pip_state, State::Idle);
        activity.begin("Discovering models");
        assert_eq!(activity.pip_state, State::Working);
        activity.event(&ChatEvent::ThinkDelta {
            text: "private".into(),
        });
        assert_eq!(activity.pip_state, State::Thinking);
        activity.event(&ChatEvent::Assistant {
            message: crate::db::Message {
                tool_calls: Some(vec![crate::db::StoredToolCall {
                    id: "call".into(),
                    name: "read_file".into(),
                    arguments: serde_json::json!({}),
                    parse_error: None,
                    diff: None,
                    note: None,
                }]),
                ..Default::default()
            },
        });
        assert_eq!(activity.pip_state, State::Working);
        activity.event(&ChatEvent::PlanReady {
            plan: crate::plan::PlanView {
                id: "plan".into(),
                plan: "Review this".into(),
                status: crate::plan::PlanStatus::Pending,
                round: 1,
            },
        });
        assert_eq!(activity.pip_state, State::Listening);
        activity.resume_work();
        assert_eq!(activity.pip_state, State::Working);
        activity.finish("Ready");
        assert_eq!(activity.pip_state, State::Idle);
    }
    #[test]
    fn animation_advances_without_tokens_and_waiting_is_explicit() {
        assert_ne!(spinner(Duration::ZERO), spinner(Duration::from_millis(100)));
        let mut activity = Activity::default();
        activity.begin("Connecting tools");
        activity.event(&ChatEvent::ThinkDelta {
            text: "hidden reasoning".into(),
        });
        assert!(activity.line(true, None, false).contains("Thinking"));
        assert!(
            !activity
                .line(true, None, false)
                .contains("hidden reasoning")
        );
        assert!(
            activity
                .line(true, Some("Your approval is needed"), false)
                .starts_with("◇")
        );
        activity.event(&ChatEvent::Delta {
            text: "hello".into(),
        });
        assert!(activity.line(true, None, false).contains("Writing a reply"));
        assert!(activity.line(true, None, true).contains("Stopping"));
    }
}
