//! In-app recipe builder: one document that round-trips the on-disk folder
//! (`recipe.json`, `prompts/system.md`, `skills/*/SKILL.md`). Export and import
//! can reuse this shape later. Save writes the folder atomically. Nothing here
//! invents a second recipe format.

use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{AppError, AppResult};
use crate::ollama::ChatMessage;
use crate::recipes::{
    self, Panel, Parameter, Privacy, ProfileSpec, RecipeManifest, Stage, StageAction, Starter,
    StarterField, ToolsSpec, ValidationReport,
};

const DEFAULT_SYSTEM: &str = "You are helping with this recipe. Ask one or two short questions per turn. When a stage's work is done, call `save_stage_result`. If the person asks to skip ahead, call `skip_stage` with `to` set to the stage you will teach.";

const HARNESS_TOOLS: &[&str] = &["load_skill", "save_stage_result", "skip_stage"];

/// The builder's working copy of a recipe. Same fields the folder stores.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecipeDocument {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub duration: String,
    #[serde(default)]
    pub outcome: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub system_prompt: String,
    #[serde(default)]
    pub starters: Vec<Starter>,
    #[serde(default)]
    pub stages: Vec<DocumentStage>,
    #[serde(default)]
    pub tools_allow: Vec<String>,
    #[serde(default)]
    pub tools_ask: Vec<String>,
    #[serde(default)]
    pub tools_deterministic: Vec<String>,
    #[serde(default = "default_privacy")]
    pub privacy: Privacy,
    #[serde(default)]
    pub parameters: Vec<Parameter>,
    #[serde(default)]
    pub default_temperature: Option<f32>,
    #[serde(default)]
    pub recommended_min_ctx: Option<u32>,
    #[serde(default)]
    pub panel: Option<Panel>,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default = "default_author")]
    pub author: String,
}

fn default_privacy() -> Privacy {
    Privacy {
        local_only: true,
        allow_web: false,
        allow_shell: false,
        exclude_sleep: true,
        exclude_global_memory: true,
    }
}

fn default_version() -> String {
    "1.0.0".into()
}

fn default_author() -> String {
    "You".into()
}

/// A stage plus the Markdown the run loads for it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DocumentStage {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub needs: String,
    #[serde(default)]
    pub action: Option<StageAction>,
    #[serde(default)]
    pub chips: Vec<String>,
    #[serde(default)]
    pub skill: Option<String>,
    #[serde(default)]
    pub instructions: String,
    #[serde(default)]
    pub input_artifacts: Vec<String>,
    pub output_artifact: String,
    #[serde(default)]
    pub approval_gate: bool,
    #[serde(default)]
    pub preview_supported: bool,
}

/// A blank recipe with one stage, ready to edit. Not saved until Save.
pub fn blank_document() -> RecipeDocument {
    RecipeDocument {
        id: None,
        name: String::new(),
        icon: "recipe".into(),
        summary: String::new(),
        duration: String::new(),
        outcome: String::new(),
        description: String::new(),
        category: String::new(),
        system_prompt: DEFAULT_SYSTEM.into(),
        starters: vec![Starter {
            id: "begin".into(),
            label: "Begin".into(),
            promise: "Start this recipe.".into(),
            params: json!({}),
            fields: vec![],
            message: "Let's begin.".into(),
        }],
        stages: vec![DocumentStage {
            id: "start".into(),
            label: "Start".into(),
            summary: String::new(),
            needs: String::new(),
            action: Some(StageAction {
                label: "Continue".into(),
                kind: "focus".into(),
            }),
            chips: vec![],
            skill: Some("start".into()),
            instructions: default_skill("Start"),
            input_artifacts: vec![],
            output_artifact: "StartResult".into(),
            approval_gate: false,
            preview_supported: false,
        }],
        tools_allow: HARNESS_TOOLS.iter().map(|t| (*t).to_string()).collect(),
        tools_ask: vec![],
        tools_deterministic: vec![],
        privacy: default_privacy(),
        parameters: vec![],
        default_temperature: Some(0.5),
        recommended_min_ctx: Some(8192),
        panel: None,
        version: default_version(),
        author: default_author(),
    }
}

fn default_skill(label: &str) -> String {
    format!(
        "---\nname: {}\ndescription: Work through {label}.\n---\n\n# {label}\n\nAsk one or two short questions. When this stage's work is done, call `save_stage_result`.\n",
        recipes::slug_of(label)
    )
}

/// Tools a recipe may name, besides MCP tools written as `server__tool`.
pub fn known_tool_names() -> Vec<String> {
    let blank = recipes::RecipeManifest {
        schema_version: recipes::SCHEMA_VERSION,
        id: "user.blank".into(),
        name: "Blank".into(),
        version: "1".into(),
        author: "You".into(),
        category: String::new(),
        starter: false,
        description: String::new(),
        summary: String::new(),
        duration: String::new(),
        icon: String::new(),
        outcome: String::new(),
        privacy: default_privacy(),
        profile: ProfileSpec {
            system_prompt_file: "./prompts/system.md".into(),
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
        stages: vec![],
        panel: None,
    };
    let mut names: Vec<String> = recipes::known_tools(&blank).into_iter().collect();
    names.sort();
    names
}

pub fn load_document(data_dir: &Path, id: &str) -> AppResult<RecipeDocument> {
    let loaded = recipes::load(data_dir, None, id)?;
    match loaded.source.as_str() {
        "user" => {}
        "builtin" => {
            return Err(AppError::Other(
                "Built-in recipes stay read-only. Duplicate one to edit a copy.".into(),
            ));
        }
        "project" => {
            return Err(AppError::Other(
                "Project recipes stay read-only. Duplicate one to edit a copy.".into(),
            ));
        }
        other => {
            return Err(AppError::Other(format!(
                "Recipes from `{other}` cannot be edited here."
            )));
        }
    }
    Ok(document_from_loaded(&loaded))
}

fn document_from_loaded(loaded: &recipes::LoadedRecipe) -> RecipeDocument {
    let m = &loaded.manifest;
    let stages = m
        .stages
        .iter()
        .map(|stage| {
            let skill = stage
                .skill
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| stage.id.clone());
            let instructions = loaded
                .skills
                .iter()
                .find(|(name, _)| name == &skill)
                .map(|(_, body)| body.clone())
                .unwrap_or_default();
            DocumentStage {
                id: stage.id.clone(),
                label: stage.label.clone(),
                summary: stage.summary.clone(),
                needs: stage.needs.clone(),
                action: stage.action.clone(),
                chips: stage.chips.clone(),
                skill: Some(skill),
                instructions,
                input_artifacts: stage.input_artifacts.clone(),
                output_artifact: stage.output_artifact.clone(),
                approval_gate: stage.approval_gate,
                preview_supported: stage.preview_supported,
            }
        })
        .collect();
    RecipeDocument {
        id: Some(m.id.clone()),
        name: m.name.clone(),
        icon: m.icon.clone(),
        summary: m.summary.clone(),
        duration: m.duration.clone(),
        outcome: m.outcome.clone(),
        description: m.description.clone(),
        category: m.category.clone(),
        system_prompt: loaded.system_prompt.clone(),
        starters: m.starters.clone(),
        stages,
        tools_allow: m.tools.allow.clone(),
        tools_ask: m.tools.ask.clone(),
        tools_deterministic: m.tools.deterministic.clone(),
        privacy: m.privacy.clone(),
        parameters: m.parameters.clone(),
        default_temperature: m.profile.default_temperature,
        recommended_min_ctx: m.profile.recommended_min_ctx,
        panel: m.panel.clone(),
        version: if m.version.trim().is_empty() {
            default_version()
        } else {
            m.version.clone()
        },
        author: if m.author.trim().is_empty() {
            default_author()
        } else {
            m.author.clone()
        },
    }
}

fn normalize(doc: &RecipeDocument) -> RecipeDocument {
    let mut next = doc.clone();
    next.name = next.name.trim().to_string();
    if next.icon.trim().is_empty() {
        next.icon = "recipe".into();
    }
    if next.description.trim().is_empty() {
        next.description = if next.summary.trim().is_empty() {
            next.name.clone()
        } else {
            next.summary.clone()
        };
    }
    if next.system_prompt.trim().is_empty() {
        next.system_prompt = DEFAULT_SYSTEM.into();
    }
    if next.tools_allow.is_empty() {
        next.tools_allow = HARNESS_TOOLS.iter().map(|t| (*t).to_string()).collect();
    }
    for tool in HARNESS_TOOLS {
        if !next.tools_allow.iter().any(|t| t == tool) {
            next.tools_allow.push((*tool).into());
        }
    }
    if next.starters.is_empty() {
        next.starters = blank_document().starters;
    }
    let mut used_ids = std::collections::HashSet::new();
    for (index, stage) in next.stages.iter_mut().enumerate() {
        if stage.label.trim().is_empty() {
            stage.label = format!("Stage {}", index + 1);
        }
        if stage.id.trim().is_empty() {
            stage.id = recipes::slug_of(&stage.label).replace('-', "_");
        }
        let mut id = stage.id.clone();
        let mut n = 2;
        while !used_ids.insert(id.clone()) {
            id = format!("{}_{n}", stage.id);
            n += 1;
        }
        stage.id = id;
        let skill = stage
            .skill
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| recipes::slug_of(&stage.label));
        stage.skill = Some(skill);
        if stage.output_artifact.trim().is_empty() {
            stage.output_artifact = format!("{}Result", stage.id);
        }
        if stage.instructions.trim().is_empty() {
            stage.instructions = default_skill(&stage.label);
        }
    }
    for index in 1..next.stages.len() {
        if next.stages[index].input_artifacts.is_empty() {
            let previous = next.stages[index - 1].output_artifact.clone();
            next.stages[index].input_artifacts = vec![previous];
        }
    }
    next
}

fn manifest_of(doc: &RecipeDocument, id: &str) -> RecipeManifest {
    let skills: Vec<String> = doc
        .stages
        .iter()
        .filter_map(|s| s.skill.clone())
        .filter(|s| !s.is_empty())
        .collect();
    RecipeManifest {
        schema_version: recipes::SCHEMA_VERSION,
        id: id.into(),
        name: doc.name.clone(),
        version: doc.version.clone(),
        author: doc.author.clone(),
        category: doc.category.clone(),
        starter: false,
        description: doc.description.clone(),
        summary: doc.summary.clone(),
        duration: doc.duration.clone(),
        icon: doc.icon.clone(),
        outcome: doc.outcome.clone(),
        privacy: doc.privacy.clone(),
        profile: ProfileSpec {
            system_prompt_file: "./prompts/system.md".into(),
            default_temperature: doc.default_temperature,
            recommended_min_ctx: doc.recommended_min_ctx,
            skills,
        },
        parameters: doc.parameters.clone(),
        starters: doc.starters.clone(),
        tools: ToolsSpec {
            allow: doc.tools_allow.clone(),
            ask: doc.tools_ask.clone(),
            deterministic: doc.tools_deterministic.clone(),
        },
        stages: doc
            .stages
            .iter()
            .map(|stage| Stage {
                id: stage.id.clone(),
                label: stage.label.clone(),
                summary: stage.summary.clone(),
                needs: stage.needs.clone(),
                action: stage.action.clone(),
                chips: stage.chips.clone(),
                skill: stage.skill.clone(),
                input_artifacts: stage.input_artifacts.clone(),
                output_artifact: stage.output_artifact.clone(),
                approval_gate: stage.approval_gate,
                preview_supported: stage.preview_supported,
            })
            .collect(),
        panel: doc.panel.clone(),
    }
}

fn skills_of(doc: &RecipeDocument) -> Vec<(String, String)> {
    doc.stages
        .iter()
        .filter_map(|stage| {
            let name = stage.skill.clone().filter(|s| !s.trim().is_empty())?;
            Some((name, stage.instructions.clone()))
        })
        .collect()
}

/// Validate a document with the same checker saved recipes use. Does not write.
pub fn validate_document(doc: &RecipeDocument) -> ValidationReport {
    let ready = normalize(doc);
    let id = ready
        .id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "user.draft".into());
    let manifest = manifest_of(&ready, &id);
    recipes::validate_manifest(&manifest, &skills_of(&ready))
}

fn write_tree(dir: &Path, doc: &RecipeDocument, id: &str) -> AppResult<()> {
    fs::create_dir_all(dir.join("prompts")).map_err(|e| AppError::Other(e.to_string()))?;
    fs::create_dir_all(dir.join("skills")).map_err(|e| AppError::Other(e.to_string()))?;
    let manifest = manifest_of(doc, id);
    let json =
        serde_json::to_string_pretty(&manifest).map_err(|e| AppError::Other(e.to_string()))?;
    fs::write(dir.join("recipe.json"), json).map_err(|e| AppError::Other(e.to_string()))?;
    fs::write(dir.join("prompts/system.md"), &doc.system_prompt)
        .map_err(|e| AppError::Other(e.to_string()))?;
    let keep: std::collections::HashSet<String> =
        doc.stages.iter().filter_map(|s| s.skill.clone()).collect();
    if let Ok(entries) = fs::read_dir(dir.join("skills")) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if entry.path().is_dir() && !keep.contains(&name) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
    for stage in &doc.stages {
        let Some(skill) = stage.skill.as_ref().filter(|s| !s.trim().is_empty()) else {
            continue;
        };
        let folder = dir.join("skills").join(skill);
        fs::create_dir_all(&folder).map_err(|e| AppError::Other(e.to_string()))?;
        fs::write(folder.join("SKILL.md"), &stage.instructions)
            .map_err(|e| AppError::Other(e.to_string()))?;
    }
    Ok(())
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

/// Write `src` over `dest` by renaming, so a crash leaves either the old folder or the new one.
pub(crate) fn swap_into_place(src: &Path, dest: &Path) -> AppResult<()> {
    let parent = dest
        .parent()
        .ok_or_else(|| AppError::Other("recipe folder has no parent".into()))?;
    fs::create_dir_all(parent).map_err(|e| AppError::Other(e.to_string()))?;
    if dest.exists() {
        let bak = parent.join(format!(
            ".{}.bak-{}",
            dest.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "recipe".into()),
            uuid::Uuid::new_v4()
        ));
        fs::rename(dest, &bak).map_err(|e| AppError::Other(e.to_string()))?;
        match fs::rename(src, dest) {
            Ok(()) => {
                let _ = fs::remove_dir_all(&bak);
                Ok(())
            }
            Err(err) => {
                let _ = fs::rename(&bak, dest);
                Err(AppError::Other(err.to_string()))
            }
        }
    } else {
        fs::rename(src, dest).map_err(|e| AppError::Other(e.to_string()))
    }
}

pub(crate) fn leftover_temps(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') && (name.contains(".saving-") || name.contains(".bak-")) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Save a user recipe. Invalid documents are refused and the folder is left as it was.
pub fn save_document(data_dir: &Path, doc: &RecipeDocument) -> AppResult<recipes::RecipeInfo> {
    let ready = normalize(doc);
    let report = validate_document(&ready);
    if !report.ok {
        let plain = report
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
            .collect::<Vec<_>>()
            .join(" ");
        return Err(AppError::Other(if plain.is_empty() {
            "This recipe cannot be saved yet.".into()
        } else {
            plain
        }));
    }

    let recipes_dir = data_dir.join("recipes");
    fs::create_dir_all(&recipes_dir).map_err(|e| AppError::Other(e.to_string()))?;
    leftover_temps(&recipes_dir);

    let id = match ready.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(existing) => {
            if crate::recipe_builtins::is_builtin_id(existing) {
                return Err(AppError::Other(
                    "Built-in recipes stay read-only. Duplicate one to edit a copy.".into(),
                ));
            }
            let loaded = recipes::load(data_dir, None, existing)?;
            if loaded.source != "user" {
                return Err(AppError::Other(
                    "Only recipes you own can be saved from the builder.".into(),
                ));
            }
            existing.to_string()
        }
        None => recipes::fresh_user_id(data_dir, &ready.name),
    };

    let dest = recipes_dir.join(&id);
    let tmp = recipes_dir.join(format!(".{id}.saving-{}", uuid::Uuid::new_v4()));
    if dest.is_dir() {
        copy_dir(&dest, &tmp)?;
    }
    if let Err(err) = write_tree(&tmp, &ready, &id) {
        let _ = fs::remove_dir_all(&tmp);
        return Err(err);
    }
    if let Err(err) = swap_into_place(&tmp, &dest) {
        let _ = fs::remove_dir_all(&tmp);
        return Err(err);
    }
    leftover_temps(&recipes_dir);
    let loaded = recipes::load_folder(&dest, "user").map_err(AppError::Other)?;
    Ok(recipes::info_of(&loaded))
}

fn draft_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "name": { "type": "string" },
            "icon": { "type": "string" },
            "summary": { "type": "string" },
            "duration": { "type": "string" },
            "outcome": { "type": "string" },
            "description": { "type": "string" },
            "systemPrompt": { "type": "string" },
            "starters": { "type": "array" },
            "stages": { "type": "array" }
        },
        "required": ["name", "summary", "stages"]
    })
}

fn draft_prompt(description: &str) -> String {
    format!(
        "Draft a local guided recipe from this description. Reply with one JSON object only.\n\
         Fields: name, icon (one of recipe, poetry, notes, learn, review, letter), summary (one line), \
         duration (words, no digits), outcome, description, systemPrompt, starters (1 to 3: id, label, promise, message, fields), \
         stages (2 to 5: label, summary, needs, action label, chips, instructions).\n\
         Keep it calm and specific. Do not invent tools or code.\n\nDescription:\n{description}"
    )
}

fn text_field(value: &Value, keys: &[&str]) -> String {
    for key in keys {
        if let Some(s) = value.get(*key).and_then(|v| v.as_str()) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    String::new()
}

fn parse_draft(reply: &str) -> Option<RecipeDocument> {
    let value = crate::llmjson::extract(reply, &["name", "stages"])?;
    let name = text_field(&value, &["name"]);
    if name.is_empty() {
        return None;
    }
    let mut doc = blank_document();
    doc.name = name;
    let icon = text_field(&value, &["icon"]);
    if matches!(
        icon.as_str(),
        "recipe" | "poetry" | "notes" | "learn" | "review" | "letter"
    ) {
        doc.icon = icon;
    }
    doc.summary = text_field(&value, &["summary"]);
    doc.duration = text_field(&value, &["duration"]);
    doc.outcome = text_field(&value, &["outcome"]);
    doc.description = text_field(&value, &["description"]);
    let prompt = text_field(&value, &["systemPrompt", "system_prompt"]);
    if !prompt.is_empty() {
        doc.system_prompt = prompt;
    }
    if let Some(starters) = value.get("starters").and_then(|v| v.as_array()) {
        let parsed: Vec<Starter> = starters
            .iter()
            .take(3)
            .enumerate()
            .filter_map(|(i, item)| {
                let label = text_field(item, &["label"]);
                if label.is_empty() {
                    return None;
                }
                let id = {
                    let raw = text_field(item, &["id"]);
                    if raw.is_empty() {
                        recipes::slug_of(&label)
                    } else {
                        raw
                    }
                };
                let fields = item
                    .get("fields")
                    .and_then(|v| v.as_array())
                    .map(|fields| {
                        fields
                            .iter()
                            .filter_map(|field| {
                                let label = text_field(field, &["label"]);
                                if label.is_empty() {
                                    return None;
                                }
                                let key = {
                                    let raw = text_field(field, &["key"]);
                                    if raw.is_empty() {
                                        recipes::slug_of(&label).replace('-', "_")
                                    } else {
                                        raw
                                    }
                                };
                                let kind = text_field(field, &["type", "kind"]);
                                let kind = match kind.as_str() {
                                    "textarea" | "chips" => kind,
                                    _ => "text".into(),
                                };
                                let options = field
                                    .get("options")
                                    .and_then(|v| v.as_array())
                                    .map(|opts| {
                                        opts.iter()
                                            .filter_map(|o| o.as_str().map(|s| s.to_string()))
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                Some(StarterField {
                                    key,
                                    label,
                                    kind,
                                    options,
                                    placeholder: {
                                        let p = text_field(field, &["placeholder"]);
                                        if p.is_empty() { None } else { Some(p) }
                                    },
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Some(Starter {
                    id: if id.is_empty() {
                        format!("start-{}", i + 1)
                    } else {
                        id
                    },
                    label,
                    promise: text_field(item, &["promise"]),
                    params: item.get("params").cloned().unwrap_or_else(|| json!({})),
                    fields,
                    message: {
                        let m = text_field(item, &["message"]);
                        if m.is_empty() {
                            "Let's begin.".into()
                        } else {
                            m
                        }
                    },
                })
            })
            .collect();
        if !parsed.is_empty() {
            doc.starters = parsed;
        }
    }
    if let Some(stages) = value.get("stages").and_then(|v| v.as_array()) {
        let parsed: Vec<DocumentStage> = stages
            .iter()
            .take(6)
            .enumerate()
            .filter_map(|(i, item)| {
                let label = text_field(item, &["label", "name"]);
                if label.is_empty() {
                    return None;
                }
                let id = {
                    let raw = text_field(item, &["id"]);
                    if raw.is_empty() {
                        recipes::slug_of(&label).replace('-', "_")
                    } else {
                        raw
                    }
                };
                let chips = item
                    .get("chips")
                    .and_then(|v| v.as_array())
                    .map(|c| {
                        c.iter()
                            .filter_map(|o| o.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let action_label = text_field(item, &["action"]);
                let action_label = if action_label.is_empty() {
                    item.get("action")
                        .and_then(|a| a.get("label"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Continue")
                        .to_string()
                } else {
                    action_label
                };
                let instructions = text_field(item, &["instructions", "skill"]);
                Some(DocumentStage {
                    id: id.clone(),
                    label: label.clone(),
                    summary: text_field(item, &["summary"]),
                    needs: text_field(item, &["needs"]),
                    action: Some(StageAction {
                        label: action_label,
                        kind: "focus".into(),
                    }),
                    chips,
                    skill: Some(recipes::slug_of(&label)),
                    instructions: if instructions.is_empty() {
                        default_skill(&label)
                    } else {
                        instructions
                    },
                    input_artifacts: vec![],
                    output_artifact: format!("Stage{}Result", i + 1),
                    approval_gate: item
                        .get("approvalGate")
                        .or_else(|| item.get("approval_gate"))
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    preview_supported: false,
                })
            })
            .collect();
        if !parsed.is_empty() {
            doc.stages = parsed;
        }
    }
    Some(normalize(&doc))
}

async fn ask_model(
    client: &crate::backend::Client,
    name: &str,
    messages: &[ChatMessage],
    num_ctx: u32,
) -> AppResult<String> {
    let budget = crate::llmjson::budget(1400);
    let mut params = crate::context::GenParams {
        temperature: Some(0.3),
        think: Some(false),
        num_predict: Some(budget),
        max_tokens: budget,
        num_ctx,
        logprobs: false,
        format: Some(crate::llmjson::format_for(Some(&draft_schema()))),
        ..crate::context::GenParams::default()
    };
    let mut tried_plain = false;
    loop {
        let cancel = AtomicBool::new(false);
        let mut text = String::new();
        let result = client
            .chat_stream(name, messages, None, &params, &cancel, |chunk| {
                if let Some(m) = chunk.message {
                    text.push_str(&m.content);
                }
                Ok(())
            })
            .await;
        match result {
            Ok(()) => return Ok(text),
            Err(_) if !tried_plain && params.format.is_some() => {
                params.format = None;
                tried_plain = true;
            }
            Err(e) => {
                return Err(AppError::Other(format!("The model did not answer: {e}")));
            }
        }
    }
}

/// Ask the current local model to draft a recipe. Nothing is saved.
pub async fn draft_from_description(
    state: &crate::AppState,
    description: &str,
    model_key: &str,
) -> AppResult<RecipeDocument> {
    let description = description.trim();
    if description.is_empty() {
        return Err(AppError::Other(
            "Write a sentence about the recipe first.".into(),
        ));
    }
    if model_key.trim().is_empty() || model_key.ends_with("::") {
        return Err(AppError::Other(
            "No model is running. Start one, then try again.".into(),
        ));
    }
    let (client, name) = state
        .client_for(model_key)
        .map_err(|_| AppError::Other("No model is running. Start one, then try again.".into()))?;
    let num_ctx = crate::effective_prefs(state, model_key)
        .await
        .map(|p| p.num_ctx)
        .unwrap_or(8192);
    let first = ChatMessage::text("user", draft_prompt(description));
    let reply = ask_model(&client, &name, std::slice::from_ref(&first), num_ctx).await?;
    if let Some(doc) = parse_draft(&reply) {
        return Ok(doc);
    }
    let said = crate::llmjson::strip_reasoning(&reply);
    let said: String = said.chars().take(4_000).collect();
    let repaired = ask_model(
        &client,
        &name,
        &[
            first,
            ChatMessage::text("assistant", said),
            ChatMessage::text(
                "user",
                crate::llmjson::repair_prompt(
                    r#"{"name":"Garden notes","summary":"Keep a quiet garden log.","stages":[{"label":"Notice","summary":"Say what you saw."}]}"#,
                ),
            ),
        ],
        num_ctx,
    )
    .await?;
    parse_draft(&repaired).ok_or_else(|| {
        AppError::Other(
            "The model did not draft a recipe. Edit the form yourself, or try again.".into(),
        )
    })
}

/// True when a recipes folder still has a leftover temp from a crash.
#[cfg(test)]
fn temp_leftovers(data_dir: &Path) -> Vec<std::path::PathBuf> {
    let root = data_dir.join("recipes");
    let Ok(entries) = fs::read_dir(root) else {
        return vec![];
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .map(|n| {
                    let name = n.to_string_lossy();
                    name.starts_with('.') && (name.contains(".saving-") || name.contains(".bak-"))
                })
                .unwrap_or(false)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipes;
    use std::path::PathBuf;

    fn temp_data() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("outrein-builder-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn filled() -> RecipeDocument {
        let mut doc = blank_document();
        doc.name = "Garden notes".into();
        doc.summary = "Keep a quiet log of the garden.".into();
        doc.duration = "A short sitting".into();
        doc.outcome = "A note of what changed and what to do next.".into();
        doc.icon = "notes".into();
        doc.stages = vec![
            DocumentStage {
                id: "notice".into(),
                label: "Notice".into(),
                summary: "Say what you saw today.".into(),
                needs: "Tell me what changed in the garden.".into(),
                action: Some(StageAction {
                    label: "Share a note".into(),
                    kind: "focus".into(),
                }),
                chips: vec!["The soil is dry".into()],
                skill: Some("notice".into()),
                instructions: default_skill("Notice"),
                input_artifacts: vec![],
                output_artifact: "GardenNotice".into(),
                approval_gate: false,
                preview_supported: false,
            },
            DocumentStage {
                id: "next".into(),
                label: "Next".into(),
                summary: "Choose one thing to do next.".into(),
                needs: "Pick one next step.".into(),
                action: Some(StageAction {
                    label: "Choose a step".into(),
                    kind: "focus".into(),
                }),
                chips: vec![],
                skill: Some("next".into()),
                instructions: default_skill("Next"),
                input_artifacts: vec!["GardenNotice".into()],
                output_artifact: "GardenNext".into(),
                approval_gate: true,
                preview_supported: false,
            },
        ];
        doc
    }

    #[test]
    fn save_then_load_round_trips_the_folder() {
        let dir = temp_data();
        let saved = save_document(&dir, &filled()).unwrap();
        assert!(saved.id.starts_with("user."));
        assert_eq!(saved.name, "Garden notes");
        assert_eq!(saved.source, "user");
        assert!(saved.problem.is_none());
        let loaded = load_document(&dir, &saved.id).unwrap();
        assert_eq!(loaded.name, "Garden notes");
        assert_eq!(loaded.summary, "Keep a quiet log of the garden.");
        assert_eq!(loaded.stages.len(), 2);
        assert_eq!(loaded.stages[0].label, "Notice");
        assert!(loaded.stages[0].instructions.contains("Notice"));
        assert_eq!(loaded.starters[0].label, "Begin");
        let report = recipes::validate_id(&dir, None, &saved.id).unwrap();
        assert!(report.ok, "{:?}", report.issues);
        let listed = recipes::list_info(&dir, None);
        assert!(
            listed
                .iter()
                .any(|r| r.id == saved.id && r.source == "user")
        );
        let started = recipes::start_run(
            &crate::db::open_in_memory().unwrap(),
            &dir,
            &saved.id,
            "full",
            json!({}),
            None,
            None,
            None,
        );
        assert!(started.is_ok(), "{:?}", started.err());
    }

    #[test]
    fn invalid_save_leaves_the_folder_untouched() {
        let dir = temp_data();
        let saved = save_document(&dir, &filled()).unwrap();
        let folder = dir.join("recipes").join(&saved.id);
        let before = fs::read_to_string(folder.join("recipe.json")).unwrap();
        let mut broken = load_document(&dir, &saved.id).unwrap();
        broken.name = String::new();
        broken.stages.clear();
        let err = save_document(&dir, &broken).unwrap_err();
        assert!(err.to_string().contains("name") || err.to_string().contains("stage"));
        let after = fs::read_to_string(folder.join("recipe.json")).unwrap();
        assert_eq!(before, after);
        assert!(temp_leftovers(&dir).is_empty());
    }

    #[test]
    fn update_replaces_the_folder_atomically() {
        let dir = temp_data();
        let saved = save_document(&dir, &filled()).unwrap();
        let mut next = load_document(&dir, &saved.id).unwrap();
        next.summary = "A quieter garden log.".into();
        next.stages[0].needs = "What did you notice this morning?".into();
        let again = save_document(&dir, &next).unwrap();
        assert_eq!(again.id, saved.id);
        let loaded = load_document(&dir, &saved.id).unwrap();
        assert_eq!(loaded.summary, "A quieter garden log.");
        assert_eq!(loaded.stages[0].needs, "What did you notice this morning?");
        assert!(temp_leftovers(&dir).is_empty());
        let folder = dir.join("recipes").join(&saved.id);
        assert!(folder.join("recipe.json").is_file());
        assert!(folder.join("prompts/system.md").is_file());
        assert!(folder.join("skills/notice/SKILL.md").is_file());
    }

    #[test]
    fn validate_document_uses_the_same_checker() {
        let mut doc = filled();
        doc.stages[1].input_artifacts = vec!["Missing".into()];
        let report = validate_document(&doc);
        assert!(!report.ok);
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.field.contains("inputArtifacts") && !i.plain.is_empty())
        );
        doc = filled();
        doc.privacy.allow_web = true;
        let report = validate_document(&doc);
        assert!(!report.ok);
        assert!(report.issues.iter().any(|i| i.field == "privacy"));
    }

    #[test]
    fn builtins_cannot_be_loaded_for_edit() {
        let dir = temp_data();
        let err = load_document(&dir, recipes::POETRY_ID).unwrap_err();
        assert!(err.to_string().contains("read-only"));
    }

    #[test]
    fn parse_draft_fills_a_document_without_saving() {
        let reply = r#"{"name":"Trip packing","icon":"notes","summary":"Pack without forgetting the quiet things.","duration":"A short sitting","outcome":"A list you can use.","stages":[{"label":"Gather","summary":"Name the trip.","needs":"Where are you going?","instructions":"Ask where they are going."},{"label":"Pack","summary":"Build the list.","needs":"Read the list."}]}"#;
        let doc = parse_draft(reply).expect("draft");
        assert_eq!(doc.name, "Trip packing");
        assert_eq!(doc.stages.len(), 2);
        assert!(doc.id.is_none());
        let report = validate_document(&doc);
        assert!(report.ok, "{:?}", report.issues);
    }
}
