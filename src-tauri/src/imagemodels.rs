//! Models for the built-in image engine: the curated catalog, and a downloader
//! for their Hugging Face repos with resume, SHA-256 checks and a disk-space
//! check. Each model lives in `engine/models/<id>/` in the repo's own layout,
//! which mflux loads as a local folder. A folder counts as installed only once
//! every file is verified and `complete.json` is written.

use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const HUB: &str = "https://huggingface.co";
const CATALOG: &str = include_str!("../imagemodels/catalog.json");
const COMPLETE: &str = "complete.json";
const GB: u64 = 1_000_000_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogModel {
    pub id: String,
    pub name: String,
    pub quant: String,
    pub repo: String,
    /// Which mflux class loads it; server.py maps this.
    pub family: String,
    pub create: bool,
    pub edit: bool,
    pub download_gb: f64,
    pub min_ram_gb: u32,
    pub license: String,
    pub commercial: bool,
    #[serde(default)]
    pub license_url: Option<String>,
    /// Sampler steps when the call gives none.
    pub steps: u32,
    pub blurb: String,
}

impl CatalogModel {
    /// "FLUX.2 Klein 4B q4"
    pub fn label(&self) -> String {
        format!("{} {}", self.name, self.quant)
    }
}

#[derive(Deserialize)]
struct CatalogFile {
    models: Vec<CatalogModel>,
}

pub fn catalog() -> Vec<CatalogModel> {
    serde_json::from_str::<CatalogFile>(CATALOG)
        .map(|c| c.models)
        .unwrap_or_default()
}

pub fn find(id: &str) -> Option<CatalogModel> {
    catalog().into_iter().find(|m| m.id == id)
}

/// The model to suggest for a Mac with this much memory, using mflux's own
/// tiers: q3 under 16 GB, q4 up to 36 GB, q8 above.
pub fn recommended(ram_bytes: Option<u64>) -> &'static str {
    match ram_bytes.map(|b| b / GB) {
        Some(gb) if gb < 16 => "flux2-klein-4b-q3",
        Some(gb) if gb >= 36 => "flux2-klein-4b-q8",
        _ => "flux2-klein-4b-q4",
    }
}

/// The largest side to ask for on a Mac with this much memory.
pub fn side_cap(ram_bytes: Option<u64>) -> u32 {
    match ram_bytes.map(|b| b / GB) {
        Some(gb) if gb < 16 => 768,
        Some(gb) if gb >= 36 => 2048,
        _ => 1024,
    }
}

pub fn models_dir(engine_root: &Path) -> PathBuf {
    engine_root.join("models")
}

pub fn model_dir(engine_root: &Path, id: &str) -> PathBuf {
    models_dir(engine_root).join(id)
}

pub fn is_installed(engine_root: &Path, id: &str) -> bool {
    model_dir(engine_root, id).join(COMPLETE).is_file()
}

/// Bytes already on disk for a model that is not finished, for "Resume".
pub fn partial_bytes(engine_root: &Path, id: &str) -> u64 {
    if is_installed(engine_root, id) {
        return 0;
    }
    fn walk(dir: &Path) -> u64 {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return 0;
        };
        entries
            .flatten()
            .map(|e| match e.file_type() {
                Ok(t) if t.is_dir() => walk(&e.path()),
                Ok(_) => e.metadata().map(|m| m.len()).unwrap_or(0),
                Err(_) => 0,
            })
            .sum()
    }
    walk(&model_dir(engine_root, id))
}

pub fn delete(engine_root: &Path, id: &str) -> Result<(), String> {
    if find(id).is_none() {
        return Err(format!("`{id}` is not a catalog model"));
    }
    let dir = model_dir(engine_root, id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("could not remove {id}: {e}"))?;
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct HubFile {
    pub path: String,
    pub size: u64,
    pub sha256: Option<String>,
}

/// A repo's revision and files, from `GET /api/models/<repo>?blobs=true`.
pub fn parse_listing(value: &Value) -> Result<(String, Vec<HubFile>), String> {
    let revision = value["sha"]
        .as_str()
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric()))
        .ok_or("the Hub listing has no revision")?
        .to_string();
    let siblings = value["siblings"]
        .as_array()
        .ok_or("the Hub listing has no files")?;
    let mut files = Vec::new();
    for s in siblings {
        let Some(path) = s["rfilename"].as_str() else {
            continue;
        };
        if path == ".gitattributes" || path.ends_with(".md") {
            continue;
        }
        let p = Path::new(path);
        if p.is_absolute() || p.components().any(|c| !matches!(c, Component::Normal(_))) {
            return Err(format!("the Hub listed an unsafe file name: {path}"));
        }
        let size = s["size"].as_u64().ok_or(format!("no size for {path}"))?;
        files.push(HubFile {
            path: path.to_string(),
            size,
            sha256: s["lfs"]["sha256"].as_str().map(str::to_lowercase),
        });
    }
    if !files.iter().any(|f| f.path.ends_with(".safetensors")) {
        return Err("the repo has no model weights".into());
    }
    Ok((revision, files))
}

/// Free bytes on the volume holding `dir`, from `df -Pk`.
pub fn free_bytes(dir: &Path) -> Option<u64> {
    let mut probe = dir.to_path_buf();
    while !probe.exists() {
        probe = probe.parent()?.to_path_buf();
    }
    let out = std::process::Command::new("df")
        .arg("-Pk")
        .arg(&probe)
        .output()
        .ok()?;
    parse_df(&String::from_utf8_lossy(&out.stdout))
}

pub fn parse_df(text: &str) -> Option<u64> {
    let line = text.lines().nth(1)?;
    let kb: u64 = line.split_whitespace().nth(3)?.parse().ok()?;
    Some(kb * 1024)
}

/// Whether `free` is enough to fetch `remaining` more bytes, with headroom.
pub fn space_needed(remaining: u64) -> u64 {
    remaining + remaining / 10 + GB
}

/// Free disk a model's download needs, plus the engine when it isn't set up.
pub fn setup_need(engine_installed: bool, model: &CatalogModel, partial: u64) -> u64 {
    let model_bytes = (model.download_gb * GB as f64) as u64;
    let engine = if engine_installed {
        0
    } else {
        crate::imageengine::ENGINE_DISK
    };
    space_needed(model_bytes.saturating_sub(partial) + engine)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub file: String,
    pub done: u64,
    pub total: u64,
    pub bytes_per_sec: u64,
}

pub struct Download<'a> {
    pub http: &'a reqwest::Client,
    /// The Hub's address; tests point it at a fake.
    pub hub: &'a str,
    pub engine_root: &'a Path,
    pub cancel: &'a AtomicBool,
    /// Free space on the target volume; tests inject it.
    pub free: Option<u64>,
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

const CANCELLED: &str = "cancelled";

pub fn is_cancelled(err: &str) -> bool {
    err == CANCELLED
}

impl Download<'_> {
    /// Downloads a catalog model, resuming any partial files. Calls `progress`
    /// at most a few times a second.
    pub async fn run(
        &self,
        model: &CatalogModel,
        mut progress: impl FnMut(Progress),
    ) -> Result<(), String> {
        let dir = model_dir(self.engine_root, &model.id);
        if is_installed(self.engine_root, &model.id) {
            return Ok(());
        }
        let listing = self
            .http
            .get(format!("{}/api/models/{}?blobs=true", self.hub, model.repo))
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| format!("could not reach Hugging Face: {e}"))?;
        if !listing.status().is_success() {
            return Err(format!(
                "Hugging Face answered HTTP {} for {}",
                listing.status(),
                model.repo
            ));
        }
        let value: Value = listing
            .json()
            .await
            .map_err(|e| format!("Hugging Face's file list was not JSON: {e}"))?;
        let (revision, files) = parse_listing(&value)?;
        let total: u64 = files.iter().map(|f| f.size).sum();
        let mut done: u64 = files
            .iter()
            .map(|f| {
                let full = dir.join(&f.path);
                if std::fs::metadata(&full).ok().map(|m| m.len()) == Some(f.size) {
                    f.size
                } else {
                    std::fs::metadata(part_path(&full))
                        .map(|m| m.len().min(f.size))
                        .unwrap_or(0)
                }
            })
            .sum();
        let remaining = total.saturating_sub(done);
        if let Some(free) = self.free
            && free < space_needed(remaining)
        {
            return Err(format!(
                "needs {:.1} GB free to download {}; this Mac has {:.1} GB free",
                space_needed(remaining) as f64 / GB as f64,
                model.label(),
                free as f64 / GB as f64
            ));
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("could not create {dir:?}: {e}"))?;
        let started = Instant::now();
        let start_done = done;
        let mut last_report = Instant::now() - Duration::from_secs(1);
        for file in &files {
            let full = dir.join(&file.path);
            if std::fs::metadata(&full).ok().map(|m| m.len()) == Some(file.size) {
                continue;
            }
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let part = part_path(&full);
            let mut hasher = Sha256::new();
            let mut have = if part.exists() {
                hash_file(&part, &mut hasher).map_err(|e| e.to_string())?
            } else {
                0
            };
            if have > file.size {
                std::fs::remove_file(&part).map_err(|e| e.to_string())?;
                hasher = Sha256::new();
                done -= file.size;
                have = 0;
            }
            if have < file.size {
                let url = format!(
                    "{}/{}/resolve/{revision}/{}",
                    self.hub, model.repo, file.path
                );
                let mut call = self.http.get(&url);
                if have > 0 {
                    call = call.header("Range", format!("bytes={have}-"));
                }
                let res = call
                    .send()
                    .await
                    .map_err(|e| format!("download of {} failed: {e}", file.path))?;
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
                let mut stream = res.bytes_stream();
                while let Some(chunk) = stream.next().await {
                    if self.cancel.load(Ordering::Relaxed) {
                        return Err(CANCELLED.into());
                    }
                    let chunk =
                        chunk.map_err(|e| format!("download of {} broke off: {e}", file.path))?;
                    out.write_all(&chunk)
                        .map_err(|e| format!("could not write {}: {e}", file.path))?;
                    hasher.update(&chunk);
                    have += chunk.len() as u64;
                    done += chunk.len() as u64;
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
        let marker = serde_json::json!({
            "repo": model.repo,
            "revision": revision,
            "bytes": total,
            "at": chrono::Utc::now().to_rfc3339(),
        });
        std::fs::write(dir.join(COMPLETE), marker.to_string()).map_err(|e| e.to_string())?;
        progress(Progress {
            file: String::new(),
            done: total,
            total,
            bytes_per_sec: 0,
        });
        Ok(())
    }
}

fn part_path(full: &Path) -> PathBuf {
    let mut name = full.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    full.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("oh-models-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn catalog_is_sound() {
        let models = catalog();
        assert!(models.len() >= 4);
        let mut ids: Vec<_> = models.iter().map(|m| m.id.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), models.len(), "ids are unique");
        for m in &models {
            assert!(m.download_gb > 0.0 && m.steps > 0 && m.create, "{}", m.id);
            assert!(m.repo.starts_with("mflux-community/"), "{}", m.id);
            assert!(!m.license.is_empty());
            assert!(
                m.commercial || m.license_url.is_some(),
                "{} needs a license link",
                m.id
            );
            assert!(
                ["flux2-klein-4b", "flux2-klein-9b", "z-image-turbo"].contains(&m.family.as_str()),
                "server.py knows {}",
                m.family
            );
        }
        for ram in [8u64, 16, 24, 36, 64, 128] {
            let id = recommended(Some(ram * GB));
            let m = find(id).unwrap();
            assert!(m.commercial, "recommends Apache models only");
            assert!(u64::from(m.min_ram_gb) <= ram.max(8), "{id} on {ram} GB");
        }
        assert_eq!(recommended(None), "flux2-klein-4b-q4");
        assert!(side_cap(Some(8 * GB)) < side_cap(Some(64 * GB)));
        let q4 = find("flux2-klein-4b-q4").unwrap();
        let fresh = setup_need(false, &q4, 0);
        assert!(fresh > 7 * GB && fresh < 9 * GB, "{fresh}");
        assert!(
            setup_need(true, &q4, 4 * GB) < 2 * GB,
            "engine there, mostly downloaded"
        );
    }

    fn listing() -> Value {
        serde_json::from_str(include_str!("../fixtures/hf_image_model.json")).unwrap()
    }

    #[test]
    fn reads_the_hub_listing() {
        let (rev, files) = parse_listing(&listing()).unwrap();
        assert_eq!(rev, "794cd159538149ad9830848508c31f0ea7088e58");
        assert_eq!(files.len(), 11, "README and .gitattributes are skipped");
        let total: u64 = files.iter().map(|f| f.size).sum();
        assert!(total > 4_600_000_000 && total < 4_700_000_000);
        let t = files
            .iter()
            .find(|f| f.path == "transformer/0.safetensors")
            .unwrap();
        assert_eq!(
            t.sha256.as_deref(),
            Some("36796395e3946496f3e118f26fe22594b1d7d871342a59dd7824349d91c08266")
        );
        let bad =
            json!({ "sha": "abc", "siblings": [{ "rfilename": "../x.safetensors", "size": 1 }] });
        assert!(parse_listing(&bad).unwrap_err().contains("unsafe"));
        let no_rev = json!({ "siblings": [] });
        assert!(parse_listing(&no_rev).is_err());
    }

    #[test]
    fn reads_df() {
        let out = "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk3s5 971350180 600000000 300000000 67% /System/Volumes/Data\n";
        assert_eq!(parse_df(out), Some(300_000_000 * 1024));
        assert_eq!(parse_df("junk"), None);
        assert!(free_bytes(&std::env::temp_dir()).is_some_and(|b| b > 0));
    }

    /// A fake Hub: serves a listing and two files, honouring Range. Returns
    /// the address and the request lines it saw.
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
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let line = req.lines().next().unwrap_or_default().to_string();
                let range = req.lines().find_map(|l| {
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

    fn test_model() -> CatalogModel {
        let mut m = find("flux2-klein-4b-q4").unwrap();
        m.repo = "org/repo".into();
        m
    }

    #[tokio::test]
    async fn downloads_resumes_and_verifies() {
        let tmp = TempDir::new();
        let weights: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let (hub, seen) = fake_hub(
            vec![
                ("transformer/0.safetensors", weights.clone()),
                ("vae/config.json", b"{}".to_vec()),
            ],
            false,
        )
        .await;
        // Half of the weights are already there from an earlier attempt.
        let dir = model_dir(&tmp.0, "flux2-klein-4b-q4").join("transformer");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("0.safetensors.part"), &weights[..100_000]).unwrap();
        let http = reqwest::Client::new();
        let cancel = AtomicBool::new(false);
        let dl = Download {
            http: &http,
            hub: &hub,
            engine_root: &tmp.0,
            cancel: &cancel,
            free: Some(100 * GB),
        };
        let mut last = None;
        dl.run(&test_model(), |p| last = Some(p)).await.unwrap();
        assert!(is_installed(&tmp.0, "flux2-klein-4b-q4"));
        assert_eq!(std::fs::read(dir.join("0.safetensors")).unwrap(), weights);
        assert!(!dir.join("0.safetensors.part").exists());
        let last = last.unwrap();
        assert_eq!(last.done, last.total);
        let seen = seen.lock().unwrap().clone();
        assert!(seen[0].starts_with("GET /api/models/org/repo?blobs=true"));
        assert!(
            seen.iter()
                .any(|l| l.contains("/resolve/rev1/transformer/0.safetensors")
                    && l.contains("range=Some(100000)")),
            "resumed with a Range request: {seen:?}"
        );
        assert!(!seen.iter().any(|l| l.contains("README")));
        assert_eq!(partial_bytes(&tmp.0, "flux2-klein-4b-q4"), 0);
        delete(&tmp.0, "flux2-klein-4b-q4").unwrap();
        assert!(!is_installed(&tmp.0, "flux2-klein-4b-q4"));
    }

    #[tokio::test]
    async fn refuses_a_bad_checksum_short_disk_and_cancel() {
        let tmp = TempDir::new();
        let (hub, _) = fake_hub(vec![("t/0.safetensors", vec![7u8; 5000])], true).await;
        let http = reqwest::Client::new();
        let cancel = AtomicBool::new(false);
        let mut dl = Download {
            http: &http,
            hub: &hub,
            engine_root: &tmp.0,
            cancel: &cancel,
            free: Some(100 * GB),
        };
        let err = dl.run(&test_model(), |_| {}).await.unwrap_err();
        assert!(err.contains("checksum"), "{err}");
        assert!(!is_installed(&tmp.0, "flux2-klein-4b-q4"));
        assert_eq!(
            partial_bytes(&tmp.0, "flux2-klein-4b-q4"),
            0,
            "bad part deleted"
        );

        dl.free = Some(GB);
        let err = dl.run(&test_model(), |_| {}).await.unwrap_err();
        assert!(err.contains("needs 1.0 GB free"), "{err}");

        dl.free = Some(100 * GB);
        cancel.store(true, Ordering::Relaxed);
        let err = dl.run(&test_model(), |_| {}).await.unwrap_err();
        assert!(is_cancelled(&err));
    }
}
