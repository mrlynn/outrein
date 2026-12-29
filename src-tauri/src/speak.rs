//! Pip reads a reply aloud, with the voices macOS already has. Nothing is
//! downloaded and nothing leaves the Mac. One reply at a time, and never while
//! the microphone is open: Pip would write down its own words.

#[cfg(target_os = "macos")]
#[path = "speak/mac.rs"]
mod mac;

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::oneshot;

use crate::error::{AppError, AppResult};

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

static DESK: Mutex<Desk> = Mutex::new(Desk { now: None, turn: 0 });

/// What the voice reads in one breath, with a short rest after each.
fn breaths(text: &str) -> Vec<String> {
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
    sorted(on_main(app, sys::voices).await.unwrap_or_default())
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
    if crate::listen::dictate::current().is_some() || crate::listen::session::current().is_some() {
        return Err(AppError::Other(
            "Pip is listening now, and would hear itself. Try again when that is over.".into(),
        ));
    }
    let turn = {
        let mut desk = DESK.lock().unwrap();
        desk.turn += 1;
        desk.now = Some(Speaking { id });
        desk.turn
    };
    tell(app);
    // Between 0 and 1; macOS calls 0.5 normal.
    let rate = if rate.is_finite() {
        rate.clamp(0.3, 0.7)
    } else {
        0.5
    };
    let began = on_main(app, move || {
        // Stopped or replaced while this waited for its turn.
        DESK.lock().unwrap().turn != turn || sys::speak(&breaths, voice.as_deref(), rate)
    })
    .await;
    if began != Some(true) {
        over(app, turn);
        return Err(AppError::Other("Reading aloud needs a Mac.".into()));
    }
    tauri::async_runtime::spawn(follow(app.clone(), turn));
    Ok(())
}

/// Says when it is over.
async fn follow(app: AppHandle, turn: u64) {
    let (asked, mut heard) = (Instant::now(), false);
    loop {
        tokio::time::sleep(LOOK).await;
        if DESK.lock().unwrap().turn != turn {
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

/// Stops at once. The voice is quiet when this returns.
pub async fn stop(app: &AppHandle) {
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

    pub fn speaking() -> bool {
        false
    }

    pub fn stop() {}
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
