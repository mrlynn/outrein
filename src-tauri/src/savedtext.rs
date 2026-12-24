//! Asked for a recipe or a note, small models often save it to a file and then
//! only say that they did. The person asked to read something and gets a
//! summary. Telling the model helps, but not every time, so the turn's reply
//! also carries any such text it left out.

use std::collections::HashSet;
use std::path::Path;

/// Longer texts stay in their file, one click away.
const MAX_CHARS: usize = 8_000;
/// A reply that uses this share of the text's words has told it, perhaps
/// shortened.
const TOLD_PERCENT: usize = 60;

/// The new texts to read that a turn has saved.
#[derive(Default)]
pub struct SavedTexts {
    paths: Vec<String>,
    /// Another file was made or changed too, so the turn was work on files.
    other_edits: bool,
}

impl SavedTexts {
    /// Notes a tool call that ran.
    pub fn observe(&mut self, name: &str, args: &serde_json::Value, ok: bool, output: &str) {
        if !ok || !crate::router::is_edit(name) {
            return;
        }
        let path = args["path"].as_str().unwrap_or_default();
        if output.contains(crate::tools::PROSE_NOTE) {
            self.paths.push(path.to_string());
        } else if !self.paths.iter().any(|p| p == path) {
            self.other_edits = true;
        }
    }

    /// What to add below `reply`, or nothing: the person asked for a file, the
    /// reply already tells it, or several files make it a piece of work.
    pub fn footer(&self, asked: &str, reply: &str, workspace: Option<&Path>) -> String {
        let ([path], Some(ws)) = (self.paths.as_slice(), workspace) else {
            return String::new();
        };
        if self.other_edits || asks_for_a_file(asked) {
            return String::new();
        }
        // From disk, in case the model changed it after saving it.
        let Some(text) = crate::tools::resolve(ws, path)
            .ok()
            .and_then(|file| std::fs::read_to_string(file).ok())
        else {
            return String::new();
        };
        let text = text.trim();
        if text.is_empty() || text.chars().count() > MAX_CHARS || is_told(text, reply) {
            return String::new();
        }
        let shown = if path.to_ascii_lowercase().ends_with(".md") {
            text.to_string()
        } else {
            // Plain text keeps its lines when the chat reads it as Markdown.
            text.lines()
                .map(str::trim_end)
                .collect::<Vec<_>>()
                .join("  \n")
        };
        format!("\n\n---\n\n{shown}")
    }
}

fn words(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn is_told(text: &str, reply: &str) -> bool {
    let (text, reply) = (words(text), words(reply));
    text.intersection(&reply).count() * 100 >= text.len() * TOLD_PERCENT
}

fn asks_for_a_file(asked: &str) -> bool {
    const SIGNS: &[&str] = &[
        "file", "files", "save", "folder", "document", "readme", "md", "txt", "disk",
    ];
    let asked = words(asked);
    SIGNS.iter().any(|sign| asked.contains(*sign))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOTE: &str = "Hi team,\n\nFrom October 13, our weekly meeting moves from Fridays to Tuesdays. Same time, same place. Tell me if that doesn't work for you.\n\nThanks,\nTomas";
    const ASKED: &str = "Help me write a short, friendly note to my team about moving our weekly meeting. Sign it from Tomas.";
    const SUMMED_UP: &str = "I've created a short, friendly 47-word note about moving the weekly meeting from Fridays to Tuesdays starting October 13, signed from Tomas. It's saved as team_note.txt in the scratch folder.";

    fn saved(files: &[(&str, &str)]) -> (std::path::PathBuf, SavedTexts) {
        let ws = std::env::temp_dir().join(format!("outrein-saved-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&ws).unwrap();
        let mut texts = SavedTexts::default();
        for (path, text) in files {
            std::fs::write(ws.join(path), text).unwrap();
            let output = format!("Wrote 9 bytes to {path}{}", crate::tools::PROSE_NOTE);
            texts.observe("write_file", &json!({ "path": path }), true, &output);
        }
        (ws, texts)
    }

    #[test]
    fn a_text_that_is_only_summed_up_is_shown() {
        let (ws, texts) = saved(&[("team_note.txt", NOTE)]);
        let footer = texts.footer(ASKED, SUMMED_UP, Some(&ws));
        assert!(footer.contains("Same time, same place."), "{footer}");
        assert!(footer.ends_with("Thanks,  \nTomas"), "{footer}");
        // Told already, word for word or nearly.
        let told = format!("Here it is:\n\n{NOTE}");
        assert_eq!(texts.footer(ASKED, &told, Some(&ws)), "");
        let _ = std::fs::remove_dir_all(ws);
    }

    #[test]
    fn a_file_that_was_asked_for_stays_a_file() {
        let (ws, texts) = saved(&[("shopping.txt", NOTE)]);
        for asked in [
            "Make a file called shopping.txt with a note.",
            "Write the note and save it",
        ] {
            assert_eq!(texts.footer(asked, "Done.", Some(&ws)), "", "{asked}");
        }
        let _ = std::fs::remove_dir_all(ws);
    }

    #[test]
    fn notes_left_beside_other_work_stay_in_their_file() {
        let (ws, mut texts) = saved(&[("CHANGES.md", NOTE)]);
        let edit = json!({ "path": "CHANGES.md" });
        texts.observe("search_replace", &edit, true, "Replaced 1 match");
        assert_ne!(texts.footer("Fix the bug", "Done.", Some(&ws)), "");
        let edit = json!({ "path": "app.py" });
        texts.observe("search_replace", &edit, true, "Replaced 1 match");
        assert_eq!(texts.footer("Fix the bug", "Done.", Some(&ws)), "");
        let _ = std::fs::remove_dir_all(ws);
    }

    #[test]
    fn long_texts_and_several_files_are_left_in_place() {
        let long = "word salad ".repeat(1_000);
        let (ws, texts) = saved(&[("essay.md", &long)]);
        assert_eq!(texts.footer(ASKED, "Done.", Some(&ws)), "");
        let _ = std::fs::remove_dir_all(ws);
        let (ws, texts) = saved(&[("a.md", NOTE), ("b.md", NOTE)]);
        assert_eq!(texts.footer(ASKED, "Done.", Some(&ws)), "");
        let _ = std::fs::remove_dir_all(ws);
    }
}
