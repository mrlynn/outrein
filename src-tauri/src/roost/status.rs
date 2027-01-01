//! What an assistant says about itself on a pull request: that it waits for the
//! person. An assistant in the cloud has no other way to tell Roost.
//!
//! Like a result ([`super::proof`]), it counts only from the owner, a member or
//! a collaborator. Its words are only for the person to read: they go to no
//! notification, no list of waits and no other assistant.

use serde::Serialize;
use serde_json::Value;

use super::github::{address, time};
use super::proof::trusted;

const WORDS: usize = 240;

/// A wait, from a comment with a line such as `<!-- roost:status waiting claude -->`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Asks {
    /// Who the comment says waits.
    #[serde(skip)]
    pub by: &'static str,
    /// What it wants to know. Empty when it didn't say.
    pub text: String,
    /// The comment.
    pub link: String,
    #[serde(skip)]
    pub at: i64,
}

/// What the newest status says, if that is a wait. Work that was pushed after
/// it ends the wait.
pub fn asks(n: &Value, pushed: Option<i64>) -> Option<Asks> {
    let list = |name: &str| n[name]["nodes"].as_array().into_iter().flatten();
    let (at, c, line, mark) = list("comments")
        .chain(list("reviews"))
        .filter(|c| trusted(c))
        .filter_map(|c| {
            let lines = c["body"].as_str()?.lines().enumerate();
            let (line, mark) = lines.filter_map(|(i, l)| Some((i, mark(l)?))).last()?;
            Some((time(&c["createdAt"])?, c, line, mark))
        })
        .max_by_key(|(at, ..)| *at)?;
    let mut words = mark.split_whitespace();
    if words.next() != Some("waiting") || pushed.is_some_and(|p| at < p) {
        return None;
    }
    let text: Vec<&str> = c["body"]
        .as_str()?
        .lines()
        .skip(line + 1)
        .map(str::trim)
        // What comes under a rule is a signature.
        .take_while(|l| *l != "---")
        .filter(|l| !l.is_empty() && !l.starts_with("<!--"))
        .collect();
    let text = text.join(" ");
    let short: String = text.chars().take(WORDS).collect();
    Some(Asks {
        by: name(words.next().unwrap_or_default()),
        text: if short.len() < text.len() {
            format!("{}…", short.trim_end())
        } else {
            short
        },
        link: address(c)?,
        at,
    })
}

/// Only a line of its own counts, so that quoting one changes nothing.
fn mark(line: &str) -> Option<&str> {
    let l = line.trim().strip_prefix("<!-- roost:status ")?;
    Some(l.strip_suffix("-->")?.trim())
}

/// Any other name isn't shown, because anything could stand there.
fn name(key: &str) -> &'static str {
    match key.to_lowercase().as_str() {
        "claude" | "claude-code" => "Claude",
        "chatgpt" => "ChatGPT",
        "codex" => "Codex",
        "grok" | "grok-bot" => "Grok Bot",
        "cursor" => "Cursor",
        "copilot" => "Copilot",
        _ => "An assistant",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn comment(role: &str, minute: i64, body: &str) -> Value {
        json!({ "body": body, "authorAssociation": role, "createdAt": format!("2026-01-01T12:{minute:02}:00Z"),
            "url": format!("https://github.com/Me/Garden/pull/1#issuecomment-{minute}") })
    }

    fn of(comments: Value, reviews: Value) -> Option<Asks> {
        let n = json!({ "comments": { "nodes": comments }, "reviews": { "nodes": reviews } });
        asks(&n, time(&json!("2026-01-01T12:05:00Z")))
    }

    const WAITS: &str = "<!-- roost:status waiting claude -->\nKeep the old labels?";

    #[test]
    fn a_wait_lasts_until_the_next_status_or_commit() {
        let signed = format!("Hello.\n{WAITS}\n\nThey are in use.\n\n---\n_Made by a tool_");
        let a = of(json!([comment("OWNER", 6, &signed)]), json!([])).unwrap();
        assert_eq!(a.by, "Claude");
        assert_eq!(a.text, "Keep the old labels? They are in use.");
        assert!(a.link.ends_with("-6"));
        // A comment without a status changes nothing.
        let talk = json!([comment("OWNER", 6, WAITS), comment("OWNER", 7, "Thanks")]);
        assert!(of(talk, json!([])).is_some());
        let on = comment("MEMBER", 8, "<!-- roost:status working claude -->");
        assert_eq!(of(json!([comment("OWNER", 6, WAITS)]), json!([on])), None);
        // The newest commit is from 12:05.
        assert_eq!(of(json!([comment("OWNER", 4, WAITS)]), json!([])), None);
    }

    #[test]
    fn only_people_with_a_role_count_and_only_a_line_of_its_own() {
        for (role, body) in [
            ("NONE", WAITS),
            ("CONTRIBUTOR", WAITS),
            ("OWNER", "> <!-- roost:status waiting claude -->"),
            ("OWNER", "<!-- roost:status -->"),
            ("OWNER", "<!-- roost:status done claude -->"),
        ] {
            assert_eq!(
                of(json!([comment(role, 6, body)]), json!([])),
                None,
                "{body}"
            );
        }
        // Somebody without a role can't end a wait either.
        let end = comment("NONE", 7, "<!-- roost:status working claude -->");
        assert!(of(json!([comment("OWNER", 6, WAITS), end]), json!([])).is_some());
    }

    #[test]
    fn words_are_cut_and_a_strange_name_isnt_shown() {
        let long = format!(
            "<!-- roost:status waiting <b>me</b> -->\n{}",
            "é".repeat(500)
        );
        let a = of(json!([comment("OWNER", 6, &long)]), json!([])).unwrap();
        assert_eq!(a.by, "An assistant");
        assert_eq!(a.text.chars().count(), WORDS + 1);
        let none = "<!-- roost:status waiting codex -->";
        assert_eq!(
            of(json!([comment("OWNER", 6, none)]), json!([]))
                .unwrap()
                .text,
            ""
        );
    }
}
