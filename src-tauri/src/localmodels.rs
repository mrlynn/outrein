//! Finds models already on this Mac: what Ollama, LM Studio, oMLX, Jan,
//! GPT4All, llama.cpp and Hugging Face tools have downloaded, plus folders the
//! person adds. The first run offers these before it offers a download, and the
//! model hub lists them.
//!
//! Scanning only reads: folder listings, Ollama's manifests, and the headers of
//! GGUF files. `adopt` links a found GGUF into the built-in engine's folder, so
//! the model isn't stored twice and the app that downloaded it keeps its copy.
//!
//! Desktop, Documents and Downloads are left alone, because looking there makes
//! macOS ask for permission; the person can add any of them as a folder.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::AppResult;
use crate::gguf::{self, Header};

const FOLDERS_KEY: &str = "model_folders";
/// How deep to look inside a models folder: `<owner>/<repo>/<variant>/file`.
const MAX_DEPTH: usize = 5;
/// Stop after this many folder entries, in case someone adds a huge folder.
const MAX_ENTRIES: usize = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// The built-in engine's own folder.
    Engine,
    Ollama,
    LmStudio,
    Omlx,
    HuggingFace,
    LlamaCpp,
    Jan,
    Gpt4All,
    /// A folder the person added.
    Folder,
}

impl Source {
    fn key(self) -> &'static str {
        match self {
            Self::Engine => "engine",
            Self::Ollama => "ollama",
            Self::LmStudio => "lmstudio",
            Self::Omlx => "omlx",
            Self::HuggingFace => "huggingface",
            Self::LlamaCpp => "llamacpp",
            Self::Jan => "jan",
            Self::Gpt4All => "gpt4all",
            Self::Folder => "folder",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Gguf,
    Mlx,
    Safetensors,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Chat,
    Embedding,
    /// Speech, projectors and anything else you can't chat with.
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalModel {
    /// Stable between scans, and unique within one.
    pub id: String,
    pub name: String,
    pub source: Source,
    pub format: Format,
    pub kind: Kind,
    /// The main file, or the folder of a model stored as safetensors.
    pub path: String,
    /// Every file the model needs, the main one first.
    pub files: Vec<String>,
    pub size_bytes: u64,
    pub quant: Option<String>,
    pub arch: Option<String>,
    /// `owner/name` on Hugging Face, when the folder says so.
    pub repo: Option<String>,
    /// The built-in engine already has it.
    pub in_engine: bool,
    /// What the engine calls it, when it has it.
    pub engine_name: Option<String>,
    /// Why the built-in engine can't run it; None means `adopt` will work.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedFolder {
    pub path: String,
    pub source: Source,
    /// The folder exists.
    pub found: bool,
    /// Models in it.
    pub count: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalScan {
    pub models: Vec<LocalModel>,
    pub folders: Vec<ScannedFolder>,
}

/// Where to look.
#[derive(Debug, Clone, Default)]
pub struct Places {
    pub home: PathBuf,
    /// The built-in engine's models folder.
    pub engine: Option<PathBuf>,
    /// Folders the person added.
    pub extra: Vec<PathBuf>,
    /// `OLLAMA_MODELS`, `HF_HUB_CACHE`, `HF_HOME` and `LLAMA_CACHE`, when set.
    pub env: HashMap<String, String>,
}

impl Places {
    pub fn on_this_mac(engine: Option<PathBuf>, extra: Vec<PathBuf>) -> Self {
        let env = ["OLLAMA_MODELS", "HF_HUB_CACHE", "HF_HOME", "LLAMA_CACHE"]
            .into_iter()
            .filter_map(|k| Some((k.to_string(), std::env::var(k).ok()?)))
            .filter(|(_, v)| !v.trim().is_empty())
            .collect();
        Self {
            home: crate::folders::home(),
            engine,
            extra,
            env,
        }
    }

    fn list(&self) -> Vec<(Source, PathBuf)> {
        let home = &self.home;
        let env = |k: &str| self.env.get(k).map(|v| crate::folders::expand(v, home));
        let mut out = Vec::new();
        if let Some(engine) = &self.engine {
            out.push((Source::Engine, engine.clone()));
        }
        out.push((
            Source::Ollama,
            env("OLLAMA_MODELS").unwrap_or_else(|| home.join(".ollama/models")),
        ));
        out.push((Source::LmStudio, lm_studio_models(home)));
        out.push((Source::Omlx, home.join(".omlx/models")));
        out.push((
            Source::HuggingFace,
            env("HF_HUB_CACHE")
                .or_else(|| env("HF_HOME").map(|h| h.join("hub")))
                .unwrap_or_else(|| home.join(".cache/huggingface/hub")),
        ));
        out.push((
            Source::LlamaCpp,
            env("LLAMA_CACHE").unwrap_or_else(|| home.join("Library/Caches/llama.cpp")),
        ));
        out.push((
            Source::Jan,
            home.join("Library/Application Support/Jan/data/llamacpp/models"),
        ));
        out.push((
            Source::Gpt4All,
            home.join("Library/Application Support/nomic.ai/GPT4All"),
        ));
        out.extend(self.extra.iter().map(|p| (Source::Folder, p.clone())));
        let mut seen = HashSet::new();
        out.retain(|(_, p)| seen.insert(p.clone()));
        out
    }
}

/// LM Studio keeps its home in a pointer file, and lets people move the
/// downloads folder in its settings.
fn lm_studio_models(home: &Path) -> PathBuf {
    let root = std::fs::read_to_string(home.join(".lmstudio-home-pointer"))
        .ok()
        .map(|p| PathBuf::from(p.trim()))
        .filter(|p| p.is_absolute() && p.is_dir())
        .unwrap_or_else(|| {
            let old = home.join(".cache/lm-studio");
            let new = home.join(".lmstudio");
            if !new.is_dir() && old.is_dir() {
                old
            } else {
                new
            }
        });
    std::fs::read_to_string(root.join("settings.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v["downloadsFolder"].as_str().map(PathBuf::from))
        .filter(|p| p.is_absolute() && p.is_dir())
        .unwrap_or_else(|| root.join("models"))
}

/// A model as its folder describes it, before its files are looked into.
struct Found {
    source: Source,
    /// What the id is made of, after the source.
    key: String,
    name: String,
    repo: Option<String>,
    format: Format,
    /// The folder, for safetensors.
    dir: Option<PathBuf>,
    files: Vec<PathBuf>,
    problem: Option<String>,
}

fn is_projector(file: &str) -> bool {
    file.contains("mmproj")
}

/// Files that speed up another model and can't run alone.
fn is_draft(file: &str) -> bool {
    ["mtp-", "dspark-", "dflash-"]
        .iter()
        .any(|p| file.starts_with(p))
        || file.contains("-draft")
}

/// `name-00002-of-00005.gguf` is (`name`, 2, 5).
fn shard(file: &str) -> Option<(&str, u32, u32)> {
    let stem = file.strip_suffix(".gguf")?;
    let (rest, of) = stem.rsplit_once("-of-")?;
    let (base, n) = rest.rsplit_once('-')?;
    (n.len() == 5 && of.len() == 5).then_some(())?;
    Some((base, n.parse().ok()?, of.parse().ok()?))
}

/// Walks a folder of model files. `repo_of` names the Hugging Face repo a
/// folder came from, given its path below `root`.
struct Walk<'a> {
    source: Source,
    root: &'a Path,
    repo_of: &'a dyn Fn(&Path) -> Option<String>,
    left: usize,
    visited: HashSet<PathBuf>,
    out: Vec<Found>,
}

impl Walk<'_> {
    fn dir(&mut self, dir: &Path, depth: usize) {
        // A linked folder can point back up; go into each real one once.
        if !std::fs::canonicalize(dir).is_ok_and(|p| self.visited.insert(p)) {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let (mut ggufs, mut weights, mut dirs, mut config) = (vec![], vec![], vec![], false);
        for entry in entries.flatten() {
            if self.left == 0 {
                return;
            }
            self.left -= 1;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            // Follows links: Hugging Face's cache is made of them.
            let path = entry.path();
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            if meta.is_dir() {
                dirs.push(path);
            } else if name.ends_with(".gguf") {
                ggufs.push(name);
            } else if name.ends_with(".safetensors") {
                weights.push(name);
            } else if name == "config.json" {
                config = true;
            }
        }
        ggufs.sort();
        weights.sort();
        dirs.sort();
        self.ggufs(dir, &ggufs);
        if ggufs.is_empty() && config && !weights.is_empty() {
            self.weights(dir, &weights);
            return;
        }
        if depth < MAX_DEPTH {
            for d in dirs {
                self.dir(&d, depth + 1);
            }
        }
    }

    fn rel<'p>(&self, path: &'p Path) -> &'p Path {
        path.strip_prefix(self.root).unwrap_or(path)
    }

    fn ggufs(&mut self, dir: &Path, names: &[String]) {
        let repo = (self.repo_of)(self.rel(dir));
        // F16 projectors first: the most exact one every build of the engine reads.
        let projector = names
            .iter()
            .filter(|n| is_projector(n))
            .min_by_key(|n| !n.to_lowercase().contains("f16"));
        let mut mains: Vec<(String, Vec<&String>, Option<String>)> = Vec::new();
        for n in names.iter().filter(|n| !is_projector(n) && !is_draft(n)) {
            match shard(n) {
                None => mains.push((n.trim_end_matches(".gguf").into(), vec![n], None)),
                Some((base, 1, of)) => {
                    let parts: Vec<_> = names
                        .iter()
                        .filter(|m| shard(m).is_some_and(|(b, _, o)| b == base && o == of))
                        .collect();
                    let problem = (parts.len() != of as usize)
                        .then(|| format!("Only {} of its {of} files are here.", parts.len()));
                    mains.push((base.into(), parts, problem));
                }
                Some(_) => {}
            }
        }
        for (stem, parts, problem) in mains {
            let main = dir.join(parts[0]);
            // Jan calls every file model.gguf; its folder has the name.
            let name = if stem == "model" {
                dir.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or(stem)
            } else {
                stem
            };
            self.out.push(Found {
                source: self.source,
                key: main.to_string_lossy().into_owned(),
                name,
                repo: repo.clone(),
                format: Format::Gguf,
                dir: None,
                files: parts
                    .into_iter()
                    .chain(projector)
                    .map(|n| dir.join(n))
                    .collect(),
                problem,
            });
        }
    }

    fn weights(&mut self, dir: &Path, names: &[String]) {
        let repo = (self.repo_of)(self.rel(dir));
        let name = repo
            .as_deref()
            .and_then(|r| r.rsplit('/').next())
            .map(str::to_string)
            .or_else(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default();
        self.out.push(Found {
            source: self.source,
            key: dir.to_string_lossy().into_owned(),
            name,
            repo,
            format: Format::Safetensors,
            dir: Some(dir.to_path_buf()),
            files: names.iter().map(|n| dir.join(n)).collect(),
            problem: None,
        });
    }
}

fn walk(source: Source, root: &Path, repo_of: &dyn Fn(&Path) -> Option<String>) -> Vec<Found> {
    let mut w = Walk {
        source,
        root,
        repo_of,
        left: MAX_ENTRIES,
        visited: HashSet::new(),
        out: Vec::new(),
    };
    w.dir(root, 0);
    w.out
}

/// `<owner>/<repo>/…`, the layout LM Studio, oMLX and Jan share.
fn owner_repo(rel: &Path) -> Option<String> {
    let mut parts = rel.iter().map(|p| p.to_string_lossy());
    let id = format!("{}/{}", parts.next()?, parts.next()?);
    crate::huggingface::valid_repo_id(&id).then_some(id)
}

/// Hugging Face's cache: `models--owner--name/snapshots/<revision>/…`. Only the
/// revision `main` points to is listed, or the newest one without it.
fn scan_hub(root: &Path) -> Vec<Found> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let folder = entry.file_name().to_string_lossy().into_owned();
        let Some(id) = folder.strip_prefix("models--") else {
            continue;
        };
        let repo = id.replacen("--", "/", 1);
        let base = entry.path();
        let snapshots = base.join("snapshots");
        let main = std::fs::read_to_string(base.join("refs/main"))
            .ok()
            .map(|r| snapshots.join(r.trim()))
            .filter(|p| p.is_dir());
        let Some(rev) = main.or_else(|| {
            std::fs::read_dir(&snapshots)
                .ok()?
                .flatten()
                .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
                .map(|e| e.path())
        }) else {
            continue;
        };
        let repo = crate::huggingface::valid_repo_id(&repo).then_some(repo);
        out.extend(walk(Source::HuggingFace, &rev, &|_| repo.clone()));
    }
    out
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Layer {
    #[serde(default)]
    media_type: String,
    #[serde(default)]
    digest: String,
}

/// An Ollama manifest, or a list that points at one per runner.
#[derive(Deserialize)]
struct Manifest {
    #[serde(default)]
    layers: Vec<Layer>,
    #[serde(default)]
    manifests: Vec<ManifestRef>,
}

#[derive(Deserialize)]
struct ManifestRef {
    #[serde(default)]
    digest: String,
    #[serde(default)]
    format: String,
}

fn blob(root: &Path, digest: &str) -> Option<PathBuf> {
    let hex = digest
        .strip_prefix("sha256:")
        .or_else(|| digest.strip_prefix("sha256-"))?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| root.join("blobs").join(format!("sha256-{hex}")))
}

/// Ollama names a model in `manifests-v2/` (or `manifests/`, before 2026) as
/// `<host>/<namespace>/<model>/<tag>` and keeps the files in `blobs/`.
fn scan_ollama(root: &Path) -> Vec<Found> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for dir in ["manifests-v2", "manifests"] {
        let base = root.join(dir);
        for path in files_at_depth(&base, 4) {
            let rel = path.strip_prefix(&base).unwrap_or(&path);
            let parts: Vec<String> = rel
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            let [host, space, model, tag] = parts.as_slice() else {
                continue;
            };
            let library = matches!(host.as_str(), "registry.ollama.ai" | "ollama.com");
            let name = match (library, space.as_str()) {
                (true, "library") => format!("{model}:{tag}"),
                (true, _) => format!("{space}/{model}:{tag}"),
                (false, _) => format!("{host}/{space}/{model}:{tag}"),
            };
            if !seen.insert(name.clone()) {
                continue;
            }
            let Some(found) = ollama_model(root, &path, &name) else {
                continue;
            };
            out.push(Found {
                repo: matches!(host.as_str(), "hf.co" | "huggingface.co")
                    .then(|| format!("{space}/{model}")),
                ..found
            });
        }
    }
    out
}

fn ollama_model(root: &Path, manifest: &Path, name: &str) -> Option<Found> {
    let parse = |p: &Path| -> Option<Manifest> {
        serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
    };
    let mut m = parse(manifest)?;
    if m.layers.is_empty() {
        let pick = m
            .manifests
            .iter()
            .find(|r| r.format == "gguf")
            .or_else(|| m.manifests.first())?;
        m = parse(&blob(root, &pick.digest)?)?;
    }
    let layer = |kind: &str| {
        m.layers
            .iter()
            .find(|l| l.media_type == format!("application/vnd.ollama.image.{kind}"))
            .and_then(|l| blob(root, &l.digest))
            .filter(|p| p.is_file())
    };
    let found = |format, files, problem| Found {
        source: Source::Ollama,
        key: name.to_string(),
        name: name.to_string(),
        repo: None,
        format,
        dir: None,
        files,
        problem,
    };
    if let Some(main) = layer("model") {
        let adapter = layer("adapter").is_some();
        return Some(found(
            Format::Gguf,
            std::iter::once(main).chain(layer("projector")).collect(),
            adapter.then(|| {
                "It's a base model plus an adapter, which only Ollama puts together.".into()
            }),
        ));
    }
    // An MLX model, one blob per tensor.
    let tensors: Vec<PathBuf> = m
        .layers
        .iter()
        .filter(|l| l.media_type == "application/vnd.ollama.image.tensor")
        .filter_map(|l| blob(root, &l.digest))
        .collect();
    // No weights at all is a cloud model: nothing of it is on this Mac.
    (!tensors.is_empty()).then(|| found(Format::Mlx, tensors, None))
}

fn files_at_depth(dir: &Path, depth: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.path())
        .collect();
    entries.sort();
    for p in entries {
        if depth == 1 {
            if p.is_file() {
                out.push(p);
            }
        } else if p.is_dir() {
            out.extend(files_at_depth(&p, depth - 1));
        }
    }
    out
}

/// The architectures the bundled llama.cpp loads.
fn engine_architectures() -> &'static HashSet<&'static str> {
    static LIST: OnceLock<HashSet<&'static str>> = OnceLock::new();
    LIST.get_or_init(|| {
        include_str!("../llama/architectures.txt")
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("tag="))
            .collect()
    })
}

/// Ollama published some models as GGUF files of its own shape, which it
/// rewrites as it loads them; llama.cpp can't read those. These are the marks
/// its own compatibility layer looks for (llama/compat in the Ollama source).
fn only_ollama_reads(arch: &str, h: &Header) -> bool {
    let has = |k: &str| h.has(&format!("{arch}.{k}"));
    if ["v.", "mm.", "a.", "mtp.", "model.vision_tower."]
        .iter()
        .any(|p| h.any_tensor(p))
    {
        return true;
    }
    match arch {
        "gemma3" => {
            has("rope.global.freq_base")
                || has("rope.local.freq_base")
                || !has("attention.layer_norm_rms_epsilon")
        }
        "gemma4" => h.strings.get("tokenizer.ggml.model").map(String::as_str) == Some("llama"),
        "qwen35" | "qwen35moe" => {
            has("vision.block_count") || has("image_token_id") || has("rope.mrope_interleaved")
        }
        "qwen3vl" | "qwen3vlmoe" => !has("rope.dimension_sections"),
        "mistral3" => has("rope.scaling.beta_fast") || has("rope.scaling_beta"),
        "nemotron_h_moe" => {
            h.any_tensor("blk.0.ffn_latent_in") || h.any_tensor("blk.1.ffn_latent_in")
        }
        "qwen3next" => h.tensors.iter().any(|t| t.contains("ssm_dt")),
        "lfm2" => {
            h.tensors.contains("output_norm.weight")
                && !h.tensors.contains("token_embd_norm.weight")
        }
        "laguna" => h.tensors.iter().any(|t| t.ends_with(".attn_g.weight")),
        _ => false,
    }
}

fn gguf_kind(arch: &str, h: &Header) -> Kind {
    if h.has(&format!("{arch}.pooling_type"))
        || arch.contains("bert")
        || arch.contains("embed")
        || arch == "t5encoder"
    {
        Kind::Embedding
    } else if matches!(
        arch,
        "clip"
            | "wavtokenizer-dec"
            | "qwen3tts"
            | "pockettts"
            | "moshi"
            | "zonos3"
            | "kokoro"
            | "tiny-voca"
            | "whisper"
            | "cohere_asr_v2"
            | "gemma4-assistant"
            | "dflash"
    ) {
        Kind::Other
    } else {
        Kind::Chat
    }
}

/// What a safetensors folder's config.json says it is.
fn config_facts(dir: &Path) -> (Option<String>, Kind, bool, Option<String>) {
    let v: Value = std::fs::read_to_string(dir.join("config.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let class = v["architectures"][0].as_str().unwrap_or_default();
    let arch = v["model_type"].as_str().map(str::to_string);
    let speech = ["Whisper", "TTS", "Speech", "Audio"]
        .iter()
        .any(|s| class.contains(s));
    let kind = if speech {
        Kind::Other
    } else if class.ends_with("ForCausalLM") || class.ends_with("ForConditionalGeneration") {
        Kind::Chat
    } else if class.contains("Bert") || class.contains("Embed") || class.ends_with("Model") {
        Kind::Embedding
    } else {
        Kind::Other
    };
    // MLX writes how it quantized the weights here; transformers doesn't.
    let bits = v["quantization"]["bits"].as_u64();
    (
        arch,
        kind,
        v["quantization"].is_object(),
        bits.map(|b| format!("{b}-bit")),
    )
}

/// Which file on which disk, so links to one file count as one.
pub(crate) fn file_id(path: &Path) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(path).ok().map(|m| (m.dev(), m.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

fn describe(f: Found) -> LocalModel {
    let size_bytes = f
        .files
        .iter()
        .filter_map(|p| std::fs::metadata(p).ok())
        .map(|m| m.len())
        .sum();
    let main = f.dir.as_ref().unwrap_or(&f.files[0]);
    let mut out = LocalModel {
        id: format!("{}:{}", f.source.key(), f.key),
        quant: crate::huggingface::quant_from_filename(&f.name),
        name: f.name,
        source: f.source,
        format: f.format,
        kind: Kind::Chat,
        path: main.to_string_lossy().into_owned(),
        files: f
            .files
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
        size_bytes,
        arch: None,
        repo: f.repo,
        in_engine: false,
        engine_name: None,
        problem: f.problem,
    };
    if f.format != Format::Gguf {
        if let Some(dir) = &f.dir {
            let (arch, kind, mlx, quant) = config_facts(dir);
            let from_mlx = mlx
                || out
                    .repo
                    .as_deref()
                    .is_some_and(|r| r.to_lowercase().contains("mlx"));
            if from_mlx {
                out.format = Format::Mlx;
            }
            out.arch = arch;
            out.kind = kind;
            out.quant = quant.or(out.quant);
        }
        out.problem = Some(if out.format == Format::Mlx {
            "It's in MLX format. oMLX or LM Studio can run it for Outrein.".into()
        } else {
            "It's in safetensors format, and the built-in engine runs GGUF files.".into()
        });
        return out;
    }
    match gguf::read(&f.files[0]) {
        Err(_) => {
            out.kind = Kind::Other;
            out.problem = Some("The file is damaged or didn't finish downloading.".into());
        }
        Ok(h) => {
            let arch = h.arch().unwrap_or_default().to_string();
            out.kind = gguf_kind(&arch, &h);
            out.quant = h.quant().map(str::to_string).or(out.quant);
            let problem = if out.kind == Kind::Embedding {
                Some("It's an embedding model: it helps search text, and can't chat.")
            } else if out.kind == Kind::Other {
                Some("It isn't a chat model.")
            } else if f.source == Source::Ollama
                && (!engine_architectures().contains(arch.as_str()) || only_ollama_reads(&arch, &h))
            {
                Some("Ollama stores this one in its own way, so it runs in Ollama only.")
            } else if !engine_architectures().contains(arch.as_str()) {
                Some("The built-in engine doesn't know this kind of model yet.")
            } else if !h.has("tokenizer.chat_template") {
                Some("It has no chat template, so it can finish text but not hold a chat.")
            } else if crate::tables::lacks_unknown_table(&f.files) {
                Some("It was published without a lookup table it needs, so it can't run by itself.")
            } else {
                None
            };
            out.problem = out.problem.or(problem.map(str::to_string));
            out.arch = Some(arch).filter(|a| !a.is_empty());
        }
    }
    out
}

/// Looks in every known place. A model reachable from two places is listed
/// once, and one the engine already holds is listed as the engine's.
pub fn scan(places: &Places) -> LocalScan {
    let LocalScan { models, folders } = scan_all(places);
    let mut out = LocalScan {
        folders,
        ..LocalScan::default()
    };
    let mut at: HashMap<(u64, u64), usize> = HashMap::new();
    for m in models {
        let id = m.files.first().and_then(|p| file_id(Path::new(p)));
        // Two Ollama tags can share one file; both names are real, so both stay.
        if let Some(&i) = id.and_then(|id| at.get(&id))
            && !(m.source == Source::Ollama && out.models[i].source == Source::Ollama)
        {
            // The engine's copy has lost where it came from; keep that.
            let kept = &mut out.models[i];
            kept.repo = kept.repo.take().or(m.repo);
            continue;
        }
        if let Some(id) = id {
            at.insert(id, out.models.len());
        }
        out.models.push(m);
    }
    out
}

/// Every model in every place, the engine's first, with repeats.
pub(crate) fn scan_all(places: &Places) -> LocalScan {
    let mut out = LocalScan::default();
    for (source, root) in places.list() {
        let found = root.is_dir();
        let models: Vec<LocalModel> = if !found {
            Vec::new()
        } else if source == Source::Engine {
            engine_models(&root)
        } else {
            match source {
                Source::Ollama => scan_ollama(&root),
                Source::HuggingFace => scan_hub(&root),
                Source::LmStudio | Source::Omlx | Source::Jan => walk(source, &root, &owner_repo),
                _ => walk(source, &root, &|_| None),
            }
            .into_iter()
            .map(describe)
            .collect()
        };
        out.folders.push(ScannedFolder {
            path: root.to_string_lossy().into_owned(),
            source,
            found,
            count: models.len(),
        });
        out.models.extend(models);
    }
    out
}

fn engine_models(root: &Path) -> Vec<LocalModel> {
    crate::llamaengine::scan_models(root)
        .into_iter()
        .filter_map(|m| {
            let path = PathBuf::from(&m.path);
            let mut found = if path.is_dir() {
                walk(Source::Engine, &path, &|_| None).into_iter().next()?
            } else {
                Found {
                    source: Source::Engine,
                    key: String::new(),
                    name: String::new(),
                    repo: None,
                    format: Format::Gguf,
                    dir: None,
                    files: vec![path],
                    problem: None,
                }
            };
            found.key = m.name.clone();
            found.name = m.name.clone();
            Some(LocalModel {
                in_engine: true,
                engine_name: Some(m.name),
                ..describe(found)
            })
        })
        .collect()
}

/// A name the engine's router and a model key can hold.
fn engine_name(model: &LocalModel) -> String {
    let name: String = model
        .name
        .trim_end_matches(":latest")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let name = name.trim_matches(|c| c == '.' || c == '-');
    let mut name = if name.is_empty() { "model" } else { name }.to_string();
    // A file the router would take for a projector or a draft never shows up.
    if is_projector(&name) || is_draft(&name) {
        name = format!(
            "model-{}",
            name.replace("mmproj", "vision").replace("-draft", "")
        );
    }
    name.truncate(120);
    name
}

/// Links `src` at `dest`: a hard link on the same disk, so the model stays even
/// if the other app deletes its copy, and otherwise a symlink. Never a copy.
fn link(src: &Path, dest: &Path) -> Result<(), String> {
    let real =
        std::fs::canonicalize(src).map_err(|e| format!("Could not read {}: {e}", src.display()))?;
    if std::fs::hard_link(&real, dest).is_ok() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&real, dest)
            .map_err(|e| format!("Could not link {}: {e}", real.display()))
    }
    #[cfg(not(unix))]
    {
        std::fs::copy(&real, dest)
            .map(|_| ())
            .map_err(|e| format!("Could not copy {}: {e}", real.display()))
    }
}

/// Puts a scanned model in the built-in engine's folder by linking its files,
/// and returns the engine's name for it. The caller restarts the router.
pub fn adopt(places: &Places, id: &str) -> Result<String, String> {
    let models = places.engine.as_deref().ok_or("no engine folder")?;
    // Scan again: only a model we find ourselves is ever linked.
    let all = scan_all(places).models;
    let model = all
        .iter()
        .find(|m| m.id == id)
        .cloned()
        .ok_or("That model isn't there any more. Look again.")?;
    // Already linked, perhaps under the id it had before.
    let file = |m: &LocalModel| m.files.first().and_then(|p| file_id(Path::new(p)));
    if let Some(name) = all
        .iter()
        .filter(|m| m.id == id || (file(m).is_some() && file(m) == file(&model)))
        .find_map(|m| m.engine_name.clone())
    {
        return Ok(name);
    }
    if let Some(problem) = model.problem {
        return Err(problem);
    }
    std::fs::create_dir_all(models).map_err(|e| e.to_string())?;
    let base = engine_name(&model);
    let taken = |n: &str| models.join(n).exists() || models.join(format!("{n}.gguf")).exists();
    let name = std::iter::once(base.clone())
        .chain((2..100).map(|i| format!("{base}-{i}")))
        .find(|n| !taken(n))
        .ok_or("too many models with that name")?;
    if let [only] = model.files.as_slice() {
        link(Path::new(only), &models.join(format!("{name}.gguf")))?;
        return Ok(name);
    }
    // Built out of the router's sight, then moved into place whole.
    let stage = models.join(format!(".{name}.linking"));
    let _ = std::fs::remove_dir_all(&stage);
    std::fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let done = model.files.iter().enumerate().try_for_each(|(i, f)| {
        let src = Path::new(f);
        let file = src
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Ollama's files have no names. Shards keep theirs: llama.cpp finds
        // the others by it.
        let file = match (i, shard(&file).is_some(), is_projector(&file)) {
            (_, true, _) => file,
            (0, ..) => format!("{name}.gguf"),
            (_, _, true) if file.starts_with("mmproj") => file,
            _ => "mmproj.gguf".into(),
        };
        link(src, &stage.join(file))
    });
    let moved =
        done.and_then(|()| std::fs::rename(&stage, models.join(&name)).map_err(|e| e.to_string()));
    if moved.is_err() {
        let _ = std::fs::remove_dir_all(&stage);
    }
    moved.map(|()| name)
}

/// Folders the person added, in the order they added them.
pub fn folders(conn: &Connection) -> AppResult<Vec<PathBuf>> {
    Ok(crate::db::get_setting(conn, FOLDERS_KEY)?
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default())
}

pub fn save_folders(conn: &Connection, folders: &[PathBuf]) -> AppResult<()> {
    let json =
        serde_json::to_string(folders).map_err(|e| crate::error::AppError::Other(e.to_string()))?;
    crate::db::set_setting(conn, FOLDERS_KEY, &json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gguf::testing::file as gguf_file;

    struct Mac(PathBuf);
    impl Mac {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("oh-local-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn put(&self, path: &str, body: impl AsRef<[u8]>) -> PathBuf {
            let p = self.0.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, body).unwrap();
            p
        }
        fn places(&self) -> Places {
            Places {
                home: self.0.clone(),
                engine: Some(self.0.join("engine")),
                ..Places::default()
            }
        }
        /// Stores an Ollama model: (layer kind, digest character, bytes).
        fn ollama(&self, at: &str, layers: &[(&str, char, Vec<u8>)]) {
            let mut list = Vec::new();
            for (kind, c, body) in layers {
                let hex = c.to_string().repeat(64);
                self.put(&format!(".ollama/models/blobs/sha256-{hex}"), body);
                list.push(serde_json::json!({
                    "mediaType": format!("application/vnd.ollama.image.{kind}"),
                    "digest": format!("sha256:{hex}"), "size": body.len(),
                }));
            }
            self.put(
                &format!(".ollama/models/{at}"),
                serde_json::json!({ "layers": list }).to_string(),
            );
        }
    }
    impl Drop for Mac {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn chat(arch: &str) -> Vec<u8> {
        gguf_file(
            &[
                ("general.architecture", arch),
                ("tokenizer.chat_template", "{{ messages }}"),
            ],
            15,
            &["token_embd.weight"],
        )
    }

    fn by<'a>(s: &'a LocalScan, name: &str) -> &'a LocalModel {
        s.models
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("no {name} in {:#?}", s.models))
    }

    #[test]
    fn architectures_match_the_bundled_llama_cpp() {
        let tag = include_str!("../llama/architectures.txt")
            .lines()
            .find_map(|l| l.strip_prefix("tag="))
            .map(str::to_string);
        assert_eq!(
            tag,
            crate::llamaengine::llama_tag(),
            "run scripts/engine-architectures.sh after bumping llama.cpp"
        );
        assert!(engine_architectures().contains("gpt-oss"));
        assert!(!engine_architectures().contains("gptoss"));
    }

    #[test]
    fn an_empty_mac_has_nothing_and_says_where_it_looked() {
        let mac = Mac::new();
        let s = scan(&mac.places());
        assert!(s.models.is_empty());
        assert!(s.folders.iter().all(|f| !f.found && f.count == 0));
        assert!(
            s.folders
                .iter()
                .any(|f| f.source == Source::Ollama && f.path.ends_with(".ollama/models"))
        );
    }

    #[test]
    fn reads_ollama_old_and_new_manifests() {
        let mac = Mac::new();
        mac.ollama(
            "manifests/registry.ollama.ai/library/llama3.2/3b",
            &[("model", 'a', chat("llama"))],
        );
        mac.ollama(
            "manifests/registry.ollama.ai/library/gpt-oss/20b",
            &[("model", 'b', chat("gptoss"))],
        );
        mac.ollama(
            "manifests/hf.co/unsloth/Qwen3-8B-GGUF/Q4_K_M",
            &[("model", 'c', chat("qwen3"))],
        );
        mac.ollama(
            "manifests/registry.ollama.ai/library/nomic-embed-text/latest",
            &[(
                "model",
                'd',
                gguf_file(&[("general.architecture", "nomic-bert")], 1, &[]),
            )],
        );
        // A cloud model has a manifest and no weights.
        mac.ollama(
            "manifests/registry.ollama.ai/library/big/cloud",
            &[("license", 'e', b"x".to_vec())],
        );
        // manifests-v2 points at a list, which points at a manifest per runner.
        let child = "f".repeat(64);
        mac.put(
            &format!(".ollama/models/blobs/sha256-{child}"),
            serde_json::json!({ "layers": [{ "mediaType": "application/vnd.ollama.image.model",
                "digest": format!("sha256:{}", "a".repeat(64)) }] })
            .to_string(),
        );
        mac.put(
            ".ollama/models/manifests-v2/ollama.com/library/both/latest",
            serde_json::json!({ "manifests": [
                { "digest": format!("sha256:{}", "9".repeat(64)), "format": "safetensors" },
                { "digest": format!("sha256:{child}"), "format": "gguf" }] })
            .to_string(),
        );
        let s = scan(&mac.places());
        assert_eq!(s.models.len(), 5, "{:#?}", s.models);
        let llama = by(&s, "llama3.2:3b");
        assert_eq!(llama.id, "ollama:llama3.2:3b");
        assert_eq!(llama.problem, None);
        assert_eq!(llama.quant.as_deref(), Some("Q4_K_M"));
        assert!(
            by(&s, "gpt-oss:20b")
                .problem
                .as_deref()
                .unwrap()
                .contains("Ollama only")
        );
        assert_eq!(
            by(&s, "hf.co/unsloth/Qwen3-8B-GGUF:Q4_K_M").repo.as_deref(),
            Some("unsloth/Qwen3-8B-GGUF")
        );
        assert_eq!(by(&s, "nomic-embed-text:latest").kind, Kind::Embedding);
        assert_eq!(by(&s, "both:latest").problem, None);
    }

    #[test]
    fn spots_files_only_ollama_reads() {
        let h = |arch: &str, extra: &[(&str, &str)], tensors: &[&str]| {
            let mac = Mac::new();
            let mut kv = vec![("general.architecture", arch)];
            kv.extend(extra);
            gguf::read(&mac.put("m.gguf", gguf_file(&kv, 15, tensors))).unwrap()
        };
        let eps = [("gemma3.attention.layer_norm_rms_epsilon", "x")];
        assert!(only_ollama_reads("gemma3", &h("gemma3", &[], &[])));
        assert!(!only_ollama_reads("gemma3", &h("gemma3", &eps, &[])));
        assert!(only_ollama_reads(
            "gemma3",
            &h("gemma3", &eps, &["v.blk.0.attn_k.weight"])
        ));
        assert!(!only_ollama_reads(
            "qwen3",
            &h("qwen3", &[], &["blk.0.attn_k.weight"])
        ));
    }

    #[test]
    fn reads_folders_of_other_apps() {
        let mac = Mac::new();
        let lm = ".lmstudio/models/lmstudio-community";
        mac.put(
            &format!("{lm}/gemma-3-4b-it-GGUF/gemma-3-4b-it-Q4_K_M.gguf"),
            chat("gemma3"),
        );
        mac.put(
            &format!("{lm}/gemma-3-4b-it-GGUF/mmproj-model-f16.gguf"),
            b"GGUF",
        );
        mac.put(
            &format!("{lm}/big-GGUF/big-Q4_K_M-00001-of-00002.gguf"),
            chat("qwen3"),
        );
        mac.put(&format!("{lm}/half-GGUF/half-Q8_0.gguf"), b"GGUF\x03");
        let mlx = ".omlx/models/mlx-community/Qwen3-1.7B-4bit";
        mac.put(&format!("{mlx}/model.safetensors"), [0u8; 64]);
        mac.put(
            &format!("{mlx}/config.json"),
            r#"{"model_type":"qwen3","architectures":["Qwen3ForCausalLM"],"quantization":{"bits":4}}"#,
        );
        let hub = ".cache/huggingface/hub/models--Qwen--Qwen3-8B-GGUF";
        mac.put(&format!("{hub}/refs/main"), "abc");
        mac.put(
            &format!("{hub}/snapshots/abc/Qwen3-8B-Q4_K_M.gguf"),
            chat("qwen3"),
        );
        mac.put(
            &format!("{hub}/snapshots/old/Qwen3-8B-Q8_0.gguf"),
            chat("qwen3"),
        );
        let jan = "Library/Application Support/Jan/data/llamacpp/models";
        mac.put(&format!("{jan}/janhq/Jan-v3-4B/model.gguf"), chat("qwen3"));

        let s = scan(&mac.places());
        assert_eq!(s.models.len(), 6, "{:#?}", s.models);
        let gemma = by(&s, "gemma-3-4b-it-Q4_K_M");
        assert_eq!(gemma.files.len(), 2, "the vision file comes along");
        assert_eq!(
            gemma.repo.as_deref(),
            Some("lmstudio-community/gemma-3-4b-it-GGUF")
        );
        assert_eq!(
            by(&s, "big-Q4_K_M").problem.as_deref(),
            Some("Only 1 of its 2 files are here.")
        );
        assert!(
            by(&s, "half-Q8_0")
                .problem
                .as_deref()
                .unwrap()
                .contains("damaged")
        );
        let mlx = by(&s, "Qwen3-1.7B-4bit");
        assert_eq!((mlx.format, mlx.kind), (Format::Mlx, Kind::Chat));
        assert_eq!(mlx.quant.as_deref(), Some("4-bit"));
        assert!(mlx.problem.is_some());
        assert_eq!(by(&s, "Qwen3-8B-Q4_K_M").source, Source::HuggingFace);
        assert_eq!(by(&s, "Jan-v3-4B").source, Source::Jan);
    }

    #[test]
    fn follows_moved_folders() {
        let mac = Mac::new();
        let lm = mac.0.join("elsewhere");
        mac.put("elsewhere/a/b/m.gguf", chat("llama"));
        mac.put(
            ".lmstudio/settings.json",
            serde_json::json!({ "downloadsFolder": lm }).to_string(),
        );
        let mut places = mac.places();
        places.env.insert("HF_HOME".into(), "~/hf".into());
        places.extra.push(mac.0.join("mine"));
        mac.put("mine/own.gguf", chat("llama"));
        let s = scan(&places);
        assert_eq!(by(&s, "m").source, Source::LmStudio);
        assert_eq!(by(&s, "own").source, Source::Folder);
        assert!(
            s.folders
                .iter()
                .any(|f| f.path == mac.0.join("hf/hub").to_string_lossy())
        );
    }

    #[test]
    fn adopts_by_linking_and_lists_it_once() {
        let mac = Mac::new();
        mac.ollama(
            "manifests/registry.ollama.ai/library/llava/7b",
            &[
                ("model", 'a', chat("llama")),
                ("projector", 'b', b"GGUF".to_vec()),
            ],
        );
        mac.ollama(
            "manifests/registry.ollama.ai/library/qwen3/8b",
            &[("model", 'c', chat("qwen3"))],
        );
        mac.ollama(
            "manifests/registry.ollama.ai/library/gpt-oss/20b",
            &[("model", 'd', chat("gptoss"))],
        );
        let places = mac.places();
        assert_eq!(adopt(&places, "ollama:qwen3:8b").unwrap(), "qwen3-8b");
        assert_eq!(adopt(&places, "ollama:llava:7b").unwrap(), "llava-7b");
        assert!(
            adopt(&places, "ollama:gpt-oss:20b")
                .unwrap_err()
                .contains("Ollama only")
        );
        assert!(adopt(&places, "ollama:../../etc/passwd").is_err());

        let engine = mac.0.join("engine");
        let blob = mac
            .0
            .join(format!(".ollama/models/blobs/sha256-{}", "c".repeat(64)));
        assert_eq!(
            file_id(&engine.join("qwen3-8b.gguf")),
            file_id(&blob),
            "linked, not copied"
        );
        assert!(engine.join("llava-7b/llava-7b.gguf").is_file());
        assert!(engine.join("llava-7b/mmproj.gguf").is_file());

        let s = scan(&places);
        assert_eq!(s.models.len(), 3, "{:#?}", s.models);
        let q = by(&s, "qwen3-8b");
        assert!(q.in_engine && q.source == Source::Engine);
        assert_eq!(adopt(&places, &q.id).unwrap(), "qwen3-8b");
        assert_eq!(
            adopt(&places, "ollama:qwen3:8b").unwrap(),
            "qwen3-8b",
            "its old id still works"
        );
        // Ollama deleting its copy leaves the engine's.
        std::fs::remove_file(&blob).unwrap();
        assert!(engine.join("qwen3-8b.gguf").is_file());
    }

    /// A model Ollama downloaded, linked from another disk and served by the
    /// real router. Skipped unless both are given, like the test in
    /// `llamaengine.rs`: OUTREIN_LLAMA_SERVER and OUTREIN_TEST_GGUF.
    #[tokio::test]
    async fn the_real_engine_serves_adopted_models() {
        let (Some(server), Some(tiny)) = (
            std::env::var_os("OUTREIN_LLAMA_SERVER"),
            std::env::var_os("OUTREIN_TEST_GGUF"),
        ) else {
            return;
        };
        let mac = Mac::new();
        let body = std::fs::read(tiny).unwrap();
        mac.ollama(
            "manifests/registry.ollama.ai/library/tiny/1b",
            &[("model", 'a', body.clone())],
        );
        let engine =
            crate::llamaengine::LlamaEngine::new(mac.0.join("llm"), Some(PathBuf::from(server)));
        let places = Places {
            engine: Some(engine.models_dir()),
            ..mac.places()
        };
        let linked = adopt(&places, "ollama:tiny:1b").unwrap();
        // What `link` does when the model is on another disk.
        let far = mac.put("other-disk/far.gguf", body);
        std::os::unix::fs::symlink(&far, engine.models_dir().join("far.gguf")).unwrap();
        assert!(engine.models().iter().all(|m| m.size > 1000));

        let url = match engine.ensure_running().await {
            Ok(url) => url,
            Err(e) => panic!("{e}\n{}", engine.log_text()),
        };
        for name in [linked.as_str(), "far"] {
            let res: Value = reqwest::Client::builder()
                .no_proxy()
                .build()
                .unwrap()
                .post(format!("{url}/chat/completions"))
                .bearer_auth(engine.api_key())
                .json(&serde_json::json!({ "model": name, "max_tokens": 4,
                    "messages": [{ "role": "user", "content": "hi" }] }))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert!(res["choices"][0]["message"].is_object(), "{name}: {res}");
        }
        engine.stop().await;
    }
}
