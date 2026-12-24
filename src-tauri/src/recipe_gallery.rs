//! Shared recipe gallery hosted as files on GitHub.
//!
//! Contributors add a recipe folder under `gallery/`. `gallery:build` packs
//! each folder with the same share format the app already imports, writes
//! `gallery/index.json`, and checks every entry with the recipe validator.
//! The app fetches that index only when someone opens Shared.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::recipe_share::{self, MAX_ARCHIVE_BYTES};
use crate::recipes::{self, Privacy};

/// The only index URL the app will fetch.
pub const INDEX_URL: &str =
    "https://raw.githubusercontent.com/mrlynn/outrein/main/gallery/index.json";
/// Recipe files must live under this prefix.
pub const FILE_BASE: &str = "https://raw.githubusercontent.com/mrlynn/outrein/main/gallery/";
pub const SETTING_HIDE_SHARED: &str = "hide_recipe_gallery";
const CACHE_DIR: &str = "recipe-gallery";
const INDEX_FILE: &str = "index.json";
const DEFAULT_UPDATED: &str = "2026-12-24";

const OFFLINE: &str =
    "The shared gallery could not be reached. Showing the last copy saved on this Mac.";
const OFFLINE_EMPTY: &str =
    "The shared gallery could not be reached, and this Mac has no saved copy yet.";
const BAD_INDEX: &str = "The shared gallery list could not be read.";
const HASH_MISMATCH: &str = "This recipe file does not match the gallery list. It was not opened.";
const BAD_FILE: &str = "This gallery recipe is not hosted where Outrein expects.";
const HIDDEN: &str = "The shared gallery is hidden in Settings.";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GalleryIndex {
    pub version: u32,
    pub updated: String,
    pub recipes: Vec<GalleryEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GalleryEntry {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub promise: String,
    pub duration: String,
    pub stage_count: usize,
    pub tools: Vec<String>,
    pub privacy: String,
    pub author: String,
    pub version: String,
    pub sha256: String,
    pub updated: String,
    pub file: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryFetch {
    pub index: GalleryIndex,
    pub from_cache: bool,
    pub offline: bool,
    pub note: Option<String>,
}

/// Privacy line used in the gallery index and the import preview.
pub fn privacy_summary(privacy: &Privacy) -> String {
    let mut bits = Vec::new();
    bits.push(if privacy.local_only {
        "Stays on this Mac"
    } else {
        "May leave this Mac"
    });
    bits.push(if privacy.allow_web {
        "May use the web"
    } else {
        "No web"
    });
    bits.push(if privacy.allow_shell {
        "May use the shell"
    } else {
        "No shell"
    });
    if privacy.exclude_sleep {
        bits.push("Sleep stays out");
    }
    if privacy.exclude_global_memory {
        bits.push("Global memory stays out");
    }
    format!("{}.", bits.join(". "))
}

/// Pack every recipe folder, rewrite packed files and `index.json`.
pub fn build(dir: &Path) -> AppResult<GalleryIndex> {
    let previous = read_index_file(&dir.join(INDEX_FILE)).ok();
    let today = today();
    let mut recipes = Vec::new();
    for folder in recipe_folders(dir)? {
        recipes.push(pack_one(dir, &folder, previous.as_ref(), &today)?);
    }
    recipes.sort_by_key(|a| a.name.to_lowercase());
    let index = GalleryIndex {
        version: 1,
        updated: recipes
            .iter()
            .map(|r| r.updated.as_str())
            .max()
            .unwrap_or(DEFAULT_UPDATED)
            .to_string(),
        recipes,
    };
    write_index(dir, &index)?;
    Ok(index)
}

/// Fail when a folder is invalid or `index.json` does not match a fresh build.
pub fn check(dir: &Path) -> AppResult<GalleryIndex> {
    let committed = read_index_file(&dir.join(INDEX_FILE))?;
    let tmp = std::env::temp_dir().join(format!("outrein-gallery-check-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).map_err(|e| AppError::Other(e.to_string()))?;
    let result = (|| {
        copy_recipe_folders(dir, &tmp)?;
        if dir.join(INDEX_FILE).is_file() {
            fs::copy(dir.join(INDEX_FILE), tmp.join(INDEX_FILE))
                .map_err(|e| AppError::Other(e.to_string()))?;
        }
        let built = build(&tmp)?;
        if built != committed {
            return Err(AppError::Other(
                "gallery/index.json is stale. Run npm run gallery:build.".into(),
            ));
        }
        for entry in &built.recipes {
            let packed = dir.join(&entry.file);
            let bytes = fs::read(&packed)
                .map_err(|_| AppError::Other(format!("gallery/{} is missing.", entry.file)))?;
            let hash = recipe_share::sha256_hex(&bytes);
            if hash != entry.sha256 {
                return Err(AppError::Other(format!(
                    "gallery/{} does not match the sha256 in index.json.",
                    entry.file
                )));
            }
            recipe_share::preview_file(Path::new("/tmp"), &packed)?;
        }
        Ok(built)
    })();
    let _ = fs::remove_dir_all(&tmp);
    result
}

pub fn hide_shared(conn: &rusqlite::Connection) -> AppResult<bool> {
    Ok(crate::db::get_setting(conn, SETTING_HIDE_SHARED)?
        .is_some_and(|v| v == "on" || v == "true" || v == "1"))
}

pub fn set_hide_shared(conn: &rusqlite::Connection, hide: bool) -> AppResult<()> {
    crate::db::set_setting(conn, SETTING_HIDE_SHARED, if hide { "on" } else { "off" })
}

/// Fetch the gallery index, or the last cached copy when the network fails.
pub async fn fetch_index(
    http: &reqwest::Client,
    data_dir: &Path,
    hide: bool,
) -> AppResult<GalleryFetch> {
    fetch_index_from(http, data_dir, hide, INDEX_URL).await
}

async fn fetch_index_from(
    http: &reqwest::Client,
    data_dir: &Path,
    hide: bool,
    index_url: &str,
) -> AppResult<GalleryFetch> {
    if hide {
        return Err(AppError::Other(HIDDEN.into()));
    }
    match fetch_index_fresh(http, data_dir, index_url).await {
        Ok(index) => Ok(GalleryFetch {
            index,
            from_cache: false,
            offline: false,
            note: None,
        }),
        Err(_) => match read_cached_index(data_dir) {
            Ok(index) => Ok(GalleryFetch {
                index,
                from_cache: true,
                offline: true,
                note: Some(OFFLINE.into()),
            }),
            Err(_) => Err(AppError::Other(OFFLINE_EMPTY.into())),
        },
    }
}

/// Download one gallery file, check its sha256, and stash it for the import path.
pub async fn download_entry(
    http: &reqwest::Client,
    data_dir: &Path,
    hide: bool,
    file: &str,
    sha256: &str,
) -> AppResult<String> {
    if hide {
        return Err(AppError::Other(HIDDEN.into()));
    }
    if !safe_gallery_file(file) {
        return Err(AppError::Other(BAD_FILE.into()));
    }
    let url = format!("{FILE_BASE}{file}");
    if !allowed_file_url(&url) {
        return Err(AppError::Other(BAD_FILE.into()));
    }
    download_checked(http, data_dir, file, sha256, &url).await
}

async fn download_checked(
    http: &reqwest::Client,
    data_dir: &Path,
    file: &str,
    sha256: &str,
    url: &str,
) -> AppResult<String> {
    let bytes = match fetch_bytes(http, url, MAX_ARCHIVE_BYTES, false).await {
        Ok(bytes) => {
            cache_file(data_dir, file, &bytes)?;
            bytes
        }
        Err(_) => read_cached_file(data_dir, file)?,
    };
    if recipe_share::sha256_hex(&bytes) != sha256.to_ascii_lowercase() {
        return Err(AppError::Other(HASH_MISMATCH.into()));
    }
    let path = recipe_share::stash_bytes(file, &bytes)?;
    Ok(path.to_string_lossy().to_string())
}

#[cfg(test)]
async fn download_cached_for_test(data_dir: &Path, file: &str, sha256: &str) -> AppResult<String> {
    download_checked(
        &reqwest::Client::new(),
        data_dir,
        file,
        sha256,
        "http://127.0.0.1:1/missing.outrein-recipe",
    )
    .await
}

/// Used by tests to apply a downloaded index without the network.
#[cfg(test)]
pub fn remember_index(data_dir: &Path, index: &GalleryIndex) -> AppResult<()> {
    write_cached_index(data_dir, index)
}

#[cfg(test)]
pub fn cached_index(data_dir: &Path) -> AppResult<GalleryIndex> {
    read_cached_index(data_dir)
}

async fn fetch_index_fresh(
    http: &reqwest::Client,
    data_dir: &Path,
    index_url: &str,
) -> AppResult<GalleryIndex> {
    let bytes = fetch_bytes(http, index_url, 512 * 1024, true).await?;
    let index: GalleryIndex =
        serde_json::from_slice(&bytes).map_err(|_| AppError::Other(BAD_INDEX.into()))?;
    if index.version == 0 || index.recipes.iter().any(|r| !safe_gallery_file(&r.file)) {
        return Err(AppError::Other(BAD_INDEX.into()));
    }
    write_cached_index(data_dir, &index)?;
    Ok(index)
}

async fn fetch_bytes(
    http: &reqwest::Client,
    url: &str,
    max: u64,
    index: bool,
) -> AppResult<Vec<u8>> {
    if index {
        if url != INDEX_URL && !cfg!(test) {
            return Err(AppError::Other(BAD_FILE.into()));
        }
    } else if !allowed_file_url(url) && !cfg!(test) {
        return Err(AppError::Other(BAD_FILE.into()));
    }
    let resp = http
        .get(url)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| AppError::Other(OFFLINE_EMPTY.into()))?;
    if !resp.status().is_success() {
        return Err(AppError::Other(OFFLINE_EMPTY.into()));
    }
    if !cfg!(test)
        && let Some(final_url) = resp.url().as_str().split('?').next()
        && final_url != INDEX_URL
        && !allowed_file_url(final_url)
    {
        return Err(AppError::Other(BAD_FILE.into()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|_| AppError::Other(OFFLINE_EMPTY.into()))?;
    if bytes.len() as u64 > max {
        return Err(AppError::Other(
            "This gallery file is too large to open.".into(),
        ));
    }
    Ok(bytes.to_vec())
}

fn allowed_file_url(url: &str) -> bool {
    url.starts_with(FILE_BASE)
        && url.ends_with(".outrein-recipe")
        && !url.contains("..")
        && url.matches('/').count() == FILE_BASE.matches('/').count()
}

fn safe_gallery_file(file: &str) -> bool {
    !file.is_empty()
        && file.ends_with(".outrein-recipe")
        && !file.contains('/')
        && !file.contains('\\')
        && !file.contains("..")
        && file
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

fn pack_one(
    dir: &Path,
    folder: &Path,
    previous: Option<&GalleryIndex>,
    today: &str,
) -> AppResult<GalleryEntry> {
    let loaded = recipes::load_folder(folder, "user").map_err(AppError::Other)?;
    if let Some(problem) = loaded.problem.clone() {
        return Err(AppError::Other(format!("{}: {problem}", folder.display())));
    }
    let report = recipes::validate_manifest(&loaded.manifest, &loaded.skills);
    if !report.ok {
        let detail = report
            .issues
            .iter()
            .filter(|i| i.level == "error")
            .map(|i| i.message.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        return Err(AppError::Other(format!("{}: {detail}", folder.display())));
    }
    if crate::recipe_builtins::is_builtin_id(&loaded.manifest.id) {
        return Err(AppError::Other(format!(
            "{} uses a built-in id. Gallery recipes need their own id.",
            folder.display()
        )));
    }
    let slug = folder
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| AppError::Other("A gallery folder name could not be read.".into()))?;
    let file = format!("{slug}.outrein-recipe");
    let dest = dir.join(&file);
    let info = recipes::info_of(&loaded);
    let previous_entry = previous.and_then(|idx| idx.recipes.iter().find(|e| e.id == info.id));
    let created = previous_entry
        .map(|e| format!("{}T00:00:00Z", e.updated))
        .unwrap_or_else(|| format!("{today}T00:00:00Z"));
    recipe_share::pack_folder(folder, &dest, &created)?;
    let bytes = fs::read(&dest).map_err(|e| AppError::Other(e.to_string()))?;
    let sha256 = recipe_share::sha256_hex(&bytes);
    let updated = match previous_entry {
        Some(prev) if prev.sha256 == sha256 => prev.updated.clone(),
        Some(_) => today.to_string(),
        None => today.to_string(),
    };
    if previous_entry.is_some_and(|prev| prev.sha256 != sha256) {
        recipe_share::pack_folder(folder, &dest, &format!("{updated}T00:00:00Z"))?;
        let bytes = fs::read(&dest).map_err(|e| AppError::Other(e.to_string()))?;
        return Ok(entry_of(
            &info,
            &file,
            &recipe_share::sha256_hex(&bytes),
            &updated,
        ));
    }
    Ok(entry_of(&info, &file, &sha256, &updated))
}

fn entry_of(info: &recipes::RecipeInfo, file: &str, sha256: &str, updated: &str) -> GalleryEntry {
    let mut tools = info.deterministic_tools.clone();
    tools.extend(info.ai_tools.iter().cloned());
    GalleryEntry {
        id: info.id.clone(),
        name: info.name.clone(),
        icon: info.icon.clone(),
        promise: info.summary.clone(),
        duration: info.duration.clone(),
        stage_count: info.stage_count,
        tools,
        privacy: privacy_summary(&info.privacy),
        author: info.author.clone(),
        version: info.version.clone(),
        sha256: sha256.into(),
        updated: updated.into(),
        file: file.into(),
    }
}

fn recipe_folders(dir: &Path) -> AppResult<Vec<PathBuf>> {
    let mut out = Vec::new();
    let entries = fs::read_dir(dir).map_err(|e| AppError::Other(e.to_string()))?;
    for entry in entries {
        let entry = entry.map_err(|e| AppError::Other(e.to_string()))?;
        let path = entry.path();
        if path.is_dir() && path.join("recipe.json").is_file() {
            out.push(path);
        }
    }
    out.sort();
    if out.is_empty() {
        return Err(AppError::Other(
            "gallery/ has no recipe folders with recipe.json.".into(),
        ));
    }
    Ok(out)
}

fn copy_recipe_folders(from: &Path, to: &Path) -> AppResult<()> {
    for folder in recipe_folders(from)? {
        let name = folder.file_name().unwrap();
        copy_dir(&folder, &to.join(name))?;
    }
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> AppResult<()> {
    fs::create_dir_all(to).map_err(|e| AppError::Other(e.to_string()))?;
    for entry in fs::read_dir(from).map_err(|e| AppError::Other(e.to_string()))? {
        let entry = entry.map_err(|e| AppError::Other(e.to_string()))?;
        let path = entry.path();
        let dest = to.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &dest)?;
        } else {
            fs::copy(&path, &dest).map_err(|e| AppError::Other(e.to_string()))?;
        }
    }
    Ok(())
}

fn write_index(dir: &Path, index: &GalleryIndex) -> AppResult<()> {
    let json = serde_json::to_string_pretty(index).map_err(|e| AppError::Other(e.to_string()))?;
    fs::write(dir.join(INDEX_FILE), format!("{json}\n")).map_err(|e| AppError::Other(e.to_string()))
}

fn read_index_file(path: &Path) -> AppResult<GalleryIndex> {
    let text = fs::read_to_string(path).map_err(|_| {
        AppError::Other("gallery/index.json is missing. Run npm run gallery:build.".into())
    })?;
    serde_json::from_str(&text).map_err(|_| AppError::Other(BAD_INDEX.into()))
}

fn cache_root(data_dir: &Path) -> PathBuf {
    data_dir.join(CACHE_DIR)
}

fn write_cached_index(data_dir: &Path, index: &GalleryIndex) -> AppResult<()> {
    let root = cache_root(data_dir);
    fs::create_dir_all(&root).map_err(|e| AppError::Other(e.to_string()))?;
    let json = serde_json::to_vec_pretty(index).map_err(|e| AppError::Other(e.to_string()))?;
    fs::write(root.join(INDEX_FILE), json).map_err(|e| AppError::Other(e.to_string()))
}

fn read_cached_index(data_dir: &Path) -> AppResult<GalleryIndex> {
    let text = fs::read_to_string(cache_root(data_dir).join(INDEX_FILE))
        .map_err(|_| AppError::Other(OFFLINE_EMPTY.into()))?;
    serde_json::from_str(&text).map_err(|_| AppError::Other(BAD_INDEX.into()))
}

fn cache_file(data_dir: &Path, file: &str, bytes: &[u8]) -> AppResult<()> {
    let root = cache_root(data_dir).join("files");
    fs::create_dir_all(&root).map_err(|e| AppError::Other(e.to_string()))?;
    fs::write(root.join(file), bytes).map_err(|e| AppError::Other(e.to_string()))
}

fn read_cached_file(data_dir: &Path, file: &str) -> AppResult<Vec<u8>> {
    fs::read(cache_root(data_dir).join("files").join(file)).map_err(|_| {
        AppError::Other(
            "This recipe could not be downloaded, and this Mac has no saved copy.".into(),
        )
    })
}

fn today() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

/// Path to the repo `gallery/` folder, for tests and the CLI.
#[cfg(test)]
pub fn repo_gallery_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../gallery")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe_builder::{self, RecipeDocument};

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("outrein-gallery-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn filled() -> RecipeDocument {
        let mut doc = recipe_builder::blank_document();
        doc.name = "Garden notes".into();
        doc.summary = "Keep a quiet log of the garden.".into();
        doc.duration = "A short sitting".into();
        doc.outcome = "A note of what changed and what to do next.".into();
        doc.icon = "notes".into();
        doc.author = "mrlynn".into();
        doc
    }

    fn write_recipe_folder(gallery: &Path, slug: &str) {
        let data = temp_dir();
        let saved = recipe_builder::save_document(&data, &filled()).unwrap();
        let src = data.join("recipes").join(&saved.id);
        copy_dir(&src, &gallery.join(slug)).unwrap();
        let mut value: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(gallery.join(slug).join("recipe.json")).unwrap(),
        )
        .unwrap();
        value["id"] = serde_json::json!(format!("gallery.{slug}"));
        value["author"] = serde_json::json!("mrlynn");
        fs::write(
            gallery.join(slug).join("recipe.json"),
            serde_json::to_string_pretty(&value).unwrap(),
        )
        .unwrap();
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn privacy_summary_uses_sentence_case() {
        let line = privacy_summary(&Privacy {
            local_only: true,
            allow_web: false,
            allow_shell: false,
            exclude_sleep: true,
            exclude_global_memory: true,
        });
        assert_eq!(
            line,
            "Stays on this Mac. No web. No shell. Sleep stays out. Global memory stays out."
        );
    }

    #[test]
    fn build_validates_packs_and_writes_the_index() {
        let dir = temp_dir();
        write_recipe_folder(&dir, "garden-notes");
        let index = build(&dir).unwrap();
        assert_eq!(index.recipes.len(), 1);
        let entry = &index.recipes[0];
        assert_eq!(entry.id, "gallery.garden-notes");
        assert_eq!(entry.author, "mrlynn");
        assert_eq!(entry.file, "garden-notes.outrein-recipe");
        assert_eq!(entry.stage_count, filled().stages.len());
        assert!(dir.join(&entry.file).is_file());
        let bytes = fs::read(dir.join(&entry.file)).unwrap();
        assert_eq!(recipe_share::sha256_hex(&bytes), entry.sha256);
        check(&dir).unwrap();
        let again = build(&dir).unwrap();
        assert_eq!(again.recipes[0].sha256, entry.sha256);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn check_fails_when_the_index_is_stale() {
        let dir = temp_dir();
        write_recipe_folder(&dir, "garden-notes");
        build(&dir).unwrap();
        fs::write(
            dir.join(INDEX_FILE),
            "{\"version\":1,\"updated\":\"2026-12-24\",\"recipes\":[]}",
        )
        .unwrap();
        let err = check(&dir).unwrap_err().to_string();
        assert!(err.contains("stale"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sha256_mismatch_is_rejected() {
        let dir = temp_dir();
        write_recipe_folder(&dir, "garden-notes");
        let index = build(&dir).unwrap();
        let file = &index.recipes[0].file;
        let bytes = fs::read(dir.join(file)).unwrap();
        cache_file(&dir, file, &bytes).unwrap();
        let err = futures_block(download_cached_for_test(&dir, file, "00"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("does not match"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn offline_fetch_uses_the_cached_index() {
        let dir = temp_dir();
        write_recipe_folder(&dir, "garden-notes");
        let index = build(&dir).unwrap();
        remember_index(&dir, &index).unwrap();
        let fetched = futures_block(fetch_index_from(
            &reqwest::Client::new(),
            &dir,
            false,
            "http://127.0.0.1:1/gallery/index.json",
        ))
        .unwrap();
        assert!(fetched.from_cache);
        assert!(fetched.offline);
        assert_eq!(fetched.index.recipes[0].id, "gallery.garden-notes");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn hidden_gallery_does_not_fetch() {
        let dir = temp_dir();
        let err = futures_block(fetch_index(&reqwest::Client::new(), &dir, true))
            .unwrap_err()
            .to_string();
        assert!(err.contains("hidden"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn checked_in_gallery_is_valid_and_current() {
        let dir = repo_gallery_dir();
        if !dir.join(INDEX_FILE).is_file() {
            panic!("gallery/index.json is missing. Run npm run gallery:build.");
        }
        check(&dir).unwrap();
    }

    fn futures_block<T>(fut: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(fut)
    }
}
