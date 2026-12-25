//! The built-in image engine: a small Python helper (engine/server.py) on top
//! of mflux, installed into the app's own folder and started on demand.
//!
//! Layout under `<app data>/engine/`:
//! - `bin/uv`: pinned uv, taken from its PyPI wheel and checked by SHA-256
//! - `python/`, `cache/`: uv-managed CPython and uv's cache
//! - `venv/`: mflux and its dependencies, installed from a hash-locked list
//! - `server.py`, `requirements.lock`: written from this binary
//! - `models/<id>/`: see imagemodels.rs
//! - `out/`: results waiting to be copied into the chat's folder
//! - `logs/engine.log`: the helper's output (no prompts)
//! - `ready.json`: written only after a smoke test passes
//!
//! "Remove engine" deletes the one folder. MLX needs Apple silicon and
//! macOS 14, which is checked at run time so the code builds and is tested
//! on every target.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::Mutex;

use crate::imagemodels::{self, CatalogModel};

/// Bump when the lock file or the Python version changes, so an older
/// install is set up again. server.py alone is refreshed on each launch.
pub const ENGINE_VERSION: u32 = 1;
pub const PROTOCOL: u32 = 1;
/// Disk the engine takes while setting up: Python, the venv, and uv's
/// download cache (removed afterwards).
pub const ENGINE_DISK: u64 = 2_500_000_000;
const SERVER_PY: &str = include_str!("../engine/server.py");
const REQUIREMENTS: &str = include_str!("../engine/requirements.lock");
const PYTHON: &str = "3.12";
const UV_VERSION: &str = "0.13.15";
const UV_WHEEL: &str = "https://files.pythonhosted.org/packages/11/e6/4aa347863e6dfd61e834e529ea8b0d16e357cc798ced8af406cc13cb1f35/uv-0.13.15-py3-none-macosx_11_0_arm64.whl";
const UV_WHEEL_SHA256: &str = "ad07db18d9b73584fdd080232756121175c8444f09a1c2198c5652f5ff28a796";
const START_TIMEOUT: Duration = Duration::from_secs(60);
const LOAD_TIMEOUT: Duration = Duration::from_secs(300);
const JOB_TIMEOUT: Duration = Duration::from_secs(600);
const LOG_LIMIT: u64 = 5 * 1024 * 1024;

pub fn root(data_dir: &Path) -> PathBuf {
    data_dir.join("engine")
}

/// Why this Mac can't run the engine, or None when it can.
pub fn unsupported_reason(os: &str, arch: &str, macos: Option<&str>) -> Option<String> {
    if os != "macos" {
        return Some("The built-in image engine runs on macOS only.".into());
    }
    if arch != "aarch64" {
        return Some(
            "The built-in image engine needs an Apple-silicon Mac (M1 or later): MLX does not run on Intel."
                .into(),
        );
    }
    let major = macos
        .and_then(|v| v.split('.').next())
        .and_then(|m| m.trim().parse::<u32>().ok());
    match major {
        Some(m) if m >= 14 => None,
        Some(_) => Some(format!(
            "The built-in image engine needs macOS 14 or later; this Mac has {}.",
            macos.unwrap_or("an older version")
        )),
        None => Some("Could not tell which macOS this is.".into()),
    }
}

fn macos_version() -> Option<String> {
    let out = std::process::Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// This Mac's answer to [`unsupported_reason`].
pub fn this_mac_unsupported() -> Option<String> {
    let os = std::env::consts::OS;
    let version = if os == "macos" { macos_version() } else { None };
    unsupported_reason(os, std::env::consts::ARCH, version.as_deref())
}

pub fn ram_bytes() -> Option<u64> {
    let out = std::process::Command::new("sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReadyMarker {
    engine_version: u32,
    protocol: u32,
    #[serde(default)]
    mflux: Option<String>,
    #[serde(default)]
    python: Option<String>,
    at: String,
}

fn read_ready(root: &Path) -> Option<ReadyMarker> {
    let text = std::fs::read_to_string(root.join("ready.json")).ok()?;
    serde_json::from_str(&text).ok()
}

/// Installed, smoke-tested and current.
pub fn is_installed(root: &Path) -> bool {
    read_ready(root).is_some_and(|r| r.engine_version == ENGINE_VERSION && r.protocol == PROTOCOL)
}

/// Whether image_generate should be offered for this model: engine ready and
/// the model's files verified. Cheap: reads two marker files, starts nothing.
pub fn model_ready(data_dir: &Path, model_id: &str) -> bool {
    let root = root(data_dir);
    !model_id.is_empty()
        && imagemodels::find(model_id).is_some()
        && is_installed(&root)
        && imagemodels::is_installed(&root, model_id)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
pub enum SetupEvent {
    /// One stage of setup; `done`/`total` are bytes when known.
    #[serde(rename_all = "camelCase")]
    Step {
        label: String,
        done: Option<u64>,
        total: Option<u64>,
        bytes_per_sec: Option<u64>,
    },
    Finished,
}

fn step(label: &str) -> SetupEvent {
    SetupEvent::Step {
        label: label.into(),
        done: None,
        total: None,
        bytes_per_sec: None,
    }
}

async fn fetch_verified(
    http: &reqwest::Client,
    url: &str,
    sha256: &str,
    dest: &Path,
) -> Result<(), String> {
    let res = http
        .get(url)
        .timeout(Duration::from_secs(300))
        .send()
        .await
        .map_err(|e| format!("could not download {url}: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("{url} answered HTTP {}", res.status()));
    }
    let bytes = res
        .bytes()
        .await
        .map_err(|e| format!("download of {url} broke off: {e}"))?;
    let got = format!("{:x}", Sha256::digest(&bytes));
    if got != sha256 {
        return Err(format!(
            "{url} did not match its pinned checksum, so it was not used"
        ));
    }
    std::fs::write(dest, &bytes).map_err(|e| e.to_string())
}

/// Environment for every uv call, so nothing touches the user's own Python,
/// uv config or caches.
fn uv_env(root: &Path) -> Vec<(&'static str, PathBuf)> {
    vec![
        ("UV_PYTHON_INSTALL_DIR", root.join("python")),
        ("UV_CACHE_DIR", root.join("cache").join("uv")),
        ("UV_TOOL_DIR", root.join("cache").join("tools")),
        ("UV_NO_CONFIG", PathBuf::from("1")),
        // No UV_PYTHON_PREFERENCE: uv refuses it together with --managed-python.
    ]
}

/// Removes Python links in `bin_dir` (normally ~/.local/bin) that an older
/// setup made and that point into the engine folder. Leaves anything else
/// alone. Returns the names removed.
pub fn remove_stray_links(root: &Path, bin_dir: &Path) -> Vec<String> {
    let mut removed = Vec::new();
    let Ok(entries) = std::fs::read_dir(bin_dir) else {
        return removed;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("python") {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.file_type().is_symlink() {
            continue;
        }
        let Ok(target) = std::fs::read_link(&path) else {
            continue;
        };
        let target = if target.is_absolute() {
            target
        } else {
            bin_dir.join(target)
        };
        if target.starts_with(root) && std::fs::remove_file(&path).is_ok() {
            removed.push(name);
        }
    }
    removed
}

/// ~/.local/bin, where uv puts Python links by default.
pub fn user_bin_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("bin"))
}

/// The uv commands setup runs, in order (after uv itself is in place).
pub fn uv_commands(root: &Path) -> Vec<Vec<String>> {
    let s = |p: PathBuf| p.to_string_lossy().to_string();
    vec![
        // --no-bin: without it uv also links python3.12 into ~/.local/bin.
        vec![
            "python".into(),
            "install".into(),
            "--no-bin".into(),
            PYTHON.into(),
        ],
        vec![
            "venv".into(),
            "--python".into(),
            PYTHON.into(),
            "--managed-python".into(),
            "--clear".into(),
            s(root.join("venv")),
        ],
        vec![
            "pip".into(),
            "install".into(),
            "--python".into(),
            s(root.join("venv").join("bin").join("python")),
            "--require-hashes".into(),
            "--only-binary".into(),
            ":all:".into(),
            "-r".into(),
            s(root.join("requirements.lock")),
        ],
    ]
}

async fn run_logged(cmd: &mut tokio::process::Command, what: &str) -> Result<String, String> {
    let out = cmd
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|e| format!("could not run {what}: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: Vec<&str> = err.lines().rev().take(8).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        return Err(format!("{what} failed: {}", tail.join("\n")));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn write_support_files(root: &Path) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    std::fs::write(root.join("server.py"), SERVER_PY).map_err(|e| e.to_string())?;
    std::fs::write(root.join("requirements.lock"), REQUIREMENTS).map_err(|e| e.to_string())
}

/// Installs uv, Python and mflux into `root`, then checks that mflux imports.
/// Safe to run again: each step picks up where an earlier one stopped.
pub async fn install(
    http: &reqwest::Client,
    root: &Path,
    cancel: &AtomicBool,
    mut on_event: impl FnMut(SetupEvent),
) -> Result<(), String> {
    if let Some(reason) = this_mac_unsupported() {
        return Err(reason);
    }
    let _ = std::fs::remove_file(root.join("ready.json"));
    write_support_files(root)?;
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    let uv = bin.join("uv");
    if !uv.is_file() {
        on_event(step(&format!("Downloading uv {UV_VERSION}")));
        let wheel = root.join("cache").join("uv.whl");
        std::fs::create_dir_all(wheel.parent().unwrap_or(root)).map_err(|e| e.to_string())?;
        fetch_verified(http, UV_WHEEL, UV_WHEEL_SHA256, &wheel).await?;
        run_logged(
            tokio::process::Command::new("/usr/bin/unzip")
                .args(["-o", "-j", "-q"])
                .arg(&wheel)
                .arg(format!("uv-{UV_VERSION}.data/scripts/uv"))
                .arg("-d")
                .arg(&bin),
            "unzip",
        )
        .await?;
        let _ = std::fs::remove_file(&wheel);
        set_executable(&uv)?;
    }
    let labels = [
        "Installing Python",
        "Creating the engine's environment",
        "Installing image libraries (about 300 MB)",
    ];
    for (args, label) in uv_commands(root).iter().zip(labels) {
        if cancel.load(Ordering::Relaxed) {
            return Err(imagemodels_cancelled());
        }
        on_event(step(label));
        let mut cmd = tokio::process::Command::new(&uv);
        cmd.args(args).kill_on_drop(true);
        for (k, v) in uv_env(root) {
            cmd.env(k, v);
        }
        run_logged(&mut cmd, label).await?;
    }
    on_event(step("Checking it works"));
    let python = root.join("venv").join("bin").join("python");
    let out = run_logged(
        tokio::process::Command::new(&python)
            .arg("-I")
            .arg(root.join("server.py"))
            .arg("--check")
            .env("HF_HUB_OFFLINE", "1"),
        "the engine check",
    )
    .await?;
    let check: Value = out
        .lines()
        .last()
        .and_then(|l| serde_json::from_str(l).ok())
        .unwrap_or_default();
    if check["ok"] != json!(true) {
        return Err(format!("the engine check said: {}", out.trim()));
    }
    let marker = ReadyMarker {
        engine_version: ENGINE_VERSION,
        protocol: PROTOCOL,
        mflux: check["mflux"].as_str().map(str::to_string),
        python: check["python"].as_str().map(str::to_string),
        at: chrono::Utc::now().to_rfc3339(),
    };
    std::fs::write(
        root.join("ready.json"),
        serde_json::to_string(&marker).unwrap_or_default(),
    )
    .map_err(|e| e.to_string())?;
    // The downloaded wheels are installed now; give their space back.
    let _ = std::fs::remove_dir_all(root.join("cache").join("uv"));
    if let Some(bin) = user_bin_dir() {
        remove_stray_links(root, &bin);
    }
    Ok(())
}

/// Rewrites server.py when this build carries a different one, so a fix to
/// the helper alone doesn't need setup to run again.
pub fn refresh_server(root: &Path) -> Result<(), String> {
    let path = root.join("server.py");
    if std::fs::read_to_string(&path).ok().as_deref() != Some(SERVER_PY) {
        std::fs::write(&path, SERVER_PY).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn imagemodels_cancelled() -> String {
    "cancelled".into()
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> Result<(), String> {
    Ok(())
}

/// How to start the helper. The real one uses the engine's venv; tests use
/// the system python3 with `--fake`.
#[derive(Debug, Clone)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

impl Launch {
    pub fn for_root(root: &Path) -> Self {
        Self {
            program: root.join("venv").join("bin").join("python"),
            args: vec![
                "-I".into(),
                root.join("server.py").to_string_lossy().to_string(),
            ],
            env: vec![
                ("HF_HUB_OFFLINE".into(), "1".into()),
                (
                    "HF_HOME".into(),
                    root.join("cache").join("hf").to_string_lossy().to_string(),
                ),
                ("TOKENIZERS_PARALLELISM".into(), "false".into()),
            ],
        }
    }
}

struct Running {
    child: tokio::process::Child,
    port: u16,
    token: String,
    /// (model id, mode) currently in memory.
    loaded: Option<(String, String)>,
}

/// What Settings shows about the helper process.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessStatus {
    pub running: bool,
    pub busy: bool,
    pub loaded: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Default)]
struct Shared {
    busy: AtomicBool,
    cancel: AtomicBool,
    last_used: std::sync::Mutex<Option<Instant>>,
    loaded: std::sync::Mutex<Option<String>>,
    last_error: std::sync::Mutex<Option<String>>,
    crashes: std::sync::Mutex<Vec<Instant>>,
    reaper: AtomicBool,
    idle: std::sync::Mutex<Duration>,
    /// The child's pid, for killing it from the exit hook without the lock.
    pid: std::sync::Mutex<Option<u32>>,
    /// Port and token of the running helper, for cancel during a job.
    addr: std::sync::Mutex<Option<(u16, String)>>,
}

/// One image job for the helper.
#[derive(Debug, Clone)]
pub struct Job {
    pub model: CatalogModel,
    pub prompt: String,
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub seed: i64,
    /// For an edit: the staged source image.
    pub image_path: Option<PathBuf>,
}

/// What came back from the helper.
#[derive(Debug, Clone, PartialEq)]
pub struct Done {
    pub bytes: Vec<u8>,
    pub seed: i64,
    pub steps: u32,
    pub seconds: f64,
    pub load_seconds: f64,
    pub peak_bytes: u64,
}

/// Marks errors the way imagegen's `explain` reads them.
pub const SETUP: &str = "[setup] ";
pub const UNREACHABLE: &str = "[unreachable] ";

/// Starts, feeds and stops the helper process. Cheap to clone.
#[derive(Clone)]
pub struct ImageEngine {
    root: PathBuf,
    launch: Arc<std::sync::Mutex<Option<Launch>>>,
    http: reqwest::Client,
    running: Arc<Mutex<Option<Running>>>,
    shared: Arc<Shared>,
}

impl ImageEngine {
    pub fn new(data_dir: &Path) -> Self {
        let root = root(data_dir);
        let shared = Shared::default();
        *shared.idle.lock().unwrap() = Duration::from_secs(600);
        Self {
            launch: Arc::new(std::sync::Mutex::new(None)),
            root,
            http: reqwest::Client::builder()
                .no_proxy()
                .build()
                .unwrap_or_default(),
            running: Arc::new(Mutex::new(None)),
            shared: Arc::new(shared),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Replaces how the helper starts; for tests.
    #[cfg(test)]
    pub fn set_launch(&self, launch: Launch) {
        *self.launch.lock().unwrap() = Some(launch);
    }

    /// Why the helper can't run here. A custom launch (tests) is trusted.
    pub fn unsupported(&self) -> Option<String> {
        if self.launch.lock().unwrap().is_some() {
            return None;
        }
        this_mac_unsupported()
    }

    /// 0 means never stop for idleness.
    pub fn set_idle_minutes(&self, minutes: u32) {
        *self.shared.idle.lock().unwrap() = if minutes == 0 {
            Duration::MAX
        } else {
            Duration::from_secs(u64::from(minutes) * 60)
        };
    }

    #[cfg(test)]
    fn set_idle(&self, d: Duration) {
        *self.shared.idle.lock().unwrap() = d;
    }

    pub fn status(&self) -> ProcessStatus {
        ProcessStatus {
            running: self.shared.pid.lock().unwrap().is_some(),
            busy: self.shared.busy.load(Ordering::Relaxed),
            loaded: self.shared.loaded.lock().unwrap().clone(),
            last_error: self.shared.last_error.lock().unwrap().clone(),
        }
    }

    pub fn log_path(&self) -> PathBuf {
        self.root.join("logs").join("engine.log")
    }

    fn open_log(&self) -> Result<std::fs::File, String> {
        let path = self.log_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > LOG_LIMIT {
            let _ = std::fs::rename(path.with_extension("log.1"), path.with_extension("log.2"));
            let _ = std::fs::rename(&path, path.with_extension("log.1"));
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| e.to_string())
    }

    /// Notes an unexpected exit. Two within ten minutes stop automatic restarts.
    fn note_crash(&self, why: String) -> Result<(), String> {
        let mut crashes = self.shared.crashes.lock().unwrap();
        crashes.retain(|t| t.elapsed() < Duration::from_secs(600));
        crashes.push(Instant::now());
        *self.shared.last_error.lock().unwrap() = Some(why.clone());
        if crashes.len() >= 2 {
            return Err(format!(
                "{UNREACHABLE}the image engine stopped twice in ten minutes ({why}). Ask the user to open Settings → Images and choose Show log"
            ));
        }
        Ok(())
    }

    async fn spawn(&self) -> Result<Running, String> {
        let launch = self
            .launch
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| Launch::for_root(&self.root));
        if !launch.program.exists() && launch.program.is_absolute() {
            return Err(format!(
                "{SETUP}the built-in image engine isn't set up. Tell the user to open Settings → Images and press Set up"
            ));
        }
        std::fs::create_dir_all(self.root.join("out")).map_err(|e| e.to_string())?;
        if self.launch.lock().unwrap().is_none() {
            refresh_server(&self.root)?;
        }
        let log = self.open_log()?;
        let token = uuid::Uuid::new_v4().simple().to_string();
        let mut cmd = tokio::process::Command::new(&launch.program);
        cmd.args(&launch.args)
            .env("OH_ENGINE_TOKEN", &token)
            .env("OH_PARENT_PID", std::process::id().to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(log))
            .kill_on_drop(true);
        for (k, v) in &launch.env {
            cmd.env(k, v);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("{UNREACHABLE}could not start the image engine: {e}"))?;
        let stdout = child.stdout.take().ok_or("no stdout from the engine")?;
        let mut lines = BufReader::new(stdout).lines();
        let first = tokio::time::timeout(START_TIMEOUT, lines.next_line()).await;
        let port = match first {
            Ok(Ok(Some(line))) => serde_json::from_str::<Value>(&line)
                .ok()
                .filter(|v| v["event"] == "listening" && v["protocol"] == PROTOCOL)
                .and_then(|v| v["port"].as_u64())
                .and_then(|p| u16::try_from(p).ok()),
            _ => None,
        };
        let Some(port) = port else {
            let _ = child.kill().await;
            return Err(format!(
                "{UNREACHABLE}the image engine did not start; its log is at {}",
                self.log_path().display()
            ));
        };
        // Anything else it prints goes to the log.
        let log_path = self.log_path();
        tokio::spawn(async move {
            use std::io::Write;
            while let Ok(Some(line)) = lines.next_line().await {
                if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&log_path) {
                    let _ = writeln!(f, "{line}");
                }
            }
        });
        *self.shared.pid.lock().unwrap() = child.id();
        *self.shared.addr.lock().unwrap() = Some((port, token.clone()));
        self.start_reaper();
        Ok(Running {
            child,
            port,
            token,
            loaded: None,
        })
    }

    /// Stops the helper after the idle time passes with no job.
    fn start_reaper(&self) {
        if self.shared.reaper.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = self.clone();
        tokio::spawn(async move {
            loop {
                let idle = *me.shared.idle.lock().unwrap();
                let tick = (idle / 4).clamp(Duration::from_millis(50), Duration::from_secs(15));
                tokio::time::sleep(tick).await;
                let last = *me.shared.last_used.lock().unwrap();
                if me.shared.busy.load(Ordering::Relaxed) {
                    continue;
                }
                if last.is_some_and(|t| t.elapsed() >= idle) {
                    me.stop().await;
                }
                if me.shared.pid.lock().unwrap().is_none() {
                    me.shared.reaper.store(false, Ordering::SeqCst);
                    return;
                }
            }
        });
    }

    fn url(r: &Running, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", r.port)
    }

    /// A running helper, started if needed. Notices one that died.
    async fn ensure(&self, slot: &mut Option<Running>) -> Result<(), String> {
        if let Some(r) = slot.as_mut() {
            match r.child.try_wait() {
                Ok(None) => return Ok(()),
                Ok(Some(status)) => {
                    *slot = None;
                    self.clear_pid();
                    self.note_crash(format!("exit status {status}"))?;
                }
                Err(e) => {
                    *slot = None;
                    self.clear_pid();
                    self.note_crash(e.to_string())?;
                }
            }
        }
        *slot = Some(self.spawn().await?);
        Ok(())
    }

    fn clear_pid(&self) {
        *self.shared.pid.lock().unwrap() = None;
        *self.shared.addr.lock().unwrap() = None;
        *self.shared.loaded.lock().unwrap() = None;
    }

    async fn load(&self, r: &mut Running, model: &CatalogModel, mode: &str) -> Result<f64, String> {
        let key = (model.id.clone(), mode.to_string());
        if r.loaded.as_ref() == Some(&key) {
            return Ok(0.0);
        }
        let dir = imagemodels::model_dir(&self.root, &model.id);
        let res = self
            .http
            .post(Self::url(r, "/load"))
            .bearer_auth(&r.token)
            .timeout(LOAD_TIMEOUT)
            .json(&json!({
                "modelId": model.id,
                "family": model.family,
                "path": dir.to_string_lossy(),
                "mode": mode,
            }))
            .send()
            .await
            .map_err(|e| format!("{UNREACHABLE}the image engine did not answer: {e}"))?;
        let status = res.status().as_u16();
        let body: Value = res.json().await.unwrap_or_default();
        match status {
            200 => {
                r.loaded = Some(key);
                *self.shared.loaded.lock().unwrap() = Some(model.label());
                Ok(body["loadSeconds"].as_f64().unwrap_or(0.0))
            }
            507 => Err(format!(
                "{SETUP}{} does not fit in this Mac's memory. Suggest a smaller model in Settings → Images, or closing other apps",
                model.label()
            )),
            _ => Err(format!(
                "the image engine could not load {}: {}",
                model.label(),
                body["detail"].as_str().unwrap_or("no reason given")
            )),
        }
    }

    /// Runs one job: starts the helper if needed, loads the model, streams
    /// steps to `on_step`, and returns the image bytes. Jobs queue on the lock.
    pub async fn generate(
        &self,
        job: &Job,
        mut on_step: impl FnMut(u32, u32),
    ) -> Result<Done, String> {
        let mut slot = self.running.lock().await;
        self.shared.busy.store(true, Ordering::Relaxed);
        self.shared.cancel.store(false, Ordering::Relaxed);
        let result = self.generate_locked(&mut slot, job, &mut on_step).await;
        self.shared.busy.store(false, Ordering::Relaxed);
        *self.shared.last_used.lock().unwrap() = Some(Instant::now());
        if let Err(err) = &result {
            *self.shared.last_error.lock().unwrap() = Some(err.clone());
        } else {
            *self.shared.last_error.lock().unwrap() = None;
        }
        result
    }

    async fn generate_locked(
        &self,
        slot: &mut Option<Running>,
        job: &Job,
        on_step: &mut impl FnMut(u32, u32),
    ) -> Result<Done, String> {
        // One restart if the helper died mid-way, then give up.
        let mut attempt = 0;
        loop {
            attempt += 1;
            self.ensure(slot).await?;
            let r = slot.as_mut().ok_or("the image engine is not running")?;
            match self.generate_once(r, job, on_step).await {
                Err(err) if err.starts_with(UNREACHABLE) => {
                    if let Some(mut dead) = slot.take() {
                        let _ = dead.child.kill().await;
                    }
                    self.clear_pid();
                    self.note_crash(err.trim_start_matches(UNREACHABLE).to_string())?;
                    if attempt >= 2 {
                        return Err(err);
                    }
                }
                other => return other,
            }
        }
    }

    async fn generate_once(
        &self,
        r: &mut Running,
        job: &Job,
        on_step: &mut impl FnMut(u32, u32),
    ) -> Result<Done, String> {
        let mode = if job.image_path.is_some() {
            "edit"
        } else {
            "create"
        };
        let load_seconds = self.load(r, &job.model, mode).await?;
        let out = self
            .root
            .join("out")
            .join(format!("{}.png", uuid::Uuid::new_v4().simple()));
        let mut body = json!({
            "prompt": job.prompt,
            "width": job.width,
            "height": job.height,
            "steps": job.steps,
            "seed": job.seed,
            "outPath": out.to_string_lossy(),
        });
        if let Some(p) = &job.image_path {
            body["imagePath"] = json!(p.to_string_lossy());
        }
        let res = self
            .http
            .post(Self::url(r, "/generate"))
            .bearer_auth(&r.token)
            .timeout(JOB_TIMEOUT)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("{UNREACHABLE}the image engine did not answer: {e}"))?;
        if !res.status().is_success() {
            return Err(format!("the image engine answered HTTP {}", res.status()));
        }
        let mut stream = res.bytes_stream();
        let mut buf = Vec::new();
        let mut done: Option<Value> = None;
        let mut failure: Option<Value> = None;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk
                .map_err(|e| format!("{UNREACHABLE}the image engine stopped mid-image: {e}"))?;
            buf.extend_from_slice(&chunk);
            while let Some(nl) = buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = buf.drain(..=nl).collect();
                let Ok(event) = serde_json::from_slice::<Value>(&line) else {
                    continue;
                };
                match event["event"].as_str() {
                    Some("step") => on_step(
                        event["i"].as_u64().unwrap_or(0) as u32,
                        event["n"].as_u64().unwrap_or(0) as u32,
                    ),
                    Some("done") => done = Some(event),
                    Some("error") => failure = Some(event),
                    _ => {}
                }
            }
        }
        if let Some(f) = failure {
            let _ = std::fs::remove_file(&out);
            return Err(match f["kind"].as_str() {
                Some("oom") => format!(
                    "{SETUP}{} ran out of memory at {}×{}. Try 1024×1024 or smaller, or a smaller model in Settings → Images",
                    job.model.label(),
                    job.width,
                    job.height
                ),
                Some("cancelled") => "the image was stopped before it finished".into(),
                _ => format!(
                    "the image engine failed: {}",
                    f["detail"].as_str().unwrap_or("no reason given")
                ),
            });
        }
        let Some(done) = done else {
            return Err(format!(
                "{UNREACHABLE}the image engine stopped before finishing the image"
            ));
        };
        let bytes = std::fs::read(&out).map_err(|e| format!("could not read the result: {e}"))?;
        let _ = std::fs::remove_file(&out);
        Ok(Done {
            bytes,
            seed: done["seed"].as_i64().unwrap_or(job.seed),
            steps: done["steps"].as_u64().unwrap_or(u64::from(job.steps)) as u32,
            seconds: done["seconds"].as_f64().unwrap_or(0.0) + load_seconds,
            load_seconds,
            peak_bytes: done["peakBytes"].as_u64().unwrap_or(0),
        })
    }

    /// Asks the running job to stop at its next step.
    pub async fn cancel(&self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
        // The job holds the lock, so read the address from the side.
        let port_token = self.shared.addr.lock().unwrap().clone();
        if let Some((port, token)) = port_token {
            let _ = self
                .http
                .post(format!("http://127.0.0.1:{port}/cancel"))
                .bearer_auth(token)
                .timeout(Duration::from_secs(5))
                .send()
                .await;
        }
    }

    /// Stops the helper, politely first. Frees all of its memory.
    pub async fn stop(&self) {
        let mut slot = self.running.lock().await;
        if let Some(mut r) = slot.take() {
            let _ = self
                .http
                .post(Self::url(&r, "/shutdown"))
                .bearer_auth(&r.token)
                .timeout(Duration::from_secs(3))
                .send()
                .await;
            if tokio::time::timeout(Duration::from_secs(3), r.child.wait())
                .await
                .is_err()
            {
                let _ = r.child.kill().await;
            }
        }
        self.clear_pid();
    }

    /// For the app's exit hook: kills the helper without waiting on locks.
    pub fn kill_now(&self) {
        if let Some(pid) = self.shared.pid.lock().unwrap().take() {
            let _ = std::process::Command::new("kill")
                .arg(pid.to_string())
                .status();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("oh-engine-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn fake_launch(root: &Path, extra_env: &[(&str, &str)]) -> Launch {
        std::fs::create_dir_all(root).unwrap();
        std::fs::write(root.join("server.py"), SERVER_PY).unwrap();
        Launch {
            program: PathBuf::from("python3"),
            args: vec![
                "-I".into(),
                root.join("server.py").to_string_lossy().to_string(),
                "--fake".into(),
            ],
            env: extra_env
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        }
    }

    /// Writes the markers an installed engine and model leave behind.
    pub(crate) fn mark_ready(root: &Path, model_id: &str) {
        let dir = imagemodels::model_dir(root, model_id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("complete.json"), "{}").unwrap();
        let marker = ReadyMarker {
            engine_version: ENGINE_VERSION,
            protocol: PROTOCOL,
            mflux: None,
            python: None,
            at: String::new(),
        };
        std::fs::write(
            root.join("ready.json"),
            serde_json::to_string(&marker).unwrap(),
        )
        .unwrap();
    }

    pub(crate) fn job(width: u32, height: u32) -> Job {
        Job {
            model: imagemodels::find("flux2-klein-4b-q4").unwrap(),
            prompt: "a red fox".into(),
            width,
            height,
            steps: 3,
            seed: 42,
            image_path: None,
        }
    }

    #[test]
    fn knows_which_macs_can_run_it() {
        assert!(unsupported_reason("macos", "aarch64", Some("15.2")).is_none());
        assert!(unsupported_reason("macos", "aarch64", Some("14.0")).is_none());
        assert!(
            unsupported_reason("macos", "aarch64", Some("13.6.1"))
                .unwrap()
                .contains("macOS 14")
        );
        assert!(
            unsupported_reason("macos", "x86_64", Some("15.0"))
                .unwrap()
                .contains("Apple-silicon")
        );
        assert!(unsupported_reason("linux", "x86_64", None).is_some());
        assert!(unsupported_reason("macos", "aarch64", None).is_some());
    }

    #[test]
    fn setup_runs_only_pinned_hash_checked_steps() {
        let root = Path::new("/tmp/engine");
        let cmds = uv_commands(root);
        assert_eq!(cmds[0], ["python", "install", "--no-bin", PYTHON]);
        assert!(cmds[1].contains(&"--managed-python".to_string()));
        let pip = &cmds[2];
        assert!(pip.contains(&"--require-hashes".to_string()));
        assert!(pip.contains(&"/tmp/engine/venv/bin/python".to_string()));
        let env = uv_env(root);
        assert!(
            env.iter()
                .all(|(_, v)| !v.starts_with(std::env::var("HOME").unwrap_or("/x".into())))
        );

        // uv refuses --managed-python next to a python preference (seen on a real Mac).
        let flagged = cmds.iter().flatten().any(|a| a == "--managed-python");
        assert!(!(flagged && env.iter().any(|(k, _)| *k == "UV_PYTHON_PREFERENCE")));
        assert!(REQUIREMENTS.contains("mflux==0.24.0"));
        assert!(REQUIREMENTS.contains("--hash=sha256:"));
        assert!(UV_WHEEL.contains(UV_VERSION) && UV_WHEEL_SHA256.len() == 64);
    }

    #[test]
    fn refreshes_an_older_server_py() {
        let tmp = TempDir::new();
        std::fs::write(tmp.0.join("server.py"), "old").unwrap();
        refresh_server(&tmp.0).unwrap();
        assert_eq!(
            std::fs::read_to_string(tmp.0.join("server.py")).unwrap(),
            SERVER_PY
        );
    }

    #[cfg(unix)]
    #[test]
    fn removes_only_links_into_the_engine() {
        let tmp = TempDir::new();
        let root = tmp.0.join("engine");
        let bin = tmp.0.join("bin");
        let other = tmp.0.join("elsewhere");
        for d in [&root, &bin, &other] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(root.join("py"), "").unwrap();
        std::fs::write(other.join("py"), "").unwrap();
        std::os::unix::fs::symlink(root.join("py"), bin.join("python3.12")).unwrap();
        std::os::unix::fs::symlink(other.join("py"), bin.join("python3")).unwrap();
        std::os::unix::fs::symlink(root.join("py"), bin.join("ruff")).unwrap();
        std::fs::write(bin.join("python"), "").unwrap();
        assert_eq!(remove_stray_links(&root, &bin), ["python3.12"]);
        assert!(std::fs::symlink_metadata(bin.join("python3")).is_ok());
        assert!(std::fs::symlink_metadata(bin.join("ruff")).is_ok());
        assert!(bin.join("python").exists());
        assert!(remove_stray_links(&root, &tmp.0.join("missing")).is_empty());
    }

    #[test]
    fn ready_marker_gates_the_tools() {
        let tmp = TempDir::new();
        let data = &tmp.0;
        assert!(!model_ready(data, "flux2-klein-4b-q4"));
        let root = root(data);
        std::fs::create_dir_all(imagemodels::model_dir(&root, "flux2-klein-4b-q4")).unwrap();
        std::fs::write(
            imagemodels::model_dir(&root, "flux2-klein-4b-q4").join("complete.json"),
            "{}",
        )
        .unwrap();
        assert!(!model_ready(data, "flux2-klein-4b-q4"), "engine not set up");
        let marker = ReadyMarker {
            engine_version: ENGINE_VERSION,
            protocol: PROTOCOL,
            mflux: None,
            python: None,
            at: String::new(),
        };
        std::fs::write(
            root.join("ready.json"),
            serde_json::to_string(&marker).unwrap(),
        )
        .unwrap();
        assert!(model_ready(data, "flux2-klein-4b-q4"));
        assert!(!model_ready(data, "z-image-turbo-q4"), "not downloaded");
        assert!(!model_ready(data, "nope"));
        let old = ReadyMarker {
            engine_version: ENGINE_VERSION + 1,
            ..marker
        };
        std::fs::write(
            root.join("ready.json"),
            serde_json::to_string(&old).unwrap(),
        )
        .unwrap();
        assert!(!model_ready(data, "flux2-klein-4b-q4"), "other version");
    }

    #[tokio::test]
    async fn generates_through_the_fake_helper_and_stops_when_idle() {
        let tmp = TempDir::new();
        let engine = ImageEngine::new(&tmp.0);
        engine.set_launch(fake_launch(engine.root(), &[]));
        engine.set_idle(Duration::from_millis(1500));
        let mut steps = Vec::new();
        let done = engine
            .generate(&job(64, 48), |i, n| steps.push((i, n)))
            .await
            .unwrap();
        assert_eq!(steps, vec![(1, 3), (2, 3), (3, 3)]);
        assert_eq!(crate::imagegen::dimensions(&done.bytes), Some((64, 48)));
        assert_eq!((done.seed, done.steps, done.peak_bytes), (42, 3, 123456789));
        let status = engine.status();
        assert!(status.running);
        assert_eq!(status.loaded.as_deref(), Some("FLUX.2 Klein 4B q4"));
        // The scratch file is gone once the bytes are read.
        let left: Vec<_> = std::fs::read_dir(engine.root().join("out"))
            .unwrap()
            .collect();
        assert!(left.is_empty());
        // A second image reuses the loaded model.
        engine.generate(&job(32, 32), |_, _| {}).await.unwrap();
        // Idle: the reaper stops it.
        for _ in 0..60 {
            if !engine.status().running {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(!engine.status().running, "stopped after the idle time");
        // And it starts again on demand.
        engine.generate(&job(16, 16), |_, _| {}).await.unwrap();
        engine.stop().await;
        assert!(!engine.status().running);
    }

    #[tokio::test]
    async fn reports_out_of_memory_as_setup_and_gives_up_after_two_crashes() {
        let tmp = TempDir::new();
        let engine = ImageEngine::new(&tmp.0);
        engine.set_launch(fake_launch(engine.root(), &[("OH_FAKE_FAIL", "oom")]));
        let err = engine
            .generate(&job(2048, 2048), |_, _| {})
            .await
            .unwrap_err();
        assert!(
            err.starts_with(SETUP) && err.contains("out of memory at 2048×2048"),
            "{err}"
        );
        engine.stop().await;

        engine.set_launch(fake_launch(engine.root(), &[("OH_FAKE_FAIL", "crash")]));
        let err = engine.generate(&job(64, 64), |_, _| {}).await.unwrap_err();
        assert!(err.contains("stopped twice"), "{err}");
        assert!(!engine.status().running);
    }

    #[tokio::test]
    async fn a_missing_engine_is_a_setup_error() {
        let tmp = TempDir::new();
        let engine = ImageEngine::new(&tmp.0);
        let err = engine.generate(&job(64, 64), |_, _| {}).await.unwrap_err();
        assert!(err.starts_with(SETUP) && err.contains("Set up"), "{err}");
    }

    async fn start_fake_helper(
        root: &Path,
        extra_env: &[(&str, &str)],
    ) -> (tokio::process::Child, u16, String) {
        std::fs::create_dir_all(root).unwrap();
        std::fs::write(root.join("server.py"), SERVER_PY).unwrap();
        let token = "test-token".to_string();
        let mut cmd = tokio::process::Command::new("python3");
        cmd.arg("-I")
            .arg(root.join("server.py"))
            .arg("--fake")
            .env("OH_ENGINE_TOKEN", &token)
            .env("OH_PARENT_PID", std::process::id().to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        for (k, v) in extra_env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().expect("start fake image engine");
        let stdout = child.stdout.take().expect("fake engine stdout");
        let mut lines = BufReader::new(stdout).lines();
        // Python can take a while to start on a busy Mac runner.
        let line = tokio::time::timeout(Duration::from_secs(30), lines.next_line())
            .await
            .expect("fake engine start timeout")
            .expect("fake engine stdout read")
            .expect("fake engine listening line");
        let port = serde_json::from_str::<Value>(&line)
            .ok()
            .and_then(|v| v["port"].as_u64())
            .and_then(|p| u16::try_from(p).ok())
            .expect("fake engine port");
        (child, port, token)
    }

    fn fake_http() -> reqwest::Client {
        reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap_or_default()
    }

    #[tokio::test]
    async fn generate_right_after_load_is_not_busy() {
        let tmp = TempDir::new();
        let (mut child, port, token) = start_fake_helper(&tmp.0, &[]).await;
        let http = fake_http();
        let base = format!("http://127.0.0.1:{port}");
        let out = tmp.0.join("out.png");
        for round in 0..20 {
            let load = http
                .post(format!("{base}/load"))
                .bearer_auth(&token)
                .json(&json!({
                    "modelId": "flux2-klein-4b-q4",
                    "family": "flux2-klein-4b",
                    "path": tmp.0.to_string_lossy(),
                    "mode": "create",
                }))
                .send()
                .await
                .unwrap();
            assert_eq!(load.status().as_u16(), 200, "load round {round}");
            let generate = http
                .post(format!("{base}/generate"))
                .bearer_auth(&token)
                .json(&json!({
                    "prompt": "a red fox",
                    "width": 16,
                    "height": 16,
                    "steps": 1,
                    "seed": 42,
                    "outPath": out.to_string_lossy(),
                }))
                .send()
                .await
                .unwrap();
            assert_eq!(
                generate.status().as_u16(),
                200,
                "generate round {round} after load"
            );
            let body = generate.text().await.unwrap();
            assert!(
                body.contains("\"event\": \"done\"") || body.contains("\"event\":\"done\""),
                "{body}"
            );
        }
        let _ = child.kill().await;
    }

    #[tokio::test]
    async fn a_second_job_is_busy_while_one_runs() {
        let tmp = TempDir::new();
        let (mut child, port, token) =
            start_fake_helper(&tmp.0, &[("OH_FAKE_STEP_SECONDS", "0.3")]).await;
        let http = fake_http();
        let base = format!("http://127.0.0.1:{port}");
        let load = http
            .post(format!("{base}/load"))
            .bearer_auth(&token)
            .json(&json!({
                "modelId": "flux2-klein-4b-q4",
                "family": "flux2-klein-4b",
                "path": tmp.0.to_string_lossy(),
                "mode": "create",
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(load.status().as_u16(), 200);
        let out = tmp.0.join("slow.png");
        let generate = http
            .post(format!("{base}/generate"))
            .bearer_auth(&token)
            .json(&json!({
                "prompt": "a red fox",
                "width": 16,
                "height": 16,
                "steps": 20,
                "seed": 42,
                "outPath": out.to_string_lossy(),
            }))
            .send();
        let first = tokio::spawn(generate);
        let wait_started = Instant::now();
        loop {
            let health = http
                .get(format!("{base}/health"))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap();
            let body: Value = health.json().await.unwrap();
            if body["busy"] == json!(true) {
                break;
            }
            assert!(
                wait_started.elapsed() < Duration::from_secs(3),
                "first generate never became busy"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let busy = http
            .post(format!("{base}/generate"))
            .bearer_auth(&token)
            .json(&json!({
                "prompt": "a red fox",
                "width": 16,
                "height": 16,
                "steps": 1,
                "seed": 7,
                "outPath": tmp.0.join("busy.png").to_string_lossy(),
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(busy.status().as_u16(), 409);
        let body: Value = busy.json().await.unwrap();
        assert_eq!(body["error"], "busy");
        let _ = http
            .post(format!("{base}/cancel"))
            .bearer_auth(&token)
            .send()
            .await;
        let first = first.await.unwrap().unwrap();
        assert_eq!(first.status().as_u16(), 200);
        let _ = child.kill().await;
    }

    #[tokio::test]
    async fn cancel_stops_a_running_image() {
        let tmp = TempDir::new();
        let engine = ImageEngine::new(&tmp.0);
        engine.set_launch(fake_launch(
            engine.root(),
            &[("OH_FAKE_STEP_SECONDS", "0.2")],
        ));
        let mut long = job(16, 16);
        long.steps = 40;
        let running = Arc::new(AtomicBool::new(false));
        let seen = running.clone();
        let e2 = engine.clone();
        let canceller = tokio::spawn(async move {
            let wait_started = Instant::now();
            while !seen.load(Ordering::Relaxed) {
                if wait_started.elapsed() > Duration::from_secs(5) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            tokio::time::sleep(Duration::from_millis(400)).await;
            e2.cancel().await;
        });
        let started = Instant::now();
        let err = engine
            .generate(&long, |_, _| {
                running.store(true, Ordering::Relaxed);
            })
            .await
            .unwrap_err();
        canceller.await.unwrap();
        assert!(err.contains("stopped before it finished"), "{err}");
        assert!(started.elapsed() < Duration::from_secs(6));
        engine.stop().await;
    }

    #[tokio::test]
    async fn kill_now_leaves_no_helper_behind() {
        let tmp = TempDir::new();
        let engine = ImageEngine::new(&tmp.0);
        engine.set_launch(fake_launch(engine.root(), &[]));
        engine.generate(&job(16, 16), |_, _| {}).await.unwrap();
        let pid = engine.shared.pid.lock().unwrap().unwrap();
        engine.kill_now();
        let mut alive = true;
        for _ in 0..50 {
            alive = std::process::Command::new("kill")
                .args(["-0", &pid.to_string()])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !alive {
                break;
            }
            // Reap it so it doesn't linger as a zombie.
            if let Ok(mut slot) = engine.running.try_lock()
                && let Some(r) = slot.as_mut()
            {
                let _ = r.child.try_wait();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(!alive, "helper {pid} still running");
    }
}
