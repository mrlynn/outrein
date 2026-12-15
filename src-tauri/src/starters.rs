//! Getting a new project going: one short model call reads the goal and a
//! quick look at the folder, and returns a first brief, the command that
//! checks the work (when one is obvious) and two or three first steps.
//!
//! The call has no tools and asks for JSON, so 8-9B models manage it. Nothing
//! starts on its own: first steps wait on the project page until the person
//! starts or dismisses them. If the model fails, the project keeps its seed
//! brief and no first steps. See `docs/plan-projects-redesign.md` §5.1.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::AppState;
use crate::error::{AppError, AppResult};
use crate::ollama::ChatMessage;
use crate::projects::Project;

pub const MAX_STARTERS: usize = 3;
const LOOK_BUDGET: usize = 3_500;
const README_CHARS: usize = 1_200;

/// One suggested first step: a title for the list, and the message a chat
/// starts with.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Starter {
    pub title: String,
    pub brief: String,
}

/// What the call proposes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Kickoff {
    pub status: String,
    pub facts: Vec<String>,
    pub check: Option<String>,
    pub starters: Vec<Starter>,
}

/// A quick look at the folder: its map, `package.json` scripts and the top
/// of the README. Empty when there is no folder.
pub fn look(folder: Option<&Path>) -> String {
    let Some(root) = folder.filter(|p| p.is_dir()) else {
        return String::new();
    };
    let mut out = String::new();
    if let Ok(pkg) = std::fs::read_to_string(root.join("package.json"))
        && let Ok(v) = serde_json::from_str::<Value>(&pkg)
        && let Some(scripts) = v["scripts"].as_object()
    {
        out.push_str("package.json scripts:\n");
        for (k, v) in scripts.iter().take(12) {
            out.push_str(&format!("- {k}: {}\n", v.as_str().unwrap_or("")));
        }
        out.push('\n');
    }
    for marker in ["Cargo.toml", "pyproject.toml", "go.mod", "Makefile"] {
        if root.join(marker).exists() {
            out.push_str(&format!("Has {marker}.\n"));
        }
    }
    for name in ["README.md", "readme.md", "README"] {
        if let Ok(text) = std::fs::read_to_string(root.join(name)) {
            let head: String = text.chars().take(README_CHARS).collect();
            out.push_str(&format!("\n{name} (start):\n{head}\n"));
            break;
        }
    }
    let used = out.chars().count();
    if let Some(map) = crate::repo_map::render(root, LOOK_BUDGET.saturating_sub(used).max(800)) {
        out.push_str(&format!("\nFolder map:\n{map}\n"));
    }
    out
}

pub fn prompt(name: &str, goal: &str, folder: Option<&str>, look: &str) -> String {
    let folder_line = match folder {
        Some(f) => format!("The project's folder: {f}\n"),
        None => "The project has no folder yet.\n".to_string(),
    };
    let look = if look.trim().is_empty() {
        String::new()
    } else {
        format!(
            "\nWhat is in the folder:\n<folder>\n{}\n</folder>\n",
            look.trim()
        )
    };
    format!(
        "A person just created a project called \"{name}\" in an AI coding and writing assistant.\n\
Their goal: {goal}\n{folder_line}{look}\n\
Plan how to start. Reply with only a JSON object, no other text:\n\
{{\"status\": \"one or two sentences on where the project stands now\",\n\
 \"facts\": [\"up to 4 short facts every later chat must know, taken from the folder (stack, where things are, how to run it)\"],\n\
 \"check\": \"the shell command that proves the work is right, such as npm test, or an empty string if none is clear\",\n\
 \"starters\": [{{\"title\": \"3 to 6 words\", \"brief\": \"the first message to send a chat that does this step, 1 to 3 sentences\"}}]}}\n\
Give 2 or 3 starters, smallest useful step first. Only state facts the folder or the goal show; never invent files or commands."
    )
}

fn str_of(v: &Value) -> String {
    v.as_str().unwrap_or("").trim().to_string()
}

/// Reads the model's reply. Tolerates thinking, code fences and text
/// around the object.
pub fn parse(text: &str) -> Option<Kickoff> {
    let text = crate::think::strip(text);
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    let v: Value = serde_json::from_str(text.get(start..=end)?).ok()?;
    let starters: Vec<Starter> = v["starters"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|s| Starter {
                    title: str_of(&s["title"]).chars().take(80).collect(),
                    brief: str_of(&s["brief"]).chars().take(600).collect(),
                })
                .filter(|s| !s.title.is_empty() && !s.brief.is_empty())
                .take(MAX_STARTERS)
                .collect()
        })
        .unwrap_or_default();
    let facts: Vec<String> = v["facts"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(str_of)
                .filter(|f| !f.is_empty())
                .map(|f| f.chars().take(240).collect())
                .take(4)
                .collect()
        })
        .unwrap_or_default();
    let check =
        Some(str_of(&v["check"])).filter(|c| !c.is_empty() && c.len() < 200 && !c.contains('\n'));
    let status: String = str_of(&v["status"]).chars().take(500).collect();
    if starters.is_empty() && status.is_empty() {
        return None;
    }
    Some(Kickoff {
        status,
        facts,
        check,
        starters,
    })
}

/// The brief a kickoff writes.
pub fn brief_text(name: &str, folder: Option<&str>, k: &Kickoff) -> String {
    let mut facts = String::new();
    if let Some(f) = folder.map(str::trim).filter(|f| !f.is_empty()) {
        facts.push_str(&format!("- The project's folder is `{f}`.\n"));
    }
    for f in &k.facts {
        facts.push_str(&format!("- {f}\n"));
    }
    if let Some(c) = &k.check {
        facts.push_str(&format!("- Check the work with `{c}`.\n"));
    }
    if facts.is_empty() {
        facts.push_str("- _None yet._\n");
    }
    let status = if k.status.is_empty() {
        "Just started."
    } else {
        k.status.as_str()
    };
    format!(
        "# {} brief\n\n## Status\n\n{status}\n\n## Key facts\n\n{facts}\n## Decisions\n\n_None yet._\n\n## Recent\n\n- Brief started from the goal and a look at the folder.\n",
        name.trim()
    )
}

/// Asks `model_key` for a kickoff for `project`.
pub async fn suggest(state: &AppState, model_key: &str, project: &Project) -> AppResult<Kickoff> {
    let folder = project.workspace.as_deref();
    let look = look(folder.map(Path::new));
    let goal = if project.goal.trim().is_empty() {
        project.instructions.trim()
    } else {
        project.goal.trim()
    };
    if goal.is_empty() {
        return Err(AppError::Other(
            "Add a goal first, so there's something to plan from.".into(),
        ));
    }
    let (client, name) = state.client_for(model_key)?;
    let message = ChatMessage::text("user", prompt(&project.name, goal, folder, &look));
    let params = crate::context::GenParams {
        temperature: Some(0.3),
        think: Some(false),
        num_predict: Some(700),
        max_tokens: 700,
        num_ctx: crate::effective_prefs(state, model_key).await?.num_ctx,
        ..crate::context::GenParams::default()
    };
    let cancel = AtomicBool::new(false);
    let mut text = String::new();
    client
        .chat_stream(&name, &[message], None, &params, &cancel, |chunk| {
            if let Some(m) = chunk.message {
                text.push_str(&m.content);
            }
            Ok(())
        })
        .await
        .map_err(|e| AppError::Other(format!("The model did not answer: {e}")))?;
    parse(&text).ok_or_else(|| {
        AppError::Other(
            "The model's answer wasn't a plan I could read. Try again, or another model.".into(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_plan_wrapped_in_thinking_and_fences() {
        let k = parse(
            "<think>let me see</think>Sure:\n```json\n{\"status\": \"A Vite app with 3 levels.\", \"facts\": [\"TypeScript + Vite\", \"\"], \"check\": \"npm test\", \"starters\": [{\"title\": \"Map the codebase\", \"brief\": \"Read src/ and write an overview page.\"}, {\"title\": \"\", \"brief\": \"x\"}, {\"title\": \"Add sound\", \"brief\": \"Add sound effects.\"}, {\"title\": \"A\", \"brief\": \"b\"}, {\"title\": \"C\", \"brief\": \"d\"}]}\n```",
        )
        .unwrap();
        assert_eq!(k.status, "A Vite app with 3 levels.");
        assert_eq!(k.facts, ["TypeScript + Vite"]);
        assert_eq!(k.check.as_deref(), Some("npm test"));
        assert_eq!(k.starters.len(), 3, "empty dropped, capped at three");
        assert_eq!(k.starters[1].title, "Add sound");
    }

    #[test]
    fn rejects_replies_with_nothing_usable() {
        assert!(parse("I can't help with that").is_none());
        assert!(parse("{\"status\": \"\", \"starters\": []}").is_none());
        let k = parse("{\"status\": \"ok\", \"check\": \"npm test\\nrm -rf /\"}").unwrap();
        assert!(k.check.is_none(), "multi-line commands are dropped");
    }

    #[test]
    fn brief_lists_folder_facts_and_check() {
        let k = Kickoff {
            status: "Builds; no tests yet.".into(),
            facts: vec!["Uses Vite.".into()],
            check: Some("npm run build".into()),
            starters: vec![],
        };
        let b = brief_text("Breakout", Some("/code/breakout"), &k);
        assert!(b.contains("Builds; no tests yet."));
        assert!(b.contains("`/code/breakout`"));
        assert!(b.contains("- Uses Vite."));
        assert!(b.contains("`npm run build`"));
        assert!(!crate::brief::is_seed(&b));
    }

    #[test]
    fn look_reads_scripts_readme_and_map() {
        let root = std::env::temp_dir().join(format!("oh-look-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(
            root.join("package.json"),
            r#"{"scripts":{"test":"vitest run","build":"vite build"}}"#,
        )
        .unwrap();
        std::fs::write(root.join("README.md"), "# Breakout\nA game.").unwrap();
        std::fs::write(root.join("src/main.ts"), "export function start() {}\n").unwrap();
        let l = look(Some(&root));
        assert!(l.contains("- test: vitest run"), "{l}");
        assert!(l.contains("A game."));
        assert!(l.contains("main.ts"), "{l}");
        assert_eq!(look(None), "");
        let p = prompt("Breakout", "Ship it", Some("/x"), &l);
        assert!(p.contains("<folder>") && p.contains("Their goal: Ship it"));
    }
}
