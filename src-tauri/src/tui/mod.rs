//! First terminal client: typed events and shared controls, no Tauri window.
mod activity;
mod cards;
mod composer;
mod motion;
mod picker;
mod pip;
mod preview;
mod screen;
mod settings;

use crate::{
    AppState,
    agent::{self, ChatEvent, Decision},
    changeset, db,
    error::{AppError, AppResult},
    plan, runtime,
};
use clap::Parser;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use std::{
    cell::RefCell,
    io::{self, IsTerminal},
    path::PathBuf,
    sync::{Arc, mpsc},
    time::Duration,
};

#[derive(Debug, Parser)]
#[command(
    name = "outrein tui",
    about = "Interactive terminal chat with local models"
)]
struct Options {
    #[arg(short, long)]
    model: Option<String>,
    #[arg(long)]
    conversation: Option<String>,
    #[arg(short, long)]
    workspace: Option<PathBuf>,
    #[arg(long, env = "OUTREIN_DATA_DIR")]
    data_dir: Option<PathBuf>,
    /// Disable all tools for this terminal session.
    #[arg(long)]
    no_tools: bool,
    /// Pip renderer. Auto recognizes Kitty/Ghostty and iTerm2; others use text.
    #[arg(long, value_enum, default_value = "auto", env = "OUTREIN_TUI_PIP")]
    pip: pip::Mode,
    /// Freeze Pip and the activity spinner; status text still updates.
    #[arg(long, visible_alias = "pip-still", env = "OUTREIN_TUI_REDUCE_MOTION")]
    reduce_motion: bool,
    /// Preview Pip without opening a database or connecting to a model.
    #[arg(long)]
    pip_preview: bool,
    /// Use built-in Pip timings without reading or changing the saved file.
    #[arg(long)]
    pip_default_timings: bool,
}

pub fn main_from_args() -> Option<i32> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.get(1).is_none_or(|s| s != "tui") {
        return None;
    }
    let options = match Options::try_parse_from(
        std::iter::once(args[0].clone()).chain(args.into_iter().skip(2)),
    ) {
        Ok(options) => options,
        Err(e) => {
            let _ = e.print();
            return Some(e.exit_code());
        }
    };
    Some(match launch(options) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("outrein tui: {e}");
            1
        }
    })
}

fn launch(options: Options) -> AppResult<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(AppError::Other(
            "Interactive mode requires a terminal. Use `outrein run --jsonl` for pipes.".into(),
        ));
    }
    let dir = options
        .data_dir
        .or_else(|| std::env::var_os("OPENHARNESS_DATA_DIR").map(PathBuf::from))
        .or_else(runtime::default_data_dir)
        .ok_or_else(|| AppError::Other("Pass --data-dir DIR".into()))?;
    if options.pip_preview {
        let workspace =
            std::fs::canonicalize(options.workspace.unwrap_or(std::env::current_dir()?))?;
        if !workspace.is_dir() {
            return Err(AppError::Other("Workspace must be a directory".into()));
        }
        return preview::run(
            options.pip,
            options.reduce_motion,
            options.pip_default_timings,
            motion::TimingPaths::new(&dir, &workspace),
        )
        .map_err(Into::into);
    }
    let timing_dir = dir.clone();
    crate::activity::in_terminal(&dir);
    let state = Arc::new(AppState::open(dir).map_err(|e| AppError::Other(e.to_string()))?);
    let session = if options.model.is_none() && options.conversation.is_none() {
        let workspace =
            std::fs::canonicalize(options.workspace.unwrap_or(std::env::current_dir()?))?;
        if !workspace.is_dir() {
            return Err(AppError::Other("Workspace must be a directory".into()));
        }
        runtime::Session {
            id: String::new(),
            model: "Choose a model".into(),
            workspace: Some(workspace.to_string_lossy().into_owned()),
        }
    } else {
        runtime::prepare_session(
            &state,
            runtime::SessionOptions {
                model: options.model,
                conversation: options.conversation,
                workspace: options.workspace,
            },
        )?
    };
    let timing_workspace = session
        .workspace
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or(std::env::current_dir()?);
    let (timings, timing_source, timing_path) = if options.pip_default_timings {
        (motion::Timings::default(), "defaults", None)
    } else {
        motion::TimingPaths::new(&timing_dir, &timing_workspace).resolve()?
    };
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let mut app = App::new(session, options.no_tools);
    app.pip = RefCell::new(pip::Pip::new(options.pip, options.reduce_motion));
    app.pip.borrow_mut().set_timings(&timings);
    app.timing_dir = Some(timing_dir);
    app.timing_source = timing_source;
    app.timing_path = timing_path;
    app.timing_cycles = timings.cycles_ms;
    app.timing_bypass = options.pip_default_timings;
    if app.session.id.is_empty() {
        app.write("\nWelcome to Outrein. What shall we work on?\nChoose a model to get started.\n");
        app.open_picker(picker::Kind::Models, &state, &rt)?;
    } else {
        app.restore(&state)?;
    }
    // The guard is dropped before returning errors to the normal terminal.
    let terminal = screen::Terminal::enter(app.pip.borrow().cleanup())?;
    let result = drive(&state, &rt, &mut app);
    runtime::stop_chat(&state, &app.session.id);
    if let Some(job) = app.job.take() {
        job.abort();
        let _ = rt.block_on(job);
    }
    let _ = rt.block_on(async {
        tokio::time::timeout(Duration::from_secs(3), runtime::stop_mcp(&state)).await
    });
    drop(terminal);
    result
}

pub(super) enum Prompt {
    Tool { id: String, branch: bool },
    Plan(plan::PlanView),
    Edits(Box<changeset::ChangesetView>),
}

type TimingSnapshot = (
    Option<String>,
    Result<Vec<u8>, io::ErrorKind>,
    Result<Vec<u8>, io::ErrorKind>,
);

pub(super) struct App {
    pip: RefCell<pip::Pip>,
    pip_settings: Option<settings::Settings>,
    timing_dir: Option<PathBuf>,
    timing_source: &'static str,
    timing_path: Option<PathBuf>,
    timing_cycles: [u64; 7],
    timing_bypass: bool,
    timing_checked: Option<std::time::Instant>,
    timing_seen: Option<TimingSnapshot>,
    timing_pending: Option<TimingSnapshot>,
    timing_notice: Option<(&'static str, std::time::Instant)>,
    activity: activity::Activity,
    session: runtime::Session,
    input: composer::Composer,
    picker: Option<picker::Picker>,
    model_results: Option<mpsc::Receiver<crate::backend::ModelList>>,
    cards: Vec<cards::Card>,
    transcript: String,
    scroll: usize,
    prompts: std::collections::VecDeque<Prompt>,
    job: Option<tokio::task::JoinHandle<AppResult<()>>>,
    events: Option<mpsc::Receiver<ChatEvent>>,
    no_tools: bool,
    cancelling: bool,
    cancel_requested: Arc<std::sync::atomic::AtomicBool>,
}

impl App {
    fn new(session: runtime::Session, no_tools: bool) -> Self {
        Self {
            pip: RefCell::new(pip::Pip::new(pip::Mode::Text, false)),
            pip_settings: None,
            timing_dir: None,
            timing_source: "defaults",
            timing_path: None,
            timing_cycles: motion::Timings::default().cycles_ms,
            timing_bypass: false,
            timing_checked: None,
            timing_seen: None,
            timing_pending: None,
            timing_notice: None,
            activity: Default::default(),
            session,
            input: Default::default(),
            picker: None,
            model_results: None,
            cards: Vec::new(),
            transcript: String::new(),
            scroll: 0,
            prompts: Default::default(),
            job: None,
            events: None,
            no_tools,
            cancelling: false,
            cancel_requested: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }
    fn pip_state(&self) -> pip::State {
        if self.cancelling {
            pip::State::Working
        } else if !self.prompts.is_empty() {
            pip::State::Listening
        } else if self.job.is_some() {
            self.activity.pip_state
        } else {
            pip::State::Idle
        }
    }
    fn add_call(&mut self, call: &db::StoredToolCall) {
        self.write(&cards::Card::summary(call));
        if !self.cards.iter().any(|c| c.id == call.id) {
            self.cards.push(cards::Card::call(call));
            if self.cards.len() > 32 {
                self.cards.remove(0);
            }
        }
    }
    fn add_result(&mut self, message: &db::Message) {
        self.write(&cards::Card::result_summary(message));
        let id = message.tool_call_id.as_deref().unwrap_or(&message.id);
        if !self.cards.iter().any(|c| c.id == id) {
            self.cards.push(cards::Card {
                id: id.to_owned(),
                name: message.tool_name.clone().unwrap_or_else(|| "Tool".into()),
                details: String::new(),
                status: "completed",
            });
            if self.cards.len() > 32 {
                self.cards.remove(0);
            }
        }
        if let Some(card) = self.cards.iter_mut().find(|c| c.id == id) {
            card.result(message);
            if let Some(picker) = &mut self.picker
                && picker.kind == picker::Kind::Tools
            {
                let showing = picker.chosen().is_some_and(|item| item.id == id);
                if showing && picker.details.is_some() {
                    picker.details = Some(card.details.clone());
                }
                if let Some(item) = picker.items.iter_mut().find(|item| item.id == id) {
                    item.label = format!("{} · {}", card.name, card.status);
                }
            }
        }
    }
    fn open_picker(
        &mut self,
        kind: picker::Kind,
        state: &Arc<AppState>,
        rt: &tokio::runtime::Runtime,
    ) -> AppResult<()> {
        if kind != picker::Kind::Tools && (self.job.is_some() || !self.prompts.is_empty()) {
            self.write(
                "\nFinish or stop the current task before switching models or conversations.\n",
            );
            return Ok(());
        }
        let items = match kind {
            picker::Kind::Sessions => db::list_conversations(&state.db.lock().unwrap())?
                .into_iter()
                .map(|c| picker::Item {
                    id: c.id,
                    label: c.title,
                    detail: format!(
                        "{} · {} · {}",
                        c.model.unwrap_or_default(),
                        c.workspace.unwrap_or_else(|| "scratch".into()),
                        c.updated_at
                    ),
                })
                .collect(),
            picker::Kind::Tools => self
                .cards
                .iter()
                .rev()
                .map(|c| picker::Item {
                    id: c.id.clone(),
                    label: format!("{} · {}", c.name, c.status),
                    detail: c.id.clone(),
                })
                .collect(),
            picker::Kind::Models => Vec::new(),
        };
        self.picker = Some(picker::Picker::new(kind, items));
        if kind == picker::Kind::Tools
            && let Some(Prompt::Tool { id, .. }) = self.prompts.front()
        {
            let picker = self.picker.as_mut().unwrap();
            picker.selected = picker
                .items
                .iter()
                .position(|item| item.id == *id)
                .unwrap_or(0);
        }
        if kind == picker::Kind::Models {
            let configs = crate::backend::load(&state.db.lock().unwrap())?;
            let (tx, rx) = mpsc::sync_channel(1);
            self.model_results = Some(rx);
            self.picker.as_mut().unwrap().loading = true;
            self.activity.begin("Finding available models");
            self.job = Some(rt.spawn(async move {
                let models = tokio::time::timeout(
                    Duration::from_secs(10),
                    crate::backend::list_all(configs),
                )
                .await
                .map_err(|_| {
                    AppError::Other(
                        "Model discovery timed out. Check your server and press Ctrl+R to retry."
                            .into(),
                    )
                })?;
                let _ = tx.send(models);
                Ok(())
            }));
        }
        Ok(())
    }
    fn select_picker(&mut self, state: &Arc<AppState>) -> AppResult<()> {
        let Some(picker) = &self.picker else {
            return Ok(());
        };
        if picker.loading || (picker.kind != picker::Kind::Tools && self.job.is_some()) {
            return Ok(());
        }
        let Some(item) = picker.chosen() else {
            return Ok(());
        };
        let (kind, id) = (picker.kind, item.id.clone());
        if kind == picker::Kind::Tools {
            if let Some(card) = self.cards.iter().find(|c| c.id == id) {
                self.picker.as_mut().unwrap().details = Some(card.details.clone());
                self.picker.as_mut().unwrap().scroll = 0;
            }
            return Ok(());
        }
        let fresh = self.session.id.is_empty();
        let session = runtime::prepare_session(
            state,
            runtime::SessionOptions {
                conversation: if kind == picker::Kind::Sessions {
                    Some(id.clone())
                } else if fresh {
                    None
                } else {
                    Some(self.session.id.clone())
                },
                model: if kind == picker::Kind::Models {
                    Some(id)
                } else {
                    None
                },
                workspace: if fresh && kind == picker::Kind::Models {
                    self.session.workspace.as_ref().map(PathBuf::from)
                } else {
                    None
                },
            },
        )?;
        self.session = session;
        self.timing_checked = None;
        self.timing_seen = None;
        self.timing_pending = None;
        self.picker = None;
        if kind == picker::Kind::Sessions || fresh {
            self.restore(state)?;
        } else {
            self.write(&format!(
                "\nModel selected: {}. Ready when you are.\n",
                self.session.model
            ));
        }
        Ok(())
    }
    fn poll_models(&mut self) -> bool {
        let result = self
            .model_results
            .as_ref()
            .and_then(|rx| rx.try_recv().ok());
        if let Some(models) = result {
            self.model_results = None;
            if let Some(picker) = &mut self.picker
                && picker.kind == picker::Kind::Models
            {
                picker.items = models
                    .models
                    .into_iter()
                    .map(|m| picker::Item {
                        label: m.key.clone(),
                        id: m.key,
                        detail: format!(
                            "{} · {}",
                            m.backend_name,
                            m.parameter_size.unwrap_or_default()
                        ),
                    })
                    .collect();
                picker.notice = models
                    .unreachable
                    .into_iter()
                    .map(|e| format!("{}: {}", e.backend_name, e.error))
                    .collect::<Vec<_>>()
                    .join("\n");
                picker.loading = false;
                picker.selected = 0;
            }
            return true;
        }
        false
    }
    fn write(&mut self, text: &str) {
        self.transcript.push_str(&screen::safe_text(text));
        // Bound rendered history; the full conversation remains in SQLite.
        if self.transcript.len() > 256_000 {
            let mut cut = self.transcript.len() - 192_000;
            while !self.transcript.is_char_boundary(cut) {
                cut += 1;
            }
            self.transcript.drain(..cut);
        }
    }
    fn restore(&mut self, state: &AppState) -> AppResult<()> {
        self.activity = Default::default();
        self.cards.clear();
        self.transcript.clear();
        self.prompts.clear();
        self.scroll = 0;
        let messages = db::list_messages(&state.db.lock().unwrap(), &self.session.id)?;
        for message in messages.iter().rev().take(100).rev() {
            if message.role == "tool" {
                self.add_result(message);
            } else {
                self.write(&format!(
                    "\n{}: {}\n",
                    if message.role == "assistant" {
                        "Outrein"
                    } else {
                        "You"
                    },
                    message.content
                ));
                if let Some(calls) = &message.tool_calls {
                    for call in calls {
                        self.add_call(call);
                    }
                }
            }
        }
        let pending = changeset::pending_for(&state.db.lock().unwrap(), &self.session.id)?;
        if let Some(review) = pending {
            self.receive(ChatEvent::ChangesetReady { review });
        }
        self.write("\n/help for commands. Enter sends; Alt+Enter adds a line; Esc cancels. PgUp/PgDn scroll.\n");
        Ok(())
    }
    fn receive(&mut self, event: ChatEvent) {
        self.activity.event(&event);
        if matches!(&event, ChatEvent::ToolResult { message } if message.tool_ok == Some(true)) {
            self.pip.borrow_mut().gesture(motion::Gesture::Nod);
        }
        match event {
            ChatEvent::Started { user_message } => {
                self.write(&format!("\nYou: {}\n\nAssistant: ", user_message.content))
            }
            ChatEvent::Delta { text } => self.write(&text),
            ChatEvent::Assistant { message } => {
                if let Some(calls) = message.tool_calls {
                    for call in calls {
                        self.add_call(&call);
                    }
                }
            }
            ChatEvent::ToolResult { message } => self.add_result(&message),
            ChatEvent::ApprovalNeeded {
                call_id,
                branch,
                folder,
                subagent,
                rule,
                hook,
                git_safety,
                app,
                ..
            } => {
                self.write(&format!("\nApproval [{call_id}]\n"));
                if let Some(sub) = subagent {
                    self.add_call(&sub.call);
                    self.write(&format!(
                        "{}: {} {}\n",
                        sub.agent, sub.call.name, sub.call.arguments
                    ));
                }
                for detail in [rule, hook, git_safety].into_iter().flatten() {
                    self.write(&format!("{detail}\n"));
                }
                if let Some(folder) = folder {
                    self.write(&format!(
                        "Folder: {}\n",
                        serde_json::to_string(&folder).unwrap_or_default()
                    ));
                }
                if let Some(branch) = &branch {
                    self.write(&format!(
                        "Create branch {} from {}?\n",
                        branch.proposed, branch.current
                    ));
                }
                if app.is_some() {
                    self.write("Desktop app access is unavailable in terminal mode.\n");
                }
                self.prompts.push_back(Prompt::Tool {
                    id: call_id,
                    branch: branch.is_some(),
                });
            }
            ChatEvent::PlanReady { plan } => {
                self.write(&format!("\nPlan:\n{}\n", plan.plan));
                self.prompts.push_back(Prompt::Plan(plan));
            }
            ChatEvent::ChangesetReady { review } => {
                self.write("\nStaged changes:\n");
                for file in &review.files {
                    self.write(&format!("{}\n{}\n", file.path, file.unified));
                }
                self.prompts.push_back(Prompt::Edits(Box::new(review)));
            }
            ChatEvent::ChangesetResolved { review } => self.write(&format!(
                "\nChangeset: {}\nVerify: {:?}\n{}\n",
                review.status,
                review.verify_ok,
                review.verify_output.unwrap_or_default()
            )),
            ChatEvent::Revised { message } => {
                self.write(&format!("\n\nCorrected answer:\n{}\n", message.content))
            }
            ChatEvent::Notice { text } => self.write(&format!("\n{text}\n")),
            ChatEvent::StepLimit { stuck: Some(_), .. } => {
                self.write("\nSend a hint, or switch models, to try another way.\n")
            }
            ChatEvent::StepLimit { steps, .. } => self.write(&format!(
                "\nStep limit ({steps}). Send a follow-up to continue.\n"
            )),
            ChatEvent::Handoff { handoff } => self.write(&format!(
                "\n{} {}\nSwitch models to carry on with it.\n",
                handoff.reason, handoff.detail
            )),
            ChatEvent::Finished { cancelled, .. } => {
                self.write(if cancelled { "\nCancelled.\n" } else { "\n" })
            }
            _ => {}
        }
    }
    fn open_pip_settings(&mut self) -> AppResult<()> {
        let dir = self
            .timing_dir
            .as_ref()
            .ok_or_else(|| AppError::Other("Timing directory unavailable".into()))?;
        let workspace = self
            .session
            .workspace
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or(std::env::current_dir()?);
        self.pip_settings = Some(settings::Settings::new(motion::TimingPaths::new(
            dir, &workspace,
        ))?);
        Ok(())
    }
    fn reload_pip_timings(&mut self) -> AppResult<()> {
        let dir = self
            .timing_dir
            .as_ref()
            .ok_or_else(|| AppError::Other("Timing directory unavailable".into()))?;
        let workspace = self
            .session
            .workspace
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or(std::env::current_dir()?);
        let (timings, source, path) = motion::TimingPaths::new(dir, &workspace).resolve()?;
        // Commit only after the entire file has loaded and validated.
        self.pip.borrow_mut().set_timings(&timings);
        self.timing_source = source;
        self.timing_path = path;
        self.timing_cycles = timings.cycles_ms;
        Ok(())
    }
    fn poll_pip_timings(&mut self) -> bool {
        let now = std::time::Instant::now();
        let mut dirty = false;
        if self
            .timing_notice
            .is_some_and(|(_, started)| started.elapsed() >= Duration::from_secs(4))
        {
            self.timing_notice = None;
            dirty = true;
        }
        if self.timing_bypass
            || self.timing_dir.is_none()
            || self
                .timing_checked
                .is_some_and(|last| last.elapsed() < Duration::from_millis(500))
        {
            return dirty;
        }
        self.timing_checked = Some(now);
        let workspace = self
            .session
            .workspace
            .as_ref()
            .map(PathBuf::from)
            .or_else(|| std::env::current_dir().ok());
        let Some(workspace) = workspace else {
            return dirty;
        };
        let paths = motion::TimingPaths::new(self.timing_dir.as_ref().unwrap(), &workspace);
        let read = |path: &std::path::Path| std::fs::read(path).map_err(|e| e.kind());
        let snapshot = (
            self.session.workspace.clone(),
            read(&paths.global),
            read(&paths.workspace),
        );
        if self.timing_seen.as_ref() == Some(&snapshot) {
            self.timing_pending = None;
            return dirty;
        }
        // Require two stable samples so in-place writes don't briefly reset Pip.
        if self.timing_pending.as_ref() != Some(&snapshot) {
            self.timing_pending = Some(snapshot);
            return dirty;
        }
        self.timing_pending = None;
        self.timing_seen = Some(snapshot);
        let before = (
            self.timing_cycles,
            self.timing_source,
            self.timing_path.clone(),
        );
        match self.reload_pip_timings() {
            Ok(())
                if before
                    != (
                        self.timing_cycles,
                        self.timing_source,
                        self.timing_path.clone(),
                    ) =>
            {
                self.timing_notice = Some(("updated", now));
                dirty = true;
            }
            Err(_) => {
                self.timing_notice = Some(("invalid file; kept current", now));
                dirty = true;
            }
            _ => {}
        }
        dirty
    }
    fn report_pip_timings(&mut self) {
        let detail = self
            .timing_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "built-in timings".into());
        self.write(&format!("\nPip timings: {} — {detail}\n/pip reload loads saved timings for the current workspace.\n", self.timing_source));
    }
    fn submit(&mut self, state: &Arc<AppState>, rt: &tokio::runtime::Runtime) -> AppResult<bool> {
        let input = self.input.trim().to_owned();
        if self.job.is_some()
            && self.prompts.is_empty()
            && !matches!(
                input.as_str(),
                "/help" | "/quit" | "/tools" | "/pip" | "/pip reload" | "/pip settings"
            )
        {
            self.write("\nStill working. Your draft is safe here; Esc stops the current task.\n");
            return Ok(false);
        }
        if !self.prompts.is_empty()
            && !matches!(
                input.as_str(),
                "/help"
                    | "/quit"
                    | "/tools"
                    | "/pip"
                    | "/pip reload"
                    | "/pip settings"
                    | "/approve"
                    | "/deny"
                    | "/stay"
            )
        {
            self.write("\nA decision is waiting. Your draft is safe; use /approve or /deny.\n");
            return Ok(false);
        }
        self.input.commit();
        if input.is_empty() {
            return Ok(false);
        }
        if input == "/quit" {
            return Ok(true);
        }
        if input == "/tools" {
            self.open_picker(picker::Kind::Tools, state, rt)?;
            return Ok(false);
        }
        if input == "/pip settings" {
            self.open_pip_settings()?;
            return Ok(false);
        }
        if input == "/pip" || input == "/pip reload" {
            if input == "/pip reload" {
                self.timing_bypass = false;
                if let Err(error) = self.reload_pip_timings() {
                    self.write(&format!(
                        "\nCould not reload Pip timings: {error}. Keeping current timings.\n"
                    ));
                    return Ok(false);
                }
            }
            self.report_pip_timings();
            return Ok(false);
        }
        if input == "/help" {
            self.write("\n/model KEY • /models • /new • /resume ID • /sessions • /tools • /pip • /pip reload • /pip settings • /quit\nCtrl+P models · Ctrl+R sessions · Ctrl+O tool details · Ctrl+G Pip settings · Tab completes commands\nArrows edit · Home/End · Ctrl+W delete word · Ctrl+U clear · Up/Down history\nDuring approvals: /approve or /deny. Branch: /approve creates the proposed branch, /stay keeps it. File writes are staged; shell commands can change files directly.\n");
            return Ok(false);
        }
        if let Some(prompt) = self.prompts.front() {
            if !matches!(input.as_str(), "/approve" | "/deny" | "/stay") {
                self.write("\nAnswer the pending approval with /approve or /deny.\n");
                return Ok(false);
            }
            if input == "/stay" && !matches!(prompt, Prompt::Tool { branch: true, .. }) {
                self.write("\n/stay applies only to branch decisions.\n");
                return Ok(false);
            }
            let prompt = self.prompts.pop_front().unwrap();
            self.activity.resume_work();
            match prompt {
                Prompt::Tool { id, branch } => {
                    let delivered = runtime::respond_tool_call(
                        state,
                        id,
                        match input.as_str() {
                            "/deny" => Decision::Deny,
                            "/stay" => Decision::Stay,
                            _ if branch => Decision::Branch,
                            _ => Decision::Approve,
                        },
                    );
                    if !delivered {
                        self.write("\nApproval is no longer waiting.\n");
                    }
                }
                Prompt::Plan(plan) => {
                    if !runtime::respond_plan(
                        state,
                        plan.id,
                        if input == "/approve" {
                            plan::PlanDecision::Approve { plan: plan.plan }
                        } else {
                            plan::PlanDecision::Reject
                        },
                    ) {
                        self.write("\nPlan is no longer waiting.\n");
                    }
                }
                Prompt::Edits(review) => {
                    let decision = if input == "/approve" {
                        changeset::ChangesetDecision::apply_all(&review)
                    } else {
                        changeset::ChangesetDecision::reject_all()
                    };
                    // Active reviews only send a oneshot. Offline resolution may verify;
                    // run it as a job so input and cancellation remain responsive.
                    if self.job.is_some() {
                        if !runtime::respond_waiting_changeset(state, &review.id, decision) {
                            self.write("\nReview is no longer waiting. Resume after this turn.\n");
                        }
                    } else {
                        let state = state.clone();
                        let id = self.session.id.clone();
                        let (tx, rx) = mpsc::sync_channel(1);
                        self.events = Some(rx);
                        self.activity.begin("Applying your review");
                        self.job = Some(rt.spawn(async move {
                            let _lock = runtime::conversation_lock(&state, &id)?;
                            if let Some(review) =
                                runtime::respond_changeset(&state, review.id, decision).await?
                            {
                                let _ = tx.send(ChatEvent::ChangesetResolved { review });
                            }
                            Ok(())
                        }));
                    }
                }
            }
            return Ok(false);
        }
        if self.job.is_some() {
            self.write("\nA turn is running. Esc cancels it.\n");
            return Ok(false);
        }
        if input == "/sessions" || input == "/resume" {
            self.open_picker(picker::Kind::Sessions, state, rt)?;
        } else if input == "/models" || input == "/model" {
            self.open_picker(picker::Kind::Models, state, rt)?;
        } else if input == "/new" || input.starts_with("/resume ") || input.starts_with("/model ") {
            if input == "/new" && self.session.id.is_empty() {
                self.open_picker(picker::Kind::Models, state, rt)?;
                return Ok(false);
            }
            let resume = input.strip_prefix("/resume ").map(str::to_owned);
            let model = input.strip_prefix("/model ").map(str::to_owned);
            let new = runtime::prepare_session(
                state,
                runtime::SessionOptions {
                    conversation: if input == "/new" {
                        None
                    } else {
                        resume.clone().or_else(|| {
                            (!self.session.id.is_empty()).then(|| self.session.id.clone())
                        })
                    },
                    model: if resume.is_some() {
                        None
                    } else {
                        Some(model.unwrap_or_else(|| self.session.model.clone()))
                    },
                    workspace: if input == "/new" {
                        self.session.workspace.as_ref().map(PathBuf::from)
                    } else {
                        None
                    },
                },
            )?;
            self.session = new;
            self.timing_checked = None;
            self.timing_seen = None;
            self.timing_pending = None;
            self.restore(state)?;
        } else if input.starts_with('/') {
            self.write("\nUnknown command. /help lists terminal commands.\n");
        } else {
            if self.session.id.is_empty() {
                self.input.insert(&input);
                self.open_picker(picker::Kind::Models, state, rt)?;
                return Ok(false);
            }
            let (tx, rx) = mpsc::sync_channel(1024);
            self.events = Some(rx);
            let state = state.clone();
            let id = self.session.id.clone();
            let args = agent::RunArgs {
                conversation_id: id.clone(),
                model: self.session.model.clone(),
                content: input,
                use_tools: !self.no_tools,
                images: vec![],
                attachments: vec![],
            };
            let tools = !self.no_tools;
            self.cancel_requested = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let cancelled = self.cancel_requested.clone();
            self.activity.begin(if tools {
                "Connecting tools"
            } else {
                "Getting the model ready"
            });
            self.job = Some(rt.spawn(async move {
                let sink = |event| {
                    if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
                        runtime::stop_chat(&state, &id);
                        return Err(AppError::Other("Turn cancelled".into()));
                    }
                    tx.try_send(event).map_err(|_| {
                        runtime::stop_chat(&state, &id);
                        AppError::Other("Terminal event queue closed or full; the turn was stopped. Resume from saved history.".into())
                    })
                };
                runtime::with_capabilities(runtime::Capabilities::Terminal, async {
                    if tools {
                        match tokio::time::timeout(Duration::from_secs(10), runtime::start_mcp_report(&state)).await {
                            Ok(errors) => for text in errors { let _ = tx.try_send(ChatEvent::Notice { text }); },
                            Err(_) => { let _ = tx.try_send(ChatEvent::Notice { text: "MCP startup timed out; continuing with available tools.".into() }); }
                        }
                    }
                    if cancelled.load(std::sync::atomic::Ordering::SeqCst) { return Ok(()); }
                    let result = crate::place::asked(agent::run(&state, args, &sink)).await;
                    runtime::stop_chat(&state, &id);
                    result
                }).await
            }));
        }
        Ok(false)
    }
}

fn drive(state: &Arc<AppState>, rt: &tokio::runtime::Runtime, app: &mut App) -> AppResult<()> {
    let mut dirty = true;
    let mut last_tick = std::time::Instant::now();
    loop {
        dirty |= app.poll_pip_timings();
        dirty |= app.poll_models();
        if let Some(rx) = &app.events {
            let events: Vec<_> = rx.try_iter().take(1024).collect();
            dirty |= !events.is_empty();
            for event in events {
                app.receive(event);
            }
        }
        if app.job.as_ref().is_some_and(|job| job.is_finished()) {
            dirty = true;
            // Drain events again after joining: final events must precede cleanup.
            let result = rt.block_on(app.job.take().unwrap());
            if let Some(rx) = app.events.take() {
                for event in rx.try_iter() {
                    app.receive(event);
                }
            }
            app.poll_models();
            if let Some(picker) = &mut app.picker
                && picker.loading
            {
                picker.loading = false;
                picker.notice = "Could not load models. Check your server; Ctrl+R retries.".into();
            }
            app.prompts.clear();
            app.activity.finish(if app.cancelling {
                "Stopped"
            } else if matches!(&result, Ok(Ok(()))) {
                "Ready for the next step"
            } else {
                "Something went wrong — see the transcript"
            });
            if !app.cancelling && matches!(&result, Ok(Ok(()))) {
                app.pip.borrow_mut().gesture(motion::Gesture::Done);
            }
            app.cancelling = false;
            match result {
                Ok(Ok(())) => {}
                Ok(Err(e)) => app.write(&format!("\nError: {e}\n")),
                Err(e) => app.write(&format!("\nTask ended: {e}\n")),
            }
        }
        if dirty {
            screen::draw(app)?;
            dirty = false;
            last_tick = std::time::Instant::now();
        }
        let tick = if app.pip.borrow().still() {
            Duration::from_secs(1)
        } else {
            Duration::from_millis(33)
        };
        if (app.job.is_some() || app.pip.borrow().animate()) && last_tick.elapsed() >= tick {
            screen::draw_activity(app, false)?;
            last_tick = std::time::Instant::now();
        }
        if !event::poll(Duration::from_millis(33))? {
            continue;
        }
        dirty = true;
        let event = event::read()?;
        if let Some(panel) = &mut app.pip_settings {
            if let Event::Key(key) = event
                && key.kind != KeyEventKind::Release
            {
                match panel.key(key.code) {
                    Ok(true) => app.pip_settings = None,
                    Ok(false) => {}
                    Err(e) => panel.notice = format!("Could not update settings: {e}"),
                }
            }
            continue;
        }
        if matches!(&event, Event::Key(key) if key.kind != KeyEventKind::Release && key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('g'))
        {
            if let Err(e) = app.open_pip_settings() {
                app.write(&format!("\nCould not open Pip settings: {e}\n"));
            }
            continue;
        }
        if app.picker.is_some() {
            if let Err(error) = handle_picker(app, state, rt, event)
                && let Some(picker) = &mut app.picker
            {
                picker.notice = error.to_string();
            }
            continue;
        }
        match event {
            Event::Paste(text) => {
                if app.input.len() + text.len() <= 64_000 {
                    app.input.insert(&screen::safe_text(&text));
                }
            }
            Event::Key(key) if key.kind != KeyEventKind::Release => match key.code {
                KeyCode::Esc | KeyCode::Char('c')
                    if key.code == KeyCode::Esc
                        || key.modifiers.contains(KeyModifiers::CONTROL) =>
                {
                    if app.job.is_some() {
                        app.cancel_requested
                            .store(true, std::sync::atomic::Ordering::SeqCst);
                        runtime::stop_chat(state, &app.session.id);
                        app.prompts.clear();
                        if app.cancelling
                            && let Some(job) = &app.job
                        {
                            job.abort();
                        }
                        app.cancelling = true;
                        app.write("\nCancellation requested. Press Esc again to stop waiting.\n");
                    } else if key.code != KeyCode::Esc {
                        return Ok(());
                    }
                }
                KeyCode::Char('p') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    if let Err(error) = app.open_picker(picker::Kind::Models, state, rt) {
                        app.write(&format!("\n{error}\n"));
                    }
                }
                KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    if let Err(error) = app.open_picker(picker::Kind::Sessions, state, rt) {
                        app.write(&format!("\n{error}\n"));
                    }
                }
                KeyCode::Char('o') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    if let Err(error) = app
                        .open_picker(picker::Kind::Tools, state, rt)
                        .and_then(|_| app.select_picker(state))
                    {
                        app.write(&format!("\n{error}\n"));
                    }
                }
                KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    app.input.clear()
                }
                KeyCode::Char('w') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    app.input.kill_word()
                }
                KeyCode::Char('k') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    app.input.kill_to_end()
                }
                KeyCode::Char('a') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    app.input.home()
                }
                KeyCode::Char('e') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    app.input.end()
                }
                KeyCode::Left
                    if key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    app.input.word_left()
                }
                KeyCode::Right
                    if key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    app.input.word_right()
                }
                KeyCode::Left => app.input.left(),
                KeyCode::Right => app.input.right(),
                KeyCode::Home => app.input.home(),
                KeyCode::End => app.input.end(),
                KeyCode::Delete => app.input.delete(),
                KeyCode::Up => app.input.vertical(false),
                KeyCode::Down => app.input.vertical(true),
                KeyCode::Tab => {
                    const COMMANDS: &[&str] = &[
                        "/help",
                        "/pip",
                        "/pip reload",
                        "/pip settings",
                        "/models",
                        "/sessions",
                        "/tools",
                        "/new",
                        "/resume",
                        "/quit",
                        "/approve",
                        "/deny",
                        "/stay",
                    ];
                    let matches: Vec<_> = COMMANDS
                        .iter()
                        .filter(|cmd| {
                            cmd.starts_with(app.input.trim()) && app.input.starts_with('/')
                        })
                        .collect();
                    if matches.len() == 1 {
                        app.input.clear();
                        app.input.insert(matches[0]);
                    } else if !matches.is_empty() {
                        app.write(&format!(
                            "\n{}\n",
                            matches.into_iter().copied().collect::<Vec<_>>().join("  ")
                        ));
                    }
                }
                KeyCode::PageUp => app.scroll = app.scroll.saturating_add(10),
                KeyCode::PageDown => app.scroll = app.scroll.saturating_sub(10),
                KeyCode::Enter
                    if key
                        .modifiers
                        .intersects(KeyModifiers::ALT | KeyModifiers::SHIFT) =>
                {
                    app.input.insert("\n")
                }
                KeyCode::Enter => {
                    app.scroll = 0;
                    match app.submit(state, rt) {
                        Ok(true) => return Ok(()),
                        Ok(false) => {}
                        Err(e) => app.write(&format!("\nError: {e}\n")),
                    }
                }
                KeyCode::Backspace => {
                    app.input.backspace();
                }
                KeyCode::Char(c)
                    if !key.modifiers.contains(KeyModifiers::CONTROL)
                        && app.input.len() < 64_000 =>
                {
                    app.input.insert(&c.to_string());
                }
                _ => {}
            },
            _ => {}
        }
    }
}

fn handle_picker(
    app: &mut App,
    state: &Arc<AppState>,
    rt: &tokio::runtime::Runtime,
    event: Event,
) -> AppResult<()> {
    let Some(picker) = &mut app.picker else {
        return Ok(());
    };
    match event {
        Event::Key(key) if key.kind != KeyEventKind::Release => match key.code {
            KeyCode::Esc | KeyCode::Char('c')
                if key.code == KeyCode::Esc || key.modifiers.contains(KeyModifiers::CONTROL) =>
            {
                if picker.details.is_some() {
                    picker.details = None;
                    picker.scroll = 0;
                } else {
                    if picker.loading {
                        if let Some(job) = &app.job {
                            job.abort();
                        }
                        app.cancelling = true;
                    }
                    app.picker = None;
                }
            }
            KeyCode::Char('r')
                if key.modifiers.contains(KeyModifiers::CONTROL)
                    && picker.kind == picker::Kind::Models
                    && !picker.loading =>
            {
                app.open_picker(picker::Kind::Models, state, rt)?;
            }
            KeyCode::Up => {
                if picker.details.is_some() {
                    picker.scroll = picker.scroll.saturating_sub(1);
                } else {
                    picker.move_by(-1);
                }
            }
            KeyCode::Down => {
                if picker.details.is_some() {
                    picker.scroll = picker.scroll.saturating_add(1);
                } else {
                    picker.move_by(1);
                }
            }
            KeyCode::PageUp => {
                if picker.details.is_some() {
                    picker.scroll = picker.scroll.saturating_sub(10);
                } else {
                    picker.move_by(-10);
                }
            }
            KeyCode::PageDown => {
                if picker.details.is_some() {
                    picker.scroll = picker.scroll.saturating_add(10);
                } else {
                    picker.move_by(10);
                }
            }
            KeyCode::Enter => app.select_picker(state)?,
            KeyCode::Backspace if picker.details.is_none() => {
                picker.query.pop();
                picker.selected = 0;
            }
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && picker.details.is_none()
                    && picker.query.len() < 256 =>
            {
                picker.query.push(c);
                picker.selected = 0;
            }
            _ => {}
        },
        Event::Paste(text) if picker.details.is_none() => {
            picker.query = screen::safe_text(&text).chars().take(256).collect();
            picker.selected = 0;
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn watcher_debounces_changes_and_follows_workspace() {
        let root = std::env::temp_dir().join(format!("pip-watch-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::create_dir_all(root.join("b")).unwrap();
        let mut app = App::new(
            runtime::Session {
                id: "test".into(),
                model: "test".into(),
                workspace: Some(root.join("a").display().to_string()),
            },
            true,
        );
        app.timing_dir = Some(root.clone());
        let mut timings = motion::Timings::default();
        timings.cycles_ms[0] = 1200;
        std::fs::write(
            root.join("pip-timings.json"),
            serde_json::to_vec(&timings).unwrap(),
        )
        .unwrap();
        assert!(!app.poll_pip_timings());
        assert_eq!(app.timing_source, "defaults");
        app.timing_checked = None;
        assert!(app.poll_pip_timings());
        assert_eq!(app.timing_cycles[0], 1200);
        assert_eq!(app.timing_notice.unwrap().0, "updated");
        timings.cycles_ms[0] = 2300;
        std::fs::write(
            root.join("b/outrein-pip-timings.json"),
            serde_json::to_vec(&timings).unwrap(),
        )
        .unwrap();
        app.session.workspace = Some(root.join("b").display().to_string());
        for _ in 0..2 {
            app.timing_checked = None;
            app.poll_pip_timings();
        }
        assert_eq!(app.timing_source, "workspace");
        assert_eq!(app.timing_cycles[0], 2300);
        std::fs::write(root.join("b/outrein-pip-timings.json"), "broken").unwrap();
        for _ in 0..2 {
            app.timing_checked = None;
            app.poll_pip_timings();
        }
        assert_eq!(app.timing_cycles[0], 2300);
        assert_eq!(app.timing_notice.unwrap().0, "invalid file; kept current");
        app.timing_bypass = true;
        app.session.workspace = Some(root.join("a").display().to_string());
        for _ in 0..2 {
            app.timing_checked = None;
            app.poll_pip_timings();
        }
        assert_eq!(app.timing_cycles[0], 2300);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn reload_timings_preserves_active_source_on_invalid_file() {
        let root = std::env::temp_dir().join(format!("pip-reload-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("work")).unwrap();
        let paths = motion::TimingPaths::new(&root, &root.join("work"));
        let mut app = App::new(
            runtime::Session {
                id: "test".into(),
                model: "test".into(),
                workspace: Some(root.join("work").display().to_string()),
            },
            true,
        );
        app.timing_dir = Some(root.clone());
        app.reload_pip_timings().unwrap();
        assert_eq!(app.timing_source, "defaults");
        std::fs::write(
            &paths.global,
            serde_json::to_vec(&motion::Timings::default()).unwrap(),
        )
        .unwrap();
        app.reload_pip_timings().unwrap();
        assert_eq!(app.timing_source, "global");
        std::fs::write(&paths.workspace, "invalid").unwrap();
        assert!(app.reload_pip_timings().is_err());
        assert_eq!(app.timing_source, "global");
        assert_eq!(app.timing_path.as_ref(), Some(&paths.global));
        std::fs::remove_file(&paths.workspace).unwrap();
        std::fs::remove_file(&paths.global).unwrap();
        app.reload_pip_timings().unwrap();
        assert_eq!(app.timing_source, "defaults");
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn pip_options_offer_explicit_fallback_and_reduced_motion() {
        let options = Options::try_parse_from(["tui", "--pip", "text", "--reduce-motion"]).unwrap();
        assert_eq!(options.pip, pip::Mode::Text);
        assert!(options.reduce_motion);
        let options = Options::try_parse_from(["tui", "--pip", "off"]).unwrap();
        assert_eq!(options.pip, pip::Mode::Off);
    }
    #[test]
    fn terminal_parser_and_prompt_queue() {
        let options =
            Options::try_parse_from(["tui", "--model", "ollama::small", "--no-tools"]).unwrap();
        assert!(options.no_tools);
        assert_eq!(options.model.as_deref(), Some("ollama::small"));
        let mut app = App::new(
            runtime::Session {
                id: "test".into(),
                model: "m".into(),
                workspace: None,
            },
            false,
        );
        app.receive(ChatEvent::PlanReady {
            plan: plan::PlanView {
                id: "plan".into(),
                plan: "Do it".into(),
                status: plan::PlanStatus::Pending,
                round: 1,
            },
        });
        app.receive(ChatEvent::Delta {
            text: "hello\x1b[2J".into(),
        });
        assert_eq!(app.prompts.len(), 1);
        assert!(!app.transcript.contains('\x1b'));
        app.write(&"é".repeat(150_000));
        assert!(app.transcript.len() <= 256_000);
    }
}
