//! Testing a model on a job kit from the window, and reading back how the
//! models here did. See `docs/kits.md`.
//!
//! A test is `outrein kits run` in a process of its own, so what it measures
//! is the same as from the terminal: no MCP servers, no memory, nothing from
//! the open chats. Tools set to Ask are allowed there, which must never leak
//! into the window. Each model and kit keeps its results in a folder of its
//! own under `<data>/kits`, so a new version of Outrein doesn't throw away
//! what older tests found.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tauri::Emitter;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

use crate::error::{AppError, AppResult};
use crate::kitrun::{self, Ending, Report, Trial};
use crate::{kits, llamaengine, repro};

/// How a test is going, sent to the window as it changes.
pub const EVENT: &str = "model-test";
/// Tries that must be timed before saying how long the rest takes.
const TIMED: u32 = 2;
/// How long a stopped test gets to put things away.
const STOP_SECS: u64 = 20;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Running {
    pub model: String,
    pub kit: String,
    pub kit_title: String,
    /// The job it is on.
    pub job: Option<String>,
    pub done: u32,
    pub total: u32,
    pub passed: u32,
    pub seconds_left: Option<u64>,
    pub stopping: bool,
    #[serde(skip)]
    pub started_at: i64,
    #[serde(skip)]
    repeats: u32,
    #[serde(skip)]
    pace: Pace,
}

/// Time spent on the tries of this test, without the ones it already had.
#[derive(Debug, Clone, Default, PartialEq)]
struct Pace {
    started: Option<Instant>,
    tries: u32,
    spent: Duration,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ended {
    pub model: String,
    pub kit: String,
    pub kit_title: String,
    pub done: u32,
    pub total: u32,
    pub passed: u32,
    pub stopped: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestState {
    pub running: Option<Running>,
    /// How the last one ended, until the window puts it away.
    pub ended: Option<Ended>,
}

static NOW: Mutex<TestState> = Mutex::new(TestState {
    running: None,
    ended: None,
});
/// Closing this pipe stops the test, and so does the app going away.
static LEASH: Mutex<Option<tokio::process::ChildStdin>> = Mutex::new(None);

pub fn state() -> TestState {
    NOW.lock().unwrap().clone()
}

fn update(app: &tauri::AppHandle, change: impl FnOnce(&mut TestState)) {
    let now = {
        let mut now = NOW.lock().unwrap();
        change(&mut now);
        now.clone()
    };
    let _ = app.emit(EVENT, now);
}

pub fn stop(app: &tauri::AppHandle) {
    update(app, |now| {
        if let Some(run) = &mut now.running {
            run.stopping = true;
        }
    });
    LEASH.lock().unwrap().take();
}

pub fn dismiss(app: &tauri::AppHandle) {
    update(app, |now| now.ended = None);
}

fn root(data_dir: &Path) -> PathBuf {
    data_dir.join("kits")
}

/// Where one model's results on one kit are. The hash keeps `a/b` and `a-b` apart.
fn folder(data_dir: &Path, model: &str, kit: &str) -> PathBuf {
    let name: String = model
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' {
                c
            } else {
                '-'
            }
        })
        .take(60)
        .collect();
    let hash: String = Sha256::digest(model.as_bytes())
        .iter()
        .take(4)
        .map(|b| format!("{b:02x}"))
        .collect();
    root(data_dir).join(format!("{kit}-{name}-{hash}"))
}

/// Starts a test and returns once it is going. One at a time: two would
/// fight over the Mac's memory and slow each other down.
pub fn start(
    app: tauri::AppHandle,
    data_dir: PathBuf,
    model: String,
    kit: String,
    repeats: u32,
) -> AppResult<()> {
    let title = kits::all()
        .map_err(AppError::Other)?
        .iter()
        .find(|k| k.id == kit)
        .map(|k| k.title.clone())
        .ok_or_else(|| AppError::Other(format!("no kit called {kit:?}")))?;
    {
        let mut now = NOW.lock().unwrap();
        if let Some(run) = &now.running {
            return Err(AppError::Other(format!(
                "{} is being tested now. Wait for it, or stop it first.",
                crate::backend::split_key(&run.model).1
            )));
        }
        *now = TestState {
            running: Some(Running {
                model: model.clone(),
                kit: kit.clone(),
                kit_title: title,
                job: None,
                done: 0,
                total: 0,
                passed: 0,
                seconds_left: None,
                stopping: false,
                started_at: chrono::Utc::now().timestamp_millis(),
                repeats,
                pace: Pace::default(),
            }),
            ended: None,
        };
    }
    update(&app, |_| {});
    tauri::async_runtime::spawn(async move {
        let result = follow(&app, &data_dir, &model, &kit, repeats).await;
        LEASH.lock().unwrap().take();
        update(&app, |now| {
            let Some(run) = now.running.take() else {
                return;
            };
            now.ended = Some(Ended {
                stopped: run.stopping,
                // What a stop looks like from outside is not a failure.
                error: result
                    .err()
                    .filter(|_| !run.stopping)
                    .map(|e| e.to_string()),
                model: run.model,
                kit: run.kit,
                kit_title: run.kit_title,
                done: run.done,
                total: run.total,
                passed: run.passed,
            });
        });
    });
    Ok(())
}

async fn follow(
    app: &tauri::AppHandle,
    data_dir: &Path,
    model: &str,
    kit: &str,
    repeats: u32,
) -> AppResult<()> {
    // An idle engine would hold on to the memory the test needs.
    if let Some(engine) = llamaengine::get()
        && engine.pid().is_some()
        && !crate::busy(app)
    {
        engine.stop().await;
    }
    let mut child = tokio::process::Command::new(std::env::current_exe()?)
        .arg("--jsonl")
        .arg("--data-dir")
        .arg(data_dir)
        .args(["kits", "run", "--attended", "--model", model, "--kit", kit])
        .args(["--repeats", &repeats.to_string()])
        .arg("--out")
        .arg(folder(data_dir, model, kit))
        .env(llamaengine::SIDE_ENGINE, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let leash = child.stdin.take();
    if !state().running.is_some_and(|r| r.stopping) {
        *LEASH.lock().unwrap() = leash;
    }
    let mut lines = BufReader::new(child.stdout.take().ok_or_else(no_pipe)?).lines();
    let mut errors = child.stderr.take().ok_or_else(no_pipe)?;
    // Read as it comes: a full pipe would hold the test up.
    let said = tauri::async_runtime::spawn(async move {
        let mut text = Vec::new();
        let _ = errors.read_to_end(&mut text).await;
        String::from_utf8_lossy(&text).trim().to_string()
    });
    let mut result = None;
    let mut stopped_at = None;
    loop {
        tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(line)) => {
                    let Ok(line) = serde_json::from_str::<Value>(&line) else { continue };
                    if line["type"] == "result" {
                        result = Some(outcome(&line));
                    } else {
                        update(app, |now| {
                            if let Some(run) = &mut now.running {
                                run.heard(&line["event"], Instant::now());
                            }
                        });
                    }
                }
                _ => break,
            },
            _ = tokio::time::sleep(Duration::from_secs(1)) => {
                if state().running.is_some_and(|r| r.stopping) {
                    let since = stopped_at.get_or_insert_with(Instant::now);
                    if since.elapsed() > Duration::from_secs(STOP_SECS) {
                        let _ = child.kill().await;
                        break;
                    }
                }
            }
        }
    }
    let _ = child.wait().await;
    let said = said.await.unwrap_or_default();
    result.unwrap_or_else(|| {
        let last = said.lines().last().unwrap_or_default();
        Err(AppError::Other(if last.is_empty() {
            "The test stopped before it finished.".into()
        } else {
            format!("The test stopped before it finished: {last}")
        }))
    })
}

fn no_pipe() -> AppError {
    AppError::Other("the test could not be followed".into())
}

/// The runner's last line. A model that never got to answer has no score,
/// only the reason it was left out.
fn outcome(line: &Value) -> AppResult<()> {
    if line["ok"] != true {
        let why = line["error"].as_str().unwrap_or("The test failed.");
        return Err(AppError::Other(why.into()));
    }
    let result = &line["result"];
    let scored = result["scores"].as_array().is_some_and(|s| !s.is_empty());
    match result["skipped"].as_array().and_then(|s| s.last()) {
        Some(last) if !scored => Err(AppError::Other(
            last["reason"]
                .as_str()
                .unwrap_or("None of the jobs could run.")
                .into(),
        )),
        _ => Ok(()),
    }
}

impl Running {
    /// Takes in one `KitEvent`, as its JSON.
    fn heard(&mut self, event: &Value, at: Instant) {
        let data = &event["data"];
        match event["event"].as_str().unwrap_or_default() {
            "started" => self.total = data["total"].as_u64().unwrap_or(0) as u32,
            "tryStarted" => {
                self.job = data["job"]
                    .as_str()
                    .map(|j| kitrun::job_title(&self.kit, j));
                self.pace.started = Some(at);
            }
            // A job this model can't do at all, such as one about a picture.
            "kitSkipped" => self.total = self.total.saturating_sub(self.repeats),
            "tryKept" => {
                self.done += 1;
                self.passed += u32::from(data["passed"] == true);
            }
            "tryFinished" => {
                self.done += 1;
                self.passed += u32::from(data["trial"]["ending"] == "pass");
                if let Some(started) = self.pace.started.take() {
                    self.pace.tries += 1;
                    self.pace.spent += at.duration_since(started);
                }
            }
            _ => {}
        }
        self.seconds_left = (self.pace.tries >= TIMED).then(|| {
            let each = self.pace.spent.as_secs_f64() / f64::from(self.pace.tries);
            (each * f64::from(self.total.saturating_sub(self.done))).round() as u64
        });
    }
}

/// How one model did on one kit.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tested {
    pub model: String,
    pub kit: String,
    /// Jobs passed on every try, on some, and tried.
    pub always: u32,
    pub sometimes: u32,
    pub jobs: u32,
    /// Times it went through the jobs.
    pub rounds: u32,
    /// So few passed the first time round that it isn't worth going on.
    pub stopped_early: bool,
    pub median_seconds: f64,
    pub tokens_per_second: Option<f64>,
    pub tested_at: String,
    /// It got through every job it could run.
    pub finished: bool,
    /// The jobs or Outrein have changed since.
    pub outdated: bool,
    /// Jobs it didn't always pass, by title.
    pub missed: Vec<String>,
    /// Nothing tested here is clearly better.
    pub level: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KitInfo {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub jobs: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Results {
    pub kits: Vec<KitInfo>,
    /// Best first within a kit.
    pub tested: Vec<Tested>,
}

/// Every model tested on this Mac, by kit. Any folder in `<data>/kits` with a
/// `results.json` counts, so a run from the terminal can be put there too.
pub fn results(data_dir: &Path) -> AppResult<Results> {
    let all = kits::all().map_err(AppError::Other)?;
    let machine = repro::current_machine();
    let reports: Vec<Report> = std::fs::read_dir(root(data_dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|dir| std::fs::read_to_string(dir.path().join("results.json")).ok())
        .filter_map(|text| serde_json::from_str::<Report>(&text).ok())
        .filter(|r| r.chip == machine.chip && r.memory == machine.memory_label)
        .collect();
    Ok(Results {
        kits: all
            .iter()
            .map(|k| KitInfo {
                id: k.id.clone(),
                title: k.title.clone(),
                summary: k.summary.clone(),
                jobs: k.jobs.len() as u32,
            })
            .collect(),
        tested: all
            .iter()
            .flat_map(|k| rank(&k.id, &k.hash, &reports))
            .collect(),
    })
}

fn rank(kit: &str, hash: &str, reports: &[Report]) -> Vec<Tested> {
    // The newest test of each model, with its tries for the comparison.
    let mut found: Vec<(Tested, Vec<Trial>)> = Vec::new();
    for report in reports {
        for score in report.scores.iter().filter(|s| s.kit == kit) {
            let tries: Vec<Trial> = report
                .trials
                .iter()
                .filter(|t| t.kit == kit && t.model == score.model)
                .cloned()
                .collect();
            let tested = Tested {
                model: score.model.clone(),
                kit: kit.into(),
                always: score.always,
                sometimes: score.sometimes,
                jobs: score.jobs,
                rounds: tries.iter().map(|t| t.attempt).max().unwrap_or(0),
                stopped_early: score.stopped_early || few(score.always, score.jobs),
                median_seconds: score.median_seconds,
                tokens_per_second: score.tokens_per_second,
                tested_at: report
                    .finished_at
                    .clone()
                    .unwrap_or_else(|| report.started_at.clone()),
                finished: report.finished_at.is_some() && !report.cancelled,
                outdated: report.outrein != env!("CARGO_PKG_VERSION")
                    || !report.kits.iter().any(|k| k.id == kit && k.hash == hash),
                missed: missed(kit, &tries),
                level: false,
            };
            match found.iter_mut().find(|(t, _)| t.model == tested.model) {
                Some(slot) if slot.0.tested_at < tested.tested_at => *slot = (tested, tries),
                Some(_) => {}
                None => found.push((tested, tries)),
            }
        }
    }
    let share = |t: &Tested| f64::from(t.always) / f64::from(t.jobs.max(1));
    found.sort_by(|(a, _), (b, _)| {
        (b.finished && !b.outdated)
            .cmp(&(a.finished && !a.outdated))
            .then(share(b).total_cmp(&share(a)))
            .then(b.sometimes.cmp(&a.sometimes))
            .then(a.median_seconds.total_cmp(&b.median_seconds))
    });
    // Only full tests of the same jobs can be compared.
    let fair: Vec<usize> = (0..found.len())
        .filter(|i| found[*i].0.finished && !found[*i].0.outdated)
        .collect();
    let level: Vec<bool> = fair
        .iter()
        .map(|i| {
            fair.iter()
                .all(|other| i == other || !clearly_better(kit, &found[*other].1, &found[*i].1))
        })
        .collect();
    for (i, level) in fair.into_iter().zip(level) {
        found[i].0.level = level;
    }
    found.into_iter().map(|(tested, _)| tested).collect()
}

/// The runner's own rule for giving up after the first round.
fn few(always: u32, jobs: u32) -> bool {
    jobs >= 8 && always * 4 <= jobs
}

fn clearly_better(kit: &str, a: &[Trial], b: &[Trial]) -> bool {
    let (Some(first), Some(second)) = (a.first(), b.first()) else {
        return false;
    };
    let both: Vec<Trial> = a.iter().chain(b).cloned().collect();
    kitrun::versus(&both, kit, &first.model, &second.model)
        .is_some_and(|v| v.winner.as_deref() == Some(first.model.as_str()))
}

fn missed(kit: &str, tries: &[Trial]) -> Vec<String> {
    let mut jobs: Vec<&str> = Vec::new();
    for t in tries.iter().filter(|t| t.ending != Ending::Pass) {
        if !jobs.contains(&t.job.as_str()) {
            jobs.push(&t.job);
        }
    }
    jobs.into_iter()
        .map(|job| kitrun::job_title(kit, job))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A report on the writing kit where the model passed the first `passed` jobs.
    fn report(model: &str, passed: usize, finished: &str) -> Report {
        let kit = kits::all()
            .unwrap()
            .iter()
            .find(|k| k.id == "writing")
            .unwrap();
        let trials: Vec<Value> = kit
            .jobs
            .iter()
            .enumerate()
            .map(|(i, job)| {
                json!({
                    "model": model, "digest": "d", "kit": "writing", "kitHash": kit.hash,
                    "job": job.id, "attempt": 1, "variant": 0,
                    "ending": if i < passed { "pass" } else { "fail" },
                    "missed": [], "answer": "", "seconds": 10.0, "modelSteps": 1,
                    "promptTokens": 1, "replyTokens": 1, "tokensPerSecond": 40.0,
                })
            })
            .collect();
        let machine = repro::current_machine();
        serde_json::from_value(json!({
            "schema": 1, "outrein": env!("CARGO_PKG_VERSION"),
            "startedAt": finished, "finishedAt": finished, "cancelled": false, "repeats": 1,
            "chip": machine.chip, "memory": machine.memory_label, "osVersion": "",
            "kits": [{ "id": "writing", "title": "", "version": "1", "hash": kit.hash }],
            "models": [], "versus": [], "skipped": [], "trials": trials,
            "scores": [{
                "model": model, "kit": "writing", "jobs": 12, "always": passed, "sometimes": 0,
                "tries": 12, "medianSeconds": 10.0, "tokensPerSecond": 40.0, "stoppedEarly": false,
            }],
        }))
        .unwrap()
    }

    fn ranked(reports: &[Report]) -> Vec<Tested> {
        let kit = kits::all()
            .unwrap()
            .iter()
            .find(|k| k.id == "writing")
            .unwrap();
        rank("writing", &kit.hash, reports)
    }

    #[test]
    fn ranks_models_and_says_which_are_too_close_to_call() {
        let day = "2026-12-23T10:00:00Z";
        let list = ranked(&[
            report("a", 2, day),
            report("b", 9, day),
            report("c", 10, day),
        ]);
        let order: Vec<(&str, bool)> = list.iter().map(|t| (t.model.as_str(), t.level)).collect();
        assert_eq!(order, [("c", true), ("b", true), ("a", false)]);
        assert_eq!(list[0].missed.len(), 2);
        assert!(list[2].stopped_early && !list[1].stopped_early);
    }

    #[test]
    fn the_newest_test_counts_and_old_or_unfinished_ones_rank_last() {
        let old = report("a", 12, "2026-12-01T10:00:00Z");
        let new = report("a", 6, "2026-12-23T10:00:00Z");
        let mut stale = report("b", 12, "2026-12-20T10:00:00Z");
        stale.outrein = "0.1.0".into();
        let mut half = report("c", 12, "2026-12-20T10:00:00Z");
        half.cancelled = true;
        let list = ranked(&[old, new, stale, half]);
        assert_eq!((list[0].model.as_str(), list[0].always), ("a", 6));
        assert!(list[0].level);
        assert!(list[1..].iter().all(|t| !t.level));
        assert!(list.iter().any(|t| t.model == "b" && t.outdated));
        assert!(list.iter().any(|t| t.model == "c" && !t.finished));
    }

    #[test]
    fn reads_every_folder_and_leaves_out_other_macs() {
        let dir = kits::TempDir::new("kittest").unwrap();
        let day = "2026-12-23T10:00:00Z";
        let mut other = report("elsewhere", 12, day);
        other.chip = "Some other chip".into();
        for r in [report("ollama::a/b", 9, day), other] {
            let at = folder(dir.path(), &r.scores[0].model, "writing");
            std::fs::create_dir_all(&at).unwrap();
            std::fs::write(at.join("results.json"), serde_json::to_string(&r).unwrap()).unwrap();
        }
        let found = results(dir.path()).unwrap();
        assert_eq!(found.kits.len(), 5);
        let models: Vec<&str> = found.tested.iter().map(|t| t.model.as_str()).collect();
        assert_eq!(models, ["ollama::a/b"]);
        assert_ne!(
            folder(dir.path(), "a/b", "writing"),
            folder(dir.path(), "a-b", "writing")
        );
    }

    #[test]
    fn follows_the_runners_events() {
        let mut run = Running {
            model: "m".into(),
            kit: "writing".into(),
            kit_title: "Writing".into(),
            job: None,
            done: 0,
            total: 0,
            passed: 0,
            seconds_left: None,
            stopping: false,
            started_at: 0,
            repeats: 1,
            pace: Pace::default(),
        };
        let job = &kits::all()
            .unwrap()
            .iter()
            .find(|k| k.id == "writing")
            .unwrap()
            .jobs[0];
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        run.heard(&json!({"event": "started", "data": {"total": 13}}), at(0));
        run.heard(&json!({"event": "kitSkipped", "data": {}}), at(0));
        run.heard(
            &json!({"event": "tryKept", "data": {"passed": true}}),
            at(0),
        );
        for (start, end, ending) in [(5, 15, "pass"), (15, 35, "timeout")] {
            run.heard(
                &json!({"event": "tryStarted", "data": {"job": job.id}}),
                at(start),
            );
            assert_eq!(run.job.as_deref(), Some(job.title.as_str()));
            run.heard(
                &json!({"event": "tryFinished", "data": {"trial": {"ending": ending}}}),
                at(end),
            );
        }
        assert_eq!((run.done, run.passed, run.seconds_left), (3, 2, Some(135)));

        let listed = crate::activity::model_test(run);
        assert_eq!(listed.title, "Job kit: Writing");
        assert_eq!(listed.detail, job.title);
        assert_eq!((listed.done, listed.total), (Some(3), Some(12)));
        assert!(listed.can_stop);
    }

    #[test]
    fn says_why_nothing_could_run() {
        let line = json!({"type": "result", "ok": true, "result": {"scores": [], "skipped": [{"reason": "Node isn't installed"}]}});
        assert_eq!(
            outcome(&line).unwrap_err().to_string(),
            "Node isn't installed"
        );
        let failed = json!({"type": "result", "ok": false, "error": "gone"});
        assert_eq!(outcome(&failed).unwrap_err().to_string(), "gone");
        let fine = json!({"type": "result", "ok": true, "result": {"scores": [{}], "skipped": [{"reason": "x"}]}});
        assert!(outcome(&fine).is_ok());
    }
}
