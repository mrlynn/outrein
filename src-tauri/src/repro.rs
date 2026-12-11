//! What has to be true for a result to be run again: the model build, the
//! harness dials, the probe pack, the Ollama version, and this machine.
//!
//! Missing facts are the word "unknown". Rows saved before this was recorded
//! stay readable and show that word.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::backend::{self, Kind};
use crate::ollama::{self, Ollama};

pub const UNKNOWN: &str = "unknown";

fn unknown_string() -> String {
    UNKNOWN.to_string()
}

/// One snapshot stored with a probe result, a bake-off run, or an A/B experiment.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Repro {
    #[serde(default = "unknown_string")]
    pub digest: String,
    #[serde(default = "unknown_string")]
    pub quantization: String,
    #[serde(default = "unknown_string")]
    pub harness_variant: String,
    #[serde(default)]
    pub harness_options: Value,
    #[serde(default = "unknown_string")]
    pub pack_name: String,
    #[serde(default = "unknown_string")]
    pub pack_version: String,
    #[serde(default = "unknown_string")]
    pub probe_name: String,
    #[serde(default = "unknown_string")]
    pub ollama_version: String,
    #[serde(default = "unknown_string")]
    pub chip: String,
    #[serde(default)]
    pub memory_bytes: Option<u64>,
    #[serde(default = "unknown_string")]
    pub memory_label: String,
    #[serde(default = "unknown_string")]
    pub os_version: String,
}

impl Repro {
    pub fn unknown() -> Self {
        Self {
            digest: unknown_string(),
            quantization: unknown_string(),
            harness_variant: unknown_string(),
            harness_options: Value::Null,
            pack_name: unknown_string(),
            pack_version: unknown_string(),
            probe_name: unknown_string(),
            ollama_version: unknown_string(),
            chip: unknown_string(),
            memory_bytes: None,
            memory_label: unknown_string(),
            os_version: unknown_string(),
        }
    }
}

/// Reads a stored JSON blob. `None` and unreadable JSON are an unknown snapshot.
pub fn repro_or_unknown(raw: Option<String>) -> Repro {
    raw.as_deref()
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_else(Repro::unknown)
}

pub fn text_or_unknown(value: Option<&str>) -> String {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or(UNKNOWN)
        .to_string()
}

/// Time to first token, in nanoseconds: load time plus prompt evaluation.
/// Either field alone is enough. Both missing means the server did not say.
pub fn time_to_first_token_ns(
    load_duration: Option<u64>,
    prompt_eval_duration: Option<u64>,
) -> Option<u64> {
    match (load_duration, prompt_eval_duration) {
        (None, None) => None,
        (load, prompt) => Some(load.unwrap_or(0).saturating_add(prompt.unwrap_or(0))),
    }
}

pub fn ns_to_ms(ns: f64) -> f64 {
    ns / 1_000_000.0
}

pub fn format_memory(bytes: u64) -> String {
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if (gb - gb.round()).abs() < 0.05 {
        format!("{} GB", gb.round() as u64)
    } else {
        format!("{gb:.1} GB")
    }
}

/// Facts read from the machine without administrator rights.
/// Tests pass a filled snapshot instead of calling the live readers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostSnapshot {
    /// Values of `sysctl -n <key>`.
    pub sysctl: BTreeMap<String, String>,
    pub cpuinfo: String,
    pub meminfo: String,
    pub os_release: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineFacts {
    pub chip: String,
    pub memory_bytes: Option<u64>,
    pub memory_label: String,
    pub os_version: String,
}

pub fn machine_facts(snap: &HostSnapshot) -> MachineFacts {
    let chip = chip_from(snap);
    let memory_bytes = memory_from(snap);
    let memory_label = memory_bytes
        .map(format_memory)
        .unwrap_or_else(unknown_string);
    let os_version = os_from(snap);
    MachineFacts {
        chip,
        memory_bytes,
        memory_label,
        os_version,
    }
}

fn chip_from(snap: &HostSnapshot) -> String {
    if let Some(brand) = sysctl(snap, "machdep.cpu.brand_string") {
        return brand;
    }
    let arm = sysctl(snap, "hw.optional.arm64").as_deref() == Some("1");
    if arm {
        return sysctl(snap, "hw.model").unwrap_or_else(|| "Apple silicon".into());
    }
    if let Some(model) = sysctl(snap, "hw.model") {
        return model;
    }
    cpuinfo_model(&snap.cpuinfo).unwrap_or_else(unknown_string)
}

fn memory_from(snap: &HostSnapshot) -> Option<u64> {
    if let Some(text) = sysctl(snap, "hw.memsize")
        && let Ok(bytes) = text.parse::<u64>()
        && bytes > 0
    {
        return Some(bytes);
    }
    meminfo_bytes(&snap.meminfo)
}

fn os_from(snap: &HostSnapshot) -> String {
    if let Some(version) = sysctl(snap, "kern.osproductversion") {
        return format!("macOS {version}");
    }
    os_release_pretty(&snap.os_release).unwrap_or_else(unknown_string)
}

fn sysctl(snap: &HostSnapshot, key: &str) -> Option<String> {
    snap.sysctl
        .get(key)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub fn cpuinfo_model(text: &str) -> Option<String> {
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.trim() == "model name" {
            let model = value.trim();
            if !model.is_empty() {
                return Some(model.to_string());
            }
        }
    }
    None
}

pub fn meminfo_bytes(text: &str) -> Option<u64> {
    for line in text.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        if key.trim() != "MemTotal" {
            continue;
        }
        let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
        return (kb > 0).then_some(kb.saturating_mul(1024));
    }
    None
}

pub fn os_release_pretty(text: &str) -> Option<String> {
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "PRETTY_NAME" {
            continue;
        }
        let pretty = value.trim().trim_matches('"').trim();
        if !pretty.is_empty() {
            return Some(pretty.to_string());
        }
    }
    None
}

/// Live readers. `sysctl` is the macOS path. Linux uses `/proc` and `/etc/os-release`.
pub fn live_snapshot() -> HostSnapshot {
    let mut sysctl_map = BTreeMap::new();
    for key in [
        "hw.memsize",
        "hw.optional.arm64",
        "machdep.cpu.brand_string",
        "hw.model",
        "kern.osproductversion",
    ] {
        if let Some(value) = sysctl_n(key) {
            sysctl_map.insert(key.to_string(), value);
        }
    }
    HostSnapshot {
        sysctl: sysctl_map,
        cpuinfo: read_file("/proc/cpuinfo"),
        meminfo: read_file("/proc/meminfo"),
        os_release: read_file("/etc/os-release"),
    }
}

pub fn current_machine() -> MachineFacts {
    machine_facts(&live_snapshot())
}

fn read_file(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn sysctl_n(key: &str) -> Option<String> {
    let output = std::process::Command::new("sysctl")
        .args(["-n", key])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

#[cfg(not(target_os = "macos"))]
fn sysctl_n(_key: &str) -> Option<String> {
    None
}

/// What `/api/version`, `/api/show`, and `/api/ps` said. Failures stay empty
/// so a probe run still finishes when Ollama is quiet about one of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OllamaFacts {
    pub version: Option<String>,
    pub digest: Option<String>,
    pub quantization: Option<String>,
    pub vram_bytes: Option<u64>,
}

pub fn vram_of(models: &[ollama::RunningModel], name: &str) -> Option<u64> {
    models
        .iter()
        .find(|model| ollama::same_model(&model.name, name) || model.name == name)
        .map(|model| model.size_vram)
        .filter(|bytes| *bytes > 0)
}

pub async fn gather_ollama(base_url: &str, model: &str) -> OllamaFacts {
    let client = Ollama::new(base_url);
    let version = client.server_version().await.ok();
    let show = client.show(model).await.ok();
    let ps = client.ps().await.ok();
    let (digest, quantization) = match show {
        Some(show) => (show.digest, show.quantization),
        None => (None, None),
    };
    OllamaFacts {
        version,
        digest,
        quantization,
        vram_bytes: ps.as_deref().and_then(|models| vram_of(models, model)),
    }
}

pub fn ollama_base(conn: &rusqlite::Connection, model_key: &str) -> Option<String> {
    let (id, _) = backend::split_key(model_key);
    let configs = backend::load(conn).ok()?;
    let cfg = configs.into_iter().find(|item| item.id == id)?;
    (cfg.kind == Kind::Ollama).then_some(cfg.base_url)
}

pub struct Stamp {
    pub harness_variant: String,
    pub harness_options: Value,
    pub pack_name: String,
    pub pack_version: String,
    pub probe_name: String,
}

pub fn assemble(facts: &OllamaFacts, machine: &MachineFacts, stamp: Stamp) -> Repro {
    Repro {
        digest: text_or_unknown(facts.digest.as_deref()),
        quantization: text_or_unknown(facts.quantization.as_deref()),
        harness_variant: text_or_unknown(Some(stamp.harness_variant.as_str())),
        harness_options: stamp.harness_options,
        pack_name: text_or_unknown(Some(stamp.pack_name.as_str())),
        pack_version: text_or_unknown(Some(stamp.pack_version.as_str())),
        probe_name: text_or_unknown(Some(stamp.probe_name.as_str())),
        ollama_version: text_or_unknown(facts.version.as_deref()),
        chip: machine.chip.clone(),
        memory_bytes: machine.memory_bytes,
        memory_label: machine.memory_label.clone(),
        os_version: machine.os_version.clone(),
    }
}

pub fn probe_options(num_ctx: u32) -> Value {
    json!({
        "temperature": 0,
        "think": false,
        "numCtx": num_ctx,
        "seed": Value::Null
    })
}

#[cfg(test)]
pub fn machine_for_tests(chip: &str, memory: u64, os_version: &str) -> MachineFacts {
    MachineFacts {
        chip: chip.into(),
        memory_bytes: Some(memory),
        memory_label: format_memory(memory),
        os_version: os_version.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(pairs: &[(&str, &str)]) -> HostSnapshot {
        let mut sysctl = BTreeMap::new();
        for (key, value) in pairs {
            sysctl.insert((*key).to_string(), (*value).to_string());
        }
        HostSnapshot {
            sysctl,
            ..HostSnapshot::default()
        }
    }

    #[test]
    fn machine_facts_prefer_sysctl_and_label_memory() {
        let facts = machine_facts(&snap(&[
            ("machdep.cpu.brand_string", "Apple M3"),
            ("hw.memsize", "17179869184"),
            ("kern.osproductversion", "15.2"),
            ("hw.optional.arm64", "1"),
        ]));
        assert_eq!(facts.chip, "Apple M3");
        assert_eq!(facts.memory_bytes, Some(17_179_869_184));
        assert_eq!(facts.memory_label, "16 GB");
        assert_eq!(facts.os_version, "macOS 15.2");
    }

    #[test]
    fn apple_silicon_without_a_brand_string_uses_the_model() {
        let facts = machine_facts(&snap(&[
            ("hw.optional.arm64", "1"),
            ("hw.model", "Mac15,3"),
            ("hw.memsize", "8589934592"),
            ("kern.osproductversion", "14.6"),
        ]));
        assert_eq!(facts.chip, "Mac15,3");
        assert_eq!(facts.os_version, "macOS 14.6");
    }

    #[test]
    fn linux_proc_files_fill_the_same_facts() {
        let facts = machine_facts(&HostSnapshot {
            cpuinfo: "processor\t: 0\nmodel name\t: Intel(R) Core(TM) i7\n".into(),
            meminfo: "MemTotal:       16384000 kB\n".into(),
            os_release: "PRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\n".into(),
            ..HostSnapshot::default()
        });
        assert_eq!(facts.chip, "Intel(R) Core(TM) i7");
        assert_eq!(facts.memory_bytes, Some(16_384_000 * 1024));
        assert_eq!(facts.os_version, "Ubuntu 24.04.1 LTS");
    }

    #[test]
    fn empty_snapshot_is_unknown() {
        let facts = machine_facts(&HostSnapshot::default());
        assert_eq!(facts.chip, UNKNOWN);
        assert_eq!(facts.memory_bytes, None);
        assert_eq!(facts.memory_label, UNKNOWN);
        assert_eq!(facts.os_version, UNKNOWN);
    }

    #[test]
    fn ttft_adds_load_and_prompt_and_survives_one_missing_field() {
        assert_eq!(
            time_to_first_token_ns(Some(1_000_000_000), Some(500_000_000)),
            Some(1_500_000_000)
        );
        assert_eq!(time_to_first_token_ns(Some(20), None), Some(20));
        assert_eq!(time_to_first_token_ns(None, None), None);
        assert!((ns_to_ms(1_500_000_000.0) - 1500.0).abs() < 0.001);
    }

    #[test]
    fn a_database_from_before_this_migration_reads_unknown() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        crate::db::migrate_to(&conn, 14).unwrap();
        conn.execute(
            "INSERT INTO probe_sessions (id, title, models, created_at) VALUES ('s', 'Old', '[]', '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO probe_results (
                id, session_id, probe_id, category, model, score, passed, latency_ms,
                tokens_per_second, output, trace_id, detail, error
             ) VALUES ('r', 's', 'old.probe', 'latency', 'qwen', 1, 1, 10, NULL, 'ok', NULL, 'fine', NULL)",
            [],
        )
        .unwrap();
        crate::db::migrate(&conn).unwrap();
        let session = crate::probes::get_session(&conn, "s").unwrap();
        assert_eq!(session.results[0].repro.digest, UNKNOWN);
        assert_eq!(session.results[0].repro.ollama_version, UNKNOWN);
        assert_eq!(session.results[0].repro.chip, UNKNOWN);
        assert!(session.results[0].ttft_ns.is_none());
        assert!(session.results[0].vram_bytes.is_none());
    }

    #[test]
    fn missing_repro_json_reads_as_unknown() {
        let repro = repro_or_unknown(None);
        assert_eq!(repro.digest, UNKNOWN);
        assert_eq!(repro.ollama_version, UNKNOWN);
        assert_eq!(repro.chip, UNKNOWN);
        let partial = repro_or_unknown(Some(r#"{"digest":"sha256:abc"}"#.into()));
        assert_eq!(partial.digest, "sha256:abc");
        assert_eq!(partial.quantization, UNKNOWN);
    }

    #[tokio::test]
    async fn gather_reads_version_digest_quant_and_vram_from_a_fake_server() {
        let url = fake_ollama().await;
        let facts = gather_ollama(&url, "qwen2.5:7b").await;
        assert_eq!(facts.version.as_deref(), Some("0.5.4"));
        assert_eq!(facts.digest.as_deref(), Some("sha256:deadbeef"));
        assert_eq!(facts.quantization.as_deref(), Some("Q4_K_M"));
        assert_eq!(facts.vram_bytes, Some(4_700_000_000));

        let machine = machine_for_tests("Apple M3", 17_179_869_184, "macOS 15.2");
        let repro = assemble(
            &facts,
            &machine,
            Stamp {
                harness_variant: "probe".into(),
                harness_options: probe_options(4096),
                pack_name: "Built-in suite".into(),
                pack_version: "1.0.0".into(),
                probe_name: "Exact reply".into(),
            },
        );
        assert_eq!(repro.digest, "sha256:deadbeef");
        assert_eq!(repro.ollama_version, "0.5.4");
        assert_eq!(repro.chip, "Apple M3");
        assert_eq!(repro.memory_label, "16 GB");
        assert_eq!(repro.os_version, "macOS 15.2");
        assert_eq!(repro.pack_name, "Built-in suite");
        assert_eq!(repro.harness_variant, "probe");
    }

    #[tokio::test]
    async fn a_quiet_server_leaves_the_fields_unknown() {
        let url = fake_quiet().await;
        let facts = gather_ollama(&url, "missing").await;
        assert!(facts.version.is_none());
        assert!(facts.digest.is_none());
        assert!(facts.vram_bytes.is_none());
        let repro = assemble(
            &facts,
            &machine_facts(&HostSnapshot::default()),
            Stamp {
                harness_variant: "probe".into(),
                harness_options: json!({}),
                pack_name: String::new(),
                pack_version: String::new(),
                probe_name: String::new(),
            },
        );
        assert_eq!(repro.digest, UNKNOWN);
        assert_eq!(repro.ollama_version, UNKNOWN);
        assert_eq!(repro.pack_name, UNKNOWN);
    }

    async fn fake_ollama() -> String {
        let show = r#"{"digest":"sha256:deadbeef","details":{"quantization_level":"Q4_K_M","family":"qwen2","parameter_size":"7.6B"},"model_info":{}}"#;
        let ps = r#"{"models":[{"name":"qwen2.5:7b","size":4700000000,"size_vram":4700000000}]}"#;
        serve(move |path| {
            if path.contains("/api/version") {
                r#"{"version":"0.5.4"}"#.to_string()
            } else if path.contains("/api/show") {
                show.to_string()
            } else if path.contains("/api/ps") {
                ps.to_string()
            } else {
                "{}".to_string()
            }
        })
        .await
    }

    async fn fake_quiet() -> String {
        serve(|_path| "not-json".to_string()).await
    }

    async fn serve(body_for: impl Fn(&str) -> String + Send + Sync + 'static) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = vec![0u8; 8192];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.lines().next().unwrap_or("").to_string();
                let body = body_for(&path);
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });
        format!("http://{addr}")
    }
}
