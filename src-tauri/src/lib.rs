mod activity;
mod activity_log;
mod agent;
pub mod art;
mod attach;
mod auto;
mod awake;
mod backend;
mod backup;
mod bakeoff;
mod board;
mod branches;
mod brief;
mod budget;
mod cards;
mod catalog;
mod changeset;
mod charter;
mod checkpoint;
mod claudehooks;
mod cli_install;
mod compact;
mod companion;
mod completion;
mod computer;
mod connect;
mod context;
mod cost;
mod db;
mod desk;
mod diff;
mod disk;
mod dreammap;
mod dreams;
mod error;
mod facts;
mod failures;
mod fingerprint;
mod firstrun;
mod fitness;
mod folders;
mod fork;
mod gguf;
mod git;
mod gitops;
mod goal;
mod goalfolder;
mod grounding;
mod guard;
mod guide;
mod handoff;
pub mod headless;
mod help;
mod hooks;
mod hosted;
mod huggingface;
mod ignore;
mod imageengine;
mod imagegen;
mod imagemodels;
mod imageops;
mod imagereview;
mod import;
mod index;
mod jobs;
mod kitrun;
mod kits;
mod kittest;
mod knowledge;
mod lab;
mod lessons;
mod library;
mod lineage;
mod links;
mod listen;
pub mod llamaengine;
mod llamamodels;
mod llmjson;
mod localmodels;
mod loopback;
mod maker;
mod marketplace;
mod mcp;
mod memory;
mod mentions;
mod menu;
mod menubar;
mod modelhub;
mod modelslocation;
mod modelstore;
mod news;
mod nextstep;
mod night;
mod ollama;
mod openai;
mod packs;
mod phone;
mod place;
mod plan;
mod plugins;
mod poetry;
mod predict;
mod probes;
mod profiles;
mod projects;
mod prompt_tools;
mod prosody;
mod prove;
mod quickask;
mod ratchet;
mod ratchet_backlog;
mod ratchet_learning;
mod ratchet_log;
mod ratchet_project;
mod recall;
mod recipe_builder;
mod recipe_builtins;
pub mod recipe_gallery;
pub mod recipe_share;
pub mod recipes;
mod recommended;
mod releases;
pub mod rename;
mod repo_map;
mod repro;
mod roost;
mod status;
/// Embedded Roost persistence API; this does not register any IPC commands.
pub use roost::store as roost_store;
mod roster;
mod router;
mod rules;
mod runtime;
mod savedtext;
mod scratch;
mod search;
mod secrets;
mod seen;
mod selfcheck;
mod shelf;
mod shortname;
mod skillpacks;
mod skills;
mod sleep;
mod sleepwhen;
mod speak;
mod starters;
mod steplimit;
mod subagent;
mod synthesis;
mod tables;
mod talktime;
mod talkvoice;
mod tauri_events;
mod telemetry;
#[cfg(all(test, unix))]
mod testscript;
mod think;
mod threads;
mod tokens;
mod toolpick;
mod tools;
mod trace;
mod transcript;
pub mod tui;
mod tuning;
mod updater;
mod usage;
mod verify;
mod vetting;
mod vision;
mod websearch;
mod wiki;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{Emitter, Manager, State};

use agent::{ChatEvent, Decision, Pending};
use db::{Conversation, Message};
use error::{AppError, AppResult};
use tools::Permission;

/// When a context window was measured, the window chosen, and the model's own limit.
type CtxWindowEntry = (std::time::Instant, (u32, Option<u32>));

pub struct AppState {
    db: Mutex<Connection>,
    http: reqwest::Client,
    /// Cancel flags for in-flight runs, keyed by conversation id.
    running: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// Tool calls waiting for approval, keyed by call id.
    pending: Mutex<HashMap<String, Pending>>,
    /// Changeset reviews the agent loop is waiting on, keyed by changeset id.
    reviews: Mutex<HashMap<String, agent::ReviewWait>>,
    /// Plans the agent loop is waiting on, keyed by plan id.
    plans: Mutex<HashMap<String, plan::PlanWait>>,
    mcp: mcp::McpManager,
    /// Application support directory. Probe files the user adds live in `probes/`.
    data_dir: PathBuf,
    /// Harness timelines being recorded, keyed by conversation id.
    trace_logs: Mutex<HashMap<String, trace::Builder>>,
    /// Ollama capabilities per model key, so vision checks ask `/api/show` once.
    vision_caps: Mutex<HashMap<String, Vec<String>>>,
    /// The automatic context window per model key, and the model's own
    /// limit. Cached for one minute and refreshed with the model catalog.
    ctx_windows: Mutex<HashMap<String, CtxWindowEntry>>,
    /// Images an image tool made, keyed by tool call id, until the call's
    /// result message is saved.
    tool_images: Mutex<HashMap<String, Vec<String>>>,
    /// The built-in image engine's helper process, started on demand.
    image_engine: imageengine::ImageEngine,
    /// Stops a running engine setup or model download.
    engine_cancel: Arc<AtomicBool>,
    /// Stops a backup, a check or a restore.
    backup_cancel: AtomicBool,
    /// Tells other processes that this one uses the data folder.
    _in_use: Option<std::fs::File>,
}

impl AppState {
    /// Opens the database and folders under the app data directory. The window
    /// and the headless runner both start here, so they share one store.
    pub(crate) fn open(dir: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        // A restore or a fresh start waits for this moment, before anything is
        // open. A command in a terminal leaves it to the app when it's busy.
        if activity::is_terminal() {
            backup::switch::settle(&dir, std::time::Duration::ZERO, false);
        } else {
            backup::switch::settle(&dir, backup::switch::PATIENCE, true);
        }
        std::fs::create_dir_all(&dir)?;
        let in_use = backup::switch::hold(&dir);
        secrets::open_scope(&dir);
        folders::set_app_data_dir(&dir);
        llamaengine::init(&dir);
        rename::rename_db(&dir)?;
        let conn = db::open(&dir.join(rename::DB_FILE))?;
        modelslocation::load(&dir, &conn)?;
        let _ = recipes::install_builtins(&conn);
        let _ = profiles::install_starters(&conn);
        // A command in a terminal shares this store with the app. Recovering
        // there would mark the app's live jobs as stopped by a quit.
        if !activity::is_terminal() {
            let data = dir.clone();
            let _ = jobs::recover(&conn);
            let _ = activity_log::recover(&conn, |id| activity::terminal_held(&data, id));
        }
        let _ = std::fs::create_dir_all(dir.join("probes"));
        let _ = std::fs::create_dir_all(dir.join("recipes"));
        Ok(AppState {
            db: Mutex::new(conn),
            http: reqwest::Client::builder()
                .user_agent(concat!("Outrein/", env!("CARGO_PKG_VERSION")))
                .build()?,
            running: Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
            reviews: Mutex::new(HashMap::new()),
            plans: Mutex::new(HashMap::new()),
            mcp: mcp::McpManager::default(),
            image_engine: imageengine::ImageEngine::new(&dir),
            engine_cancel: Arc::new(AtomicBool::new(false)),
            backup_cancel: AtomicBool::new(false),
            _in_use: in_use,
            data_dir: dir,
            trace_logs: Mutex::new(HashMap::new()),
            vision_caps: Mutex::new(HashMap::new()),
            ctx_windows: Mutex::new(HashMap::new()),
            tool_images: Mutex::new(HashMap::new()),
        })
    }

    /// Resolves a `backend::model` key to a client and the backend's own model name.
    pub(crate) fn client_for(&self, model_key: &str) -> AppResult<(backend::Client, String)> {
        let (cfg, name) = self.server_of(model_key)?;
        place::check(&cfg, &name)?;
        Ok((backend::Client::for_config(&cfg), name))
    }

    /// Like [`Self::client_for`], to ask the server about the model. It doesn't
    /// check that a chat may be sent there, so never send one with it.
    pub(crate) fn client_about(&self, model_key: &str) -> AppResult<(backend::Client, String)> {
        let (cfg, name) = self.server_of(model_key)?;
        Ok((backend::Client::for_config(&cfg), name))
    }

    /// Stops work that goes on without a person before it starts, when its
    /// model is in the cloud.
    pub(crate) fn check_place(&self, model_key: &str) -> AppResult<()> {
        // A server that is gone isn't a matter of place. The run says so itself.
        match self.server_of(model_key) {
            Ok((cfg, name)) => place::check(&cfg, &name),
            Err(_) => Ok(()),
        }
    }

    fn server_of(&self, model_key: &str) -> AppResult<(backend::BackendConfig, String)> {
        let (id, name) = backend::split_key(model_key);
        let cfg = backend::load(&self.db.lock().unwrap())?
            .into_iter()
            .find(|c| c.id == id)
            .ok_or_else(|| AppError::Other(format!("no backend named `{id}`; check Settings")))?;
        Ok((cfg, name.to_string()))
    }
}

#[tauri::command]
async fn list_models(state: State<'_, AppState>) -> AppResult<backend::ModelList> {
    models_with_runtime(&state).await
}

pub(crate) async fn models_with_runtime(state: &AppState) -> AppResult<backend::ModelList> {
    models_within(state, std::time::Duration::from_secs(12)).await
}

/// The models of every server that answers in time. The others are listed as
/// unreachable, so one slow server never holds up a message for long.
pub(crate) async fn models_within(
    state: &AppState,
    limit: std::time::Duration,
) -> AppResult<backend::ModelList> {
    let configs = backend::load(&state.db.lock().unwrap())?;
    let budget = {
        let conn = state.db.lock().unwrap();
        let prefs = db::runtime_prefs(&conn)?;
        ollama::effective_budget_bytes(&prefs.vram_budget)
    };
    let ollama: Vec<backend::BackendConfig> = configs
        .iter()
        .filter(|c| c.enabled && c.kind == backend::Kind::Ollama)
        .cloned()
        .collect();
    let ollama_ids: std::collections::HashSet<String> =
        ollama.iter().map(|c| c.id.clone()).collect();
    let refreshed_ids: Vec<_> = configs
        .iter()
        .filter(|c| c.enabled)
        .map(|c| c.id.clone())
        .collect();
    let (mut list, groups) = tokio::join!(
        backend::list_within(configs.clone(), limit),
        futures_util::future::join_all(ollama.into_iter().map(|cfg| async move {
            match tokio::time::timeout(limit, ollama::Ollama::new(&cfg.base_url).ps()).await {
                Ok(Ok(models)) => models
                    .into_iter()
                    .map(|model| (cfg.id.clone(), model))
                    .collect::<Vec<_>>(),
                _ => Vec::new(),
            }
        }))
    );
    let running: Vec<_> = groups.into_iter().flatten().collect();
    backend::annotate_runtime(&mut list, &ollama_ids, &running, budget);
    let on_this_mac: std::collections::HashSet<String> = configs
        .iter()
        .filter(|c| c.is_on_this_mac())
        .map(|c| c.id.clone())
        .collect();
    let conn = state.db.lock().unwrap();
    let memory = roster::memory()
        .filter(|_| db::runtime_prefs(&conn).is_ok_and(|p| ollama::is_auto_budget(&p.vram_budget)));
    roster::correct_fit(&conn, &mut list, &on_this_mac, budget, memory)?;
    drop(conn);
    let mut windows = state.ctx_windows.lock().unwrap();
    windows.retain(|key, _| {
        !refreshed_ids
            .iter()
            .any(|id| id == backend::split_key(key).0)
    });
    for model in &list.models {
        if let Some(max) = model.capabilities.context_length {
            windows.insert(
                model.key.clone(),
                (
                    std::time::Instant::now(),
                    (max.min(context::MAX_NUM_CTX), Some(max)),
                ),
            );
        }
    }
    Ok(list)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RuntimeSettings {
    vram_budget: String,
    keep_alive: String,
    /// Gigabytes seen on this machine, when auto-detect could see a GPU or unified memory.
    detected_vram_gb: Option<f64>,
    embedding_model: String,
    /// Whether the Seatbelt toggle is on. On macOS that is the default.
    shell_sandbox: bool,
    /// True only when `sandbox-exec` will actually wrap the command.
    shell_sandbox_active: bool,
    shell_sandbox_note: String,
    /// When on, chat requests ask for token log probabilities.
    token_lens: bool,
    /// Watts typed in Settings. Empty means the automatic choice.
    power_watts: String,
    power_watts_effective: f64,
    /// `measured` or `estimated`.
    power_source: String,
    power_detail: String,
    power_chip: String,
    usd_per_kwh: f64,
    prices: cost::PriceTable,
    prices_custom: bool,
}

fn shell_policy(prefs: &db::RuntimePrefs) -> tools::ShellPolicy {
    tools::ShellPolicy::from_setting(match prefs.shell_sandbox.trim() {
        "" => None,
        other => Some(other),
    })
}

fn runtime_settings_view(conn: &Connection, prefs: &db::RuntimePrefs) -> RuntimeSettings {
    let shell = shell_policy(prefs);
    let cost_ctx = cost::context_from_conn(conn);
    let power_watts = db::get_setting(conn, cost::SETTING_POWER_WATTS)
        .ok()
        .flatten()
        .unwrap_or_default();
    RuntimeSettings {
        vram_budget: prefs.vram_budget.clone(),
        keep_alive: prefs.keep_alive.clone(),
        detected_vram_gb: ollama::detect_vram_bytes().map(ollama::bytes_to_gb),
        embedding_model: prefs.embedding_model.clone(),
        shell_sandbox: shell.enabled,
        shell_sandbox_active: matches!(shell.resolve(), tools::SandboxStatus::Active),
        shell_sandbox_note: shell.card_note(),
        token_lens: db::token_lens_enabled(&prefs.token_lens),
        power_watts,
        power_watts_effective: cost_ctx.power.watts,
        power_source: cost_ctx.power.source,
        power_detail: cost_ctx.power.detail,
        power_chip: cost_ctx.power.chip,
        usd_per_kwh: cost_ctx.usd_per_kwh,
        prices: cost_ctx.prices,
        prices_custom: cost::price_table_is_custom(conn),
    }
}

#[tauri::command]
fn get_runtime_settings(state: State<'_, AppState>) -> AppResult<RuntimeSettings> {
    let conn = state.db.lock().unwrap();
    let prefs = db::runtime_prefs(&conn)?;
    Ok(runtime_settings_view(&conn, &prefs))
}

#[tauri::command]
fn set_runtime_settings(
    state: State<'_, AppState>,
    vram_budget: String,
    keep_alive: String,
    embedding_model: String,
    shell_sandbox: bool,
    token_lens: bool,
) -> AppResult<RuntimeSettings> {
    let vram_budget = vram_budget.trim().to_string();
    let keep_alive = keep_alive.trim().to_string();
    let embedding_model = embedding_model.trim().to_string();
    ollama::validate_vram_budget(&vram_budget).map_err(AppError::Other)?;
    ollama::validate_keep_alive(&keep_alive).map_err(AppError::Other)?;
    ollama::validate_embedding_model(&embedding_model).map_err(AppError::Other)?;
    let prefs = db::RuntimePrefs {
        vram_budget,
        keep_alive,
        embedding_model,
        shell_sandbox: if shell_sandbox { "on" } else { "off" }.into(),
        token_lens: if token_lens { "on" } else { "off" }.into(),
    };
    let conn = state.db.lock().unwrap();
    db::set_runtime_prefs(&conn, &prefs)?;
    Ok(runtime_settings_view(&conn, &prefs))
}

#[tauri::command]
fn set_cost_settings(
    state: State<'_, AppState>,
    watts: String,
    usd_per_kwh: String,
    prices_json: String,
) -> AppResult<RuntimeSettings> {
    let conn = state.db.lock().unwrap();
    cost::set_cost_settings(&conn, &watts, &usd_per_kwh, &prices_json).map_err(AppError::Other)?;
    let prefs = db::runtime_prefs(&conn)?;
    Ok(runtime_settings_view(&conn, &prefs))
}

#[tauri::command]
fn refresh_power_reading(state: State<'_, AppState>) -> AppResult<RuntimeSettings> {
    let conn = state.db.lock().unwrap();
    cost::refresh_power(&conn)?;
    let prefs = db::runtime_prefs(&conn)?;
    Ok(runtime_settings_view(&conn, &prefs))
}

#[tauri::command]
fn list_lessons(state: State<'_, AppState>) -> AppResult<lessons::Catalog> {
    lessons::catalog(&state.db.lock().unwrap())
}

#[tauri::command]
fn save_lesson_progress(
    state: State<'_, AppState>,
    lesson_id: String,
    step: u32,
    completed: bool,
    answers: std::collections::BTreeMap<String, String>,
) -> AppResult<lessons::Progress> {
    lessons::save_progress(
        &state.db.lock().unwrap(),
        &lesson_id,
        step,
        completed,
        answers,
    )
}

/// Stores the turn that starts at this user message, so it can be sent again
/// (edit or retry). Returns the anchor the versions hang off.
#[tauri::command]
fn branch_turn(
    state: State<'_, AppState>,
    conversation_id: String,
    message_id: String,
) -> AppResult<String> {
    if state.running.lock().unwrap().contains_key(&conversation_id) {
        return Err(AppError::Other(
            "Stop the reply before editing or retrying.".into(),
        ));
    }
    let conn = state.db.lock().unwrap();
    branches::branch_at(&conn, &conversation_id, &message_id)
}

#[tauri::command]
async fn switch_version(
    app: tauri::AppHandle,
    conversation_id: String,
    branch_id: String,
) -> AppResult<Vec<db::Message>> {
    on_worker(app, move |state| {
        if state.running.lock().unwrap().contains_key(&conversation_id) {
            return Err(AppError::Other(
                "Stop the reply before switching versions.".into(),
            ));
        }
        let conn = state.db.lock().unwrap();
        branches::switch_to(&conn, &conversation_id, &branch_id)?;
        db::recover_interrupted_tools(&conn, &conversation_id)?;
        db::list_messages(&conn, &conversation_id)
    })
    .await
}

#[tauri::command]
async fn turn_versions(
    app: tauri::AppHandle,
    conversation_id: String,
) -> AppResult<Vec<branches::TurnVersions>> {
    on_worker(app, move |state| {
        let conn = state.db.lock().unwrap();
        branches::versions(&conn, &conversation_id)
    })
    .await
}

/// A new chat holding this chat up to and including one message.
#[tauri::command]
fn branch_chat(
    state: State<'_, AppState>,
    conversation_id: String,
    message_id: String,
) -> AppResult<Conversation> {
    let conn = state.db.lock().unwrap();
    branches::copy_to_new_chat(&conn, &conversation_id, &message_id)
}

#[tauri::command]
fn get_ui_lab(state: State<'_, AppState>) -> AppResult<bool> {
    let conn = state.db.lock().unwrap();
    db::ui_lab(&conn)
}

#[tauri::command]
fn set_ui_lab(app: tauri::AppHandle, state: State<'_, AppState>, enabled: bool) -> AppResult<bool> {
    {
        let conn = state.db.lock().unwrap();
        db::set_setting(
            &conn,
            db::SETTING_UI_LAB,
            if enabled { "on" } else { "off" },
        )?;
    }
    menu::refresh(&app, enabled).map_err(|err| AppError::Other(err.to_string()))?;
    Ok(enabled)
}

#[tauri::command]
fn set_shell_sandbox(state: State<'_, AppState>, enabled: bool) -> AppResult<RuntimeSettings> {
    let conn = state.db.lock().unwrap();
    db::set_setting(
        &conn,
        db::SETTING_SHELL_SANDBOX,
        if enabled { "on" } else { "off" },
    )?;
    let prefs = db::runtime_prefs(&conn)?;
    Ok(runtime_settings_view(&conn, &prefs))
}

#[tauri::command]
async fn list_embedding_models(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    let base = {
        let conn = state.db.lock().unwrap();
        index::ollama_base_url(&conn).map_err(AppError::Other)?
    };
    ollama::Ollama::new(&base).embedding_models().await
}

#[tauri::command]
fn index_status(state: State<'_, AppState>, workspace: String) -> AppResult<index::IndexStatus> {
    let path = std::path::PathBuf::from(&workspace);
    let conn = state.db.lock().unwrap();
    let key = index::workspace_key(&path).map_err(AppError::Other)?;
    let model = db::get_setting(&conn, db::SETTING_EMBEDDING_MODEL)?.unwrap_or_default();
    index::status(&conn, &key, model.trim())
}

#[tauri::command]
async fn index_workspace(
    state: State<'_, AppState>,
    workspace: String,
) -> AppResult<index::IndexStatus> {
    let path = std::path::PathBuf::from(&workspace);
    let (base, saved) = {
        let conn = state.db.lock().unwrap();
        let base = index::ollama_base_url(&conn).map_err(AppError::Other)?;
        let saved = db::get_setting(&conn, db::SETTING_EMBEDDING_MODEL)?.unwrap_or_default();
        (base, saved)
    };
    let model = index::resolve_model(&saved, &base)
        .await
        .map_err(AppError::Other)?;
    if saved.trim().is_empty() {
        let conn = state.db.lock().unwrap();
        db::set_setting(&conn, db::SETTING_EMBEDDING_MODEL, &model)?;
    }
    let keep = {
        let conn = state.db.lock().unwrap();
        let raw = db::get_setting(&conn, db::SETTING_KEEP_ALIVE)
            .ok()
            .flatten();
        ollama::keep_alive_from_setting(raw.as_deref())
    };
    let folder = path.file_name().unwrap_or(path.as_os_str());
    let _listed = activity::begin(
        activity::Kind::Index,
        format!("Indexing {}", folder.to_string_lossy()),
    )
    .model(&model);
    index::reindex(&state.db, &path, &base, &model, Some(&keep)).await
}

#[tauri::command]
async fn set_active_workspace(
    state: State<'_, AppState>,
    workspace: Option<String>,
) -> AppResult<()> {
    state.mcp.set_workspace_root(workspace).await;
    Ok(())
}

#[tauri::command]
fn list_backends(state: State<'_, AppState>) -> AppResult<Vec<backend::BackendConfig>> {
    backend::load(&state.db.lock().unwrap())
}

#[tauri::command]
fn save_backends(
    state: State<'_, AppState>,
    mut backends: Vec<backend::BackendConfig>,
) -> AppResult<()> {
    let mut seen = std::collections::HashSet::new();
    for b in &backends {
        if b.id.contains(backend::KEY_SEP) || b.id.is_empty() || !seen.insert(b.id.clone()) {
            return Err(AppError::Other(format!(
                "invalid or duplicate backend id `{}`",
                b.id
            )));
        }
    }
    {
        let conn = state.db.lock().unwrap();
        hosted::keep(&backend::load(&conn)?, &mut backends);
        backend::save(&conn, &backends)?;
    }
    state.ctx_windows.lock().unwrap().clear();
    state.vision_caps.lock().unwrap().clear();
    Ok(())
}

/// Tests the edited settings without saving credentials or enabling a backend.
#[tauri::command]
async fn test_backend(mut backend: backend::BackendConfig) -> backend::ModelList {
    backend.enabled = true;
    backend::list_all(vec![backend]).await
}

#[tauri::command]
fn list_profiles(state: State<'_, AppState>) -> AppResult<Vec<profiles::Profile>> {
    profiles::list(&state.db.lock().unwrap())
}

#[tauri::command]
fn save_profile(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    profile: profiles::Profile,
) -> AppResult<profiles::Profile> {
    let saved = profiles::save(&state.db.lock().unwrap(), profile)?;
    quickask::rebuild_tray(&app);
    Ok(saved)
}

#[tauri::command]
fn delete_profile(app: tauri::AppHandle, state: State<'_, AppState>, id: String) -> AppResult<()> {
    profiles::delete(&state.db.lock().unwrap(), &id)?;
    shelf::forget(&state.data_dir, &id)?;
    quickask::rebuild_tray(&app);
    Ok(())
}

/// What an assistant does by itself, and what came of it.
#[tauri::command]
fn assistant_plan(state: State<'_, AppState>, profile_id: String) -> AppResult<jobs::Plan> {
    jobs::plan(&state, &profile_id)
}

#[tauri::command]
fn save_assistant_job(state: State<'_, AppState>, job: jobs::Job) -> AppResult<jobs::Job> {
    jobs::save(&state.db.lock().unwrap(), job)
}

#[tauri::command]
fn delete_assistant_job(state: State<'_, AppState>, id: String) -> AppResult<()> {
    jobs::delete(&state.db.lock().unwrap(), &id)
}

/// Tells the window when a run starts and ends.
fn tell_run(app: &tauri::AppHandle) -> impl Fn(&jobs::Run) + Send + Sync + use<> {
    let app = app.clone();
    move |run| {
        let _ = app.emit("assistant-run", run);
    }
}

/// Runs a job now and answers when it is over. `trial` moves nothing.
#[tauri::command]
async fn run_assistant_job(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    trial: bool,
) -> AppResult<jobs::Run> {
    let tell = tell_run(&app);
    Box::pin(jobs::run(&state, &id, trial, true, &tell)).await
}

#[tauri::command]
fn stop_assistant_run() {
    jobs::stop();
}

/// Puts back what a run cleared, or one email of it.
#[tauri::command]
async fn undo_assistant_run(
    state: State<'_, AppState>,
    id: String,
    thread_id: Option<String>,
) -> AppResult<jobs::Run> {
    jobs::undo(&state, &id, thread_id.as_deref()).await
}

/// Emails a chat archived, for its Undo button.
#[tauri::command]
fn mail_move(state: State<'_, AppState>, id: String) -> AppResult<Option<connect::gmail::Move>> {
    connect::gmail::get(&state, &id)
}

#[tauri::command]
async fn undo_mail_move(state: State<'_, AppState>, id: String) -> AppResult<connect::gmail::Move> {
    connect::gmail::undo(&state, &id).await
}

/// After work that may have made an assistant: the menu bar and both windows
/// list them.
fn tell_of_assistants(app: &tauri::AppHandle) {
    if maker::take_changed() {
        quickask::rebuild_tray(app);
        let _ = app.emit("assistants-changed", ());
    }
}

/// An assistant's library, and how much of it a model reads with every message.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShelfView {
    items: Vec<shelf::Item>,
    /// Characters the model has room for.
    room: usize,
    /// The "always" files that fit in it.
    whole: Vec<String>,
}

#[tauri::command]
async fn assistant_library(
    state: State<'_, AppState>,
    id: String,
    model: Option<String>,
) -> AppResult<ShelfView> {
    let window = match model.as_deref().filter(|m| !m.is_empty()) {
        Some(m) => effective_prefs(&state, m).await?.num_ctx,
        None => context::DEFAULT_NUM_CTX,
    };
    let room = budget::Budgets::for_window(window).library;
    let items = shelf::Shelf::of(&state.data_dir, &id)?.list()?;
    let whole = shelf::fitting(&items, room).into_iter().collect();
    Ok(ShelfView { items, room, whole })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShelfAdded {
    item: shelf::Item,
    /// It took the place of a file you gave it before.
    replaced: bool,
}

/// Gives an assistant a file to work from, sent as base64.
#[tauri::command]
async fn add_assistant_file(
    state: State<'_, AppState>,
    id: String,
    name: String,
    data: String,
) -> AppResult<ShelfAdded> {
    if profiles::get(&state.db.lock().unwrap(), &id)?.is_none() {
        return Err(AppError::Other("That assistant no longer exists.".into()));
    }
    let shelf = shelf::Shelf::of(&state.data_dir, &id)?;
    // Reading a long PDF takes a while.
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = attach::decode(&name, &data)?;
        let (item, replaced) = shelf.add(&name, &bytes, shelf::By::Person, "")?;
        Ok(ShelfAdded { item, replaced })
    })
    .await
    .map_err(|e| AppError::Other(e.to_string()))?
}

#[tauri::command]
fn set_assistant_file(
    state: State<'_, AppState>,
    id: String,
    name: String,
    note: String,
    always: bool,
) -> AppResult<()> {
    shelf::Shelf::of(&state.data_dir, &id)?.set(&name, &note, always)
}

#[tauri::command]
fn remove_assistant_file(state: State<'_, AppState>, id: String, name: String) -> AppResult<()> {
    shelf::Shelf::of(&state.data_dir, &id)?.remove(&name)
}

/// The text an assistant reads from one of its files.
#[tauri::command]
fn read_assistant_file(state: State<'_, AppState>, id: String, name: String) -> AppResult<String> {
    let shelf = shelf::Shelf::of(&state.data_dir, &id)?;
    let items = shelf.list()?;
    let item = items.iter().find(|i| i.name == name);
    Ok(item.map(|i| shelf.text(i)).unwrap_or_default())
}

/// Shows one of an assistant's files in Finder, or the folder they are in.
#[tauri::command]
fn show_assistant_files(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    name: Option<String>,
) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let shelf = shelf::Shelf::of(&state.data_dir, &id)?;
    let shown = match name {
        Some(name) => app.opener().reveal_item_in_dir(shelf.path_of(&name)?),
        None => {
            let dir = shelf.files_dir();
            std::fs::create_dir_all(&dir)?;
            app.opener().open_path(dir.to_string_lossy(), None::<&str>)
        }
    };
    shown.map_err(|e| AppError::Other(e.to_string()))
}

#[tauri::command]
fn set_conversation_profile(
    state: State<'_, AppState>,
    id: String,
    profile_id: Option<String>,
) -> AppResult<()> {
    profiles::set_for_conversation(&state.db.lock().unwrap(), &id, profile_id.as_deref())
}

#[tauri::command]
fn get_tool_mode(state: State<'_, AppState>, model: String) -> AppResult<agent::ToolMode> {
    tuning::chosen_tool_mode(&state.db.lock().unwrap(), &model)
}

/// Whether a model can read images, and where that answer came from.
#[tauri::command]
async fn model_vision(state: State<'_, AppState>, model: String) -> AppResult<vision::Vision> {
    vision::detect(&state, &model).await
}

#[tauri::command]
fn set_vision_mode(
    state: State<'_, AppState>,
    model: String,
    mode: vision::VisionMode,
) -> AppResult<()> {
    let value = serde_json::to_value(mode).unwrap();
    db::set_setting(
        &state.db.lock().unwrap(),
        &vision::mode_key(&model),
        value.as_str().unwrap_or("auto"),
    )
}

#[tauri::command]
fn set_tool_mode(
    state: State<'_, AppState>,
    model: String,
    mode: agent::ToolMode,
) -> AppResult<()> {
    tuning::choose_tool_mode(&state.db.lock().unwrap(), &model, mode)
}

/// The settings in use for a model, with why, for the "Tuned for this model" panel.
#[tauri::command]
fn get_model_tuning(state: State<'_, AppState>, model: String) -> AppResult<tuning::ModelTuning> {
    tuning::view(&state.db.lock().unwrap(), &model)
}

/// Sets one dial by hand. `value` null gives it back to tuning.
#[tauri::command]
fn set_model_tuning_dial(
    state: State<'_, AppState>,
    model: String,
    dial: tuning::DialId,
    value: Option<String>,
) -> AppResult<tuning::ModelTuning> {
    let conn = state.db.lock().unwrap();
    tuning::set_dial(&conn, &model, dial, value.as_deref())?;
    tuning::view(&conn, &model)
}

/// Changes that Runs or Lab point to for a model, waiting for an answer. Reads
/// a lot of saved runs, so it stays off the main thread.
#[tauri::command]
async fn get_tuning_suggestions(
    app: tauri::AppHandle,
    model: String,
) -> AppResult<Vec<ratchet_backlog::Item>> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.db.lock().unwrap();
        ratchet_learning::suggestions(&conn, &model)
    })
    .await
    .map_err(|e| AppError::Other(e.to_string()))?
}

/// Accepts a suggestion, which changes the setting, or puts it away.
#[tauri::command]
fn answer_tuning_suggestion(state: State<'_, AppState>, id: String, accept: bool) -> AppResult<()> {
    let conn = state.db.lock().unwrap();
    if accept {
        ratchet_learning::accept(&conn, &id)?;
    } else {
        ratchet_learning::dismiss(&conn, &id)?;
    }
    Ok(())
}

#[tauri::command]
fn set_model_tuning_enabled(
    state: State<'_, AppState>,
    model: String,
    enabled: bool,
) -> AppResult<tuning::ModelTuning> {
    let conn = state.db.lock().unwrap();
    tuning::set_enabled(&conn, &model, enabled)?;
    tuning::view(&conn, &model)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ModelPrefs {
    num_ctx: u32,
    /// No window chosen: `num_ctx` is the automatic one.
    num_ctx_auto: bool,
    /// The model's trained context length, when its server says.
    max_ctx: Option<u32>,
    temperature: Option<f32>,
    think: Option<bool>,
    top_p: Option<f32>,
    top_k: Option<u32>,
    seed: Option<i64>,
    num_predict: Option<u32>,
}

pub(crate) fn read_model_prefs(conn: &Connection, model: &str) -> AppResult<context::Prefs> {
    let num_ctx = db::get_setting(conn, &context::num_ctx_key(model))?;
    let temperature = db::get_setting(conn, &context::temperature_key(model))?;
    let think = db::get_setting(conn, &context::think_key(model))?;
    let top_p = db::get_setting(conn, &context::top_p_key(model))?;
    let top_k = db::get_setting(conn, &context::top_k_key(model))?;
    let seed = db::get_setting(conn, &context::seed_key(model))?;
    let num_predict = db::get_setting(conn, &context::num_predict_key(model))?;
    Ok(context::parse_prefs(context::StoredPrefs {
        num_ctx: num_ctx.as_deref(),
        temperature: temperature.as_deref(),
        think: think.as_deref(),
        top_p: top_p.as_deref(),
        top_k: top_k.as_deref(),
        seed: seed.as_deref(),
        num_predict: num_predict.as_deref(),
    }))
}

/// The automatic window for `model` and the model's own limit. Ollama models
/// are sized from `/api/show` and the Mac's memory; compatible servers use
/// their advertised effective limit. Unknown limits retain the default.
pub(crate) async fn auto_window(state: &AppState, model: &str) -> (u32, Option<u32>) {
    if let Some((at, hit)) = state.ctx_windows.lock().unwrap().get(model)
        && at.elapsed() < std::time::Duration::from_secs(60)
    {
        return *hit;
    }
    // Unit tests run against fake servers that answer a fixed list of
    // requests, so they only ask `/api/show` when a test opts in.
    #[cfg(test)]
    if !context::AUTO_CTX_IN_TESTS.try_with(|v| *v).unwrap_or(false) {
        return (context::DEFAULT_NUM_CTX, None);
    }
    let Ok((client, name)) = state.client_about(model) else {
        return (context::DEFAULT_NUM_CTX, None);
    };
    let ollama = match &client {
        backend::Client::OpenAi(server) => {
            let Ok((models, _)) = server.list_models().await else {
                return (context::DEFAULT_NUM_CTX, None);
            };
            let max = models
                .into_iter()
                .find(|m| m.name == name)
                .and_then(|m| m.capabilities.context_length);
            let result = (
                max.map_or(context::DEFAULT_NUM_CTX, |n| n.min(context::MAX_NUM_CTX)),
                max,
            );
            state
                .ctx_windows
                .lock()
                .unwrap()
                .insert(model.to_string(), (std::time::Instant::now(), result));
            return result;
        }
        backend::Client::Ollama(ollama) => ollama,
    };
    let Ok(show) = ollama.show(&name).await else {
        // Not cached: the server may just be starting.
        return (context::DEFAULT_NUM_CTX, None);
    };
    let size = ollama
        .list_models()
        .await
        .ok()
        .and_then(|models| {
            models
                .into_iter()
                .find(|m| ollama::same_model(&m.name, &name))
        })
        .map(|m| m.size);
    let ram = imageengine::ram_bytes();
    let window = context::auto_window(show.context_length, ram, size);
    let max = show
        .context_length
        .map(|n| n.min(u64::from(u32::MAX)) as u32);
    state.ctx_windows.lock().unwrap().insert(
        model.to_string(),
        (std::time::Instant::now(), (window, max)),
    );
    (window, max)
}

/// The model's settings with an automatic window filled in.
pub(crate) async fn effective_prefs(state: &AppState, model: &str) -> AppResult<context::Prefs> {
    let mut prefs = {
        let conn = state.db.lock().unwrap();
        read_model_prefs(&conn, model)?
    };
    let (automatic, maximum) = auto_window(state, model).await;
    if prefs.auto_ctx {
        prefs.num_ctx = automatic;
    } else if let Some(maximum) = maximum {
        prefs.num_ctx = prefs.num_ctx.min(maximum);
    }
    Ok(prefs)
}

/// Loads a model into memory while the person says their first words, with the
/// same window a chat uses, so the server doesn't load it twice. Only on the
/// person's own computers: a cloud model has nothing to load.
#[tauri::command]
async fn wake_model(state: State<'_, AppState>, model: String) -> AppResult<()> {
    wake(&state, &model).await
}

/// The small Talk model: here, on its way, and whether it can sit beside the main one.
#[tauri::command]
fn talk_voice_status(
    state: State<'_, AppState>,
    main_bytes: Option<u64>,
    choice: Option<String>,
) -> talkvoice::Status {
    talkvoice::remember(choice.as_deref());
    talkvoice::status(&state.data_dir, main_bytes.unwrap_or(0))
}

/// Downloads the voice model on first use of Talk, and waits until it is here.
#[tauri::command]
async fn talk_voice_get(state: State<'_, AppState>, choice: Option<String>) -> AppResult<()> {
    talkvoice::remember(choice.as_deref());
    talkvoice::get(&state.data_dir, &state.http)
        .await
        .map_err(AppError::Other)
}

/// Loads the voice model and keeps it warm while Talk is open.
#[tauri::command]
async fn talk_voice_open(state: State<'_, AppState>, choice: Option<String>) -> AppResult<()> {
    talkvoice::remember(choice.as_deref());
    talkvoice::warm(&state.data_dir).await?;
    // Kokoro loads while the person says the first words, so the reply can start sooner.
    let dir = state.data_dir.clone();
    tauri::async_runtime::spawn(async move {
        let _ = speak::natural::warm(&dir).await;
    });
    Ok(())
}

/// Lets the voice model go when Talk ends. Idle sleep would do the same later.
#[tauri::command]
async fn talk_voice_close(state: State<'_, AppState>) -> AppResult<()> {
    talkvoice::cool(&state.data_dir).await;
    Ok(())
}

/// A JSON route from the small model, when the cheap rules cannot tell.
#[tauri::command]
async fn talk_voice_route(state: State<'_, AppState>, text: String) -> AppResult<String> {
    talkvoice::route(&state.data_dir, &text).await
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TalkVoiceDelta {
    text: String,
}

/// A short spoken reply from the voice model. Chat turns are saved in the chat.
#[tauri::command]
async fn talk_voice_reply(
    state: State<'_, AppState>,
    conversation_id: Option<String>,
    text: String,
    kind: Option<String>,
    on_event: Channel<TalkVoiceDelta>,
) -> AppResult<String> {
    let kind = kind.unwrap_or_else(|| "chat".into());
    let history = if let Some(id) = conversation_id.as_deref() {
        let conn = state.db.lock().unwrap();
        db::list_messages(&conn, id)?
            .into_iter()
            .map(|m| (m.role, m.content))
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    if kind == "chat"
        && let Some(id) = conversation_id.as_deref()
    {
        let conn = state.db.lock().unwrap();
        db::insert_message(&conn, id, "user", &text, None)?;
    }
    let reply = talkvoice::reply(&state.data_dir, &history, &text, &kind, |delta| {
        let _ = on_event.send(TalkVoiceDelta { text: delta.into() });
    })
    .await?;
    if kind == "chat"
        && let Some(id) = conversation_id.as_deref()
    {
        let conn = state.db.lock().unwrap();
        db::insert_message(
            &conn,
            id,
            "assistant",
            &reply,
            Some(talkvoice::current_name()),
        )?;
    }
    Ok(reply)
}

pub(crate) async fn wake(state: &AppState, model: &str) -> AppResult<()> {
    let (cfg, _) = state.server_of(model)?;
    let (client, name) = state.client_about(model)?;
    if place::of_model(&cfg, &name) == place::Place::Cloud {
        return Ok(());
    }
    // Ollama loads a model for a chat without messages. Elsewhere it takes a
    // word, which would push the chat out of a model that is already loaded.
    let hello = match &client {
        backend::Client::Ollama(_) => vec![],
        backend::Client::OpenAi(server) => {
            let (models, _) = server.list_models().await?;
            if !matches!(cfg.kind, backend::Kind::Engine | backend::Kind::Omlx)
                || models.iter().any(|m| m.name == name && m.loaded)
            {
                return Ok(());
            }
            vec![ollama::ChatMessage::text("user", "Hi")]
        }
    };
    let prefs = effective_prefs(state, model).await?;
    let params = context::GenParams {
        num_ctx: prefs.num_ctx,
        max_tokens: 1,
        num_predict: Some(1),
        think: Some(false),
        keep_alive: Some(agent::load_keep_alive(state)),
        logprobs: false,
        ..context::GenParams::default()
    };
    let cancel = std::sync::atomic::AtomicBool::new(false);
    client
        .chat_stream(&name, &hello, None, &params, &cancel, |_| Ok(()))
        .await
}

async fn prefs_of(state: &AppState, model: &str) -> AppResult<ModelPrefs> {
    let parsed = effective_prefs(state, model).await?;
    let max_ctx = auto_window(state, model).await.1;
    Ok(ModelPrefs {
        num_ctx: parsed.num_ctx,
        num_ctx_auto: parsed.auto_ctx,
        max_ctx,
        temperature: parsed.temperature,
        think: parsed.think,
        top_p: parsed.top_p,
        top_k: parsed.top_k,
        seed: parsed.seed,
        num_predict: parsed.num_predict,
    })
}

#[tauri::command]
async fn get_model_prefs(state: State<'_, AppState>, model: String) -> AppResult<ModelPrefs> {
    prefs_of(&state, &model).await
}

/// `pref` is `numCtx`, `temperature`, `think`, `topP`, `topK`, `seed`, or `numPredict`.
/// `value` null clears it back to the model default.
#[tauri::command]
async fn set_model_pref(
    state: State<'_, AppState>,
    model: String,
    pref: String,
    value: Option<String>,
) -> AppResult<ModelPrefs> {
    let key = match pref.as_str() {
        "numCtx" => context::num_ctx_key(&model),
        "temperature" => context::temperature_key(&model),
        "think" => context::think_key(&model),
        "topP" => context::top_p_key(&model),
        "topK" => context::top_k_key(&model),
        "seed" => context::seed_key(&model),
        "numPredict" => context::num_predict_key(&model),
        other => return Err(AppError::Other(format!("unknown model setting `{other}`"))),
    };
    if let Some(value) = value.as_deref() {
        validate_model_pref(&pref, value)?;
        db::set_setting(&state.db.lock().unwrap(), &key, value)?;
    } else {
        db::delete_setting(&state.db.lock().unwrap(), &key)?;
    }
    prefs_of(&state, &model).await
}

fn validate_model_pref(pref: &str, value: &str) -> AppResult<()> {
    match pref {
        "numCtx" => {
            let n: u32 = value
                .parse()
                .map_err(|_| AppError::Other("context window must be a number".into()))?;
            if !(512..=context::MAX_NUM_CTX).contains(&n) {
                return Err(AppError::Other(
                    "context window must be between 512 and 131072".into(),
                ));
            }
        }
        "temperature" => {
            let t: f32 = value
                .parse()
                .map_err(|_| AppError::Other("temperature must be a number".into()))?;
            if !t.is_finite() || !(0.0..=2.0).contains(&t) {
                return Err(AppError::Other(
                    "temperature must be between 0 and 2".into(),
                ));
            }
        }
        "think" => {
            if value != "on" && value != "off" {
                return Err(AppError::Other("thinking must be on or off".into()));
            }
        }
        "topP" => {
            let t: f32 = value
                .parse()
                .map_err(|_| AppError::Other("top_p must be a number".into()))?;
            if !context::valid_top_p(t) {
                return Err(AppError::Other("top_p must be between 0 and 1".into()));
            }
        }
        "topK" => {
            let n: u32 = value
                .parse()
                .map_err(|_| AppError::Other("top_k must be a whole number".into()))?;
            if !context::valid_top_k(n) {
                return Err(AppError::Other("top_k must be between 1 and 10000".into()));
            }
        }
        "seed" => {
            value
                .parse::<i64>()
                .map_err(|_| AppError::Other("seed must be a whole number".into()))?;
        }
        "numPredict" => {
            let n: u32 = value
                .parse()
                .map_err(|_| AppError::Other("num_predict must be a whole number".into()))?;
            if !context::valid_num_predict(n) {
                return Err(AppError::Other(
                    "num_predict must be between 1 and 131072".into(),
                ));
            }
        }
        other => return Err(AppError::Other(format!("unknown model setting `{other}`"))),
    }
    Ok(())
}

#[tauri::command]
fn list_conversations(state: State<'_, AppState>) -> AppResult<Vec<Conversation>> {
    db::list_conversations(&state.db.lock().unwrap())
}

#[tauri::command]
async fn preview_import(app: tauri::AppHandle, path: String) -> AppResult<import::ImportPreview> {
    on_worker(app, move |_| import::preview(std::path::Path::new(&path))).await
}

#[tauri::command]
async fn run_import(
    app: tauri::AppHandle,
    path: String,
    options: import::ImportOptions,
    on_progress: Channel<import::ImportProgress>,
) -> AppResult<import::ImportSummary> {
    on_worker(app, move |state| {
        let listed = activity::begin(activity::Kind::Import, "Importing chats");
        let id = listed.id();
        let result = {
            let conn = state.db.lock().unwrap();
            import::run(&conn, std::path::Path::new(&path), &options, |p| {
                listed.detail(if p.title.is_empty() {
                    format!("{} of {}", p.done, p.total)
                } else {
                    p.title.clone()
                });
                listed.progress(p.done as u64, p.total as u64);
                let _ = on_progress.send(p);
            })
        };
        if let Err(e) = &result {
            drop(listed);
            record_job_failure(state, &id, &e.to_string());
        }
        result
    })
    .await
}

/// What Settings › General and the first run show about the person's data.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DataState {
    /// The app opens again by itself. A development build can't.
    reopens: bool,
    backup: Option<backup::switch::Unlock>,
    asides: Vec<backup::switch::Aside>,
}

#[tauri::command]
async fn data_state(app: tauri::AppHandle) -> AppResult<DataState> {
    on_worker(app, |state| {
        let backup = backup::switch::unlock(&state.data_dir, &state.db.lock().unwrap())?;
        Ok(DataState {
            reopens: !tauri::is_dev(),
            backup,
            asides: backup::switch::asides(&state.data_dir),
        })
    })
    .await
}

/// Every model this Mac has, for a backup's list of what to download again.
pub(crate) async fn all_models(state: &AppState) -> Vec<backup::ModelNote> {
    let mut out: Vec<backup::ModelNote> = models_with_runtime(state)
        .await
        .map(|list| list.models)
        .unwrap_or_default()
        .into_iter()
        .map(|m| backup::ModelNote {
            key: m.key,
            name: m.name,
            source: m.backend_name,
            bytes: m.size,
        })
        .collect();
    out.extend(backup::other_models(&state.data_dir));
    out
}

/// Runs a long backup step off the main thread, listed under Running Now.
async fn backup_step<T: Send + 'static>(
    app: tauri::AppHandle,
    title: &'static str,
    on_progress: Channel<backup::Progress>,
    work: impl FnOnce(&AppState, &mut backup::Watch) -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    on_worker(app.clone(), move |state| {
        state.backup_cancel.store(false, Ordering::SeqCst);
        let job = activity::begin(activity::Kind::Backup, title).stop_with(move || {
            app.state::<AppState>()
                .backup_cancel
                .store(true, Ordering::SeqCst);
        });
        let mut last = std::time::Instant::now() - std::time::Duration::from_secs(1);
        let mut on = |p: backup::Progress| {
            if p.done >= p.total || last.elapsed() > std::time::Duration::from_millis(100) {
                last = std::time::Instant::now();
                job.bytes(p.done, p.total);
                let _ = on_progress.send(p);
            }
        };
        work(
            state,
            &mut backup::Watch {
                cancel: &state.backup_cancel,
                on: &mut on,
            },
        )
    })
    .await
}

#[tauri::command]
async fn backup_save(
    app: tauri::AppHandle,
    path: String,
    interface: serde_json::Value,
    on_progress: Channel<backup::Progress>,
) -> AppResult<backup::Summary> {
    let models = all_models(&app.state::<AppState>()).await;
    backup_step(app, "Making a backup", on_progress, move |state, watch| {
        backup::save(
            &state.data_dir,
            std::path::Path::new(&path),
            Some(&interface),
            models,
            watch,
        )
    })
    .await
}

#[tauri::command]
async fn backup_check(
    app: tauri::AppHandle,
    path: String,
    on_progress: Channel<backup::Progress>,
) -> AppResult<backup::Summary> {
    backup_step(
        app,
        "Checking a backup",
        on_progress,
        move |state, watch| backup::check(std::path::Path::new(&path), &state.data_dir, watch),
    )
    .await
}

#[tauri::command]
fn backup_cancel(state: State<'_, AppState>) {
    state.backup_cancel.store(true, Ordering::SeqCst);
}

/// Refuses while something runs that a restart would cut off.
fn nothing_running(state: &AppState) -> AppResult<()> {
    match activity::now(state).jobs.first() {
        Some(job) => Err(AppError::Other(format!(
            "Outrein is still working on “{}”. Stop it or let it finish, then try again.",
            job.title
        ))),
        None => Ok(()),
    }
}

/// Starts the app again, which is when a change of data happens. Under
/// `tauri dev` the page's server ends with the app, so there it only quits.
fn reopen(app: &tauri::AppHandle) {
    if tauri::is_dev() {
        app.exit(0);
    } else {
        app.restart();
    }
}

#[tauri::command]
async fn backup_restore(
    app: tauri::AppHandle,
    path: String,
    interface: serde_json::Value,
    on_progress: Channel<backup::Progress>,
) -> AppResult<()> {
    nothing_running(&app.state::<AppState>())?;
    backup_step(app.clone(), "Restoring a backup", on_progress, {
        move |state, watch| {
            backup::switch::restore(
                &state.data_dir,
                std::path::Path::new(&path),
                Some(&interface),
                watch,
            )
        }
    })
    .await?;
    reopen(&app);
    Ok(())
}

#[tauri::command]
async fn start_fresh(
    app: tauri::AppHandle,
    keep_models: bool,
    interface: serde_json::Value,
) -> AppResult<()> {
    on_worker(app.clone(), move |state| {
        nothing_running(state)?;
        let conn = state.db.lock().unwrap();
        backup::switch::fresh(&state.data_dir, &conn, keep_models, Some(&interface))
    })
    .await?;
    reopen(&app);
    Ok(())
}

#[tauri::command]
async fn bring_back_data(
    app: tauri::AppHandle,
    id: String,
    interface: serde_json::Value,
) -> AppResult<()> {
    on_worker(app.clone(), move |state| {
        nothing_running(state)?;
        backup::switch::bring_back(&state.data_dir, &id, Some(&interface))
    })
    .await?;
    reopen(&app);
    Ok(())
}

#[tauri::command]
async fn forget_data(app: tauri::AppHandle, id: String) -> AppResult<()> {
    on_worker(app, move |state| {
        backup::switch::forget(&state.data_dir, &id)
    })
    .await
}

/// What the window should keep from now on, when the data has just changed.
#[tauri::command]
fn data_interface(state: State<'_, AppState>) -> Option<serde_json::Value> {
    backup::switch::interface(&state.data_dir)
}

/// The window has taken [`data_interface`] over.
#[tauri::command]
fn data_interface_done(state: State<'_, AppState>) {
    let _ = std::fs::remove_file(state.data_dir.join(backup::INTERFACE));
}

/// What to say after a change of data, with only the models that are missing.
#[tauri::command]
async fn data_report(app: tauri::AppHandle) -> AppResult<Option<backup::switch::Report>> {
    let state = app.state::<AppState>();
    let Some(mut report) = backup::switch::report(&state.data_dir) else {
        return Ok(None);
    };
    if !report.models.is_empty() {
        let here = all_models(&state).await;
        report
            .models
            .retain(|m| !here.iter().any(|h| h.key == m.key));
    }
    Ok(Some(report))
}

#[tauri::command]
fn data_report_seen(state: State<'_, AppState>) {
    let _ = std::fs::remove_file(state.data_dir.join(backup::switch::REPORT));
}

#[tauri::command]
fn create_conversation(
    state: State<'_, AppState>,
    model: Option<String>,
    workspace: Option<String>,
) -> AppResult<Conversation> {
    db::create_conversation(&state.db.lock().unwrap(), model, workspace)
}

/// Creates one chat per model, linked as a comparison, so the same prompt can
/// be sent to each and the replies watched side by side.
#[tauri::command]
fn create_comparison(
    state: State<'_, AppState>,
    models: Vec<String>,
    workspace: Option<String>,
    profile_id: Option<String>,
) -> AppResult<Vec<Conversation>> {
    if !(2..=4).contains(&models.len()) {
        return Err(AppError::Other(
            "pick two, three, or four models to compare".into(),
        ));
    }
    let group = uuid::Uuid::new_v4().to_string();
    let conn = state.db.lock().unwrap();
    let mut out = Vec::new();
    for m in models {
        let mut c = db::create_conversation(&conn, Some(m), workspace.clone())?;
        db::set_compare_group(&conn, &c.id, &group)?;
        profiles::set_for_conversation(&conn, &c.id, profile_id.as_deref())?;
        c.compare_group = Some(group.clone());
        c.profile_id = profile_id.clone();
        out.push(c);
    }
    Ok(out)
}

#[tauri::command]
fn rename_conversation(state: State<'_, AppState>, id: String, title: String) -> AppResult<()> {
    search::rename_by_person(&state.db.lock().unwrap(), &id, &title)
}

/// The best match in each chat for what was typed, best first.
#[tauri::command]
fn search_chats(state: State<'_, AppState>, query: String) -> AppResult<Vec<search::SearchHit>> {
    search::search(&state.db.lock().unwrap(), &query, 50)
}

#[tauri::command]
fn set_chat_pinned(state: State<'_, AppState>, id: String, pinned: bool) -> AppResult<()> {
    search::set_pinned(&state.db.lock().unwrap(), &id, pinned)
}

#[tauri::command]
fn set_chat_archived(state: State<'_, AppState>, id: String, archived: bool) -> AppResult<()> {
    search::set_archived(&state.db.lock().unwrap(), &id, archived)
}

/// Asks the chat's model for a short title after its first reply.
#[tauri::command]
async fn write_chat_title(state: State<'_, AppState>, id: String) -> AppResult<Option<String>> {
    // On the chat's own model, which has read this chat already.
    place::asked(search::write_title(&state, &id)).await
}

/// Whether macOS Low Power Mode is on, so the plates on Home can hold still.
#[tauri::command]
fn low_power_mode() -> bool {
    #[cfg(target_os = "macos")]
    {
        objc2_foundation::NSProcessInfo::processInfo().isLowPowerModeEnabled()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

#[tauri::command]
fn get_auto_titles(state: State<'_, AppState>) -> AppResult<bool> {
    search::auto_titles_on(&state.db.lock().unwrap())
}

#[tauri::command]
fn set_auto_titles(state: State<'_, AppState>, on: bool) -> AppResult<()> {
    db::set_setting(
        &state.db.lock().unwrap(),
        search::SETTING_AUTO_TITLES,
        if on { "on" } else { "off" },
    )
}

#[tauri::command]
fn delete_conversation(state: State<'_, AppState>, id: String) -> AppResult<()> {
    if listen::session::current().is_some_and(|s| s.conversation_id == id) {
        listen::session::stop();
    }
    listen::scribe::stop(&id);
    db::delete_conversation(&state.db.lock().unwrap(), &id)?;
    scratch::remove(&state.data_dir, &id);
    Ok(())
}

/// The chat's scratch folder and the files in it.
#[tauri::command]
async fn scratch_info(app: tauri::AppHandle, id: String) -> AppResult<scratch::ScratchInfo> {
    on_worker(app, move |state| scratch::info(&state.data_dir, &id)).await
}

/// Moves the chat's scratch files into `dest`, which becomes its workspace.
#[tauri::command]
fn promote_scratch(
    state: State<'_, AppState>,
    id: String,
    dest: String,
) -> AppResult<scratch::Promoted> {
    scratch::promote(
        &state.db.lock().unwrap(),
        &state.data_dir,
        &id,
        std::path::Path::new(&dest),
    )
}

/// Copies one of the chat's files to where a Save dialog pointed.
#[tauri::command]
fn save_chat_file(
    state: State<'_, AppState>,
    id: String,
    path: String,
    dest: String,
) -> AppResult<()> {
    scratch::save_copy(
        &state.db.lock().unwrap(),
        &state.data_dir,
        &id,
        &path,
        std::path::Path::new(&dest),
    )
}

/// Reads one of the chat's text files for the artifacts panel.
#[tauri::command]
fn read_chat_file(state: State<'_, AppState>, id: String, path: String) -> AppResult<String> {
    scratch::read_text(&state.db.lock().unwrap(), &state.data_dir, &id, &path)
}

/// Reads one of the chat's images for the files pane, as a data URL.
#[tauri::command]
fn read_chat_image(state: State<'_, AppState>, id: String, path: String) -> AppResult<String> {
    scratch::read_image(&state.db.lock().unwrap(), &state.data_dir, &id, &path)
}

/// Opens one of the chat's files (in its workspace or scratch folder) with
/// its default app, or shows it in Finder.
#[tauri::command]
fn open_chat_file(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    path: String,
    reveal: bool,
) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let full = scratch::resolve_file(&state.db.lock().unwrap(), &state.data_dir, &id, &path)?;
    let res = if reveal {
        app.opener().reveal_item_in_dir(&full)
    } else {
        app.opener().open_path(full.to_string_lossy(), None::<&str>)
    };
    res.map_err(|e| AppError::Other(e.to_string()))
}

#[tauri::command]
fn get_step_limit(state: State<'_, AppState>) -> AppResult<steplimit::StepLimitSettings> {
    steplimit::load(&state.db.lock().unwrap())
}

#[tauri::command]
fn set_step_limit(
    state: State<'_, AppState>,
    settings: steplimit::StepLimitSettings,
) -> AppResult<steplimit::StepLimitSettings> {
    steplimit::save(&state.db.lock().unwrap(), settings)
}

#[tauri::command]
fn get_handoff_settings(state: State<'_, AppState>) -> AppResult<handoff::HandoffSettings> {
    handoff::load(&state.db.lock().unwrap())
}

#[tauri::command]
fn set_handoff_settings(
    state: State<'_, AppState>,
    settings: handoff::HandoffSettings,
) -> AppResult<handoff::HandoffSettings> {
    handoff::save_settings(&state.db.lock().unwrap(), settings)
}

#[tauri::command]
fn decline_handoff(state: State<'_, AppState>, id: String) -> AppResult<()> {
    handoff::decline(&state.db.lock().unwrap(), &id)
}

#[tauri::command]
fn get_scratch_settings(state: State<'_, AppState>) -> AppResult<scratch::ScratchSettings> {
    scratch::load(&state.db.lock().unwrap())
}

#[tauri::command]
fn set_scratch_settings(
    state: State<'_, AppState>,
    settings: scratch::ScratchSettings,
) -> AppResult<scratch::ScratchSettings> {
    let conn = state.db.lock().unwrap();
    let saved = scratch::save(&conn, settings)?;
    scratch::prune(&conn, &state.data_dir, std::time::SystemTime::now())?;
    Ok(saved)
}

#[tauri::command]
fn set_workspace(
    state: State<'_, AppState>,
    id: String,
    workspace: Option<String>,
) -> AppResult<()> {
    db::set_workspace(&state.db.lock().unwrap(), &id, workspace.as_deref())
}

/// The folders a chat may use besides its own, then the always-allowed ones.
#[tauri::command]
async fn list_folders(
    app: tauri::AppHandle,
    id: Option<String>,
) -> AppResult<Vec<folders::FolderView>> {
    on_worker(app, move |state| {
        folders::views(&state.db.lock().unwrap(), id.as_deref())
    })
    .await
}

/// Allows a folder for one chat, or for every chat when `id` is `None`.
#[tauri::command]
fn allow_folder(
    state: State<'_, AppState>,
    id: Option<String>,
    path: String,
) -> AppResult<Vec<folders::FolderView>> {
    let places = folders::Places::current(&state.data_dir);
    let dir = folders::checked(&path, &places)?;
    let conn = state.db.lock().unwrap();
    match id.as_deref() {
        Some(conv) => folders::add_chat(&conn, conv, &dir)?,
        None => folders::add_always(&conn, &dir)?,
    }
    folders::views(&conn, id.as_deref())
}

/// Removes a folder from one chat, or from every chat when `id` is `None`.
#[tauri::command]
fn remove_folder(
    state: State<'_, AppState>,
    id: Option<String>,
    path: String,
) -> AppResult<Vec<folders::FolderView>> {
    let conn = state.db.lock().unwrap();
    match id.as_deref() {
        Some(conv) => folders::remove_chat(&conn, conv, &path)?,
        None => folders::remove_always(&conn, &path)?,
    }
    folders::views(&conn, id.as_deref())
}

/// Makes an allowed folder the chat's own folder, creating it if needed.
#[tauri::command]
async fn use_folder_for_chat(
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> AppResult<()> {
    let places = folders::Places::current(&state.data_dir);
    let dir = folders::checked(&path, &places)?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| AppError::Other(format!("could not create {}: {e}", dir.display())))?;
    let ws = dir.to_string_lossy().into_owned();
    {
        let conn = state.db.lock().unwrap();
        db::set_workspace(&conn, &id, Some(&ws))?;
        folders::remove_chat(&conn, &id, &ws)?;
    }
    state.mcp.set_workspace_root(Some(ws)).await;
    Ok(())
}

#[tauri::command]
async fn list_turn_edits(
    app: tauri::AppHandle,
    conversation_id: String,
) -> AppResult<Vec<checkpoint::TurnEdit>> {
    on_worker(app, move |state| {
        checkpoint::list_turns(&state.db.lock().unwrap(), &conversation_id)
    })
    .await
}

/// Restores every file the turn changed to the bytes snapshotted before the edit.
/// Without `overwrite`, it stops and names the files that have changed since.
#[tauri::command]
fn revert_turn(
    state: State<'_, AppState>,
    conversation_id: String,
    message_id: String,
    overwrite: bool,
) -> AppResult<checkpoint::RevertReport> {
    checkpoint::revert_turn_with(
        &state.db.lock().unwrap(),
        &conversation_id,
        &message_id,
        overwrite,
    )
}

/// Database and prosody work runs here so a contended lock cannot freeze the window.
async fn on_worker<T, F>(app: tauri::AppHandle, work: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> AppResult<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || work(&app.state::<AppState>()))
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
}

async fn on_worker_timeout<T, F>(app: tauri::AppHandle, work: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> AppResult<T> + Send + 'static,
{
    let task = tauri::async_runtime::spawn_blocking(move || work(&app.state::<AppState>()));
    match tokio::time::timeout(std::time::Duration::from_secs(15), task).await {
        Ok(joined) => joined.map_err(|e| AppError::Other(e.to_string()))?,
        Err(_) => Err(AppError::Other(
            "That step took too long and was stopped. Try again.".into(),
        )),
    }
}

#[tauri::command]
async fn list_messages(app: tauri::AppHandle, conversation_id: String) -> AppResult<Vec<Message>> {
    on_worker(app, move |state| {
        let live = state.running.lock().unwrap().contains_key(&conversation_id);
        let conn = state.db.lock().unwrap();
        if !live {
            db::recover_interrupted_tools(&conn, &conversation_id)?;
        }
        db::list_messages(&conn, &conversation_id)
    })
    .await
}

#[tauri::command]
fn cancel_generation(state: State<'_, AppState>, conversation_id: String) {
    stop_chat(&state, &conversation_id);
}

/// Stops a chat's run and refuses whatever it is waiting on. The Stop
/// button, Esc during computer use and the menu bar all come here.
pub(crate) fn stop_chat(state: &AppState, conversation_id: &str) {
    runtime::stop_chat(state, conversation_id);
}

/// Hands the user's plan decision to the waiting agent loop. Returns false when
/// no run is waiting on this plan (it was cancelled or the app restarted).
#[tauri::command]
fn respond_plan(state: State<'_, AppState>, plan_id: String, decision: plan::PlanDecision) -> bool {
    runtime::respond_plan(&state, plan_id, decision)
}

#[tauri::command]
fn set_conversation_plan(
    state: State<'_, AppState>,
    id: String,
    mode: Option<bool>,
) -> AppResult<()> {
    let conn = state.db.lock().unwrap();
    db::set_plan_first(&conn, &id, mode)
}

#[tauri::command]
fn respond_tool_call(state: State<'_, AppState>, call_id: String, decision: Decision) {
    runtime::respond_tool_call(&state, call_id, decision);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ToolSetting {
    name: String,
    description: String,
    risk: String,
    /// "Built-in" or the MCP server's name.
    source: String,
    permission: Permission,
}

#[tauri::command]
async fn list_tool_settings(state: State<'_, AppState>) -> AppResult<Vec<ToolSetting>> {
    let shell = {
        let conn = state.db.lock().unwrap();
        let raw = db::get_setting(&conn, db::SETTING_SHELL_SANDBOX)
            .ok()
            .flatten();
        tools::ShellPolicy::from_setting(raw.as_deref())
    };
    let mut out = Vec::new();
    for spec in tools::specs() {
        out.push(ToolSetting {
            name: spec.name.into(),
            description: spec.description.into(),
            risk: if spec.name == "run_shell" {
                shell.risk()
            } else {
                spec.risk.into()
            },
            source: "Built-in".into(),
            permission: agent::permission_for(&state, spec.name)?,
        });
    }
    out.push(ToolSetting {
        name: subagent::DELEGATE_TOOL.into(),
        description:
            "Hand a task to a subagent with a clean context. Offered when subagents are on.".into(),
        risk: "Starts a subagent. Each tool call it makes is checked on its own.".into(),
        source: "Built-in".into(),
        permission: agent::permission_for(&state, subagent::DELEGATE_TOOL)?,
    });
    out.push(ToolSetting {
        name: skills::LOAD_SKILL_TOOL.into(),
        description:
            "Load a skill's instructions. Offered when skills are on and at least one is found."
                .into(),
        risk: "Reads files from a skills folder. Changes nothing.".into(),
        source: "Built-in".into(),
        permission: agent::permission_for(&state, skills::LOAD_SKILL_TOOL)?,
    });
    out.push(ToolSetting {
        name: websearch::WEB_SEARCH_TOOL.into(),
        description: "Search the web. Offered when a search provider is set up below.".into(),
        risk: "Sends the query to the search provider.".into(),
        source: "Built-in".into(),
        permission: agent::permission_for(&state, websearch::WEB_SEARCH_TOOL)?,
    });
    out.push(ToolSetting {
        name: imagegen::GENERATE_TOOL.into(),
        description: "Make an image from a description. Offered when an image backend is set up in Settings → Images.".into(),
        risk: "Runs the image backend and saves a new file under images/ in the workspace.".into(),
        source: "Built-in".into(),
        permission: agent::permission_for(&state, imagegen::GENERATE_TOOL)?,
    });
    out.push(ToolSetting {
        name: imagegen::EDIT_TOOL.into(),
        description:
            "Change an image following an instruction. Offered when the image backend can edit."
                .into(),
        risk: "Reads an image from the chat or workspace and saves the result as a new file."
            .into(),
        source: "Built-in".into(),
        permission: agent::permission_for(&state, imagegen::EDIT_TOOL)?,
    });
    out.push(ToolSetting {
        name: dreams::DREAM_TOOL.into(),
        description: "Read the Dream Journal: what Outrein learned while asleep, night by night."
            .into(),
        risk: "Reads the app's sleep records. Changes nothing.".into(),
        source: "Built-in".into(),
        permission: agent::permission_for(&state, dreams::DREAM_TOOL)?,
    });
    out.push(ToolSetting {
        name: recall::RECALL_TOOL.into(),
        description: "Search and read your earlier chats. Offered when looking back is on in Settings › Memory.".into(),
        risk: "Reads what you and models wrote in other chats. Changes nothing.".into(),
        source: "Built-in".into(),
        permission: agent::permission_for(&state, recall::RECALL_TOOL)?,
    });
    out.push(ToolSetting {
        name: memory::REMEMBER_TOOL.into(),
        description: "Suggest a lasting fact about you to keep for later chats. Offered when memory suggestions are on in Settings › Memory.".into(),
        risk: "Saves one sentence to memory, which every chat then reads. Changes no files.".into(),
        source: "Built-in".into(),
        permission: agent::permission_for(&state, memory::REMEMBER_TOOL)?,
    });
    out.push(ToolSetting {
        name: help::HELP_TOOL.into(),
        description: "Search Outrein's built-in user guide. Always offered when tools are on."
            .into(),
        risk: "Reads the guide that shipped with this version. Changes nothing.".into(),
        source: "Built-in".into(),
        permission: agent::permission_for(&state, help::HELP_TOOL)?,
    });
    out.push(ToolSetting {
        name: status::STATUS_TOOL.into(),
        description: "Read the model, memory, connections and voice in use. Always offered when tools are on.".into(),
        risk: "Reads current settings. Names, on or off, and counts only. Changes nothing.".into(),
        source: "Built-in".into(),
        permission: agent::permission_for(&state, status::STATUS_TOOL)?,
    });
    for (name, description, risk) in [
        (
            wiki::READ_TOOL,
            "Read a page of the project wiki. Offered in projects whose wiki is on.",
            "Reads the project's wiki folder. Changes nothing.",
        ),
        (
            wiki::SEARCH_TOOL,
            "Search the project wiki. Offered in projects whose wiki is on.",
            "Reads the project's wiki folder. Changes nothing.",
        ),
        (
            wiki::WRITE_TOOL,
            "Create or update a wiki page, keeping its index and log. Offered in projects whose wiki is on.",
            "Writes Markdown in the project's wiki folder, in the app's data. Never touches your files.",
        ),
    ] {
        out.push(ToolSetting {
            name: name.into(),
            description: description.into(),
            risk: risk.into(),
            source: "Built-in".into(),
            permission: agent::permission_for(&state, name)?,
        });
    }
    for (name, description, risk) in [
        (
            library::SEARCH_TOOL,
            "Search the project's library, or an assistant's own. Offered when there is something to find.",
            "Reads files you added and files chats made. Changes nothing.",
        ),
        (
            library::READ_TOOL,
            "Read a file from the project's library, or an assistant's own.",
            "Reads files you added and files chats made. Changes nothing.",
        ),
        (
            shelf::SAVE_TOOL,
            "Keep a file in the assistant's own library, for later chats. Offered to assistants.",
            "Saves a copy in the app's data, which that assistant can read in every later chat.",
        ),
        (
            shelf::COPY_TOOL,
            "Copy a file from the assistant's own library into the chat's folder. Offered to assistants.",
            "Adds a file to the chat's folder. Never replaces one.",
        ),
    ] {
        out.push(ToolSetting {
            name: name.into(),
            description: description.into(),
            risk: risk.into(),
            source: "Built-in".into(),
            permission: agent::permission_for(&state, name)?,
        });
    }
    out.push(ToolSetting {
        name: imageops::TRANSFORM_TOOL.into(),
        description: "Resize, crop, rotate, flip, convert or annotate an image. Needs no model."
            .into(),
        risk: "Reads an image from the chat or workspace and saves the result as a new file."
            .into(),
        source: "Built-in".into(),
        permission: agent::permission_for(&state, imageops::TRANSFORM_TOOL)?,
    });
    for (name, description, risk) in gitops::describe()
        .into_iter()
        .chain(computer::describe())
        .chain(connect::describe())
    {
        out.push(ToolSetting {
            name: name.into(),
            description: description.into(),
            risk: risk.into(),
            source: "Built-in".into(),
            permission: agent::permission_for(&state, name)?,
        });
    }
    for t in state.mcp.tools().await {
        out.push(ToolSetting {
            permission: agent::mcp_permission(&state, &t)?,
            risk: if t.description.is_empty() {
                format!("Runs `{}` on the {} server.", t.tool_name, t.server_name)
            } else {
                t.description.clone()
            },
            name: t.exposed_name,
            description: t.description,
            source: t.server_name,
        });
    }
    Ok(out)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct McpServerView {
    #[serde(flatten)]
    config: mcp::ServerConfig,
    status: mcp::ServerStatus,
    stderr: Vec<String>,
    has_auth_token: bool,
}

#[tauri::command]
fn list_mcp_servers(state: State<'_, AppState>) -> AppResult<Vec<McpServerView>> {
    let configs = db::list_mcp_servers(&state.db.lock().unwrap())?;
    Ok(configs
        .into_iter()
        .map(|config| {
            let status = state.mcp.status(&config.id);
            let stderr = state.mcp.recent_stderr(&config.id);
            let has_auth_token = config.has_auth_token();
            McpServerView {
                config,
                status,
                stderr,
                has_auth_token,
            }
        })
        .collect())
}

/// Saves new servers and starts the enabled ones. A server that fails to start
/// shows that in its status instead of failing the save.
async fn add_servers(state: &AppState, servers: Vec<mcp::ServerConfig>) -> AppResult<()> {
    {
        let conn = state.db.lock().unwrap();
        for s in &servers {
            db::insert_mcp_server(&conn, s)?;
        }
    }
    for s in servers.iter().filter(|s| s.enabled) {
        let _ = state.mcp.start(s).await;
    }
    Ok(())
}

#[tauri::command]
async fn add_mcp_server(
    state: State<'_, AppState>,
    name: String,
    command_line: Option<String>,
    env: Option<HashMap<String, String>>,
    url: Option<String>,
    headers: Option<HashMap<String, String>>,
    auth_token: Option<String>,
) -> AppResult<()> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::Other("enter a name".into()));
    }
    let url = url.and_then(|u| {
        let t = u.trim().to_string();
        (!t.is_empty()).then_some(t)
    });
    let (headers, imported) = mcp::split_imported_headers(headers.unwrap_or_default());
    let auth_token = auth_token
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .or(imported);
    let (command, args) = if let Some(url) = &url {
        mcp::http_transport_config(url, &headers, auth_token.as_deref())
            .map_err(AppError::Other)?;
        (String::new(), Vec::new())
    } else {
        let mut parts = mcp::split_command_line(&command_line.unwrap_or_default()).into_iter();
        let command = parts
            .next()
            .ok_or_else(|| AppError::Other("enter a command to run, or a server url".into()))?;
        (command, parts.collect())
    };
    let cfg = mcp::ServerConfig {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        command,
        args,
        env: env.unwrap_or_default(),
        enabled: true,
        url,
        headers,
        auth_token,
    };
    add_servers(&state, vec![cfg]).await
}

#[tauri::command]
async fn import_mcp_servers(state: State<'_, AppState>, json: String) -> AppResult<usize> {
    let servers = mcp::parse_import(&json)?;
    let n = servers.len();
    add_servers(&state, servers).await?;
    Ok(n)
}

fn find_server(state: &AppState, id: &str) -> AppResult<mcp::ServerConfig> {
    db::list_mcp_servers(&state.db.lock().unwrap())?
        .into_iter()
        .find(|s| s.id == id)
        .ok_or_else(|| AppError::Other("no such MCP server".into()))
}

#[tauri::command]
async fn set_mcp_server_enabled(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> AppResult<()> {
    db::set_mcp_enabled(&state.db.lock().unwrap(), &id, enabled)?;
    if enabled {
        let cfg = find_server(&state, &id)?;
        let _ = state.mcp.start(&cfg).await;
    } else {
        state.mcp.stop(&id).await;
    }
    Ok(())
}

#[tauri::command]
async fn restart_mcp_server(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let cfg = find_server(&state, &id)?;
    let _ = state.mcp.start(&cfg).await;
    Ok(())
}

#[tauri::command]
async fn remove_mcp_server(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.mcp.stop(&id).await;
    db::delete_mcp_server(&state.db.lock().unwrap(), &id)
}

#[tauri::command]
fn set_tool_permission(
    state: State<'_, AppState>,
    name: String,
    permission: Permission,
) -> AppResult<()> {
    let value = serde_json::to_value(permission).unwrap();
    let conn = state.db.lock().unwrap();
    db::set_setting(
        &conn,
        &agent::permission_key(&name),
        value.as_str().unwrap_or("ask"),
    )
}

#[tauri::command]
fn list_command_rules(state: State<'_, AppState>) -> AppResult<Vec<rules::CommandRule>> {
    rules::list(&state.db.lock().unwrap())
}

#[tauri::command]
fn add_command_rule(
    state: State<'_, AppState>,
    pattern: String,
    action: Permission,
) -> AppResult<rules::CommandRule> {
    rules::add(&state.db.lock().unwrap(), &pattern, action)
}

#[tauri::command]
fn remove_command_rule(state: State<'_, AppState>, id: String) -> AppResult<()> {
    rules::remove(&state.db.lock().unwrap(), &id)
}

#[tauri::command]
fn get_hook_settings(state: State<'_, AppState>) -> AppResult<hooks::HookSettings> {
    hooks::settings(&state.db.lock().unwrap())
}

#[tauri::command]
fn save_hook(state: State<'_, AppState>, hook: hooks::HookDraft) -> AppResult<hooks::Hook> {
    hooks::save(&state.db.lock().unwrap(), hook)
}

#[tauri::command]
fn remove_hook(state: State<'_, AppState>, id: String) -> AppResult<()> {
    hooks::remove(&state.db.lock().unwrap(), &id)
}

#[tauri::command]
fn set_hooks_enabled(state: State<'_, AppState>, enabled: bool) -> AppResult<()> {
    hooks::set_enabled(&state.db.lock().unwrap(), enabled)
}

#[tauri::command]
fn get_next_step_settings(state: State<'_, AppState>) -> AppResult<nextstep::NextStepSettings> {
    nextstep::load(&state.db.lock().unwrap())
}

#[tauri::command]
fn save_next_step_settings(
    state: State<'_, AppState>,
    settings: nextstep::NextStepSettings,
) -> AppResult<nextstep::NextStepSettings> {
    nextstep::save(&state.db.lock().unwrap(), &settings)
}

#[tauri::command]
fn get_subagent_settings(state: State<'_, AppState>) -> AppResult<subagent::SubagentSettings> {
    subagent::settings(&state.db.lock().unwrap())
}

#[tauri::command]
fn save_subagents(
    state: State<'_, AppState>,
    agents: Vec<subagent::SubagentDef>,
) -> AppResult<Vec<subagent::SubagentDef>> {
    subagent::save_all(&state.db.lock().unwrap(), agents)
}

#[tauri::command]
fn get_skill_settings(
    state: State<'_, AppState>,
    workspace: Option<String>,
) -> AppResult<skills::SkillSettings> {
    let ws = workspace
        .filter(|w| !w.trim().is_empty())
        .map(PathBuf::from);
    skills::settings(&state.db.lock().unwrap(), &state.data_dir, ws.as_deref())
}

#[tauri::command]
fn get_image_gen(state: State<'_, AppState>) -> AppResult<imagegen::ImageGenSettings> {
    imagegen::load(&state.db.lock().unwrap())
}

#[tauri::command]
fn set_image_gen(
    state: State<'_, AppState>,
    settings: imagegen::ImageGenSettings,
) -> AppResult<imagegen::ImageGenSettings> {
    imagegen::save(&state.db.lock().unwrap(), settings)
}

#[tauri::command]
fn get_transform_enabled(state: State<'_, AppState>) -> AppResult<bool> {
    imageops::enabled(&state.db.lock().unwrap())
}

#[tauri::command]
fn set_transform_enabled(state: State<'_, AppState>, enabled: bool) -> AppResult<()> {
    imageops::set_enabled(&state.db.lock().unwrap(), enabled)
}

/// Checks that the image backend answers, before the agent relies on it.
#[tauri::command]
async fn check_image_gen(
    state: State<'_, AppState>,
    settings: imagegen::ImageGenSettings,
) -> AppResult<String> {
    imagegen::check(&state.http, &settings, Some(state.image_engine.root()))
        .await
        .map_err(AppError::Other)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EngineModelStatus {
    #[serde(flatten)]
    model: imagemodels::CatalogModel,
    installed: bool,
    /// Bytes from an unfinished download, for "Resume".
    partial_bytes: u64,
    /// Free disk needed to set it up (and the engine, if not yet there).
    need_bytes: u64,
    recommended: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImageEngineStatus {
    /// Why this Mac can't run it; None when it can.
    unsupported: Option<String>,
    installed: bool,
    ram_bytes: Option<u64>,
    free_bytes: Option<u64>,
    /// Largest image side this Mac is given.
    side_cap: u32,
    models: Vec<EngineModelStatus>,
    process: imageengine::ProcessStatus,
    root: String,
    log_path: String,
}

/// Settings → Images: everything about the built-in engine in one answer.
#[tauri::command]
fn image_engine_status(state: State<'_, AppState>) -> ImageEngineStatus {
    let engine = &state.image_engine;
    let root = engine.root();
    let ram = imageengine::ram_bytes();
    let recommended = imagemodels::recommended(ram);
    ImageEngineStatus {
        unsupported: imageengine::this_mac_unsupported(),
        installed: imageengine::is_installed(root),
        ram_bytes: ram,
        free_bytes: disk::available(root),
        side_cap: imagemodels::side_cap(ram),
        models: imagemodels::catalog()
            .into_iter()
            .map(|m| EngineModelStatus {
                installed: imagemodels::is_installed(root, &m.id),
                partial_bytes: imagemodels::partial_bytes(root, &m.id),
                need_bytes: imagemodels::setup_need(
                    imageengine::is_installed(root),
                    &m,
                    imagemodels::partial_bytes(root, &m.id),
                ),
                recommended: m.id == recommended,
                model: m,
            })
            .collect(),
        process: engine.status(),
        root: root.display().to_string(),
        log_path: engine.log_path().display().to_string(),
    }
}

fn send_setup(on_event: &Channel<imageengine::SetupEvent>, event: imageengine::SetupEvent) {
    let _ = on_event.send(event);
}

/// Sets up the engine if needed and downloads a model. With `make_default`,
/// the model becomes the one image_generate uses and Built-in is selected.
#[tauri::command]
async fn install_image_model(
    state: State<'_, AppState>,
    model_id: String,
    make_default: bool,
    on_event: Channel<imageengine::SetupEvent>,
) -> AppResult<imagegen::ImageGenSettings> {
    let model = imagemodels::find(&model_id)
        .ok_or_else(|| AppError::Other(format!("`{model_id}` is not a built-in image model")))?;
    if let Some(reason) = imageengine::this_mac_unsupported() {
        return Err(AppError::Other(reason));
    }
    state.engine_cancel.store(false, Ordering::Relaxed);
    let _change = modelslocation::begin_change(&state.data_dir).map_err(AppError::Other)?;
    let root = state.image_engine.root().to_path_buf();
    let weights = modelslocation::home_for(&state.data_dir).join("engine");
    modelslocation::ensure_dir(&state.data_dir, &weights.join("models"))
        .map_err(AppError::Other)?;
    // Check the disk before downloading anything, engine included.
    if !imagemodels::is_installed(&root, &model.id)
        && let Some(free) = disk::available(&weights)
    {
        let need = imagemodels::setup_need(
            imageengine::is_installed(&root),
            &model,
            imagemodels::partial_bytes(&root, &model.id),
        );
        if free < need {
            return Err(AppError::Other(format!(
                "{} needs about {:.1} GB free to set up; this disk has {:.1} GB. Free some space, or choose a smaller model.",
                model.label(),
                need as f64 / 1e9,
                free as f64 / 1e9
            )));
        }
    }
    let listed = activity::begin(activity::Kind::ImageDownload, model.label())
        .stop_flag(state.engine_cancel.clone());
    let id = listed.id();
    let outcome: AppResult<imagegen::ImageGenSettings> = async {
        if !imageengine::is_installed(&root) {
            listed.detail("Setting up the image engine");
            imageengine::install(&state.http, &root, &state.engine_cancel, |e| {
                send_setup(&on_event, e)
            })
            .await
            .map_err(AppError::Other)?;
        }
        listed.detail("");
        let label = format!("Downloading {}", model.label());
        send_setup(
            &on_event,
            imageengine::SetupEvent::Step {
                label: label.clone(),
                done: None,
                total: None,
                bytes_per_sec: None,
            },
        );
        let download = imagemodels::Download {
            http: &state.http,
            hub: imagemodels::HUB,
            engine_root: &root,
            cancel: &state.engine_cancel,
            free: disk::available(&weights),
        };
        download
            .run(&model, |p| {
                listed.bytes(p.done, p.total);
                send_setup(
                    &on_event,
                    imageengine::SetupEvent::Step {
                        label: label.clone(),
                        done: Some(p.done),
                        total: Some(p.total),
                        bytes_per_sec: Some(p.bytes_per_sec),
                    },
                )
            })
            .await
            .map_err(|e| {
                if imagemodels::is_cancelled(&e) {
                    AppError::Other("Stopped. Press Resume to carry on where it left off.".into())
                } else {
                    AppError::Other(e)
                }
            })?;
        let conn = state.db.lock().unwrap();
        let mut settings = imagegen::load(&conn)?;
        if make_default || settings.engine_model.is_empty() {
            settings.engine_model = model.id.clone();
        }
        if make_default {
            settings.provider = "builtin".into();
        }
        let saved = imagegen::save(&conn, settings)?;
        send_setup(&on_event, imageengine::SetupEvent::Finished);
        Ok(saved)
    }
    .await;
    if let Err(e) = &outcome {
        let stopped =
            state.engine_cancel.load(Ordering::Relaxed) || e.to_string().contains("Stopped.");
        drop(listed);
        if !stopped {
            record_job_failure(&state, &id, &e.to_string());
        }
    }
    outcome
}

/// Stops a setup, a download or a test image.
#[tauri::command]
async fn cancel_image_setup(state: State<'_, AppState>) -> AppResult<()> {
    state.engine_cancel.store(true, Ordering::Relaxed);
    state.image_engine.cancel().await;
    Ok(())
}

#[tauri::command]
async fn delete_image_model(
    state: State<'_, AppState>,
    model_id: String,
) -> AppResult<imagegen::ImageGenSettings> {
    modelstore::delete_image(&state, &model_id).await
}

/// Stops the helper now, freeing its memory. It starts again when needed.
#[tauri::command]
async fn stop_image_engine(state: State<'_, AppState>) -> AppResult<()> {
    state.image_engine.stop().await;
    Ok(())
}

/// Deletes the whole engine folder: Python, libraries and models.
#[tauri::command]
async fn remove_image_engine(state: State<'_, AppState>) -> AppResult<imagegen::ImageGenSettings> {
    state.image_engine.stop().await;
    let root = state.image_engine.root().to_path_buf();
    if let Some(bin) = imageengine::user_bin_dir() {
        imageengine::remove_stray_links(&root, &bin);
    }
    if root.exists() {
        std::fs::remove_dir_all(&root)
            .map_err(|e| AppError::Other(format!("could not remove {}: {e}", root.display())))?;
    }
    let weights = modelslocation::home_for(&state.data_dir)
        .join("engine")
        .join("models");
    if weights.exists() && weights != root.join("models") {
        std::fs::remove_dir_all(&weights)
            .map_err(|e| AppError::Other(format!("could not remove {}: {e}", weights.display())))?;
    }
    let conn = state.db.lock().unwrap();
    let mut settings = imagegen::load(&conn)?;
    settings.engine_model.clear();
    if settings.provider == "builtin" {
        settings.provider = "off".into();
    }
    imagegen::save(&conn, settings)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EngineTestResult {
    /// Base64 PNG.
    image: String,
    text: String,
}

/// Makes one small image with the chosen model, for Settings' test button.
#[tauri::command]
async fn test_image_engine(
    state: State<'_, AppState>,
    on_event: Channel<imageengine::SetupEvent>,
) -> AppResult<EngineTestResult> {
    use base64::Engine as _;
    let settings = imagegen::load(&state.db.lock().unwrap())?;
    let model = imagemodels::find(&settings.engine_model)
        .ok_or_else(|| AppError::Other("choose a model first".into()))?;
    if !imageengine::model_ready(&state.data_dir, &model.id) {
        return Err(AppError::Other(format!(
            "{} isn't set up yet",
            model.label()
        )));
    }
    state.image_engine.set_idle_minutes(settings.idle_minutes);
    send_setup(
        &on_event,
        imageengine::SetupEvent::Step {
            label: format!("Loading {}", model.label()),
            done: None,
            total: None,
            bytes_per_sec: None,
        },
    );
    let job = imageengine::Job {
        prompt: "A red fox sitting in fresh snow at sunrise, soft light, photograph".into(),
        width: 512,
        height: 512,
        steps: model.steps,
        seed: 42,
        image_path: None,
        model,
    };
    let done = state
        .image_engine
        .generate(&job, |i, n| {
            send_setup(
                &on_event,
                imageengine::SetupEvent::Step {
                    label: format!("Step {i} of {n}"),
                    done: Some(u64::from(i)),
                    total: Some(u64::from(n)),
                    bytes_per_sec: None,
                },
            )
        })
        .await
        .map_err(|e| AppError::Other(imagegen::explain(&e)))?;
    send_setup(&on_event, imageengine::SetupEvent::Finished);
    Ok(EngineTestResult {
        image: base64::engine::general_purpose::STANDARD.encode(&done.bytes),
        text: format!(
            "{} made a 512×512 image in {:.1} s ({} steps{}{}).",
            job.model.label(),
            done.seconds,
            done.steps,
            if done.load_seconds >= 0.1 {
                format!(", {:.1} s of it loading the model", done.load_seconds)
            } else {
                String::new()
            },
            if done.peak_bytes > 0 {
                format!(", peak memory {:.1} GB", done.peak_bytes as f64 / 1e9)
            } else {
                String::new()
            }
        ),
    })
}

#[tauri::command]
fn get_chronicle_news(state: State<'_, AppState>) -> AppResult<news::Settings> {
    news::load(&state.db.lock().unwrap())
}
#[tauri::command]
fn set_chronicle_news(
    state: State<'_, AppState>,
    settings: news::Settings,
) -> AppResult<news::Settings> {
    news::save(&state.db.lock().unwrap(), settings)
}
#[tauri::command]
async fn chronicle_news(state: State<'_, AppState>, refresh: bool) -> AppResult<news::Feed> {
    let (settings, provider, previous) = {
        let conn = state.db.lock().unwrap();
        let settings = news::load(&conn)?;
        if !settings.enabled {
            return Ok(news::Feed::default());
        }
        let provider = websearch::load(&conn)?;
        if !provider.ready() {
            return Err(AppError::Other(
                "Configure web search in Settings → Tools.".into(),
            ));
        }
        if !refresh && let Some(feed) = news::cached(&conn, &settings, &provider, true)? {
            return Ok(feed);
        }
        let previous = news::cached(&conn, &settings, &provider, false)?;
        (settings, provider, previous)
    };
    let mut feed = news::fetch(&state.http, &provider, &settings).await;
    // A changed setting cancels delivery of an obsolete request.
    let conn = state.db.lock().unwrap();
    if news::load(&conn)? != settings {
        return Ok(news::Feed::default());
    }
    if feed.articles.is_empty() && !feed.warnings.is_empty() {
        if let Some(mut previous) = previous {
            previous.warnings = feed.warnings;
            previous
                .warnings
                .push("Showing the previous edition because the refresh failed.".into());
            return Ok(previous);
        }
        return Ok(feed);
    }
    news::store(&conn, &settings, &provider, &feed)?;
    if !feed.warnings.is_empty() {
        feed.warnings
            .insert(0, "Some topic searches could not be completed.".into());
    }
    Ok(feed)
}

#[tauri::command]
fn get_web_search(state: State<'_, AppState>) -> AppResult<serde_json::Value> {
    Ok(websearch::public_settings(websearch::load(
        &state.db.lock().unwrap(),
    )?))
}

#[tauri::command]
fn set_web_search(
    state: State<'_, AppState>,
    settings: websearch::WebSearchSettings,
) -> AppResult<serde_json::Value> {
    Ok(websearch::public_settings(websearch::save(
        &state.db.lock().unwrap(),
        settings,
    )?))
}

/// Runs one search with the given settings, saved or not, so Settings can
/// show that the provider answers before the model relies on it.
#[tauri::command]
async fn test_web_search(
    state: State<'_, AppState>,
    settings: websearch::WebSearchSettings,
    query: String,
) -> AppResult<Vec<websearch::SearchResult>> {
    websearch::search(&state.http, &settings, &query, Some(3))
        .await
        .map_err(AppError::Other)
}

#[tauri::command]
fn set_skills_enabled(state: State<'_, AppState>, enabled: bool) -> AppResult<()> {
    skills::set_enabled(&state.db.lock().unwrap(), enabled)
}

#[tauri::command]
fn set_skill_enabled(state: State<'_, AppState>, name: String, enabled: bool) -> AppResult<()> {
    skills::set_skill_enabled(&state.db.lock().unwrap(), &name, enabled)
}

#[tauri::command]
fn create_skill(
    state: State<'_, AppState>,
    name: String,
    description: String,
    body: String,
) -> AppResult<skills::Skill> {
    skills::create(&state.data_dir, &name, &description, &body)
}

#[tauri::command]
fn set_skill_invocation(state: State<'_, AppState>, name: String, mode: String) -> AppResult<()> {
    skills::set_invocation(&state.db.lock().unwrap(), &name, &mode)
}

/// Every skill found now, so a pack preview can name clashes.
fn all_skills(state: &AppState, workspace: Option<String>) -> AppResult<Vec<skills::Skill>> {
    let ws = workspace
        .filter(|w| !w.trim().is_empty())
        .map(PathBuf::from);
    skills::discover(&state.db.lock().unwrap(), &state.data_dir, ws.as_deref())
}

/// Downloads a skill pack from GitHub and lists what it holds. Installs nothing.
#[tauri::command]
async fn preview_skill_pack(
    state: State<'_, AppState>,
    source: String,
    workspace: Option<String>,
) -> AppResult<skillpacks::PackPreview> {
    let existing = all_skills(&state, workspace)?;
    skillpacks::preview(&state.http, &state.data_dir, &source, &existing).await
}

#[tauri::command]
fn read_skill_pack_file(
    state: State<'_, AppState>,
    staging: String,
    path: String,
) -> AppResult<String> {
    skillpacks::read_staged(&state.data_dir, &staging, &path)
}

#[tauri::command]
fn install_skill_pack(
    state: State<'_, AppState>,
    staging: String,
    skills: Vec<String>,
) -> AppResult<skillpacks::PackManifest> {
    skillpacks::install(&state.data_dir, &staging, &skills)
}

#[tauri::command]
fn discard_skill_pack(state: State<'_, AppState>, staging: String) -> AppResult<()> {
    skillpacks::discard(&state.data_dir, &staging)
}

#[tauri::command]
async fn check_skill_pack_update(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<skillpacks::UpdateCheck> {
    skillpacks::check_update(&state.http, &state.data_dir, &id).await
}

#[tauri::command]
async fn preview_skill_pack_update(
    state: State<'_, AppState>,
    id: String,
    workspace: Option<String>,
) -> AppResult<skillpacks::PackPreview> {
    let existing = all_skills(&state, workspace)?;
    skillpacks::preview_update(&state.http, &state.data_dir, &id, &existing).await
}

#[tauri::command]
fn remove_skill_pack(state: State<'_, AppState>, id: String) -> AppResult<()> {
    skillpacks::remove(&state.data_dir, &id)
}

// ---- Plugins (plugins.rs) ----

#[tauri::command]
fn list_marketplaces(state: State<'_, AppState>) -> Vec<marketplace::Marketplace> {
    marketplace::list(&state.data_dir)
}

/// Reads a marketplace (owner/repo, a github.com link, a folder, or an https
/// link to its marketplace.json) and saves it.
#[tauri::command]
async fn add_marketplace(
    state: State<'_, AppState>,
    source: String,
) -> AppResult<marketplace::Marketplace> {
    marketplace::add(&state.http, &state.data_dir, &source).await
}

#[tauri::command]
async fn refresh_marketplace(
    state: State<'_, AppState>,
    name: String,
) -> AppResult<marketplace::Marketplace> {
    marketplace::refresh(&state.http, &state.data_dir, &name).await
}

#[tauri::command]
fn remove_marketplace(state: State<'_, AppState>, name: String) -> AppResult<()> {
    marketplace::remove(&state.data_dir, &name)
}

/// Stages one plugin of a marketplace for the install dialog.
#[tauri::command]
async fn preview_marketplace_plugin(
    state: State<'_, AppState>,
    marketplace: String,
    plugin: String,
) -> AppResult<plugins::PluginPreview> {
    marketplace::preview_entry(&state.http, &state.data_dir, &marketplace, &plugin).await
}

/// Looks for updates to every GitHub and marketplace plugin now.
#[tauri::command]
async fn check_plugin_updates(state: State<'_, AppState>) -> AppResult<plugins::UpdateState> {
    Ok(plugins::check_all(&state.http, &state.data_dir, true).await)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PluginServerView {
    #[serde(flatten)]
    server: plugins::PluginServer,
    /// Approved for what it runs now.
    on: bool,
    /// Approved once, but what it runs has changed since.
    changed: bool,
    status: mcp::ServerStatus,
    stderr: Vec<String>,
    tools: Vec<String>,
    /// Settings it names that have no value yet: it won't start until set.
    missing: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PluginView {
    installed: plugins::Installed,
    /// What the folder holds now. None when it can't be read.
    plugin: Option<plugins::Plugin>,
    error: Option<String>,
    servers: Vec<PluginServerView>,
    /// Its hooks are approved for what they run now.
    hooks_on: bool,
    /// Its hooks were approved, but have changed since: they don't run.
    hooks_changed: bool,
    /// A newer commit, found by the daily check.
    update: Option<String>,
    /// What it adds to each request where it's on.
    cost: plugins::PluginCost,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TriedServer {
    tools: Vec<TriedTool>,
    error: Option<String>,
    stderr: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TriedTool {
    name: String,
    description: String,
}

fn plugin_prefix(id: &str) -> String {
    format!("{}{id}:", plugins::SERVER_ID_PREFIX)
}

/// Stops a plugin's servers and starts the ones that should run now.
async fn sync_plugin(state: &AppState, id: &str) {
    let prefix = plugin_prefix(id);
    for sid in plugins::all_server_ids(&state.data_dir) {
        if sid.starts_with(&prefix) {
            state.mcp.stop(&sid).await;
        }
    }
    for cfg in plugins::active_servers(&state.data_dir, None) {
        if cfg.id.starts_with(&prefix) {
            let _ = state.mcp.start(&cfg).await;
        }
    }
}

#[tauri::command]
async fn list_plugins(state: State<'_, AppState>) -> AppResult<Vec<PluginView>> {
    let tools = state.mcp.tools().await;
    let updates = plugins::updates(&state.data_dir);
    let skills = skills::discover(&state.db.lock().unwrap(), &state.data_dir, None)?;
    let agents = plugins::agents(&state.data_dir);
    let mut out = Vec::new();
    for installed in plugins::list(&state.data_dir) {
        let (plugin, error) = match plugins::load(&state.data_dir, &installed) {
            Ok(p) => (Some(p), None),
            Err(e) => (None, Some(e.to_string())),
        };
        let servers = plugin
            .iter()
            .flat_map(|p| p.servers.iter().map(move |s| (p, s)))
            .map(|(p, s)| {
                let id = plugins::server_id(&installed.id, &s.name);
                PluginServerView {
                    missing: plugins::missing_settings(&installed, p, s),
                    on: installed.approved(s),
                    changed: installed.changed(s),
                    status: state.mcp.status(&id),
                    stderr: state.mcp.recent_stderr(&id),
                    tools: tools
                        .iter()
                        .filter(|t| t.server_id == id)
                        .map(|t| t.tool_name.clone())
                        .collect(),
                    server: s.clone(),
                }
            })
            .collect();
        let update = updates.available.get(&installed.id).cloned();
        let hooks_on = plugin.as_ref().is_some_and(|p| installed.hooks_approved(p));
        let hooks_changed = plugin.as_ref().is_some_and(|p| installed.hooks_changed(p));
        let cost = plugins::cost_of(&installed.id, &tools, &skills, &agents);
        out.push(PluginView {
            cost,
            installed,
            plugin,
            error,
            servers,
            hooks_on,
            hooks_changed,
            update,
        });
    }
    Ok(out)
}

/// Looks up a plugin (a folder, or a GitHub repository or folder link) and
/// lists what it holds. Installs nothing.
#[tauri::command]
async fn preview_plugin(
    state: State<'_, AppState>,
    source: String,
) -> AppResult<plugins::PluginPreview> {
    plugins::preview(&state.http, &state.data_dir, &source).await
}

#[tauri::command]
fn read_plugin_file(
    state: State<'_, AppState>,
    staging: Option<String>,
    local: Option<String>,
    path: String,
) -> AppResult<String> {
    plugins::read_file(&state.data_dir, staging.as_deref(), local.as_deref(), &path)
}

/// Starts one server of a plugin that isn't installed yet, lists its tools
/// and stops it, so the person sees what the model would get.
#[tauri::command]
async fn try_plugin_server(
    state: State<'_, AppState>,
    staging: Option<String>,
    local: Option<String>,
    server: String,
    config: Option<std::collections::BTreeMap<String, serde_json::Value>>,
) -> AppResult<TriedServer> {
    let cfg = plugins::staged_server(
        &state.data_dir,
        staging.as_deref(),
        local.as_deref(),
        &server,
        &config.unwrap_or_default(),
    )?;
    let _ = std::fs::create_dir_all(
        cfg.env
            .get("CLAUDE_PLUGIN_DATA")
            .map(PathBuf::from)
            .unwrap_or_default(),
    );
    let trial = mcp::McpManager::default();
    let started = trial.start(&cfg).await;
    let tools = trial
        .tools()
        .await
        .into_iter()
        .map(|t| TriedTool {
            name: t.tool_name,
            description: t.description,
        })
        .collect();
    let stderr = trial.recent_stderr(&cfg.id);
    trial.stop(&cfg.id).await;
    Ok(TriedServer {
        tools,
        error: started.err().map(|e| e.to_string()),
        stderr,
    })
}

#[tauri::command]
async fn install_plugin(
    state: State<'_, AppState>,
    staging: Option<String>,
    local: Option<String>,
    choice: plugins::Choice,
) -> AppResult<plugins::Installed> {
    let preview_id = match (&staging, &local) {
        (_, Some(l)) => plugins::preview_local(&state.data_dir, std::path::Path::new(l))?.id,
        _ => String::new(),
    };
    // Stop the old version's servers before its files are swapped.
    if !preview_id.is_empty() {
        sync_stop(&state, &preview_id).await;
    }
    let installed = plugins::install(
        &state.data_dir,
        staging.as_deref(),
        local.as_deref(),
        &choice,
    )?;
    sync_plugin(&state, &installed.id).await;
    Ok(installed)
}

async fn sync_stop(state: &AppState, id: &str) {
    let prefix = plugin_prefix(id);
    for sid in plugins::all_server_ids(&state.data_dir) {
        if sid.starts_with(&prefix) {
            state.mcp.stop(&sid).await;
        }
    }
}

/// Saves a plugin's settings (secrets to the Keychain) and restarts its
/// servers so they pick the new values up.
#[tauri::command]
async fn configure_plugin(
    state: State<'_, AppState>,
    id: String,
    config: std::collections::BTreeMap<String, serde_json::Value>,
) -> AppResult<plugins::Installed> {
    let installed = plugins::configure(&state.data_dir, &id, &config)?;
    sync_plugin(&state, &id).await;
    Ok(installed)
}

#[tauri::command]
fn discard_plugin_preview(state: State<'_, AppState>, staging: String) -> AppResult<()> {
    plugins::discard(&state.data_dir, &staging)
}

#[tauri::command]
async fn set_plugin_enabled(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> AppResult<()> {
    plugins::set_enabled(&state.data_dir, &id, enabled)?;
    sync_plugin(&state, &id).await;
    Ok(())
}

/// Sets where a plugin is on: everywhere, only in some projects, or all but some.
#[tauri::command]
fn set_plugin_scope(
    state: State<'_, AppState>,
    id: String,
    scope: plugins::Scope,
) -> AppResult<plugins::Installed> {
    plugins::set_scope(&state.data_dir, &id, scope)
}

/// Turns a plugin on or off in one project. Turning on a disabled plugin
/// enables it for that project only.
#[tauri::command]
async fn set_plugin_in_project(
    state: State<'_, AppState>,
    id: String,
    project: String,
    on: bool,
) -> AppResult<plugins::Installed> {
    let was = plugins::get(&state.data_dir, &id)?.enabled;
    let inst = plugins::set_in_project(&state.data_dir, &id, &project, on)?;
    if inst.enabled != was {
        sync_plugin(&state, &id).await;
    }
    Ok(inst)
}

/// What plugins add to each request in a project (or in chats outside any
/// project), with a warning past about 40 tools or 15% of the window.
pub(crate) async fn plugin_budget_for(
    state: &AppState,
    project: Option<&str>,
    model: Option<String>,
) -> AppResult<plugins::Budget> {
    let project_model = match project {
        Some(id) => projects::get(&state.db.lock().unwrap(), id)?.and_then(|p| p.model),
        None => None,
    };
    let window = match project_model.or(model) {
        Some(m) => effective_prefs(state, &m).await?.num_ctx,
        None => context::DEFAULT_NUM_CTX,
    };
    let hidden = plugins::hidden_here(&state.data_dir, project);
    let tools: Vec<mcp::McpTool> = state
        .mcp
        .tools()
        .await
        .into_iter()
        .filter(|t| !plugins::is_hidden(&t.server_id, &hidden))
        .collect();
    let own = tools
        .iter()
        .filter(|t| plugins::plugin_of(&t.server_id).is_none())
        .count();
    let skills = skills::discover(&state.db.lock().unwrap(), &state.data_dir, None)?;
    let agents = plugins::agents(&state.data_dir);
    Ok(plugins::budget(
        &state.data_dir,
        project,
        window,
        tools::specs().len() + own,
        &tools,
        &skills,
        &agents,
    ))
}

#[tauri::command]
async fn plugin_budget(
    state: State<'_, AppState>,
    project: Option<String>,
    model: Option<String>,
) -> AppResult<plugins::Budget> {
    plugin_budget_for(&state, project.as_deref(), model).await
}

/// Plugins the project folder's `.claude/settings.json` asks for. Offered,
/// never turned on by themselves.
#[tauri::command]
fn plugin_suggestions(
    state: State<'_, AppState>,
    project: String,
) -> AppResult<Vec<plugins::Suggestion>> {
    let p = projects::get(&state.db.lock().unwrap(), &project)?
        .ok_or_else(|| AppError::Other("That project no longer exists.".into()))?;
    Ok(match p.workspace {
        Some(folder) => plugins::suggestions(
            &state.data_dir,
            std::path::Path::new(&folder),
            Some(&project),
        ),
        None => Vec::new(),
    })
}

/// Plugins that are off where `chat` is (in no project when there's no chat).
fn hidden_for(state: &AppState, chat: Option<&str>) -> Vec<String> {
    match chat {
        Some(c) => agent::hidden_plugins(state, c),
        None => plugins::hidden_here(&state.data_dir, None),
    }
}

/// Panels of plugins that are on where `chat` is.
#[tauri::command]
async fn list_plugin_panels(
    app: tauri::AppHandle,
    chat: Option<String>,
) -> AppResult<Vec<plugins::PanelEntry>> {
    on_worker(app, move |state| {
        let project = match chat.as_deref() {
            Some(c) => projects::for_chat(&state.db.lock().unwrap(), c)?.map(|p| p.id),
            None => None,
        };
        Ok(plugins::panels(&state.data_dir, project.as_deref()))
    })
    .await
}

/// One panel's page with its own files folded in. Read only when opened.
#[tauri::command]
fn open_plugin_panel(
    state: State<'_, AppState>,
    chat: Option<String>,
    plugin: String,
    panel: String,
) -> AppResult<String> {
    let inst = plugins::get(&state.data_dir, &plugin)?;
    if !inst.enabled || hidden_for(&state, chat.as_deref()).contains(&plugin) {
        return Err(AppError::Other(format!("{} is off here.", inst.name)));
    }
    plugins::open_panel(&state.data_dir, &plugin, &panel)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PanelToolResult {
    ok: bool,
    output: String,
    /// The tool is set to Ask: call again with `approved` once the person says yes.
    needs_approval: bool,
    /// The tool's name in Agent & Tools.
    tool: String,
}

/// Most characters of a tool's output handed back to a panel.
const PANEL_TOOL_OUTPUT: usize = 100_000;

/// A panel calls one of its own plugin's MCP tools. Its permission in Agent &
/// Tools applies: Deny refuses, Ask comes back as `needsApproval` until the
/// person approves this call in the app. No other plugin's tools, and none of
/// the built-in ones.
#[tauri::command]
async fn plugin_panel_tool(
    state: State<'_, AppState>,
    chat: Option<String>,
    plugin: String,
    tool: String,
    arguments: serde_json::Value,
    approved: bool,
) -> AppResult<PanelToolResult> {
    let inst = plugins::get(&state.data_dir, &plugin)?;
    if !inst.enabled || hidden_for(&state, chat.as_deref()).contains(&plugin) {
        return Err(AppError::Other(format!("{} is off here.", inst.name)));
    }
    let found = state.mcp.tools().await.into_iter().find(|t| {
        plugins::plugin_of(&t.server_id) == Some(plugin.as_str())
            && (t.tool_name == tool || t.exposed_name == tool)
    });
    let Some(t) = found else {
        return Err(AppError::Other(format!(
            "{} has no running tool named `{tool}`.",
            inst.name
        )));
    };
    let args = if arguments.is_null() {
        serde_json::json!({})
    } else {
        arguments
    };
    let name = t.exposed_name.clone();
    match agent::permission_for(&state, &name)? {
        Permission::Deny => {
            return Ok(PanelToolResult {
                ok: false,
                output: format!("`{name}` is set to Deny in Agent & Tools."),
                needs_approval: false,
                tool: name,
            });
        }
        Permission::Ask if !approved => {
            return Ok(PanelToolResult {
                ok: false,
                output: String::new(),
                needs_approval: true,
                tool: name,
            });
        }
        _ => {}
    }
    let (ok, output) = state.mcp.call(&t, &args).await;
    Ok(PanelToolResult {
        ok,
        output: output.chars().take(PANEL_TOOL_OUTPUT).collect(),
        needs_approval: false,
        tool: name,
    })
}

#[tauri::command]
fn set_plugin_skills(state: State<'_, AppState>, id: String, enabled: bool) -> AppResult<()> {
    plugins::set_skills(&state.data_dir, &id, enabled).map(|_| ())
}

#[tauri::command]
fn set_plugin_agents(state: State<'_, AppState>, id: String, enabled: bool) -> AppResult<()> {
    plugins::set_agents(&state.data_dir, &id, enabled).map(|_| ())
}

/// Turns a plugin's hooks on (approving what they run now) or off.
#[tauri::command]
fn set_plugin_hooks(state: State<'_, AppState>, id: String, enabled: bool) -> AppResult<()> {
    plugins::set_hooks(&state.data_dir, &id, enabled).map(|_| ())
}

/// Turns one of a plugin's servers on (approving what it runs now) or off.
#[tauri::command]
async fn set_plugin_server(
    state: State<'_, AppState>,
    id: String,
    server: String,
    enabled: bool,
) -> AppResult<()> {
    plugins::set_server(&state.data_dir, &id, &server, enabled)?;
    sync_plugin(&state, &id).await;
    Ok(())
}

#[tauri::command]
async fn restart_plugin(state: State<'_, AppState>, id: String) -> AppResult<()> {
    plugins::get(&state.data_dir, &id)?;
    sync_plugin(&state, &id).await;
    Ok(())
}

#[tauri::command]
async fn remove_plugin(state: State<'_, AppState>, id: String, keep_data: bool) -> AppResult<()> {
    sync_stop(&state, &id).await;
    plugins::remove(&state.data_dir, &id, keep_data)
}

#[tauri::command]
async fn check_plugin_update(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<skillpacks::UpdateCheck> {
    plugins::check_update(&state.http, &state.data_dir, &id).await
}

#[tauri::command]
async fn preview_plugin_update(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<plugins::PluginPreview> {
    plugins::preview_update(&state.http, &state.data_dir, &id).await
}

// ---- Sleep mode (night.rs) ----

#[tauri::command]
fn sleep_status() -> night::Status {
    night::status()
}

/// Starts a night in the background. The `sleep-state` event reports it.
#[tauri::command]
async fn go_to_sleep(app: tauri::AppHandle, options: night::StartOptions) -> AppResult<()> {
    if night::status().state != "awake" {
        return Err(AppError::Other("Outrein is already asleep.".into()));
    }
    // Battery and model problems are reported before the screen changes.
    {
        let state = app.state::<AppState>();
        let settings = night::load_settings(&state.db.lock().unwrap())?;
        let model = options
            .model
            .clone()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(settings.model.clone());
        if model.is_empty() {
            return Err(AppError::Other("Pick a model to sleep with.".into()));
        }
        if settings.only_on_ac && !options.allow_battery && night::on_battery() {
            return Err(AppError::Other(
                "This Mac is on battery, so Outrein won't sleep. Plug it in, or allow sleeping on battery.".into(),
            ));
        }
    }
    spawn_night(&app, options);
    Ok(())
}

/// Runs a night in the background; the `sleep-state` event reports it.
fn spawn_night(app: &tauri::AppHandle, options: night::StartOptions) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = handle.state::<AppState>();
        let emitter = handle.clone();
        let emit = move |s: &night::Status| {
            let _ = emitter.emit("sleep-state", s);
        };
        if let Err(e) = night::run(&state, options, &emit).await {
            eprintln!("sleep: {e}");
        }
    });
}

/// Everything Outrein is doing right now, for the Running Now panel.
#[tauri::command]
fn activity_now(state: State<'_, AppState>) -> activity::Now {
    let now = activity::now(&state);
    let _ = activity_log::sync(&state.db.lock().unwrap(), &now.jobs);
    now
}

/// Running, Needs you, and Done, for the Activity screen.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ActivityFeed {
    running: Vec<activity::View>,
    needs: Vec<activity_log::Need>,
    done: Vec<activity_log::Record>,
    /// What waits in other tools, which this list doesn't show.
    elsewhere: usize,
    badge: usize,
}

#[tauri::command]
async fn activity_feed(app: tauri::AppHandle) -> AppResult<ActivityFeed> {
    on_worker(app, |state| {
        let now = activity::now(state);
        let conn = state.db.lock().unwrap();
        activity_log::sync(&conn, &now.jobs)?;
        let mut needs = activity_log::needs_from_live(&now.jobs);
        needs.extend(activity_log::extra_needs(&conn, &now.jobs)?);
        let done = activity_log::list_done(&conn)?;
        let elsewhere = outside_work(state, &conn, chrono::Utc::now().timestamp_millis())?
            .iter()
            .filter(|w| w.stage == roost::Stage::Waiting)
            .count();
        let waiting = needs.len() + elsewhere;
        let unseen = activity_log::unseen_finished(&conn)?;
        Ok(ActivityFeed {
            running: now
                .jobs
                .into_iter()
                .filter(|j| j.state != activity::State::Waiting)
                .collect(),
            needs,
            done,
            elsewhere,
            badge: waiting + unseen,
        })
    })
    .await
}

/// Today's work and what waits for the person, for the Roost screen.
/// `day_start` is midnight where the person is, in Unix milliseconds.
#[tauri::command]
async fn roost_feed(app: tauri::AppHandle, day_start: i64) -> AppResult<Vec<roost::Work>> {
    on_worker(app, move |state| {
        roost::tools::watched();
        all_work(state, day_start)
    })
    .await
}

pub(crate) fn all_work(state: &AppState, day_start: i64) -> AppResult<Vec<roost::Work>> {
    let now = activity::now(state);
    let conn = state.db.lock().unwrap();
    activity_log::sync(&conn, &now.jobs)?;
    let mut work = roost::outrein(&conn, &now.jobs, day_start)?;
    work.extend(outside_work(state, &conn, day_start)?);
    Ok(work)
}

/// What Roost says to "What needs me?", asked in the chat `here`.
pub(crate) fn what_needs_you(
    state: &AppState,
    here: Option<&str>,
) -> AppResult<roost::ask::Answer> {
    let now = chrono::Utc::now().timestamp_millis();
    Ok(roost::ask::answer(&all_work(state, now)?, here, now))
}

/// The same work on cards, with the open issues of the person's repositories.
#[tauri::command]
async fn roost_board(app: tauri::AppHandle, day_start: i64) -> AppResult<roost::board::Board> {
    on_worker(app, move |state| {
        roost::tools::watched();
        roost::board::watched();
        board_now(state, day_start)
    })
    .await
}

pub(crate) fn board_now(state: &AppState, day_start: i64) -> AppResult<roost::board::Board> {
    let now = activity::now(state);
    let conn = state.db.lock().unwrap();
    activity_log::sync(&conn, &now.jobs)?;
    let at = chrono::Utc::now().timestamp_millis();
    let mut work = roost::outrein(&conn, &now.jobs, day_start)?;
    work.extend(roost::others(&conn, &state.data_dir, day_start, at)?);
    roost::board::board(&conn, &state.data_dir, work, day_start)
}

#[cfg(test)]
#[path = "roost/initiative_command_tests.rs"]
mod initiative_command_tests;

// Initiative planning stays in the main window; it never starts an agent or writes GitHub.
fn roost_planning_window(label: &str) -> AppResult<()> {
    if label != "main" {
        return Err(AppError::Other("Manage the initiative from Roost.".into()));
    }
    Ok(())
}
#[tauri::command]
async fn roost_initiatives(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> AppResult<Vec<roost::store::Initiative>> {
    roost_planning_window(window.label())?;
    on_worker(app, |state| {
        roost::initiative::list(&state.db.lock().unwrap())
    })
    .await
}
#[tauri::command]
async fn roost_initiative_plan(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    initiative: String,
) -> AppResult<roost::initiative::Plan> {
    roost_planning_window(window.label())?;
    on_worker(app, move |state| {
        roost::initiative::read(&state.db.lock().unwrap(), &initiative)
    })
    .await
}
#[tauri::command]
async fn roost_import_initiative(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    locator: String,
    initiative: Option<String>,
    expected_version: Option<String>,
) -> AppResult<roost::initiative::Plan> {
    roost_planning_window(window.label())?;
    let locator = roost::initiative::source::Locator::parse(&locator)?;
    let check_id = initiative.clone();
    let check_version = expected_version.clone();
    on_worker(app.clone(), move |state| {
        let conn = state.db.lock().unwrap();
        roost::initiative::allow_import(
            &conn,
            check_id
                .as_deref()
                .map(|id| (id, check_version.as_deref().unwrap_or(""))),
        )?;
        Ok(())
    })
    .await?;
    let observation = tokio::time::timeout(
        std::time::Duration::from_secs(120),
        roost::initiative::source::fetch(&locator),
    )
    .await
    .unwrap_or_else(|_| roost::initiative::source::Observation {
        errors: vec!["Import timed out; previous data is retained.".into()],
        ..Default::default()
    });
    on_worker(app, move |state| {
        let conn = state.db.lock().unwrap();
        roost::initiative::allow_import(
            &conn,
            initiative
                .as_deref()
                .map(|id| (id, expected_version.as_deref().unwrap_or(""))),
        )?;
        roost::initiative::import(
            &conn,
            &observation,
            initiative.as_deref(),
            chrono::Utc::now().timestamp_millis(),
        )
    })
    .await
}
#[tauri::command]
async fn roost_preview_dependencies(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    edit: roost::initiative::Edit,
) -> AppResult<roost::initiative::Impact> {
    roost_planning_window(window.label())?;
    on_worker(app, move |state| {
        roost::initiative::preview(&state.db.lock().unwrap(), &edit)
    })
    .await
}
#[tauri::command]
async fn roost_save_dependencies(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    edit: roost::initiative::Edit,
) -> AppResult<roost::initiative::Plan> {
    roost_planning_window(window.label())?;
    on_worker(app, move |state| {
        roost::initiative::save(
            &state.db.lock().unwrap(),
            &edit,
            chrono::Utc::now().timestamp_millis(),
        )
    })
    .await
}
#[tauri::command]
async fn roost_initiative_child(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    initiative: String,
    expected_version: String,
    title: String,
    instructions: String,
) -> AppResult<roost::initiative::Plan> {
    roost_planning_window(window.label())?;
    on_worker(app, move |state| {
        roost::initiative::local_child(
            &state.db.lock().unwrap(),
            &initiative,
            &expected_version,
            &title,
            &instructions,
            chrono::Utc::now().timestamp_millis(),
        )
    })
    .await
}

/// What starting an assistant on a card would do. It starts nothing.
#[tauri::command]
async fn roost_start_plan(
    app: tauri::AppHandle,
    card: String,
    job: String,
    tool: String,
) -> AppResult<roost::start::Plan> {
    on_worker(app, move |state| start_plan(state, &card, &job, &tool)).await
}

pub(crate) fn start_plan(
    state: &AppState,
    card: &str,
    job: &str,
    tool: &str,
) -> AppResult<roost::start::Plan> {
    let tool = roost::tools::Tool::from_id(tool)
        .ok_or_else(|| AppError::Other("Roost can't start that assistant.".into()))?;
    let day = chrono::Utc::now().timestamp_millis();
    let board = board_now(state, day)?;
    let found = board.cards.iter().find(|c| c.id == card);
    let found = found.ok_or_else(|| AppError::Other("That card is gone.".into()))?;
    roost::start::plan(&state.db.lock().unwrap(), found, job, tool)
}

/// Writes down that the person takes a card to an assistant in the cloud. It
/// starts nothing: they send the words themselves.
#[tauri::command]
async fn roost_hand(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    card: String,
    to: String,
) -> AppResult<()> {
    if window.label() != "main" {
        return Err(AppError::Other("Hand it over from Roost.".into()));
    }
    on_worker(app, move |state| {
        let board = board_now(state, chrono::Utc::now().timestamp_millis())?;
        let found = board.cards.iter().find(|c| c.id == card);
        let found = found.ok_or_else(|| AppError::Other("That card is gone.".into()))?;
        roost::hand::hand(&state.db.lock().unwrap(), found, &to)
    })
    .await
}

/// The card waits for nobody in the cloud any more.
#[tauri::command]
fn roost_hand_back(state: State<'_, AppState>, card: String) -> AppResult<()> {
    let now = chrono::Utc::now().timestamp_millis();
    roost::store::end_handover(&state.db.lock().unwrap(), &card, now)
}

#[tauri::command]
fn roost_hands(state: State<'_, AppState>) -> AppResult<Vec<roost::hand::Choice>> {
    roost::hand::choices(&state.db.lock().unwrap())
}

#[tauri::command]
fn roost_set_hand(state: State<'_, AppState>, id: String, on: bool) -> AppResult<()> {
    roost::hand::choose(&state.db.lock().unwrap(), &id, on)
}

/// Starts an assistant on a card. `plan` is what the person just saw, and when
/// it isn't what would happen now, nothing starts.
#[tauri::command]
async fn roost_start(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    plan: roost::start::Plan,
) -> AppResult<()> {
    if window.label() != "main" {
        return Err(AppError::Other("Start it from Roost.".into()));
    }
    begin_work(&phone::commands::host(app), plan).await
}

/// [`on_worker`], for what a phone may do too.
async fn for_host<T, F>(host: &phone::AnyHost, work: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> AppResult<T> + Send + 'static,
{
    let host = host.clone();
    tauri::async_runtime::spawn_blocking(move || work(host.state()))
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
}

/// Starts what the person just saw and said yes to, here or on their phone.
pub(crate) async fn begin_work(host: &phone::AnyHost, plan: roost::start::Plan) -> AppResult<()> {
    use roost::start;
    let _turn = start::TURN.lock().await;
    let list = start::list().await?;
    let now = chrono::Utc::now().timestamp_millis();
    let plan = for_host(host, move |state| {
        if start_plan(state, &plan.card, &plan.job, &plan.tool)? != plan {
            return Err(AppError::Other(
                "The card changed. Look at what would start now, and press Start again.".into(),
            ));
        }
        let conn = state.db.lock().unwrap();
        start::room(&start::all(&conn)?, &plan.card, &list, now)?;
        Ok(plan)
    })
    .await?;
    if !plan.commit.is_empty() {
        git::need_commit(std::path::Path::new(&plan.folder), &plan.commit)
            .await
            .map_err(|e| {
                AppError::Other(format!(
                    "Couldn't get the pull request's newest commit: {e}"
                ))
            })?;
    } else if plan.copy.is_none() {
        // Without GitHub, it begins at the newest this Mac knows.
        let _ = git::newest(std::path::Path::new(&plan.folder)).await;
    }
    let (plan, folder) = for_host(host, move |state| {
        let conn = state.db.lock().unwrap();
        let folder = start::copy(&conn, &state.data_dir, &plan, now)?;
        Ok((plan, folder))
    })
    .await?;
    let session = start::launch(&plan, &folder).await?;
    for_host(host, move |state| {
        let conn = state.db.lock().unwrap();
        start::keep(&conn, &folder, &session, now)?;
        if plan.job != "build" {
            return Ok(());
        }
        // Once it ends without a pull request, the card waits there.
        roost::board::set_ready(&conn, &plan.card, true)
    })
    .await
}

#[tauri::command]
async fn roost_copies(app: tauri::AppHandle) -> AppResult<Vec<roost::start::Copy>> {
    on_worker(app, |state| roost::start::copies(&state.db.lock().unwrap())).await
}

/// Removes the copy a start made, when nobody is there and nothing is lost.
#[tauri::command]
async fn roost_remove_copy(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    folder: String,
) -> AppResult<()> {
    use roost::start;
    if window.label() != "main" {
        return Err(AppError::Other("Remove it from Roost.".into()));
    }
    let _turn = start::TURN.lock().await;
    let list = start::list().await?;
    let now = chrono::Utc::now().timestamp_millis();
    let of = folder.clone();
    let end = on_worker(app.clone(), move |state| {
        start::free(&state.db.lock().unwrap(), &state.data_dir, &of, &list, now)
    })
    .await?;
    if let Some(session) = end {
        start::stop(&session).await?;
    }
    on_worker(app, move |state| {
        start::remove(&state.db.lock().unwrap(), &folder)
    })
    .await
}

/// Stops a session that Roost started. What it did stays.
#[tauri::command]
async fn roost_stop(app: tauri::AppHandle, session: String) -> AppResult<()> {
    end_work(&phone::commands::host(app), session).await
}

/// Stops a session, if Roost started it.
pub(crate) async fn end_work(host: &phone::AnyHost, session: String) -> AppResult<()> {
    use roost::start;
    let session = for_host(host, move |state| {
        start::ours(&state.db.lock().unwrap(), &session)
    })
    .await?
    .ok_or_else(|| AppError::Other("Roost didn't start that session.".into()))?;
    start::stop(&session).await?;
    for_host(host, move |state| {
        start::stopped(&state.db.lock().unwrap(), &session)
    })
    .await
}

/// Says that the person wants a card next, or takes that back.
#[tauri::command]
async fn roost_card_ready(app: tauri::AppHandle, card: String, ready: bool) -> AppResult<()> {
    on_worker(app, move |state| {
        roost::board::set_ready(&state.db.lock().unwrap(), &card, ready)
    })
    .await
}

/// The projects a card can be for, and which are hidden.
#[tauri::command]
async fn roost_projects(app: tauri::AppHandle) -> AppResult<Vec<roost::board::Place>> {
    on_worker(app, |state| roost::board::places(&state.db.lock().unwrap())).await
}

/// Hides a project from the board, the menu and Today, or brings it back.
#[tauri::command]
async fn roost_hide_project(app: tauri::AppHandle, id: String, hidden: bool) -> AppResult<()> {
    on_worker(app, move |state| {
        roost::board::hide_project(&state.db.lock().unwrap(), &id, hidden)
    })
    .await
}

/// Keeps who should build, test or review a card, or every card when `card` is empty.
#[tauri::command]
async fn roost_choose_crew(
    app: tauri::AppHandle,
    card: String,
    job: String,
    who: Vec<String>,
) -> AppResult<()> {
    on_worker(app, move |state| {
        roost::board::choose(&state.db.lock().unwrap(), &card, &job, &who)
    })
    .await
}

/// Writes a card of the person's own, or changes it. Says its number.
#[tauri::command]
async fn roost_save_card(
    app: tauri::AppHandle,
    number: Option<i64>,
    title: String,
    note: String,
    project: Option<String>,
) -> AppResult<i64> {
    on_worker(app, move |state| {
        let conn = state.db.lock().unwrap();
        roost::own::save(&conn, number, &title, &note, project.as_deref())
    })
    .await
}

#[tauri::command]
async fn roost_finish_card(app: tauri::AppHandle, number: i64, done: bool) -> AppResult<()> {
    on_worker(app, move |state| {
        let now = chrono::Utc::now().timestamp_millis();
        roost::own::finish(&state.db.lock().unwrap(), number, done, now)
    })
    .await
}

#[tauri::command]
async fn roost_delete_card(app: tauri::AppHandle, number: i64) -> AppResult<()> {
    on_worker(app, move |state| {
        roost::own::delete(&mut state.db.lock().unwrap(), number)
    })
    .await
}

fn outside_work(
    state: &AppState,
    conn: &Connection,
    day_start: i64,
) -> AppResult<Vec<roost::Work>> {
    let now = chrono::Utc::now().timestamp_millis();
    let mut work = roost::others(conn, &state.data_dir, day_start, now)?;
    work.extend(roost::github::pulls(conn)?);
    Ok(work)
}

/// What began to wait and is worth telling. The menu bar gets its list too.
fn tell_waits(
    state: &AppState,
    live: &[activity::View],
    teller: &mut roost::alerts::Teller,
) -> AppResult<Vec<roost::alerts::Alert>> {
    let now = chrono::Utc::now().timestamp_millis();
    let conn = state.db.lock().unwrap();
    let mut waits = outside_work(state, &conn, now)?;
    waits.retain(|w| w.stage == roost::Stage::Waiting);
    if roost::alerts::keep(&waits) {
        menubar::changed();
    }
    let mut wanted = Vec::new();
    for w in waits {
        if roost::alerts::wanted(&conn, &w.source)? {
            wanted.push(w);
        }
    }
    // Of Outrein's own work, what is going now and stands still.
    let own = roost::outrein(&conn, live, now)?;
    wanted.extend(
        own.into_iter()
            .filter(|w| live.iter().any(|j| j.id == w.id)),
    );
    Ok(teller.due(&wanted, now))
}

/// Which other assistants are on this Mac, and which of them Roost shows.
#[tauri::command]
async fn roost_tools(app: tauri::AppHandle) -> AppResult<Vec<roost::tools::Status>> {
    on_worker(app, |state| {
        let signed_in = roost::github::signed_in();
        let conn = state.db.lock().unwrap();
        let mut all = Vec::new();
        for tool in roost::tools::ALL {
            all.push(tool.status(&conn)?);
        }
        all.push(roost::github::status(&conn, signed_in)?);
        all.extend(roost::reporters::statuses(&conn, &state.data_dir)?);
        Ok(all)
    })
    .await
}

/// Whether the person is told when work of `id` begins to wait.
#[tauri::command]
fn roost_set_alerts(state: State<'_, AppState>, id: String, on: bool) -> AppResult<()> {
    roost::alerts::want(&state.db.lock().unwrap(), &id, on)
}

/// Lets the person allow or deny a tool's commands in Roost, or not any more.
/// Turned off, it stops at once, whatever the tool says.
#[tauri::command]
async fn roost_set_answers(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    on: bool,
) -> AppResult<()> {
    if window.label() != "main" {
        return Err(AppError::Other("Change it in Roost.".into()));
    }
    let state = app.state::<AppState>();
    let Some(tool) = roost::tools::Tool::from_id(&id) else {
        return Err(AppError::Other("Roost can't answer that one.".into()));
    };
    if !on {
        return stop_answers(&state, tool).await;
    }
    if !tool.is_on(&state.db.lock().unwrap())? {
        return Err(AppError::Other(format!("Show {} first.", tool.name())));
    }
    if tool == roost::tools::Tool::Claude {
        roost::answer::start(&state.data_dir)
            .map_err(|e| AppError::Other(format!("Couldn't get ready for questions: {e}")))?;
        if let Err(e) = roost::tools::Tool::add_answers(&state.data_dir).await {
            roost::answer::stop(&state.data_dir);
            return Err(AppError::Other(e));
        }
    }
    roost::answer::choose(&state.db.lock().unwrap(), tool, true)
}

async fn stop_answers(state: &AppState, tool: roost::tools::Tool) -> AppResult<()> {
    let was = {
        let conn = state.db.lock().unwrap();
        let was = roost::answer::is_on(&conn, tool)?;
        roost::answer::choose(&conn, tool, false)?;
        was
    };
    roost::answer::clear(tool);
    if tool == roost::tools::Tool::Claude {
        roost::answer::stop(&state.data_dir);
        if was {
            roost::tools::Tool::remove_answers(&state.data_dir)
                .await
                .map_err(AppError::Other)?;
        }
    }
    Ok(())
}

/// The person's yes or no to the command they just saw, for the one request
/// that `id` names.
#[tauri::command]
async fn roost_answer(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    yes: bool,
) -> AppResult<()> {
    if window.label() != "main" {
        return Err(AppError::Other("Answer it in Roost.".into()));
    }
    let state = app.state::<AppState>();
    let tool = pass_answer(&state, &id, yes)
        .await
        .map_err(AppError::Other)?;
    look_after_answer(&state, tool).await;
    Ok(())
}

/// Passes the person's yes or no on, for a click here or from their phone.
pub(crate) async fn pass_answer(
    state: &AppState,
    id: &str,
    yes: bool,
) -> Result<roost::tools::Tool, String> {
    let (tool, session) = roost::answer::answer(id, yes).await?;
    // What was asked isn't kept any longer than it waits.
    if let Some(note) = roost::notes::all(&state.data_dir)
        .iter()
        .find(|n| n.from == tool.id() && n.id == session)
    {
        roost::notes::settle(&state.data_dir, note);
    }
    Ok(tool)
}

/// How the session is follows a moment after an answer.
pub(crate) async fn look_after_answer(state: &AppState, tool: roost::tools::Tool) {
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    let _ = match tool {
        roost::tools::Tool::Claude => look_at_claude(state).await,
        roost::tools::Tool::Codex => look_at_started(state).await,
    };
}

/// Adds a rule for the command that request `id` asks about to Claude Code's
/// own settings, then answers yes, same as [`roost_answer`]. Only a click in
/// Roost's own main window can make a rule; see docs/roost-always-allow-design.md.
#[tauri::command]
async fn roost_remember_and_answer(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
) -> AppResult<()> {
    if window.label() != "main" {
        return Err(AppError::Other("Answer it in Roost.".into()));
    }
    let state = app.state::<AppState>();
    let ask = roost::answer::open_ask(&id)
        .filter(|a| a.remember)
        .ok_or_else(|| {
            AppError::Other("That was already answered, or isn't asked any more.".into())
        })?;
    {
        let now = chrono::Utc::now().timestamp_millis();
        let conn = state.db.lock().unwrap();
        roost::answer::remember(&conn, &ask.folder, &ask.command, now).map_err(AppError::Other)?;
    }
    let tool = pass_answer(&state, &id, true)
        .await
        .map_err(AppError::Other)?;
    look_after_answer(&state, tool).await;
    Ok(())
}

/// Every "Always allow" rule Roost has added, for the Connections list.
#[tauri::command]
fn roost_remembered(state: State<'_, AppState>) -> AppResult<Vec<roost::answer::Remembered>> {
    roost::answer::remembered(&state.db.lock().unwrap())
}

/// Removes a rule, from Claude Code's own settings and from this list.
#[tauri::command]
fn roost_forget(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
    id: String,
) -> AppResult<()> {
    if window.label() != "main" {
        return Err(AppError::Other("Remove it in Roost.".into()));
    }
    roost::answer::forget(&state.db.lock().unwrap(), &id)
}

/// The folder where any tool can leave notes for Roost.
#[tauri::command]
fn roost_notes_folder(state: State<'_, AppState>) -> String {
    roost::notes::dir(&state.data_dir)
        .to_string_lossy()
        .into_owned()
}

/// Shows a tool in Roost and adds the plugin to it, or takes both away.
/// The choice is kept even when the tool refuses the plugin.
#[tauri::command]
async fn roost_set_tool(app: tauri::AppHandle, id: String, on: bool) -> AppResult<()> {
    let state = app.state::<AppState>();
    if id == roost::github::ID {
        roost::github::choose(&state.db.lock().unwrap(), on)?;
        if on {
            roost::github::look().await;
        }
        return Ok(());
    }
    let Some(tool) = roost::tools::Tool::from_id(&id) else {
        return roost::reporters::choose(&state.db.lock().unwrap(), &state.data_dir, &id, on);
    };
    if !on {
        let _ = stop_answers(&state, tool).await;
    }
    let had = {
        let conn = state.db.lock().unwrap();
        tool.choose(&conn, on)?;
        tool.has_plugin(&conn)?
    };
    let done = if on {
        tool.add_plugin(&state.data_dir).await
    } else if had {
        tool.remove_plugin(&state.data_dir).await
    } else {
        Ok(())
    };
    if done.is_ok() {
        tool.set_plugin(&state.db.lock().unwrap(), on)?;
    }
    done.map_err(AppError::Other)
}

/// Brings forward the app that another tool's session runs in.
#[tauri::command]
async fn roost_go_to(app: tauri::AppHandle, source: String, session: String) -> AppResult<()> {
    go_to_work(app, source, session).await
}

/// The window and the menu bar lead to a session the same way.
pub(crate) async fn go_to_work<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    source: String,
    session: String,
) -> AppResult<()> {
    let (dir, ours) = {
        let state = app.state::<AppState>();
        let ours = roost::start::of(&state.db.lock().unwrap(), &session)?;
        (state.data_dir.clone(), ours)
    };
    // It runs without a window, so it gets one.
    if let Some(s) = ours.filter(|s| s.tool == source) {
        return roost::start::show(&dir, &s).await;
    }
    roost::tools::go_to(&dir, &source, &session).await
}

/// Asks Claude Code how its sessions are, and keeps what it says.
async fn look_at_claude(state: &AppState) -> AppResult<()> {
    let asked = chrono::Utc::now().timestamp_millis();
    let Ok(list) = roost::claude::sessions().await else {
        return Ok(());
    };
    let at = chrono::Utc::now().timestamp_millis();
    let conn = state.db.lock().unwrap();
    let all = roost::reporters::notes(&conn, &state.data_dir)?;
    roost::claude::keep(&conn, &state.data_dir, &list, &all, asked, at)
}

/// Asks the tools the person turned on how their work is, for as long as the
/// app is open.
async fn watch_tool(app: tauri::AppHandle, tool: roost::tools::Tool) {
    use roost::tools::Tool;
    let state = app.state::<AppState>();
    let dir = state.data_dir.clone();
    let there = {
        let conn = state.db.lock().unwrap();
        tool.is_on(&conn).unwrap_or(false) && tool.has_plugin(&conn).unwrap_or(false)
    };
    // The app may have moved since the plugin was written.
    if there && let Ok(exe) = cli_install::running_binary() {
        let _ = tool.write_plugin(&dir, &exe);
        let new = !tool
            .has_this_plugin(&state.db.lock().unwrap())
            .unwrap_or(true);
        if new {
            match tool.renew_plugin(&dir).await {
                Ok(()) => {
                    let conn = state.db.lock().unwrap();
                    // It may have been turned off meanwhile.
                    if tool.is_on(&conn).unwrap_or(false) {
                        let _ = tool.set_plugin(&conn, true);
                    }
                }
                Err(e) => eprintln!("roost: {e}"),
            }
        }
    }
    if tool == Tool::Claude
        && there
        && roost::answer::is_on(&state.db.lock().unwrap(), tool).unwrap_or(false)
        && let Err(e) = roost::answer::start(&dir)
    {
        eprintln!("roost: {e}");
    }
    let mut last: Option<std::time::Instant> = None;
    let mut seen = 0;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        let Ok(mut mine) = ({
            let conn = state.db.lock().unwrap();
            match tool.is_on(&conn) {
                Ok(true) => roost::reporters::notes(&conn, &dir),
                _ => continue,
            }
        }) else {
            continue;
        };
        mine.retain(|n| n.from == tool.id());
        let newest = mine.iter().map(|n| n.time).max().unwrap_or(0);
        let waits = mine.iter().any(|n| n.state == roost::notes::State::Waiting);
        if !tool.due(last.map(|l| l.elapsed()), newest > seen, waits) {
            continue;
        }
        seen = seen.max(newest);
        last = Some(std::time::Instant::now());
        // When it can't say, nothing is kept, and Roost says when it last heard.
        let kept = match tool {
            Tool::Claude => look_at_claude(&state).await,
            Tool::Codex => {
                let Ok(list) = roost::codex::threads().await else {
                    continue;
                };
                let conn = state.db.lock().unwrap();
                // The hooks first, since they say more.
                roost::reporters::notes(&conn, &dir)
                    .and_then(|mut all| roost::outside::from_notes(&conn, &dir, &mut all))
                    .and_then(|()| roost::codex::keep(&conn, &list))
            }
        };
        if let Err(e) = kept {
            eprintln!("roost: {e}");
        }
    }
}

/// Asks Codex's server how the threads are that Roost started, and while Roost
/// is on screen, what those ask that wait.
async fn look_at_started(state: &AppState) -> AppResult<()> {
    use roost::tools::Tool;
    let asked = chrono::Utc::now().timestamp_millis();
    let Ok(list) = roost::server::sessions().await else {
        return Ok(());
    };
    let (answers, ours) = {
        let conn = state.db.lock().unwrap();
        (
            roost::answer::is_on(&conn, Tool::Codex)?,
            roost::start::all(&conn)?,
        )
    };
    roost::answer::codex_settle(&list);
    if answers && roost::tools::on_screen() {
        for thread in roost::answer::codex_waits(&list, &ours) {
            let Ok(Some(mut codex)) = roost::server::connect().await else {
                break;
            };
            let Ok(pending) = codex.asked(thread).await else {
                continue;
            };
            // It may have been turned off meanwhile.
            let conn = state.db.lock().unwrap();
            if roost::answer::is_on(&conn, Tool::Codex)? {
                let now = chrono::Utc::now().timestamp_millis();
                roost::answer::codex_asks(thread, pending, now);
            }
        }
    }
    let conn = state.db.lock().unwrap();
    let all = roost::reporters::notes(&conn, &state.data_dir)?;
    roost::codex::keep_started(&conn, &state.data_dir, &list, &all, asked)
}

/// Asks Codex how the threads are that Roost started, for as long as the app
/// is open. Its hooks may not say so: the person has to allow them first.
async fn watch_started(app: tauri::AppHandle) {
    let state = app.state::<AppState>();
    let mut last: Option<std::time::Instant> = None;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        let every = if roost::tools::on_screen() { 3 } else { 15 };
        if last.is_some_and(|l| l.elapsed().as_secs() < every) {
            continue;
        }
        last = Some(std::time::Instant::now());
        let any = {
            let conn = state.db.lock().unwrap();
            roost::tools::Tool::Codex.is_on(&conn).unwrap_or(false)
                && roost::start::all(&conn).is_ok_and(|all| all.iter().any(|s| s.codex().is_some()))
        };
        if !any {
            continue;
        }
        if let Err(e) = look_at_started(&state).await {
            eprintln!("roost: {e}");
        }
    }
}

/// Asks GitHub about pull requests while the person has that turned on.
async fn watch_github(app: tauri::AppHandle) {
    let state = app.state::<AppState>();
    let mut last: Option<std::time::Instant> = None;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let on = roost::github::is_on(&state.db.lock().unwrap()).unwrap_or(false);
        let every = if roost::tools::on_screen() {
            60
        } else {
            5 * 60
        };
        if !on || last.is_some_and(|l| l.elapsed().as_secs() < every) {
            continue;
        }
        last = Some(std::time::Instant::now());
        roost::github::look().await;
    }
}

/// Asks GitHub about issues while the person looks at the board.
async fn watch_issues(app: tauri::AppHandle) {
    let state = app.state::<AppState>();
    let mut last: Option<std::time::Instant> = None;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        if !roost::board::on_screen() || last.is_some_and(|l| l.elapsed().as_secs() < 60) {
            continue;
        }
        let folders = {
            let conn = state.db.lock().unwrap();
            match roost::github::is_on(&conn) {
                Ok(true) => roost::board::folders(&conn).unwrap_or_default(),
                _ => {
                    // Turned on again, it is asked at once.
                    last = None;
                    continue;
                }
            }
        };
        last = Some(std::time::Instant::now());
        roost::board::look(folders).await;
    }
}

#[tauri::command]
async fn activity_seen(app: tauri::AppHandle) -> AppResult<()> {
    on_worker(app, |state| {
        activity_log::mark_seen(&state.db.lock().unwrap())
    })
    .await
}

#[tauri::command]
fn activity_clear(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    activity_log::clear_finished(&state.db.lock().unwrap())
}

#[tauri::command]
fn activity_undo_clear(state: State<'_, AppState>, ids: Vec<String>) -> AppResult<()> {
    activity_log::undo_clear(&state.db.lock().unwrap(), &ids)
}

/// Lets the next quit go through, after the person confirmed.
static ALLOW_QUIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
fn activity_allow_quit(app: tauri::AppHandle) {
    ALLOW_QUIT.store(true, std::sync::atomic::Ordering::SeqCst);
    app.exit(0);
}

fn record_job_failure(state: &AppState, id: &str, reason: &str) {
    let live = activity::now(state);
    let conn = state.db.lock().unwrap();
    let _ = activity_log::sync(&conn, &live.jobs);
    let plain = reason
        .trim()
        .trim_start_matches("database error: ")
        .to_string();
    let _ = activity_log::note_failure(
        &conn,
        id,
        if plain.is_empty() {
            "It didn't finish."
        } else {
            &plain
        },
    );
}

/// Stops one of them. False when it was already over.
#[tauri::command]
fn activity_stop(app: tauri::AppHandle, state: State<'_, AppState>, id: String) -> bool {
    let stopped = activity::stop(&app, &state, &id);
    if id == "ratchet" {
        let _ = app.emit("ratchet-changed", serde_json::json!({ "project": "" }));
    }
    menubar::changed();
    stopped
}

/// "Measuring Garden", or without a name when the project is gone.
fn in_project(state: &AppState, doing: &str, id: &str) -> String {
    let name = projects::get(&state.db.lock().unwrap(), id)
        .ok()
        .flatten()
        .map(|p| p.name);
    format!("{doing} {}", name.as_deref().unwrap_or("a project"))
}

/// The person used the app, which resets the idle clock for Sleep.
#[tauri::command]
fn sleep_activity() {
    sleepwhen::touch();
}

#[tauri::command]
fn wake_up() -> bool {
    night::wake()
}

#[tauri::command]
async fn sleep_nights(
    app: tauri::AppHandle,
    archive: Option<bool>,
) -> AppResult<Vec<night::NightSummary>> {
    on_worker(app, move |state| {
        if archive.unwrap_or(false) {
            night::archive_nights(&state.db.lock().unwrap())
        } else {
            night::list_nights(&state.db.lock().unwrap())
        }
    })
    .await
}

#[tauri::command]
async fn sleep_night(app: tauri::AppHandle, id: String) -> AppResult<night::NightDetail> {
    on_worker(app, move |state| {
        let conn = state.db.lock().unwrap();
        night::mark_seen(&conn, &id)?;
        night::night_detail(&conn, &id)
    })
    .await
}

#[tauri::command]
fn synthesis_ideas(state: State<'_, AppState>) -> AppResult<Vec<serde_json::Value>> {
    synthesis::list(&state.db.lock().unwrap())
}
#[tauri::command]
fn review_synthesis(state: State<'_, AppState>, id: String, status: String) -> AppResult<()> {
    synthesis::review(&state.db.lock().unwrap(), &id, &status)
}

#[tauri::command]
fn create_synthesis_task(
    state: State<'_, AppState>,
    id: String,
    project: String,
    title: String,
    action: String,
) -> AppResult<threads::Thread> {
    synthesis::create_task(
        &state.db.lock().unwrap(),
        &state.data_dir,
        &id,
        &project,
        &title,
        &action,
    )
}

#[tauri::command]
fn knowledge_browse(state: State<'_, AppState>) -> AppResult<serde_json::Value> {
    knowledge::browse(&state.db.lock().unwrap())
}
#[tauri::command]
fn knowledge_connections(state: State<'_, AppState>, id: String) -> AppResult<serde_json::Value> {
    knowledge::connections(&state.db.lock().unwrap(), &id)
}
#[tauri::command]
fn knowledge_context(
    state: State<'_, AppState>,
    project: Option<String>,
    window: u32,
) -> AppResult<serde_json::Value> {
    knowledge::context(
        &state.db.lock().unwrap(),
        &state.data_dir,
        project.as_deref(),
        window,
    )
}

/// The map of one night for the Dream Journal: what it read, learned, and linked.
#[tauri::command]
async fn sleep_night_map(app: tauri::AppHandle, id: String) -> AppResult<dreammap::DreamMap> {
    on_worker(app, move |state| {
        dreammap::night_map(&state.db.lock().unwrap(), &id)
    })
    .await
}

#[tauri::command]
async fn sleep_pending_count(app: tauri::AppHandle) -> AppResult<usize> {
    on_worker(app, |state| night::pending_count(&state.db.lock().unwrap())).await
}

#[tauri::command]
fn sleep_decide(
    state: State<'_, AppState>,
    id: String,
    action: String,
    text: Option<String>,
) -> AppResult<String> {
    night::decide(&state.db.lock().unwrap(), &id, &action, text.as_deref())
}

#[tauri::command]
fn sleep_undo(
    state: State<'_, AppState>,
    night: String,
    project: Option<String>,
) -> AppResult<night::Undone> {
    night::undo(
        &state.db.lock().unwrap(),
        &state.data_dir,
        &night,
        project.as_deref(),
    )
}

#[tauri::command]
fn sleep_file_held(
    state: State<'_, AppState>,
    night: String,
    project: String,
) -> AppResult<night::Filed> {
    night::file_held(&state.db.lock().unwrap(), &state.data_dir, &night, &project)
}

#[tauri::command]
fn delete_night(state: State<'_, AppState>, id: String) -> AppResult<()> {
    night::delete_night(&state.db.lock().unwrap(), &state.data_dir, &id)
}

#[tauri::command]
fn get_sleep_settings(state: State<'_, AppState>) -> AppResult<night::SleepSettings> {
    night::load_settings(&state.db.lock().unwrap())
}

#[tauri::command]
fn save_sleep_settings(
    state: State<'_, AppState>,
    settings: night::SleepSettings,
) -> AppResult<night::SleepSettings> {
    night::save_settings(&state.db.lock().unwrap(), &settings)
}

#[tauri::command]
fn set_chat_dreams(
    state: State<'_, AppState>,
    chat: String,
    dream: bool,
) -> AppResult<night::SleepSettings> {
    night::set_chat_excluded(&state.db.lock().unwrap(), &chat, !dream)
}

#[tauri::command]
async fn get_wiki(app: tauri::AppHandle, project: String) -> AppResult<wiki::WikiInfo> {
    on_worker(app, move |state| {
        wiki::info(&state.db.lock().unwrap(), &state.data_dir, &project)
    })
    .await
}

#[tauri::command]
fn set_wiki_enabled(
    state: State<'_, AppState>,
    project: String,
    enabled: bool,
) -> AppResult<wiki::WikiInfo> {
    let conn = state.db.lock().unwrap();
    wiki::set_enabled(&conn, &state.data_dir, &project, enabled)?;
    wiki::info(&conn, &state.data_dir, &project)
}

#[tauri::command]
fn read_wiki_page(state: State<'_, AppState>, project: String, path: String) -> AppResult<String> {
    let dir = wiki::dir(&state.data_dir, &project)?;
    wiki::read_page(&dir, &path).map_err(AppError::Other)
}

#[tauri::command]
fn save_wiki_page(
    state: State<'_, AppState>,
    project: String,
    path: String,
    content: String,
) -> AppResult<()> {
    let dir = wiki::dir(&state.data_dir, &project)?;
    wiki::save_by_person(&dir, &path, &content)
}

#[tauri::command]
fn delete_wiki_page(state: State<'_, AppState>, project: String, path: String) -> AppResult<()> {
    let dir = wiki::dir(&state.data_dir, &project)?;
    wiki::delete_page(&dir, &path)
}

/// Adds files the person picked to the wiki's sources, as text.
#[tauri::command]
fn add_wiki_sources(
    state: State<'_, AppState>,
    project: String,
    files: Vec<attach::Attachment>,
) -> AppResult<Vec<String>> {
    let dir = wiki::dir(&state.data_dir, &project)?;
    files
        .iter()
        .map(|f| wiki::add_source(&dir, &f.name, &f.text))
        .collect()
}

/// Library skills, for the Lab's skill dial.
#[tauri::command]
fn list_library_skills(state: State<'_, AppState>) -> Vec<String> {
    skills::library_names(&state.data_dir)
}

#[tauri::command]
fn set_subagents_enabled(state: State<'_, AppState>, enabled: bool) -> AppResult<()> {
    subagent::set_enabled(&state.db.lock().unwrap(), enabled)
}

/// Runs a saved hook once with a sample event, so its answer can be checked.
#[tauri::command]
async fn test_hook(
    state: State<'_, AppState>,
    id: String,
    workspace: Option<String>,
) -> AppResult<hooks::HookTestResult> {
    let hook = hooks::list(&state.db.lock().unwrap())?
        .into_iter()
        .find(|h| h.id == id)
        .ok_or_else(|| AppError::Other("that hook no longer exists".into()))?;
    let ws = workspace
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_dir());
    Ok(hooks::test(&hook, ws.as_deref()).await)
}

#[tauri::command]
fn set_conversation_review(
    state: State<'_, AppState>,
    id: String,
    mode: Option<bool>,
) -> AppResult<()> {
    let conn = state.db.lock().unwrap();
    db::set_review_edits(&conn, &id, mode)
}

#[tauri::command]
async fn pending_changeset(
    app: tauri::AppHandle,
    conversation_id: String,
) -> AppResult<Option<changeset::ChangesetView>> {
    on_worker(app, move |state| {
        let conn = state.db.lock().unwrap();
        changeset::pending_for(&conn, &conversation_id)
    })
    .await
}

/// Applies or rejects a pending changeset. When the agent loop is waiting, the
/// decision is handed to it and this returns `None` (the loop emits the result).
/// Otherwise the changeset is resolved here, verify runs once if anything was
/// written, and rejection notes are saved for the next turn.
#[tauri::command]
async fn respond_changeset(
    state: State<'_, AppState>,
    changeset_id: String,
    decision: changeset::ChangesetDecision,
) -> AppResult<Option<changeset::ChangesetView>> {
    runtime::respond_changeset(&state, changeset_id, decision).await
}

#[tauri::command]
fn revert_changeset(state: State<'_, AppState>, id: String) -> AppResult<String> {
    let conn = state.db.lock().unwrap();
    changeset::revert(&conn, &id)
}

#[tauri::command]
async fn start_bakeoff(
    state: State<'_, AppState>,
    prompt: String,
    workspace: String,
    profile_id: Option<String>,
    models: Vec<String>,
    use_tools: bool,
    on_event: Channel<bakeoff::BakeoffEvent>,
) -> AppResult<Option<bakeoff::BakeoffDetail>> {
    place::asked(bakeoff::execute(
        &state,
        bakeoff::Spec {
            prompt,
            workspace: std::path::PathBuf::from(workspace),
            profile_id,
            models,
            use_tools,
        },
        &on_event,
        Arc::new(AtomicBool::new(false)),
    ))
    .await
}

#[tauri::command]
fn list_bakeoffs(state: State<'_, AppState>) -> AppResult<Vec<bakeoff::BakeoffDetail>> {
    let conn = state.db.lock().unwrap();
    bakeoff::list_summaries(&conn)
}

#[tauri::command]
fn get_bakeoff(state: State<'_, AppState>, id: String) -> AppResult<bakeoff::BakeoffDetail> {
    let conn = state.db.lock().unwrap();
    bakeoff::load(&conn, &id)
}

#[tauri::command]
fn stage_bakeoff_winner(
    state: State<'_, AppState>,
    run_id: String,
) -> AppResult<changeset::ChangesetView> {
    let conn = state.db.lock().unwrap();
    bakeoff::stage_winner(&conn, &run_id)
}

/// This Mac's memory in bytes, for recommending a model that fits.
/// Quick Ask settings, with the shortcut as a Mac user reads it and any
/// reason the system refused it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct QuickAskView {
    #[serde(flatten)]
    settings: quickask::QuickAskSettings,
    shortcut_label: String,
    shortcut_error: Option<String>,
    shortcuts: Vec<(String, String)>,
}

fn quick_view(settings: quickask::QuickAskSettings, error: Option<String>) -> QuickAskView {
    QuickAskView {
        shortcut_label: quickask::display_shortcut(&settings.shortcut),
        shortcut_error: error,
        shortcuts: quickask::SHORTCUTS
            .iter()
            .map(|s| (s.to_string(), quickask::display_shortcut(s)))
            .collect(),
        settings,
    }
}

static QUICK_SHORTCUT_ERROR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

#[tauri::command]
fn get_quick_ask(state: State<'_, AppState>) -> AppResult<QuickAskView> {
    let s = quickask::load(&state.db.lock().unwrap())?;
    Ok(quick_view(s, QUICK_SHORTCUT_ERROR.lock().unwrap().clone()))
}

#[tauri::command]
fn set_quick_ask(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    settings: quickask::QuickAskSettings,
) -> AppResult<QuickAskView> {
    let s = quickask::save(&state.db.lock().unwrap(), settings)?;
    let error = quickask::register(&app, &s);
    *QUICK_SHORTCUT_ERROR.lock().unwrap() = error.clone();
    let running = quickask::running_chats().lock().unwrap().clone();
    quickask::refresh_tray(&app, &s, &running).map_err(|e| AppError::Other(e.to_string()))?;
    let _ = app.emit("quick-ask-settings", ());
    Ok(quick_view(s, error))
}

/// Streams one Quick Ask answer: no tools, a short system prompt, the panel's exchange so far.
/// With an assistant it answers as that one. `panel` is the floating window; without it an
/// assistant is being tried out, by the model's own settings as a chat would.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
async fn quick_ask(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    model: String,
    messages: Vec<quickask::QuickMessage>,
    assistant: Option<profiles::Profile>,
    panel: bool,
    on_event: Channel<quickask::QuickEvent>,
) -> AppResult<()> {
    let cancel = quickask::start_stream(&id);
    let listed = activity::begin(
        activity::Kind::QuickAsk,
        match &assistant {
            Some(who) => format!("Trying out {}", who.name),
            None => "Quick Ask".into(),
        },
    )
    .model(&model)
    .stop_flag(cancel.clone());
    let result = place::asked(async {
        if panel
            && let Some(answer) =
                quickask::make_assistant(&state, &model, &messages, &cancel).await?
        {
            let _ = on_event.send(quickask::QuickEvent::Delta { text: answer });
            return Ok(());
        }
        if panel && quickask::asks_roost(&messages) {
            let text = what_needs_you(&state, None)?.text;
            let _ = on_event.send(quickask::QuickEvent::Delta { text });
            return Ok(());
        }
        let (client, name) = state.client_for(&model)?;
        let personal = memory::prompt_from(&state.db.lock().unwrap())?;
        let (wire, params) = match &assistant {
            Some(who) if !panel => {
                let prefs = effective_prefs(&state, &model).await?;
                let library = quickask::library(&state.data_dir, who, &messages, prefs.num_ctx);
                let wire =
                    quickask::wire_try(&messages, personal.as_deref(), who, library.as_deref());
                let input = wire
                    .iter()
                    .map(|m| context::estimate_tokens(&m.content))
                    .sum();
                (wire, context::GenParams::from_prefs(prefs, input))
            }
            who => (
                match who {
                    Some(who) => {
                        let room = context::GenParams::default().num_ctx;
                        let library = quickask::library(&state.data_dir, who, &messages, room);
                        quickask::wire_as(&messages, personal.as_deref(), who, library.as_deref())
                    }
                    None => quickask::wire(&messages, personal.as_deref()),
                },
                context::GenParams {
                    temperature: Some(0.4),
                    think: Some(false),
                    ..context::GenParams::default()
                },
            ),
        };
        client
            .chat_stream(&name, &wire, None, &params, &cancel, |chunk| {
                if let Some(m) = chunk.message
                    && !m.content.is_empty()
                {
                    let _ = on_event.send(quickask::QuickEvent::Delta { text: m.content });
                }
                Ok(())
            })
            .await
    })
    .await;
    quickask::end_stream(&id);
    drop(listed);
    tell_of_assistants(&app);
    let _ = on_event.send(match &result {
        Ok(()) => quickask::QuickEvent::Done,
        Err(e) => quickask::QuickEvent::Error {
            message: e.to_string(),
        },
    });
    Ok(())
}

#[tauri::command]
fn cancel_quick_ask(id: String) {
    quickask::cancel(&id);
}

#[tauri::command]
fn hide_quick_ask(app: tauri::AppHandle) {
    quickask::hide(&app);
}

/// Keeps the panel open when another app comes forward, or stops doing so.
#[tauri::command]
fn pin_quick_ask(on: bool) {
    quickask::pin(on);
}

/// The assistant the menu bar opened the panel with, once.
#[tauri::command]
fn quick_ask_for() -> Option<String> {
    quickask::take_asked_for()
}

/// Saves the panel's exchange as a new chat with the same assistant, and opens it in the main window.
#[tauri::command]
fn quick_ask_to_chat(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    model: String,
    messages: Vec<quickask::QuickMessage>,
    assistant: Option<String>,
) -> AppResult<String> {
    let id = {
        let conn = state.db.lock().unwrap();
        let chat = db::create_conversation(&conn, Some(model.clone()), None)?;
        let assistants = profiles::list(&conn)?;
        // One deleted since is nobody.
        let known = |id: Option<&str>| {
            id.and_then(|id| assistants.iter().find(|p| p.id == id))
                .map(|p| p.id.as_str())
        };
        for m in messages.iter().filter(|m| !m.content.trim().is_empty()) {
            match m.role.as_str() {
                "user" => db::insert_message(&conn, &chat.id, "user", &m.content, None)?,
                "assistant" => {
                    // A reply is signed by whoever the chat is with when it's saved.
                    let who = known(m.who.as_deref());
                    profiles::set_for_conversation(&conn, &chat.id, who)?;
                    let by = m.model.as_deref().unwrap_or(&model);
                    db::insert_message(&conn, &chat.id, "assistant", &m.content, Some(by))?
                }
                _ => continue,
            };
        }
        profiles::set_for_conversation(&conn, &chat.id, known(assistant.as_deref()))?;
        db::rename_conversation(&conn, &chat.id, &quickask::title(&messages))?;
        chat.id
    };
    quickask::hide(&app);
    quickask::show_main(&app);
    let _ = app.emit_to("main", "open-chat", id.clone());
    Ok(id)
}

/// The main window reports its model, its model list and unseen releases, for the menu bar.
#[tauri::command]
fn set_menu_context(context: menubar::MenuContext) {
    menubar::set_context(context);
}

/// The main window reports which chats are working, for the menu bar icon.
#[tauri::command]
fn set_running_chats(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    chats: Vec<quickask::RunningChat>,
) -> AppResult<()> {
    *quickask::running_chats().lock().unwrap() = chats.clone();
    let s = quickask::load(&state.db.lock().unwrap())?;
    quickask::refresh_tray(&app, &s, &chats).map_err(|e| AppError::Other(e.to_string()))
}

#[tauri::command]
async fn list_projects(app: tauri::AppHandle) -> AppResult<Vec<projects::Project>> {
    on_worker(app, |state| projects::list(&state.db.lock().unwrap())).await
}

/// Creates a project with its wiki on and a seed brief. `wiki: false` is
/// still honoured for callers that don't want the wiki (tests, headless).
#[tauri::command]
fn create_project(
    state: State<'_, AppState>,
    draft: projects::ProjectDraft,
    wiki: Option<bool>,
) -> AppResult<projects::Project> {
    let conn = state.db.lock().unwrap();
    let p = projects::create(&conn, draft)?;
    if wiki.unwrap_or(true) {
        wiki::set_enabled(&conn, &state.data_dir, &p.id, true)?;
        brief::write(
            &state.data_dir,
            &p.id,
            &brief::seed(&p.name, p.workspace.as_deref()),
        )?;
    }
    Ok(p)
}

/// Proposes a short name (2 to 4 words) for a long project name, with the
/// model when one is set up and a heuristic when not (shortname.rs). Never fails.
#[tauri::command]
async fn short_project_name(
    state: State<'_, AppState>,
    text: String,
    goal: Option<String>,
    model: Option<String>,
) -> AppResult<shortname::ShortName> {
    Ok(shortname::suggest(
        &state,
        model.as_deref(),
        &text,
        goal.as_deref().unwrap_or(""),
    )
    .await)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct KickoffResult {
    project: projects::Project,
    brief: String,
}

/// Plans a project's start from its goal and folder: a first brief (only
/// over an untouched seed) and up to three first steps (starters.rs).
#[tauri::command]
async fn kickoff_project(
    state: State<'_, AppState>,
    id: String,
    model: Option<String>,
) -> AppResult<KickoffResult> {
    let project = projects::get(&state.db.lock().unwrap(), &id)?
        .ok_or_else(|| AppError::Other("That project no longer exists.".into()))?;
    let model = project
        .model
        .clone()
        .or(model)
        .ok_or_else(|| AppError::Other("Pick a model for the project first.".into()))?;
    let _listed = activity::begin(
        activity::Kind::Project,
        format!("Planning {}", project.name),
    )
    .project(&id)
    .model(&model);
    let k = place::asked(starters::suggest(&state, &model, &project)).await?;
    let conn = state.db.lock().unwrap();
    if !wiki::enabled(&conn, &id)? {
        wiki::set_enabled(&conn, &state.data_dir, &id, true)?;
    }
    let current = brief::read(&state.data_dir, &id);
    if current.trim().is_empty() || brief::is_seed(&current) {
        brief::write(
            &state.data_dir,
            &id,
            &starters::brief_text(&project.name, project.workspace.as_deref(), &k),
        )?;
    }
    let project = projects::set_starters(&conn, &id, &k.starters)?;
    Ok(KickoffResult {
        project,
        brief: brief::read(&state.data_dir, &id),
    })
}

// ---- Ratchet charter (charter.rs) ----

#[tauri::command]
fn ratchet_menu() -> charter::Menu {
    charter::menu()
}

#[tauri::command]
fn ratchet_get(state: State<'_, AppState>, project: String) -> AppResult<Option<charter::Ratchet>> {
    charter::load(&state, &project)
}

#[tauri::command]
async fn ratchet_begin(
    state: State<'_, AppState>,
    project: String,
    rough: String,
    model: Option<String>,
) -> AppResult<charter::Ratchet> {
    place::asked(charter::begin(&state, &project, &rough, model)).await
}

#[tauri::command]
fn ratchet_answer(
    state: State<'_, AppState>,
    project: String,
    index: usize,
    text: String,
) -> AppResult<charter::Ratchet> {
    charter::answer_saved(&state, &project, index, &text)
}

#[tauri::command]
async fn ratchet_draft(
    state: State<'_, AppState>,
    project: String,
    model: Option<String>,
) -> AppResult<charter::Ratchet> {
    let models: Vec<String> = models_with_runtime(&state)
        .await
        .map(|l| l.models.into_iter().map(|m| m.key).collect())
        .unwrap_or_default();
    let _listed = activity::begin(
        activity::Kind::Project,
        in_project(&state, "Drafting Ratchet's charter for", &project),
    )
    .project(&project);
    place::asked(charter::draft_saved(&state, &project, model, &models)).await
}

#[tauri::command]
fn ratchet_update(
    state: State<'_, AppState>,
    project: String,
    charter: charter::Charter,
) -> AppResult<charter::Ratchet> {
    charter::update_saved(&state, &project, charter)
}

#[tauri::command]
fn ratchet_approve(state: State<'_, AppState>, project: String) -> AppResult<charter::Ratchet> {
    charter::approve_saved(&state, &project)
}

#[tauri::command]
fn ratchet_reset(state: State<'_, AppState>, project: String) -> AppResult<()> {
    charter::remove(&state.db.lock().unwrap(), &project)
}

#[tauri::command]
fn ratchet_backlog(
    state: State<'_, AppState>,
    project: String,
) -> AppResult<ratchet_backlog::Backlog> {
    ratchet_backlog::show(&state.db.lock().unwrap(), &project)
}

#[tauri::command]
fn ratchet_backlog_collect(
    state: State<'_, AppState>,
    project: String,
) -> AppResult<ratchet_backlog::Backlog> {
    ratchet_backlog::collect_saved(&state.db.lock().unwrap(), &project)
}

#[tauri::command]
fn ratchet_item_add(
    state: State<'_, AppState>,
    project: String,
    input: ratchet_backlog::Input,
) -> AppResult<ratchet_backlog::Item> {
    ratchet_backlog::add_saved(&state.db.lock().unwrap(), &project, input)
}

#[tauri::command]
fn ratchet_item_edit(
    state: State<'_, AppState>,
    id: String,
    input: ratchet_backlog::Input,
) -> AppResult<ratchet_backlog::Item> {
    ratchet_backlog::edit_saved(&state.db.lock().unwrap(), &id, input)
}

#[tauri::command]
fn ratchet_item_act(
    state: State<'_, AppState>,
    id: String,
    action: String,
    note: Option<String>,
) -> AppResult<ratchet_backlog::Item> {
    ratchet_backlog::act_saved(&state.db.lock().unwrap(), &id, &action, note)
}

#[tauri::command]
fn ratchet_item_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    ratchet_backlog::remove(&state.db.lock().unwrap(), &id)
}

#[tauri::command]
fn ratchet_status(state: State<'_, AppState>, project: String) -> AppResult<ratchet::Status> {
    ratchet::status(&state, &project)
}

/// What a cycle did, step by step, and is doing now. The app asks again
/// while the cycle runs.
#[tauri::command]
fn ratchet_log(state: State<'_, AppState>, id: String) -> Vec<ratchet_log::Line> {
    ratchet_log::read(&state.data_dir, &id)
}

#[tauri::command]
fn ratchet_overview(state: State<'_, AppState>) -> AppResult<ratchet::Overview> {
    ratchet::overview(&state.db.lock().unwrap(), &state.data_dir)
}

/// One logbook entry: a cycle and the name of its project.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct LogEntry {
    #[serde(flatten)]
    cycle: ratchet::Cycle,
    project_name: String,
}

/// Cycles for the logbook, newest first: one project's, or every project's.
#[tauri::command]
fn ratchet_logbook(
    state: State<'_, AppState>,
    project: Option<String>,
) -> AppResult<Vec<LogEntry>> {
    let conn = state.db.lock().unwrap();
    let mut cycles = match &project {
        Some(p) => ratchet::cycles(&conn, p)?,
        None => ratchet::all_cycles(&conn, 300)?,
    };
    ratchet::settle_view(&mut cycles, &state.data_dir);
    let names: std::collections::HashMap<String, String> = projects::list(&conn)?
        .into_iter()
        .map(|p| (p.id, p.name))
        .collect();
    Ok(cycles
        .into_iter()
        .map(|c| LogEntry {
            project_name: names.get(&c.project_id).cloned().unwrap_or_default(),
            cycle: c,
        })
        .collect())
}

#[tauri::command]
fn ratchet_detect(
    state: State<'_, AppState>,
    project: String,
) -> AppResult<ratchet_project::Detected> {
    ratchet_project::detect_saved(&state, &project)
}

/// Measure Now: runs the charter's commands on `main` in a separate copy.
/// Takes as long as the commands do, off the main thread.
#[tauri::command]
async fn ratchet_measure(
    app: tauri::AppHandle,
    project: String,
) -> AppResult<ratchet_project::Measurement> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _listed = activity::begin(
            activity::Kind::Measure,
            in_project(&state, "Measuring", &project),
        )
        .project(&project);
        ratchet_project::measure_saved(&state, &project)
    })
    .await
    .map_err(|e| AppError::Other(e.to_string()))?
}

/// Suggest Ideas: the worker model proposes tests and perf items.
#[tauri::command]
async fn ratchet_ideas(
    state: State<'_, AppState>,
    project: String,
) -> AppResult<ratchet_backlog::Backlog> {
    ratchet::suggest_ideas(&state, &project).await
}

#[tauri::command]
fn ratchet_measurement(
    state: State<'_, AppState>,
    project: String,
) -> Option<ratchet_project::Measurement> {
    ratchet_project::last(&state.data_dir, &project)
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RatchetRunInput {
    cycles: Option<u32>,
    hours: Option<f32>,
}

/// Starts a run in the background. `ratchet-changed` events report it.
#[tauri::command]
fn ratchet_run(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    project: String,
    options: RatchetRunInput,
) -> AppResult<()> {
    if ratchet::run_active(&state.data_dir) {
        return Err(AppError::Other("A Ratchet run is already going.".into()));
    }
    let opts = ratchet::RunOptions {
        max_cycles: options.cycles.unwrap_or(3).clamp(1, 50),
        hours: options.hours,
        ..Default::default()
    };
    spawn_ratchet(&app, project, opts, false);
    Ok(())
}

/// Runs self-improvement in the background. The end goes out as a
/// `ratchet-changed` event with `ended` (and `night` for a scheduled run).
fn spawn_ratchet(app: &tauri::AppHandle, project: String, opts: ratchet::RunOptions, night: bool) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = handle.state::<AppState>();
        if night {
            ratchet::set_night_running(true);
        }
        let result = ratchet::run(&state, &project, opts).await;
        if night {
            ratchet::set_night_running(false);
        }
        let (ended, cycles, kept) = match &result {
            Ok(r) => (
                r.ended.clone(),
                r.cycles.len(),
                r.cycles.iter().filter(|c| c.status == "kept").count(),
            ),
            Err(e) => (e.to_string(), 0, 0),
        };
        if night && let Err(e) = ratchet::weekly_digest(&state, &project) {
            eprintln!("ratchet: the weekly digest wasn't written: {e}");
        }
        let _ = handle.emit(
            "ratchet-changed",
            serde_json::json!({ "project": project, "ended": ended, "night": night, "cycles": cycles, "kept": kept }),
        );
        quickask::rebuild_tray(&handle);
    });
    let _ = app.emit("ratchet-changed", serde_json::json!({ "project": "" }));
}

#[tauri::command]
fn ratchet_digest(
    state: State<'_, AppState>,
    project: String,
    days: Option<u32>,
) -> AppResult<ratchet::Digest> {
    ratchet::digest(
        &state.db.lock().unwrap(),
        &state.data_dir,
        &project,
        days.unwrap_or(7),
    )
}

/// When this project's nights run, and whether they are on.
#[tauri::command]
fn ratchet_night_plan(
    state: State<'_, AppState>,
    project: String,
) -> AppResult<Option<ratchet::NightPlan>> {
    let conn = state.db.lock().unwrap();
    let Some(charter) = charter::get(&conn, &project)?.and_then(|r| r.charter) else {
        return Ok(None);
    };
    ratchet::night_plan(&conn, &project, &charter).map(Some)
}

#[tauri::command]
fn ratchet_set_nightly(state: State<'_, AppState>, project: String, on: bool) -> AppResult<()> {
    ratchet::set_nightly(&state.db.lock().unwrap(), &project, on)
}

#[tauri::command]
fn ratchet_stop(app: tauri::AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    ratchet::request_stop(&state.data_dir)?;
    let _ = app.emit("ratchet-changed", serde_json::json!({ "project": "" }));
    quickask::rebuild_tray(&app);
    Ok(())
}

#[tauri::command]
fn ratchet_apply(state: State<'_, AppState>, id: String) -> AppResult<ratchet::Cycle> {
    ratchet::apply_saved(&state, &id)
}

#[tauri::command]
fn ratchet_discard(state: State<'_, AppState>, id: String) -> AppResult<ratchet::Cycle> {
    ratchet::discard_saved(&state, &id)
}

#[tauri::command]
async fn list_threads(app: tauri::AppHandle, project: String) -> AppResult<Vec<threads::Thread>> {
    on_worker(app, move |state| {
        threads::list(&state.db.lock().unwrap(), &project)
    })
    .await
}

/// Creates a thread in a project. With `queued` it waits its turn; without,
/// the app sends its brief straight away. `isolate` gives it its own git
/// worktree when the project folder is a repository.
#[tauri::command]
fn start_thread(
    state: State<'_, AppState>,
    project: String,
    title: Option<String>,
    brief: String,
    queued: bool,
    isolate: Option<bool>,
    model: Option<String>,
) -> AppResult<threads::Thread> {
    let conn = state.db.lock().unwrap();
    let t = threads::create(
        &conn,
        &state.data_dir,
        threads::NewThread {
            project: &project,
            title: title.as_deref().unwrap_or(""),
            brief: &brief,
            queued,
            isolate: isolate.unwrap_or(true),
            model,
        },
    )?;
    if desk::plan_first_for(&desk::style_of(&conn, &project)?) {
        db::set_plan_first(&conn, &t.id, Some(true))?;
    }
    Ok(t)
}

/// The project chat's messages, oldest first.
#[tauri::command]
fn desk_messages(state: State<'_, AppState>, project: String) -> AppResult<Vec<desk::DeskMessage>> {
    desk::list(&state.db.lock().unwrap(), &project)
}

/// One turn of the project chat. Working threads it stops are cancelled here;
/// the app starts the next queued thread when `queued` and nothing works.
#[tauri::command]
async fn desk_send(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    project: String,
    text: String,
    model: Option<String>,
) -> AppResult<desk::Turn> {
    let _listed = activity::begin(
        activity::Kind::Project,
        in_project(&state, "Answering in", &project),
    )
    .project(&project);
    let turn = place::asked(desk::turn(&state, &project, &text, model.as_deref())).await?;
    tell_of_assistants(&app);
    for id in &turn.stop {
        cancel_generation(state.clone(), id.clone());
    }
    Ok(turn)
}

/// Runs or dismisses a suggestion in the project chat.
#[tauri::command]
fn desk_decide(
    state: State<'_, AppState>,
    message: String,
    index: usize,
    accept: bool,
    queue_only: Option<bool>,
) -> AppResult<desk::DeskMessage> {
    let (m, turn) = desk::decide(
        &state.db.lock().unwrap(),
        &state.data_dir,
        &message,
        index,
        accept,
        queue_only.unwrap_or(false),
    )?;
    for id in &turn.stop {
        cancel_generation(state.clone(), id.clone());
    }
    Ok(m)
}

/// Empties the project chat. Threads and the brief stay.
#[tauri::command]
fn clear_desk(state: State<'_, AppState>, project: String) -> AppResult<()> {
    desk::clear(&state.db.lock().unwrap(), &project)
}

/// Saves the project's working style and the project chat's model.
#[tauri::command]
fn set_project_style(
    state: State<'_, AppState>,
    project: String,
    style: desk::Style,
    coordinator_model: Option<String>,
) -> AppResult<projects::Project> {
    let conn = state.db.lock().unwrap();
    desk::set_style(&conn, &project, style, coordinator_model)?;
    projects::get(&conn, &project)?
        .ok_or_else(|| AppError::Other("That project no longer exists.".into()))
}

/// Marks a queued (or finished) thread as working, before the app sends to it.
#[tauri::command]
fn resume_thread(state: State<'_, AppState>, id: String) -> AppResult<threads::Thread> {
    let conn = state.db.lock().unwrap();
    threads::prepare_draft(&conn, &state.data_dir, &id)?;
    let t = threads::start(&conn, &id)?;
    desk::post_event(&conn, &t)?;
    Ok(t)
}

/// The next queued thread, when nothing in the project is working.
#[tauri::command]
fn next_thread(state: State<'_, AppState>, project: String) -> AppResult<Option<threads::Thread>> {
    threads::next(&state.db.lock().unwrap(), &project)
}

/// Records how a thread's run ended and, in the background, asks its model
/// what a later thread must know and files that in the brief (emits
/// `thread-learned` with the project id when lines were filed). `None` when
/// the chat isn't a working thread.
#[tauri::command]
fn finish_thread(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    cancelled: bool,
    failed: bool,
) -> AppResult<Option<threads::Thread>> {
    let t = threads::finish(
        &state.db.lock().unwrap(),
        &id,
        threads::Outcome { cancelled, failed },
    )?;
    if let Some(t) = &t {
        desk::post_event(&state.db.lock().unwrap(), t)?;
    }
    if let Some(t) = &t
        && !cancelled
        && !failed
    {
        let project = t.project_id.clone();
        let id = t.id.clone();
        tauri::async_runtime::spawn(async move {
            let st = app.state::<AppState>();
            // On the thread's own model, which has read it already.
            if let Ok(lines) = place::asked(threads::learn(&st, &id)).await
                && !lines.is_empty()
            {
                let _ = app.emit("thread-learned", project);
            }
        });
    }
    Ok(t)
}

#[tauri::command]
fn merge_thread(state: State<'_, AppState>, id: String) -> AppResult<threads::Thread> {
    threads::merge(&state.db.lock().unwrap(), &id)
}

#[tauri::command]
fn discard_thread(state: State<'_, AppState>, id: String) -> AppResult<threads::Thread> {
    threads::discard(&state.db.lock().unwrap(), &id)
}

/// Drops one first step, after it was started or dismissed.
#[tauri::command]
fn dismiss_starter(
    state: State<'_, AppState>,
    id: String,
    index: usize,
) -> AppResult<projects::Project> {
    let conn = state.db.lock().unwrap();
    let mut p = projects::get(&conn, &id)?
        .ok_or_else(|| AppError::Other("That project no longer exists.".into()))?;
    if index < p.starters.len() {
        p.starters.remove(index);
    }
    projects::set_starters(&conn, &id, &p.starters)
}

/// The project's brief, or empty when it has none yet (saving starts one).
#[tauri::command]
fn get_brief(state: State<'_, AppState>, id: String) -> AppResult<String> {
    let conn = state.db.lock().unwrap();
    let p = projects::get(&conn, &id)?
        .ok_or_else(|| AppError::Other("That project no longer exists.".into()))?;
    Ok(brief::read(&state.data_dir, &p.id))
}

#[tauri::command]
fn save_brief(state: State<'_, AppState>, id: String, text: String) -> AppResult<()> {
    let conn = state.db.lock().unwrap();
    if !wiki::enabled(&conn, &id)? {
        wiki::set_enabled(&conn, &state.data_dir, &id, true)?;
    }
    brief::write(&state.data_dir, &id, &text)
}

#[tauri::command]
fn update_project(
    state: State<'_, AppState>,
    id: String,
    draft: projects::ProjectDraft,
) -> AppResult<projects::Project> {
    projects::update(&state.db.lock().unwrap(), &id, draft)
}

#[tauri::command]
fn delete_project(
    state: State<'_, AppState>,
    id: String,
    delete_chats: Option<bool>,
) -> AppResult<projects::Removed> {
    projects::remove(
        &state.db.lock().unwrap(),
        &state.data_dir,
        &id,
        delete_chats.unwrap_or(false),
    )
}

#[tauri::command]
fn set_chat_project(
    state: State<'_, AppState>,
    chat: String,
    project: Option<String>,
) -> AppResult<()> {
    projects::set_chat_project(&state.db.lock().unwrap(), &chat, project.as_deref())
}

/// The context meter: what each layer of a project chat's prompt takes in
/// `model`'s window, and what is left for the chat (budget.rs).
#[tauri::command]
async fn project_context(
    state: State<'_, AppState>,
    id: String,
    model: Option<String>,
) -> AppResult<budget::Report> {
    let project = projects::get(&state.db.lock().unwrap(), &id)?
        .ok_or_else(|| AppError::Other("That project no longer exists.".into()))?;
    let model = project.model.clone().or(model);
    let (window, auto) = match model.as_deref() {
        Some(m) => {
            let prefs = effective_prefs(&state, m).await?;
            (prefs.num_ctx, prefs.auto_ctx)
        }
        None => (context::DEFAULT_NUM_CTX, false),
    };
    let conn = state.db.lock().unwrap();
    budget::project_report(&conn, &state.data_dir, &project, model, window, auto)
}

#[tauri::command]
fn project_usage(state: State<'_, AppState>, id: String) -> AppResult<usage::ProjectUsage> {
    usage::for_project(&state.db.lock().unwrap(), &id)
}

/// Where a project's model time went: per chat, per model, per day.
#[tauri::command]
fn project_usage_breakdown(state: State<'_, AppState>, id: String) -> AppResult<usage::Breakdown> {
    usage::breakdown(&state.db.lock().unwrap(), &id)
}

/// Everything in a project's library: added files, what chats made, wiki sources.
#[tauri::command]
fn project_library(state: State<'_, AppState>, id: String) -> AppResult<Vec<library::Item>> {
    let conn = state.db.lock().unwrap();
    let p = projects::get(&conn, &id)?
        .ok_or_else(|| AppError::Other("That project no longer exists.".into()))?;
    library::list(&conn, &state.data_dir, &p)
}

#[tauri::command]
fn listen_status() -> Option<listen::session::Listening> {
    listen::session::current()
}

#[tauri::command(async)]
fn listen_sources(state: State<'_, AppState>) -> listen::session::Sources {
    listen::session::sources(&state)
}

/// The models Pip needs to listen: here, on their way or missing.
#[tauri::command(async)]
fn listen_models(state: State<'_, AppState>) -> listen::models::Models {
    listen::models::state(&state.data_dir)
}

/// Gets the ones that are missing. How it goes comes as `listen-models`.
#[tauri::command]
fn listen_get_models(app: tauri::AppHandle) {
    listen::session::get_models(&app, &listen::models::ALL);
}

/// Stops that. What came down is kept.
#[tauri::command]
fn listen_stop_models() {
    listen::models::stop();
}

/// Gives a speaker on a call a name; an empty one takes it away.
#[tauri::command]
fn listen_name_speaker(
    state: State<'_, AppState>,
    conversation: String,
    speaker: u8,
    name: String,
) -> AppResult<()> {
    listen::notes::name_speaker(&state.db.lock().unwrap(), &conversation, speaker, &name)
}

/// Starts writing down a call, in a chat of its own. `target` is a call app's
/// key or "everything"; `mic` a microphone's name, or "off". With a `link` to
/// a call, Pip takes a seat of its own there instead.
#[tauri::command(async)]
fn listen_start(
    app: tauri::AppHandle,
    target: Option<String>,
    mic: Option<String>,
    link: Option<String>,
    project: Option<String>,
    model: Option<String>,
) -> AppResult<Conversation> {
    let mic = match mic.as_deref() {
        None => listen::Mic::Default,
        Some("off") => listen::Mic::Off,
        Some(name) => listen::Mic::Named(name.into()),
    };
    listen::session::start(
        &app,
        target.as_deref(),
        mic,
        link.as_deref(),
        project.as_deref(),
        model,
    )
}

#[tauri::command]
fn listen_stop() {
    listen::session::stop();
}

/// Starts dictation into the message box. How it goes comes as
/// `dictation-state`, `dictation-level` and `dictation-ended`.
#[tauri::command]
async fn dictate_start(
    app: tauri::AppHandle,
    // True ends it at a pause, for a conversation.
    hands_free: Option<bool>,
    // True keeps listening while Pip speaks, when echo cancellation is there.
    barge: Option<bool>,
) -> AppResult<listen::dictate::Dictation> {
    listen::dictate::start(&app, hands_free.unwrap_or(false), barge.unwrap_or(false)).await
}

/// Whether Talk with Pip can keep listening while he speaks.
#[tauri::command]
async fn dictate_barge_ready() -> bool {
    tauri::async_runtime::spawn_blocking(listen::dictate::barge_ready)
        .await
        .unwrap_or(false)
}

/// Talk says Pip is still speaking, including the gap between sentences.
#[tauri::command]
fn dictate_pip_talking(on: bool) {
    listen::dictate::pip_talking(on);
}

/// How readily Talk treats room sound as a cut-in: low, normal or high.
#[tauri::command]
fn dictate_cut_in_sensitivity(level: String) {
    listen::dictate::cut_in_sensitivity(&level);
}

/// Closes the microphone and has the words written.
#[tauri::command]
fn dictate_done() {
    listen::dictate::done();
}

/// Closes the microphone and throws away what was said.
#[tauri::command]
fn dictate_cancel() {
    listen::dictate::cancel();
}

/// Keeps the spoken part of a reply that was cut in, marked interrupted.
#[tauri::command]
fn talk_keep_spoken(
    state: State<'_, AppState>,
    conversation_id: String,
    message_id: String,
    content: String,
) -> AppResult<Message> {
    let conn = state.db.lock().unwrap();
    db::revise_message(&conn, &conversation_id, &message_id, &content)
}

/// The last Talk turn, from the pause to the first sound.
#[tauri::command]
fn talk_timing(
    state: State<'_, AppState>,
    conversation_id: Option<String>,
) -> Option<talktime::TalkTiming> {
    if let Some(id) = conversation_id.as_deref()
        && let Ok(Some(view)) = crate::trace::latest_for_conversation(&state.db.lock().unwrap(), id)
        && talktime::trace_belongs(&view.created_at)
    {
        talktime::from_trace(&view.steps);
    }
    talktime::snapshot()
}

/// The routing decision for this Talk turn.
#[tauri::command]
fn talk_timing_route(route: String) {
    talktime::routed(&route);
}

/// Why this computer can't take dictation, if it can't.
#[tauri::command]
fn dictate_problem() -> Option<String> {
    listen::dictate::problem()
}

/// Gets the speech model alone; telling voices apart is only for calls.
#[tauri::command]
fn dictate_get_model(app: tauri::AppHandle) {
    listen::session::get_models(&app, &[listen::models::Kind::Words]);
}

/// Reads a reply aloud. How it goes comes as `speak-state`.
#[tauri::command]
async fn speak_start(
    app: tauri::AppHandle,
    id: String,
    text: String,
    voice: Option<String>,
    rate: f32,
) -> AppResult<()> {
    speak::start(&app, id, &text, voice, rate).await
}

/// Makes the sound of what comes next, so it follows without a gap.
#[tauri::command]
async fn speak_prepare(app: tauri::AppHandle, text: String, voice: Option<String>, rate: f32) {
    speak::prepare(&app, &text, voice.as_deref(), rate);
}

/// Loads Pip's voice and pre-renders the fixed Talk lines.
#[tauri::command]
async fn speak_warm(app: tauri::AppHandle, voice: Option<String>, rate: f32) {
    speak::warm(&app, voice, rate).await;
}

/// The natural voice: here, on its way or missing.
#[tauri::command(async)]
fn speak_natural(state: State<'_, AppState>) -> speak::natural::Natural {
    speak::natural::state(&state.data_dir)
}

/// Downloads it. How it goes comes as `speak-natural`.
#[tauri::command]
fn speak_natural_get(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        speak::natural::get(&state.data_dir, &state.http, |n| {
            let _ = app.emit("speak-natural", n);
        })
        .await;
    });
}

/// Stops that. What came down is kept.
#[tauri::command]
fn speak_natural_stop() {
    speak::natural::stop_download();
}

/// Has it try again right away after a failure.
#[tauri::command]
fn speak_natural_retry() {
    speak::natural::rested();
}

/// Deletes it.
#[tauri::command]
async fn speak_natural_remove(app: tauri::AppHandle) -> AppResult<()> {
    speak::stop(&app).await;
    let dir = app.state::<AppState>().data_dir.clone();
    speak::natural::remove(&dir)
        .await
        .map_err(AppError::Other)?;
    let _ = app.emit("speak-natural", speak::natural::state(&dir));
    Ok(())
}

#[tauri::command]
async fn speak_stop(app: tauri::AppHandle) {
    speak::stop(&app).await;
}

/// The voices macOS has here, the best first.
#[tauri::command]
async fn speak_voices(app: tauri::AppHandle) -> Vec<speak::Voice> {
    speak::voices(&app).await
}

/// Opens the page of System Settings where macOS lets Outrein hear this side.
#[tauri::command]
fn listen_allow(who: listen::Who) -> AppResult<()> {
    let page = match who {
        listen::Who::You => "Privacy_Microphone",
        listen::Who::Them => "Privacy_ScreenCapture",
    };
    std::process::Command::new("open")
        .arg(format!(
            "x-apple.systempreferences:com.apple.preference.security?{page}"
        ))
        .spawn()?;
    Ok(())
}

#[tauri::command]
fn get_meeting(
    state: State<'_, AppState>,
    conversation: String,
) -> AppResult<Option<listen::meeting::Meeting>> {
    listen::meeting::get(&state.db.lock().unwrap(), &conversation)
}

/// Every call that was written down, newest first.
#[tauri::command]
async fn list_meetings(app: tauri::AppHandle) -> AppResult<Vec<listen::library::Row>> {
    on_worker(app, |state| {
        listen::library::list(&state.db.lock().unwrap())
    })
    .await
}

/// The calls where these words were said, and when.
#[tauri::command]
fn search_meetings(
    state: State<'_, AppState>,
    query: String,
) -> AppResult<Vec<listen::library::Found>> {
    listen::library::search(&state.db.lock().unwrap(), &query)
}

#[tauri::command]
fn get_meeting_notes(
    state: State<'_, AppState>,
    conversation: String,
) -> AppResult<Option<listen::notes::Notes>> {
    listen::notes::get(&state.db.lock().unwrap(), &conversation)
}

/// Puts calls in line for their notes. `anywhere` is a yes to a model that
/// isn't on this Mac.
#[tauri::command]
fn write_meeting_notes(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    conversation: String,
    model: Option<String>,
    anywhere: bool,
) -> AppResult<()> {
    listen::notes::ask(
        &state.db.lock().unwrap(),
        &conversation,
        model.as_deref().filter(|m| !m.is_empty()),
        anywhere,
    )?;
    listen::scribe::told(&app, &conversation);
    listen::scribe::wake();
    Ok(())
}

/// Saves the notes as the person changed them.
#[tauri::command]
fn save_meeting_notes(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    conversation: String,
    items: Vec<listen::notes::Item>,
) -> AppResult<()> {
    listen::notes::edit(&mut state.db.lock().unwrap(), &conversation, &items)?;
    listen::scribe::told(&app, &conversation);
    Ok(())
}

#[tauri::command]
async fn list_follow_ups(app: tauri::AppHandle) -> AppResult<Vec<listen::notes::FollowUp>> {
    on_worker(app, |state| {
        listen::notes::follow_ups(&state.db.lock().unwrap())
    })
    .await
}

#[tauri::command]
fn tick_follow_up(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    conversation: String,
    item: i64,
    done: bool,
) -> AppResult<()> {
    listen::notes::tick(&state.db.lock().unwrap(), item, done)?;
    listen::scribe::told(&app, &conversation);
    Ok(())
}

/// Starts a chat in a project: its folder and its model, unless it has none.
#[tauri::command]
fn new_project_chat(
    state: State<'_, AppState>,
    project: String,
    model: Option<String>,
) -> AppResult<Conversation> {
    projects::new_chat(&state.db.lock().unwrap(), &project, model)
}

#[tauri::command]
fn get_memory_settings(state: State<'_, AppState>) -> AppResult<memory::MemorySettings> {
    memory::load(&state.db.lock().unwrap())
}

#[tauri::command]
fn save_memory_settings(
    state: State<'_, AppState>,
    settings: memory::MemorySettings,
) -> AppResult<memory::MemorySettings> {
    memory::save(&state.db.lock().unwrap(), settings)
}

#[tauri::command]
async fn list_memories(app: tauri::AppHandle) -> AppResult<Vec<memory::Memory>> {
    on_worker(app, |state| memory::list(&state.db.lock().unwrap())).await
}

#[tauri::command]
fn add_memory(state: State<'_, AppState>, text: String) -> AppResult<memory::Memory> {
    memory::add(&state.db.lock().unwrap(), &text, None)
}

#[tauri::command]
fn update_memory(state: State<'_, AppState>, id: String, text: String) -> AppResult<()> {
    memory::update(&state.db.lock().unwrap(), &id, &text)
}

#[tauri::command]
fn delete_memory(state: State<'_, AppState>, id: String) -> AppResult<()> {
    memory::delete(&state.db.lock().unwrap(), &id)
}

#[tauri::command]
fn clear_memories(state: State<'_, AppState>) -> AppResult<()> {
    memory::clear(&state.db.lock().unwrap())
}

#[tauri::command]
fn pin_memory(state: State<'_, AppState>, id: String, pinned: bool) -> AppResult<()> {
    memory::pin(&state.db.lock().unwrap(), &id, pinned)
}

#[tauri::command]
fn scope_memory(
    state: State<'_, AppState>,
    id: String,
    project_id: Option<String>,
) -> AppResult<()> {
    memory::set_scope(&state.db.lock().unwrap(), &id, project_id.as_deref())
}

#[tauri::command]
fn context_record(
    state: State<'_, AppState>,
    message_id: String,
) -> AppResult<Option<seen::Record>> {
    seen::get(&state.db.lock().unwrap(), &message_id)
}

#[tauri::command]
fn context_chips(
    state: State<'_, AppState>,
    conversation_id: String,
) -> AppResult<Vec<seen::Chip>> {
    seen::chips(&state.db.lock().unwrap(), &conversation_id)
}

#[tauri::command]
fn omit_from_chat(
    state: State<'_, AppState>,
    conversation_id: String,
    kind: String,
    reference: String,
) -> AppResult<()> {
    seen::omit(
        &state.db.lock().unwrap(),
        &conversation_id,
        &kind,
        &reference,
    )
}

fn llama() -> AppResult<&'static llamaengine::LlamaEngine> {
    llamaengine::get().ok_or_else(|| AppError::Other("The built-in engine isn't set up.".into()))
}

#[tauri::command]
fn engine_status() -> AppResult<llamaengine::EngineStatus> {
    Ok(llama()?.status())
}

/// Adds a GGUF file the person picked, then restarts the router so it sees it.
#[tauri::command]
async fn engine_add_model(state: State<'_, AppState>, path: String) -> AppResult<String> {
    let _change = modelslocation::begin_change(&state.data_dir).map_err(AppError::Other)?;
    let engine = llama()?;
    let name = engine
        .add_file(std::path::Path::new(&path))
        .map_err(AppError::Other)?;
    engine.restart().await.map_err(AppError::Other)?;
    Ok(name)
}

/// What deleting a model would free, and who still uses it.
#[tauri::command]
async fn model_removal(state: State<'_, AppState>, key: String) -> AppResult<modelstore::Removal> {
    let places = model_places(&state)?;
    modelstore::removal(&state, places, &key).await
}

/// Deletes a model of the built-in engine or of Ollama, by its key.
#[tauri::command]
async fn delete_model(state: State<'_, AppState>, key: String) -> AppResult<()> {
    modelstore::delete(&state, &key).await
}

/// What else Outrein downloaded: see `modelstore::extras`.
#[tauri::command(async)]
fn downloaded_extras(state: State<'_, AppState>) -> Vec<modelstore::Extra> {
    modelstore::extras(&state)
}

#[tauri::command]
async fn delete_downloaded_extra(state: State<'_, AppState>, id: String) -> AppResult<()> {
    modelstore::delete_extra(&state, &id).await
}

#[derive(Clone, Serialize)]
#[serde(tag = "event", content = "data", rename_all = "camelCase")]
enum EngineDownloadEvent {
    Progress(llamamodels::Progress),
    Finished { name: String },
}

/// Downloads GGUF files from Hugging Face into the engine, then restarts it so
/// the model shows up. Returns the model's name in the engine.
#[tauri::command]
async fn engine_download(
    state: State<'_, AppState>,
    request: llamamodels::GgufRequest,
    on_event: Channel<EngineDownloadEvent>,
) -> AppResult<String> {
    use std::sync::atomic::Ordering;
    let engine = llama()?;
    llamamodels::validate(&request).map_err(AppError::Other)?;
    let _change = modelslocation::begin_change(&state.data_dir).map_err(AppError::Other)?;
    let models = download_folder(engine, &request);
    modelslocation::ensure_dir(&state.data_dir, &models).map_err(AppError::Other)?;
    if engine.downloading.swap(true, Ordering::SeqCst) {
        return Err(AppError::Other(
            "Another model is downloading; wait for it or stop it first.".into(),
        ));
    }
    engine.cancel.store(false, Ordering::SeqCst);
    let dl = llamamodels::Download {
        http: &state.http,
        hub: llamamodels::HUB,
        models: &models,
        cancel: &engine.cancel,
        free: disk::available(&models),
    };
    let listed = activity::begin(activity::Kind::Download, &request.name)
        .stop_with(|| engine.cancel.store(true, Ordering::SeqCst));
    let result = dl
        .run(&request, |p| {
            listed.bytes(p.done, p.total);
            let _ = on_event.send(EngineDownloadEvent::Progress(p));
        })
        .await;
    engine.downloading.store(false, Ordering::SeqCst);
    let name = match result {
        Ok(name) => name,
        Err(e) => {
            let id = listed.id();
            drop(listed);
            if e != llamamodels::CANCELLED {
                record_job_failure(&state, &id, &e);
            }
            return Err(if e == llamamodels::CANCELLED {
                AppError::Other(
                    "Download stopped. Start it again to pick up where it left off.".into(),
                )
            } else {
                AppError::Other(e)
            });
        }
    };
    // A table isn't a model of its own: what is ready now is the model it completes.
    let name = request.for_model.unwrap_or(name);
    engine.restart().await.map_err(AppError::Other)?;
    let _ = on_event.send(EngineDownloadEvent::Finished { name: name.clone() });
    Ok(name)
}

/// Lookup tables stay out of the models folder, where the router would list them.
fn download_folder(
    engine: &llamaengine::LlamaEngine,
    request: &llamamodels::GgufRequest,
) -> std::path::PathBuf {
    if request.for_model.is_some() {
        engine.tables_dir()
    } else {
        engine.models_dir()
    }
}

#[tauri::command]
fn engine_cancel_download() -> AppResult<()> {
    llama()?
        .cancel
        .store(true, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

/// Bytes an unfinished download of `name` left, to say "resume".
#[tauri::command]
fn engine_partial_bytes(request: llamamodels::GgufRequest) -> AppResult<u64> {
    Ok(llamamodels::partial_bytes(
        &download_folder(llama()?, &request),
        &request,
    ))
}

#[tauri::command]
fn models_location_status(state: State<'_, AppState>) -> AppResult<modelslocation::LocationStatus> {
    let conn = state.db.lock().unwrap();
    Ok(modelslocation::status(&state.data_dir, &conn))
}

#[tauri::command]
fn models_location_preview(
    state: State<'_, AppState>,
    path: Option<String>,
) -> AppResult<modelslocation::MovePreview> {
    let dest = path.as_deref().map(std::path::Path::new);
    Ok(modelslocation::preview(&state.data_dir, dest))
}

/// Copies models if needed, then switches. `path` None means the default folder.
#[tauri::command]
async fn models_location_apply(
    state: State<'_, AppState>,
    path: Option<String>,
    on_event: Channel<modelslocation::MoveEvent>,
) -> AppResult<modelslocation::LocationStatus> {
    let dest = path.as_ref().map(std::path::PathBuf::from);
    if let Some(ref dest) = dest
        && !dest.is_dir()
    {
        return Err(AppError::Other(modelslocation::unavailable_message(dest)));
    }
    modelslocation::clear_cancel();
    wait_until_idle(&state, &on_event).await?;
    let held = modelslocation::begin_move(&state.data_dir)?;
    if let Some(engine) = llamaengine::get() {
        engine.stop().await;
    }
    speak::natural::stop_engine().await;
    state.image_engine.stop().await;
    // Copying multi-GB files must not hold the app's database lock.
    let db_path = state.data_dir.join(rename::DB_FILE);
    let dest_for_move = dest.clone();
    let channel = on_event.clone();
    let moved = tauri::async_runtime::spawn_blocking(move || {
        let conn = db::open(&db_path)?;
        // `held` goes with the move, so the engines can start once it is over.
        modelslocation::move_to(&held, &conn, dest_for_move.as_deref(), |event| {
            let _ = channel.send(event);
        })
    })
    .await
    .map_err(|e| AppError::Other(e.to_string()))?;
    if let Some(engine) = llamaengine::get()
        && modelslocation::available(&state.data_dir)
        && !engine.models().is_empty()
    {
        let _ = engine.ensure_running().await;
    }
    moved?;
    let conn = state.db.lock().unwrap();
    Ok(modelslocation::status(&state.data_dir, &conn))
}

#[tauri::command]
fn models_location_cancel() {
    modelslocation::cancel_move();
}

#[tauri::command]
fn models_location_remove_old(
    state: State<'_, AppState>,
) -> AppResult<modelslocation::LocationStatus> {
    let conn = state.db.lock().unwrap();
    modelslocation::remove_pending(&state.data_dir, &conn)?;
    Ok(modelslocation::status(&state.data_dir, &conn))
}

#[tauri::command]
fn models_location_keep_old(
    state: State<'_, AppState>,
) -> AppResult<modelslocation::LocationStatus> {
    let conn = state.db.lock().unwrap();
    modelslocation::keep_pending(&conn)?;
    Ok(modelslocation::status(&state.data_dir, &conn))
}

async fn wait_until_idle(
    state: &AppState,
    on_event: &Channel<modelslocation::MoveEvent>,
) -> AppResult<()> {
    let mut told = false;
    loop {
        let busy = !state.running.lock().unwrap().is_empty();
        if !busy {
            return Ok(());
        }
        if modelslocation::cancelled() {
            return Err(AppError::Other(
                "The move was stopped. The models are still in the old folder.".into(),
            ));
        }
        if !told {
            let _ = on_event.send(modelslocation::MoveEvent::Waiting {
                message: "Waiting for the current chat to finish before moving models.".into(),
            });
            told = true;
        }
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    }
}

#[tauri::command]
async fn engine_restart() -> AppResult<()> {
    llama()?.restart().await.map_err(AppError::Other)
}

/// Where the scan looks: known apps' folders and the ones the person added.
fn model_places(state: &AppState) -> AppResult<localmodels::Places> {
    let extra = localmodels::folders(&state.db.lock().unwrap())?;
    let engine = llamaengine::get().map(|e| e.models_dir());
    Ok(localmodels::Places::on_this_mac(engine, extra))
}

/// Models already on this Mac, from Ollama, LM Studio and others (see `localmodels.rs`).
#[tauri::command]
async fn scan_local_models(state: State<'_, AppState>) -> AppResult<localmodels::LocalScan> {
    let places = model_places(&state)?;
    tauri::async_runtime::spawn_blocking(move || localmodels::scan(&places))
        .await
        .map_err(|e| AppError::Other(e.to_string()))
}

/// Links a scanned GGUF into the built-in engine and restarts its router.
/// Returns the engine's name for it.
#[tauri::command]
async fn adopt_local_model(state: State<'_, AppState>, id: String) -> AppResult<String> {
    let _change = modelslocation::begin_change(&state.data_dir).map_err(AppError::Other)?;
    let engine = llama()?;
    let places = model_places(&state)?;
    let before = engine.models().len();
    let name = tauri::async_runtime::spawn_blocking(move || localmodels::adopt(&places, &id))
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
        .map_err(AppError::Other)?;
    if engine.models().len() != before {
        engine.restart().await.map_err(AppError::Other)?;
    }
    Ok(name)
}

/// Adds or removes a folder the scan looks in, and scans again.
#[tauri::command]
async fn set_model_folder(
    state: State<'_, AppState>,
    path: String,
    included: bool,
) -> AppResult<localmodels::LocalScan> {
    let dir = std::path::PathBuf::from(&path);
    if included && !(dir.is_absolute() && dir.is_dir()) {
        return Err(AppError::Other(format!("{path} isn't a folder.")));
    }
    {
        let conn = state.db.lock().unwrap();
        let mut list = localmodels::folders(&conn)?;
        list.retain(|p| *p != dir);
        if included {
            list.push(dir);
        }
        localmodels::save_folders(&conn, &list)?;
    }
    scan_local_models(state).await
}

/// This Mac's chip, memory and macOS version.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MachineView {
    chip: String,
    memory_bytes: Option<u64>,
    os_version: String,
    /// Free space where models are kept.
    free_bytes: Option<u64>,
}

#[tauri::command]
async fn machine_facts(state: State<'_, AppState>) -> AppResult<MachineView> {
    let facts = repro::current_machine();
    Ok(MachineView {
        chip: facts.chip,
        memory_bytes: facts.memory_bytes,
        os_version: facts.os_version,
        free_bytes: modelslocation::available(&state.data_dir)
            .then(|| llamaengine::get().and_then(|e| disk::available(&e.models_dir())))
            .flatten(),
    })
}

/// One model that fits this Mac, with a short list of others.
#[tauri::command]
async fn first_run_plan(state: State<'_, AppState>) -> AppResult<firstrun::Plan> {
    let facts = repro::current_machine();
    let free = modelslocation::available(&state.data_dir)
        .then(|| llamaengine::get().and_then(|e| disk::available(&e.models_dir())))
        .flatten();
    Ok(firstrun::plan(&facts.chip, facts.memory_bytes, free))
}

/// Local servers that are already running and have at least one chat model.
#[tauri::command]
async fn detect_local_servers(state: State<'_, AppState>) -> AppResult<Vec<firstrun::FoundServer>> {
    let extra = {
        let conn = state.db.lock().unwrap();
        backend::load(&conn)?
            .into_iter()
            .filter(|b| {
                b.enabled && b.kind != backend::Kind::Engine && b.kind != backend::Kind::Ollama
            })
            .map(|b| (b.id, b.name, b.base_url))
            .collect::<Vec<_>>()
    };
    Ok(firstrun::detect_servers(&state.http, &extra).await)
}

/// A download or engine error as one plain message and one fix.
#[tauri::command]
fn first_run_failure(message: String) -> firstrun::Failure {
    firstrun::classify_failure(&message)
}

#[tauri::command]
fn system_ram() -> Option<u64> {
    imageengine::ram_bytes()
}

/// Reads a file the person attached: a PDF, text or code, sent as base64.
#[tauri::command]
async fn read_attachment(name: String, data: String) -> AppResult<attach::Attachment> {
    tauri::async_runtime::spawn_blocking(move || attach::read_base64(&name, &data))
        .await
        .map_err(|e| error::AppError::Other(e.to_string()))?
}

/// Files and folders for the `@` menu, best match first.
#[tauri::command]
async fn search_mentions(
    state: State<'_, AppState>,
    conversation_id: Option<String>,
    workspace: Option<String>,
    query: String,
) -> AppResult<Vec<mentions::Hit>> {
    let roots = mentions::roots(
        &state.db.lock().unwrap(),
        &state.data_dir,
        conversation_id.as_deref(),
        workspace.as_deref(),
    )?;
    tauri::async_runtime::spawn_blocking(move || mentions::search(&roots, &query))
        .await
        .map_err(|e| error::AppError::Other(e.to_string()))
}

/// Reads one mention: `path`, `project` (a file of the project `project_id`)
/// or `recipe`. `used` is how many characters the other mentions already take.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn read_mention(
    state: State<'_, AppState>,
    conversation_id: Option<String>,
    workspace: Option<String>,
    project_id: Option<String>,
    model: String,
    kind: String,
    id: String,
    used: usize,
) -> AppResult<attach::Attachment> {
    let num_ctx = effective_prefs(&state, &model).await?.num_ctx;
    let data_dir = state.data_dir.clone();
    let (roots, project) = {
        let conn = state.db.lock().unwrap();
        let project = match project_id.as_deref().filter(|_| kind == "project") {
            Some(p) => projects::get(&conn, p)?,
            None => None,
        };
        let roots = mentions::roots(
            &conn,
            &data_dir,
            conversation_id.as_deref(),
            workspace.as_deref(),
        )?;
        (roots, project)
    };
    tauri::async_runtime::spawn_blocking(move || match (kind.as_str(), project) {
        ("path", _) => mentions::read_path(&roots, &id, num_ctx, used),
        ("recipe", _) => mentions::read_recipe(&data_dir, &id, num_ctx, used),
        ("project", Some(p)) => mentions::read_project_file(&p, &id, num_ctx, used),
        _ => Err(error::AppError::Other(format!("`{id}` can't be added."))),
    })
    .await
    .map_err(|e| error::AppError::Other(e.to_string()))?
}

#[tauri::command]
async fn list_recipes(app: tauri::AppHandle) -> AppResult<Vec<recipes::RecipeInfo>> {
    on_worker(app, |state| {
        recipes::install_builtins(&state.db.lock().unwrap())?;
        Ok(recipes::list_info(&state.data_dir, None))
    })
    .await
}

#[tauri::command]
fn validate_recipe(state: State<'_, AppState>, id: String) -> AppResult<recipes::ValidationReport> {
    recipes::validate_id(&state.data_dir, None, &id)
}

#[tauri::command]
fn duplicate_recipe(state: State<'_, AppState>, id: String) -> AppResult<recipes::RecipeInfo> {
    recipes::duplicate_recipe(&state.data_dir, None, &id)
}

#[tauri::command]
fn delete_user_recipe(
    state: State<'_, AppState>,
    id: String,
    delete_runs: Option<bool>,
) -> AppResult<()> {
    recipes::delete_user_recipe(
        &state.db.lock().unwrap(),
        &state.data_dir,
        None,
        &id,
        delete_runs.unwrap_or(false),
    )
}

#[tauri::command]
fn hide_recipe(state: State<'_, AppState>, id: String) -> AppResult<Vec<String>> {
    recipes::hide_recipe(&state.db.lock().unwrap(), &id)
}

#[tauri::command]
fn unhide_recipe(state: State<'_, AppState>, id: String) -> AppResult<Vec<String>> {
    recipes::unhide_recipe(&state.db.lock().unwrap(), &id)
}

#[tauri::command]
fn list_hidden_recipes(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    recipes::hidden_recipe_ids(&state.db.lock().unwrap())
}

#[tauri::command]
fn recipe_run_created_files(state: State<'_, AppState>, id: String) -> AppResult<Vec<String>> {
    recipes::run_created_files(&state.db.lock().unwrap(), &id).map(|paths| {
        paths
            .into_iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect()
    })
}

#[tauri::command]
fn rename_user_recipe(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> AppResult<recipes::RecipeInfo> {
    recipes::rename_user_recipe(&state.data_dir, &id, &name)
}

#[tauri::command]
fn user_recipe_folder(state: State<'_, AppState>, id: String) -> AppResult<String> {
    recipes::user_recipe_folder(&state.data_dir, &id).map(|p| p.to_string_lossy().to_string())
}

#[tauri::command]
fn export_recipe(
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> AppResult<recipe_share::ShareManifest> {
    recipe_share::export_recipe(&state.data_dir, None, &id, Path::new(&path))
}

#[tauri::command]
fn preview_recipe_file(
    state: State<'_, AppState>,
    path: String,
) -> AppResult<recipe_share::RecipeSharePreview> {
    recipe_share::preview_file(&state.data_dir, Path::new(&path))
}

#[tauri::command]
fn import_recipe_file(
    state: State<'_, AppState>,
    path: String,
    choice: Option<recipe_share::CollisionChoice>,
) -> AppResult<recipes::RecipeInfo> {
    recipe_share::import_file(&state.data_dir, Path::new(&path), choice)
}

#[tauri::command]
fn stash_recipe_file(name: String, bytes: Vec<u8>) -> AppResult<String> {
    recipe_share::stash_bytes(&name, &bytes).map(|path| path.to_string_lossy().to_string())
}

#[tauri::command]
fn get_recipe_gallery_hidden(state: State<'_, AppState>) -> AppResult<bool> {
    recipe_gallery::hide_shared(&state.db.lock().unwrap())
}

#[tauri::command]
fn set_recipe_gallery_hidden(state: State<'_, AppState>, hidden: bool) -> AppResult<()> {
    recipe_gallery::set_hide_shared(&state.db.lock().unwrap(), hidden)
}

#[tauri::command]
async fn fetch_recipe_gallery(
    state: State<'_, AppState>,
) -> AppResult<recipe_gallery::GalleryFetch> {
    let hide = recipe_gallery::hide_shared(&state.db.lock().unwrap())?;
    recipe_gallery::fetch_index(&state.http, &state.data_dir, hide).await
}

#[tauri::command]
async fn download_recipe_gallery_entry(
    state: State<'_, AppState>,
    file: String,
    sha256: String,
) -> AppResult<String> {
    let hide = recipe_gallery::hide_shared(&state.db.lock().unwrap())?;
    recipe_gallery::download_entry(&state.http, &state.data_dir, hide, &file, &sha256).await
}

#[tauri::command]
fn take_opened_recipe_files(app: tauri::AppHandle) -> Vec<String> {
    app.try_state::<OpenedRecipeFiles>()
        .map(|state| std::mem::take(&mut *state.0.lock().unwrap()))
        .unwrap_or_default()
}

/// Paths of `.outrein-recipe` files opened from Finder before the window was ready.
struct OpenedRecipeFiles(Mutex<Vec<String>>);

#[tauri::command]
fn blank_recipe_document() -> recipe_builder::RecipeDocument {
    recipe_builder::blank_document()
}

#[tauri::command]
fn load_recipe_document(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<recipe_builder::RecipeDocument> {
    recipe_builder::load_document(&state.data_dir, &id)
}

#[tauri::command]
fn validate_recipe_document(document: recipe_builder::RecipeDocument) -> recipes::ValidationReport {
    recipe_builder::validate_document(&document)
}

#[tauri::command]
fn save_recipe_document(
    state: State<'_, AppState>,
    document: recipe_builder::RecipeDocument,
) -> AppResult<recipes::RecipeInfo> {
    recipe_builder::save_document(&state.data_dir, &document)
}

#[tauri::command]
fn list_recipe_builder_tools() -> Vec<String> {
    recipe_builder::known_tool_names()
}

#[tauri::command]
async fn draft_recipe_from_description(
    state: State<'_, AppState>,
    description: String,
    model: Option<String>,
) -> AppResult<recipe_builder::RecipeDocument> {
    let model = model.unwrap_or_default();
    place::asked(recipe_builder::draft_from_description(
        &state,
        &description,
        &model,
    ))
    .await
}

#[tauri::command]
async fn complete_recipe_stage(
    app: tauri::AppHandle,
    id: String,
) -> AppResult<recipes::RecipeRunView> {
    on_worker(app, move |state| {
        recipes::complete_stage(&state.db.lock().unwrap(), &state.data_dir, &id)
    })
    .await
}

#[tauri::command]
async fn start_recipe_run(
    app: tauri::AppHandle,
    recipe_id: String,
    mode: String,
    params: Option<serde_json::Value>,
    model: Option<String>,
    workspace: Option<String>,
) -> AppResult<recipes::RecipeRunView> {
    on_worker_timeout(app, move |state| {
        prosody::warm();
        recipes::start_run(
            &state.db.lock().unwrap(),
            &state.data_dir,
            &recipe_id,
            &mode,
            params.unwrap_or(serde_json::json!({})),
            model,
            None,
            workspace,
        )
    })
    .await
}

#[tauri::command]
async fn list_recipe_runs(
    app: tauri::AppHandle,
    recipe_id: Option<String>,
) -> AppResult<Vec<recipes::RecipeRun>> {
    on_worker(app, move |state| {
        recipes::list_runs(&state.db.lock().unwrap(), recipe_id.as_deref())
    })
    .await
}

#[tauri::command]
async fn get_recipe_run(app: tauri::AppHandle, id: String) -> AppResult<recipes::RecipeRunView> {
    on_worker(app, move |state| {
        recipes::run_view(&state.db.lock().unwrap(), &state.data_dir, &id)
    })
    .await
}

#[tauri::command]
async fn recipe_run_for_chat(
    app: tauri::AppHandle,
    conversation_id: String,
) -> AppResult<Option<recipes::RecipeRunView>> {
    on_worker_timeout(app, move |state| {
        let conn = state.db.lock().unwrap();
        match recipes::run_for_conversation(&conn, &conversation_id)? {
            Some(run) => Ok(Some(recipes::run_view(&conn, &state.data_dir, &run.id)?)),
            None => Ok(None),
        }
    })
    .await
}

#[tauri::command]
async fn pause_recipe_run(app: tauri::AppHandle, id: String) -> AppResult<recipes::RecipeRun> {
    on_worker(app, move |state| {
        recipes::pause_run(&state.db.lock().unwrap(), &id)
    })
    .await
}

#[tauri::command]
async fn resume_recipe_run(app: tauri::AppHandle, id: String) -> AppResult<recipes::RecipeRun> {
    on_worker(app, move |state| {
        recipes::resume_run(&state.db.lock().unwrap(), &id)
    })
    .await
}

#[tauri::command]
async fn rename_recipe_run(
    app: tauri::AppHandle,
    id: String,
    title: String,
) -> AppResult<recipes::RecipeRun> {
    on_worker(app, move |state| {
        recipes::rename_run(&state.db.lock().unwrap(), &id, &title)
    })
    .await
}

#[tauri::command]
async fn delete_recipe_run(
    app: tauri::AppHandle,
    id: String,
    trash_files: Option<bool>,
) -> AppResult<()> {
    on_worker(app, move |state| {
        recipes::delete_run(
            &state.db.lock().unwrap(),
            Some(&state.data_dir),
            &id,
            trash_files.unwrap_or(false),
        )
    })
    .await
}

#[tauri::command]
async fn approve_recipe_stage(app: tauri::AppHandle, id: String) -> AppResult<recipes::RecipeRun> {
    on_worker(app, move |state| {
        recipes::approve_stage(&state.db.lock().unwrap(), &state.data_dir, &id)
    })
    .await
}

#[tauri::command]
async fn approve_recipe_edit(
    app: tauri::AppHandle,
    run_id: String,
    index: usize,
    text: Option<String>,
) -> AppResult<recipes::RecipeRunView> {
    on_worker_timeout(app, move |state| {
        prosody::warm();
        let conn = state.db.lock().unwrap();
        poetry::apply_pending(&conn, &state.data_dir, &run_id, index, text.as_deref())?;
        recipes::run_view(&conn, &state.data_dir, &run_id)
    })
    .await
}

#[tauri::command]
async fn approve_all_recipe_edits(
    app: tauri::AppHandle,
    run_id: String,
) -> AppResult<recipes::RecipeRunView> {
    on_worker_timeout(app, move |state| {
        prosody::warm();
        let conn = state.db.lock().unwrap();
        poetry::apply_all_pending(&conn, &state.data_dir, &run_id)?;
        recipes::run_view(&conn, &state.data_dir, &run_id)
    })
    .await
}

#[tauri::command]
async fn reject_recipe_edit(
    app: tauri::AppHandle,
    run_id: String,
    index: usize,
) -> AppResult<recipes::RecipeRunView> {
    on_worker(app, move |state| {
        let conn = state.db.lock().unwrap();
        poetry::reject_pending(&conn, &run_id, index)?;
        recipes::run_view(&conn, &state.data_dir, &run_id)
    })
    .await
}

#[tauri::command]
async fn restore_recipe_revision(
    app: tauri::AppHandle,
    run_id: String,
    revision_id: String,
) -> AppResult<recipes::RecipeRunView> {
    on_worker(app, move |state| {
        let conn = state.db.lock().unwrap();
        poetry::restore_revision(&conn, &run_id, &revision_id)?;
        recipes::run_view(&conn, &state.data_dir, &run_id)
    })
    .await
}

#[tauri::command]
async fn export_recipe_poem(
    app: tauri::AppHandle,
    run_id: String,
    format: String,
    title: Option<String>,
) -> AppResult<String> {
    on_worker_timeout(app, move |state| {
        prosody::warm();
        let conn = state.db.lock().unwrap();
        let run = recipes::get_run(&conn, &run_id)?;
        let (ok, text) = poetry::run(
            &conn,
            &state.data_dir,
            &run.conversation_id,
            "export_poem",
            &serde_json::json!({ "format": format, "title": title.unwrap_or_else(|| "Poem".into()) }),
        );
        if ok {
            Ok(text)
        } else {
            Err(error::AppError::Other(text))
        }
    })
    .await
}

#[tauri::command]
async fn analyze_meter_lines(
    lines: Vec<String>,
    form: Option<String>,
) -> AppResult<prosody::MeterReport> {
    let task = tauri::async_runtime::spawn_blocking(move || {
        prosody::warm();
        prosody::analyze_meter(&prosody::AnalyzeInput {
            lines,
            target_pattern: None,
            target_rhyme: None,
            form,
        })
    });
    match tokio::time::timeout(std::time::Duration::from_secs(15), task).await {
        Ok(Ok(report)) => Ok(report),
        Ok(Err(e)) => Err(AppError::Other(e.to_string())),
        Err(_) => Err(AppError::Other(
            "The meter scan took too long and was stopped. Try again.".into(),
        )),
    }
}

/// Saves the user's message and runs the agent loop, streaming progress over `on_event`.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn send_message(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    conversation_id: String,
    model: String,
    content: String,
    use_tools: bool,
    images: Option<Vec<String>>,
    attachments: Option<Vec<attach::Attachment>>,
    // Who answers this message instead of the chat's assistant; "" is Pip.
    guest: Option<String>,
    // True lets Pip pick the model and puts the chat on Auto. False takes it
    // off. Absent, `model` answers this once and the chat stays as it was.
    auto: Option<bool>,
    // True sends this one message to `model`, and the chat keeps its own.
    one_job: Option<bool>,
    // True when it was said in a conversation, and the answer is read aloud.
    spoken: Option<bool>,
    on_event: Channel<ChatEvent>,
) -> AppResult<()> {
    let chat = conversation_id.clone();
    if spoken.unwrap_or(false) {
        talktime::main_queued(&model, false);
    }
    let args = agent::RunArgs {
        conversation_id,
        model,
        content,
        use_tools,
        images: images.unwrap_or_default(),
        attachments: attachments.unwrap_or_default(),
    };
    let run = Box::pin(async {
        if let Some(on) = auto {
            db::set_auto_model(&state.db.lock().unwrap(), &chat, on)?;
        }
        let turn = auto::run(&state, args, auto, &on_event);
        let turn = hosted::one_job(one_job.unwrap_or(false), turn);
        place::asked(agent::spoken(spoken.unwrap_or(false), turn)).await
    });
    let done = match guest {
        Some(assistant) => profiles::with_guest(&chat, &assistant, run).await,
        None => run.await,
    };
    tell_of_assistants(&app);
    done
}

/// The models Pip picked in a chat, and why.
#[tauri::command]
async fn auto_choices(
    app: tauri::AppHandle,
    conversation_id: String,
) -> AppResult<Vec<auto::Pick>> {
    on_worker(app, move |state| {
        auto::for_chat(&state.db.lock().unwrap(), &conversation_id)
    })
    .await
}

#[tauri::command]
fn get_auto_care(state: State<AppState>) -> AppResult<auto::Care> {
    auto::care(&state.db.lock().unwrap())
}

#[tauri::command]
fn set_auto_care(state: State<AppState>, care: auto::Care) -> AppResult<auto::Care> {
    auto::set_care(&state.db.lock().unwrap(), care)
}

fn budget_of(state: &AppState) -> Option<u64> {
    let prefs = db::runtime_prefs(&state.db.lock().unwrap()).ok()?;
    ollama::effective_budget_bytes(&prefs.vram_budget)
}

fn locals_from(list: &backend::ModelList) -> Vec<catalog::LocalModel> {
    list.models
        .iter()
        .filter(|m| m.backend_id == "ollama" || m.key.starts_with("ollama::"))
        .map(|m| catalog::LocalModel {
            key: m.key.clone(),
            name: m.name.clone(),
            size: m.size,
            parameter_size: m.parameter_size.clone(),
            family: m.family.clone(),
            quantization: m.quantization.clone(),
            fit: m.fit,
            updated_at: m.modified_at.clone(),
            vision: None,
        })
        .collect()
}

#[tauri::command]
async fn explore_library(state: State<'_, AppState>) -> AppResult<catalog::ExplorePage> {
    let listed = list_models(state.clone()).await?;
    let mut locals = locals_from(&listed);
    let sight =
        futures_util::future::join_all(locals.iter().map(|m| vision::detect(&state, &m.key))).await;
    for (local, seen) in locals.iter_mut().zip(sight) {
        local.vision = seen.ok().map(|v| v.supported);
    }
    Ok(catalog::ExplorePage {
        installed: locals.iter().map(catalog::card_from_local).collect(),
        explainers: catalog::explainers(),
        detected_vram_gb: ollama::detect_vram_bytes().map(ollama::bytes_to_gb),
    })
}

/// The model hub's Discover list. `refresh` skips the saved copy.
#[tauri::command]
async fn hub_search(
    state: State<'_, AppState>,
    query: String,
    sort: modelhub::Sort,
    refresh: bool,
) -> AppResult<modelhub::HubPage> {
    let installed: Vec<String> = match list_models(state.clone()).await {
        Ok(list) => list.models.into_iter().map(|m| m.name).collect(),
        Err(_) => Vec::new(),
    };
    let budget = budget_of(&state);
    let hub = huggingface::Hub::new()?;
    modelhub::search(&state.db, &hub, &query, sort, refresh, budget, &installed).await
}

#[tauri::command]
async fn model_releases(
    state: State<'_, AppState>,
    watchlist: Option<Vec<String>>,
) -> AppResult<releases::ReleaseFeed> {
    let budget = budget_of(&state);
    let hub = huggingface::Hub::new()?;
    let watchlist = releases::watchlist_or_default(watchlist);
    Ok(releases::load_feed(&state.db, &hub, budget, &watchlist).await)
}

#[tauri::command]
fn release_watchlist_default() -> Vec<String> {
    releases::WATCHLIST.iter().map(|s| s.to_string()).collect()
}

#[tauri::command]
async fn model_detail(state: State<'_, AppState>, id: String) -> AppResult<catalog::ModelProfile> {
    let budget = budget_of(&state);
    if let Some(name) = id.strip_prefix("ollama::") {
        let (client, model_name) = state.client_for(&format!("ollama::{name}"))?;
        let show = match client {
            backend::Client::Ollama(ollama) => ollama.show(&model_name).await?,
            backend::Client::OpenAi(_) => {
                return Err(AppError::Other(
                    "model details from /api/show are available for Ollama models".into(),
                ));
            }
        };
        let listed = list_models(state.clone()).await.ok();
        let size = listed.as_ref().and_then(|list| {
            list.models
                .iter()
                .find(|m| m.name == model_name || m.key == format!("ollama::{model_name}"))
                .map(|m| m.size)
        });
        return Ok(catalog::profile_from_show(name, &show, size, budget));
    }
    let repo = id
        .strip_prefix("hf:")
        .ok_or_else(|| AppError::Other("model id should start with ollama:: or hf:".into()))?;
    let listed = list_models(state.clone()).await.ok();
    let installed = listed.as_ref().is_some_and(|list| {
        list.models.iter().any(|m| {
            catalog::installed_names_match(&m.name, &format!("hf.co/{repo}"))
                || m.name.eq_ignore_ascii_case(repo)
        })
    });
    let hub = huggingface::Hub::new()?;
    catalog::load_hub_profile(&state.db, &hub, repo, budget, installed).await
}

#[tauri::command]
fn list_explainers() -> Vec<catalog::Explainer> {
    catalog::explainers()
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
enum PullEvent {
    /// What to stop it by in Running now. A stopped pull sends no `Finished`.
    #[serde(rename_all = "camelCase")]
    Started {
        job_id: String,
    },
    #[serde(rename_all = "camelCase")]
    Progress {
        status: String,
        completed: Option<u64>,
        total: Option<u64>,
    },
    Finished {
        name: String,
    },
}

#[tauri::command]
async fn pull_model(
    state: State<'_, AppState>,
    name: String,
    on_event: Channel<PullEvent>,
) -> AppResult<bool> {
    execute_pull(&state, name, &on_event, Arc::new(AtomicBool::new(false))).await
}

/// Installs a model with Ollama. False when `cancel` was set first, by Stop:
/// Ollama then lists no such model, and a later pull picks up where it left off.
async fn execute_pull(
    state: &AppState,
    name: String,
    on_event: &Channel<PullEvent>,
    cancel: Arc<AtomicBool>,
) -> AppResult<bool> {
    let name = name.trim().to_string();
    if name.is_empty() || name.len() > 200 {
        return Err(AppError::Other("that is not an Ollama model name".into()));
    }
    let configs = backend::load(&state.db.lock().unwrap())?;
    let ollama = configs
        .iter()
        .find(|c| c.enabled && c.kind == backend::Kind::Ollama)
        .cloned()
        .ok_or_else(|| AppError::Other("no Ollama server is enabled in Settings".into()))?;
    let client = ollama::Ollama::new(&ollama.base_url);
    let listed = activity::begin(activity::Kind::Download, &name).stop_flag(cancel.clone());
    on_event
        .send(PullEvent::Started {
            job_id: listed.id(),
        })
        .map_err(|e| AppError::Other(format!("UI channel closed: {e}")))?;
    let installed = AtomicBool::new(false);
    let pulled = {
        let pull = client.pull(&name, |progress| {
            if progress.done {
                installed.store(true, Ordering::SeqCst);
            }
            match (progress.completed, progress.total) {
                (Some(done), Some(total)) => listed.bytes(done, total),
                _ => listed.detail(&progress.status),
            }
            on_event
                .send(PullEvent::Progress {
                    status: progress.status,
                    completed: progress.completed,
                    total: progress.total,
                })
                .map_err(|e| AppError::Other(format!("UI channel closed: {e}")))
        });
        // Dropping the pull closes the request, which is how Ollama is told to stop.
        tokio::select! {
            biased;
            result = pull => result,
            () = ollama::wait_cancelled(&cancel) => {
                if !installed.load(Ordering::SeqCst) {
                    return Ok(false);
                }
                Ok(())
            }
        }
    };
    if let Err(e) = pulled {
        let id = listed.id();
        drop(listed);
        record_job_failure(state, &id, &e.to_string());
        return Err(e);
    }
    on_event
        .send(PullEvent::Finished { name: name.clone() })
        .map_err(|e| AppError::Other(format!("UI channel closed: {e}")))?;
    Ok(true)
}

#[tauri::command]
async fn compare_specs(
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> AppResult<Vec<catalog::SpecRow>> {
    if !(2..=4).contains(&ids.len()) {
        return Err(AppError::Other("compare two, three, or four models".into()));
    }
    let mut profiles = Vec::new();
    for id in ids {
        profiles.push(model_detail(state.clone(), id).await?);
    }
    Ok(catalog::spec_rows(&profiles))
}

pub(crate) fn probe_origins(state: &AppState) -> AppResult<Vec<probes::ProbeOrigin>> {
    let packs_root = state.data_dir.join("packs");
    let loose = state.data_dir.join("probes");
    let conn = state.db.lock().unwrap();
    packs::enabled_probe_origins(&conn, &packs_root, Some(&loose)).map_err(AppError::Other)
}

#[tauri::command]
async fn list_probes(app: tauri::AppHandle) -> AppResult<Vec<probes::ProbeSummary>> {
    on_worker(app, |state| Ok(probes::summaries(&probe_origins(state)?))).await
}

#[tauri::command]
fn probe_directory(state: State<'_, AppState>) -> String {
    state.data_dir.join("probes").display().to_string()
}

#[tauri::command]
fn save_comparison_probe(
    state: State<'_, AppState>,
    prompt: String,
) -> AppResult<probes::ProbeSummary> {
    let dir = state.data_dir.join("probes");
    probes::save_prompt_probe(&dir, &prompt).map_err(AppError::Other)
}

#[tauri::command]
async fn run_probes(
    state: State<'_, AppState>,
    probe_ids: Vec<String>,
    models: Vec<String>,
    on_event: Channel<probes::ProbeEvent>,
) -> AppResult<Option<probes::ProbeSession>> {
    let cancel = Arc::new(AtomicBool::new(false));
    place::asked(execute_probes(&state, probe_ids, models, &on_event, cancel)).await
}

/// Runs the probes and saves the session. `None` when `cancel` was set, by Stop
/// or by the caller: part of a suite is not a scorecard, so nothing is saved.
pub(crate) async fn execute_probes(
    state: &AppState,
    probe_ids: Vec<String>,
    models: Vec<String>,
    on_event: &Channel<probes::ProbeEvent>,
    cancel: Arc<AtomicBool>,
) -> AppResult<Option<probes::ProbeSession>> {
    if models.is_empty() || models.len() > 4 {
        return Err(AppError::Other("pick one to four models".into()));
    }
    if probe_ids.is_empty() {
        return Err(AppError::Other("pick at least one probe".into()));
    }
    let loaded = probe_origins(state)?;
    let selected: Vec<_> = probe_ids
        .iter()
        .filter_map(|id| loaded.iter().find(|item| &item.probe.id == id).cloned())
        .collect();
    if selected.is_empty() {
        return Err(AppError::Other("none of those probes are installed".into()));
    }
    let session_id = uuid::Uuid::new_v4().to_string();
    // Vision probes only run on models that can see. The rest are reported as
    // skipped and kept out of the scores.
    let mut sighted = HashMap::new();
    if selected.iter().any(|item| item.probe.needs_vision()) {
        for model_key in &models {
            sighted.insert(model_key.clone(), vision::detect(state, model_key).await?);
        }
    }
    let runs = |model_key: &String, probe: &probes::Probe| {
        !probe.needs_vision() || sighted.get(model_key).is_some_and(|v| v.supported)
    };
    let listed = activity::begin(
        activity::Kind::Probes,
        match selected.as_slice() {
            [one] => format!("Test: {}", one.probe.title),
            many => format!("{} tests", many.len()),
        },
    )
    .stop_flag(cancel.clone());
    let stopped = || cancel.load(Ordering::SeqCst);
    let total = models
        .iter()
        .map(|m| selected.iter().filter(|item| runs(m, &item.probe)).count())
        .sum::<usize>() as u32;
    on_event
        .send(probes::ProbeEvent::Started {
            session_id: session_id.clone(),
            total,
            job_id: listed.id(),
        })
        .map_err(|e| AppError::Other(format!("UI channel closed: {e}")))?;
    let mut results = Vec::new();
    let mut prompt_results = Vec::new();
    let mut index = 0u32;
    // One model at a time, so a laptop is not asked to load several at once.
    let machine = repro::current_machine();
    for model_key in &models {
        let (client, model_name) = state.client_for(model_key)?;
        let facts = {
            let url = {
                let conn = state.db.lock().unwrap();
                repro::ollama_base(&conn, model_key)
            };
            match url {
                Some(url) => repro::gather_ollama(&url, &model_name).await,
                None => repro::OllamaFacts::default(),
            }
        };
        for origin in &selected {
            if stopped() {
                return Ok(None);
            }
            if !runs(model_key, &origin.probe) {
                let reason = sighted
                    .get(model_key)
                    .map(|v| vision::refusal(model_key, v))
                    .unwrap_or_else(|| "this model can't read images".into());
                on_event
                    .send(probes::ProbeEvent::Skipped {
                        skipped: probes::SkippedProbe {
                            probe_id: origin.probe.id.clone(),
                            title: origin.probe.title.clone(),
                            model: model_key.clone(),
                            reason,
                        },
                    })
                    .map_err(|e| AppError::Other(format!("UI channel closed: {e}")))?;
                continue;
            }
            listed.on_model(model_key);
            listed.detail(&origin.probe.title);
            listed.progress(u64::from(index), u64::from(total));
            on_event
                .send(probes::ProbeEvent::ProbeStarted {
                    probe_id: origin.probe.id.clone(),
                    model: model_key.clone(),
                    index,
                    total,
                })
                .map_err(|e| AppError::Other(format!("UI channel closed: {e}")))?;
            index += 1;
            let logprobs = {
                let conn = state.db.lock().unwrap();
                db::runtime_prefs(&conn)
                    .map(|prefs| db::token_lens_enabled(&prefs.token_lens))
                    .unwrap_or(true)
            };
            let probe = &origin.probe;
            let num_ctx = if matches!(probe.expect, probes::Expect::Needle { .. }) {
                8192
            } else {
                4096
            };
            let outcome = probes::run_probe(
                &client,
                &model_name,
                model_key,
                probe,
                logprobs,
                false,
                &cancel,
            )
            .await;
            if stopped() {
                return Ok(None);
            }
            // The same tool probe again with the tools described in the
            // prompt, so tuning can tell which way suits the model. It isn't
            // part of the session's scores.
            if probe.category == "tool_calling" && !probe.tools.is_empty() {
                let other =
                    probes::run_probe(&client, &model_name, model_key, probe, false, true, &cancel)
                        .await;
                if stopped() {
                    return Ok(None);
                }
                prompt_results.push(tuning::PromptToolResult {
                    model: model_key.clone(),
                    probe_id: probe.id.clone(),
                    passed: other.score.passed,
                    detail: other.score.detail,
                    error: other.error,
                });
            }
            let trace_id = {
                let conn = state.db.lock().unwrap();
                trace::persist(
                    &conn,
                    None,
                    "probe",
                    &probe.title,
                    Some(model_key),
                    &outcome.steps,
                )?
            };
            let result = probes::ProbeResultView {
                id: uuid::Uuid::new_v4().to_string(),
                probe_id: probe.id.clone(),
                title: probe.title.clone(),
                category: probe.category.clone(),
                model: model_key.clone(),
                score: outcome.score.score,
                passed: outcome.score.passed,
                latency_ms: outcome.latency_ms,
                tokens_per_second: outcome.tokens_per_second,
                output: outcome.output,
                detail: outcome.score.detail,
                error: outcome.error,
                trace_id: Some(trace_id),
                steps: outcome.steps,
                ttft_ns: outcome.ttft_ns,
                vram_bytes: facts.vram_bytes,
                repro: repro::assemble(
                    &facts,
                    &machine,
                    repro::Stamp {
                        harness_variant: "probe".into(),
                        harness_options: repro::probe_options(num_ctx),
                        pack_name: origin.pack_name.clone(),
                        pack_version: origin.pack_version.clone(),
                        probe_name: probe.title.clone(),
                    },
                ),
            };
            on_event
                .send(probes::ProbeEvent::ProbeFinished {
                    result: result.clone(),
                })
                .map_err(|e| AppError::Other(format!("UI channel closed: {e}")))?;
            results.push(result);
        }
    }
    let title = format!("{} probes · {} models", selected.len(), models.len());
    let session = {
        let conn = state.db.lock().unwrap();
        tuning::save_prompt_results(&conn, &session_id, &prompt_results)?;
        probes::save_session(&conn, &session_id, &title, &models, &results)?
    };
    on_event
        .send(probes::ProbeEvent::Finished {
            session: session.clone(),
        })
        .map_err(|e| AppError::Other(format!("UI channel closed: {e}")))?;
    Ok(Some(session))
}

#[tauri::command]
async fn list_probe_sessions(app: tauri::AppHandle) -> AppResult<Vec<probes::ProbeSession>> {
    on_worker(app, |state| {
        probes::list_sessions(&state.db.lock().unwrap())
    })
    .await
}

#[tauri::command]
fn get_probe_session(state: State<'_, AppState>, id: String) -> AppResult<probes::ProbeSession> {
    probes::get_session(&state.db.lock().unwrap(), &id)
}

#[tauri::command]
fn inspect_conversation(
    state: State<'_, AppState>,
    conversation_id: String,
) -> AppResult<trace::TraceView> {
    trace::inspect_conversation(&state.db.lock().unwrap(), &conversation_id)
}

#[tauri::command]
fn list_conversation_traces(
    state: State<'_, AppState>,
    conversation_id: String,
) -> AppResult<Vec<trace::TraceHead>> {
    trace::list_conversation_traces(&state.db.lock().unwrap(), &conversation_id)
}

#[tauri::command]
fn export_trace(state: State<'_, AppState>, id: String) -> AppResult<String> {
    trace::export_json(&state.db.lock().unwrap(), &id)
}

fn selected_probes(state: &AppState, probe_ids: &[String]) -> AppResult<Vec<probes::Probe>> {
    if probe_ids.is_empty() {
        return Err(AppError::Other("pick at least one probe".into()));
    }
    let loaded = probe_origins(state)?;
    let selected: Vec<_> = probe_ids
        .iter()
        .filter_map(|id| {
            loaded
                .iter()
                .find(|item| &item.probe.id == id)
                .map(|item| item.probe.clone())
        })
        .collect();
    if selected.is_empty() {
        return Err(AppError::Other("none of those probes are installed".into()));
    }
    Ok(selected)
}

async fn lookup_digest(state: &AppState, model_key: &str) -> Option<String> {
    let (backend_id, name) = backend::split_key(model_key);
    let base_url = {
        let configs = backend::load(&state.db.lock().unwrap()).ok()?;
        let cfg = configs.into_iter().find(|item| item.id == backend_id)?;
        if cfg.kind != backend::Kind::Ollama {
            return None;
        }
        cfg.base_url
    };
    ollama::Ollama::new(base_url)
        .model_digest(name)
        .await
        .ok()
        .flatten()
}

/// Runs the experiment and saves it. `None` when `cancel` was set, by Stop or by
/// the caller: part of a comparison is not a result, so nothing of it is kept.
pub(crate) async fn execute_lab(
    state: &AppState,
    spec: lab::LabSpec,
    on_event: &Channel<lab::LabEvent>,
    cancel: Arc<AtomicBool>,
) -> AppResult<Option<lab::ExperimentView>> {
    let mut spec = spec;
    lab::resolve_skills(&mut spec, &state.data_dir)?;
    let repetitions = lab::check_repetitions(spec.repetitions)?;
    let pairing = lab::validate_pair(&spec.variant_a, &spec.variant_b, spec.allow_confounded)?;
    let probes = selected_probes(state, &spec.probe_ids)?;
    let (client, model_name) = state.client_for(&spec.model)?;
    let digest = lookup_digest(state, &spec.model).await;
    let title = spec
        .title
        .clone()
        .unwrap_or_else(|| lab::experiment_title(&spec.model, &pairing));
    let (id, made_here) = {
        let conn = state.db.lock().unwrap();
        if let Some(existing) = spec.id.clone() {
            if lab::get_experiment(&conn, &existing).is_ok() {
                lab::update_spec(
                    &conn,
                    &existing,
                    &title,
                    digest.as_deref(),
                    &pairing,
                    repetitions,
                    &spec.variant_a,
                    &spec.variant_b,
                    &spec.probe_ids,
                )?;
                (existing, false)
            } else {
                lab::insert_experiment(
                    &conn,
                    &existing,
                    &title,
                    &spec.model,
                    digest.as_deref(),
                    &pairing,
                    repetitions,
                    &spec.variant_a,
                    &spec.variant_b,
                    &spec.probe_ids,
                )?;
                (existing, true)
            }
        } else {
            let fresh = uuid::Uuid::new_v4().to_string();
            lab::insert_experiment(
                &conn,
                &fresh,
                &title,
                &spec.model,
                digest.as_deref(),
                &pairing,
                repetitions,
                &spec.variant_a,
                &spec.variant_b,
                &spec.probe_ids,
            )?;
            (fresh, true)
        }
    };
    {
        let facts = {
            let url = {
                let conn = state.db.lock().unwrap();
                repro::ollama_base(&conn, &spec.model)
            };
            match url {
                Some(url) => repro::gather_ollama(&url, &model_name).await,
                None => repro::OllamaFacts::default(),
            }
        };
        let pack = probes
            .first()
            .map(|probe| probe_pack(state, &probe.id))
            .unwrap_or_else(|| (probes::BUILTIN_PACK.into(), probes::BUILTIN_VERSION.into()));
        let options = serde_json::json!({
            "dial": pairing.dial.map(|dial| dial.label()),
            "repetitions": repetitions,
            "confounded": pairing.confounded,
            "a": spec.variant_a,
            "b": spec.variant_b,
        });
        let repro = repro::assemble(
            &facts,
            &repro::current_machine(),
            repro::Stamp {
                harness_variant: "lab".into(),
                harness_options: options,
                pack_name: pack.0,
                pack_version: pack.1,
                probe_name: spec.probe_ids.join(", "),
            },
        );
        let conn = state.db.lock().unwrap();
        lab::set_repro(&conn, &id, &repro)?;
    }
    let total = (probes.len() as u32)
        .saturating_mul(repetitions)
        .saturating_mul(2);
    let listed = activity::begin(activity::Kind::Lab, &title)
        .model(&spec.model)
        .stop_flag(cancel.clone());
    on_event
        .send(lab::LabEvent::Started {
            experiment_id: id.clone(),
            total,
            job_id: listed.id(),
        })
        .map_err(|err| AppError::Other(format!("UI channel closed: {err}")))?;
    let mut done = 0;
    for probe in &probes {
        for repetition in 0..repetitions {
            for (label, variant) in [("a", &spec.variant_a), ("b", &spec.variant_b)] {
                listed.detail(&probe.title);
                listed.progress(done, u64::from(total));
                done += 1;
                let trial = lab::run_trial(lab::TrialInput {
                    client: &client,
                    model_name: &model_name,
                    model_key: &spec.model,
                    probe,
                    variant_label: label,
                    variant,
                    repetition,
                    seed_is_dial: pairing.seed_is_dial(),
                    logprobs: {
                        let conn = state.db.lock().unwrap();
                        db::runtime_prefs(&conn)
                            .map(|prefs| db::token_lens_enabled(&prefs.token_lens))
                            .unwrap_or(true)
                    },
                });
                // Dropping the trial also ends the request to the model.
                let draft = tokio::select! {
                    biased;
                    () = ollama::wait_cancelled(&cancel) => {
                        lab::discard_run(&state.db.lock().unwrap(), &id, made_here)?;
                        return Ok(None);
                    }
                    draft = trial => draft,
                };
                let trace_id = {
                    let conn = state.db.lock().unwrap();
                    trace::persist(
                        &conn,
                        None,
                        "lab",
                        &lab::trace_title(label, &probe.title, repetition),
                        Some(&spec.model),
                        &draft.trace_steps,
                    )?
                };
                let trial = lab::draft_view(&id, &draft, Some(trace_id));
                {
                    let conn = state.db.lock().unwrap();
                    lab::insert_trial(&conn, &id, &trial)?;
                }
                on_event
                    .send(lab::LabEvent::TrialFinished { trial })
                    .map_err(|err| AppError::Other(format!("UI channel closed: {err}")))?;
            }
        }
    }
    if cancel.load(Ordering::SeqCst) {
        lab::discard_run(&state.db.lock().unwrap(), &id, made_here)?;
        return Ok(None);
    }
    let experiment = {
        let conn = state.db.lock().unwrap();
        lab::get_experiment(&conn, &id)?
    };
    on_event
        .send(lab::LabEvent::Finished {
            experiment: experiment.clone(),
        })
        .map_err(|err| AppError::Other(format!("UI channel closed: {err}")))?;
    Ok(Some(experiment))
}

#[tauri::command]
async fn run_lab(
    state: State<'_, AppState>,
    spec: lab::LabSpec,
    on_event: Channel<lab::LabEvent>,
) -> AppResult<Option<lab::ExperimentView>> {
    let cancel = Arc::new(AtomicBool::new(false));
    place::asked(execute_lab(&state, spec, &on_event, cancel)).await
}

#[tauri::command]
async fn rerun_lab(
    state: State<'_, AppState>,
    id: String,
    on_event: Channel<lab::LabEvent>,
) -> AppResult<Option<lab::ExperimentView>> {
    let cancel = Arc::new(AtomicBool::new(false));
    place::asked(rerun_lab_with(&state, id, &on_event, cancel)).await
}

/// Runs a saved experiment again. Stopped, it keeps the results it had.
pub(crate) async fn rerun_lab_with(
    state: &AppState,
    id: String,
    on_event: &Channel<lab::LabEvent>,
    cancel: Arc<AtomicBool>,
) -> AppResult<Option<lab::ExperimentView>> {
    let before = lab::get_experiment(&state.db.lock().unwrap(), &id)?;
    let spec = rerun_spec(state, id)?;
    let done = execute_lab(state, spec, on_event, cancel).await?;
    if done.is_none() {
        lab::put_back(&state.db.lock().unwrap(), &before)?;
    }
    Ok(done)
}

/// Clears an experiment's trials and returns its spec, ready to run again.
fn rerun_spec(state: &AppState, id: String) -> AppResult<lab::LabSpec> {
    let conn = state.db.lock().unwrap();
    let existing = lab::get_experiment(&conn, &id)?;
    lab::clear_trials(&conn, &id)?;
    Ok(lab::LabSpec {
        id: Some(id),
        model: existing.model,
        variant_a: existing.variant_a,
        variant_b: existing.variant_b,
        allow_confounded: existing.confounded,
        repetitions: existing.repetitions,
        probe_ids: existing.probe_ids,
        title: Some(existing.title),
    })
}

#[tauri::command]
fn list_lab_experiments(state: State<'_, AppState>) -> AppResult<Vec<lab::ExperimentSummary>> {
    lab::list_experiments(&state.db.lock().unwrap())
}

#[tauri::command]
fn get_lab_experiment(state: State<'_, AppState>, id: String) -> AppResult<lab::ExperimentView> {
    lab::get_experiment(&state.db.lock().unwrap(), &id)
}

#[tauri::command]
fn clone_lab_experiment(
    state: State<'_, AppState>,
    id: String,
    edits: lab::CloneEdits,
) -> AppResult<lab::ExperimentView> {
    lab::clone_experiment(&state.db.lock().unwrap(), &id, &edits)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct RunSummary {
    id: String,
    kind: String,
    title: String,
    subtitle: String,
    created_at: String,
}

#[tauri::command]
async fn list_runs(app: tauri::AppHandle) -> AppResult<Vec<RunSummary>> {
    on_worker(app, |state| {
        let conn = state.db.lock().unwrap();
        let mut runs: Vec<RunSummary> = Vec::new();
        // Compare groups collapse to one row. The id stays a conversation id so
        // the inspector can rebuild that side of the comparison.
        let mut seen_groups: HashMap<String, usize> = HashMap::new();
        for conv in db::list_conversations(&conn)? {
            if let Some(group) = conv.compare_group.clone() {
                if let Some(&idx) = seen_groups.get(&group) {
                    if let Some(model) = conv.model.filter(|m| !runs[idx].subtitle.contains(m)) {
                        runs[idx].subtitle.push_str(" · ");
                        runs[idx].subtitle.push_str(&model);
                    }
                    continue;
                }
                seen_groups.insert(group, runs.len());
                runs.push(RunSummary {
                    id: conv.id,
                    kind: "compare".into(),
                    title: conv.title,
                    subtitle: conv.model.unwrap_or_else(|| "Compare".into()),
                    created_at: conv.updated_at,
                });
                continue;
            }
            runs.push(RunSummary {
                id: conv.id,
                kind: "chat".into(),
                title: conv.title,
                subtitle: conv.model.unwrap_or_else(|| "Chat".into()),
                created_at: conv.updated_at,
            });
        }
        for session in probes::list_sessions(&conn)? {
            runs.push(RunSummary {
                id: session.id,
                kind: "probe".into(),
                title: session.title,
                subtitle: format!("{} results", session.results.len()),
                created_at: session.created_at,
            });
        }
        for bake in bakeoff::list_summaries(&conn)? {
            runs.push(RunSummary {
                id: bake.id,
                kind: "bakeoff".into(),
                title: crate::title_from(&bake.prompt),
                subtitle: format!("{} models", bake.runs.len()),
                created_at: bake.created_at,
            });
        }
        for fork in trace::list_forks(&conn)? {
            runs.push(RunSummary {
                id: fork.id,
                kind: "fork".into(),
                title: fork.title,
                subtitle: fork.model.unwrap_or_else(|| "Fork".into()),
                created_at: fork.created_at,
            });
        }
        for head in trace::list_source_heads(&conn, "lab")? {
            runs.push(RunSummary {
                id: head.id,
                kind: "lab".into(),
                title: head.title,
                subtitle: head.model.unwrap_or_else(|| "Harness lab".into()),
                created_at: head.created_at,
            });
        }
        runs.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(runs)
    })
    .await
}

#[tauri::command]
fn get_trace(state: State<'_, AppState>, id: String) -> AppResult<trace::TraceView> {
    trace::get(&state.db.lock().unwrap(), &id)
}

#[tauri::command]
fn list_failures(state: State<'_, AppState>) -> AppResult<Vec<trace::FailureHit>> {
    trace::list_failures(&state.db.lock().unwrap())
}

#[tauri::command]
async fn fork_trace(
    state: State<'_, AppState>,
    trace_id: String,
    step_index: usize,
    edits: fork::ForkEdits,
) -> AppResult<trace::TraceView> {
    let _listed = activity::begin(activity::Kind::Replay, "Trying a step again");
    place::asked(fork::run(&state, &trace_id, step_index, edits)).await
}

#[tauri::command]
fn stage_fork(state: State<'_, AppState>, trace_id: String) -> AppResult<changeset::ChangesetView> {
    fork::stage(&state.db.lock().unwrap(), &trace_id)
}

const RECALL_KEY: &str = "recall-map";
const PROVE_KEY: &str = "prove-run";
const RECALL_SETTING: &str = "recall_map_last";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
enum RecallEvent {
    #[serde(rename_all = "camelCase")]
    Started {
        total: u32,
        fact: String,
        model: String,
    },
    #[serde(rename_all = "camelCase")]
    Progress {
        index: u32,
        total: u32,
        size: u32,
        depth: f64,
    },
    Cell {
        cell: tokens::RecallCell,
    },
    Finished {
        run: tokens::RecallRun,
    },
}

struct RecallGuard<'a>(&'a AppState);

impl Drop for RecallGuard<'_> {
    fn drop(&mut self) {
        self.0.running.lock().unwrap().remove(RECALL_KEY);
    }
}

fn send_recall(on_event: &Channel<RecallEvent>, event: RecallEvent) -> AppResult<()> {
    on_event
        .send(event)
        .map_err(|err| AppError::Other(format!("UI channel closed: {err}")))
}

/// Plants one fact at several depths and context sizes, then asks the model for it.
/// Long prompts are slow on a laptop, so this runs one cell at a time and can be cancelled.
#[tauri::command]
async fn run_recall_map(
    state: State<'_, AppState>,
    model: String,
    on_event: Channel<RecallEvent>,
) -> AppResult<tokens::RecallRun> {
    {
        let mut running = state.running.lock().unwrap();
        if running.contains_key(RECALL_KEY) {
            return Err(AppError::Other("a recall map is already running".into()));
        }
        running.insert(RECALL_KEY.to_string(), Arc::new(AtomicBool::new(false)));
    }
    let _guard = RecallGuard(&state);
    let cancel = state
        .running
        .lock()
        .unwrap()
        .get(RECALL_KEY)
        .cloned()
        .ok_or_else(|| AppError::Other("recall map was cancelled before it started".into()))?;
    let (client, model_name) = place::asked(async { state.client_for(&model) }).await?;
    let fact = tokens::fresh_fact();
    let plan = tokens::recall_plan(&fact);
    let total = plan.len() as u32;
    send_recall(
        &on_event,
        RecallEvent::Started {
            total,
            fact: fact.clone(),
            model: model.clone(),
        },
    )?;
    let listed = activity::begin(activity::Kind::Recall, "Recall map")
        .model(&model)
        .stop_flag(cancel.clone());
    let mut cells = Vec::new();
    let mut cancelled = false;
    for (index, prompt) in plan.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            cancelled = true;
            break;
        }
        listed.progress(index as u64, u64::from(total));
        send_recall(
            &on_event,
            RecallEvent::Progress {
                index: index as u32,
                total,
                size: prompt.size,
                depth: prompt.depth,
            },
        )?;
        let messages = vec![ollama::ChatMessage::text("user", prompt.prompt.clone())];
        let params = context::GenParams {
            num_ctx: prompt.size,
            max_tokens: 32,
            temperature: Some(0.0),
            think: Some(false),
            logprobs: false,
            num_predict: Some(32),
            ..context::GenParams::default()
        };
        let mut text = String::new();
        let streamed = client
            .chat_stream(&model_name, &messages, None, &params, &cancel, |chunk| {
                if let Some(message) = chunk.message {
                    text.push_str(&message.content);
                }
                Ok(())
            })
            .await;
        let error = match streamed {
            Ok(()) => None,
            Err(err) => {
                if cancel.load(Ordering::SeqCst) {
                    cancelled = true;
                }
                Some(err.to_string())
            }
        };
        let output: String = text.chars().take(240).collect();
        let cell = tokens::RecallCell {
            size: prompt.size,
            depth: prompt.depth,
            recalled: tokens::score_recall(&text, &fact),
            output,
            error,
        };
        cells.push(cell.clone());
        send_recall(&on_event, RecallEvent::Cell { cell })?;
        if cancelled {
            break;
        }
    }
    let run = tokens::RecallRun {
        id: uuid::Uuid::new_v4().to_string(),
        model,
        fact,
        created_at: chrono::Utc::now().to_rfc3339(),
        cancelled,
        cells,
    };
    {
        let conn = state.db.lock().unwrap();
        let json = serde_json::to_string(&run).unwrap_or_default();
        db::set_setting(&conn, RECALL_SETTING, &json)?;
        fingerprint::save_recall(&conn, &run)?;
    }
    send_recall(&on_event, RecallEvent::Finished { run: run.clone() })?;
    Ok(run)
}

#[tauri::command]
fn cancel_recall_map(state: State<'_, AppState>) {
    if let Some(flag) = state.running.lock().unwrap().get(RECALL_KEY) {
        flag.store(true, Ordering::SeqCst);
    }
}

#[tauri::command]
async fn run_prove(
    state: State<'_, AppState>,
    models: Vec<String>,
    repeats: u32,
    suite: String,
    resume: bool,
    on_event: Channel<prove::ProveEvent>,
) -> AppResult<prove::ProveReport> {
    {
        let mut running = state.running.lock().unwrap();
        if running.contains_key(PROVE_KEY) {
            return Err(AppError::Other(
                "a before-and-after run is already going".into(),
            ));
        }
        running.insert(PROVE_KEY.to_string(), Arc::new(AtomicBool::new(false)));
    }
    let cancel = state
        .running
        .lock()
        .unwrap()
        .get(PROVE_KEY)
        .cloned()
        .ok_or_else(|| AppError::Other("the run was cancelled before it started".into()))?;
    let suite = prove::Suite::parse(&suite)
        .ok_or_else(|| AppError::Other("suite must be quick or full".into()))?;
    let spec = prove::ProveSpec {
        models,
        repeats,
        suite,
        out: state.data_dir.join("prove"),
        resume,
        skip_bench: false,
    };
    let result = place::asked(prove::run(&state, spec, cancel, |event| {
        let _ = on_event.send(event);
    }))
    .await;
    state.running.lock().unwrap().remove(PROVE_KEY);
    result
}

#[tauri::command]
fn cancel_prove(state: State<'_, AppState>) {
    if let Some(flag) = state.running.lock().unwrap().get(PROVE_KEY) {
        flag.store(true, Ordering::SeqCst);
    }
}

/// A chat or another run is using the models.
pub(crate) fn busy(app: &tauri::AppHandle) -> bool {
    app.try_state::<AppState>()
        .is_some_and(|s| !s.running.lock().unwrap().is_empty())
}

/// How the models here did on the job kits.
#[tauri::command(async)]
fn model_tests(state: State<'_, AppState>) -> AppResult<kittest::Results> {
    kittest::results(&state.data_dir)
}

#[tauri::command]
fn model_test_state() -> kittest::TestState {
    kittest::state()
}

/// Tests one model on one kit. How it goes comes as `model-test`.
#[tauri::command]
fn start_model_test(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    model: String,
    kit: String,
    repeats: u32,
) -> AppResult<()> {
    kittest::start(app, state.data_dir.clone(), model, kit, repeats)
}

/// What the test found so far is kept, and the next one carries on from it.
#[tauri::command]
fn stop_model_test(app: tauri::AppHandle) {
    kittest::stop(&app);
}

#[tauri::command]
fn dismiss_model_test(app: tauri::AppHandle) {
    kittest::dismiss(&app);
}

#[tauri::command]
fn latest_prove(state: State<'_, AppState>) -> AppResult<Option<prove::ProveReport>> {
    let path = state.data_dir.join("prove");
    if !path.join("evidence.json").is_file() {
        return Ok(None);
    }
    Ok(Some(prove::load_report(&path)?))
}

#[tauri::command]
fn save_prove_card(state: State<'_, AppState>) -> AppResult<cards::ExperimentCard> {
    let report = prove::load_report(&state.data_dir.join("prove"))?;
    let card = prove::card_from_report(&report);
    cards::insert_card(&state.db.lock().unwrap(), &card)?;
    Ok(card)
}

#[tauri::command]
fn latest_recall_map(state: State<'_, AppState>) -> AppResult<Option<tokens::RecallRun>> {
    let conn = state.db.lock().unwrap();
    let Some(raw) = db::get_setting(&conn, RECALL_SETTING)? else {
        return Ok(None);
    };
    Ok(serde_json::from_str(&raw).ok())
}

#[tauri::command]
fn model_fingerprint(
    state: State<'_, AppState>,
    model: String,
) -> AppResult<fingerprint::Fingerprint> {
    fingerprint::for_model(&state.db.lock().unwrap(), &model)
}

#[tauri::command]
fn fingerprint_plan(
    state: State<'_, AppState>,
    model: String,
) -> AppResult<fingerprint::FingerprintPlan> {
    fingerprint::plan_for_model(&state.db.lock().unwrap(), &model)
}

#[tauri::command]
async fn lineage_graph(
    state: State<'_, AppState>,
    focus: Option<String>,
) -> AppResult<lineage::LineageGraph> {
    assemble_lineage(&state, focus.as_deref()).await
}

async fn assemble_lineage(
    state: &AppState,
    focus: Option<&str>,
) -> AppResult<lineage::LineageGraph> {
    let (cached_edges, hub_bodies) = {
        let conn = state.db.lock().unwrap();
        (
            lineage::load_edges(&conn)?,
            lineage::cached_hub_bodies(&conn)?,
        )
    };
    let (installed, mut fresh_links) = local_lineage(state).await;
    let mut extras = Vec::new();
    for (_repo, body) in &hub_bodies {
        if let Ok(parsed) = lineage::parse_hub_json(body) {
            fresh_links.extend(parsed.links);
            extras.push(parsed.node);
        }
    }
    let offline = refresh_focus_card(state, focus, &mut fresh_links, &mut extras).await;
    {
        let conn = state.db.lock().unwrap();
        lineage::upsert_edges(&conn, &fresh_links)?;
    }
    let mut links = cached_edges;
    links.extend(fresh_links);
    Ok(lineage::build_graph(
        focus, &installed, &extras, links, offline,
    ))
}

async fn local_lineage(state: &AppState) -> (Vec<lineage::LocalModel>, Vec<lineage::LineageLink>) {
    let Some(url) = ollama_base(state) else {
        return (Vec::new(), Vec::new());
    };
    let client = ollama::Ollama::new(&url);
    let Ok(models) = client.list_models().await else {
        return (Vec::new(), Vec::new());
    };
    let mut installed = Vec::new();
    let mut links = Vec::new();
    for model in models.into_iter().take(24) {
        let mut local = lineage::LocalModel {
            name: model.name.clone(),
            family: model.family.clone(),
            installed: true,
        };
        if let Ok(show) = client.show(&model.name).await {
            if local.family.is_none() {
                local.family = show.family.clone();
            }
            links.extend(lineage::links_from_show(&model.name, &show));
        }
        installed.push(local);
    }
    let inferred = lineage::infer_quant_siblings(&installed);
    let inferred: Vec<_> = inferred
        .into_iter()
        .filter(|link| {
            !links
                .iter()
                .any(|existing| existing.child_id == link.child_id && !existing.inferred)
        })
        .collect();
    links.extend(inferred);
    (installed, links)
}

fn ollama_base(state: &AppState) -> Option<String> {
    let configs = backend::load(&state.db.lock().unwrap()).ok()?;
    configs
        .into_iter()
        .find(|cfg| cfg.enabled && cfg.kind == backend::Kind::Ollama)
        .map(|cfg| cfg.base_url)
}

async fn refresh_focus_card(
    state: &AppState,
    focus: Option<&str>,
    links: &mut Vec<lineage::LineageLink>,
    extras: &mut Vec<lineage::LineageNode>,
) -> bool {
    let Some(repo) = focus.and_then(|id| id.strip_prefix("hf:")) else {
        return false;
    };
    let Ok(hub) = huggingface::Hub::new() else {
        return true;
    };
    match hub.model(repo).await {
        Ok(body) => {
            if let Ok(parsed) = lineage::parse_hub_json(&body) {
                let id = parsed.node.id.clone();
                extras.retain(|node| node.id != id);
                links.retain(|link| link.child_id != id);
                links.extend(parsed.links);
                extras.push(parsed.node);
            }
            let conn = state.db.lock().unwrap();
            let _ = catalog::cache_put(&conn, &format!("model:{repo}"), &body);
            false
        }
        Err(_) => true,
    }
}

pub(crate) fn title_from(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().take(8).collect();
    let mut t = words.join(" ");
    if t.chars().count() > 60 {
        t = t.chars().take(60).collect::<String>() + "…";
    }
    if t.is_empty() { "New chat".into() } else { t }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
fn probe_pack(state: &AppState, probe_id: &str) -> (String, String) {
    probe_origins(state)
        .ok()
        .and_then(|loaded| {
            loaded
                .into_iter()
                .find(|item| item.probe.id == probe_id)
                .map(|item| (item.pack_name, item.pack_version))
        })
        .unwrap_or_else(|| (probes::BUILTIN_PACK.into(), probes::BUILTIN_VERSION.into()))
}

fn packs_root(state: &AppState) -> PathBuf {
    state.data_dir.join("packs")
}

#[tauri::command]
fn list_packs(state: State<'_, AppState>) -> AppResult<Vec<packs::PackInfo>> {
    packs::list_infos(&state.db.lock().unwrap(), &packs_root(&state))
}

#[tauri::command]
fn preview_pack(path: String) -> AppResult<packs::PackInfo> {
    packs::preview_folder(Path::new(&path)).map_err(AppError::Other)
}

#[tauri::command]
fn import_pack_folder(state: State<'_, AppState>, path: String) -> AppResult<packs::PackInfo> {
    let root = packs_root(&state);
    let conn = state.db.lock().unwrap();
    packs::import_folder(Path::new(&path), &root, &conn)
}

#[tauri::command]
fn import_pack_git(state: State<'_, AppState>, url: String) -> AppResult<packs::PackInfo> {
    let root = packs_root(&state);
    let conn = state.db.lock().unwrap();
    packs::import_git(&url, &root, &conn)
}

#[tauri::command]
fn set_pack_enabled(state: State<'_, AppState>, id: String, enabled: bool) -> AppResult<()> {
    let root = packs_root(&state);
    let conn = state.db.lock().unwrap();
    packs::set_enabled(&conn, &root, &id, enabled)
}

#[tauri::command]
fn update_pack(state: State<'_, AppState>, id: String) -> AppResult<packs::PackInfo> {
    let root = packs_root(&state);
    let conn = state.db.lock().unwrap();
    packs::update_pack(&conn, &root, &id)
}

#[tauri::command]
fn remove_pack(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let root = packs_root(&state);
    let conn = state.db.lock().unwrap();
    packs::remove_pack(&conn, &root, &id)
}

#[tauri::command]
fn list_cards(state: State<'_, AppState>) -> AppResult<Vec<cards::CardSummary>> {
    cards::list_cards(&state.db.lock().unwrap())
}

#[tauri::command]
fn get_card(state: State<'_, AppState>, id: String) -> AppResult<cards::ExperimentCard> {
    cards::get_card(&state.db.lock().unwrap(), &id)
}

#[tauri::command]
fn save_probe_card(
    state: State<'_, AppState>,
    session_id: String,
) -> AppResult<cards::ExperimentCard> {
    let conn = state.db.lock().unwrap();
    let session = probes::get_session(&conn, &session_id)?;
    let card = cards::from_probe_session(&session);
    cards::insert_card(&conn, &card)?;
    Ok(card)
}

#[tauri::command]
fn save_bakeoff_card(
    state: State<'_, AppState>,
    bakeoff_id: String,
) -> AppResult<cards::ExperimentCard> {
    let conn = state.db.lock().unwrap();
    let detail = bakeoff::load(&conn, &bakeoff_id)?;
    let card = cards::from_bakeoff(&detail);
    cards::insert_card(&conn, &card)?;
    Ok(card)
}

#[tauri::command]
fn save_lab_card(
    state: State<'_, AppState>,
    experiment_id: String,
) -> AppResult<cards::ExperimentCard> {
    let conn = state.db.lock().unwrap();
    let experiment = lab::get_experiment(&conn, &experiment_id)?;
    let card = cards::from_experiment(&experiment);
    cards::insert_card(&conn, &card)?;
    Ok(card)
}

#[tauri::command]
fn import_card(state: State<'_, AppState>, json: String) -> AppResult<cards::ExperimentCard> {
    let mut card = cards::parse_card(&json).map_err(AppError::Other)?;
    card.id = uuid::Uuid::new_v4().to_string();
    let conn = state.db.lock().unwrap();
    cards::insert_card(&conn, &card)?;
    Ok(card)
}

#[tauri::command]
fn export_card(state: State<'_, AppState>, id: String) -> AppResult<String> {
    let card = cards::get_card(&state.db.lock().unwrap(), &id)?;
    cards::export_json(&card).map_err(AppError::Other)
}

#[tauri::command]
fn delete_card(state: State<'_, AppState>, id: String) -> AppResult<()> {
    cards::delete_card(&state.db.lock().unwrap(), &id)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RerunReport {
    card: cards::ExperimentCard,
    fresh: Vec<cards::ScorePoint>,
    comparison: cards::Comparison,
}

#[tauri::command]
async fn rerun_card(state: State<'_, AppState>, id: String) -> AppResult<Option<RerunReport>> {
    place::asked(rerun_card_with(
        &state,
        &id,
        &Channel::new(|_| Ok(())),
        &Channel::new(|_| Ok(())),
        Arc::new(AtomicBool::new(false)),
    ))
    .await
}

/// Re-runs a card's recipe and compares the fresh scores with the saved ones.
/// The headless runner passes channels that print each event. `None` when it was
/// stopped.
pub(crate) async fn rerun_card_with(
    state: &AppState,
    id: &str,
    probe_events: &Channel<probes::ProbeEvent>,
    lab_events: &Channel<lab::LabEvent>,
    cancel: Arc<AtomicBool>,
) -> AppResult<Option<RerunReport>> {
    let card = cards::get_card(&state.db.lock().unwrap(), id)?;
    let fresh = match &card.rerun {
        cards::RerunRecipe::Probes { probe_ids, models } => {
            let Some(session) = execute_probes(
                state,
                probe_ids.clone(),
                models.clone(),
                probe_events,
                cancel,
            )
            .await?
            else {
                return Ok(None);
            };
            session
                .results
                .iter()
                .map(|result| cards::ScorePoint {
                    probe_id: result.probe_id.clone(),
                    label: result.title.clone(),
                    model: result.model.clone(),
                    score: result.score,
                    passed: result.passed,
                })
                .collect()
        }
        cards::RerunRecipe::Lab {
            model,
            probe_ids,
            variant_a,
            variant_b,
            repetitions,
        } => {
            let variant_a = serde_json::from_value(variant_a.clone())
                .map_err(|err| AppError::Other(format!("could not read variant A: {err}")))?;
            let variant_b = serde_json::from_value(variant_b.clone())
                .map_err(|err| AppError::Other(format!("could not read variant B: {err}")))?;
            let spec = lab::LabSpec {
                id: None,
                model: model.clone(),
                variant_a,
                variant_b,
                allow_confounded: true,
                repetitions: *repetitions,
                probe_ids: probe_ids.clone(),
                title: Some(format!("Re-run · {}", card.title)),
            };
            let Some(experiment) = execute_lab(state, spec, lab_events, cancel).await? else {
                return Ok(None);
            };
            cards::from_experiment(&experiment).points
        }
        cards::RerunRecipe::Bakeoff { .. } => {
            return Err(AppError::Other(
                "Re-run a bake-off from the Bake-off tab. This card keeps the prompt, the models, and the settings.".into(),
            ));
        }
        cards::RerunRecipe::Prove { .. } => {
            return Err(AppError::Other(
                "Re-run a before-and-after comparison from Lab › Before and after. This card keeps the models, the suite, and the repeats.".into(),
            ));
        }
    };
    let comparison = cards::compare_points(&card.points, &fresh);
    Ok(Some(RerunReport {
        card,
        fresh,
        comparison,
    }))
}

#[tauri::command]
fn leaderboard(state: State<'_, AppState>) -> AppResult<Vec<board::BoardRow>> {
    let conn = state.db.lock().unwrap();
    let prefs = db::runtime_prefs(&conn)?;
    let budget = ollama::effective_budget_bytes(&prefs.vram_budget);
    let samples = board::load_samples(&conn)?;
    let power = cost::context_from_conn(&conn);
    let rows = board::aggregate(&samples, budget, &power);
    Ok(board::filter_rows(&rows, false, None))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct GuessIn {
    probe_id: String,
    model: String,
}

#[tauri::command]
fn record_predictions(
    state: State<'_, AppState>,
    session_id: String,
    guesses: Vec<GuessIn>,
) -> AppResult<predict::Intuition> {
    let conn = state.db.lock().unwrap();
    let session = probes::get_session(&conn, &session_id)?;
    let results: Vec<(&str, &str, bool)> = session
        .results
        .iter()
        .map(|result| {
            (
                result.probe_id.as_str(),
                result.model.as_str(),
                result.passed,
            )
        })
        .collect();
    let typed: Vec<predict::Guess> = guesses
        .iter()
        .map(|guess| predict::Guess {
            probe_id: guess.probe_id.clone(),
            model: guess.model.clone(),
        })
        .collect();
    let graded = predict::grade(&typed, &results);
    predict::record(&conn, Some(&session_id), "probe", &graded)
}

#[tauri::command]
fn intuition(state: State<'_, AppState>) -> AppResult<predict::Intuition> {
    predict::running(&state.db.lock().unwrap(), "probe")
}

#[tauri::command]
fn record_token_guess(
    state: State<'_, AppState>,
    guess: String,
    choices: Vec<String>,
) -> AppResult<predict::TokenGuessReport> {
    let borrowed: Vec<&str> = choices.iter().map(String::as_str).collect();
    predict::record_token(&state.db.lock().unwrap(), &guess, &borrowed)
}

#[tauri::command]
fn session_guesses(
    state: State<'_, AppState>,
    session_id: String,
) -> AppResult<Vec<predict::GradedGuess>> {
    predict::for_session(&state.db.lock().unwrap(), &session_id)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Transcript {
    file_name: String,
    markdown: String,
}

/// A chat as Markdown: messages, models, and tool calls with their results.
pub(crate) fn build_transcript(
    state: &AppState,
    conversation_id: &str,
    options: &transcript::TranscriptOptions,
) -> AppResult<Transcript> {
    let conn = state.db.lock().unwrap();
    let conv = db::list_conversations(&conn)?
        .into_iter()
        .find(|c| c.id == conversation_id)
        .ok_or_else(|| AppError::Other("that chat no longer exists".into()))?;
    let messages = db::list_messages(&conn, conversation_id)?;
    let profile = profiles::for_conversation(&conn, conversation_id)?.map(|p| p.name);
    let exported = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    Ok(Transcript {
        file_name: transcript::file_name(&conv.title),
        markdown: transcript::render(&conv, &messages, profile.as_deref(), &exported, options),
    })
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct GitPractices {
    settings: gitops::Settings,
    /// The GitHub CLI was found, so open_pull_request can be offered.
    gh: bool,
}

#[tauri::command]
fn get_git_practices(state: State<'_, AppState>) -> AppResult<GitPractices> {
    Ok(GitPractices {
        settings: gitops::load(&state.db.lock().unwrap())?,
        gh: gitops::gh_path().is_some(),
    })
}

#[tauri::command]
fn save_git_practices(
    state: State<'_, AppState>,
    settings: gitops::Settings,
) -> AppResult<gitops::Settings> {
    gitops::save(&state.db.lock().unwrap(), &settings)
}

/// Settings › Agent & Tools › Computer use.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ComputerUseView {
    settings: computer::Settings,
    /// Computer use works on this platform (macOS).
    supported: bool,
    /// macOS has given Outrein Accessibility access.
    trusted: bool,
    /// macOS has given Outrein Screen Recording access.
    screen_trusted: bool,
    /// Open apps to pick from, without the ones that can never be used.
    apps: Vec<computer::AppInfo>,
}

#[tauri::command]
fn get_computer_use(state: State<'_, AppState>) -> AppResult<ComputerUseView> {
    let desktop = computer::system();
    let mut apps: Vec<computer::AppInfo> = desktop
        .apps()
        .into_iter()
        .filter(|a| computer::never_allowed(&a.bundle_id).is_none())
        .filter(|a| a.pid != std::process::id() as i32)
        .collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    Ok(ComputerUseView {
        settings: computer::load(&state.db.lock().unwrap())?,
        supported: desktop.supported(),
        trusted: desktop.trusted(),
        screen_trusted: desktop.screen_trusted(),
        apps,
    })
}

#[tauri::command]
fn save_computer_use(
    state: State<'_, AppState>,
    settings: computer::Settings,
) -> AppResult<computer::Settings> {
    computer::save(&state.db.lock().unwrap(), &settings)
}

/// Runs something that waits on Calendar or Reminders off the async threads.
async fn connect_view(state: &AppState) -> AppResult<connect::View> {
    connect::web::check_choices(state).await;
    let (settings, web) = {
        let conn = state.db.lock().unwrap();
        (
            connect::load(&conn)?,
            connect::web::view(&conn, &state.mcp)?,
        )
    };
    tokio::task::spawn_blocking(move || connect::view(connect::system(), &settings, web))
        .await
        .map_err(|e| AppError::Other(e.to_string()))
}

/// The Connect apps page.
#[tauri::command]
async fn get_connected_apps(state: State<'_, AppState>) -> AppResult<connect::View> {
    connect_view(&state).await
}

/// Asks macOS for an app the first time, then turns it on if it said yes.
#[tauri::command]
async fn connect_app(state: State<'_, AppState>, app: connect::App) -> AppResult<connect::View> {
    let access = tokio::task::spawn_blocking(move || connect::system().request(app))
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
        .map_err(AppError::Other)?;
    if access == connect::Access::Granted {
        connect::set(&state.db.lock().unwrap(), app, true)?;
    }
    connect_view(&state).await
}

#[tauri::command]
async fn disconnect_app(state: State<'_, AppState>, app: connect::App) -> AppResult<connect::View> {
    connect::set(&state.db.lock().unwrap(), app, false)?;
    connect_view(&state).await
}

/// Signs in to a web app with the person's browser and connects it. Returns
/// the page as it was when they stop.
#[tauri::command]
async fn connect_web_app(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> AppResult<connect::View> {
    use tauri_plugin_opener::OpenerExt;
    let open = |url: &str| {
        app.opener()
            .open_url(url, None::<&str>)
            .map_err(|e| AppError::Other(e.to_string()))
    };
    let show = |code| {
        let _ = app.emit("web-sign-in-code", code);
    };
    connect::web::connect(&state, connect::web::by_id(&id)?, open, show).await?;
    connect_view(&state).await
}

/// Stops waiting for the browser.
#[tauri::command]
fn cancel_web_sign_in() {
    loopback::cancel();
}

/// Connects again to a web app that couldn't be reached.
#[tauri::command]
async fn retry_web_app(state: State<'_, AppState>, id: String) -> AppResult<connect::View> {
    connect::web::retry(&state, connect::web::by_id(&id)?).await;
    connect_view(&state).await
}

#[tauri::command]
async fn disconnect_web_app(state: State<'_, AppState>, id: String) -> AppResult<connect::View> {
    connect::web::disconnect(&state, connect::web::by_id(&id)?).await?;
    connect_view(&state).await
}

/// Opens the app's list in Privacy & Security.
#[tauri::command]
fn open_app_privacy(app: connect::App) {
    connect::open_privacy(app);
}

/// Shows macOS's Accessibility prompt and opens the Privacy pane.
#[tauri::command]
fn request_accessibility() {
    computer::request_access();
}

/// Asks macOS to list Outrein under Screen Recording and opens that pane.
#[tauri::command]
fn request_screen_recording() {
    computer::request_screen_access();
}

#[tauri::command]
async fn git_info(workspace: String) -> git::GitInfo {
    tauri::async_runtime::spawn_blocking(move || git::info(std::path::Path::new(&workspace)))
        .await
        .unwrap_or_default()
}

/// Moves a chat into a new git worktree on its own branch. The worktree
/// lives next to the app's data, and the chat's workspace becomes it.
#[tauri::command]
fn create_worktree(
    state: State<'_, AppState>,
    workspace: String,
    name: String,
    conversation_id: Option<String>,
) -> AppResult<git::Worktree> {
    let wt = git::add_worktree(
        std::path::Path::new(&workspace),
        &state.data_dir.join("worktrees"),
        &name,
    )
    .map_err(AppError::Other)?;
    if let Some(id) = conversation_id {
        db::set_workspace(&state.db.lock().unwrap(), &id, Some(&wt.path))?;
    }
    Ok(wt)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct GoalSuggestions {
    is_repo: bool,
    branch: Option<String>,
    /// The folder the checks and setup come from, and run in.
    folder: String,
    /// The repository the goal's branch belongs to, when that is not `folder`.
    repo_root: Option<String>,
    checks: Vec<String>,
    setup: Option<String>,
    /// Packages are already installed in the folder, so a goal that works in
    /// place needs no setup.
    installed: bool,
}

/// Check and setup commands that fit a folder, for the Goal dialog.
#[tauri::command]
fn goal_suggestions(workspace: String) -> GoalSuggestions {
    let dir = std::path::Path::new(&workspace);
    let info = git::info(dir);
    let root = info.root.as_deref().map(std::path::PathBuf::from);
    // The chat's own folder decides, not the repository it may sit in.
    let project = goal::project_dir(dir, root.as_deref());
    let same = |a: &std::path::Path, b: &std::path::Path| {
        a == b
            || (a.canonicalize().ok().is_some() && a.canonicalize().ok() == b.canonicalize().ok())
    };
    GoalSuggestions {
        is_repo: info.is_repo,
        branch: info.branch,
        folder: project.display().to_string(),
        repo_root: root
            .filter(|r| !same(r, dir))
            .map(|r| r.display().to_string()),
        checks: goal::suggest_checks(&project),
        setup: goal::suggest_setup(&project),
        installed: project.join("node_modules").is_dir(),
    }
}

/// The folders a goal in this chat could work on, with one recommended.
#[tauri::command]
fn goal_folders(
    state: State<'_, AppState>,
    conversation_id: Option<String>,
    workspace: Option<String>,
    objective: String,
) -> AppResult<goalfolder::FolderChoices> {
    goalfolder::choices(
        &state.db.lock().unwrap(),
        conversation_id.as_deref(),
        workspace.as_deref(),
        &objective,
    )
}

/// Points a project at another folder, keeping the rest of it.
#[tauri::command]
fn set_project_folder(
    state: State<'_, AppState>,
    project_id: String,
    folder: String,
) -> AppResult<projects::Project> {
    let conn = state.db.lock().unwrap();
    projects::set_folder(&conn, &project_id, &folder)
}

#[tauri::command]
fn create_goal(
    state: State<'_, AppState>,
    conversation_id: String,
    spec: goal::GoalSpec,
) -> AppResult<goal::Goal> {
    goal::create(&state, &conversation_id, spec)
}

/// Runs a goal's turns until its check passes or something stops it,
/// streaming chat events and `goal` updates over `on_event`.
#[tauri::command]
async fn run_goal(
    state: State<'_, AppState>,
    goal_id: String,
    model: String,
    more_turns: Option<u32>,
    on_event: Channel<serde_json::Value>,
) -> AppResult<goal::Goal> {
    let emit: goal::Emit = std::sync::Arc::new(move |value| {
        let _ = on_event.send(value);
    });
    goal::run(
        &state,
        &goal_id,
        goal::RunOptions {
            model,
            plan_by_person: true,
            more_turns,
        },
        emit,
    )
    .await
}

/// Stops the goal running in a chat after its current step.
#[tauri::command]
fn stop_goal(state: State<'_, AppState>, conversation_id: String) -> bool {
    let stopping = goal::request_stop(&conversation_id)
        || activity::stop_terminal_goal(&state.data_dir, &conversation_id);
    if let Some(flag) = state.running.lock().unwrap().get(&conversation_id) {
        flag.store(true, Ordering::SeqCst);
    }
    stopping
}

#[tauri::command]
async fn goal_for_conversation(
    app: tauri::AppHandle,
    conversation_id: String,
) -> AppResult<Option<goal::Goal>> {
    on_worker(app, move |state| {
        goal::current_for_conversation(&state.db.lock().unwrap(), &state.data_dir, &conversation_id)
    })
    .await
}

#[tauri::command]
fn goal_diff(state: State<'_, AppState>, goal_id: String) -> AppResult<goal::GoalDiff> {
    let g = goal::get(&state.db.lock().unwrap(), &goal_id)?;
    goal::diff(&g)
}

#[tauri::command]
fn merge_goal(state: State<'_, AppState>, goal_id: String) -> AppResult<goal::Goal> {
    goal::merge(&state, &goal_id)
}

#[tauri::command]
fn discard_goal(state: State<'_, AppState>, goal_id: String) -> AppResult<goal::Goal> {
    goal::discard(&state, &goal_id)
}

/// Removes a worktree the app made. Its branch and commits stay.
#[tauri::command]
fn remove_worktree(workspace: String) -> AppResult<()> {
    git::remove_worktree(std::path::Path::new(&workspace)).map_err(AppError::Other)
}

#[tauri::command]
fn export_transcript(
    state: State<'_, AppState>,
    conversation_id: String,
    options: Option<transcript::TranscriptOptions>,
) -> AppResult<Transcript> {
    build_transcript(&state, &conversation_id, &options.unwrap_or_default())
}

#[tauri::command]
fn write_export(path: String, data: Vec<u8>) -> AppResult<()> {
    let path = PathBuf::from(path.trim());
    if path.as_os_str().is_empty() || path.is_dir() {
        return Err(AppError::Other("choose a file to save".into()));
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|err| AppError::Other(err.to_string()))?;
    }
    std::fs::write(&path, data).map_err(|err| AppError::Other(err.to_string()))?;
    Ok(())
}

pub fn run() {
    activity::mark_children();
    tauri::Builder::default()
        // Bringing the window forward counts as looking, so Pip drops its marks.
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Focused(true)) {
                menubar::seen();
            }
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(links::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            // Ratchet measures with the bench bundled here when the
            // project has none of its own.
            if let Ok(res) = app.path().resource_dir() {
                fitness::set_resource_dir(res);
            }
            let db_path = dir.join(rename::DB_FILE);
            let data_dir = dir.clone();
            let state = AppState::open(dir)?;
            activity::window_opens(&state.data_dir);
            listen::notes::after_quitting(&state.db.lock().unwrap())?;
            {
                let handle = app.handle().clone();
                let mut teller = roost::alerts::Teller::new(chrono::Utc::now().timestamp_millis());
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    let Some(state) = handle.try_state::<AppState>() else {
                        continue;
                    };
                    let now = activity::now(&state);
                    let finished = activity_log::sync(&state.db.lock().unwrap(), &now.jobs).unwrap_or_default();
                    if !finished.is_empty() {
                        let _ = handle.emit("activity-finished", &finished);
                    }
                    let due = tell_waits(&state, &now.jobs, &mut teller).unwrap_or_default();
                    if !due.is_empty() {
                        let _ = handle.emit("roost-waiting", &due);
                    }
                });
            }
            std::thread::spawn(prosody::warm);
            let lab = db::ui_lab(&state.db.lock().unwrap()).unwrap_or(false);
            let quick = quickask::load(&state.db.lock().unwrap()).unwrap_or_default();
            app.manage(state);
            tauri::async_runtime::spawn(listen::scribe::work(app.handle().clone()));
            for tool in roost::tools::ALL {
                tauri::async_runtime::spawn(watch_tool(app.handle().clone(), tool));
            }
            tauri::async_runtime::spawn(watch_github(app.handle().clone()));
            tauri::async_runtime::spawn(watch_started(app.handle().clone()));
            tauri::async_runtime::spawn(watch_issues(app.handle().clone()));
            app.manage(OpenedRecipeFiles(Mutex::new(Vec::new())));
            app.manage(updater::PendingUpdate::default());
            updater::start_background(app.handle().clone());
            telemetry::start_background(app.handle().clone());
            computer::init(app.handle().clone());
            {
                // A saved cycle refreshes the menu bar and any open page.
                let handle = app.handle().clone();
                ratchet::on_change(move || {
                    let handle = handle.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ =
                            handle.emit("ratchet-changed", serde_json::json!({ "project": "" }));
                        quickask::rebuild_tray(&handle);
                    });
                });
            }
            menu::install(app.handle(), lab)?;
            *QUICK_SHORTCUT_ERROR.lock().unwrap() = quickask::register(app.handle(), &quick);
            if let Err(e) = quickask::refresh_tray(app.handle(), &quick, &[]) {
                eprintln!("menu bar icon: {e}");
            }
            menubar::start(app.handle().clone());
            tauri::async_runtime::spawn(phone::start(phone::commands::host(app.handle().clone())));
            std::thread::spawn(move || {
                backup::switch::tidy(&data_dir);
                if let Ok(conn) = db::open(&db_path) {
                    let _ = scratch::prune(&conn, &data_dir, std::time::SystemTime::now());
                    let _ = cost::refresh_power(&conn);
                }
            });
            // Start enabled MCP servers in the background so the window opens right away.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                // On their own, so a slow server doesn't hold them up.
                let apps = handle.clone();
                tauri::async_runtime::spawn(async move {
                    connect::web::start_all(&apps.state::<AppState>()).await;
                });
                let servers = db::list_mcp_servers(&state.db.lock().unwrap()).unwrap_or_default();
                for s in servers.into_iter().filter(|s| s.enabled) {
                    let _ = state.mcp.start(&s).await;
                }
                for s in plugins::active_servers(&state.data_dir, None) {
                    let _ = state.mcp.start(&s).await;
                }
            });
            // Look for plugin updates once a day (checked hourly, nothing installs).
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut tick = tokio::time::interval(std::time::Duration::from_secs(3600));
                loop {
                    tick.tick().await;
                    let state = handle.state::<AppState>();
                    plugins::check_all(&state.http, &state.data_dir, false).await;
                }
            });
            // Assistants with a schedule, checked once a minute too.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
                // A run can outlast a minute. The ones missed meanwhile don't pile up.
                tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                let tell = tell_run(&handle);
                loop {
                    tick.tick().await;
                    Box::pin(jobs::tick(&handle.state::<AppState>(), &tell)).await;
                }
            });
            // Sleep on a schedule or after idle time: checked once a minute.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
                loop {
                    tick.tick().await;
                    let (why, night) = {
                        let state = handle.state::<AppState>();
                        let conn = state.db.lock().unwrap();
                        // Sleep and self-improvement take turns with the model.
                        if ratchet::run_active(&state.data_dir) {
                            if ratchet::yield_to_person(&conn, &state.data_dir).unwrap_or(false) {
                                eprintln!("ratchet: you started chatting, so tonight's run stops after this step");
                            }
                            (None, None)
                        } else {
                            match sleepwhen::check(&conn).unwrap_or(None) {
                                Some(why) => (Some(why), None),
                                None => {
                                    let p = ratchet::check_nights(&conn, &state.data_dir)
                                        .unwrap_or(None);
                                    if let Some(p) = &p {
                                        let _ = ratchet::mark_night(&conn, p);
                                    }
                                    (None, p)
                                }
                            }
                        }
                    };
                    if let Some(project) = night {
                        spawn_ratchet(
                            &handle,
                            project,
                            ratchet::RunOptions {
                                max_cycles: 50,
                                ..Default::default()
                            },
                            true,
                        );
                    }
                    if let Some(why) = why {
                        spawn_night(
                            &handle,
                            night::StartOptions {
                                trigger: Some(why.into()),
                                ..Default::default()
                            },
                        );
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            listen_status,
            listen_sources,
            listen_models,
            listen_get_models,
            listen_stop_models,
            listen_name_speaker,
            listen_start,
            listen_stop,
            listen_allow,
            speak_start,
            speak_stop,
            speak_voices,
            speak_prepare,
            speak_warm,
            speak_natural,
            speak_natural_get,
            speak_natural_stop,
            speak_natural_retry,
            speak_natural_remove,
            wake_model,
            talk_voice_status,
            talk_voice_get,
            talk_voice_open,
            talk_voice_close,
            talk_voice_route,
            talk_voice_reply,
            dictate_start,
            dictate_barge_ready,
            dictate_pip_talking,
            dictate_cut_in_sensitivity,
            dictate_done,
            dictate_cancel,
            talk_keep_spoken,
            talk_timing,
            talk_timing_route,
            dictate_problem,
            dictate_get_model,
            get_meeting,
            list_meetings,
            search_meetings,
            get_meeting_notes,
            write_meeting_notes,
            save_meeting_notes,
            list_follow_ups,
            tick_follow_up,
            list_models,
            get_runtime_settings,
            set_runtime_settings,
            set_cost_settings,
            refresh_power_reading,
            list_lessons,
            save_lesson_progress,
            list_recipes,
            validate_recipe,
            duplicate_recipe,
            delete_user_recipe,
            hide_recipe,
            unhide_recipe,
            list_hidden_recipes,
            recipe_run_created_files,
            rename_user_recipe,
            user_recipe_folder,
            export_recipe,
            preview_recipe_file,
            import_recipe_file,
            stash_recipe_file,
            get_recipe_gallery_hidden,
            set_recipe_gallery_hidden,
            fetch_recipe_gallery,
            download_recipe_gallery_entry,
            take_opened_recipe_files,
            blank_recipe_document,
            load_recipe_document,
            validate_recipe_document,
            save_recipe_document,
            list_recipe_builder_tools,
            draft_recipe_from_description,
            complete_recipe_stage,
            start_recipe_run,
            list_recipe_runs,
            get_recipe_run,
            recipe_run_for_chat,
            pause_recipe_run,
            resume_recipe_run,
            rename_recipe_run,
            delete_recipe_run,
            approve_recipe_stage,
            approve_recipe_edit,
            approve_all_recipe_edits,
            reject_recipe_edit,
            restore_recipe_revision,
            export_recipe_poem,
            analyze_meter_lines,
            set_shell_sandbox,
            get_ui_lab,
            set_ui_lab,
            branch_turn,
            switch_version,
            turn_versions,
            branch_chat,
            list_embedding_models,
            index_status,
            index_workspace,
            set_active_workspace,
            list_backends,
            save_backends,
            test_backend,
            get_tool_mode,
            set_tool_mode,
            model_vision,
            set_vision_mode,
            get_model_prefs,
            set_model_pref,
            list_profiles,
            save_profile,
            delete_profile,
            assistant_plan,
            save_assistant_job,
            delete_assistant_job,
            run_assistant_job,
            stop_assistant_run,
            undo_assistant_run,
            mail_move,
            undo_mail_move,
            assistant_library,
            add_assistant_file,
            set_assistant_file,
            remove_assistant_file,
            read_assistant_file,
            show_assistant_files,
            set_conversation_profile,
            list_conversations,
            preview_import,
            run_import,
            data_state,
            backup_save,
            backup_check,
            backup_cancel,
            backup_restore,
            start_fresh,
            bring_back_data,
            forget_data,
            data_interface,
            data_interface_done,
            data_report,
            data_report_seen,
            create_conversation,
            create_comparison,
            rename_conversation,
            search_chats,
            read_attachment,
            search_mentions,
            read_mention,
            system_ram,
            engine_status,
            engine_add_model,
            model_removal,
            delete_model,
            downloaded_extras,
            delete_downloaded_extra,
            engine_restart,
            engine_download,
            engine_cancel_download,
            engine_partial_bytes,
            models_location_status,
            models_location_preview,
            models_location_apply,
            models_location_cancel,
            models_location_remove_old,
            models_location_keep_old,
            scan_local_models,
            adopt_local_model,
            set_model_folder,
            machine_facts,
            first_run_plan,
            detect_local_servers,
            first_run_failure,
            get_memory_settings,
            save_memory_settings,
            list_memories,
            add_memory,
            update_memory,
            delete_memory,
            clear_memories,
            pin_memory,
            scope_memory,
            context_record,
            context_chips,
            omit_from_chat,
            list_projects,
            create_project,
            update_project,
            delete_project,
            set_chat_project,
            new_project_chat,
            project_context,
            kickoff_project,
            short_project_name,
            ratchet_menu,
            ratchet_get,
            ratchet_detect,
            ratchet_measure,
            ratchet_measurement,
            ratchet_ideas,
            ratchet_begin,
            ratchet_answer,
            ratchet_draft,
            ratchet_update,
            ratchet_approve,
            ratchet_reset,
            ratchet_backlog,
            ratchet_backlog_collect,
            ratchet_item_add,
            ratchet_item_edit,
            ratchet_item_act,
            ratchet_item_delete,
            ratchet_status,
            ratchet_log,
            ratchet_overview,
            ratchet_logbook,
            ratchet_run,
            ratchet_stop,
            ratchet_apply,
            ratchet_discard,
            ratchet_digest,
            ratchet_night_plan,
            ratchet_set_nightly,
            list_threads,
            start_thread,
            resume_thread,
            desk_messages,
            desk_send,
            desk_decide,
            clear_desk,
            set_project_style,
            next_thread,
            finish_thread,
            merge_thread,
            discard_thread,
            dismiss_starter,
            get_brief,
            save_brief,
            project_usage,
            project_usage_breakdown,
            project_library,
            get_quick_ask,
            set_quick_ask,
            quick_ask,
            cancel_quick_ask,
            hide_quick_ask,
            pin_quick_ask,
            quick_ask_for,
            quick_ask_to_chat,
            set_running_chats,
            set_menu_context,
            set_chat_pinned,
            set_chat_archived,
            write_chat_title,
            get_auto_titles,
            low_power_mode,
            set_auto_titles,
            telemetry::get_usage_sharing,
            telemetry::set_usage_sharing,
            telemetry::forget_usage,
            updater::get_update_settings,
            updater::set_update_settings,
            updater::updater_busy,
            updater::check_for_update,
            updater::download_update,
            updater::install_update,
            cli_install::cli_status,
            cli_install::install_cli_tool,
            cli_install::uninstall_cli_tool,
            delete_conversation,
            scratch_info,
            promote_scratch,
            save_chat_file,
            open_chat_file,
            read_chat_file,
            read_chat_image,
            get_step_limit,
            set_step_limit,
            get_handoff_settings,
            set_handoff_settings,
            decline_handoff,
            hosted::hosted_status,
            hosted::hosted_connect,
            hosted::hosted_cancel,
            hosted::hosted_catalog,
            hosted::hosted_change,
            hosted::hosted_disconnect,
            get_scratch_settings,
            set_scratch_settings,
            set_workspace,
            list_folders,
            allow_folder,
            remove_folder,
            use_folder_for_chat,
            list_turn_edits,
            revert_turn,
            list_messages,
            send_message,
            auto_choices,
            get_auto_care,
            set_auto_care,
            cancel_generation,
            respond_tool_call,
            respond_plan,
            set_conversation_plan,
            set_conversation_review,
            pending_changeset,
            respond_changeset,
            revert_changeset,
            start_bakeoff,
            list_bakeoffs,
            get_bakeoff,
            stage_bakeoff_winner,
            list_tool_settings,
            set_tool_permission,
            list_command_rules,
            add_command_rule,
            remove_command_rule,
            get_hook_settings,
            save_hook,
            remove_hook,
            set_hooks_enabled,
            get_next_step_settings,
            save_next_step_settings,
            get_subagent_settings,
            save_subagents,
            set_subagents_enabled,
            get_skill_settings,
            set_skills_enabled,
            get_web_search,
            get_chronicle_news,
            set_chronicle_news,
            chronicle_news,
            get_image_gen,
            set_image_gen,
            check_image_gen,
            get_transform_enabled,
            set_transform_enabled,
            set_web_search,
            test_web_search,
            set_skill_enabled,
            create_skill,
            list_library_skills,
            set_skill_invocation,
            get_wiki,
            set_wiki_enabled,
            sleep_status,
            go_to_sleep,
            wake_up,
            sleep_nights,
            sleep_night,
            sleep_night_map,
            knowledge_browse,
            synthesis_ideas,
            review_synthesis,
            create_synthesis_task,
            knowledge_connections,
            knowledge_context,
            sleep_pending_count,
            sleep_decide,
            sleep_undo,
            sleep_file_held,
            delete_night,
            get_sleep_settings,
            save_sleep_settings,
            set_chat_dreams,
            phone::commands::phone_status,
            phone::commands::phone_turn,
            phone::commands::phone_invite,
            phone::commands::phone_uninvite,
            phone::commands::phone_confirm,
            phone::commands::phone_remove,
            phone::commands::phone_away,
            phone::commands::phone_awake,
            phone::commands::phone_answers,
            phone::commands::phone_let_answer,
            phone::commands::phone_let_start,
            phone::commands::phone_tailscale,
            phone::commands::phone_tailscale_show,
            activity_now,
            activity_stop,
            activity_feed,
            roost_feed,
            roost_board,
            roost_initiatives,
            roost_initiative_plan,
            roost_import_initiative,
            roost_preview_dependencies,
            roost_save_dependencies,
            roost_initiative_child,
            roost_card_ready,
            roost_projects,
            roost_hide_project,
            roost_choose_crew,
            roost_save_card,
            roost_start_plan,
            roost_hand,
            roost_hand_back,
            roost_hands,
            roost_set_hand,
            roost_start,
            roost_stop,
            roost_copies,
            roost_remove_copy,
            roost_finish_card,
            roost_delete_card,
            roost_tools,
            roost_set_tool,
            roost_set_alerts,
            roost_set_answers,
            roost_answer,
            roost_remember_and_answer,
            roost_remembered,
            roost_forget,
            roost_notes_folder,
            roost_go_to,
            activity_seen,
            activity_clear,
            activity_undo_clear,
            activity_allow_quit,
            sleep_activity,
            read_wiki_page,
            save_wiki_page,
            delete_wiki_page,
            add_wiki_sources,
            preview_skill_pack,
            read_skill_pack_file,
            install_skill_pack,
            discard_skill_pack,
            check_skill_pack_update,
            preview_skill_pack_update,
            remove_skill_pack,
            export_transcript,
            git_info,
            get_git_practices,
            save_git_practices,
            get_computer_use,
            save_computer_use,
            get_connected_apps,
            connect_app,
            disconnect_app,
            open_app_privacy,
            connect_web_app,
            cancel_web_sign_in,
            retry_web_app,
            disconnect_web_app,
            request_accessibility,
            request_screen_recording,
            create_worktree,
            remove_worktree,
            goal_suggestions,
            goal_folders,
            set_project_folder,
            create_goal,
            run_goal,
            stop_goal,
            goal_for_conversation,
            goal_diff,
            merge_goal,
            discard_goal,
            test_hook,
            list_mcp_servers,
            add_mcp_server,
            import_mcp_servers,
            set_mcp_server_enabled,
            restart_mcp_server,
            remove_mcp_server,
            list_plugins,
            preview_plugin,
            read_plugin_file,
            try_plugin_server,
            install_plugin,
            discard_plugin_preview,
            configure_plugin,
            set_plugin_enabled,
            set_plugin_skills,
            set_plugin_scope,
            list_plugin_panels,
            open_plugin_panel,
            plugin_panel_tool,
            set_plugin_in_project,
            plugin_budget,
            plugin_suggestions,
            set_plugin_server,
            set_plugin_agents,
            list_marketplaces,
            add_marketplace,
            refresh_marketplace,
            remove_marketplace,
            preview_marketplace_plugin,
            check_plugin_updates,
            set_plugin_hooks,
            restart_plugin,
            remove_plugin,
            check_plugin_update,
            preview_plugin_update,
            explore_library,
            hub_search,
            model_releases,
            release_watchlist_default,
            model_detail,
            list_explainers,
            pull_model,
            compare_specs,
            list_probes,
            probe_directory,
            save_comparison_probe,
            run_probes,
            run_lab,
            rerun_lab,
            list_lab_experiments,
            get_lab_experiment,
            clone_lab_experiment,
            list_probe_sessions,
            get_probe_session,
            inspect_conversation,
            list_conversation_traces,
            list_runs,
            get_trace,
            export_trace,
            list_failures,
            fork_trace,
            stage_fork,
            run_recall_map,
            cancel_recall_map,
            latest_recall_map,
            run_prove,
            cancel_prove,
            latest_prove,
            model_tests,
            model_test_state,
            start_model_test,
            stop_model_test,
            dismiss_model_test,
            save_prove_card,
            model_fingerprint,
            fingerprint_plan,
            get_model_tuning,
            set_model_tuning_dial,
            set_model_tuning_enabled,
            get_tuning_suggestions,
            answer_tuning_suggestion,
            lineage_graph,
            list_packs,
            preview_pack,
            import_pack_folder,
            import_pack_git,
            set_pack_enabled,
            update_pack,
            remove_pack,
            list_cards,
            get_card,
            save_probe_card,
            save_bakeoff_card,
            save_lab_card,
            import_card,
            export_card,
            delete_card,
            rerun_card,
            leaderboard,
            record_predictions,
            intuition,
            record_token_guess,
            session_guesses,
            write_export,
            image_engine_status,
            install_image_model,
            cancel_image_setup,
            delete_image_model,
            stop_image_engine,
            remove_image_engine,
            test_image_engine,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| match event {
            // Quitting stops running work. Ask first, and list what is going.
            tauri::RunEvent::ExitRequested { api, .. } => {
                if ALLOW_QUIT.load(std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
                let Some(state) = app.try_state::<AppState>() else {
                    return;
                };
                let jobs = activity::now(&state).jobs;
                if jobs.is_empty() {
                    return;
                }
                api.prevent_exit();
                let _ = app.emit("quit-confirm", &jobs);
                quickask::show_main(app);
            }
            // Never leave the image engine running after the app quits.
            tauri::RunEvent::Exit => {
                if let Some(state) = app.try_state::<AppState>() {
                    state.image_engine.kill_now();
                }
                if let Some(engine) = llamaengine::get() {
                    engine.stop_now();
                }
                listen::stop_now();
                listen::seat::stop_now();
                speak::natural::stop_now();
            }
            // Closing the main window keeps the app in the menu bar, so Quick Ask
            // and running agents carry on; the Dock icon or menu bar brings it back.
            tauri::RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::CloseRequested { api, .. },
                ..
            } if label == "main" && app.tray_by_id("outrein-tray").is_some() => {
                api.prevent_close();
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => quickask::show_main(app),
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            tauri::RunEvent::Opened { urls } => {
                let files: Vec<String> = urls
                    .into_iter()
                    .filter_map(|url| url.to_file_path().ok())
                    .filter(|path| recipe_share::is_share_path(path))
                    .map(|path| path.to_string_lossy().to_string())
                    .collect();
                if files.is_empty() {
                    return;
                }
                if let Some(state) = app.try_state::<OpenedRecipeFiles>() {
                    state.0.lock().unwrap().extend(files.clone());
                }
                let _ = app.emit("recipe-file-opened", files);
                quickask::show_main(app);
            }
            _ => {}
        });
}

#[cfg(test)]
mod stop_tests;

#[cfg(test)]
mod tests {
    use super::title_from;

    #[test]
    fn titles() {
        assert_eq!(title_from("  "), "New chat");
        assert_eq!(
            title_from("one two three four five six seven eight nine"),
            "one two three four five six seven eight"
        );
    }

    /// Runs `ids` against a pretend Ollama and presses Stop, if asked to, once
    /// it holds the chat request with that number. Returns what came back, how
    /// often the model was asked, the events, and the rows kept.
    async fn probe_suite(
        ids: &[&str],
        stop_at: Option<usize>,
    ) -> (Option<super::probes::ProbeSession>, usize, Vec<String>, i64) {
        use super::*;
        use std::io::{BufRead, BufReader, Read, Write};
        let dir = std::env::temp_dir().join(format!("outrein-stop-{}", uuid::Uuid::new_v4()));
        let state = AppState::open(dir.clone()).unwrap();
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.local_addr().unwrap());
        db::set_setting(&state.db.lock().unwrap(), "ollama_base_url", &url).unwrap();
        let asked = Arc::new(Mutex::new(0));
        let cancel = Arc::new(AtomicBool::new(false));
        let (count, stop) = (asked.clone(), cancel.clone());
        std::thread::spawn(move || {
            for sock in server.incoming().flatten() {
                let mut reader = BufReader::new(sock);
                let (mut head, mut length) = (String::new(), 0);
                while reader.read_line(&mut head).unwrap_or(0) > 2 {
                    let last = head.lines().last().unwrap_or("").to_ascii_lowercase();
                    if let Some(n) = last.strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap_or(0);
                    }
                }
                let mut body = vec![0; length];
                let _ = reader.read_exact(&mut body);
                let mut reply = "{}\n".to_string();
                if head.starts_with("POST /api/chat") {
                    let mut n = count.lock().unwrap();
                    *n += 1;
                    if Some(*n) == stop_at {
                        stop.store(true, Ordering::SeqCst);
                    }
                    reply = "{\"message\":{\"role\":\"assistant\",\"content\":\"pong\"},\"done\":true}\n".into();
                }
                let _ = write!(
                    reader.get_mut(),
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                );
            }
        });
        let events = Arc::new(Mutex::new(Vec::new()));
        let seen = events.clone();
        let channel = Channel::new(move |body| {
            if let tauri::ipc::InvokeResponseBody::Json(text) = body {
                let event: serde_json::Value = serde_json::from_str(&text).unwrap();
                seen.lock()
                    .unwrap()
                    .push(event["event"].as_str().unwrap().to_string());
            }
            Ok(())
        });
        let session = execute_probes(
            &state,
            ids.iter().map(|id| id.to_string()).collect(),
            vec!["ollama::fake".into()],
            &channel,
            cancel,
        )
        .await
        .unwrap();
        let kept = state
            .db
            .lock()
            .unwrap()
            .query_row(
                "SELECT (SELECT count(*) FROM probe_sessions) + (SELECT count(*) FROM probe_results)
                      + (SELECT count(*) FROM prompt_tool_results)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        drop(state);
        let _ = std::fs::remove_dir_all(dir);
        let (asked, events) = (*asked.lock().unwrap(), events.lock().unwrap().clone());
        (session, asked, events, kept)
    }

    #[tokio::test]
    async fn a_stopped_probe_suite_starts_nothing_more_and_saves_nothing() {
        let (session, asked, events, kept) = probe_suite(
            &["instruct.exact", "latency.pong", "reason.product"],
            Some(2),
        )
        .await;
        assert!(session.is_none());
        assert_eq!((asked, kept), (2, 0));
        assert_eq!(
            events,
            ["started", "probeStarted", "probeFinished", "probeStarted"]
        );
    }

    #[tokio::test]
    async fn a_tool_probe_stopped_in_its_first_run_skips_the_second() {
        let (session, asked, _, kept) = probe_suite(&["tools.weather"], Some(1)).await;
        assert!(session.is_none());
        assert_eq!((asked, kept), (1, 0));
    }

    #[tokio::test]
    async fn a_suite_stopped_in_its_last_probe_is_not_saved() {
        let (session, asked, events, kept) = probe_suite(&["instruct.exact"], Some(1)).await;
        assert!(session.is_none());
        assert_eq!((asked, kept), (1, 0));
        assert!(!events.contains(&"finished".to_string()));
    }

    #[tokio::test]
    async fn a_suite_nobody_stops_runs_and_saves_every_probe() {
        let (session, asked, events, kept) =
            probe_suite(&["instruct.exact", "tools.weather"], None).await;
        assert_eq!(session.unwrap().results.len(), 2);
        // The tool probe is asked twice. One session, two results, one prompt run.
        assert_eq!((asked, kept), (3, 4));
        assert_eq!(events.last().unwrap(), "finished");
    }

    /// Commands the window calls while switching chats or Library pages.
    /// A sync command runs on the main thread and can freeze the window.
    #[test]
    fn navigation_commands_run_off_the_main_thread() {
        let src = include_str!("lib.rs");
        for name in [
            "activity_feed",
            "roost_feed",
            "roost_board",
            "activity_seen",
            "list_recipes",
            "list_meetings",
            "list_follow_ups",
            "list_memories",
            "list_projects",
            "list_runs",
            "list_probes",
            "list_probe_sessions",
            "get_wiki",
            "list_threads",
            "sleep_nights",
            "sleep_night",
            "sleep_night_map",
            "sleep_pending_count",
            "goal_for_conversation",
            "auto_choices",
            "list_turn_edits",
            "pending_changeset",
            "list_folders",
            "turn_versions",
            "list_plugin_panels",
            "scratch_info",
            "git_info",
        ] {
            let async_sig = format!("async fn {name}(");
            let start = src.find(&async_sig).unwrap_or_else(|| {
                panic!("{name} must be async so it does not run on the main thread")
            });
            let rest = &src[start..];
            let end = rest[1..]
                .find("\n#[tauri::command]")
                .map(|i| i + 1)
                .unwrap_or(rest.len());
            let body = &rest[..end];
            assert!(
                body.contains("on_worker") || body.contains("spawn_blocking"),
                "{name} must run through on_worker or spawn_blocking"
            );
        }
    }
}
