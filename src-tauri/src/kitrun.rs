//! Runs job kits against models, one model at a time, and writes what
//! happened to `results.json` and `results.md`. See `docs/kits.md`.
//!
//! Each try goes through the same headless runner as `outrein run`, in a
//! folder of its own, so a kit exercises the agent loop, the tools and the
//! context handling a chat gets. Results are saved after every try, and a run
//! that was stopped picks up where it left off.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::fitness::{Bench, SIGNIFICANT, sign_test};
use crate::kits::{self, Job, Kit, Miss, TempDir};
use crate::{AppState, activity};
use crate::{db, repro, tools};

pub const DEFAULT_REPEATS: u32 = 3;
const SCHEMA: u32 = 1;
/// How long a bench check may run. Its own steps stop at 120 seconds.
const CHECK_SECS: u64 = 300;
/// A kit needs this many jobs before a poor first round ends it early.
const MIN_JOBS_TO_STOP: usize = 8;
/// Tries in a row that can't run at all before a model is given up on.
const MAX_ERRORS: u32 = 3;

/// Named as a model, Auto picks one for each job, as it would in a new chat.
pub const AUTO: &str = "auto";

pub struct Spec {
    pub models: Vec<String>,
    /// Kit ids. Empty means all of them.
    pub kits: Vec<String>,
    /// Job ids. Empty means every job of the kits.
    pub jobs: Vec<String>,
    pub repeats: u32,
    pub out: PathBuf,
    /// Keep matching tries already in `out`.
    pub resume: bool,
    /// The bench folder, or a checkout that has one, for the Engineering kit.
    pub bench: Option<PathBuf>,
}

/// How a try ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Ending {
    Pass,
    /// It finished, and a check didn't hold.
    Fail,
    Timeout,
    StepLimit,
    /// The loop guard stopped it.
    Stuck,
    /// The model's reply was cut off or never came.
    Incomplete,
    /// The try could not run, such as when the model isn't installed.
    Error,
}

impl Ending {
    fn label(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "wrong result",
            Self::Timeout => "ran out of time",
            Self::StepLimit => "ran out of steps",
            Self::Stuck => "got stuck",
            Self::Incomplete => "didn't finish",
            Self::Error => "could not run",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trial {
    pub model: String,
    /// The model Auto picked, when it was Auto's job to pick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picked: Option<String>,
    /// The build of the model, when its server says.
    pub digest: String,
    pub kit: String,
    pub kit_hash: String,
    pub job: String,
    pub attempt: u32,
    pub variant: usize,
    pub ending: Ending,
    pub missed: Vec<Miss>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Why a run that was cut short ended, in the agent's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub answer: String,
    pub seconds: f64,
    pub model_steps: u64,
    pub prompt_tokens: u64,
    pub reply_tokens: u64,
    pub tokens_per_second: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelFacts {
    pub model: String,
    pub size_bytes: u64,
    pub repro: repro::Repro,
    /// Set for a model that ran on the built-in engine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<EngineFacts>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineFacts {
    /// The llama.cpp release.
    pub version: String,
    /// The context window it gave the model.
    pub context: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Skipped {
    pub model: String,
    pub kit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<String>,
    pub reason: String,
}

/// One model on one kit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Score {
    pub model: String,
    pub kit: String,
    /// Jobs tried at least once.
    pub jobs: u32,
    /// Jobs passed on every try.
    pub always: u32,
    /// Jobs passed on some tries.
    pub sometimes: u32,
    pub tries: u32,
    pub median_seconds: f64,
    pub tokens_per_second: Option<f64>,
    /// The first round went so badly that the other tries were skipped.
    pub stopped_early: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Versus {
    pub kit: String,
    pub a: String,
    pub b: String,
    /// Jobs where one passed more often than the other.
    pub a_better: u32,
    pub b_better: u32,
    /// The better model, or none when the gap could be luck.
    pub winner: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KitFacts {
    pub id: String,
    pub title: String,
    pub version: String,
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub schema: u32,
    pub outrein: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub cancelled: bool,
    pub repeats: u32,
    pub chip: String,
    pub memory: String,
    pub os_version: String,
    pub kits: Vec<KitFacts>,
    pub models: Vec<ModelFacts>,
    pub scores: Vec<Score>,
    pub versus: Vec<Versus>,
    pub skipped: Vec<Skipped>,
    pub trials: Vec<Trial>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
pub enum KitEvent {
    #[serde(rename_all = "camelCase")]
    Started {
        models: Vec<String>,
        kits: Vec<String>,
        total: u32,
    },
    #[serde(rename_all = "camelCase")]
    TryStarted {
        model: String,
        kit: String,
        job: String,
        attempt: u32,
    },
    TryFinished {
        trial: Box<Trial>,
    },
    /// A try from an earlier run that still counts.
    TryKept {
        passed: bool,
    },
    KitSkipped {
        skipped: Skipped,
    },
    KitFinished {
        score: Score,
    },
}

/// What one run of the agent gave back.
struct Ran {
    picked: Option<String>,
    answer: String,
    ending: Option<Ending>,
    reason: Option<String>,
    seconds: f64,
    model_steps: u64,
    prompt_tokens: u64,
    reply_tokens: u64,
    tokens_per_second: Option<f64>,
}

pub async fn run(
    state: &AppState,
    spec: Spec,
    cancel: Arc<AtomicBool>,
    mut on_event: impl FnMut(KitEvent),
) -> AppResult<Report> {
    db::clear_job_chats(&state.db.lock().unwrap())?;
    let picked = if spec.kits.iter().any(|id| id == "starter") {
        if spec.kits.len() > 1 {
            return Err(AppError::Other(
                "run the starter gate on its own, without other kits".into(),
            ));
        }
        let gate = kits::starter().map_err(AppError::Other)?;
        pick(std::slice::from_ref(gate), &spec)?
    } else {
        pick(kits::all().map_err(AppError::Other)?, &spec)?
    };
    let models = known_models(state, &spec.models).await?;
    std::fs::create_dir_all(&spec.out)
        .map_err(|e| AppError::Other(format!("{}: {e}", spec.out.display())))?;
    let bench = if picked
        .iter()
        .any(|(_, jobs)| jobs.iter().any(|j| j.bench.is_some()))
    {
        Some(find_bench(spec.bench.as_deref()))
    } else {
        None
    };
    let repeats = spec.repeats.clamp(1, 10);
    let mut report = begin(&spec, &picked, repeats);
    let jobs: usize = picked.iter().map(|(_, jobs)| jobs.len()).sum();
    let names: Vec<&str> = picked.iter().map(|(kit, _)| kit.title.as_str()).collect();
    let listed = activity::begin(
        activity::Kind::Kits,
        match names.as_slice() {
            [one] => format!("Job kit: {one}"),
            many => format!("{} job kits", many.len()),
        },
    )
    .stop_flag(cancel.clone());
    let total = (jobs * models.len()) as u64 * u64::from(repeats);
    let mut tried = 0;
    on_event(KitEvent::Started {
        models: models.iter().map(|(key, _)| key.clone()).collect(),
        kits: picked.iter().map(|(kit, _)| kit.id.clone()).collect(),
        total: (jobs * models.len()) as u32 * repeats,
    });

    'models: for (model, size) in &models {
        listed.on_model(model);
        let facts = facts(state, model, *size).await;
        let digest = facts.repro.digest.clone();
        report.models.retain(|m| m.model != *model);
        report.models.push(facts);
        let sees = sees(state, model).await;
        let mut errors = 0;
        for (kit, jobs) in &picked {
            let mut runnable = Vec::new();
            for job in jobs {
                let reason = match (&job.bench, &bench) {
                    (Some(_), Some(Err(why))) => Some(why.clone()),
                    _ if job.image.is_some() && !sees => {
                        Some("this model can't see images".to_string())
                    }
                    _ => None,
                };
                match reason {
                    None => runnable.push(*job),
                    Some(reason) => {
                        let skipped = Skipped {
                            model: model.clone(),
                            kit: kit.id.clone(),
                            job: Some(job.id.clone()),
                            reason,
                        };
                        on_event(KitEvent::KitSkipped {
                            skipped: skipped.clone(),
                        });
                        report.skipped.push(skipped);
                    }
                }
            }
            for attempt in 1..=repeats {
                if attempt == 2 && hopeless(&first_round(&report.trials, model, &kit.id)) {
                    break;
                }
                for job in &runnable {
                    if cancel.load(Ordering::SeqCst) {
                        break 'models;
                    }
                    listed.detail(&job.title);
                    listed.progress(tried, total);
                    tried += 1;
                    let kept = report.trials.iter().find(|t| {
                        t.model == *model
                            && t.kit == kit.id
                            && t.job == job.id
                            && t.attempt == attempt
                            && t.digest == digest
                    });
                    if let Some(kept) = kept {
                        on_event(KitEvent::TryKept {
                            passed: kept.ending == Ending::Pass,
                        });
                        continue;
                    }
                    on_event(KitEvent::TryStarted {
                        model: model.clone(),
                        kit: kit.id.clone(),
                        job: job.id.clone(),
                        attempt,
                    });
                    let bench = bench.as_ref().and_then(|b| b.as_ref().ok());
                    let mut trial =
                        attempt_job(state, model, kit, job, attempt, bench, &cancel).await;
                    // Cut off by the stop, so it says nothing about the model.
                    if cancel.load(Ordering::SeqCst) && trial.ending != Ending::Pass {
                        break 'models;
                    }
                    trial.digest = digest.clone();
                    errors = match trial.ending {
                        Ending::Error => errors + 1,
                        _ => 0,
                    };
                    let why = trial.error.clone();
                    on_event(KitEvent::TryFinished {
                        trial: Box::new(trial.clone()),
                    });
                    // A try that never ran says nothing about the model, so
                    // it is not kept and a later run does it again.
                    if trial.ending != Ending::Error {
                        report.trials.push(trial);
                    } else if errors < MAX_ERRORS {
                        report.skipped.push(Skipped {
                            model: model.clone(),
                            kit: kit.id.clone(),
                            job: Some(job.id.clone()),
                            reason: format!(
                                "try {attempt} failed to run: {}",
                                why.as_deref().unwrap_or("no reason given")
                            ),
                        });
                    }
                    save(&spec.out, &mut report)?;
                    if errors >= MAX_ERRORS {
                        report.skipped.push(Skipped {
                            model: model.clone(),
                            kit: kit.id.clone(),
                            job: None,
                            reason: why.unwrap_or_else(|| "it kept failing to run".into()),
                        });
                        continue 'models;
                    }
                }
            }
            if let Some(score) = score(&report.trials, model, &kit.id, repeats) {
                on_event(KitEvent::KitFinished { score });
            }
        }
    }
    report.cancelled = cancel.load(Ordering::SeqCst);
    report.finished_at = Some(chrono::Utc::now().to_rfc3339());
    save(&spec.out, &mut report)?;
    Ok(report)
}

/// The kits and jobs the spec names, in shipped order.
fn pick<'a>(kits: &'a [Kit], spec: &Spec) -> AppResult<Vec<(&'a Kit, Vec<&'a Job>)>> {
    if let Some(unknown) = spec
        .kits
        .iter()
        .find(|id| !kits.iter().any(|k| k.id == **id))
    {
        let known: Vec<&str> = kits.iter().map(|k| k.id.as_str()).collect();
        return Err(AppError::Other(format!(
            "no kit called {unknown:?}; the kits are {}",
            known.join(", ")
        )));
    }
    let picked: Vec<(&Kit, Vec<&Job>)> = kits
        .iter()
        .filter(|kit| spec.kits.is_empty() || spec.kits.contains(&kit.id))
        .map(|kit| {
            let jobs = kit
                .jobs
                .iter()
                .filter(|job| spec.jobs.is_empty() || spec.jobs.contains(&job.id))
                .collect::<Vec<_>>();
            (kit, jobs)
        })
        .filter(|(_, jobs)| !jobs.is_empty())
        .collect();
    if let Some(unknown) = spec.jobs.iter().find(|id| {
        !picked
            .iter()
            .any(|(_, jobs)| jobs.iter().any(|j| j.id == **id))
    }) {
        return Err(AppError::Other(format!("no job called {unknown:?}")));
    }
    Ok(picked)
}

/// Full keys and sizes for the named models. A bare name works when only one
/// server has it.
async fn known_models(state: &AppState, wanted: &[String]) -> AppResult<Vec<(String, u64)>> {
    if wanted.is_empty() {
        return Err(AppError::Other("pass at least one --model".into()));
    }
    let listing = crate::models_with_runtime(state).await?;
    let mut out: Vec<(String, u64)> = Vec::new();
    for name in wanted {
        if name == AUTO {
            if !out.iter().any(|(key, _)| key == AUTO) {
                out.push((AUTO.into(), 0));
            }
            continue;
        }
        let entry = listing
            .models
            .iter()
            .find(|m| m.key == *name)
            .or_else(|| listing.models.iter().find(|m| m.name == *name))
            .ok_or_else(|| {
                AppError::Other(format!(
                    "{name} isn't installed; `outrein list models` shows what is"
                ))
            })?;
        if !out.iter().any(|(key, _)| *key == entry.key) {
            out.push((entry.key.clone(), entry.size));
        }
    }
    Ok(out)
}

fn find_bench(root: Option<&Path>) -> Result<Bench, String> {
    let here = std::env::current_dir().ok();
    let mut bench = Bench::find(root.or(here.as_deref()), None).map_err(|e| e.to_string())?;
    // The checks run from the job's folder, where a relative path is lost.
    bench.dir = bench
        .dir
        .canonicalize()
        .map_err(|e| format!("{}: {e}", bench.dir.display()))?;
    let mut node = Command::new(&bench.node);
    if let Some(path) = &bench.path {
        node.env("PATH", path);
    }
    let found = node
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if found {
        Ok(bench)
    } else {
        Err("this kit's checks run on Node.js, and Node isn't installed".into())
    }
}

/// Whether pictures can be tried. For Auto, one model that sees is enough.
async fn sees(state: &AppState, model: &str) -> bool {
    let models = match model {
        AUTO => match crate::models_with_runtime(state).await {
            Ok(list) => list
                .models
                .into_iter()
                .filter(|m| m.away.is_none())
                .map(|m| m.key)
                .collect(),
            Err(_) => return false,
        },
        _ => vec![model.to_string()],
    };
    for model in &models {
        if crate::vision::detect(state, model)
            .await
            .is_ok_and(|v| v.supported)
        {
            return true;
        }
    }
    false
}

async fn facts(state: &AppState, model: &str, size: u64) -> ModelFacts {
    let url = (model != AUTO)
        .then(|| repro::ollama_base(&state.db.lock().unwrap(), model))
        .flatten();
    let ollama = match url {
        Some(url) => repro::gather_ollama(&url, crate::backend::split_key(model).1).await,
        None => repro::OllamaFacts::default(),
    };
    let stamp = repro::Stamp {
        harness_variant: "kits".into(),
        harness_options: Value::Null,
        pack_name: String::new(),
        pack_version: String::new(),
        probe_name: String::new(),
    };
    ModelFacts {
        model: model.into(),
        size_bytes: size,
        repro: repro::assemble(&ollama, &repro::current_machine(), stamp),
        engine: crate::llamaengine::get()
            .filter(|_| crate::backend::split_key(model).0 == crate::llamaengine::BACKEND_ID)
            .map(|engine| engine.status())
            .map(|status| EngineFacts {
                version: status.version.unwrap_or_default(),
                context: status.context,
            }),
    }
}

async fn attempt_job(
    state: &AppState,
    model: &str,
    kit: &Kit,
    job: &Job,
    attempt: u32,
    bench: Option<&Bench>,
    cancel: &AtomicBool,
) -> Trial {
    let mut trial = Trial {
        model: model.into(),
        picked: None,
        digest: String::new(),
        kit: kit.id.clone(),
        kit_hash: kit.hash.clone(),
        job: job.id.clone(),
        attempt,
        variant: job.prepare(attempt).variant,
        ending: Ending::Error,
        missed: Vec::new(),
        error: None,
        reason: None,
        answer: String::new(),
        seconds: 0.0,
        model_steps: 0,
        prompt_tokens: 0,
        reply_tokens: 0,
        tokens_per_second: None,
    };
    let result = match (&job.bench, bench) {
        (Some(task), Some(bench)) => bench_job(state, model, bench, task, cancel).await,
        (Some(_), None) => Err(AppError::Other("the bench wasn't found".into())),
        (None, _) => kit_job(state, model, job, attempt, cancel).await,
    };
    match result {
        Err(e) => trial.error = Some(e.to_string()),
        Ok((ran, missed)) => {
            trial.ending = match ran.ending {
                Some(cut_short) => cut_short,
                None if missed.is_empty() => Ending::Pass,
                None => Ending::Fail,
            };
            trial.picked = ran.picked;
            trial.missed = missed;
            trial.reason = ran.reason;
            trial.answer = ran.answer;
            trial.seconds = ran.seconds;
            trial.model_steps = ran.model_steps;
            trial.prompt_tokens = ran.prompt_tokens;
            trial.reply_tokens = ran.reply_tokens;
            trial.tokens_per_second = ran.tokens_per_second;
        }
    }
    trial
}

async fn kit_job(
    state: &AppState,
    model: &str,
    job: &Job,
    attempt: u32,
    cancel: &AtomicBool,
) -> AppResult<(Ran, Vec<Miss>)> {
    let ready = job.prepare(attempt);
    // Kept out of the workspace, so the job's folder holds only its files.
    let beside = TempDir::new("image")?;
    let image = match &job.image {
        None => None,
        Some(name) => {
            let bytes = kits::image(name)
                .ok_or_else(|| AppError::Other(format!("the kit has no image {name}")))?;
            let path = beside.path().join(name);
            std::fs::write(&path, bytes)?;
            Some(path)
        }
    };
    let folder = if job.no_folder {
        None
    } else {
        Some(TempDir::new("job")?)
    };
    let chat = open_chat(state, model, folder.as_ref().map(TempDir::path))?;
    let result = async {
        let (place, _) =
            crate::scratch::effective(&state.db.lock().unwrap(), &state.data_dir, &chat)?;
        let place = PathBuf::from(place);
        ready.write_files(&place)?;
        let ran = ask(
            state,
            &chat,
            model,
            &ready.prompt,
            image.as_deref(),
            job.max_steps,
            job.timeout_secs,
            cancel,
        )
        .await?;
        let missed = ready.grade(&place, &ran.answer);
        Ok((ran, missed))
    }
    .await;
    close_chat(state, &chat);
    result
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BenchTask {
    prompt: String,
    #[serde(default = "bench_steps")]
    max_steps: u32,
    #[serde(default = "bench_timeout")]
    timeout_secs: u64,
}

// The same defaults as `bench/run.mjs`.
fn bench_steps() -> u32 {
    30
}

fn bench_timeout() -> u64 {
    600
}

async fn bench_job(
    state: &AppState,
    model: &str,
    bench: &Bench,
    task: &str,
    cancel: &AtomicBool,
) -> AppResult<(Ran, Vec<Miss>)> {
    let dir = bench.dir.join("tasks").join(task);
    let check = dir.join("check.mjs");
    if !check.is_file() {
        return Err(AppError::Other(format!("{} is missing", check.display())));
    }
    let spec: BenchTask = serde_json::from_str(&std::fs::read_to_string(dir.join("task.json"))?)
        .map_err(|e| AppError::Other(format!("bench task {task}: {e}")))?;
    let folder = TempDir::new("job")?;
    copy_dir(&dir.join("fixture"), folder.path())?;
    let chat = open_chat(state, model, Some(folder.path()))?;
    let ran = ask(
        state,
        &chat,
        model,
        &spec.prompt,
        None,
        spec.max_steps,
        spec.timeout_secs,
        cancel,
    )
    .await;
    close_chat(state, &chat);
    let ran = ran?;
    let answers = TempDir::new("answer")?;
    let answer_file = answers.path().join("answer.txt");
    std::fs::write(&answer_file, &ran.answer)?;
    let command = [Path::new(&bench.node), &check, folder.path(), &answer_file]
        .map(|p| quote(&p.to_string_lossy()))
        .join(" ");
    let workspace = folder.path().to_path_buf();
    let path = bench.path.clone();
    let missed = tokio::task::spawn_blocking(move || bench_check(&workspace, &command, path))
        .await
        .map_err(|e| AppError::Other(e.to_string()))??;
    Ok((ran, missed))
}

/// Runs a bench check, which runs code the model wrote, under the same
/// sandbox as the agent's own shell commands.
fn bench_check(workspace: &Path, command: &str, path: Option<String>) -> AppResult<Vec<Miss>> {
    let sandbox = tools::resolve_sandbox(
        true,
        cfg!(target_os = "macos"),
        tools::sandbox_exec_available(),
    );
    let log = TempDir::new("check-log")?;
    let log_file = log.path().join("out.txt");
    let file = std::fs::File::create(&log_file)?;
    let (program, args) = tools::shell_argv(workspace, &[], command, sandbox);
    let mut shell = Command::new(program);
    if let Some(path) = path {
        shell.env("PATH", path);
    }
    let mut child = shell
        .args(args)
        .current_dir(workspace)
        .stdin(Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file)
        .spawn()?;
    let started = Instant::now();
    let passed = loop {
        if let Some(status) = child.try_wait()? {
            break status.success();
        }
        if started.elapsed() > Duration::from_secs(CHECK_SECS) {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(vec![Miss {
                name: "The checks finish in time".into(),
                detail: format!("stopped after {CHECK_SECS} seconds"),
            }]);
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let output = String::from_utf8_lossy(&std::fs::read(&log_file)?).into_owned();
    Ok(if passed {
        Vec::new()
    } else {
        bench_misses(&output)
    })
}

/// The failed lines of a bench check's output: "FAIL name", then its detail.
fn bench_misses(output: &str) -> Vec<Miss> {
    let mut out: Vec<Miss> = Vec::new();
    let mut open = false;
    for line in output.lines() {
        if let Some(name) = line.strip_prefix("FAIL ") {
            open = true;
            out.push(Miss {
                name: name.into(),
                detail: String::new(),
            });
        } else if line.starts_with("PASS ") {
            open = false;
        } else if open
            && let Some(miss) = out.last_mut()
            && miss.detail.len() < 600
        {
            miss.detail.push_str(line.trim_start());
            miss.detail.push('\n');
        }
    }
    for miss in &mut out {
        miss.detail.truncate(miss.detail.trim_end().len());
    }
    if out.is_empty() {
        out.push(Miss {
            name: "The checks run".into(),
            detail: output.chars().take(600).collect(),
        });
    }
    out
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\"'\"'"))
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// A chat for one job. Without a folder it works in its scratch folder.
fn open_chat(state: &AppState, model: &str, folder: Option<&Path>) -> AppResult<String> {
    let folder = folder.map(|f| f.to_string_lossy().into_owned());
    db::create_job_chat(&state.db.lock().unwrap(), model, folder.as_deref())
}

fn close_chat(state: &AppState, chat: &str) {
    let _ = db::delete_conversation(&state.db.lock().unwrap(), chat);
    crate::scratch::remove(&state.data_dir, chat);
}

/// Sends one prompt through the agent.
/// A stop ends the reply too: one job can take ten minutes.
#[allow(clippy::too_many_arguments)]
async fn ask(
    state: &AppState,
    chat: &str,
    model: &str,
    prompt: &str,
    image: Option<&Path>,
    max_steps: u32,
    timeout: u64,
    cancel: &AtomicBool,
) -> AppResult<Ran> {
    let started = std::time::Instant::now();
    let picked = if model == AUTO {
        let ask = crate::auto::Ask {
            conversation: None,
            content: prompt,
            images: usize::from(image.is_some()),
            files: &[],
            tools: true,
            kit: None,
        };
        let choice = crate::auto::pick(state, &ask, None).await?;
        crate::auto::make_room(state, &choice).await;
        Some(choice.model)
    } else {
        None
    };
    let choosing = started.elapsed().as_secs_f64();
    let model = picked.as_deref().unwrap_or(model);
    let run = {
        let job = crate::headless::run_job(state, chat, model, prompt, image, max_steps, timeout);
        tokio::pin!(job);
        loop {
            tokio::select! {
                result = &mut job => break result,
                _ = tokio::time::sleep(Duration::from_millis(250)) => {
                    if cancel.load(Ordering::SeqCst)
                        && let Some(flag) = state.running.lock().unwrap().get(chat)
                    {
                        flag.store(true, Ordering::SeqCst);
                    }
                }
            }
        }
    }?;
    let ending = if run["timedOut"] == true {
        Some(Ending::Timeout)
    } else if run["looping"] == true {
        Some(Ending::Stuck)
    } else if !run["stepLimit"].is_null() {
        Some(Ending::StepLimit)
    } else if run["completion"]["execution"] != "finished" {
        Some(Ending::Incomplete)
    } else {
        None
    };
    let count = |name: &str| run["usage"][name].as_u64().unwrap_or(0);
    Ok(Ran {
        answer: run["answer"].as_str().unwrap_or_default().into(),
        reason: ending.and_then(|_| run["completion"]["reason"].as_str().map(String::from)),
        ending,
        seconds: run["seconds"].as_f64().unwrap_or(0.0) + choosing,
        model_steps: count("modelSteps"),
        prompt_tokens: count("promptTokens"),
        reply_tokens: count("replyTokens"),
        tokens_per_second: run["tokensPerSecond"].as_f64(),
        picked,
    })
}

fn begin(spec: &Spec, picked: &[(&Kit, Vec<&Job>)], repeats: u32) -> Report {
    let machine = repro::current_machine();
    let mut report = Report {
        schema: SCHEMA,
        outrein: env!("CARGO_PKG_VERSION").into(),
        started_at: chrono::Utc::now().to_rfc3339(),
        finished_at: None,
        cancelled: false,
        repeats,
        chip: machine.chip,
        memory: machine.memory_label,
        os_version: machine.os_version,
        kits: picked
            .iter()
            .map(|(kit, _)| KitFacts {
                id: kit.id.clone(),
                title: kit.title.clone(),
                version: kit.version.clone(),
                hash: kit.hash.clone(),
            })
            .collect(),
        models: Vec::new(),
        scores: Vec::new(),
        versus: Vec::new(),
        skipped: Vec::new(),
        trials: Vec::new(),
    };
    let earlier = std::fs::read_to_string(spec.out.join("results.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Report>(&text).ok())
        .filter(|old| spec.resume && same_setup(old, &report));
    if let Some(old) = earlier {
        report.started_at = old.started_at;
        report.models = old.models;
        for kit in old.kits {
            if !report.kits.iter().any(|k| k.id == kit.id) {
                report.kits.push(kit);
            }
        }
        report.trials = old.trials;
        let current: Vec<(String, String)> = report
            .kits
            .iter()
            .map(|k| (k.id.clone(), k.hash.clone()))
            .collect();
        report
            .trials
            .retain(|t| current.contains(&(t.kit.clone(), t.kit_hash.clone())));
    }
    report
}

/// Tries from another version of the app or another Mac don't mix.
fn same_setup(old: &Report, new: &Report) -> bool {
    old.schema == new.schema
        && old.outrein == new.outrein
        && old.chip == new.chip
        && old.memory == new.memory
}

fn first_round(trials: &[Trial], model: &str, kit: &str) -> Vec<bool> {
    trials
        .iter()
        .filter(|t| t.model == model && t.kit == kit && t.attempt == 1)
        .map(|t| t.ending == Ending::Pass)
        .collect()
}

/// At most a quarter passed. More tries would cost hours and change nothing.
fn hopeless(first: &[bool]) -> bool {
    first.len() >= MIN_JOBS_TO_STOP && first.iter().filter(|p| **p).count() * 4 <= first.len()
}

/// Per job: passes and tries.
fn tally<'a>(trials: impl Iterator<Item = &'a Trial>) -> BTreeMap<&'a str, (u32, u32)> {
    let mut jobs = BTreeMap::new();
    for t in trials {
        let slot = jobs.entry(t.job.as_str()).or_insert((0, 0));
        slot.0 += u32::from(t.ending == Ending::Pass);
        slot.1 += 1;
    }
    jobs
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    match values.len() {
        0 => None,
        n if n % 2 == 1 => Some(values[mid]),
        _ => Some((values[mid - 1] + values[mid]) / 2.0),
    }
}

fn score(trials: &[Trial], model: &str, kit: &str, repeats: u32) -> Option<Score> {
    let mine: Vec<&Trial> = trials
        .iter()
        .filter(|t| t.model == model && t.kit == kit)
        .collect();
    if mine.is_empty() {
        return None;
    }
    let jobs = tally(mine.iter().copied());
    let count = |f: fn(&(u32, u32)) -> bool| jobs.values().filter(|j| f(j)).count() as u32;
    Some(Score {
        model: model.into(),
        kit: kit.into(),
        jobs: jobs.len() as u32,
        always: count(|(passed, tries)| passed == tries),
        sometimes: count(|(passed, tries)| *passed > 0 && passed < tries),
        tries: mine.len() as u32,
        median_seconds: median(mine.iter().map(|t| t.seconds).collect()).unwrap_or(0.0),
        tokens_per_second: median(mine.iter().filter_map(|t| t.tokens_per_second).collect()),
        stopped_early: repeats > 1
            && mine.iter().all(|t| t.attempt == 1)
            && hopeless(&first_round(trials, model, kit)),
    })
}

/// Compares two models job by job, on the tries both of them had.
pub(crate) fn versus(trials: &[Trial], kit: &str, a: &str, b: &str) -> Option<Versus> {
    let has = |model: &str, t: &Trial| {
        trials
            .iter()
            .any(|o| o.model == model && o.kit == kit && o.job == t.job && o.attempt == t.attempt)
    };
    let side = |mine: &str, other: &str| {
        tally(
            trials
                .iter()
                .filter(|t| t.model == mine && t.kit == kit && has(other, t)),
        )
    };
    let (left, right) = (side(a, b), side(b, a));
    if left.is_empty() {
        return None;
    }
    let mut a_better = 0;
    let mut b_better = 0;
    for (job, (passed, _)) in &left {
        let other = right.get(job).map_or(0, |r| r.0);
        a_better += u32::from(*passed > other);
        b_better += u32::from(*passed < other);
    }
    let winner = (sign_test(a_better, b_better) < SIGNIFICANT)
        .then(|| if a_better > b_better { a } else { b }.to_string());
    Some(Versus {
        kit: kit.into(),
        a: a.into(),
        b: b.into(),
        a_better,
        b_better,
        winner,
    })
}

fn save(out: &Path, report: &mut Report) -> AppResult<()> {
    report.scores.clear();
    report.versus.clear();
    for kit in &report.kits {
        for (i, a) in report.models.iter().enumerate() {
            report
                .scores
                .extend(score(&report.trials, &a.model, &kit.id, report.repeats));
            for b in &report.models[i + 1..] {
                report
                    .versus
                    .extend(versus(&report.trials, &kit.id, &a.model, &b.model));
            }
        }
    }
    let json = serde_json::to_string_pretty(report)
        .map_err(|e| AppError::Other(format!("could not write the results: {e}")))?;
    // Written beside and moved into place, so a stop never leaves half a file.
    let part = out.join("results.json.part");
    std::fs::write(&part, json)?;
    std::fs::rename(&part, out.join("results.json"))?;
    std::fs::write(out.join("results.md"), markdown(report))?;
    Ok(())
}

pub(crate) fn job_title(kit: &str, job: &str) -> String {
    kits::find(kit)
        .ok()
        .flatten()
        .and_then(|k| k.jobs.iter().find(|j| j.id == job))
        .map_or_else(|| job.to_string(), |j| j.title.clone())
}

fn short(model: &str) -> &str {
    crate::backend::split_key(model).1
}

pub fn markdown(report: &Report) -> String {
    let mut out = vec![
        "# Job kit results".to_string(),
        String::new(),
        format!(
            "Outrein {}, {}, {}, {}. Each job had up to {} tries.",
            report.outrein, report.chip, report.memory, report.os_version, report.repeats
        ),
        String::new(),
    ];
    for kit in &report.kits {
        let scores: Vec<&Score> = report.scores.iter().filter(|s| s.kit == kit.id).collect();
        if scores.is_empty() {
            continue;
        }
        out.push(format!("## {} ({})", kit.title, kit.version));
        out.push(String::new());
        out.push(
            "| Model | Passed every try | Passed sometimes | Typical time | Tokens a second |"
                .into(),
        );
        out.push("| --- | --- | --- | --- | --- |".into());
        for s in &scores {
            out.push(format!(
                "| {}{} | {} of {} | {} | {:.0}s | {} |",
                short(&s.model),
                if s.stopped_early {
                    " (stopped after one round)"
                } else {
                    ""
                },
                s.always,
                s.jobs,
                s.sometimes,
                s.median_seconds,
                s.tokens_per_second
                    .map_or_else(|| "–".into(), |t| format!("{t:.0}")),
            ));
        }
        out.push(String::new());
        for v in report.versus.iter().filter(|v| v.kit == kit.id) {
            let (a, b) = (short(&v.a), short(&v.b));
            out.push(match &v.winner {
                Some(w) => format!(
                    "- {} did better than {}.",
                    short(w),
                    if *w == v.a { b } else { a }
                ),
                None => format!("- {a} and {b}: about the same, or too close to call."),
            });
        }
        out.push(String::new());
        out.push(format!(
            "| Job | {} |",
            scores
                .iter()
                .map(|s| short(&s.model))
                .collect::<Vec<_>>()
                .join(" | ")
        ));
        out.push(format!("| --- |{}", " --- |".repeat(scores.len())));
        let tallies: Vec<BTreeMap<&str, (u32, u32)>> = scores
            .iter()
            .map(|s| {
                tally(
                    report
                        .trials
                        .iter()
                        .filter(|t| t.model == s.model && t.kit == kit.id),
                )
            })
            .collect();
        let mut jobs: Vec<&str> = Vec::new();
        for t in report.trials.iter().filter(|t| t.kit == kit.id) {
            if !jobs.contains(&t.job.as_str()) {
                jobs.push(&t.job);
            }
        }
        for job in jobs {
            let cells: Vec<String> = tallies
                .iter()
                .map(|t| {
                    t.get(job)
                        .map_or_else(|| "–".into(), |(p, n)| format!("{p}/{n}"))
                })
                .collect();
            out.push(format!(
                "| {} | {} |",
                job_title(&kit.id, job),
                cells.join(" | ")
            ));
        }
        out.push(String::new());
    }
    let failed: Vec<&Trial> = report
        .trials
        .iter()
        .filter(|t| t.ending != Ending::Pass)
        .collect();
    if !failed.is_empty() {
        out.push("## What went wrong".into());
        out.push(String::new());
        for t in failed {
            let missed = t.missed.iter().map(|m| {
                let detail = m.detail.lines().next().unwrap_or_default();
                if detail.is_empty() {
                    m.name.clone()
                } else {
                    format!("{} ({detail})", m.name)
                }
            });
            // The agent's reason first: the checks may all have passed.
            let why = t
                .reason
                .iter()
                .map(|r| r.trim_end_matches('.').to_string())
                .chain(missed)
                .collect::<Vec<_>>()
                .join("; ");
            out.push(format!(
                "- {}, {}, try {}: {}. {}",
                short(&t.model),
                job_title(&t.kit, &t.job),
                t.attempt,
                t.ending.label(),
                why
            ));
        }
        out.push(String::new());
    }
    if !report.skipped.is_empty() {
        out.push("## Left out".into());
        out.push(String::new());
        for s in &report.skipped {
            let what = match &s.job {
                Some(job) => job_title(&s.kit, job),
                None => format!("the rest, from the {} kit on", s.kit),
            };
            out.push(format!("- {}, {}: {}", short(&s.model), what, s.reason));
        }
        out.push(String::new());
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trial(model: &str, job: usize, attempt: u32, pass: bool) -> Trial {
        Trial {
            picked: None,
            model: model.into(),
            digest: "d".into(),
            kit: "writing".into(),
            kit_hash: "h".into(),
            job: format!("job-{job:02}"),
            attempt,
            variant: 0,
            ending: if pass { Ending::Pass } else { Ending::Fail },
            missed: Vec::new(),
            error: None,
            reason: None,
            answer: String::new(),
            seconds: 10.0 + f64::from(attempt),
            model_steps: 1,
            prompt_tokens: 1,
            reply_tokens: 1,
            tokens_per_second: Some(30.0),
        }
    }

    #[test]
    fn always_and_sometimes_are_counted_per_job() {
        let trials = [
            trial("m", 1, 1, true),
            trial("m", 1, 2, true),
            trial("m", 2, 1, true),
            trial("m", 2, 2, false),
            trial("m", 3, 1, false),
            trial("m", 3, 2, false),
            trial("other", 3, 1, true),
        ];
        let s = score(&trials, "m", "writing", 2).unwrap();
        assert_eq!((s.jobs, s.always, s.sometimes, s.tries), (3, 1, 1, 6));
        assert_eq!(s.median_seconds, 11.5);
        assert!(!s.stopped_early);
        assert!(score(&trials, "m", "video", 2).is_none());
    }

    #[test]
    fn a_poor_first_round_ends_a_full_kit_only() {
        let round = |passed: usize, jobs: usize| (0..jobs).map(|i| i < passed).collect::<Vec<_>>();
        assert!(hopeless(&round(3, 12)));
        assert!(!hopeless(&round(4, 12)));
        assert!(!hopeless(&round(0, 2)));
    }

    #[test]
    fn a_small_gap_is_not_called_a_win() {
        let mut trials = Vec::new();
        for job in 0..12 {
            trials.push(trial("a", job, 1, true));
            trials.push(trial("b", job, 1, job >= 3));
        }
        let close = versus(&trials, "writing", "a", "b").unwrap();
        assert_eq!((close.a_better, close.b_better), (3, 0));
        assert_eq!(close.winner, None);
        for t in trials.iter_mut().filter(|t| t.model == "b") {
            t.ending = Ending::Fail;
        }
        let clear = versus(&trials, "writing", "a", "b").unwrap();
        assert_eq!(clear.winner.as_deref(), Some("a"));
        // Tries only one of them had don't count against the other.
        for job in 0..12 {
            trials.push(trial("a", job, 2, true));
        }
        assert_eq!(versus(&trials, "writing", "a", "b").unwrap().a_better, 12);
    }

    #[test]
    fn bench_output_becomes_plain_misses() {
        let out = "PASS a\nFAIL tests pass\n    expected 1\n    got 2\nPASS b\nFAIL file kept\n";
        let misses = bench_misses(out);
        assert_eq!(misses.len(), 2);
        assert_eq!(misses[0].detail, "expected 1\ngot 2");
        assert_eq!(misses[1].name, "file kept");
        assert_eq!(bench_misses("SyntaxError")[0].detail, "SyntaxError");
    }

    #[test]
    fn a_bench_check_judges_the_folder() {
        let Ok(bench) = find_bench(Some(&Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))) else {
            return;
        };
        let task = bench.dir.join("tasks/01-fix-discount");
        let run = |solved: bool| {
            let ws = TempDir::new("t").unwrap();
            copy_dir(&task.join("fixture"), ws.path()).unwrap();
            if solved {
                copy_dir(&task.join("solution"), ws.path()).unwrap();
            }
            let answer = ws.path().join("../none.txt");
            let command = [
                Path::new(&bench.node),
                &task.join("check.mjs"),
                ws.path(),
                &answer,
            ]
            .map(|p| quote(&p.to_string_lossy()))
            .join(" ");
            bench_check(ws.path(), &command, bench.path.clone()).unwrap()
        };
        assert!(!run(false).is_empty());
        assert_eq!(run(true), Vec::new());
    }

    #[test]
    fn unknown_kits_and_jobs_are_named() {
        let spec = |kits: &[&str], jobs: &[&str]| Spec {
            models: Vec::new(),
            kits: kits.iter().map(|s| s.to_string()).collect(),
            jobs: jobs.iter().map(|s| s.to_string()).collect(),
            repeats: 1,
            out: PathBuf::new(),
            resume: false,
            bench: None,
        };
        let all = kits::all().unwrap();
        assert_eq!(pick(all, &spec(&[], &[])).unwrap().len(), 5);
        let one = pick(all, &spec(&["video"], &["chapters"])).unwrap();
        assert_eq!((one.len(), one[0].1.len()), (1, 1));
        assert!(pick(all, &spec(&["cooking"], &[])).is_err());
        assert!(pick(all, &spec(&["video"], &["proofread"])).is_err());
    }

    #[test]
    fn the_report_says_why_a_try_was_cut_short() {
        let spec = Spec {
            models: Vec::new(),
            kits: vec!["writing".into()],
            jobs: vec!["proofread".into()],
            repeats: 1,
            out: PathBuf::new(),
            resume: false,
            bench: None,
        };
        let picked = pick(kits::all().unwrap(), &spec).unwrap();
        let mut report = begin(&spec, &picked, 1);
        report.trials.push(Trial {
            job: "proofread".into(),
            ending: Ending::Incomplete,
            reason: Some("No final answer was produced.".into()),
            ..trial("m", 1, 1, false)
        });
        let text = markdown(&report);
        assert!(
            text.contains("didn't finish. No final answer was produced"),
            "{text}"
        );
    }
}
