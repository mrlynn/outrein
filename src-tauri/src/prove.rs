//! Before-and-after proof that the adaptive harness helps, or that it does not.
//!
//! Each model runs the same probes and bench tasks twice: Baseline (adaptive
//! features off, the guard as it was before the PRD) and Adaptive (current
//! defaults). Scoring reuses Lab's mean, spread and within-noise rule. See
//! `docs/adaptive-harness/proof.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::AppState;
use crate::backend::ModelEntry;
use crate::error::{AppError, AppResult};
use crate::fitness::{self, Bench};
use crate::lab::{self, Variant};
use crate::ollama::VramFit;
use crate::probes::{self, Probe};
use crate::repro::{self, Repro};

/// Same starting seed the Lab uses, so a pair shares sampling noise.
pub const SEED_BASE: i64 = 10_001;
/// Installed models to try when none are named.
pub const MODEL_CAP: usize = 4;
pub const DEFAULT_REPEATS: u32 = 3;
pub const ARM_ENV: &str = "OUTREIN_PROVE_ARM";
pub const SEED_ENV: &str = "OUTREIN_PROVE_SEED";

const QUICK_PROBES: [&str; 8] = [
    "code.add",
    "code.sign",
    "tools.weather",
    "tools.add",
    "instruct.exact",
    "reason.product",
    "struct.person",
    "speed.count",
];

tokio::task_local! {
    static ARM: Arm;
    static SEED: i64;
}

/// Which harness a run uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Arm {
    Baseline,
    Adaptive,
}

impl Arm {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "baseline" => Some(Self::Baseline),
            "adaptive" => Some(Self::Adaptive),
            _ => None,
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Baseline => "baseline",
            Self::Adaptive => "adaptive",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Baseline => "Baseline",
            Self::Adaptive => "Adaptive",
        }
    }
}

/// The arm for this task, or for this process when a bench child inherited it.
pub fn current_arm() -> Option<Arm> {
    ARM.try_with(|arm| *arm)
        .ok()
        .or_else(|| std::env::var(ARM_ENV).ok().and_then(|raw| Arm::parse(&raw)))
}

pub fn baseline_arm() -> bool {
    current_arm() == Some(Arm::Baseline)
}

pub fn adaptive_arm() -> bool {
    current_arm() == Some(Arm::Adaptive)
}

/// The pre-PRD guard only counted the same call with the same result.
pub fn legacy_guard() -> bool {
    baseline_arm()
}

pub fn current_seed() -> Option<i64> {
    SEED.try_with(|seed| *seed).ok().or_else(|| {
        std::env::var(SEED_ENV)
            .ok()
            .and_then(|raw| raw.parse().ok())
    })
}

/// Runs `fut` as one arm, with the seed both arms of the pair share.
pub async fn scope<F: std::future::Future>(arm: Arm, seed: i64, fut: F) -> F::Output {
    ARM.scope(arm, SEED.scope(seed, fut)).await
}

/// Settings Baseline actually uses: no tuning, no self-check, no handoff.
pub fn baseline_active(
    conn: &rusqlite::Connection,
    model: &str,
) -> AppResult<crate::tuning::Active> {
    let tool_mode = crate::tuning::chosen_tool_mode(conn, model)?;
    let temperature = crate::db::get_setting(conn, &crate::context::temperature_key(model))
        .ok()
        .flatten()
        .and_then(|raw| raw.parse().ok());
    Ok(crate::tuning::Active {
        tool_mode,
        short_prompt: false,
        fewer_tools: false,
        history: None,
        temperature,
        self_check: false,
        handoff: false,
    })
}

/// What each arm turns on. Used by tests and written into the evidence file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArmConfig {
    pub arm: Arm,
    pub auto_tuning: bool,
    pub legacy_guard: bool,
    pub self_check: bool,
    pub handoff: bool,
    pub learned_suggestions: bool,
}

pub fn arm_config(arm: Arm, adaptive: crate::tuning::Active) -> ArmConfig {
    match arm {
        Arm::Baseline => ArmConfig {
            arm,
            auto_tuning: false,
            legacy_guard: true,
            self_check: false,
            handoff: false,
            learned_suggestions: false,
        },
        Arm::Adaptive => ArmConfig {
            arm,
            auto_tuning: true,
            legacy_guard: false,
            self_check: adaptive.self_check,
            handoff: adaptive.handoff,
            learned_suggestions: false,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Suite {
    Quick,
    Full,
}

impl Suite {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "quick" => Some(Self::Quick),
            "full" => Some(Self::Full),
            _ => None,
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Quick => "quick",
            Self::Full => "full",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProveSpec {
    pub models: Vec<String>,
    pub repeats: u32,
    pub suite: Suite,
    pub out: PathBuf,
    pub resume: bool,
    /// Skip the bench. Used by the tiny-model end-to-end test.
    pub skip_bench: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trial {
    pub model: String,
    pub arm: Arm,
    pub kind: String,
    pub id: String,
    pub title: String,
    pub category: String,
    pub repetition: u32,
    pub passed: bool,
    pub looping: bool,
    pub repairs: u32,
    pub seconds: f64,
    pub prompt_tokens: u64,
    pub reply_tokens: u64,
    pub handoff_offered: bool,
    #[serde(default)]
    pub held_out: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryCompare {
    pub category: String,
    pub label: String,
    pub baseline: Vec<f64>,
    pub adaptive: Vec<f64>,
    pub mean_baseline: f64,
    pub mean_adaptive: f64,
    pub spread_baseline: Option<f64>,
    pub spread_adaptive: Option<f64>,
    pub within_noise: bool,
    pub noise: String,
    pub verdict: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelReport {
    pub model: String,
    pub skipped: Option<String>,
    pub verdict: String,
    pub categories: Vec<CategoryCompare>,
    pub looping_baseline: u32,
    pub looping_adaptive: u32,
    pub repairs_baseline: u32,
    pub repairs_adaptive: u32,
    pub seconds_baseline: f64,
    pub seconds_adaptive: f64,
    pub tokens_baseline: u64,
    pub tokens_adaptive: u64,
    pub handoffs_baseline: u32,
    pub handoffs_adaptive: u32,
    pub held_out_baseline: Option<(u32, u32)>,
    pub held_out_adaptive: Option<(u32, u32)>,
    pub arms: Vec<ArmConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProveReport {
    pub schema: u32,
    pub suite: Suite,
    pub repeats: u32,
    pub started_at: String,
    pub finished_at: String,
    pub cancelled: bool,
    pub repro: Repro,
    pub models: Vec<ModelReport>,
    pub trials: Vec<Trial>,
    pub skipped: Vec<SkippedModel>,
    pub markdown: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedModel {
    pub model: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
#[allow(clippy::large_enum_variant)]
pub enum ProveEvent {
    Started {
        total: u32,
        models: Vec<String>,
        suite: Suite,
        repeats: u32,
        out: String,
    },
    Progress {
        done: u32,
        total: u32,
        model: String,
        arm: Arm,
        task: String,
        repetition: u32,
    },
    ModelFinished {
        report: ModelReport,
    },
    Finished {
        report: ProveReport,
    },
}

/// Plain sentence for one category, never stronger than the noise rule.
pub fn category_verdict(label: &str, mean_base: f64, mean_adapt: f64, within: bool) -> String {
    if within {
        return "No clear difference".into();
    }
    if mean_adapt > mean_base {
        format!(
            "Adaptive passed more {} tasks; the difference is bigger than the noise",
            label.to_lowercase()
        )
    } else {
        format!("Adaptive did worse on {}", label.to_lowercase())
    }
}

/// Lead sentence for one model, from the category rows.
pub fn model_verdict(categories: &[CategoryCompare]) -> String {
    let clear: Vec<&CategoryCompare> = categories.iter().filter(|row| !row.within_noise).collect();
    if clear.is_empty() {
        return "No clear difference".into();
    }
    let worse: Vec<&CategoryCompare> = clear
        .iter()
        .copied()
        .filter(|row| row.mean_adaptive < row.mean_baseline)
        .collect();
    let better: Vec<&CategoryCompare> = clear
        .iter()
        .copied()
        .filter(|row| row.mean_adaptive > row.mean_baseline)
        .collect();
    if !worse.is_empty() && better.is_empty() {
        if worse.len() == 1 {
            return worse[0].verdict.clone();
        }
        let names: Vec<&str> = worse.iter().map(|row| row.label.as_str()).collect();
        return format!("Adaptive did worse on {}", join_and(&names));
    }
    if !better.is_empty() && worse.is_empty() {
        if better.len() == 1 {
            return better[0].verdict.clone();
        }
        return "Adaptive passed more tasks; the difference is bigger than the noise".into();
    }
    format!(
        "{}. {}",
        better
            .first()
            .map(|row| row.verdict.as_str())
            .unwrap_or("Adaptive passed more tasks"),
        worse
            .first()
            .map(|row| row.verdict.as_str())
            .unwrap_or("Adaptive did worse on some tasks")
    )
}

fn join_and(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_string(),
        [a, b] => format!("{a} and {b}"),
        _ => {
            let (last, rest) = names.split_last().unwrap();
            format!("{} and {last}", rest.join(", "))
        }
    }
}

pub fn compare_category(
    category: &str,
    label: &str,
    baseline: &[f64],
    adaptive: &[f64],
) -> CategoryCompare {
    let (within, noise) = lab::within_noise(baseline, adaptive);
    let left = lab::summarize(baseline);
    let right = lab::summarize(adaptive);
    CategoryCompare {
        category: category.into(),
        label: label.into(),
        baseline: baseline.to_vec(),
        adaptive: adaptive.to_vec(),
        mean_baseline: left.mean,
        mean_adaptive: right.mean,
        spread_baseline: left.spread,
        spread_adaptive: right.spread,
        within_noise: within,
        noise: noise.into(),
        verdict: category_verdict(label, left.mean, right.mean, within),
    }
}

/// Word for a pass share, so the reader is not asked to compare percents.
pub fn pass_word(rate: f64) -> &'static str {
    if rate >= 0.85 {
        "most"
    } else if rate >= 0.55 {
        "about half"
    } else if rate >= 0.25 {
        "some"
    } else if rate > 0.0 {
        "few"
    } else {
        "none"
    }
}

pub fn bar_words(rate: f64) -> String {
    let filled = ((rate.clamp(0.0, 1.0) * 8.0).round() as usize).min(8);
    format!("{}{}", "█".repeat(filled), "░".repeat(8 - filled))
}

/// Models that can chat and fit in memory, capped.
pub fn pick_models(list: &[ModelEntry], named: &[String]) -> (Vec<ModelEntry>, Vec<SkippedModel>) {
    let mut skipped = Vec::new();
    let mut picked = Vec::new();
    let wanted: Vec<&ModelEntry> = if named.is_empty() {
        list.iter().collect()
    } else {
        named
            .iter()
            .filter_map(|key| {
                let found = list
                    .iter()
                    .find(|model| model.key == *key || model.name == *key);
                if found.is_none() {
                    skipped.push(SkippedModel {
                        model: key.clone(),
                        reason: "not installed".into(),
                    });
                }
                found
            })
            .collect()
    };
    for model in wanted {
        if model.capabilities.embeddings == Some(true) || model.capabilities.chat == Some(false) {
            skipped.push(SkippedModel {
                model: model.key.clone(),
                reason: "not a chat model".into(),
            });
            continue;
        }
        if model.fit == Some(VramFit::Spill) {
            skipped.push(SkippedModel {
                model: model.key.clone(),
                reason: "does not fit in memory".into(),
            });
            continue;
        }
        picked.push(model.clone());
        if named.is_empty() && picked.len() >= MODEL_CAP {
            break;
        }
    }
    (picked, skipped)
}

pub fn probe_ids(suite: Suite, available: &[Probe]) -> Vec<String> {
    let ids: BTreeSet<&str> = available.iter().map(|probe| probe.id.as_str()).collect();
    match suite {
        Suite::Quick => QUICK_PROBES
            .iter()
            .filter(|id| ids.contains(*id))
            .map(|id| (*id).to_string())
            .collect(),
        Suite::Full => available
            .iter()
            .filter(|probe| probe.category != "vision" && !probe.category.starts_with("computer"))
            .map(|probe| probe.id.clone())
            .collect(),
    }
}

pub fn bench_tasks(suite: Suite) -> Vec<String> {
    match suite {
        Suite::Quick => fitness::SMOKE_TASKS
            .iter()
            .map(|id| (*id).to_string())
            .collect(),
        Suite::Full => Vec::new(),
    }
}

fn progress_path(out: &Path) -> PathBuf {
    out.join("progress.json")
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    spec_key: String,
    done: Vec<String>,
    trials: Vec<Trial>,
}

fn trial_key(model: &str, arm: Arm, kind: &str, id: &str, repetition: u32) -> String {
    format!("{model}|{}|{kind}|{id}|{repetition}", arm.token())
}

fn spec_key(spec: &ProveSpec, models: &[String]) -> String {
    format!(
        "{}|{}|{}|{}",
        spec.suite.token(),
        spec.repeats,
        models.join(","),
        spec.out.display()
    )
}

fn load_progress(out: &Path) -> Progress {
    std::fs::read_to_string(progress_path(out))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_progress(out: &Path, progress: &Progress) -> AppResult<()> {
    std::fs::create_dir_all(out).map_err(|e| AppError::Other(e.to_string()))?;
    std::fs::write(
        progress_path(out),
        serde_json::to_string_pretty(progress).unwrap_or_else(|_| "{}".into()),
    )
    .map_err(|e| AppError::Other(e.to_string()))
}

fn variant_for(state: &AppState, model: &str, arm: Arm, seed: i64) -> AppResult<Variant> {
    let active = {
        let conn = state.db.lock().unwrap();
        match arm {
            Arm::Baseline => baseline_active(&conn, model)?,
            Arm::Adaptive => crate::tuning::active(&conn, model)?,
        }
    };
    let tool_mode = match active.tool_mode {
        crate::agent::ToolMode::Prompt => "prompt",
        crate::agent::ToolMode::Native | crate::agent::ToolMode::Auto => "native",
    };
    Ok(Variant {
        tool_mode: tool_mode.into(),
        temperature: active.temperature.unwrap_or(0.0),
        seed: Some(seed),
        think: Some(false),
        ..Variant::default()
    })
}

/// Runs the comparison. `cancel` is polled between trials. `on_event` may be empty.
pub async fn run(
    state: &AppState,
    spec: ProveSpec,
    cancel: Arc<AtomicBool>,
    mut on_event: impl FnMut(ProveEvent),
) -> AppResult<ProveReport> {
    let started_at = chrono::Utc::now().to_rfc3339();
    std::fs::create_dir_all(&spec.out).map_err(|e| AppError::Other(e.to_string()))?;
    let listing = crate::models_with_runtime(state).await?;
    let (picked, mut skipped) = pick_models(&listing.models, &spec.models);
    if picked.is_empty() {
        return Err(AppError::Other(
            "no installed chat model fits in memory; pass --models or pull a smaller one".into(),
        ));
    }
    let model_keys: Vec<String> = picked.iter().map(|model| model.key.clone()).collect();
    let probes = probes::bundled().map_err(AppError::Other)?;
    let probe_ids = probe_ids(spec.suite, &probes);
    let probes: Vec<Probe> = probe_ids
        .iter()
        .filter_map(|id| probes.iter().find(|probe| &probe.id == id).cloned())
        .collect();
    let repeats = spec.repeats.clamp(1, 20);
    let bench_ids = bench_tasks(spec.suite);
    let bench = if spec.skip_bench {
        None
    } else {
        Bench::find(
            std::env::current_dir().ok().as_deref(),
            std::env::var_os("OUTREIN_BENCH_HELD_OUT").map(PathBuf::from),
        )
        .ok()
    };
    let held_out =
        spec.suite == Suite::Full && bench.as_ref().and_then(|b| b.held_out.as_ref()).is_some();

    let per_model = (probes.len() as u32 + if bench.is_some() { 1 } else { 0 }) * repeats * 2;
    let total = per_model * model_keys.len() as u32;
    let listed = crate::activity::begin(crate::activity::Kind::Prove, "Before and after")
        .stop_flag(cancel.clone());
    let mut on_event = |event: ProveEvent| {
        if let ProveEvent::Progress {
            done,
            total,
            model,
            task,
            ..
        } = &event
        {
            listed.on_model(model);
            listed.detail(task);
            listed.progress(u64::from(*done), u64::from(*total));
        }
        on_event(event);
    };
    on_event(ProveEvent::Started {
        total,
        models: model_keys.clone(),
        suite: spec.suite,
        repeats,
        out: spec.out.display().to_string(),
    });

    let key = spec_key(&spec, &model_keys);
    let mut progress = if spec.resume {
        let loaded = load_progress(&spec.out);
        if loaded.spec_key == key {
            loaded
        } else {
            Progress {
                spec_key: key.clone(),
                ..Progress::default()
            }
        }
    } else {
        Progress {
            spec_key: key.clone(),
            ..Progress::default()
        }
    };

    let mut done = progress.trials.len() as u32;
    let bin = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("outrein"));

    for model in &picked {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        let (client, model_name) = state.client_for(&model.key)?;
        for repetition in 1..=repeats {
            let seed = SEED_BASE.saturating_add(i64::from(repetition));
            for arm in [Arm::Baseline, Arm::Adaptive] {
                if cancel.load(Ordering::SeqCst) {
                    break;
                }
                for probe in &probes {
                    let id = trial_key(&model.key, arm, "probe", &probe.id, repetition);
                    if progress.done.iter().any(|seen| seen == &id) {
                        continue;
                    }
                    on_event(ProveEvent::Progress {
                        done,
                        total,
                        model: model.key.clone(),
                        arm,
                        task: format!("{} · {}", arm.label(), probe.title),
                        repetition,
                    });
                    let variant = variant_for(state, &model.key, arm, seed)?;
                    let started = Instant::now();
                    let draft = scope(arm, seed, async {
                        lab::run_trial(lab::TrialInput {
                            client: &client,
                            model_name: &model_name,
                            model_key: &model.key,
                            probe,
                            variant_label: arm.token(),
                            variant: &variant,
                            repetition,
                            seed_is_dial: false,
                            logprobs: false,
                        })
                        .await
                    })
                    .await;
                    let trial = Trial {
                        model: model.key.clone(),
                        arm,
                        kind: "probe".into(),
                        id: probe.id.clone(),
                        title: probe.title.clone(),
                        category: probe.category.clone(),
                        repetition,
                        passed: draft.passed,
                        looping: false,
                        repairs: draft
                            .repair_rate
                            .map(|rate| (rate * 100.0).round() as u32)
                            .unwrap_or(0),
                        seconds: started.elapsed().as_secs_f64(),
                        prompt_tokens: draft.prompt_tokens.unwrap_or(0),
                        reply_tokens: 0,
                        handoff_offered: false,
                        held_out: false,
                    };
                    progress.done.push(id);
                    progress.trials.push(trial);
                    save_progress(&spec.out, &progress)?;
                    done += 1;
                }

                if let Some(bench) = &bench {
                    let bench_key = trial_key(&model.key, arm, "bench", "suite", repetition);
                    if !progress.done.iter().any(|seen| seen == &bench_key) {
                        on_event(ProveEvent::Progress {
                            done,
                            total,
                            model: model.key.clone(),
                            arm,
                            task: "bench tasks".into(),
                            repetition,
                        });
                        let bench = bench.clone();
                        let bin = bin.clone();
                        let model_key = model.key.clone();
                        let suite = spec.suite;
                        let bench_ids = bench_ids.clone();
                        let out = spec.out.clone();
                        let cancel_flag = cancel.clone();
                        let rows = tokio::task::spawn_blocking(move || {
                            run_bench_arm(BenchArm {
                                bench: &bench,
                                bin: &bin,
                                model: &model_key,
                                arm,
                                seed,
                                suite,
                                tasks: &bench_ids,
                                held_out,
                                out: &out,
                                repetition,
                                cancel: &cancel_flag,
                            })
                        })
                        .await
                        .map_err(|e| AppError::Other(e.to_string()))?;
                        match rows {
                            Ok(rows) => progress.trials.extend(rows),
                            Err(_) if cancel.load(Ordering::SeqCst) => break,
                            Err(err) => return Err(err),
                        }
                        progress.done.push(bench_key);
                        save_progress(&spec.out, &progress)?;
                        done += 1;
                    }
                }
            }
        }
    }

    let cancelled = cancel.load(Ordering::SeqCst);
    let machine = repro::current_machine();
    let repro = Repro {
        harness_variant: "prove".into(),
        chip: machine.chip,
        memory_bytes: machine.memory_bytes,
        memory_label: machine.memory_label,
        os_version: machine.os_version,
        ..Repro::unknown()
    };
    let mut reports = Vec::new();
    for model in &model_keys {
        let report = report_for(state, model, &progress.trials)?;
        on_event(ProveEvent::ModelFinished {
            report: report.clone(),
        });
        reports.push(report);
    }
    skipped.extend(reports.iter().filter_map(|report| {
        report.skipped.as_ref().map(|reason| SkippedModel {
            model: report.model.clone(),
            reason: reason.clone(),
        })
    }));
    let finished_at = chrono::Utc::now().to_rfc3339();
    let mut report = ProveReport {
        schema: 1,
        suite: spec.suite,
        repeats,
        started_at,
        finished_at,
        cancelled,
        repro,
        models: reports,
        trials: progress.trials,
        skipped,
        markdown: String::new(),
    };
    report.markdown = render_markdown(&report);
    write_outputs(&spec.out, &report)?;
    on_event(ProveEvent::Finished {
        report: report.clone(),
    });
    Ok(report)
}

struct BenchArm<'a> {
    bench: &'a Bench,
    bin: &'a Path,
    model: &'a str,
    arm: Arm,
    seed: i64,
    suite: Suite,
    tasks: &'a [String],
    held_out: bool,
    out: &'a Path,
    repetition: u32,
    cancel: &'a AtomicBool,
}

fn run_bench_arm(req: BenchArm<'_>) -> AppResult<Vec<Trial>> {
    let BenchArm {
        bench,
        bin,
        model,
        arm,
        seed,
        suite,
        tasks,
        held_out,
        out,
        repetition,
        cancel,
    } = req;
    let dir = out.join(format!(
        "bench-{}-{}-{}",
        arm.token(),
        model.replace([':', '/'], "_"),
        repetition
    ));
    let mut cmd = std::process::Command::new(&bench.node);
    if let Some(path) = &bench.path {
        cmd.env("PATH", path);
    }
    cmd.arg(bench.dir.join("run.mjs"))
        .arg("--bin")
        .arg(bin)
        .arg("-m")
        .arg(model)
        .arg("--repeat")
        .arg("1")
        .arg("--out")
        .arg(&dir)
        .env(ARM_ENV, arm.token())
        .env(SEED_ENV, seed.to_string())
        .env_remove("OUTREIN_BENCH_HELD_OUT");
    for task in tasks {
        cmd.arg("-t").arg(task);
    }
    if held_out
        && suite == Suite::Full
        && let Some(folder) = &bench.held_out
    {
        cmd.arg("--held-out").arg(folder);
    }
    cmd.stdout(std::process::Stdio::null());
    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::Other(format!("could not start the bench: {e}")))?;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(AppError::Other("cancelled".into()));
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    };
    let text = std::fs::read_to_string(dir.join("results.json")).map_err(|_| {
        AppError::Other(format!(
            "the bench wrote no results (exit {})",
            status.code().unwrap_or(-1)
        ))
    })?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|e| AppError::Other(format!("bench results can't be read: {e}")))?;
    let mut trials = Vec::new();
    if let Some(rows) = value["results"].as_array() {
        for row in rows {
            let held = row["heldOut"].as_bool().unwrap_or(false);
            let task = if held {
                "held-out".into()
            } else {
                row["task"].as_str().unwrap_or("task").to_string()
            };
            trials.push(Trial {
                model: model.into(),
                arm,
                kind: "bench".into(),
                id: task.clone(),
                title: if held { "Held-out task".into() } else { task },
                category: "bench".into(),
                repetition,
                passed: row["pass"].as_bool().unwrap_or(false),
                looping: row["looping"].as_bool().unwrap_or(false),
                repairs: row["failedToolCalls"].as_u64().unwrap_or(0) as u32,
                seconds: row["seconds"].as_f64().unwrap_or(0.0),
                prompt_tokens: row["promptTokens"].as_u64().unwrap_or(0),
                reply_tokens: row["replyTokens"].as_u64().unwrap_or(0),
                handoff_offered: row["handoffOffered"].as_bool().unwrap_or(false)
                    || row.get("handoff").is_some_and(|h| !h.is_null()),
                held_out: held,
            });
        }
    }
    Ok(trials)
}

fn report_for(state: &AppState, model: &str, trials: &[Trial]) -> AppResult<ModelReport> {
    let mine: Vec<&Trial> = trials.iter().filter(|trial| trial.model == model).collect();
    let mut categories = Vec::new();
    let mut seen = Vec::new();
    for trial in &mine {
        if trial.held_out {
            continue;
        }
        if !seen.contains(&trial.category) {
            seen.push(trial.category.clone());
        }
    }
    for category in &seen {
        let label = if category == "bench" {
            "Bench".into()
        } else {
            probes::category_label(category)
        };
        let baseline = pass_rates(&mine, Arm::Baseline, category);
        let adaptive = pass_rates(&mine, Arm::Adaptive, category);
        categories.push(compare_category(category, &label, &baseline, &adaptive));
    }
    let adaptive = {
        let conn = state.db.lock().unwrap();
        crate::tuning::active(&conn, model)?
    };
    let held = |arm: Arm| {
        let rows: Vec<&&Trial> = mine
            .iter()
            .filter(|trial| trial.arm == arm && trial.held_out)
            .collect();
        if rows.is_empty() {
            None
        } else {
            Some((
                rows.iter().filter(|trial| trial.passed).count() as u32,
                rows.len() as u32,
            ))
        }
    };
    Ok(ModelReport {
        model: model.into(),
        skipped: None,
        verdict: model_verdict(&categories),
        looping_baseline: mine
            .iter()
            .filter(|trial| trial.arm == Arm::Baseline && trial.looping)
            .count() as u32,
        looping_adaptive: mine
            .iter()
            .filter(|trial| trial.arm == Arm::Adaptive && trial.looping)
            .count() as u32,
        repairs_baseline: mine
            .iter()
            .filter(|trial| trial.arm == Arm::Baseline)
            .map(|trial| trial.repairs)
            .sum(),
        repairs_adaptive: mine
            .iter()
            .filter(|trial| trial.arm == Arm::Adaptive)
            .map(|trial| trial.repairs)
            .sum(),
        seconds_baseline: mine
            .iter()
            .filter(|trial| trial.arm == Arm::Baseline)
            .map(|trial| trial.seconds)
            .sum(),
        seconds_adaptive: mine
            .iter()
            .filter(|trial| trial.arm == Arm::Adaptive)
            .map(|trial| trial.seconds)
            .sum(),
        tokens_baseline: mine
            .iter()
            .filter(|trial| trial.arm == Arm::Baseline)
            .map(|trial| trial.prompt_tokens + trial.reply_tokens)
            .sum(),
        tokens_adaptive: mine
            .iter()
            .filter(|trial| trial.arm == Arm::Adaptive)
            .map(|trial| trial.prompt_tokens + trial.reply_tokens)
            .sum(),
        handoffs_baseline: mine
            .iter()
            .filter(|trial| trial.arm == Arm::Baseline && trial.handoff_offered)
            .count() as u32,
        handoffs_adaptive: mine
            .iter()
            .filter(|trial| trial.arm == Arm::Adaptive && trial.handoff_offered)
            .count() as u32,
        held_out_baseline: held(Arm::Baseline),
        held_out_adaptive: held(Arm::Adaptive),
        arms: vec![
            arm_config(Arm::Baseline, adaptive),
            arm_config(Arm::Adaptive, adaptive),
        ],
        categories,
    })
}

/// One pass rate per repetition, so Lab's spread is over repeats, not probes.
fn pass_rates(trials: &[&Trial], arm: Arm, category: &str) -> Vec<f64> {
    let mut by_rep: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
    for trial in trials {
        if trial.arm != arm || trial.category != category || trial.held_out {
            continue;
        }
        let slot = by_rep.entry(trial.repetition).or_insert((0, 0));
        slot.1 += 1;
        if trial.passed {
            slot.0 += 1;
        }
    }
    by_rep
        .into_values()
        .filter(|(_, n)| *n > 0)
        .map(|(passed, n)| f64::from(passed) / f64::from(n))
        .collect()
}

pub fn render_markdown(report: &ProveReport) -> String {
    let mut lines = Vec::new();
    lines.push("# Before and after".into());
    lines.push(String::new());
    lines.push(
        "Each model ran the same tasks twice: Baseline, with the adaptive harness off, and Adaptive, with today's defaults. A gap that sits inside the noise is called no clear difference.".into(),
    );
    lines.push(String::new());
    lines.push(format!(
        "This machine: {}, {}, {}.",
        report.repro.chip, report.repro.memory_label, report.repro.os_version
    ));
    lines.push(format!(
        "Suite: {}. Repeats: {}.",
        report.suite.token(),
        report.repeats
    ));
    if report.cancelled {
        lines.push(
            "This run was stopped early. The verdicts below use only the trials that finished."
                .into(),
        );
    }
    lines.push(String::new());
    if !report.skipped.is_empty() {
        lines.push("## Left out".into());
        lines.push(String::new());
        for skip in &report.skipped {
            lines.push(format!("- {}: {}", skip.model, skip.reason));
        }
        lines.push(String::new());
    }
    for model in &report.models {
        lines.push(format!("## {}", model.model));
        lines.push(String::new());
        lines.push(model.verdict.clone());
        lines.push(String::new());
        for row in &model.categories {
            lines.push(format!("### {}", row.label));
            lines.push(String::new());
            lines.push(row.verdict.clone());
            lines.push(String::new());
            lines.push(format!(
                "- Baseline: {} passed  {}",
                pass_word(row.mean_baseline),
                bar_words(row.mean_baseline)
            ));
            lines.push(format!(
                "- Adaptive: {} passed  {}",
                pass_word(row.mean_adaptive),
                bar_words(row.mean_adaptive)
            ));
            lines.push(String::new());
        }
        lines.push("### Other counts".into());
        lines.push(String::new());
        lines.push(format!(
            "- Stuck turns stopped: Baseline {}, Adaptive {}",
            count_word(model.looping_baseline),
            count_word(model.looping_adaptive)
        ));
        lines.push(format!(
            "- Tool calls that needed a repair: Baseline {}, Adaptive {}",
            count_word(model.repairs_baseline),
            count_word(model.repairs_adaptive)
        ));
        lines.push(format!(
            "- Handoffs offered: Baseline {}, Adaptive {}",
            count_word(model.handoffs_baseline),
            count_word(model.handoffs_adaptive)
        ));
        lines.push(format!(
            "- Time: Baseline {}, Adaptive {}",
            time_word(model.seconds_baseline),
            time_word(model.seconds_adaptive)
        ));
        lines.push(format!(
            "- Tokens: Baseline {}, Adaptive {}",
            token_word(model.tokens_baseline),
            token_word(model.tokens_adaptive)
        ));
        if let (Some((bp, bn)), Some((ap, an))) = (model.held_out_baseline, model.held_out_adaptive)
        {
            lines.push(format!(
                "- Held-out tasks stayed unnamed. Baseline passed {} of {}; Adaptive passed {} of {}.",
                bp, bn, ap, an
            ));
        }
        lines.push(String::new());
        lines.push("The numbers behind the words are in the evidence file.".into());
        lines.push(String::new());
    }
    lines.join("\n")
}

fn count_word(n: u32) -> String {
    match n {
        0 => "none".into(),
        1 => "once".into(),
        2 => "twice".into(),
        n if n < 6 => format!("{n} times"),
        n => format!("{n} times"),
    }
}

fn time_word(seconds: f64) -> String {
    if seconds < 1.0 {
        "under a second".into()
    } else if seconds < 90.0 {
        format!("about {} seconds", seconds.round() as u64)
    } else {
        format!("about {} minutes", (seconds / 60.0).round() as u64)
    }
}

fn token_word(n: u64) -> String {
    if n == 0 {
        "none recorded".into()
    } else if n < 1000 {
        format!("about {n}")
    } else {
        format!("about {} thousand", ((n as f64) / 1000.0).round() as u64)
    }
}

pub fn write_outputs(out: &Path, report: &ProveReport) -> AppResult<()> {
    std::fs::create_dir_all(out).map_err(|e| AppError::Other(e.to_string()))?;
    std::fs::write(out.join("report.md"), &report.markdown)
        .map_err(|e| AppError::Other(e.to_string()))?;
    let mut evidence = report.clone();
    evidence.markdown.clear();
    std::fs::write(
        out.join("evidence.json"),
        serde_json::to_string_pretty(&evidence).unwrap_or_else(|_| "{}".into()),
    )
    .map_err(|e| AppError::Other(e.to_string()))?;
    Ok(())
}

pub fn card_from_report(report: &ProveReport) -> crate::cards::ExperimentCard {
    let verdict = report
        .models
        .first()
        .map(|model| model.verdict.clone())
        .unwrap_or_else(|| "No clear difference".into());
    let mut points = Vec::new();
    let mut chart = Vec::new();
    for model in &report.models {
        for row in &model.categories {
            points.push(crate::cards::ScorePoint {
                probe_id: format!("{}:{}", model.model, row.category),
                label: format!("{} · {}", model.model, row.label),
                model: model.model.clone(),
                score: row.mean_adaptive,
                passed: !row.within_noise && row.mean_adaptive > row.mean_baseline,
            });
            chart.push(crate::cards::ChartBar {
                label: format!("{} baseline", row.label),
                model: model.model.clone(),
                value: row.mean_baseline,
            });
            chart.push(crate::cards::ChartBar {
                label: format!("{} adaptive", row.label),
                model: model.model.clone(),
                value: row.mean_adaptive,
            });
        }
    }
    if points.is_empty() {
        points.push(crate::cards::ScorePoint {
            probe_id: "none".into(),
            label: "No finished trials".into(),
            model: "none".into(),
            score: 0.0,
            passed: false,
        });
    }
    crate::cards::ExperimentCard {
        schema: crate::cards::CARD_SCHEMA,
        id: uuid::Uuid::new_v4().to_string(),
        kind: crate::cards::CardKind::Prove,
        title: "Before and after".into(),
        question: "Does the adaptive harness help on this Mac?".into(),
        created_at: report.finished_at.clone(),
        dials: vec![
            crate::cards::CardDial {
                name: "Suite".into(),
                value: report.suite.token().into(),
            },
            crate::cards::CardDial {
                name: "Repeats".into(),
                value: report.repeats.to_string(),
            },
        ],
        verdict,
        chart,
        repro: report.repro.clone(),
        models: report
            .models
            .iter()
            .map(|model| crate::cards::CardModel {
                model: model.model.clone(),
                digest: report.repro.digest.clone(),
                quantization: report.repro.quantization.clone(),
            })
            .collect(),
        points,
        rerun: crate::cards::RerunRecipe::Prove {
            models: report
                .models
                .iter()
                .map(|model| model.model.clone())
                .collect(),
            suite: report.suite.token().into(),
            repetitions: report.repeats,
        },
        note: crate::cards::SIMILAR_NOTE.into(),
        fingerprints: None,
        estimate: None,
    }
}

pub fn load_report(out: &Path) -> AppResult<ProveReport> {
    let evidence = std::fs::read_to_string(out.join("evidence.json"))
        .map_err(|e| AppError::Other(format!("could not read the evidence file: {e}")))?;
    let mut report: ProveReport = serde_json::from_str(&evidence)
        .map_err(|e| AppError::Other(format!("evidence file can't be read: {e}")))?;
    if report.markdown.is_empty() {
        report.markdown = std::fs::read_to_string(out.join("report.md")).unwrap_or_default();
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::tuning::{self, DialId};

    #[test]
    fn baseline_turns_every_adaptive_feature_off() {
        let conn = db::open_in_memory().unwrap();
        measure_weak(&conn, "m");
        tuning::set_enabled(&conn, "m", true).unwrap();
        let adaptive = tuning::active(&conn, "m").unwrap();
        assert!(
            adaptive.self_check
                || adaptive.short_prompt
                || adaptive.fewer_tools
                || adaptive.temperature.is_some()
                || adaptive.tool_mode == crate::agent::ToolMode::Prompt,
            "the fixture should move at least one adaptive dial, got {adaptive:?}"
        );
        let baseline = baseline_active(&conn, "m").unwrap();
        assert!(!baseline.short_prompt);
        assert!(!baseline.fewer_tools);
        assert!(baseline.history.is_none());
        assert!(!baseline.self_check);
        assert!(!baseline.handoff);
        let cfg = arm_config(Arm::Baseline, adaptive);
        assert!(!cfg.auto_tuning);
        assert!(cfg.legacy_guard);
        assert!(!cfg.self_check);
        assert!(!cfg.handoff);
        assert!(!cfg.learned_suggestions);
        let on = arm_config(Arm::Adaptive, adaptive);
        assert!(on.auto_tuning);
        assert!(!on.legacy_guard);
    }

    #[test]
    fn within_noise_is_never_called_a_win() {
        let same = compare_category(
            "tool_calling",
            "Tool calling",
            &[1.0, 1.0, 0.0],
            &[1.0, 0.0, 1.0],
        );
        assert!(same.within_noise);
        assert_eq!(same.verdict, "No clear difference");
        let too_few = compare_category("coding", "Coding", &[1.0], &[0.0]);
        assert!(too_few.within_noise);
        assert_eq!(too_few.verdict, "No clear difference");
        let clear = compare_category(
            "tool_calling",
            "Tool calling",
            &[0.0, 0.0, 0.0],
            &[1.0, 1.0, 1.0],
        );
        assert!(!clear.within_noise);
        assert_eq!(
            clear.verdict,
            "Adaptive passed more tool calling tasks; the difference is bigger than the noise"
        );
        let worse = compare_category("coding", "Coding", &[1.0, 1.0, 1.0], &[0.0, 0.0, 0.0]);
        assert_eq!(worse.verdict, "Adaptive did worse on coding");
        assert_eq!(model_verdict(&[same, too_few]), "No clear difference");
        assert_eq!(
            model_verdict(std::slice::from_ref(&clear)),
            "Adaptive passed more tool calling tasks; the difference is bigger than the noise"
        );
        assert_eq!(model_verdict(&[worse]), "Adaptive did worse on coding");
    }

    #[test]
    fn spill_models_are_skipped_and_the_default_set_is_capped() {
        let mut models = Vec::new();
        for i in 0..6 {
            models.push(ModelEntry {
                key: format!("ollama::m{i}"),
                name: format!("m{i}"),
                backend_id: "ollama".into(),
                backend_name: "Ollama".into(),
                size: 1,
                parameter_size: None,
                quantization: None,
                loaded: false,
                size_vram: None,
                expires_at: None,
                fit: Some(if i == 0 {
                    VramFit::Spill
                } else {
                    VramFit::Fits
                }),
                modified_at: None,
                family: None,
                capabilities: Default::default(),
                place: crate::place::Place::ThisMac,
                away: None,
                unattended: true,
                price: None,
            });
        }
        let (picked, skipped) = pick_models(&models, &[]);
        assert_eq!(picked.len(), MODEL_CAP);
        assert!(skipped.iter().any(|row| row.reason.contains("memory")));
        assert!(!picked.iter().any(|model| model.key == "ollama::m0"));
    }

    fn measure_weak(conn: &rusqlite::Connection, model: &str) {
        for n in 0..2 {
            let id = format!("weak-{n}");
            conn.execute(
                "INSERT INTO probe_sessions (id, title, models, created_at) VALUES (?1, 't', '[]', '2026-12-01')",
                [&id],
            )
            .unwrap();
            for category in ["tool_calling", "instruction_following", "structured_output"] {
                conn.execute(
                    "INSERT INTO probe_results (id, session_id, probe_id, category, model, score, passed, latency_ms, output, detail)
                     VALUES (?1 || ?2, ?1, 'p', ?2, ?3, 0, 0, 1, '', '')",
                    [id.as_str(), category, model],
                )
                .unwrap();
            }
            tuning::save_prompt_results(
                conn,
                &id,
                &[tuning::PromptToolResult {
                    model: model.into(),
                    probe_id: "p".into(),
                    passed: true,
                    detail: String::new(),
                    error: None,
                }],
            )
            .unwrap();
        }
        let _ = DialId::SelfCheck;
    }

    #[tokio::test]
    async fn baseline_keeps_the_old_repeat_guard_only() {
        scope(Arm::Baseline, SEED_BASE, async {
            assert!(legacy_guard());
            assert!(baseline_arm());
            let mut guard = crate::guard::Guard::default();
            for i in 0..8 {
                guard.begin_step();
                let args = serde_json::json!({ "n": i });
                guard.record(&crate::guard::Call {
                    name: "read_file",
                    arguments: &args,
                    ok: false,
                    edited: false,
                    malformed: true,
                    output: "Error",
                });
            }
            assert_eq!(
                guard.stuck(),
                None,
                "baseline must not stop on malformed calls"
            );
        })
        .await;
        scope(Arm::Adaptive, SEED_BASE, async {
            assert!(!legacy_guard());
            let mut guard = crate::guard::Guard::default();
            for i in 0..8 {
                guard.begin_step();
                let args = serde_json::json!({ "n": i });
                guard.record(&crate::guard::Call {
                    name: "read_file",
                    arguments: &args,
                    ok: false,
                    edited: false,
                    malformed: true,
                    output: "Error",
                });
            }
            assert!(
                guard.stuck().is_some(),
                "adaptive still stops a malformed streak"
            );
        })
        .await;
    }
}
