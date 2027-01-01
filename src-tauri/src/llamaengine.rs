//! The built-in model engine: llama.cpp's `llama-server`, shipped inside the
//! app as a sidecar (`Contents/MacOS/llama-server`), so Outrein runs GGUF
//! models with no Ollama or oMLX installed.
//!
//! It runs in router mode over one folder of GGUF files: the router itself
//! holds no model, loads the one a request names, and keeps at most one in
//! memory. It speaks the OpenAI API, so chats go through `openai.rs` like any
//! other server; only the address and key come from here.
//!
//! Layout under `<app data>/llm/`:
//! - `models/`: `<name>.gguf`, or `<name>/` for split and vision models
//! - `tables/`: lookup tables some models are published without (`tables.rs`)
//! - `presets.ini`: which model gets which table, written at each start
//! - `api-key`: a random key, so other local programs can't use the engine
//! - `engine.pid`: the router's pid, to stop one a crash left behind
//! - `engine.port`: its port, so `outrein companion` can share it instead of
//!   starting a second router (see `shared_engine_url`)
//! - `logs/engine.log`
//!
//! The router starts the first time something asks for its models, and stops
//! when the app quits.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::Mutex;

/// The backend id. Model keys look like `engine::Qwen3-8B-Q4_K_M`.
pub const BACKEND_ID: &str = "engine";
pub const BINARY: &str = "llama-server";
/// First line of the stand-in build.rs writes when the engine wasn't built.
const STUB_MARK: &str = "outrein-engine-stub";
/// How long a start may take. The first launch of a new program can be slow on
/// macOS (about 35 seconds on GitHub's Mac runners), so the first start after
/// an install or update needs far longer than the rest. An engine that exits
/// is noticed at once, whatever this says.
const START_TIMEOUT: Duration = Duration::from_secs(120);
const LOG_LIMIT: u64 = 5 * 1024 * 1024;
/// A model instance unloads after this long with no request.
const IDLE_SECONDS: u32 = 600;

static ENGINE: OnceLock<LlamaEngine> = OnceLock::new();
/// Set for a process that runs an engine beside the app's own. The value names
/// the engine, so two such processes don't take each other's for a leftover.
pub const SIDE_ENGINE: &str = "OUTREIN_SIDE_ENGINE";
/// A context window to use instead of this Mac's own. The starter gate runs
/// with the window a smaller Mac would get (docs/starter-models.md).
pub const CONTEXT: &str = "OUTREIN_ENGINE_CONTEXT";
/// The same for the memory kept for old chats, in MiB.
pub const CHAT_CACHE: &str = "OUTREIN_ENGINE_CACHE";
const VERSION_FILE: &str = include_str!("../llama/VERSION");

/// The llama.cpp tag in src-tauri/llama/VERSION.
pub fn llama_tag() -> Option<String> {
    VERSION_FILE
        .lines()
        .find_map(|l| l.strip_prefix("tag="))
        .map(|t| t.trim().to_string())
}

/// Sets the engine up under the app data folder. The first call wins.
pub fn init(data_dir: &Path) {
    let _ = ENGINE.set(
        LlamaEngine::new(data_dir.join("llm"), locate_binary()).follow_location(
            data_dir.to_path_buf(),
            "llm/models",
            Some("llm/tables"),
        ),
    );
}

/// The engine, once `init` ran.
pub fn get() -> Option<&'static LlamaEngine> {
    ENGINE.get()
}

/// Where the sidecar sits: beside our own executable, as Tauri bundles it
/// (and copies it in dev builds). `OUTREIN_LLAMA_SERVER` overrides it.
pub(crate) fn locate_binary() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("OUTREIN_LLAMA_SERVER") {
        return Some(PathBuf::from(p));
    }
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join(BINARY))
}

/// Why this binary can't serve, or None when it looks like the real thing.
fn binary_problem(path: Option<&Path>) -> Option<String> {
    let Some(path) = path else {
        return Some("Could not find the app's own folder.".into());
    };
    let Some(head) = first_bytes(path) else {
        return Some(format!(
            "This build of Outrein doesn't include the engine ({} is missing).",
            path.display()
        ));
    };
    if String::from_utf8_lossy(&head).contains(STUB_MARK) {
        return Some(
            "This build of Outrein was made without the engine. Run npm run engine:build, then build again."
                .into(),
        );
    }
    None
}

fn first_bytes(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut head = Vec::new();
    let file = std::fs::File::open(path).ok()?;
    file.take(64).read_to_end(&mut head).ok()?;
    Some(head)
}

/// A bundled program is there, and not the stand-in build.rs writes.
pub(crate) fn is_real_binary(path: &Path) -> bool {
    first_bytes(path).is_some_and(|h| !String::from_utf8_lossy(&h).contains(STUB_MARK))
}

/// A context window that leaves room for the model on this much memory.
pub fn context_for_ram(ram: Option<u64>) -> u32 {
    const GIB: u64 = 1024 * 1024 * 1024;
    match ram {
        Some(r) if r <= 16 * GIB => 8192,
        Some(r) if r <= 32 * GIB => 16384,
        Some(_) => 32768,
        None => 8192,
    }
}

/// How much memory, in MiB, llama-server may fill with chats it answered
/// earlier. Going back to one is then instant, where reading it again takes
/// seconds. llama-server's own limit is 8 GiB on any Mac: a 7 GB model grew to
/// 18 GB. A Mac with 8 GB has none to spare.
pub fn cache_for_ram(ram: Option<u64>) -> u64 {
    const MIB: u64 = 1024 * 1024;
    match ram.map(|r| r / MIB) {
        Some(r) if r <= 8 * 1024 => 0,
        Some(r) => (r / 8).min(8 * 1024),
        None => 0,
    }
}

/// The router's command line.
pub fn server_args(
    port: u16,
    models: &Path,
    presets: Option<&Path>,
    key: &str,
    ctx: u32,
    cache: u64,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "--host".into(),
        "127.0.0.1".into(),
        "--port".into(),
        port.to_string(),
        "--models-dir".into(),
        models.to_string_lossy().into_owned(),
        // One model in memory at a time: switching unloads the last one.
        "--models-max".into(),
        "1".into(),
        "--api-key".into(),
        key.into(),
        "--ctx-size".into(),
        ctx.to_string(),
        "--cache-ram".into(),
        cache.to_string(),
        "--parallel".into(),
        "1".into(),
        "--sleep-idle-seconds".into(),
        IDLE_SECONDS.to_string(),
    ];
    if let Some(p) = presets {
        args.push("--models-preset".into());
        args.push(p.to_string_lossy().into_owned());
    }
    for flag in ["--jinja", "--no-webui", "--offline"] {
        args.push(flag.into());
    }
    args
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LocalModel {
    /// What the router calls it: the file name without `.gguf`, or the folder name.
    pub name: String,
    pub size: u64,
    pub path: String,
    /// Set by `status` when the model can't load without another download.
    pub missing_table: Option<crate::tables::MissingTable>,
}

/// A vision projector or a draft model, which the router won't load alone.
pub(crate) fn is_companion(file: &str) -> bool {
    file.starts_with("mmproj") || file.contains("-draft")
}

/// GGUF models in the folder, the way the router names them. Half-downloaded
/// files (`.part`) and vision projectors are left out.
pub fn scan_models(dir: &Path) -> Vec<LocalModel> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let file_name = entry.file_name().to_string_lossy().into_owned();
        if file_name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            let mut size = 0;
            let mut has_model = false;
            if let Ok(inner) = std::fs::read_dir(&path) {
                for f in inner.flatten() {
                    let n = f.file_name().to_string_lossy().into_owned();
                    if n.ends_with(".gguf") {
                        // Follows links to models on other disks; a dead one isn't a model.
                        let Ok(meta) = std::fs::metadata(f.path()) else {
                            continue;
                        };
                        size += meta.len();
                        has_model |= !is_companion(&n);
                    }
                }
            }
            if has_model {
                out.push(LocalModel {
                    name: file_name,
                    size,
                    path: path.to_string_lossy().into_owned(),
                    missing_table: None,
                });
            }
        } else if let Some(stem) = file_name.strip_suffix(".gguf")
            && !is_companion(&file_name)
            && let Ok(meta) = std::fs::metadata(&path)
        {
            out.push(LocalModel {
                name: stem.to_string(),
                size: meta.len(),
                path: path.to_string_lossy().into_owned(),
                missing_table: None,
            });
        }
    }
    out.sort_by_key(|m| m.name.to_lowercase());
    out
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    /// False when this build has no engine; `problem` says why.
    pub available: bool,
    pub problem: Option<String>,
    pub running: bool,
    pub port: Option<u16>,
    /// The llama.cpp release it was built from, e.g. "b13581".
    pub version: Option<String>,
    pub models_dir: String,
    pub models: Vec<LocalModel>,
    pub context: u32,
    pub last_error: Option<String>,
    pub log_path: String,
}

struct Running {
    child: tokio::process::Child,
    port: u16,
}

pub struct LlamaEngine {
    root: PathBuf,
    binary: Option<PathBuf>,
    running: Mutex<Option<Running>>,
    /// The live address, readable without waiting on the lock.
    port: std::sync::Mutex<Option<u16>>,
    pid: std::sync::Mutex<Option<u32>>,
    last_error: std::sync::Mutex<Option<String>>,
    crashes: std::sync::Mutex<Vec<Instant>>,
    /// One model download at a time; `cancel` stops it.
    pub downloading: std::sync::atomic::AtomicBool,
    pub cancel: std::sync::atomic::AtomicBool,
    /// A fixed context window, instead of one picked for this Mac's memory.
    context: Option<u32>,
    /// Set for an engine that leaves the graphics chip alone.
    on_processor: bool,
    /// When set, models and tables follow the models-location setting.
    follow: Option<Follow>,
}

/// Paths under the models home, while runtime files stay under `root`.
struct Follow {
    data_dir: PathBuf,
    models_rel: &'static str,
    tables_rel: Option<&'static str>,
}

impl LlamaEngine {
    pub fn new(root: PathBuf, binary: Option<PathBuf>) -> Self {
        Self {
            root,
            binary,
            running: Mutex::new(None),
            port: std::sync::Mutex::new(None),
            pid: std::sync::Mutex::new(None),
            last_error: std::sync::Mutex::new(None),
            crashes: std::sync::Mutex::new(Vec::new()),
            downloading: std::sync::atomic::AtomicBool::new(false),
            cancel: std::sync::atomic::AtomicBool::new(false),
            context: None,
            on_processor: false,
            follow: None,
        }
    }

    /// Models and tables live under the models location for this data folder.
    /// API keys, logs and pid files stay under `root`.
    pub fn follow_location(
        mut self,
        data_dir: PathBuf,
        models_rel: &'static str,
        tables_rel: Option<&'static str>,
    ) -> Self {
        self.follow = Some(Follow {
            data_dir,
            models_rel,
            tables_rel,
        });
        self
    }

    pub fn with_context(mut self, tokens: u32) -> Self {
        self.context = Some(tokens);
        self
    }

    /// Runs on the processor, for a small model that works beside a big one
    /// and would otherwise wait for its turn on the graphics chip.
    pub fn on_processor(mut self, yes: bool) -> Self {
        self.on_processor = yes;
        self
    }

    fn context(&self) -> u32 {
        self.context
            .or_else(|| std::env::var(CONTEXT).ok()?.parse().ok())
            .unwrap_or_else(|| context_for_ram(crate::imageengine::ram_bytes()))
    }

    fn cache(&self) -> u64 {
        std::env::var(CHAT_CACHE)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or_else(|| cache_for_ram(crate::imageengine::ram_bytes()))
    }

    pub fn models_dir(&self) -> PathBuf {
        if let Some(follow) = &self.follow {
            crate::modelslocation::home_for(&follow.data_dir).join(follow.models_rel)
        } else {
            self.root.join("models")
        }
    }

    pub fn tables_dir(&self) -> PathBuf {
        if let Some(follow) = &self.follow {
            let home = crate::modelslocation::home_for(&follow.data_dir);
            match follow.tables_rel {
                Some(rel) => home.join(rel),
                None => home.join(follow.models_rel).join("tables"),
            }
        } else {
            self.root.join("tables")
        }
    }

    /// Makes the models folder, unless a chosen location is missing.
    pub fn ensure_models_dir(&self) -> Result<PathBuf, String> {
        if let Some(follow) = &self.follow {
            crate::modelslocation::require(&follow.data_dir)?;
            // Started now, it would keep reading from the old folder.
            if crate::modelslocation::moving(&follow.data_dir) {
                return Err(crate::modelslocation::MOVING.into());
            }
        }
        let dir = self.models_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(dir)
    }

    pub fn log_path(&self) -> PathBuf {
        self.root.join("logs").join("engine.log")
    }

    /// What the engine printed, for a test that fails: its folder is deleted.
    #[cfg(test)]
    pub fn log_text(&self) -> String {
        std::fs::read_to_string(self.log_path()).unwrap_or_default()
    }

    fn pid_path(&self) -> PathBuf {
        // A second Outrein on the same folder must not take the first one's
        // engine for a leftover and stop it.
        self.root.join(pid_file(std::env::var(SIDE_ENGINE).ok()))
    }

    /// Where this engine notes its own port, so the companion can find the
    /// app's engine without a port to guess or a network scan.
    fn port_path(&self) -> PathBuf {
        self.root.join(port_file(std::env::var(SIDE_ENGINE).ok()))
    }

    /// The app's own engine's address, when this is the companion's side
    /// engine and the app's engine is up. Only the companion shares: other
    /// side engines, such as the kit runner, want one of their own so a
    /// benchmark isn't disturbed by whatever the app is doing.
    fn shared_with_app(&self) -> Option<String> {
        shared_engine_url(&self.root, std::env::var(SIDE_ENGINE).ok().as_deref())
    }

    pub fn problem(&self) -> Option<String> {
        binary_problem(self.binary.as_deref())
    }

    /// The running router's process, which leads its own group.
    pub fn pid(&self) -> Option<u32> {
        *self.pid.lock().unwrap()
    }

    pub fn models(&self) -> Vec<LocalModel> {
        scan_models(&self.models_dir())
    }

    /// The key the router wants, made once and kept.
    pub fn api_key(&self) -> String {
        let path = self.root.join("api-key");
        if let Ok(k) = std::fs::read_to_string(&path) {
            let k = k.trim();
            if k.len() >= 16 {
                return k.to_string();
            }
        }
        let key = uuid::Uuid::new_v4().simple().to_string();
        let _ = std::fs::create_dir_all(&self.root);
        let _ = std::fs::write(&path, &key);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        key
    }

    /// The OpenAI base URL while the router runs.
    pub fn base_url(&self) -> Option<String> {
        self.port
            .lock()
            .unwrap()
            .map(|p| format!("http://127.0.0.1:{p}/v1"))
    }

    pub fn status(&self) -> EngineStatus {
        let location_problem = self.ensure_models_dir().err();
        let problem = self.problem().or(location_problem);
        EngineStatus {
            available: problem.is_none(),
            running: self.pid.lock().unwrap().is_some(),
            port: *self.port.lock().unwrap(),
            version: llama_tag(),
            models_dir: self.models_dir().to_string_lossy().into_owned(),
            models: self
                .models()
                .into_iter()
                .map(|m| LocalModel {
                    missing_table: crate::tables::missing(&m, &self.tables_dir()),
                    ..m
                })
                .collect(),
            context: self.context(),
            last_error: self.last_error.lock().unwrap().clone(),
            log_path: self.log_path().to_string_lossy().into_owned(),
            problem,
        }
    }

    /// The router's base URL, starting it if needed. A router that died is
    /// started again, unless it died twice in ten minutes.
    pub async fn ensure_running(&self) -> Result<String, String> {
        if let Some(url) = self.shared_with_app() {
            return Ok(url);
        }
        let mut slot = self.running.lock().await;
        if let Some(r) = slot.as_mut() {
            match r.child.try_wait() {
                Ok(None) => return Ok(format!("http://127.0.0.1:{}/v1", r.port)),
                Ok(Some(status)) => {
                    *slot = None;
                    self.clear();
                    self.note_crash(format!("it stopped ({status})"))?;
                }
                Err(e) => {
                    *slot = None;
                    self.clear();
                    self.note_crash(e.to_string())?;
                }
            }
        }
        let r = self.spawn().await.inspect_err(|e| {
            *self.last_error.lock().unwrap() = Some(e.clone());
        })?;
        let url = format!("http://127.0.0.1:{}/v1", r.port);
        *slot = Some(r);
        *self.last_error.lock().unwrap() = None;
        Ok(url)
    }

    fn note_crash(&self, why: String) -> Result<(), String> {
        let mut crashes = self.crashes.lock().unwrap();
        crashes.retain(|t| t.elapsed() < Duration::from_secs(600));
        crashes.push(Instant::now());
        let msg = format!(
            "The built-in engine stopped: {why}. Its log is at {}",
            self.log_path().display()
        );
        *self.last_error.lock().unwrap() = Some(msg.clone());
        if crashes.len() >= 2 {
            return Err(format!(
                "{msg}. It stopped twice in ten minutes, so it won't restart on its own; restart it in Settings › Models."
            ));
        }
        Ok(())
    }

    fn clear(&self) {
        *self.port.lock().unwrap() = None;
        *self.pid.lock().unwrap() = None;
        let _ = std::fs::remove_file(self.pid_path());
        let _ = std::fs::remove_file(self.port_path());
    }

    /// Why the router couldn't load a model, in words that say what to do.
    pub fn explain_failed_load(&self, name: &str) -> String {
        use std::io::{Read, Seek, SeekFrom};
        let missing = self
            .models()
            .iter()
            .find(|m| m.name == name)
            .and_then(|m| crate::tables::missing(m, &self.tables_dir()));
        let mut tail = Vec::new();
        if let Ok(mut f) = std::fs::File::open(self.log_path()) {
            let len = f.metadata().map(|m| m.len()).unwrap_or(0);
            let _ = f.seek(SeekFrom::Start(len.saturating_sub(256 * 1024)));
            let _ = f.read_to_end(&mut tail);
        }
        crate::tables::explain(name, missing.as_ref(), &String::from_utf8_lossy(&tail))
    }

    /// Writes which model gets which table; None when no model needs one.
    fn write_presets(&self) -> Result<Option<PathBuf>, String> {
        let Some(text) = crate::tables::presets(&self.models(), &self.tables_dir()) else {
            return Ok(None);
        };
        let path = self.root.join("presets.ini");
        std::fs::write(&path, text).map_err(|e| e.to_string())?;
        Ok(Some(path))
    }

    fn open_log(&self) -> Result<std::fs::File, String> {
        let path = self.log_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > LOG_LIMIT {
            let _ = std::fs::rename(&path, path.with_extension("log.1"));
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| e.to_string())
    }

    async fn spawn(&self) -> Result<Running, String> {
        if let Some(p) = self.problem() {
            return Err(p);
        }
        let bin = self.binary.clone().ok_or("no engine binary")?;
        let models = self.ensure_models_dir()?;
        self.stop_leftover();
        let port = free_port().ok_or("could not find a free port for the engine")?;
        let key = self.api_key();
        let ctx = self.context();
        let presets = self.write_presets()?;
        let log = self.open_log()?;
        let log2 = log.try_clone().map_err(|e| e.to_string())?;
        let mut cmd = tokio::process::Command::new(&bin);
        let cache = self.cache();
        cmd.args(server_args(
            port,
            &models,
            presets.as_deref(),
            &key,
            ctx,
            cache,
        ))
        .args(self.on_processor.then(processor_args).unwrap_or_default())
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log2))
        .kill_on_drop(true);
        // Its own process group, so stopping it also stops the model
        // instances the router starts.
        #[cfg(unix)]
        cmd.process_group(0);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Could not start the built-in engine: {e}"))?;
        let pid = child.id();
        if let Some(pid) = pid {
            let _ = std::fs::write(self.pid_path(), pid.to_string());
        }
        let _ = std::fs::write(self.port_path(), port.to_string());
        *self.pid.lock().unwrap() = pid;

        let http = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .build()
            .map_err(|e| e.to_string())?;
        let health = format!("http://127.0.0.1:{port}/health");
        let started = Instant::now();
        loop {
            if let Ok(Some(status)) = child.try_wait() {
                self.clear();
                return Err(format!(
                    "The built-in engine stopped as it started ({status}). Its log is at {}",
                    self.log_path().display()
                ));
            }
            if let Ok(res) = http.get(&health).bearer_auth(&key).send().await
                && res.status().is_success()
            {
                break;
            }
            if started.elapsed() > START_TIMEOUT {
                kill_group(pid);
                let _ = child.kill().await;
                self.clear();
                return Err(format!(
                    "The built-in engine didn't answer within {} seconds. Its log is at {}",
                    START_TIMEOUT.as_secs(),
                    self.log_path().display()
                ));
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        *self.port.lock().unwrap() = Some(port);
        Ok(Running { child, port })
    }

    /// Stops a router a crash or a killed app left behind.
    fn stop_leftover(&self) {
        let Ok(text) = std::fs::read_to_string(self.pid_path()) else {
            return;
        };
        let _ = std::fs::remove_file(self.pid_path());
        let _ = std::fs::remove_file(self.port_path());
        let Ok(pid) = text.trim().parse::<u32>() else {
            return;
        };
        if pid_is_engine(pid) {
            kill_group(Some(pid));
        }
    }

    /// Stops the router and any model it loaded.
    pub async fn stop(&self) {
        self.stop_when(|_| true).await;
    }

    /// Stops the router if it is still the one at `base_url`. Several requests
    /// can fail together, and only the first may stop it: by the time the
    /// others get here a fresh one may be running. The next request starts it.
    pub async fn stop_if_at(&self, base_url: &str) {
        self.stop_when(|r| base_url == format!("http://127.0.0.1:{}/v1", r.port))
            .await;
    }

    async fn stop_when(&self, wanted: impl Fn(&Running) -> bool) {
        let mut slot = self.running.lock().await;
        if slot.as_ref().is_some_and(|r| !wanted(r)) {
            return;
        }
        if let Some(mut r) = slot.take() {
            let group = r.child.id();
            kill_group(group);
            let waited = tokio::time::timeout(Duration::from_secs(5), r.child.wait()).await;
            // The model instances can outlast the router, and a deleted
            // model's space isn't free while one still has it open.
            if waited.is_err() || !group_gone(group, Duration::from_secs(5)).await {
                force_kill_group(group);
                let _ = r.child.kill().await;
                group_gone(group, Duration::from_secs(1)).await;
            }
        }
        self.clear();
    }

    /// Stops and starts again, so the router sees models added or removed.
    pub async fn restart(&self) -> Result<(), String> {
        self.stop().await;
        self.crashes.lock().unwrap().clear();
        if self.models().is_empty() {
            return Ok(());
        }
        self.ensure_running().await.map(|_| ())
    }

    /// For the app quitting: no waiting.
    pub fn stop_now(&self) {
        let pid = *self.pid.lock().unwrap();
        kill_group(pid);
        self.clear();
    }

    /// Adds a GGUF file from disk: a hard link when it's on the same disk,
    /// otherwise a copy. Returns the model's name.
    pub fn add_file(&self, src: &Path) -> Result<String, String> {
        let name = src
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or("that isn't a file")?;
        if !name.ends_with(".gguf") {
            return Err("The built-in engine runs GGUF files (.gguf).".into());
        }
        if name.contains("-00001-of-") || name.starts_with("mmproj") {
            return Err(
                "Split and vision models need all their files; download them from Explore instead."
                    .into(),
            );
        }
        let dir = self.ensure_models_dir()?;
        let dest = dir.join(&name);
        if dest.exists() {
            return Err(format!("{name} is already in the engine's models."));
        }
        if std::fs::hard_link(src, &dest).is_err() {
            let part = dir.join(format!(".{name}.part"));
            std::fs::copy(src, &part).map_err(|e| format!("Could not copy {name}: {e}"))?;
            std::fs::rename(&part, &dest).map_err(|e| e.to_string())?;
        }
        Ok(name.trim_end_matches(".gguf").to_string())
    }

    /// Deletes a model by the name the router uses.
    pub fn remove_model(&self, name: &str) -> Result<(), String> {
        let model = self
            .models()
            .into_iter()
            .find(|m| m.name == name)
            .ok_or_else(|| format!("No model named {name} in the engine."))?;
        let path = PathBuf::from(&model.path);
        // Only ever inside the models folder.
        if path.parent() != Some(self.models_dir().as_path()) {
            return Err("refusing to delete outside the models folder".into());
        }
        if path.is_dir() {
            std::fs::remove_dir_all(&path).map_err(|e| e.to_string())?;
        } else {
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        crate::tables::remove_unused(&self.models(), &self.tables_dir());
        Ok(())
    }
}

/// Half the processor, and no waiting in a loop, so it copes on a busy Mac.
fn processor_args() -> Vec<String> {
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let threads = (cores / 2).max(1).to_string();
    let args = "--device none --n-gpu-layers 0 --no-mmproj-offload --poll 0 --threads";
    let args = args.split(' ').map(String::from);
    args.chain([threads.clone(), "--threads-batch".into(), threads])
        .collect()
}

fn pid_file(side: Option<String>) -> String {
    match side.as_deref() {
        None => "engine.pid".into(),
        Some("1") => "engine-side.pid".into(),
        Some(name) => format!("engine-{name}.pid"),
    }
}

/// Where a side engine notes its port, beside its pid file.
fn port_file(side: Option<String>) -> String {
    match side.as_deref() {
        None => "engine.port".into(),
        Some("1") => "engine-side.port".into(),
        Some(name) => format!("engine-{name}.port"),
    }
}

/// Whether `pid` is still our own router binary, not a reused pid.
fn pid_is_engine(pid: u32) -> bool {
    std::process::Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "comm="])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .is_ok_and(|comm| comm.contains(BINARY))
}

/// The app's engine's address under `root`, for a side engine that may share
/// it. `None` unless `side` is the companion's, and the app's own engine (no
/// side) has left a pid and port note for a process still running.
fn shared_engine_url(root: &Path, side: Option<&str>) -> Option<String> {
    if side != Some(crate::companion::SIDE) {
        return None;
    }
    let pid: u32 = std::fs::read_to_string(root.join(pid_file(None)))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    let port: u16 = std::fs::read_to_string(root.join(port_file(None)))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    pid_is_engine(pid).then(|| format!("http://127.0.0.1:{port}/v1"))
}

fn free_port() -> Option<u16> {
    std::net::TcpListener::bind("127.0.0.1:0")
        .ok()?
        .local_addr()
        .ok()
        .map(|a| a.port())
}

/// SIGTERM to the router's process group (it leads one; see `spawn`).
fn kill_group(pid: Option<u32>) {
    #[cfg(unix)]
    if let Some(pid) = pid.and_then(|p| i32::try_from(p).ok()).filter(|p| *p > 1) {
        // SAFETY: plain signal sends; a gone group returns an error we ignore.
        unsafe {
            libc::kill(-pid, libc::SIGTERM);
            libc::kill(pid, libc::SIGTERM);
        }
    }
    #[cfg(not(unix))]
    let _ = pid;
}

/// SIGKILL, for a group that didn't take the hint.
fn force_kill_group(pid: Option<u32>) {
    #[cfg(unix)]
    if let Some(pid) = pid.and_then(|p| i32::try_from(p).ok()).filter(|p| *p > 1) {
        // SAFETY: a plain signal send; a gone group returns an error we ignore.
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    #[cfg(not(unix))]
    let _ = pid;
}

/// Waits until no process of the group is left. False when some still are.
async fn group_gone(pid: Option<u32>, within: Duration) -> bool {
    #[cfg(unix)]
    if let Some(pid) = pid.and_then(|p| i32::try_from(p).ok()).filter(|p| *p > 1) {
        let started = Instant::now();
        // SAFETY: signal 0 only asks whether the group exists.
        while unsafe { libc::kill(-pid, 0) } == 0 {
            if started.elapsed() > within {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    #[cfg(not(unix))]
    let _ = (pid, within);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("oh-llm-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn an_engine_can_leave_the_graphics_chip_alone() {
        let args = processor_args().join(" ");
        assert!(args.starts_with("--device none --n-gpu-layers 0 --no-mmproj-offload"));
        let threads: usize = args.rsplit(' ').next().unwrap().parse().unwrap();
        assert!(threads >= 1);
        let engine = LlamaEngine::new(PathBuf::from("/x"), None);
        assert!(!engine.on_processor, "only one that asks for it");
    }

    #[test]
    fn engines_beside_each_other_keep_their_own_note() {
        let names = [None, Some("1"), Some(crate::companion::SIDE)];
        let files = names.map(|n| pid_file(n.map(String::from)));
        assert_eq!(
            files,
            ["engine.pid", "engine-side.pid", "engine-companion.pid"]
        );
        let ports = names.map(|n| port_file(n.map(String::from)));
        assert_eq!(
            ports,
            ["engine.port", "engine-side.port", "engine-companion.port"]
        );
    }

    #[test]
    fn only_the_companion_looks_to_share_the_apps_engine() {
        let t = TempDir::new();
        // No note from the app yet: nothing to share.
        assert_eq!(shared_engine_url(&t.0, Some(crate::companion::SIDE)), None);

        std::fs::write(t.0.join("engine.pid"), std::process::id().to_string()).unwrap();
        std::fs::write(t.0.join("engine.port"), "4321").unwrap();
        // This test process isn't the router binary, so its own pid doesn't count.
        assert_eq!(shared_engine_url(&t.0, Some(crate::companion::SIDE)), None);
        // The kit runner's side engine ("1") never shares, even with a real pid.
        assert_eq!(shared_engine_url(&t.0, Some("1")), None);
        // Neither does the app's own engine, which has no side to share with.
        assert_eq!(shared_engine_url(&t.0, None), None);
    }

    #[test]
    fn scans_models_like_the_router() {
        let t = TempDir::new();
        let d = &t.0;
        std::fs::write(d.join("Qwen3-8B-Q4_K_M.gguf"), b"12345").unwrap();
        std::fs::write(d.join("half.gguf.part"), b"1").unwrap();
        std::fs::write(d.join("mmproj-F16.gguf"), b"1").unwrap();
        std::fs::write(d.join("notes.txt"), b"1").unwrap();
        std::fs::create_dir(d.join("gemma-3-4b")).unwrap();
        std::fs::write(d.join("gemma-3-4b/gemma-3-4b-Q4.gguf"), b"123").unwrap();
        std::fs::write(d.join("gemma-3-4b/mmproj-F16.gguf"), b"12").unwrap();
        std::fs::create_dir(d.join("empty")).unwrap();
        let names: Vec<_> = scan_models(d)
            .into_iter()
            .map(|m| (m.name, m.size))
            .collect();
        assert_eq!(
            names,
            vec![
                ("gemma-3-4b".to_string(), 5),
                ("Qwen3-8B-Q4_K_M".to_string(), 5)
            ]
        );
    }

    #[test]
    fn knows_a_stub_from_the_engine() {
        let t = TempDir::new();
        let stub = t.0.join("llama-server");
        std::fs::write(&stub, "#!/bin/sh\n# outrein-engine-stub\nexit 127\n").unwrap();
        assert!(
            binary_problem(Some(&stub))
                .unwrap()
                .contains("without the engine")
        );
        assert!(
            binary_problem(Some(&t.0.join("missing")))
                .unwrap()
                .contains("missing")
        );
        std::fs::write(&stub, b"\xcf\xfa\xed\xfe real mach-o").unwrap();
        assert_eq!(binary_problem(Some(&stub)), None);
    }

    #[test]
    fn knows_its_llama_cpp_release() {
        assert!(llama_tag().unwrap().starts_with('b'));
    }

    #[test]
    fn context_follows_memory() {
        const GIB: u64 = 1024 * 1024 * 1024;
        assert_eq!(context_for_ram(Some(8 * GIB)), 8192);
        assert_eq!(context_for_ram(Some(32 * GIB)), 16384);
        assert_eq!(context_for_ram(Some(64 * GIB)), 32768);
        assert_eq!(context_for_ram(None), 8192);
    }

    #[test]
    fn old_chats_take_a_share_of_memory_and_none_on_a_small_mac() {
        const GIB: u64 = 1024 * 1024 * 1024;
        assert_eq!(cache_for_ram(Some(8 * GIB)), 0);
        assert_eq!(cache_for_ram(Some(16 * GIB)), 2048);
        assert_eq!(cache_for_ram(Some(48 * GIB)), 6144);
        assert_eq!(cache_for_ram(Some(128 * GIB)), 8192);
        assert_eq!(cache_for_ram(None), 0);
    }

    #[test]
    fn router_args_keep_it_local_and_offline() {
        let args = server_args(4321, Path::new("/m"), None, "k", 8192, 2048).join(" ");
        assert!(!args.contains("--models-preset"));
        assert!(args.contains("--host 127.0.0.1 --port 4321"));
        assert!(args.contains("--models-dir /m --models-max 1"));
        assert!(args.contains("--api-key k"));
        assert!(args.contains("--cache-ram 2048"));
        assert!(args.contains("--offline"));
        assert!(args.contains("--no-webui"));
    }

    #[test]
    fn adds_and_removes_files_only_in_its_folder() {
        let t = TempDir::new();
        let e = LlamaEngine::new(t.0.join("llm"), None);
        let src = t.0.join("tiny-Q4_K_M.gguf");
        std::fs::write(&src, b"gguf").unwrap();
        assert_eq!(e.add_file(&src).unwrap(), "tiny-Q4_K_M");
        assert!(e.add_file(&src).unwrap_err().contains("already"));
        assert!(e.add_file(&t.0.join("x.bin")).is_err());
        assert_eq!(e.models().len(), 1);
        assert!(e.remove_model("../tiny-Q4_K_M").is_err());
        e.remove_model("tiny-Q4_K_M").unwrap();
        assert!(e.models().is_empty());
        assert!(src.exists(), "the person's own file stays");
    }

    #[test]
    fn key_is_stable() {
        let t = TempDir::new();
        let e = LlamaEngine::new(t.0.clone(), None);
        let k = e.api_key();
        assert_eq!(k.len(), 32);
        assert_eq!(e.api_key(), k);
    }

    /// A router that quits at once while its model instance takes a second.
    #[cfg(unix)]
    #[tokio::test]
    async fn stop_waits_for_the_model_instances_too() {
        let t = TempDir::new();
        let e = LlamaEngine::new(t.0.clone(), None);
        let ready = t.0.join("ready");
        let child = tokio::process::Command::new("sh")
            .args([
                "-c",
                "(trap 'sleep 1; exit' TERM; touch \"$0\"; while :; do sleep 0.1; done) & wait",
            ])
            .arg(&ready)
            .process_group(0)
            .spawn()
            .unwrap();
        while !ready.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let group = child.id();
        *e.running.lock().await = Some(Running { child, port: 1 });
        e.stop().await;
        assert!(group_gone(group, Duration::ZERO).await);
    }

    /// A server whose model has run out of graphics memory.
    async fn always_refuses() -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let body = r#"{"error":{"code":500,"message":"Compute error."}}"#;
            while let Ok((mut sock, _)) = listener.accept().await {
                let _ = sock.read(&mut [0u8; 16384]).await;
                let reply = format!(
                    "HTTP/1.1 500 X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(reply.as_bytes()).await;
            }
        });
        format!("http://{addr}/v1")
    }

    /// Runs the real router with a real GGUF. Skipped unless both are given:
    /// OUTREIN_LLAMA_SERVER=path/to/llama-server OUTREIN_TEST_GGUF=model.gguf
    #[tokio::test]
    async fn serves_a_real_model_when_given_one() {
        let (Some(_), Some(gguf)) = (
            std::env::var_os("OUTREIN_LLAMA_SERVER"),
            std::env::var_os("OUTREIN_TEST_GGUF"),
        ) else {
            return;
        };
        let t = TempDir::new();
        init(&t.0);
        let engine = get().unwrap();
        assert!(engine.problem().is_none());
        let name = engine.add_file(Path::new(&gguf)).unwrap();
        let client = crate::openai::OpenAiCompat::engine();
        let (models, _) = match client.list_models().await {
            Ok(found) => found,
            Err(e) => panic!("{e:?}\n{}", engine.log_text()),
        };
        assert!(models.iter().any(|m| m.name == name && m.size > 0));
        let status = engine.status();
        assert!(status.running && status.port.is_some());

        let url = engine.base_url().unwrap();
        let res: serde_json::Value = reqwest::Client::new()
            .post(format!("{url}/chat/completions"))
            .bearer_auth(engine.api_key())
            .json(&serde_json::json!({"model": name, "max_tokens": 4,
                "messages": [{"role": "user", "content": "hi"}]}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(res["choices"][0]["message"].is_object(), "{res}");
        let unauthorised = reqwest::Client::new()
            .get(format!("{url}/models"))
            .send()
            .await
            .unwrap();
        assert_eq!(unauthorised.status().as_u16(), 401);

        // Another server's "Compute error." must not stop this engine.
        let pid = *engine.pid.lock().unwrap();
        let elsewhere = crate::openai::OpenAiCompat::engine_at(always_refuses().await);
        let refused = elsewhere
            .chat_stream(
                "m",
                &[crate::ollama::ChatMessage::text("user", "hi")],
                None,
                &crate::context::GenParams::default(),
                &std::sync::atomic::AtomicBool::new(false),
                |_| Ok(()),
            )
            .await;
        assert!(refused.is_err());
        assert_eq!(engine.pid(), pid, "the running engine was stopped");

        engine.stop().await;
        assert!(!engine.status().running);
        let alive = std::process::Command::new("pgrep")
            .args(["-g", &pid.unwrap().to_string()])
            .output()
            .unwrap();
        assert!(
            alive.stdout.is_empty(),
            "router or a model instance outlived stop"
        );
    }
}
