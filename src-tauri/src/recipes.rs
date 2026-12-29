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
use crate::scratch;
use crate::tools;

const SETTING_HIDDEN_RECIPES: &str = "hidden_recipe_ids";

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

/// Built-in tools a recipe may name, besides its own declared tools.
const HARNESS_TOOLS: &[&str] = &["load_skill", "save_stage_result", "skip_stage"];

const FILE_TOOLS: &[&str] = &[
    "list_dir",
    "glob",
    "grep",
    "search_code",
    "read_file",
    "search_replace",
    "write_file",
    "run_shell",
];

pub const SAVE_STAGE_RESULT: &str = "save_stage_result";
pub const SKIP_STAGE: &str = "skip_stage";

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
    /// Plain-language problem when this recipe cannot run. Empty when it can.
    #[serde(default)]
    pub problem: Option<String>,
    /// Folder on disk for a user or project recipe. Built-ins have none.
    #[serde(default)]
    pub folder_path: Option<String>,
    /// True when a run needs a workspace folder for file tools.
    #[serde(default)]
    pub needs_folder: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ValidationIssue {
    pub level: String,
    pub message: String,
    /// Form field this issue belongs to, such as `name` or `stages.0.label`.
    #[serde(default)]
    pub field: String,
    /// The same problem in ordinary language, for the builder.
    #[serde(default)]
    pub plain: String,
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
    /// Set when the folder loaded far enough to list, but Validate failed.
    pub problem: Option<String>,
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

pub(crate) fn known_tools(manifest: &RecipeManifest) -> HashSet<String> {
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
    let mut push = |level: &str, field: &str, message: String, plain: String| {
        issues.push(ValidationIssue {
            level: level.into(),
            message,
            field: field.into(),
            plain,
        });
    };
    if manifest.schema_version != SCHEMA_VERSION {
        push(
            "error",
            "",
            format!(
                "schema_version {} is not supported (need {SCHEMA_VERSION})",
                manifest.schema_version
            ),
            "This recipe uses a format this app does not understand.".into(),
        );
    }
    if manifest.id.trim().is_empty() {
        push(
            "error",
            "",
            "id is empty".into(),
            "This recipe is missing an id.".into(),
        );
    }
    if manifest.name.trim().is_empty() {
        push(
            "error",
            "name",
            "name is empty".into(),
            "Give this recipe a name.".into(),
        );
    }
    if manifest.stages.is_empty() {
        push(
            "error",
            "stages",
            "a recipe needs at least one stage".into(),
            "Add at least one stage.".into(),
        );
    }
    let mut ids = HashSet::new();
    let mut artifacts = HashSet::new();
    for (index, stage) in manifest.stages.iter().enumerate() {
        let prefix = format!("stages.{index}");
        if stage.label.trim().is_empty() {
            push(
                "error",
                &format!("{prefix}.label"),
                format!("stage `{}` has no label", stage.id),
                "Give this stage a name.".into(),
            );
        }
        if !ids.insert(stage.id.clone()) {
            push(
                "error",
                &format!("{prefix}.id"),
                format!("duplicate stage id `{}`", stage.id),
                "Two stages share the same id. Give each stage its own.".into(),
            );
        }
        if stage.output_artifact.trim().is_empty() {
            push(
                "error",
                &format!("{prefix}.outputArtifact"),
                format!("stage `{}` has no output artifact", stage.id),
                "This stage needs a result name.".into(),
            );
        }
        for need in &stage.input_artifacts {
            if !artifacts.contains(need) {
                push(
                    "error",
                    &format!("{prefix}.inputArtifacts"),
                    format!(
                        "stage `{}` needs artifact `{need}` before it is produced",
                        stage.id
                    ),
                    "This stage asks for a result that comes later. Move the stage, or change the order.".into(),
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
                &format!("{prefix}.instructions"),
                format!("stage `{}` names missing skill `{skill}`", stage.id),
                "This stage is missing its instructions.".into(),
            );
        }
    }
    let known = known_tools(manifest);
    for t in &manifest.tools.allow {
        if !known.contains(t) && !t.contains("__") {
            push(
                "error",
                "tools",
                format!("tool `{t}` is not available"),
                format!("This recipe names a tool this app does not have: {t}."),
            );
        }
    }
    for t in &manifest.tools.ask {
        if !manifest.tools.allow.iter().any(|a| a == t) {
            push(
                "error",
                "tools",
                format!("tools.ask names `{t}` which is not in tools.allow"),
                format!("`{t}` asks first, but it is not on the allow list."),
            );
        }
    }
    let mut starter_ids = HashSet::new();
    for (index, starter) in manifest.starters.iter().enumerate() {
        let prefix = format!("starters.{index}");
        if starter.id.trim().is_empty() {
            push(
                "error",
                &format!("{prefix}.id"),
                "a starter is missing an id".into(),
                "Each way to begin needs an id.".into(),
            );
        } else if !starter_ids.insert(starter.id.clone()) {
            push(
                "error",
                &format!("{prefix}.id"),
                format!("duplicate starter id `{}`", starter.id),
                "Two ways to begin share the same id.".into(),
            );
        }
        if starter.label.trim().is_empty() {
            push(
                "error",
                &format!("{prefix}.label"),
                format!("starter `{}` needs a label", starter.id),
                "Each way to begin needs a name.".into(),
            );
        }
        for (field_index, field) in starter.fields.iter().enumerate() {
            if field.key.trim().is_empty() || field.label.trim().is_empty() {
                push(
                    "error",
                    &format!("{prefix}.fields.{field_index}"),
                    format!(
                        "starter `{}` has a field without a key or label",
                        starter.id
                    ),
                    "A starter question is missing a name.".into(),
                );
            }
        }
    }
    if manifest.privacy.local_only && (manifest.privacy.allow_web || manifest.privacy.allow_shell) {
        push(
            "error",
            "privacy",
            "local_only recipes cannot allow web or shell".into(),
            "A recipe that stays on this Mac cannot allow the web or a shell.".into(),
        );
    }
    if let Some(ctx) = manifest.profile.recommended_min_ctx
        && let Some(share) = (overhead_tokens(manifest) * 100).checked_div(ctx)
        && share > 15
    {
        push(
            "warning",
            "tools",
            "this recipe's tools may use more than 15% of a small context window".into(),
            "These tools may use more than 15% of a small context window.".into(),
        );
    }
    if manifest.tools.allow.len() > 40 {
        push(
            "warning",
            "tools",
            "more than 40 tools: small models struggle with a long list".into(),
            "More than 40 tools: small models struggle with a long list.".into(),
        );
    }
    let ok = !issues.iter().any(|i| i.level == "error");
    ValidationReport { ok, issues }
}

fn builtins() -> Vec<LoadedRecipe> {
    crate::recipe_builtins::all()
}

pub(crate) fn load_folder(dir: &Path, source: &str) -> Result<LoadedRecipe, String> {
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
    let mut loaded = LoadedRecipe {
        manifest,
        source: source.into(),
        folder: Some(dir.to_path_buf()),
        system_prompt,
        skills,
        problem: None,
    };
    let report = validate_manifest(&loaded.manifest, &loaded.skills);
    if !report.ok {
        loaded.problem = Some(plain_problem(&report));
    }
    Ok(loaded)
}

fn scan_dir(root: &Path, source: &str) -> Vec<LoadedRecipe> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !(path.is_dir() && path.join("recipe.json").is_file()) {
            continue;
        }
        match load_folder(&path, source) {
            Ok(loaded) => out.push(loaded),
            Err(err) => out.push(broken_folder(&path, source, &err)),
        }
    }
    out
}

fn broken_folder(dir: &Path, source: &str, err: &str) -> LoadedRecipe {
    let folder_name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "recipe".into());
    let problem = if err.contains("executable") {
        "This recipe folder includes a field that looks like code. Recipes may only hold JSON and Markdown.".into()
    } else if err.contains("recipe.json") {
        "This recipe's recipe.json could not be read. Open the folder and check the file.".into()
    } else {
        format!("This recipe could not be loaded. {err}")
    };
    LoadedRecipe {
        manifest: RecipeManifest {
            schema_version: SCHEMA_VERSION,
            id: format!("{source}.{folder_name}"),
            name: folder_name,
            version: String::new(),
            author: String::new(),
            category: String::new(),
            starter: false,
            description: problem.clone(),
            summary: problem.clone(),
            duration: String::new(),
            icon: String::new(),
            outcome: String::new(),
            privacy: Privacy {
                local_only: true,
                allow_web: false,
                allow_shell: false,
                exclude_sleep: true,
                exclude_global_memory: true,
            },
            profile: ProfileSpec {
                system_prompt_file: String::new(),
                default_temperature: None,
                recommended_min_ctx: None,
                skills: vec![],
            },
            parameters: vec![],
            starters: vec![],
            tools: ToolsSpec {
                allow: vec![],
                ask: vec![],
                deterministic: vec![],
            },
            stages: vec![Stage {
                id: "unavailable".into(),
                label: "Unavailable".into(),
                summary: problem.clone(),
                needs: problem.clone(),
                action: None,
                chips: vec![],
                skill: None,
                input_artifacts: vec![],
                output_artifact: "None".into(),
                approval_gate: false,
                preview_supported: false,
            }],
            panel: None,
        },
        source: source.into(),
        folder: Some(dir.to_path_buf()),
        system_prompt: String::new(),
        skills: vec![],
        problem: Some(problem),
    }
}

fn plain_problem(report: &ValidationReport) -> String {
    let errors: Vec<&str> = report
        .issues
        .iter()
        .filter(|i| i.level == "error")
        .map(|i| i.message.as_str())
        .collect();
    if errors.is_empty() {
        return "This recipe did not pass Validate.".into();
    }
    format!("This recipe cannot run yet. {}", errors.join(" "))
}

fn reserved_builtin_problem() -> String {
    "This folder uses an id that belongs to a built-in recipe. Duplicate it to get a fresh id. Built-ins are never replaced.".into()
}

/// Built-in, then user library, then project.
/// Later sources replace the same id, except a built-in id is never replaced.
/// User copies always receive a fresh id, so they cannot shadow a built-in.
pub fn discover(data_dir: &Path, workspace: Option<&Path>) -> Vec<LoadedRecipe> {
    let mut by_id = Vec::new();
    let builtin_ids: HashSet<String> = crate::recipe_builtins::ids().into_iter().collect();
    let mut push = |mut loaded: LoadedRecipe| {
        if loaded.source != "builtin" && builtin_ids.contains(&loaded.manifest.id) {
            loaded.problem = Some(reserved_builtin_problem());
            loaded.manifest.id = format!(
                "{}.{}",
                loaded.source,
                loaded
                    .folder
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| loaded.manifest.id.clone())
            );
        }
        if let Some(i) = by_id
            .iter()
            .position(|r: &LoadedRecipe| r.manifest.id == loaded.manifest.id)
        {
            if by_id[i].source == "builtin" {
                return;
            }
            by_id[i] = loaded;
        } else {
            by_id.push(loaded);
        }
    };
    for r in builtins() {
        push(r);
    }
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

/// Loads a recipe for an existing run. If the folder is gone, the copy saved
/// in SQLite still opens the run so it stays readable.
pub fn load_for_run(conn: &Connection, data_dir: &Path, id: &str) -> AppResult<LoadedRecipe> {
    match load(data_dir, None, id) {
        Ok(loaded) => Ok(loaded),
        Err(_) => load_stored(conn, id),
    }
}

fn load_stored(conn: &Connection, id: &str) -> AppResult<LoadedRecipe> {
    let row: Option<(String, String, String)> = conn
        .query_row(
            "SELECT source, folder_path, manifest_json FROM recipes WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((source, folder_path, manifest_json)) = row else {
        return Err(AppError::Other(format!("no recipe named `{id}`")));
    };
    let manifest = parse_manifest(&manifest_json).map_err(AppError::Other)?;
    let folder = {
        let path = PathBuf::from(&folder_path);
        if path.is_dir() { Some(path) } else { None }
    };
    Ok(LoadedRecipe {
        manifest,
        source,
        folder,
        system_prompt: String::new(),
        skills: Vec::new(),
        problem: Some(
            "This recipe's folder is gone. The run stays readable, but it cannot continue until the recipe is restored.".into(),
        ),
    })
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

pub(crate) fn info_of(loaded: &LoadedRecipe) -> RecipeInfo {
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
        problem: loaded.problem.clone(),
        folder_path: loaded
            .folder
            .as_ref()
            .map(|p| p.to_string_lossy().to_string()),
        needs_folder: m
            .tools
            .allow
            .iter()
            .any(|t| FILE_TOOLS.contains(&t.as_str())),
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
    if let Some(problem) = loaded.problem.clone() {
        return Ok(ValidationReport {
            ok: false,
            issues: vec![ValidationIssue {
                level: "error".into(),
                message: problem.clone(),
                field: String::new(),
                plain: problem,
            }],
        });
    }
    Ok(validate_manifest(&loaded.manifest, &loaded.skills))
}

pub fn install_builtins(conn: &Connection) -> AppResult<()> {
    for loaded in builtins() {
        let report = validate_manifest(&loaded.manifest, &loaded.skills);
        if !report.ok {
            return Err(AppError::Other(format!(
                "built-in recipe {} failed validation: {}",
                loaded.manifest.id,
                report
                    .issues
                    .iter()
                    .map(|i| i.message.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            )));
        }
        if builtin_unchanged(conn, &loaded)? {
            continue;
        }
        upsert_recipe(conn, &loaded)?;
    }
    Ok(())
}

fn builtin_folder(loaded: &LoadedRecipe) -> String {
    loaded
        .folder
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| format!("builtin:{}", loaded.manifest.id))
}

fn builtin_unchanged(conn: &Connection, loaded: &LoadedRecipe) -> AppResult<bool> {
    let json =
        serde_json::to_string(&loaded.manifest).map_err(|e| AppError::Other(e.to_string()))?;
    let folder = builtin_folder(loaded);
    let row: Option<(String, String, String, String)> = conn
        .query_row(
            "SELECT version, source, folder_path, manifest_json FROM recipes WHERE id = ?1",
            params![loaded.manifest.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    Ok(matches!(
        row,
        Some((version, source, folder_path, manifest_json))
            if version == loaded.manifest.version
                && source == loaded.source
                && folder_path == folder
                && manifest_json == json
    ))
}

fn upsert_recipe(conn: &Connection, loaded: &LoadedRecipe) -> AppResult<()> {
    let now = db::now();
    let json =
        serde_json::to_string(&loaded.manifest).map_err(|e| AppError::Other(e.to_string()))?;
    let folder = builtin_folder(loaded);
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
#[allow(clippy::too_many_arguments)]
pub fn start_run(
    conn: &Connection,
    data_dir: &Path,
    recipe_id: &str,
    mode: &str,
    params: Value,
    model: Option<String>,
    privacy: Option<Privacy>,
    workspace: Option<String>,
) -> AppResult<RecipeRunView> {
    install_builtins(conn)?;
    let loaded = load(data_dir, None, recipe_id)?;
    if let Some(problem) = &loaded.problem {
        return Err(AppError::Other(problem.clone()));
    }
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
    let needs_folder = loaded
        .manifest
        .tools
        .allow
        .iter()
        .any(|t| FILE_TOOLS.contains(&t.as_str()));
    let mode = if mode == "preview" { "preview" } else { "full" };
    if needs_folder && mode == "full" && workspace.as_deref().unwrap_or("").trim().is_empty() {
        return Err(AppError::Other(
            "Choose a folder before this recipe can begin.".into(),
        ));
    }
    upsert_recipe(conn, &loaded)?;
    let privacy = tighten_privacy(&loaded.manifest.privacy, privacy.as_ref());
    let conv = db::create_conversation(conn, model.clone(), workspace)?;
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
    let loaded = load_for_run(conn, data_dir, &run.recipe_id)?;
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
    let loaded = load_for_run(conn, data_dir, &run.recipe_id)?;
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

/// Files this run created in its workspace, from edit checkpoints.
pub fn run_created_files(conn: &Connection, run_id: &str) -> AppResult<Vec<PathBuf>> {
    let run = get_run(conn, run_id)?;
    created_files_for_conversation(conn, &run.conversation_id)
}

fn created_files_for_conversation(
    conn: &Connection,
    conversation_id: &str,
) -> AppResult<Vec<PathBuf>> {
    let workspace = db::get_workspace(conn, conversation_id)?;
    let Some(workspace) = workspace.filter(|w| !w.trim().is_empty()) else {
        return Ok(Vec::new());
    };
    let root = PathBuf::from(workspace);
    let mut stmt = conn.prepare(
        "SELECT DISTINCT path FROM checkpoints WHERE conversation_id = ?1 AND existed = 0 AND reverted = 0",
    )?;
    let rows = stmt.query_map(params![conversation_id], |r| r.get::<_, String>(0))?;
    let mut files = Vec::new();
    for rel in rows {
        let rel = rel?;
        if rel.contains("..") {
            continue;
        }
        let path = root.join(&rel);
        if path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

fn move_to_trash(path: &Path) -> AppResult<()> {
    if !path.exists() {
        return Ok(());
    }
    match trash_path(path) {
        Ok(()) => Ok(()),
        Err(_) => {
            if path.is_dir() {
                fs::remove_dir_all(path).map_err(|e| AppError::Other(e.to_string()))
            } else {
                fs::remove_file(path).map_err(|e| AppError::Other(e.to_string()))
            }
        }
    }
}

fn trash_path(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        let mut ctx = trash::TrashContext::default();
        ctx.set_delete_method(DeleteMethod::NsFileManager);
        ctx.delete(path).map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        trash::delete(path).map_err(|e| e.to_string())
    }
}

/// Removes a run, its conversation, messages, stage state, and traces in one
/// transaction. Workspace files stay unless `trash_files` is set.
pub fn delete_run(
    conn: &Connection,
    data_dir: Option<&Path>,
    run_id: &str,
    trash_files: bool,
) -> AppResult<()> {
    let run = get_run(conn, run_id)?;
    let files = if trash_files {
        created_files_for_conversation(conn, &run.conversation_id)?
    } else {
        Vec::new()
    };
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM harness_traces WHERE conversation_id = ?1",
        params![run.conversation_id],
    )?;
    tx.execute(
        "DELETE FROM usage WHERE conversation_id = ?1",
        params![run.conversation_id],
    )?;
    tx.execute(
        "DELETE FROM goals WHERE conversation_id = ?1",
        params![run.conversation_id],
    )?;
    tx.execute(
        "DELETE FROM sleep_chats WHERE chat_id = ?1",
        params![run.conversation_id],
    )?;
    tx.execute(
        "DELETE FROM changeset_files WHERE changeset_id IN (SELECT id FROM changesets WHERE conversation_id = ?1)",
        params![run.conversation_id],
    )?;
    tx.execute(
        "DELETE FROM changesets WHERE conversation_id = ?1",
        params![run.conversation_id],
    )?;
    tx.execute(
        "DELETE FROM activity_log WHERE chat_id = ?1",
        params![run.conversation_id],
    )?;
    tx.execute("DELETE FROM recipe_runs WHERE id = ?1", params![run_id])?;
    tx.execute(
        "DELETE FROM conversations WHERE id = ?1",
        params![run.conversation_id],
    )?;
    tx.commit()?;
    if let Some(dir) = data_dir {
        scratch::remove(dir, &run.conversation_id);
    }
    for path in files {
        let _ = move_to_trash(&path);
    }
    Ok(())
}

pub fn run_view(conn: &Connection, data_dir: &Path, run_id: &str) -> AppResult<RecipeRunView> {
    let run = get_run(conn, run_id)?;
    let loaded = load_for_run(conn, data_dir, &run.recipe_id)?;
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
    let loaded = load_for_run(conn, data_dir, &run.recipe_id)?;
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
    if loaded.manifest.id == POETRY_ID {
        note.push_str("Never count syllables yourself. Call analyze_meter for every meter, stress or rhyme question.\n");
        note.push_str("Scan the whole draft at most twice in a turn, then stop and let the person decide. Do not draft the poem before the Stanza Map stage.\n");
        note.push_str("Lock the form with set_poem_form. Save the draft with build_stanza_map so the work surface can show it.\n");
        note.push_str("If the person types approve while edits are waiting, tell them to use the cards. Do not apply edits from chat.\n");
    } else {
        note.push_str(
            "When this stage's work is done, call save_stage_result with a clear summary.\n",
        );
        note.push_str("If this stage waits for approval, stop after saving and ask the person to Approve this stage.\n");
    }
    note.push_str("If the person asks to skip ahead or go straight to a later part, call skip_stage with `to` set to the stage you will teach. The stepper and Now card must match the stage you are actually on. Do not stay on an earlier stage while doing later work.\n");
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
        if loaded.manifest.id == POETRY_ID {
            note.push_str(&format!(
                "\n\nSave this stage's result as `{}` with the recipe tools.\n",
                stage.output_artifact
            ));
        } else {
            note.push_str(&format!(
                "\n\nSave this stage's result as `{}` with save_stage_result.\n",
                stage.output_artifact
            ));
        }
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
    let loaded = load_for_run(conn, data_dir, &run.recipe_id)?;
    let mut allow = loaded.manifest.tools.allow.clone();
    if !allow.iter().any(|t| t == "load_skill") {
        allow.push("load_skill".into());
    }
    if loaded.manifest.id != POETRY_ID && !allow.iter().any(|t| t == SAVE_STAGE_RESULT) {
        allow.push(SAVE_STAGE_RESULT.into());
    }
    if !allow.iter().any(|t| t == SKIP_STAGE) {
        allow.push(SKIP_STAGE.into());
    }
    Ok(Some(allow))
}

pub fn tool_asks(conn: &Connection, data_dir: &Path, conversation_id: &str, tool: &str) -> bool {
    let Ok(Some(run)) = run_for_conversation(conn, conversation_id) else {
        return false;
    };
    load_for_run(conn, data_dir, &run.recipe_id)
        .ok()
        .is_some_and(|r| r.manifest.tools.ask.iter().any(|t| t == tool))
}

pub fn recipe_tool_defs() -> Vec<Value> {
    let mut defs = crate::poetry::tool_defs();
    defs.push(json!({
        "type": "function",
        "function": {
            "name": SAVE_STAGE_RESULT,
            "description": "Save this stage's result and move the run forward. Call this when the current stage's work is done. Pass a clear summary of what was agreed or written.",
            "parameters": {
                "type": "object",
                "required": ["summary"],
                "properties": {
                    "summary": { "type": "string", "description": "What this stage produced, in plain language" },
                    "details": { "type": "string", "description": "Optional longer text, such as a recap, draft, or report" }
                }
            }
        }
    }));
    defs.push(json!({
        "type": "function",
        "function": {
            "name": SKIP_STAGE,
            "description": "Leave the current stage because the person asked to skip ahead. Saves a short skipped note, then moves the stepper and Now card to the stage you will actually teach. Pass `to` when they named a later stage.",
            "parameters": {
                "type": "object",
                "properties": {
                    "reason": { "type": "string", "description": "Why this stage is being left, in the person's words" },
                    "to": { "type": "string", "description": "Optional later stage id, such as map or practice" }
                }
            }
        }
    }));
    defs
}

/// Saves the current stage artifact from the model, then advances or waits.
pub fn save_stage_result(
    conn: &Connection,
    data_dir: &Path,
    conversation_id: &str,
    args: &Value,
) -> (bool, String) {
    let Ok(Some(run)) = run_for_conversation(conn, conversation_id) else {
        return (false, "Error: this chat is not a recipe run.".into());
    };
    match save_stage_result_for_run(conn, data_dir, &run, args) {
        Ok(next) => (
            true,
            format!(
                "Saved. Stage is now {}. Status: {}.",
                next.current_stage, next.status
            ),
        ),
        Err(e) => (false, format!("Error: {e}")),
    }
}

fn save_stage_result_for_run(
    conn: &Connection,
    data_dir: &Path,
    run: &RecipeRun,
    args: &Value,
) -> AppResult<RecipeRun> {
    if run.status == "completed" || run.status == "paused" {
        return Err(AppError::Other(
            "this run is not waiting on a stage result".into(),
        ));
    }
    let loaded = load_for_run(conn, data_dir, &run.recipe_id)?;
    let stage = loaded
        .manifest
        .stages
        .iter()
        .find(|s| s.id == run.current_stage)
        .ok_or_else(|| AppError::Other("current stage is missing".into()))?;
    let summary = args
        .get("summary")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if summary.is_empty() {
        return Err(AppError::Other("save_stage_result needs a summary".into()));
    }
    let details = args
        .get("details")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    save_artifact(
        conn,
        &run.id,
        &stage.id,
        &stage.output_artifact,
        &json!({ "summary": summary, "details": details }),
    )?;
    try_advance(conn, data_dir, &run.id)
}

/// Leave the current stage when the person asked to skip ahead.
pub fn skip_stage(
    conn: &Connection,
    data_dir: &Path,
    conversation_id: &str,
    args: &Value,
) -> (bool, String) {
    let Ok(Some(run)) = run_for_conversation(conn, conversation_id) else {
        return (false, "Error: this chat is not a recipe run.".into());
    };
    match skip_stage_for_run(conn, data_dir, &run, args) {
        Ok(next) => (
            true,
            format!(
                "Skipped ahead. Stage is now {}. Status: {}.",
                next.current_stage, next.status
            ),
        ),
        Err(e) => (false, format!("Error: {e}")),
    }
}

fn skip_stage_for_run(
    conn: &Connection,
    data_dir: &Path,
    run: &RecipeRun,
    args: &Value,
) -> AppResult<RecipeRun> {
    if run.status == "completed" || run.status == "paused" || run.status == "waiting_approval" {
        return Err(AppError::Other(
            "this stage cannot be skipped right now".into(),
        ));
    }
    let loaded = load_for_run(conn, data_dir, &run.recipe_id)?;
    let target = args
        .get("to")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(to) = target
        && !loaded.manifest.stages.iter().any(|s| s.id == to)
    {
        return Err(AppError::Other(format!("unknown stage {to}")));
    }
    let reason = args
        .get("reason")
        .and_then(|v| v.as_str())
        .unwrap_or("The person asked to skip ahead.")
        .trim();
    let mut current = run.clone();
    loop {
        if target.is_some_and(|to| to == current.current_stage) {
            return Ok(current);
        }
        let Some(idx) = loaded
            .manifest
            .stages
            .iter()
            .position(|s| s.id == current.current_stage)
        else {
            return Ok(current);
        };
        let stage = &loaded.manifest.stages[idx];
        if stage.approval_gate {
            return Err(AppError::Other(
                "this stage waits for approval and cannot be skipped".into(),
            ));
        }
        if artifact(conn, &current.id, &stage.output_artifact)?.is_none() {
            save_artifact(
                conn,
                &current.id,
                &stage.id,
                &stage.output_artifact,
                &json!({ "skipped": true, "summary": reason }),
            )?;
        }
        current = try_advance(conn, data_dir, &current.id)?;
        if target.is_none() {
            return Ok(current);
        }
        if current.current_stage == run.current_stage {
            return Ok(current);
        }
    }
}

/// The person marks the current stage ready. Saves a short note if needed, then advances or waits.
pub fn complete_stage(
    conn: &Connection,
    data_dir: &Path,
    run_id: &str,
) -> AppResult<RecipeRunView> {
    let run = get_run(conn, run_id)?;
    if run.status == "waiting_approval" {
        approve_stage(conn, data_dir, run_id)?;
        return run_view(conn, data_dir, run_id);
    }
    if artifact(conn, run_id, &{
        let loaded = load_for_run(conn, data_dir, &run.recipe_id)?;
        loaded
            .manifest
            .stages
            .iter()
            .find(|s| s.id == run.current_stage)
            .map(|s| s.output_artifact.clone())
            .unwrap_or_default()
    })?
    .is_none()
    {
        save_stage_result_for_run(conn, data_dir, &run, &json!({ "summary": "Marked ready." }))?;
    } else {
        try_advance(conn, data_dir, run_id)?;
    }
    run_view(conn, data_dir, run_id)
}

pub(crate) fn slug_of(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "recipe".into()
    } else {
        trimmed
    }
}

pub(crate) fn fresh_user_id(data_dir: &Path, name: &str) -> String {
    let slug = slug_of(name);
    for _ in 0..32 {
        let id = format!("user.{}-{}", slug, &uuid::Uuid::new_v4().to_string()[..8]);
        let folder = data_dir.join("recipes").join(&id);
        if !folder.exists() && !crate::recipe_builtins::is_builtin_id(&id) {
            return id;
        }
    }
    format!("user.{}-{}", slug, uuid::Uuid::new_v4())
}

fn copy_dir(from: &Path, to: &Path) -> AppResult<()> {
    fs::create_dir_all(to).map_err(|e| AppError::Other(e.to_string()))?;
    for entry in fs::read_dir(from).map_err(|e| AppError::Other(e.to_string()))? {
        let entry = entry.map_err(|e| AppError::Other(e.to_string()))?;
        let dest = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            fs::copy(entry.path(), dest).map_err(|e| AppError::Other(e.to_string()))?;
        }
    }
    Ok(())
}

fn write_builtin_copy(id: &str, dest: &Path) -> AppResult<()> {
    let files = crate::recipe_builtins::files(id)
        .ok_or_else(|| AppError::Other(format!("no built-in recipe named `{id}`")))?;
    for (rel, body) in files {
        let path = dest.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| AppError::Other(e.to_string()))?;
        }
        fs::write(path, body).map_err(|e| AppError::Other(e.to_string()))?;
    }
    Ok(())
}

fn rewrite_copy_manifest(dest: &Path, new_id: &str, new_name: &str) -> AppResult<()> {
    let path = dest.join("recipe.json");
    let text = fs::read_to_string(&path).map_err(|e| AppError::Other(e.to_string()))?;
    let mut value: Value =
        serde_json::from_str(&text).map_err(|e| AppError::Other(e.to_string()))?;
    if let Some(obj) = value.as_object_mut() {
        obj.insert("id".into(), json!(new_id));
        obj.insert("name".into(), json!(new_name));
        obj.insert("starter".into(), json!(false));
    }
    fs::write(
        path,
        serde_json::to_string_pretty(&value).map_err(|e| AppError::Other(e.to_string()))?,
    )
    .map_err(|e| AppError::Other(e.to_string()))?;
    Ok(())
}

/// Copies any recipe into the user library with a fresh id. Never reuses a built-in id.
pub fn duplicate_recipe(
    data_dir: &Path,
    workspace: Option<&Path>,
    id: &str,
) -> AppResult<RecipeInfo> {
    let loaded = load(data_dir, workspace, id)?;
    let new_id = fresh_user_id(data_dir, &loaded.manifest.name);
    let new_name = format!("{} copy", loaded.manifest.name.trim());
    let dest = data_dir.join("recipes").join(&new_id);
    fs::create_dir_all(data_dir.join("recipes")).map_err(|e| AppError::Other(e.to_string()))?;
    if loaded.source == "builtin" {
        write_builtin_copy(&loaded.manifest.id, &dest)?;
    } else if let Some(folder) = &loaded.folder {
        copy_dir(folder, &dest)?;
    } else {
        return Err(AppError::Other("this recipe has no files to copy".into()));
    }
    rewrite_copy_manifest(&dest, &new_id, &new_name)?;
    let copy = load_folder(&dest, "user").map_err(AppError::Other)?;
    Ok(info_of(&copy))
}

fn owned_recipe(
    conn: &Connection,
    data_dir: &Path,
    workspace: Option<&Path>,
    id: &str,
) -> AppResult<LoadedRecipe> {
    let loaded = match load(data_dir, workspace, id) {
        Ok(loaded) => loaded,
        Err(_) => load_stored(conn, id)?,
    };
    match loaded.source.as_str() {
        "builtin" => Err(AppError::Other(
            "Built-in recipes cannot be deleted.".into(),
        )),
        "project" => Err(AppError::Other(
            "Project recipes cannot be deleted from here.".into(),
        )),
        "user" => Ok(loaded),
        other => Err(AppError::Other(format!(
            "Recipes from `{other}` cannot be deleted."
        ))),
    }
}

/// Moves a user recipe folder to the Trash. In-progress runs are
/// deleted only when `delete_runs` is true; kept runs stay readable from the
/// saved manifest.
pub fn delete_user_recipe(
    conn: &Connection,
    data_dir: &Path,
    workspace: Option<&Path>,
    id: &str,
    delete_runs: bool,
) -> AppResult<()> {
    let loaded = owned_recipe(conn, data_dir, workspace, id)?;
    let folder = loaded
        .folder
        .clone()
        .ok_or_else(|| AppError::Other("this recipe has no folder to delete".into()))?;
    let run_ids: Vec<String> = list_runs(conn, Some(id))?
        .into_iter()
        .map(|r| r.id)
        .collect();
    if delete_runs {
        for run_id in &run_ids {
            delete_run(conn, Some(data_dir), run_id, false)?;
        }
        let _ = conn.execute("DELETE FROM recipes WHERE id = ?1", params![id]);
    } else if !run_ids.is_empty() {
        upsert_recipe(conn, &loaded)?;
    } else {
        let _ = conn.execute("DELETE FROM recipes WHERE id = ?1", params![id]);
    }
    move_to_trash(&folder)?;
    Ok(())
}

pub fn hidden_recipe_ids(conn: &Connection) -> AppResult<Vec<String>> {
    let raw = db::get_setting(conn, SETTING_HIDDEN_RECIPES)?.unwrap_or_else(|| "[]".into());
    Ok(serde_json::from_str(&raw).unwrap_or_default())
}

fn save_hidden_recipe_ids(conn: &Connection, ids: &[String]) -> AppResult<()> {
    let json = serde_json::to_string(ids).map_err(|e| AppError::Other(e.to_string()))?;
    db::set_setting(conn, SETTING_HIDDEN_RECIPES, &json)
}

pub fn hide_recipe(conn: &Connection, id: &str) -> AppResult<Vec<String>> {
    if !crate::recipe_builtins::is_builtin_id(id) {
        return Err(AppError::Other(
            "Only built-in recipes can be hidden.".into(),
        ));
    }
    let mut ids = hidden_recipe_ids(conn)?;
    if !ids.iter().any(|held| held == id) {
        ids.push(id.to_string());
        ids.sort();
        save_hidden_recipe_ids(conn, &ids)?;
    }
    Ok(ids)
}

pub fn unhide_recipe(conn: &Connection, id: &str) -> AppResult<Vec<String>> {
    let mut ids = hidden_recipe_ids(conn)?;
    ids.retain(|held| held != id);
    save_hidden_recipe_ids(conn, &ids)?;
    Ok(ids)
}

pub fn rename_user_recipe(data_dir: &Path, id: &str, name: &str) -> AppResult<RecipeInfo> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::Other("a recipe needs a name".into()));
    }
    let loaded = load(data_dir, None, id)?;
    if loaded.source != "user" {
        return Err(AppError::Other(
            "Only recipes you own can be renamed.".into(),
        ));
    }
    let folder = loaded
        .folder
        .ok_or_else(|| AppError::Other("this recipe has no folder".into()))?;
    let path = folder.join("recipe.json");
    let text = fs::read_to_string(&path).map_err(|e| AppError::Other(e.to_string()))?;
    let mut value: Value =
        serde_json::from_str(&text).map_err(|e| AppError::Other(e.to_string()))?;
    if let Some(obj) = value.as_object_mut() {
        obj.insert("name".into(), json!(name));
    }
    fs::write(
        path,
        serde_json::to_string_pretty(&value).map_err(|e| AppError::Other(e.to_string()))?,
    )
    .map_err(|e| AppError::Other(e.to_string()))?;
    let renamed = load_folder(&folder, "user").map_err(AppError::Other)?;
    Ok(info_of(&renamed))
}

pub fn user_recipe_folder(data_dir: &Path, id: &str) -> AppResult<PathBuf> {
    let loaded = load(data_dir, None, id)?;
    if loaded.source != "user" {
        return Err(AppError::Other(
            "Only recipes you own have a folder to open.".into(),
        ));
    }
    loaded
        .folder
        .ok_or_else(|| AppError::Other("this recipe has no folder".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn conn() -> Connection {
        db::open_in_memory().unwrap()
    }

    fn builtin_poetry() -> LoadedRecipe {
        builtins()
            .into_iter()
            .find(|r| r.manifest.id == POETRY_ID)
            .expect("built-in poetry recipe")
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
    fn listing_builtins_twice_does_not_write() {
        let conn = conn();
        install_builtins(&conn).unwrap();
        let stamps: Vec<(String, String)> = {
            let mut stmt = conn
                .prepare("SELECT id, updated_at FROM recipes ORDER BY id")
                .unwrap();
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
        };
        let changes = conn.total_changes();
        install_builtins(&conn).unwrap();
        assert_eq!(conn.total_changes(), changes);
        let again: Vec<(String, String)> = {
            let mut stmt = conn
                .prepare("SELECT id, updated_at FROM recipes ORDER BY id")
                .unwrap();
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
        };
        assert_eq!(again, stamps);
        assert!(!list_info(std::path::Path::new("/tmp"), None).is_empty());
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
        let view = start_run(&conn, &dir, POETRY_ID, "full", json!({}), None, None, None).unwrap();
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
    fn skip_stage_moves_the_run_to_the_named_later_stage() {
        let conn = conn();
        let dir = std::env::temp_dir();
        let view = start_run(
            &conn,
            &dir,
            "builtin.learn-topic",
            "full",
            json!({}),
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!(view.run.current_stage, "aim");
        let (ok, out) = skip_stage(
            &conn,
            &dir,
            &view.run.conversation_id,
            &json!({ "reason": "Go straight to the explanation.", "to": "practice" }),
        );
        assert!(ok, "{out}");
        let next = get_run(&conn, &view.run.id).unwrap();
        assert_eq!(next.current_stage, "practice");
        let aim = artifact(&conn, &view.run.id, "LearningAim")
            .unwrap()
            .unwrap();
        let map = artifact(&conn, &view.run.id, "TopicMap").unwrap().unwrap();
        assert_eq!(aim["skipped"], true);
        assert_eq!(map["skipped"], true);
    }

    #[test]
    fn approval_gate_waits_instead_of_advancing() {
        let conn = conn();
        let dir = std::env::temp_dir();
        let view = start_run(&conn, &dir, POETRY_ID, "full", json!({}), None, None, None).unwrap();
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
            problem: None,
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
        let view = start_run(&conn, &dir, POETRY_ID, "full", json!({}), None, None, None).unwrap();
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
        let view = start_run(&conn, &dir, POETRY_ID, "full", json!({}), None, None, None).unwrap();
        let loaded = get_run(&conn, &view.run.id).unwrap();
        assert_eq!(loaded.id, view.run.id);
        assert_eq!(loaded.status, "in_progress");
        let listed = list_runs(&conn, None).unwrap();
        assert!(listed.iter().any(|r| r.id == view.run.id));
    }

    fn temp_data() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("outrein-recipes-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn each_builtin_passes_validate() {
        let all = builtins();
        assert!(all.len() >= 5, "expected the starter set");
        for loaded in all {
            let report = validate_manifest(&loaded.manifest, &loaded.skills);
            assert!(report.ok, "{}: {:?}", loaded.manifest.id, report.issues);
            assert!(
                loaded
                    .manifest
                    .duration
                    .chars()
                    .all(|c| !c.is_ascii_digit())
            );
            for stage in &loaded.manifest.stages {
                assert!(
                    !stage
                        .label
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_digit()),
                    "{} stage label starts with a number",
                    stage.label
                );
            }
        }
    }

    #[test]
    fn duplicate_creates_fresh_id_and_valid_copy() {
        let dir = temp_data();
        let copy = duplicate_recipe(&dir, None, POETRY_ID).unwrap();
        assert_ne!(copy.id, POETRY_ID);
        assert!(copy.id.starts_with("user."));
        assert_eq!(copy.name, "Poetry Assistant copy");
        assert_eq!(copy.source, "user");
        assert!(copy.problem.is_none());
        let report = validate_id(&dir, None, &copy.id).unwrap();
        assert!(report.ok, "{:?}", report.issues);
        let listed = list_info(&dir, None);
        assert!(
            listed
                .iter()
                .any(|r| r.id == POETRY_ID && r.source == "builtin")
        );
        assert!(listed.iter().any(|r| r.id == copy.id && r.source == "user"));
        let again = duplicate_recipe(&dir, None, POETRY_ID).unwrap();
        assert_ne!(again.id, copy.id);
    }

    #[test]
    fn delete_refuses_builtins() {
        let conn = conn();
        let dir = temp_data();
        let err = delete_user_recipe(&conn, &dir, None, POETRY_ID, false).unwrap_err();
        assert!(err.to_string().contains("Built-in"));
        let copy = duplicate_recipe(&dir, None, POETRY_ID).unwrap();
        delete_user_recipe(&conn, &dir, None, &copy.id, false).unwrap();
        assert!(load(&dir, None, &copy.id).is_err());
        assert!(load(&dir, None, POETRY_ID).is_ok());
    }

    #[test]
    fn invalid_user_recipe_stays_visible() {
        let dir = temp_data();
        let folder = dir.join("recipes").join("broken-notes");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("recipe.json"), "{ not json").unwrap();
        let listed = list_info(&dir, None);
        let broken = listed
            .iter()
            .find(|r| r.source == "user" && r.problem.is_some())
            .expect("broken recipe listed");
        assert!(
            broken
                .problem
                .as_deref()
                .unwrap()
                .contains("could not be read")
        );
    }

    #[test]
    fn user_folder_cannot_shadow_a_builtin_id() {
        let dir = temp_data();
        let folder = dir.join("recipes").join("shadow");
        fs::create_dir_all(folder.join("prompts")).unwrap();
        fs::create_dir_all(folder.join("skills").join("intent")).unwrap();
        let mut poetry = builtin_poetry().manifest;
        poetry.name = "Shadow poetry".into();
        fs::write(
            folder.join("recipe.json"),
            serde_json::to_string_pretty(&poetry).unwrap(),
        )
        .unwrap();
        fs::write(folder.join("prompts/system.md"), "shadow").unwrap();
        fs::write(folder.join("skills/intent/SKILL.md"), "shadow").unwrap();
        let listed = list_info(&dir, None);
        let builtin = listed.iter().find(|r| r.id == POETRY_ID).unwrap();
        assert_eq!(builtin.source, "builtin");
        assert_eq!(builtin.name, "Poetry Assistant");
        assert!(
            listed
                .iter()
                .any(|r| r.problem.as_deref().is_some_and(|p| p.contains("built-in")))
        );
    }

    fn count(conn: &Connection, sql: &str, id: &str) -> i64 {
        conn.query_row(sql, params![id], |r| r.get(0)).unwrap()
    }

    #[test]
    fn delete_run_removes_conversation_stage_state_and_traces() {
        let conn = conn();
        let dir = temp_data();
        let view = start_run(
            &conn,
            &dir,
            POETRY_ID,
            "preview",
            json!({}),
            Some("ollama::test".into()),
            None,
            None,
        )
        .unwrap();
        let run_id = view.run.id.clone();
        let conv = view.run.conversation_id.clone();
        db::insert_message(&conn, &conv, "user", "A poem for a friend", None).unwrap();
        save_artifact(
            &conn,
            &run_id,
            "intent",
            "PoemIntent",
            &json!({ "summary": "for a friend" }),
        )
        .unwrap();
        save_revision(
            &conn,
            &run_id,
            "intent",
            "note",
            "kept",
            &json!({}),
            &json!({}),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO harness_traces (id, conversation_id, source, title, model, created_at, steps)
             VALUES ('tr1', ?1, 'chat', 'Poem', 'm', 't', '[]')",
            params![conv],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO usage (conversation_id, model, wall_ms, created_at) VALUES (?1, 'm', 1, 't')",
            params![conv],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO goals (id, conversation_id, body, created_at, updated_at) VALUES ('g1', ?1, '{}', 't', 't')",
            params![conv],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sleep_chats (chat_id, last_message_id, prefix_hash, summary, digested_at)
             VALUES (?1, 'm1', 'h', '', 't')",
            params![conv],
        )
        .unwrap();

        delete_run(&conn, Some(&dir), &run_id, false).unwrap();

        assert!(get_run(&conn, &run_id).is_err());
        assert!(!db::conversation_exists(&conn, &conv).unwrap());
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM messages WHERE conversation_id = ?1",
                &conv
            ),
            0
        );
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM recipe_stage_artifacts WHERE run_id = ?1",
                &run_id
            ),
            0
        );
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM recipe_revisions WHERE run_id = ?1",
                &run_id
            ),
            0
        );
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM harness_traces WHERE conversation_id = ?1",
                &conv
            ),
            0
        );
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM usage WHERE conversation_id = ?1",
                &conv
            ),
            0
        );
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM goals WHERE conversation_id = ?1",
                &conv
            ),
            0
        );
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM sleep_chats WHERE chat_id = ?1",
                &conv
            ),
            0
        );
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM recipe_runs WHERE id = ?1",
                &run_id
            ),
            0
        );
    }

    #[test]
    fn delete_run_leaves_workspace_files_unless_asked() {
        let conn = conn();
        let dir = temp_data();
        let workspace = dir.join("ws");
        fs::create_dir_all(&workspace).unwrap();
        let written = workspace.join("notes.md");
        fs::write(&written, "kept").unwrap();
        let view = start_run(
            &conn,
            &dir,
            "builtin.meeting-notes",
            "full",
            json!({}),
            Some("ollama::test".into()),
            None,
            None,
        )
        .unwrap();
        conn.execute(
            "UPDATE conversations SET workspace = ?2 WHERE id = ?1",
            params![view.run.conversation_id, workspace.to_string_lossy()],
        )
        .unwrap();
        crate::checkpoint::save(
            &conn,
            &view.run.conversation_id,
            "msg",
            "call",
            &crate::checkpoint::Snapshot {
                relative: "notes.md".into(),
                existed: false,
                bytes: None,
            },
        )
        .unwrap();

        delete_run(&conn, Some(&dir), &view.run.id, false).unwrap();
        assert!(written.is_file());

        let view = start_run(
            &conn,
            &dir,
            "builtin.meeting-notes",
            "full",
            json!({}),
            Some("ollama::test".into()),
            None,
            None,
        )
        .unwrap();
        conn.execute(
            "UPDATE conversations SET workspace = ?2 WHERE id = ?1",
            params![view.run.conversation_id, workspace.to_string_lossy()],
        )
        .unwrap();
        crate::checkpoint::save(
            &conn,
            &view.run.conversation_id,
            "msg",
            "call",
            &crate::checkpoint::Snapshot {
                relative: "notes.md".into(),
                existed: false,
                bytes: None,
            },
        )
        .unwrap();
        delete_run(&conn, Some(&dir), &view.run.id, true).unwrap();
        assert!(!written.exists());
    }

    #[test]
    fn delete_recipe_can_keep_runs_readable() {
        let conn = conn();
        let dir = temp_data();
        install_builtins(&conn).unwrap();
        let copy = duplicate_recipe(&dir, None, POETRY_ID).unwrap();
        let view = start_run(
            &conn,
            &dir,
            &copy.id,
            "full",
            json!({}),
            Some("ollama::test".into()),
            None,
            None,
        )
        .unwrap();
        delete_user_recipe(&conn, &dir, None, &copy.id, false).unwrap();
        assert!(load(&dir, None, &copy.id).is_err());
        let kept = run_view(&conn, &dir, &view.run.id).unwrap();
        assert_eq!(kept.run.id, view.run.id);
        assert_eq!(kept.recipe.id, copy.id);
        assert!(kept.recipe.problem.is_some());
    }

    #[test]
    fn hide_builtin_recipes_persists() {
        let conn = conn();
        hide_recipe(&conn, POETRY_ID).unwrap();
        assert_eq!(
            hidden_recipe_ids(&conn).unwrap(),
            vec![POETRY_ID.to_string()]
        );
        let err = hide_recipe(&conn, "user.nope").unwrap_err();
        assert!(err.to_string().contains("built-in"));
        unhide_recipe(&conn, POETRY_ID).unwrap();
        assert!(hidden_recipe_ids(&conn).unwrap().is_empty());
    }
}
