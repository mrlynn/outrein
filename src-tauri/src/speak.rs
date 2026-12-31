//! Pip reads a reply aloud, with the natural voice (natural.rs) or the ones
//! macOS already has. Nothing leaves the Mac. One reply at a time, and never
//! while the microphone is open: Pip would write down its own words.

pub mod canned;
#[cfg(target_os = "macos")]
#[path = "speak/mac.rs"]
pub(super) mod mac;
pub mod natural;

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{mpsc, oneshot};
use tokio::task::AbortHandle;

use crate::error::{AppError, AppResult};
use natural::No;

const LOOK: Duration = Duration::from_millis(100);
/// A voice that hasn't made a sound by then isn't going to.
const START: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    not(target_os = "macos"),
    allow(dead_code, reason = "only a Mac has voices to list")
)]
pub enum Quality {
    Standard,
    Enhanced,
    Premium,
    /// The downloaded one, better than any the Mac has.
    Natural,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Voice {
    pub id: String,
    pub name: String,
    /// Such as `en-US`.
    pub language: String,
    pub quality: Quality,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Speaking {
    /// The message being read.
    pub id: String,
}

struct Desk {
    now: Option<Speaking>,
    /// Counts readings, so an old one can't end a newer one.
    turn: u64,
}

/// Sentences being made ahead of their turn.
static AHEAD: Mutex<Vec<AbortHandle>> = Mutex::new(Vec::new());

static DESK: Mutex<Desk> = Mutex::new(Desk { now: None, turn: 0 });

/// Whether a reply is being read now.
pub fn speaking() -> bool {
    DESK.lock().unwrap().now.is_some()
}

/// A call, or dictation that is not echo-cancelled, must keep the voice quiet.
/// Talk's own cut-in listener is echo-cancelled, so it does not block speech.
pub fn may_speak(call_listening: bool, dictating: bool, overlap: bool) -> bool {
    !call_listening && !(dictating && !overlap)
}

fn listener_blocks_speech() -> bool {
    !may_speak(
        crate::listen::session::current().is_some(),
        crate::listen::dictate::current().is_some(),
        crate::listen::dictate::overlap(),
    )
}

fn blocked_speech_reason() -> &'static str {
    if crate::listen::session::current().is_some() {
        "Pip can't talk while a call is being written down."
    } else {
        "Pip can't talk while the microphone is open without echo cancellation."
    }
}

/// What the voice reads in one breath, with a short rest after each.
pub fn breaths(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| l.chars().any(char::is_alphanumeric))
        .map(str::to_string)
        .collect()
}

/// Best first, then by name. Joke voices are left out before this.
fn sorted(mut voices: Vec<Voice>) -> Vec<Voice> {
    voices.sort_by(|a, b| b.quality.cmp(&a.quality).then_with(|| a.name.cmp(&b.name)));
    voices
}

async fn on_main<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(work());
    })
    .ok()?;
    rx.await.ok()
}

pub async fn voices(app: &AppHandle) -> Vec<Voice> {
    let mut all = natural::voices(&data_dir(app));
    all.extend(sorted(on_main(app, sys::voices).await.unwrap_or_default()));
    all
}

fn data_dir(app: &AppHandle) -> PathBuf {
    app.state::<crate::AppState>().data_dir.clone()
}

/// Between 0 and 1; macOS calls 0.5 normal.
fn pace(rate: f32) -> f32 {
    if rate.is_finite() {
        rate.clamp(0.3, 0.7)
    } else {
        0.5
    }
}

/// The natural voice `voice` names, unless it failed a moment ago.
fn natural_voice(voice: Option<&str>) -> Option<&'static str> {
    voice
        .and_then(natural::voice_of)
        .filter(|_| !natural::resting())
}

/// Loads the voice and makes the fixed Talk lines, so they can start at once.
pub async fn warm(app: &AppHandle, voice: Option<String>, rate: f32) {
    let dir = data_dir(app);
    if natural_voice(voice.as_deref()).is_some() {
        let _ = natural::warm(&dir).await;
    }
    canned::warm(&dir, voice.as_deref(), pace(rate)).await;
}

/// Makes the sound of what will be said next, so it follows without a gap.
/// The Mac's own voices need no such thing.
pub fn prepare(app: &AppHandle, text: &str, voice: Option<&str>, rate: f32) {
    if canned::ready(&data_dir(app), voice.unwrap_or(""), pace(rate), text).is_some() {
        return;
    }
    let Some(voice) = natural_voice(voice) else {
        return;
    };
    let (dir, speed) = (data_dir(app), natural::speed(pace(rate)));
    // The rest is made while the first is said.
    let Some(first) = natural::pieces(&breaths(text)).into_iter().next() else {
        return;
    };
    let task = tokio::spawn(async move {
        // If it can't, whoever says it finds out.
        let _ = natural::sound(&dir, &first, voice, speed).await;
    });
    let mut ahead = AHEAD.lock().unwrap();
    ahead.retain(|t| !t.is_finished());
    ahead.push(task.abort_handle());
}

/// Reads `text`, instead of whatever was being read. How it goes comes as
/// `speak-state`: the message, then null.
pub async fn start(
    app: &AppHandle,
    id: String,
    text: &str,
    voice: Option<String>,
    rate: f32,
) -> AppResult<()> {
    let breaths = breaths(text);
    if breaths.is_empty() {
        return Err(AppError::Other(
            "There is nothing in this reply to read aloud.".into(),
        ));
    }
    if listener_blocks_speech() {
        return Err(AppError::Other(blocked_speech_reason().into()));
    }
    let turn = {
        let mut desk = DESK.lock().unwrap();
        desk.turn += 1;
        desk.now = Some(Speaking { id });
        desk.turn
    };
    tell(app);
    let rate = pace(rate);
    if breaths.len() == 1
        && let Some(wav) = canned::ready(
            &data_dir(app),
            voice.as_deref().unwrap_or(""),
            rate,
            &breaths[0],
        )
        && on_main(app, move || sys::play(&wav)).await == Some(true)
    {
        crate::talktime::tts_model("canned", true);
        crate::talktime::tts_first();
        tauri::async_runtime::spawn(follow(app.clone(), turn));
        return Ok(());
    }
    if let Some(natural) = natural_voice(voice.as_deref()) {
        tauri::async_runtime::spawn(perform(app.clone(), turn, breaths, natural, rate));
        return Ok(());
    }
    // A natural voice that is resting: the Mac has no voice by that name.
    let voice = voice.filter(|v| natural::voice_of(v).is_none());
    if !mac_voice(app, turn, breaths, voice, rate).await {
        over(app, turn);
        return Err(AppError::Other("Reading aloud needs a Mac.".into()));
    }
    crate::talktime::tts_model("macOS", true);
    crate::talktime::tts_first();
    tauri::async_runtime::spawn(follow(app.clone(), turn));
    Ok(())
}

fn is_turn(turn: u64) -> bool {
    DESK.lock().unwrap().turn == turn
}

async fn mac_voice(
    app: &AppHandle,
    turn: u64,
    breaths: Vec<String>,
    voice: Option<String>,
    rate: f32,
) -> bool {
    // Stopped or replaced while this waited for its turn is fine too.
    on_main(app, move || {
        !is_turn(turn) || sys::speak(&breaths, voice.as_deref(), rate)
    })
    .await
        == Some(true)
}

/// Says it with the natural voice: each piece is made while the one before it
/// is said. If one can't be made, the Mac's own voice says the rest.
async fn perform(app: AppHandle, turn: u64, breaths: Vec<String>, voice: &'static str, rate: f32) {
    let pieces = natural::pieces(&breaths);
    let (dir, speed) = (data_dir(&app), natural::speed(rate));
    let (made, mut ready) = mpsc::channel(1);
    let to_make = pieces.clone();
    let maker = tokio::spawn(async move {
        for piece in to_make {
            let sound = natural::sound(&dir, &piece, voice, speed).await;
            let last = sound.is_err();
            if made.send(sound).await.is_err() || last {
                return;
            }
        }
    });
    let mut said = 0;
    let trouble = loop {
        let next = tokio::select! {
            next = ready.recv() => next,
            () = replaced(turn) => break None,
        };
        let wav = match next {
            None => break None,
            Some(Err(why)) => break Some(why),
            Some(Ok(wav)) => wav,
        };
        if on_main(&app, move || !is_turn(turn) || sys::play(&wav)).await != Some(true) {
            break Some(No::Failed("macOS couldn't play it".into()));
        }
        crate::talktime::tts_model("Kokoro-82M", natural::warm_now());
        crate::talktime::tts_first();
        said += 1;
        while is_turn(turn) && on_main(&app, sys::speaking).await == Some(true) {
            tokio::time::sleep(LOOK / 2).await;
        }
    };
    maker.abort();
    let Some(why) = trouble.filter(|_| is_turn(turn)) else {
        return over(&app, turn);
    };
    // Still loading is no failure: it will be there for the next one.
    if let No::Failed(why) = why {
        natural::failed(why);
    }
    let rest = pieces[said..].to_vec();
    if mac_voice(&app, turn, rest, None, rate).await {
        follow(app, turn).await;
    } else {
        over(&app, turn);
    }
}

/// Resolves once `turn` is stopped or something else is being read.
async fn replaced(turn: u64) {
    while is_turn(turn) {
        tokio::time::sleep(LOOK).await;
    }
}

/// Says when it is over.
async fn follow(app: AppHandle, turn: u64) {
    let (asked, mut heard) = (Instant::now(), false);
    loop {
        tokio::time::sleep(LOOK).await;
        if !is_turn(turn) {
            return;
        }
        let speaking = on_main(&app, sys::speaking).await.unwrap_or(false);
        heard |= speaking;
        if !speaking && (heard || asked.elapsed() > START) {
            over(&app, turn);
            return;
        }
    }
}

fn over(app: &AppHandle, turn: u64) {
    {
        let mut desk = DESK.lock().unwrap();
        if desk.turn != turn {
            return;
        }
        desk.now = None;
    }
    tell(app);
}

/// Lowers or restores the speaking volume. Used while Talk decides a cut-in.
pub async fn duck(app: &AppHandle, on: bool) {
    DUCKED.store(on, Ordering::Relaxed);
    on_main(app, move || sys::duck(on)).await;
}

static DUCKED: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "macos")]
pub fn ducked() -> bool {
    DUCKED.load(Ordering::Relaxed)
}

/// Stops at once. The voice is quiet when this returns.
pub async fn stop(app: &AppHandle) {
    DUCKED.store(false, Ordering::Relaxed);
    for task in AHEAD.lock().unwrap().drain(..) {
        task.abort();
    }
    let was = {
        let mut desk = DESK.lock().unwrap();
        desk.turn += 1;
        desk.now.take()
    };
    if was.is_some() {
        on_main(app, sys::stop).await;
        tell(app);
    }
}

fn tell(app: &AppHandle) {
    let now = DESK.lock().unwrap().now.clone();
    let _ = app.emit("speak-state", now);
}

#[cfg(target_os = "macos")]
use mac as sys;

#[cfg(not(target_os = "macos"))]
mod sys {
    pub fn voices() -> Vec<super::Voice> {
        Vec::new()
    }

    pub fn speak(_: &[String], _: Option<&str>, _: f32) -> bool {
        false
    }

    pub fn play(_: &[u8]) -> bool {
        false
    }

    pub fn speaking() -> bool {
        false
    }

    pub fn stop() {}

    pub fn duck(_: bool) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breathes_between_lines_and_skips_empty_ones() {
        assert_eq!(
            breaths("Fixed it.\n\n  \n---\nNow run the tests. "),
            ["Fixed it.", "Now run the tests."]
        );
        assert!(breaths(" \n***").is_empty());
    }

    #[test]
    fn pip_may_speak_while_his_cut_in_listener_is_open() {
        // A call still blocks. Plain dictation still blocks. The echo-cancelled
        // Talk listener does not: that is how Pip answers and still hears a cut-in.
        assert!(!may_speak(true, false, false));
        assert!(!may_speak(false, true, false));
        assert!(may_speak(false, true, true));
        assert!(may_speak(false, false, false));

        let overlap = crate::listen::dictate::overlap_for(true, true, true);
        assert!(
            overlap,
            "cut-in with echo cancellation opens an overlapping listener"
        );
        crate::listen::dictate::arm_for_test(overlap);
        assert!(
            may_speak(
                false,
                crate::listen::dictate::current().is_some(),
                crate::listen::dictate::overlap()
            ),
            "speech and the cut-in listener have to be allowed together"
        );
        crate::listen::dictate::arm_for_test(false);
        assert!(!may_speak(
            false,
            crate::listen::dictate::current().is_some(),
            crate::listen::dictate::overlap()
        ));
        crate::listen::dictate::disarm_for_test();
    }

    #[test]
    fn the_best_voices_come_first() {
        let v = |name: &str, quality| Voice {
            id: name.into(),
            name: name.into(),
            language: "en-US".into(),
            quality,
        };
        let names: Vec<String> = sorted(vec![
            v("Samantha", Quality::Standard),
            v("Zoe", Quality::Premium),
            v("Ava", Quality::Premium),
            v("Tom", Quality::Enhanced),
        ])
        .into_iter()
        .map(|v| v.name)
        .collect();
        assert_eq!(names, ["Ava", "Zoe", "Tom", "Samantha"]);
    }
}
