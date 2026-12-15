//! A project's brief: the short page every chat in the project reads first.
//!
//! The brief holds the status and the few facts and decisions every chat
//! must know (where the code is, how to check the work, what not to touch).
//! It lives in the project wiki as `pages/brief.md`, so it gets the wiki's
//! index, log and Undo, and Sleep can keep it current. Unlike other wiki
//! pages it is always in the prompt, within its share of the window
//! (`budget.rs`). See `docs/plan-projects-redesign.md` §5.4.

use std::path::Path;

use crate::error::{AppError, AppResult};

/// Where the brief lives in the project's wiki.
pub const PAGE: &str = "pages/brief.md";
const SUMMARY: &str = "Status, key facts and decisions every chat reads first";

/// The brief's text, or empty when the project has none yet.
pub fn read(data_dir: &Path, project: &str) -> String {
    crate::wiki::dir(data_dir, project)
        .ok()
        .and_then(|d| std::fs::read_to_string(d.join(PAGE)).ok())
        .unwrap_or_default()
}

#[cfg(test)]
pub fn exists(data_dir: &Path, project: &str) -> bool {
    crate::wiki::dir(data_dir, project)
        .map(|d| d.join(PAGE).exists())
        .unwrap_or(false)
}

/// Writes the brief through the wiki, so the index and log stay right.
/// The wiki must be on (its folder laid out).
pub fn write(data_dir: &Path, project: &str, text: &str) -> AppResult<()> {
    let dir = crate::wiki::dir(data_dir, project)?;
    crate::wiki::write_page(&dir, PAGE, text, SUMMARY, "", "replace").map_err(AppError::Other)?;
    Ok(())
}

/// What a new project's brief says before anything is known.
pub fn seed(name: &str, folder: Option<&str>) -> String {
    let mut facts = String::new();
    if let Some(f) = folder.map(str::trim).filter(|f| !f.is_empty()) {
        facts.push_str(&format!("- The project's folder is `{f}`.\n"));
    }
    if facts.is_empty() {
        facts.push_str("- _None yet._\n");
    }
    format!(
        "# {} brief\n\n## Status\n\nJust started.\n\n## Key facts\n\n{facts}\n## Decisions\n\n_None yet._\n\n## Recent\n\n_Nothing yet._\n",
        name.trim()
    )
}

/// True when the brief is still the untouched seed, so a suggestion may
/// replace it. Anything a person or a chat wrote is kept.
pub fn is_seed(text: &str) -> bool {
    text.contains("## Status\n\nJust started.\n") && text.contains("## Recent\n\n_Nothing yet._")
}

/// The brief's part of the system prompt, cut to `budget` characters.
/// `wiki_tools` says whether the chat can update it with `wiki_write`.
pub fn prompt_note(text: &str, budget: usize, wiki_tools: bool) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let how = if wiki_tools {
        format!(
            "This is the project's brief: what every chat in it must know. When the status or a key decision changes, or you learn a fact every later chat needs, update it with `wiki_write` on `{PAGE}` (keep it short; add new lines under \"Recent\")."
        )
    } else {
        "This is the project's brief: what every chat in it must know.".to_string()
    };
    Some(format!(
        "# Project brief\n\n{how}\n\n{}",
        crate::budget::clip(text, budget, "The brief")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_names_the_folder_and_counts_as_seed() {
        let s = seed(" Breakout ", Some("/Users/me/code/breakout"));
        assert!(s.starts_with("# Breakout brief"));
        assert!(s.contains("`/Users/me/code/breakout`"));
        assert!(is_seed(&s));
        assert!(!is_seed(&s.replace("Just started.", "Levels 1-3 work.")));
        assert!(seed("X", None).contains("_None yet._"));
    }

    #[test]
    fn note_says_how_to_update_only_with_wiki_tools() {
        assert!(prompt_note("  ", 1000, true).is_none());
        let with = prompt_note("## Status\nok", 1000, true).unwrap();
        assert!(with.contains("wiki_write"));
        let without = prompt_note("## Status\nok", 1000, false).unwrap();
        assert!(!without.contains("wiki_write"));
        let long = "fact ".repeat(500);
        let cut = prompt_note(&long, 400, true).unwrap();
        assert!(cut.contains("cut to fit"));
    }

    #[test]
    fn write_and_read_through_the_wiki() {
        let conn = crate::db::open_in_memory().unwrap();
        let data = std::env::temp_dir().join(format!("oh-brief-{}", uuid::Uuid::new_v4()));
        assert_eq!(read(&data, "p1"), "");
        assert!(!exists(&data, "p1"));
        crate::wiki::set_enabled(&conn, &data, "p1", true).unwrap();
        write(&data, "p1", &seed("P", None)).unwrap();
        assert!(exists(&data, "p1"));
        assert!(is_seed(&read(&data, "p1")));
        let index =
            std::fs::read_to_string(crate::wiki::dir(&data, "p1").unwrap().join("index.md"))
                .unwrap();
        assert!(index.contains("pages/brief.md"), "{index}");
    }
}
