//! What Sleep has learned about each project, kept as a small graph of facts.
//!
//! Every fact keeps its sources (chats and messages), a confidence, when it
//! was first and last seen, and the files it is about with their hashes.
//! A newer fact can supersede an older one; a fact whose files changed is
//! rechecked against the code; a fact nobody has seen in a while fades.

use std::path::{Path, PathBuf};

use regex::Regex;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::AppResult;

/// Days for an unseen fact's confidence to halve.
pub const HALF_LIFE_DAYS: f64 = 45.0;
/// Below this effective confidence a fact is faded: kept, but not offered.
pub const FADE_BELOW: f64 = 0.25;
/// Cosine at or above which a new item says the same as an existing fact.
pub const SAME: f32 = 0.92;
/// Cosine at or above which an existing fact is worth showing the model.
pub const RELATED: f32 = 0.55;
/// Largest file read when hashing or quoting.
const MAX_FILE_BYTES: u64 = 2_000_000;
/// Characters of one file quoted as evidence.
const EXCERPT_CHARS: usize = 3_500;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct FileRef {
    /// Relative to the project folder.
    pub path: String,
    /// sha256 of the file when the fact was last checked. Empty: never checked.
    pub hash: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatRef {
    pub id: String,
    pub title: String,
    pub date: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Fact {
    pub id: String,
    pub project_id: String,
    pub page: Option<String>,
    pub title: Option<String>,
    pub kind: String,
    pub text: String,
    pub confidence: f64,
    pub first_seen: String,
    pub last_seen: String,
    pub seen_count: i64,
    /// active | superseded | stale | faded
    pub status: String,
    pub superseded_by: Option<String>,
    pub reason: Option<String>,
    pub sources: Vec<String>,
    pub chats: Vec<ChatRef>,
    pub files: Vec<FileRef>,
    pub checked_at: Option<String>,
    pub night_id: Option<String>,
    /// True once it is on a wiki page.
    pub filed: bool,
    #[serde(skip)]
    pub embedding: Option<Vec<f32>>,
    #[serde(skip)]
    pub embed_model: Option<String>,
}

const COLUMNS: &str = "id, project_id, page, title, kind, text, confidence, first_seen, last_seen, seen_count, status, superseded_by, reason, sources, chats, files, checked_at, night_id, filed, embedding, embed_model";

fn from_row(r: &rusqlite::Row) -> rusqlite::Result<Fact> {
    let json = |i: usize| -> rusqlite::Result<String> { r.get(i) };
    let blob: Option<Vec<u8>> = r.get(19)?;
    Ok(Fact {
        id: r.get(0)?,
        project_id: r.get(1)?,
        page: r.get(2)?,
        title: r.get(3)?,
        kind: r.get(4)?,
        text: r.get(5)?,
        confidence: r.get(6)?,
        first_seen: r.get(7)?,
        last_seen: r.get(8)?,
        seen_count: r.get(9)?,
        status: r.get(10)?,
        superseded_by: r.get(11)?,
        reason: r.get(12)?,
        sources: serde_json::from_str(&json(13)?).unwrap_or_default(),
        chats: serde_json::from_str(&json(14)?).unwrap_or_default(),
        files: serde_json::from_str(&json(15)?).unwrap_or_default(),
        checked_at: r.get(16)?,
        night_id: r.get(17)?,
        filed: r.get::<_, i64>(18)? != 0,
        embedding: blob.map(|b| from_blob(&b)),
        embed_model: r.get(20)?,
    })
}

pub fn to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|n| n.to_le_bytes()).collect()
}

pub fn from_blob(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect()
}

pub fn insert(conn: &Connection, f: &Fact) -> AppResult<()> {
    conn.execute(
        &format!("INSERT OR REPLACE INTO sleep_facts ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)"),
        params![
            f.id,
            f.project_id,
            f.page,
            f.title,
            f.kind,
            f.text,
            f.confidence,
            f.first_seen,
            f.last_seen,
            f.seen_count,
            f.status,
            f.superseded_by,
            f.reason,
            serde_json::to_string(&f.sources).unwrap_or_else(|_| "[]".into()),
            serde_json::to_string(&f.chats).unwrap_or_else(|_| "[]".into()),
            serde_json::to_string(&f.files).unwrap_or_else(|_| "[]".into()),
            f.checked_at,
            f.night_id,
            f.filed as i64,
            f.embedding.as_deref().map(to_blob),
            f.embed_model,
        ],
    )?;
    Ok(())
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Option<Fact>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM sleep_facts WHERE id = ?1"),
            params![id],
            from_row,
        )
        .optional()?)
}

/// Facts of one project ("" for chats outside projects), by status.
pub fn list(conn: &Connection, project: Option<&str>, statuses: &[&str]) -> AppResult<Vec<Fact>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM sleep_facts ORDER BY last_seen DESC, rowid DESC"
    ))?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows
        .filter_map(|r| r.ok())
        .filter(|f| project.is_none_or(|p| f.project_id == p))
        .filter(|f| statuses.is_empty() || statuses.contains(&f.status.as_str()))
        .collect())
}

pub fn count(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM sleep_facts", [], |r| r.get(0))?)
}

/// Confidence after time unseen: halves every HALF_LIFE_DAYS.
pub fn effective(f: &Fact, now: chrono::DateTime<chrono::Utc>) -> f64 {
    let seen = chrono::DateTime::parse_from_rfc3339(&f.last_seen)
        .map(|d| d.with_timezone(&chrono::Utc))
        .unwrap_or(now);
    let days = (now - seen).num_seconds().max(0) as f64 / 86_400.0;
    f.confidence * 0.5f64.powf(days / HALF_LIFE_DAYS)
}

/// Seen again: newer last_seen, more sources, a little more confidence.
pub fn confirm(
    conn: &Connection,
    id: &str,
    sources: &[String],
    chats: &[ChatRef],
    now: &str,
) -> AppResult<bool> {
    let Some(mut f) = get(conn, id)? else {
        return Ok(false);
    };
    for s in sources {
        if !f.sources.contains(s) {
            f.sources.push(s.clone());
        }
    }
    for c in chats {
        if !f.chats.iter().any(|x| x.id == c.id) {
            f.chats.push(c.clone());
        }
    }
    f.seen_count += 1;
    f.last_seen = now.to_string();
    f.confidence = (f.confidence + 0.1).min(0.98);
    if f.status == "faded" {
        f.status = "active".into();
    }
    insert(conn, &f)?;
    Ok(true)
}

pub fn set_status(
    conn: &Connection,
    id: &str,
    status: &str,
    reason: Option<&str>,
    by: Option<&str>,
) -> AppResult<()> {
    conn.execute(
        "UPDATE sleep_facts SET status = ?2, reason = COALESCE(?3, reason), superseded_by = COALESCE(?4, superseded_by) WHERE id = ?1",
        params![id, status, reason, by],
    )?;
    Ok(())
}

/// Marks active facts whose confidence has decayed below FADE_BELOW. Returns how many.
pub fn fade(conn: &Connection, now: chrono::DateTime<chrono::Utc>) -> AppResult<usize> {
    let mut n = 0;
    for f in list(conn, None, &["active"])? {
        if effective(&f, now) < FADE_BELOW {
            set_status(conn, &f.id, "faded", Some("not seen in a long time"), None)?;
            n += 1;
        }
    }
    Ok(n)
}

// ---------------------------------------------------------------- similarity

pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    crate::index::cosine(a, b)
}

const STOP: &[&str] = &[
    "the", "and", "for", "with", "that", "this", "are", "was", "were", "has", "have", "not",
    "from", "into", "its", "but", "you", "uses", "use",
];

fn words(s: &str) -> std::collections::HashSet<String> {
    s.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '.' && c != '/')
        .map(|w| w.trim_matches('.').to_lowercase())
        .filter(|w| w.len() > 2 && !STOP.contains(&w.as_str()))
        .collect()
}

/// Word overlap, for when there are no embeddings.
pub fn overlap(a: &str, b: &str) -> f32 {
    let (a, b) = (words(a), words(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let shared = a.intersection(&b).count() as f32;
    shared / (a.len().min(b.len()) as f32)
}

/// How alike two texts are: cosine when both have vectors, word overlap otherwise.
pub fn similarity(a: (&str, Option<&[f32]>), b: (&str, Option<&[f32]>)) -> f32 {
    match (a.1, b.1) {
        (Some(x), Some(y)) if x.len() == y.len() && !x.is_empty() => cosine(x, y),
        // Word overlap tops out lower than cosine for the same meaning.
        _ => overlap(a.0, b.0) * 0.9,
    }
}

// ---------------------------------------------------------------- files

fn path_pattern() -> &'static Regex {
    static P: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    P.get_or_init(|| {
        Regex::new(r"(?:[A-Za-z0-9_.\-]+/)*[A-Za-z0-9_\-]+\.(?:[jt]sx?|mjs|cjs|rs|py|go|rb|java|kt|swift|c|cc|cpp|h|hpp|cs|json|toml|ya?ml|md|css|scss|html|sql|sh|vue|svelte)\b").unwrap()
    })
}

/// Paths a text names, such as `lib/game.js` or `BreakoutGame.jsx`.
pub fn paths_in(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for m in path_pattern().find_iter(text) {
        let p = m.as_str().trim_start_matches("./").to_string();
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

pub fn hash_file(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(format!("{:x}", Sha256::digest(&bytes)))
}

/// Finds `name` under `folder`: as a relative path first, then by file name,
/// skipping dependency and build folders. Returns the path relative to `folder`.
pub fn locate(folder: &Path, name: &str) -> Option<String> {
    let direct = folder.join(name);
    if direct.is_file() {
        return Some(name.to_string());
    }
    let file_name = Path::new(name).file_name()?.to_str()?.to_string();
    let mut stack: Vec<(PathBuf, usize)> = vec![(folder.to_path_buf(), 0)];
    let mut seen = 0usize;
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            seen += 1;
            if seen > 5_000 {
                return None;
            }
            let p = e.path();
            let n = e.file_name().to_string_lossy().to_string();
            if p.is_dir() {
                if depth < 6
                    && !n.starts_with('.')
                    && !matches!(
                        n.as_str(),
                        "node_modules"
                            | "target"
                            | "dist"
                            | "build"
                            | "out"
                            | "vendor"
                            | "__pycache__"
                            | "venv"
                    )
                {
                    stack.push((p, depth + 1));
                }
            } else if n == file_name && p.to_string_lossy().ends_with(name) {
                return p
                    .strip_prefix(folder)
                    .ok()
                    .map(|r| r.to_string_lossy().to_string());
            }
        }
    }
    None
}

/// The files a fact is about, found in the project folder and hashed now.
pub fn ground(folder: Option<&str>, text: &str, named: &[String]) -> Vec<FileRef> {
    let Some(folder) = folder.map(Path::new).filter(|f| f.is_dir()) else {
        return Vec::new();
    };
    let mut names: Vec<String> = named.to_vec();
    for p in paths_in(text) {
        if !names.contains(&p) {
            names.push(p);
        }
    }
    let mut out: Vec<FileRef> = Vec::new();
    for n in names.iter().take(4) {
        if let Some(rel) = locate(folder, n) {
            if out.iter().any(|f| f.path == rel) {
                continue;
            }
            if let Some(hash) = hash_file(&folder.join(&rel)) {
                out.push(FileRef { path: rel, hash });
            }
        }
    }
    out
}

/// Files of a fact that changed or disappeared since it was last checked.
pub fn changed(folder: &Path, files: &[FileRef]) -> Vec<String> {
    files
        .iter()
        .filter(|f| hash_file(&folder.join(&f.path)).as_deref() != Some(f.hash.as_str()))
        .map(|f| f.path.clone())
        .collect()
}

/// The part of a file most about `text`: lines that share words with it,
/// with a little context, or the start of the file.
pub fn excerpt(folder: &Path, rel: &str, text: &str) -> Option<String> {
    let full = folder.join(rel);
    if std::fs::metadata(&full).ok()?.len() > MAX_FILE_BYTES {
        return None;
    }
    let body = std::fs::read_to_string(&full).ok()?;
    if body.len() <= EXCERPT_CHARS {
        return Some(body);
    }
    let keys: Vec<String> = words(text)
        .into_iter()
        .filter(|w| w.len() > 3 && !w.contains('/'))
        .collect();
    let lines: Vec<&str> = body.lines().collect();
    let mut keep = vec![false; lines.len()];
    for (i, l) in lines.iter().enumerate() {
        let lower = l.to_lowercase();
        if keys.iter().any(|k| lower.contains(k.as_str())) {
            let end = (i + 3).min(lines.len());
            keep[i.saturating_sub(2)..end].fill(true);
        }
    }
    let mut out = String::new();
    let mut last = None;
    for (i, l) in lines.iter().enumerate() {
        if !keep[i] {
            continue;
        }
        if last.is_some_and(|p: usize| p + 1 != i) {
            out.push_str("…\n");
        }
        out.push_str(&format!("{}: {l}\n", i + 1));
        last = Some(i);
        if out.len() > EXCERPT_CHARS {
            out.push_str("…\n");
            break;
        }
    }
    if out.is_empty() {
        out = body.chars().take(EXCERPT_CHARS).collect();
    }
    Some(out)
}

// ---------------------------------------------------------------- wiki lines

/// Strikes a fact's line on its wiki page, with why. True when the line was found.
pub fn strike_in_wiki(wiki: &Path, page: &str, text: &str, why: &str) -> AppResult<bool> {
    let path = wiki.join("pages").join(format!("{page}.md"));
    let Ok(body) = std::fs::read_to_string(&path) else {
        return Ok(false);
    };
    let needle = format!("- {}", text.trim());
    let mut found = false;
    let out: Vec<String> = body
        .lines()
        .map(|l| {
            if !found && l.starts_with(&needle) {
                found = true;
                format!("- ~~{}~~ _(out of date: {})_", text.trim(), why.trim())
            } else {
                l.to_string()
            }
        })
        .collect();
    if found {
        let mut s = out.join("\n");
        if body.ends_with('\n') {
            s.push('\n');
        }
        std::fs::write(&path, s)?;
    }
    Ok(found)
}

// ---------------------------------------------------------------- backfill

/// Facts filed before the graph existed become facts, so they can be
/// rechecked. Runs once, when the graph is empty.
pub fn backfill(
    conn: &Connection,
    folders: &std::collections::HashMap<String, Option<String>>,
) -> AppResult<usize> {
    if count(conn)? > 0 {
        return Ok(0);
    }
    let rows: Vec<(String, String, Option<String>, String, String, String)> = {
        let mut stmt = conn.prepare(
            "SELECT p.id, p.night_id, p.project_id, p.payload, p.status, n.started_at
             FROM sleep_proposals p JOIN sleep_nights n ON n.id = p.night_id
             WHERE p.target = 'wiki' AND p.status IN ('applied', 'held')
             ORDER BY n.started_at",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?;
        rows.filter_map(|r| r.ok()).collect()
    };
    let mut n = 0;
    for (id, night, project, payload, status, started) in rows {
        let v: Value = serde_json::from_str(&payload).unwrap_or(Value::Null);
        let text = v
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if text.is_empty() {
            continue;
        }
        let project = project.unwrap_or_default();
        let folder = folders.get(&project).cloned().flatten();
        // Hashes stay empty: nobody checked these against the code yet.
        let files = ground(folder.as_deref(), &text, &[])
            .into_iter()
            .map(|f| FileRef {
                path: f.path,
                hash: String::new(),
            })
            .collect();
        insert(
            conn,
            &Fact {
                id: format!("f-{id}"),
                project_id: project,
                page: v.get("page").and_then(Value::as_str).map(str::to_string),
                title: v.get("title").and_then(Value::as_str).map(str::to_string),
                kind: "fact".into(),
                text,
                confidence: 0.7,
                first_seen: started.clone(),
                last_seen: started,
                seen_count: 1,
                status: "active".into(),
                sources: v
                    .get("sources")
                    .cloned()
                    .and_then(|s| serde_json::from_value(s).ok())
                    .unwrap_or_default(),
                chats: v
                    .get("chats")
                    .cloned()
                    .and_then(|s| serde_json::from_value(s).ok())
                    .unwrap_or_default(),
                files,
                night_id: Some(night),
                filed: status == "applied",
                ..Default::default()
            },
        )?;
        n += 1;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        conn
    }

    fn fact(id: &str, text: &str) -> Fact {
        Fact {
            id: id.into(),
            project_id: "p".into(),
            kind: "fact".into(),
            text: text.into(),
            confidence: 0.7,
            first_seen: "2026-12-01T00:00:00Z".into(),
            last_seen: "2026-12-01T00:00:00Z".into(),
            seen_count: 1,
            status: "active".into(),
            ..Default::default()
        }
    }

    #[test]
    fn facts_round_trip_and_get_confirmed() {
        let conn = db();
        let mut f = fact("f1", "Levels live in src/levels.json.");
        f.embedding = Some(vec![0.5, 0.25]);
        f.files = vec![FileRef {
            path: "src/levels.json".into(),
            hash: "abc".into(),
        }];
        insert(&conn, &f).unwrap();
        let back = get(&conn, "f1").unwrap().unwrap();
        assert_eq!(back.embedding.as_deref(), Some(&[0.5f32, 0.25][..]));
        assert_eq!(back.files, f.files);
        let chat = ChatRef {
            id: "c2".into(),
            title: "T".into(),
            date: "2026-12-14".into(),
        };
        assert!(confirm(&conn, "f1", &["m9".into()], &[chat], "2026-12-14T00:00:00Z").unwrap());
        let back = get(&conn, "f1").unwrap().unwrap();
        assert_eq!(back.seen_count, 2);
        assert_eq!(back.last_seen, "2026-12-14T00:00:00Z");
        assert!(back.confidence > 0.79);
        assert_eq!(back.sources, vec!["m9"]);
    }

    #[test]
    fn unseen_facts_fade() {
        let conn = db();
        insert(&conn, &fact("old", "x")).unwrap();
        let mut fresh = fact("new", "y");
        fresh.last_seen = "2027-03-01T00:00:00Z".into();
        insert(&conn, &fresh).unwrap();
        let now = chrono::DateTime::parse_from_rfc3339("2027-03-15T00:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        // 104 days unseen: 0.7 × 0.5^(104/45) ≈ 0.14
        assert!(effective(&get(&conn, "old").unwrap().unwrap(), now) < FADE_BELOW);
        assert_eq!(fade(&conn, now).unwrap(), 1);
        assert_eq!(get(&conn, "old").unwrap().unwrap().status, "faded");
        assert_eq!(get(&conn, "new").unwrap().unwrap().status, "active");
    }

    #[test]
    fn similarity_uses_vectors_or_words() {
        assert!(similarity(("a", Some(&[1.0, 0.0])), ("b", Some(&[1.0, 0.0]))) > 0.99);
        assert!(
            similarity(
                ("LEVELS is undefined in lib/game.js", None),
                ("lib/game.js never defines LEVELS", None)
            ) > 0.5
        );
        assert!(
            similarity(
                ("The paddle speeds up", None),
                ("Flask serves the web UI", None)
            ) < 0.2
        );
    }

    #[test]
    fn files_are_found_hashed_and_rechecked() {
        let dir = std::env::temp_dir().join(format!("oh-facts-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("lib")).unwrap();
        std::fs::create_dir_all(dir.join("node_modules/x")).unwrap();
        std::fs::write(dir.join("lib/game.js"), "const ROWS = 6;\n").unwrap();
        std::fs::write(dir.join("node_modules/x/game.js"), "no").unwrap();
        assert_eq!(
            paths_in("LEVELS is used in lib/game.js and BreakoutGame.jsx."),
            vec!["lib/game.js", "BreakoutGame.jsx"]
        );
        let files = ground(dir.to_str(), "LEVELS is never defined in game.js", &[]);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, "lib/game.js");
        assert!(changed(&dir, &files).is_empty());
        std::fs::write(dir.join("lib/game.js"), "const LEVELS = [];\n").unwrap();
        assert_eq!(changed(&dir, &files), vec!["lib/game.js"]);
        assert!(
            excerpt(&dir, "lib/game.js", "LEVELS")
                .unwrap()
                .contains("LEVELS")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_long_file_is_quoted_around_the_fact() {
        let dir = std::env::temp_dir().join(format!("oh-facts-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut body = String::new();
        for i in 0..600 {
            body.push_str(&format!("// filler line {i}\n"));
        }
        body.push_str("const BRICK_COLORS = ['red'];\n");
        std::fs::write(dir.join("a.js"), &body).unwrap();
        let ex = excerpt(&dir, "a.js", "BRICK_COLORS is never defined").unwrap();
        assert!(ex.contains("601: const BRICK_COLORS"), "{ex}");
        assert!(ex.len() < 1000);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_wiki_line_is_struck_with_the_reason() {
        let dir = std::env::temp_dir().join(format!("oh-facts-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(
            dir.join("pages/bugs.md"),
            "# Bugs\n\n- LEVELS is undefined. _(from “x”, 2026-12-13)_\n- Other.\n",
        )
        .unwrap();
        assert!(
            strike_in_wiki(
                &dir,
                "bugs",
                "LEVELS is undefined.",
                "lib/game.js defines LEVELS now"
            )
            .unwrap()
        );
        let body = std::fs::read_to_string(dir.join("pages/bugs.md")).unwrap();
        assert!(
            body.contains(
                "- ~~LEVELS is undefined.~~ _(out of date: lib/game.js defines LEVELS now)_"
            ),
            "{body}"
        );
        assert!(body.contains("- Other."));
        assert!(!strike_in_wiki(&dir, "bugs", "Not there.", "x").unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
