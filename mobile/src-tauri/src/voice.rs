//! Talking to Pip and hearing her. The phone writes down what is said by
//! itself and never keeps the sound. Replies are said in the natural voice the
//! Mac makes, or in the phone's own.

#[cfg(target_os = "ios")]
#[path = "voice/ios.rs"]
mod sys;
#[cfg(not(target_os = "ios"))]
#[path = "voice/none.rs"]
mod sys;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use outrein_phone_link::Request;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::oneshot;

use crate::Link;

const LOOK: Duration = Duration::from_millis(50);
/// A voice that hasn't made a sound by then isn't going to.
const START: Duration = Duration::from_secs(4);
/// The Mac gives up on a sentence after 20 seconds.
const PATIENCE: Duration = Duration::from_secs(25);
/// The last words come a moment after the microphone closes.
const LAST_WORDS: Duration = Duration::from_millis(1500);
/// Sounds that wait to be played: this sentence, the next, and one to spare.
const AHEAD: usize = 4;

/// What the screens hear while the microphone is open, as `voice`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "is", rename_all = "camelCase")]
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub enum Heard {
    /// All of it so far.
    Words { text: String },
    /// How loud, from 0 to 1.
    Level { level: f32 },
    /// The microphone closed by itself, as when a call comes in.
    Over { why: Option<String> },
}

#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub fn tell(app: &AppHandle, heard: Heard) {
    let _ = app.emit("voice", heard);
}

/// What was said so far. After a pause the phone may start over with an empty
/// page, so what it had before is kept here.
#[derive(Debug, Default)]
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub struct Page {
    kept: String,
    now: String,
}

/// A pause this long may be followed by a new page.
const PAUSE: Duration = Duration::from_millis(900);

#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
impl Page {
    /// The recognizer's latest words, and how long after the ones before.
    pub fn hear(&mut self, text: &str, after: Duration) {
        let text = text.trim();
        // It ends with nothing when nothing was said since the last page.
        if text.is_empty() {
            return;
        }
        let count = |s: &str| s.split_whitespace().count();
        let first = |s: &str| {
            let word = s.split_whitespace().next().unwrap_or_default();
            let word: String = word.chars().filter(|c| c.is_alphanumeric()).collect();
            word.to_lowercase()
        };
        let (had, has) = (count(&self.now), count(text));
        // It changes its mind about words, but never drops half of them.
        let anew =
            has * 2 < had || (after > PAUSE && has <= had && first(text) != first(&self.now));
        if had > 0 && anew {
            self.kept = self.all();
        }
        self.now = text.into();
    }

    pub fn all(&self) -> String {
        match (self.kept.is_empty(), self.now.is_empty()) {
            (true, _) => self.now.clone(),
            (_, true) => self.kept.clone(),
            _ => format!("{} {}", self.kept, self.now),
        }
    }
}

/// Sounds from the Mac, until they are played.
#[derive(Default)]
pub struct Sounds(Mutex<VecDeque<(String, Arc<Vec<u8>>)>>);

impl Sounds {
    pub fn came(&self, id: &str, data: &str) {
        let Ok(wav) = B64.decode(data) else { return };
        let mut all = self.0.lock().unwrap();
        all.retain(|(i, _)| i != id);
        if all.len() >= AHEAD {
            all.pop_front();
        }
        all.push_back((id.into(), Arc::new(wav)));
    }

    fn take(&self, id: &str) -> Option<Arc<Vec<u8>>> {
        let mut all = self.0.lock().unwrap();
        let at = all.iter().position(|(i, _)| i == id)?;
        all.remove(at).map(|(_, wav)| wav)
    }

    fn has(&self, id: &str) -> bool {
        self.0.lock().unwrap().iter().any(|(i, _)| i == id)
    }
}

/// Counts what is said, so an old wait doesn't take the end of a newer one.
static TURN: AtomicU64 = AtomicU64::new(0);

async fn on_main<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    let (tx, rx) = oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(work());
    })
    .map_err(|e| e.to_string())?;
    rx.await.map_err(|e| e.to_string())
}

/// Whether this app can hear on this kind of phone.
#[tauri::command]
pub fn voice_can() -> bool {
    sys::CAN
}

/// Opens the microphone, and asks for it the first time.
#[tauri::command]
pub async fn voice_listen(app: AppHandle) -> Result<(), String> {
    hush(&app).await;
    sys::may_listen().await?;
    let to = app.clone();
    on_main(&app, move || sys::listen(to)).await?
}

/// Closes it, and gives back all that was said.
#[tauri::command]
pub async fn voice_done(app: AppHandle) -> Result<String, String> {
    if let Some(last) = on_main(&app, sys::finish).await? {
        let _ = tokio::time::timeout(LAST_WORDS, last).await;
    }
    on_main(&app, sys::close).await
}

#[tauri::command]
pub async fn voice_cancel(app: AppHandle) -> Result<(), String> {
    on_main(&app, sys::close).await.map(drop)
}

/// Asks the Mac for the sound of a sentence, to play under this id.
#[tauri::command]
pub async fn voice_fetch(
    link: Link<'_>,
    id: String,
    text: String,
    voice: String,
) -> Result<(), String> {
    let ask = Request::Sound {
        id: id.clone(),
        text,
        voice,
    };
    tokio::time::timeout(PATIENCE, link.please(ask))
        .await
        .map_err(|_| "late".to_string())??;
    link.sounds.has(&id).then_some(()).ok_or("gone".into())
}

/// Plays one that was fetched. Comes back when it is over or was stopped.
#[tauri::command]
pub async fn voice_play(app: AppHandle, link: Link<'_>, id: String) -> Result<(), String> {
    let wav = link.sounds.take(&id).ok_or("gone")?;
    say(&app, move || sys::play(&wav)).await
}

/// Says it in the phone's own voice, the best it has for that language.
#[tauri::command]
pub async fn voice_speak(app: AppHandle, text: String, language: String) -> Result<(), String> {
    say(&app, move || sys::speak(&text, &language)).await
}

async fn say(
    app: &AppHandle,
    begin: impl FnOnce() -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    let turn = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    on_main(app, begin).await??;
    let (began, mut heard) = (tokio::time::Instant::now(), false);
    loop {
        tokio::time::sleep(LOOK).await;
        if TURN.load(Ordering::SeqCst) != turn {
            return Ok(());
        }
        let speaking = on_main(app, sys::speaking).await?;
        heard |= speaking;
        if !speaking && (heard || began.elapsed() > START) {
            return Ok(());
        }
    }
}

/// Quiet at once. `over` lets other apps' sound come back.
#[tauri::command]
pub async fn voice_quiet(app: AppHandle) -> Result<(), String> {
    hush(&app).await;
    on_main(&app, sys::rest).await
}

async fn hush(app: &AppHandle) {
    TURN.fetch_add(1, Ordering::SeqCst);
    let _ = on_main(app, sys::hush).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(said: &[(&str, u64)]) -> String {
        let mut page = Page::default();
        for (text, after) in said {
            page.hear(text, Duration::from_millis(*after));
        }
        page.all()
    }

    #[test]
    fn words_grow_and_change() {
        let said = [
            ("Fix", 0),
            ("Fix the", 200),
            ("Fix a", 200),
            ("Fix a test", 1500),
        ];
        assert_eq!(page(&said), "Fix a test");
        // A better guess at the first word, in the middle of a sentence.
        assert_eq!(
            page(&[("Ate the test", 0), ("Fix the test", 200)]),
            "Fix the test"
        );
    }

    #[test]
    fn a_new_page_after_a_pause_loses_nothing() {
        let said = [
            ("Fix the upload test.", 0),
            ("Then", 1800),
            ("Then run it", 300),
            ("Then run it twice.", 300),
            ("Thanks", 2000),
            ("", 100),
        ];
        assert_eq!(
            page(&said),
            "Fix the upload test. Then run it twice. Thanks"
        );
        // Also when the first page had one word.
        assert_eq!(
            page(&[("Hello.", 0), ("Fix", 1200), ("Fix it", 200)]),
            "Hello. Fix it"
        );
        // And when the pause was too short to tell, but most words went.
        assert_eq!(
            page(&[("One two three", 0), ("Four", 300)]),
            "One two three Four"
        );
        // A phone that goes on writing on the same page.
        assert_eq!(
            page(&[("One two", 0), ("One two three", 3000)]),
            "One two three"
        );
    }

    #[test]
    fn sounds_wait_for_their_turn_and_are_played_once() {
        let sounds = Sounds::default();
        for i in 0..AHEAD + 1 {
            sounds.came(&i.to_string(), &B64.encode([i as u8]));
        }
        sounds.came("bad", "not base64!");
        assert!(!sounds.has("0") && !sounds.has("bad"));
        assert_eq!(*sounds.take("4").unwrap(), vec![4]);
        assert!(sounds.take("4").is_none());
    }
}
