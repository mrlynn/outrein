//! First-run guidance: one model that fits this Mac, a short list of others,
//! and which local servers already have models. The sizes are download sizes.
//! The memory tiers are guidance from model size against unified memory, not
//! measured speeds.

use serde::Serialize;
use serde_json::Value;

const GB: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GgufPick {
    pub name: String,
    pub repo: String,
    pub files: Vec<String>,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModelPick {
    pub name: String,
    pub label: String,
    pub size_bytes: u64,
    pub why: String,
    pub gguf: GgufPick,
    /// True when the download would leave less than a gigabyte free.
    pub no_room: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub chip: String,
    pub memory_bytes: Option<u64>,
    pub free_bytes: Option<u64>,
    pub unified_memory: bool,
    /// The one model to offer first. None when nothing fits the free disk.
    pub pick: Option<ModelPick>,
    /// Other models sized to this Mac, for Choose another.
    pub others: Vec<ModelPick>,
    /// Plain-language reason for `pick`.
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FoundServer {
    pub id: String,
    pub name: String,
    pub url: String,
    pub models: Vec<String>,
}

struct Catalog {
    name: &'static str,
    label: &'static str,
    size_bytes: u64,
    gguf_name: &'static str,
    repo: &'static str,
    files: &'static [&'static str],
}

const CATALOG: &[Catalog] = &[
    Catalog {
        name: "gpt-oss:120b",
        label: "gpt-oss 120B",
        size_bytes: 59 * GB,
        gguf_name: "gpt-oss-120b-MXFP4",
        repo: "ggml-org/gpt-oss-120b-GGUF",
        files: &["gpt-oss-120b-MXFP4.gguf"],
    },
    Catalog {
        name: "qwen3-coder:30b",
        label: "Qwen3 Coder 30B",
        size_bytes: 17 * GB + GB / 3,
        gguf_name: "Qwen3-Coder-30B-A3B-Instruct-Q4_K_M",
        repo: "unsloth/Qwen3-Coder-30B-A3B-Instruct-GGUF",
        files: &["Qwen3-Coder-30B-A3B-Instruct-Q4_K_M.gguf"],
    },
    Catalog {
        name: "gpt-oss:20b",
        label: "gpt-oss 20B",
        size_bytes: 11 * GB + GB / 3,
        gguf_name: "gpt-oss-20b-MXFP4",
        repo: "ggml-org/gpt-oss-20b-GGUF",
        files: &["gpt-oss-20b-MXFP4.gguf"],
    },
    Catalog {
        name: "qwen3:14b",
        label: "Qwen3 14B",
        size_bytes: 8 * GB + GB * 4 / 10,
        gguf_name: "Qwen3-14B-Q4_K_M",
        repo: "Qwen/Qwen3-14B-GGUF",
        files: &["Qwen3-14B-Q4_K_M.gguf"],
    },
    Catalog {
        name: "qwen3:8b",
        label: "Qwen3 8B",
        size_bytes: 4 * GB + GB * 7 / 10,
        gguf_name: "Qwen3-8B-Q4_K_M",
        repo: "Qwen/Qwen3-8B-GGUF",
        files: &["Qwen3-8B-Q4_K_M.gguf"],
    },
    Catalog {
        name: "gemma3:4b",
        label: "Gemma 3 4B",
        size_bytes: 3 * GB + GB / 5,
        gguf_name: "gemma-3-4b-it-Q4_K_M",
        repo: "ggml-org/gemma-3-4b-it-GGUF",
        files: &["gemma-3-4b-it-Q4_K_M.gguf", "mmproj-model-f16.gguf"],
    },
    Catalog {
        name: "qwen3:4b",
        label: "Qwen3 4B",
        size_bytes: 2 * GB + GB * 3 / 10,
        gguf_name: "Qwen3-4B-Q4_K_M",
        repo: "Qwen/Qwen3-4B-GGUF",
        files: &["Qwen3-4B-Q4_K_M.gguf"],
    },
    Catalog {
        name: "gemma3:1b",
        label: "Gemma 3 1B",
        size_bytes: GB * 8 / 10,
        gguf_name: "gemma-3-1b-it-Q4_K_M",
        repo: "ggml-org/gemma-3-1b-it-GGUF",
        files: &["gemma-3-1b-it-Q4_K_M.gguf"],
    },
];

/// Memory tiers, largest first. Guidance from download size against RAM.
const TIERS: &[(u64, &str, &[&str])] = &[
    (96 * GB, "gpt-oss:120b", &["qwen3-coder:30b", "gpt-oss:20b"]),
    (40 * GB, "qwen3-coder:30b", &["gpt-oss:20b", "qwen3:14b"]),
    (20 * GB, "gpt-oss:20b", &["qwen3:14b", "qwen3:8b"]),
    (12 * GB, "qwen3:8b", &["gemma3:4b", "qwen3:4b"]),
    (0, "qwen3:4b", &["gemma3:1b"]),
];

fn catalog(name: &str) -> &'static Catalog {
    CATALOG
        .iter()
        .find(|c| c.name == name)
        .expect("catalog name")
}

fn fits_disk(size: u64, free: Option<u64>) -> bool {
    match free {
        Some(free) => free >= size + size / 20 + GB,
        None => true,
    }
}

fn apple_silicon(chip: &str) -> bool {
    let c = chip.to_ascii_lowercase();
    c.contains("apple")
        || c.starts_with("m1")
        || c.starts_with("m2")
        || c.starts_with("m3")
        || c.starts_with("m4")
}

fn gb_label(bytes: u64) -> String {
    let gb = bytes as f64 / GB as f64;
    if (gb - gb.round()).abs() < 0.05 {
        format!("{} GB", gb.round() as u64)
    } else {
        format!("{gb:.0} GB")
    }
}

/// Why this model, in one sentence. Guidance from memory, not a speed claim.
fn reason_for(chip: &str, memory_bytes: Option<u64>, pick: &Catalog) -> String {
    let ram = memory_bytes.unwrap_or(16 * GB);
    let mem = gb_label(ram);
    let kind = if apple_silicon(chip) {
        "unified memory"
    } else {
        "memory"
    };
    if ram < 12 * GB {
        format!(
            "Your Mac has {mem} of {kind}, so {} stays small and leaves room for your other apps.",
            pick.label
        )
    } else if ram < 20 * GB {
        format!(
            "Your Mac has {mem} of {kind}, so this model runs well and leaves room for your other apps."
        )
    } else {
        format!(
            "Your Mac has {mem} of {kind}, so {} fits well and still leaves room for your other apps.",
            pick.label
        )
    }
}

fn to_pick(c: &Catalog, why: String, free: Option<u64>) -> ModelPick {
    ModelPick {
        name: c.name.into(),
        label: c.label.into(),
        size_bytes: c.size_bytes,
        why,
        gguf: GgufPick {
            name: c.gguf_name.into(),
            repo: c.repo.into(),
            files: c.files.iter().map(|f| (*f).to_string()).collect(),
            size_bytes: c.size_bytes,
        },
        no_room: !fits_disk(c.size_bytes, free),
    }
}

/// One default model for this Mac, plus a short list sized to its memory.
pub fn plan(chip: &str, memory_bytes: Option<u64>, free_bytes: Option<u64>) -> Plan {
    let ram = memory_bytes.unwrap_or(16 * GB);
    let tier = TIERS
        .iter()
        .find(|(min, _, _)| ram >= *min)
        .unwrap_or(&TIERS[TIERS.len() - 1]);
    let mut names: Vec<&str> = std::iter::once(tier.1)
        .chain(tier.2.iter().copied())
        .collect();
    // Drop anything that cannot fit in memory with room for the rest of the Mac.
    names.retain(|n| catalog(n).size_bytes * 115 / 100 <= ram * 7 / 10 || ram < 12 * GB);
    if names.is_empty() {
        names.push("qwen3:4b");
    }
    let mut pick_name = names
        .iter()
        .copied()
        .find(|n| fits_disk(catalog(n).size_bytes, free_bytes));
    // When the usual models for this memory do not fit the free disk, offer
    // the largest catalog model that still fits both memory and disk.
    if pick_name.is_none() {
        pick_name = CATALOG
            .iter()
            .find(|c| {
                (c.size_bytes * 115 / 100 <= ram * 7 / 10 || ram < 12 * GB)
                    && fits_disk(c.size_bytes, free_bytes)
            })
            .map(|c| c.name);
    }
    let pick = pick_name.map(|n| {
        let c = catalog(n);
        to_pick(c, reason_for(chip, memory_bytes, c), free_bytes)
    });
    let others = names
        .iter()
        .copied()
        .chain(pick_name.filter(|n| !names.contains(n)))
        .filter(|n| Some(*n) != pick_name)
        .map(|n| {
            let c = catalog(n);
            to_pick(
                c,
                format!("{} is a lighter or different fit for this Mac.", c.label),
                free_bytes,
            )
        })
        .collect();
    let reason = pick
        .as_ref()
        .map(|p| p.why.clone())
        .unwrap_or_else(|| {
            "This Mac does not have enough free disk for the usual first model. Free some space, then try again.".into()
        });
    Plan {
        chip: chip.into(),
        memory_bytes,
        free_bytes,
        unified_memory: apple_silicon(chip),
        pick,
        others,
        reason,
    }
}

/// Chat model names from Ollama's `/api/tags`.
pub fn models_from_ollama(body: &Value) -> Vec<String> {
    body.get("models")
        .and_then(|m| m.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|row| row.get("name").and_then(|n| n.as_str()).map(str::to_string))
                .filter(|n| !is_embedding(n))
                .collect()
        })
        .unwrap_or_default()
}

/// Chat model names from an OpenAI-compatible `/v1/models` list.
pub fn models_from_openai(body: &Value) -> Vec<String> {
    body.get("data")
        .and_then(|m| m.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|row| row.get("id").and_then(|n| n.as_str()).map(str::to_string))
                .filter(|n| !is_embedding(n))
                .collect()
        })
        .unwrap_or_default()
}

fn is_embedding(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("embed") || n.contains("minilm") || n.starts_with("bge-") || n.starts_with("gte-")
}

/// Keep servers that answered with at least one chat model.
pub fn servers_with_models(found: Vec<FoundServer>) -> Vec<FoundServer> {
    found.into_iter().filter(|s| !s.models.is_empty()).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeKind {
    Ollama,
    OpenAi,
}

pub struct Probe {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    pub kind: ProbeKind,
}

/// Default places a local server listens. Extra servers the person added are probed too.
pub const DEFAULT_PROBES: &[Probe] = &[
    Probe {
        id: "ollama",
        name: "Ollama",
        url: "http://127.0.0.1:11434",
        kind: ProbeKind::Ollama,
    },
    Probe {
        id: "lmstudio",
        name: "LM Studio",
        url: "http://127.0.0.1:1234/v1",
        kind: ProbeKind::OpenAi,
    },
    Probe {
        id: "mlx",
        name: "MLX",
        url: "http://127.0.0.1:8080/v1",
        kind: ProbeKind::OpenAi,
    },
    Probe {
        id: "omlx",
        name: "OMLX",
        url: "http://127.0.0.1:8000/v1",
        kind: ProbeKind::OpenAi,
    },
];

async fn probe_one(
    http: &reqwest::Client,
    id: &str,
    name: &str,
    url: &str,
    kind: ProbeKind,
) -> Option<FoundServer> {
    let path = match kind {
        ProbeKind::Ollama => format!("{}/api/tags", url.trim_end_matches('/')),
        ProbeKind::OpenAi => {
            let base = url.trim_end_matches('/');
            if base.ends_with("/v1") {
                format!("{base}/models")
            } else {
                format!("{base}/v1/models")
            }
        }
    };
    let response = http
        .get(&path)
        .timeout(std::time::Duration::from_millis(450))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body: Value = response.json().await.ok()?;
    let models = match kind {
        ProbeKind::Ollama => models_from_ollama(&body),
        ProbeKind::OpenAi => models_from_openai(&body),
    };
    Some(FoundServer {
        id: id.into(),
        name: name.into(),
        url: url.into(),
        models,
    })
}

/// Probe the usual local servers, then any extra OpenAI-compatible URLs.
pub async fn detect_servers(
    http: &reqwest::Client,
    extra: &[(String, String, String)],
) -> Vec<FoundServer> {
    let mut found = Vec::new();
    for p in DEFAULT_PROBES {
        if let Some(server) = probe_one(http, p.id, p.name, p.url, p.kind).await {
            found.push(server);
        }
    }
    for (id, name, url) in extra {
        if DEFAULT_PROBES.iter().any(|p| p.id == id) {
            continue;
        }
        if let Some(server) = probe_one(http, id, name, url, ProbeKind::OpenAi).await {
            found.push(server);
        }
    }
    servers_with_models(found)
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub kind: String,
    pub title: String,
    pub body: String,
    pub fix: String,
}

/// Turn a download or engine error into one plain message and one fix.
pub fn classify_failure(message: &str) -> Failure {
    let m = message.to_ascii_lowercase();
    if (m.contains("needs") && m.contains("gb free"))
        || m.contains("no space")
        || m.contains("not enough disk")
    {
        Failure {
            kind: "disk".into(),
            title: "Not enough free disk".into(),
            body: "This model needs more free space than this Mac has right now.".into(),
            fix: "Free some space, or choose a smaller model.".into(),
        }
    } else if m.contains("could not reach")
        || m.contains("network")
        || m.contains("dns")
        || m.contains("timed out")
        || m.contains("connection refused")
        || m.contains("error sending request")
    {
        Failure {
            kind: "network".into(),
            title: "No network".into(),
            body: "Outrein couldn't reach the download. Check that this Mac is online.".into(),
            fix: "Connect to the internet, then try again.".into(),
        }
    } else if m.contains("download stopped")
        || m.contains("broke off")
        || m.contains("cancelled")
        || m.contains("interrupted")
    {
        Failure {
            kind: "interrupted".into(),
            title: "Download interrupted".into(),
            body: "The download stopped. What already came down is still here.".into(),
            fix: "Resume the download.".into(),
        }
    } else if m.contains("engine")
        || m.contains("llama-server")
        || m.contains("sidecar")
        || m.contains("failed to start")
    {
        Failure {
            kind: "engine".into(),
            title: "The built-in engine didn't start".into(),
            body: "Outrein's own engine couldn't start, so it can't run a downloaded model yet."
                .into(),
            fix: "Restart the engine, or use a model server you already have.".into(),
        }
    } else {
        Failure {
            kind: "other".into(),
            title: "That didn't work".into(),
            body: message.into(),
            fix: "Try again.".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sixteen_gb_gets_qwen3_8b_with_a_plain_reason() {
        let p = plan("Apple M2", Some(16 * GB), Some(200 * GB));
        let pick = p.pick.expect("pick");
        assert_eq!(pick.name, "qwen3:8b");
        assert!(p.reason.contains("16 GB"));
        assert!(p.reason.contains("unified memory"));
        assert!(p.reason.contains("leaves room"));
        assert!(!p.others.is_empty());
        assert!(p.others.iter().all(|o| o.name != "qwen3:8b"));
    }

    #[test]
    fn eight_gb_gets_a_small_model() {
        let p = plan("Apple M1", Some(8 * GB), Some(80 * GB));
        assert_eq!(p.pick.unwrap().name, "qwen3:4b");
        assert!(p.reason.contains("8 GB"));
    }

    #[test]
    fn forty_eight_gb_gets_the_larger_default() {
        let p = plan("Apple M4 Pro", Some(48 * GB), Some(400 * GB));
        assert_eq!(p.pick.unwrap().name, "qwen3-coder:30b");
        assert!(p.others.iter().any(|o| o.name == "gpt-oss:20b"));
    }

    #[test]
    fn unknown_memory_uses_the_sixteen_gb_guidance() {
        let p = plan("Unknown", None, None);
        assert_eq!(p.pick.unwrap().name, "qwen3:8b");
    }

    #[test]
    fn a_full_disk_falls_back_to_a_smaller_model() {
        let p = plan("Apple M2", Some(16 * GB), Some(3 * GB));
        let pick = p.pick.expect("pick");
        assert_ne!(pick.name, "qwen3:8b");
        assert!(pick.size_bytes < catalog("qwen3:8b").size_bytes);
        assert_eq!(pick.name, "gemma3:1b");
    }

    #[test]
    fn intel_reason_says_memory_not_unified() {
        let p = plan("Intel Core i7", Some(16 * GB), Some(100 * GB));
        assert!(!p.unified_memory);
        assert!(p.reason.contains("memory"));
        assert!(!p.reason.contains("unified"));
    }

    #[test]
    fn ollama_and_openai_lists_skip_embeddings() {
        let ollama = json!({"models":[{"name":"llama3.2:3b"},{"name":"nomic-embed-text"}]});
        assert_eq!(models_from_ollama(&ollama), vec!["llama3.2:3b"]);
        let openai = json!({"data":[{"id":"qwen3-8b"},{"id":"text-embedding-nomic"}]});
        assert_eq!(models_from_openai(&openai), vec!["qwen3-8b"]);
    }

    #[test]
    fn servers_without_models_are_left_out() {
        let kept = servers_with_models(vec![
            FoundServer {
                id: "ollama".into(),
                name: "Ollama".into(),
                url: "http://127.0.0.1:11434".into(),
                models: vec!["llama3.2:3b".into()],
            },
            FoundServer {
                id: "lmstudio".into(),
                name: "LM Studio".into(),
                url: "http://127.0.0.1:1234/v1".into(),
                models: vec![],
            },
        ]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].id, "ollama");
    }

    #[test]
    fn failures_name_one_fix() {
        assert_eq!(
            classify_failure("Could not reach Hugging Face: dns error").kind,
            "network"
        );
        assert_eq!(
            classify_failure("Needs 5.0 GB free to download x; this Mac has 1.0 GB free.").kind,
            "disk"
        );
        assert_eq!(
            classify_failure("Download stopped. Start it again to pick up where it left off.").kind,
            "interrupted"
        );
        assert_eq!(
            classify_failure("The engine failed to start").kind,
            "engine"
        );
        assert_eq!(
            classify_failure("Could not reach Hugging Face: dns error").fix,
            "Connect to the internet, then try again."
        );
    }
}
