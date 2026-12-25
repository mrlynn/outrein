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
    /// How the plan was read: "json", "repaired" (after one follow-up turn),
    /// "list" (from a numbered list in prose) or "goal" (written from the
    /// goal alone). For logs and tests.
    pub source: &'static str,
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
    match v {
        Value::String(s) => s.trim().to_string(),
        _ => String::new(),
    }
}

/// The shape the call asks for, sent to the server as structured output so
/// models that can be constrained always answer in it.
pub fn schema() -> Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "status": {"type": "string"},
            "facts": {"type": "array", "items": {"type": "string"}},
            "check": {"type": "string"},
            "starters": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {"title": {"type": "string"}, "brief": {"type": "string"}},
                    "required": ["title", "brief"]
                }
            }
        },
        "required": ["status", "facts", "check", "starters"]
    })
}

const EXAMPLE: &str = "{\"status\": \"...\", \"facts\": [\"...\"], \"check\": \"\", \"starters\": [{\"title\": \"...\", \"brief\": \"...\"}]}";

/// Reads the model's reply. Tolerates thinking, code fences, text around
/// the object, small JSON slips, a reply cut off part way, renamed fields
/// and a bare list of steps.
pub fn parse(text: &str) -> Option<Kickoff> {
    let v = crate::llmjson::extract(text, &["starters", "status", "steps"])?;
    from_value(&v)
}

fn from_value(v: &Value) -> Option<Kickoff> {
    use crate::llmjson::field;
    let list = match v {
        Value::Array(_) => Some(v),
        _ => field(
            v,
            "starters",
            &["steps", "first_steps", "firstSteps", "tasks", "plan"],
        ),
    };
    let starters: Vec<Starter> = list
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|s| match s {
                    Value::String(text) => Some(starter_from(String::new(), text.clone())),
                    Value::Object(_) => Some(starter_from(
                        field(s, "title", &["name", "step", "summary"])
                            .map(str_of)
                            .unwrap_or_default(),
                        field(
                            s,
                            "brief",
                            &["description", "message", "prompt", "details", "detail"],
                        )
                        .map(str_of)
                        .unwrap_or_default(),
                    )),
                    _ => None,
                })
                .filter(|s| !s.title.is_empty() && !s.brief.is_empty())
                .take(MAX_STARTERS)
                .collect()
        })
        .unwrap_or_default();
    let facts: Vec<String> = field(v, "facts", &["key_facts", "keyFacts"])
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(str_of)
                .filter(|f| !f.is_empty())
                .map(|f| f.chars().take(240).collect())
                .take(4)
                .collect()
        })
        .unwrap_or_default();
    let check = field(v, "check", &["test", "test_command", "command"])
        .map(str_of)
        .filter(|c| !c.is_empty() && c.len() < 200 && !c.contains('\n'));
    let status: String = field(v, "status", &["summary", "state"])
        .map(str_of)
        .unwrap_or_default()
        .chars()
        .take(500)
        .collect();
    if starters.is_empty() && status.is_empty() {
        return None;
    }
    Some(Kickoff {
        status,
        facts,
        check,
        starters,
        source: "json",
    })
}

/// A starter from whatever the model gave: a missing title comes from the
/// first words of the brief, a missing brief from the title.
fn starter_from(title: String, brief: String) -> Starter {
    let mut title = title.trim().trim_end_matches(['.', ':']).to_string();
    let mut brief = brief.trim().to_string();
    if title.is_empty() && !brief.is_empty() {
        title = short_title(&brief);
    }
    if brief.is_empty() && !title.is_empty() {
        brief = format!("{title}.");
    }
    Starter {
        title: title.chars().take(80).collect(),
        brief: brief.chars().take(600).collect(),
    }
}

fn short_title(text: &str) -> String {
    let first = text
        .split(['.', '!', '?', ':', ';', ','])
        .next()
        .unwrap_or(text);
    let words: Vec<&str> = first.split_whitespace().take(6).collect();
    words.join(" ")
}

/// A plan read from a prose answer's numbered or bulleted list, for a model
/// that never wrote JSON.
pub fn from_list(text: &str) -> Option<Kickoff> {
    let starters: Vec<Starter> = crate::llmjson::list_items(text)
        .into_iter()
        .map(|i| starter_from(i.title, i.body))
        .filter(|s| !s.title.is_empty() && !s.brief.is_empty())
        .take(MAX_STARTERS)
        .collect();
    if starters.is_empty() {
        return None;
    }
    Some(Kickoff {
        starters,
        source: "list",
        ..Kickoff::default()
    })
}

/// First steps written from the goal alone, for when the model's answer
/// can't be used at all. Plain but always a real place to start.
pub fn from_goal(goal: &str, has_folder_files: bool) -> Kickoff {
    let goal = goal.trim();
    let first = if has_folder_files {
        Starter {
            title: "Map the project folder".into(),
            brief: format!(
                "Look through the project folder and write a short overview: what's there, how to run it, and what's missing for this goal: {goal}"
            ),
        }
    } else {
        Starter {
            title: "Choose the stack and plan".into(),
            brief: format!(
                "Propose the simplest stack and a short plan of steps for this goal, then wait for my go-ahead: {goal}"
            ),
        }
    };
    Kickoff {
        status: "Just started.".into(),
        starters: vec![
            first,
            Starter {
                title: "Build the smallest working piece".into(),
                brief: format!(
                    "Build the smallest piece of this that runs end to end, and tell me how to try it: {goal}"
                ),
            },
        ]
        .into_iter()
        .map(|s| Starter {
            brief: s.brief.chars().take(600).collect(),
            ..s
        })
        .collect(),
        source: "goal",
        ..Kickoff::default()
    }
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
    let num_ctx = crate::effective_prefs(state, model_key).await?.num_ctx;
    let k = plan(
        &client,
        &name,
        num_ctx,
        &prompt(&project.name, goal, folder, &look),
        goal,
        !look.trim().is_empty(),
    )
    .await?;
    if k.source != "json" {
        eprintln!(
            "first steps: {model_key} gave no JSON; read the plan from: {}",
            k.source
        );
    }
    Ok(k)
}

/// Asks for the plan and never comes back empty while the model answers:
/// structured output first, then one turn asking the model to rewrite its
/// answer as JSON, then a list in its prose, then steps from the goal alone.
pub async fn plan(
    client: &crate::backend::Client,
    name: &str,
    num_ctx: u32,
    prompt: &str,
    goal: &str,
    has_folder_files: bool,
) -> AppResult<Kickoff> {
    let first = ChatMessage::text("user", prompt);
    let reply = ask_model(client, name, std::slice::from_ref(&first), num_ctx).await?;
    if let Some(k) = parse(&reply) {
        return Ok(k);
    }
    let said = crate::llmjson::strip_reasoning(&reply);
    let said: String = said.chars().take(4_000).collect();
    let repaired = if said.trim().is_empty() {
        ask_model(client, name, &[first], num_ctx).await
    } else {
        let turn = [
            first,
            ChatMessage::text("assistant", said),
            ChatMessage::text("user", crate::llmjson::repair_prompt(EXAMPLE)),
        ];
        ask_model(client, name, &turn, num_ctx).await
    };
    if let Ok(r) = &repaired
        && let Some(k) = parse(r)
    {
        return Ok(Kickoff {
            source: "repaired",
            ..k
        });
    }
    Ok(from_list(&reply)
        .or_else(|| repaired.ok().as_deref().and_then(from_list))
        .unwrap_or_else(|| from_goal(goal, has_folder_files)))
}

/// One call with structured output. If the server refuses the format, asks
/// again without it, so an older or different server still answers.
async fn ask_model(
    client: &crate::backend::Client,
    name: &str,
    messages: &[ChatMessage],
    num_ctx: u32,
) -> AppResult<String> {
    let budget = crate::llmjson::budget(900);
    let mut params = crate::context::GenParams {
        temperature: Some(0.3),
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
                eprintln!("first steps: structured output refused ({e}); asking without it");
                params.format = None;
                tried_plain = true;
            }
            Err(e) => return Err(AppError::Other(format!("The model did not answer: {e}"))),
        }
    }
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
        assert_eq!(k.starters.len(), 3, "capped at three");
        assert_eq!(
            k.starters[1].title, "x",
            "a missing title comes from the brief"
        );
        assert_eq!(k.starters[2].title, "Add sound");
    }

    #[test]
    fn rejects_replies_with_nothing_usable() {
        assert!(parse("I can't help with that").is_none());
        assert!(parse("{\"status\": \"\", \"starters\": []}").is_none());
        let k = parse("{\"status\": \"ok\", \"check\": \"npm test\\nrm -rf /\"}").unwrap();
        assert!(k.check.is_none(), "multi-line commands are dropped");
    }

    #[test]
    fn reads_renamed_fields_bare_lists_and_cut_replies() {
        let k = parse("{\"Status\": \"Empty folder.\", \"steps\": [{\"name\": \"Pick a stack\", \"description\": \"Choose Swift.\"}, \"Draw the menu bar item\"]}").unwrap();
        assert_eq!(k.status, "Empty folder.");
        assert_eq!(k.starters[0].title, "Pick a stack");
        assert_eq!(k.starters[1].title, "Draw the menu bar item");
        assert_eq!(k.starters[1].brief, "Draw the menu bar item");
        let k = parse("[{\"title\": \"A\", \"brief\": \"b\"}]").unwrap();
        assert_eq!(k.starters.len(), 1);
        // Cut off by the token limit part way through the second starter.
        let k = parse("```json\n{\"status\": \"New.\", \"facts\": [], \"check\": \"\", \"starters\": [{\"title\": \"One\", \"brief\": \"Do one.\"}, {\"title\": \"Two\", \"brief\": \"Do t").unwrap();
        assert_eq!(k.starters.len(), 2);
        assert_eq!(k.starters[1].brief, "Do t");
    }

    #[test]
    fn falls_back_to_a_list_then_to_the_goal() {
        let k = from_list("Here's a plan:\n1. Scaffold a SwiftUI menu bar app.\n2. **Read disk space**: use statfs.\n").unwrap();
        assert_eq!(k.starters[0].title, "Scaffold a SwiftUI menu bar app");
        assert_eq!(k.starters[1].title, "Read disk space");
        assert_eq!(k.starters[1].brief, "use statfs.");
        assert!(from_list("No list here.").is_none());
        let k = from_goal("Show free disk space", false);
        assert_eq!(k.starters.len(), 2);
        assert!(
            k.starters
                .iter()
                .all(|s| s.brief.contains("Show free disk space"))
        );
        assert_eq!(
            from_goal("x", true).starters[0].title,
            "Map the project folder"
        );
    }

    #[test]
    fn brief_lists_folder_facts_and_check() {
        let k = Kickoff {
            status: "Builds; no tests yet.".into(),
            facts: vec!["Uses Vite.".into()],
            check: Some("npm run build".into()),
            starters: vec![],
            source: "json",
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

    /// Against a real Ollama: `OH_LIVE_MODELS="deepseek-r1:32b qwen4:latest"
    /// cargo test --lib live_first_steps -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_first_steps() {
        let models = std::env::var("OH_LIVE_MODELS").unwrap_or_else(|_| "qwen4:latest".into());
        let goal = "Let's create a convenience utility that reports total disk space, disk space used/available and offers ways to continuously clean up common areas of large scale disk consumption. This should come with a menu bar item that displays free disk space and indicates when below a certain threshold, with a drop down menu for cleanup and utilities.";
        let client = crate::backend::Client::for_config(&crate::backend::BackendConfig {
            id: "ollama".into(),
            name: "Ollama".into(),
            kind: crate::backend::Kind::Ollama,
            base_url: std::env::var("OH_LIVE_URL")
                .unwrap_or_else(|_| "http://localhost:11434".into()),
            api_key: None,
            key_ref: None,
            enabled: true,
            builtin: true,
            auto: false,
            hosted: None,
        });
        let p = prompt(
            "Disk Space Utility",
            goal,
            Some("/Users/me/code/diskspace"),
            "",
        );
        for model in models.split_whitespace() {
            let started = std::time::Instant::now();
            let k = plan(&client, model, 8192, &p, goal, false).await.unwrap();
            println!(
                "== {model}: {} starters via {} in {:.0}s\n{:#?}",
                k.starters.len(),
                k.source,
                started.elapsed().as_secs_f32(),
                k.starters
            );
            assert!(!k.starters.is_empty(), "{model} gave no first steps");
        }
    }
}
