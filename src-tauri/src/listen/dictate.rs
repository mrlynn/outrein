//! Dictation: the person says a prompt, and the words land in the message box
//! for them to read, change and send. Nothing is ever sent from here.
//!
//! The microphone opens at once, while the speech model still loads, so nobody
//! waits to start talking. Each stretch of speech is turned into words as soon
//! as it ends, so little is left to do at the end. The sound stays in memory
//! and is dropped with the dictation.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{mpsc, oneshot, watch};

use super::barge::{Cue, Detector, Hold, Overlap, WhileSpeaking, set_sensitivity, while_speaking};
use super::ears::{BUSY, Ears};
use super::echo;
use super::models::Kind;
use super::sound::{Cutter, Piece, RATE, Resampler, loudness};
use super::{Heard, LIVE, MicAccess, macos, session, words};
use crate::AppState;
use crate::error::{AppError, AppResult};

/// Dictation ends by itself here, with everything said so far.
pub const LIMIT: Duration = Duration::from_secs(120);
/// How long the model stays in memory for the next one.
const WARM: Duration = Duration::from_secs(120);
/// Hands free, this much quiet after the pause that ends a piece ends the
/// turn: about a second in all, so a breath halfway doesn't.
const HUSH: Duration = Duration::from_millis(300);
/// Hands free, the microphone doesn't stay open longer than this for nothing.
const NOBODY: Duration = Duration::from_secs(45);
const TICK: Duration = Duration::from_millis(250);
/// Ticks without anything on screen that shows the microphone is open.
const UNSEEN: u32 = 8;
/// The clock on the wall ran this far ahead: the Mac was asleep.
const SLEPT: Duration = Duration::from_secs(5);

/// Words that come up when people talk to a coding assistant, so the model
/// spells them the way they are written. The same for everyone: nothing from
/// the person's files or chats goes in here.
const GLOSSARY: &str = "Outrein, Pip, TypeScript, JavaScript, Python, Rust, Swift, React, Next.js, Node.js, npm, Tauri, Vite, Vitest, Cargo, MongoDB, PostgreSQL, SQLite, Redis, Docker, Kubernetes, GitHub, git rebase, pull request, API, JSON, YAML, CLI, regex, async, await, localhost, webhook, LLM, GGUF, Ollama, llama.cpp, MLX";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    /// macOS is asking whether Outrein may use the microphone.
    Permission,
    /// The microphone is opening. Nothing is heard yet.
    Preparing,
    Recording,
    /// The microphone is closed and the last words are on their way.
    Finishing,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dictation {
    pub id: u64,
    pub phase: Phase,
    /// When the microphone opened, in Unix milliseconds.
    pub since: Option<i64>,
    pub limit_seconds: u64,
}

/// How it ended, for the window that asked.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "how", rename_all = "camelCase")]
pub enum Outcome {
    /// `note` says why it ended by itself, or that something is missing.
    Text {
        text: String,
        note: Option<String>,
    },
    /// Hands free only: no words came. `waited` when nobody spoke for a while.
    Nothing {
        waited: bool,
    },
    Cancelled,
    /// macOS doesn't let Outrein use the microphone.
    Denied,
    Failed {
        why: String,
    },
}

#[derive(Clone, Serialize)]
struct Ended {
    id: u64,
    #[serde(flatten)]
    outcome: Outcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Done,
    Cancel,
}

struct Running {
    now: Dictation,
    end: watch::Sender<Option<End>>,
    /// Talk asked to keep listening while Pip speaks, and echo cancellation
    /// started. Then Pip may speak with the microphone open.
    overlap: bool,
}

struct Desk {
    running: Option<Running>,
    last: u64,
    /// The model of the last dictation, kept for the next.
    warm: Option<Arc<Ears>>,
}

static DESK: Mutex<Desk> = Mutex::new(Desk {
    running: None,
    last: 0,
    warm: None,
});

pub fn current() -> Option<Dictation> {
    DESK.lock().unwrap().running.as_ref().map(|r| r.now.clone())
}

/// Pip may speak while this dictation is open: Talk with Pip, with cut-in.
pub fn overlap() -> bool {
    DESK.lock()
        .unwrap()
        .running
        .as_ref()
        .is_some_and(|r| r.overlap)
}

/// Talk says Pip is still in his speaking turn, including the gap between
/// sentences. The microphone then holds sound for a cut-in instead of
/// writing it down as the person's next words.
pub fn pip_talking(on: bool) {
    PIP_TALKING.store(on, Ordering::Relaxed);
}

static PIP_TALKING: AtomicBool = AtomicBool::new(false);

fn pip_now() -> bool {
    PIP_TALKING.load(Ordering::Relaxed) || crate::speak::speaking()
}

/// Whether this Mac can keep listening while Pip speaks.
pub fn barge_ready() -> bool {
    echo::available()
}

/// Low, Normal or High. Low is the default: fewer false cut-ins.
pub fn cut_in_sensitivity(name: &str) {
    set_sensitivity(name);
}

/// Decided before the session is visible, so speech never sees a cut-in
/// listener that is not yet marked as overlapping.
pub fn overlap_for(barge: bool, hands_free: bool, echo_ready: bool) -> bool {
    matches!(
        while_speaking(barge && hands_free, echo_ready),
        WhileSpeaking::Listen
    )
}

/// Probe first, then publish. The speech guard must not see the session
/// while overlap is still false.
pub fn ready_then_publish(
    barge: bool,
    hands_free: bool,
    probe: impl FnOnce() -> bool,
    publish: impl FnOnce(bool),
) -> bool {
    let overlap = overlap_for(barge, hands_free, probe());
    publish(overlap);
    overlap
}

#[cfg(test)]
pub fn arm_for_test(overlap: bool) {
    let mut desk = DESK.lock().unwrap();
    desk.last += 1;
    let (end, _) = watch::channel(None);
    desk.running = Some(Running {
        now: Dictation {
            id: desk.last,
            phase: Phase::Preparing,
            since: None,
            limit_seconds: LIMIT.as_secs(),
        },
        end,
        overlap,
    });
}

#[cfg(test)]
pub fn disarm_for_test() {
    DESK.lock().unwrap().running = None;
}

fn end(how: End) {
    if let Some(r) = &DESK.lock().unwrap().running {
        r.end.send_if_modified(|was| {
            // A cancel overrules a done, never the other way round.
            let news = *was != Some(End::Cancel) && *was != Some(how);
            if news {
                *was = Some(how);
            }
            news
        });
    }
}

/// Closes the microphone and turns what was said into words.
pub fn done() {
    end(End::Done);
}

/// Closes the microphone and throws everything away.
pub fn cancel() {
    end(End::Cancel);
}

/// Lets go of a model that is only waiting for the next dictation, because a
/// call needs it.
pub async fn make_way() {
    let warm = DESK.lock().unwrap().warm.take();
    if let Some(ears) = warm {
        ears.stop().await;
    }
}

/// Why dictation can't work on this Mac, if it can't.
pub fn problem() -> Option<String> {
    macos::problem().map(|_| "Dictation needs a Mac with macOS 14.4 or later.".into())
}

fn closing() -> bool {
    let desk = DESK.lock().unwrap();
    desk.running
        .as_ref()
        .is_some_and(|r| *r.end.borrow() == Some(End::Cancel))
}

/// Starts it. The rest comes as events: `dictation-state`, `dictation-level`
/// and, once, `dictation-ended`. `hands_free` ends it at a pause, which is how
/// turns pass in a conversation. `barge` keeps the microphone open while Pip
/// speaks, when this Mac can cancel the echo of his voice.
pub async fn start(app: &AppHandle, hands_free: bool, barge: bool) -> AppResult<Dictation> {
    if let Some(p) = problem() {
        return Err(AppError::Other(p));
    }
    let state = app.state::<AppState>();
    if !Kind::Words.is_here(&state.data_dir) {
        return Err(AppError::Other(
            "Pip needs its speech model first. It is about 1 GB, once.".into(),
        ));
    }
    if session::current().is_some() {
        return Err(AppError::Other(
            "Pip is writing down a call. Dictate when it is over.".into(),
        ));
    }
    // One that was just cancelled may still be closing the microphone.
    let began = Instant::now();
    while closing() && began.elapsed() < Duration::from_secs(8) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // Decide overlap before the session is visible. The probe can take about a
    // second, and speech used to see the listener with overlap still false.
    let echo_ready = if barge && hands_free {
        let probed = Instant::now();
        let ready = tauri::async_runtime::spawn_blocking(echo::available)
            .await
            .unwrap_or(false);
        eprintln!(
            "talk: echo probe {} in {} ms",
            if ready { "ready" } else { "unavailable" },
            probed.elapsed().as_millis()
        );
        ready
    } else {
        false
    };
    let mut asked_rx = None;
    let mut published = None;
    let listen_through = ready_then_publish(
        barge,
        hands_free,
        || echo_ready,
        |overlap| {
            let mut desk = DESK.lock().unwrap();
            if desk.running.is_some() {
                published = Some(Err(AppError::Other(BUSY.into())));
                return;
            }
            desk.last += 1;
            let now = Dictation {
                id: desk.last,
                phase: Phase::Preparing,
                since: None,
                limit_seconds: LIMIT.as_secs(),
            };
            let (end, asked) = watch::channel(None);
            desk.running = Some(Running {
                now: now.clone(),
                end,
                overlap,
            });
            asked_rx = Some(asked);
            published = Some(Ok(now));
        },
    );
    let now = match published {
        Some(Ok(now)) => now,
        Some(Err(e)) => return Err(e),
        None => return Err(AppError::Other(BUSY.into())),
    };
    let asked = asked_rx.expect("dictation start publishes a stop signal");
    tell(app);
    if !listen_through {
        // Pip stops talking before the microphone opens.
        crate::speak::stop(app).await;
    }
    tauri::async_runtime::spawn(run(app.clone(), now.id, hands_free, listen_through, asked));
    Ok(now)
}

fn tell(app: &AppHandle) {
    let _ = app.emit("dictation-state", current());
}

fn phase(app: &AppHandle, phase: Phase) {
    if let Some(r) = &mut DESK.lock().unwrap().running {
        r.now.phase = phase;
        if phase == Phase::Recording {
            r.now.since = Some(chrono::Utc::now().timestamp_millis());
        }
    }
    tell(app);
}

async fn run(
    app: AppHandle,
    id: u64,
    hands_free: bool,
    barge: bool,
    mut asked: watch::Receiver<Option<End>>,
) {
    let outcome = match work(&app, hands_free, barge, &mut asked).await {
        Ok(o) => o,
        Err(why) => Outcome::Failed { why },
    };
    if matches!(outcome, Outcome::Text { .. }) {
        crate::talktime::transcribed();
    }
    on_screen(&app, None).await;
    pip_talking(false);
    DESK.lock().unwrap().running = None;
    // Only the main window has the box the words are for.
    let _ = app.emit_to("main", "dictation-ended", Ended { id, outcome });
    tell(&app);
    tokio::time::sleep(WARM).await;
    let idle = {
        let desk = DESK.lock().unwrap();
        desk.last == id && desk.running.is_none()
    };
    if idle {
        make_way().await;
    }
}

/// Waits for the person to end it, and says how.
async fn told(asked: &mut watch::Receiver<Option<End>>) -> End {
    match asked.wait_for(Option::is_some).await {
        Ok(how) => how.unwrap_or(End::Cancel),
        Err(_) => End::Cancel,
    }
}

async fn cancelled(asked: &mut watch::Receiver<Option<End>>) {
    let _ = asked.wait_for(|e| *e == Some(End::Cancel)).await;
}

/// Asks macOS for the microphone when it was never asked. A yes that comes
/// after the person gave up opens nothing.
async fn allowed(app: &AppHandle, asked: &mut watch::Receiver<Option<End>>) -> Result<(), Outcome> {
    match macos::mic_access() {
        MicAccess::Yes => return Ok(()),
        MicAccess::No => return Err(Outcome::Denied),
        MicAccess::NotAsked => {}
    }
    phase(app, Phase::Permission);
    let (tx, answer) = oneshot::channel();
    let tx = Mutex::new(Some(tx));
    macos::ask_for_mic(move |yes| {
        if let Some(tx) = tx.lock().unwrap().take() {
            let _ = tx.send(yes);
        }
    });
    let yes = tokio::select! {
        biased;
        _ = told(asked) => return Err(Outcome::Cancelled),
        yes = answer => yes.unwrap_or(false),
    };
    if !yes {
        return Err(Outcome::Denied);
    }
    phase(app, Phase::Preparing);
    Ok(())
}

/// The words of every piece, in order, and whether some are missing.
type Written = Result<(Vec<String>, bool), String>;

/// Loads the model, then writes down pieces until there are no more.
async fn write_down(
    ears: Arc<Ears>,
    fresh: bool,
    mut pieces: mpsc::UnboundedReceiver<Piece>,
) -> Written {
    if fresh {
        ears.ready(&|_| {}).await?;
    }
    let (mut out, mut missing) = (Vec::new(), false);
    while let Some(p) = pieces.recv().await {
        match ears.transcribe(&p.samples, Some(GLOSSARY)).await {
            Ok(text) if words(&text).is_empty() || is_glossary(&text) => {}
            Ok(text) => out.push(text),
            Err(e) => {
                eprintln!("dictation: {e}");
                missing = true;
            }
        }
    }
    Ok((out, missing))
}

/// Given a list of words and next to no sound, a speech model can read the
/// list out. Nobody says four of its terms in its order.
fn is_glossary(text: &str) -> bool {
    let said = words(text);
    said.len() >= 4 && words(GLOSSARY).windows(said.len()).any(|w| w == said)
}

fn result((said, missing): (Vec<String>, bool), note: Option<&str>) -> Outcome {
    if said.is_empty() {
        let why = if missing {
            "The speech model couldn't write that down. Try again."
        } else {
            "I didn't hear any words. Check which microphone your Mac uses, and try again."
        };
        return Outcome::Failed { why: why.into() };
    }
    let lost = missing.then_some("Some words are missing. Read it through before you send it.");
    Outcome::Text {
        text: said.join(" "),
        note: lost.or(note).map(str::to_string),
    }
}

/// The model, warm from last time or started now, and whether it is new.
async fn ears(state: &AppState) -> Result<(Arc<Ears>, bool), String> {
    let warm = DESK.lock().unwrap().warm.take();
    let (ears, fresh) = match warm {
        Some(e) => (e, false),
        None => (Arc::new(Ears::new(&state.data_dir)?), true),
    };
    *LIVE.lock().unwrap() = Arc::downgrade(&ears);
    Ok((ears, fresh))
}

async fn work(
    app: &AppHandle,
    hands_free: bool,
    barge: bool,
    asked: &mut watch::Receiver<Option<End>>,
) -> Result<Outcome, String> {
    if let Err(o) = allowed(app, asked).await {
        return Ok(o);
    }
    let state = app.state::<AppState>();
    let (ears, fresh) = ears(&state).await?;
    let (work, pieces) = mpsc::unbounded_channel();
    let mut writer = tokio::spawn(write_down(ears.clone(), fresh, pieces));
    let result = listen(
        app,
        hands_free,
        barge,
        asked,
        work,
        &mut writer,
        ears.clone(),
    )
    .await;
    let ready = match &result {
        Ok(Outcome::Text { .. }) => true,
        // Thrown away while it still worked: what it was doing goes too.
        _ => {
            let finished = writer.is_finished();
            if !finished {
                writer.abort();
                // It has the engine too. A call that starts next needs it free.
                let _ = (&mut writer).await;
            }
            finished || !fresh
        }
    };
    if ready && result.is_ok() {
        DESK.lock().unwrap().warm = Some(ears);
    } else {
        ears.stop().await;
    }
    result
}

/// Hears in a conversation when the person has finished.
#[derive(Default)]
struct Turn {
    /// When the last piece ended.
    spoke: Option<Instant>,
}

impl Turn {
    /// `talking` while a piece is still open. Some(true) when nobody said a thing.
    fn over(&self, now: Instant, talking: bool, opened: Instant) -> Option<bool> {
        if talking {
            return None;
        }
        match self.spoke {
            Some(at) => (now.saturating_duration_since(at) >= HUSH).then_some(false),
            None => (now.saturating_duration_since(opened) >= NOBODY).then_some(true),
        }
    }
}

/// What to do at a tick, if the microphone has to close.
struct Watcher {
    began: Instant,
    wall: SystemTime,
    unseen: u32,
}

impl Watcher {
    fn new() -> Self {
        Self {
            began: Instant::now(),
            wall: SystemTime::now(),
            unseen: 0,
        }
    }

    /// Why it has to end now. What was said is kept.
    fn over(&mut self, now: Instant, wall: SystemTime, seen: bool) -> Option<&'static str> {
        let took = now.saturating_duration_since(self.began);
        let on_the_wall = wall.duration_since(self.wall).unwrap_or_default();
        self.unseen = if seen { 0 } else { self.unseen + 1 };
        if took >= LIMIT {
            Some("That was two minutes, so I stopped there. Press the microphone to go on.")
        } else if on_the_wall > took + SLEPT {
            Some("I stopped when your Mac went to sleep.")
        } else if self.unseen >= UNSEEN {
            Some("I stopped because I couldn't show that the microphone was on.")
        } else {
            None
        }
    }
}

enum Mic {
    Hal(macos::Capture),
    Echo(echo::Capture),
}

impl Mic {
    fn stop(&self) {
        match self {
            Self::Hal(c) => c.stop(),
            Self::Echo(c) => c.stop(),
        }
    }
}

async fn listen(
    app: &AppHandle,
    hands_free: bool,
    barge: bool,
    asked: &mut watch::Receiver<Option<End>>,
    work: mpsc::UnboundedSender<Piece>,
    writer: &mut tokio::task::JoinHandle<Written>,
    ears: Arc<Ears>,
) -> Result<Outcome, String> {
    let (tx, mut heard) = mpsc::unbounded_channel();
    // Something shows before the microphone opens, also over another app.
    on_screen(app, Some(Duration::ZERO)).await;
    if asked.borrow().is_some() {
        return Ok(Outcome::Cancelled);
    }
    let send = Arc::new(move |h| {
        let _ = tx.send(h);
    });
    let (mic, echo) = if barge {
        let send_echo = send.clone();
        match tokio::task::spawn_blocking(move || echo::listen_to_you(send_echo)).await {
            Ok(Ok(c)) => (Mic::Echo(c), true),
            Ok(Err(why)) if crate::speak::speaking() || pip_now() => {
                return Err(why);
            }
            Ok(Err(_)) | Err(_) => (Mic::Hal(macos::listen_to_you(send)?), false),
        }
    } else {
        (Mic::Hal(macos::listen_to_you(send)?), false)
    };
    if barge && !echo {
        if let Some(r) = &mut DESK.lock().unwrap().running {
            r.overlap = false;
        }
        crate::speak::stop(app).await;
    }
    let (mut rate, mut resampler, mut cutter) = (0, Resampler::new(48_000), Cutter::new(0.0));
    let mut watcher = Watcher::new();
    let mut turn = Turn::default();
    let mut hold = Hold::new();
    let mut detector = Detector::new();
    let mut overlap = Overlap::new();
    let mut held_for_pip = false;
    let mut ducked = false;
    let (heard_tx, mut heard_words) = mpsc::unbounded_channel::<String>();
    let mut asked_words = false;
    let mut recording = false;
    let mut level = 0.0_f32;
    let mut told_level = Instant::now();
    let mut tick = tokio::time::interval(TICK);
    let mut snag = None;
    // Echo-cancelled sound can be zeros while Pip speaks. On the person's
    // turn, ten seconds of zeros means the microphone is not really open.
    let mut heard_sound = Instant::now();
    const SILENT: Duration = Duration::from_secs(10);
    const SILENCE: &str = "The microphone gives only silence. It may be muted, or the wrong one is chosen in System Settings › Sound.";

    // Ends with a note, or with the reason nothing can come of it.
    let ending: Result<Option<&str>, Outcome> = loop {
        tokio::select! {
            biased;
            how = told(asked) => break match how {
                End::Done => Ok(None),
                End::Cancel => Err(Outcome::Cancelled),
            },
            h = heard.recv() => match h {
                Some(Heard::Sound(s)) => {
                    if !recording {
                        recording = true;
                        watcher = Watcher::new();
                        phase(app, Phase::Recording);
                    }
                    if s.rate != rate {
                        rate = s.rate;
                        resampler = Resampler::new(rate);
                    }
                    level = level.max(loudness(&s.samples));
                    if s.samples.iter().any(|v| *v != 0.0) {
                        heard_sound = Instant::now();
                    }
                    if told_level.elapsed() > Duration::from_millis(120) {
                        told_level = Instant::now();
                        let _ = app.emit_to("main", "dictation-level", std::mem::take(&mut level));
                    }
                    let samples = resampler.push(&s.samples);
                    let pip = echo && overlap.hold(pip_now());
                    if pip {
                        if !held_for_pip {
                            held_for_pip = true;
                            hold.clear();
                            detector.reset();
                            detector.set_pip_talking(true);
                            cutter = Cutter::new(0.0);
                            turn = Turn::default();
                            ducked = false;
                            asked_words = false;
                        }
                        hold.push(&samples);
                        detector.sync_sensitivity();
                        let mut cue = detector.push(&samples);
                        if ducked && !asked_words && hold.samples().len() > RATE as usize / 3 {
                            asked_words = true;
                            let clip = hold.samples();
                            let ears = ears.clone();
                            let tx = heard_tx.clone();
                            tauri::async_runtime::spawn(async move {
                                if let Ok(text) = ears.transcribe(&clip, None).await {
                                    let _ = tx.send(text);
                                }
                            });
                        }
                        if cue == Cue::None
                            && let Ok(text) = heard_words.try_recv()
                        {
                            cue = detector.words(&text);
                        }
                        match cue {
                            Cue::Duck => {
                                ducked = true;
                                let duck = app.clone();
                                tauri::async_runtime::spawn(async move {
                                    crate::speak::duck(&duck, true).await;
                                });
                                let id = current().map(|d| d.id).unwrap_or(0);
                                let _ = app.emit_to("main", "dictation-duck", id);
                            }
                            Cue::Confirm => {
                                // Keep the words that started the cut-in.
                                for p in cutter.push(&hold.take()) {
                                    turn.spoke = Some(Instant::now());
                                    let _ = work.send(p);
                                }
                                held_for_pip = false;
                                ducked = false;
                                detector.reset();
                                overlap.cut_in();
                                pip_talking(false);
                                let halt = app.clone();
                                tauri::async_runtime::spawn(async move {
                                    crate::speak::stop(&halt).await;
                                });
                                let id = current().map(|d| d.id).unwrap_or(0);
                                let _ = app.emit_to("main", "dictation-barge", id);
                            }
                            Cue::Restore => {
                                ducked = false;
                                asked_words = false;
                                hold.clear();
                                let up = app.clone();
                                tauri::async_runtime::spawn(async move {
                                    crate::speak::duck(&up, false).await;
                                });
                                let id = current().map(|d| d.id).unwrap_or(0);
                                let _ = app.emit_to("main", "dictation-unduck", id);
                            }
                            Cue::None => {}
                        }
                    } else {
                        if held_for_pip {
                            // Pip finished without a cut-in: drop what he said.
                            held_for_pip = false;
                            ducked = false;
                            asked_words = false;
                            hold.clear();
                            detector.reset();
                            detector.set_pip_talking(false);
                            cutter = Cutter::new(0.0);
                            turn = Turn::default();
                            heard_sound = Instant::now();
                            let up = app.clone();
                            tauri::async_runtime::spawn(async move {
                                crate::speak::duck(&up, false).await;
                            });
                        }
                        if echo && heard_sound.elapsed() > SILENT {
                            break Err(Outcome::Failed {
                                why: SILENCE.into(),
                            });
                        }
                        for p in cutter.push(&samples) {
                            turn.spoke = Some(Instant::now());
                            let _ = work.send(p);
                        }
                        if hands_free
                            && let Some(waited) =
                                turn.over(Instant::now(), cutter.hears(), watcher.began)
                        {
                            if !waited {
                                eprintln!("talk: pause ended the turn");
                                crate::talktime::pause();
                            }
                            break if waited {
                                Err(Outcome::Nothing { waited })
                            } else {
                                Ok(None)
                            };
                        }
                    }
                }
                Some(Heard::Silent(_)) => break Err(Outcome::Failed {
                    why: SILENCE.into(),
                }),
                Some(Heard::Note(n)) => snag = Some(n),
                Some(Heard::Over) => {}
                None => break Err(Outcome::Failed { why: "The microphone closed.".into() }),
            },
            // It only ends this early when the model didn't load.
            w = &mut *writer => return Err(match w {
                Ok(Err(e)) => e,
                _ => "The speech model stopped.".into(),
            }),
            _ = tick.tick() => {
                let took = watcher.began.elapsed();
                if !recording && took > Duration::from_secs(12) {
                    let why = snag.unwrap_or_else(|| "The microphone didn't start.".into());
                    break Err(Outcome::Failed { why });
                }
                let clock = if recording { took } else { Duration::ZERO };
                let seen = on_screen(app, Some(clock)).await;
                if let Some(why) = watcher.over(Instant::now(), SystemTime::now(), seen) {
                    break Ok(Some(why));
                }
            }
        }
    };
    // The microphone closes first, whatever comes next.
    mic.stop();
    let _ = tokio::task::spawn_blocking(move || drop(mic)).await;
    let note = match ending {
        Ok(note) => note,
        Err(o) => return Ok(o),
    };
    phase(app, Phase::Finishing);
    on_screen(app, None).await;
    // What the microphone still had on its way.
    while let Ok(h) = heard.try_recv() {
        if let Heard::Sound(s) = h
            && s.rate == rate
        {
            for p in cutter.push(&resampler.push(&s.samples)) {
                let _ = work.send(p);
            }
        }
    }
    if let Some(p) = cutter.finish() {
        let _ = work.send(p);
    }
    drop(work);
    tokio::select! {
        biased;
        () = cancelled(asked) => Ok(Outcome::Cancelled),
        w = writer => match w {
            // A cough, or a door.
            Ok(Ok((said, false))) if hands_free && said.is_empty() => {
                Ok(Outcome::Nothing { waited: false })
            }
            Ok(Ok(written)) => Ok(result(written, note)),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("The speech model stopped.".into()),
        },
    }
}

/// "Pip is listening 1:42", and how much is left near the end.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn panel_words(took: Duration) -> String {
    let s = took.as_secs();
    let left = LIMIT.as_secs().saturating_sub(s);
    if left <= 15 {
        format!("{left} seconds left")
    } else {
        format!("Pip is listening  {}:{:02}", s / 60, s % 60)
    }
}

/// Keeps the open microphone in sight: in the main window while the person is
/// there, on the floating panel while they are in another app. None puts the
/// panel away. Returns whether something is really on screen.
#[cfg(target_os = "macos")]
async fn on_screen(app: &AppHandle, clock: Option<Duration>) -> bool {
    let (tx, rx) = oneshot::channel();
    let handle = app.clone();
    let asked = app.run_on_main_thread(move || {
        let here = handle
            .get_webview_window("main")
            .is_some_and(|w| w.is_focused().unwrap_or(false));
        let seen = match clock {
            Some(took) if !here => super::panel::show(&panel_words(took), true, done, cancel),
            _ => {
                super::panel::hide();
                true
            }
        };
        let _ = tx.send(seen);
    });
    // A main thread that is stuck can't show anything either.
    asked.is_ok()
        && tokio::time::timeout(Duration::from_secs(1), rx)
            .await
            .is_ok_and(|seen| seen.unwrap_or(false))
}

#[cfg(not(target_os = "macos"))]
async fn on_screen(_: &AppHandle, _: Option<Duration>) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|p| (*p).to_string()).collect()
    }

    #[test]
    fn a_cut_in_listener_is_not_visible_before_overlap_is_known() {
        let published_early = std::cell::Cell::new(false);
        let overlap = ready_then_publish(
            true,
            true,
            || {
                assert!(
                    !published_early.get(),
                    "speech must not see the listener before overlap is known"
                );
                true
            },
            |_| published_early.set(true),
        );
        assert!(overlap);
        assert!(crate::speak::may_speak(false, true, overlap));
        assert!(!overlap_for(false, true, true));
        assert!(!crate::speak::may_speak(
            false,
            true,
            overlap_for(true, true, false)
        ));
    }

    #[test]
    fn pieces_become_one_text_and_gaps_are_admitted() {
        let text = |t: &str, n: Option<&str>| Outcome::Text {
            text: t.into(),
            note: n.map(str::to_string),
        };
        assert_eq!(
            result(
                (said(&["Fix the login bug.", "Then run npm test."]), false),
                None
            ),
            text("Fix the login bug. Then run npm test.", None)
        );
        let Outcome::Text { note, .. } = result((said(&["Fix"]), true), Some("Two minutes."))
        else {
            panic!("the words that did arrive are kept");
        };
        assert!(note.unwrap().contains("missing"));
        assert!(matches!(
            result((vec![], false), None),
            Outcome::Failed { .. }
        ));
    }

    #[test]
    fn a_glossary_read_back_is_not_what_was_said() {
        assert!(is_glossary("TypeScript, JavaScript, Python, Rust, Swift."));
        assert!(!is_glossary("Rust, Swift."));
        assert!(!is_glossary(
            "Port the Python script to Rust and add a CLI."
        ));
    }

    #[test]
    fn the_microphone_never_stays_open_unseen_or_too_long() {
        let start = Watcher::new();
        let (t, w) = (start.began, start.wall);
        let at = |s: u64| (t + Duration::from_secs(s), w + Duration::from_secs(s));
        let mut x = Watcher::new();
        (x.began, x.wall) = (t, w);
        assert!(x.over(at(60).0, at(60).1, true).is_none());
        assert!(
            x.over(at(120).0, at(120).1, true)
                .unwrap()
                .contains("two minutes")
        );
        // Asleep: the wall clock went on, the Mac's own clock didn't.
        assert!(x.over(at(10).0, at(600).1, true).unwrap().contains("sleep"));
        for _ in 1..UNSEEN {
            assert!(x.over(at(10).0, at(10).1, false).is_none());
        }
        assert!(x.over(at(10).0, at(10).1, false).unwrap().contains("show"));
        // Seen again in time starts the count over.
        assert!(x.over(at(11).0, at(11).1, true).is_none());
        assert!(x.over(at(11).0, at(11).1, false).is_none());
    }

    #[test]
    fn a_turn_ends_at_a_pause_and_not_at_a_breath() {
        let open = Instant::now();
        let at = |ms: u64| open + Duration::from_millis(ms);
        let mut turn = Turn::default();
        assert_eq!(turn.over(at(20_000), false, open), None);
        assert_eq!(turn.over(at(45_000), false, open), Some(true));
        turn.spoke = Some(at(5_000));
        assert_eq!(turn.over(at(5_200), false, open), None);
        // Talking again, however long ago the last piece ended.
        assert_eq!(turn.over(at(50_000), true, open), None);
        assert_eq!(turn.over(at(5_300), false, open), Some(false));
    }

    #[test]
    fn the_panel_counts_up_and_then_down() {
        assert_eq!(
            panel_words(Duration::from_secs(62)),
            "Pip is listening  1:02"
        );
        assert_eq!(panel_words(Duration::from_secs(110)), "10 seconds left");
    }

    #[tokio::test]
    async fn a_cancel_overrules_done() {
        let (tx, mut rx) = watch::channel(None);
        DESK.lock().unwrap().running = Some(Running {
            now: Dictation {
                id: 0,
                phase: Phase::Recording,
                since: None,
                limit_seconds: 1,
            },
            end: tx,
            overlap: false,
        });
        done();
        assert_eq!(told(&mut rx).await, End::Done);
        cancel();
        done();
        cancelled(&mut rx).await;
        assert_eq!(*rx.borrow(), Some(End::Cancel));
        DESK.lock().unwrap().running = None;
    }
}
