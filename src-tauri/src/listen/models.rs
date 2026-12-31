//! The two models Pip needs to listen: one for the words, one for who said
//! them. They come from Hugging Face once, and stay out of the model picker.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;

use crate::llamamodels::{
    CANCELLED, Download, GgufRequest, HUB, Progress, STAGING, final_path, is_installed,
    partial_bytes,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Turns speech into words.
    Words,
    /// Tells the voices on a call apart.
    Voices,
}

pub const ALL: [Kind; 2] = [Kind::Words, Kind::Voices];

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Words => "Qwen3-ASR-0.6B",
            Kind::Voices => "Nemotron-3-Diarization",
        }
    }

    /// Its size before Hugging Face has said it.
    fn bytes(self) -> u64 {
        match self {
            Kind::Words => 1_019_142_080,
            Kind::Voices => 107_012_128,
        }
    }

    fn request(self) -> GgufRequest {
        let (repo, files): (_, &[&str]) = match self {
            Kind::Words => (
                "ggml-org/Qwen3-ASR-0.6B-GGUF",
                &[
                    "Qwen3-ASR-0.6B-Q8_0.gguf",
                    "mmproj-Qwen3-ASR-0.6B-Q8_0.gguf",
                ],
            ),
            Kind::Voices => (
                "nvidia/Nemotron-3-Diarization",
                &["Nemotron-3-Diarization.q8_0.gguf"],
            ),
        };
        GgufRequest {
            name: self.name().into(),
            repo: repo.into(),
            files: files.iter().map(|f| (*f).to_string()).collect(),
            for_model: None,
        }
    }

    /// The speech engine offers whatever is in its own folder, so the other
    /// model has another.
    fn folder(self, data_dir: &Path) -> PathBuf {
        crate::modelslocation::home_for(data_dir)
            .join("speech")
            .join(match self {
                Kind::Words => "models",
                Kind::Voices => "voices",
            })
    }

    pub fn path(self, data_dir: &Path) -> PathBuf {
        final_path(&self.folder(data_dir), &self.request())
    }

    pub fn is_here(self, data_dir: &Path) -> bool {
        is_installed(&self.folder(data_dir), &self.request())
    }

    /// What is on the disk of it: the model, and what a stopped download left.
    pub fn on_disk(self, data_dir: &Path) -> Vec<PathBuf> {
        let folder = self.folder(data_dir);
        [
            final_path(&folder, &self.request()),
            folder.join(STAGING).join(self.name()),
        ]
        .into_iter()
        .filter(|p| p.exists())
        .collect()
    }

    /// Downloads it, or picks up where an earlier try stopped.
    pub async fn get(
        self,
        data_dir: &Path,
        hub: &reqwest::Client,
        cancel: &AtomicBool,
        progress: impl FnMut(Progress),
    ) -> Result<(), String> {
        let folder = self.folder(data_dir);
        let _change = crate::modelslocation::begin_change(data_dir)?;
        crate::modelslocation::ensure_dir(data_dir, &folder)?;
        Download {
            http: hub,
            hub: HUB,
            models: &folder,
            cancel,
            free: crate::disk::available(&folder),
        }
        .run(&self.request(), progress)
        .await
        .map(drop)
    }
}

/// One of the two, as the window shows it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub kind: Kind,
    pub name: &'static str,
    pub done: u64,
    pub total: u64,
    pub ready: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Models {
    pub models: Vec<Model>,
    /// They are on their way now.
    pub running: bool,
    pub bytes_per_sec: u64,
    /// Why the last try stopped, when it wasn't on purpose.
    pub error: Option<String>,
    /// This build has the program that tells voices apart. One built from
    /// source without `npm run voices:build` doesn't.
    pub tells_apart: bool,
}

impl Models {
    /// Everything a call needs is here. Without the voices nobody could say
    /// who said what, so a call doesn't start on the words alone.
    pub fn ready(&self) -> bool {
        self.models.iter().all(|m| m.ready)
    }
}

/// The download under way, or how the last one ended.
#[derive(Default)]
struct Fetch {
    /// Set while it runs; true stops it.
    cancel: Option<Arc<AtomicBool>>,
    at: Option<(Kind, Progress)>,
    error: Option<String>,
}

static FETCH: Mutex<Fetch> = Mutex::new(Fetch {
    cancel: None,
    at: None,
    error: None,
});

/// What is here, what is coming and what is missing. A build without the
/// program for voices doesn't ask for its model.
pub fn state(data_dir: &Path) -> Models {
    let voices = super::voices::program().is_some();
    let wanted: Vec<Kind> = ALL
        .into_iter()
        .filter(|k| *k != Kind::Voices || voices)
        .collect();
    describe(data_dir, &wanted, &FETCH.lock().unwrap())
}

fn describe(data_dir: &Path, wanted: &[Kind], fetch: &Fetch) -> Models {
    let models = wanted
        .iter()
        .map(|&kind| {
            let ready = kind.is_here(data_dir);
            let known = fetch.at.as_ref().filter(|(k, _)| *k == kind);
            let total = known.map_or(kind.bytes(), |(_, p)| p.total);
            let done = match known {
                _ if ready => total,
                Some((_, p)) => p.done,
                None => partial_bytes(&kind.folder(data_dir), &kind.request()),
            };
            Model {
                kind,
                name: kind.name(),
                done: done.min(total),
                total,
                ready,
            }
        })
        .collect();
    Models {
        models,
        running: fetch.cancel.is_some(),
        bytes_per_sec: fetch.at.as_ref().map_or(0, |(_, p)| p.bytes_per_sec),
        error: fetch.error.clone(),
        tells_apart: wanted.contains(&Kind::Voices),
    }
}

/// Gets whatever is missing of `wanted`, one after the other, and tells how it
/// goes. Does nothing when that is already happening.
pub async fn get_missing(
    data_dir: &Path,
    hub: &reqwest::Client,
    wanted: &[Kind],
    tell: impl Fn(Models),
) {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut f = FETCH.lock().unwrap();
        if f.cancel.is_some() {
            return;
        }
        *f = Fetch {
            cancel: Some(cancel.clone()),
            ..Fetch::default()
        };
    }
    let missing: Vec<Kind> = state(data_dir)
        .models
        .iter()
        .filter(|m| !m.ready && wanted.contains(&m.kind))
        .map(|m| m.kind)
        .collect();
    tell(state(data_dir));
    let mut result = Ok(());
    for kind in missing {
        result = kind
            .get(data_dir, hub, &cancel, |p| {
                FETCH.lock().unwrap().at = Some((kind, p));
                tell(state(data_dir));
            })
            .await;
        if result.is_err() {
            break;
        }
    }
    *FETCH.lock().unwrap() = Fetch {
        error: result.err().filter(|e| e != CANCELLED),
        ..Fetch::default()
    };
    tell(state(data_dir));
}

/// Stops it. What came down is kept.
pub fn stop() {
    if let Some(cancel) = &FETCH.lock().unwrap().cancel {
        cancel.store(true, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_for_models_the_downloader_accepts() {
        for kind in ALL {
            crate::llamamodels::validate(&kind.request()).unwrap();
        }
    }

    #[test]
    fn says_what_is_here_what_is_coming_and_what_is_missing() {
        let dir = std::env::temp_dir().join(format!("models-{}", uuid::Uuid::new_v4()));
        let m = describe(&dir, &ALL, &Fetch::default());
        assert!(m.models.iter().all(|m| !m.ready && m.done == 0));
        assert!(!m.running && m.tells_apart);

        // Words are in place, and the voices stopped halfway in an earlier run.
        std::fs::create_dir_all(Kind::Words.path(&dir)).unwrap();
        let part = Kind::Voices
            .folder(&dir)
            .join(".downloads/Nemotron-3-Diarization");
        std::fs::create_dir_all(&part).unwrap();
        std::fs::write(part.join("x.part"), [0; 500]).unwrap();
        let m = describe(&dir, &ALL, &Fetch::default());
        assert!(!m.ready(), "the words alone don't say who spoke");
        // A build that has no use for the voices doesn't wait for them.
        let plain = describe(&dir, &[Kind::Words], &Fetch::default());
        assert!(plain.ready() && !plain.tells_apart);
        let m = m.models;
        assert!(m[0].ready && m[0].done == m[0].total);
        assert!(!m[1].ready);
        assert_eq!(m[1].done, 500);

        let fetch = Fetch {
            cancel: Some(Arc::default()),
            at: Some((
                Kind::Voices,
                Progress {
                    file: String::new(),
                    done: 700,
                    total: 1000,
                    bytes_per_sec: 9,
                },
            )),
            error: None,
        };
        let m = describe(&dir, &ALL, &fetch);
        assert!(m.running && m.bytes_per_sec == 9);
        assert_eq!((m.models[1].done, m.models[1].total), (700, 1000));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
