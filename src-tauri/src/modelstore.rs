//! Deleting models, and what that would do.
//!
//! Outrein deletes what it keeps itself (the built-in engine's models, image
//! and listening models, Pip's voice, unfinished downloads) and asks Ollama to delete
//! Ollama's. Files of LM Studio, Hugging Face tools and folders the person
//! added are left to them.
//!
//! A model's size is often not what deleting it frees. A model taken over from
//! another app is a second name for the same file, and two Ollama tags can
//! share one. So before anything is deleted, [`removal`] looks at who else
//! holds the files.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::Serialize;

use crate::activity;
use crate::backend::{self, split_key};
use crate::error::{AppError, AppResult};
use crate::llamaengine::{self, LlamaEngine};
use crate::llamamodels;
use crate::localmodels::{self, LocalModel, Places, Source};
use crate::speak::natural;
use crate::{AppState, imagegen, imagemodels, listen};

/// Another name for the same files, which keeps them on the disk.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Keeper {
    pub source: Source,
    pub name: String,
}

/// What deleting a model would do.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Removal {
    /// Space that comes free. None when its files can't be seen from here.
    pub freed_bytes: Option<u64>,
    /// Part of that: a lookup table no other model needs.
    pub table_bytes: u64,
    /// Files stay on the disk because something else holds them too.
    pub shared: bool,
    /// Who that is, as far as a scan can tell.
    pub keepers: Vec<Keeper>,
    /// Assistants and projects set to use it.
    pub used_by: Vec<String>,
    /// Why it can't be deleted now.
    pub busy: Option<String>,
}

/// Something else Outrein downloaded, beside the chat models.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Extra {
    pub id: String,
    pub kind: ExtraKind,
    pub name: String,
    pub size_bytes: u64,
    /// For a lookup table: the models that need it. It goes with the last one.
    pub needed_by: Vec<String>,
    /// Being downloaded or used, so it can't be deleted now.
    pub busy: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ExtraKind {
    /// What a stopped download of a chat model left.
    Unfinished,
    Table,
    Image,
    Listening,
    /// Pip's natural voice.
    Voice,
}

/// The space that comes free when `files` go, and who else holds some of them.
/// `others` are the models that stay.
fn weigh(files: &[PathBuf], others: &[&LocalModel]) -> (u64, bool, Vec<Keeper>) {
    let mut names: HashMap<(u64, u64), u64> = HashMap::new();
    for f in files.iter().filter(|f| !f.is_symlink()) {
        if let Some(id) = localmodels::file_id(f) {
            *names.entry(id).or_default() += 1;
        }
    }
    let mut holders: HashMap<(u64, u64), Vec<&LocalModel>> = HashMap::new();
    for m in others {
        for id in m
            .files
            .iter()
            .filter_map(|f| localmodels::file_id(Path::new(f)))
        {
            holders.entry(id).or_default().push(m);
        }
    }
    let (mut freed, mut shared, mut keepers) = (0, false, Vec::new());
    let mut seen = HashSet::new();
    for f in files {
        let Ok(meta) = std::fs::metadata(f) else {
            continue;
        };
        let Some(id) = localmodels::file_id(f) else {
            freed += meta.len();
            continue;
        };
        if !seen.insert(id) {
            continue;
        }
        let held = holders.get(&id);
        // A link from another disk has none of the names counted here.
        let ours = names.get(&id).copied().unwrap_or(0);
        if held.is_none() && ours > 0 && links(&meta) <= ours {
            freed += meta.len();
            continue;
        }
        shared = true;
        for m in held.into_iter().flatten() {
            let k = Keeper {
                source: m.source,
                name: m.name.clone(),
            };
            if !keepers.contains(&k) {
                keepers.push(k);
            }
        }
    }
    (freed, shared, keepers)
}

/// How many names a file has on its disk.
fn links(meta: &std::fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        std::os::unix::fs::MetadataExt::nlink(meta)
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        1
    }
}

/// Every file of a model in the engine's folder.
fn engine_files(path: &Path) -> Vec<PathBuf> {
    if !path.is_dir() {
        return vec![path.into()];
    }
    std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect()
}

fn same_tag(a: &str, b: &str) -> bool {
    a.trim_end_matches(":latest") == b.trim_end_matches(":latest")
}

/// What the disk says about deleting a model of the engine.
fn from_engine(engine: &LlamaEngine, places: &Places, name: &str) -> Result<Removal, String> {
    let models = engine.models();
    let model = models
        .iter()
        .find(|m| m.name == name)
        .ok_or_else(|| format!("{name} isn't there any more."))?;
    let all = localmodels::scan_all(places).models;
    let others: Vec<&LocalModel> = all
        .iter()
        .filter(|m| m.engine_name.as_deref() != Some(name))
        .collect();
    let (freed, shared, keepers) = weigh(&engine_files(Path::new(&model.path)), &others);
    let table_bytes = crate::tables::bytes_going_with(name, &models, &engine.tables_dir());
    Ok(Removal {
        freed_bytes: Some(freed + table_bytes),
        table_bytes,
        shared,
        keepers,
        ..Removal::default()
    })
}

/// The same for one of Ollama's. Without its files here, only the size
/// Ollama gives is known.
fn from_ollama(places: &Places, name: &str) -> Removal {
    let all = localmodels::scan_all(places).models;
    let is_it = |m: &LocalModel| m.source == Source::Ollama && same_tag(&m.name, name);
    let Some(model) = all.iter().find(|m| is_it(m)) else {
        return Removal::default();
    };
    let files: Vec<PathBuf> = model.files.iter().map(PathBuf::from).collect();
    let others: Vec<&LocalModel> = all.iter().filter(|m| !is_it(m)).collect();
    let (freed, shared, keepers) = weigh(&files, &others);
    Removal {
        freed_bytes: Some(freed),
        shared,
        keepers,
        ..Removal::default()
    }
}

/// Assistants and projects that name this model.
fn used_by(conn: &Connection, key: &str) -> AppResult<Vec<String>> {
    let is_it = |m: &Option<String>| m.as_deref() == Some(key);
    let mut out: Vec<String> = crate::profiles::list(conn)?
        .into_iter()
        .filter(|p| is_it(&p.model) || is_it(&p.fast_model) || is_it(&p.heavy_model))
        .map(|p| p.name)
        .collect();
    out.extend(
        crate::projects::list(conn)?
            .into_iter()
            .filter(|p| is_it(&p.model) || is_it(&p.coordinator_model))
            .map(|p| p.name),
    );
    Ok(out)
}

/// Why `key` can't go now. Deleting one of the engine's models restarts it,
/// which would cut off whatever any of its models is doing.
fn busy(jobs: &[activity::View], key: &str) -> Option<String> {
    let (server, name) = split_key(key);
    jobs.iter().find_map(|j| {
        if j.kind == activity::Kind::Download && j.title == name {
            return Some(format!("{name} is still downloading. Stop that first."));
        }
        // Deleting also clears away tables nothing needs yet.
        if j.kind == activity::Kind::Download
            && server == llamaengine::BACKEND_ID
            && crate::tables::is_table(&j.title)
        {
            return Some("A lookup table is still downloading. Stop that first.".into());
        }
        let model = j.model.as_deref()?;
        let hit = if server == llamaengine::BACKEND_ID {
            split_key(model).0 == server
        } else {
            model == key
        };
        hit.then(|| {
            format!(
                "“{}” is using {}. Stop it or wait for it, then delete.",
                j.title,
                split_key(model).1
            )
        })
    })
}

fn is_local(url: &str) -> bool {
    let host = url.split("://").last().unwrap_or(url);
    ["localhost", "127.", "0.0.0.0", "[::1]"]
        .iter()
        .any(|h| host.starts_with(h))
}

fn engine() -> AppResult<&'static LlamaEngine> {
    llamaengine::get().ok_or_else(|| AppError::Other("The built-in engine isn't set up.".into()))
}

/// The Ollama server a key belongs to.
fn ollama_of(state: &AppState, id: &str) -> AppResult<backend::BackendConfig> {
    backend::load(&state.db.lock().unwrap())?
        .into_iter()
        .find(|c| c.id == id && c.kind == backend::Kind::Ollama)
        .ok_or_else(|| {
            AppError::Other("Outrein can only delete its own models and Ollama's.".into())
        })
}

/// What deleting the model `key` names would do. Changes nothing.
pub async fn removal(state: &AppState, places: Places, key: &str) -> AppResult<Removal> {
    let (server, name) = split_key(key);
    let name = name.to_string();
    let mut out = if server == llamaengine::BACKEND_ID {
        let engine = engine()?;
        tauri::async_runtime::spawn_blocking(move || from_engine(engine, &places, &name))
            .await
            .map_err(|e| AppError::Other(e.to_string()))?
            .map_err(AppError::Other)?
    } else if is_local(&ollama_of(state, server)?.base_url) {
        tauri::async_runtime::spawn_blocking(move || from_ollama(&places, &name))
            .await
            .map_err(|e| AppError::Other(e.to_string()))?
    } else {
        Removal::default()
    };
    out.used_by = used_by(&state.db.lock().unwrap(), key)?;
    out.busy = busy(&activity::now(state).jobs, key);
    Ok(out)
}

/// Deletes a model of the engine or of Ollama.
pub async fn delete(state: &AppState, key: &str) -> AppResult<()> {
    if let Some(why) = busy(&activity::now(state).jobs, key) {
        return Err(AppError::Other(why));
    }
    let (server, name) = split_key(key);
    if server == llamaengine::BACKEND_ID {
        let engine = engine()?;
        engine.stop().await;
        engine.remove_model(name).map_err(AppError::Other)?;
        // It's gone either way; an engine that won't start says so by itself.
        let _ = engine.restart().await;
        return Ok(());
    }
    let config = ollama_of(state, server)?;
    crate::ollama::Ollama::new(&config.base_url)
        .delete(name)
        .await
        .map_err(|e| match e {
            AppError::Http(e) if e.is_connect() => {
                AppError::Other("Ollama isn't running. Open it, then delete the model.".into())
            }
            e => e,
        })
}

/// Stopped downloads in a folder of the engine: name and bytes.
fn unfinished(folder: &Path) -> Vec<(String, u64)> {
    let mut out: Vec<(String, u64)> = std::fs::read_dir(folder.join(llamamodels::STAGING))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| {
            let bytes = engine_files(&e.path())
                .iter()
                .filter_map(|f| f.metadata().ok())
                .map(|m| m.len())
                .sum();
            (e.file_name().to_string_lossy().into_owned(), bytes)
        })
        .filter(|(_, bytes)| *bytes > 0)
        .collect();
    out.sort();
    out
}

fn folder_bytes(path: &Path) -> u64 {
    engine_files(path)
        .iter()
        .filter_map(|f| f.metadata().ok())
        .map(|m| m.len())
        .sum()
}

/// Everything else Outrein downloaded: what stopped downloads left, lookup
/// tables, and the models for images and for listening to calls.
pub fn extras(state: &AppState) -> Vec<Extra> {
    let jobs = activity::now(state).jobs;
    let on = |kind: activity::Kind| jobs.iter().any(|j| j.kind == kind);
    let mut out = Vec::new();
    if let Some(engine) = llamaengine::get() {
        for folder in [engine.models_dir(), engine.tables_dir()] {
            out.extend(unfinished(&folder).into_iter().map(|(name, size_bytes)| {
                Extra {
                    id: format!("unfinished:{name}"),
                    kind: ExtraKind::Unfinished,
                    busy: jobs
                        .iter()
                        .any(|j| j.kind == activity::Kind::Download && j.title == name),
                    name,
                    size_bytes,
                    needed_by: Vec::new(),
                }
            }));
        }
        out.extend(
            crate::tables::on_disk(&engine.models(), &engine.tables_dir())
                .into_iter()
                .map(|(name, size_bytes, needed_by)| Extra {
                    id: format!("table:{name}"),
                    kind: ExtraKind::Table,
                    name: name.into(),
                    size_bytes,
                    needed_by,
                    busy: false,
                }),
        );
    }
    let root = state.image_engine.root();
    for m in imagemodels::catalog() {
        let size_bytes = imagemodels::bytes_on_disk(root, &m.id);
        if size_bytes > 0 {
            out.push(Extra {
                id: format!("image:{}", m.id),
                kind: ExtraKind::Image,
                name: m.label(),
                size_bytes,
                needed_by: Vec::new(),
                busy: on(activity::Kind::ImageDownload),
            });
        }
    }
    for kind in listen::models::ALL {
        let size_bytes = kind
            .on_disk(&state.data_dir)
            .iter()
            .map(|p| folder_bytes(p))
            .sum();
        if size_bytes > 0 {
            out.push(Extra {
                id: format!("listening:{}", kind.name()),
                kind: ExtraKind::Listening,
                name: kind.name().into(),
                size_bytes,
                needed_by: Vec::new(),
                busy: on(activity::Kind::ListenDownload) || on(activity::Kind::Call),
            });
        }
    }
    let size_bytes = natural::on_disk(&state.data_dir)
        .iter()
        .map(|p| folder_bytes(p))
        .sum();
    if size_bytes > 0 {
        out.push(Extra {
            id: "voice".into(),
            kind: ExtraKind::Voice,
            name: "Pip's natural voice".into(),
            size_bytes,
            needed_by: Vec::new(),
            busy: natural::state(&state.data_dir).running,
        });
    }
    out
}

/// Deletes one of [`extras`], by its id.
pub async fn delete_extra(state: &AppState, id: &str) -> AppResult<()> {
    let extra = extras(state)
        .into_iter()
        .find(|e| e.id == id)
        .ok_or_else(|| AppError::Other("That isn't there any more.".into()))?;
    if extra.busy {
        return Err(AppError::Other(format!(
            "{} is in use or still downloading. Stop that first.",
            extra.name
        )));
    }
    match extra.kind {
        ExtraKind::Unfinished => {
            let engine = engine()?;
            for folder in [engine.models_dir(), engine.tables_dir()] {
                llamamodels::discard_partial(&folder, &extra.name);
            }
            Ok(())
        }
        ExtraKind::Table if extra.needed_by.is_empty() => {
            let engine = engine()?;
            crate::tables::remove_unused(&engine.models(), &engine.tables_dir());
            Ok(())
        }
        ExtraKind::Table => Err(AppError::Other(format!(
            "{} can't run without it. The table goes with the last model that needs it.",
            extra.needed_by.join(", ")
        ))),
        ExtraKind::Image => {
            let model = id.trim_start_matches("image:");
            delete_image(state, model).await.map(drop)
        }
        ExtraKind::Voice => natural::remove(&state.data_dir)
            .await
            .map_err(AppError::Other),
        ExtraKind::Listening => {
            for kind in listen::models::ALL
                .into_iter()
                .filter(|k| k.name() == extra.name)
            {
                for path in kind.on_disk(&state.data_dir) {
                    if path.is_dir() {
                        std::fs::remove_dir_all(&path)?;
                    } else {
                        std::fs::remove_file(&path)?;
                    }
                }
            }
            Ok(())
        }
    }
}

/// Deletes an image model. If it was the default, the next installed one
/// takes over.
pub async fn delete_image(
    state: &AppState,
    model_id: &str,
) -> AppResult<imagegen::ImageGenSettings> {
    state.image_engine.stop().await;
    let root = state.image_engine.root();
    imagemodels::delete(root, model_id).map_err(AppError::Other)?;
    let conn = state.db.lock().unwrap();
    let mut settings = imagegen::load(&conn)?;
    if settings.engine_model == model_id {
        settings.engine_model = imagemodels::catalog()
            .into_iter()
            .find(|m| imagemodels::is_installed(root, &m.id))
            .map(|m| m.id)
            .unwrap_or_default();
    }
    imagegen::save(&conn, settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gguf::testing::file as gguf_file;

    struct Mac(PathBuf);
    impl Mac {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("oh-store-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(p.join("llm/models")).unwrap();
            Self(p)
        }
        fn put(&self, path: &str, body: &[u8]) -> PathBuf {
            let p = self.0.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, body).unwrap();
            p
        }
        fn engine(&self) -> LlamaEngine {
            LlamaEngine::new(self.0.join("llm"), None)
        }
        fn places(&self) -> Places {
            Places {
                home: self.0.clone(),
                engine: Some(self.engine().models_dir()),
                ..Places::default()
            }
        }
        /// An Ollama tag whose weights are the blob named by `c`.
        fn ollama(&self, tag: &str, c: char) -> PathBuf {
            let hex = c.to_string().repeat(64);
            self.put(
                &format!(".ollama/models/manifests/registry.ollama.ai/library/qwen3/{tag}"),
                serde_json::json!({ "layers": [{
                    "mediaType": "application/vnd.ollama.image.model",
                    "digest": format!("sha256:{hex}") }] })
                .to_string()
                .as_bytes(),
            );
            self.put(&format!(".ollama/models/blobs/sha256-{hex}"), &chat())
        }
    }
    impl Drop for Mac {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn chat() -> Vec<u8> {
        gguf_file(
            &[
                ("general.architecture", "qwen3"),
                ("tokenizer.chat_template", "{{ messages }}"),
            ],
            15,
            &["token_embd.weight"],
        )
    }
    fn size() -> u64 {
        chat().len() as u64
    }

    #[test]
    fn a_model_of_our_own_frees_its_size() {
        let mac = Mac::new();
        mac.put("llm/models/mine.gguf", &chat());
        mac.put("llm/models/eyes/eyes.gguf", &chat());
        mac.put("llm/models/eyes/mmproj.gguf", b"GGUF");
        let r = from_engine(&mac.engine(), &mac.places(), "mine").unwrap();
        assert_eq!((r.freed_bytes, r.shared), (Some(size()), false));
        let r = from_engine(&mac.engine(), &mac.places(), "eyes").unwrap();
        assert_eq!(r.freed_bytes, Some(size() + 4), "with its vision file");
        assert!(from_engine(&mac.engine(), &mac.places(), "../eyes").is_err());
    }

    #[test]
    fn a_model_shared_with_ollama_frees_nothing_until_both_are_gone() {
        let mac = Mac::new();
        let blob = mac.ollama("8b", 'a');
        localmodels::adopt(&mac.places(), "ollama:qwen3:8b").unwrap();
        let engine = mac.engine();

        let r = from_engine(&engine, &mac.places(), "qwen3-8b").unwrap();
        assert_eq!((r.freed_bytes, r.shared), (Some(0), true));
        assert_eq!(r.keepers.len(), 1);
        assert_eq!(r.keepers[0].source, Source::Ollama);
        assert_eq!(r.keepers[0].name, "qwen3:8b");
        let r = from_ollama(&mac.places(), "qwen3:8b");
        assert_eq!(r.freed_bytes, Some(0));
        assert_eq!(r.keepers[0].source, Source::Engine);

        engine.remove_model("qwen3-8b").unwrap();
        assert!(blob.is_file(), "Ollama's copy stays");
        let r = from_ollama(&mac.places(), "qwen3:8b");
        assert_eq!((r.freed_bytes, r.shared), (Some(size()), false));
    }

    #[test]
    fn two_ollama_tags_can_share_one_file() {
        let mac = Mac::new();
        mac.ollama("8b", 'a');
        mac.ollama("latest", 'a');
        let r = from_ollama(&mac.places(), "qwen3");
        assert_eq!(r.freed_bytes, Some(0));
        assert_eq!(r.keepers[0].name, "qwen3:8b");
        assert_eq!(
            from_ollama(&mac.places(), "not-here").freed_bytes,
            None,
            "no guess about files it can't see"
        );
    }

    #[cfg(unix)]
    #[test]
    fn copies_no_scan_finds_still_count() {
        let mac = Mac::new();
        let own = mac.put("Downloads/file.gguf", &chat());
        std::fs::hard_link(&own, mac.0.join("llm/models/linked.gguf")).unwrap();
        std::os::unix::fs::symlink(&own, mac.0.join("llm/models/far.gguf")).unwrap();
        let engine = mac.engine();
        let r = from_engine(&engine, &mac.places(), "linked").unwrap();
        assert_eq!((r.freed_bytes, r.shared), (Some(0), true));
        let r = from_engine(&engine, &mac.places(), "far").unwrap();
        assert_eq!((r.freed_bytes, r.shared), (Some(0), true));
        engine.remove_model("far").unwrap();
        engine.remove_model("linked").unwrap();
        assert!(own.is_file());
    }

    #[test]
    fn stopped_downloads_are_listed_with_what_they_hold() {
        let mac = Mac::new();
        mac.put("llm/models/.downloads/big-Q4/a.gguf.part", &[0; 30]);
        mac.put("llm/models/.downloads/big-Q4/b.gguf", &[0; 12]);
        std::fs::create_dir_all(mac.0.join("llm/models/.downloads/empty")).unwrap();
        let dir = mac.engine().models_dir();
        assert_eq!(unfinished(&dir), vec![("big-Q4".to_string(), 42)]);
        llamamodels::discard_partial(&dir, "big-Q4");
        assert!(unfinished(&dir).is_empty());
    }

    #[test]
    fn work_under_way_holds_a_delete_back() {
        let view = |kind, title: &str, model: Option<&str>| {
            let mut v = activity::View::new("1", kind, title);
            v.model = model.map(str::to_string);
            v
        };
        let chat = [view(activity::Kind::Chat, "Plans", Some("engine::a"))];
        assert!(busy(&chat, "engine::a").unwrap().contains("Plans"));
        assert!(
            busy(&chat, "engine::b").is_some(),
            "the engine restarts, so any of its models counts"
        );
        assert_eq!(busy(&chat, "ollama::a"), None);
        let pull = [view(activity::Kind::Download, "qwen3:8b", None)];
        assert!(busy(&pull, "ollama::qwen3:8b").is_some());
        assert_eq!(busy(&pull, "ollama::other"), None);
    }

    #[test]
    fn knows_a_server_on_this_mac() {
        assert!(is_local("http://localhost:11434"));
        assert!(is_local("http://127.0.0.1:11434"));
        assert!(!is_local("http://studio.local:11434"));
    }
}
