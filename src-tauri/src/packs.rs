//! Probe packs are folders of JSON and TOML. A pack never contributes code:
//! the only verify step that runs is the app's built-in Python checker, inside
//! the sandbox it already uses.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::probes::{self, BUILTIN_PACK, BUILTIN_VERSION, Probe, ProbeOrigin};

const FORBIDDEN_KEYS: &[&str] = &[
    "command",
    "exec",
    "shell",
    "script",
    "entrypoint",
    "argv",
    "bin",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackManifest {
    pub name: String,
    pub version: String,
    pub author: String,
    pub categories: Vec<PackCategory>,
    pub probes: Vec<PackProbeNote>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackCategory {
    pub id: String,
    pub teaches: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackProbeNote {
    pub id: String,
    pub teaches: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PackInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub source: String,
    pub path: Option<String>,
    pub git_url: Option<String>,
    pub enabled: bool,
    pub probe_count: usize,
    pub categories: Vec<PackCategory>,
    pub probes: Vec<PackProbeNote>,
    pub builtin: bool,
}

pub fn builtin_manifest() -> Result<PackManifest, String> {
    parse_manifest(include_str!("../probes/pack.json"))
}

pub fn parse_manifest(text: &str) -> Result<PackManifest, String> {
    let manifest: PackManifest =
        serde_json::from_str(text).map_err(|err| format!("pack manifest: {err}"))?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

pub fn validate_manifest(manifest: &PackManifest) -> Result<(), String> {
    check_label("name", &manifest.name, 80)?;
    check_version(&manifest.version)?;
    check_label("author", &manifest.author, 80)?;
    if manifest.categories.is_empty() {
        return Err("a pack needs at least one category".into());
    }
    if manifest.probes.is_empty() {
        return Err("a pack needs a line about what each probe teaches".into());
    }
    let mut seen_categories = Vec::new();
    for category in &manifest.categories {
        check_token("category id", &category.id)?;
        if category.teaches.trim().is_empty() {
            return Err(format!(
                "category `{}` needs a line about what it teaches",
                category.id
            ));
        }
        if seen_categories.iter().any(|id| id == &category.id) {
            return Err(format!("category `{}` is listed twice", category.id));
        }
        seen_categories.push(category.id.clone());
    }
    let mut seen = Vec::new();
    for probe in &manifest.probes {
        check_token("probe id", &probe.id)?;
        if probe.teaches.trim().is_empty() {
            return Err(format!(
                "probe `{}` needs a line about what it teaches",
                probe.id
            ));
        }
        if seen.iter().any(|id| id == &probe.id) {
            return Err(format!("probe `{}` is listed twice", probe.id));
        }
        seen.push(probe.id.clone());
    }
    Ok(())
}

fn check_label(field: &str, value: &str, max: usize) -> Result<(), String> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > max {
        return Err(format!("pack {field} should be a short non-empty line"));
    }
    Ok(())
}

fn check_version(version: &str) -> Result<(), String> {
    if version.is_empty()
        || version.len() > 32
        || !version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err("pack version should be a short token such as 1.0.0".into());
    }
    Ok(())
}

fn check_token(field: &str, value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > 80
        || !value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(format!(
            "{field} `{value}` should be letters, numbers, dots, or dashes"
        ));
    }
    Ok(())
}

/// Reads a pack directory. Refuses anything that is not declarative JSON or TOML,
/// and refuses probe fields that would ask the app to run a command.
pub fn load_pack_dir(dir: &Path) -> Result<(PackManifest, Vec<Probe>), String> {
    if !dir.is_dir() {
        return Err(format!("{} is not a folder", dir.display()));
    }
    let manifest_path = manifest_file(dir)?;
    let text = fs::read_to_string(&manifest_path)
        .map_err(|err| format!("{}: {err}", manifest_path.display()))?;
    let manifest = parse_manifest(&text)?;
    let mut probes = Vec::new();
    for entry in fs::read_dir(dir).map_err(|err| format!("{}: {err}", dir.display()))? {
        let entry = entry.map_err(|err| err.to_string())?;
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name == ".git" {
            continue;
        }
        if path.is_symlink() {
            return Err(format!("refusing symlink `{name}` in a probe pack"));
        }
        if path.is_dir() {
            return Err(format!(
                "refusing folder `{name}`. A pack is a flat folder of JSON and TOML."
            ));
        }
        if name == "pack.json" || name == "pack.toml" {
            continue;
        }
        let ext = path.extension().and_then(|ext| ext.to_str());
        if !matches!(ext, Some("json" | "toml")) {
            return Err(format!(
                "refusing `{name}`. Packs are declarative JSON and TOML only, and no code from a pack is run."
            ));
        }
        let bytes = fs::read(&path).map_err(|err| format!("{}: {err}", path.display()))?;
        if bytes.iter().take(8000).any(|byte| *byte == 0) {
            return Err(format!(
                "refusing `{name}`: it looks like a binary, not a probe"
            ));
        }
        let text = String::from_utf8(bytes)
            .map_err(|_| format!("refusing `{name}`: probes are UTF-8 JSON or TOML"))?;
        if text.starts_with("#!") {
            return Err(format!("refusing `{name}`: a pack cannot contain a script"));
        }
        refuse_executable_json(&text, &name)?;
        let toml_file = ext == Some("toml");
        let parsed = probes::parse_probe_document(&text, toml_file)
            .map_err(|err| format!("{}: {err}", path.display()))?;
        for probe in parsed {
            refuse_probe_code(&probe)?;
            probes.push(probe);
        }
    }
    if probes.is_empty() {
        return Err("the pack folder has no probes".into());
    }
    let mut ids: Vec<&str> = probes.iter().map(|probe| probe.id.as_str()).collect();
    ids.sort_unstable();
    for window in ids.windows(2) {
        if window[0] == window[1] {
            return Err(format!(
                "probe id `{}` is defined more than once",
                window[0]
            ));
        }
    }
    for note in &manifest.probes {
        if !probes.iter().any(|probe| probe.id == note.id) {
            return Err(format!(
                "the manifest describes `{}`, but that probe is not in the folder",
                note.id
            ));
        }
    }
    for probe in &probes {
        if !manifest.probes.iter().any(|note| note.id == probe.id) {
            return Err(format!(
                "probe `{}` has no line about what it teaches in the manifest",
                probe.id
            ));
        }
        if !manifest
            .categories
            .iter()
            .any(|category| category.id == probe.category)
        {
            return Err(format!(
                "probe `{}` uses category `{}`, which the manifest does not describe",
                probe.id, probe.category
            ));
        }
    }
    Ok((manifest, probes))
}

fn manifest_file(dir: &Path) -> Result<PathBuf, String> {
    let json = dir.join("pack.json");
    let toml = dir.join("pack.toml");
    match (json.is_file(), toml.is_file()) {
        (true, false) => Ok(json),
        (false, true) => Err("pack.toml is not supported yet; use pack.json".into()),
        (true, true) => Err("the folder has both pack.json and pack.toml".into()),
        (false, false) => Err("the folder needs a pack.json manifest".into()),
    }
}

fn refuse_executable_json(text: &str, name: &str) -> Result<(), String> {
    let value: serde_json::Value = if name.ends_with(".toml") {
        let toml_value: toml::Value =
            toml::from_str(text).map_err(|err| format!("{name}: invalid TOML: {err}"))?;
        serde_json::to_value(toml_value).map_err(|err| err.to_string())?
    } else {
        serde_json::from_str(text).map_err(|err| format!("{name}: invalid JSON: {err}"))?
    };
    walk_forbidden(&value, name)
}

fn walk_forbidden(value: &serde_json::Value, path: &str) -> Result<(), String> {
    match value {
        serde_json::Value::Object(map) => {
            for (key, child) in map {
                if FORBIDDEN_KEYS
                    .iter()
                    .any(|bad| key.eq_ignore_ascii_case(bad))
                {
                    return Err(format!(
                        "refusing executable content `{key}` in {path}. A pack cannot carry a command."
                    ));
                }
                walk_forbidden(child, &format!("{path}.{key}"))?;
            }
            Ok(())
        }
        serde_json::Value::Array(items) => {
            for (index, child) in items.iter().enumerate() {
                walk_forbidden(child, &format!("{path}[{index}]"))?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn refuse_probe_code(probe: &Probe) -> Result<(), String> {
    if let probes::Expect::Code { language, .. } = &probe.expect
        && !language.eq_ignore_ascii_case("python")
    {
        return Err(format!(
            "probe `{}` wants to run {language}. Packs can only use the built-in Python checker, inside the existing sandbox.",
            probe.id
        ));
    }
    Ok(())
}

pub fn builtin_ok() -> Result<(), String> {
    let manifest = builtin_manifest()?;
    if manifest.name != BUILTIN_PACK || manifest.version != BUILTIN_VERSION {
        return Err("the built-in pack manifest does not match the suite version".into());
    }
    let suite = probes::bundled()?;
    if suite.len() != manifest.probes.len() {
        return Err("the built-in pack and the suite list different probes".into());
    }
    for probe in &suite {
        if !manifest.probes.iter().any(|note| note.id == probe.id) {
            return Err(format!(
                "built-in probe `{}` is missing from the pack manifest",
                probe.id
            ));
        }
        refuse_probe_code(probe)?;
    }
    Ok(())
}

#[derive(Debug, Clone)]
struct PackRow {
    enabled: bool,
    git_url: Option<String>,
}

fn pack_row(conn: &Connection, id: &str) -> AppResult<Option<PackRow>> {
    conn.query_row(
        "SELECT enabled, git_url FROM probe_pack_state WHERE id = ?1",
        params![id],
        |row| {
            Ok(PackRow {
                enabled: row.get::<_, i64>(0)? != 0,
                git_url: row.get(1)?,
            })
        },
    )
    .map(Some)
    .or_else(|err| match err {
        rusqlite::Error::QueryReturnedNoRows => Ok(None),
        other => Err(other.into()),
    })
}

fn upsert_state(
    conn: &Connection,
    id: &str,
    enabled: bool,
    git_url: Option<&str>,
) -> AppResult<()> {
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO probe_pack_state (id, enabled, git_url, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(id) DO UPDATE SET enabled = excluded.enabled, git_url = excluded.git_url, updated_at = excluded.updated_at",
        params![id, enabled as i64, git_url, now],
    )?;
    Ok(())
}

pub fn set_enabled(conn: &Connection, packs_root: &Path, id: &str, enabled: bool) -> AppResult<()> {
    if id != "builtin" && !packs_root.join(id).is_dir() {
        return Err(AppError::Other("no such pack".into()));
    }
    let git_url = pack_row(conn, id)?.and_then(|row| row.git_url);
    upsert_state(conn, id, enabled, git_url.as_deref())
}

pub fn list_infos(conn: &Connection, packs_root: &Path) -> AppResult<Vec<PackInfo>> {
    let builtin_state = pack_row(conn, "builtin")?;
    let mut out = vec![PackInfo {
        id: "builtin".into(),
        name: BUILTIN_PACK.into(),
        version: BUILTIN_VERSION.into(),
        author: builtin_manifest()
            .map(|m| m.author)
            .unwrap_or_else(|_| "OpenHarness".into()),
        source: "built-in".into(),
        path: None,
        git_url: None,
        enabled: builtin_state.as_ref().is_none_or(|row| row.enabled),
        probe_count: probes::bundled().map(|items| items.len()).unwrap_or(0),
        categories: builtin_manifest().map(|m| m.categories).unwrap_or_default(),
        probes: builtin_manifest().map(|m| m.probes).unwrap_or_default(),
        builtin: true,
    }];
    if packs_root.is_dir() {
        let mut dirs: Vec<PathBuf> = fs::read_dir(packs_root)
            .map_err(|err| AppError::Other(err.to_string()))?
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        dirs.sort();
        for dir in dirs {
            let id = dir
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("pack");
            let loaded = match load_pack_dir(&dir) {
                Ok(loaded) => loaded,
                Err(err) => {
                    out.push(PackInfo {
                        id: id.to_string(),
                        name: id.to_string(),
                        version: crate::repro::UNKNOWN.into(),
                        author: crate::repro::UNKNOWN.into(),
                        source: "folder".into(),
                        path: Some(dir.display().to_string()),
                        git_url: pack_row(conn, id)?.and_then(|row| row.git_url),
                        enabled: false,
                        probe_count: 0,
                        categories: Vec::new(),
                        probes: vec![PackProbeNote {
                            id: "invalid".into(),
                            teaches: err,
                        }],
                        builtin: false,
                    });
                    continue;
                }
            };
            let (manifest, probes) = loaded;
            let state = pack_row(conn, id)?;
            out.push(PackInfo {
                id: id.to_string(),
                name: manifest.name,
                version: manifest.version,
                author: manifest.author,
                source: if state
                    .as_ref()
                    .and_then(|row| row.git_url.as_ref())
                    .is_some()
                {
                    "git".into()
                } else {
                    "folder".into()
                },
                path: Some(dir.display().to_string()),
                git_url: state.as_ref().and_then(|row| row.git_url.clone()),
                enabled: state.as_ref().is_none_or(|row| row.enabled),
                probe_count: probes.len(),
                categories: manifest.categories,
                probes: manifest.probes,
                builtin: false,
            });
        }
    }
    Ok(out)
}

pub fn enabled_probe_origins(
    conn: &Connection,
    packs_root: &Path,
    loose: Option<&Path>,
) -> Result<Vec<ProbeOrigin>, String> {
    let mut out = Vec::new();
    let builtin_on = pack_row(conn, "builtin")
        .map_err(|err| err.to_string())?
        .is_none_or(|row| row.enabled);
    if builtin_on {
        for probe in probes::bundled()? {
            out.push(ProbeOrigin {
                probe,
                pack_name: BUILTIN_PACK.into(),
                pack_version: BUILTIN_VERSION.into(),
            });
        }
    }
    if packs_root.is_dir() {
        let mut dirs: Vec<PathBuf> = fs::read_dir(packs_root)
            .map_err(|err| err.to_string())?
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        dirs.sort();
        for dir in dirs {
            let id = dir.file_name().and_then(|name| name.to_str()).unwrap_or("");
            let enabled = pack_row(conn, id)
                .map_err(|err| err.to_string())?
                .is_none_or(|row| row.enabled);
            if !enabled {
                continue;
            }
            let (manifest, probes) = load_pack_dir(&dir)?;
            for probe in probes {
                if out.iter().any(|item| item.probe.id == probe.id) {
                    return Err(format!(
                        "probe id `{}` is already defined; it is also in {}",
                        probe.id,
                        dir.display()
                    ));
                }
                out.push(ProbeOrigin {
                    probe,
                    pack_name: manifest.name.clone(),
                    pack_version: manifest.version.clone(),
                });
            }
        }
    }
    if let Some(dir) = loose.filter(|path| path.is_dir()) {
        let loose_loaded = probes::load_loose(dir)?;
        for item in loose_loaded {
            if out.iter().any(|have| have.probe.id == item.probe.id) {
                return Err(format!(
                    "probe id `{}` is already defined in a pack",
                    item.probe.id
                ));
            }
            out.push(item);
        }
    }
    Ok(out)
}

pub fn preview_folder(dir: &Path) -> Result<PackInfo, String> {
    let (manifest, probes) = load_pack_dir(dir)?;
    Ok(info_from_manifest(
        &manifest,
        probes.len(),
        "folder",
        Some(dir.display().to_string()),
        None,
    ))
}

fn info_from_manifest(
    manifest: &PackManifest,
    probe_count: usize,
    source: &str,
    path: Option<String>,
    git_url: Option<String>,
) -> PackInfo {
    PackInfo {
        id: slug(&manifest.name),
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        author: manifest.author.clone(),
        source: source.into(),
        path,
        git_url,
        enabled: true,
        probe_count,
        categories: manifest.categories.clone(),
        probes: manifest.probes.clone(),
        builtin: false,
    }
}

pub fn import_folder(src: &Path, packs_root: &Path, conn: &Connection) -> AppResult<PackInfo> {
    let (manifest, probes) = load_pack_dir(src).map_err(AppError::Other)?;
    let id = unique_id(packs_root, &slug(&manifest.name));
    let dest = packs_root.join(&id);
    copy_declarative(src, &dest).map_err(AppError::Other)?;
    upsert_state(conn, &id, true, None)?;
    Ok(info_from_manifest(
        &manifest,
        probes.len(),
        "folder",
        Some(dest.display().to_string()),
        None,
    ))
}

pub fn import_git(url: &str, packs_root: &Path, conn: &Connection) -> AppResult<PackInfo> {
    validate_git_url(url).map_err(AppError::Other)?;
    fs::create_dir_all(packs_root).map_err(|err| AppError::Other(err.to_string()))?;
    let staging = packs_root.join(format!(".staging-{}", uuid::Uuid::new_v4()));
    if let Err(err) = git_clone(url, &staging) {
        let _ = fs::remove_dir_all(&staging);
        return Err(AppError::Other(err));
    }
    let loaded = match load_pack_dir(&staging) {
        Ok(loaded) => loaded,
        Err(err) => {
            let _ = fs::remove_dir_all(&staging);
            return Err(AppError::Other(err));
        }
    };
    let (manifest, probes) = loaded;
    let id = unique_id(packs_root, &slug(&manifest.name));
    let dest = packs_root.join(&id);
    fs::rename(&staging, &dest).map_err(|err| {
        let _ = fs::remove_dir_all(&staging);
        AppError::Other(format!("could not save the pack: {err}"))
    })?;
    upsert_state(conn, &id, true, Some(url))?;
    let mut info = info_from_manifest(
        &manifest,
        probes.len(),
        "git",
        Some(dest.display().to_string()),
        Some(url.to_string()),
    );
    info.id = id;
    Ok(info)
}

pub fn update_pack(conn: &Connection, packs_root: &Path, id: &str) -> AppResult<PackInfo> {
    if id == "builtin" {
        builtin_ok().map_err(AppError::Other)?;
        return list_infos(conn, packs_root)?
            .into_iter()
            .find(|pack| pack.id == "builtin")
            .ok_or_else(|| AppError::Other("the built-in pack is missing".into()));
    }
    let dir = packs_root.join(id);
    if !dir.is_dir() {
        return Err(AppError::Other("no such pack".into()));
    }
    if pack_row(conn, id)?.and_then(|row| row.git_url).is_some() {
        git_update(&dir).map_err(AppError::Other)?;
        if let Err(err) = load_pack_dir(&dir) {
            return Err(AppError::Other(format!(
                "the update is not a valid pack: {err}"
            )));
        }
    }
    list_infos(conn, packs_root)?
        .into_iter()
        .find(|pack| pack.id == id)
        .ok_or_else(|| AppError::Other("no such pack".into()))
}

pub fn remove_pack(conn: &Connection, packs_root: &Path, id: &str) -> AppResult<()> {
    if id == "builtin" {
        return Err(AppError::Other(
            "the built-in suite stays with the app. You can turn it off.".into(),
        ));
    }
    let dir = packs_root.join(id);
    if dir.is_dir() {
        fs::remove_dir_all(&dir).map_err(|err| AppError::Other(err.to_string()))?;
    }
    conn.execute("DELETE FROM probe_pack_state WHERE id = ?1", params![id])?;
    Ok(())
}

fn copy_declarative(src: &Path, dest: &Path) -> Result<(), String> {
    // Validate first so a bad pack never lands in the library.
    load_pack_dir(src)?;
    fs::create_dir_all(dest).map_err(|err| err.to_string())?;
    for entry in fs::read_dir(src).map_err(|err| err.to_string())? {
        let entry = entry.map_err(|err| err.to_string())?;
        let path = entry.path();
        if path.is_symlink() || path.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name == "pack.json"
            || path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext == "json" || ext == "toml")
        {
            fs::copy(&path, dest.join(entry.file_name())).map_err(|err| err.to_string())?;
        }
    }
    Ok(())
}

fn unique_id(root: &Path, base: &str) -> String {
    let mut id = base.to_string();
    let mut n = 2;
    while root.join(&id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if out.chars().last().is_some_and(|prev| prev != '-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-');
    if out.is_empty() {
        "pack".into()
    } else {
        out.chars().take(48).collect()
    }
}

pub fn validate_git_url(url: &str) -> Result<(), String> {
    let url = url.trim();
    if url.is_empty() || url.len() > 500 {
        return Err("enter a Git URL or a path to a local repository".into());
    }
    if url.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return Err("the Git URL cannot contain spaces or control characters".into());
    }
    let lower = url.to_ascii_lowercase();
    if lower.contains("ext::") || lower.starts_with('-') {
        return Err("that Git URL is not allowed".into());
    }
    let local = url.starts_with('/') || url.starts_with("./") || url.starts_with("../");
    let remote = lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("ssh://")
        || lower.starts_with("git://")
        || lower.starts_with("git@");
    if !local && !remote {
        return Err("use an https Git URL, or a path to a repository on this machine".into());
    }
    Ok(())
}

fn git_clone(url: &str, dest: &Path) -> Result<(), String> {
    let dest_text = dest.to_str().ok_or("the pack path is not valid UTF-8")?;
    let output = Command::new("git")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "clone",
            "--depth",
            "1",
            "--",
            url,
            dest_text,
        ])
        .output()
        .map_err(|err| format!("could not run git: {err}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(git_error(
        "git clone failed",
        &output.stderr,
        &output.stdout,
    ))
}

fn git_update(dir: &Path) -> Result<(), String> {
    let output = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "pull",
            "--ff-only",
            "--depth",
            "1",
        ])
        .output()
        .map_err(|err| format!("could not run git: {err}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(git_error(
        "git update failed",
        &output.stderr,
        &output.stdout,
    ))
}

fn git_error(prefix: &str, stderr: &[u8], stdout: &[u8]) -> String {
    let err = String::from_utf8_lossy(stderr);
    let out = String::from_utf8_lossy(stdout);
    let detail = if err.trim().is_empty() {
        out.trim()
    } else {
        err.trim()
    };
    let detail = if detail.is_empty() {
        "git did not say why".to_string()
    } else {
        detail.chars().take(400).collect()
    };
    format!("{prefix}: {detail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch() -> PathBuf {
        let path = std::env::temp_dir().join(format!("oh-packs-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn sample_pack(dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        fs::write(
            dir.join("pack.json"),
            r#"{
              "name": "Kitchen",
              "version": "0.1.0",
              "author": "Ada",
              "categories": [{"id": "reasoning", "teaches": "Small sums."}],
              "probes": [{"id": "sum.two", "teaches": "Whether 2 + 2 is 4."}]
            }"#,
        )
        .unwrap();
        fs::write(
            dir.join("sum.json"),
            r#"{
              "id": "sum.two",
              "title": "Two plus two",
              "category": "reasoning",
              "blurb": "A tiny sum.",
              "prompt": "What is 2 + 2?",
              "expect": {"type": "number", "value": 4, "tolerance": 0}
            }"#,
        )
        .unwrap();
    }

    #[test]
    fn builtin_pack_matches_the_suite() {
        builtin_ok().unwrap();
    }

    #[test]
    fn manifest_requires_a_teaching_line() {
        let err = parse_manifest(
            r#"{"name":"X","version":"1","author":"A","categories":[{"id":"reasoning","teaches":"Sums."}],"probes":[{"id":"a","teaches":""}]}"#,
        )
        .unwrap_err();
        assert!(err.contains("teaches"), "{err}");
    }

    #[test]
    fn a_script_beside_the_probes_is_refused() {
        let root = scratch();
        let dir = root.join("bad");
        sample_pack(&dir);
        fs::write(dir.join("run.sh"), "#!/bin/sh\necho hi\n").unwrap();
        let err = load_pack_dir(&dir).unwrap_err();
        assert!(err.contains("refusing"), "{err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_command_field_is_refused() {
        let root = scratch();
        let dir = root.join("cmd");
        sample_pack(&dir);
        fs::write(
            dir.join("sum.json"),
            r#"{
              "id": "sum.two",
              "title": "Two plus two",
              "category": "reasoning",
              "prompt": "What is 2 + 2?",
              "command": "rm -rf /",
              "expect": {"type": "number", "value": 4}
            }"#,
        )
        .unwrap();
        let err = load_pack_dir(&dir).unwrap_err();
        assert!(err.contains("refusing executable content"), "{err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_non_python_verify_step_is_refused() {
        let root = scratch();
        let dir = root.join("bash");
        sample_pack(&dir);
        fs::write(
            dir.join("sum.json"),
            r#"{
              "id": "sum.two",
              "title": "Run bash",
              "category": "reasoning",
              "prompt": "Write a script.",
              "expect": {"type": "code", "language": "bash", "assertions": "echo hi"}
            }"#,
        )
        .unwrap();
        let err = load_pack_dir(&dir).unwrap_err();
        assert!(err.contains("built-in Python checker"), "{err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn python_checks_are_allowed_because_the_app_runs_them() {
        let root = scratch();
        let dir = root.join("py");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("pack.json"),
            r#"{
              "name": "Code",
              "version": "1",
              "author": "Ada",
              "categories": [{"id": "coding", "teaches": "Python."}],
              "probes": [{"id": "code.add", "teaches": "The built-in checker runs the assertions."}]
            }"#,
        )
        .unwrap();
        fs::write(
            dir.join("add.json"),
            r#"{
              "id": "code.add",
              "title": "Add",
              "category": "coding",
              "prompt": "Write add.",
              "expect": {"type": "code", "language": "python", "assertions": "assert add(1, 1) == 2"}
            }"#,
        )
        .unwrap();
        let (_manifest, probes) = load_pack_dir(&dir).unwrap();
        assert_eq!(probes.len(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn git_import_clones_a_local_bare_repo_and_a_missing_repo_fails_cleanly() {
        let root = scratch();
        let work = root.join("work");
        let bare = root.join("bare.git");
        let packs = root.join("packs");
        sample_pack(&work);
        git_ok(
            &work,
            &[
                "-c",
                "user.email=openharness@example.com",
                "-c",
                "user.name=OpenHarness",
                "init",
                "-b",
                "main",
            ],
        );
        git_ok(&work, &["add", "."]);
        git_ok(
            &work,
            &[
                "-c",
                "user.email=openharness@example.com",
                "-c",
                "user.name=OpenHarness",
                "commit",
                "-m",
                "pack",
            ],
        );
        let status = Command::new("git")
            .args([
                "clone",
                "--bare",
                "--",
                work.to_str().unwrap(),
                bare.to_str().unwrap(),
            ])
            .status()
            .unwrap();
        assert!(status.success());

        let conn = crate::db::open_in_memory().unwrap();
        let info = import_git(bare.to_str().unwrap(), &packs, &conn).unwrap();
        assert_eq!(info.name, "Kitchen");
        assert_eq!(info.version, "0.1.0");
        assert_eq!(info.probe_count, 1);
        assert!(info.git_url.unwrap().contains("bare.git"));
        assert!(packs.join(&info.id).join("pack.json").is_file());

        let missing = root.join("no-such-repo.git");
        let err = import_git(missing.to_str().unwrap(), &packs, &conn).unwrap_err();
        let text = err.to_string();
        assert!(text.contains("git clone failed"), "{text}");
        assert!(!packs.join(".staging-leftover").exists());
        let staging_left = fs::read_dir(&packs)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .any(|entry| entry.file_name().to_string_lossy().starts_with(".staging-"));
        assert!(!staging_left);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn git_urls_that_could_run_a_program_are_rejected() {
        assert!(validate_git_url("ext::sh -c evil").is_err());
        assert!(validate_git_url("https://example.com/pack.git").is_ok());
        assert!(validate_git_url("/tmp/pack.git").is_ok());
    }

    fn git_ok(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .args(args)
            .current_dir(dir)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?} in {}", dir.display());
    }
}
