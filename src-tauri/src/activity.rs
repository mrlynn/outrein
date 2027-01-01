//! What Outrein is doing right now, in one list.
//!
//! Work starts in many places: a chat, a Goal, Ratchet, Sleep, a test, a
//! download, a command in a terminal. Most of it already keeps its own state,
//! and [`now`] reads that. Anything that doesn't is announced with [`begin`],
//! which keeps it listed until the returned [`Job`] is dropped.
//!
//! The app keeps its own jobs in memory. A command in a terminal
//! ([`in_terminal`]) writes each one to `<data>/activity/<id>.json` instead,
//! so the app can show it, and holds a lock on `<id>.lock` while it goes on.
//! The system lets go of the lock even after a crash, so a file whose lock is
//! free belongs to work that is over, and the reader clears it away. Asking a
//! terminal job to stop leaves an `<id>.stop` file, which the job looks for.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::AppState;

/// Set for the processes a job starts. They are part of it, so they don't
/// list themselves.
const INSIDE_ENV: &str = "OUTREIN_INSIDE_JOB";
/// How often a job in a terminal writes its progress.
const WRITE_EVERY: Duration = Duration::from_millis(500);
/// How often it looks whether someone asked it to stop.
const STOP_CHECK: Duration = Duration::from_millis(500);

/// What kind of work it is. The window picks the icon and the page from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Chat,
    /// A guided recipe run. It is a chat underneath, listed apart so Activity can filter it.
    Recipe,
    Goal,
    Ratchet,
    Sleep,
    Call,
    /// A model on its way to this Mac.
    Download,
    /// The same, for the models that make images.
    ImageDownload,
    /// The same, for the models that listen to calls.
    ListenDownload,
    Kits,
    Probes,
    Lab,
    Bakeoff,
    Recall,
    Prove,
    Fitness,
    Index,
    /// Ratchet's Measure Now.
    Measure,
    /// Pip answering or planning on a project's page.
    Project,
    QuickAsk,
    /// A step in Runs, tried again with changes.
    Replay,
    /// Making, checking or restoring a backup.
    Backup,
    /// Bringing chats in from a ChatGPT or Claude export.
    Import,
    /// An assistant clearing the inbox (jobs.rs).
    Assistant,
    /// Writing the notes of a call (listen/scribe.rs).
    Notes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Running,
    /// It can't go on until the person answers.
    Waiting,
    Stopping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Unit {
    Steps,
    Bytes,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    /// What it is on at the moment.
    pub detail: String,
    pub model: Option<String>,
    pub project_id: Option<String>,
    pub chat_id: Option<String>,
    /// Unix milliseconds.
    pub started_at: Option<i64>,
    pub done: Option<u64>,
    pub total: Option<u64>,
    pub unit: Unit,
    pub state: State,
    /// Started by a command in a terminal, not in the window.
    pub terminal: bool,
    pub can_stop: bool,
    /// The waiting tool, folder, branch or app ask, when one can be answered here.
    #[serde(default)]
    pub ask_id: Option<String>,
}

impl View {
    pub(crate) fn new(id: impl Into<String>, kind: Kind, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind,
            title: title.into(),
            detail: String::new(),
            model: None,
            project_id: None,
            chat_id: None,
            started_at: None,
            done: None,
            total: None,
            unit: Unit::Steps,
            state: State::Running,
            terminal: false,
            can_stop: false,
            ask_id: None,
        }
    }
}

type Stop = Arc<dyn Fn() + Send + Sync>;

struct Entry {
    view: View,
    stop: Option<Stop>,
    file: Option<JobFile>,
    /// Set when its [`Job`] is dropped. A reader may still hold the entry.
    ended: bool,
}

type Shared = Arc<Mutex<Entry>>;

/// The jobs of this process, oldest first.
fn jobs() -> &'static Mutex<Vec<Weak<Mutex<Entry>>>> {
    static JOBS: Mutex<Vec<Weak<Mutex<Entry>>>> = Mutex::new(Vec::new());
    &JOBS
}

fn live() -> Vec<Shared> {
    let mut all = jobs().lock().unwrap();
    all.retain(|j| j.strong_count() > 0);
    all.iter()
        .filter_map(Weak::upgrade)
        .filter(|j| !j.lock().unwrap().ended)
        .collect()
}

/// Where a command in a terminal writes its jobs. Unset in the app.
static TERMINAL: OnceLock<Option<PathBuf>> = OnceLock::new();

/// This process is a command in a terminal using `data_dir`. Call it before
/// any thread starts, because it marks the environment for child processes.
pub fn in_terminal(data_dir: &Path) {
    let inside = std::env::var_os(INSIDE_ENV).is_some();
    let _ = TERMINAL.set((!inside).then(|| dir(data_dir)));
    mark_children();
}

/// Whether this process is a command in a terminal.
pub fn is_terminal() -> bool {
    TERMINAL.get().is_some()
}

/// Tells every process started from here that it is part of a job. Call it
/// before any thread starts.
pub fn mark_children() {
    // SAFETY: the callers are single-threaded at this point.
    unsafe { std::env::set_var(INSIDE_ENV, "1") };
}

/// Work that is listed until this is dropped.
pub struct Job(Shared);

/// Lists a job. Fill in what is known about it with the methods on [`Job`].
pub fn begin(kind: Kind, title: impl Into<String>) -> Job {
    let mut view = View::new(uuid::Uuid::new_v4().to_string(), kind, title);
    view.started_at = Some(chrono::Utc::now().timestamp_millis());
    let file = match TERMINAL.get() {
        Some(Some(dir)) => {
            view.terminal = true;
            JobFile::create(dir, &view)
        }
        _ => None,
    };
    let job = Job(Arc::new(Mutex::new(Entry {
        view,
        stop: None,
        file,
        ended: false,
    })));
    jobs().lock().unwrap().push(Arc::downgrade(&job.0));
    job
}

/// A turn of a chat in a terminal, which the window can't know about. `None`
/// in the app, whose window reports its chats, and inside another job.
pub fn terminal_turn(
    state: &AppState,
    chat: &str,
    model: &str,
    cancel: &Arc<AtomicBool>,
) -> Option<Job> {
    if !matches!(TERMINAL.get(), Some(Some(_))) || !live().is_empty() {
        return None;
    }
    let title = crate::db::conversation_title_model(&state.db.lock().unwrap(), chat)
        .ok()
        .flatten()
        .map(|(title, _)| title)
        .unwrap_or_else(|| "Chat".into());
    Some(
        begin(Kind::Chat, title)
            .chat(chat)
            .model(model)
            .stop_flag(cancel.clone()),
    )
}

impl Drop for Job {
    fn drop(&mut self) {
        let mut e = self.0.lock().unwrap_or_else(|p| p.into_inner());
        e.ended = true;
        e.file = None;
    }
}

impl Job {
    fn set(&self, f: impl FnOnce(&mut View)) {
        let mut e = self.0.lock().unwrap();
        f(&mut e.view);
        let Entry { view, file, .. } = &mut *e;
        if let Some(file) = file {
            file.write(view, false);
        }
    }

    pub fn model(self, key: &str) -> Self {
        self.set(|v| v.model = Some(key.into()));
        self
    }

    pub fn project(self, id: &str) -> Self {
        self.set(|v| v.project_id = Some(id.into()));
        self
    }

    pub fn chat(self, id: &str) -> Self {
        self.set(|v| v.chat_id = Some(id.into()));
        self
    }

    /// How to stop it. Without this the window offers no Stop.
    pub fn stop_with(self, stop: impl Fn() + Send + Sync + 'static) -> Self {
        {
            let mut e = self.0.lock().unwrap();
            e.stop = Some(Arc::new(stop));
            e.view.can_stop = true;
            let Entry { view, file, .. } = &mut *e;
            if let Some(file) = file {
                file.write(view, true);
                watch_for_stop(Arc::downgrade(&self.0), file.path("stop"));
            }
        }
        self
    }

    /// Stops when `flag` is set, as most of the long jobs do.
    pub fn stop_flag(self, flag: Arc<AtomicBool>) -> Self {
        self.stop_with(move || flag.store(true, Ordering::SeqCst))
    }

    /// What it is on now.
    pub fn detail(&self, text: impl Into<String>) {
        self.set(|v| v.detail = text.into());
    }

    /// The model it is on now, for work that goes through several.
    pub fn on_model(&self, key: &str) {
        self.set(|v| v.model = Some(key.into()));
    }

    pub fn progress(&self, done: u64, total: u64) {
        self.set(|v| (v.done, v.total) = (Some(done), Some(total)));
    }

    pub fn bytes(&self, done: u64, total: u64) {
        self.set(|v| {
            (v.done, v.total) = (Some(done), Some(total));
            v.unit = Unit::Bytes;
        });
    }

    /// The id Running now and Activity use for this job.
    pub fn id(&self) -> String {
        self.0.lock().unwrap().view.id.clone()
    }
}

/// Presses Stop on one of this process's jobs, as [`stop`] does.
#[cfg(test)]
pub(crate) fn press(id: &str) -> bool {
    live()
        .iter()
        .find(|j| j.lock().unwrap().view.id == id)
        .is_some_and(press_stop)
}

fn press_stop(job: &Shared) -> bool {
    let stop = {
        let mut e = job.lock().unwrap();
        let Some(stop) = e.stop.clone() else {
            return false;
        };
        e.view.state = State::Stopping;
        let Entry { view, file, .. } = &mut *e;
        if let Some(file) = file {
            file.write(view, true);
        }
        stop
    };
    stop();
    true
}

/// Looks for the app's request to stop, for as long as the job goes on.
fn watch_for_stop(job: Weak<Mutex<Entry>>, asked: PathBuf) {
    std::thread::spawn(move || {
        while let Some(job) = job.upgrade() {
            if asked.exists() {
                press_stop(&job);
                return;
            }
            drop(job);
            std::thread::sleep(STOP_CHECK);
        }
    });
}

// ---- The window, as other commands see it ----

fn window_lock(data_dir: &Path) -> PathBuf {
    data_dir.join("window.lock")
}

/// Marks the app's window as open until this process ends, however it ends.
pub fn window_opens(data_dir: &Path) {
    static OPEN: OnceLock<WindowMark> = OnceLock::new();
    if let Some(mark) = mark_window(data_dir) {
        let _ = OPEN.set(mark);
    }
}

/// Owns the window's mark, rather than the last descriptor for its file.
pub(crate) struct WindowMark(std::fs::File);

impl Drop for WindowMark {
    fn drop(&mut self) {
        // As with JobFile, a forked child can retain the same open file
        // description until exec. Closing our descriptor alone is not enough.
        let _ = self.0.unlock();
    }
}

#[cfg(unix)]
impl std::os::fd::AsRawFd for WindowMark {
    fn as_raw_fd(&self) -> std::os::fd::RawFd {
        std::os::fd::AsRawFd::as_raw_fd(&self.0)
    }
}

pub(crate) fn mark_window(data_dir: &Path) -> Option<WindowMark> {
    let file = std::fs::File::create(window_lock(data_dir)).ok()?;
    file.try_lock().ok()?;
    Some(WindowMark(file))
}

/// Whether the app's window is open on `data_dir`. Only then is what
/// activity_log.rs has as going really going.
pub fn window_is_open(data_dir: &Path) -> bool {
    locked(&window_lock(data_dir))
}

// ---- Jobs in a terminal ----

fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("activity")
}

/// One terminal job on disk. Listing never gets in the way of the work: what
/// can't be written is left out.
struct JobFile {
    dir: PathBuf,
    id: String,
    lock: std::fs::File,
    written: Instant,
}

impl JobFile {
    fn create(dir: &Path, view: &View) -> Option<Self> {
        std::fs::create_dir_all(dir).ok()?;
        let lock = std::fs::File::create(dir.join(format!("{}.lock", view.id))).ok()?;
        lock.try_lock().ok()?;
        let mut file = Self {
            dir: dir.into(),
            id: view.id.clone(),
            lock,
            written: Instant::now(),
        };
        file.write(view, true);
        Some(file)
    }

    fn path(&self, ext: &str) -> PathBuf {
        self.dir.join(format!("{}.{ext}", self.id))
    }

    fn write(&mut self, view: &View, now: bool) {
        if !now && self.written.elapsed() < WRITE_EVERY {
            return;
        }
        self.written = Instant::now();
        // Moved into place, so a reader never sees half of it.
        let part = self.path("part");
        if let Ok(json) = serde_json::to_vec(view)
            && std::fs::write(&part, json).is_ok()
        {
            let _ = std::fs::rename(&part, self.path("json"));
        }
    }
}

impl Drop for JobFile {
    fn drop(&mut self) {
        clear(&self.dir, &self.id);
        // A child process may still share the open file; give the lock up.
        let _ = self.lock.unlock();
    }
}

fn clear(dir: &Path, id: &str) {
    for ext in ["json", "part", "stop", "lock"] {
        let _ = std::fs::remove_file(dir.join(format!("{id}.{ext}")));
    }
}

/// Whether a terminal job's lock is still held. Used when recovering history
/// after a quit: a command that is still running is left alone.
pub fn terminal_held(data_dir: &Path, id: &str) -> bool {
    held(&dir(data_dir), id)
}

/// Whether the process that lists `id` is still there.
fn held(dir: &Path, id: &str) -> bool {
    locked(&dir.join(format!("{id}.lock")))
}

/// Whether some process holds the lock on the file at `path`.
fn locked(path: &Path) -> bool {
    let Ok(f) = std::fs::OpenOptions::new().write(true).open(path) else {
        return false;
    };
    match f.try_lock() {
        Ok(()) => {
            let _ = f.unlock();
            false
        }
        Err(e) => matches!(e, std::fs::TryLockError::WouldBlock),
    }
}

/// The jobs that commands in a terminal list, clearing away what a crash left.
fn from_terminals(data_dir: &Path) -> Vec<View> {
    let dir = dir(data_dir);
    let mut out = Vec::new();
    for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let path = f.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|s| s.to_str()).map(String::from) else {
            continue;
        };
        if uuid::Uuid::parse_str(&id).is_err() {
            continue;
        }
        if !held(&dir, &id) {
            clear(&dir, &id);
            continue;
        }
        let Some(mut view) = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<View>(&b).ok())
        else {
            continue;
        };
        view.id = id;
        view.terminal = true;
        if dir.join(format!("{}.stop", view.id)).exists() {
            view.state = State::Stopping;
        }
        out.push(view);
    }
    out
}

/// The goal that another process, a command in a terminal, runs in `chat`.
/// This process's own goals are left out.
pub fn terminal_goal(data_dir: &Path, chat: &str) -> Option<View> {
    let own: Vec<String> = live()
        .iter()
        .map(|j| j.lock().unwrap().view.id.clone())
        .collect();
    from_terminals(data_dir).into_iter().find(|v| {
        v.kind == Kind::Goal && v.chat_id.as_deref() == Some(chat) && !own.contains(&v.id)
    })
}

/// Asks the goal a terminal runs in `chat` to stop. False when there is none.
pub fn stop_terminal_goal(data_dir: &Path, chat: &str) -> bool {
    terminal_goal(data_dir, chat).is_some_and(|v| v.can_stop && ask_to_stop(data_dir, &v.id))
}

fn ask_to_stop(data_dir: &Path, id: &str) -> bool {
    std::fs::write(dir(data_dir).join(format!("{id}.stop")), "").is_ok()
}

/// A goal as a command in another terminal lists it.
#[cfg(test)]
pub(crate) fn pretend_terminal_goal(data_dir: &Path, chat: &str) -> Job {
    let mut view = View::new(uuid::Uuid::new_v4().to_string(), Kind::Goal, "A goal");
    view.chat_id = Some(chat.into());
    let file = JobFile::create(&dir(data_dir), &view);
    assert!(file.is_some());
    Job(Arc::new(Mutex::new(Entry {
        view,
        stop: None,
        file,
        ended: false,
    })))
}

// ---- The list ----

/// Work that keeps no state of its own: what [`begin`] announced, here and in
/// terminals, and the download of the models for calls.
pub fn others(data_dir: &Path) -> Vec<View> {
    let mut out: Vec<View> = live()
        .iter()
        .map(|j| j.lock().unwrap().view.clone())
        .collect();
    out.extend(from_terminals(data_dir));
    out.extend(listen_download(data_dir));
    out.extend(voice_download(data_dir));
    out.extend(crate::kittest::state().running.map(model_test));
    out
}

/// A job kit started from an assistant. It runs in a process of its own,
/// which leaves the listing to this one.
pub fn model_test(run: crate::kittest::Running) -> View {
    let mut v = View::new(
        "model-test",
        Kind::Kits,
        format!("Job kit: {}", run.kit_title),
    );
    v.model = Some(run.model);
    v.detail = run.job.unwrap_or_default();
    v.started_at = Some(run.started_at);
    if run.total > 0 {
        v.done = Some(run.done.into());
        v.total = Some(run.total.into());
    }
    v.can_stop = true;
    if run.stopping {
        v.state = State::Stopping;
    }
    v
}

fn listen_download(data_dir: &Path) -> Option<View> {
    let m = crate::listen::models::state(data_dir);
    if !m.running {
        return None;
    }
    let mut v = View::new(
        "listen-models",
        Kind::ListenDownload,
        "Models for listening",
    );
    v.done = Some(m.models.iter().map(|x| x.done).sum());
    v.total = Some(m.models.iter().map(|x| x.total).sum());
    v.unit = Unit::Bytes;
    v.can_stop = true;
    Some(v)
}

fn voice_download(data_dir: &Path) -> Option<View> {
    let n = crate::speak::natural::state(data_dir);
    if !n.running {
        return None;
    }
    let mut v = View::new("natural-voice", Kind::ListenDownload, "Pip's natural voice");
    v.done = Some(n.done);
    v.total = Some(n.total);
    v.unit = Unit::Bytes;
    v.can_stop = true;
    Some(v)
}

/// The chats the window has running, with what each is on.
fn chats(state: &AppState) -> Vec<View> {
    let running = crate::quickask::running_chats().lock().unwrap().clone();
    if running.is_empty() {
        return Vec::new();
    }
    let asks = crate::menubar::asks_in(state);
    let now = chrono::Utc::now().timestamp_millis();
    running
        .into_iter()
        .map(|c| {
            let recipe = crate::recipes::run_for_conversation(&state.db.lock().unwrap(), &c.id)
                .ok()
                .flatten()
                .is_some();
            let goal = crate::goal::is_running(&c.id);
            let kind = if recipe {
                Kind::Recipe
            } else if goal {
                Kind::Goal
            } else {
                Kind::Chat
            };
            let mut v = View::new(format!("chat:{}", c.id), kind, c.title);
            if let Some(log) = state.trace_logs.lock().unwrap().get(&c.id) {
                v.model = Some(log.model.clone());
                v.started_at = Some(now - log.elapsed().as_millis() as i64);
                v.detail = log.doing();
            }
            if let Some(ask) = asks.iter().find(|a| a.conversation_id == c.id) {
                v.state = State::Waiting;
                v.detail = ask.label.clone();
                if !ask.call_id.is_empty() {
                    v.ask_id = Some(ask.call_id.clone());
                }
            } else if state
                .running
                .lock()
                .unwrap()
                .get(&c.id)
                .is_some_and(|f| f.load(Ordering::SeqCst))
            {
                v.state = State::Stopping;
            }
            v.can_stop = true;
            v.chat_id = Some(c.id);
            v
        })
        .collect()
}

pub(crate) fn unix_ms(iso: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(iso)
        .ok()
        .map(|t| t.timestamp_millis())
}

fn ratchet(state: &AppState) -> Option<View> {
    // A free lock is the usual case, and costs no look at the database.
    if !crate::ratchet::run_active(&state.data_dir) {
        return None;
    }
    let o = crate::ratchet::overview(&state.db.lock().unwrap(), &state.data_dir).ok()?;
    let title = match &o.running_project {
        Some(p) => format!("Ratchet on {p}"),
        None => "Ratchet".into(),
    };
    let mut v = View::new("ratchet", Kind::Ratchet, title);
    v.project_id = crate::ratchet::run_project(&state.data_dir);
    v.can_stop = true;
    if let Some(c) = &o.running {
        v.detail = c.item_title.clone();
        v.started_at = unix_ms(&c.started_at);
        let log = crate::ratchet_log::read(&state.data_dir, &c.id);
        if let Some(step) = log.iter().rev().find(|l| l.state == "running") {
            v.detail = step.text.replace('`', "");
            // `n` is the one under way, so one less is done.
            v.done = step.n.map(|n| u64::from(n.saturating_sub(1)));
            v.total = step.total.map(u64::from);
        }
    }
    if o.stop_requested {
        v.state = State::Stopping;
    }
    Some(v)
}

fn night() -> Option<View> {
    let s = crate::night::status();
    if s.state == "awake" {
        return None;
    }
    let mut v = View::new("sleep", Kind::Sleep, "Sleep");
    v.detail = match (s.waiting_for, s.detail) {
        (0, detail) => detail.unwrap_or_default(),
        (1, _) => "Waiting for a chat to finish".into(),
        (n, _) => format!("Waiting for {n} chats to finish"),
    };
    v.started_at = s.started_at.as_deref().and_then(unix_ms);
    v.done = s.n.map(|n| n as u64);
    v.total = s.of.map(|n| n as u64);
    v.can_stop = true;
    if s.state == "waking" {
        v.state = State::Stopping;
    }
    Some(v)
}

fn call() -> Option<View> {
    use crate::listen::session::{Phase, current};
    let c = current()?;
    let title = if c.app == "call" {
        "Listening for a call".to_string()
    } else {
        format!("Listening to {}", c.app)
    };
    let mut v = View::new("call", Kind::Call, title);
    v.detail = match c.phase {
        Phase::Preparing => "Getting ready".into(),
        Phase::Listening => String::new(),
        Phase::Finishing => "Writing down the last words".into(),
    };
    if c.phase == Phase::Finishing {
        v.state = State::Stopping;
    }
    v.started_at = c.since;
    v.chat_id = Some(c.conversation_id);
    v.can_stop = true;
    Some(v)
}

/// A model held in memory, whether or not it is answering.
#[derive(Debug, Clone, Serialize)]
pub struct Loaded {
    pub name: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Now {
    /// What waits for the person first, then the longest running.
    pub jobs: Vec<View>,
    /// Ollama's models in memory, as last checked.
    pub loaded: Vec<Loaded>,
}

pub fn now(state: &AppState) -> Now {
    let mut jobs = chats(state);
    jobs.extend(call());
    jobs.extend(ratchet(state));
    jobs.extend(night());
    for job in others(&state.data_dir) {
        // Its own state says more; the command only adds where it runs.
        match jobs.iter_mut().find(|j| j.kind == Kind::Ratchet) {
            Some(r) if job.kind == Kind::Ratchet => r.terminal = true,
            _ => jobs.push(job),
        }
    }
    order(&mut jobs);
    let loaded = crate::menubar::loaded()
        .lock()
        .unwrap()
        .iter()
        .map(|m| Loaded {
            name: m.name.clone(),
            bytes: m.size.max(m.size_vram),
        })
        .collect();
    Now { jobs, loaded }
}

fn order(jobs: &mut [View]) {
    jobs.sort_by_key(|j| (j.state != State::Waiting, j.started_at.unwrap_or(i64::MAX)));
}

/// Stops the job `id` names. False when it is over or can't be stopped.
pub fn stop(app: &tauri::AppHandle, state: &AppState, id: &str) -> bool {
    match id {
        "model-test" => {
            crate::kittest::stop(app);
            return true;
        }
        "ratchet" => return crate::ratchet::request_stop(&state.data_dir).is_ok(),
        "sleep" => return crate::night::wake(),
        "call" => {
            crate::listen::session::stop();
            return true;
        }
        "listen-models" => {
            crate::listen::models::stop();
            return true;
        }
        "natural-voice" => {
            crate::speak::natural::stop_download();
            return true;
        }
        _ => {}
    }
    if let Some(chat) = id.strip_prefix("chat:") {
        crate::stop_chat(state, chat);
        return true;
    }
    if let Some(job) = live().iter().find(|j| j.lock().unwrap().view.id == id) {
        return press_stop(job);
    }
    // Only a listed job's own id reaches the disk.
    from_terminals(&state.data_dir)
        .iter()
        .any(|v| v.id == id && v.can_stop)
        && ask_to_stop(&state.data_dir, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);

    impl Temp {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!("outrein-activity-{}", uuid::Uuid::new_v4())))
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn listed(id: &str) -> Option<View> {
        live()
            .iter()
            .map(|j| j.lock().unwrap().view.clone())
            .find(|v| v.id == id)
    }

    fn id_of(job: &Job) -> String {
        job.0.lock().unwrap().view.id.clone()
    }

    /// A job as a command in a terminal lists it.
    fn terminal_job(data: &Path) -> Job {
        let view = View::new(
            uuid::Uuid::new_v4().to_string(),
            Kind::Kits,
            "Trying job kits",
        );
        let file = JobFile::create(&dir(data), &view);
        assert!(file.is_some());
        Job(Arc::new(Mutex::new(Entry {
            view,
            stop: None,
            file,
            ended: false,
        })))
    }

    #[test]
    fn a_job_is_listed_until_it_is_dropped() {
        let job = begin(Kind::Probes, "Testing").model("ollama::qwen4");
        job.progress(2, 9);
        job.detail("Needle");
        let id = id_of(&job);
        // A reader that still holds the entry doesn't keep it listed.
        let _reader = job.0.clone();
        let v = listed(&id).unwrap();
        assert_eq!((v.done, v.total), (Some(2), Some(9)));
        assert_eq!(v.detail, "Needle");
        assert!(!v.can_stop && !v.terminal);
        drop(job);
        assert!(listed(&id).is_none());
    }

    #[test]
    fn stopping_sets_the_flag_and_says_so() {
        let flag = Arc::new(AtomicBool::new(false));
        let job = begin(Kind::Recall, "Recall map").stop_flag(flag.clone());
        assert!(press_stop(&job.0));
        assert!(flag.load(Ordering::SeqCst));
        assert_eq!(listed(&id_of(&job)).unwrap().state, State::Stopping);
        let plain = begin(Kind::Index, "Indexing");
        assert!(!press_stop(&plain.0));
    }

    #[test]
    fn a_terminal_job_shows_and_goes() {
        let data = Temp::new();
        let job = terminal_job(data.path());
        let seen = from_terminals(data.path());
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].title, "Trying job kits");
        assert!(seen[0].terminal);
        drop(job);
        assert!(from_terminals(data.path()).is_empty());
        assert_eq!(std::fs::read_dir(dir(data.path())).unwrap().count(), 0);
    }

    #[test]
    fn what_a_crash_left_is_cleared() {
        let data = Temp::new();
        let dir = dir(data.path());
        std::fs::create_dir_all(&dir).unwrap();
        let view = View::new(uuid::Uuid::new_v4().to_string(), Kind::Prove, "Old");
        std::fs::write(
            dir.join(format!("{}.json", view.id)),
            serde_json::to_vec(&view).unwrap(),
        )
        .unwrap();
        std::fs::write(dir.join(format!("{}.lock", view.id)), "").unwrap();
        assert!(from_terminals(data.path()).is_empty());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    }

    #[test]
    fn a_stop_file_stops_a_terminal_job() {
        let data = Temp::new();
        let flag = Arc::new(AtomicBool::new(false));
        let job = terminal_job(data.path()).stop_flag(flag.clone());
        assert!(from_terminals(data.path())[0].can_stop);
        std::fs::write(dir(data.path()).join(format!("{}.stop", id_of(&job))), "").unwrap();
        assert_eq!(from_terminals(data.path())[0].state, State::Stopping);
        let until = Instant::now() + Duration::from_secs(10);
        while !flag.load(Ordering::SeqCst) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(flag.load(Ordering::SeqCst));
    }

    #[test]
    fn what_waits_for_you_comes_first() {
        let mut a = View::new("a", Kind::Chat, "Newer");
        a.started_at = Some(200);
        let mut b = View::new("b", Kind::Kits, "Older");
        b.started_at = Some(100);
        let mut c = View::new("c", Kind::Chat, "Asks");
        c.started_at = Some(300);
        c.state = State::Waiting;
        let mut all = vec![a, b, c];
        order(&mut all);
        let ids: Vec<&str> = all.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, ["c", "b", "a"]);
    }

    #[cfg(unix)]
    #[test]
    fn dropping_a_window_marker_releases_a_lock_shared_with_an_inherited_descriptor() {
        use std::os::fd::{AsRawFd, FromRawFd};

        let data = Temp::new();
        std::fs::create_dir_all(data.path()).unwrap();
        let mark = mark_window(data.path()).unwrap();
        assert!(window_is_open(data.path()));
        // dup shares the same open file description as an inherited descriptor
        // after fork. Retain it without relying on subprocess scheduling.
        let descriptor = unsafe { libc::dup(mark.as_raw_fd()) };
        assert!(descriptor >= 0);
        // SAFETY: dup returned a fresh descriptor; this File is its only owner.
        let inherited = unsafe { std::fs::File::from_raw_fd(descriptor) };
        drop(mark);
        assert!(
            !window_is_open(data.path()),
            "a retained descriptor must not extend the window marker's lifetime"
        );

        let replacement = mark_window(data.path()).unwrap();
        drop(inherited);
        assert!(
            window_is_open(data.path()),
            "closing an old descriptor must not release a replacement marker"
        );
        drop(replacement);
        assert!(!window_is_open(data.path()));
    }
}
