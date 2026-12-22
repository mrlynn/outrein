//! Recipes: versioned, declarative multi-stage workflows.
//!
//! A recipe is a folder of JSON and Markdown. It never contributes executable
//! code, matching the pack and plugin trust model. Built-in starters ship in
//! the binary; user and project folders can add more. Runs persist in SQLite
//! and can pause, close the app, and resume at the same stage.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db;
use crate::error::{AppError, AppResult};
use crate::tools;

pub const SCHEMA_VERSION: u32 = 1;
pub const POETRY_ID: &str = "builtin.poetry-assistant";

const FORBIDDEN_KEYS: &[&str] = &[
    "command",
    "exec",
    "shell",
    "script",
    "entrypoint",
    "argv",
    "bin",
    "eval",
];

const BUILTIN_POETRY_JSON: &str = include_str!("../recipes/builtin.poetry-assistant/recipe.json");
const BUILTIN_POETRY_SYSTEM: &str =
    include_str!("../recipes/builtin.poetry-assistant/prompts/system.md");
const BUILTIN_POETRY_SKILL: &str =
    include_str!("../recipes/builtin.poetry-assistant/skills/poetry/SKILL.md");
const BUILTIN_INTENT: &str =
    include_str!("../recipes/builtin.poetry-assistant/skills/intent/SKILL.md");
const BUILTIN_FORM: &str = include_str!("../recipes/builtin.poetry-assistant/skills/form/SKILL.md");
const BUILTIN_MAP: &str =
    include_str!("../recipes/builtin.poetry-assistant/skills/stanza-map/SKILL.md");
const BUILTIN_ARC: &str =
    include_str!("../recipes/builtin.poetry-assistant/skills/arc-shaping/SKILL.md");
const BUILTIN_POLISH: &str =
    include_str!("../recipes/builtin.poetry-assistant/skills/polish/SKILL.md");

/// Built-in tools a recipe may name, besides its own declared tools.
const HARNESS_TOOLS: &[&str] = &["load_skill"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecipeManifest {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub starter: bool,
    pub description: String,
    /// One-line promise for the gallery. Empty falls back to `description`.
    #[serde(default)]
    pub summary: String,
    /// How long a run tends to take, in words. Empty falls back to a quiet default.
    #[serde(default)]
    pub duration: String,
    /// Gallery icon key, such as `poetry`. Empty uses a generic mark.
    #[serde(default)]
    pub icon: String,
    /// What the person will have at the end. Empty falls back to the summary.
    #[serde(default)]
    pub outcome: String,
    pub privacy: Privacy,
    pub profile: ProfileSpec,
    #[serde(default)]
    pub parameters: Vec<Parameter>,
    /// Ways to begin. Empty yields a single Begin starter.
    #[serde(default)]
    pub starters: Vec<Starter>,
    pub tools: ToolsSpec,
    pub stages: Vec<Stage>,
    #[serde(default)]
    pub panel: Option<Panel>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Privacy {
    #[serde(default = "yes")]
    pub local_only: bool,
    #[serde(default)]
    pub allow_web: bool,
    #[serde(default)]
    pub allow_shell: bool,
    #[serde(default = "yes")]
    pub exclude_sleep: bool,
    #[serde(default = "yes")]
    pub exclude_global_memory: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSpec {
    #[serde(default)]
    pub system_prompt_file: String,
    #[serde(default)]
    pub default_temperature: Option<f32>,
    #[serde(default)]
    pub recommended_min_ctx: Option<u32>,
    #[serde(default)]
    pub skills: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Parameter {
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub default: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToolsSpec {
    pub allow: Vec<String>,
    #[serde(default)]
    pub ask: Vec<String>,
    #[serde(default)]
    pub deterministic: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Stage {
    pub id: String,
    pub label: String,
    /// One plain sentence for the overview stepper.
    #[serde(default)]
    pub summary: String,
    /// What this stage needs from the person, shown on the Now card.
    #[serde(default)]
    pub needs: String,
    #[serde(default)]
    pub action: Option<StageAction>,
    #[serde(default)]
    pub chips: Vec<String>,
    #[serde(default)]
    pub skill: Option<String>,
    #[serde(default)]
    pub input_artifacts: Vec<String>,
    pub output_artifact: String,
    #[serde(default)]
    pub approval_gate: bool,
    #[serde(default)]
    pub preview_supported: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StageAction {
    pub label: String,
    #[serde(default)]
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Starter {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub promise: String,
    #[serde(default)]
    pub params: Value,
    #[serde(default)]
    pub fields: Vec<StarterField>,
    /// Opening line of the first chat message. Field answers are added after it.
    #[serde(default)]
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StarterField {
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub placeholder: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Panel {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub component: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub category: String,
    pub starter: bool,
    pub description: String,
    pub summary: String,
    pub duration: String,
    pub icon: String,
    pub outcome: String,
    pub source: String,
    pub stage_count: usize,
    pub stages: Vec<Stage>,
    pub starters: Vec<Starter>,
    pub deterministic_tools: Vec<String>,
    pub ai_tools: Vec<String>,
    pub privacy: Privacy,
    pub estimated_context: u32,
    pub panel: Option<Panel>,
    pub parameters: Vec<Parameter>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ValidationIssue {
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationReport {
    pub ok: bool,
    pub issues: Vec<ValidationIssue>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeRun {
    pub id: String,
    pub recipe_id: String,
    pub conversation_id: String,
    pub title: String,
    pub mode: String,
    pub current_stage: String,
    pub status: String,
    pub params: Value,
    pub exclude_sleep: bool,
    pub exclude_global_memory: bool,
    pub model: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub artifact_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageArtifact {
    pub id: String,
    pub run_id: String,
    pub stage_id: String,
    pub artifact_key: String,
    pub payload: Value,
    pub version: i64,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeRevision {
    pub id: String,
    pub run_id: String,
    pub stage_id: String,
    pub action_type: String,
    pub rationale: String,
    pub diff: Value,
    pub snapshot: Value,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeRunView {
    pub run: RecipeRun,
    pub recipe: RecipeInfo,
    pub stages: Vec<Stage>,
    pub artifacts: Vec<StageArtifact>,
    pub revisions: Vec<RecipeRevision>,
    pub pending_edit: Option<Value>,
}

#[derive(Debug, Clone)]
pub struct LoadedRecipe {
    pub manifest: RecipeManifest,
    pub source: String,
    pub folder: Option<PathBuf>,
    pub system_prompt: String,
    pub skills: Vec<(String, String)>,
}

pub fn parse_manifest(text: &str) -> Result<RecipeManifest, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("recipe.json: {e}"))?;
    forbid_code_keys(&value)?;
    serde_json::from_value(value).map_err(|e| format!("recipe.json: {e}"))
}

fn forbid_code_keys(value: &Value) -> Result<(), String> {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                if FORBIDDEN_KEYS.iter().any(|f| k.eq_ignore_ascii_case(f)) {
                    return Err(format!(
                        "recipe.json may not include `{k}`: recipes never carry executable code"
                    ));
                }
                forbid_code_keys(v)?;
            }
        }
        Value::Array(items) => {
            for v in items {
                forbid_code_keys(v)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn known_tools(manifest: &RecipeManifest) -> HashSet<String> {
    let mut set: HashSet<String> = tools::specs()
        .into_iter()
        .map(|s| s.name.to_string())
        .collect();
    for t in HARNESS_TOOLS {
        set.insert((*t).into());
    }
    for t in crate::poetry::TOOLS {
        set.insert((*t).into());
    }
    for t in &manifest.tools.allow {
        if t.contains("__") {
            set.insert(t.clone());
        }
    }
    set
}

fn overhead_tokens(manifest: &RecipeManifest) -> u32 {
    800 + manifest.tools.allow.len() as u32 * 80
}

pub fn validate_manifest(
    manifest: &RecipeManifest,
    skills: &[(String, String)],
) -> ValidationReport {
    let mut issues = Vec::new();
    let mut push = |level: &str, message: String| {
        issues.push(ValidationIssue {
            level: level.into(),
            message,
        });
    };
    if manifest.schema_version != SCHEMA_VERSION {
        push(
            "error",
            format!(
                "schema_version {} is not supported (need {SCHEMA_VERSION})",
                manifest.schema_version
            ),
        );
    }
    if manifest.id.trim().is_empty() {
        push("error", "id is empty".into());
    }
    if manifest.stages.is_empty() {
        push("error", "a recipe needs at least one stage".into());
    }
    let mut ids = HashSet::new();
    let mut artifacts = HashSet::new();
    for stage in &manifest.stages {
        if !ids.insert(stage.id.clone()) {
            push("error", format!("duplicate stage id `{}`", stage.id));
        }
        if stage.output_artifact.trim().is_empty() {
            push(
                "error",
                format!("stage `{}` has no output artifact", stage.id),
            );
        }
        for need in &stage.input_artifacts {
            if !artifacts.contains(need) {
                push(
                    "error",
                    format!(
                        "stage `{}` needs artifact `{need}` before it is produced",
                        stage.id
                    ),
                );
            }
        }
        artifacts.insert(stage.output_artifact.clone());
        if let Some(skill) = &stage.skill
            && !skills.iter().any(|(n, _)| n == skill)
            && !skill.is_empty()
        {
            push(
                "error",
                format!("stage `{}` names missing skill `{skill}`", stage.id),
            );
        }
    }
    let known = known_tools(manifest);
    for t in &manifest.tools.allow {
        if !known.contains(t) && !t.contains("__") {
            push("error", format!("tool `{t}` is not available"));
        }
    }
    for t in &manifest.tools.ask {
        if !manifest.tools.allow.iter().any(|a| a == t) {
            push(
                "error",
                format!("tools.ask names `{t}` which is not in tools.allow"),
            );
        }
    }
    let mut starter_ids = HashSet::new();
    for starter in &manifest.starters {
        if starter.id.trim().is_empty() {
            push("error", "a starter is missing an id".into());
        } else if !starter_ids.insert(starter.id.clone()) {
            push("error", format!("duplicate starter id `{}`", starter.id));
        }
        if starter.label.trim().is_empty() {
            push("error", format!("starter `{}` needs a label", starter.id));
        }
        for field in &starter.fields {
            if field.key.trim().is_empty() || field.label.trim().is_empty() {
                push(
                    "error",
                    format!(
                        "starter `{}` has a field without a key or label",
                        starter.id
                    ),
                );
            }
        }
    }
    if manifest.privacy.local_only && (manifest.privacy.allow_web || manifest.privacy.allow_shell) {
        push(
            "error",
            "local_only recipes cannot allow web or shell".into(),
        );
    }
    if let Some(ctx) = manifest.profile.recommended_min_ctx
        && let Some(share) = (overhead_tokens(manifest) * 100).checked_div(ctx)
        && share > 15
    {
        push(
            "warning",
            "this recipe's tools may use more than 15% of a small context window".into(),
        );
    }
    if manifest.tools.allow.len() > 40 {
        push(
            "warning",
            "more than 40 tools: small models struggle with a long list".into(),
        );
    }
    let ok = !issues.iter().any(|i| i.level == "error");
    ValidationReport { ok, issues }
}

fn builtin_poetry() -> LoadedRecipe {
    let manifest = parse_manifest(BUILTIN_POETRY_JSON).expect("built-in poetry recipe parses");
    LoadedRecipe {
        manifest,
        source: "builtin".into(),
        folder: None,
        system_prompt: BUILTIN_POETRY_SYSTEM.to_string(),
        skills: vec![
            ("poetry".into(), BUILTIN_POETRY_SKILL.into()),
            ("intent".into(), BUILTIN_INTENT.into()),
            ("form".into(), BUILTIN_FORM.into()),
            ("stanza-map".into(), BUILTIN_MAP.into()),
            ("arc-shaping".into(), BUILTIN_ARC.into()),
            ("polish".into(), BUILTIN_POLISH.into()),
        ],
    }
}

fn load_folder(dir: &Path, source: &str) -> Result<LoadedRecipe, String> {
    let text = fs::read_to_string(dir.join("recipe.json")).map_err(|e| e.to_string())?;
    let manifest = parse_manifest(&text)?;
    let prompt_path = if manifest.profile.system_prompt_file.is_empty() {
        dir.join("prompts/system.md")
    } else {
        dir.join(manifest.profile.system_prompt_file.trim_start_matches("./"))
    };
    let system_prompt = fs::read_to_string(prompt_path).unwrap_or_default();
    let mut skills = Vec::new();
    let skills_dir = dir.join("skills");
    if skills_dir.is_dir()
        && let Ok(entries) = fs::read_dir(&skills_dir)
    {
        for entry in entries.flatten() {
            let skill_md = entry.path().join("SKILL.md");
            if skill_md.is_file() {
                let name = entry.file_name().to_string_lossy().to_string();
                let body = fs::read_to_string(skill_md).unwrap_or_default();
                skills.push((name, body));
            }
        }
    }
    Ok(LoadedRecipe {
        manifest,
        source: source.into(),
        folder: Some(dir.to_path_buf()),
        system_prompt,
        skills,
    })
}

fn scan_dir(root: &Path, source: &str) -> Vec<LoadedRecipe> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir()
            && path.join("recipe.json").is_file()
            && let Ok(loaded) = load_folder(&path, source)
        {
            out.push(loaded);
        }
    }
    out
}

/// Built-in, then user library, then project. Later sources replace the same id.
pub fn discover(data_dir: &Path, workspace: Option<&Path>) -> Vec<LoadedRecipe> {
    let mut by_id = Vec::new();
    let mut push = |loaded: LoadedRecipe| {
        if let Some(i) = by_id
            .iter()
            .position(|r: &LoadedRecipe| r.manifest.id == loaded.manifest.id)
        {
            by_id[i] = loaded;
        } else {
            by_id.push(loaded);
        }
    };
    push(builtin_poetry());
    for r in scan_dir(&data_dir.join("recipes"), "user") {
        push(r);
    }
    if let Some(ws) = workspace {
        for r in scan_dir(&ws.join(".outrein/recipes"), "project") {
            push(r);
        }
    }
    by_id
}

pub fn load(data_dir: &Path, workspace: Option<&Path>, id: &str) -> AppResult<LoadedRecipe> {
    discover(data_dir, workspace)
        .into_iter()
        .find(|r| r.manifest.id == id)
        .ok_or_else(|| AppError::Other(format!("no recipe named `{id}`")))
}

fn plain_stage_label(label: &str) -> String {
    let trimmed = label.trim();
    if let Some((_, rest)) = trimmed.split_once('·') {
        let rest = rest.trim();
        if !rest.is_empty() {
            return rest.to_string();
        }
    }
    trimmed
        .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ' ')
        .trim()
        .to_string()
}

fn default_stage_summary(stage: &Stage) -> String {
    format!("Work through {}.", plain_stage_label(&stage.label))
}

fn default_stage_needs(stage: &Stage) -> String {
    if stage.approval_gate {
        "Review what this stage proposes, then approve it when it feels right.".into()
    } else {
        "Say what you have in mind. One short reply is enough.".into()
    }
}

fn with_stage_defaults(stage: &Stage) -> Stage {
    let mut next = stage.clone();
    if next.summary.trim().is_empty() {
        next.summary = default_stage_summary(stage);
    }
    if next.needs.trim().is_empty() {
        next.needs = default_stage_needs(stage);
    }
    next.label = plain_stage_label(&stage.label);
    next
}

fn default_starters() -> Vec<Starter> {
    vec![Starter {
        id: "begin".into(),
        label: "Begin".into(),
        promise: "Start this recipe.".into(),
        params: json!({}),
        fields: vec![],
        message: "Let's begin.".into(),
    }]
}

fn info_of(loaded: &LoadedRecipe) -> RecipeInfo {
    let m = &loaded.manifest;
    let deterministic = m.tools.deterministic.clone();
    let ai_tools: Vec<String> = m
        .tools
        .allow
        .iter()
        .filter(|t| !deterministic.iter().any(|d| d == *t))
        .cloned()
        .collect();
    let summary = if m.summary.trim().is_empty() {
        m.description.clone()
    } else {
        m.summary.clone()
    };
    let duration = if m.duration.trim().is_empty() {
        "A sitting or two".into()
    } else {
        m.duration.clone()
    };
    let outcome = if m.outcome.trim().is_empty() {
        summary.clone()
    } else {
        m.outcome.clone()
    };
    let icon = if m.icon.trim().is_empty() {
        "recipe".into()
    } else {
        m.icon.clone()
    };
    let starters = if m.starters.is_empty() {
        default_starters()
    } else {
        m.starters.clone()
    };
    let stages: Vec<Stage> = m.stages.iter().map(with_stage_defaults).collect();
    RecipeInfo {
        id: m.id.clone(),
        name: m.name.clone(),
        version: m.version.clone(),
        author: m.author.clone(),
        category: m.category.clone(),
        starter: m.starter,
        description: m.description.clone(),
        summary,
        duration,
        icon,
        outcome,
        source: loaded.source.clone(),
        stage_count: stages.len(),
        stages,
        starters,
        deterministic_tools: deterministic,
        ai_tools,
        privacy: m.privacy.clone(),
        estimated_context: m.profile.recommended_min_ctx.unwrap_or(8192),
        panel: m.panel.clone(),
        parameters: m.parameters.clone(),
    }
}

pub fn list_info(data_dir: &Path, workspace: Option<&Path>) -> Vec<RecipeInfo> {
    discover(data_dir, workspace).iter().map(info_of).collect()
}

pub fn validate_id(
    data_dir: &Path,
    workspace: Option<&Path>,
    id: &str,
) -> AppResult<ValidationReport> {
    let loaded = load(data_dir, workspace, id)?;
    Ok(validate_manifest(&loaded.manifest, &loaded.skills))
}

pub fn install_builtins(conn: &Connection) -> AppResult<()> {
    let loaded = builtin_poetry();
    let report = validate_manifest(&loaded.manifest, &loaded.skills);
    if !report.ok {
        return Err(AppError::Other(format!(
            "built-in recipe failed validation: {}",
            report
                .issues
                .iter()
                .map(|i| i.message.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        )));
    }
    upsert_recipe(conn, &loaded)
}

fn upsert_recipe(conn: &Connection, loaded: &LoadedRecipe) -> AppResult<()> {
    let now = db::now();
    let json =
        serde_json::to_string(&loaded.manifest).map_err(|e| AppError::Other(e.to_string()))?;
    let folder = loaded
        .folder
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| format!("builtin:{}", loaded.manifest.id));
    conn.execute(
        "INSERT INTO recipes (id, version, source, folder_path, manifest_json, enabled, installed_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?6)
         ON CONFLICT(id) DO UPDATE SET version = excluded.version, source = excluded.source,
           folder_path = excluded.folder_path, manifest_json = excluded.manifest_json, updated_at = excluded.updated_at",
        params![
            loaded.manifest.id,
            loaded.manifest.version,
            loaded.source,
            folder,
            json,
            now
        ],
    )?;
    Ok(())
}

fn default_params(manifest: &RecipeManifest, given: &Value) -> Value {
    let mut map = serde_json::Map::new();
    for p in &manifest.parameters {
        let v = given
            .get(&p.key)
            .cloned()
            .or_else(|| p.default.clone().map(Value::String))
            .unwrap_or(Value::Null);
        map.insert(p.key.clone(), v);
    }
    if let Some(obj) = given.as_object() {
        for (k, v) in obj {
            map.entry(k.clone()).or_insert(v.clone());
        }
    }
    Value::Object(map)
}

fn tighten_privacy(base: &Privacy, asked: Option<&Privacy>) -> Privacy {
    let Some(asked) = asked else {
        return base.clone();
    };
    Privacy {
        local_only: base.local_only || asked.local_only,
        allow_web: base.allow_web && asked.allow_web,
        allow_shell: base.allow_shell && asked.allow_shell,
        exclude_sleep: base.exclude_sleep || asked.exclude_sleep,
        exclude_global_memory: base.exclude_global_memory || asked.exclude_global_memory,
    }
}

/// Starts a preview or full run and opens a chat for it.
pub fn start_run(
    conn: &Connection,
    data_dir: &Path,
    recipe_id: &str,
    mode: &str,
    params: Value,
    model: Option<String>,
    privacy: Option<Privacy>,
) -> AppResult<RecipeRunView> {
    install_builtins(conn)?;
    let loaded = load(data_dir, None, recipe_id)?;
    let report = validate_manifest(&loaded.manifest, &loaded.skills);
    if !report.ok {
        return Err(AppError::Other(
            report
                .issues
                .iter()
                .filter(|i| i.level == "error")
                .map(|i| i.message.clone())
                .collect::<Vec<_>>()
                .join(" "),
        ));
    }
    upsert_recipe(conn, &loaded)?;
    let privacy = tighten_privacy(&loaded.manifest.privacy, privacy.as_ref());
    let mode = if mode == "preview" { "preview" } else { "full" };
    let conv = db::create_conversation(conn, model.clone(), None)?;
    let title = if mode == "preview" {
        format!("{} preview", loaded.manifest.name)
    } else {
        loaded.manifest.name.clone()
    };
    db::rename_conversation(conn, &conv.id, &title)?;
    if privacy.exclude_sleep {
        let _ = crate::night::set_chat_excluded(conn, &conv.id, true);
    }
    let first = loaded
        .manifest
        .stages
        .first()
        .map(|s| s.id.clone())
        .unwrap_or_else(|| "start".into());
    let now = db::now();
    let run_id = uuid::Uuid::new_v4().to_string();
    let params = default_params(&loaded.manifest, &params);
    conn.execute(
        "INSERT INTO recipe_runs (id, recipe_id, conversation_id, title, mode, current_stage, status, params_json, exclude_sleep, exclude_global_memory, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'in_progress', ?7, ?8, ?9, ?10, ?10)",
        params![
            run_id,
            loaded.manifest.id,
            conv.id,
            title,
            mode,
            first,
            params.to_string(),
            privacy.exclude_sleep as i64,
            privacy.exclude_global_memory as i64,
            now
        ],
    )?;
    if mode == "preview" && loaded.manifest.id == POETRY_ID {
        crate::poetry::seed_preview(conn, &run_id)?;
    }
    run_view(conn, data_dir, &run_id)
}

pub fn run_for_conversation(
    conn: &Connection,
    conversation_id: &str,
) -> AppResult<Option<RecipeRun>> {
    conn.query_row(
        "SELECT r.id, r.recipe_id, r.conversation_id, r.title, r.mode, r.current_stage, r.status, r.params_json, r.exclude_sleep, r.exclude_global_memory, c.model, r.created_at, r.updated_at,
                (SELECT COUNT(*) FROM recipe_stage_artifacts a WHERE a.run_id = r.id)
         FROM recipe_runs r JOIN conversations c ON c.id = r.conversation_id
         WHERE r.conversation_id = ?1",
        params![conversation_id],
        run_row,
    )
    .optional()
    .map_err(Into::into)
}

pub fn get_run(conn: &Connection, id: &str) -> AppResult<RecipeRun> {
    conn.query_row(
        "SELECT r.id, r.recipe_id, r.conversation_id, r.title, r.mode, r.current_stage, r.status, r.params_json, r.exclude_sleep, r.exclude_global_memory, c.model, r.created_at, r.updated_at,
                (SELECT COUNT(*) FROM recipe_stage_artifacts a WHERE a.run_id = r.id)
         FROM recipe_runs r JOIN conversations c ON c.id = r.conversation_id
         WHERE r.id = ?1",
        params![id],
        run_row,
    )
    .map_err(|e| AppError::Other(format!("recipe run: {e}")))
}

fn run_row(r: &rusqlite::Row) -> rusqlite::Result<RecipeRun> {
    let params: String = r.get(7)?;
    let sleep: i64 = r.get(8)?;
    let memory: i64 = r.get(9)?;
    Ok(RecipeRun {
        id: r.get(0)?,
        recipe_id: r.get(1)?,
        conversation_id: r.get(2)?,
        title: r.get(3)?,
        mode: r.get(4)?,
        current_stage: r.get(5)?,
        status: r.get(6)?,
        params: serde_json::from_str(&params).unwrap_or(json!({})),
        exclude_sleep: sleep != 0,
        exclude_global_memory: memory != 0,
        model: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
        artifact_count: r.get(13)?,
    })
}

pub fn list_runs(conn: &Connection, recipe_id: Option<&str>) -> AppResult<Vec<RecipeRun>> {
    let sql = if recipe_id.is_some() {
        "SELECT r.id, r.recipe_id, r.conversation_id, r.title, r.mode, r.current_stage, r.status, r.params_json, r.exclude_sleep, r.exclude_global_memory, c.model, r.created_at, r.updated_at,
                (SELECT COUNT(*) FROM recipe_stage_artifacts a WHERE a.run_id = r.id)
         FROM recipe_runs r JOIN conversations c ON c.id = r.conversation_id
         WHERE r.recipe_id = ?1
         ORDER BY r.updated_at DESC"
    } else {
        "SELECT r.id, r.recipe_id, r.conversation_id, r.title, r.mode, r.current_stage, r.status, r.params_json, r.exclude_sleep, r.exclude_global_memory, c.model, r.created_at, r.updated_at,
                (SELECT COUNT(*) FROM recipe_stage_artifacts a WHERE a.run_id = r.id)
         FROM recipe_runs r JOIN conversations c ON c.id = r.conversation_id
         ORDER BY r.updated_at DESC"
    };
    let mut stmt = conn.prepare(sql)?;
    let rows = if let Some(id) = recipe_id {
        stmt.query_map(params![id], run_row)?
            .collect::<Result<Vec<_>, _>>()?
    } else {
        stmt.query_map([], run_row)?
            .collect::<Result<Vec<_>, _>>()?
    };
    Ok(rows)
}

pub fn artifacts(conn: &Connection, run_id: &str) -> AppResult<Vec<StageArtifact>> {
    let mut stmt = conn.prepare(
        "SELECT id, run_id, stage_id, artifact_key, payload_json, version, updated_at
         FROM recipe_stage_artifacts WHERE run_id = ?1 ORDER BY updated_at",
    )?;
    let rows = stmt.query_map(params![run_id], |r| {
        let payload: String = r.get(4)?;
        Ok(StageArtifact {
            id: r.get(0)?,
            run_id: r.get(1)?,
            stage_id: r.get(2)?,
            artifact_key: r.get(3)?,
            payload: serde_json::from_str(&payload).unwrap_or(Value::Null),
            version: r.get(5)?,
            updated_at: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn artifact(conn: &Connection, run_id: &str, key: &str) -> AppResult<Option<Value>> {
    let payload: Option<String> = conn
        .query_row(
            "SELECT payload_json FROM recipe_stage_artifacts WHERE run_id = ?1 AND artifact_key = ?2",
            params![run_id, key],
            |r| r.get(0),
        )
        .optional()?;
    Ok(payload.and_then(|p| serde_json::from_str(&p).ok()))
}

pub fn save_artifact(
    conn: &Connection,
    run_id: &str,
    stage_id: &str,
    key: &str,
    payload: &Value,
) -> AppResult<StageArtifact> {
    let now = db::now();
    let existing: Option<(String, i64)> = conn
        .query_row(
            "SELECT id, version FROM recipe_stage_artifacts WHERE run_id = ?1 AND stage_id = ?2 AND artifact_key = ?3",
            params![run_id, stage_id, key],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let json = payload.to_string();
    if let Some((id, version)) = existing {
        conn.execute(
            "UPDATE recipe_stage_artifacts SET payload_json = ?2, version = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, json, version + 1, now],
        )?;
    } else {
        conn.execute(
            "INSERT INTO recipe_stage_artifacts (id, run_id, stage_id, artifact_key, payload_json, version, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6)",
            params![
                uuid::Uuid::new_v4().to_string(),
                run_id,
                stage_id,
                key,
                json,
                now
            ],
        )?;
    }
    touch_run(conn, run_id)?;
    artifacts(conn, run_id)?
        .into_iter()
        .find(|a| a.artifact_key == key && a.stage_id == stage_id)
        .ok_or_else(|| AppError::Other("artifact missing after save".into()))
}

pub fn revisions(conn: &Connection, run_id: &str) -> AppResult<Vec<RecipeRevision>> {
    let mut stmt = conn.prepare(
        "SELECT id, run_id, stage_id, action_type, rationale, diff_json, snapshot_json, created_at
         FROM recipe_revisions WHERE run_id = ?1 ORDER BY created_at",
    )?;
    let rows = stmt.query_map(params![run_id], |r| {
        let diff: String = r.get(5)?;
        let snapshot: String = r.get(6)?;
        Ok(RecipeRevision {
            id: r.get(0)?,
            run_id: r.get(1)?,
            stage_id: r.get(2)?,
            action_type: r.get(3)?,
            rationale: r.get(4)?,
            diff: serde_json::from_str(&diff).unwrap_or(Value::Null),
            snapshot: serde_json::from_str(&snapshot).unwrap_or(Value::Null),
            created_at: r.get(7)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn save_revision(
    conn: &Connection,
    run_id: &str,
    stage_id: &str,
    action_type: &str,
    rationale: &str,
    diff: &Value,
    snapshot: &Value,
) -> AppResult<RecipeRevision> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = db::now();
    conn.execute(
        "INSERT INTO recipe_revisions (id, run_id, stage_id, action_type, rationale, diff_json, snapshot_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            id,
            run_id,
            stage_id,
            action_type,
            rationale,
            diff.to_string(),
            snapshot.to_string(),
            now
        ],
    )?;
    revisions(conn, run_id)?
        .into_iter()
        .find(|r| r.id == id)
        .ok_or_else(|| AppError::Other("revision missing after save".into()))
}

fn touch_run(conn: &Connection, run_id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE recipe_runs SET updated_at = ?2 WHERE id = ?1",
        params![run_id, db::now()],
    )?;
    Ok(())
}

pub fn set_status(conn: &Connection, run_id: &str, status: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE recipe_runs SET status = ?2, updated_at = ?3 WHERE id = ?1",
        params![run_id, status, db::now()],
    )?;
    Ok(())
}

pub fn set_stage(conn: &Connection, run_id: &str, stage: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE recipe_runs SET current_stage = ?2, updated_at = ?3 WHERE id = ?1",
        params![run_id, stage, db::now()],
    )?;
    Ok(())
}

/// Advance when the current stage's output artifact exists and no approval is waiting.
pub fn try_advance(conn: &Connection, data_dir: &Path, run_id: &str) -> AppResult<RecipeRun> {
    let run = get_run(conn, run_id)?;
    if run.status == "waiting_approval" || run.status == "paused" || run.status == "completed" {
        return Ok(run);
    }
    let loaded = load(data_dir, None, &run.recipe_id)?;
    let Some(idx) = loaded
        .manifest
        .stages
        .iter()
        .position(|s| s.id == run.current_stage)
    else {
        return Ok(run);
    };
    let stage = &loaded.manifest.stages[idx];
    if artifact(conn, run_id, &stage.output_artifact)?.is_none() {
        return Ok(run);
    }
    if stage.approval_gate {
        set_status(conn, run_id, "waiting_approval")?;
        return get_run(conn, run_id);
    }
    if idx + 1 < loaded.manifest.stages.len() {
        set_stage(conn, run_id, &loaded.manifest.stages[idx + 1].id)?;
        set_status(conn, run_id, "in_progress")?;
    } else {
        set_status(conn, run_id, "completed")?;
    }
    get_run(conn, run_id)
}

pub fn approve_stage(conn: &Connection, data_dir: &Path, run_id: &str) -> AppResult<RecipeRun> {
    let run = get_run(conn, run_id)?;
    let loaded = load(data_dir, None, &run.recipe_id)?;
    let Some(idx) = loaded
        .manifest
        .stages
        .iter()
        .position(|s| s.id == run.current_stage)
    else {
        return Ok(run);
    };
    if idx + 1 < loaded.manifest.stages.len() {
        set_stage(conn, run_id, &loaded.manifest.stages[idx + 1].id)?;
        set_status(conn, run_id, "in_progress")?;
    } else {
        set_status(conn, run_id, "completed")?;
    }
    get_run(conn, run_id)
}

pub fn pause_run(conn: &Connection, run_id: &str) -> AppResult<RecipeRun> {
    set_status(conn, run_id, "paused")?;
    get_run(conn, run_id)
}

pub fn resume_run(conn: &Connection, run_id: &str) -> AppResult<RecipeRun> {
    let run = get_run(conn, run_id)?;
    if run.status == "paused" {
        set_status(conn, run_id, "in_progress")?;
    }
    get_run(conn, run_id)
}

pub fn delete_run(conn: &Connection, run_id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM recipe_runs WHERE id = ?1", params![run_id])?;
    Ok(())
}

pub fn run_view(conn: &Connection, data_dir: &Path, run_id: &str) -> AppResult<RecipeRunView> {
    let run = get_run(conn, run_id)?;
    let loaded = load(data_dir, None, &run.recipe_id)?;
    let pending = artifact(conn, run_id, "PendingEdit")?;
    let recipe = info_of(&loaded);
    Ok(RecipeRunView {
        stages: recipe.stages.clone(),
        recipe,
        artifacts: artifacts(conn, run_id)?,
        revisions: revisions(conn, run_id)?,
        pending_edit: pending,
        run,
    })
}

/// Renames a run and the chat that holds it. Existing runs keep their ids.
pub fn rename_run(conn: &Connection, run_id: &str, title: &str) -> AppResult<RecipeRun> {
    let title = title.trim();
    if title.is_empty() {
        return Err(AppError::Other("a run needs a title".into()));
    }
    let run = get_run(conn, run_id)?;
    let now = db::now();
    conn.execute(
        "UPDATE recipe_runs SET title = ?2, updated_at = ?3 WHERE id = ?1",
        params![run_id, title, now],
    )?;
    db::rename_conversation(conn, &run.conversation_id, title)?;
    get_run(conn, run_id)
}

pub fn excludes_sleep(conn: &Connection, conversation_id: &str) -> bool {
    run_for_conversation(conn, conversation_id)
        .ok()
        .flatten()
        .is_some_and(|r| r.exclude_sleep)
}

pub fn excludes_memory(conn: &Connection, conversation_id: &str) -> bool {
    run_for_conversation(conn, conversation_id)
        .ok()
        .flatten()
        .is_some_and(|r| r.exclude_global_memory)
}

/// Prompt note and tool filter for a recipe chat.
pub fn bind_prompt(
    conn: &Connection,
    data_dir: &Path,
    conversation_id: &str,
) -> AppResult<Option<String>> {
    let Some(run) = run_for_conversation(conn, conversation_id)? else {
        return Ok(None);
    };
    let loaded = load(data_dir, None, &run.recipe_id)?;
    let stage = loaded
        .manifest
        .stages
        .iter()
        .find(|s| s.id == run.current_stage);
    let mut note = loaded.system_prompt.clone();
    note.push_str("\n\n# This recipe run\n\n");
    note.push_str(&format!(
        "Recipe: {}. Stage: {}. Mode: {}.\n",
        loaded.manifest.name, run.current_stage, run.mode
    ));
    note.push_str("Never count syllables yourself. Call analyze_meter for every meter, stress or rhyme question.\n");
    note.push_str("If the person types approve while edits are waiting, tell them to use the cards. Do not apply edits from chat.\n");
    if let Some(stage) = stage
        && !stage.needs.trim().is_empty()
    {
        note.push_str(&format!("This stage needs: {}\n", stage.needs));
    }
    if let Some(stage) = stage {
        if let Some(skill) = &stage.skill
            && let Some((_, body)) = loaded.skills.iter().find(|(n, _)| n == skill)
        {
            note.push_str("\n# Stage skill\n\n");
            note.push_str(body);
        }
        note.push_str(&format!(
            "\n\nSave this stage's result as `{}` with the recipe tools.\n",
            stage.output_artifact
        ));
    }
    let arts = artifacts(conn, &run.id)?;
    if !arts.is_empty() {
        note.push_str("\n# Saved artifacts\n\n");
        for a in arts {
            let compact = serde_json::to_string(&a.payload).unwrap_or_default();
            let clipped: String = compact.chars().take(2_400).collect();
            note.push_str(&format!("## {}\n{}\n\n", a.artifact_key, clipped));
        }
    }
    Ok(Some(note))
}

pub fn allowed_tools(
    conn: &Connection,
    data_dir: &Path,
    conversation_id: &str,
) -> AppResult<Option<Vec<String>>> {
    let Some(run) = run_for_conversation(conn, conversation_id)? else {
        return Ok(None);
    };
    let loaded = load(data_dir, None, &run.recipe_id)?;
    let mut allow = loaded.manifest.tools.allow.clone();
    if !allow.iter().any(|t| t == "load_skill") {
        allow.push("load_skill".into());
    }
    Ok(Some(allow))
}

pub fn tool_asks(conn: &Connection, data_dir: &Path, conversation_id: &str, tool: &str) -> bool {
    let Ok(Some(run)) = run_for_conversation(conn, conversation_id) else {
        return false;
    };
    load(data_dir, None, &run.recipe_id)
        .ok()
        .is_some_and(|r| r.manifest.tools.ask.iter().any(|t| t == tool))
}

pub fn recipe_tool_defs() -> Vec<Value> {
    crate::poetry::tool_defs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn conn() -> Connection {
        db::open_in_memory().unwrap()
    }

    #[test]
    fn builtin_poetry_manifest_parses_and_validates() {
        let loaded = builtin_poetry();
        assert_eq!(loaded.manifest.id, POETRY_ID);
        assert_eq!(loaded.manifest.stages.len(), 5);
        let report = validate_manifest(&loaded.manifest, &loaded.skills);
        assert!(report.ok, "{:?}", report.issues);
    }

    #[test]
    fn rejects_executable_keys() {
        let err = parse_manifest(r#"{"schemaVersion":1,"id":"x","name":"n","version":"1","author":"a","description":"d","privacy":{},"profile":{},"tools":{"allow":[]},"stages":[],"command":"rm"}"#).unwrap_err();
        assert!(err.contains("executable"));
    }

    #[test]
    fn validator_flags_missing_skill_and_unknown_tool() {
        let mut loaded = builtin_poetry();
        loaded.manifest.stages[0].skill = Some("nope".into());
        loaded.manifest.tools.allow.push("not_a_tool".into());
        let report = validate_manifest(&loaded.manifest, &loaded.skills);
        assert!(!report.ok);
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.message.contains("missing skill"))
        );
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.message.contains("not_a_tool"))
        );
    }

    #[test]
    fn validator_requires_input_artifacts_in_order() {
        let mut loaded = builtin_poetry();
        loaded.manifest.stages[0].input_artifacts = vec!["Nope".into()];
        let report = validate_manifest(&loaded.manifest, &loaded.skills);
        assert!(!report.ok);
    }

    #[test]
    fn privacy_can_tighten_never_loosen() {
        let base = Privacy {
            local_only: true,
            allow_web: false,
            allow_shell: false,
            exclude_sleep: true,
            exclude_global_memory: true,
        };
        let asked = Privacy {
            local_only: false,
            allow_web: true,
            allow_shell: true,
            exclude_sleep: false,
            exclude_global_memory: false,
        };
        let tight = tighten_privacy(&base, Some(&asked));
        assert!(tight.local_only);
        assert!(!tight.allow_web);
        assert!(!tight.allow_shell);
        assert!(tight.exclude_sleep);
        assert!(tight.exclude_global_memory);
    }

    #[test]
    fn stage_machine_preview_saves_artifacts_and_resumes() {
        let conn = conn();
        let dir = std::env::temp_dir();
        install_builtins(&conn).unwrap();
        let view = start_run(
            &conn,
            &dir,
            POETRY_ID,
            "preview",
            json!({ "entry_mode": "existing_draft", "form_preset": "common_meter" }),
            Some("ollama::test".into()),
            None,
        )
        .unwrap();
        assert_eq!(view.run.mode, "preview");
        assert!(view.run.exclude_sleep);
        assert!(view.artifacts.iter().any(|a| a.artifact_key == "StanzaMap"));
        let paused = pause_run(&conn, &view.run.id).unwrap();
        assert_eq!(paused.status, "paused");
        let resumed = resume_run(&conn, &view.run.id).unwrap();
        assert_eq!(resumed.status, "in_progress");
        assert!(excludes_sleep(&conn, &view.run.conversation_id));
        assert!(excludes_memory(&conn, &view.run.conversation_id));
    }

    #[test]
    fn full_run_starts_at_intent_and_advances_when_artifact_lands() {
        let conn = conn();
        let dir = std::env::temp_dir();
        let view = start_run(&conn, &dir, POETRY_ID, "full", json!({}), None, None).unwrap();
        assert_eq!(view.run.current_stage, "intent");
        save_artifact(
            &conn,
            &view.run.id,
            "intent",
            "PoemIntent",
            &json!({"recipient":"you","takeaway":"hello"}),
        )
        .unwrap();
        let next = try_advance(&conn, &dir, &view.run.id).unwrap();
        assert_eq!(next.current_stage, "form");
    }

    #[test]
    fn approval_gate_waits_instead_of_advancing() {
        let conn = conn();
        let dir = std::env::temp_dir();
        let view = start_run(&conn, &dir, POETRY_ID, "full", json!({}), None, None).unwrap();
        set_stage(&conn, &view.run.id, "arc_shaping").unwrap();
        save_artifact(
            &conn,
            &view.run.id,
            "arc_shaping",
            "ShapedMap",
            &json!({"stanzas":[]}),
        )
        .unwrap();
        let waiting = try_advance(&conn, &dir, &view.run.id).unwrap();
        assert_eq!(waiting.status, "waiting_approval");
        let next = approve_stage(&conn, &dir, &view.run.id).unwrap();
        assert_eq!(next.current_stage, "polish");
    }

    #[test]
    fn optional_guide_fields_default_when_absent() {
        let loaded = builtin_poetry();
        let info = info_of(&loaded);
        assert_eq!(info.summary, "A personal poem, shaped with you.");
        assert_eq!(info.duration, "About an hour");
        assert_eq!(info.starters.len(), 3);
        assert_eq!(info.stages[0].label, "Intent");
        assert!(!info.stages[0].needs.is_empty());

        let bare = parse_manifest(
            r#"{
              "schemaVersion":1,"id":"user.bare","name":"Bare","version":"1","author":"a",
              "description":"A quiet workflow.","privacy":{},"profile":{},
              "tools":{"allow":[]},
              "stages":[{"id":"one","label":"1 · One","outputArtifact":"Out"}]
            }"#,
        )
        .unwrap();
        let loaded = LoadedRecipe {
            manifest: bare,
            source: "user".into(),
            folder: None,
            system_prompt: String::new(),
            skills: vec![],
        };
        let info = info_of(&loaded);
        assert_eq!(info.summary, "A quiet workflow.");
        assert_eq!(info.duration, "A sitting or two");
        assert_eq!(info.starters.len(), 1);
        assert_eq!(info.starters[0].id, "begin");
        assert_eq!(info.stages[0].label, "One");
        assert!(!info.stages[0].needs.is_empty());
        assert!(!info.stages[0].summary.is_empty());
    }

    #[test]
    fn rename_run_updates_title_on_an_existing_run() {
        let conn = conn();
        let dir = std::env::temp_dir();
        let view = start_run(&conn, &dir, POETRY_ID, "full", json!({}), None, None).unwrap();
        let renamed = rename_run(&conn, &view.run.id, "Poem for a friend").unwrap();
        assert_eq!(renamed.title, "Poem for a friend");
        let again = get_run(&conn, &view.run.id).unwrap();
        assert_eq!(again.current_stage, "intent");
        assert_eq!(again.title, "Poem for a friend");
    }

    #[test]
    fn existing_run_row_still_loads_without_new_columns() {
        let conn = conn();
        let dir = std::env::temp_dir();
        let view = start_run(&conn, &dir, POETRY_ID, "full", json!({}), None, None).unwrap();
        let loaded = get_run(&conn, &view.run.id).unwrap();
        assert_eq!(loaded.id, view.run.id);
        assert_eq!(loaded.status, "in_progress");
        let listed = list_runs(&conn, None).unwrap();
        assert!(listed.iter().any(|r| r.id == view.run.id));
    }
}
