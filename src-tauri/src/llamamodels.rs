//! Downloads GGUF models from Hugging Face into the built-in engine's folder.
//!
//! A download names a repo, the `.gguf` files to take from it, and the name
//! the engine will know the model by. Files are pinned to the revision the Hub
//! lists when the download starts, resumed with Range requests, and checked
//! against the SHA-256 the Hub records for each LFS file. They are staged in
//! `models/.downloads/<name>/` and moved into place only when all are good, so
//! the router never sees half a model:
//! - one file: `models/<name>.gguf`
//! - several (a split model, or a model with its `mmproj` vision file):
//!   `models/<name>/`, which the router reads as one model.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::disk;

pub const HUB: &str = "https://huggingface.co";
const GB: u64 = 1_000_000_000;
pub const CANCELLED: &str = "cancelled";
pub(crate) const STAGING: &str = ".downloads";

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GgufRequest {
    /// What the engine calls it, e.g. `Qwen3-8B-Q4_K_M`.
    pub name: String,
    /// `owner/repo` on the Hub.
    pub repo: String,
    /// Paths in the repo, all `.gguf`.
    pub files: Vec<String>,
    /// Set when this is a lookup table for a model the engine has (`tables.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub for_model: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub file: String,
    pub done: u64,
    pub total: u64,
    pub bytes_per_sec: u64,
}

fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Checks a request before anything touches the network or the disk.
pub fn validate(req: &GgufRequest) -> Result<(), String> {
    let name_ok = !req.name.is_empty()
        && req.name.len() <= 120
        && !req.name.starts_with('.')
        && req
            .name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !name_ok {
        return Err(format!("`{}` can't be a model name", req.name));
    }
    if !crate::huggingface::valid_repo_id(&req.repo) {
        return Err(format!("`{}` is not a Hugging Face repo", req.repo));
    }
    if req.files.is_empty() || req.files.len() > 64 {
        return Err("name the GGUF files to download".into());
    }
    let mut seen = std::collections::HashSet::new();
    for f in &req.files {
        // Publishers name tables `.gguf_file` so nothing takes them for models.
        let named = f.ends_with(".gguf") || (req.for_model.is_some() && f.ends_with(".gguf_file"));
        let safe = named
            && !f.starts_with('/')
            && f.split('/').all(|p| !p.is_empty() && p != "." && p != "..")
            && !f.contains('\\');
        if !safe {
            return Err(format!("`{f}` is not a GGUF file in the repo"));
        }
        if !seen.insert(base_name(f).to_string()) {
            return Err(format!("two files are named {}", base_name(f)));
        }
    }
    Ok(())
}

/// Where a finished model goes.
pub fn final_path(models: &Path, req: &GgufRequest) -> PathBuf {
    if req.files.len() == 1 {
        models.join(format!("{}.gguf", req.name))
    } else {
        models.join(&req.name)
    }
}

pub fn is_installed(models: &Path, req: &GgufRequest) -> bool {
    final_path(models, req).exists()
}

#[derive(Debug, Clone, PartialEq)]
struct HubFile {
    path: String,
    size: u64,
    sha256: Option<String>,
}

/// The revision, and the wanted files' sizes and hashes, from
/// `GET /api/models/<repo>?blobs=true`.
fn parse_listing(value: &Value, wanted: &[String]) -> Result<(String, Vec<HubFile>), String> {
    let revision = value["sha"]
        .as_str()
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric()))
        .ok_or("the Hub listing has no revision")?
        .to_string();
    let siblings = value["siblings"]
        .as_array()
        .ok_or("the Hub listing has no files")?;
    let mut out = Vec::new();
    for want in wanted {
        let s = siblings
            .iter()
            .find(|s| s["rfilename"].as_str() == Some(want.as_str()))
            .ok_or_else(|| format!("{want} isn't in the repo any more"))?;
        let size = s["size"]
            .as_u64()
            .or_else(|| s["lfs"]["size"].as_u64())
            .ok_or_else(|| format!("the Hub gave no size for {want}"))?;
        out.push(HubFile {
            path: want.clone(),
            size,
            sha256: s["lfs"]["sha256"].as_str().map(str::to_lowercase),
        });
    }
    Ok((revision, out))
}

fn hash_file(path: &Path, hasher: &mut Sha256) -> std::io::Result<u64> {
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 1 << 20];
    let mut n = 0u64;
    loop {
        let read = f.read(&mut buf)?;
        if read == 0 {
            return Ok(n);
        }
        hasher.update(&buf[..read]);
        n += read as u64;
    }
}

/// Bytes already fetched for a request, from an earlier attempt.
pub fn partial_bytes(models: &Path, req: &GgufRequest) -> u64 {
    let dir = models.join(STAGING).join(&req.name);
    std::fs::read_dir(dir)
        .map(|it| {
            it.flatten()
                .filter_map(|e| e.metadata().ok())
                .map(|m| m.len())
                .sum()
        })
        .unwrap_or(0)
}

pub struct Download<'a> {
    pub http: &'a reqwest::Client,
    /// The Hub's address; tests point it at a fake.
    pub hub: &'a str,
    /// The engine's models folder.
    pub models: &'a Path,
    pub cancel: &'a AtomicBool,
    /// Free space on the target volume (`disk::available`); tests inject it.
    pub free: Option<u64>,
}

impl Download<'_> {
    /// Downloads, resumes and verifies; returns the engine's name for the model.
    pub async fn run(
        &self,
        req: &GgufRequest,
        mut progress: impl FnMut(Progress),
    ) -> Result<String, String> {
        validate(req)?;
        if is_installed(self.models, req) {
            return Ok(req.name.clone());
        }
        let listing = self
            .http
            .get(format!("{}/api/models/{}?blobs=true", self.hub, req.repo))
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| format!("Could not reach Hugging Face: {e}"))?;
        if !listing.status().is_success() {
            return Err(format!(
                "Hugging Face answered HTTP {} for {}",
                listing.status(),
                req.repo
            ));
        }
        let value: Value = listing
            .json()
            .await
            .map_err(|e| format!("Hugging Face's file list was not JSON: {e}"))?;
        let (revision, files) = parse_listing(&value, &req.files)?;

        let stage = self.models.join(STAGING).join(&req.name);
        std::fs::create_dir_all(&stage).map_err(|e| format!("could not create {stage:?}: {e}"))?;
        let total: u64 = files.iter().map(|f| f.size).sum();
        let part_of = |f: &HubFile| stage.join(format!("{}.part", base_name(&f.path)));
        let done_of = |f: &HubFile| stage.join(base_name(&f.path));
        let mut done: u64 = files
            .iter()
            .map(|f| {
                if std::fs::metadata(done_of(f)).map(|m| m.len()).ok() == Some(f.size) {
                    f.size
                } else {
                    std::fs::metadata(part_of(f))
                        .map(|m| m.len().min(f.size))
                        .unwrap_or(0)
                }
            })
            .sum();
        let remaining = total.saturating_sub(done);
        let need = remaining + remaining / 20 + GB;
        if let Some(free) = self.free
            && free < need
        {
            return Err(format!(
                "Needs {:.1} GB free to download {}; this Mac has {:.1} GB free.",
                need as f64 / GB as f64,
                req.name,
                free as f64 / GB as f64
            ));
        }

        let started = Instant::now();
        let start_done = done;
        let mut last_report = Instant::now() - Duration::from_secs(1);
        for file in &files {
            let full = done_of(file);
            if std::fs::metadata(&full).map(|m| m.len()).ok() == Some(file.size) {
                continue;
            }
            let part = part_of(file);
            let mut hasher = Sha256::new();
            let mut have = if part.exists() {
                hash_file(&part, &mut hasher).map_err(|e| e.to_string())?
            } else {
                0
            };
            if have > file.size {
                std::fs::remove_file(&part).map_err(|e| e.to_string())?;
                done -= file.size;
                hasher = Sha256::new();
                have = 0;
            }
            if have < file.size {
                let url = format!("{}/{}/resolve/{revision}/{}", self.hub, req.repo, file.path);
                let mut call = self.http.get(&url);
                if have > 0 {
                    call = call.header("Range", format!("bytes={have}-"));
                }
                let res = call
                    .send()
                    .await
                    .map_err(|e| format!("Download of {} failed: {e}", file.path))?;
                let status = res.status().as_u16();
                if have > 0 && status == 200 {
                    // The server ignored the range: start this file again.
                    done -= have;
                    have = 0;
                    hasher = Sha256::new();
                } else if !(status == 200 || status == 206) {
                    return Err(format!(
                        "Hugging Face answered HTTP {status} for {}",
                        file.path
                    ));
                }
                let mut out = std::fs::OpenOptions::new()
                    .create(true)
                    .write(true)
                    .append(have > 0)
                    .truncate(have == 0)
                    .open(&part)
                    .map_err(|e| e.to_string())?;
                disk::make_room(&part, self.cancel).await?;
                let mut since_look = 0;
                let mut stream = res.bytes_stream();
                while let Some(chunk) = stream.next().await {
                    if self.cancel.load(Ordering::Relaxed) {
                        return Err(CANCELLED.into());
                    }
                    let chunk =
                        chunk.map_err(|e| format!("Download of {} broke off: {e}", file.path))?;
                    out.write_all(&chunk)
                        .map_err(|e| disk::write_error(&file.path, &e))?;
                    hasher.update(&chunk);
                    have += chunk.len() as u64;
                    done += chunk.len() as u64;
                    since_look += chunk.len() as u64;
                    if since_look >= disk::CHECK_EVERY {
                        since_look = 0;
                        disk::make_room(&part, self.cancel).await?;
                    }
                    if last_report.elapsed() >= Duration::from_millis(250) {
                        last_report = Instant::now();
                        let secs = started.elapsed().as_secs_f64().max(0.001);
                        progress(Progress {
                            file: file.path.clone(),
                            done,
                            total,
                            bytes_per_sec: ((done - start_done) as f64 / secs) as u64,
                        });
                    }
                }
                out.flush().map_err(|e| e.to_string())?;
            }
            if have != file.size {
                return Err(format!(
                    "{} is {have} bytes, but the Hub says {}. Try again.",
                    file.path, file.size
                ));
            }
            if let Some(want) = &file.sha256 {
                let got = format!("{:x}", hasher.finalize());
                if &got != want {
                    let _ = std::fs::remove_file(&part);
                    return Err(format!(
                        "{} did not match its checksum, so it was deleted. Try again.",
                        file.path
                    ));
                }
            }
            std::fs::rename(&part, &full).map_err(|e| e.to_string())?;
        }

        // All files are good: move them where the router looks.
        let dest = final_path(self.models, req);
        if files.len() == 1 {
            std::fs::rename(done_of(&files[0]), &dest).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_dir_all(&stage);
        } else {
            std::fs::rename(&stage, &dest).map_err(|e| e.to_string())?;
        }
        progress(Progress {
            file: String::new(),
            done: total,
            total,
            bytes_per_sec: 0,
        });
        Ok(req.name.clone())
    }
}

/// Throws away what an unfinished download left.
pub fn discard_partial(models: &Path, name: &str) {
    if name.is_empty() || name.starts_with('.') || name.contains('/') {
        return;
    }
    let _ = std::fs::remove_dir_all(models.join(STAGING).join(name));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("oh-gguf-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn req(name: &str, files: &[&str]) -> GgufRequest {
        GgufRequest {
            name: name.into(),
            repo: "org/repo-GGUF".into(),
            files: files.iter().map(|f| f.to_string()).collect(),
            for_model: None,
        }
    }

    #[test]
    fn refuses_unsafe_requests() {
        assert!(validate(&req("Qwen3-8B-Q4_K_M", &["Qwen3-8B-Q4_K_M.gguf"])).is_ok());
        assert!(validate(&req("../x", &["a.gguf"])).is_err());
        assert!(validate(&req(".hidden", &["a.gguf"])).is_err());
        assert!(validate(&req("x", &["../a.gguf"])).is_err());
        assert!(validate(&req("x", &["/a.gguf"])).is_err());
        assert!(validate(&req("x", &["a.safetensors"])).is_err());
        assert!(validate(&req("x", &[])).is_err());
        assert!(validate(&req("x", &["q/a.gguf", "r/a.gguf"])).is_err());
        let mut bad = req("x", &["a.gguf"]);
        bad.repo = "not a repo".into();
        assert!(validate(&bad).is_err());
    }

    #[test]
    fn single_files_and_folders() {
        let m = Path::new("/m");
        assert_eq!(
            final_path(m, &req("a", &["a-Q4.gguf"])),
            Path::new("/m/a.gguf")
        );
        assert_eq!(
            final_path(m, &req("g", &["g.gguf", "mmproj-f16.gguf"])),
            Path::new("/m/g")
        );
    }

    /// A Hub stand-in serving the listing and files; it records request lines.
    async fn fake_hub(
        files: Vec<(&'static str, Vec<u8>)>,
        tamper: bool,
    ) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = format!("http://{}", listener.local_addr().unwrap());
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = seen.clone();
        let siblings: Vec<Value> = files
            .iter()
            .map(|(name, body)| {
                let sha = format!("{:x}", Sha256::digest(body));
                json!({ "rfilename": name, "size": body.len(), "lfs": { "sha256": sha, "size": body.len() } })
            })
            .chain([json!({ "rfilename": "README.md", "size": 3 })])
            .collect();
        let listing = json!({ "sha": "rev1", "siblings": siblings }).to_string();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    return;
                };
                let mut buf = vec![0u8; 8192];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                let line = request.lines().next().unwrap_or_default().to_string();
                let range = request.lines().find_map(|l| {
                    l.to_ascii_lowercase()
                        .strip_prefix("range: bytes=")
                        .map(|r| r.trim_end_matches('-').parse::<usize>().unwrap())
                });
                log.lock().unwrap().push(format!("{line} range={range:?}"));
                let path = line.split(' ').nth(1).unwrap_or_default().to_string();
                let (status, body) = if path.starts_with("/api/models/") {
                    ("200 OK", listing.clone().into_bytes())
                } else if let Some((_, b)) = files
                    .iter()
                    .find(|(name, _)| path.ends_with(&format!("/resolve/rev1/{name}")))
                {
                    let mut b = b.clone();
                    if tamper {
                        b[0] ^= 1;
                    }
                    match range {
                        Some(from) => ("206 Partial Content", b[from..].to_vec()),
                        None => ("200 OK", b),
                    }
                } else {
                    ("404 Not Found", Vec::new())
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(head.as_bytes()).await;
                let _ = sock.write_all(&body).await;
            }
        });
        (addr, seen)
    }

    /// Downloads a real model from Hugging Face into the folder given, stopping
    /// part way and resuming. Skipped unless OUTREIN_REAL_HUB=<folder> is set;
    /// the folder is kept, so OUTREIN_TEST_GGUF can point at the result.
    /// OUTREIN_REAL_HUB_REPO and OUTREIN_REAL_HUB_FILE pick another model.
    #[tokio::test]
    async fn downloads_a_real_model_from_the_hub() {
        let Some(dir) = std::env::var_os("OUTREIN_REAL_HUB") else {
            return;
        };
        let models = PathBuf::from(dir);
        std::fs::create_dir_all(&models).unwrap();
        let repo = std::env::var("OUTREIN_REAL_HUB_REPO")
            .unwrap_or_else(|_| "ggml-org/gemma-3-1b-it-GGUF".into());
        let file = std::env::var("OUTREIN_REAL_HUB_FILE")
            .unwrap_or_else(|_| "gemma-3-1b-it-Q4_K_M.gguf".into());
        let name = file.trim_end_matches(".gguf").to_string();
        let r = GgufRequest {
            name: name.clone(),
            repo,
            files: vec![file],
            for_model: None,
        };
        let _ = std::fs::remove_file(final_path(&models, &r));
        discard_partial(&models, &name);

        let http = reqwest::Client::builder()
            .user_agent("outrein-test")
            .build()
            .unwrap();
        let cancel = AtomicBool::new(false);
        let dl = Download {
            http: &http,
            hub: HUB,
            models: &models,
            cancel: &cancel,
            free: None,
        };
        // Stop once 32 MB are down, as if the person pressed Stop.
        let err = dl
            .run(&r, |p| {
                if p.done >= 32 << 20 {
                    cancel.store(true, Ordering::Relaxed);
                }
            })
            .await
            .unwrap_err();
        assert_eq!(err, CANCELLED);
        let partial = partial_bytes(&models, &r);
        assert!(partial >= 32 << 20, "kept {partial} bytes");

        cancel.store(false, Ordering::Relaxed);
        let started = Instant::now();
        let mut first = None;
        let got = dl
            .run(&r, |p| {
                first.get_or_insert(p.done);
            })
            .await
            .unwrap();
        assert_eq!(got, name);
        assert!(
            first.unwrap() >= partial,
            "resumed from {partial}, not from the start"
        );
        let placed = final_path(&models, &r);
        let size = std::fs::metadata(&placed).unwrap().len();
        eprintln!(
            "downloaded {placed:?}: {:.2} GB, finished in {:.0} s after resuming",
            size as f64 / GB as f64,
            started.elapsed().as_secs_f64()
        );
        assert!(
            crate::llamaengine::scan_models(&models)
                .iter()
                .any(|m| m.name == name)
        );
    }

    #[tokio::test]
    async fn downloads_resumes_verifies_and_places() {
        let tmp = TempDir::new();
        let weights: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let (hub, seen) = fake_hub(vec![("Q4_K_M/m-Q4_K_M.gguf", weights.clone())], false).await;
        let r = req("m-Q4_K_M", &["Q4_K_M/m-Q4_K_M.gguf"]);
        // Half of it came down in an earlier attempt.
        let stage = tmp.0.join(STAGING).join("m-Q4_K_M");
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::write(stage.join("m-Q4_K_M.gguf.part"), &weights[..100_000]).unwrap();
        assert_eq!(partial_bytes(&tmp.0, &r), 100_000);
        assert!(
            crate::llamaengine::scan_models(&tmp.0).is_empty(),
            "staging is hidden"
        );

        let http = reqwest::Client::new();
        let cancel = AtomicBool::new(false);
        let dl = Download {
            http: &http,
            hub: &hub,
            models: &tmp.0,
            cancel: &cancel,
            free: Some(100 * GB),
        };
        let mut last = None;
        assert_eq!(dl.run(&r, |p| last = Some(p)).await.unwrap(), "m-Q4_K_M");
        assert_eq!(std::fs::read(tmp.0.join("m-Q4_K_M.gguf")).unwrap(), weights);
        assert!(!stage.exists());
        let last = last.unwrap();
        assert_eq!(last.done, last.total);
        let seen = seen.lock().unwrap().clone();
        assert!(seen[0].starts_with("GET /api/models/org/repo-GGUF?blobs=true"));
        assert!(
            seen.iter()
                .any(|l| l.contains("/resolve/rev1/Q4_K_M/m-Q4_K_M.gguf")
                    && l.contains("range=Some(100000)")),
            "resumed with a Range request: {seen:?}"
        );
        let names: Vec<_> = crate::llamaengine::scan_models(&tmp.0)
            .into_iter()
            .map(|m| m.name)
            .collect();
        assert_eq!(names, vec!["m-Q4_K_M"]);
        // Asking again is a no-op.
        assert_eq!(dl.run(&r, |_| {}).await.unwrap(), "m-Q4_K_M");
    }

    #[tokio::test]
    async fn a_vision_model_lands_in_its_own_folder() {
        let tmp = TempDir::new();
        let (hub, _) = fake_hub(
            vec![
                ("g-Q4_K_M.gguf", vec![1u8; 3000]),
                ("mmproj-model-f16.gguf", vec![2u8; 1000]),
            ],
            false,
        )
        .await;
        let http = reqwest::Client::new();
        let cancel = AtomicBool::new(false);
        let dl = Download {
            http: &http,
            hub: &hub,
            models: &tmp.0,
            cancel: &cancel,
            free: None,
        };
        dl.run(
            &req("g", &["g-Q4_K_M.gguf", "mmproj-model-f16.gguf"]),
            |_| {},
        )
        .await
        .unwrap();
        assert!(tmp.0.join("g/g-Q4_K_M.gguf").exists());
        assert!(tmp.0.join("g/mmproj-model-f16.gguf").exists());
        let models = crate::llamaengine::scan_models(&tmp.0);
        assert_eq!(models.len(), 1);
        assert_eq!((models[0].name.as_str(), models[0].size), ("g", 4000));
    }

    #[tokio::test]
    async fn refuses_a_bad_checksum_short_disk_missing_file_and_cancel() {
        let tmp = TempDir::new();
        let (hub, _) = fake_hub(vec![("a.gguf", vec![7u8; 5000])], true).await;
        let http = reqwest::Client::new();
        let cancel = AtomicBool::new(false);
        let mut dl = Download {
            http: &http,
            hub: &hub,
            models: &tmp.0,
            cancel: &cancel,
            free: Some(100 * GB),
        };
        let r = req("a", &["a.gguf"]);
        let err = dl.run(&r, |_| {}).await.unwrap_err();
        assert!(err.contains("checksum"), "{err}");
        assert!(!is_installed(&tmp.0, &r));
        assert_eq!(partial_bytes(&tmp.0, &r), 0, "bad part deleted");

        let err = dl.run(&req("b", &["b.gguf"]), |_| {}).await.unwrap_err();
        assert!(err.contains("isn't in the repo"), "{err}");

        dl.free = Some(GB / 2);
        let err = dl.run(&r, |_| {}).await.unwrap_err();
        assert!(err.contains("free"), "{err}");

        dl.free = Some(100 * GB);
        cancel.store(true, Ordering::Relaxed);
        let err = dl.run(&r, |_| {}).await.unwrap_err();
        assert_eq!(err, CANCELLED);
        discard_partial(&tmp.0, "a");
        assert_eq!(partial_bytes(&tmp.0, &r), 0);
    }
}
