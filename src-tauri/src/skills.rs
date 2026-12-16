//! Skills: folders of instructions a model loads only when a task needs them.
//!
//! A skill is a folder with a `SKILL.md` whose front matter gives a `name` and
//! a one-line `description`, the same layout other agents use. The system
//! prompt lists only the names and descriptions, so a small context window
//! pays a line per skill instead of every instruction. The model calls
//! `load_skill` to read one in full, and can read the other files in its
//! folder the same way. Typing `/name` in the composer loads a skill for that
//! message, so skills double as custom slash commands.
//!
//! Skills come from the app's library (`<data dir>/skills`) and from the
//! chat's workspace (`.outrein/skills`, `.agents/skills`, `.claude/skills`),
//! and from skill packs installed from GitHub (`<data dir>/skillpacks`, see
//! `skillpacks.rs`). A workspace skill replaces a library skill with the same
//! name, and a library skill replaces a pack skill. Skills and commands of
//! enabled plugins (`plugins.rs`) come last.
//!
//! Each skill is either `auto` (listed in the system prompt, so the model can
//! pick it) or `manual` (only `/name` loads it). Pack skills start manual, so
//! a pack of sixty skills doesn't fill a small model's context with sixty
//! descriptions.

use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::Serialize;
use serde_json::{Value, json};

use crate::db;
use crate::error::{AppError, AppResult};

pub const LOAD_SKILL_TOOL: &str = "load_skill";
pub const SETTING_SKILLS_ENABLED: &str = "skills_enabled";
pub const SETTING_SKILLS_DISABLED: &str = "skills_disabled";
/// JSON map of skill name to `auto` or `manual`, for skills set by hand.
pub const SETTING_SKILLS_INVOCATION: &str = "skills_invocation";
pub const AUTO: &str = "auto";
pub const MANUAL: &str = "manual";
/// Workspace folders searched for skills, in order of precedence.
pub const WORKSPACE_DIRS: &[&str] = &[
    ".outrein/skills",
    // The folder name from before the rename from OpenHarness.
    ".openharness/skills",
    ".agents/skills",
    ".claude/skills",
];
/// Longest skill body handed to a model, in characters.
pub const MAX_BODY_CHARS: usize = 20_000;
/// Longest description shown in the catalog, in characters.
const MAX_DESCRIPTION_CHARS: usize = 300;
/// Most skills read from one place, so a stray folder cannot flood the prompt.
const MAX_SKILLS: usize = 64;
/// Most skills read from one installed pack. Pack skills start manual, so
/// they cost nothing in the prompt until switched to auto.
const MAX_PACK_SKILLS: usize = 256;
/// Most extra files listed for one skill.
const MAX_FILES: usize = 60;
const MAX_NAME_CHARS: usize = 48;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    pub name: String,
    pub description: String,
    /// `library`, `workspace`, `pack` or `plugin`.
    pub source: String,
    pub dir: String,
    /// Files in the folder besides SKILL.md, relative to it.
    pub files: Vec<String>,
    pub enabled: bool,
    /// `auto`: listed in the system prompt. `manual`: only `/name` loads it.
    pub invocation: String,
    /// The installed pack's id, for pack skills.
    pub pack: Option<String>,
    /// The installed plugin's id, for plugin skills and commands.
    #[serde(default)]
    pub plugin: Option<String>,
    /// What may not work as its author meant, for a skill written for
    /// another agent. Shown in Settings.
    pub notes: Vec<String>,
    #[serde(skip)]
    pub body: String,
    /// Tools the front matter's `allowed-tools` names.
    #[serde(skip)]
    pub tools: Vec<String>,
    /// The author set `disable-model-invocation: true`.
    #[serde(skip)]
    pub manual_by_author: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSettings {
    pub enabled: bool,
    pub library_dir: String,
    pub skills: Vec<Skill>,
    pub packs: Vec<crate::skillpacks::PackManifest>,
}

pub fn library_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("skills")
}

/// The master switch for the catalog and `load_skill`. On by default: with no
/// skill folders there is nothing to offer, so it changes nothing until the
/// user adds one. Slash commands work whatever it says.
pub fn enabled(conn: &Connection) -> AppResult<bool> {
    Ok(db::get_setting(conn, SETTING_SKILLS_ENABLED)?.as_deref() != Some("false"))
}

pub fn set_enabled(conn: &Connection, on: bool) -> AppResult<()> {
    db::set_setting(
        conn,
        SETTING_SKILLS_ENABLED,
        if on { "true" } else { "false" },
    )
}

fn disabled(conn: &Connection) -> AppResult<Vec<String>> {
    Ok(db::get_setting(conn, SETTING_SKILLS_DISABLED)?
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default())
}

pub fn set_skill_enabled(conn: &Connection, name: &str, on: bool) -> AppResult<()> {
    let mut off = disabled(conn)?;
    off.retain(|n| n != name);
    if !on {
        off.push(name.to_string());
    }
    off.sort();
    db::set_setting(
        conn,
        SETTING_SKILLS_DISABLED,
        &serde_json::to_string(&off).unwrap_or_else(|_| "[]".into()),
    )
}

fn invocations(conn: &Connection) -> AppResult<std::collections::HashMap<String, String>> {
    Ok(db::get_setting(conn, SETTING_SKILLS_INVOCATION)?
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default())
}

/// Sets whether the model may pick a skill by itself (`auto`) or only `/name`
/// loads it (`manual`).
pub fn set_invocation(conn: &Connection, name: &str, mode: &str) -> AppResult<()> {
    if mode != AUTO && mode != MANUAL {
        return Err(AppError::Other(format!("unknown skill mode `{mode}`")));
    }
    let mut map = invocations(conn)?;
    map.insert(name.to_string(), mode.to_string());
    db::set_setting(
        conn,
        SETTING_SKILLS_INVOCATION,
        &serde_json::to_string(&map).unwrap_or_else(|_| "{}".into()),
    )
}

/// Every skill found, with its on/off state and mode. Workspace skills come
/// first, then the library, then installed packs.
pub fn discover(
    conn: &Connection,
    data_dir: &Path,
    workspace: Option<&Path>,
) -> AppResult<Vec<Skill>> {
    let off = disabled(conn)?;
    let modes = invocations(conn)?;
    let mut found: Vec<Skill> = Vec::new();
    if let Some(ws) = workspace {
        for rel in WORKSPACE_DIRS {
            scan(&ws.join(rel), "workspace", &mut found);
        }
    }
    scan(&library_dir(data_dir), "library", &mut found);
    for pack in crate::skillpacks::list(data_dir) {
        let before = found.len();
        scan_limit(
            &crate::skillpacks::pack_dir(data_dir, &pack.id),
            "pack",
            &mut found,
            MAX_PACK_SKILLS,
        );
        for skill in &mut found[before..] {
            skill.pack = Some(pack.id.clone());
        }
    }
    for skill in crate::plugins::skills(data_dir) {
        if !found.iter().any(|s| s.name == skill.name) {
            found.push(skill);
        }
    }
    for skill in &mut found {
        skill.enabled = !off.contains(&skill.name);
        skill.invocation = match modes.get(&skill.name) {
            Some(mode) => mode.clone(),
            None if skill.manual_by_author
                || skill.source == "pack"
                || skill.source == "plugin" =>
            {
                MANUAL.into()
            }
            None => AUTO.into(),
        };
    }
    Ok(found)
}

pub fn settings(
    conn: &Connection,
    data_dir: &Path,
    workspace: Option<&Path>,
) -> AppResult<SkillSettings> {
    Ok(SkillSettings {
        enabled: enabled(conn)?,
        library_dir: library_dir(data_dir).display().to_string(),
        skills: discover(conn, data_dir, workspace)?,
        packs: crate::skillpacks::list(data_dir),
    })
}

/// Adds the skills in `root/*/SKILL.md` that are not already in `found`.
fn scan(root: &Path, source: &str, found: &mut Vec<Skill>) {
    scan_limit(root, source, found, MAX_SKILLS)
}

fn scan_limit(root: &Path, source: &str, found: &mut Vec<Skill>, max: usize) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    let mut added = 0;
    for dir in dirs {
        if added >= max {
            break;
        }
        let Some(skill) = read_skill(&dir, source) else {
            continue;
        };
        if found.iter().any(|s| s.name == skill.name) {
            continue;
        }
        found.push(skill);
        added += 1;
    }
}

pub(crate) fn read_skill(dir: &Path, source: &str) -> Option<Skill> {
    let text = std::fs::read_to_string(dir.join("SKILL.md")).ok()?;
    let folder = dir.file_name()?.to_string_lossy().to_string();
    let (meta, body) = parse(&text);
    let name = normalize_name(meta.name.as_deref().unwrap_or(&folder))?;
    let description = meta
        .description
        .filter(|d| !d.is_empty())
        .or_else(|| {
            body.lines()
                .map(|l| l.trim().trim_start_matches('#').trim())
                .find(|l| !l.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| format!("The {name} skill"));
    let files = list_files(dir);
    let body = body.trim().to_string();
    let notes = crate::skillpacks::compat(&body, &meta.tools, &files).notes;
    Some(Skill {
        name,
        description: truncate(&description, MAX_DESCRIPTION_CHARS),
        source: source.into(),
        dir: dir.display().to_string(),
        files,
        enabled: true,
        invocation: AUTO.into(),
        pack: None,
        plugin: None,
        notes,
        body,
        tools: meta.tools,
        manual_by_author: meta.manual,
    })
}

/// Lowercase letters, digits, `-` and `_`, so it can be typed after `/`.
pub(crate) fn normalize_name(raw: &str) -> Option<String> {
    let name: String = raw
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c == ' ' { '-' } else { c })
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-' || *c == '_')
        .take(MAX_NAME_CHARS)
        .collect();
    (!name.is_empty()).then_some(name)
}

#[derive(Default)]
pub(crate) struct Meta {
    pub name: Option<String>,
    pub description: Option<String>,
    /// `allowed-tools`, as a list or a comma-separated line.
    pub tools: Vec<String>,
    /// `disable-model-invocation: true`.
    pub manual: bool,
    /// `model`, in an agent file: `haiku`, `sonnet`, `opus`, `inherit` or a model id.
    pub model: Option<String>,
}

/// Splits YAML front matter from the body. Reads `name`, `description`
/// (one line, or a `|` / `>` block), `allowed-tools` and
/// `disable-model-invocation`; anything else is ignored.
pub(crate) fn parse(text: &str) -> (Meta, &str) {
    let text = text.trim_start_matches('\u{feff}');
    let Some(rest) = text.strip_prefix("---") else {
        return (Meta::default(), text);
    };
    let Some(end) = rest.find("\n---") else {
        return (Meta::default(), text);
    };
    let front = &rest[..end];
    let body = rest[end + 4..].trim_start_matches(['-']);
    let mut meta = Meta::default();
    let lines: Vec<&str> = front.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        if line.starts_with([' ', '\t']) {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        // Indented lines that follow belong to this key.
        let mut block: Vec<&str> = Vec::new();
        while i < lines.len() && (lines[i].starts_with([' ', '\t']) || lines[i].trim().is_empty()) {
            block.push(lines[i].trim());
            i += 1;
        }
        let unquote = |v: &str| {
            v.trim()
                .trim_matches('"')
                .trim_matches('\'')
                .trim()
                .to_string()
        };
        let text_value = if value.starts_with(['|', '>']) {
            block
                .iter()
                .filter(|l| !l.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            unquote(value)
        };
        match key {
            "name" if !text_value.is_empty() => meta.name = Some(text_value),
            "description" if !text_value.is_empty() => meta.description = Some(text_value),
            "allowed-tools" | "allowed_tools" | "tools" => {
                let items: Vec<String> = if value.is_empty() {
                    block
                        .iter()
                        .filter_map(|l| l.strip_prefix('-'))
                        .map(unquote)
                        .collect()
                } else {
                    value
                        .trim_start_matches('[')
                        .trim_end_matches(']')
                        .split(',')
                        .map(unquote)
                        .collect()
                };
                meta.tools = items.into_iter().filter(|t| !t.is_empty()).collect();
            }
            "disable-model-invocation" => meta.manual = unquote(value) == "true",
            "model" if !text_value.is_empty() => meta.model = Some(text_value),
            _ => {}
        }
    }
    (meta, body)
}

fn list_files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                stack.push(path);
            } else if let Ok(rel) = path.strip_prefix(dir) {
                let rel = rel.to_string_lossy().replace('\\', "/");
                if rel != "SKILL.md" && !rel.ends_with(".tmpl") {
                    out.push(rel);
                }
            }
            if out.len() >= MAX_FILES {
                break;
            }
        }
    }
    out.sort();
    out
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}

/// The lines added to the system prompt: names and descriptions only.
pub fn catalog_note(skills: &[Skill]) -> Option<String> {
    let skills: Vec<&Skill> = skills.iter().filter(|s| s.invocation == AUTO).collect();
    if skills.is_empty() {
        return None;
    }
    let mut note = String::from(
        "# Skills\n\nThese skills hold instructions for particular tasks. When a task matches one, call `load_skill` with its name before you start, then follow what it says. Do not load a skill the task does not need.\n",
    );
    for skill in skills {
        note.push_str(&format!("- `{}`: {}\n", skill.name, skill.description));
    }
    Some(note)
}

pub fn tool_def(skills: &[Skill]) -> Value {
    let names: Vec<&str> = skills.iter().map(|s| s.name.as_str()).collect();
    json!({
        "type": "function",
        "function": {
            "name": LOAD_SKILL_TOOL,
            "description": "Load a skill's full instructions, or one of the other files in its folder. The skills are listed in the system prompt.",
            "parameters": {
                "type": "object",
                "required": ["name"],
                "properties": {
                    "name": {
                        "type": "string",
                        "enum": names,
                        "description": "The skill to load"
                    },
                    "file": {
                        "type": "string",
                        "description": "Optional: a file in the skill's folder, as listed when the skill was loaded"
                    }
                }
            }
        }
    })
}

/// What `load_skill` returns: the instructions, or the file asked for.
pub fn load(skills: &[Skill], arguments: &Value) -> Result<String, String> {
    let wanted = arguments
        .get("name")
        .and_then(Value::as_str)
        .map(|s| s.trim().trim_start_matches('/').to_lowercase())
        .unwrap_or_default();
    let Some(skill) = skills.iter().find(|s| s.name == wanted) else {
        let names = skills
            .iter()
            .map(|s| format!("`{}`", s.name))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(if names.is_empty() {
            "Error: no skills are available.".into()
        } else {
            format!("Error: there is no skill named `{wanted}`. Available: {names}.")
        });
    };
    match arguments
        .get("file")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|f| !f.is_empty())
    {
        Some(file) => read_file(skill, file),
        None => Ok(render(skill)),
    }
}

/// The skill's instructions as the model sees them. A skill written for
/// another agent gets a short note first on how its tool names and paths map
/// to this app's.
pub fn render(skill: &Skill) -> String {
    let compat = crate::skillpacks::compat(&skill.body, &skill.tools, &skill.files);
    let folder = Path::new(&skill.dir)
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_default();
    let body = crate::skillpacks::localize_paths(&skill.body, &folder);
    let mut out = format!("# Skill: {}\n\n", skill.name);
    if let Some(adapt) = compat.adapt {
        out.push_str(&adapt);
        out.push_str("\n\n");
    }
    out.push_str(&truncate(&body, MAX_BODY_CHARS));
    out.push('\n');
    if !skill.files.is_empty() {
        out.push_str(&format!(
            "\nOther files in this skill (read one with `load_skill` and `file`): {}\n",
            skill.files.join(", ")
        ));
    }
    out
}

fn read_file(skill: &Skill, file: &str) -> Result<String, String> {
    let file = file.replace('\\', "/");
    if !skill.files.contains(&file) {
        return Err(format!(
            "Error: `{file}` is not a file in the `{}` skill. Its files: {}.",
            skill.name,
            if skill.files.is_empty() {
                "none".to_string()
            } else {
                skill.files.join(", ")
            }
        ));
    }
    let path = Path::new(&skill.dir).join(&file);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(truncate(&text, MAX_BODY_CHARS)),
        Err(err) => Err(format!("Error: could not read `{file}`: {err}")),
    }
}

/// A file of a skill loaded earlier in the chat, asked for by a path relative
/// to the skill's folder. The latest loaded skill that has it wins.
pub fn file_of_loaded(skills: &[Skill], loaded: &[String], path: &str) -> Option<String> {
    let rel = path.trim().trim_start_matches("./").replace('\\', "/");
    if rel.is_empty() || rel.starts_with('/') || rel.split('/').any(|p| p == "..") {
        return None;
    }
    loaded.iter().rev().find_map(|name| {
        let skill = skills.iter().find(|s| s.enabled && &s.name == name)?;
        let text = read_file(skill, &rel).ok()?;
        Some(format!(
            "(`{rel}` is a file of the `{}` skill, not of the workspace.)\n\n{text}",
            skill.name
        ))
    })
}

/// A message such as `/review the parser` names a skill and passes the rest.
pub fn parse_slash(content: &str) -> Option<(String, String)> {
    let rest = content.trim_start().strip_prefix('/')?;
    let (name, args) = match rest.split_once(char::is_whitespace) {
        Some((name, args)) => (name, args.trim()),
        None => (rest.trim(), ""),
    };
    let name = name.to_lowercase();
    let valid = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    valid.then(|| (name, args.to_string()))
}

/// The tool result a slash command stores: the skill, plus how to use it.
pub fn invoked(skill: &Skill, args: &str) -> String {
    let ask = if args.is_empty() {
        "The user typed this command with nothing after it, so apply the skill to the conversation so far.".to_string()
    } else {
        format!("Apply it to what the user wrote after the command: {args}")
    };
    // Claude Code commands put the arguments where `$ARGUMENTS` stands.
    let rendered = render(skill).replace("$ARGUMENTS", args);
    format!(
        "The user ran /{} to load this skill for their message. {ask}\n\n{rendered}",
        skill.name
    )
}

/// Writes a new skill into the library. Refuses to replace one.
pub fn create(data_dir: &Path, name: &str, description: &str, body: &str) -> AppResult<Skill> {
    let name = normalize_name(name)
        .ok_or_else(|| AppError::Other("give the skill a name: letters, digits, - or _".into()))?;
    let description = description.trim().replace('\n', " ");
    if description.is_empty() {
        return Err(AppError::Other(
            "give the skill a one-line description, so the model knows when to load it".into(),
        ));
    }
    let dir = library_dir(data_dir).join(&name);
    if dir.exists() {
        return Err(AppError::Other(format!(
            "a skill named `{name}` already exists"
        )));
    }
    std::fs::create_dir_all(&dir).map_err(|e| AppError::Other(e.to_string()))?;
    let text = format!(
        "---\nname: {name}\ndescription: {description}\n---\n\n{}\n",
        body.trim()
    );
    std::fs::write(dir.join("SKILL.md"), text).map_err(|e| AppError::Other(e.to_string()))?;
    read_skill(&dir, "library")
        .ok_or_else(|| AppError::Other("could not read the new skill".into()))
}

/// The body of one library skill, for the Lab's skill dial.
pub fn library_body(data_dir: &Path, name: &str) -> Option<String> {
    let mut found = Vec::new();
    scan(&library_dir(data_dir), "library", &mut found);
    found.into_iter().find(|s| s.name == name).map(|s| s.body)
}

/// Names of library skills, for the Lab's skill dial.
pub fn library_names(data_dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    scan(&library_dir(data_dir), "library", &mut found);
    found.into_iter().map(|s| s.name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oh-skills-{label}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(dir: &Path, rel: &str, text: &str) {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn parses_front_matter_and_falls_back_to_the_folder_and_first_line() {
        let (meta, body) = parse(
            "---\nname: Code Review\ndescription: \"Review a diff\"\nlicense: MIT\n---\n\nCheck tests.\n",
        );
        assert_eq!(meta.name.as_deref(), Some("Code Review"));
        assert_eq!(meta.description.as_deref(), Some("Review a diff"));
        assert_eq!(body.trim(), "Check tests.");
        let (meta, body) = parse("# Just a heading\nbody");
        assert!(meta.name.is_none());
        assert!(body.starts_with("# Just"));

        let data = temp("fallback");
        write(
            &data,
            "skills/Release Notes/SKILL.md",
            "# Write release notes\n\nGroup by area.",
        );
        let conn = db::open_in_memory().unwrap();
        let found = discover(&conn, &data, None).unwrap();
        assert_eq!(found[0].name, "release-notes");
        assert_eq!(found[0].description, "Write release notes");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn workspace_skills_replace_library_skills_and_can_be_switched_off() {
        let data = temp("lib");
        let ws = temp("ws");
        write(
            &data,
            "skills/review/SKILL.md",
            "---\nname: review\ndescription: library\n---\nlib body",
        );
        write(
            &data,
            "skills/notes/SKILL.md",
            "---\nname: notes\ndescription: notes\n---\nnotes body",
        );
        write(
            &ws,
            ".agents/skills/review/SKILL.md",
            "---\nname: review\ndescription: project\n---\nproject body",
        );
        write(&ws, ".agents/skills/review/checklist.md", "- tests");
        let conn = db::open_in_memory().unwrap();
        let found = discover(&conn, &data, Some(&ws)).unwrap();
        assert_eq!(found.len(), 2);
        let review = found.iter().find(|s| s.name == "review").unwrap();
        assert_eq!(review.source, "workspace");
        assert_eq!(review.description, "project");
        assert_eq!(review.files, vec!["checklist.md".to_string()]);

        assert!(enabled(&conn).unwrap());
        set_skill_enabled(&conn, "notes", false).unwrap();
        let found = discover(&conn, &data, Some(&ws)).unwrap();
        assert_eq!(found.iter().filter(|s| s.enabled).count(), 1);
        set_skill_enabled(&conn, "notes", true).unwrap();
        assert!(
            discover(&conn, &data, Some(&ws))
                .unwrap()
                .iter()
                .all(|s| s.enabled)
        );
        set_enabled(&conn, false).unwrap();
        assert!(!enabled(&conn).unwrap());
        let _ = std::fs::remove_dir_all(&data);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn load_returns_the_body_or_a_listed_file_and_nothing_else() {
        let data = temp("load");
        write(
            &data,
            "skills/review/SKILL.md",
            "---\nname: review\ndescription: d\n---\nRead the diff.",
        );
        write(&data, "skills/review/ref/style.md", "Use tabs.");
        write(&data, "secret.txt", "nope");
        let conn = db::open_in_memory().unwrap();
        let skills = discover(&conn, &data, None).unwrap();
        let body = load(&skills, &json!({"name": "review"})).unwrap();
        assert!(body.contains("Read the diff."));
        assert!(body.contains("ref/style.md"));
        assert_eq!(
            load(&skills, &json!({"name": "review", "file": "ref/style.md"})).unwrap(),
            "Use tabs."
        );
        assert!(
            load(
                &skills,
                &json!({"name": "review", "file": "../../secret.txt"})
            )
            .is_err()
        );
        assert!(
            file_of_loaded(&skills, &["review".into()], "./ref/style.md")
                .unwrap()
                .ends_with("Use tabs.")
        );
        assert!(file_of_loaded(&skills, &[], "ref/style.md").is_none());
        assert!(file_of_loaded(&skills, &["review".into()], "../secret.txt").is_none());
        let missing = load(&skills, &json!({"name": "nope"})).unwrap_err();
        assert!(missing.contains("`review`"), "{missing}");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn slash_commands_name_a_skill_and_pass_the_rest() {
        assert_eq!(
            parse_slash("/review the parser"),
            Some(("review".into(), "the parser".into()))
        );
        assert_eq!(
            parse_slash("  /Notes"),
            Some(("notes".into(), String::new()))
        );
        assert_eq!(parse_slash("/usr/bin is odd"), None);
        assert_eq!(parse_slash("no slash"), None);
        assert_eq!(parse_slash("/"), None);
    }

    #[test]
    fn catalog_lists_names_and_descriptions_only() {
        let skill = Skill {
            name: "review".into(),
            description: "Review a diff".into(),
            source: "library".into(),
            dir: String::new(),
            files: Vec::new(),
            enabled: true,
            invocation: AUTO.into(),
            pack: None,
            plugin: None,
            notes: Vec::new(),
            body: "SECRET BODY".into(),
            tools: Vec::new(),
            manual_by_author: false,
        };
        let note = catalog_note(std::slice::from_ref(&skill)).unwrap();
        assert!(note.contains("`review`: Review a diff"));
        assert!(!note.contains("SECRET BODY"));
        assert!(catalog_note(&[]).is_none());
        let def = tool_def(&[skill]);
        assert_eq!(
            def["function"]["parameters"]["properties"]["name"]["enum"][0],
            "review"
        );
    }

    #[test]
    fn create_writes_a_library_skill_once() {
        let data = temp("create");
        let skill = create(
            &data,
            "Bug Report",
            "Write a bug report",
            "Steps, expected, actual.",
        )
        .unwrap();
        assert_eq!(skill.name, "bug-report");
        assert!(create(&data, "bug-report", "again", "x").is_err());
        assert!(create(&data, "x", "", "x").is_err());
        assert_eq!(library_names(&data), vec!["bug-report".to_string()]);
        assert_eq!(
            library_body(&data, "bug-report").as_deref(),
            Some("Steps, expected, actual.")
        );
        let _ = std::fs::remove_dir_all(&data);
    }
}
