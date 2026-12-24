//! An assistant's own library: files the person gives it to work from, and
//! files it keeps for itself.
//!
//! Each assistant has a folder in the data folder, so the files are ordinary
//! files that Finder can show and a backup takes along:
//!
//! ```text
//! assistants/<assistant id>/files/        the files, under their own names
//! assistants/<assistant id>/library.json  who added each one, a note, how it is used
//! assistants/<assistant id>/text/         text read out of PDFs
//! ```
//!
//! The folder is the truth. A file dropped into `files/` in Finder joins the
//! library the next time it is read, and one taken out leaves it.
//!
//! A file is read with every message ("always") or found when it is needed
//! with `library_search` and `library_read` (library.rs), so a long guide
//! doesn't fill a small model's window. See `docs/assistant-library.md`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::attach;
use crate::error::{AppError, AppResult};

pub const SAVE_TOOL: &str = "library_save";
pub const COPY_TOOL: &str = "library_copy";
/// Tools that change something. They ask first, unlike the reading ones.
pub const TOOLS: &[&str] = &[SAVE_TOOL, COPY_TOOL];

pub const MAX_FILES: usize = 200;
const MAX_NOTE: usize = 300;
const MAX_NAME: usize = 120;
/// A new file this short is read with every message; a longer one is looked up.
const SHORT: usize = 6_000;
/// New files stop being read with every message once those reach this much.
const SHORT_TOTAL: usize = 12_000;
/// Files named in the prompt. The rest are counted; search still finds them.
const MAX_LISTED: usize = 40;
/// Passages given to an assistant that can't look things up itself.
const MAX_PASSAGES: usize = 4;

/// Two chats can use the same assistant at once.
static WRITING: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum By {
    Person,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub name: String,
    pub by: By,
    /// What it is, in the words of whoever added it.
    #[serde(default)]
    pub note: String,
    /// Read with every message, instead of looked up when needed.
    #[serde(default)]
    pub always: bool,
    /// "text" | "pdf" | "image" | "other". Only the first two have text.
    pub kind: String,
    pub size: u64,
    /// Characters of text the assistant can read; 0 when it can't read it.
    pub chars: usize,
    #[serde(default)]
    pub truncated: bool,
    /// The first line of its text.
    #[serde(default)]
    pub summary: String,
    pub added_at: String,
    /// Unix milliseconds, to notice a file changed in another app.
    modified: u64,
}

impl Item {
    pub fn readable(&self) -> bool {
        self.chars > 0
    }

    /// What it is, for a list: the note, or how it starts.
    fn about(&self) -> &str {
        if self.note.is_empty() {
            &self.summary
        } else {
            &self.note
        }
    }

    fn from(&self) -> &'static str {
        match self.by {
            By::Person => "from the person",
            By::Assistant => "kept by you",
        }
    }
}

fn err(text: impl Into<String>) -> AppError {
    AppError::Other(text.into())
}

/// One assistant's library.
pub struct Shelf {
    dir: PathBuf,
}

impl Shelf {
    pub fn of(data_dir: &Path, assistant: &str) -> AppResult<Self> {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        if assistant.is_empty() || !assistant.chars().all(plain) {
            return Err(err("unknown assistant"));
        }
        Ok(Self {
            dir: data_dir.join("assistants").join(assistant),
        })
    }

    pub fn files_dir(&self) -> PathBuf {
        self.dir.join("files")
    }

    fn index(&self) -> PathBuf {
        self.dir.join("library.json")
    }

    fn text_path(&self, name: &str) -> PathBuf {
        self.dir.join("text").join(format!("{name}.txt"))
    }

    fn saved(&self) -> Vec<Item> {
        std::fs::read_to_string(self.index())
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    fn store(&self, items: &[Item]) -> AppResult<()> {
        std::fs::create_dir_all(&self.dir)?;
        let json = serde_json::to_string_pretty(items).map_err(|e| err(e.to_string()))?;
        // Written beside it first, so a crash can't leave half a list.
        let next = self.dir.join("library.json.new");
        std::fs::write(&next, json)?;
        std::fs::rename(next, self.index())?;
        Ok(())
    }

    /// Reads a file on the shelf into an item, keeping PDF text beside it.
    fn describe(&self, name: &str, by: By) -> AppResult<Item> {
        let path = self.files_dir().join(name);
        let meta = std::fs::metadata(&path)?;
        let mut item = Item {
            name: name.to_string(),
            by,
            note: String::new(),
            always: false,
            kind: "other".into(),
            size: meta.len(),
            chars: 0,
            truncated: false,
            summary: String::new(),
            added_at: crate::db::now(),
            modified: modified(&meta),
        };
        let _ = std::fs::remove_file(self.text_path(name));
        if crate::scratch::image_mime(name).is_some() {
            item.kind = "image".into();
            return Ok(item);
        }
        if meta.len() > attach::MAX_BYTES as u64 {
            return Ok(item);
        }
        // What can't be read is kept too: it can still be handed over.
        match attach::read(name, &std::fs::read(&path)?) {
            Ok(read) => {
                if read.kind == "pdf" {
                    let to = self.text_path(name);
                    std::fs::create_dir_all(self.dir.join("text"))?;
                    std::fs::write(to, &read.text)?;
                }
                item.kind = read.kind;
                item.chars = read.text.trim().chars().count();
                item.truncated = read.truncated;
                item.summary = crate::library::summary_of(&read.text);
            }
            Err(_) if name.to_lowercase().ends_with(".pdf") => item.kind = "pdf".into(),
            Err(_) => {}
        }
        Ok(item)
    }

    /// Everything on the shelf, brought up to date with the folder.
    pub fn list(&self) -> AppResult<Vec<Item>> {
        let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        self.refresh()
    }

    fn refresh(&self) -> AppResult<Vec<Item>> {
        let entries = match std::fs::read_dir(self.files_dir()) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let saved = self.saved();
        let mut items = saved.clone();
        let mut there = HashSet::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            // `file_type` doesn't follow links, so a link out of the folder is left alone.
            let Ok(meta) = entry.metadata() else { continue };
            if name.starts_with('.') || !entry.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            there.insert(name.clone());
            match items.iter().position(|i| i.name == name) {
                Some(at)
                    if items[at].modified == modified(&meta) && items[at].size == meta.len() => {}
                Some(at) => {
                    let old = &items[at];
                    let new = self.describe(&name, old.by)?;
                    items[at] = Item {
                        note: old.note.clone(),
                        always: old.always && new.readable(),
                        added_at: old.added_at.clone(),
                        ..new
                    };
                }
                None => {
                    let mut new = self.describe(&name, By::Person)?;
                    new.always = starts_always(&new, &items);
                    items.push(new);
                }
            }
        }
        items.retain(|i| there.contains(&i.name));
        if items != saved {
            self.store(&items)?;
        }
        Ok(items)
    }

    /// Puts a file on the shelf. One with the name of a file from the same
    /// hand replaces it and keeps its note; the second value says so.
    pub fn add(&self, name: &str, bytes: &[u8], by: By, note: &str) -> AppResult<(Item, bool)> {
        let name = clean_name(name)?;
        if bytes.len() > attach::MAX_BYTES {
            return Err(err(format!(
                "{name} is larger than {} MB.",
                attach::MAX_BYTES / (1024 * 1024)
            )));
        }
        let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let mut items = self.refresh()?;
        // Mac disks ignore case, so names that differ only by case are one file.
        let same = |i: &Item, name: &str| i.name.to_lowercase() == name.to_lowercase();
        let old = items.iter().position(|i| same(i, &name));
        let (name, old) = match old {
            Some(at) if items[at].by == by => (items[at].name.clone(), Some(at)),
            Some(_) if by == By::Assistant => {
                return Err(err(format!(
                    "`{name}` came from the person, so you can't change it. Save yours under another name."
                )));
            }
            Some(_) => (free_name(&name, |n| items.iter().any(|i| same(i, n))), None),
            None => (name, None),
        };
        if old.is_none() && items.len() >= MAX_FILES {
            return Err(err(format!("A library holds up to {MAX_FILES} files.")));
        }
        std::fs::create_dir_all(self.files_dir())?;
        std::fs::write(self.files_dir().join(&name), bytes)?;
        let mut item = self.describe(&name, by)?;
        item.note = clip_note(note);
        match old {
            Some(at) => {
                if item.note.is_empty() {
                    item.note.clone_from(&items[at].note);
                }
                item.always = items[at].always && item.readable();
                items[at] = item.clone();
            }
            None => {
                item.always = by == By::Person && starts_always(&item, &items);
                items.push(item.clone());
            }
        }
        self.store(&items)?;
        Ok((item, old.is_some()))
    }

    /// Changes a file's note and whether it is read with every message.
    pub fn set(&self, name: &str, note: &str, always: bool) -> AppResult<()> {
        let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let mut items = self.refresh()?;
        let item = items
            .iter_mut()
            .find(|i| i.name == name)
            .ok_or_else(|| gone(name))?;
        item.note = clip_note(note);
        item.always = always && item.readable();
        self.store(&items)
    }

    pub fn remove(&self, name: &str) -> AppResult<()> {
        let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let mut items = self.refresh()?;
        if !items.iter().any(|i| i.name == name) {
            return Err(gone(name));
        }
        std::fs::remove_file(self.files_dir().join(name))?;
        let _ = std::fs::remove_file(self.text_path(name));
        items.retain(|i| i.name != name);
        self.store(&items)
    }

    /// Where a file on the shelf is.
    pub fn path_of(&self, name: &str) -> AppResult<PathBuf> {
        let items = self.list()?;
        let item = items
            .iter()
            .find(|i| i.name == name)
            .or_else(|| items.iter().find(|i| i.name.eq_ignore_ascii_case(name)))
            .ok_or_else(|| gone(name))?;
        Ok(self.files_dir().join(&item.name))
    }

    /// What the assistant reads of a file. Empty for one it can't read.
    pub fn text(&self, item: &Item) -> String {
        if !item.readable() {
            return String::new();
        }
        if item.kind == "pdf" {
            return std::fs::read_to_string(self.text_path(&item.name)).unwrap_or_default();
        }
        std::fs::read(self.files_dir().join(&item.name))
            .ok()
            .and_then(|bytes| attach::read(&item.name, &bytes).ok())
            .map(|a| a.text)
            .unwrap_or_default()
    }

    /// (name, text) of every file with text, for search.
    pub fn texts(&self) -> Vec<(String, String)> {
        self.list()
            .unwrap_or_default()
            .iter()
            .filter(|i| i.readable())
            .map(|i| (i.name.clone(), self.text(i)))
            .collect()
    }

    /// The assistant's part of the prompt, or `None` with an empty shelf.
    /// Files read with every message share `room` characters.
    pub fn prompt(&self, reach: Reach<'_>, room: usize) -> Option<String> {
        let items = self.list().ok()?;
        if items.is_empty() {
            return None;
        }
        let whole = fitting(&items, room);
        let mut out = String::from(
            "You have a library of your own. Files from the person show how they want this work done, so follow them where they apply. Files kept by you are notes from earlier chats; check them before you rely on them.",
        );
        for item in items.iter().filter(|i| whole.contains(&i.name)) {
            let text = self.text(item);
            out.push_str(&format!(
                "\n\n<library_file name=\"{}\" {}>\n{}\n</library_file>",
                item.name.replace('"', "'"),
                match item.by {
                    By::Person => "from=\"the person\"",
                    By::Assistant => "from=\"you\"",
                },
                text.trim()
            ));
        }
        let rest: Vec<&Item> = items.iter().filter(|i| !whole.contains(&i.name)).collect();
        if rest.is_empty() {
            return Some(out);
        }
        match reach {
            Reach::Tools { copy } => {
                out.push_str("\n\nAlso in your library.");
                if rest.iter().any(|i| i.readable()) {
                    out.push_str(" Before work one of these bears on, look in it: library_search finds passages, library_read opens a file.");
                }
                if copy {
                    out.push_str(" library_copy puts a file in this chat's folder.");
                }
                for item in rest.iter().take(MAX_LISTED) {
                    let about = item.about();
                    let colon = if about.is_empty() { "" } else { ": " };
                    let kind = match (item.readable(), item.kind.as_str()) {
                        (true, _) => "",
                        (false, "image") => ", a picture you can't see",
                        (false, _) => ", which you can't read",
                    };
                    out.push_str(&format!(
                        "\n- {} ({}{kind}){colon}{about}",
                        item.name,
                        item.from()
                    ));
                }
                if rest.len() > MAX_LISTED {
                    out.push_str(&format!(
                        "\n- and {} more that library_search finds",
                        rest.len() - MAX_LISTED
                    ));
                }
            }
            Reach::Ask(ask) => {
                let texts: Vec<(String, String)> = rest
                    .iter()
                    .filter(|i| i.readable())
                    .map(|i| (i.name.clone(), self.text(i)))
                    .collect();
                let found = crate::library::passages(&texts, ask);
                if found.is_empty() {
                    let names: Vec<&str> = rest
                        .iter()
                        .take(MAX_LISTED)
                        .map(|i| i.name.as_str())
                        .collect();
                    out.push_str(&format!(
                        "\n\nYour library also has these, which you can't open here: {}.",
                        names.join(", ")
                    ));
                } else {
                    out.push_str("\n\nPassages from other files in your library that match the last message:");
                    for passage in found.iter().take(MAX_PASSAGES) {
                        out.push_str(&format!("\n\n{passage}"));
                    }
                }
            }
        }
        Some(out)
    }
}

/// How an assistant gets at files that aren't in its prompt.
#[derive(Debug, Clone, Copy)]
pub enum Reach<'a> {
    /// It looks them up itself. `copy` is whether it may put one in the chat's folder.
    Tools { copy: bool },
    /// It has no tools here, so passages that match what was asked come along.
    Ask(&'a str),
}

/// Deletes an assistant's library, when the assistant is deleted.
pub fn forget(data_dir: &Path, assistant: &str) -> AppResult<()> {
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    match std::fs::remove_dir_all(Shelf::of(data_dir, assistant)?.dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// Which "always" files fit in `room` characters, in the order they were
/// added. One that doesn't fit is looked up like the others.
pub fn fitting(items: &[Item], room: usize) -> HashSet<String> {
    let mut left = room;
    items
        .iter()
        .filter(|i| i.always)
        .filter(|i| {
            let fits = i.chars <= left;
            if fits {
                left -= i.chars;
            }
            fits
        })
        .map(|i| i.name.clone())
        .collect()
}

fn gone(name: &str) -> AppError {
    err(format!("`{name}` isn't in the library."))
}

fn modified(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn starts_always(new: &Item, there: &[Item]) -> bool {
    let already: usize = there.iter().filter(|i| i.always).map(|i| i.chars).sum();
    new.readable() && new.chars <= SHORT && already + new.chars <= SHORT_TOTAL
}

fn clip_note(note: &str) -> String {
    let line = note.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(MAX_NOTE).collect()
}

/// A plain file name: no folders, nothing hidden, no control characters.
fn clean_name(name: &str) -> AppResult<String> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let name: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != ':')
        .collect();
    let name = name.trim().trim_start_matches('.').trim();
    if name.is_empty() {
        return Err(err("Give the file a name."));
    }
    if name.chars().count() <= MAX_NAME {
        return Ok(name.to_string());
    }
    let (stem, ext) = split_ext(name);
    let keep = MAX_NAME.saturating_sub(ext.chars().count());
    Ok(format!(
        "{}{ext}",
        stem.chars().take(keep).collect::<String>()
    ))
}

/// "guide.md" as "guide" and ".md". An ending over 10 letters isn't one.
fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(at) if at > 0 && name.len() - at <= 11 => name.split_at(at),
        _ => (name, ""),
    }
}

fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let (stem, ext) = split_ext(name);
    (2..)
        .map(|n| format!("{stem} {n}{ext}"))
        .find(|n| !taken(n))
        .unwrap_or_else(|| name.to_string())
}

/// `library_save`, and `library_copy` once there is something to copy.
pub fn tool_defs(empty: bool) -> Vec<Value> {
    let mut defs = vec![
        json!({
            "type": "function",
            "function": {
                "name": SAVE_TOOL,
                "description": "Keep a file in your own library, so you have it in later chats: a style guide you worked out together, a template, a finished piece to copy from, a logo. Give either `content` for text or `path` for a file in this chat's folder. Saving under the name of a file you kept before replaces it. Only for things that will matter again. The person approves each one.",
                "parameters": {
                    "type": "object",
                    "required": ["name", "note"],
                    "properties": {
                        "name": { "type": "string", "description": "A file name that says what it is, such as newsletter-template.md." },
                        "note": { "type": "string", "description": "One line on what it is and when to use it." },
                        "content": { "type": "string", "description": "The text to keep." },
                        "path": { "type": "string", "description": "A file in this chat's folder to keep a copy of, instead of `content`." }
                    }
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": COPY_TOOL,
                "description": "Copy a file from your own library into this chat's folder, to use it in the work: a logo, a template, a data file. Never replaces a file.",
                "parameters": {
                    "type": "object",
                    "required": ["name"],
                    "properties": {
                        "name": { "type": "string", "description": "The file's name in your library." },
                        "path": { "type": "string", "description": "Where to put it in the chat's folder. The same name when left out." }
                    }
                }
            }
        }),
    ];
    if empty {
        defs.truncate(1);
    }
    defs
}

/// Runs `library_save` or `library_copy`, once the person has allowed it.
pub fn run(shelf: &Shelf, workspace: Option<&Path>, name: &str, args: &Value) -> (bool, String) {
    let done = match name {
        SAVE_TOOL => save(shelf, workspace, args),
        COPY_TOOL => copy(shelf, workspace, args),
        _ => Err(err(format!("unknown library tool {name}."))),
    };
    match done {
        Ok(text) => (true, text),
        Err(e) => (false, format!("Error: {e}")),
    }
}

fn arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
}

fn save(shelf: &Shelf, workspace: Option<&Path>, args: &Value) -> AppResult<String> {
    let bytes = match (arg(args, "content"), arg(args, "path")) {
        (Some(text), _) => text.as_bytes().to_vec(),
        (None, Some(path)) => {
            let ws = workspace.ok_or_else(|| err("this chat has no folder to copy from."))?;
            let from = crate::tools::resolve(ws, path).map_err(err)?;
            let meta =
                std::fs::metadata(&from).map_err(|_| err(format!("`{path}` isn't there.")))?;
            if !meta.is_file() {
                return Err(err(format!("`{path}` is not a file.")));
            }
            if meta.len() > attach::MAX_BYTES as u64 {
                return Err(err(format!(
                    "`{path}` is larger than {} MB.",
                    attach::MAX_BYTES / (1024 * 1024)
                )));
            }
            std::fs::read(from)?
        }
        (None, None) => return Err(err("give `content`, or the `path` of a file to keep.")),
    };
    let name = arg(args, "name")
        .or_else(|| arg(args, "path"))
        .ok_or_else(|| err("give the file a name."))?;
    let note = arg(args, "note").unwrap_or("");
    let (item, replaced) = shelf.add(name, &bytes, By::Assistant, note)?;
    Ok(if replaced {
        format!("Replaced {} in your library.", item.name)
    } else {
        format!(
            "Kept {} in your library. You will have it in later chats.",
            item.name
        )
    })
}

fn copy(shelf: &Shelf, workspace: Option<&Path>, args: &Value) -> AppResult<String> {
    let ws = workspace.ok_or_else(|| err("this chat has no folder to copy to."))?;
    let name = arg(args, "name").ok_or_else(|| err("say which file."))?;
    let from = shelf.path_of(name)?;
    let to = arg(args, "path").unwrap_or(name);
    let target = crate::tools::resolve(ws, to).map_err(err)?;
    if let Some(folder) = target.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // `create_new` never writes over a file, even one that appears just now.
    let mut out = std::fs::File::options()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => {
                err(format!("`{to}` is already there. Give another `path`."))
            }
            _ => e.into(),
        })?;
    std::io::copy(&mut std::fs::File::open(from)?, &mut out)?;
    Ok(format!("Copied {name} to {to}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shelf() -> (PathBuf, Shelf) {
        let data = std::env::temp_dir().join(format!("oh-shelf-{}", uuid::Uuid::new_v4()));
        let shelf = Shelf::of(&data, "wren").unwrap();
        (data, shelf)
    }

    fn names(shelf: &Shelf) -> Vec<String> {
        shelf.list().unwrap().into_iter().map(|i| i.name).collect()
    }

    #[test]
    fn short_files_are_read_every_time_and_long_ones_are_looked_up() {
        let (_, s) = shelf();
        assert!(s.prompt(Reach::Ask("hi"), 10_000).is_none());
        let (style, _) = s
            .add(
                "house-style.md",
                b"# House style\nNo exclamation marks.",
                By::Person,
                "",
            )
            .unwrap();
        assert!(style.always);
        assert_eq!(style.summary, "House style");
        let long = format!(
            "Prices\n\n{}\n\nA quince costs 4 euros.",
            "Filler. ".repeat(2_000)
        );
        assert!(
            !s.add("prices.txt", long.as_bytes(), By::Person, "What we charge")
                .unwrap()
                .0
                .always
        );
        assert!(
            !s.add("logo.png", &[0x89, 0, 1], By::Person, "")
                .unwrap()
                .0
                .readable()
        );

        let p = s.prompt(Reach::Tools { copy: false }, 10_000).unwrap();
        assert!(p.contains("No exclamation marks."), "{p}");
        assert!(
            p.contains("- prices.txt (from the person): What we charge"),
            "{p}"
        );
        assert!(
            p.contains("- logo.png (from the person, a picture you can't see)"),
            "{p}"
        );
        assert!(!p.contains("Filler") && !p.contains("library_copy"));

        // Without tools, what matches the question comes along instead.
        let p = s
            .prompt(Reach::Ask("What does a quince cost?"), 10_000)
            .unwrap();
        assert!(p.contains("A quince costs 4 euros."), "{p}");
        assert!(
            !p.contains("library_search") && !p.contains("library_read"),
            "{p}"
        );
        let p = s.prompt(Reach::Ask("zebra"), 10_000).unwrap();
        assert!(p.contains("can't open here: prices.txt, logo.png"), "{p}");

        // No room for it: named, not cut.
        let p = s.prompt(Reach::Tools { copy: true }, 10).unwrap();
        assert!(
            p.contains("- house-style.md (from the person): House style"),
            "{p}"
        );
        assert!(!p.contains("No exclamation marks."));
    }

    #[test]
    fn the_same_name_replaces_only_a_file_from_the_same_hand() {
        let (_, s) = shelf();
        s.add("Guide.md", b"one", By::Person, "The guide").unwrap();
        s.set("Guide.md", "The guide", false).unwrap();
        let (item, replaced) = s.add("guide.md", b"two", By::Person, "").unwrap();
        assert!(replaced && !item.always);
        assert_eq!(
            (item.name.as_str(), item.note.as_str()),
            ("Guide.md", "The guide")
        );
        assert_eq!(s.texts(), [("Guide.md".to_string(), "two".to_string())]);
        assert!(s.add("guide.md", b"mine", By::Assistant, "").is_err());

        let (kept, _) = s.add("letter.md", b"Dear", By::Assistant, "").unwrap();
        assert!(
            !kept.always,
            "what it keeps isn't read every time by itself"
        );
        assert_eq!(
            s.add("letter.md", b"Hi", By::Person, "").unwrap().0.name,
            "letter 2.md"
        );
        assert_eq!(names(&s), ["Guide.md", "letter.md", "letter 2.md"]);
    }

    #[test]
    fn the_folder_is_the_truth() {
        let (_, s) = shelf();
        s.add("a.md", b"alpha", By::Person, "First").unwrap();
        s.add("b.md", b"beta", By::Person, "").unwrap();
        std::fs::remove_file(s.files_dir().join("b.md")).unwrap();
        std::fs::write(s.files_dir().join("a.md"), "alpha, longer").unwrap();
        std::fs::write(s.files_dir().join("dropped.txt"), "from Finder").unwrap();
        std::fs::write(s.files_dir().join(".DS_Store"), "x").unwrap();
        let items = s.list().unwrap();
        assert_eq!(names(&s), ["a.md", "dropped.txt"]);
        assert_eq!((items[0].chars, items[0].note.as_str()), (13, "First"));
        assert!(items[1].always && items[1].by == By::Person);
        s.remove("a.md").unwrap();
        assert!(s.remove("a.md").is_err());
        assert_eq!(names(&s), ["dropped.txt"]);
    }

    #[test]
    fn names_stay_inside_the_folder() {
        let (data, s) = shelf();
        assert_eq!(
            s.add("../../evil.md", b"x", By::Person, "").unwrap().0.name,
            "evil.md"
        );
        assert_eq!(
            s.add(".hidden", b"x", By::Person, "").unwrap().0.name,
            "hidden"
        );
        assert!(s.add("..", b"x", By::Person, "").is_err());
        assert!(s.remove("../library.json").is_err());
        assert!(Shelf::of(&data, "../wren").is_err() && Shelf::of(&data, "").is_err());
        let long = s
            .add(&format!("{}.md", "é".repeat(300)), b"x", By::Person, "")
            .unwrap()
            .0
            .name;
        assert!(long.chars().count() == MAX_NAME && long.ends_with(".md"));
    }

    #[test]
    fn it_keeps_files_and_hands_them_over() {
        let (data, s) = shelf();
        let ws = data.join("work");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("logo.png"), [1, 2, 3]).unwrap();
        let site = ws.join("site/logo.png");
        let run = |tool: &str, args: Value| run(&s, Some(ws.as_path()), tool, &args);
        let (ok, out) = run(
            SAVE_TOOL,
            json!({"name": "logo.png", "note": "Our logo", "path": "logo.png"}),
        );
        assert!(ok, "{out}");
        assert!(
            run(
                SAVE_TOOL,
                json!({"name": "tone.md", "note": "", "content": "Plain."})
            )
            .0
        );
        assert!(
            run(
                SAVE_TOOL,
                json!({"name": "tone.md", "note": "", "content": "Plainer."})
            )
            .1
            .starts_with("Replaced")
        );
        assert!(
            !run(
                SAVE_TOOL,
                json!({"name": "x", "path": "../wren/library.json"})
            )
            .0
        );
        assert!(!run(SAVE_TOOL, json!({"name": "x"})).0);

        assert!(
            !run(COPY_TOOL, json!({"name": "logo.png"})).0,
            "never writes over a file"
        );
        assert!(
            run(
                COPY_TOOL,
                json!({"name": "logo.png", "path": "site/logo.png"})
            )
            .0
        );
        assert_eq!(std::fs::read(site).unwrap(), [1, 2, 3]);
        assert!(!run(COPY_TOOL, json!({"name": "tone.md", "path": "../out.md"})).0);
        assert!(!run(COPY_TOOL, json!({"name": "nope.md"})).0);

        forget(&data, "wren").unwrap();
        forget(&data, "wren").unwrap();
        assert!(names(&s).is_empty());
    }
}
