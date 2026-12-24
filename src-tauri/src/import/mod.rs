//! Import ChatGPT or Claude history. Everything stays on this Mac.

mod chatgpt;
mod claude;
mod stream;

use std::fs::File;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use zip::ZipArchive;

use crate::attach::Attachment;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::projects::{self, ProjectDraft};

pub const SETTING_LEARN: &str = "import.learn";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Chatgpt,
    Claude,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Chatgpt => "chatgpt",
            Source::Claude => "claude",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Source::Chatgpt => "ChatGPT",
            Source::Claude => "Claude",
        }
    }

    pub fn folder_name(self) -> &'static str {
        match self {
            Source::Chatgpt => "Imported from ChatGPT",
            Source::Claude => "Imported from Claude",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOptions {
    #[serde(default)]
    pub dry_run: bool,
    /// Inclusive start, `YYYY-MM-DD` or RFC3339.
    #[serde(default)]
    pub from: Option<String>,
    /// Inclusive end, `YYYY-MM-DD` or RFC3339.
    #[serde(default)]
    pub to: Option<String>,
    /// Title search, case ignored.
    #[serde(default)]
    pub query: Option<String>,
    /// Put leftover chats in this project.
    #[serde(default)]
    pub project_id: Option<String>,
    /// Make (or reuse) a project named Imported from ChatGPT / Claude.
    #[serde(default = "default_true")]
    pub make_folder: bool,
    /// Let dreaming read the imported chats.
    #[serde(default)]
    pub learn: bool,
}

fn default_true() -> bool {
    true
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            dry_run: false,
            from: None,
            to: None,
            query: None,
            project_id: None,
            make_folder: true,
            learn: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatPreview {
    pub id: String,
    pub title: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub source: Source,
    pub source_label: String,
    pub chats: usize,
    pub projects: usize,
    pub messages: usize,
    pub skipped: usize,
    pub earliest: Option<String>,
    pub latest: Option<String>,
    pub problems: Vec<String>,
    pub titles: Vec<ChatPreview>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportProgress {
    pub done: usize,
    pub total: usize,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub source: Source,
    pub source_label: String,
    pub dry_run: bool,
    pub chats: usize,
    pub imported: usize,
    pub already: usize,
    pub skipped: usize,
    pub projects: usize,
    pub projects_imported: usize,
    pub messages: usize,
    pub problems: Vec<String>,
    pub conversation_ids: Vec<String>,
    pub summary: String,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ParsedTurn {
    pub text: String,
    pub images: Vec<String>,
    pub attachments: Vec<Attachment>,
}

impl ParsedTurn {
    fn push_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if !self.text.is_empty() {
            self.text.push('\n');
        }
        self.text.push_str(text);
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ImportedMessage {
    pub role: String,
    pub content: String,
    pub created_at: Option<String>,
    pub images: Vec<String>,
    pub attachments: Vec<Attachment>,
}

#[derive(Debug, Clone)]
pub(crate) struct ImportedChat {
    pub source_id: String,
    pub title: String,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub project_source_id: Option<String>,
    pub messages: Vec<ImportedMessage>,
}

#[derive(Debug, Clone)]
pub(crate) struct ImportedProject {
    pub source_id: String,
    pub name: String,
    pub instructions: String,
    pub files: Vec<Attachment>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

pub fn preview(path: &Path) -> AppResult<ImportPreview> {
    let export = Export::open(path)?;
    let mut problems = Vec::new();
    let mut titles = Vec::new();
    let mut messages = 0usize;
    let mut skipped = 0usize;
    let mut earliest: Option<String> = None;
    let mut latest: Option<String> = None;
    export.for_each_chat(&mut |item| {
        match item {
            Ok(chat) => {
                messages += chat.messages.len();
                bump_range(&mut earliest, &mut latest, chat.created_at.as_deref());
                bump_range(&mut earliest, &mut latest, chat.updated_at.as_deref());
                titles.push(ChatPreview {
                    id: chat.source_id,
                    title: chat.title,
                    updated_at: chat.updated_at.or(chat.created_at),
                });
            }
            Err(e) => {
                skipped += 1;
                problems.push(e);
            }
        }
        Ok(())
    })?;
    let projects = export.projects()?.len();
    Ok(ImportPreview {
        source: export.source,
        source_label: export.source.label().into(),
        chats: titles.len(),
        projects,
        messages,
        skipped,
        earliest,
        latest,
        problems,
        titles,
    })
}

pub fn run(
    conn: &Connection,
    path: &Path,
    opts: &ImportOptions,
    mut progress: impl FnMut(ImportProgress),
) -> AppResult<ImportSummary> {
    let export = Export::open(path)?;
    let mut problems = Vec::new();
    let mut kept = 0usize;
    let mut dry_messages = 0usize;
    export.for_each_chat(&mut |item| {
        match item {
            Ok(chat) if keep_chat(&chat, opts) => {
                kept += 1;
                dry_messages += chat.messages.len();
            }
            Ok(_) => {}
            Err(e) => problems.push(e),
        }
        Ok(())
    })?;
    let parsed_projects = export.projects()?;
    let total = kept;
    progress(ImportProgress {
        done: 0,
        total,
        title: "Starting".into(),
    });

    if opts.dry_run {
        let summary = format!(
            "{} chats and {} projects from {}. Nothing was written.",
            kept,
            parsed_projects.len(),
            export.source.label()
        );
        return Ok(ImportSummary {
            source: export.source,
            source_label: export.source.label().into(),
            dry_run: true,
            chats: kept,
            imported: 0,
            already: 0,
            skipped: problems.len(),
            projects: parsed_projects.len(),
            projects_imported: 0,
            messages: dry_messages,
            problems,
            conversation_ids: Vec::new(),
            summary,
        });
    }

    if opts.learn {
        db::set_setting(conn, SETTING_LEARN, "on")?;
    }

    let mut project_ids: Vec<(String, String)> = Vec::new();
    let mut projects_imported = 0usize;
    for p in &parsed_projects {
        match upsert_project(conn, export.source, p) {
            Ok((id, created)) => {
                if created {
                    projects_imported += 1;
                }
                project_ids.push((p.source_id.clone(), id));
            }
            Err(e) => problems.push(format!("{}: {e}", p.name)),
        }
    }

    let folder_id = if let Some(id) = opts.project_id.as_deref().filter(|s| !s.is_empty()) {
        Some(id.to_string())
    } else if opts.make_folder {
        Some(ensure_folder(conn, export.source)?)
    } else {
        None
    };

    let mut imported = 0usize;
    let mut already = 0usize;
    let mut messages = 0usize;
    let mut conversation_ids = Vec::new();
    let mut done = 0usize;
    export.for_each_chat(&mut |item| {
        let Ok(chat) = item else {
            return Ok(());
        };
        if !keep_chat(&chat, opts) {
            return Ok(());
        }
        progress(ImportProgress {
            done,
            total,
            title: chat.title.clone(),
        });
        match existing_chat(conn, export.source, &chat.source_id)? {
            Some(id) => {
                already += 1;
                conversation_ids.push(id);
            }
            None => {
                let project = chat
                    .project_source_id
                    .as_ref()
                    .and_then(|sid| {
                        project_ids
                            .iter()
                            .find(|(s, _)| s == sid)
                            .map(|(_, id)| id.clone())
                    })
                    .or_else(|| folder_id.clone());
                match write_chat(conn, export.source, &chat, project.as_deref()) {
                    Ok(id) => {
                        imported += 1;
                        messages += chat.messages.len();
                        conversation_ids.push(id);
                    }
                    Err(e) => problems.push(format!("{}: {e}", chat.title)),
                }
            }
        }
        done += 1;
        Ok(())
    })?;
    progress(ImportProgress {
        done: total,
        total,
        title: "Done".into(),
    });

    let summary = format!(
        "Imported {imported} chats from {} ({} already here, {} skipped).",
        export.source.label(),
        already,
        problems.len()
    );
    Ok(ImportSummary {
        source: export.source,
        source_label: export.source.label().into(),
        dry_run: false,
        chats: kept,
        imported,
        already,
        skipped: problems.len(),
        projects: parsed_projects.len(),
        projects_imported,
        messages,
        problems,
        conversation_ids,
        summary,
    })
}

/// Imported chats stay out of dreaming unless the person asked to learn from them.
pub fn excludes_sleep(conn: &Connection, conversation_id: &str) -> bool {
    if learn_from_history(conn) {
        return false;
    }
    conn.query_row(
        "SELECT import_source FROM conversations WHERE id = ?1",
        [conversation_id],
        |r| r.get::<_, Option<String>>(0),
    )
    .ok()
    .flatten()
    .is_some()
}

pub fn learn_from_history(conn: &Connection) -> bool {
    matches!(
        db::get_setting(conn, SETTING_LEARN)
            .ok()
            .flatten()
            .as_deref(),
        Some("on")
    )
}

fn keep_chat(chat: &ImportedChat, opts: &ImportOptions) -> bool {
    if let Some(q) = opts
        .query
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && !chat.title.to_lowercase().contains(&q.to_lowercase())
    {
        return false;
    }
    let stamp = chat
        .updated_at
        .as_deref()
        .or(chat.created_at.as_deref())
        .unwrap_or("");
    let key = stamp_key(stamp);
    if let Some(from) = opts
        .from
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let start = if from.len() == 10 {
            format!("{from}T00:00:00")
        } else {
            stamp_key(from).to_string()
        };
        if !key.is_empty() && key < start.as_str() {
            return false;
        }
    }
    if let Some(to) = opts.to.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let end = if to.len() == 10 {
            format!("{to}T23:59:59")
        } else {
            stamp_key(to).to_string()
        };
        if !key.is_empty() && key > end.as_str() {
            return false;
        }
    }
    true
}

/// Compare times without the timezone suffix, so a date-only end still includes that day.
fn stamp_key(stamp: &str) -> &str {
    if stamp.len() >= 19 {
        &stamp[..19]
    } else {
        stamp
    }
}

fn bump_range(earliest: &mut Option<String>, latest: &mut Option<String>, stamp: Option<&str>) {
    let Some(stamp) = stamp.filter(|s| !s.is_empty()) else {
        return;
    };
    if earliest.as_deref().is_none_or(|e| stamp < e) {
        *earliest = Some(stamp.to_string());
    }
    if latest.as_deref().is_none_or(|e| stamp > e) {
        *latest = Some(stamp.to_string());
    }
}

fn existing_chat(conn: &Connection, source: Source, source_id: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT id FROM conversations WHERE import_source = ?1 AND import_id = ?2",
            params![source.as_str(), source_id],
            |r| r.get(0),
        )
        .optional()?)
}

fn existing_project(
    conn: &Connection,
    source: Source,
    source_id: &str,
) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT id FROM projects WHERE import_source = ?1 AND import_id = ?2",
            params![source.as_str(), source_id],
            |r| r.get(0),
        )
        .optional()?)
}

fn upsert_project(
    conn: &Connection,
    source: Source,
    p: &ImportedProject,
) -> AppResult<(String, bool)> {
    if let Some(id) = existing_project(conn, source, &p.source_id)? {
        return Ok((id, false));
    }
    let created = projects::create(
        conn,
        ProjectDraft {
            name: p.name.clone(),
            instructions: p.instructions.clone(),
            files: p.files.clone(),
            goal: String::new(),
            workspace: None,
            model: None,
        },
    )?;
    conn.execute(
        "UPDATE projects SET import_source = ?2, import_id = ?3, created_at = COALESCE(?4, created_at), updated_at = COALESCE(?5, updated_at) WHERE id = ?1",
        params![
            created.id,
            source.as_str(),
            p.source_id,
            p.created_at,
            p.updated_at
        ],
    )?;
    Ok((created.id, true))
}

fn ensure_folder(conn: &Connection, source: Source) -> AppResult<String> {
    let name = source.folder_name();
    if let Some(id) = conn
        .query_row(
            "SELECT id FROM projects WHERE name = ?1 AND import_source = ?2 AND import_id = ?3",
            params![name, source.as_str(), format!("folder:{}", source.as_str())],
            |r| r.get::<_, String>(0),
        )
        .optional()?
    {
        return Ok(id);
    }
    let created = projects::create(
        conn,
        ProjectDraft {
            name: name.into(),
            instructions: String::new(),
            files: Vec::new(),
            goal: String::new(),
            workspace: None,
            model: None,
        },
    )?;
    conn.execute(
        "UPDATE projects SET import_source = ?2, import_id = ?3 WHERE id = ?1",
        params![
            created.id,
            source.as_str(),
            format!("folder:{}", source.as_str())
        ],
    )?;
    Ok(created.id)
}

fn write_chat(
    conn: &Connection,
    source: Source,
    chat: &ImportedChat,
    project_id: Option<&str>,
) -> AppResult<String> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = db::now();
    let created = chat.created_at.clone().unwrap_or_else(|| now.clone());
    let updated = chat
        .updated_at
        .clone()
        .or_else(|| chat.created_at.clone())
        .unwrap_or(now);
    conn.execute(
        "INSERT INTO conversations (id, title, created_at, updated_at, title_source, project_id, import_source, import_id)
         VALUES (?1, ?2, ?3, ?4, 'import', ?5, ?6, ?7)",
        params![
            id,
            chat.title,
            created,
            updated,
            project_id,
            source.as_str(),
            chat.source_id
        ],
    )?;
    for m in &chat.messages {
        let mid = uuid::Uuid::new_v4().to_string();
        let ts = m.created_at.clone().unwrap_or_else(|| created.clone());
        let images = if m.images.is_empty() {
            None
        } else {
            Some(serde_json::to_string(&m.images).unwrap_or_default())
        };
        let attachments = if m.attachments.is_empty() {
            None
        } else {
            Some(serde_json::to_string(&m.attachments).unwrap_or_default())
        };
        conn.execute(
            "INSERT INTO messages (id, conversation_id, role, content, created_at, images, attachments)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![mid, id, m.role, m.content, ts, images, attachments],
        )?;
    }
    Ok(id)
}

pub(crate) fn unix_or_rfc3339(v: &Value) -> Option<String> {
    if let Some(n) = v.as_f64() {
        let secs = n as i64;
        let nanos = ((n - secs as f64) * 1_000_000_000.0) as u32;
        return chrono::DateTime::from_timestamp(secs, nanos).map(|t| t.to_rfc3339());
    }
    if let Some(n) = v.as_i64() {
        return chrono::DateTime::from_timestamp(n, 0).map(|t| t.to_rfc3339());
    }
    if let Some(s) = v.as_str() {
        let t = s.trim();
        if t.is_empty() {
            return None;
        }
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(t) {
            return Some(dt.with_timezone(&chrono::Utc).to_rfc3339());
        }
        if let Ok(n) = t.parse::<f64>() {
            return unix_or_rfc3339(&Value::from(n));
        }
        return Some(t.to_string());
    }
    None
}

struct Export {
    source: Source,
    kind: ExportKind,
}

enum ExportKind {
    Zip(PathBuf),
    Dir(PathBuf),
    File(PathBuf),
}

impl Export {
    fn open(path: &Path) -> AppResult<Self> {
        if !path.exists() {
            return Err(AppError::Other(format!(
                "Could not find {}.",
                path.display()
            )));
        }
        if path.is_dir() {
            let source = detect_dir(path)?;
            return Ok(Self {
                source,
                kind: ExportKind::Dir(path.to_path_buf()),
            });
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_lowercase();
        if name.ends_with(".zip") {
            let source = detect_zip(path)?;
            return Ok(Self {
                source,
                kind: ExportKind::Zip(path.to_path_buf()),
            });
        }
        let source = detect_file(path)?;
        Ok(Self {
            source,
            kind: ExportKind::File(path.to_path_buf()),
        })
    }

    fn for_each_chat(
        &self,
        on_item: &mut dyn FnMut(Result<ImportedChat, String>) -> AppResult<()>,
    ) -> AppResult<()> {
        match &self.kind {
            ExportKind::File(path) => {
                let file = File::open(path).map_err(read_err)?;
                self.parse_chat_stream(file, &|_| None, on_item)
            }
            ExportKind::Dir(dir) => {
                for path in conversation_files_in_dir(dir)? {
                    let file = File::open(&path).map_err(read_err)?;
                    let dir = dir.clone();
                    self.parse_chat_stream(file, &move |p| read_dir_file(&dir, p), on_item)?;
                }
                Ok(())
            }
            ExportKind::Zip(path) => {
                let names = zip_names(path)?;
                for name in conversation_files_in_zip(&names) {
                    let file = File::open(path).map_err(read_err)?;
                    let mut archive = ZipArchive::new(file).map_err(zip_err)?;
                    let entry = archive.by_name(&name).map_err(zip_err)?;
                    let zip_path = path.clone();
                    self.parse_chat_stream(entry, &move |p| zip_asset(&zip_path, p), on_item)?;
                }
                Ok(())
            }
        }
    }

    fn parse_chat_stream<R: Read>(
        &self,
        reader: R,
        files: &dyn Fn(&str) -> Option<Vec<u8>>,
        on_item: &mut dyn FnMut(Result<ImportedChat, String>) -> AppResult<()>,
    ) -> AppResult<()> {
        let source = self.source;
        let mut err: Option<AppError> = None;
        stream::for_each_value(reader, |item| {
            if err.is_some() {
                return;
            }
            let parsed = match item {
                Ok(v) => parse_one(source, &v, files),
                Err(e) => Err(format!("A conversation could not be read: {e}")),
            };
            if let Err(e) = on_item(parsed) {
                err = Some(e);
            }
        })?;
        if let Some(e) = err {
            return Err(e);
        }
        Ok(())
    }

    fn projects(&self) -> AppResult<Vec<ImportedProject>> {
        if self.source != Source::Claude {
            return Ok(Vec::new());
        }
        let raw = match &self.kind {
            ExportKind::Dir(dir) => read_named_dir(dir, "projects.json")?,
            ExportKind::Zip(path) => match zip_find(path, "projects.json")? {
                Some(name) => Some(zip_read(path, &name)?),
                None => None,
            },
            ExportKind::File(_) => None,
        };
        let Some(bytes) = raw else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        stream::for_each_value(Cursor::new(bytes), |item| {
            if let Ok(v) = item
                && let Ok(p) = claude::parse_project(&v)
            {
                out.push(p);
            }
        })?;
        Ok(out)
    }
}

fn parse_one(
    source: Source,
    v: &Value,
    files: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<ImportedChat, String> {
    if !v.is_object() {
        return Err("A conversation was not an object.".into());
    }
    match source {
        Source::Chatgpt => chatgpt::parse_chat(v, files),
        Source::Claude => claude::parse_chat(v),
    }
}

fn detect_file(path: &Path) -> AppResult<Source> {
    let file = File::open(path).map_err(read_err)?;
    let mut first = None;
    stream::for_each_value(file, |item| {
        if first.is_none() {
            first = item.ok();
        }
    })?;
    detect_value(first.as_ref()).ok_or_else(|| {
        AppError::Other("This file does not look like a ChatGPT or Claude export.".into())
    })
}

fn detect_dir(dir: &Path) -> AppResult<Source> {
    if dir.join("projects.json").exists() || dir.join("users.json").exists() {
        return Ok(Source::Claude);
    }
    if let Some(path) = conversation_files_in_dir(dir)?.into_iter().next() {
        return detect_file(&path);
    }
    Err(AppError::Other(
        "This folder has no conversations.json from ChatGPT or Claude.".into(),
    ))
}

fn detect_zip(path: &Path) -> AppResult<Source> {
    let names = zip_names(path)?;
    if names
        .iter()
        .any(|n| ends_with_file(n, "projects.json") || ends_with_file(n, "users.json"))
    {
        return Ok(Source::Claude);
    }
    if names
        .iter()
        .any(|n| ends_with_file(n, "chat.html") || ends_with_file(n, "user.json"))
    {
        return Ok(Source::Chatgpt);
    }
    if let Some(name) = conversation_files_in_zip(&names).into_iter().next() {
        let file = File::open(path).map_err(read_err)?;
        let mut archive = ZipArchive::new(file).map_err(zip_err)?;
        let entry = archive.by_name(&name).map_err(zip_err)?;
        let mut first = None;
        stream::for_each_value(entry, |item| {
            if first.is_none() {
                first = item.ok();
            }
        })?;
        if let Some(source) = detect_value(first.as_ref()) {
            return Ok(source);
        }
    }
    Err(AppError::Other(
        "This zip does not look like a ChatGPT or Claude export.".into(),
    ))
}

fn detect_value(v: Option<&Value>) -> Option<Source> {
    let v = v?;
    if chatgpt::looks_like(v) {
        return Some(Source::Chatgpt);
    }
    if claude::looks_like_chat(v) {
        return Some(Source::Claude);
    }
    None
}

fn conversation_files_in_dir(dir: &Path) -> AppResult<Vec<PathBuf>> {
    let mut out = Vec::new();
    let entries = std::fs::read_dir(dir).map_err(read_err)?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_lowercase();
        if name == "conversations.json"
            || (name.starts_with("conversations-") && name.ends_with(".json"))
        {
            out.push(path);
        }
    }
    out.sort();
    if out.is_empty() {
        return Err(AppError::Other(
            "This folder has no conversations.json.".into(),
        ));
    }
    Ok(out)
}

fn conversation_files_in_zip(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = names
        .iter()
        .filter(|n| {
            let base = n.rsplit('/').next().unwrap_or(n).to_lowercase();
            base == "conversations.json"
                || (base.starts_with("conversations-") && base.ends_with(".json"))
        })
        .cloned()
        .collect();
    out.sort();
    out
}

fn zip_names(path: &Path) -> AppResult<Vec<String>> {
    let file = File::open(path).map_err(read_err)?;
    let mut archive = ZipArchive::new(file).map_err(zip_err)?;
    let mut names = Vec::new();
    for i in 0..archive.len() {
        let f = archive.by_index(i).map_err(zip_err)?;
        names.push(f.name().to_string());
    }
    Ok(names)
}

fn zip_find(path: &Path, file: &str) -> AppResult<Option<String>> {
    Ok(zip_names(path)?
        .into_iter()
        .find(|n| ends_with_file(n, file)))
}

fn zip_read(path: &Path, name: &str) -> AppResult<Vec<u8>> {
    let file = File::open(path).map_err(read_err)?;
    let mut archive = ZipArchive::new(file).map_err(zip_err)?;
    let mut f = archive.by_name(name).map_err(zip_err)?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).map_err(read_err)?;
    Ok(buf)
}

fn zip_asset(path: &Path, pointer: &str) -> Option<Vec<u8>> {
    let key = pointer.rsplit('/').next().unwrap_or(pointer);
    let key = key.trim_start_matches("file-service://");
    let names = zip_names(path).ok()?;
    let found = names.iter().find(|n| n.contains(key))?;
    zip_read(path, found).ok()
}

fn read_dir_file(dir: &Path, pointer: &str) -> Option<Vec<u8>> {
    let key = pointer.rsplit('/').next().unwrap_or(pointer);
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.contains(key) {
            return std::fs::read(entry.path()).ok();
        }
    }
    None
}

fn read_named_dir(dir: &Path, name: &str) -> AppResult<Option<Vec<u8>>> {
    let path = dir.join(name);
    if path.exists() {
        return Ok(Some(std::fs::read(path).map_err(read_err)?));
    }
    Ok(None)
}

fn ends_with_file(path: &str, file: &str) -> bool {
    path.rsplit('/')
        .next()
        .unwrap_or(path)
        .eq_ignore_ascii_case(file)
}

fn read_err(e: std::io::Error) -> AppError {
    AppError::Other(format!("Could not read the export: {e}"))
}

fn zip_err(e: zip::result::ZipError) -> AppError {
    AppError::Other(format!("Could not read the zip: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn fixture(rel: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel)
    }

    fn zip_dir(dir: &Path) -> PathBuf {
        let out = std::env::temp_dir().join(format!("outrein-import-{}.zip", uuid::Uuid::new_v4()));
        let file = File::create(&out).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::FileOptions::<()>::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name();
            zip.start_file(name.to_string_lossy(), opts).unwrap();
            zip.write_all(&std::fs::read(entry.path()).unwrap())
                .unwrap();
        }
        zip.finish().unwrap();
        out
    }

    #[test]
    fn chatgpt_follows_the_current_branch_and_skips_a_bad_chat() {
        let preview = preview(&fixture("fixtures/import/chatgpt/conversations.json")).unwrap();
        assert_eq!(preview.source, Source::Chatgpt);
        assert_eq!(preview.chats, 3);
        assert!(preview.skipped >= 2);
        let garden = preview
            .titles
            .iter()
            .find(|t| t.title == "Watering the tomato bed")
            .unwrap();
        assert_eq!(garden.id, "chat-garden-1");

        let conn = db::open_in_memory().unwrap();
        let summary = run(
            &conn,
            &fixture("fixtures/import/chatgpt/conversations.json"),
            &ImportOptions {
                make_folder: true,
                ..ImportOptions::default()
            },
            |_| {},
        )
        .unwrap();
        assert_eq!(summary.imported, 3);
        let id = existing_chat(&conn, Source::Chatgpt, "chat-garden-1")
            .unwrap()
            .unwrap();
        let messages = db::list_messages(&conn, &id).unwrap();
        let texts: Vec<_> = messages.iter().map(|m| m.content.as_str()).collect();
        assert!(texts.iter().any(|t| t.contains("How often should I water")));
        assert!(texts.iter().any(|t| t.contains("top inch is dry")));
        assert!(texts.iter().any(|t| t.contains("```")));
        assert!(!texts.iter().any(|t| t.contains("abandoned branch")));
        assert!(!texts.iter().any(|t| t.contains("tool output")));
        let photo = existing_chat(&conn, Source::Chatgpt, "chat-photo-1")
            .unwrap()
            .unwrap();
        let photo_msgs = db::list_messages(&conn, &photo).unwrap();
        assert!(photo_msgs[0].content.contains("[Image]"));
    }

    #[test]
    fn reimport_is_idempotent() {
        let conn = db::open_in_memory().unwrap();
        let path = fixture("fixtures/import/chatgpt/conversations.json");
        let first = run(&conn, &path, &ImportOptions::default(), |_| {}).unwrap();
        let second = run(&conn, &path, &ImportOptions::default(), |_| {}).unwrap();
        assert_eq!(first.imported, 3);
        assert_eq!(second.imported, 0);
        assert_eq!(second.already, 3);
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM conversations WHERE import_source = 'chatgpt'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 3);
    }

    #[test]
    fn claude_maps_projects_and_attachments() {
        let dir = fixture("fixtures/import/claude");
        let preview = preview(&dir).unwrap();
        assert_eq!(preview.source, Source::Claude);
        assert_eq!(preview.chats, 2);
        assert_eq!(preview.projects, 1);
        assert!(preview.skipped >= 1);

        let conn = db::open_in_memory().unwrap();
        let summary = run(
            &conn,
            &dir,
            &ImportOptions {
                make_folder: false,
                ..ImportOptions::default()
            },
            |_| {},
        )
        .unwrap();
        assert_eq!(summary.imported, 2);
        assert_eq!(summary.projects_imported, 1);
        let project = existing_project(&conn, Source::Claude, "claude-proj-1")
            .unwrap()
            .unwrap();
        let p = projects::get(&conn, &project).unwrap().unwrap();
        assert_eq!(p.name, "Kitchen notes");
        assert!(p.instructions.contains("Keep answers short"));
        assert!(p.files.iter().any(|f| f.name == "ratios.md"));
        let chat = existing_chat(&conn, Source::Claude, "claude-chat-1")
            .unwrap()
            .unwrap();
        let conv = db::list_conversations(&conn)
            .unwrap()
            .into_iter()
            .find(|c| c.id == chat)
            .unwrap();
        assert_eq!(conv.project_id.as_deref(), Some(project.as_str()));
        assert_eq!(conv.import_source.as_deref(), Some("claude"));
        let messages = db::list_messages(&conn, &chat).unwrap();
        assert_eq!(
            messages[0].attachments.as_ref().unwrap()[0].text,
            "Use equal parts flour and water."
        );
        assert!(messages[1].content.contains("Feed it once a day"));
    }

    #[test]
    fn zip_and_dry_run_and_sleep_default() {
        let zip = zip_dir(&fixture("fixtures/import/claude"));
        let preview = preview(&zip).unwrap();
        assert_eq!(preview.source, Source::Claude);
        let conn = db::open_in_memory().unwrap();
        let dry = run(
            &conn,
            &zip,
            &ImportOptions {
                dry_run: true,
                ..ImportOptions::default()
            },
            |_| {},
        )
        .unwrap();
        assert!(dry.dry_run);
        assert_eq!(dry.imported, 0);
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM conversations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
        let done = run(&conn, &zip, &ImportOptions::default(), |_| {}).unwrap();
        assert_eq!(done.imported, 2);
        let id = done.conversation_ids[0].clone();
        assert!(excludes_sleep(&conn, &id));
        db::set_setting(&conn, SETTING_LEARN, "on").unwrap();
        assert!(!excludes_sleep(&conn, &id));
        let _ = std::fs::remove_file(zip);
    }

    #[test]
    fn date_range_keeps_chats_on_the_end_day() {
        let conn = db::open_in_memory().unwrap();
        let summary = run(
            &conn,
            &fixture("fixtures/import/claude"),
            &ImportOptions {
                from: Some("2024-03-01".into()),
                to: Some("2024-03-01".into()),
                make_folder: false,
                ..ImportOptions::default()
            },
            |_| {},
        )
        .unwrap();
        assert_eq!(summary.imported, 1);
        assert!(
            existing_chat(&conn, Source::Claude, "claude-chat-1")
                .unwrap()
                .is_some()
        );
        assert!(
            existing_chat(&conn, Source::Claude, "claude-chat-2")
                .unwrap()
                .is_none()
        );
    }
}
