//! Share a recipe as one `.outrein-recipe` file: a zip of the recipe folder
//! plus a small manifest. Import reads the file, checks it with the same
//! validator saved recipes use, and writes the folder with the same atomic
//! swap the builder uses. Nothing from the file is run.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::ZipArchive;
use zip::write::SimpleFileOptions;

use crate::error::{AppError, AppResult};
use crate::recipe_builder;
use crate::recipes::{self, RecipeInfo};

/// Current share-file format. A higher number needs a newer Outrein.
pub const FORMAT_VERSION: u32 = 1;
pub const EXTENSION: &str = "outrein-recipe";
const SHARE_MANIFEST: &str = "manifest.json";

/// Compressed archive cap. Recipes are JSON and Markdown, so this is ample.
pub const MAX_ARCHIVE_BYTES: u64 = 2 * 1024 * 1024;
/// Uncompressed total cap, so a small zip cannot fill the disk.
pub const MAX_UNCOMPRESSED_BYTES: u64 = 4 * 1024 * 1024;
pub const MAX_FILES: usize = 64;
const MAX_FILE_BYTES: u64 = 1024 * 1024;

const NEWER: &str = "This file was made by a newer Outrein. Update to open it.";
const NOT_RECIPE: &str = "This file is not an Outrein recipe.";
const ZIP_SLIP: &str = "This file tries to write outside the recipe folder.";
const ABSOLUTE: &str = "This file uses an absolute path, which recipes cannot include.";
const SYMLINK: &str = "This file contains a shortcut, which recipes cannot include.";
const TOO_LARGE: &str = "This recipe file is too large to open.";
const UNEXPECTED: &str = "This file includes something that is not part of a recipe.";
const BUILTIN_KEEP: &str = "Built-in recipes stay as they are. Keep both to add a copy you own.";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShareManifest {
    pub format_version: u32,
    pub recipe_id: String,
    pub name: String,
    pub app_version: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeCollision {
    pub existing_id: String,
    pub existing_name: String,
    pub existing_source: String,
    pub can_replace: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeSharePreview {
    pub recipe: RecipeInfo,
    pub collision: Option<RecipeCollision>,
    pub format_version: u32,
    pub app_version: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CollisionChoice {
    Replace,
    KeepBoth,
}

/// Suggested save name: the recipe name, with characters Finder dislikes removed.
pub fn suggested_filename(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '_' {
            out.push(c);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    let trimmed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let base = if trimmed.is_empty() {
        "Recipe".into()
    } else {
        trimmed
    };
    format!("{base}.{EXTENSION}")
}

/// SHA-256 of `bytes`, as lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Pack a recipe folder into a `.outrein-recipe` file with a stable timestamp,
/// so the same folder always yields the same bytes.
pub fn pack_folder(folder: &Path, dest: &Path, created_at: &str) -> AppResult<ShareManifest> {
    let loaded = recipes::load_folder(folder, "user").map_err(AppError::Other)?;
    if loaded.problem.is_some() {
        return Err(AppError::Other(loaded.problem.unwrap_or_else(|| {
            "This recipe cannot be packed until it passes Validate.".into()
        })));
    }
    let mut files = Vec::new();
    collect_allowed(folder, folder, &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    if !files.iter().any(|(rel, _)| rel == "recipe.json") {
        return Err(AppError::Other(
            "This recipe folder is missing recipe.json.".into(),
        ));
    }
    let manifest = ShareManifest {
        format_version: FORMAT_VERSION,
        recipe_id: loaded.manifest.id.clone(),
        name: loaded.manifest.name.clone(),
        app_version: loaded.manifest.version.clone(),
        created_at: created_at.into(),
    };
    write_archive_with(dest, &manifest, &files, true)?;
    Ok(manifest)
}

/// Write one recipe to `dest` as a `.outrein-recipe` file.
pub fn export_recipe(
    data_dir: &Path,
    workspace: Option<&Path>,
    id: &str,
    dest: &Path,
) -> AppResult<ShareManifest> {
    let loaded = recipes::load(data_dir, workspace, id)?;
    if loaded.problem.is_some() {
        return Err(AppError::Other(
            "This recipe cannot be exported until it passes Validate.".into(),
        ));
    }
    let files = recipe_files(&loaded)?;
    let manifest = ShareManifest {
        format_version: FORMAT_VERSION,
        recipe_id: loaded.manifest.id.clone(),
        name: loaded.manifest.name.clone(),
        app_version: env!("CARGO_PKG_VERSION").into(),
        created_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    };
    write_archive(dest, &manifest, &files)?;
    Ok(manifest)
}

/// Read a share file and describe it. Writes nothing into the recipe library.
pub fn preview_file(data_dir: &Path, path: &Path) -> AppResult<RecipeSharePreview> {
    let extracted = extract_recipe(path, &std::env::temp_dir())?;
    let preview = preview_extracted(data_dir, &extracted);
    let _ = fs::remove_dir_all(&extracted.folder);
    preview
}

/// Install a share file into the user recipe library.
pub fn import_file(
    data_dir: &Path,
    path: &Path,
    choice: Option<CollisionChoice>,
) -> AppResult<RecipeInfo> {
    let recipes_dir = data_dir.join("recipes");
    fs::create_dir_all(&recipes_dir).map_err(|e| AppError::Other(e.to_string()))?;
    recipe_builder::leftover_temps(&recipes_dir);
    leftover_imports(&recipes_dir);
    let extracted = extract_recipe(path, &recipes_dir)?;
    match preview_extracted(data_dir, &extracted) {
        Ok(preview) => install_extracted(data_dir, extracted, &preview, choice),
        Err(err) => {
            let _ = fs::remove_dir_all(&extracted.folder);
            Err(err)
        }
    }
}

/// Write dropped recipe bytes to a temp file and return its path.
pub fn stash_bytes(name: &str, bytes: &[u8]) -> AppResult<PathBuf> {
    if bytes.len() as u64 > MAX_ARCHIVE_BYTES {
        return Err(AppError::Other(TOO_LARGE.into()));
    }
    if !is_share_path(Path::new(name)) {
        return Err(AppError::Other(NOT_RECIPE.into()));
    }
    let dest = std::env::temp_dir().join(format!(
        "outrein-recipe-drop-{}.{}",
        uuid::Uuid::new_v4(),
        EXTENSION
    ));
    fs::write(&dest, bytes).map_err(|e| AppError::Other(e.to_string()))?;
    Ok(dest)
}

fn preview_extracted(data_dir: &Path, extracted: &Extracted) -> AppResult<RecipeSharePreview> {
    let loaded = recipes::load_folder(&extracted.folder, "user")
        .map_err(|err| AppError::Other(plain_load_error(&err)))?;
    if loaded.manifest.id != extracted.share.recipe_id {
        let _ = fs::remove_dir_all(&extracted.folder);
        return Err(AppError::Other(
            "This file's recipe id does not match its contents.".into(),
        ));
    }
    let report = recipes::validate_manifest(&loaded.manifest, &loaded.skills);
    if !report.ok {
        let _ = fs::remove_dir_all(&extracted.folder);
        return Err(AppError::Other(plain_validate(&report)));
    }
    let recipe = recipes::info_of(&loaded);
    let collision = collision_for(data_dir, &recipe.id, &recipe.name);
    Ok(RecipeSharePreview {
        recipe,
        collision,
        format_version: extracted.share.format_version,
        app_version: extracted.share.app_version.clone(),
        created_at: extracted.share.created_at.clone(),
    })
}

fn install_extracted(
    data_dir: &Path,
    extracted: Extracted,
    preview: &RecipeSharePreview,
    choice: Option<CollisionChoice>,
) -> AppResult<RecipeInfo> {
    let recipes_dir = data_dir.join("recipes");
    fs::create_dir_all(&recipes_dir).map_err(|e| AppError::Other(e.to_string()))?;
    recipe_builder::leftover_temps(&recipes_dir);

    let result = (|| {
        let mut id = preview.recipe.id.clone();
        if let Some(collision) = &preview.collision {
            match choice {
                None => {
                    return Err(AppError::Other(
                        "A recipe with this id is already here. Choose Replace or Keep both."
                            .into(),
                    ));
                }
                Some(CollisionChoice::Replace) => {
                    if !collision.can_replace {
                        return Err(AppError::Other(BUILTIN_KEEP.into()));
                    }
                }
                Some(CollisionChoice::KeepBoth) => {
                    id = keep_both_id(data_dir, &preview.recipe.id, &preview.recipe.name);
                    rewrite_id(&extracted.folder, &id)?;
                }
            }
        } else if crate::recipe_builtins::is_builtin_id(&id) {
            return Err(AppError::Other(BUILTIN_KEEP.into()));
        }

        if !safe_recipe_id(&id) {
            return Err(AppError::Other(
                "This recipe's id cannot be used as a folder name.".into(),
            ));
        }

        let dest = recipes_dir.join(&id);
        recipe_builder::swap_into_place(&extracted.folder, &dest)?;
        let loaded = recipes::load_folder(&dest, "user").map_err(AppError::Other)?;
        Ok(recipes::info_of(&loaded))
    })();

    if extracted.folder.exists() {
        let _ = fs::remove_dir_all(&extracted.folder);
    }
    recipe_builder::leftover_temps(&recipes_dir);
    result
}

fn collision_for(data_dir: &Path, id: &str, _name: &str) -> Option<RecipeCollision> {
    if crate::recipe_builtins::is_builtin_id(id) {
        let loaded = recipes::load(data_dir, None, id).ok()?;
        return Some(RecipeCollision {
            existing_id: loaded.manifest.id,
            existing_name: loaded.manifest.name,
            existing_source: "builtin".into(),
            can_replace: false,
        });
    }
    let folder = data_dir.join("recipes").join(id);
    if folder.is_dir() {
        let loaded = recipes::load_folder(&folder, "user").ok();
        let name = loaded
            .as_ref()
            .map(|r| r.manifest.name.clone())
            .unwrap_or_else(|| id.to_string());
        return Some(RecipeCollision {
            existing_id: id.to_string(),
            existing_name: name,
            existing_source: "user".into(),
            can_replace: true,
        });
    }
    None
}

fn keep_both_id(data_dir: &Path, id: &str, name: &str) -> String {
    if crate::recipe_builtins::is_builtin_id(id) || !safe_recipe_id(id) {
        return recipes::fresh_user_id(data_dir, name);
    }
    for n in 2..100 {
        let next = format!("{id}-{n}");
        if safe_recipe_id(&next)
            && !data_dir.join("recipes").join(&next).exists()
            && !crate::recipe_builtins::is_builtin_id(&next)
        {
            return next;
        }
    }
    recipes::fresh_user_id(data_dir, name)
}

fn rewrite_id(folder: &Path, new_id: &str) -> AppResult<()> {
    let path = folder.join("recipe.json");
    let text = fs::read_to_string(&path).map_err(|e| AppError::Other(e.to_string()))?;
    let mut value: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| AppError::Other(e.to_string()))?;
    if let Some(obj) = value.as_object_mut() {
        obj.insert("id".into(), serde_json::json!(new_id));
        obj.insert("starter".into(), serde_json::json!(false));
    }
    fs::write(
        path,
        serde_json::to_string_pretty(&value).map_err(|e| AppError::Other(e.to_string()))?,
    )
    .map_err(|e| AppError::Other(e.to_string()))?;
    Ok(())
}

fn recipe_files(loaded: &recipes::LoadedRecipe) -> AppResult<Vec<(String, Vec<u8>)>> {
    if loaded.source == "builtin" {
        let files = crate::recipe_builtins::files(&loaded.manifest.id).ok_or_else(|| {
            AppError::Other(format!("no built-in recipe named `{}`", loaded.manifest.id))
        })?;
        return Ok(files
            .into_iter()
            .map(|(rel, body)| (rel, body.into_bytes()))
            .collect());
    }
    let folder = loaded
        .folder
        .as_ref()
        .ok_or_else(|| AppError::Other("this recipe has no files to export".into()))?;
    let mut out = Vec::new();
    collect_allowed(folder, folder, &mut out)?;
    if !out.iter().any(|(rel, _)| rel == "recipe.json") {
        return Err(AppError::Other(
            "This recipe folder is missing recipe.json.".into(),
        ));
    }
    Ok(out)
}

fn collect_allowed(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) -> AppResult<()> {
    let entries = fs::read_dir(dir).map_err(|e| AppError::Other(e.to_string()))?;
    for entry in entries {
        let entry = entry.map_err(|e| AppError::Other(e.to_string()))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| AppError::Other(e.to_string()))?;
        if meta.file_type().is_symlink() {
            return Err(AppError::Other(SYMLINK.into()));
        }
        let rel = path
            .strip_prefix(root)
            .map_err(|e| AppError::Other(e.to_string()))?
            .to_string_lossy()
            .replace('\\', "/");
        if meta.is_dir() {
            if allowed_dir(&rel) {
                collect_allowed(root, &path, out)?;
            }
            continue;
        }
        if !allowed_file(&rel) {
            continue;
        }
        let bytes = fs::read(&path).map_err(|e| AppError::Other(e.to_string()))?;
        out.push((rel, bytes));
    }
    Ok(())
}

fn write_archive(
    dest: &Path,
    manifest: &ShareManifest,
    files: &[(String, Vec<u8>)],
) -> AppResult<()> {
    write_archive_with(dest, manifest, files, false)
}

fn write_archive_with(
    dest: &Path,
    manifest: &ShareManifest,
    files: &[(String, Vec<u8>)],
    stable: bool,
) -> AppResult<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| AppError::Other(e.to_string()))?;
    }
    let file = File::create(dest).map_err(|e| AppError::Other(e.to_string()))?;
    let mut zip = zip::ZipWriter::new(file);
    let mut opts =
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    if stable {
        let stamp = zip::DateTime::from_date_and_time(2026, 12, 24, 0, 0, 0)
            .map_err(|e| AppError::Other(e.to_string()))?;
        opts = opts.last_modified_time(stamp);
    }
    let manifest_json =
        serde_json::to_vec_pretty(manifest).map_err(|e| AppError::Other(e.to_string()))?;
    zip.start_file(SHARE_MANIFEST, opts)
        .map_err(|e| AppError::Other(e.to_string()))?;
    zip.write_all(&manifest_json)
        .map_err(|e| AppError::Other(e.to_string()))?;
    for (rel, body) in files {
        zip.start_file(rel, opts)
            .map_err(|e| AppError::Other(e.to_string()))?;
        zip.write_all(body)
            .map_err(|e| AppError::Other(e.to_string()))?;
    }
    zip.finish().map_err(|e| AppError::Other(e.to_string()))?;
    Ok(())
}

struct Extracted {
    share: ShareManifest,
    folder: PathBuf,
}

fn extract_recipe(path: &Path, parent: &Path) -> AppResult<Extracted> {
    let meta = fs::metadata(path)
        .map_err(|_| AppError::Other("This recipe file could not be read.".into()))?;
    if !meta.is_file() {
        return Err(AppError::Other(NOT_RECIPE.into()));
    }
    if meta.len() > MAX_ARCHIVE_BYTES {
        return Err(AppError::Other(TOO_LARGE.into()));
    }
    let file = File::open(path)
        .map_err(|_| AppError::Other("This recipe file could not be read.".into()))?;
    let mut archive = ZipArchive::new(file).map_err(|_| AppError::Other(NOT_RECIPE.into()))?;
    if archive.len() > MAX_FILES {
        return Err(AppError::Other(TOO_LARGE.into()));
    }

    fs::create_dir_all(parent).map_err(|e| AppError::Other(e.to_string()))?;
    let tmp = parent.join(format!(".import-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).map_err(|e| AppError::Other(e.to_string()))?;

    let extracted = extract_into(&mut archive, &tmp);
    match extracted {
        Ok(share) => Ok(Extracted { share, folder: tmp }),
        Err(err) => {
            let _ = fs::remove_dir_all(&tmp);
            Err(err)
        }
    }
}

fn extract_into(archive: &mut ZipArchive<File>, dest: &Path) -> AppResult<ShareManifest> {
    let mut uncompressed = 0u64;
    let mut saw_manifest = false;
    let mut saw_recipe = false;
    let mut share: Option<ShareManifest> = None;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|_| AppError::Other(NOT_RECIPE.into()))?;
        if entry.is_symlink() {
            return Err(AppError::Other(SYMLINK.into()));
        }
        let raw = entry.name().to_string();
        if raw.contains('\0') {
            return Err(AppError::Other(NOT_RECIPE.into()));
        }
        if Path::new(&raw).is_absolute() || raw.starts_with('/') || raw.starts_with('\\') {
            return Err(AppError::Other(ABSOLUTE.into()));
        }
        let enclosed = entry
            .enclosed_name()
            .ok_or_else(|| AppError::Other(ZIP_SLIP.into()))?;
        if !safe_relative(&enclosed) {
            return Err(AppError::Other(ZIP_SLIP.into()));
        }
        let rel = enclosed.to_string_lossy().replace('\\', "/");
        if rel.is_empty() {
            continue;
        }
        if entry.is_dir() || rel.ends_with('/') {
            if !allowed_dir(rel.trim_end_matches('/')) {
                return Err(AppError::Other(UNEXPECTED.into()));
            }
            continue;
        }
        if rel == SHARE_MANIFEST {
            let mut buf = Vec::new();
            entry
                .read_to_end(&mut buf)
                .map_err(|_| AppError::Other(NOT_RECIPE.into()))?;
            uncompressed += buf.len() as u64;
            if uncompressed > MAX_UNCOMPRESSED_BYTES {
                return Err(AppError::Other(TOO_LARGE.into()));
            }
            share = Some(parse_share_manifest(&buf)?);
            saw_manifest = true;
            continue;
        }
        if !allowed_file(&rel) {
            return Err(AppError::Other(UNEXPECTED.into()));
        }
        if entry.size() > MAX_FILE_BYTES {
            return Err(AppError::Other(TOO_LARGE.into()));
        }
        uncompressed += entry.size();
        if uncompressed > MAX_UNCOMPRESSED_BYTES {
            return Err(AppError::Other(TOO_LARGE.into()));
        }
        let out_path = dest.join(&enclosed);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| AppError::Other(e.to_string()))?;
        }
        let mut out = File::create(&out_path).map_err(|e| AppError::Other(e.to_string()))?;
        let mut limited = entry.take(MAX_FILE_BYTES + 1);
        let written = std::io::copy(&mut limited, &mut out)
            .map_err(|_| AppError::Other("This recipe file could not be read.".into()))?;
        if written > MAX_FILE_BYTES {
            return Err(AppError::Other(TOO_LARGE.into()));
        }
        if rel == "recipe.json" {
            saw_recipe = true;
        }
    }

    if !saw_manifest || !saw_recipe {
        return Err(AppError::Other(NOT_RECIPE.into()));
    }
    share.ok_or_else(|| AppError::Other(NOT_RECIPE.into()))
}

fn parse_share_manifest(bytes: &[u8]) -> AppResult<ShareManifest> {
    let share: ShareManifest =
        serde_json::from_slice(bytes).map_err(|_| AppError::Other(NOT_RECIPE.into()))?;
    if share.format_version > FORMAT_VERSION {
        return Err(AppError::Other(NEWER.into()));
    }
    if share.format_version == 0 {
        return Err(AppError::Other(NOT_RECIPE.into()));
    }
    if share.recipe_id.trim().is_empty() || share.name.trim().is_empty() {
        return Err(AppError::Other(NOT_RECIPE.into()));
    }
    Ok(share)
}

fn allowed_file(rel: &str) -> bool {
    if rel == "recipe.json" || rel == "prompts/system.md" {
        return true;
    }
    let parts: Vec<&str> = rel.split('/').collect();
    parts.len() == 3 && parts[0] == "skills" && parts[2] == "SKILL.md" && safe_segment(parts[1])
}

fn allowed_dir(rel: &str) -> bool {
    if rel.is_empty() || rel == "prompts" || rel == "skills" {
        return true;
    }
    let parts: Vec<&str> = rel.split('/').collect();
    parts.len() == 2 && parts[0] == "skills" && safe_segment(parts[1])
}

fn safe_relative(path: &Path) -> bool {
    if path.as_os_str().is_empty() {
        return false;
    }
    path.components().all(|c| matches!(c, Component::Normal(_)))
}

fn safe_segment(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

fn safe_recipe_id(id: &str) -> bool {
    safe_segment(id) && !id.contains('/') && !id.contains('\\')
}

fn plain_load_error(err: &str) -> String {
    if err.contains("executable") {
        "This recipe includes a field that looks like code. Recipes may only hold JSON and Markdown."
            .into()
    } else if err.contains("recipe.json") {
        "This recipe's recipe.json could not be read.".into()
    } else {
        format!("This recipe could not be read. {err}")
    }
}

fn plain_validate(report: &recipes::ValidationReport) -> String {
    let errors: Vec<&str> = report
        .issues
        .iter()
        .filter(|i| i.level == "error")
        .map(|i| {
            if i.plain.trim().is_empty() {
                i.message.as_str()
            } else {
                i.plain.as_str()
            }
        })
        .collect();
    if errors.is_empty() {
        "This recipe cannot run yet.".into()
    } else {
        errors.join(" ")
    }
}

fn leftover_imports(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(".import-") {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// True when `path` looks like a share file by name.
pub fn is_share_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe_builder::{self, RecipeDocument};
    use std::io::Write;

    fn temp_data() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("outrein-share-{}", uuid::Uuid::new_v4()));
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
        doc
    }

    fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let file = File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, body) in entries {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(body).unwrap();
        }
        zip.finish().unwrap();
    }

    fn share_bytes(id: &str, name: &str, version: u32) -> Vec<u8> {
        serde_json::to_vec(&ShareManifest {
            format_version: version,
            recipe_id: id.into(),
            name: name.into(),
            app_version: "0.6.0".into(),
            created_at: "2026-12-24T00:00:00Z".into(),
        })
        .unwrap()
    }

    #[test]
    fn roundtrip_keeps_the_recipe() {
        let dir = temp_data();
        let saved = recipe_builder::save_document(&dir, &filled()).unwrap();
        let archive = dir.join("Garden notes.outrein-recipe");
        let manifest = export_recipe(&dir, None, &saved.id, &archive).unwrap();
        assert_eq!(manifest.recipe_id, saved.id);
        assert_eq!(manifest.format_version, FORMAT_VERSION);
        assert_eq!(
            suggested_filename(&saved.name),
            "Garden notes.outrein-recipe"
        );

        let other = temp_data();
        let preview = preview_file(&other, &archive).unwrap();
        assert_eq!(preview.recipe.name, "Garden notes");
        assert!(preview.collision.is_none());
        let imported = import_file(&other, &archive, None).unwrap();
        assert_eq!(imported.id, saved.id);
        assert_eq!(imported.name, "Garden notes");
        let loaded = recipe_builder::load_document(&other, &imported.id).unwrap();
        assert_eq!(loaded.summary, "Keep a quiet log of the garden.");
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&other);
    }

    #[test]
    fn builtin_recipes_can_be_exported() {
        let dir = temp_data();
        let archive = dir.join("poetry.outrein-recipe");
        export_recipe(&dir, None, "builtin.poetry-assistant", &archive).unwrap();
        let preview = preview_file(&dir, &archive).unwrap();
        assert_eq!(preview.recipe.id, "builtin.poetry-assistant");
        assert!(preview.collision.as_ref().is_some_and(|c| !c.can_replace));
        let err = import_file(&dir, &archive, Some(CollisionChoice::Replace)).unwrap_err();
        assert!(err.to_string().contains("Built-in"));
        let kept = import_file(&dir, &archive, Some(CollisionChoice::KeepBoth)).unwrap();
        assert_ne!(kept.id, "builtin.poetry-assistant");
        assert!(!crate::recipe_builtins::is_builtin_id(&kept.id));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn zip_slip_and_absolute_paths_are_rejected() {
        let dir = temp_data();
        let slip = dir.join("slip.outrein-recipe");
        write_zip(
            &slip,
            &[
                ("manifest.json", &share_bytes("user.x", "X", 1)),
                ("../escape.txt", b"nope"),
                ("recipe.json", b"{}"),
            ],
        );
        let err = preview_file(&dir, &slip).unwrap_err().to_string();
        assert!(err.contains("outside") || err.contains("not an Outrein"));

        let abs = dir.join("abs.outrein-recipe");
        write_zip(
            &abs,
            &[
                ("manifest.json", &share_bytes("user.x", "X", 1)),
                ("/tmp/escape.txt", b"nope"),
                ("recipe.json", b"{}"),
            ],
        );
        let err = preview_file(&dir, &abs).unwrap_err().to_string();
        assert!(
            err.contains("absolute") || err.contains("outside") || err.contains("not an Outrein"),
            "{err}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn symlink_and_unexpected_files_are_rejected() {
        let dir = temp_data();
        let link = dir.join("link.outrein-recipe");
        {
            let file = File::create(&link).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = SimpleFileOptions::default();
            zip.start_file("manifest.json", opts).unwrap();
            zip.write_all(&share_bytes("user.x", "X", 1)).unwrap();
            zip.add_symlink("prompts/system.md", "/etc/passwd", opts)
                .unwrap();
            zip.finish().unwrap();
        }
        let err = preview_file(&dir, &link).unwrap_err().to_string();
        assert!(err.contains("shortcut"), "{err}");

        let extra = dir.join("extra.outrein-recipe");
        write_zip(
            &extra,
            &[
                ("manifest.json", &share_bytes("user.x", "X", 1)),
                ("recipe.json", b"{}"),
                ("readme.txt", b"nope"),
            ],
        );
        let err = preview_file(&dir, &extra).unwrap_err().to_string();
        assert!(err.contains("not part of a recipe"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn collision_replace_and_keep_both() {
        let dir = temp_data();
        let saved = recipe_builder::save_document(&dir, &filled()).unwrap();
        let archive = dir.join("garden.outrein-recipe");
        export_recipe(&dir, None, &saved.id, &archive).unwrap();

        let preview = preview_file(&dir, &archive).unwrap();
        let collision = preview.collision.expect("same id is already here");
        assert!(collision.can_replace);
        assert_eq!(collision.existing_id, saved.id);

        let err = import_file(&dir, &archive, None).unwrap_err();
        assert!(err.to_string().contains("Replace or Keep both"));

        let kept = import_file(&dir, &archive, Some(CollisionChoice::KeepBoth)).unwrap();
        assert_eq!(kept.id, format!("{}-2", saved.id));
        assert!(dir.join("recipes").join(&saved.id).is_dir());
        assert!(dir.join("recipes").join(&kept.id).is_dir());

        let mut next = filled();
        next.id = Some(saved.id.clone());
        next.summary = "A later garden log.".into();
        recipe_builder::save_document(&dir, &next).unwrap();
        let replaced = import_file(&dir, &archive, Some(CollisionChoice::Replace)).unwrap();
        assert_eq!(replaced.id, saved.id);
        let loaded = recipe_builder::load_document(&dir, &saved.id).unwrap();
        assert_eq!(loaded.summary, "Keep a quiet log of the garden.");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn newer_format_asks_to_update() {
        let dir = temp_data();
        let path = dir.join("newer.outrein-recipe");
        write_zip(
            &path,
            &[
                (
                    "manifest.json",
                    &share_bytes("user.x", "X", FORMAT_VERSION + 1),
                ),
                ("recipe.json", b"{}"),
            ],
        );
        let err = preview_file(&dir, &path).unwrap_err().to_string();
        assert_eq!(err, NEWER);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn oversized_archive_is_rejected() {
        let dir = temp_data();
        let path = dir.join("big.outrein-recipe");
        {
            let mut file = File::create(&path).unwrap();
            file.write_all(&vec![0u8; (MAX_ARCHIVE_BYTES as usize) + 8])
                .unwrap();
        }
        let err = preview_file(&dir, &path).unwrap_err().to_string();
        assert_eq!(err, TOO_LARGE);
        let _ = fs::remove_dir_all(&dir);
    }
}
