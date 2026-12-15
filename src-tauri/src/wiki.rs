//! Project wikis: a folder of Markdown pages the agent reads and keeps up to
//! date, after Andrej Karpathy's "LLM wiki" idea.
//!
//! Instead of rereading raw documents in every chat, the model builds a
//! wiki as it works: it files what it learns into pages, keeps an index of
//! them, and appends to a log. A small context window then pays for the
//! index and the few pages a task needs, not for the whole history.
//!
//! Layout, under `<data dir>/wikis/<project id>/`:
//! - `SCHEMA.md`: the conventions, which the person can edit.
//! - `index.md`: one line per page, by category. `wiki_write` keeps it.
//! - `log.md`: what happened, newest last, one `## [date] kind | what` line each.
//! - `pages/`: the wiki itself, written by the model.
//! - `sources/`: raw material the person added. Never changed by the model.
//!
//! A project's wiki is off until the person starts it on the project page.

use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db;
use crate::error::{AppError, AppResult};

pub const SETTING_WIKI_PROJECTS: &str = "wiki_projects";
pub const READ_TOOL: &str = "wiki_read";
pub const SEARCH_TOOL: &str = "wiki_search";
pub const WRITE_TOOL: &str = "wiki_write";
pub const TOOLS: &[&str] = &[READ_TOOL, SEARCH_TOOL, WRITE_TOOL];

/// Longest page the model can write or read in one call, in characters.
pub const MAX_PAGE: usize = 24_000;
/// Most of the index put in the system prompt, in characters.
const INDEX_BUDGET: usize = 4_000;
/// Most of the schema put in the system prompt, in characters.
const SCHEMA_BUDGET: usize = 2_000;
/// Most lines `wiki_search` returns.
const MAX_HITS: usize = 30;
/// Largest source file kept, in characters.
const MAX_SOURCE: usize = 400_000;

pub const DEFAULT_SCHEMA: &str = "# How this wiki works\n\n\
This wiki is the project's long-term memory. The assistant writes it; the person reads it and adds sources.\n\n\
- One topic per page under `pages/`, such as `pages/architecture.md` or `pages/decisions/storage.md`. Start each page with a `# Title`.\n\
- Kinds of page: overview, concepts, components, decisions (what was decided and why), how-tos, people and sources (a summary of each file in `sources/`).\n\
- Write facts you checked, with where they came from: a file path, a source, or the chat date. Mark guesses as guesses.\n\
- When something changes, update the page instead of adding a second one. If two pages disagree, say so on both.\n\
- Link related pages with relative Markdown links, such as `[storage](decisions/storage.md)`.\n\
- Files in `sources/` are raw material. Never change them; summarise each one in `pages/sources/`.\n";

const INDEX_HEADER: &str =
    "# Wiki index\n\nEvery page, by category. `wiki_write` keeps this up to date.\n";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageInfo {
    pub path: String,
    pub title: String,
    pub summary: String,
    pub category: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WikiInfo {
    pub enabled: bool,
    pub dir: String,
    pub pages: Vec<PageInfo>,
    pub sources: Vec<String>,
    /// The latest log headings, newest first.
    pub log: Vec<String>,
    pub schema: String,
}

pub fn root(data_dir: &Path) -> PathBuf {
    data_dir.join("wikis")
}

pub fn dir(data_dir: &Path, project: &str) -> AppResult<PathBuf> {
    if project.is_empty()
        || !project
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(AppError::Other("unknown project".into()));
    }
    Ok(root(data_dir).join(project))
}

fn enabled_ids(conn: &Connection) -> AppResult<Vec<String>> {
    Ok(db::get_setting(conn, SETTING_WIKI_PROJECTS)?
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default())
}

pub fn enabled(conn: &Connection, project: &str) -> AppResult<bool> {
    Ok(enabled_ids(conn)?.iter().any(|p| p == project))
}

fn io(e: std::io::Error) -> AppError {
    AppError::Other(e.to_string())
}

/// Turns a project's wiki on or off. Turning it on lays out the folder;
/// turning it off keeps the pages.
pub fn set_enabled(conn: &Connection, data_dir: &Path, project: &str, on: bool) -> AppResult<()> {
    let dir = dir(data_dir, project)?;
    if on {
        std::fs::create_dir_all(dir.join("pages")).map_err(io)?;
        std::fs::create_dir_all(dir.join("sources")).map_err(io)?;
        if !dir.join("SCHEMA.md").exists() {
            std::fs::write(dir.join("SCHEMA.md"), DEFAULT_SCHEMA).map_err(io)?;
        }
        if !dir.join("index.md").exists() {
            std::fs::write(dir.join("index.md"), INDEX_HEADER).map_err(io)?;
        }
        if !dir.join("log.md").exists() {
            std::fs::write(dir.join("log.md"), "# Wiki log\n").map_err(io)?;
            log(&dir, "start", "wiki started")?;
        }
    }
    let mut ids = enabled_ids(conn)?;
    ids.retain(|p| p != project);
    if on {
        ids.push(project.to_string());
    }
    db::set_setting(
        conn,
        SETTING_WIKI_PROJECTS,
        &serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into()),
    )
}

/// Turns the wiki off and removes its pages, for a project that is gone.
pub fn forget(conn: &Connection, data_dir: &Path, project: &str) -> AppResult<()> {
    set_enabled(conn, data_dir, project, false)?;
    let dir = dir(data_dir, project)?;
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(io)?;
    }
    Ok(())
}

/// Starts a new project's wiki with an overview page from what the person
/// said the project is, so chats find it before anything else is filed.
pub fn seed_overview(
    conn: &Connection,
    data_dir: &Path,
    project: &str,
    name: &str,
    about: &str,
    folder: Option<&str>,
) -> AppResult<()> {
    set_enabled(conn, data_dir, project, true)?;
    let about = about.trim();
    if about.is_empty() {
        return Ok(());
    }
    let dir = dir(data_dir, project)?;
    let mut page = format!("# {}\n\n{about}\n", name.trim());
    if let Some(f) = folder.filter(|f| !f.trim().is_empty()) {
        page.push_str(&format!("\nThe project's folder is `{}`.\n", f.trim()));
    }
    page.push_str("\n_From the person, when they created the project._\n");
    write_page(
        &dir,
        "pages/overview.md",
        &page,
        "What the project is, in the person's words",
        "",
        "replace",
    )
    .map_err(AppError::Other)?;
    Ok(())
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// Appends a `## [date] kind | what` line for work done outside the wiki
/// tools, such as a Sleep night (`kind` "sleep").
pub fn log_event(dir: &Path, kind: &str, what: &str) -> AppResult<()> {
    log(dir, kind, what)
}

/// Appends `## [date] kind | what` to the log.
fn log(dir: &Path, kind: &str, what: &str) -> AppResult<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("log.md"))
        .map_err(io)?;
    writeln!(f, "\n## [{}] {kind} | {}", today(), what.replace('\n', " ")).map_err(io)
}

/// A path the model or the person may name: `index.md`, `log.md`,
/// `SCHEMA.md`, or a Markdown file under `pages/` or `sources/`.
fn clean_path(raw: &str, writable: bool) -> Result<String, String> {
    let mut p = raw.trim().trim_start_matches("./").replace('\\', "/");
    if p.is_empty() {
        return Err("Error: name a page, such as `pages/overview.md`.".into());
    }
    if p.starts_with('/') || p.split('/').any(|part| part == ".." || part.is_empty()) {
        return Err(format!("Error: `{raw}` is not a wiki path."));
    }
    let top = ["index.md", "log.md", "SCHEMA.md"];
    if !writable && top.contains(&p.as_str()) {
        return Ok(p);
    }
    if !p.starts_with("pages/") && !(!writable && p.starts_with("sources/")) {
        if writable && p.starts_with("sources/") {
            return Err("Error: files in `sources/` are the person's raw material and can't be changed. Write a summary page under `pages/sources/` instead.".into());
        }
        p = format!("pages/{p}");
    }
    if !p.ends_with(".md") {
        p.push_str(".md");
    }
    let ok = p.chars().all(|c| {
        c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '/' | '.')
    }) || p.starts_with("sources/");
    if !ok {
        return Err(format!(
            "Error: page names use lowercase letters, digits, - and _, such as `pages/how-tos/release.md`; `{raw}` doesn't."
        ));
    }
    Ok(p)
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push_str("\n…(cut)");
    out
}

fn title_of(content: &str, path: &str) -> String {
    content
        .lines()
        .find_map(|l| l.strip_prefix("# ").map(|t| t.trim().to_string()))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| {
            path.rsplit('/')
                .next()
                .unwrap_or(path)
                .trim_end_matches(".md")
                .replace(['-', '_'], " ")
        })
}

/// Reads the index into entries. Lines look like
/// `- [Title](pages/x.md) — summary` under `## Category` headings.
pub fn parse_index(text: &str) -> Vec<PageInfo> {
    let mut out = Vec::new();
    let mut category = String::from("Pages");
    for line in text.lines() {
        if let Some(c) = line.strip_prefix("## ") {
            category = c.trim().to_string();
            continue;
        }
        let Some(rest) = line.trim().strip_prefix("- [") else {
            continue;
        };
        let Some((title, rest)) = rest.split_once("](") else {
            continue;
        };
        let Some((path, rest)) = rest.split_once(')') else {
            continue;
        };
        let summary = rest
            .trim()
            .trim_start_matches(['—', '-', ':'])
            .trim()
            .to_string();
        out.push(PageInfo {
            path: path.to_string(),
            title: title.to_string(),
            summary,
            category: category.clone(),
        });
    }
    out
}

fn render_index(entries: &[PageInfo]) -> String {
    let mut sorted = entries.to_vec();
    sorted.sort_by(|a, b| {
        a.category
            .to_lowercase()
            .cmp(&b.category.to_lowercase())
            .then(a.path.cmp(&b.path))
    });
    let mut out = String::from(INDEX_HEADER);
    let mut current = String::new();
    for e in &sorted {
        if e.category != current {
            out.push_str(&format!("\n## {}\n", e.category));
            current = e.category.clone();
        }
        let summary = if e.summary.is_empty() {
            String::new()
        } else {
            format!(" — {}", e.summary)
        };
        out.push_str(&format!("- [{}]({}){summary}\n", e.title, e.path));
    }
    out
}

fn upsert_index(dir: &Path, entry: PageInfo) -> AppResult<()> {
    let text = std::fs::read_to_string(dir.join("index.md")).unwrap_or_default();
    let mut entries = parse_index(&text);
    match entries.iter_mut().find(|e| e.path == entry.path) {
        Some(e) => {
            e.title = entry.title;
            if !entry.summary.is_empty() {
                e.summary = entry.summary;
            }
            if !entry.category.is_empty() {
                e.category = entry.category;
            }
        }
        None => entries.push(PageInfo {
            category: if entry.category.is_empty() {
                "Pages".into()
            } else {
                entry.category.clone()
            },
            ..entry
        }),
    }
    std::fs::write(dir.join("index.md"), render_index(&entries)).map_err(io)
}

fn category_for(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() > 2 {
        let c = parts[1].replace(['-', '_'], " ");
        let mut chars = c.chars();
        match chars.next() {
            Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
            None => "Pages".into(),
        }
    } else {
        "Pages".into()
    }
}

/// Writes a page and updates the index and log. `mode` is `replace` or `append`.
pub fn write_page(
    dir: &Path,
    raw_path: &str,
    content: &str,
    summary: &str,
    category: &str,
    mode: &str,
) -> Result<String, String> {
    let path = clean_path(raw_path, true)?;
    if content.trim().is_empty() {
        return Err("Error: `content` is empty. Write the whole page in Markdown.".into());
    }
    if content.chars().count() > MAX_PAGE {
        return Err(format!(
            "Error: a page can be up to {MAX_PAGE} characters. Split this into smaller pages and link them."
        ));
    }
    let full = dir.join(&path);
    let existed = full.exists();
    let text = if mode == "append" && existed {
        let old = std::fs::read_to_string(&full).unwrap_or_default();
        format!("{}\n\n{}\n", old.trim_end(), content.trim())
    } else {
        format!("{}\n", content.trim())
    };
    if text.chars().count() > MAX_PAGE {
        return Err(format!(
            "Error: the page would pass {MAX_PAGE} characters. Start a new page and link to it."
        ));
    }
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Error: {e}"))?;
    }
    std::fs::write(&full, &text).map_err(|e| format!("Error: {e}"))?;
    let summary = summary.trim().replace('\n', " ");
    let category = if category.trim().is_empty() {
        if existed {
            String::new()
        } else {
            category_for(&path)
        }
    } else {
        category.trim().to_string()
    };
    upsert_index(
        dir,
        PageInfo {
            path: path.clone(),
            title: title_of(&text, &path),
            summary: summary.clone(),
            category,
        },
    )
    .map_err(|e| format!("Error: {e}"))?;
    let kind = if existed { "update" } else { "create" };
    let what = if summary.is_empty() {
        path.clone()
    } else {
        format!("{path} — {summary}")
    };
    log(dir, kind, &what).map_err(|e| format!("Error: {e}"))?;
    Ok(format!(
        "{} `{path}` and updated the index.",
        if existed { "Updated" } else { "Created" }
    ))
}

pub fn read_page(dir: &Path, raw_path: &str) -> Result<String, String> {
    let path = clean_path(raw_path, false)?;
    match std::fs::read_to_string(dir.join(&path)) {
        Ok(text) => Ok(truncate(&text, MAX_PAGE)),
        Err(_) => {
            let pages = list_pages(dir);
            Err(format!(
                "Error: `{path}` doesn't exist yet. Pages: {}. Create it with `wiki_write` if it should.",
                if pages.is_empty() {
                    "none yet".to_string()
                } else {
                    pages
                        .iter()
                        .take(40)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            ))
        }
    }
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, base, out);
        } else if path.extension().is_some_and(|e| e == "md")
            && let Ok(rel) = path.strip_prefix(base)
        {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn list_pages(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    walk(&dir.join("pages"), dir, &mut out);
    out.sort();
    out
}

fn list_sources(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    walk(&dir.join("sources"), dir, &mut out);
    out.sort();
    out
}

/// Lines in pages and sources that contain every word of the query.
pub fn search(dir: &Path, query: &str) -> String {
    let words: Vec<String> = query
        .split_whitespace()
        .map(|w| w.to_lowercase())
        .filter(|w| w.len() > 1)
        .collect();
    if words.is_empty() {
        return "Error: give some words to search for.".into();
    }
    let mut files = list_pages(dir);
    files.extend(list_sources(dir));
    let mut hits: Vec<(usize, String)> = Vec::new();
    for file in &files {
        let Ok(text) = std::fs::read_to_string(dir.join(file)) else {
            continue;
        };
        let path_score = words
            .iter()
            .filter(|w| file.to_lowercase().contains(*w))
            .count();
        for (n, line) in text.lines().enumerate() {
            let lower = line.to_lowercase();
            let score = words.iter().filter(|w| lower.contains(*w)).count();
            if score + path_score >= words.len() && score > 0 {
                let line = truncate(line.trim(), 200);
                hits.push((score + path_score, format!("{file}:{}: {line}", n + 1)));
            }
        }
    }
    hits.sort_by_key(|h| std::cmp::Reverse(h.0));
    if hits.is_empty() {
        return format!(
            "Nothing in the wiki matches `{query}`. Try other words, or read `index.md`."
        );
    }
    let total = hits.len();
    let mut out: Vec<String> = hits.into_iter().take(MAX_HITS).map(|(_, l)| l).collect();
    if total > MAX_HITS {
        out.push(format!("…and {} more lines.", total - MAX_HITS));
    }
    out.join("\n")
}

/// Copies text the person added into `sources/`, under a safe name.
pub fn add_source(dir: &Path, name: &str, text: &str) -> AppResult<String> {
    let stem = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "source".into());
    let slug: String = stem
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug = if slug.is_empty() {
        "source".into()
    } else {
        slug
    };
    std::fs::create_dir_all(dir.join("sources")).map_err(io)?;
    let mut rel = format!("sources/{slug}.md");
    let mut n = 2;
    while dir.join(&rel).exists() {
        rel = format!("sources/{slug}-{n}.md");
        n += 1;
    }
    let body = truncate(text, MAX_SOURCE);
    std::fs::write(
        dir.join(&rel),
        format!("<!-- source: {name}, added {} -->\n\n{body}\n", today()),
    )
    .map_err(io)?;
    log(dir, "source", &format!("{rel} (from {name})"))?;
    Ok(rel)
}

pub fn info(conn: &Connection, data_dir: &Path, project: &str) -> AppResult<WikiInfo> {
    let dir = dir(data_dir, project)?;
    let index = std::fs::read_to_string(dir.join("index.md")).unwrap_or_default();
    let mut pages = parse_index(&index);
    // Pages written by hand that the index doesn't list yet.
    for p in list_pages(&dir) {
        if !pages.iter().any(|e| e.path == p) {
            let text = std::fs::read_to_string(dir.join(&p)).unwrap_or_default();
            pages.push(PageInfo {
                title: title_of(&text, &p),
                category: "Not in the index".into(),
                summary: String::new(),
                path: p,
            });
        }
    }
    let log_text = std::fs::read_to_string(dir.join("log.md")).unwrap_or_default();
    let mut log: Vec<String> = log_text
        .lines()
        .filter_map(|l| l.strip_prefix("## ").map(str::to_string))
        .collect();
    log.reverse();
    log.truncate(20);
    Ok(WikiInfo {
        enabled: enabled(conn, project)?,
        dir: dir.display().to_string(),
        pages,
        sources: list_sources(&dir),
        log,
        schema: std::fs::read_to_string(dir.join("SCHEMA.md")).unwrap_or_default(),
    })
}

/// Saves a page the person edited by hand, or the schema.
pub fn save_by_person(dir: &Path, raw_path: &str, content: &str) -> AppResult<()> {
    if raw_path == "SCHEMA.md" {
        std::fs::write(dir.join("SCHEMA.md"), content).map_err(io)?;
        return log(dir, "schema", "the person edited SCHEMA.md");
    }
    write_page(dir, raw_path, content, "", "", "replace")
        .map(|_| ())
        .map_err(AppError::Other)
}

pub fn delete_page(dir: &Path, raw_path: &str) -> AppResult<()> {
    let path = clean_path(raw_path, true).map_err(AppError::Other)?;
    let _ = std::fs::remove_file(dir.join(&path));
    let index = std::fs::read_to_string(dir.join("index.md")).unwrap_or_default();
    let entries: Vec<PageInfo> = parse_index(&index)
        .into_iter()
        .filter(|e| e.path != path)
        .collect();
    std::fs::write(dir.join("index.md"), render_index(&entries)).map_err(io)?;
    log(dir, "delete", &path)
}

/// The wiki's part of the system prompt: how to use it, the schema and the index.
#[cfg(test)]
pub fn prompt_note(dir: &Path) -> String {
    prompt_note_within(dir, usize::MAX)
}

/// The same within about `budget` characters (see `budget.rs`): the how-to
/// is always sent, then the schema and the index share what is left, and a
/// cut index points the model at `index.md` and `wiki_search`.
pub fn prompt_note_within(dir: &Path, budget: usize) -> String {
    let schema = std::fs::read_to_string(dir.join("SCHEMA.md")).unwrap_or_default();
    let index = std::fs::read_to_string(dir.join("index.md")).unwrap_or_default();
    let pages = parse_index(&index).len();
    let sources = list_sources(dir);
    let mut note = String::from(
        "# Project wiki\n\nThis project keeps a wiki: Markdown pages that hold what earlier chats learned. It is your long-term memory for the project.\n\
- Before you answer a question about the project or start work on it, check the index below and read the pages that bear on it with `wiki_read`, or look with `wiki_search`. Trust the wiki over guesses. When the files or the person show a page is wrong, fix that page with `wiki_write` in the same turn.\n\
- When you learn something that will still matter later (how a part works, a decision and its reason, a fix, a fact from a source), file it with `wiki_write`: update the page that covers it, or create one. Give a one-line `summary` for the index. Do this before you finish, not instead of the task.\n\
- Keep pages short and factual, one topic each, and say where each fact came from.\n",
    );
    if !sources.is_empty() {
        note.push_str(&format!(
            "- The person added sources in `sources/` ({}). Read them with `wiki_read`; never change them.\n",
            sources.iter().take(12).cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    if !schema.trim().is_empty() && schema.trim() != DEFAULT_SCHEMA.trim() {
        note.push_str(&format!(
            "\n## The wiki's own rules (SCHEMA.md)\n\n{}\n",
            truncate(
                schema.trim(),
                SCHEMA_BUDGET.min(budget.saturating_sub(note.chars().count()) / 3)
            )
        ));
    }
    if pages == 0 {
        note.push_str(
            "\nThe wiki is empty so far. Start it as you learn things: an overview page first.\n",
        );
    } else {
        let body = index
            .lines()
            .skip_while(|l| !l.starts_with("## "))
            .collect::<Vec<_>>()
            .join("\n");
        let room = INDEX_BUDGET.min(budget.saturating_sub(note.chars().count() + 40));
        let shown = if body.chars().count() <= room {
            body
        } else {
            let mut kept = String::new();
            for line in body.lines() {
                if kept.chars().count() + line.chars().count() + 1 > room {
                    break;
                }
                kept.push_str(line);
                kept.push('\n');
            }
            format!(
                "{}…(more pages: read `index.md` or use `wiki_search`)",
                kept
            )
        };
        note.push_str(&format!("\n## Index ({pages} pages)\n\n{shown}\n"));
    }
    note
}

pub fn tool_defs() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": READ_TOOL,
                "description": "Read a page of the project wiki, such as `index.md`, `pages/overview.md` or a source in `sources/`.",
                "parameters": {
                    "type": "object",
                    "required": ["page"],
                    "properties": {
                        "page": { "type": "string", "description": "The page's path, as the index lists it" }
                    }
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": SEARCH_TOOL,
                "description": "Search the project wiki's pages and sources for lines with all of these words.",
                "parameters": {
                    "type": "object",
                    "required": ["query"],
                    "properties": {
                        "query": { "type": "string", "description": "A few words" }
                    }
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": WRITE_TOOL,
                "description": "Create or update a page of the project wiki. Updates the index and log for you.",
                "parameters": {
                    "type": "object",
                    "required": ["page", "content", "summary"],
                    "properties": {
                        "page": { "type": "string", "description": "Path under pages/, lowercase with dashes, such as `pages/decisions/storage.md`" },
                        "content": { "type": "string", "description": "The whole page in Markdown, starting with `# Title` (or, with mode append, the part to add)" },
                        "summary": { "type": "string", "description": "One line for the index: what this page covers" },
                        "category": { "type": "string", "description": "Optional index section, such as Decisions or How-tos" },
                        "mode": { "type": "string", "enum": ["replace", "append"], "description": "replace (default) writes the whole page; append adds to the end" }
                    }
                }
            }
        }),
    ]
}

/// Runs a wiki tool call for a project.
pub fn run(dir: &Path, name: &str, args: &Value) -> (bool, String) {
    let s = |k: &str| {
        args.get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let result = match name {
        READ_TOOL => read_page(dir, &s("page")),
        SEARCH_TOOL => Ok(search(dir, &s("query"))),
        WRITE_TOOL => write_page(
            dir,
            &s("page"),
            &s("content"),
            &s("summary"),
            &s("category"),
            &s("mode"),
        ),
        _ => Err(format!("Error: unknown wiki tool `{name}`.")),
    };
    match result {
        Ok(text) => (!text.starts_with("Error:"), text),
        Err(text) => (false, text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oh-wiki-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn starting_a_wiki_lays_out_the_folder_and_turns_it_on() {
        let data = temp();
        let conn = db::open_in_memory().unwrap();
        assert!(!enabled(&conn, "p1").unwrap());
        set_enabled(&conn, &data, "p1", true).unwrap();
        assert!(enabled(&conn, "p1").unwrap());
        let d = dir(&data, "p1").unwrap();
        for f in ["SCHEMA.md", "index.md", "log.md"] {
            assert!(d.join(f).is_file(), "{f}");
        }
        assert!(d.join("pages").is_dir() && d.join("sources").is_dir());
        set_enabled(&conn, &data, "p1", false).unwrap();
        assert!(!enabled(&conn, "p1").unwrap());
        assert!(d.join("index.md").is_file(), "turning off keeps the pages");
        assert!(dir(&data, "../x").is_err());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn writing_pages_keeps_the_index_and_log() {
        let data = temp();
        let conn = db::open_in_memory().unwrap();
        set_enabled(&conn, &data, "p", true).unwrap();
        let d = dir(&data, "p").unwrap();
        let (ok, msg) = run(
            &d,
            WRITE_TOOL,
            &json!({"page": "overview", "content": "# Overview\n\nA breakout game in TypeScript.", "summary": "What the project is"}),
        );
        assert!(ok, "{msg}");
        assert!(msg.contains("Created `pages/overview.md`"));
        let (ok, _) = run(
            &d,
            WRITE_TOOL,
            &json!({"page": "pages/decisions/levels.md", "content": "# Levels\n\nLEVELS is 0-based.", "summary": "How levels are numbered"}),
        );
        assert!(ok);
        // An update keeps the category and replaces the summary.
        let (ok, msg) = run(
            &d,
            WRITE_TOOL,
            &json!({"page": "pages/overview.md", "content": "# Overview\n\nA breakout game with 4 levels.", "summary": "What the project is and its levels"}),
        );
        assert!(ok && msg.starts_with("Updated"));
        let entries = parse_index(&std::fs::read_to_string(d.join("index.md")).unwrap());
        assert_eq!(entries.len(), 2);
        let levels = entries
            .iter()
            .find(|e| e.path == "pages/decisions/levels.md")
            .unwrap();
        assert_eq!(levels.category, "Decisions");
        assert_eq!(levels.title, "Levels");
        let overview = entries
            .iter()
            .find(|e| e.path == "pages/overview.md")
            .unwrap();
        assert_eq!(overview.summary, "What the project is and its levels");
        let log = std::fs::read_to_string(d.join("log.md")).unwrap();
        assert!(log.contains("] create | pages/overview.md — What the project is"));
        assert!(log.contains("] update | pages/overview.md"));

        let (ok, _) = run(
            &d,
            WRITE_TOOL,
            &json!({"page": "overview", "content": "## Later\n\nMore.", "summary": "", "mode": "append"}),
        );
        assert!(ok);
        let page = read_page(&d, "pages/overview.md").unwrap();
        assert!(page.contains("4 levels") && page.contains("## Later"));

        assert!(search(&d, "levels 0-based").contains("pages/decisions/levels.md:3"));
        assert!(search(&d, "nothinglikethis").starts_with("Nothing"));

        let note = prompt_note(&d);
        assert!(note.contains("## Index (2 pages)"));
        assert!(note.contains("[Levels](pages/decisions/levels.md)"));

        delete_page(&d, "pages/decisions/levels.md").unwrap();
        assert_eq!(info(&conn, &data, "p").unwrap().pages.len(), 1);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn paths_stay_inside_the_wiki_and_sources_are_read_only() {
        let data = temp();
        let conn = db::open_in_memory().unwrap();
        set_enabled(&conn, &data, "p", true).unwrap();
        let d = dir(&data, "p").unwrap();
        for bad in ["../../etc/passwd", "/etc/passwd", "pages/../../x.md", ""] {
            assert!(!run(&d, READ_TOOL, &json!({"page": bad})).0, "{bad}");
        }
        assert!(
            !run(
                &d,
                WRITE_TOOL,
                &json!({"page": "Pages/Big Name", "content": "x", "summary": "s"})
            )
            .0
        );
        let src = add_source(&d, "Meeting Notes.pdf", "We chose SQLite.").unwrap();
        assert_eq!(src, "sources/meeting-notes.md");
        assert_eq!(
            add_source(&d, "meeting notes.txt", "again").unwrap(),
            "sources/meeting-notes-2.md"
        );
        let (ok, text) = run(&d, READ_TOOL, &json!({"page": src}));
        assert!(ok && text.contains("We chose SQLite."));
        let (ok, text) = run(
            &d,
            WRITE_TOOL,
            &json!({"page": "sources/meeting-notes.md", "content": "x", "summary": "s"}),
        );
        assert!(!ok && text.contains("can't be changed"));
        assert!(search(&d, "sqlite").contains("sources/meeting-notes.md"));
        assert!(prompt_note(&d).contains("sources/meeting-notes.md"));
        let (ok, text) = run(&d, READ_TOOL, &json!({"page": "pages/missing.md"}));
        assert!(!ok && text.contains("doesn't exist yet"));
        let _ = std::fs::remove_dir_all(&data);
    }
}
