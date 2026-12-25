//! What is known about each installed model, on every server: what it can take
//! in, how well it did real jobs, how fast it runs here, and whether it fits
//! and is loaded. [`auto`](crate::auto) chooses from these.
//!
//! Nothing here is remembered on its own. A card is put together from the
//! servers' lists, the job kits and the steps already run on this Mac.

use std::collections::HashSet;
use std::path::Path;
use std::sync::OnceLock;

use rusqlite::Connection;
use serde::Deserialize;

use crate::backend::{Away, ModelEntry, ModelList};
use crate::error::AppResult;
use crate::ollama::VramFit;
use crate::usage::Pace;

/// How a model did on one job kit.
#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    pub kit: String,
    pub jobs: u32,
    /// Share of the jobs it passed. One it passed only sometimes is half.
    pub rate: f64,
    /// A typical job, in seconds, when it was timed on a Mac like this one.
    pub seconds: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub key: String,
    pub name: String,
    pub server: String,
    pub bytes: u64,
    /// Billions of parameters, when the server says.
    pub params: Option<f64>,
    pub loaded: bool,
    pub fit: Option<VramFit>,
    /// `None` when nobody has looked yet.
    pub sees: Option<bool>,
    /// The longest prompt it takes, in tokens, when the server says.
    pub window: Option<u32>,
    pub scores: Vec<Score>,
    /// Whether it was made to call tools, when its server says.
    pub made_for_tools: Option<bool>,
    /// Share of tool calls it got right, measured more than once.
    pub tools: Option<f64>,
    pub pace: Pace,
    /// Set when using it would send the chat off this Mac.
    pub away: Option<Away>,
    /// Loaded, idle, and on a server that unloads a model when asked.
    pub yields: bool,
}

/// Sizes the models on this Mac against its memory. The size alone can be
/// wrong: a model that has run well here fits, though a bigger file than the
/// budget suggests it wouldn't. So does one that Outrein's own runs show working
/// on a Mac with no more `memory` than this. Leave that out when the person set
/// the budget, since it is their limit.
pub fn correct_fit(
    conn: &Connection,
    list: &mut ModelList,
    on_this_mac: &HashSet<String>,
    budget: Option<u64>,
    memory: Option<u64>,
) -> AppResult<()> {
    for m in &mut list.models {
        if !on_this_mac.contains(&m.backend_id) {
            continue;
        }
        if m.fit.is_none()
            && m.size > 0
            && let Some(budget) = budget.filter(|b| *b > 0)
        {
            m.fit = Some(crate::ollama::classify_fit(m.size, budget));
        }
        if m.fit == Some(VramFit::Spill)
            && (pace_of(conn, &m.key)?.runs_well()
                || ran_with(&m.name, m.quantization.as_deref(), memory))
        {
            m.fit = Some(VramFit::Tight);
        }
    }
    Ok(())
}

/// Older chats name an Ollama model without its server.
fn pace_of(conn: &Connection, key: &str) -> AppResult<Pace> {
    let found = crate::usage::pace(conn, key)?;
    match key.strip_prefix("ollama::") {
        Some(bare) if found.steps == 0 => crate::usage::pace(conn, bare),
        _ => Ok(found),
    }
}

pub fn build(conn: &Connection, data_dir: &Path, list: &ModelList) -> AppResult<Vec<Card>> {
    let tested = crate::kittest::results(data_dir)?.tested;
    list.models
        .iter()
        .filter(|m| crate::handoff::can_chat(m))
        .map(|m| {
            let tools = crate::tuning::tool_calls(conn, &m.key)?;
            Ok(Card {
                key: m.key.clone(),
                name: m.name.clone(),
                server: m.backend_id.clone(),
                bytes: m.size,
                params: m
                    .parameter_size
                    .as_deref()
                    .and_then(crate::handoff::billions),
                loaded: m.loaded,
                fit: m.fit,
                sees: m.capabilities.vision,
                window: m.capabilities.context_length,
                scores: scores(m, &tested),
                made_for_tools: m.capabilities.tools,
                tools: tools.solid().then(|| tools.rate()),
                pace: pace_of(conn, &m.key)?,
                away: m.away,
                yields: false,
            })
        })
        .collect()
}

/// This Mac's own tests first, then the runs that ship with Outrein.
fn scores(m: &ModelEntry, tested: &[crate::kittest::Tested]) -> Vec<Score> {
    let mut found: Vec<Score> = tested
        .iter()
        .filter(|t| t.model == m.key && t.finished && !t.outdated && t.jobs > 0)
        .map(|t| Score {
            kit: t.kit.clone(),
            jobs: t.jobs,
            rate: share(t.always, t.sometimes, t.jobs),
            seconds: Some(t.median_seconds),
        })
        .collect();
    let Some(run) = shipped_for(&m.name, m.quantization.as_deref()) else {
        return found;
    };
    let same_chip = run.mac.split(',').next().map(str::trim) == Some(chip());
    for (kit, s) in &run.kits {
        if s.jobs > 0 && !found.iter().any(|f| f.kit == *kit) {
            found.push(Score {
                kit: kit.clone(),
                jobs: s.jobs,
                rate: share(s.always, s.sometimes, s.jobs),
                seconds: same_chip.then_some(s.seconds),
            });
        }
    }
    found
}

fn share(always: u32, sometimes: u32, jobs: u32) -> f64 {
    (f64::from(always) + f64::from(sometimes) / 2.0) / f64::from(jobs)
}

fn machine() -> &'static crate::repro::MachineFacts {
    static MACHINE: OnceLock<crate::repro::MachineFacts> = OnceLock::new();
    MACHINE.get_or_init(crate::repro::current_machine)
}

fn chip() -> &'static str {
    &machine().chip
}

/// This Mac's memory, in bytes.
pub fn memory() -> Option<u64> {
    machine().memory_bytes
}

/// A run in `src/discover/kitScores.json`, which the Model hub shows too.
#[derive(Debug, Deserialize)]
struct Shipped {
    names: Vec<String>,
    quant: String,
    mac: String,
    kits: std::collections::BTreeMap<String, ShippedKit>,
}

#[derive(Debug, Deserialize)]
struct ShippedKit {
    jobs: u32,
    always: u32,
    sometimes: u32,
    seconds: f64,
}

fn shipped() -> &'static [Shipped] {
    static RUNS: OnceLock<Vec<Shipped>> = OnceLock::new();
    RUNS.get_or_init(|| {
        serde_json::from_str(include_str!("../../src/discover/kitScores.json")).unwrap_or_default()
    })
}

/// Names must match in full, so a finetune never borrows a score, and so must
/// the compression where the server gives it.
fn shipped_for(name: &str, quant: Option<&str>) -> Option<&'static Shipped> {
    let plain = plain_name(name);
    let quant = quant
        .map(str::to_string)
        .or_else(|| quant_in(name).map(str::to_uppercase));
    shipped().iter().find(|run| {
        run.names.iter().any(|n| plain_name(n) == plain)
            && quant
                .as_deref()
                .is_none_or(|q| q.eq_ignore_ascii_case(&run.quant))
    })
}

/// Whether a shipped run of the same weights was on a Mac with this little memory.
fn ran_with(name: &str, quant: Option<&str>, memory: Option<u64>) -> bool {
    let needed = shipped_for(name, quant)
        .and_then(|run| run.mac.split(',').nth(1)?.trim().strip_suffix(" GB"))
        .and_then(|gb| gb.parse::<u64>().ok());
    matches!((needed, memory), (Some(gb), Some(have)) if have >= gb << 30)
}

fn quant_pattern() -> &'static regex::Regex {
    static QUANT: OnceLock<regex::Regex> = OnceLock::new();
    QUANT.get_or_init(|| {
        regex::Regex::new(r"(?i)[-.](?:ud-)?(i?q\d+(?:_[a-z0-9]+)*)$").expect("a fixed pattern")
    })
}

fn quant_in(name: &str) -> Option<&str> {
    let found = quant_pattern().captures(name)?.get(1)?;
    Some(found.as_str())
}

/// A model's name without who packed it or how small, as `plainName` in
/// `src/discover/kitScores.ts` has it.
fn plain_name(name: &str) -> String {
    let base = name.rsplit("::").next().unwrap_or(name);
    let base = base.rsplit('/').next().unwrap_or(base).to_lowercase();
    let base = base.strip_suffix(":latest").unwrap_or(&base);
    let mut plain = base.replacen(':', "-", 1);
    for maker in ["qwen_", "meta-llama_", "meta_"] {
        if let Some(rest) = plain.strip_prefix(maker) {
            plain = rest.to_string();
            break;
        }
    }
    for end in ["-gguf", ".gguf"] {
        if let Some(rest) = plain.strip_suffix(end) {
            plain = rest.to_string();
        }
    }
    quant_pattern().replace(&plain, "").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::ollama::TurnStats;

    fn entry(server: &str, name: &str, size: u64, fit: Option<VramFit>) -> ModelEntry {
        ModelEntry {
            key: format!("{server}::{name}"),
            name: name.into(),
            backend_id: server.into(),
            backend_name: server.into(),
            size,
            parameter_size: None,
            quantization: None,
            loaded: false,
            size_vram: None,
            expires_at: None,
            fit,
            modified_at: None,
            family: None,
            capabilities: Default::default(),
            place: crate::place::Place::ThisMac,
            away: None,
            unattended: true,
            price: None,
        }
    }

    #[test]
    fn a_model_that_runs_well_fits_whatever_its_size() {
        const GB: u64 = 1_000_000_000;
        let conn = db::open_in_memory().unwrap();
        let good = TurnStats {
            eval_count: Some(480),
            eval_duration: Some(10_000_000_000),
            ..Default::default()
        };
        for _ in 0..3 {
            // Saved by an older version, without the server's name.
            crate::usage::record(&conn, "c", "qwen4:latest", &good, 1).unwrap();
        }
        let mut list = ModelList {
            models: vec![
                entry("ollama", "qwen4:latest", 36 * GB, Some(VramFit::Spill)),
                entry("ollama", "huge", 70 * GB, Some(VramFit::Spill)),
                entry("engine", "small", 5 * GB, None),
                entry("box", "elsewhere", 5 * GB, None),
                entry("omlx", "unsized", 0, None),
            ],
            unreachable: vec![],
            warnings: vec![],
        };
        let here = ["ollama", "engine", "omlx"].map(String::from).into();
        correct_fit(&conn, &mut list, &here, Some(34 * GB), None).unwrap();
        let fits: Vec<_> = list.models.iter().map(|m| m.fit).collect();
        assert_eq!(
            fits,
            [
                Some(VramFit::Tight),
                Some(VramFit::Spill),
                Some(VramFit::Fits),
                None,
                None
            ]
        );
    }

    #[test]
    fn a_big_model_we_ran_on_a_mac_like_this_fits() {
        const GB: u64 = 1_000_000_000;
        let conn = db::open_in_memory().unwrap();
        let here = ["ollama".to_string()].into();
        let fit = |memory: Option<u64>| {
            let mut list = ModelList {
                models: vec![entry("ollama", "qwen4:latest", 36 * GB, None)],
                unreachable: vec![],
                warnings: vec![],
            };
            correct_fit(&conn, &mut list, &here, Some(34 * GB), memory).unwrap();
            list.models[0].fit
        };
        assert_eq!(fit(Some(48 << 30)), Some(VramFit::Tight));
        assert_eq!(fit(Some(36 << 30)), Some(VramFit::Spill));
        assert_eq!(fit(None), Some(VramFit::Spill));
    }

    #[test]
    fn shipped_scores_go_to_the_same_weights_only() {
        for name in [
            "qwen3.5:9b",
            "Qwen3.5-9B-Q4_K_M",
            "hf.co/unsloth/Qwen3.5-9B-GGUF",
        ] {
            assert!(shipped_for(name, None).is_some(), "{name}");
        }
        assert!(shipped_for("qwen3.5:9b", Some("Q4_K_M")).is_some());
        assert!(shipped_for("qwen3.5:9b", Some("Q8_0")).is_none());
        assert!(shipped_for("Qwen3.5-9B-Q8_0", None).is_none());
        assert!(shipped_for("qwen3.5-9b-abliterated", None).is_none());
        let scores = scores(&entry("ollama", "qwen4:latest", 1, None), &[]);
        assert_eq!(scores.len(), 5);
        assert!(scores.iter().all(|s| s.jobs == 12 && s.rate > 0.5));
    }
}
