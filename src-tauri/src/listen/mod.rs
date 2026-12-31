//! Listen: turns a call into text, on this Mac, as it happens.
//!
//! See `docs/plan-listen.md`. `run` is the whole of it, for the terminal
//! (`headless.rs`) and for the app (`session.rs`). The sound is only kept
//! when the terminal is asked to, and nothing leaves the Mac.

mod barge;
pub mod dictate;
mod ears;
#[cfg(target_os = "macos")]
mod echo;
pub mod library;
#[cfg(target_os = "macos")]
mod macos;
pub mod meeting;
pub mod models;
pub mod notes;
#[cfg(target_os = "macos")]
mod panel;
pub mod scribe;
pub mod seat;
pub mod session;
mod sound;
mod voices;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::{Notify, mpsc};

use ears::Ears;
use models::Kind;
use sound::{Cutter, Piece, RATE, Resampler};
use voices::{Feed, Voices};

#[cfg(not(target_os = "macos"))]
mod macos {
    //! Everywhere else, only recordings can be transcribed.
    use super::{Heard, Mic, MicAccess, Microphone, Program, Target};
    use std::sync::Arc;

    pub struct Capture(#[allow(dead_code)] Arc<dyn Fn(Heard) + Send + Sync>);

    impl Capture {
        pub fn stop(&self) {}

        pub fn stopped(&self) -> bool {
            true
        }
    }

    pub fn programs() -> Vec<Program> {
        Vec::new()
    }

    pub fn microphones() -> Vec<Microphone> {
        Vec::new()
    }

    pub fn problem() -> Option<String> {
        Some("Listening to a call needs a Mac. --file transcribes a recording.".into())
    }

    pub fn listen(
        _: Target,
        _: Mic,
        _: Arc<dyn Fn(Heard) + Send + Sync>,
    ) -> Result<Capture, String> {
        Err(problem().unwrap_or_default())
    }

    pub fn listen_to_you(_: Arc<dyn Fn(Heard) + Send + Sync>) -> Result<Capture, String> {
        Err(problem().unwrap_or_default())
    }

    pub fn mic_access() -> MicAccess {
        MicAccess::No
    }

    pub fn ask_for_mic(answer: impl Fn(bool) + Send + 'static) {
        answer(false);
    }
}

#[cfg(not(target_os = "macos"))]
mod echo {
    use super::Heard;
    use std::sync::Arc;

    pub struct Capture;

    impl Capture {
        pub fn stop(&self) {}
        pub fn stopped(&self) -> bool {
            true
        }
    }

    impl Drop for Capture {
        fn drop(&mut self) {
            self.stop();
            while !self.stopped() {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    }

    pub fn available() -> bool {
        false
    }

    pub fn listen_to_you(_: Arc<dyn Fn(Heard) + Send + Sync>) -> Result<Capture, String> {
        Err("Voice processing needs a Mac.".into())
    }
}

/// What macOS says about the microphone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum MicAccess {
    NotAsked,
    Yes,
    No,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    /// The microphone.
    You,
    /// The call app.
    Them,
}

impl Who {
    pub fn name(self) -> &'static str {
        match self {
            Who::You => "You",
            Who::Them => "Them",
        }
    }
}

/// A bit of sound from one side, as it arrived.
pub struct Sound {
    who: Who,
    rate: u32,
    samples: Vec<f32>,
    /// When its last sample was heard. None for a recording.
    at: Option<Instant>,
}

pub enum Heard {
    Sound(Sound),
    /// Something the person should know: which app, which microphone, a snag.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Note(String),
    /// Nothing but zeros from this side, which is how macOS refuses.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Silent(Who),
    /// The call app has let go of both the microphone and the speakers.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Over,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Microphone {
    pub name: String,
    /// The one the Mac uses.
    pub usual: bool,
}

/// Which microphone to use.
#[derive(Debug, Clone, PartialEq)]
pub enum Mic {
    Off,
    /// The one the Mac uses.
    Default,
    /// One whose name contains this.
    Named(String),
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
impl Mic {
    /// None when it stays off; Some(None) for the Mac's choice.
    fn wanted(&self) -> Option<Option<&str>> {
        match self {
            Mic::Off => None,
            Mic::Default => Some(None),
            Mic::Named(n) => Some(Some(n)),
        }
    }
}

// ---- Which app ----

/// A program Core Audio knows about.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Program {
    #[serde(skip)]
    pub id: u32,
    pub pid: u32,
    /// The process that started it.
    #[serde(skip)]
    pub parent: u32,
    pub bundle: String,
    /// It is using a microphone now.
    pub hears: bool,
    /// It is playing sound now.
    pub plays: bool,
}

/// Name, what people type, and the bundle ids its sound can come from. A
/// browser plays a call from a helper process, and Safari from WebKit's.
const APPS: &[(&str, &[&str], &[&str])] = &[
    ("Zoom", &["zoom"], &["us.zoom"]),
    (
        "Teams",
        &["teams"],
        &["com.microsoft.teams2", "com.microsoft.teams"],
    ),
    ("Webex", &["webex"], &["Cisco-Systems.Spark", "com.webex"]),
    ("Slack", &["slack"], &["com.tinyspeck.slackmacgap"]),
    ("Discord", &["discord"], &["com.hnc.Discord"]),
    (
        "FaceTime",
        &["facetime"],
        &["com.apple.FaceTime", "com.apple.avconferenced"],
    ),
    ("Chrome", &["chrome"], &["com.google.Chrome"]),
    (
        "Safari",
        &["safari"],
        &["com.apple.Safari", "com.apple.WebKit"],
    ),
    ("Arc", &["arc"], &["company.thebrowser.Browser"]),
    ("Edge", &["edge"], &["com.microsoft.edgemac"]),
    ("Brave", &["brave"], &["com.brave.Browser"]),
    ("Firefox", &["firefox"], &["org.mozilla.firefox"]),
];
const BROWSERS: &[&str] = &["Chrome", "Safari", "Arc", "Edge", "Brave", "Firefox"];

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// Whichever app is using the microphone, and everything until one does.
    Guess,
    App {
        name: String,
        bundles: Vec<String>,
    },
    Everything,
    /// One process, for the self-check.
    Pid(u32),
    /// Pip's own window in a call (seat.rs), which nobody else needs to hear.
    Seat {
        service: &'static str,
        pid: u32,
    },
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
impl Target {
    /// `zoom`, `meet`, `chrome`, a bundle id, `everything`, or nothing.
    pub fn parse(wanted: Option<&str>) -> Result<Self, String> {
        let Some(wanted) = wanted.map(str::trim).filter(|w| !w.is_empty()) else {
            return Ok(Target::Guess);
        };
        let lower = wanted.to_lowercase();
        if lower == "everything" || lower == "all" {
            return Ok(Target::Everything);
        }
        if lower == "meet" || lower == "google meet" {
            return Ok(Target::App {
                name: "Google Meet in your browser".into(),
                bundles: APPS
                    .iter()
                    .filter(|a| BROWSERS.contains(&a.0))
                    .flat_map(|a| a.2.iter().map(|b| (*b).to_string()))
                    .collect(),
            });
        }
        if let Some(app) = APPS.iter().find(|a| a.1.contains(&lower.as_str())) {
            return Ok(Self::known(app));
        }
        if wanted.contains('.') {
            return Ok(Target::App {
                name: wanted.into(),
                bundles: vec![wanted.into()],
            });
        }
        let names: Vec<&str> = APPS.iter().map(|a| a.1[0]).collect();
        Err(format!(
            "no app called `{wanted}`. Use meet, {}, everything, or a bundle id from --list",
            names.join(", ")
        ))
    }

    fn known(app: &(&str, &[&str], &[&str])) -> Self {
        Target::App {
            name: app.0.into(),
            bundles: app.2.iter().map(|b| (*b).to_string()).collect(),
        }
    }

    fn matches(&self, p: &Program) -> bool {
        match self {
            Target::App { bundles, .. } => bundles.iter().any(|b| under(&p.bundle, b)),
            Target::Pid(pid) => p.pid == *pid,
            // A browser plays its sound from a process it starts for that.
            Target::Seat { pid, .. } => p.pid == *pid || p.parent == *pid,
            Target::Guess | Target::Everything => false,
        }
    }

    fn everything(&self) -> bool {
        *self == Target::Everything
    }

    /// The app to listen to, once there is one.
    fn settle(&self, running: &[Program]) -> Option<Target> {
        if *self != Target::Guess {
            return Some(self.clone());
        }
        let mine = std::process::id();
        let hearing: Vec<&Program> = running
            .iter()
            .filter(|p| p.hears && p.pid != mine && !p.bundle.is_empty())
            .collect();
        APPS.iter()
            .find(|a| {
                hearing
                    .iter()
                    .any(|p| a.2.iter().any(|b| under(&p.bundle, b)))
            })
            .map(Self::known)
    }

    /// What to listen to right now. Until a call app is found that is all the
    /// Mac plays: a recording or a webinar never uses the microphone, and with
    /// only the microphone left, everybody would be written down as "You".
    fn for_now(&self, settled: Option<&Target>) -> Target {
        match (settled, self) {
            (Some(t), _) => t.clone(),
            (None, Target::Guess) => Target::Everything,
            (None, t) => t.clone(),
        }
    }

    /// Whether something this listens to is making sound. With nothing
    /// playing, silence is no sign of a missing permission.
    fn playing(&self, running: &[Program]) -> bool {
        let mine = std::process::id();
        running
            .iter()
            .any(|p| p.plays && p.pid != mine && (self.everything() || self.matches(p)))
    }

    fn label(&self) -> String {
        match self {
            Target::Guess => "a call".into(),
            Target::App { name, .. } => name.clone(),
            Target::Everything => "everything this Mac plays".into(),
            Target::Pid(_) => "the test sentence".into(),
            Target::Seat { service, .. } => format!("{service} from Pip's seat"),
        }
    }

    fn waiting(&self) -> String {
        match self {
            Target::Guess => "Waiting for speakers to listen to.".into(),
            Target::Seat { service, .. } => format!("Waiting for Pip's seat in {service}."),
            _ => format!("Waiting for {} to open its sound.", self.label()),
        }
    }
}

/// `com.google.Chrome.helper` is under `com.google.Chrome`;
/// `com.google.ChromeRemote` is not.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn under(bundle: &str, base: &str) -> bool {
    let (bundle, base) = (bundle.to_lowercase(), base.to_lowercase());
    bundle
        .strip_prefix(&base)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// Notices when a call has ended, so a forgotten one doesn't run all day.
#[derive(Default)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
struct CallEnd {
    /// The app has used the microphone, so there was a call.
    was_on: bool,
    quiet: Option<Instant>,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
impl CallEnd {
    /// Muting can let go of the microphone and a quiet room of the
    /// speakers, so it takes both, for a minute.
    const AFTER: Duration = Duration::from_secs(60);

    fn over(&mut self, app: &[&Program], now: Instant) -> bool {
        self.was_on |= app.iter().any(|p| p.hears);
        if !self.was_on || app.iter().any(|p| p.hears || p.plays) {
            self.quiet = None;
            return false;
        }
        let since = *self.quiet.get_or_insert(now);
        if now.duration_since(since) < Self::AFTER {
            return false;
        }
        // Said once.
        *self = Self::default();
        true
    }
}

// ---- What was said ----

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Line {
    pub who: Who,
    /// Which of the voices on the other side, from 1, when it is known.
    pub speaker: Option<u8>,
    /// Seconds into the call.
    pub start: f64,
    pub end: f64,
    pub text: String,
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

/// How many words of `a` turn up in `b`, in the same order.
fn shared(a: &[String], b: &[String]) -> usize {
    let mut row = vec![0usize; b.len() + 1];
    for x in a {
        let mut diagonal = 0;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if x == y {
                diagonal + 1
            } else {
                above.max(row[j])
            };
            diagonal = above;
        }
    }
    row[b.len()]
}

/// Without headphones the microphone hears the call too, and every line
/// would appear twice. A "You" line that says what "Them" just said is that.
fn is_echo(you: &Line, them: &[Line]) -> bool {
    let said = words(&you.text);
    let near: Vec<String> = them
        .iter()
        .filter(|t| t.who == Who::Them && t.start < you.end + 1.0 && t.end > you.start - 1.0)
        .flat_map(|t| words(&t.text))
        .collect();
    if said.is_empty() || near.is_empty() {
        return false;
    }
    let same = shared(&said, &near);
    if said.len() < 3 {
        same == said.len()
    } else {
        same * 10 >= said.len() * 7
    }
}

/// Lines in the order they were said. "You" lines wait until the other side
/// of the same moment is known, so an echo is never shown and taken back.
#[derive(Default)]
struct Page {
    lines: Vec<Line>,
    waiting: Vec<Line>,
    echoes: usize,
}

impl Page {
    fn add(&mut self, line: Line) {
        self.waiting.push(line);
    }

    /// Everything "Them" said before `known` has been added.
    fn settle(&mut self, known: f64) -> Vec<Line> {
        let (mut ready, wait): (Vec<Line>, Vec<Line>) = std::mem::take(&mut self.waiting)
            .into_iter()
            .partition(|l| l.who == Who::Them || l.end + 1.0 <= known);
        self.waiting = wait;
        ready.sort_by_key(|l| l.who == Who::You);
        let mut out = Vec::new();
        for line in ready {
            if line.who == Who::You && is_echo(&line, &self.lines) {
                self.echoes += 1;
                continue;
            }
            let at = self.lines.partition_point(|l| l.start <= line.start);
            self.lines.insert(at, line.clone());
            out.push(line);
        }
        out.sort_by(|a, b| a.start.total_cmp(&b.start));
        out
    }
}

/// What people are called on a call: by name once the person has said it.
/// The others are "Speaker 1" and so on, or just "Them" when there is one.
pub struct Labels<'a> {
    names: Option<&'a BTreeMap<u8, String>>,
    several: bool,
}

impl<'a> Labels<'a> {
    pub fn new(lines: &[Line], names: Option<&'a BTreeMap<u8, String>>) -> Self {
        let mut voices = lines.iter().filter_map(|l| l.speaker);
        let first = voices.next();
        Self {
            names,
            several: voices.any(|s| Some(s) != first),
        }
    }

    pub fn of(&self, line: &Line) -> String {
        let Some(n) = line.speaker.filter(|_| line.who == Who::Them) else {
            return line.who.name().into();
        };
        match self.names.and_then(|names| names.get(&n)) {
            Some(name) => name.clone(),
            None if self.several => format!("Speaker {n}"),
            None => line.who.name().into(),
        }
    }
}

pub fn stamp(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

fn markdown(title: &str, lines: &[Line]) -> String {
    let mut out = format!("# {title}\n");
    let labels = Labels::new(lines, None);
    let mut last = None;
    for l in lines {
        let label = labels.of(l);
        if last.as_ref() == Some(&label) {
            out.push(' ');
        } else {
            out.push_str(&format!("\n\n**{}** · {}\n\n", label, stamp(l.start)));
            last = Some(label);
        }
        out.push_str(&l.text);
    }
    out.push('\n');
    out
}

// ---- Listening ----

/// One side of the call, on its way to pieces.
struct Side {
    who: Who,
    rate: u32,
    resampler: Resampler,
    cutter: Cutter,
    /// Hears the same, to tell the voices apart.
    voices: Option<Feed>,
    tape: Option<Tape>,
    /// The loudest sample, for telling "quiet" from "blocked".
    peak: f32,
}

/// Sound that arrives this much later than expected wasn't there before.
const GAP: f64 = 0.5;

impl Side {
    fn new(who: Who, tape: Option<Tape>, voices: Option<Feed>) -> Self {
        Self {
            who,
            rate: RATE,
            resampler: Resampler::new(RATE),
            cutter: Cutter::new(0.0),
            voices,
            tape,
            peak: 0.0,
        }
    }

    /// `at` is when the sound ended, in seconds into the call.
    fn hear(&mut self, rate: u32, samples: &[f32], at: Option<f64>) -> Vec<Piece> {
        if rate != self.rate {
            self.rate = rate;
            self.resampler = Resampler::new(rate);
        }
        self.peak = samples.iter().fold(self.peak, |p, s| p.max(s.abs()));
        let sound = self.resampler.push(samples);
        let mut out = Vec::new();
        if let Some(at) = at {
            let began = at - samples.len() as f64 / f64::from(rate.max(1));
            out.extend(self.skip_to(began, GAP));
        }
        if let Some(tape) = &mut self.tape {
            tape.write(&sound);
        }
        if let Some(voices) = &mut self.voices {
            voices.hear(&sound, self.cutter.clock());
        }
        out.extend(self.cutter.push(&sound));
        out
    }

    /// Moves the clock on when nothing has arrived for longer than `gap`.
    fn skip_to(&mut self, now: f64, gap: f64) -> Option<Piece> {
        let missing = now - self.cutter.clock();
        if missing <= gap {
            return None;
        }
        if let Some(tape) = &mut self.tape {
            tape.write(&vec![0.0; (missing * f64::from(RATE)) as usize]);
        }
        if let Some(voices) = &mut self.voices {
            voices.hear(&[], now);
        }
        self.cutter.jump(now)
    }
}

/// A WAV file that grows, and can be opened even if this is killed.
struct Tape {
    file: std::fs::File,
    samples: usize,
}

impl Tape {
    fn new(path: &Path) -> Result<Self, String> {
        let bad = |e: std::io::Error| format!("could not write {}: {e}", path.display());
        let mut file = std::fs::File::create(path).map_err(bad)?;
        file.write_all(&sound::wav_header(usize::MAX / 4))
            .map_err(bad)?;
        Ok(Self { file, samples: 0 })
    }

    fn write(&mut self, samples: &[f32]) {
        let bytes: Vec<u8> = sound::pcm(samples).collect();
        if self.file.write_all(&bytes).is_ok() {
            self.samples += samples.len();
        }
    }
}

impl Drop for Tape {
    fn drop(&mut self) {
        let header = sound::wav_header(self.samples);
        let _ = self
            .file
            .seek(SeekFrom::Start(0))
            .and_then(|_| self.file.write_all(&header));
    }
}

pub struct Options {
    pub target: Target,
    pub mic: Mic,
    /// Recordings to transcribe instead of listening: the call, and you.
    pub file: Option<PathBuf>,
    pub you_file: Option<PathBuf>,
    pub minutes: Option<f64>,
    /// Where the transcript goes, as Markdown.
    pub out: Option<PathBuf>,
    /// A folder for the sound itself, for judging the words afterwards.
    pub keep_audio: Option<PathBuf>,
    /// Get models that aren't here. The app asks the person first instead.
    pub fetch: bool,
    /// Ends the run; a second time it doesn't wait for the last lines.
    pub stop: Arc<Notify>,
}

impl Options {
    fn live(&self) -> bool {
        self.file.is_none() && self.you_file.is_none()
    }
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// How long it listened, in seconds.
    pub seconds: f64,
    pub lines: usize,
    pub your_words: usize,
    pub their_words: usize,
    /// Voices told apart on the other side. None when that wasn't possible.
    pub speakers: Option<usize>,
    /// "You" lines dropped because the microphone heard the speakers.
    pub echoes: usize,
    /// Speech sent to the model, and the time the model took over it.
    pub speech_seconds: f64,
    pub model_seconds: f64,
    /// From the end of a sentence to its line, when listening live.
    pub usual_wait: Option<f64>,
    pub longest_wait: Option<f64>,
    pub model_memory_bytes: Option<u64>,
    /// Pieces the model failed on.
    pub failed: usize,
    /// A side that never made a sound, which is how macOS refuses.
    pub silent: Vec<Who>,
    pub transcript: Option<PathBuf>,
}

/// What a run tells whoever started it.
pub enum Update<'a> {
    /// A model is on its way, this many percent.
    Download(u64),
    /// The model is ready and listening begins now.
    Started,
    /// How loud each side is, 0 to 1, a few times a second.
    Level {
        you: f32,
        them: f32,
    },
    Silent(Who),
    /// Why nobody can be told apart from here on.
    MixedUp(&'a str),
    Note(&'a str),
    Line(&'a Line),
}

/// A piece on its way to the speech model, with its speaker if known.
struct Job {
    who: Who,
    speaker: Option<u8>,
    piece: Piece,
}

struct Done {
    job: Job,
    text: Result<String, String>,
    took: Duration,
}

/// The error of a run that was stopped before it began to listen.
pub const STOPPED: &str = "stopped";

static LIVE: std::sync::Mutex<std::sync::Weak<Ears>> =
    std::sync::Mutex::new(std::sync::Weak::new());

/// Stops the speech model at once, for when the app quits.
pub fn stop_now() {
    if let Some(ears) = LIVE.lock().unwrap().upgrade() {
        ears.stop_now();
    }
}

/// Listens, or reads recordings, until told to stop.
pub async fn run(
    data_dir: &Path,
    hub: &reqwest::Client,
    options: &Options,
    tell: &(dyn Fn(Update) + Sync),
) -> Result<Report, String> {
    if options.live()
        && let Some(p) = macos::problem()
    {
        return Err(p);
    }
    dictate::make_way().await;
    let ears = Arc::new(Ears::new(data_dir)?);
    *LIVE.lock().unwrap() = Arc::downgrade(&ears);
    // Stopped while the model downloads or loads: the engine goes too.
    let ready = tokio::select! {
        r = prepare(data_dir, hub, &ears, options, tell) => r,
        _ = options.stop.notified() => Err(STOPPED.into()),
    };
    let result = match ready {
        Ok(voices) => listen(&ears, voices, options, tell).await,
        Err(e) => Err(e),
    };
    ears.stop().await;
    result
}

/// The voices, or why there are none though the model is here.
type Told = Result<Option<(Feed, Voices)>, String>;

/// Gets the models if it may, and loads them.
async fn prepare(
    data_dir: &Path,
    hub: &reqwest::Client,
    ears: &Ears,
    options: &Options,
    tell: &(dyn Fn(Update) + Sync),
) -> Result<Told, String> {
    let program = voices::program();
    if options.fetch {
        get(Kind::Words, data_dir, hub, tell).await?;
        if program.is_some() {
            get(Kind::Voices, data_dir, hub, tell).await?;
        }
    } else if !Kind::Words.is_here(data_dir) {
        return Err("the speech model isn't here yet".into());
    }
    let (words, voices) = tokio::join!(ears.ready(tell), async {
        match program.filter(|_| Kind::Voices.is_here(data_dir)) {
            Some(p) => Voices::start(&p, &Kind::Voices.path(data_dir))
                .await
                .map(Some),
            None => Ok(None),
        }
    });
    words?;
    Ok(voices)
}

fn no_voices(why: &str) -> String {
    format!("Pip can't tell the speakers apart on this call: {why}.")
}

/// Gets one model in the terminal, if it isn't here.
async fn get(
    kind: Kind,
    data_dir: &Path,
    hub: &reqwest::Client,
    tell: &(dyn Fn(Update) + Sync),
) -> Result<(), String> {
    if kind.is_here(data_dir) {
        return Ok(());
    }
    tell(Update::Note(match kind {
        Kind::Words => "Getting the speech model, about 1 GB, once.",
        Kind::Voices => "Getting the model that tells speakers apart, about 100 MB, once.",
    }));
    let mut said = 0;
    kind.get(data_dir, hub, &AtomicBool::new(false), |p| {
        let part = p.done * 100 / p.total.max(1);
        if part > said {
            said = part;
            tell(Update::Download(part));
        }
    })
    .await
}

async fn listen(
    ears: &Arc<Ears>,
    voices: Told,
    options: &Options,
    tell: &(dyn Fn(Update) + Sync),
) -> Result<Report, String> {
    if let Some(dir) = &options.keep_audio {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    }
    let tape = |name: &str| {
        options
            .keep_audio
            .as_ref()
            .map(|dir| Tape::new(&dir.join(name)))
            .transpose()
    };
    let (voices, snag) = match voices {
        Ok(v) => (v, None),
        Err(e) => (None, Some(no_voices(&e))),
    };
    let (feed, mut voices) = voices.unzip();
    let mut sides = Vec::new();
    if options.live() || options.file.is_some() {
        sides.push(Side::new(Who::Them, tape("them.wav")?, feed));
    }
    if (options.live() && options.mic != Mic::Off) || options.you_file.is_some() {
        sides.push(Side::new(Who::You, tape("you.wav")?, None));
    }

    let (heard_tx, mut heard) = mpsc::unbounded_channel::<Heard>();
    let mut capture = None;
    if options.live() {
        capture = Some(macos::listen(
            options.target.clone(),
            options.mic.clone(),
            Arc::new(move |h| {
                let _ = heard_tx.send(h);
            }),
        )?);
    } else {
        for (who, path) in [(Who::Them, &options.file), (Who::You, &options.you_file)] {
            let Some(path) = path else { continue };
            let bytes = std::fs::read(path)
                .map_err(|e| format!("could not read {}: {e}", path.display()))?;
            let (rate, samples) =
                sound::read_wav(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            let _ = heard_tx.send(Heard::Sound(Sound {
                who,
                rate,
                samples,
                at: None,
            }));
        }
        drop(heard_tx);
    }

    // One piece at a time: the model has one seat.
    let (work, mut queue) = mpsc::unbounded_channel::<Job>();
    let (done_tx, mut done) = mpsc::unbounded_channel::<Done>();
    let model = ears.clone();
    let worker = tokio::spawn(async move {
        while let Some(job) = queue.recv().await {
            let began = Instant::now();
            let text = model.transcribe(&job.piece.samples, None).await;
            let took = began.elapsed();
            if done_tx.send(Done { job, text, took }).is_err() {
                break;
            }
        }
    });

    let began = Instant::now();
    tell(Update::Started);
    if let Some(snag) = snag {
        tell(Update::MixedUp(&snag));
    }
    let mut levels = (0.0_f32, 0.0_f32);
    let mut told = Instant::now();
    let limit = options
        .minutes
        .map(|m| Duration::from_secs_f64((m * 60.0).clamp(0.0, 86_400.0)));
    let mut page = Page::default();
    let mut report = Report::default();
    let mut waits: Vec<f64> = Vec::new();
    // Starts of "Them" pieces the model still has.
    let mut pending: VecDeque<f64> = VecDeque::new();
    // "Them" pieces that wait to hear who is speaking, and since when.
    let mut held: VecDeque<(Piece, Instant)> = VecDeque::new();
    // A recording is read faster than it can be told apart.
    let patience = Duration::from_secs(if options.live() { 3 } else { 30 });
    let mut work = Some(work);
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut stopping = false;
    // The sound has ended; what is left is writing it down.
    let mut closing = false;

    loop {
        let mut pieces: Vec<(Who, Piece)> = Vec::new();
        tokio::select! {
            h = heard.recv(), if !closing => match h {
                Some(Heard::Note(n)) => tell(Update::Note(&n)),
                Some(Heard::Silent(who)) => tell(Update::Silent(who)),
                Some(Heard::Over) => {
                    tell(Update::Note("The call ended."));
                    stopping = true;
                }
                Some(Heard::Sound(s)) => {
                    let loud = sound::loudness(&s.samples);
                    let level = match s.who {
                        Who::You => &mut levels.0,
                        Who::Them => &mut levels.1,
                    };
                    *level = level.max(loud);
                    if told.elapsed() > Duration::from_millis(150) {
                        told = Instant::now();
                        let (you, them) = std::mem::take(&mut levels);
                        tell(Update::Level { you, them });
                    }
                    let at = s.at.map(|t| t.saturating_duration_since(began).as_secs_f64());
                    if let Some(side) = sides.iter_mut().find(|x| x.who == s.who) {
                        let cut = side.hear(s.rate, &s.samples, at);
                        pieces.extend(cut.into_iter().map(|p| (s.who, p)));
                    }
                }
                None => stopping = true,
            },
            d = done.recv() => match d {
                Some(d) => {
                    let Job { who, speaker, piece } = d.job;
                    if who == Who::Them {
                        pending.pop_front();
                    }
                    report.speech_seconds += piece.end - piece.start;
                    report.model_seconds += d.took.as_secs_f64();
                    if options.live() {
                        waits.push((began.elapsed().as_secs_f64() - piece.end).max(0.0));
                    }
                    match d.text {
                        Ok(text) if words(&text).is_empty() => {}
                        Ok(text) => page.add(Line {
                            who,
                            speaker,
                            start: piece.start,
                            end: piece.end,
                            text,
                        }),
                        Err(e) => {
                            report.failed += 1;
                            tell(Update::Note(&e));
                        }
                    }
                }
                // The worker is finished, so everything has been answered.
                None => break,
            },
            gone = heed(&mut voices) => {
                if gone && !closing {
                    tell(Update::MixedUp(&no_voices("the program for it stopped")));
                }
            }
            // Also wakes the loop for pieces that have waited long enough.
            _ = tick.tick() => {
                if !closing && options.live() {
                    let now = began.elapsed().as_secs_f64();
                    for side in &mut sides {
                        // Held back a second, so it never runs ahead of real sound.
                        if let Some(p) = side.skip_to(now - 1.0, 1.0) {
                            pieces.push((side.who, p));
                        }
                    }
                    stopping = limit.is_some_and(|l| began.elapsed() >= l);
                }
            }
            _ = options.stop.notified() => {
                if closing {
                    break;
                }
                stopping = true;
            }
        }
        if stopping && !closing {
            closing = true;
            report.seconds = if options.live() {
                began.elapsed().as_secs_f64()
            } else {
                sides.iter().map(|s| s.cutter.clock()).fold(0.0, f64::max)
            };
            // Lets go of the microphone before the last lines are written.
            drop(capture.take());
            if options.live() {
                tell(Update::Note("Stopped. Writing the last lines."));
            }
            for side in &mut sides {
                pieces.extend(side.cutter.finish().map(|p| (side.who, p)));
                side.voices = None;
            }
        }
        let mut jobs = Vec::new();
        for (who, piece) in pieces {
            match who {
                Who::Them => held.push_back((piece, Instant::now())),
                Who::You => jobs.push(Job {
                    who,
                    speaker: None,
                    piece,
                }),
            }
        }
        while let Some((piece, since)) = held.pop_front() {
            let parts = match &voices {
                Some(v) if !v.knows(&piece, since, patience) => {
                    held.push_front((piece, since));
                    break;
                }
                Some(v) => v.split(piece),
                None => vec![(None, piece)],
            };
            for (speaker, piece) in parts {
                pending.push_back(piece.start);
                jobs.push(Job {
                    who: Who::Them,
                    speaker,
                    piece,
                });
            }
        }
        if let Some(work) = &work {
            for job in jobs {
                let _ = work.send(job);
            }
        }
        if closing && held.is_empty() {
            work = None;
        }

        let settled = sides
            .iter()
            .find(|s| s.who == Who::Them && !closing)
            .map_or(f64::INFINITY, |s| s.cutter.settled());
        let known = pending
            .front()
            .copied()
            .unwrap_or(f64::INFINITY)
            .min(held.front().map_or(f64::INFINITY, |(p, _)| p.start))
            .min(settled);
        let fresh = page.settle(known);
        for line in &fresh {
            tell(Update::Line(line));
        }
        if !fresh.is_empty()
            && let Some(path) = &options.out
        {
            // Every time, so a crash an hour in loses nothing.
            std::fs::write(path, markdown("Call", &page.lines))
                .map_err(|e| format!("could not write {}: {e}", path.display()))?;
            report.transcript = Some(path.clone());
        }
    }
    worker.abort();

    let count = |who| {
        page.lines
            .iter()
            .filter(|l| l.who == who)
            .map(|l| words(&l.text).len())
            .sum()
    };
    report.lines = page.lines.len();
    report.your_words = count(Who::You);
    report.their_words = count(Who::Them);
    report.speakers = voices.map(|_| {
        let known: BTreeSet<u8> = page.lines.iter().filter_map(|l| l.speaker).collect();
        known.len()
    });
    report.echoes = page.echoes;
    waits.sort_by(f64::total_cmp);
    report.usual_wait = waits.get(waits.len() / 2).copied();
    report.longest_wait = waits.last().copied();
    report.model_memory_bytes = ears.memory();
    report.silent = sides
        .iter()
        .filter(|s| s.peak == 0.0)
        .map(|s| s.who)
        .collect();
    Ok(report)
}

/// Waits for news about who is speaking. True once, when there will be no
/// more; after that, and without voices, it waits forever.
async fn heed(voices: &mut Option<Voices>) -> bool {
    match voices {
        Some(v) if !v.over() => v.next().await,
        _ => std::future::pending().await,
    }
}

/// An app the start panel offers.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CallApp {
    /// What `Target::parse` takes.
    pub key: String,
    pub name: String,
    /// It is using a microphone now, so a call is probably on.
    pub calling: bool,
}

/// The call apps that are open, the ones on a call first.
pub fn call_apps(running: &[Program]) -> Vec<CallApp> {
    let mine = std::process::id();
    let mut out: Vec<CallApp> = APPS
        .iter()
        .filter_map(|a| {
            let target = Target::known(a);
            // WebKit's helpers belong to any app with a web view, this one
            // too, so Safari itself has to be open.
            let own = a.2[0];
            let mut seen = running
                .iter()
                .filter(|p| p.pid != mine && target.matches(p));
            let open = running.iter().any(|p| under(&p.bundle, own));
            open.then(|| CallApp {
                key: a.1[0].into(),
                name: a.0.into(),
                calling: seen.any(|p| p.hears),
            })
        })
        .collect();
    out.sort_by_key(|a| !a.calling);
    out
}

pub fn microphones() -> Vec<Microphone> {
    macos::microphones()
}

/// Why this computer can't listen to a call, if it can't.
pub fn problem() -> Option<String> {
    macos::problem()
}

/// Programs that are using sound, for `--list`.
pub fn programs() -> Result<Vec<Program>, String> {
    match macos::problem() {
        Some(p) => Err(p),
        None => Ok(macos::programs()),
    }
}

// ---- The self-check ----

const SENTENCE: &str = "The lantern is lit and the harbor is quiet tonight.";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    /// The test sentence came through the tap and out as words.
    pub call_sound: bool,
    pub microphone: bool,
    pub heard: String,
}

/// Plays one sentence and listens for it, so permissions are settled before
/// a real call and not during one.
pub async fn check(
    data_dir: &Path,
    hub: &reqwest::Client,
    mic: Mic,
    tell: &(dyn Fn(Update) + Sync),
) -> Result<Check, String> {
    if let Some(p) = macos::problem() {
        return Err(p);
    }
    dictate::make_way().await;
    let ears = Ears::new(data_dir)?;
    let work = async {
        get(Kind::Words, data_dir, hub, tell).await?;
        ears.ready(tell).await?;
        check_sound(&ears, mic, tell).await
    };
    let result = tokio::select! {
        r = work => r,
        _ = tokio::signal::ctrl_c() => Err("stopped".into()),
    };
    ears.stop().await;
    result
}

async fn check_sound(
    ears: &Ears,
    mic: Mic,
    tell: &(dyn Fn(Update) + Sync),
) -> Result<Check, String> {
    let file = std::env::temp_dir().join(format!("outrein-check-{}.wav", std::process::id()));
    let made = tokio::process::Command::new("/usr/bin/say")
        .args(["--file-format=WAVE", "--data-format=LEI16@22050", "-o"])
        .arg(&file)
        .arg(SENTENCE)
        .status()
        .await;
    if !made.is_ok_and(|s| s.success()) {
        return Err("could not make the test sentence".into());
    }
    let result = check_tries(ears, &file, mic, tell).await;
    let _ = std::fs::remove_file(&file);
    result
}

async fn check_tries(
    ears: &Ears,
    file: &Path,
    mic: Mic,
    tell: &(dyn Fn(Update) + Sync),
) -> Result<Check, String> {
    tell(Update::Note(
        "Playing a sentence. If macOS asks to use the microphone or record sound, choose Allow.",
    ));
    let mut check = Check {
        call_sound: false,
        // Turned off, there is nothing to check.
        microphone: mic == Mic::Off,
        heard: String::new(),
    };
    let mut said = Vec::new();
    // More than once: the first try is usually spent on the questions.
    for _ in 0..6 {
        let mut player = tokio::process::Command::new("/usr/bin/afplay")
            .arg(file)
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("could not play the test sentence: {e}"))?;
        let pid = player.id().ok_or("the test sentence ended at once")?;
        let (tx, mut heard) = mpsc::unbounded_channel::<Heard>();
        let capture = macos::listen(
            Target::Pid(pid),
            if check.microphone {
                Mic::Off
            } else {
                mic.clone()
            },
            Arc::new(move |h| {
                let _ = tx.send(h);
            }),
        )?;
        let _ = player.wait().await;
        capture.stop();
        // While a permission question is open this waits for the answer.
        while !capture.stopped() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        drop(capture);
        let mut them = Resampler::new(RATE);
        let (mut rate, mut sound) = (RATE, Vec::new());
        while let Some(h) = heard.recv().await {
            let s = match h {
                Heard::Sound(s) => s,
                Heard::Silent(_) | Heard::Over => continue,
                Heard::Note(n) => {
                    if !said.contains(&n) {
                        tell(Update::Note(&n));
                        said.push(n);
                    }
                    continue;
                }
            };
            match s.who {
                Who::You => check.microphone |= s.samples.iter().any(|x| *x != 0.0),
                Who::Them => {
                    if s.rate != rate {
                        rate = s.rate;
                        them = Resampler::new(rate);
                    }
                    sound.extend(them.push(&s.samples));
                }
            }
        }
        if sound.iter().any(|x| *x != 0.0) {
            check.heard = ears.transcribe(&sound, None).await?;
            let want = words(SENTENCE);
            // The start can be missed while the tap opens.
            check.call_sound = shared(&want, &words(&check.heard)) * 2 >= want.len();
        }
        if check.call_sound && check.microphone {
            break;
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    Ok(check)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(pid: u32, bundle: &str, hears: bool) -> Program {
        Program {
            id: pid,
            pid,
            parent: 1,
            bundle: bundle.into(),
            hears,
            plays: true,
        }
    }

    #[test]
    fn names_find_the_processes_that_make_the_sound() {
        let zoom = Target::parse(Some("Zoom")).unwrap();
        assert!(zoom.matches(&program(9, "us.zoom.xos", true)));
        assert!(!zoom.matches(&program(9, "com.google.Chrome.helper", true)));
        let meet = Target::parse(Some("meet")).unwrap();
        assert!(meet.matches(&program(9, "com.google.Chrome.helper", false)));
        assert!(meet.matches(&program(9, "com.apple.WebKit.GPU", false)));
        assert!(!meet.matches(&program(9, "com.google.ChromeRemote", false)));
        let other = Target::parse(Some("com.example.calls")).unwrap();
        assert!(other.matches(&program(9, "com.example.Calls.helper", false)));
        assert!(Target::parse(Some("everything")).unwrap().everything());
        let err = Target::parse(Some("zooom")).unwrap_err();
        assert!(err.contains("zoom") && err.contains("--list"), "{err}");
    }

    #[test]
    fn guesses_the_app_that_uses_the_microphone() {
        let guess = Target::parse(None).unwrap();
        let mut all = vec![
            program(7, "com.apple.Music", false),
            program(8, "com.google.Chrome.helper", false),
        ];
        assert_eq!(guess.settle(&all), None);
        all[1].hears = true;
        assert_eq!(guess.settle(&all).unwrap().label(), "Chrome");
        all.push(program(9, "us.zoom.xos", true));
        assert_eq!(guess.settle(&all).unwrap().label(), "Zoom");
    }

    #[test]
    fn hears_everything_until_a_call_app_is_found() {
        let guess = Target::parse(None).unwrap();
        let mut all = vec![program(8, "com.google.Chrome.helper", false)];
        // A recorded meeting in a tab: it plays, and never uses the microphone.
        let now = guess.for_now(guess.settle(&all).as_ref());
        assert!(now.everything());
        assert!(now.playing(&all));
        all[0].plays = false;
        assert!(!now.playing(&all), "silence is fine when nothing plays");
        all.push(program(9, "us.zoom.xos", true));
        let now = guess.for_now(guess.settle(&all).as_ref());
        assert_eq!(now.label(), "Zoom");
        let zoom = Target::parse(Some("zoom")).unwrap();
        assert_eq!(zoom.for_now(None), zoom, "a chosen app stays the only one");
    }

    #[test]
    fn a_seat_hears_its_own_window_and_not_the_persons_browser() {
        let seat = Target::Seat {
            service: "Google Meet",
            pid: 50,
        };
        let mut pips = program(51, "com.google.Chrome.helper", false);
        pips.parent = 50;
        let mut yours = program(41, "com.google.Chrome.helper", true);
        yours.parent = 40;
        assert!(seat.matches(&pips));
        assert!(!seat.matches(&yours));
        // A call the person is on in another app doesn't take Pip away.
        assert_eq!(seat.settle(&[yours]).as_ref(), Some(&seat));
        assert_eq!(seat.label(), "Google Meet from Pip's seat");
    }

    #[test]
    fn a_call_is_over_a_minute_after_the_app_lets_go() {
        let mut end = CallEnd::default();
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        let mut p = program(1, "us.zoom.xos", false);
        p.plays = false;
        assert!(!end.over(&[&p], at(0)));
        assert!(!end.over(&[&p], at(100)), "no call yet");
        p.hears = true;
        assert!(!end.over(&[&p], at(101)));
        p.hears = false;
        p.plays = true;
        assert!(!end.over(&[&p], at(200)), "only muted");
        assert!(!end.over(&[], at(201)));
        assert!(!end.over(&[], at(230)));
        assert!(end.over(&[], at(262)));
        assert!(!end.over(&[], at(400)), "said once");
    }

    #[test]
    fn offers_open_apps_with_the_call_first() {
        let all = vec![
            program(1, "com.apple.WebKit.GPU", false),
            program(2, "com.google.Chrome.helper", true),
            program(3, "us.zoom.xos", false),
        ];
        let apps = call_apps(&all);
        let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Chrome", "Zoom"], "Safari isn't open");
        assert!(apps[0].calling && !apps[1].calling);
        for a in &apps {
            assert!(Target::parse(Some(&a.key)).is_ok());
        }
    }

    fn line(who: Who, start: f64, end: f64, text: &str) -> Line {
        Line {
            who,
            speaker: None,
            start,
            end,
            text: text.into(),
        }
    }

    #[test]
    fn drops_what_the_microphone_heard_from_the_speakers() {
        let mut page = Page::default();
        page.add(line(Who::You, 1.2, 4.1, "We ship the release on Friday"));
        assert!(
            page.settle(1.0).is_empty(),
            "the other side isn't known yet"
        );
        page.add(line(
            Who::Them,
            1.0,
            4.0,
            "We'll ship the release on Friday.",
        ));
        page.add(line(Who::You, 5.0, 6.0, "Friday works for me."));
        let shown = page.settle(5.0);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].who, Who::Them);
        let shown = page.settle(f64::INFINITY);
        assert_eq!(shown[0].text, "Friday works for me.");
        assert_eq!(page.echoes, 1);
        // The same words much later are an answer, not an echo.
        page.add(line(
            Who::You,
            60.0,
            62.0,
            "Ship the release on Friday, yes",
        ));
        assert_eq!(page.settle(f64::INFINITY).len(), 1);
    }

    #[test]
    fn lines_are_kept_in_the_order_they_were_said() {
        let mut page = Page::default();
        page.add(line(Who::You, 1.0, 2.0, "Hello there everyone"));
        page.add(line(Who::Them, 4.0, 5.0, "Hi, can you hear me?"));
        page.settle(2.5);
        page.settle(f64::INFINITY);
        assert_eq!(
            markdown("Call", &page.lines),
            "# Call\n\n\n**You** · 00:01\n\nHello there everyone\n\n**Them** · 00:04\n\nHi, can you hear me?\n"
        );
        assert_eq!(stamp(3725.9), "1:02:05");
    }

    #[test]
    fn people_have_numbers_until_they_have_names() {
        let by = |speaker| Line {
            speaker: Some(speaker),
            ..line(Who::Them, 1.0, 2.0, "Hi")
        };
        let one = [by(2), line(Who::You, 3.0, 4.0, "Hello")];
        assert_eq!(Labels::new(&one, None).of(&one[0]), "Them", "nobody else");
        let two = [by(1), by(2), line(Who::Them, 5.0, 6.0, "Hm")];
        assert_eq!(Labels::new(&two, None).of(&two[1]), "Speaker 2");
        let names = BTreeMap::from([(2, "Dana".to_string())]);
        let labels = Labels::new(&two, Some(&names));
        let all: Vec<String> = two.iter().map(|l| labels.of(l)).collect();
        assert_eq!(all, ["Speaker 1", "Dana", "Them"]);
    }

    #[test]
    fn a_side_keeps_time_through_gaps_and_a_new_device() {
        let dir = std::env::temp_dir().join(format!("listen-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("them.wav");
        let mut side = Side::new(Who::Them, Some(Tape::new(&path).unwrap()), None);
        let loud = |rate: usize| -> Vec<f32> {
            (0..rate)
                .map(|i| (i as f32 * 1200.0 / rate as f32).sin() * 0.3)
                .collect()
        };
        // Sound first comes three seconds in, then moves to another device.
        assert!(side.hear(48_000, &loud(48_000), Some(4.0)).is_empty());
        let first = side.hear(24_000, &loud(24_000), Some(9.0));
        assert!((first[0].start - 3.0).abs() < 0.1, "{}", first[0].start);
        assert!((side.cutter.clock() - 9.0).abs() < 0.1);
        assert!(side.skip_to(9.4, 1.0).is_none());
        assert!((side.skip_to(20.0, 1.0).unwrap().start - 8.0).abs() < 0.1);
        drop(side);
        let (_, kept) = sound::read_wav(&std::fs::read(&path).unwrap()).unwrap();
        let seconds = kept.len() as f64 / f64::from(RATE);
        assert!((seconds - 20.0).abs() < 0.1, "{seconds}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
