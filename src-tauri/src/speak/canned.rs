//! Fixed Talk lines, made ahead in Pip's current voice so they start at once.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::natural;

static READY: Mutex<Option<HashMap<String, Vec<u8>>>> = Mutex::new(None);

/// Lines Talk says that never change with the answer.
pub const LINES: &[&str] = &[
    "On it.",
    "Sure, working on it.",
    "Give me a moment.",
    "Stopped.",
    "I'll do that next.",
    "I'm here.",
    "I need a click from you for this one.",
    "I stopped listening because it was quiet.",
];

fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join("speak").join("canned")
}

/// Voice, pace and words: a new voice or speed is a new sound.
pub fn key(voice: &str, rate: f32, text: &str) -> String {
    let raw = format!("{voice}|{rate:.2}|{text}");
    raw.bytes().map(|b| format!("{b:02x}")).collect()
}

fn load_map() -> HashMap<String, Vec<u8>> {
    READY.lock().unwrap().clone().unwrap_or_default()
}

fn remember(key: String, wav: Vec<u8>) {
    let mut slot = READY.lock().unwrap();
    slot.get_or_insert_with(HashMap::new).insert(key, wav);
}

/// The sound of a fixed line, if it was made for this voice and pace.
pub fn ready(data_dir: &Path, voice: &str, rate: f32, text: &str) -> Option<Vec<u8>> {
    let key = key(voice, rate, text);
    if let Some(wav) = load_map().get(&key) {
        return Some(wav.clone());
    }
    let path = folder(data_dir).join(format!("{key}.wav"));
    let wav = std::fs::read(path).ok()?;
    if wav.starts_with(b"RIFF") {
        remember(key, wav.clone());
        Some(wav)
    } else {
        None
    }
}

fn keep(data_dir: &Path, key: &str, wav: &[u8]) {
    remember(key.to_string(), wav.to_vec());
    let dir = folder(data_dir);
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(format!("{key}.wav")), wav);
}

/// Makes every fixed line in this voice, unless it is already here.
pub async fn warm(data_dir: &Path, voice: Option<&str>, rate: f32) {
    let voice_id = voice.unwrap_or("").to_string();
    for line in LINES {
        if ready(data_dir, &voice_id, rate, line).is_some() {
            continue;
        }
        if let Ok(wav) = render(data_dir, line, voice, rate).await {
            keep(data_dir, &key(&voice_id, rate, line), &wav);
        }
    }
}

async fn render(
    data_dir: &Path,
    text: &str,
    voice: Option<&str>,
    rate: f32,
) -> Result<Vec<u8>, String> {
    if let Some(natural) = voice
        .and_then(natural::voice_of)
        .filter(|_| !natural::resting())
    {
        return natural::sound(data_dir, text, natural, natural::speed(rate))
            .await
            .map(|s| s.to_vec())
            .map_err(|e| format!("{e:?}"));
    }
    sys_render(text, voice, rate)
}

#[cfg(target_os = "macos")]
fn sys_render(text: &str, voice: Option<&str>, rate: f32) -> Result<Vec<u8>, String> {
    super::mac::render(text, voice, rate)
}

#[cfg(not(target_os = "macos"))]
fn sys_render(_: &str, _: Option<&str>, _: f32) -> Result<Vec<u8>, String> {
    Err("Reading aloud needs a Mac.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_voice_or_pace_is_a_different_sound() {
        let a = key("samantha", 0.5, "On it.");
        assert_ne!(a, key("daniel", 0.5, "On it."));
        assert_ne!(a, key("samantha", 0.42, "On it."));
        assert_eq!(a, key("samantha", 0.5, "On it."));
    }

    #[test]
    fn the_fixed_lines_include_the_work_acks() {
        assert!(LINES.contains(&"On it."));
        assert!(LINES.contains(&"Sure, working on it."));
        assert!(LINES.contains(&"Give me a moment."));
        assert!(LINES.contains(&"I need a click from you for this one."));
    }
}
