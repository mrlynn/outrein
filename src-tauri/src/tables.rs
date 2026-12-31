//! Lookup tables that some GGUF models are published without.
//!
//! Qwen4 and a few other families keep a large table of short word sequences
//! beside their weights (llama.cpp: per-layer embeddings, or PLE). It is the
//! same for every fine-tune, so some publishers leave it out ("no-ple" in the
//! file name) and expect it to be downloaded once and handed to llama.cpp with
//! `--ple`. Without it the model can't load.
//!
//! The tables Outrein knows live in `llm/tables/` under the models location,
//! out of the router's models folder: it would take one for a model. A preset
//! file tells the router which model gets which table.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::gguf::{self, Header};
use crate::llamaengine::LocalModel;
use crate::llamamodels::GgufRequest;

const TENSOR: &str = "per_layer_token_embd.weight";

/// A table that can be downloaded, and the models it belongs to.
struct Known {
    /// Its file in the tables folder, without `.gguf`.
    name: &'static str,
    repo: &'static str,
    file: &'static str,
    bytes: u64,
    arch: &'static str,
    /// Header numbers that tell this model from others of its architecture,
    /// whose tables hold something else.
    marks: &'static [(&'static str, u64)],
}

const KNOWN: &[Known] = &[Known {
    name: "Qwen4-35B-A3B-engram-IQ4_NL",
    repo: "unsloth/Qwen4-35B-A3B-GGUF",
    file: "engram/Qwen4-35B-A3B-engram-IQ4_NL.gguf_file",
    bytes: 11_520_258_240,
    arch: "qwen4exp",
    marks: &[
        ("block_count", 41),
        ("embedding_length", 2048),
        ("expert_count", 256),
        ("embedding_length_per_layer_input", 128),
    ],
}];

/// What a model in the engine still lacks.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MissingTable {
    /// The download that completes it, or None when Outrein knows of none.
    pub request: Option<GgufRequest>,
    pub size_bytes: Option<u64>,
}

fn needs_table(headers: &[Header]) -> Option<&Header> {
    let main = headers.iter().find(|h| h.arch().is_some())?;
    let key = format!("{}.embedding_length_per_layer_input", main.arch()?);
    let wants = main.numbers.get(&key).is_some_and(|n| *n > 0);
    let has = headers.iter().any(|h| h.tensors.contains(TENSOR));
    (wants && !has).then_some(main)
}

fn known_for(h: &Header) -> Option<&'static Known> {
    let arch = h.arch()?;
    KNOWN.iter().find(|k| {
        k.arch == arch
            && k.marks
                .iter()
                .all(|(key, want)| h.numbers.get(&format!("{arch}.{key}")) == Some(want))
    })
}

/// The headers of a model's own files, vision and draft files left out.
fn headers(model: &LocalModel) -> Vec<Header> {
    let path = PathBuf::from(&model.path);
    let files = if path.is_dir() {
        std::fs::read_dir(&path)
            .map(|it| it.flatten().map(|e| e.path()).collect())
            .unwrap_or_default()
    } else {
        vec![path]
    };
    files
        .iter()
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            name.ends_with(".gguf") && !crate::llamaengine::is_companion(&name)
        })
        .filter_map(|p| gguf::read(p).ok())
        .collect()
}

/// For a header read elsewhere: true when it lacks a table Outrein can't get.
pub fn lacks_unknown_table(files: &[PathBuf]) -> bool {
    let headers: Vec<Header> = files.iter().filter_map(|p| gguf::read(p).ok()).collect();
    needs_table(&headers).is_some_and(|h| known_for(h).is_none())
}

fn path_of(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.gguf"))
}

/// What the model still needs before it can load; None when nothing.
pub fn missing(model: &LocalModel, tables: &Path) -> Option<MissingTable> {
    let headers = headers(model);
    let known = known_for(needs_table(&headers)?);
    if known.is_some_and(|k| path_of(tables, k.name).exists()) {
        return None;
    }
    Some(MissingTable {
        request: known.map(|k| GgufRequest {
            name: k.name.into(),
            repo: k.repo.into(),
            files: vec![k.file.into()],
            for_model: Some(model.name.clone()),
        }),
        size_bytes: known.map(|k| k.bytes),
    })
}

/// The router's preset file: each model that lacks a table, with the one on
/// disk that completes it. None when there is nothing to say.
pub fn presets(models: &[LocalModel], tables: &Path) -> Option<String> {
    let mut out = String::new();
    for m in models {
        // A name the file format can't hold would break it for every model.
        if m.name.contains([']', '\n', '\r', ':']) {
            continue;
        }
        let headers = headers(m);
        let Some(known) = needs_table(&headers).and_then(known_for) else {
            continue;
        };
        let table = path_of(tables, known.name);
        if table.exists() {
            // The value is a comma-separated list, quoted like CSV.
            let quoted = table.to_string_lossy().replace('"', "\"\"");
            out.push_str(&format!("\n[{}]\nshard = \"{quoted}\"\n", m.name));
        }
    }
    (!out.is_empty()).then(|| format!("version = 1\n{out}"))
}

/// Whether a download of this name is a table.
pub fn is_table(name: &str) -> bool {
    KNOWN.iter().any(|k| k.name == name)
}

/// The tables these models can't do without, by name.
fn used(models: &[LocalModel]) -> Vec<&'static str> {
    models
        .iter()
        .filter_map(|m| needs_table(&headers(m)).and_then(known_for))
        .map(|k| k.name)
        .collect()
}

/// Deletes tables no remaining model uses: they are large, and no use alone.
pub fn remove_unused(models: &[LocalModel], tables: &Path) {
    let used = used(models);
    for k in KNOWN.iter().filter(|k| !used.contains(&k.name)) {
        let _ = std::fs::remove_file(path_of(tables, k.name));
        crate::llamamodels::discard_partial(tables, k.name);
    }
}

/// Bytes of the tables that would go with the model called `name`.
pub fn bytes_going_with(name: &str, models: &[LocalModel], tables: &Path) -> u64 {
    let rest: Vec<LocalModel> = models.iter().filter(|m| m.name != name).cloned().collect();
    let used = used(&rest);
    KNOWN
        .iter()
        .filter(|k| !used.contains(&k.name))
        .filter_map(|k| std::fs::metadata(path_of(tables, k.name)).ok())
        .map(|m| m.len())
        .sum()
}

/// The tables on disk: name, size, and the models that use each.
pub fn on_disk(models: &[LocalModel], tables: &Path) -> Vec<(&'static str, u64, Vec<String>)> {
    KNOWN
        .iter()
        .filter_map(|k| {
            let size = std::fs::metadata(path_of(tables, k.name)).ok()?.len();
            let users = models
                .iter()
                .filter(|m| used(std::slice::from_ref(*m)).contains(&k.name))
                .map(|m| m.name.clone())
                .collect();
            Some((k.name, size, users))
        })
        .collect()
}

/// Why a model didn't load, in words that say what to do.
pub fn explain(model: &str, missing: Option<&MissingTable>, log: &str) -> String {
    match missing {
        Some(MissingTable {
            size_bytes: Some(n),
            ..
        }) => format!(
            "{model} is missing a part. Its publisher left out a lookup table it needs, a separate {:.1} GB download. Get it beside the model in Settings › Models, under Built-in engine.",
            *n as f64 / 1e9
        ),
        Some(_) => format!(
            "{model} is missing a part. Its publisher left out a lookup table it needs, and Outrein doesn't know where to get it. Choose a version that includes it; names with \"no-ple\" don't."
        ),
        None => match reason_in_log(model, log) {
            Some(why) => format!("The built-in engine couldn't load {model}: {why}."),
            None => format!(
                "The built-in engine couldn't load {model}. Settings › Models › Show log has the details."
            ),
        },
    }
}

/// The engine's own reason for the last failed load of this model.
fn reason_in_log(model: &str, log: &str) -> Option<String> {
    let start = log.rfind(&format!("spawning server instance with name={model} "))?;
    let line = log[start..]
        .lines()
        .find_map(|l| l.split_once("error loading model: "))?
        .1
        .trim()
        .trim_end_matches('.');
    (!line.is_empty()).then(|| line.chars().take(300).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(out: &mut Vec<u8>, key: &str, v: u32) {
        out.extend((key.len() as u64).to_le_bytes());
        out.extend(key.as_bytes());
        out.extend(4u32.to_le_bytes());
        out.extend(v.to_le_bytes());
    }

    /// A Qwen4 35B header: no weights, with or without the table.
    fn qwen4(blocks: u32, with_table: bool) -> Vec<u8> {
        let tensors: &[&str] = if with_table {
            &["token_embd.weight", TENSOR]
        } else {
            &["token_embd.weight"]
        };
        let plain = gguf::testing::file(&[("general.architecture", "qwen4exp")], 15, tensors);
        let mut out = plain[..16].to_vec();
        out.extend(7u64.to_le_bytes());
        for (k, v) in [
            ("block_count", blocks),
            ("embedding_length", 2048),
            ("expert_count", 256),
            ("embedding_length_per_layer_input", 128),
        ] {
            number(&mut out, &format!("qwen4exp.{k}"), v);
        }
        out.extend(&plain[24..]);
        out
    }

    struct Dirs(PathBuf);
    impl Dirs {
        fn new() -> Self {
            let d = std::env::temp_dir().join(format!("oh-tables-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(d.join("models")).unwrap();
            std::fs::create_dir_all(d.join("tables, mine")).unwrap();
            Self(d)
        }
        fn tables(&self) -> PathBuf {
            self.0.join("tables, mine")
        }
        fn put(&self, name: &str, body: Vec<u8>) {
            std::fs::write(self.0.join("models").join(name), body).unwrap();
        }
        fn models(&self) -> Vec<LocalModel> {
            crate::llamaengine::scan_models(&self.0.join("models"))
        }
    }
    impl Drop for Dirs {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_model_without_its_table_says_what_to_get() {
        let d = Dirs::new();
        d.put("q-no-ple.gguf", qwen4(41, false));
        d.put("q-whole.gguf", qwen4(41, true));
        d.put("other-size-no-ple.gguf", qwen4(60, false));
        d.put(
            "plain.gguf",
            gguf::testing::file(&[("general.architecture", "qwen3")], 15, &["a"]),
        );
        let found: Vec<_> = d
            .models()
            .iter()
            .map(|m| (m.name.clone(), missing(m, &d.tables())))
            .collect();
        let of = |n: &str| found.iter().find(|f| f.0 == n).unwrap().1.clone();
        assert_eq!(of("q-whole"), None);
        assert_eq!(of("plain"), None);
        assert_eq!(of("other-size-no-ple").unwrap().request, None);
        let req = of("q-no-ple").unwrap().request.unwrap();
        assert_eq!(req.for_model.as_deref(), Some("q-no-ple"));
        crate::llamamodels::validate(&req).unwrap();
    }

    #[test]
    fn a_split_model_may_keep_its_table_in_another_file() {
        let d = Dirs::new();
        std::fs::create_dir(d.0.join("models/split")).unwrap();
        d.put("split/m-00001-of-00002.gguf", qwen4(41, false));
        assert!(missing(&d.models()[0], &d.tables()).is_some());
        d.put(
            "split/m-00002-of-00002.gguf",
            gguf::testing::file(&[], 15, &[TENSOR]),
        );
        assert_eq!(missing(&d.models()[0], &d.tables()), None);
    }

    #[test]
    fn a_table_on_disk_is_attached_and_goes_with_its_last_model() {
        let d = Dirs::new();
        d.put("q-no-ple.gguf", qwen4(41, false));
        d.put("q-whole.gguf", qwen4(41, true));
        assert_eq!(presets(&d.models(), &d.tables()), None);
        let table = path_of(&d.tables(), KNOWN[0].name);
        std::fs::write(&table, b"table").unwrap();
        assert_eq!(missing(&d.models()[0], &d.tables()), None);
        let text = presets(&d.models(), &d.tables()).unwrap();
        assert_eq!(
            text,
            format!(
                "version = 1\n\n[q-no-ple]\nshard = \"{}\"\n",
                table.display()
            )
        );
        assert_eq!(bytes_going_with("q-whole", &d.models(), &d.tables()), 0);
        assert_eq!(bytes_going_with("q-no-ple", &d.models(), &d.tables()), 5);
        let kept = on_disk(&d.models(), &d.tables());
        assert_eq!(kept, vec![(KNOWN[0].name, 5, vec!["q-no-ple".to_string()])]);
        remove_unused(&d.models(), &d.tables());
        assert!(table.exists());
        std::fs::remove_file(d.0.join("models/q-no-ple.gguf")).unwrap();
        remove_unused(&d.models(), &d.tables());
        assert!(!table.exists());
    }

    #[test]
    fn a_failed_load_is_explained() {
        let known = MissingTable {
            request: None,
            size_bytes: Some(11_520_258_240),
        };
        assert!(explain("m", Some(&known), "").contains("11.5 GB"));
        let log = "x spawning server instance with name=m on port 1\n[1] E llama_model_load: error loading model: old reason\n\
                   x spawning server instance with name=m on port 2\n[2] E llama_model_load: error loading model: unknown model architecture: 'zed'\n";
        assert_eq!(
            explain("m", None, log),
            "The built-in engine couldn't load m: unknown model architecture: 'zed'."
        );
        assert!(explain("other", None, log).contains("Show log"));
    }
}
