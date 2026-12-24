//! One prompt budget per turn, scaled to the model's context window.
//!
//! Before this, each part of the system prompt had its own fixed cap in
//! characters: memory 6,000, project instructions 8,000, project files
//! 60,000, the wiki index 4,000. On a 32k window the files alone could take
//! half the room before the tools and the chat; on an 8k window the prompt
//! didn't fit at all. Now each layer gets a share of the real window, with a
//! ceiling, so a big window behaves as before and a small one stays usable.
//!
//! [`Report`] is the same plan with numbers, for the context meter on the
//! project page: what each layer would take in full, what it gets, and what
//! is left for the chat. See `docs/plan-projects-redesign.md` §6.1.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde::Serialize;

use crate::context::estimate_tokens;

/// Characters per token, the same rate `context::estimate_tokens` uses.
pub const CHARS_PER_TOKEN: usize = 4;
/// Tool definitions when no turn has measured them yet (built-in tools, no MCP).
pub const TOOLS_ESTIMATE: u32 = 4_700;
/// Below this share of the window left for the chat, the meter warns.
pub const CHAT_ROOM_WARN: f64 = 0.5;

/// A layer's share of the window, in percent, and its ceiling in tokens.
const MEMORY: (u32, u32) = (5, 4_000);
const INSTRUCTIONS: (u32, u32) = (5, 2_000);
const WIKI: (u32, u32) = (5, 3_000);
const BRIEF: (u32, u32) = (5, 1_500);
const IDEAS: (u32, u32) = (8, 2_000);
const FILES: (u32, u32) = (10, 15_000);
const LIBRARY: (u32, u32) = (10, 8_000);

/// What each layer of the system prompt may use, in characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budgets {
    pub memory: usize,
    pub instructions: usize,
    pub wiki: usize,
    pub files: usize,
    pub brief: usize,
    pub ideas: usize,
    /// Files an assistant reads with every message (shelf.rs).
    pub library: usize,
}

impl Budgets {
    pub fn for_window(num_ctx: u32) -> Self {
        let chars = |(pct, cap): (u32, u32)| {
            let tokens = (u64::from(num_ctx) * u64::from(pct) / 100).min(u64::from(cap));
            tokens as usize * CHARS_PER_TOKEN
        };
        Budgets {
            memory: chars(MEMORY),
            instructions: chars(INSTRUCTIONS),
            wiki: chars(WIKI),
            files: chars(FILES),
            brief: chars(BRIEF),
            ideas: chars(IDEAS),
            library: chars(LIBRARY),
        }
    }
}

/// The first `max` characters of `text`, cut at a line or word when one is
/// close, with a note saying how much was left out.
pub fn clip(text: &str, max: usize, what: &str) -> String {
    let total = text.chars().count();
    if total <= max {
        return text.to_string();
    }
    let note =
        format!("\n[{what} cut to fit this model's context window: {max} of {total} characters.]");
    let keep = max.saturating_sub(note.chars().count());
    let head: String = text.chars().take(keep).collect();
    let cut = head
        .rfind('\n')
        .filter(|&i| i * 4 >= head.len() * 3)
        .or_else(|| head.rfind(' ').filter(|&i| i * 10 >= head.len() * 9))
        .unwrap_or(head.len());
    format!("{}{note}", head[..cut].trim_end())
}

fn tools_seen() -> &'static Mutex<HashMap<String, u32>> {
    static SEEN: OnceLock<Mutex<HashMap<String, u32>>> = OnceLock::new();
    SEEN.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Remembers how many tokens the tool definitions took on a model's last step.
pub fn note_tools(model: &str, tokens: u32) {
    tools_seen()
        .lock()
        .unwrap()
        .insert(model.to_string(), tokens);
}

/// Tool definition tokens for a model: measured on its last step this
/// session, or an estimate. The flag says which.
pub fn tools_for(model: &str) -> (u32, bool) {
    match tools_seen().lock().unwrap().get(model) {
        Some(&n) => (n, true),
        None => (TOOLS_ESTIMATE, false),
    }
}

/// One layer of the prompt on the meter.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Layer {
    pub key: String,
    pub label: String,
    /// Tokens it takes after trimming.
    pub tokens: u32,
    /// Tokens it would take in full.
    pub full: u32,
    /// Its share of the window. `None` for layers without one (tools, harness).
    pub budget: Option<u32>,
    pub trimmed: bool,
    /// False when the number is an estimate.
    pub measured: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub model: Option<String>,
    pub window: u32,
    pub window_auto: bool,
    pub layers: Vec<Layer>,
    /// Tokens kept back for the reply.
    pub reply: u32,
    /// What is left for the conversation and tool results.
    pub chat_room: u32,
    /// Less than half the window is left for the chat.
    pub tight: bool,
}

/// One layer's text, in full and as it is sent.
pub struct Part<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub full: &'a str,
    pub sent: &'a str,
    pub budget: Option<usize>,
}

pub fn report(
    model: Option<String>,
    window: u32,
    window_auto: bool,
    tools: (u32, bool),
    parts: &[Part<'_>],
) -> Report {
    let mut layers = vec![Layer {
        key: "tools".into(),
        label: "Tools".into(),
        tokens: tools.0,
        full: tools.0,
        budget: None,
        trimmed: false,
        measured: tools.1,
    }];
    for p in parts {
        let tokens = estimate_tokens(p.sent);
        let full = estimate_tokens(p.full);
        layers.push(Layer {
            key: p.key.into(),
            label: p.label.into(),
            tokens,
            full,
            budget: p.budget.map(|c| c.div_ceil(CHARS_PER_TOKEN) as u32),
            trimmed: p.sent.chars().count() < p.full.chars().count(),
            measured: true,
        });
    }
    let reply = window.saturating_sub(crate::context::input_budget(window));
    let used: u32 = layers.iter().map(|l| l.tokens).sum();
    let chat_room = window.saturating_sub(reply).saturating_sub(used);
    let tight = f64::from(chat_room) < f64::from(window) * CHAT_ROOM_WARN;
    Report {
        model,
        window,
        window_auto,
        layers,
        reply,
        chat_room,
        tight,
    }
}

/// The meter for a project: every layer a chat in it would send to `model`.
/// Memory and the wiki are counted as they are today; the assistant's own
/// prompt and skills depend on the chat, so they are left out.
pub fn project_report(
    conn: &rusqlite::Connection,
    data_dir: &std::path::Path,
    project: &crate::projects::Project,
    model: Option<String>,
    window: u32,
    window_auto: bool,
) -> crate::error::AppResult<Report> {
    let b = Budgets::for_window(window);
    let tools = model
        .as_deref()
        .map(tools_for)
        .unwrap_or((TOOLS_ESTIMATE, false));
    let short = match model.as_deref() {
        Some(m) => crate::tuning::active(conn, m)?.short_prompt,
        None => false,
    };
    let harness = crate::agent::styled_system_prompt(
        project.workspace.as_deref(),
        project.workspace.is_none(),
        window,
        short,
    );
    let sleep = crate::dreams::prompt_note(conn, true)?;
    let memory_full =
        crate::memory::prompt_for_project(conn, &project.id, usize::MAX)?.unwrap_or_default();
    let memory_sent =
        crate::memory::prompt_for_project(conn, &project.id, b.memory)?.unwrap_or_default();
    let no_files = crate::projects::Project {
        files: Vec::new(),
        ..project.clone()
    };
    let instr_full = crate::projects::prompt_within(&no_files, usize::MAX, 0).unwrap_or_default();
    let instr_sent =
        crate::projects::prompt_within(&no_files, b.instructions, 0).unwrap_or_default();
    let files_only = crate::projects::Project {
        instructions: String::new(),
        goal: String::new(),
        ..project.clone()
    };
    let files_full = crate::projects::prompt_within(&files_only, 0, usize::MAX).unwrap_or_default();
    let files_sent = crate::projects::prompt_within(&files_only, 0, b.files).unwrap_or_default();
    let brief_text = crate::brief::read(data_dir, &project.id);
    let wiki_on = crate::wiki::enabled(conn, &project.id)?;
    let brief_full =
        crate::brief::prompt_note(&brief_text, usize::MAX, wiki_on).unwrap_or_default();
    let brief_sent = crate::brief::prompt_note(&brief_text, b.brief, wiki_on).unwrap_or_default();
    let (wiki_full, wiki_sent) = if crate::wiki::enabled(conn, &project.id)? {
        let dir = crate::wiki::dir(data_dir, &project.id)?;
        (
            crate::wiki::prompt_note_within(&dir, usize::MAX),
            crate::wiki::prompt_note_within(&dir, b.wiki),
        )
    } else {
        (String::new(), String::new())
    };
    let ideas_full =
        crate::synthesis::prompt_note(conn, &project.id, usize::MAX)?.unwrap_or_default();
    let ideas_sent = crate::synthesis::prompt_note(conn, &project.id, b.ideas)?.unwrap_or_default();
    let parts = [
        Part {
            key: "ideas",
            label: "Kept cross-project ideas",
            full: &ideas_full,
            sent: &ideas_sent,
            budget: Some(b.ideas),
        },
        Part {
            key: "harness",
            label: "Harness and folder map",
            full: &harness,
            sent: &harness,
            budget: None,
        },
        Part {
            key: "sleep",
            label: "Sleep note",
            full: &sleep,
            sent: &sleep,
            budget: None,
        },
        Part {
            key: "memory",
            label: "Your memory",
            full: &memory_full,
            sent: &memory_sent,
            budget: Some(b.memory),
        },
        Part {
            key: "instructions",
            label: "Project instructions",
            full: &instr_full,
            sent: &instr_sent,
            budget: Some(b.instructions),
        },
        Part {
            key: "brief",
            label: "Project brief",
            full: &brief_full,
            sent: &brief_sent,
            budget: Some(b.brief),
        },
        Part {
            key: "files",
            label: "Project files",
            full: &files_full,
            sent: &files_sent,
            budget: Some(b.files),
        },
        Part {
            key: "wiki",
            label: "Wiki index",
            full: &wiki_full,
            sent: &wiki_sent,
            budget: Some(b.wiki),
        },
    ];
    let parts: Vec<Part<'_>> = parts
        .into_iter()
        .filter(|p| !p.full.trim().is_empty())
        .collect();
    Ok(report(model, window, window_auto, tools, &parts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_scale_with_the_window_and_stop_at_a_ceiling() {
        let small = Budgets::for_window(8_192);
        assert_eq!(small.memory, 409 * CHARS_PER_TOKEN);
        assert_eq!(small.files, 819 * CHARS_PER_TOKEN);
        let mid = Budgets::for_window(32_768);
        assert_eq!(mid.instructions, 1_638 * CHARS_PER_TOKEN);
        assert_eq!(mid.files, 3_276 * CHARS_PER_TOKEN);
        let big = Budgets::for_window(131_072);
        // Big windows get the old ceilings back: 8,000 characters of
        // instructions now, and 60,000 of files from a 150k window up.
        assert_eq!(big.instructions, 8_000);
        assert_eq!(big.files, 13_107 * CHARS_PER_TOKEN);
        assert_eq!(Budgets::for_window(200_000).files, 60_000);
        assert_eq!(big.memory, 16_000);
    }

    #[test]
    fn clip_keeps_short_text_and_says_when_it_cut() {
        assert_eq!(clip("short", 100, "Instructions"), "short");
        let long = "word ".repeat(200);
        let cut = clip(&long, 300, "Instructions");
        assert!(cut.chars().count() <= 300, "{}", cut.len());
        assert!(cut.contains("cut to fit this model's context window: 300 of 1000"));
        assert!(!cut.contains("wor\n"), "cuts at a word");
    }

    #[test]
    fn report_counts_room_for_the_chat() {
        let full = "x".repeat(40_000);
        let sent = clip(&full, 8_000, "Files");
        let r = report(
            Some("m".into()),
            32_768,
            true,
            (4_000, false),
            &[Part {
                key: "files",
                label: "Project files",
                full: &full,
                sent: &sent,
                budget: Some(8_000),
            }],
        );
        assert_eq!(r.reply, 2_048);
        assert_eq!(r.layers.len(), 2);
        assert!(r.layers[1].trimmed);
        assert_eq!(r.layers[1].full, 10_000);
        assert_eq!(r.layers[1].budget, Some(2_000));
        assert_eq!(r.chat_room, 32_768 - 2_048 - 4_000 - r.layers[1].tokens);
        assert!(!r.tight);
        let r = report(None, 8_192, false, (4_700, true), &[]);
        assert!(r.tight);
    }

    #[test]
    fn tools_are_measured_once_seen() {
        assert_eq!(tools_for("budget-test-model"), (TOOLS_ESTIMATE, false));
        note_tools("budget-test-model", 1234);
        assert_eq!(tools_for("budget-test-model"), (1234, true));
    }

    #[test]
    fn project_report_trims_files_on_a_small_window() {
        let conn = crate::db::open_in_memory().unwrap();
        let dir = std::env::temp_dir().join(format!("oh-budget-{}", uuid::Uuid::new_v4()));
        let file = crate::attach::Attachment {
            name: "spec.md".into(),
            kind: "text".into(),
            size: 40_000,
            text: "spec ".repeat(8_000),
            pages: None,
            truncated: false,
            unpinned: false,
            mention: None,
            path: None,
        };
        let p = crate::projects::create(
            &conn,
            crate::projects::ProjectDraft {
                name: "Big".into(),
                instructions: "Be brief.".into(),
                files: vec![file],
                ..Default::default()
            },
        )
        .unwrap();
        let small = project_report(&conn, &dir, &p, Some("m".into()), 8_192, false).unwrap();
        let files = small.layers.iter().find(|l| l.key == "files").unwrap();
        assert!(files.trimmed, "{files:?}");
        assert!(
            files.tokens < 200,
            "only the note that names the file: {files:?}"
        );
        assert!(files.full > 9_000);
        assert!(small.tight);
        let big = project_report(&conn, &dir, &p, Some("m".into()), 131_072, true).unwrap();
        let files = big.layers.iter().find(|l| l.key == "files").unwrap();
        assert!(!files.trimmed);
        assert!(!big.tight);
        assert!(big.layers.iter().any(|l| l.key == "instructions"));
        assert!(!big.layers.iter().any(|l| l.key == "wiki"), "wiki off");
    }
}
