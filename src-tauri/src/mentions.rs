//! `@` mentions in the message box: finding files and folders by a few typed
//! letters, and reading what was picked into an [`Attachment`].
//!
//! A mention only reaches what the chat's file tools reach: the chat's own
//! folder, and the other folders it may use (`folders.rs`). What is read is
//! cut to fit the model's window ([`room`]), because a local model with an 8k
//! window can't take a long file and still have room to think. A cut file says
//! where it stops, so the model can read on with `read_file`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rusqlite::Connection;
use serde::Serialize;

use crate::attach::{self, Attachment};
use crate::error::{AppError, AppResult};
use crate::ignore::{self, Rules};
use crate::{budget, folders, index, recipes, repo_map, scratch, tools};

/// Everything mentioned in one message shares this much of the window.
const WINDOW_SHARE: usize = 40;
/// A folder is a map of names and definitions, so it needs less.
const FOLDER_SHARE: usize = 10;
const FOLDER_MAX_CHARS: usize = 8_000;

const MAX_ENTRIES: usize = 50_000;
const MAX_DEPTH: usize = 16;
const WALK_TIME: Duration = Duration::from_secs(2);
/// Typing a word asks several times, so a walk is kept for a few seconds.
const KEEP: Duration = Duration::from_secs(10);
const MAX_FILE_HITS: usize = 7;
const MAX_FOLDER_HITS: usize = 4;

/// A file or folder that matches what was typed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    /// `file` or `folder`.
    pub kind: String,
    /// The last part of the path.
    pub name: String,
    /// Relative to the chat's folder; from home or the root in another folder.
    /// A folder ends with `/`.
    pub path: String,
}

/// A folder mentions may reach, and what goes ahead of a path inside it.
#[derive(Debug, Clone)]
pub struct Root {
    dir: PathBuf,
    prefix: String,
}

/// The chat's own folder first, then the others it may use. Before a chat
/// exists, `workspace` is the folder picked for it.
pub fn roots(
    conn: &Connection,
    data_dir: &Path,
    conversation_id: Option<&str>,
    workspace: Option<&str>,
) -> AppResult<Vec<Root>> {
    let own = match conversation_id {
        Some(id) => scratch::existing(conn, data_dir, id)?,
        None => workspace.map(PathBuf::from),
    };
    let mut out: Vec<Root> = own
        .into_iter()
        .map(|dir| Root {
            dir,
            prefix: String::new(),
        })
        .collect();
    let home = folders::home();
    for dir in folders::effective(conn, conversation_id.unwrap_or_default(), data_dir)? {
        let prefix = format!("{}/", folders::display(&dir, &home).trim_end_matches('/'));
        out.push(Root { dir, prefix });
    }
    Ok(out)
}

struct Entry {
    rel: String,
    dir: bool,
}

struct Walked {
    dir: PathBuf,
    at: Instant,
    entries: Arc<Vec<Entry>>,
}

static WALKED: Mutex<Vec<Walked>> = Mutex::new(Vec::new());

fn entries(dir: &Path) -> Arc<Vec<Entry>> {
    if let Ok(mut kept) = WALKED.lock() {
        kept.retain(|w| w.at.elapsed() < KEEP);
        if let Some(w) = kept.iter().find(|w| w.dir == dir) {
            return w.entries.clone();
        }
    }
    let mut found = Vec::new();
    let mut rules = Rules::default();
    walk(dir, dir, &mut rules, 0, Instant::now(), &mut found);
    let entries = Arc::new(found);
    if let Ok(mut kept) = WALKED.lock() {
        kept.push(Walked {
            dir: dir.to_path_buf(),
            at: Instant::now(),
            entries: entries.clone(),
        });
    }
    entries
}

/// Files a mention can read. PDFs are read as text, unlike in the repo map.
fn offered(name: &str) -> bool {
    if index::secret_looking(name) || name.starts_with('.') {
        return false;
    }
    name.to_ascii_lowercase().ends_with(".pdf") || !repo_map::skip_file(name)
}

fn walk(
    root: &Path,
    dir: &Path,
    rules: &mut Rules,
    depth: usize,
    started: Instant,
    out: &mut Vec<Entry>,
) {
    let rel_dir = if dir == root {
        String::new()
    } else {
        ignore::rel_path(root, dir)
    };
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mark = rules.add_dir(dir, &rel_dir);
    let mut inside = Vec::new();
    for entry in read.filter_map(Result::ok) {
        if out.len() >= MAX_ENTRIES {
            break;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // Links are left out: they can point outside the folder.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        let rel = ignore::rel_path(root, &path);
        if kind.is_dir() {
            if repo_map::skip_dir(&name) || repo_map::is_hidden(&name) || rules.ignored(&rel, true)
            {
                continue;
            }
            out.push(Entry { rel, dir: true });
            inside.push(path);
        } else if kind.is_file() && offered(&name) && !rules.ignored(&rel, false) {
            out.push(Entry { rel, dir: false });
        }
    }
    // This level first, so a walk that runs out of time still has the top.
    for path in inside {
        if depth + 1 >= MAX_DEPTH || out.len() >= MAX_ENTRIES || started.elapsed() > WALK_TIME {
            break;
        }
        walk(root, &path, rules, depth + 1, started, out);
    }
    rules.truncate(mark);
}

/// How well `path` answers `query`; higher is better. Both are lowercase.
fn score(query: &str, path: &str) -> Option<i32> {
    let depth = path.matches('/').count() as i32;
    if query.is_empty() {
        return Some(-depth * 100);
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    let tie = -(path.len().min(200) as i32) - depth;
    let base = if name == query || path == query {
        5_000
    } else if name.starts_with(query) {
        4_000
    } else if path.starts_with(query) {
        3_500
    } else if let Some(at) = name.find(query) {
        let word = name[..at].ends_with(|c: char| !c.is_alphanumeric());
        if word { 3_000 } else { 2_500 }
    } else if path.contains(query) {
        2_000
    } else {
        // The letters in order, such as `msgbub` for MessageBubble. Letters
        // spread across a long path match by chance, so only close ones count.
        let gaps = gaps(query, name)?;
        if gaps > query.len() * 3 {
            return None;
        }
        1_000 - gaps as i32
    };
    Some(base + tie)
}

/// Letters skipped between the first and last letter of `query` in `name`.
fn gaps(query: &str, name: &str) -> Option<usize> {
    let mut wanted = query.chars().peekable();
    let mut skipped = 0;
    let mut begun = false;
    for c in name.chars() {
        match wanted.peek() {
            None => break,
            Some(w) if *w == c => {
                wanted.next();
                begun = true;
            }
            Some(_) if begun => skipped += 1,
            Some(_) => {}
        }
    }
    wanted.peek().is_none().then_some(skipped)
}

/// Files, then folders, that match `query`, the best first.
pub fn search(roots: &[Root], query: &str) -> Vec<Hit> {
    let query = query.trim().trim_start_matches("./").to_lowercase();
    let mut files: Vec<(i32, String)> = Vec::new();
    let mut dirs: Vec<(i32, String)> = Vec::new();
    for root in roots {
        for entry in entries(&root.dir).iter() {
            let path = format!("{}{}", root.prefix, entry.rel);
            let shown = if entry.dir { format!("{path}/") } else { path };
            let lower = shown.to_lowercase();
            // `src/` names the folder itself; without the slash it is a name.
            let lower = if query.ends_with('/') {
                lower.as_str()
            } else {
                lower.trim_end_matches('/')
            };
            if let Some(s) = score(&query, lower) {
                if entry.dir { &mut dirs } else { &mut files }.push((s, shown));
            }
        }
    }
    let best = |mut found: Vec<(i32, String)>, kind: &str, most: usize| -> Vec<Hit> {
        found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        found.dedup_by(|a, b| a.1 == b.1);
        found.truncate(most);
        found
            .into_iter()
            .map(|(_, path)| Hit {
                kind: kind.into(),
                name: last(&path),
                path,
            })
            .collect()
    };
    let mut out = best(files, "file", MAX_FILE_HITS);
    out.extend(best(dirs, "folder", MAX_FOLDER_HITS));
    out
}

fn last(path: &str) -> String {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(path)
        .to_string()
}

/// Characters one more mention may take, with `used` already taken by others.
pub fn room(num_ctx: u32, used: usize) -> usize {
    (num_ctx as usize * budget::CHARS_PER_TOKEN * WINDOW_SHARE / 100).saturating_sub(used)
}

fn folder_room(num_ctx: u32, room: usize) -> usize {
    (num_ctx as usize * budget::CHARS_PER_TOKEN * FOLDER_SHARE / 100)
        .min(FOLDER_MAX_CHARS)
        .min(room)
}

/// Cuts text to `room` characters, at the end of a line when there is one.
fn fit(mut a: Attachment, room: usize) -> Attachment {
    if a.text.chars().count() <= room {
        return a;
    }
    let mut cut: String = a.text.chars().take(room).collect();
    if let Some(end) = cut.rfind('\n') {
        cut.truncate(end + 1);
    }
    a.text = cut;
    a.truncated = true;
    a
}

/// Reads a mentioned file, or maps a mentioned folder.
pub fn read_path(roots: &[Root], path: &str, num_ctx: u32, used: usize) -> AppResult<Attachment> {
    let found = locate(roots, path)?;
    let shown = path.trim().trim_end_matches('/').to_string();
    let room = room(num_ctx, used);
    if found.is_dir() {
        let map = repo_map::render(&found, folder_room(num_ctx, room));
        let text = map.unwrap_or_else(|| "(No readable files in this folder.)".into());
        return Ok(Attachment {
            name: last(&shown),
            kind: "folder".into(),
            size: 0,
            text,
            pages: None,
            truncated: false,
            unpinned: false,
            mention: Some(format!("@{shown}/")),
            path: Some(format!("{shown}/")),
        });
    }
    let name = last(&shown);
    let meta = std::fs::metadata(&found)?;
    if meta.len() > attach::MAX_BYTES as u64 {
        return Err(AppError::Other(format!(
            "{name} is larger than {} MB.",
            attach::MAX_BYTES / (1024 * 1024)
        )));
    }
    let mut file = attach::read(&name, &std::fs::read(&found)?)?;
    file.mention = Some(format!("@{shown}"));
    file.path = Some(shown);
    Ok(fit(file, room))
}

/// The real path of a mention, refused when it is outside every root.
fn locate(roots: &[Root], raw: &str) -> AppResult<PathBuf> {
    let raw = raw.trim().trim_end_matches('/');
    let missing = || AppError::Other(format!("There is no `{raw}` in this chat's folders."));
    if raw.is_empty() {
        return Err(missing());
    }
    let found = if folders::is_rooted(raw) {
        let path = folders::normalize(&folders::expand(raw, &folders::home()));
        let dirs: Vec<PathBuf> = roots.iter().map(|r| r.dir.clone()).collect();
        if !folders::within(&dirs, &path) {
            return Err(AppError::Other(format!(
                "`{raw}` is outside this chat's folders."
            )));
        }
        path
    } else {
        let own = roots
            .iter()
            .find(|r| r.prefix.is_empty())
            .ok_or_else(missing)?;
        tools::resolve(&own.dir, raw).map_err(AppError::Other)?
    };
    if found.exists() {
        Ok(found)
    } else {
        Err(missing())
    }
}

/// A project's file, cut to fit.
pub fn read_project_file(
    project: &crate::projects::Project,
    name: &str,
    num_ctx: u32,
    used: usize,
) -> AppResult<Attachment> {
    let mut file = project
        .files
        .iter()
        .find(|f| f.name == name)
        .cloned()
        .ok_or_else(|| AppError::Other(format!("The project has no file named {name}.")))?;
    file.unpinned = false;
    file.mention = Some(format!("@{name}"));
    Ok(fit(file, room(num_ctx, used)))
}

/// A recipe as guidance for one chat: how it works and its stages. Nothing is
/// started, so no stage is tracked and no artifact is saved.
pub fn read_recipe(data_dir: &Path, id: &str, num_ctx: u32, used: usize) -> AppResult<Attachment> {
    let recipe = recipes::load(data_dir, None, id)?;
    if let Some(problem) = &recipe.problem {
        return Err(AppError::Other(format!(
            "{} can't be used: {problem}",
            recipe.manifest.name
        )));
    }
    let mut text = format!("{}\n", recipe.system_prompt.trim());
    for (i, stage) in recipe.manifest.stages.iter().enumerate() {
        text.push_str(&format!("\n## Step {}: {}\n", i + 1, stage.label));
        if !stage.summary.trim().is_empty() {
            text.push_str(&format!("{}\n", stage.summary.trim()));
        }
        let skill = stage
            .skill
            .as_ref()
            .and_then(|s| recipe.skills.iter().find(|(name, _)| name == s));
        if let Some((_, body)) = skill {
            text.push_str(&format!("{}\n", body.trim()));
        }
    }
    let name = recipe.manifest.name.clone();
    let file = Attachment {
        mention: Some(format!("@{name}")),
        name,
        kind: "recipe".into(),
        size: 0,
        text,
        pages: None,
        truncated: false,
        unpinned: false,
        path: None,
    };
    Ok(fit(file, room(num_ctx, used)))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("oh-mentions-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn put(&self, rel: &str, text: &str) {
            let path = self.0.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        fn roots(&self) -> Vec<Root> {
            vec![Root {
                dir: self.0.clone(),
                prefix: String::new(),
            }]
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn project() -> Tmp {
        let t = Tmp::new();
        t.put(".gitignore", "secret-notes/\n");
        t.put("README.md", "# Hello\n");
        t.put(
            "src/components/MessageBubble.tsx",
            "export function A() {}\n",
        );
        t.put("src/components/Composer.tsx", "export function B() {}\n");
        t.put("src/api.ts", "export const x = 1;\n");
        t.put("node_modules/api/api.ts", "no\n");
        t.put("secret-notes/api.md", "no\n");
        t.put(".env", "KEY=1\n");
        t.put("server.key", "no\n");
        t
    }

    fn paths(hits: &[Hit], kind: &str) -> Vec<String> {
        hits.iter()
            .filter(|h| h.kind == kind)
            .map(|h| h.path.clone())
            .collect()
    }

    #[test]
    fn finds_files_by_name_path_and_letters() {
        let t = project();
        let r = t.roots();
        assert_eq!(paths(&search(&r, "api"), "file"), ["src/api.ts"]);
        let bubble = ["src/components/MessageBubble.tsx"];
        assert_eq!(paths(&search(&r, "msgbub"), "file"), bubble);
        assert_eq!(paths(&search(&r, "components/mess"), "file"), bubble);
        assert_eq!(paths(&search(&r, "comp"), "folder"), ["src/components/"]);
        assert_eq!(
            paths(&search(&r, "comp"), "file")[0],
            "src/components/Composer.tsx"
        );
        assert!(search(&r, "zzz").is_empty());
    }

    #[test]
    fn shows_the_top_first_and_leaves_out_ignored_and_secret_files() {
        let t = project();
        let hits = search(&t.roots(), "");
        assert_eq!(hits[0].path, "README.md");
        assert_eq!(paths(&hits, "folder"), ["src/", "src/components/"]);
        for q in ["env", "key", "node_modules", "secret"] {
            assert!(search(&t.roots(), q).is_empty(), "{q}");
        }
    }

    #[test]
    fn reads_a_file_with_its_path() {
        let t = project();
        let a = read_path(&t.roots(), "src/api.ts", 8192, 0).unwrap();
        assert_eq!(a.name, "api.ts");
        assert_eq!(a.mention.as_deref(), Some("@src/api.ts"));
        let wire = attach::render(&[a], "what is x?");
        assert!(
            wire.starts_with("<file name=\"api.ts\" path=\"src/api.ts\">\nexport const x = 1;"),
            "{wire}"
        );
    }

    #[test]
    fn cuts_a_long_file_to_the_window_and_says_where_it_stops() {
        let t = project();
        t.put("long.txt", &"0123456789\n".repeat(5_000));
        let a = read_path(&t.roots(), "long.txt", 4096, 0).unwrap();
        assert!(a.truncated);
        assert!(a.text.chars().count() <= room(4096, 0));
        assert!(a.text.ends_with("0123456789\n"));
        let lines = a.text.lines().count();
        let wire = attach::render(&[a], "sum up");
        assert!(wire.contains(&format!("lines 1 to {lines}")), "{wire}");
        assert!(wire.contains(&format!("offset {}", lines + 1)));
        // What other mentions took leaves less for this one.
        let b = read_path(&t.roots(), "long.txt", 4096, 6_000).unwrap();
        assert!(b.text.chars().count() <= room(4096, 6_000));
        // Nothing left: the model still learns the file is there.
        let c = read_path(&t.roots(), "long.txt", 4096, 100_000).unwrap();
        assert_eq!(c.text, "");
        assert!(attach::render(&[c], "x").contains("offset 1"));
    }

    #[test]
    fn maps_a_folder() {
        let t = project();
        let a = read_path(&t.roots(), "src/components/", 8192, 0).unwrap();
        assert_eq!((a.kind.as_str(), a.name.as_str()), ("folder", "components"));
        assert_eq!(a.mention.as_deref(), Some("@src/components/"));
        assert!(a.text.contains("Composer.tsx"));
        let wire = attach::render(&[a], "tidy this");
        assert!(
            wire.starts_with("<folder path=\"src/components/\">"),
            "{wire}"
        );
        assert!(wire.contains("</folder>"));
    }

    #[test]
    fn stays_inside_the_chats_folders() {
        let t = project();
        let outside = Tmp::new();
        outside.put("plan.md", "the plan\n");
        let full = outside.0.join("plan.md").to_string_lossy().into_owned();
        assert!(read_path(&t.roots(), &full, 8192, 0).is_err());
        assert!(read_path(&t.roots(), "../", 8192, 0).is_err());
        assert!(read_path(&t.roots(), "nope.md", 8192, 0).is_err());
        assert!(read_path(&[], "README.md", 8192, 0).is_err());
        // Once the chat may use the folder, its files are found and read.
        let mut roots = t.roots();
        roots.push(Root {
            dir: outside.0.clone(),
            prefix: format!("{}/", outside.0.display()),
        });
        assert_eq!(paths(&search(&roots, "plan"), "file"), [full.as_str()]);
        assert_eq!(
            read_path(&roots, &full, 8192, 0).unwrap().text,
            "the plan\n"
        );
    }

    #[test]
    fn a_recipe_is_guidance_with_every_step() {
        let t = Tmp::new();
        let a = read_recipe(&t.0, "builtin.code-review", 32_768, 0).unwrap();
        assert_eq!(a.kind, "recipe");
        assert!(a.mention.as_deref().unwrap().starts_with('@'));
        assert!(a.text.contains("## Step 1:") && a.text.contains("## Step 4:"));
        let wire = attach::render(&[a], "do this");
        assert!(wire.starts_with("<recipe name="), "{wire}");
        assert!(wire.contains("not a guided run"));
        assert!(read_recipe(&t.0, "nope", 8192, 0).is_err());
    }
}
