//! Projects: a name, a folder, instructions and files that every chat in the
//! project shares. New chats in a project start in its folder with its model,
//! and the model reads its instructions and files before each turn.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::attach::Attachment;
use crate::db;
use crate::error::{AppError, AppResult};

/// Project files share this many characters of the prompt; past it, the
/// rest are named but not included.
pub const FILES_BUDGET: usize = 60_000;
pub const MAX_FILES: usize = 20;
pub const MAX_INSTRUCTIONS: usize = 8_000;
pub const MAX_GOAL: usize = 1_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub instructions: String,
    pub workspace: Option<String>,
    pub model: Option<String>,
    pub files: Vec<Attachment>,
    /// What the person is trying to get done. Every chat reads it.
    pub goal: String,
    /// First steps suggested for the goal, until started or dismissed.
    pub starters: Vec<crate::starters::Starter>,
    /// Working style: the project chat and its dials (desk.rs).
    #[serde(default)]
    pub style: crate::desk::Style,
    /// The project chat's model; the project model when unset.
    #[serde(default)]
    pub coordinator_model: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// What the person edits; the id and times are the app's.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDraft {
    pub name: String,
    #[serde(default)]
    pub instructions: String,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub files: Vec<Attachment>,
    #[serde(default)]
    pub goal: String,
}

fn clean(d: ProjectDraft) -> AppResult<ProjectDraft> {
    let name = d.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::Other("A project needs a name.".into()));
    }
    if d.instructions.chars().count() > MAX_INSTRUCTIONS {
        return Err(AppError::Other(format!(
            "Instructions can be up to {MAX_INSTRUCTIONS} characters. Put longer material in a project file."
        )));
    }
    if d.goal.chars().count() > MAX_GOAL {
        return Err(AppError::Other(format!(
            "A goal can be up to {MAX_GOAL} characters. Put the detail in the brief or instructions."
        )));
    }
    if d.files.len() > MAX_FILES {
        return Err(AppError::Other(format!(
            "A project can hold up to {MAX_FILES} files."
        )));
    }
    let blank = |s: Option<String>| s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    Ok(ProjectDraft {
        name: name.chars().take(80).collect(),
        instructions: d.instructions.trim().to_string(),
        workspace: blank(d.workspace),
        model: blank(d.model),
        files: d.files,
        goal: d.goal.trim().to_string(),
    })
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Project> {
    let files: String = r.get(5)?;
    let starters: String = r.get(9)?;
    Ok(Project {
        id: r.get(0)?,
        name: r.get(1)?,
        instructions: r.get(2)?,
        workspace: r.get(3)?,
        model: r.get(4)?,
        files: serde_json::from_str(&files).unwrap_or_default(),
        goal: r.get(8)?,
        starters: serde_json::from_str(&starters).unwrap_or_default(),
        style: crate::desk::Style::parse(r.get::<_, Option<String>>(10)?.as_deref()),
        coordinator_model: r.get(11)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

const COLUMNS: &str = "id, name, instructions, workspace, model, files, created_at, updated_at, goal, starters, style, coordinator_model";

pub fn list(conn: &Connection) -> AppResult<Vec<Project>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM projects ORDER BY name COLLATE NOCASE"
    ))?;
    let rows = stmt.query_map([], row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Option<Project>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM projects WHERE id = ?1"),
            [id],
            row,
        )
        .optional()?)
}

fn files_json(files: &[Attachment]) -> AppResult<String> {
    serde_json::to_string(files).map_err(|e| AppError::Other(e.to_string()))
}

pub fn create(conn: &Connection, draft: ProjectDraft) -> AppResult<Project> {
    let d = clean(draft)?;
    let ts = db::now();
    let p = Project {
        id: uuid::Uuid::new_v4().to_string(),
        name: d.name,
        instructions: d.instructions,
        workspace: d.workspace,
        model: d.model,
        files: d.files,
        goal: d.goal,
        starters: Vec::new(),
        style: crate::desk::Style::default(),
        coordinator_model: None,
        created_at: ts.clone(),
        updated_at: ts,
    };
    conn.execute(
        "INSERT INTO projects (id, name, instructions, workspace, model, files, created_at, updated_at, goal) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![p.id, p.name, p.instructions, p.workspace, p.model, files_json(&p.files)?, p.created_at, p.updated_at, p.goal],
    )?;
    Ok(p)
}

pub fn update(conn: &Connection, id: &str, draft: ProjectDraft) -> AppResult<Project> {
    let d = clean(draft)?;
    let n = conn.execute(
        "UPDATE projects SET name = ?2, instructions = ?3, workspace = ?4, model = ?5, files = ?6, updated_at = ?7, goal = ?8 WHERE id = ?1",
        params![id, d.name, d.instructions, d.workspace, d.model, files_json(&d.files)?, db::now(), d.goal],
    )?;
    if n == 0 {
        return Err(AppError::Other("That project no longer exists.".into()));
    }
    get(conn, id)?.ok_or_else(|| AppError::Other("That project no longer exists.".into()))
}

/// Points the project at another folder. New chats in it start there.
pub fn set_folder(conn: &Connection, id: &str, folder: &str) -> AppResult<Project> {
    let folder = folder.trim();
    if folder.is_empty() || !std::path::Path::new(folder).is_dir() {
        return Err(AppError::Other(format!("{folder} is not a folder.")));
    }
    let n = conn.execute(
        "UPDATE projects SET workspace = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, folder, db::now()],
    )?;
    if n == 0 {
        return Err(AppError::Other("That project no longer exists.".into()));
    }
    get(conn, id)?.ok_or_else(|| AppError::Other("That project no longer exists.".into()))
}

/// Deletes the project. Its chats stay, outside any project.
/// Replaces the suggested first steps (after a suggestion, a start or a dismiss).
pub fn set_starters(
    conn: &Connection,
    id: &str,
    starters: &[crate::starters::Starter],
) -> AppResult<Project> {
    let json = serde_json::to_string(starters).map_err(|e| AppError::Other(e.to_string()))?;
    conn.execute(
        "UPDATE projects SET starters = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, json, db::now()],
    )?;
    get(conn, id)?.ok_or_else(|| AppError::Other("That project no longer exists.".into()))
}

pub fn delete(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE conversations SET project_id = NULL WHERE project_id = ?1",
        [id],
    )?;
    conn.execute("DELETE FROM projects WHERE id = ?1", [id])?;
    Ok(())
}

/// The chats in the project, archived ones included.
pub fn chat_ids(conn: &Connection, id: &str) -> AppResult<Vec<String>> {
    let mut st = conn.prepare("SELECT id FROM conversations WHERE project_id = ?1")?;
    let ids = st
        .query_map([id], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(ids)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Removed {
    /// Chats deleted with the project.
    pub chats_deleted: usize,
    /// Chats that stay, now outside any project.
    pub chats_kept: usize,
}

/// Deletes the project, its wiki, and its chats when `delete_chats` is set
/// (with their scratch folders). Otherwise its chats stay, outside any
/// project. The project's own folder on disk is never touched: it is the
/// person's, not the app's.
pub fn remove(
    conn: &Connection,
    data_dir: &std::path::Path,
    id: &str,
    delete_chats: bool,
) -> AppResult<Removed> {
    if get(conn, id)?.is_none() {
        return Err(AppError::Other("That project no longer exists.".into()));
    }
    let chats = chat_ids(conn, id)?;
    let mut out = Removed::default();
    if delete_chats {
        for chat in &chats {
            db::delete_conversation(conn, chat)?;
            crate::scratch::remove(data_dir, chat);
        }
        out.chats_deleted = chats.len();
    } else {
        out.chats_kept = chats.len();
    }
    delete(conn, id)?;
    crate::wiki::forget(conn, data_dir, id)?;
    Ok(out)
}

/// Moves a chat into a project, or out of one with `None`.
pub fn set_chat_project(conn: &Connection, chat: &str, project: Option<&str>) -> AppResult<()> {
    if let Some(p) = project
        && get(conn, p)?.is_none()
    {
        return Err(AppError::Other("That project no longer exists.".into()));
    }
    conn.execute(
        "UPDATE conversations SET project_id = ?2 WHERE id = ?1",
        params![chat, project],
    )?;
    Ok(())
}

pub fn for_chat(conn: &Connection, chat: &str) -> AppResult<Option<Project>> {
    let id: Option<String> = conn
        .query_row(
            "SELECT project_id FROM conversations WHERE id = ?1",
            [chat],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    match id {
        Some(id) => get(conn, &id),
        None => Ok(None),
    }
}

/// Starts a chat in the project: its folder and, unless one was picked, its model.
pub fn new_chat(
    conn: &Connection,
    project: &str,
    model: Option<String>,
) -> AppResult<db::Conversation> {
    let p = get(conn, project)?
        .ok_or_else(|| AppError::Other("That project no longer exists.".into()))?;
    let model = p.model.clone().or(model);
    let mut chat = db::create_conversation(conn, model, p.workspace.clone())?;
    set_chat_project(conn, &chat.id, Some(&p.id))?;
    chat.project_id = Some(p.id);
    Ok(chat)
}

/// The project's part of the system prompt, or `None` when it adds nothing.
#[cfg(test)]
pub fn prompt(p: &Project) -> Option<String> {
    prompt_within(p, MAX_INSTRUCTIONS, FILES_BUDGET)
}

/// The same, with instructions cut to `instructions` characters and files
/// sharing `files` characters (see `budget.rs`). Files that don't fit are
/// named, so the model knows they exist.
pub fn prompt_within(p: &Project, instructions: usize, files: usize) -> Option<String> {
    if p.instructions.trim().is_empty() && p.files.is_empty() && p.goal.trim().is_empty() {
        return None;
    }
    let mut out = format!("This chat is part of the project \"{}\".", p.name);
    if !p.goal.trim().is_empty() {
        out.push_str(&format!("\nThe project's goal: {}", p.goal.trim()));
    }
    if !p.instructions.trim().is_empty() {
        out.push_str("\n\nThe person's instructions for every chat in this project:\n");
        out.push_str(&crate::budget::clip(
            p.instructions.trim(),
            instructions,
            "Instructions",
        ));
    }
    if !p.files.is_empty() {
        if p.files.iter().any(|f| !f.unpinned) {
            out.push_str("\n\nProject files the person added for reference:\n");
        }
        let mut left = files.min(FILES_BUDGET);
        let mut skipped = Vec::new();
        let library: Vec<&Attachment> = p.files.iter().filter(|f| f.unpinned).collect();
        for f in p.files.iter().filter(|f| !f.unpinned) {
            let len = f.text.chars().count();
            if len > left {
                skipped.push(f.name.as_str());
                continue;
            }
            left -= len;
            out.push_str(&crate::attach::render(std::slice::from_ref(f), ""));
            out.push('\n');
        }
        if !skipped.is_empty() {
            out.push_str(&format!(
                "\n[Not included, to keep room for the chat: {}.]",
                skipped.join(", ")
            ));
        }
        if !library.is_empty() {
            out.push_str("\n\nMore files in the project's library (find passages with library_search, read with library_read):\n");
            for f in library {
                let first = f
                    .text
                    .lines()
                    .map(|l| l.trim().trim_start_matches('#').trim())
                    .find(|l| !l.is_empty())
                    .unwrap_or("");
                let first: String = first.chars().take(100).collect();
                out.push_str(&format!("- {}: {first}\n", f.name));
            }
        }
    }
    Some(out.trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, text: &str) -> Attachment {
        Attachment {
            name: name.into(),
            kind: "text".into(),
            size: text.len() as u64,
            text: text.into(),
            pages: None,
            truncated: false,
            unpinned: false,
            mention: None,
            path: None,
        }
    }

    fn draft(name: &str) -> ProjectDraft {
        ProjectDraft {
            name: name.into(),
            ..Default::default()
        }
    }

    #[test]
    fn create_update_list_and_delete() {
        let conn = db::open_in_memory().unwrap();
        assert!(create(&conn, draft("  ")).is_err());
        let b = create(&conn, draft("beta")).unwrap();
        let a = create(
            &conn,
            ProjectDraft {
                name: " Alpha ".into(),
                instructions: " Use British spelling. ".into(),
                workspace: Some(" ".into()),
                model: Some("ollama::qwen3:8b".into()),
                files: vec![file("notes.md", "hello")],
                goal: "  Ship the site.  ".into(),
            },
        )
        .unwrap();
        assert_eq!(a.goal, "Ship the site.");
        let a = set_starters(
            &conn,
            &a.id,
            &[crate::starters::Starter {
                title: "Map it".into(),
                brief: "Read the code.".into(),
            }],
        )
        .unwrap();
        assert_eq!(get(&conn, &a.id).unwrap().unwrap().starters, a.starters);
        assert_eq!(a.starters.len(), 1);
        assert_eq!(a.name, "Alpha");
        assert_eq!(a.instructions, "Use British spelling.");
        assert_eq!(a.workspace, None);
        let names: Vec<String> = list(&conn).unwrap().into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["Alpha", "beta"]);

        let u = update(
            &conn,
            &b.id,
            ProjectDraft {
                name: "Beta".into(),
                workspace: Some("/tmp/beta".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(u.workspace.as_deref(), Some("/tmp/beta"));
        assert_eq!(
            get(&conn, &a.id).unwrap().unwrap().files[0].name,
            "notes.md"
        );

        let chat = new_chat(&conn, &a.id, Some("ollama::other".into())).unwrap();
        assert_eq!(chat.model.as_deref(), Some("ollama::qwen3:8b"));
        assert_eq!(for_chat(&conn, &chat.id).unwrap().unwrap().id, a.id);
        let listed = db::list_conversations(&conn).unwrap();
        assert_eq!(listed[0].project_id.as_deref(), Some(a.id.as_str()));

        delete(&conn, &a.id).unwrap();
        assert!(get(&conn, &a.id).unwrap().is_none());
        assert!(for_chat(&conn, &chat.id).unwrap().is_none());
        assert_eq!(db::list_conversations(&conn).unwrap().len(), 1);
    }

    #[test]
    fn chats_start_in_the_project_folder() {
        let conn = db::open_in_memory().unwrap();
        let p = create(
            &conn,
            ProjectDraft {
                name: "Site".into(),
                workspace: Some("/Users/me/site".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let chat = new_chat(&conn, &p.id, Some("ollama::qwen3:4b".into())).unwrap();
        assert_eq!(chat.workspace.as_deref(), Some("/Users/me/site"));
        assert_eq!(chat.model.as_deref(), Some("ollama::qwen3:4b"));
        set_chat_project(&conn, &chat.id, None).unwrap();
        assert!(for_chat(&conn, &chat.id).unwrap().is_none());
        assert!(set_chat_project(&conn, &chat.id, Some("gone")).is_err());
    }

    #[test]
    fn unpinned_files_are_named_not_pasted() {
        let mut spec = file("spec.md", "# Garden spec\nBeds are 1.2 m wide.");
        spec.unpinned = true;
        let p = Project {
            id: "p".into(),
            name: "Garden".into(),
            instructions: String::new(),
            workspace: None,
            model: None,
            files: vec![file("notes.md", "pinned text"), spec],
            goal: String::new(),
            starters: vec![],
            style: Default::default(),
            coordinator_model: None,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let out = prompt(&p).unwrap();
        assert!(out.contains("pinned text"));
        assert!(
            !out.contains("Beds are 1.2 m wide"),
            "unpinned text stays out"
        );
        assert!(out.contains("- spec.md: Garden spec"), "{out}");
        assert!(out.contains("library_search"));
    }

    #[test]
    fn prompt_has_instructions_and_files_within_budget() {
        let mut p = Project {
            id: "p".into(),
            name: "Garden".into(),
            instructions: String::new(),
            workspace: None,
            model: None,
            files: vec![],
            goal: String::new(),
            starters: vec![],
            style: Default::default(),
            coordinator_model: None,
            created_at: String::new(),
            updated_at: String::new(),
        };
        assert!(prompt(&p).is_none());
        p.goal = "Grow tomatoes.".into();
        assert!(
            prompt(&p)
                .unwrap()
                .contains("The project's goal: Grow tomatoes.")
        );
        p.instructions = "Answer in metric units.".into();
        p.files = vec![
            file("beds.md", "Three raised beds, 1.2 m by 2.4 m."),
            file("huge.txt", &"x".repeat(FILES_BUDGET)),
        ];
        let text = prompt(&p).unwrap();
        assert!(text.contains("project \"Garden\""));
        assert!(text.contains("Answer in metric units."));
        assert!(text.contains("<file name=\"beds.md\">"));
        assert!(text.contains("Three raised beds"));
        assert!(!text.contains("<file name=\"huge.txt\">"));
        assert!(text.contains("Not included, to keep room for the chat: huge.txt"));
    }

    #[test]
    fn limits() {
        let conn = db::open_in_memory().unwrap();
        let long = ProjectDraft {
            name: "x".into(),
            instructions: "a".repeat(MAX_INSTRUCTIONS + 1),
            ..Default::default()
        };
        assert!(
            create(&conn, long)
                .unwrap_err()
                .to_string()
                .contains("project file")
        );
        let many = ProjectDraft {
            name: "x".into(),
            files: (0..=MAX_FILES)
                .map(|i| file(&format!("{i}.txt"), "a"))
                .collect(),
            ..Default::default()
        };
        assert!(create(&conn, many).is_err());
    }

    #[test]
    fn remove_keeps_or_deletes_chats_and_never_touches_the_folder() {
        let data = std::env::temp_dir().join(format!("oh-proj-{}", uuid::Uuid::new_v4()));
        let folder = data.join("my-code");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("main.rs"), "fn main() {}").unwrap();
        let conn = db::open_in_memory().unwrap();
        let ws = Some(folder.to_string_lossy().to_string());

        let keep = create(
            &conn,
            ProjectDraft {
                name: "Keep".into(),
                instructions: "A game.".into(),
                workspace: ws.clone(),
                ..Default::default()
            },
        )
        .unwrap();
        crate::wiki::set_enabled(&conn, &data, &keep.id, true).unwrap();
        crate::brief::write(
            &data,
            &keep.id,
            &crate::brief::seed(&keep.name, keep.workspace.as_deref()),
        )
        .unwrap();
        let wiki_dir = crate::wiki::dir(&data, &keep.id).unwrap();
        let brief = std::fs::read_to_string(wiki_dir.join("pages/brief.md")).unwrap();
        assert!(brief.starts_with("# Keep brief"));
        assert!(crate::wiki::enabled(&conn, &keep.id).unwrap());
        let a = new_chat(&conn, &keep.id, None).unwrap();

        let r = remove(&conn, &data, &keep.id, false).unwrap();
        assert_eq!(
            r,
            Removed {
                chats_deleted: 0,
                chats_kept: 1
            }
        );
        assert!(get(&conn, &keep.id).unwrap().is_none());
        assert!(
            db::list_conversations(&conn)
                .unwrap()
                .iter()
                .any(|c| c.id == a.id && c.project_id.is_none())
        );
        assert!(!wiki_dir.exists());
        assert!(!crate::wiki::enabled(&conn, &keep.id).unwrap());
        assert!(folder.join("main.rs").exists());

        let gone = create(
            &conn,
            ProjectDraft {
                name: "Gone".into(),
                workspace: ws,
                ..Default::default()
            },
        )
        .unwrap();
        let b = new_chat(&conn, &gone.id, None).unwrap();
        let c = new_chat(&conn, &gone.id, None).unwrap();
        let r = remove(&conn, &data, &gone.id, true).unwrap();
        assert_eq!(
            r,
            Removed {
                chats_deleted: 2,
                chats_kept: 0
            }
        );
        let left: Vec<String> = db::list_conversations(&conn)
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert!(!left.contains(&b.id) && !left.contains(&c.id) && left.contains(&a.id));
        assert!(folder.join("main.rs").exists());
        assert!(remove(&conn, &data, &gone.id, true).is_err());
        let _ = std::fs::remove_dir_all(&data);
    }
}
