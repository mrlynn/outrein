//! The models Outrein recommends, and the proof that each one works.
//!
//! `llama/recommended.json` is the one list: the first run (`firstrun.rs`) and
//! the app (`src/ui/recommend.ts`) both read it. A model may only be in it
//! with a passing run of the starter gate (`kits/starter.toml`) on the engine
//! this build ships, in the context window the smallest Mac it is offered to
//! would get. A test holds the list to that, so a new model, a new llama.cpp or
//! a changed gate all need a fresh run. See docs/starter-models.md.

use std::sync::OnceLock;

use serde::Deserialize;

const LIST: &str = include_str!("../llama/recommended.json");
pub const GIB: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recommended {
    pub models: Vec<Model>,
    /// By memory, largest first.
    pub tiers: Vec<Tier>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    /// The Ollama name.
    pub name: String,
    pub label: String,
    pub repo: String,
    /// What the engine calls it.
    pub gguf: String,
    pub files: Vec<String>,
    pub bytes: u64,
    /// What it is good for, in one sentence.
    pub note: String,
    /// Only the test reads it: a build with a bad one never ships.
    #[cfg_attr(not(test), allow(dead_code))]
    pub proof: Option<Proof>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tier {
    pub min_gb: u64,
    pub pick: String,
    pub also: Vec<String>,
}

/// One run of the starter gate. `scripts/prove-starter.mjs` writes it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(test), allow(dead_code))]
pub struct Proof {
    /// The llama.cpp release it ran on.
    pub engine: String,
    /// The gate's hash, so a changed gate asks for a new run.
    pub gate: String,
    pub context: u32,
    pub jobs: u32,
    pub tries: u32,
    pub passed: u32,
    /// Jobs that failed more than one try.
    pub weak: Vec<String>,
}

pub fn list() -> &'static Recommended {
    static PARSED: OnceLock<Recommended> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(LIST).expect("llama/recommended.json"))
}

pub fn model(name: &str) -> &'static Model {
    list()
        .models
        .iter()
        .find(|m| m.name == name)
        .expect("a tier names a model in the list")
}

/// The tier for this much memory.
pub fn tier(ram: u64) -> &'static Tier {
    let tiers = &list().tiers;
    tiers
        .iter()
        .find(|t| ram >= t.min_gb * GIB)
        .unwrap_or(&tiers[tiers.len() - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Five tries of every job. Three missed a job that fails one time in four.
    const TRIES_PER_JOB: u32 = 5;
    /// Of a hundred tries, how many have to pass.
    const PASS_PERCENT: u32 = 90;

    /// Why this proof isn't good enough, or None.
    fn fault(proof: Option<&Proof>, needs_context: u32) -> Option<String> {
        let gate = crate::kits::starter().unwrap();
        let Some(p) = proof else {
            return Some("has never run the starter gate".into());
        };
        let engine = crate::llamaengine::llama_tag().unwrap();
        if p.engine != engine {
            return Some(format!(
                "ran on {}, but this build ships {engine}",
                p.engine
            ));
        }
        if p.gate != gate.hash {
            return Some("ran an older starter gate".into());
        }
        if p.context > needs_context {
            return Some(format!(
                "ran with {} tokens of context, but a Mac it is offered to gets {needs_context}",
                p.context
            ));
        }
        if p.jobs as usize != gate.jobs.len() || p.tries < p.jobs * TRIES_PER_JOB {
            return Some(format!("only {} tries of {} jobs", p.tries, p.jobs));
        }
        if !p.weak.is_empty() {
            return Some(format!("failed more than once at: {}", p.weak.join(", ")));
        }
        (p.passed * 100 < p.tries * PASS_PERCENT)
            .then(|| format!("passed only {} of {}", p.passed, p.tries))
    }

    #[test]
    fn every_recommended_model_passed_the_gate_on_this_engine() {
        let list = list();
        let mut wrong = Vec::new();
        for m in &list.models {
            let smallest = list
                .tiers
                .iter()
                .filter(|t| t.pick == m.name || t.also.contains(&m.name))
                .map(|t| t.min_gb)
                .min();
            let Some(smallest) = smallest else {
                wrong.push(format!("{} is in no tier", m.name));
                continue;
            };
            let context = crate::llamaengine::context_for_ram(Some(smallest * GIB));
            if let Some(why) = fault(m.proof.as_ref(), context) {
                wrong.push(format!("{} {why}", m.name));
            }
        }
        assert!(
            wrong.is_empty(),
            "\n{}\nRun the gate again: docs/starter-models.md",
            wrong.join("\n")
        );
    }

    #[test]
    fn a_weak_or_stale_proof_is_refused() {
        let good = Proof {
            engine: crate::llamaengine::llama_tag().unwrap(),
            gate: crate::kits::starter().unwrap().hash.clone(),
            context: 8192,
            jobs: 12,
            tries: 60,
            passed: 54,
            weak: vec![],
        };
        assert_eq!(fault(Some(&good), 8192), None);
        assert!(fault(None, 8192).is_some());
        for (bad, why) in [
            (
                Proof {
                    engine: "b1".into(),
                    ..good.clone()
                },
                "ships",
            ),
            (
                Proof {
                    gate: "x".into(),
                    ..good.clone()
                },
                "older",
            ),
            (
                Proof {
                    context: 32768,
                    ..good.clone()
                },
                "context",
            ),
            (
                Proof {
                    tries: 36,
                    passed: 36,
                    ..good.clone()
                },
                "only 36",
            ),
            (
                Proof {
                    passed: 53,
                    ..good.clone()
                },
                "only 53",
            ),
            (
                Proof {
                    weak: vec!["make-a-file".into()],
                    ..good.clone()
                },
                "make-a-file",
            ),
        ] {
            let fault = fault(Some(&bad), 8192).unwrap();
            assert!(fault.contains(why), "{fault}");
        }
    }

    #[test]
    fn tiers_run_from_large_to_small_and_name_listed_models() {
        let list = list();
        assert!(list.tiers.windows(2).all(|t| t[0].min_gb > t[1].min_gb));
        assert_eq!(list.tiers.last().unwrap().min_gb, 0);
        for t in &list.tiers {
            for name in std::iter::once(&t.pick).chain(&t.also) {
                let m = model(name);
                // Room for macOS, other apps and the model's own context.
                assert!(
                    t.min_gb == 0 || m.bytes * 115 / 100 <= t.min_gb * GIB * 7 / 10,
                    "{name} is too big for {} GB",
                    t.min_gb
                );
            }
        }
    }
}
