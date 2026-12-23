//! Summarizing older history so a long run keeps its thread.
//!
//! [`crate::context::fit_messages`] makes a transcript fit by cutting old
//! tool output down to a stub. That keeps the request valid but the model
//! loses what it read, so it reads it again, loses it again, and never
//! finishes. Before that point is reached, the older part of the chat is
//! replaced by a summary the model writes itself: the task in the person's
//! own words, what has been done, what was learned (files, paths, results)
//! and what is left. The newest messages stay as they are.
//!
//! The summary is saved as a setting per chat (`summary.<chat id>`), so the
//! next step, a Continue, a new turn and a restart all reuse it, and it is
//! extended rather than rebuilt when the chat grows again.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::db::{self, Message};
use crate::error::AppResult;

/// Summarize once the transcript passes this share of the input budget...
const START_AT: f32 = 0.75;
/// ...keeping about this share of it as recent messages, word for word.
const KEEP_RECENT: f32 = 0.4;
/// Each older message is cut to this many characters in the summary request.
const PER_MESSAGE_CHARS: usize = 6_000;
/// Below this window there is no room to write a summary; old tool output is
/// stubbed instead.
pub const MIN_WINDOW: u32 = 4_096;
/// Below this many tokens left for messages a summary wouldn't fit either.
const MIN_BUDGET: u32 = 1_024;
/// The summary's own length, in tokens.
pub const SUMMARY_TOKENS: u32 = 1_500;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// The last message the summary covers. Messages after it are sent as they are.
    pub upto: String,
    pub text: String,
}

fn key(conv: &str) -> String {
    format!("summary.{conv}")
}

pub fn load(conn: &Connection, conv: &str) -> AppResult<Option<Summary>> {
    Ok(db::get_setting(conn, &key(conv))?.and_then(|raw| serde_json::from_str(&raw).ok()))
}

pub fn save(conn: &Connection, conv: &str, summary: &Summary) -> AppResult<()> {
    db::set_setting(
        conn,
        &key(conv),
        &serde_json::to_string(summary).unwrap_or_default(),
    )
}

/// Where the unsummarized part of `history` starts, given a saved summary.
/// A summary whose last message is gone (edited or branched away) is ignored.
pub fn resume_at(history: &[Message], summary: Option<&Summary>) -> Option<usize> {
    let s = summary?;
    history.iter().position(|m| m.id == s.upto).map(|i| i + 1)
}

/// The budget to compact against when a model should have older messages
/// summarized once they pass `after` tokens, rather than near the window.
pub fn budget_for(budget: u32, after: Option<u32>) -> u32 {
    after.map_or(budget, |n| budget.min((n as f32 / START_AT) as u32))
}

/// Whether the transcript is big enough to summarize now.
pub fn due(used: u32, budget: u32) -> bool {
    used as f32 > budget as f32 * START_AT
}

/// The recent messages to keep, as an index into `history[base..]`'s
/// per-message token counts: the earliest start whose tail fits in
/// [`KEEP_RECENT`] of the budget. The kept part never starts with a tool
/// result, whose call would then be missing; when even the last step is too
/// big, the last assistant call and its results are kept anyway, and
/// `fit_messages` shortens them. `None` when there is nothing to summarize.
pub fn cut(roles: &[&str], tokens: &[u32], budget: u32) -> Option<usize> {
    if budget < MIN_BUDGET {
        return None;
    }
    let keep = (budget as f32 * KEEP_RECENT) as u32;
    let mut start = roles.len();
    let mut sum = 0u32;
    while start > 0 && sum + tokens[start - 1] <= keep {
        start -= 1;
        sum += tokens[start];
    }
    while start < roles.len() && roles[start] == "tool" {
        start += 1;
    }
    if start == roles.len() {
        // Keep the last assistant step with its tool results.
        start = roles.iter().rposition(|r| *r != "tool")?;
    }
    // Only work is worth summarizing: a lone request stays as it is.
    roles[..start].iter().any(|r| *r != "user").then_some(start)
}

fn render(m: &Message) -> String {
    let mut body = crate::think::strip(&m.content);
    if let Some(calls) = &m.tool_calls {
        for c in calls {
            body.push_str(&format!("\n[calls {} {}]", c.name, c.arguments));
        }
    }
    let label = match m.role.as_str() {
        "user" => "USER".to_string(),
        "assistant" => "ASSISTANT".to_string(),
        "tool" => format!(
            "TOOL RESULT ({}{})",
            m.tool_name.as_deref().unwrap_or("tool"),
            if m.tool_ok == Some(false) {
                ", failed"
            } else {
                ""
            }
        ),
        other => other.to_uppercase(),
    };
    let body = body.trim();
    let body = if body.chars().count() > PER_MESSAGE_CHARS {
        let head: String = body.chars().take(PER_MESSAGE_CHARS * 2 / 3).collect();
        let tail: String = {
            let v: Vec<char> = body.chars().collect();
            v[v.len() - PER_MESSAGE_CHARS / 3..].iter().collect()
        };
        format!("{head}\n… [middle cut] …\n{tail}")
    } else {
        body.to_string()
    };
    format!("### {label}\n{body}")
}

/// The request that asks the model for a summary of `older`, folding in the
/// summary it wrote before, if any. `max_chars` bounds the transcript part.
pub fn request(previous: Option<&str>, older: &[Message], max_chars: usize) -> String {
    let mut parts: Vec<String> = older.iter().map(render).collect();
    // Oldest parts go first when the request would be too long; the
    // person's messages are kept whole since they hold the task.
    let mut total: usize = parts.iter().map(|p| p.len()).sum();
    let mut i = 0;
    while total > max_chars && i < parts.len() {
        if older[i].role != "user" {
            let len = parts[i].len();
            let short: String = parts[i].chars().take(400).collect();
            parts[i] = format!("{short}\n… [cut]");
            total = total - len + parts[i].len();
        }
        i += 1;
    }
    let mut out = String::from(
        "You are compressing the working history of a coding agent so it can keep going with less context. \
         Write the summary the agent will read instead of the history below. Be specific and factual; \
         keep file paths, names, commands, numbers and error messages exactly. Use these headings:\n\n\
         ## Task\nThe user's requests, quoted word for word, oldest first.\n\n\
         ## Done so far\nWhat the agent did, in order, including files changed and how.\n\n\
         ## Facts learned\nWhat matters for the rest of the task: the folders and files that exist and what is in them, \
         how the code is organized, command results, errors seen. Say a file was read and what it holds, so it need not be read again.\n\n\
         ## Left to do\nWhat isn't finished, and the next step.\n\n\
         Write only the summary.\n\n",
    );
    if let Some(prev) = previous {
        out.push_str("# Summary of the history before this part\n\n");
        out.push_str(prev.trim());
        out.push_str("\n\n# History since then\n\n");
    } else {
        out.push_str("# History\n\n");
    }
    out.push_str(&parts.join("\n\n"));
    out
}

/// How the summary reaches the model: a section at the end of the system prompt.
pub fn prompt_section(text: &str) -> String {
    format!(
        "\n\n# Earlier in this conversation\n\nOlder messages were summarized to save room. The summary below replaces them; \
         trust it rather than reading files again just to remember them.\n\n{}",
        text.trim()
    )
}

/// The notice shown when a summary is written.
pub fn notice(messages: usize) -> String {
    format!("Summarized {messages} earlier messages to keep the context window clear.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(id: &str, role: &str, content: &str) -> Message {
        Message {
            id: id.into(),
            conversation_id: "c".into(),
            role: role.into(),
            content: content.into(),
            model: None,
            created_at: String::new(),
            tool_calls: None,
            tool_call_id: None,
            tool_name: (role == "tool").then(|| "read_file".into()),
            tool_ok: (role == "tool").then_some(true),
            route: None,
            tokens: None,
            images: None,
            attachments: None,
            speaker: None,
        }
    }

    #[test]
    fn cut_keeps_recent_messages_and_never_starts_on_a_tool_result() {
        let roles = [
            "user",
            "assistant",
            "tool",
            "assistant",
            "tool",
            "assistant",
            "tool",
        ];
        let tokens = [10, 10, 500, 10, 500, 10, 30];
        // Keep 40% of 2000 = 800: the last two fit, the 1000 before them doesn't.
        let at = cut(&roles, &tokens.map(|t| t * 2), 2000).unwrap();
        assert_eq!(roles[at], "assistant");
        assert_eq!(at, 5);
        // Everything fits: nothing to summarize.
        assert_eq!(cut(&roles, &[1; 7], 2000), None);
        // The last step alone is too big: keep it, results and all.
        let at = cut(&roles, &[10, 10, 10, 10, 10, 10, 9000], 2000).unwrap();
        assert_eq!(at, 5);
        // A lone request is never summarized, and a tiny budget never tries.
        assert_eq!(cut(&["user", "user"], &[5000, 10], 2000), None);
        assert_eq!(cut(&roles, &tokens, 500), None);
    }

    #[test]
    fn resume_ignores_a_summary_whose_message_is_gone() {
        let h = vec![
            m("1", "user", "a"),
            m("2", "assistant", "b"),
            m("3", "user", "c"),
        ];
        let s = Summary {
            upto: "2".into(),
            text: "t".into(),
        };
        assert_eq!(resume_at(&h, Some(&s)), Some(2));
        let gone = Summary {
            upto: "x".into(),
            ..s
        };
        assert_eq!(resume_at(&h, Some(&gone)), None);
        assert_eq!(resume_at(&h, None), None);
    }

    #[test]
    fn request_keeps_the_task_whole_and_folds_in_the_last_summary() {
        let big = "z".repeat(20_000);
        let older = vec![
            m("1", "user", "Finish the Breakout game in ~/code/breakout"),
            m("2", "tool", &big),
        ];
        let r = request(Some("## Task\nearlier"), &older, 3_000);
        assert!(r.contains("Finish the Breakout game in ~/code/breakout"));
        assert!(r.contains("## Task\nearlier"));
        assert!(r.contains("History since then"));
        assert!(r.len() < 6_000, "{}", r.len());
    }

    #[test]
    fn saves_and_loads_per_chat() {
        let c = db::open_in_memory().unwrap();
        assert!(load(&c, "a").unwrap().is_none());
        let s = Summary {
            upto: "m9".into(),
            text: "## Task\nx".into(),
        };
        save(&c, "a", &s).unwrap();
        assert_eq!(load(&c, "a").unwrap(), Some(s));
        assert!(load(&c, "b").unwrap().is_none());
    }

    #[test]
    fn due_past_three_quarters() {
        assert!(!due(700, 1000));
        assert!(due(800, 1000));
    }
}
