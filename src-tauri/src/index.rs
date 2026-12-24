//! Local code index. Walks a workspace, chunks source files, embeds them with
//! Ollama's `POST /api/embed`, and stores the vectors in SQLite so `search_code`
//! can retrieve snippets by meaning. Re-indexing skips files whose bytes have
//! not changed.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::{AppError, AppResult};
use crate::ignore::{self, Rules};
use crate::ollama::{KeepAlive, Ollama};
use crate::repo_map;

const CHUNK_LINES: usize = 40;
const CHUNK_OVERLAP: usize = 8;
const MAX_LINE_CHARS: usize = 400;
const MAX_CHUNKS_PER_FILE: usize = 60;
const MAX_FILES: usize = 2_000;
const MAX_CHUNKS: usize = 8_000;
const MAX_FILE_BYTES: u64 = 512 * 1024;
const EMBED_BATCH: usize = 16;
const DEFAULT_K: usize = 8;
const MAX_K: usize = 20;
const MAX_DEPTH: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    pub start_line: usize,
    pub end_line: usize,
    pub text: String,
}

/// Splits source into overlapping line windows. A short file is one chunk.
pub fn chunk_source(text: &str) -> Vec<Chunk> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() || text.trim().is_empty() {
        return Vec::new();
    }
    let clip = |line: &str| {
        let mut s: String = line.chars().take(MAX_LINE_CHARS).collect();
        if line.chars().count() > MAX_LINE_CHARS {
            s.push('…');
        }
        s
    };
    if lines.len() <= CHUNK_LINES {
        return vec![Chunk {
            start_line: 1,
            end_line: lines.len(),
            text: lines
                .iter()
                .copied()
                .map(clip)
                .collect::<Vec<_>>()
                .join("\n"),
        }];
    }
    let mut out = Vec::new();
    let mut start = 0usize;
    while start < lines.len() && out.len() < MAX_CHUNKS_PER_FILE {
        let end = (start + CHUNK_LINES).min(lines.len());
        let text = lines[start..end]
            .iter()
            .copied()
            .map(clip)
            .collect::<Vec<_>>()
            .join("\n");
        if !text.trim().is_empty() {
            out.push(Chunk {
                start_line: start + 1,
                end_line: end,
                text,
            });
        }
        if end == lines.len() {
            break;
        }
        start = end.saturating_sub(CHUNK_OVERLAP);
        if start == 0 {
            break;
        }
    }
    out
}

pub fn content_hash(bytes: &[u8]) -> String {
    let dig = Sha256::digest(bytes);
    dig.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut dot = 0.0f32;
    let mut na = 0.0f32;
    let mut nb = 0.0f32;
    for (x, y) in a.iter().zip(b) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na.sqrt() * nb.sqrt())
    }
}

fn embed_blob(v: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 4);
    for n in v {
        out.extend_from_slice(&n.to_le_bytes());
    }
    out
}

fn blob_embed(bytes: &[u8]) -> Vec<f32> {
    let (chunks, _) = bytes.as_chunks::<4>();
    chunks.iter().map(|c| f32::from_le_bytes(*c)).collect()
}

pub(crate) fn secret_looking(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "credentials.json"
        || lower == "secrets.json"
        || lower.ends_with(".env")
        || lower.contains("id_ed25519")
        || lower.contains("id_dsa")
}

struct SourceFile {
    rel: String,
    hash: String,
    chunks: Vec<Chunk>,
}

struct Scan {
    files: Vec<SourceFile>,
    truncated: bool,
}

fn scan_workspace(root: &Path) -> Result<Scan, String> {
    let root = root
        .canonicalize()
        .map_err(|e| format!("workspace folder is not accessible: {e}"))?;
    if !root.is_dir() {
        return Err("workspace path is not a folder".into());
    }
    let mut scan = Scan {
        files: Vec::new(),
        truncated: false,
    };
    let mut rules = Rules::default();
    walk(&root, &root, &mut rules, 0, &mut scan);
    scan.files.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(scan)
}

fn walk(root: &Path, dir: &Path, rules: &mut Rules, depth: usize, scan: &mut Scan) {
    if scan.files.len() >= MAX_FILES {
        scan.truncated = true;
        return;
    }
    let rel_dir = if dir == root {
        String::new()
    } else {
        ignore::rel_path(root, dir)
    };
    let mark = rules.add_dir(dir, &rel_dir);
    let mut entries: Vec<_> = match std::fs::read_dir(dir) {
        Ok(rd) => rd.filter_map(Result::ok).collect(),
        Err(_) => {
            rules.truncate(mark);
            return;
        }
    };
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if scan.files.len() >= MAX_FILES {
            scan.truncated = true;
            break;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let path = entry.path();
        if ft.is_dir() {
            if repo_map::skip_dir(&name) || repo_map::is_hidden(&name) {
                continue;
            }
            let rel = ignore::rel_path(root, &path);
            if rules.ignored(&rel, true) {
                continue;
            }
            if depth + 1 >= MAX_DEPTH {
                scan.truncated = true;
                continue;
            }
            walk(root, &path, rules, depth + 1, scan);
            continue;
        }
        if !ft.is_file() || repo_map::skip_file(&name) || secret_looking(&name) {
            continue;
        }
        let rel = ignore::rel_path(root, &path);
        if rules.ignored(&rel, false) {
            continue;
        }
        let Ok(meta) = path.metadata() else {
            continue;
        };
        if meta.len() > MAX_FILE_BYTES || meta.len() == 0 {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if bytes.contains(&0) {
            continue;
        }
        let hash = content_hash(&bytes);
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        let chunks = chunk_source(&text);
        if chunks.is_empty() {
            continue;
        }
        scan.files.push(SourceFile { rel, hash, chunks });
    }
    rules.truncate(mark);
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexStatus {
    pub workspace: String,
    pub configured_model: String,
    pub indexed_model: Option<String>,
    pub file_count: u64,
    pub chunk_count: u64,
    pub updated_at: Option<String>,
    pub truncated: bool,
}

pub fn workspace_key(path: &Path) -> Result<String, String> {
    let canon = path
        .canonicalize()
        .map_err(|e| format!("workspace folder is not accessible: {e}"))?;
    canon
        .to_str()
        .map(str::to_string)
        .ok_or_else(|| "workspace path is not valid Unicode".into())
}

pub fn ollama_base_url(conn: &Connection) -> Result<String, String> {
    let configs = crate::backend::load(conn).map_err(|e| e.to_string())?;
    configs
        .into_iter()
        .find(|c| c.enabled && c.kind == crate::backend::Kind::Ollama)
        .map(|c| c.base_url)
        .ok_or_else(|| {
            "No enabled Ollama server. Add one in Settings, or use grep to search.".into()
        })
}

/// Uses the saved embedding model, or the only one Ollama has installed.
/// The caller stores a newly chosen model; this function does not touch the database.
pub async fn resolve_model(saved: &str, base_url: &str) -> Result<String, String> {
    let saved = saved.trim();
    if !saved.is_empty() {
        return Ok(saved.to_string());
    }
    let found = Ollama::new(base_url)
        .embedding_models()
        .await
        .map_err(|e| format!("Could not list Ollama embedding models: {e}"))?;
    match found.as_slice() {
        [only] => Ok(only.clone()),
        [] => Err(
            "No embedding model is installed. Run `ollama pull nomic-embed-text`, pick it in Settings, then index the workspace. Until then, use grep."
                .into(),
        ),
        many => Err(format!(
            "Several embedding models are installed ({}). Pick one in Settings, then index the workspace. Until then, use grep.",
            many.join(", ")
        )),
    }
}

pub fn status(
    conn: &Connection,
    workspace: &str,
    configured_model: &str,
) -> AppResult<IndexStatus> {
    let file_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM code_files WHERE workspace = ?1",
        params![workspace],
        |r| r.get(0),
    )?;
    let chunk_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM code_chunks WHERE workspace = ?1",
        params![workspace],
        |r| r.get(0),
    )?;
    let meta: Option<(String, bool, String)> = conn
        .query_row(
            "SELECT model, truncated, updated_at FROM code_index_meta WHERE workspace = ?1",
            params![workspace],
            |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0, r.get(2)?)),
        )
        .optional()?;
    let (indexed_model, truncated, updated_at) = match meta {
        Some((model, truncated, at)) => (Some(model), truncated, Some(at)),
        None => (None, false, None),
    };
    Ok(IndexStatus {
        workspace: workspace.to_string(),
        configured_model: configured_model.to_string(),
        indexed_model,
        file_count: file_count.max(0) as u64,
        chunk_count: chunk_count.max(0) as u64,
        updated_at,
        truncated,
    })
}

struct StoredFile {
    path: String,
    hash: String,
    model: String,
}

fn stored_files(conn: &Connection, workspace: &str) -> AppResult<Vec<StoredFile>> {
    let mut stmt =
        conn.prepare("SELECT path, content_hash, model FROM code_files WHERE workspace = ?1")?;
    let rows = stmt.query_map(params![workspace], |r| {
        Ok(StoredFile {
            path: r.get(0)?,
            hash: r.get(1)?,
            model: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn replace_file(
    conn: &Connection,
    workspace: &str,
    file: &SourceFile,
    model: &str,
    vectors: &[Vec<f32>],
) -> AppResult<()> {
    if vectors.len() != file.chunks.len() {
        return Err(AppError::Other(
            "embedding count did not match the chunk count".into(),
        ));
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM code_chunks WHERE workspace = ?1 AND path = ?2",
        params![workspace, file.rel],
    )?;
    for (chunk, vector) in file.chunks.iter().zip(vectors) {
        tx.execute(
            "INSERT INTO code_chunks
                (workspace, path, start_line, end_line, content, content_hash, embedding, model)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                workspace,
                file.rel,
                chunk.start_line as i64,
                chunk.end_line as i64,
                chunk.text,
                file.hash,
                embed_blob(vector),
                model,
            ],
        )?;
    }
    tx.execute(
        "INSERT INTO code_files (workspace, path, content_hash, model, indexed_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(workspace, path) DO UPDATE SET
            content_hash = excluded.content_hash,
            model = excluded.model,
            indexed_at = excluded.indexed_at",
        params![
            workspace,
            file.rel,
            file.hash,
            model,
            chrono::Utc::now().to_rfc3339()
        ],
    )?;
    tx.commit()?;
    Ok(())
}

fn delete_path(conn: &Connection, workspace: &str, path: &str) -> AppResult<()> {
    conn.execute(
        "DELETE FROM code_chunks WHERE workspace = ?1 AND path = ?2",
        params![workspace, path],
    )?;
    conn.execute(
        "DELETE FROM code_files WHERE workspace = ?1 AND path = ?2",
        params![workspace, path],
    )?;
    Ok(())
}

/// Indexes `workspace`, skipping files whose hash and model are unchanged.
pub async fn reindex(
    db: &Mutex<Connection>,
    workspace: &Path,
    base_url: &str,
    model: &str,
    keep_alive: Option<&KeepAlive>,
) -> AppResult<IndexStatus> {
    let key = workspace_key(workspace).map_err(AppError::Other)?;
    let scan = scan_workspace(workspace).map_err(AppError::Other)?;
    let existing = {
        let conn = db.lock().unwrap();
        stored_files(&conn, &key)?
    };
    let existing: HashMap<String, StoredFile> =
        existing.into_iter().map(|f| (f.path.clone(), f)).collect();
    // Every file still on disk is kept, even when the chunk cap stops embedding
    // later ones. Otherwise a full index would delete the tail on the next run.
    let seen: HashSet<String> = scan.files.iter().map(|f| f.rel.clone()).collect();
    let mut truncated = scan.truncated;
    let mut total_chunks = 0usize;
    let client = Ollama::new(base_url);
    for file in &scan.files {
        if total_chunks >= MAX_CHUNKS {
            truncated = true;
            break;
        }
        let unchanged = existing
            .get(&file.rel)
            .is_some_and(|prev| prev.hash == file.hash && prev.model == model);
        if unchanged {
            total_chunks += file.chunks.len().min(MAX_CHUNKS - total_chunks);
            continue;
        }
        let room = MAX_CHUNKS.saturating_sub(total_chunks);
        if room == 0 {
            truncated = true;
            break;
        }
        let chunks: Vec<Chunk> = file.chunks.iter().take(room).cloned().collect();
        if chunks.len() < file.chunks.len() {
            truncated = true;
        }
        let mut vectors = Vec::with_capacity(chunks.len());
        for batch in chunks.chunks(EMBED_BATCH) {
            let inputs: Vec<String> = batch.iter().map(|c| c.text.clone()).collect();
            let got = client.embed(model, &inputs, keep_alive).await?;
            vectors.extend(got);
        }
        // A partial file is stored under an empty hash so the next index retries it.
        let stored = SourceFile {
            rel: file.rel.clone(),
            hash: if chunks.len() == file.chunks.len() {
                file.hash.clone()
            } else {
                String::new()
            },
            chunks,
        };
        let conn = db.lock().unwrap();
        replace_file(&conn, &key, &stored, model, &vectors)?;
        total_chunks += stored.chunks.len();
    }
    {
        let conn = db.lock().unwrap();
        let stale: Vec<String> = existing
            .keys()
            .filter(|path| !seen.contains(*path))
            .cloned()
            .collect();
        for path in stale {
            delete_path(&conn, &key, &path)?;
        }
        conn.execute(
            "INSERT INTO code_index_meta (workspace, model, truncated, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(workspace) DO UPDATE SET
                model = excluded.model,
                truncated = excluded.truncated,
                updated_at = excluded.updated_at",
            params![
                key,
                model,
                i64::from(truncated),
                chrono::Utc::now().to_rfc3339()
            ],
        )?;
        let configured =
            crate::db::get_setting(&conn, crate::db::SETTING_EMBEDDING_MODEL)?.unwrap_or_default();
        status(&conn, &key, configured.trim())
    }
}

#[derive(Debug, Clone)]
pub struct ChunkRow {
    pub path: String,
    pub start_line: i64,
    pub end_line: i64,
    pub content: String,
    pub embedding: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct PreparedIndex {
    pub model: String,
    pub base_url: String,
    pub chunks: Vec<ChunkRow>,
}

pub struct SearchOutput {
    pub ok: bool,
    pub content: String,
}

/// Loads the index for a search, or a message the model can act on.
pub fn prepare(conn: &Connection, workspace: Option<&Path>) -> Result<PreparedIndex, String> {
    let Some(workspace) = workspace else {
        return Err(
            "No workspace folder is set for this chat, so search_code has nothing to search. Ask the user to choose a workspace, or use grep after they do."
                .into(),
        );
    };
    let key = workspace_key(workspace)?;
    let configured = crate::db::get_setting(conn, crate::db::SETTING_EMBEDDING_MODEL)
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let configured = configured.trim().to_string();
    if configured.is_empty() {
        return Err(
            "No embedding model is selected. Pick one in Settings (for example nomic-embed-text), index the workspace, and try search_code again. Use grep for an exact search meanwhile."
                .into(),
        );
    }
    let indexed: Option<String> = conn
        .query_row(
            "SELECT model FROM code_index_meta WHERE workspace = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some(indexed_model) = indexed else {
        return Err(
            "This workspace is not indexed yet. Index it from the workspace menu or Settings, then try search_code again. Use grep for an exact search meanwhile."
                .into(),
        );
    };
    if indexed_model != configured {
        return Err(format!(
            "The index was built with `{indexed_model}`, but Settings now uses `{configured}`. Re-index the workspace, or switch the embedding model back. Use grep meanwhile."
        ));
    }
    let mut stmt = conn
        .prepare(
            "SELECT path, start_line, end_line, content, embedding
             FROM code_chunks WHERE workspace = ?1 AND model = ?2",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![key, configured], |r| {
            let blob: Vec<u8> = r.get(4)?;
            Ok(ChunkRow {
                path: r.get(0)?,
                start_line: r.get(1)?,
                end_line: r.get(2)?,
                content: r.get(3)?,
                embedding: blob_embed(&blob),
            })
        })
        .map_err(|e| e.to_string())?;
    let chunks: Vec<ChunkRow> = rows.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
    if chunks.is_empty() {
        return Err(
            "The code index for this workspace is empty. Index it again, or use grep.".into(),
        );
    }
    let base_url = ollama_base_url(conn)?;
    Ok(PreparedIndex {
        model: configured,
        base_url,
        chunks,
    })
}

pub fn rank<'a>(query: &[f32], chunks: &'a [ChunkRow], k: usize) -> Vec<(f32, &'a ChunkRow)> {
    let mut scored: Vec<(f32, &ChunkRow)> = chunks
        .iter()
        .map(|c| (cosine(query, &c.embedding), c))
        .filter(|(score, _)| score.is_finite())
        .collect();
    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.path.cmp(&b.1.path))
            .then_with(|| a.1.start_line.cmp(&b.1.start_line))
    });
    scored.truncate(k);
    scored
}

fn format_hits(hits: &[(f32, &ChunkRow)]) -> String {
    if hits.is_empty() {
        return "No indexed snippets matched. Try a different query, or use grep.".into();
    }
    let mut out = String::new();
    for (score, row) in hits {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        let snippet: String = row.content.chars().take(1_200).collect();
        out.push_str(&format!(
            "{}:{}-{} ({:.2})\n{snippet}",
            row.path, row.start_line, row.end_line, score
        ));
    }
    out
}

fn wanted_k(args: &Value) -> Result<usize, String> {
    let Some(v) = args.get("k") else {
        return Ok(DEFAULT_K);
    };
    if v.is_null() {
        return Ok(DEFAULT_K);
    }
    let n = v
        .as_u64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
        .ok_or_else(|| "`k` must be a number".to_string())?;
    if n == 0 {
        return Err("`k` must be at least 1".into());
    }
    Ok((n as usize).min(MAX_K))
}

/// Embeds the query and returns the closest snippets.
pub async fn query(index: &PreparedIndex, args: &Value) -> SearchOutput {
    let Some(text) = args.get("query").and_then(Value::as_str).map(str::trim) else {
        return SearchOutput {
            ok: false,
            content: "Error: search_code needs a `query` string.".into(),
        };
    };
    if text.is_empty() {
        return SearchOutput {
            ok: false,
            content: "Error: search_code needs a non-empty `query`.".into(),
        };
    }
    let k = match wanted_k(args) {
        Ok(k) => k,
        Err(e) => {
            return SearchOutput {
                ok: false,
                content: format!("Error: {e}"),
            };
        }
    };
    let client = Ollama::new(&index.base_url);
    let vectors = match client.embed(&index.model, &[text.to_string()], None).await {
        Ok(v) => v,
        Err(e) => {
            return SearchOutput {
                ok: true,
                content: format!(
                    "Could not embed the query with `{model}` ({e}). Use grep for an exact search, or check that Ollama is running and the embedding model is pulled.",
                    model = index.model
                ),
            };
        }
    };
    let Some(query_vec) = vectors.into_iter().next() else {
        return SearchOutput {
            ok: true,
            content: "The embedding model returned no vector. Use grep instead.".into(),
        };
    };
    let hits = rank(&query_vec, &index.chunks, k);
    SearchOutput {
        ok: true,
        content: format_hits(&hits),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn chunks_short_files_once_and_overlaps_long_ones() {
        assert!(chunk_source("").is_empty());
        assert!(chunk_source("   \n\n").is_empty());
        let one = chunk_source("alpha\nbeta\n");
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].start_line, 1);
        assert_eq!(one[0].end_line, 2);
        assert!(one[0].text.contains("alpha"));

        let lines = (1..=100)
            .map(|n| format!("line {n}"))
            .collect::<Vec<_>>()
            .join("\n");
        let chunks = chunk_source(&lines);
        assert!(chunks.len() > 1);
        assert_eq!(chunks[0].start_line, 1);
        assert_eq!(chunks[0].end_line, CHUNK_LINES);
        assert_eq!(chunks[1].start_line, CHUNK_LINES - CHUNK_OVERLAP + 1);
        assert!(chunks.last().unwrap().end_line >= 100);
    }

    #[test]
    fn cosine_is_one_for_the_same_vector_and_zero_when_orthogonal() {
        assert!((cosine(&[1.0, 0.0], &[1.0, 0.0]) - 1.0).abs() < 1e-5);
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-5);
        assert_eq!(cosine(&[1.0], &[1.0, 0.0]), 0.0);
        assert_eq!(cosine(&[], &[1.0]), 0.0);
    }

    #[test]
    fn hash_changes_when_bytes_change() {
        assert_eq!(content_hash(b"abc"), content_hash(b"abc"));
        assert_ne!(content_hash(b"abc"), content_hash(b"abd"));
    }

    fn project() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oh-index-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join(".gitignore"), "ignored.rs\nnode_modules/\n").unwrap();
        std::fs::write(
            dir.join("src/lib.rs"),
            "pub fn alpha_widget() -> i32 { 42 }\n",
        )
        .unwrap();
        std::fs::write(dir.join("src/other.rs"), "fn beta_unrelated() {}\n").unwrap();
        std::fs::write(dir.join("ignored.rs"), "fn secret_alpha() {}\n").unwrap();
        std::fs::write(dir.join("Cargo.lock"), "lockfile contents\n").unwrap();
        std::fs::write(dir.join("secrets.pem"), "-----BEGIN-----\n").unwrap();
        std::fs::write(dir.join("credentials.json"), "{\"token\":\"x\"}\n").unwrap();
        std::fs::create_dir_all(dir.join("node_modules/pkg")).unwrap();
        std::fs::write(dir.join("node_modules/pkg/index.js"), "alpha_widget\n").unwrap();
        std::fs::write(dir.join("blob.bin"), b"a\0b").unwrap();
        dir
    }

    #[test]
    fn scan_skips_ignored_binary_lock_and_secret_files() {
        let dir = project();
        let scan = scan_workspace(&dir).unwrap();
        let rels: Vec<_> = scan.files.iter().map(|f| f.rel.as_str()).collect();
        assert!(rels.contains(&"src/lib.rs"), "{rels:?}");
        assert!(rels.contains(&"src/other.rs"), "{rels:?}");
        assert!(!rels.iter().any(|r| r.contains("node_modules")));
        assert!(!rels.iter().any(|r| r.contains("ignored.rs")));
        assert!(!rels.iter().any(|r| r.contains("Cargo.lock")));
        assert!(!rels.iter().any(|r| r.contains("secrets.pem")));
        assert!(!rels.iter().any(|r| r.contains("credentials.json")));
        assert!(!rels.iter().any(|r| r.contains("blob.bin")));
        let _ = std::fs::remove_dir_all(dir);
    }

    fn bag(text: &str) -> Vec<f32> {
        let mut v = [0.0f32; 4];
        for word in text.split(|c: char| !c.is_ascii_alphanumeric()) {
            match word {
                "alpha" | "widget" => v[0] += 1.0,
                "beta" | "unrelated" => v[1] += 1.0,
                "gamma" => v[2] += 1.0,
                _ => v[3] += 0.1,
            }
        }
        v.to_vec()
    }

    async fn fake_embed(requests: std::sync::Arc<Mutex<Vec<Vec<String>>>>) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let reqs = requests.clone();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 8192];
                    loop {
                        if let Some(header_end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            let headers = String::from_utf8_lossy(&buf[..header_end]).to_string();
                            let len = headers
                                .lines()
                                .find_map(|l| {
                                    l.to_ascii_lowercase()
                                        .strip_prefix("content-length:")
                                        .map(|n| n.trim().parse::<usize>().unwrap_or(0))
                                })
                                .unwrap_or(0);
                            let start = header_end + 4;
                            while buf.len() < start + len {
                                let n = sock.read(&mut tmp).await.unwrap_or(0);
                                if n == 0 {
                                    break;
                                }
                                buf.extend_from_slice(&tmp[..n]);
                            }
                            if buf.len() < start + len {
                                break;
                            }
                            let body = &buf[start..start + len];
                            let parsed: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
                            let inputs: Vec<String> = parsed
                                .get("input")
                                .and_then(Value::as_array)
                                .map(|a| {
                                    a.iter()
                                        .filter_map(|v| v.as_str().map(str::to_string))
                                        .collect()
                                })
                                .unwrap_or_default();
                            reqs.lock().unwrap().push(inputs.clone());
                            let embeddings: Vec<Vec<f32>> = inputs.iter().map(|t| bag(t)).collect();
                            let resp_body =
                                serde_json::json!({ "embeddings": embeddings }).to_string();
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                resp_body.len(),
                                resp_body
                            );
                            let _ = sock.write_all(resp.as_bytes()).await;
                            break;
                        }
                        let n = sock.read(&mut tmp).await.unwrap_or(0);
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                    }
                });
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn incremental_index_and_cosine_retrieval() {
        let dir = project();
        let requests = std::sync::Arc::new(Mutex::new(Vec::new()));
        let base = fake_embed(requests.clone()).await;
        let conn = crate::db::open_in_memory().unwrap();
        let db = Mutex::new(conn);
        {
            let conn = db.lock().unwrap();
            let mut backends = crate::backend::load(&conn).unwrap();
            let ollama = backends
                .iter_mut()
                .find(|b| b.kind == crate::backend::Kind::Ollama)
                .unwrap();
            ollama.base_url = base.clone();
            crate::backend::save(&conn, &backends).unwrap();
        }
        let model = "nomic-embed-text";
        let first = reindex(&db, &dir, &base, model, None).await.unwrap();
        assert_eq!(first.file_count, 2);
        assert!(first.chunk_count >= 2);
        let calls_after_first = requests.lock().unwrap().len();
        assert!(calls_after_first >= 1);

        let second = reindex(&db, &dir, &base, model, None).await.unwrap();
        assert_eq!(second.file_count, 2);
        assert_eq!(
            requests.lock().unwrap().len(),
            calls_after_first,
            "unchanged files must not be embedded again"
        );

        std::fs::write(
            dir.join("src/lib.rs"),
            "pub fn alpha_widget() -> i32 { 7 }\n",
        )
        .unwrap();
        reindex(&db, &dir, &base, model, None).await.unwrap();
        assert!(requests.lock().unwrap().len() > calls_after_first);

        std::fs::remove_file(dir.join("src/other.rs")).unwrap();
        let after_delete = reindex(&db, &dir, &base, model, None).await.unwrap();
        assert_eq!(after_delete.file_count, 1);

        let key = workspace_key(&dir).unwrap();
        {
            let conn = db.lock().unwrap();
            crate::db::set_setting(&conn, crate::db::SETTING_EMBEDDING_MODEL, model).unwrap();
            let missing = prepare(&conn, None).unwrap_err();
            assert!(missing.contains("grep") || missing.contains("workspace"));
            let no_model = {
                crate::db::set_setting(&conn, crate::db::SETTING_EMBEDDING_MODEL, "").unwrap();
                let msg = prepare(&conn, Some(dir.as_path())).unwrap_err();
                crate::db::set_setting(&conn, crate::db::SETTING_EMBEDDING_MODEL, model).unwrap();
                msg
            };
            assert!(no_model.contains("grep"), "{no_model}");
            assert!(no_model.contains("Settings"), "{no_model}");
        }

        let prepared = {
            let conn = db.lock().unwrap();
            prepare(&conn, Some(dir.as_path())).unwrap()
        };
        assert_eq!(prepared.chunks.len() as u64, after_delete.chunk_count);
        assert!(prepared.chunks.iter().all(|c| c.path == "src/lib.rs"));

        let hit = query(
            &prepared,
            &serde_json::json!({"query": "alpha widget", "k": 3}),
        )
        .await;
        assert!(hit.ok, "{}", hit.content);
        assert!(hit.content.contains("src/lib.rs:"), "{}", hit.content);
        assert!(hit.content.contains("alpha_widget"), "{}", hit.content);

        let bad = query(&prepared, &serde_json::json!({})).await;
        assert!(!bad.ok);

        let conn = db.lock().unwrap();
        let st = status(&conn, &key, model).unwrap();
        assert_eq!(st.file_count, 1);
        assert_eq!(st.indexed_model.as_deref(), Some(model));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rank_prefers_the_closer_vector() {
        let chunks = vec![
            ChunkRow {
                path: "a.rs".into(),
                start_line: 1,
                end_line: 2,
                content: "alpha".into(),
                embedding: vec![1.0, 0.0],
            },
            ChunkRow {
                path: "b.rs".into(),
                start_line: 4,
                end_line: 5,
                content: "beta".into(),
                embedding: vec![0.0, 1.0],
            },
        ];
        let top = rank(&[0.9, 0.1], &chunks, 1);
        assert_eq!(top[0].1.path, "a.rs");
        assert_eq!(top[0].1.start_line, 1);
    }
}
