//! The speech model: the same bundled llama-server as chat, in a second
//! process with its own folder, so listening never unloads the chat model
//! and the speech model never shows up in the model picker.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::Value;

use super::{Update, sound};
use crate::llamaengine::{LlamaEngine, locate_binary};
use crate::llamamodels::{Download, GgufRequest, HUB, is_installed};

const MODEL: &str = "Qwen3-ASR-0.6B";
/// Plenty for 15 seconds of speech and its words. The chat engine's window
/// would take 3 GB more.
const CONTEXT: u32 = 4096;

fn request() -> GgufRequest {
    GgufRequest {
        name: MODEL.into(),
        repo: "ggml-org/Qwen3-ASR-0.6B-GGUF".into(),
        files: vec![
            "Qwen3-ASR-0.6B-Q8_0.gguf".into(),
            "mmproj-Qwen3-ASR-0.6B-Q8_0.gguf".into(),
        ],
    }
}

pub struct Ears {
    engine: LlamaEngine,
    http: reqwest::Client,
}

impl Ears {
    pub fn new(data_dir: &Path) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            engine: LlamaEngine::new(data_dir.join("speech"), locate_binary())
                .with_context(CONTEXT),
            http,
        })
    }

    /// Gets the model if it isn't here, then loads it, so the first words of
    /// a call aren't the ones that wait.
    pub async fn ready(
        &self,
        hub: &reqwest::Client,
        tell: &(dyn Fn(Update) + Sync),
    ) -> Result<(), String> {
        if let Some(p) = self.engine.problem() {
            return Err(p);
        }
        let models = self.engine.models_dir();
        std::fs::create_dir_all(&models).map_err(|e| e.to_string())?;
        let request = request();
        if !is_installed(&models, &request) {
            tell(Update::Note("Getting the speech model, about 1 GB, once."));
            self.engine.cancel.store(false, Ordering::SeqCst);
            let mut said = 0;
            Download {
                http: hub,
                hub: HUB,
                models: &models,
                cancel: &self.engine.cancel,
                free: crate::imagemodels::free_bytes(&models),
            }
            .run(&request, |p| {
                let part = p.done * 100 / p.total.max(1);
                if part > said {
                    said = part;
                    tell(Update::Download(part));
                }
            })
            .await?;
        }
        tell(Update::Note("Loading the speech model."));
        self.transcribe(&vec![0.0; sound::RATE as usize]).await?;
        Ok(())
    }

    /// The words in one piece of 16 kHz sound. Empty when there are none.
    pub async fn transcribe(&self, samples: &[f32]) -> Result<String, String> {
        let url = self.engine.ensure_running().await?;
        transcribe(&self.http, &url, &self.engine.api_key(), samples).await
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

    pub fn has_model(&self) -> bool {
        is_installed(&self.engine.models_dir(), &request())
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
) -> Result<String, String> {
    let file = reqwest::multipart::Part::bytes(sound::wav(samples))
        .file_name("piece.wav")
        .mime_str("audio/wav")
        .map_err(|e| e.to_string())?;
    let form = reqwest::multipart::Form::new()
        .text("model", MODEL)
        .text("response_format", "json")
        .part("file", file);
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
    fn asks_for_a_model_the_downloader_accepts() {
        crate::llamamodels::validate(&request()).unwrap();
    }

    #[test]
    fn keeps_only_the_words() {
        assert_eq!(
            clean("language English<asr_text> Hello\nthere. "),
            "Hello there."
        );
        assert_eq!(clean("Hello."), "Hello.");
        assert_eq!(clean("language None<asr_text>"), "");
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
        let text = transcribe(&http, &url, "k", &[0.1; 1600]).await.unwrap();
        assert_eq!(text, "Ship it on Friday.");
        let got = String::from_utf8_lossy(&seen.await.unwrap()).into_owned();
        assert!(got.starts_with("POST /v1/audio/transcriptions "));
        assert!(got.to_lowercase().contains("authorization: bearer k"));
        assert!(got.contains(MODEL) && got.contains("RIFF"));

        let (url, _seen) = fake("500 Oops", "no audio support").await;
        let err = transcribe(&http, &url, "k", &[0.1; 160]).await.unwrap_err();
        assert!(err.contains("no audio support"), "{err}");
    }
}
