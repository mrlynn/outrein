//! Which folder a goal should work on.
//!
//! A chat's own folder is not always where the code is. A project may point
//! at the wrong folder, and a chat that ran a goal still sits in that goal's
//! worktree. This module lists the folders a goal could use (the chat's, its
//! project's, and the folders the chat may use) and recommends one, from the
//! names in the goal itself and the folder names.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::Serialize;

use crate::error::AppResult;
use crate::{db, folders, goal, projects};

/// One folder a goal could work on.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FolderChoice {
    pub path: String,
    /// `chat`, `project` or `allowed`.
    pub source: String,
    /// Why it is recommended, when it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub recommended: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderChoices {
    pub choices: Vec<FolderChoice>,
    /// The chat's project, so the dialog can offer to fix its folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_folder: Option<String>,
    /// Set when the chat sits in an earlier goal's worktree: the folder that
    /// goal started from, which is offered in its place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_worktree: Option<String>,
}

/// Words that show up in error reports but name nothing in the code.
const COMMON: &[&str] = &[
    "error",
    "referenceerror",
    "typeerror",
    "syntaxerror",
    "rangeerror",
    "runtime",
    "uncaught",
    "undefined",
    "defined",
    "null",
    "function",
    "module",
    "cannot",
    "unhandled",
    "exception",
    "warning",
    "console",
    "the",
    "and",
    "with",
    "from",
    "this",
    "that",
    "fix",
    "make",
    "add",
    "test",
    "tests",
    "build",
    "page",
    "file",
    "files",
    "code",
    "app",
    "next",
    "react",
    "node",
    "http",
    "https",
    "localhost",
    "json",
    "html",
    "css",
    "line",
    "column",
    "stack",
    "trace",
    "call",
    "true",
    "false",
    "return",
    "const",
    "let",
    "var",
    "import",
    "export",
    "default",
];

/// Names from the goal that probably name something in the code:
/// `LEVELS`, `drawBall`, `ball_speed`, `game.js`.
pub fn code_terms(objective: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in objective.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.' || c == '-'))
    {
        let word = raw.trim_matches(|c: char| c == '.' || c == '-');
        if word.len() < 3 || word.len() > 60 || word.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if COMMON.contains(&word.to_ascii_lowercase().as_str()) {
            continue;
        }
        let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
        let all_caps = letters.len() >= 3 && letters.iter().all(|c| c.is_uppercase());
        let camel = word.chars().next().is_some_and(|c| c.is_lowercase())
            && word.chars().skip(1).any(|c| c.is_uppercase());
        let snake = word.contains('_') && word.chars().any(|c| c.is_alphabetic());
        let file = word.contains('.')
            && word.rsplit('.').next().is_some_and(|ext| {
                (1..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric())
            });
        // Error class names (`ReferenceError`) and Pascal words in prose are not code names.
        let error_name = word.ends_with("Error") || word.ends_with("Exception");
        if (all_caps || camel || snake || file) && !error_name && !out.iter().any(|t| t == word) {
            out.push(word.to_string());
        }
        if out.len() >= 8 {
            break;
        }
    }
    out
}

const SKIP_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    "target",
    ".next",
    "dist",
    "build",
    "out",
    ".venv",
    "venv",
    "__pycache__",
    ".turbo",
    ".cache",
    "coverage",
    "vendor",
    ".svelte-kit",
];
const SOURCE_EXTS: &[&str] = &[
    "js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte", "py", "rs", "go", "rb", "java", "kt",
    "swift", "c", "h", "cc", "cpp", "hpp", "cs", "php", "html", "css", "scss",
];
const MAX_FILES: usize = 3000;
const MAX_BYTES: u64 = 512 * 1024;

/// Which of `terms` appear in the folder's source files. The walk is capped,
/// skips dependency and build folders, and reads only source files.
pub fn terms_in(dir: &Path, terms: &[String]) -> Vec<String> {
    if terms.is_empty() {
        return Vec::new();
    }
    let mut found: HashSet<usize> = HashSet::new();
    let mut stack = vec![dir.to_path_buf()];
    let mut seen = 0usize;
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if !SKIP_DIRS.contains(&name.as_str()) && !name.starts_with('.') {
                    stack.push(e.path());
                }
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            // A file name the goal mentions counts even when it is not read.
            for (i, t) in terms.iter().enumerate() {
                if t.contains('.') && name.eq_ignore_ascii_case(t) {
                    found.insert(i);
                }
            }
            if !SOURCE_EXTS.contains(&ext.as_str()) {
                continue;
            }
            seen += 1;
            if seen > MAX_FILES {
                stack.clear();
                break;
            }
            if e.metadata().map(|m| m.len() > MAX_BYTES).unwrap_or(true) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(e.path()) else {
                continue;
            };
            for (i, t) in terms.iter().enumerate() {
                if !found.contains(&i) && contains_word(&text, t) {
                    found.insert(i);
                }
            }
            if found.len() == terms.len() {
                stack.clear();
                break;
            }
        }
    }
    let mut idx: Vec<usize> = found.into_iter().collect();
    idx.sort_unstable();
    idx.into_iter().map(|i| terms[i].clone()).collect()
}

/// `needle` in `text` as a whole word, so `LEVELS` does not match `MAX_LEVELS`.
fn contains_word(text: &str, needle: &str) -> bool {
    let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let mut start = 0;
    while let Some(pos) = text[start..].find(needle) {
        let at = start + pos;
        let before = text[..at].chars().next_back();
        let after = text[at + needle.len()..].chars().next();
        if !before.is_some_and(is_word) && !after.is_some_and(is_word) {
            return true;
        }
        start = at + needle.len();
    }
    false
}

/// Lower-case words of a name, for matching a folder name: "Breakout Game."
/// gives `breakout`, `game`.
fn name_words(name: &str) -> Vec<String> {
    name.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3)
        .map(|w| w.to_lowercase())
        .collect()
}

/// Whether the folder's name is one of the words (`~/code/breakout` for the
/// "Breakout Game." project, or `my-breakout` for "breakout").
fn name_matches(dir: &Path, words: &[String]) -> bool {
    let Some(base) = dir.file_name().map(|b| b.to_string_lossy().to_lowercase()) else {
        return false;
    };
    let parts: Vec<&str> = base
        .split(|c: char| !c.is_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect();
    words.iter().any(|w| parts.contains(&w.as_str()))
}

/// A candidate before ranking.
pub struct Candidate {
    pub path: PathBuf,
    pub source: &'static str,
}

/// Scores the candidates and marks one recommended. The first candidate is
/// the default; another wins only with a better score.
pub fn rank(
    candidates: Vec<Candidate>,
    objective: &str,
    project_name: Option<&str>,
) -> Vec<FolderChoice> {
    let terms = code_terms(objective);
    let mut words = project_name.map(name_words).unwrap_or_default();
    for w in name_words(objective) {
        if w.len() >= 4 && !words.contains(&w) && !COMMON.contains(&w.as_str()) {
            words.push(w);
        }
    }
    let scored: Vec<(u32, Option<String>)> = candidates
        .iter()
        .map(|c| {
            let hits = terms_in(&c.path, &terms);
            let named = name_matches(&c.path, &words);
            let score = hits.len() as u32 * 2 + if named { 3 } else { 0 };
            let reason = match (hits.is_empty(), named) {
                (false, _) => Some(format!(
                    "Its code mentions {}.",
                    hits.iter()
                        .map(|h| format!("`{h}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
                (true, true) => Some("Its name matches.".into()),
                (true, false) => None,
            };
            (score, reason)
        })
        .collect();
    let first = scored.first().map(|s| s.0).unwrap_or(0);
    let best = scored
        .iter()
        .enumerate()
        .filter(|(_, s)| s.0 > first)
        .max_by_key(|(i, s)| (s.0, std::cmp::Reverse(*i)))
        .map(|(i, _)| i)
        .unwrap_or(0);
    candidates
        .into_iter()
        .zip(scored)
        .enumerate()
        .map(|(i, (c, (_, reason)))| FolderChoice {
            path: c.path.display().to_string(),
            source: c.source.to_string(),
            reason: if i == best { reason } else { None },
            recommended: i == best,
        })
        .collect()
}

/// When `folder` is a goal worktree the app made, the folder that goal
/// started from. A new goal never starts inside an old goal's worktree.
pub fn origin_of_worktree(
    conn: &Connection,
    conversation_id: &str,
    folder: &Path,
) -> AppResult<Option<String>> {
    let roots = folders::app_workspace_roots();
    let Some(worktrees) = roots.first() else {
        return Ok(None);
    };
    if !folders::inside_any(folder, std::slice::from_ref(worktrees)) {
        return Ok(None);
    }
    let here = folder.display().to_string();
    let mut goals = goal::list(conn)?;
    // This chat's goals first, newest first (the list already is).
    goals.sort_by_key(|g| g.conversation_id != conversation_id);
    Ok(goals
        .into_iter()
        .find(|g| {
            g.workspace == here
                || here.starts_with(&format!("{}/", g.workspace))
                || g.workspace.starts_with(&format!("{here}/"))
        })
        .and_then(|g| g.origin)
        .filter(|o| Path::new(o).is_dir() && !folders::inside_any(Path::new(o), &roots)))
}

/// The folders a goal in this chat could work on, best first marked.
pub fn choices(
    conn: &Connection,
    conversation_id: Option<&str>,
    workspace: Option<&str>,
    objective: &str,
) -> AppResult<FolderChoices> {
    let mut cands: Vec<Candidate> = Vec::new();
    let mut seen: Vec<PathBuf> = Vec::new();
    let mut push = |cands: &mut Vec<Candidate>, p: PathBuf, source: &'static str| {
        let key = p.canonicalize().unwrap_or_else(|_| p.clone());
        if !p.is_dir() || seen.contains(&key) {
            return;
        }
        // Tool folders such as ~/.local/node are allowed for installs, not goals.
        if p.components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
        {
            return;
        }
        seen.push(key);
        cands.push(Candidate { path: p, source });
    };

    let mut left_worktree = None;
    let chat_folder = match conversation_id {
        Some(id) => db::get_workspace(conn, id)?,
        None => None,
    }
    .or_else(|| workspace.map(str::to_string));
    if let Some(ws) = &chat_folder {
        let ws_path = PathBuf::from(ws);
        match conversation_id
            .map(|id| origin_of_worktree(conn, id, &ws_path))
            .transpose()?
            .flatten()
        {
            Some(origin) => {
                left_worktree = Some(ws.clone());
                push(&mut cands, PathBuf::from(origin), "chat");
            }
            None if !folders::inside_any(&ws_path, &folders::app_workspace_roots()) => {
                push(&mut cands, ws_path, "chat")
            }
            None => {}
        }
    }
    let project = match conversation_id {
        Some(id) => projects::for_chat(conn, id)?,
        None => None,
    };
    if let Some(pf) = project.as_ref().and_then(|p| p.workspace.clone()) {
        push(&mut cands, PathBuf::from(pf), "project");
    }
    let mut others: Vec<String> = match conversation_id {
        Some(id) => folders::list_chat(conn, id)?,
        None => Vec::new(),
    };
    others.extend(folders::list_always(conn)?);
    for o in others {
        push(&mut cands, PathBuf::from(o), "allowed");
    }

    let choices = rank(cands, objective, project.as_ref().map(|p| p.name.as_str()));
    Ok(FolderChoices {
        choices,
        project_id: project.as_ref().map(|p| p.id.clone()),
        project_name: project.as_ref().map(|p| p.name.clone()),
        project_folder: project.and_then(|p| p.workspace),
        left_worktree,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_terms_pick_names_not_prose() {
        assert_eq!(
            code_terms("Runtime ReferenceError: LEVELS is not defined"),
            vec!["LEVELS"]
        );
        assert_eq!(
            code_terms("Make drawBall in game.js respect ball_speed. Fix the URL bug."),
            vec!["drawBall", "game.js", "ball_speed", "URL"]
        );
        assert!(
            code_terms("Make the CSV importer accept quoted newlines").contains(&"CSV".to_string())
        );
        assert!(code_terms("TypeError: x is undefined").is_empty());
    }

    #[test]
    fn whole_words_only() {
        assert!(contains_word("const LEVELS = [];", "LEVELS"));
        assert!(contains_word("x = LEVELS[0]", "LEVELS"));
        assert!(!contains_word("const MAX_LEVELS = 3;", "LEVELS"));
        assert!(!contains_word("LEVELSX", "LEVELS"));
    }

    fn tree(files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oh-gf-{}", uuid::Uuid::new_v4()));
        for (p, body) in files {
            let f = dir.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, body).unwrap();
        }
        dir
    }

    #[test]
    fn finds_terms_in_source_and_skips_dependencies() {
        let d = tree(&[
            (
                "lib/game.js",
                "const level = LEVELS[g.level % LEVELS.length];",
            ),
            ("node_modules/x/index.js", "drawBall()"),
        ]);
        let terms = vec![
            "LEVELS".to_string(),
            "drawBall".to_string(),
            "game.js".to_string(),
        ];
        assert_eq!(terms_in(&d, &terms), vec!["LEVELS", "game.js"]);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn recommends_the_folder_the_goal_is_about() {
        // The chat (and its project) point at the harness's own repository;
        // the game lives in ~/code/breakout.
        let base = tree(&[
            ("openharness/src/goal.rs", "fn main() {}"),
            ("breakout/lib/game.js", "const level = LEVELS[0];"),
            ("breakout/package.json", "{}"),
        ]);
        let cands = vec![
            Candidate {
                path: base.join("openharness"),
                source: "chat",
            },
            Candidate {
                path: base.join("breakout"),
                source: "allowed",
            },
        ];
        let ranked = rank(
            cands,
            "Runtime ReferenceError: LEVELS is not defined",
            Some("Breakout Game."),
        );
        assert!(!ranked[0].recommended);
        assert!(ranked[1].recommended);
        assert!(ranked[1].reason.as_deref().unwrap().contains("LEVELS"));

        // With nothing to go on, the chat's folder stays the default.
        let cands = vec![
            Candidate {
                path: base.join("openharness"),
                source: "chat",
            },
            Candidate {
                path: base.join("breakout"),
                source: "allowed",
            },
        ];
        let ranked = rank(cands, "Speed up the build", None);
        assert!(ranked[0].recommended && !ranked[1].recommended);

        // The project name alone is enough when the code says nothing.
        let cands = vec![
            Candidate {
                path: base.join("openharness"),
                source: "chat",
            },
            Candidate {
                path: base.join("breakout"),
                source: "allowed",
            },
        ];
        let ranked = rank(cands, "Add a pause screen", Some("Breakout Game."));
        assert!(ranked[1].recommended);
        assert_eq!(ranked[1].reason.as_deref(), Some("Its name matches."));
        std::fs::remove_dir_all(&base).ok();
    }
}
