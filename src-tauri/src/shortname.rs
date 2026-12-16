//! Short project names. A project named with a whole sentence gets cut off
//! everywhere it shows (the sidebar, menus, the project picker), so when a
//! name is long one small model call proposes a name of two to four words,
//! which the person can accept or edit. The full text is kept as the goal by
//! the caller.
//!
//! Like every model feature it works with any local model: structured output
//! first, one repair turn, then whatever line the model wrote, and if all of
//! that fails (or no model is set up) a heuristic shortener, so the person
//! always gets a suggestion.

use std::sync::atomic::AtomicBool;

use serde::Serialize;
use serde_json::Value;

use crate::AppState;
use crate::ollama::ChatMessage;

/// Names longer than this (in characters) are cut off in the sidebar.
pub const LONG_CHARS: usize = 28;
/// Names with more words than this read as a sentence, not a name.
pub const LONG_WORDS: usize = 4;
/// The longest suggestion we accept.
const MAX_CHARS: usize = 36;
const MAX_WORDS: usize = 4;

/// A proposed short name.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortName {
    pub name: String,
    /// "model", "repaired", "line" or "heuristic". Shown as a hint, and
    /// used by tests and logs.
    pub source: &'static str,
}

/// Whether a name is long enough to be worth shortening.
pub fn is_long(name: &str) -> bool {
    let name = name.trim();
    name.chars().count() > LONG_CHARS || name.split_whitespace().count() > LONG_WORDS
}

pub fn prompt(text: &str, goal: &str) -> String {
    let goal = goal.trim();
    let goal_line = if goal.is_empty() || goal == text.trim() {
        String::new()
    } else {
        let g: String = goal.chars().take(600).collect();
        format!("Their goal, for context: {g}\n")
    };
    format!(
        "A person named a project in an AI assistant with this long text:\n\"{}\"\n{goal_line}\n\
It gets cut off in the sidebar. Give it a short name of 2 to 4 words, like a folder or app name: \
the thing being made, not the verb. Keep proper nouns and the person's own words where you can. \
No quotes, no emoji, no trailing period.\n\
Reply with only a JSON object, no other text: {{\"name\": \"2 to 4 words\"}}",
        text.trim()
    )
}

pub fn schema() -> Value {
    serde_json::json!({
        "type": "object",
        "properties": {"name": {"type": "string"}},
        "required": ["name"]
    })
}

const EXAMPLE: &str = "{\"name\": \"Breakout iPad Game\"}";

/// A name the model wrote, cleaned, or None if it isn't a usable short name.
pub fn clean(raw: &str) -> Option<String> {
    let line = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let line = line
        .trim_start_matches(|c: char| c == '-' || c == '*' || c == '#' || c.is_whitespace())
        .trim();
    // "Name: Foo" or "Short name - Foo"
    let line = match line.split_once(':') {
        Some((label, rest)) if label.split_whitespace().count() <= 2 && !rest.trim().is_empty() => {
            rest.trim()
        }
        _ => line,
    };
    let line: String = line
        .chars()
        .filter(|c| !c.is_control() && !is_emoji(*c))
        .collect();
    let s = line
        .trim_matches(|c: char| {
            c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '“' | '”' | '‘' | '’' | '*' | '_')
        })
        .trim_end_matches(['.', '!', '?', ',', ';', ':'])
        .trim();
    let words: Vec<&str> = s.split_whitespace().collect();
    if words.is_empty() || words.len() > MAX_WORDS + 1 {
        return None;
    }
    let s = words
        .iter()
        .take(MAX_WORDS)
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    if s.chars().count() > MAX_CHARS || !s.chars().any(char::is_alphanumeric) {
        return None;
    }
    if s.starts_with('{') || s.contains("\"name\"") {
        return None;
    }
    Some(capitalize(&s))
}

fn is_emoji(c: char) -> bool {
    matches!(c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0xFE0F)
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Reads the model's reply: the JSON object (through llmjson), or failing
/// that a one-line answer.
pub fn parse(reply: &str) -> Option<ShortName> {
    if let Some(v) = crate::llmjson::extract(reply, &["name"]) {
        let name =
            crate::llmjson::field(&v, "name", &["short_name", "shortName", "title", "project"])
                .and_then(Value::as_str)
                .and_then(clean);
        return name.map(|name| ShortName {
            name,
            source: "model",
        });
    }
    None
}

fn from_line(reply: &str) -> Option<ShortName> {
    let said = crate::llmjson::strip_reasoning(reply);
    let said = said.trim();
    if said.lines().filter(|l| !l.trim().is_empty()).count() > 2 {
        return None;
    }
    clean(said).map(|name| ShortName {
        name,
        source: "line",
    })
}

const FILLER: &[&str] = &[
    "a", "an", "the", "my", "our", "your", "new", "i", "we", "you", "want", "wanna", "would",
    "like", "need", "to", "let's", "lets", "let", "us", "me", "please", "help", "can", "could",
    "should", "will", "just", "it", "this", "that", "some", "project", "for", "about",
];

const VERBS: &[&str] = &[
    "build",
    "make",
    "create",
    "write",
    "ship",
    "design",
    "develop",
    "add",
    "fix",
    "plan",
    "implement",
    "set",
    "setup",
    "get",
    "start",
    "do",
    "prototype",
    "launch",
    "finish",
    "try",
    "figure",
    "work",
    "working",
    "explore",
    "research",
    "learn",
    "port",
    "rewrite",
    "refactor",
    "improve",
    "update",
    "turn",
    "put",
    "up",
    "on",
    "out",
];

/// Words that end the noun phrase a name is taken from.
const BREAKS: &[&str] = &[
    "with",
    "that",
    "which",
    "who",
    "using",
    "use",
    "so",
    "where",
    "when",
    "because",
    "and",
    "but",
    "or",
    "for",
    "to",
    "in",
    "on",
    "from",
    "by",
    "via",
    "into",
    "while",
    "than",
    "then",
    "like",
    "including",
    "plus",
    "&",
    "+",
];

fn norm(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '&' && c != '+')
        .to_lowercase()
}

/// A short name without a model: the first clause, with leading filler and
/// verbs dropped, cut at the first linking word; the last four words of it
/// when it is a long noun phrase, since the head noun comes last.
pub fn heuristic(text: &str) -> String {
    let text = text.trim();
    let clause = text
        .split(['.', ',', ';', ':', '!', '?', '(', ')', '—', '–', '\n'])
        .map(str::trim)
        .find(|c| c.split_whitespace().count() > 0)
        .unwrap_or(text);
    let clause = clause.split(" - ").next().unwrap_or(clause);
    let words: Vec<&str> = clause.split_whitespace().collect();
    let mut i = 0;
    while i < words.len() {
        let w = norm(words[i]);
        if FILLER.contains(&w.as_str()) || VERBS.contains(&w.as_str()) || w.is_empty() {
            i += 1;
        } else {
            break;
        }
    }
    let mut phrase: Vec<&str> = Vec::new();
    for w in &words[i..] {
        let n = norm(w);
        if phrase.len() >= 2 && BREAKS.contains(&n.as_str()) {
            break;
        }
        if n.is_empty() || (phrase.is_empty() && FILLER.contains(&n.as_str())) {
            continue;
        }
        phrase.push(w);
    }
    // Drop linking words left at the end ("game for").
    while phrase
        .last()
        .is_some_and(|w| BREAKS.contains(&norm(w).as_str()) || FILLER.contains(&norm(w).as_str()))
    {
        phrase.pop();
    }
    if phrase.len() > MAX_WORDS {
        phrase = phrase[phrase.len() - MAX_WORDS..].to_vec();
    }
    let mut out: String = phrase
        .iter()
        .map(|w| w.trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | '“' | '”')))
        .collect::<Vec<_>>()
        .join(" ");
    if out.is_empty() {
        out = words
            .iter()
            .take(MAX_WORDS)
            .copied()
            .collect::<Vec<_>>()
            .join(" ");
    }
    if out.chars().count() > MAX_CHARS {
        let mut cut = String::new();
        for w in out.split_whitespace() {
            if cut.chars().count() + w.chars().count() + 1 > MAX_CHARS {
                break;
            }
            if !cut.is_empty() {
                cut.push(' ');
            }
            cut.push_str(w);
        }
        out = if cut.is_empty() {
            out.chars().take(MAX_CHARS).collect()
        } else {
            cut
        };
    }
    capitalize(&out)
}

/// Proposes a short name for `text`. Never fails: with no model, or a model
/// that gives nothing usable, it falls back to [`heuristic`].
pub async fn suggest(
    state: &AppState,
    model_key: Option<&str>,
    text: &str,
    goal: &str,
) -> ShortName {
    let fallback = || ShortName {
        name: heuristic(text),
        source: "heuristic",
    };
    if !is_long(text) {
        return ShortName {
            name: text.trim().to_string(),
            source: "heuristic",
        };
    }
    let Some(model_key) = model_key.filter(|m| !m.trim().is_empty()) else {
        return fallback();
    };
    let Ok((client, name)) = state.client_for(model_key) else {
        return fallback();
    };
    let num_ctx = match crate::effective_prefs(state, model_key).await {
        Ok(p) => p.num_ctx,
        Err(_) => 4096,
    };
    match ask(&client, &name, num_ctx, text, goal).await {
        Some(s) => s,
        None => {
            eprintln!("short name: {model_key} gave nothing usable; using the heuristic");
            fallback()
        }
    }
}

/// Structured output, then one repair turn, then a bare one-line answer.
pub async fn ask(
    client: &crate::backend::Client,
    name: &str,
    num_ctx: u32,
    text: &str,
    goal: &str,
) -> Option<ShortName> {
    let first = ChatMessage::text("user", prompt(text, goal));
    let reply = ask_model(client, name, std::slice::from_ref(&first), num_ctx)
        .await
        .ok()?;
    if let Some(s) = parse(&reply) {
        return Some(s);
    }
    let said: String = crate::llmjson::strip_reasoning(&reply)
        .chars()
        .take(1_000)
        .collect();
    let turn = if said.trim().is_empty() {
        vec![first]
    } else {
        vec![
            first,
            ChatMessage::text("assistant", said),
            ChatMessage::text("user", crate::llmjson::repair_prompt(EXAMPLE)),
        ]
    };
    if let Ok(r) = ask_model(client, name, &turn, num_ctx).await
        && let Some(s) = parse(&r)
    {
        return Some(ShortName {
            source: "repaired",
            ..s
        });
    }
    from_line(&reply)
}

async fn ask_model(
    client: &crate::backend::Client,
    name: &str,
    messages: &[ChatMessage],
    num_ctx: u32,
) -> Result<String, String> {
    let budget = crate::llmjson::budget(60);
    let mut params = crate::context::GenParams {
        temperature: Some(0.2),
        think: Some(false),
        num_predict: Some(budget),
        max_tokens: budget,
        num_ctx,
        logprobs: false,
        format: Some(crate::llmjson::format_for(Some(&schema()))),
        ..crate::context::GenParams::default()
    };
    let mut tried_plain = false;
    loop {
        let cancel = AtomicBool::new(false);
        let mut text = String::new();
        let result = client
            .chat_stream(name, messages, None, &params, &cancel, |chunk| {
                if let Some(m) = chunk.message {
                    text.push_str(&m.content);
                }
                Ok(())
            })
            .await;
        match result {
            Ok(()) => return Ok(text),
            Err(e) if !tried_plain && params.format.is_some() => {
                eprintln!("short name: structured output refused ({e}); asking without it");
                params.format = None;
                tried_plain = true;
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_long_name() {
        assert!(!is_long("Breakout game"));
        assert!(!is_long("Native Mac Agent Harness"));
        assert!(is_long("Native Mac App Open Weight Agent Harness"));
        assert!(is_long("Build a browser game for my kids"));
    }

    #[test]
    fn reads_json_thinking_and_fences() {
        let s =
            parse("<think>hmm</think>```json\n{\"name\": \"Open Weight Harness.\"}\n```").unwrap();
        assert_eq!(s.name, "Open Weight Harness");
        assert_eq!(s.source, "model");
        let s = parse("{\"short_name\": \"\\\"mac agent harness\\\"\"}").unwrap();
        assert_eq!(s.name, "Mac agent harness");
        assert!(parse("{\"name\": \"\"}").is_none());
        assert!(
            parse("{\"name\": \"A name that is far too long to be any use at all here\"}")
                .is_none()
        );
    }

    #[test]
    fn reads_a_plain_line() {
        assert_eq!(
            from_line("Name: Breakout iPad Game").unwrap().name,
            "Breakout iPad Game"
        );
        assert_eq!(from_line("**Recipe Box** 🍲").unwrap().name, "Recipe Box");
        assert!(from_line("Sure! Here are a few ideas:\n1. A\n2. B\n3. C").is_none());
    }

    #[test]
    fn heuristic_shortens_sentences_and_noun_phrases() {
        assert_eq!(
            heuristic("I want to build a native Mac app that wraps open weight models"),
            "Native Mac app"
        );
        assert_eq!(
            heuristic("Native Mac App Open Weight Agent Harness"),
            "Open Weight Agent Harness"
        );
        assert_eq!(
            heuristic("Ship a browser Breakout game with 5 levels, sound and a high-score table"),
            "Browser Breakout game"
        );
        assert_eq!(
            heuristic("Let's fix the flaky login tests on CI"),
            "Flaky login tests"
        );
        assert_eq!(
            heuristic("Q3 planning: hiring, budget and roadmap"),
            "Q3 planning"
        );
        assert_eq!(heuristic("short"), "Short");
        let long =
            heuristic("Supercalifragilisticexpialidocious-antidisestablishmentarianism thing");
        assert!(long.chars().count() <= MAX_CHARS, "{long}");
    }
}
