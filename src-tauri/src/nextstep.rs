//! The built-in "suggest a next step" hook. It runs at turn stop, before the
//! turn is reported finished: a model reads the user's prompt and the final
//! answer, says in a sentence how well the answer covered the request, and
//! writes the message the user would most likely send next. The app puts that
//! message in the composer as a suggestion. Nothing is sent on its own.
//!
//! A shell `turnStop` hook can do the same by answering `{"suggestion":"…"}`.
//! When one does, this built-in steps aside for that turn.
//!
//! Off by default. Stored as JSON in the `next_step` setting, so no migration.
//! Unattended runs (headless, bake-offs, goals) skip it: nobody is there to
//! read a suggestion.

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::ollama::ChatMessage;
use crate::router::PriorTool;

pub const SETTING_NEXT_STEP: &str = "next_step";
/// How much of the answer the suggestion model reads, from each end.
const ANSWER_EDGE_CHARS: usize = 3000;
const PROMPT_CHARS: usize = 3000;
/// Longest suggestion kept, in characters.
const MAX_SUGGESTION_CHARS: usize = 600;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NextStepSettings {
    #[serde(default)]
    pub enabled: bool,
    /// A model key, or empty for the chat's own model.
    #[serde(default)]
    pub model: String,
}

impl NextStepSettings {
    /// The model that writes the suggestion for a chat on `chat_model`.
    pub fn model_for<'a>(&'a self, chat_model: &'a str) -> &'a str {
        let m = self.model.trim();
        if m.is_empty() { chat_model } else { m }
    }
}

pub fn load(conn: &Connection) -> AppResult<NextStepSettings> {
    let Some(raw) = db::get_setting(conn, SETTING_NEXT_STEP)? else {
        return Ok(NextStepSettings::default());
    };
    Ok(serde_json::from_str(&raw).unwrap_or_default())
}

pub fn save(conn: &Connection, settings: &NextStepSettings) -> AppResult<NextStepSettings> {
    let clean = NextStepSettings {
        enabled: settings.enabled,
        model: settings.model.trim().to_string(),
    };
    let raw = serde_json::to_string(&clean).map_err(|e| AppError::Other(e.to_string()))?;
    db::set_setting(conn, SETTING_NEXT_STEP, &raw)?;
    Ok(clean)
}

/// The built-in runs only when it is on and the hooks master switch is on.
pub fn active(conn: &Connection) -> AppResult<Option<NextStepSettings>> {
    let s = load(conn)?;
    Ok((s.enabled && crate::hooks::enabled(conn)?).then_some(s))
}

/// A suggestion for the composer, with the model's one-line read of the turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub text: String,
    /// How the answer measured up against the prompt, in a sentence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Who wrote it: `built-in` or `hook`.
    pub source: String,
}

fn clip_chars(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        return s.to_string();
    }
    let kept: String = s.chars().take(n).collect();
    format!("{kept}…")
}

/// Keeps the start and end of a long answer, where the result and any open
/// questions usually are.
fn edges(s: &str, n: usize) -> String {
    let s = s.trim();
    let count = s.chars().count();
    if count <= n * 2 {
        return s.to_string();
    }
    let head: String = s.chars().take(n).collect();
    let tail: String = s.chars().skip(count - n).collect();
    format!("{head}\n\n[… middle of the answer left out …]\n\n{tail}")
}

/// "read_file ×3, run_shell (1 failed)" for the tools the turn used.
pub fn tool_summary(prior: &[PriorTool]) -> String {
    let mut seen: Vec<(String, usize, usize)> = Vec::new();
    for t in prior {
        match seen.iter_mut().find(|(n, _, _)| *n == t.name) {
            Some(entry) => {
                entry.1 += 1;
                if !t.ok {
                    entry.2 += 1;
                }
            }
            None => seen.push((t.name.clone(), 1, usize::from(!t.ok))),
        }
    }
    seen.iter()
        .map(|(name, n, failed)| {
            let mut s = name.clone();
            if *n > 1 {
                s.push_str(&format!(" ×{n}"));
            }
            if *failed > 0 {
                s.push_str(&format!(" ({failed} failed)"));
            }
            s
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The request sent to the suggestion model.
pub fn prompt(user_prompt: &str, answer: &str, tools: &str) -> String {
    let tools = if tools.is_empty() {
        "none".to_string()
    } else {
        tools.to_string()
    };
    format!(
        "You help a person decide what to ask an AI assistant next.\n\
         Read their request and the assistant's final answer. Judge how well the answer \
         covered the request: what got done, and what is still open, unclear or untested.\n\
         Then write the single most useful next message the person could send to move the \
         work forward. Write it as the person would, addressed to the assistant, as a direct \
         request in under 40 words. Make it specific to this work. If the answer left a \
         question for the person, do not answer it for them; suggest a message that moves on \
         from it only if there is an obvious one.\n\
         If the request is fully done and nothing useful follows, write NEXT: none.\n\n\
         Reply with exactly two lines and nothing else:\n\
         SUMMARY: <one sentence on how the answer measured up against the request>\n\
         NEXT: <the next message>\n\n\
         <request>\n{}\n</request>\n\n\
         <tools_used>{}</tools_used>\n\n\
         <answer>\n{}\n</answer>",
        clip_chars(user_prompt, PROMPT_CHARS),
        tools,
        edges(answer, ANSWER_EDGE_CHARS),
    )
}

fn unquote(s: &str) -> String {
    let t = s.trim();
    let pairs = [('"', '"'), ('\'', '\''), ('“', '”'), ('`', '`')];
    for (open, close) in pairs {
        if t.len() >= 2 && t.starts_with(open) && t.ends_with(close) {
            let inner: String = {
                let mut c = t.chars();
                c.next();
                c.next_back();
                c.collect()
            };
            return inner.trim().to_string();
        }
    }
    t.to_string()
}

fn strip_label<'a>(line: &'a str, label: &str) -> Option<&'a str> {
    let l = line.trim().trim_start_matches(['*', '-', '#', ' ']);
    let lower = l.to_ascii_lowercase();
    let label = label.to_ascii_lowercase();
    if !lower.starts_with(&label) {
        return None;
    }
    let rest = &l[label.len()..];
    let rest = rest.trim_start_matches(['*', ' ']);
    rest.strip_prefix(':')
        .map(|r| r.trim_start_matches(['*', ' ']).trim())
}

/// Reads `SUMMARY:` and `NEXT:` from the model's reply. Returns `None` when
/// the model said there is no next step or wrote nothing usable.
pub fn parse(reply: &str) -> Option<(String, Option<String>)> {
    let text = crate::llmjson::strip_reasoning(reply);
    let mut summary: Option<String> = None;
    let mut next: Option<String> = None;
    let mut in_next = false;
    for line in text.lines() {
        if let Some(s) = strip_label(line, "summary") {
            summary = Some(s.to_string()).filter(|s| !s.is_empty());
            in_next = false;
        } else if let Some(n) = strip_label(line, "next") {
            next = Some(n.to_string());
            in_next = true;
        } else if in_next && !line.trim().is_empty() {
            // A suggestion that wrapped onto more lines.
            if let Some(n) = next.as_mut() {
                n.push(' ');
                n.push_str(line.trim());
            }
        }
    }
    // A model that ignored the format: take its last non-empty line.
    let next = next.or_else(|| {
        (summary.is_none())
            .then(|| text.lines().rev().find(|l| !l.trim().is_empty()))
            .flatten()
            .map(str::to_string)
    })?;
    let next = unquote(&next);
    let lowered = next.trim_end_matches('.').trim().to_ascii_lowercase();
    if next.is_empty() || matches!(lowered.as_str(), "none" | "n/a" | "nothing") {
        return None;
    }
    Some((clip_chars(&next, MAX_SUGGESTION_CHARS), summary))
}

/// One run of the built-in, for the Runs trace.
pub struct NextStepRun {
    pub model: String,
    pub result: Result<Option<Suggestion>, String>,
    pub elapsed_ms: u64,
}

impl NextStepRun {
    pub fn title(&self) -> String {
        let verdict = match &self.result {
            Ok(Some(_)) => "suggested a next step",
            Ok(None) => "nothing to suggest",
            Err(_) => "failed, ignored",
        };
        format!("Hook · turn stop · built-in next step · {verdict}")
    }

    pub fn body(&self) -> String {
        let mut out = format!("model: {} · {} ms\n", self.model, self.elapsed_ms);
        match &self.result {
            Ok(Some(s)) => {
                if let Some(summary) = &s.summary {
                    out.push_str(&format!("summary: {summary}\n"));
                }
                out.push_str(&format!("suggestion: {}", s.text));
            }
            Ok(None) => out.push_str("The model saw no useful next step."),
            Err(e) => out.push_str(e),
        }
        out.trim_end().to_string()
    }
}

/// Asks `model_key` for a next step. `cancel` is the run's stop flag, so the
/// Stop button ends this too.
pub async fn suggest(
    state: &AppState,
    model_key: &str,
    user_prompt: &str,
    answer: &str,
    prior: &[PriorTool],
    cancel: &AtomicBool,
) -> NextStepRun {
    let started = Instant::now();
    let result = async {
        let (client, name) = state.client_for(model_key).map_err(|e| e.to_string())?;
        let message = ChatMessage::text("user", prompt(user_prompt, answer, &tool_summary(prior)));
        let params = crate::context::GenParams {
            temperature: Some(0.3),
            think: Some(false),
            num_predict: Some(crate::llmjson::budget(220)),
            max_tokens: crate::llmjson::budget(220),
            ..crate::context::GenParams::default()
        };
        let mut text = String::new();
        client
            .chat_stream(&name, &[message], None, &params, cancel, |chunk| {
                if let Some(m) = chunk.message {
                    text.push_str(&m.content);
                }
                Ok(())
            })
            .await
            .map_err(|e| format!("the model did not answer: {e}"))?;
        Ok(parse(&text).map(|(text, summary)| Suggestion {
            text,
            summary,
            source: "built-in".into(),
        }))
    }
    .await;
    NextStepRun {
        model: model_key.to_string(),
        result,
        elapsed_ms: started.elapsed().as_millis() as u64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_summary_and_next() {
        let (next, summary) = parse(
            "SUMMARY: Fixed the parser but did not run the tests.\nNEXT: Run the test suite and fix anything that fails.",
        )
        .unwrap();
        assert_eq!(next, "Run the test suite and fix anything that fails.");
        assert_eq!(
            summary.as_deref(),
            Some("Fixed the parser but did not run the tests.")
        );
    }

    #[test]
    fn tolerates_markdown_quotes_thinking_and_wrapping() {
        let (next, _) = parse(
            "<think>hmm</think>**Summary:** Done.\n**Next:** \"Add a test for the empty\ninput case.\"",
        )
        .unwrap();
        assert_eq!(next, "Add a test for the empty input case.");
        let (next, summary) = parse("Write the README next.").unwrap();
        assert_eq!(next, "Write the README next.");
        assert!(summary.is_none());
    }

    #[test]
    fn none_means_no_suggestion() {
        assert!(parse("SUMMARY: All done.\nNEXT: none").is_none());
        assert!(parse("SUMMARY: All done.\nNEXT: None.").is_none());
        assert!(parse("SUMMARY: All done.").is_none());
        assert!(parse("").is_none());
    }

    #[test]
    fn summarises_tools_and_keeps_answer_edges() {
        let prior = vec![
            PriorTool {
                name: "read_file".into(),
                ok: true,
            },
            PriorTool {
                name: "run_shell".into(),
                ok: false,
            },
            PriorTool {
                name: "read_file".into(),
                ok: true,
            },
        ];
        assert_eq!(tool_summary(&prior), "read_file ×2, run_shell (1 failed)");
        let long = format!("{}{}", "a".repeat(5000), "b".repeat(5000));
        let p = prompt("do it", &long, "");
        assert!(p.contains("middle of the answer left out"));
        assert!(p.contains("<tools_used>none</tools_used>"));
        assert!(p.contains(&"b".repeat(100)));
    }

    #[test]
    fn stores_settings_off_by_default() {
        let conn = Connection::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        assert_eq!(load(&conn).unwrap(), NextStepSettings::default());
        assert!(active(&conn).unwrap().is_none());
        let saved = save(
            &conn,
            &NextStepSettings {
                enabled: true,
                model: "  ".into(),
            },
        )
        .unwrap();
        assert_eq!(saved.model_for("ollama:qwen3:8b"), "ollama:qwen3:8b");
        assert!(active(&conn).unwrap().is_some());
        crate::hooks::set_enabled(&conn, false).unwrap();
        assert!(active(&conn).unwrap().is_none());
        let s = NextStepSettings {
            enabled: true,
            model: "ollama:llama3.2:3b".into(),
        };
        assert_eq!(s.model_for("x"), "ollama:llama3.2:3b");
    }
}
