//! The speech model: the same bundled llama-server as chat, in a second
//! process with its own folder, so listening never unloads the chat model
//! and the speech model never shows up in the model picker.

use std::fs::{File, TryLockError};
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use super::models::Kind;
use super::{Update, sound};
use crate::llamaengine::{LlamaEngine, locate_binary};

/// Plenty for 15 seconds of speech and its words. The chat engine's window
/// would take 3 GB more.
const CONTEXT: u32 = 4096;

pub struct Ears {
    engine: LlamaEngine,
    http: reqwest::Client,
    /// The speech engine's folder, for one user at a time.
    _seat: Seat,
}

/// The lock on the speech engine's folder.
struct Seat(File);

impl Drop for Seat {
    fn drop(&mut self) {
        // Closing the file isn't enough: a process being started just then can
        // hold a copy of it, and the lock with it, for a moment longer.
        let _ = self.0.unlock();
    }
}

/// Only one call or dictation can use the speech engine, also when a terminal
/// and the app both want it: starting a second one would stop the first. The
/// system lets go of the lock when its holder ends, however it ends, so what
/// the lock's next holder finds running is always a leftover.
fn take_seat(folder: &Path) -> Result<Seat, String> {
    let bad = |e: std::io::Error| format!("could not use {}: {e}", folder.display());
    std::fs::create_dir_all(folder).map_err(bad)?;
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join("in-use.lock"))
        .map_err(bad)?;
    match file.try_lock() {
        Ok(()) => Ok(Seat(file)),
        Err(TryLockError::WouldBlock) => Err(BUSY.into()),
        Err(TryLockError::Error(e)) => Err(bad(e)),
    }
}

/// Said when a call or another dictation has the speech model.
pub const BUSY: &str = "Pip is already listening to something else. Stop that first.";

impl Ears {
    pub fn new(data_dir: &Path) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| e.to_string())?;
        let folder = data_dir.join("speech");
        let seat = take_seat(&folder)?;
        Ok(Self {
            engine: LlamaEngine::new(folder, locate_binary())
                .follow_location(data_dir.to_path_buf(), "speech/models", None)
                .with_context(CONTEXT),
            http,
            _seat: seat,
        })
    }

    /// Loads the model, so the first words of a call aren't the ones that wait.
    pub async fn ready(&self, tell: &(dyn Fn(Update) + Sync)) -> Result<(), String> {
        if let Some(p) = self.engine.problem() {
            return Err(p);
        }
        tell(Update::Note("Loading the speech model."));
        self.transcribe(&vec![0.0; sound::RATE as usize], None)
            .await?;
        Ok(())
    }

    /// The words in one piece of 16 kHz sound. Empty when there are none.
    /// `hint` has names and terms that may come up, to spell them right.
    pub async fn transcribe(&self, samples: &[f32], hint: Option<&str>) -> Result<String, String> {
        let url = self.engine.ensure_running().await?;
        transcribe(&self.http, &url, &self.engine.api_key(), samples, hint).await
    }

    /// Memory the model takes now, in bytes, when it can be read.
    pub fn memory(&self) -> Option<u64> {
        let group = self.engine.pid()?;
        let out = std::process::Command::new("ps")
            .args(["-axo", "pgid=,rss="])
            .output()
            .ok()?;
        let kib: u64 = String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| {
                let mut f = l.split_whitespace().map(str::parse::<u64>);
                Some((f.next()?.ok()?, f.next()?.ok()?))
            })
            .filter(|(g, _)| *g == u64::from(group))
            .map(|(_, rss)| rss)
            .sum();
        (kib > 0).then_some(kib * 1024)
    }

    pub fn stop_now(&self) {
        self.engine.stop_now();
    }

    pub async fn stop(&self) {
        self.engine.stop().await;
    }
}

async fn transcribe(
    http: &reqwest::Client,
    base: &str,
    key: &str,
    samples: &[f32],
    hint: Option<&str>,
) -> Result<String, String> {
    let file = reqwest::multipart::Part::bytes(sound::wav(samples))
        .file_name("piece.wav")
        .mime_str("audio/wav")
        .map_err(|e| e.to_string())?;
    let mut form = reqwest::multipart::Form::new()
        .text("model", Kind::Words.name())
        .text("response_format", "json")
        .part("file", file);
    if let Some(hint) = hint {
        form = form.text("prompt", hint.to_string());
    }
    let res = http
        .post(format!("{base}/audio/transcriptions"))
        .bearer_auth(key)
        .multipart(form)
        .send()
        .await
        .map_err(|e| format!("the speech model didn't answer: {e}"))?;
    let status = res.status();
    let body = res.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        let short: String = body.chars().take(300).collect();
        return Err(format!("the speech model answered {status}: {short}"));
    }
    let value: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let text = value["text"]
        .as_str()
        .ok_or("the speech model's answer has no text")?;
    Ok(clean(text))
}

/// Qwen3-ASR can name the language ahead of the words.
fn clean(text: &str) -> String {
    let words = text.rsplit("<asr_text>").next().unwrap_or(text);
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn keeps_only_the_words() {
        assert_eq!(
            clean("language English<asr_text> Hello\nthere. "),
            "Hello there."
        );
        assert_eq!(clean("Hello."), "Hello.");
        assert_eq!(clean("language None<asr_text>"), "");
    }

    #[test]
    fn one_at_a_time_and_free_again_afterwards() {
        let dir = std::env::temp_dir().join(format!("ears-{}", uuid::Uuid::new_v4()));
        let first = Ears::new(&dir).unwrap();
        assert_eq!(Ears::new(&dir).err().as_deref(), Some(BUSY));
        drop(first);
        assert!(Ears::new(&dir).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn free_again_even_if_a_starting_process_holds_a_copy() {
        let dir = std::env::temp_dir().join(format!("ears-{}", uuid::Uuid::new_v4()));
        let seat = take_seat(&dir).unwrap();
        let copy = seat.0.try_clone().unwrap();
        drop(seat);
        assert!(take_seat(&dir).is_ok());
        drop(copy);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    async fn fake(
        status: &'static str,
        body: &'static str,
    ) -> (String, tokio::task::JoinHandle<Vec<u8>>) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", l.local_addr().unwrap());
        let seen = tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let mut got = Vec::new();
            let mut buf = [0u8; 4096];
            // The form ends with the closing boundary.
            while !got.ends_with(b"--\r\n") {
                let n = s.read(&mut buf).await.unwrap();
                if n == 0 {
                    break;
                }
                got.extend_from_slice(&buf[..n]);
            }
            let reply = format!(
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            s.write_all(reply.as_bytes()).await.unwrap();
            got
        });
        (url, seen)
    }

    #[tokio::test]
    async fn sends_a_wav_file_and_reads_the_words() {
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let (url, seen) = fake("200 OK", r#"{"text":" Ship it on Friday. "}"#).await;
        let text = transcribe(&http, &url, "k", &[0.1; 1600], Some("npm, Tauri"))
            .await
            .unwrap();
        assert_eq!(text, "Ship it on Friday.");
        let got = String::from_utf8_lossy(&seen.await.unwrap()).into_owned();
        assert!(got.starts_with("POST /v1/audio/transcriptions "));
        assert!(got.to_lowercase().contains("authorization: bearer k"));
        assert!(got.contains(Kind::Words.name()) && got.contains("RIFF"));
        assert!(
            got.contains("name=\"prompt\"\r\n\r\nnpm, Tauri\r\n"),
            "{got}"
        );

        let (url, _seen) = fake("500 Oops", "no audio support").await;
        let err = transcribe(&http, &url, "k", &[0.1; 160], None)
            .await
            .unwrap_err();
        assert!(err.contains("no audio support"), "{err}");
    }
}
