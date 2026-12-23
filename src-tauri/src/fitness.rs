//! The fitness harness: is a candidate build of Outrein better than the
//! baseline, with the same models, on the same tasks? See
//! `docs/plan-self-improvement.md` §6.
//!
//! Both builds run the everyday-task bench (`bench/run.mjs`) as separate
//! binaries, so the app in use is never touched. Results are compared per
//! task and model, the unit a change can win or lose on, with a sign test,
//! so one lucky run doesn't count as progress: a gain is "better" only when
//! it is unlikely to be noise. A task that passed every run before and none
//! after is a regression, and held-out tasks only ever answer one question:
//! did they get worse?
//!
//! Tiers keep it affordable. Tier 1 runs a small smoke slice once; tier 2
//! the whole visible bench k times; tier 3 adds the held-out tasks. A
//! candidate stops at the first tier that rejects it.
//!
//! Runs are cached by what decides their result (the binary's bytes, the
//! model build, the task files, the repeat count), so a baseline is measured
//! once per change to `main`, not once per candidate.
//!
//! Nothing here reads a model's opinion of its own work: every number comes
//! from the bench's checks.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{AppError, AppResult};

/// Below this two-sided sign-test p, a difference counts as real.
pub const SIGNIFICANT: f64 = 0.05;

/// A smoke slice of different kinds of task: a bug fix, a feature, a
/// question, an async fix, a fix from a log and a careful cleanup.
pub const SMOKE_TASKS: [&str; 6] = ["01", "03", "06", "09", "13", "20"];

/// One bench run of one task with one model, as `results.json` gives it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub task: String,
    pub model: String,
    #[serde(default)]
    pub pass: bool,
    #[serde(default)]
    pub seconds: f64,
    #[serde(default)]
    pub prompt_tokens: u64,
    #[serde(default)]
    pub reply_tokens: u64,
    #[serde(default)]
    pub held_out: bool,
}

#[derive(Deserialize)]
struct ResultsFile {
    results: Vec<Row>,
}

/// Reads the rows of a bench `results.json`.
pub fn parse_results(text: &str) -> AppResult<Vec<Row>> {
    let file: ResultsFile = serde_json::from_str(text)
        .map_err(|e| AppError::Other(format!("bench results can't be read: {e}")))?;
    Ok(file.results)
}

/// What a tier runs.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tier {
    pub level: u8,
    /// Task id prefixes; empty means every visible task.
    pub tasks: Vec<String>,
    pub repeat: u32,
    pub held_out: bool,
}

pub fn tier(level: u8, repeat: u32) -> Tier {
    match level {
        0 | 1 => Tier {
            level: 1,
            tasks: SMOKE_TASKS.iter().map(|s| s.to_string()).collect(),
            repeat: 1,
            held_out: false,
        },
        2 => Tier {
            level: 2,
            tasks: Vec::new(),
            repeat: repeat.max(1),
            held_out: false,
        },
        _ => Tier {
            level: 3,
            tasks: Vec::new(),
            repeat: repeat.max(1),
            held_out: true,
        },
    }
}

/// Numbers for one side of a comparison.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub runs: u32,
    pub passed: u32,
    pub pass_rate: f64,
    pub median_seconds: f64,
    pub tokens_per_run: f64,
}

fn stats(rows: &[&Row]) -> Stats {
    let runs = rows.len() as u32;
    let passed = rows.iter().filter(|r| r.pass).count() as u32;
    let mut secs: Vec<f64> = rows.iter().map(|r| r.seconds).collect();
    secs.sort_by(|a, b| a.total_cmp(b));
    let tokens: u64 = rows.iter().map(|r| r.prompt_tokens + r.reply_tokens).sum();
    Stats {
        runs,
        passed,
        pass_rate: if runs == 0 {
            0.0
        } else {
            passed as f64 / runs as f64
        },
        median_seconds: median(&secs),
        tokens_per_run: if runs == 0 {
            0.0
        } else {
            tokens as f64 / runs as f64
        },
    }
}

fn median(sorted: &[f64]) -> f64 {
    match sorted.len() {
        0 => 0.0,
        n if n % 2 == 1 => sorted[n / 2],
        n => (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0,
    }
}

/// Two-sided exact sign test: the chance of a split at least this uneven
/// between `wins` and `losses` if neither side were really better. Ties
/// don't count.
pub fn sign_test(wins: u32, losses: u32) -> f64 {
    let n = wins + losses;
    if n == 0 {
        return 1.0;
    }
    let k = wins.min(losses);
    // P(X <= k) for X ~ Binomial(n, 1/2), doubled.
    let mut tail = 0.0;
    let mut coef = 1.0_f64; // C(n, 0)
    for i in 0..=k {
        if i > 0 {
            coef = coef * (n - i + 1) as f64 / i as f64;
        }
        tail += coef;
    }
    (2.0 * tail / 2f64.powi(n as i32)).min(1.0)
}

/// What the numbers say about one model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Call {
    /// Better, and unlikely to be noise.
    Better,
    /// Ahead, but it could be noise.
    Noise,
    Same,
    /// Behind, but it could be noise.
    Behind,
    /// Worse, and unlikely to be noise.
    Worse,
}

/// The metric a comparison is judged on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Metric {
    /// Passes per task (higher is better).
    Pass,
    /// Median seconds per task, over tasks both builds passed.
    Seconds,
    /// Tokens per task, over tasks both builds passed.
    Tokens,
}

impl Metric {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "pass" | "bench_pass_rate" | "held_out_pass_rate" => Some(Self::Pass),
            "seconds" | "median_seconds" => Some(Self::Seconds),
            "tokens" | "tokens_per_task" => Some(Self::Tokens),
            _ => None,
        }
    }
}

/// How cheaper has to be to count as a win per task (10 %), so timing
/// jitter isn't a "win".
const CHEAPER_BY: f64 = 0.9;

/// Held-out tasks: only whether they got worse.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeldOut {
    pub runs: u32,
    pub baseline_passed: u32,
    pub candidate_passed: u32,
    pub ok: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelComparison {
    pub model: String,
    pub baseline: Stats,
    pub candidate: Stats,
    /// Tasks where the candidate did better, worse, or the same.
    pub wins: u32,
    pub losses: u32,
    pub ties: u32,
    pub p_value: f64,
    pub call: Call,
    /// Visible tasks that passed every baseline run and no candidate run.
    pub regressions: Vec<String>,
    pub held_out: Option<HeldOut>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Verdict {
    /// Keep the candidate.
    pub keep: bool,
    /// `better`, `noise`, `same`, `rejected`.
    pub kind: String,
    /// One sentence for the logbook.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub metric: Metric,
    pub models: Vec<ModelComparison>,
    pub verdict: Verdict,
}

type Key = (String, String);

fn group(rows: &[Row]) -> BTreeMap<Key, Vec<&Row>> {
    let mut map: BTreeMap<Key, Vec<&Row>> = BTreeMap::new();
    for r in rows {
        map.entry((r.model.clone(), r.task.clone()))
            .or_default()
            .push(r);
    }
    map
}

/// Per task: +1 when the candidate did better, -1 worse, 0 the same, or
/// `None` when the task can't be compared on this metric.
fn task_outcome(metric: Metric, base: &[&Row], cand: &[&Row]) -> Option<i8> {
    match metric {
        Metric::Pass => {
            let b = base.iter().filter(|r| r.pass).count() as f64 / base.len().max(1) as f64;
            let c = cand.iter().filter(|r| r.pass).count() as f64 / cand.len().max(1) as f64;
            Some(if c > b {
                1
            } else if c < b {
                -1
            } else {
                0
            })
        }
        Metric::Seconds | Metric::Tokens => {
            let value = |rows: &[&Row]| {
                let mut v: Vec<f64> = rows
                    .iter()
                    .filter(|r| r.pass)
                    .map(|r| match metric {
                        Metric::Seconds => r.seconds,
                        _ => (r.prompt_tokens + r.reply_tokens) as f64,
                    })
                    .collect();
                v.sort_by(|a, b| a.total_cmp(b));
                (!v.is_empty()).then(|| median(&v))
            };
            let (b, c) = (value(base)?, value(cand)?);
            Some(if c < b * CHEAPER_BY {
                1
            } else if b < c * CHEAPER_BY {
                -1
            } else {
                0
            })
        }
    }
}

fn call(wins: u32, losses: u32, p: f64) -> Call {
    if wins > losses {
        if p < SIGNIFICANT {
            Call::Better
        } else {
            Call::Noise
        }
    } else if losses > wins {
        if p < SIGNIFICANT {
            Call::Worse
        } else {
            Call::Behind
        }
    } else {
        Call::Same
    }
}

/// Compares a candidate's bench rows with the baseline's. Only tasks and
/// models both sides ran are compared.
pub fn compare(baseline: &[Row], candidate: &[Row], metric: Metric) -> Comparison {
    let base = group(baseline);
    let cand = group(candidate);
    let mut models: Vec<String> = candidate.iter().map(|r| r.model.clone()).collect();
    models.dedup();
    models.sort();
    models.dedup();
    let mut out = Vec::new();
    for model in models {
        let (mut wins, mut losses, mut ties) = (0, 0, 0);
        let mut regressions = Vec::new();
        let mut b_rows: Vec<&Row> = Vec::new();
        let mut c_rows: Vec<&Row> = Vec::new();
        let mut held = HeldOut {
            runs: 0,
            baseline_passed: 0,
            candidate_passed: 0,
            ok: true,
        };
        let mut any_held = false;
        for ((m, task), c) in &cand {
            if *m != model {
                continue;
            }
            let Some(b) = base.get(&(m.clone(), task.clone())) else {
                continue;
            };
            if c.first().is_some_and(|r| r.held_out) {
                any_held = true;
                held.runs += c.len() as u32;
                held.baseline_passed += b.iter().filter(|r| r.pass).count() as u32;
                held.candidate_passed += c.iter().filter(|r| r.pass).count() as u32;
                continue;
            }
            b_rows.extend(b.iter().copied());
            c_rows.extend(c.iter().copied());
            if b.iter().all(|r| r.pass) && !c.iter().any(|r| r.pass) {
                regressions.push(task.clone());
            }
            match task_outcome(metric, b, c) {
                Some(1) => wins += 1,
                Some(-1) => losses += 1,
                Some(_) => ties += 1,
                None => {}
            }
        }
        held.ok = held.candidate_passed >= held.baseline_passed;
        let p = sign_test(wins, losses);
        out.push(ModelComparison {
            model,
            baseline: stats(&b_rows),
            candidate: stats(&c_rows),
            wins,
            losses,
            ties,
            p_value: p,
            call: call(wins, losses, p),
            regressions,
            held_out: any_held.then_some(held),
        });
    }
    let verdict = verdict(&out, metric);
    Comparison {
        metric,
        models: out,
        verdict,
    }
}

fn short(model: &str) -> &str {
    model.split_once("::").map(|(_, m)| m).unwrap_or(model)
}

fn verdict(models: &[ModelComparison], metric: Metric) -> Verdict {
    let reject = |text: String| Verdict {
        keep: false,
        kind: "rejected".into(),
        text,
    };
    if models.is_empty() {
        return reject("Nothing to compare: the two runs share no tasks and models.".into());
    }
    for m in models {
        if !m.regressions.is_empty() {
            return reject(format!(
                "{} regressed on {} (passed every run before, none now).",
                short(&m.model),
                m.regressions.join(", ")
            ));
        }
        if let Some(h) = &m.held_out
            && !h.ok
        {
            return reject(format!(
                "Held-out tasks got worse with {}: {} → {} of {} runs.",
                short(&m.model),
                h.baseline_passed,
                h.candidate_passed,
                h.runs
            ));
        }
        if m.call == Call::Worse {
            return reject(format!(
                "Worse with {}: {} tasks lost, {} won (p≈{:.2}).",
                short(&m.model),
                m.losses,
                m.wins,
                m.p_value
            ));
        }
        // On a cost metric, cheaper only counts if passing didn't drop.
        if metric != Metric::Pass && m.candidate.passed < m.baseline.passed {
            return reject(format!(
                "{} passed fewer runs ({} → {}), whatever the cost.",
                short(&m.model),
                m.baseline.passed,
                m.candidate.passed
            ));
        }
    }
    let what = match metric {
        Metric::Pass => "did better",
        Metric::Seconds => "was faster",
        Metric::Tokens => "used fewer tokens",
    };
    let line = |m: &ModelComparison| {
        format!(
            "{} {what} on {} task{} and worse on {} (p≈{:.2}); {}/{} → {}/{} runs passed",
            short(&m.model),
            m.wins,
            if m.wins == 1 { "" } else { "s" },
            m.losses,
            m.p_value,
            m.baseline.passed,
            m.baseline.runs,
            m.candidate.passed,
            m.candidate.runs
        )
    };
    if let Some(m) = models.iter().find(|m| m.call == Call::Better) {
        return Verdict {
            keep: true,
            kind: "better".into(),
            text: format!("Better, likely real: {}.", line(m)),
        };
    }
    if let Some(m) = models.iter().find(|m| m.call == Call::Noise) {
        return Verdict {
            keep: false,
            kind: "noise".into(),
            text: format!("Ahead, but it could be noise: {}.", line(m)),
        };
    }
    Verdict {
        keep: false,
        kind: "same".into(),
        text: format!("No real difference: {}.", line(&models[0])),
    }
}

// ---- Running the bench ----

/// Hex SHA-256 of a file's bytes.
pub fn hash_file(path: &Path) -> AppResult<String> {
    let bytes = std::fs::read(path)
        .map_err(|e| AppError::Other(format!("could not read {}: {e}", path.display())))?;
    Ok(hex(&Sha256::digest(&bytes)))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Hash of every file under `dir` (paths and contents, in order), so any
/// change to a task, check or fixture changes it.
pub fn hash_dir(dir: &Path) -> AppResult<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
        let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let path = e.path();
            if e.file_type()?.is_dir() {
                walk(root, &path, out)?;
            } else {
                out.push(path);
            }
        }
        let _ = root;
        Ok(())
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files)
        .map_err(|e| AppError::Other(format!("could not read {}: {e}", dir.display())))?;
    let mut h = Sha256::new();
    for f in files {
        let rel = f.strip_prefix(dir).unwrap_or(&f);
        h.update(rel.to_string_lossy().as_bytes());
        h.update([0]);
        h.update(std::fs::read(&f).unwrap_or_default());
        h.update([0]);
    }
    Ok(hex(&h.finalize()))
}

/// What decides a run's result, hashed into one cache key.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunKey {
    pub binary: String,
    pub model: String,
    /// The model build as the server reports it (size and modified time), so
    /// a re-pulled model isn't mistaken for the old one.
    pub model_build: String,
    pub tasks: String,
    pub held_out: Option<String>,
    pub tier: u8,
    pub repeat: u32,
    /// Hash of a settings overlay the run used (the tune lane). Left out of
    /// the key when there is none, so plain runs keep their old ids.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<String>,
}

impl RunKey {
    pub fn id(&self) -> String {
        let json = serde_json::to_string(self).unwrap_or_default();
        hex(&Sha256::digest(json.as_bytes()))[..32].to_string()
    }
}

pub fn cached(conn: &Connection, key: &RunKey) -> AppResult<Option<Vec<Row>>> {
    let rows: Option<String> = conn
        .query_row(
            "SELECT rows FROM fitness_runs WHERE key = ?1",
            params![key.id()],
            |r| r.get(0),
        )
        .optional()?;
    Ok(rows.and_then(|r| serde_json::from_str(&r).ok()))
}

pub fn store(conn: &Connection, key: &RunKey, rows: &[Row]) -> AppResult<()> {
    conn.execute(
        "INSERT OR REPLACE INTO fitness_runs (key, binary_hash, model, tier, repeat, rows, created_at, settings)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            key.id(),
            key.binary,
            key.model,
            key.tier,
            key.repeat,
            serde_json::to_string(rows).unwrap_or_else(|_| "[]".into()),
            chrono::Utc::now().to_rfc3339(),
            key.settings
        ],
    )?;
    Ok(())
}

/// Where the bench lives and how to run it.
#[derive(Debug, Clone)]
pub struct Bench {
    /// The folder with `run.mjs` and `tasks/`.
    pub dir: PathBuf,
    pub node: String,
    pub held_out: Option<PathBuf>,
    /// PATH for the bench and the tools it starts (node, python3, git):
    /// the login shell's on macOS, since an app opened from Finder gets
    /// only the system folders.
    pub path: Option<String>,
}

impl Bench {
    /// The bench to measure with: `bench/` in `root`, `root` itself if it
    /// is the bench folder, or else the copy bundled with the app, so a
    /// project that isn't an Outrein checkout still has one.
    pub fn find(root: Option<&Path>, held_out: Option<PathBuf>) -> AppResult<Self> {
        let own = root.map(|root| {
            if root.join("run.mjs").is_file() {
                root.to_path_buf()
            } else {
                root.join("bench")
            }
        });
        let dir = match own.filter(|d| d.join("run.mjs").is_file()) {
            Some(dir) => dir,
            None => bundled_bench().ok_or_else(|| {
                AppError::Other(match root {
                    Some(root) => format!(
                        "no bench in {} and none bundled with this build; pass --bench with the folder that has run.mjs",
                        root.display()
                    ),
                    None => "no bench bundled with this build; pass --bench with the folder that has run.mjs".into(),
                })
            })?,
        };
        let path = login_path();
        let node = std::env::var("OUTREIN_NODE")
            .ok()
            .filter(|n| !n.is_empty())
            .or_else(|| which("node", path.as_deref()).map(|p| p.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "node".into());
        Ok(Self {
            dir,
            node,
            held_out,
            path,
        })
    }

    /// The arguments for one run of `bin` with `model`.
    pub fn args(&self, bin: &Path, model: &str, tier: &Tier, out: &Path) -> Vec<String> {
        let mut args = vec![
            self.dir.join("run.mjs").to_string_lossy().into_owned(),
            "--bin".into(),
            bin.to_string_lossy().into_owned(),
            "-m".into(),
            model.into(),
            "--repeat".into(),
            tier.repeat.to_string(),
            "--out".into(),
            out.to_string_lossy().into_owned(),
        ];
        for t in &tier.tasks {
            args.push("-t".into());
            args.push(t.clone());
        }
        if tier.held_out
            && let Some(h) = &self.held_out
        {
            args.push("--held-out".into());
            args.push(h.to_string_lossy().into_owned());
        }
        args
    }

    /// Runs the bench once and reads its rows. Progress goes to stderr.
    /// `overlay` is a settings file the app under test reads (the tune lane);
    /// `stop` is polled while the bench runs and kills it when true.
    pub fn run(
        &self,
        bin: &Path,
        model: &str,
        tier: &Tier,
        overlay: Option<&Path>,
        stop: Option<&StopFn>,
        on: &dyn Fn(BenchEvent<'_>),
    ) -> AppResult<Vec<Row>> {
        let out = std::env::temp_dir().join(format!("outrein-fitness-{}", uuid::Uuid::new_v4()));
        let mut cmd = Command::new(&self.node);
        if let Some(p) = &self.path {
            cmd.env("PATH", p);
        }
        cmd.args(self.args(bin, model, tier, &out))
            // run.mjs reads OUTREIN_BENCH_HELD_OUT itself; only --held-out
            // decides here, so a tier without held-out tasks never gets them.
            .env_remove("OUTREIN_BENCH_HELD_OUT")
            .env_remove(OVERLAY_ENV)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped());
        if let Some(o) = overlay {
            cmd.env(OVERLAY_ENV, o);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| {
                AppError::Other(if e.kind() == std::io::ErrorKind::NotFound {
                    "Ratchet measures with a bench that runs on Node.js, and Node isn't installed. Install it from nodejs.org or with `brew install node`, then run again.".into()
                } else {
                    format!("could not start {}: {e}", self.node)
                })
            })?;
        let (tx, lines) = std::sync::mpsc::channel();
        if let Some(err) = child.stderr.take() {
            std::thread::spawn(move || read_progress(err, &tx));
        }
        let say = |raw: &str| bench_line(raw, on);
        let status = loop {
            for l in lines.try_iter() {
                say(&l);
            }
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if stop.is_some_and(|f| f()) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_dir_all(&out);
                return Err(AppError::Other(STOPPED.into()));
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        };
        // What it wrote just before it ended. The wait is bounded in case
        // something it started still holds the pipe.
        while let Ok(l) = lines.recv_timeout(std::time::Duration::from_secs(1)) {
            say(&l);
        }
        let text = std::fs::read_to_string(out.join("results.json")).map_err(|_| {
            AppError::Other(format!(
                "the bench wrote no results (exit {}); is {} a working build?",
                status.code().unwrap_or(-1),
                bin.display()
            ))
        })?;
        let rows = parse_results(&text)?;
        let _ = std::fs::remove_dir_all(&out);
        Ok(rows)
    }
}

/// What the bench says while it runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BenchEvent<'a> {
    Start {
        n: u32,
        total: u32,
        task: &'a str,
    },
    /// `outcome` reads like "pass in 42s, 6 steps".
    End {
        n: u32,
        task: &'a str,
        outcome: &'a str,
    },
    /// Anything else, such as an error.
    Output(&'a str),
}

/// Between a task's name and how it went, in `run.mjs`'s progress lines.
const PENDING: &str = " … ";

/// Passes the bench's stderr on to ours, and sends it in pieces: a task as
/// soon as it starts (its line isn't finished yet), and every whole line.
fn read_progress(mut from: impl std::io::Read, tx: &std::sync::mpsc::Sender<String>) {
    let mut buf = [0u8; 4096];
    let mut line: Vec<u8> = Vec::new();
    while let Ok(n) = from.read(&mut buf) {
        if n == 0 {
            break;
        }
        let _ = std::io::Write::write_all(&mut std::io::stderr(), &buf[..n]);
        for &b in &buf[..n] {
            if b == b'\n' {
                let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
                line.clear();
                continue;
            }
            line.push(b);
            if line.starts_with(b"[") && line.ends_with(PENDING.as_bytes()) {
                let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
            }
        }
    }
    if !line.is_empty() {
        let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
    }
}

/// Reads "[3/60] 03-add-command · ollama::m … pass in 42s, 6 steps".
fn bench_line(raw: &str, on: &dyn Fn(BenchEvent<'_>)) {
    let parsed = || {
        let (count, rest) = raw.strip_prefix('[')?.split_once("] ")?;
        let (n, total) = count.split_once('/')?;
        let (name, outcome) = rest.split_once(PENDING)?;
        let task = name.split(" · ").next()?;
        Some((n.parse().ok()?, total.parse().ok()?, task, outcome.trim()))
    };
    match parsed() {
        Some((n, total, task, "")) => on(BenchEvent::Start { n, total, task }),
        Some((n, _, task, outcome)) => on(BenchEvent::End { n, task, outcome }),
        None if raw.trim().is_empty() => {}
        None => on(BenchEvent::Output(raw.trim())),
    }
}

/// The app's resource folder, set by the window at start-up. The headless
/// runner works it out from its own path instead.
static RESOURCE_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

pub fn set_resource_dir(dir: PathBuf) {
    let _ = RESOURCE_DIR.set(dir);
}

/// The bench bundled with the app (`bench/` in its resources), if this
/// build has one. In `Outrein.app` that is `Contents/Resources/bench`.
pub fn bundled_bench() -> Option<PathBuf> {
    let mut roots: Vec<PathBuf> = RESOURCE_DIR.get().cloned().into_iter().collect();
    if let Ok(exe) = std::env::current_exe()
        && let Some(bin_dir) = exe.parent()
    {
        // macOS: Outrein.app/Contents/{MacOS,Resources}. Linux packages:
        // /usr/bin with /usr/lib/Outrein. Otherwise beside the binary.
        roots.push(bin_dir.join("../Resources"));
        roots.push(bin_dir.join("../lib/Outrein"));
        roots.push(bin_dir.to_path_buf());
    }
    roots
        .into_iter()
        .map(|r| r.join("bench"))
        .find(|d| d.join("run.mjs").is_file() && d.join("tasks").is_dir())
        .map(|d| d.canonicalize().unwrap_or(d))
}

/// PATH from the user's login shell on macOS, so Homebrew's and nvm's
/// `node` resolve when the app was opened from Finder.
fn login_path() -> Option<String> {
    static PATH: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        if !cfg!(target_os = "macos") {
            return None;
        }
        let out = Command::new("/bin/zsh")
            .args(["-lc", "printf %s \"$PATH\""])
            .output()
            .ok()?;
        let shell = String::from_utf8(out.stdout).ok()?;
        let shell = shell.trim();
        // Keep the usual Homebrew folders even if the shell profile is bare.
        let mut parts: Vec<&str> = shell.split(':').filter(|p| !p.is_empty()).collect();
        for extra in ["/opt/homebrew/bin", "/usr/local/bin"] {
            if !parts.contains(&extra) {
                parts.push(extra);
            }
        }
        Some(parts.join(":"))
    })
    .clone()
}

/// `name` on `path` (or this process's PATH).
fn which(name: &str, path: Option<&str>) -> Option<PathBuf> {
    let path = path
        .map(str::to_string)
        .or_else(|| std::env::var("PATH").ok())?;
    path.split(':')
        .map(|d| Path::new(d).join(name))
        .find(|p| p.is_file())
}

/// One side of a comparison: rows plus whether they came from the cache.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Side {
    pub binary: String,
    pub cached: bool,
    pub runs: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TierResult {
    pub tier: Tier,
    pub comparison: Comparison,
    pub baseline: Vec<Side>,
    pub candidate: Vec<Side>,
}

/// The variable that points the app under test at a settings overlay file.
pub const OVERLAY_ENV: &str = "OUTREIN_SETTINGS_OVERLAY";
/// The error a stopped run returns.
pub const STOPPED: &str = "stopped";

pub type StopFn = dyn Fn() -> bool + Sync;

/// How far a fitness run has come, for the Ratchet log.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Progress<'a> {
    /// One side (the baseline or the candidate) of a tier begins.
    Side {
        level: u8,
        model: &'a str,
        candidate: bool,
        cached: bool,
    },
    Start {
        level: u8,
        candidate: bool,
        model: &'a str,
        n: u32,
        total: u32,
        task: &'a str,
    },
    End {
        level: u8,
        candidate: bool,
        model: &'a str,
        n: u32,
        task: &'a str,
        outcome: &'a str,
    },
    /// Anything else the bench wrote. Never sent when held-out tasks run,
    /// since an error could name one.
    Output(&'a str),
    Verdict {
        level: u8,
        text: &'a str,
    },
}

/// What a fitness run needs to know.
pub struct Request<'a> {
    pub bench: &'a Bench,
    pub baseline: &'a Path,
    pub candidate: &'a Path,
    /// Settings each side runs with, on top of a fresh app's defaults (the
    /// tune lane: the person's current settings, and those plus the change).
    pub baseline_overlay: Option<&'a Path>,
    pub candidate_overlay: Option<&'a Path>,
    /// Polled during bench runs; true stops the whole request.
    pub stop: Option<&'a StopFn>,
    pub models: &'a [String],
    /// model key → its build string (see [`RunKey::model_build`]).
    pub builds: &'a BTreeMap<String, String>,
    pub tiers: &'a [Tier],
    pub metric: Metric,
    pub use_cache: bool,
    /// Told what is running, as it happens.
    pub progress: Option<&'a dyn Fn(Progress<'_>)>,
}

/// Runs each tier in order and stops at the first that doesn't keep the
/// candidate. Bench rows are cached for both binaries.
pub fn run_tiers(
    conn: &std::sync::Mutex<Connection>,
    req: &Request<'_>,
) -> AppResult<Vec<TierResult>> {
    let tasks_hash = hash_dir(&req.bench.dir.join("tasks"))?;
    let held_hash = match &req.bench.held_out {
        Some(h) => Some(hash_dir(h)?),
        None => None,
    };
    let base_hash = hash_file(req.baseline)?;
    let cand_hash = hash_file(req.candidate)?;
    let hash_of = |o: Option<&Path>| -> AppResult<Option<String>> { o.map(hash_file).transpose() };
    let base_overlay_hash = hash_of(req.baseline_overlay)?;
    let overlay_hash = hash_of(req.candidate_overlay)?;
    let say = |p: Progress<'_>| {
        if let Some(f) = req.progress {
            f(p);
        }
    };
    let mut out = Vec::new();
    for tier in req.tiers {
        let mut base_rows = Vec::new();
        let mut cand_rows = Vec::new();
        let mut base_sides = Vec::new();
        let mut cand_sides = Vec::new();
        for model in req.models {
            for (candidate, bin, hash, overlay, settings, rows, sides) in [
                (
                    false,
                    req.baseline,
                    &base_hash,
                    req.baseline_overlay,
                    base_overlay_hash.clone(),
                    &mut base_rows,
                    &mut base_sides,
                ),
                (
                    true,
                    req.candidate,
                    &cand_hash,
                    req.candidate_overlay,
                    overlay_hash.clone(),
                    &mut cand_rows,
                    &mut cand_sides,
                ),
            ] {
                let key = RunKey {
                    binary: hash.clone(),
                    model: model.clone(),
                    model_build: req.builds.get(model).cloned().unwrap_or_default(),
                    tasks: tasks_hash.clone(),
                    held_out: if tier.held_out {
                        held_hash.clone()
                    } else {
                        None
                    },
                    tier: tier.level,
                    repeat: tier.repeat,
                    settings,
                };
                let hit = if req.use_cache {
                    cached(&conn.lock().unwrap(), &key)?
                } else {
                    None
                };
                let cached = hit.is_some();
                say(Progress::Side {
                    level: tier.level,
                    model,
                    candidate,
                    cached,
                });
                let got = match hit {
                    Some(r) => r,
                    None => {
                        eprintln!(
                            "fitness: tier {} · {} · {} …",
                            tier.level,
                            short(model),
                            bin.display()
                        );
                        let r = req.bench.run(bin, model, tier, overlay, req.stop, &|e| {
                            let level = tier.level;
                            match e {
                                BenchEvent::Start { n, total, task } => say(Progress::Start {
                                    level,
                                    candidate,
                                    model,
                                    n,
                                    total,
                                    task,
                                }),
                                BenchEvent::End { n, task, outcome } => say(Progress::End {
                                    level,
                                    candidate,
                                    model,
                                    n,
                                    task,
                                    outcome,
                                }),
                                BenchEvent::Output(_) if tier.held_out => {}
                                BenchEvent::Output(t) => say(Progress::Output(t)),
                            }
                        })?;
                        store(&conn.lock().unwrap(), &key, &r)?;
                        r
                    }
                };
                sides.push(Side {
                    binary: bin.display().to_string(),
                    cached,
                    runs: got.len(),
                });
                rows.extend(got);
            }
        }
        let comparison = compare(&base_rows, &cand_rows, req.metric);
        let keep = comparison.verdict.keep;
        say(Progress::Verdict {
            level: tier.level,
            text: &comparison.verdict.text,
        });
        out.push(TierResult {
            tier: tier.clone(),
            comparison,
            baseline: base_sides,
            candidate: cand_sides,
        });
        // Tier 1 is a smoke test: it must not reject, but it needn't prove a gain.
        let passed_smoke =
            tier.level == 1 && out.last().unwrap().comparison.verdict.kind != "rejected";
        if !keep && !passed_smoke {
            break;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(task: &str, model: &str, pass: bool) -> Row {
        Row {
            task: task.into(),
            model: model.into(),
            pass,
            seconds: 10.0,
            prompt_tokens: 1000,
            reply_tokens: 100,
            held_out: false,
        }
    }

    /// k runs of `task`, `passes` of them passing.
    fn runs(task: &str, k: u32, passes: u32) -> Vec<Row> {
        (0..k).map(|i| row(task, "ollama::m", i < passes)).collect()
    }

    #[test]
    fn sign_test_matches_the_binomial() {
        assert_eq!(sign_test(0, 0), 1.0);
        assert!((sign_test(5, 0) - 0.0625).abs() < 1e-9);
        assert!((sign_test(6, 0) - 0.03125).abs() < 1e-9);
        assert!((sign_test(8, 2) - 0.109375).abs() < 1e-9);
        assert_eq!(sign_test(3, 3), 1.0);
        assert_eq!(sign_test(2, 7), sign_test(7, 2));
    }

    #[test]
    fn one_lucky_task_is_noise_and_many_are_better() {
        let base: Vec<Row> = (1..=10)
            .flat_map(|t| runs(&format!("{t:02}"), 3, 1))
            .collect();
        let mut one = base.clone();
        one.retain(|r| r.task != "01");
        one.extend(runs("01", 3, 3));
        let c = compare(&base, &one, Metric::Pass);
        assert_eq!(c.models[0].call, Call::Noise);
        assert_eq!(c.verdict.kind, "noise");
        assert!(!c.verdict.keep);

        let many: Vec<Row> = (1..=10)
            .flat_map(|t| runs(&format!("{t:02}"), 3, if t <= 7 { 3 } else { 1 }))
            .collect();
        let c = compare(&base, &many, Metric::Pass);
        assert_eq!(c.models[0].wins, 7);
        assert_eq!(c.models[0].call, Call::Better);
        assert!(c.verdict.keep);
        assert!(c.verdict.text.contains("likely real"), "{}", c.verdict.text);
        assert_eq!(c.models[0].baseline.passed, 10);
        assert_eq!(c.models[0].candidate.passed, 24);
    }

    #[test]
    fn a_task_that_always_passed_and_now_never_does_rejects() {
        let base: Vec<Row> = (1..=10)
            .flat_map(|t| runs(&format!("{t:02}"), 3, if t == 4 { 3 } else { 0 }))
            .collect();
        let cand: Vec<Row> = (1..=10)
            .flat_map(|t| runs(&format!("{t:02}"), 3, if t == 4 { 0 } else { 3 }))
            .collect();
        let c = compare(&base, &cand, Metric::Pass);
        assert_eq!(c.models[0].call, Call::Better, "nine tasks better");
        assert_eq!(c.models[0].regressions, ["04"]);
        assert!(!c.verdict.keep);
        assert!(c.verdict.text.contains("regressed on 04"));
    }

    #[test]
    fn held_out_only_says_whether_it_got_worse() {
        let mut base: Vec<Row> = (1..=8)
            .flat_map(|t| runs(&format!("{t:02}"), 1, 0))
            .collect();
        let mut cand: Vec<Row> = (1..=8)
            .flat_map(|t| runs(&format!("{t:02}"), 1, 1))
            .collect();
        let held = |pass| Row {
            held_out: true,
            ..row("held-out-01", "ollama::m", pass)
        };
        base.push(held(true));
        cand.push(held(false));
        let c = compare(&base, &cand, Metric::Pass);
        let h = c.models[0].held_out.clone().unwrap();
        assert!(!h.ok);
        assert_eq!(c.models[0].wins, 8, "held-out rows aren't counted as tasks");
        assert!(!c.verdict.keep);
        assert!(c.verdict.text.contains("Held-out tasks got worse"));
    }

    #[test]
    fn cheaper_counts_only_when_passing_holds() {
        let base: Vec<Row> = (1..=8)
            .flat_map(|t| runs(&format!("{t:02}"), 1, 1))
            .collect();
        let fast: Vec<Row> = base
            .iter()
            .map(|r| Row {
                seconds: 6.0,
                ..r.clone()
            })
            .collect();
        let c = compare(&base, &fast, Metric::Seconds);
        assert_eq!(c.models[0].call, Call::Better);
        assert!(c.verdict.keep);
        assert!(c.verdict.text.contains("was faster on 8 tasks"));
        // Faster, but one task stopped passing.
        let mut worse = fast.clone();
        worse[0].pass = false;
        let c = compare(&base, &worse, Metric::Seconds);
        assert!(!c.verdict.keep);
        // 5 % faster is jitter, not a win.
        let jitter: Vec<Row> = base
            .iter()
            .map(|r| Row {
                seconds: 9.5,
                ..r.clone()
            })
            .collect();
        assert_eq!(compare(&base, &jitter, Metric::Seconds).models[0].ties, 8);
    }

    #[test]
    fn reads_bench_results_and_tiers() {
        let rows = parse_results(
            r#"{"meta": {}, "models": ["ollama::m"], "results": [
                {"task": "01-fix", "model": "ollama::m", "pass": true, "seconds": 12.5, "promptTokens": 900, "replyTokens": 80, "check": "PASS"},
                {"task": "held-out-01", "model": "ollama::m", "pass": false, "heldOut": true, "hidden": true}
            ]}"#,
        )
        .unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows[1].held_out);
        assert_eq!(rows[0].prompt_tokens, 900);
        assert_eq!(tier(1, 3).repeat, 1, "smoke runs once");
        assert_eq!(tier(2, 3).tasks.len(), 0);
        assert!(tier(3, 3).held_out);
        assert_eq!(Metric::parse("median_seconds"), Some(Metric::Seconds));
    }

    #[test]
    fn bench_args_and_cache_keys() {
        let dir = std::env::temp_dir().join(format!("fit-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("tasks/01-a")).unwrap();
        std::fs::write(dir.join("run.mjs"), "").unwrap();
        std::fs::write(dir.join("tasks/01-a/task.json"), "{}").unwrap();
        let bench = Bench::find(Some(&dir), Some(PathBuf::from("/secret"))).unwrap();
        let args = bench.args(
            Path::new("/b/outrein"),
            "ollama::m",
            &tier(1, 3),
            Path::new("/o"),
        );
        assert!(args.windows(2).any(|w| w == ["-t", "13"]));
        assert!(
            !args.contains(&"--held-out".to_string()),
            "tier 1 has no held-out tasks"
        );
        let args = bench.args(
            Path::new("/b/outrein"),
            "ollama::m",
            &tier(3, 3),
            Path::new("/o"),
        );
        assert!(args.windows(2).any(|w| w == ["--held-out", "/secret"]));
        assert!(args.windows(2).any(|w| w == ["--repeat", "3"]));

        let before = hash_dir(&dir.join("tasks")).unwrap();
        std::fs::write(dir.join("tasks/01-a/task.json"), "{\"x\":1}").unwrap();
        assert_ne!(before, hash_dir(&dir.join("tasks")).unwrap());

        let conn = crate::db::open_in_memory().unwrap();
        let key = RunKey {
            binary: "abc".into(),
            model: "ollama::m".into(),
            model_build: "5GB@2026-12-01".into(),
            tasks: before,
            held_out: None,
            tier: 2,
            repeat: 3,
            settings: None,
        };
        assert!(cached(&conn, &key).unwrap().is_none());
        store(&conn, &key, &runs("01", 3, 2)).unwrap();
        assert_eq!(cached(&conn, &key).unwrap().unwrap().len(), 3);
        let rebuilt = RunKey {
            model_build: "5GB@2026-12-09".into(),
            ..key
        };
        assert!(
            cached(&conn, &rebuilt).unwrap().is_none(),
            "a re-pulled model misses"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_project_without_a_bench_falls_back_to_the_bundled_one() {
        let res = std::env::temp_dir().join(format!("fit-res-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(res.join("bench/tasks/01-a")).unwrap();
        std::fs::write(res.join("bench/run.mjs"), "").unwrap();
        set_resource_dir(res.clone());
        let site = std::env::temp_dir().join(format!("fit-site-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&site).unwrap();
        let bundled = res.join("bench").canonicalize().unwrap();
        assert_eq!(Bench::find(Some(&site), None).unwrap().dir, bundled);
        assert_eq!(Bench::find(None, None).unwrap().dir, bundled);
        // A checkout's own bench still wins.
        std::fs::create_dir_all(site.join("bench")).unwrap();
        std::fs::write(site.join("bench/run.mjs"), "").unwrap();
        assert_eq!(
            Bench::find(Some(&site), None).unwrap().dir,
            site.join("bench")
        );
        let _ = std::fs::remove_dir_all(&res);
        let _ = std::fs::remove_dir_all(&site);
    }

    #[test]
    fn a_task_is_reported_when_it_starts_and_when_it_ends() {
        // The bench writes a task's line in two parts; here a read ends in
        // the middle of the "…".
        struct Parts(Vec<&'static [u8]>);
        impl std::io::Read for Parts {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.0.is_empty() {
                    return Ok(0);
                }
                let p = self.0.remove(0);
                buf[..p.len()].copy_from_slice(p);
                Ok(p.len())
            }
        }
        let start = "[3/60] 03-add · ollama::m … ".as_bytes();
        let (tx, rx) = std::sync::mpsc::channel();
        read_progress(
            Parts(vec![
                &start[..start.len() - 3],
                &start[start.len() - 3..],
                b"pass in 42s, 6 steps\nError: no",
                b" disk\n",
            ]),
            &tx,
        );
        drop(tx);
        let got = std::cell::RefCell::new(Vec::new());
        for l in rx {
            bench_line(&l, &|e| got.borrow_mut().push(format!("{e:?}")));
        }
        assert_eq!(
            got.into_inner(),
            [
                "Start { n: 3, total: 60, task: \"03-add\" }",
                "End { n: 3, task: \"03-add\", outcome: \"pass in 42s, 6 steps\" }",
                "Output(\"Error: no disk\")",
            ]
        );
    }

    /// A stand-in run.mjs: the "good" binary passes every task, the other
    /// passes only task 01. Skipped when node isn't installed.
    #[test]
    fn runs_tiers_end_to_end_and_caches_the_baseline() {
        if Command::new("node").arg("--version").output().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("fit-e2e-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("tasks/01-a")).unwrap();
        std::fs::write(dir.join("tasks/01-a/task.json"), "{}").unwrap();
        std::fs::write(
            dir.join("run.mjs"),
            r#"
import { mkdirSync, readFileSync, writeFileSync, appendFileSync } from "node:fs";
const a = process.argv.slice(2);
const get = (f) => a[a.indexOf(f) + 1];
const bin = get("--bin"), out = get("--out"), k = Number(get("--repeat"));
appendFileSync(process.env.FIT_LOG, bin + "\n");
const good = readFileSync(bin, "utf8").includes("good");
const tasks = ["01","02","03","04","05","06","07","08","09","10","11","12","13","14","15","16","17","18","19","20"];
const only = a.flatMap((x, i) => (x === "-t" ? [a[i + 1]] : []));
const results = [];
for (const t of only.length ? only : tasks)
  for (let i = 0; i < k; i++)
    results.push({ task: t, model: get("-m"), pass: good || t === "01", seconds: 5, promptTokens: 10, replyTokens: 1 });
mkdirSync(out, { recursive: true });
writeFileSync(out + "/results.json", JSON.stringify({ results }));
"#,
        )
        .unwrap();
        let base = dir.join("base-bin");
        let cand = dir.join("cand-bin");
        std::fs::write(&base, "old").unwrap();
        std::fs::write(&cand, "good").unwrap();
        let log = dir.join("calls.log");
        // SAFETY: test-only; no other test reads FIT_LOG.
        unsafe { std::env::set_var("FIT_LOG", &log) };
        let bench = Bench::find(Some(&dir), None).unwrap();
        let conn = std::sync::Mutex::new(crate::db::open_in_memory().unwrap());
        let models = vec!["ollama::m".to_string()];
        let builds = BTreeMap::new();
        let tiers = [tier(1, 2), tier(2, 2)];
        let req = Request {
            bench: &bench,
            baseline: &base,
            candidate: &cand,
            models: &models,
            builds: &builds,
            tiers: &tiers,
            metric: Metric::Pass,
            use_cache: true,
            baseline_overlay: None,
            candidate_overlay: None,
            stop: None,
            progress: None,
        };
        let out = run_tiers(&conn, &req).unwrap();
        assert_eq!(out.len(), 2, "smoke passed, so tier 2 ran");
        assert_eq!(out[1].comparison.verdict.kind, "better");
        assert_eq!(out[1].comparison.models[0].wins, 19);
        // Same request again: every side comes from the cache.
        let again = run_tiers(&conn, &req).unwrap();
        assert!(
            again
                .iter()
                .all(|t| t.baseline.iter().chain(&t.candidate).all(|s| s.cached))
        );
        let calls = std::fs::read_to_string(&log).unwrap();
        assert_eq!(
            calls.lines().count(),
            4,
            "two tiers × two binaries, once each"
        );
        // The other way round stops at tier 1's regression.
        let back = Request {
            baseline: &cand,
            candidate: &base,
            ..req
        };
        let out = run_tiers(&conn, &back).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].comparison.verdict.kind, "rejected");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
