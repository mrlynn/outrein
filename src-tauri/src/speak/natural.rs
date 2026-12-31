//! Pip's natural voice: Kokoro, a small open model that came down once and
//! runs here. It has an engine of its own, the same bundled llama-server as
//! chat with its own folder, so speaking never unloads the chat model and the
//! voice never shows up in the model picker.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::OnceCell;

use super::{Quality, Voice};
use crate::llamaengine::{LlamaEngine, SIDE_ENGINE, locate_binary};
use crate::llamamodels::{
    CANCELLED, Download, GgufRequest, HUB, Progress, STAGING, final_path, is_installed,
    partial_bytes,
};

const NAME: &str = "Kokoro-82M";
/// Its size before Hugging Face has said it.
const BYTES: u64 = 270_230_752;
/// Tells its voices from the Mac's.
const PREFIX: &str = "kokoro:";
/// The best of its English voices, by its makers' own grades. The others
/// don't sound better than these, and other languages would need a program
/// that turns their text into sounds.
const VOICES: [(&str, &str, &str); 8] = [
    ("af_heart", "Heart", "en-US"),
    ("af_bella", "Bella", "en-US"),
    ("am_michael", "Michael", "en-US"),
    ("am_fenrir", "Fenrir", "en-US"),
    ("am_puck", "Puck", "en-US"),
    ("bf_emma", "Emma", "en-GB"),
    ("bm_george", "George", "en-GB"),
    ("bm_fable", "Fable", "en-GB"),
];
/// Plenty for one piece; the chat engine's window would take gigabytes more.
const CONTEXT: u32 = 4096;
/// Longer than this for one piece and the Mac's own voice takes over.
const PATIENCE: Duration = Duration::from_secs(20);
/// Loading can take up to a minute the first time, while macOS prepares the
/// model for its graphics chip. Nobody waits that long for a sound: after
/// this the Mac's own voice speaks, and the loading goes on.
const SILENCE: Duration = Duration::from_secs(8);
const LOAD: Duration = Duration::from_secs(180);
/// The engine lets go of the model after 10 quiet minutes.
const STAYS: Duration = Duration::from_secs(590);
/// After a failure the Mac's voice does the talking for this long, so each
/// sentence doesn't wait in vain.
const REST: Duration = Duration::from_secs(300);
/// Pieces shorter than this are said together with the next.
const SHORT: usize = 80;
/// A piece this long is cut at a comma or a space.
const LONG: usize = 260;
/// Pieces kept: the one being said and those made ahead.
const KEEP: usize = 6;

/// Why there is no sound.
#[derive(Debug, Clone, PartialEq)]
pub enum No {
    /// It is on its way, and next time it will be there.
    Loading,
    Failed(String),
}

/// The voice, as Settings shows it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Natural {
    pub ready: bool,
    /// It is on its way now, or being loaded for the first time.
    pub running: bool,
    pub done: u64,
    pub total: u64,
    pub bytes_per_sec: u64,
    /// Why the last download stopped, when it wasn't on purpose.
    pub error: Option<String>,
    /// Why this build or computer can't use it.
    pub unavailable: Option<String>,
    /// Why the Mac's own voice spoke instead, the last time it did.
    pub trouble: Option<String>,
}

#[derive(Default)]
struct Fetch {
    /// Set while it runs; true stops it.
    cancel: Option<Arc<AtomicBool>>,
    at: Option<Progress>,
    error: Option<String>,
}

static FETCH: Mutex<Fetch> = Mutex::new(Fetch {
    cancel: None,
    at: None,
    error: None,
});
static ENGINE: OnceLock<LlamaEngine> = OnceLock::new();
/// When it last made a sound, which says whether the model is loaded.
static LAST: Mutex<Option<Instant>> = Mutex::new(None);
static LOADING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static TROUBLE: Mutex<Option<(Instant, String)>> = Mutex::new(None);

fn root(data_dir: &Path) -> PathBuf {
    data_dir.join("voice")
}

fn folder(data_dir: &Path) -> PathBuf {
    crate::modelslocation::home_for(data_dir)
        .join("voice")
        .join("models")
}

fn request() -> GgufRequest {
    GgufRequest {
        name: NAME.into(),
        repo: "ggml-org/Kokoro-82M-GGUF".into(),
        files: vec![
            "Kokoro-82M-F32.gguf".into(),
            "mmproj-Kokoro-82M-F16.gguf".into(),
        ],
        for_model: None,
    }
}

fn engine(data_dir: &Path) -> &'static LlamaEngine {
    ENGINE.get_or_init(|| {
        // A companion says each sentence while the model still writes the next.
        let beside = std::env::var(SIDE_ENGINE).is_ok_and(|s| s == crate::companion::SIDE);
        LlamaEngine::new(root(data_dir), locate_binary())
            .follow_location(data_dir.to_path_buf(), "voice/models", None)
            .with_context(CONTEXT)
            .on_processor(beside)
    })
}

fn is_here(data_dir: &Path) -> bool {
    is_installed(&folder(data_dir), &request())
}

fn unavailable(data_dir: &Path) -> Option<String> {
    if cfg!(target_os = "macos") {
        engine(data_dir).problem()
    } else {
        Some("Reading aloud needs a Mac.".into())
    }
}

/// Its voices, the best first. None before it is downloaded.
pub fn voices(data_dir: &Path) -> Vec<Voice> {
    let coming = FETCH.lock().unwrap().cancel.is_some();
    if coming || !is_here(data_dir) || unavailable(data_dir).is_some() {
        return Vec::new();
    }
    VOICES
        .iter()
        .map(|(id, name, language)| Voice {
            id: format!("{PREFIX}{id}"),
            name: (*name).into(),
            language: (*language).into(),
            quality: Quality::Natural,
        })
        .collect()
}

/// The model's name for a voice of ours, or None for one of the Mac's.
pub fn voice_of(id: &str) -> Option<&'static str> {
    let id = id.strip_prefix(PREFIX)?;
    VOICES.iter().map(|v| v.0).find(|v| *v == id)
}

pub fn state(data_dir: &Path) -> Natural {
    describe(data_dir, &FETCH.lock().unwrap())
}

fn describe(data_dir: &Path, fetch: &Fetch) -> Natural {
    let ready = is_here(data_dir);
    let total = fetch.at.as_ref().map_or(BYTES, |p| p.total);
    let done = match &fetch.at {
        _ if ready => total,
        Some(p) => p.done,
        None => partial_bytes(&folder(data_dir), &request()),
    };
    Natural {
        ready,
        running: fetch.cancel.is_some(),
        done: done.min(total),
        total,
        bytes_per_sec: fetch.at.as_ref().map_or(0, |p| p.bytes_per_sec),
        error: fetch.error.clone(),
        unavailable: unavailable(data_dir),
        trouble: TROUBLE.lock().unwrap().as_ref().map(|t| t.1.clone()),
    }
}

/// Downloads it, or picks up where an earlier try stopped, and tells how it
/// goes. Does nothing when that is already happening.
pub async fn get(data_dir: &Path, hub: &reqwest::Client, tell: impl Fn(Natural)) {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut f = FETCH.lock().unwrap();
        if f.cancel.is_some() || is_here(data_dir) {
            return;
        }
        *f = Fetch {
            cancel: Some(cancel.clone()),
            ..Fetch::default()
        };
    }
    tell(state(data_dir));
    let models = folder(data_dir);
    let ready = crate::modelslocation::begin_change(data_dir).and_then(|change| {
        crate::modelslocation::ensure_dir(data_dir, &models)?;
        Ok(change)
    });
    let result = match ready {
        Err(e) => Err(e),
        Ok(_change) => Download {
            http: hub,
            hub: HUB,
            models: &models,
            cancel: &cancel,
            free: crate::disk::available(&models),
        }
        .run(&request(), |p| {
            FETCH.lock().unwrap().at = Some(p);
            tell(state(data_dir));
        })
        .await
        .map(drop),
    };
    // An engine that looked at the folder before doesn't know the model yet.
    engine(data_dir).stop().await;
    *LAST.lock().unwrap() = None;
    rested();
    if result.is_ok() {
        tell(state(data_dir));
        if let Err(why) = load(data_dir).await {
            failed(why);
        }
    }
    *FETCH.lock().unwrap() = Fetch {
        error: result.err().filter(|e| e != CANCELLED),
        ..Fetch::default()
    };
    tell(state(data_dir));
}

/// Stops the download. What came down is kept.
pub fn stop_download() {
    if let Some(cancel) = &FETCH.lock().unwrap().cancel {
        cancel.store(true, Ordering::SeqCst);
    }
}

/// What is on the disk of it: the model, and what a stopped download left.
pub fn on_disk(data_dir: &Path) -> Vec<PathBuf> {
    let folder = folder(data_dir);
    [
        final_path(&folder, &request()),
        folder.join(STAGING).join(NAME),
    ]
    .into_iter()
    .filter(|p| p.exists())
    .collect()
}

/// Deletes it. The Mac's own voice speaks from then on.
pub async fn remove(data_dir: &Path) -> Result<(), String> {
    if FETCH.lock().unwrap().cancel.is_some() {
        return Err("The voice is still downloading. Stop that first.".into());
    }
    engine(data_dir).stop().await;
    *LAST.lock().unwrap() = None;
    for path in on_disk(data_dir) {
        std::fs::remove_dir_all(&path).map_err(|e| e.to_string())?;
    }
    rested();
    Ok(())
}

/// For the app quitting.
pub fn stop_now() {
    if let Some(engine) = ENGINE.get() {
        engine.stop_now();
    }
}

/// Stops the voice engine so it can start again from a new models folder.
pub async fn stop_engine() {
    if let Some(engine) = ENGINE.get() {
        engine.stop().await;
    }
}

/// It failed not long ago, so the Mac's voice does the talking.
pub fn resting() -> bool {
    let t = TROUBLE.lock().unwrap();
    t.as_ref().is_some_and(|(at, _)| at.elapsed() < REST)
}

/// Try it again right away.
pub fn rested() {
    *TROUBLE.lock().unwrap() = None;
}

pub fn failed(why: String) {
    *TROUBLE.lock().unwrap() = Some((Instant::now(), why));
}

/// How fast it talks, from macOS's rate, where 0.5 is normal.
pub fn speed(rate: f32) -> f32 {
    // Two decimals, so the same choice always finds what was made ahead.
    (rate * 200.0).round() / 100.0
}

/// A reply in pieces to make one after the other: short enough that the first
/// is soon there, and long enough to sound like one thought.
pub fn pieces(lines: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        let mut held = String::new();
        for sentence in sentences(line) {
            for part in cut(sentence) {
                if !held.is_empty() {
                    held.push(' ');
                }
                held.push_str(part);
                // The first clause goes out alone, so the first sound is sooner.
                if out.is_empty()
                    && let Some((clause, rest)) = first_clause(&held)
                {
                    out.push(clause);
                    held = rest;
                }
                // Silence is worse than a short start.
                if out.is_empty() || held.chars().count() >= SHORT {
                    out.push(std::mem::take(&mut held));
                }
            }
        }
        if !held.is_empty() {
            out.push(held);
        }
    }
    out
}

/// Ends of sentences: a full stop or the like, a space, and no small letter
/// after it, so "e.g. this" stays together.
fn sentences(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut from = 0;
    for (i, c) in line.char_indices() {
        if !c.is_whitespace() || i < from {
            continue;
        }
        let before = line[from..i].trim_end_matches(['"', '\'', '”', '’', ')']);
        let after = line[i..].trim_start().chars().next();
        if before.ends_with(['.', '!', '?', '…']) && after.is_some_and(|c| !c.is_lowercase()) {
            out.push(line[from..i].trim());
            from = i + c.len_utf8();
        }
    }
    out.push(line[from..].trim());
    out.retain(|s| !s.is_empty());
    out
}

/// The first clause of a sentence, when it is long enough to say on its own.
fn first_clause(sentence: &str) -> Option<(String, String)> {
    let text = sentence.trim();
    let at = text
        .char_indices()
        .find_map(|(i, c)| matches!(c, ',' | ';' | ':').then_some(i + c.len_utf8()))?;
    let clause = text[..at].trim();
    if clause.chars().count() < 12 {
        return None;
    }
    let rest = text[at..].trim().to_string();
    if rest.is_empty() {
        return None;
    }
    Some((clause.to_string(), rest))
}

/// A sentence that is too long, in parts.
fn cut(sentence: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = sentence;
    while let Some((end, _)) = rest.char_indices().nth(LONG) {
        let head = &rest[..end];
        let at = head
            .rfind([',', ';', ':'])
            .filter(|i| *i > end / 3)
            .map(|i| i + 1)
            .or_else(|| head.rfind(char::is_whitespace).filter(|i| *i > 0))
            .unwrap_or(end);
        out.push(rest[..at].trim());
        rest = rest[at..].trim_start();
    }
    if !rest.is_empty() {
        out.push(rest);
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
struct Wanted {
    text: String,
    voice: &'static str,
    speed: f32,
}

type Sound = Arc<Vec<u8>>;
type Made = VecDeque<(Wanted, Arc<OnceCell<Sound>>)>;

static MADE: Mutex<Made> = Mutex::new(VecDeque::new());

/// Where the sound of `wanted` goes, shared by everyone who asks for it.
fn cell(made: &mut Made, wanted: &Wanted) -> Arc<OnceCell<Sound>> {
    if let Some((_, cell)) = made.iter().find(|(w, _)| w == wanted) {
        return cell.clone();
    }
    if made.len() >= KEEP {
        made.pop_front();
    }
    let cell = Arc::new(OnceCell::new());
    made.push_back((wanted.clone(), cell.clone()));
    cell
}

fn loaded() -> bool {
    LAST.lock().unwrap().is_some_and(|t| t.elapsed() < STAYS)
}

/// Whether the voice was loaded recently enough to speak without a cold start.
pub fn warm_now() -> bool {
    loaded()
}

/// Loads the voice ahead of the first sentence.
pub async fn warm(data_dir: &Path) -> Result<(), String> {
    load(data_dir).await
}

/// Starts the engine and has it say a word, unless it did not long ago.
async fn load(data_dir: &Path) -> Result<(), String> {
    let _one = LOADING.lock().await;
    if loaded() {
        return Ok(());
    }
    let word = Wanted {
        text: "Hello.".into(),
        voice: VOICES[0].0,
        speed: 1.0,
    };
    let engine = engine(data_dir);
    let base = engine.ensure_running().await?;
    tokio::time::timeout(LOAD, make(&base, &engine.api_key(), &word))
        .await
        .map_err(|_| "it didn't load".to_string())??;
    *LAST.lock().unwrap() = Some(Instant::now());
    Ok(())
}

/// The sound of one piece, as a WAV file. One that was made ahead is there at
/// once, and one that is being made is waited for, not made twice.
pub async fn sound(
    data_dir: &Path,
    text: &str,
    voice: &'static str,
    speed: f32,
) -> Result<Sound, No> {
    if !loaded() {
        let dir = data_dir.to_path_buf();
        // On its own, so it goes on when nobody waits for it any more.
        let loading = tokio::spawn(async move { load(&dir).await });
        match tokio::time::timeout(SILENCE, loading).await {
            Err(_) => return Err(No::Loading),
            Ok(done) => done
                .map_err(|e| No::Failed(e.to_string()))?
                .map_err(No::Failed)?,
        }
    }
    let wanted = Wanted {
        text: text.into(),
        voice,
        speed,
    };
    let cell = cell(&mut MADE.lock().unwrap(), &wanted);
    let making = cell.get_or_try_init(|| async {
        let engine = engine(data_dir);
        let base = engine.ensure_running().await?;
        make(&base, &engine.api_key(), &wanted).await.map(Arc::new)
    });
    let result = match tokio::time::timeout(PATIENCE, making).await {
        Ok(made) => made.cloned(),
        Err(_) => Err(format!(
            "it took longer than {} seconds for one sentence",
            PATIENCE.as_secs()
        )),
    };
    *LAST.lock().unwrap() = result.is_ok().then(Instant::now);
    result.map_err(No::Failed)
}

async fn make(base: &str, key: &str, wanted: &Wanted) -> Result<Vec<u8>, String> {
    let http = reqwest::Client::builder()
        .no_proxy()
        .build()
        .map_err(|e| e.to_string())?;
    let url = base.trim_end_matches("/v1");
    let res = http
        .post(format!("{url}/tts"))
        .bearer_auth(key)
        .json(&serde_json::json!({
            "model": NAME,
            "input": wanted.text,
            "voice": wanted.voice,
            "speed": wanted.speed,
            "response_format": "wav",
            "stream": true,
        }))
        .send()
        .await
        .map_err(|e| format!("it didn't answer: {e}"))?;
    let status = res.status();
    // Read as it arrives. Kokoro still finishes a piece before the first bytes
    // on this engine; a later engine that streams can start sooner.
    let mut body = Vec::new();
    let mut res = res;
    while let Some(chunk) = res.chunk().await.map_err(|e| e.to_string())? {
        body.extend_from_slice(&chunk);
    }
    if !status.is_success() || !body.starts_with(b"RIFF") {
        let short: String = String::from_utf8_lossy(&body).chars().take(300).collect();
        return Err(format!("it answered {status}: {short}"));
    }
    Ok(body.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn starts_with_the_first_clause_so_the_sound_can_begin() {
        let got = pieces(&lines(
            "I'm doing well, thanks for asking about the upload.",
        ));
        assert_eq!(got[0], "I'm doing well,");
        assert!(got.iter().skip(1).any(|p| p.contains("thanks")));
    }

    #[test]
    fn starts_with_one_sentence_and_joins_short_ones_after_it() {
        let got = pieces(&lines(
            "Yes. It works. I ran it twice, e.g. on an empty folder, and both times it was done in 3.5 seconds. Good.\nNext line.",
        ));
        assert_eq!(
            got,
            [
                "Yes.",
                "It works. I ran it twice, e.g. on an empty folder, and both times it was done in 3.5 seconds.",
                "Good.",
                "Next line.",
            ]
        );
    }

    #[test]
    fn cuts_a_very_long_sentence_and_loses_nothing() {
        let long = "one two three, ".repeat(60) + "é".repeat(600).as_str();
        let got = pieces(&lines(&long));
        assert!(got.len() > 4);
        assert!(got.iter().all(|p| p.chars().count() <= LONG + SHORT));
        let plain = |s: &str| s.split_whitespace().collect::<String>();
        assert_eq!(plain(&got.concat()), plain(&long));
    }

    #[test]
    fn knows_its_own_voices_and_none_before_the_download() {
        assert_eq!(voice_of("kokoro:af_heart"), Some("af_heart"));
        assert_eq!(voice_of("kokoro:nobody"), None);
        assert_eq!(voice_of("com.apple.voice.premium.en-US.Zoe"), None);
        let dir = std::env::temp_dir().join(format!("voice-{}", uuid::Uuid::new_v4()));
        assert!(voices(&dir).is_empty() && on_disk(&dir).is_empty());
        assert_eq!([speed(0.42), speed(0.5), speed(0.57)], [0.84, 1.0, 1.14]);
        crate::llamamodels::validate(&request()).unwrap();
    }

    #[test]
    fn says_how_far_the_download_is() {
        let dir = std::env::temp_dir().join(format!("voice-{}", uuid::Uuid::new_v4()));
        let part = folder(&dir).join(STAGING).join(NAME);
        std::fs::create_dir_all(&part).unwrap();
        std::fs::write(part.join("x.part"), [0; 500]).unwrap();
        let s = describe(&dir, &Fetch::default());
        assert_eq!(
            (s.ready, s.running, s.done, s.total),
            (false, false, 500, BYTES)
        );
        std::fs::create_dir_all(final_path(&folder(&dir), &request())).unwrap();
        let s = describe(&dir, &Fetch::default());
        assert!(s.ready && s.done == s.total);
        assert_eq!(on_disk(&dir).len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn shares_what_is_made_and_forgets_the_oldest() {
        let mut made = Made::new();
        let want = |n: usize, speed| Wanted {
            text: n.to_string(),
            voice: "af_heart",
            speed,
        };
        let first = cell(&mut made, &want(0, 1.0));
        assert!(Arc::ptr_eq(&first, &cell(&mut made, &want(0, 1.0))));
        assert!(!Arc::ptr_eq(&first, &cell(&mut made, &want(0, 1.14))));
        for n in 1..=KEEP {
            cell(&mut made, &want(n, 1.0));
        }
        assert_eq!(made.len(), KEEP);
        assert!(!Arc::ptr_eq(&first, &cell(&mut made, &want(0, 1.0))));
    }

    async fn fake(status: &str, body: &str) -> (String, tokio::task::JoinHandle<String>) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", l.local_addr().unwrap());
        let reply = format!(
            "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        let seen = tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let mut got = Vec::new();
            let mut buf = [0u8; 4096];
            while !got.ends_with(b"}") {
                let n = s.read(&mut buf).await.unwrap();
                if n == 0 {
                    break;
                }
                got.extend_from_slice(&buf[..n]);
            }
            s.write_all(reply.as_bytes()).await.unwrap();
            String::from_utf8(got).unwrap()
        });
        (url, seen)
    }

    #[tokio::test]
    async fn asks_the_engine_for_a_sound_file() {
        let wanted = Wanted {
            text: "Hello.".into(),
            voice: "bf_emma",
            speed: 1.0,
        };
        let (url, seen) = fake("200 OK", "RIFFsound").await;
        assert_eq!(make(&url, "k", &wanted).await.unwrap(), b"RIFFsound");
        let got = seen.await.unwrap();
        assert!(got.starts_with("POST /tts "), "{got}");
        assert!(got.to_lowercase().contains("authorization: bearer k"));
        assert!(got.contains(r#""voice":"bf_emma""#) && got.contains(r#""input":"Hello.""#));

        let (url, _seen) = fake("400 Bad", "unknown voice").await;
        let err = make(&url, "k", &wanted).await.unwrap_err();
        assert!(err.contains("unknown voice"), "{err}");
    }

    /// The real model, on a machine that has it:
    /// `OUTREIN_VOICE_DIR=<data folder> cargo test real_voice -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs the voice model and a real engine"]
    async fn real_voice_speaks() {
        let dir = PathBuf::from(std::env::var("OUTREIN_VOICE_DIR").unwrap());
        assert!(is_here(&dir), "no model in {}", folder(&dir).display());
        let text = lines("Hello, I'm Pip. I looked at your tests, and one of them is slow.");
        let began = Instant::now();
        load(&dir).await.unwrap();
        println!("loaded in {:?}", began.elapsed());
        for piece in pieces(&text) {
            let began = Instant::now();
            let wav = sound(&dir, &piece, "af_heart", 1.0).await.unwrap();
            // 24 kHz, 16 bits.
            let long = (wav.len() - 44) as f32 / 48_000.0;
            println!("{:?} for {long:.1} s: {piece}", began.elapsed());
            assert!(long > 0.5);
            let again = Instant::now();
            sound(&dir, &piece, "af_heart", 1.0).await.unwrap();
            assert!(again.elapsed() < Duration::from_millis(50));
        }
        engine(&dir).stop().await;
    }
}
