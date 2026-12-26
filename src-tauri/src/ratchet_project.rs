//! Ratchet on your own project: the commands that measure it, found in the
//! repository, and **Measure Now**, which runs them on `main` in a separate
//! worktree and keeps the result as the project's baseline. See the plan in
//! `docs/ratchet-project.md`.
//!
//! An Outrein checkout is judged by the bench. Any other project is judged by
//! its own commands: tests, type checks, lint, a build. The charter names
//! them, the person approves them, and nothing here ever runs a command the
//! charter doesn't list.
//!
//! Measuring never touches the person's working tree. The baseline worktree
//! lives in `<data>/ratchet/worktrees/<project>/base`, is moved to the commit
//! being measured, and keeps its dependency folders between runs, so setup
//! (`npm ci` and the like) only runs again when a lockfile changes.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::charter::{Charter, ProjectCommand};
use crate::error::{AppError, AppResult};

/// What a charter is judged by: Outrein's bench, or the project's commands.
pub const TARGET_OUTREIN: &str = "outrein";
pub const TARGET_PROJECT: &str = "project";

/// Metric and gate ids that name one of the charter's commands.
pub const CMD_PREFIX: &str = "cmd:";

/// How much of a command's output is kept with its result.
const TAIL_BYTES: usize = 4_000;

/// True when `root` is a checkout of Outrein itself.
pub fn is_outrein_checkout(root: &Path) -> bool {
    crate::git::info(root)
        .root
        .is_some_and(|r| Path::new(&r).join("src-tauri").join("Cargo.toml").is_file())
}

/// What we found in a repository.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Detected {
    pub target: String,
    pub setup: String,
    pub commands: Vec<ProjectCommand>,
    /// What we looked at, for the person: "package.json (npm)", "Cargo.toml".
    pub found_in: Vec<String>,
}

fn cmd(id: &str, name: &str, run: String, pattern: &str, better: &str) -> ProjectCommand {
    ProjectCommand {
        id: id.into(),
        name: name.into(),
        run,
        pattern: pattern.into(),
        better: better.into(),
        timeout_min: 10,
        ..ProjectCommand::default()
    }
}

/// Test-count patterns for common runners. The first capture is the count.
const VITEST_COUNT: &str = r"Tests\s+(\d+) passed";
const JEST_COUNT: &str = r"Tests:\s+(?:\d+ \w+, )*(\d+) passed";
const PYTEST_COUNT: &str = r"(\d+) passed";
const CARGO_COUNT: &str = r"test result: ok\. (\d+) passed";
const GO_COUNT: &str = r"(?m)^ok\s";

/// Looks through `root` for the commands that measure it. Suggestions only:
/// the person approves each one in the charter.
pub fn detect(root: &Path) -> Detected {
    let mut d = Detected {
        target: if is_outrein_checkout(root) {
            TARGET_OUTREIN.into()
        } else {
            TARGET_PROJECT.into()
        },
        ..Default::default()
    };
    let has = |f: &str| root.join(f).exists();

    if let Some(pkg) = std::fs::read_to_string(root.join("package.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    {
        let (pm, install, run) = if has("pnpm-lock.yaml") {
            ("pnpm", "pnpm install --frozen-lockfile", "pnpm")
        } else if has("yarn.lock") {
            ("yarn", "yarn install --frozen-lockfile", "yarn")
        } else if has("bun.lockb") || has("bun.lock") {
            ("bun", "bun install --frozen-lockfile", "bun run")
        } else if has("package-lock.json") {
            ("npm", "npm ci", "npm run")
        } else {
            ("npm", "npm install", "npm run")
        };
        d.found_in.push(format!("package.json ({pm})"));
        d.setup = install.into();
        let scripts = pkg.get("scripts").and_then(|s| s.as_object());
        let script = |name: &str| scripts.and_then(|s| s.get(name)).and_then(|v| v.as_str());
        let dep = |name: &str| {
            ["dependencies", "devDependencies"]
                .iter()
                .any(|k| pkg.get(k).and_then(|o| o.get(name)).is_some())
        };
        if let Some(test) = script("test").filter(|t| !t.contains("no test specified")) {
            let pattern = if test.contains("vitest") {
                VITEST_COUNT
            } else if test.contains("jest") {
                JEST_COUNT
            } else {
                ""
            };
            let run_test = if pm == "npm" {
                "npm test".to_string()
            } else {
                format!("{run} test")
            };
            d.commands
                .push(cmd("tests", "Unit tests", run_test, pattern, "higher"));
        }
        for (s, id, name) in [
            ("typecheck", "types", "Type check"),
            ("type-check", "types", "Type check"),
            ("lint", "lint", "Lint"),
        ] {
            if script(s).is_some() && !d.commands.iter().any(|c| c.id == id) {
                d.commands
                    .push(cmd(id, name, format!("{run} {s}"), "", "higher"));
            }
        }
        if !d.commands.iter().any(|c| c.id == "types") && has("tsconfig.json") && dep("typescript")
        {
            let exec = match pm {
                "pnpm" => "pnpm exec",
                "yarn" => "yarn",
                "bun" => "bunx",
                _ => "npx",
            };
            d.commands.push(cmd(
                "types",
                "Type check",
                format!("{exec} tsc --noEmit"),
                "",
                "higher",
            ));
        }
        if script("build").is_some() {
            d.commands
                .push(cmd("build", "Build", format!("{run} build"), "", "higher"));
        }
    }

    if has("pyproject.toml") || has("pytest.ini") || has("setup.py") {
        d.found_in.push("Python project".into());
        let uv = has("uv.lock");
        if d.setup.is_empty() {
            d.setup = if uv {
                "uv sync".into()
            } else if has("requirements.txt") {
                "python3 -m pip install -r requirements.txt".into()
            } else {
                String::new()
            };
        }
        let py = if uv { "uv run " } else { "python3 -m " };
        d.commands.push(cmd(
            "pytest",
            "Python tests",
            format!("{py}pytest -q"),
            PYTEST_COUNT,
            "higher",
        ));
        let pyproject = std::fs::read_to_string(root.join("pyproject.toml")).unwrap_or_default();
        if pyproject.contains("[tool.ruff") || has("ruff.toml") {
            d.commands.push(cmd(
                "ruff",
                "Lint",
                format!("{py}ruff check ."),
                "",
                "higher",
            ));
        }
    }

    if has("Cargo.toml") {
        d.found_in.push("Cargo.toml".into());
        d.commands.push(cmd(
            "cargo-test",
            "Rust tests",
            "cargo test".into(),
            CARGO_COUNT,
            "higher",
        ));
        d.commands.push(cmd(
            "clippy",
            "Clippy",
            "cargo clippy --all-targets -- -D warnings".into(),
            "",
            "higher",
        ));
    }

    if has("go.mod") {
        d.found_in.push("go.mod".into());
        d.commands.push(cmd(
            "go-test",
            "Go tests",
            "go test ./...".into(),
            GO_COUNT,
            "higher",
        ));
        d.commands
            .push(cmd("go-vet", "Go vet", "go vet ./...".into(), "", "higher"));
    }

    if d.commands.is_empty()
        && let Ok(make) = std::fs::read_to_string(root.join("Makefile"))
        && make.lines().any(|l| l.starts_with("test:"))
    {
        d.found_in.push("Makefile".into());
        d.commands
            .push(cmd("make-test", "Tests", "make test".into(), "", "higher"));
    }
    // Go's count pattern only says "a package passed": count is meaningful
    // only as a number of matches, which a pattern can't express. Keep it
    // pass/fail.
    for c in &mut d.commands {
        if c.pattern == GO_COUNT {
            c.pattern.clear();
        }
    }
    d
}

/// Makes a drafted charter a project charter from what we found: its
/// commands become the metrics (tests first, primary) and gates, and the
/// lanes start with fix and tidy. Mission, audience, budget and off-limits
/// stay as drafted.
pub fn apply_detected(c: &mut Charter, d: &Detected) {
    c.target = d.target.clone();
    if d.target != TARGET_PROJECT {
        return;
    }
    c.setup = d.setup.clone();
    c.commands = d.commands.clone();
    c.metrics = c
        .commands
        .iter()
        .enumerate()
        .map(|(i, cmd)| crate::charter::Metric {
            id: format!("{CMD_PREFIX}{}", cmd.id),
            model: None,
            note: String::new(),
            primary: i == 0,
        })
        .collect();
    let extra: Vec<String> = c
        .gates
        .iter()
        .filter(|g| crate::charter::metric_kind(g).is_none() && !g.starts_with(CMD_PREFIX))
        .filter(|g| looks_like_command(g))
        .cloned()
        .collect();
    c.gates = c
        .commands
        .iter()
        .map(|cmd| format!("{CMD_PREFIX}{}", cmd.id))
        .chain(extra)
        .collect();
    c.lanes = vec!["fix".into(), "tidy".into()];
    c.review.mode = "draftPr".into();
}

/// A gate a model wrote that is a shell command rather than prose.
fn looks_like_command(s: &str) -> bool {
    let first = s
        .trim()
        .trim_matches('`')
        .split_whitespace()
        .next()
        .unwrap_or("");
    [
        "npm", "npx", "pnpm", "yarn", "bun", "bunx", "node", "make", "cargo", "go", "python",
        "python3", "pytest", "uv", "ruff", "tsc", "just", "./",
    ]
    .iter()
    .any(|p| first == *p || (p.ends_with('/') && first.starts_with(p)))
}

/// Suggested answers for "How would you know it got better?" and "What
/// must never get worse?" from the commands we found.
pub fn suggestions(d: &Detected) -> (Vec<String>, Vec<String>) {
    let mut better = Vec::new();
    let mut never = Vec::new();
    for c in &d.commands {
        if c.pattern.is_empty() {
            better.push(format!("`{}` passes", c.run));
        } else {
            better.push(format!("`{}` passes with more tests", c.run));
        }
        never.push(format!("`{}` keeps passing", c.run));
    }
    if d.commands.len() > 1 {
        never.insert(
            0,
            format!(
                "All of: {}",
                d.commands
                    .iter()
                    .map(|c| format!("`{}`", c.run))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
    }
    better.truncate(4);
    never.truncate(4);
    (better, never)
}

// ---- Measure Now ----

/// One command's result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandResult {
    pub id: String,
    pub name: String,
    pub run: String,
    pub passed: bool,
    /// The exit code; `None` when it was killed (timeout) or couldn't start.
    pub exit: Option<i32>,
    pub seconds: f64,
    /// The number the command's pattern read, if it has one and matched.
    pub value: Option<f64>,
    pub timed_out: bool,
    /// The end of its output, for "why did it fail?".
    pub tail: String,
    /// Every reading when the command runs more than once; `value` is the
    /// middle one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<f64>,
}

/// A whole measurement of one commit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Measurement {
    pub project_id: String,
    /// The branch or ref measured (`main`, else the checkout's HEAD).
    pub base: String,
    pub sha: String,
    pub at: String,
    /// Setup's result, when it had to run this time.
    pub setup: Option<CommandResult>,
    pub results: Vec<CommandResult>,
    pub seconds: f64,
}

#[cfg(test)]
impl Measurement {
    pub fn passed(&self) -> usize {
        self.results.iter().filter(|r| r.passed).count()
    }
}

fn measure_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("ratchet").join("measure")
}

pub fn worktree_dir(data_dir: &Path, project: &str) -> PathBuf {
    data_dir
        .join("ratchet")
        .join("worktrees")
        .join(project)
        .join("base")
}

/// The last measurement of a project, if any.
pub fn last(data_dir: &Path, project: &str) -> Option<Measurement> {
    let text =
        std::fs::read_to_string(measure_dir(data_dir).join(format!("{project}.json"))).ok()?;
    serde_json::from_str(&text).ok()
}

fn store(data_dir: &Path, m: &Measurement) -> AppResult<()> {
    let dir = measure_dir(data_dir);
    std::fs::create_dir_all(&dir)?;
    let json = serde_json::to_string_pretty(m).map_err(|e| AppError::Other(e.to_string()))?;
    std::fs::write(dir.join(format!("{}.json", m.project_id)), json)?;
    Ok(())
}

fn git(dir: &Path, args: &[&str]) -> AppResult<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| AppError::Other(format!("git: {e}")))?;
    if !out.status.success() {
        return Err(AppError::Other(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// `main` if the repository has it, else what the checkout is on.
fn base_ref(root: &Path) -> AppResult<(String, String)> {
    for name in ["main", "master"] {
        if let Ok(sha) = git(
            root,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{name}"),
            ],
        ) {
            return Ok((name.into(), sha));
        }
    }
    let sha = git(root, &["rev-parse", "HEAD"])
        .map_err(|_| AppError::Other("The project folder has no commits to measure yet.".into()))?;
    Ok(("HEAD".into(), sha))
}

/// Folders kept between measurements, so setup doesn't start from nothing.
const KEEP: [&str; 6] = [
    "node_modules",
    ".venv",
    "venv",
    "target",
    ".next/cache",
    "vendor",
];

/// Puts the baseline worktree on `sha`, creating it the first time.
fn prepare_worktree(root: &Path, dir: &Path, sha: &str) -> AppResult<()> {
    if dir.join(".git").exists() {
        git(dir, &["checkout", "--detach", "--force", sha])?;
        let mut args = vec!["clean", "-fdx"];
        for k in KEEP {
            args.push("-e");
            args.push(k);
        }
        git(dir, &args)?;
    } else {
        if let Some(parent) = dir.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // A worktree that git still lists but whose folder is gone.
        let _ = git(root, &["worktree", "prune"]);
        git(
            root,
            &[
                "worktree",
                "add",
                "--detach",
                "--force",
                &dir.to_string_lossy(),
                sha,
            ],
        )?;
    }
    // Local env files (gitignored) so builds that need them work the same.
    copy_env(root, dir);
    Ok(())
}

const LOCKFILES: [&str; 11] = [
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lockb",
    "bun.lock",
    "uv.lock",
    "poetry.lock",
    "requirements.txt",
    "Cargo.lock",
    "go.sum",
    "package.json",
];

/// What decides whether setup must run again: the setup command and the
/// lockfiles.
fn setup_key(dir: &Path, setup: &str) -> String {
    let mut h = Sha256::new();
    h.update(setup.as_bytes());
    for f in LOCKFILES {
        if let Ok(bytes) = std::fs::read(dir.join(f)) {
            h.update(f.as_bytes());
            h.update(&bytes);
        }
    }
    format!("{:x}", h.finalize())
}

/// PATH for the commands: the login shell's on macOS, so Homebrew, nvm and
/// friends resolve from an app opened in Finder.
fn shell() -> (String, Vec<String>) {
    if cfg!(target_os = "macos") {
        ("/bin/zsh".into(), vec!["-lc".into()])
    } else {
        ("/bin/sh".into(), vec!["-c".into()])
    }
}

/// Told when a command starts (`None`) and how it ended.
pub type OnCommand<'a> = &'a dyn Fn(&ProjectCommand, Option<&CommandResult>);

fn run_told(
    dir: &Path,
    c: &ProjectCommand,
    stop: &dyn Fn() -> bool,
    on: OnCommand<'_>,
) -> CommandResult {
    on(c, None);
    let r = run_command(dir, c, stop);
    on(c, Some(&r));
    r
}

/// Runs one command in `dir`, with a timeout. Never fails: a command that
/// can't start is a failed result.
pub fn run_command(dir: &Path, c: &ProjectCommand, stop: &dyn Fn() -> bool) -> CommandResult {
    let started = Instant::now();
    let (sh, mut args) = shell();
    args.push(c.run.clone());
    let log = std::env::temp_dir().join(format!("outrein-measure-{}.log", uuid::Uuid::new_v4()));
    let result = |exit: Option<i32>, timed_out: bool, out: String| {
        let passed = exit == Some(0);
        let value = if c.pattern.is_empty() {
            None
        } else {
            read_value(&c.pattern, &out)
        };
        let tail = tail(&out);
        CommandResult {
            id: c.id.clone(),
            name: c.name.clone(),
            run: c.run.clone(),
            passed,
            exit,
            seconds: (started.elapsed().as_secs_f64() * 10.0).round() / 10.0,
            value,
            timed_out,
            tail,
            values: Vec::new(),
        }
    };
    let Ok(file) = std::fs::File::create(&log) else {
        return result(None, false, "could not write the output log".into());
    };
    let Ok(err) = file.try_clone() else {
        return result(None, false, "could not write the output log".into());
    };
    let mut cmd = Command::new(&sh);
    cmd.args(&args)
        .current_dir(dir)
        .env("CI", "1")
        .env("NO_COLOR", "1")
        .env("FORCE_COLOR", "0")
        .stdin(Stdio::null())
        .stdout(file)
        .stderr(err);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own process group, so a timeout ends npm and everything it started.
        cmd.process_group(0);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return result(None, false, format!("could not start {sh}: {e}")),
    };
    let limit = Duration::from_secs(u64::from(c.timeout_min.clamp(1, 120)) * 60);
    let (exit, timed_out) = loop {
        match child.try_wait() {
            Ok(Some(status)) => break (status.code(), false),
            Ok(None) => {}
            Err(_) => break (None, false),
        }
        let over = started.elapsed() > limit;
        if over || stop() {
            kill_group(&mut child);
            break (None, over);
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let out = std::fs::read(&log)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let _ = std::fs::remove_file(&log);
    let out = if timed_out {
        format!("{out}\n[stopped after {} min]", c.timeout_min)
    } else {
        out
    };
    result(exit, timed_out, out)
}

fn kill_group(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        let pid = child.id() as i32;
        // SAFETY: plain signal to the group we created with process_group(0).
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// The number `pattern` reads from `out`: its first capture in the last
/// match (runners print a summary last), else the whole last match.
pub fn read_value(pattern: &str, out: &str) -> Option<f64> {
    let re = regex::Regex::new(pattern).ok()?;
    let caps = re.captures_iter(out).last()?;
    let text = caps.get(1).or_else(|| caps.get(0))?.as_str();
    text.trim().replace(',', "").parse().ok()
}

fn tail(out: &str) -> String {
    let out = out.trim_end();
    if out.len() <= TAIL_BYTES {
        return out.to_string();
    }
    let mut start = out.len() - TAIL_BYTES;
    while !out.is_char_boundary(start) {
        start += 1;
    }
    format!("…{}", &out[start..])
}

/// Projects being measured now, so a second click doesn't start another.
static MEASURING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Runs the charter's commands on the project's `main` in the baseline
/// worktree, and keeps the result. Blocks for as long as the commands take.
pub fn measure(
    data_dir: &Path,
    project: &str,
    root: &Path,
    c: &Charter,
    stop: &dyn Fn() -> bool,
    on: OnCommand<'_>,
) -> AppResult<Measurement> {
    if c.commands.is_empty() {
        return Err(AppError::Other(
            "The charter has no commands to measure with. Add one, or Find Commands.".into(),
        ));
    }
    {
        let mut busy = MEASURING.lock().unwrap();
        if busy.iter().any(|p| p == project) {
            return Err(AppError::Other("Already measuring this project.".into()));
        }
        busy.push(project.to_string());
    }
    struct Done<'a>(&'a str);
    impl Drop for Done<'_> {
        fn drop(&mut self) {
            MEASURING.lock().unwrap().retain(|p| p != self.0);
        }
    }
    let _done = Done(project);

    let started = Instant::now();
    let (base, sha) = base_ref(root)?;
    let dir = worktree_dir(data_dir, project);
    prepare_worktree(root, &dir, &sha)?;

    let mut setup = None;
    if !c.setup.trim().is_empty() {
        let key = setup_key(&dir, &c.setup);
        let stamp = dir.with_file_name("setup.stamp");
        if std::fs::read_to_string(&stamp).ok().as_deref() != Some(key.as_str()) {
            let r = run_told(
                &dir,
                &ProjectCommand {
                    id: "setup".into(),
                    name: "Setup".into(),
                    run: c.setup.clone(),
                    pattern: String::new(),
                    better: "higher".into(),
                    timeout_min: 20,
                    ..ProjectCommand::default()
                },
                stop,
                on,
            );
            if r.passed {
                let _ = std::fs::write(&stamp, &key);
            } else {
                let _ = std::fs::remove_file(&stamp);
            }
            setup = Some(r);
        }
    }
    let mut results = Vec::new();
    if setup.as_ref().is_none_or(|s| s.passed) {
        results = run_all(&dir, c, stop, on)?;
    }
    let m = Measurement {
        project_id: project.to_string(),
        base,
        sha: sha.chars().take(12).collect(),
        at: chrono::Utc::now().to_rfc3339(),
        setup,
        results,
        seconds: (started.elapsed().as_secs_f64() * 10.0).round() / 10.0,
    };
    store(data_dir, &m)?;
    Ok(m)
}

fn run_all(
    dir: &Path,
    c: &Charter,
    stop: &dyn Fn() -> bool,
    on: OnCommand<'_>,
) -> AppResult<Vec<CommandResult>> {
    let mut results = Vec::new();
    for cmd in &c.commands {
        if stop() {
            return Err(AppError::Other(STOPPED.into()));
        }
        results.push(run_repeated(dir, cmd, stop, on));
    }
    Ok(results)
}

/// Runs a command `repeat` times (stopping at the first failure) and keeps
/// the middle reading, with every reading in `values`.
fn run_repeated(
    dir: &Path,
    cmd: &ProjectCommand,
    stop: &dyn Fn() -> bool,
    on: OnCommand<'_>,
) -> CommandResult {
    let mut first = run_told(dir, cmd, stop, on);
    if cmd.repeat <= 1 || !first.passed {
        return first;
    }
    let mut readings: Vec<f64> = first.value.into_iter().collect();
    let mut seconds = vec![first.seconds];
    for _ in 1..cmd.repeat {
        if stop() {
            break;
        }
        let r = run_told(dir, cmd, stop, on);
        if !r.passed {
            return r;
        }
        readings.extend(r.value);
        seconds.push(r.seconds);
    }
    first.value = median(&readings);
    first.seconds = median(&seconds).unwrap_or(first.seconds);
    first.values = readings;
    first
}

fn median(xs: &[f64]) -> Option<f64> {
    if xs.is_empty() {
        return None;
    }
    let mut v = xs.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    Some(if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    })
}

/// Which way a number moved: `Some(true)` the right way, `Some(false)` the
/// wrong way, `None` not at all or within the noise. With repeated runs it
/// only moves when every reading after is past every reading before.
fn moved(b: &CommandResult, a: &CommandResult, higher: bool) -> Option<(f64, f64, bool)> {
    let (x, y) = (b.value?, a.value?);
    if (x - y).abs() <= f64::EPSILON {
        return None;
    }
    let up = (y > x) == higher;
    if b.values.len() > 1 || a.values.len() > 1 {
        let before = if b.values.is_empty() {
            vec![x]
        } else {
            b.values.clone()
        };
        let after = if a.values.is_empty() {
            vec![y]
        } else {
            a.values.clone()
        };
        let (bmin, bmax) = before
            .iter()
            .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        let (amin, amax) = after
            .iter()
            .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        let apart = if y > x { amin > bmax } else { amax < bmin };
        if !apart {
            return None;
        }
    }
    Some((x, y, up))
}

pub const STOPPED: &str = "Stopped.";

/// Runs the charter's commands in a change's own worktree (its Goal already
/// ran setup there). Not stored: it is one side of a comparison.
pub fn measure_tree(
    project: &str,
    tree: &Path,
    sha: &str,
    c: &Charter,
    stop: &dyn Fn() -> bool,
    on: OnCommand<'_>,
) -> AppResult<Measurement> {
    let started = Instant::now();
    let results = run_all(tree, c, stop, on)?;
    Ok(Measurement {
        project_id: project.to_string(),
        base: "change".into(),
        sha: sha.chars().take(12).collect(),
        at: chrono::Utc::now().to_rfc3339(),
        setup: None,
        results,
        seconds: (started.elapsed().as_secs_f64() * 10.0).round() / 10.0,
    })
}

/// The baseline for `sha`: the stored measurement when it is of that commit
/// with the same commands, else a fresh one.
pub fn baseline_for(
    data_dir: &Path,
    project: &str,
    root: &Path,
    c: &Charter,
    sha: &str,
    stop: &dyn Fn() -> bool,
    on: OnCommand<'_>,
) -> AppResult<Measurement> {
    if let Some(m) = last(data_dir, project)
        && sha.starts_with(&m.sha)
        && m.setup.as_ref().is_none_or(|s| s.passed)
        && m.results.len() == c.commands.len()
        && m.results
            .iter()
            .zip(&c.commands)
            .all(|(r, k)| r.id == k.id && r.run == k.run)
    {
        return Ok(m);
    }
    measure(data_dir, project, root, c, stop, on)
}

/// Copies the project's `.env*` files into a worktree, only those git
/// ignores, so they can never end up in a commit.
pub fn copy_env(root: &Path, dir: &Path) {
    if let Ok(entries) = std::fs::read_dir(root) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let ignored = || {
                Command::new("git")
                    .arg("-C")
                    .arg(root)
                    .args(["check-ignore", "-q", &name])
                    .stdin(Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success())
            };
            if name.starts_with(".env") && e.path().is_file() && ignored() {
                let _ = std::fs::copy(e.path(), dir.join(&name));
            }
        }
    }
}

// ---- Judging a change ----

/// Paths in your project the loop never changes, on top of the charter's
/// off-limits list: CI, the config the commands read, lockfiles.
pub const PROJECT_OFF_LIMITS: [&str; 22] = [
    ".github/**",
    ".gitlab-ci.yml",
    ".circleci/**",
    "package.json",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
    "uv.lock",
    "poetry.lock",
    "Cargo.lock",
    "go.sum",
    "pyproject.toml",
    "pytest.ini",
    "setup.cfg",
    "ruff.toml",
    "tsconfig.json",
    "vitest.config.ts",
    "jest.config.js",
    "eslint.config.js",
    ".eslintrc.json",
];

/// True for a file that holds tests.
pub fn is_test_path(path: &str) -> bool {
    let p = path.replace('\\', "/");
    let name = p.rsplit('/').next().unwrap_or(&p);
    let dirs: Vec<&str> = p.split('/').collect();
    dirs[..dirs.len().saturating_sub(1)]
        .iter()
        .any(|d| matches!(*d, "test" | "tests" | "__tests__" | "spec" | "e2e"))
        || name.contains(".test.")
        || name.contains(".spec.")
        || (name.starts_with("test_") && name.ends_with(".py"))
        || name.ends_with("_test.py")
        || name.ends_with("_test.go")
        || name.ends_with("_test.rs")
}

/// What a change in your project may not touch: the lists above, the
/// charter's own, and every test file that exists at `base` (it may add
/// new tests, never edit or delete the ones you have).
pub fn protected_paths(root: &Path, c: &Charter, base: &str) -> Vec<String> {
    let mut out: Vec<String> = PROJECT_OFF_LIMITS.iter().map(|s| s.to_string()).collect();
    for p in &c.off_limits {
        if !out.contains(p) {
            out.push(p.clone());
        }
    }
    if let Ok(files) = git(root, &["ls-tree", "-r", "--name-only", base]) {
        out.extend(
            files
                .lines()
                .filter(|f| is_test_path(f))
                .map(str::to_string),
        );
    }
    out
}

/// Markers that silence a check instead of fixing what it found.
const SUPPRESSIONS: [&str; 10] = [
    "eslint-disable",
    "@ts-ignore",
    "@ts-expect-error",
    "@ts-nocheck",
    "# noqa",
    "# type: ignore",
    "#[allow(",
    "#![allow(",
    "//nolint",
    "// nolint",
];

/// Lines a change added that silence a check, as "file: line".
pub fn suppressions(root: &Path, base: &str, head: &str) -> Vec<String> {
    let Ok(diff) = git(root, &["diff", "--unified=0", &format!("{base}..{head}")]) else {
        return Vec::new();
    };
    let mut file = String::new();
    let mut out = Vec::new();
    for line in diff.lines() {
        if let Some(f) = line.strip_prefix("+++ b/") {
            file = f.to_string();
        } else if let Some(added) = line.strip_prefix('+')
            && !line.starts_with("+++")
            && SUPPRESSIONS.iter().any(|m| added.contains(m))
        {
            out.push(format!("{file}: {}", added.trim()));
        }
    }
    out
}

/// One command, before and after.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Delta {
    pub id: String,
    pub name: String,
    pub gate: bool,
    pub before: Option<CommandResult>,
    pub after: Option<CommandResult>,
    /// `better`, `worse` or `same`.
    pub verdict: String,
    pub text: String,
}

/// The verdict on a change: kept or not, why, and each command's delta.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Judgement {
    pub keep: bool,
    pub text: String,
    pub deltas: Vec<Delta>,
}

fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v:.1}")
    }
}

/// Compares a change with its base. Rejected when a gate that passed now
/// fails, or a gate's number got worse (fewer tests is worse even if they
/// pass). Kept when nothing got worse and something got better: a command
/// that failed now passes, a number moved the right way, or the item's own
/// check passed (`check_passed`, the Goal's finish line).
///
/// `must_improve` (the tests and perf lanes) names the one command whose
/// number has to get better; then nothing else counts towards keeping.
pub fn judge(
    c: &Charter,
    base: &Measurement,
    cand: &Measurement,
    check_passed: bool,
    must_improve: Option<&str>,
) -> Judgement {
    let gate = |id: &str| c.gates.iter().any(|g| g == &format!("{CMD_PREFIX}{id}"));
    let mut deltas = Vec::new();
    for k in &c.commands {
        let before = base.results.iter().find(|r| r.id == k.id).cloned();
        let after = cand.results.iter().find(|r| r.id == k.id).cloned();
        let (verdict, text) = match (&before, &after) {
            (_, None) => ("same", format!("{} didn't run", k.name)),
            (None, Some(a)) => (
                "same",
                format!(
                    "{} {}",
                    k.name,
                    if a.passed { "passing" } else { "failing" }
                ),
            ),
            (Some(b), Some(a)) => {
                let higher = k.better != "lower";
                let num = moved(b, a, higher);
                if b.passed && !a.passed {
                    ("worse", format!("{} now failing", k.name))
                } else if !b.passed && a.passed {
                    ("better", format!("{} now passing", k.name))
                } else if let Some((x, y, up)) = num {
                    (
                        if up { "better" } else { "worse" },
                        format!("{} {} → {}", k.name, fmt_num(x), fmt_num(y)),
                    )
                } else if let (Some(x), Some(y)) = (b.value, a.value)
                    && (x - y).abs() > f64::EPSILON
                {
                    (
                        "same",
                        format!(
                            "{} {} → {}, within the noise",
                            k.name,
                            fmt_num(x),
                            fmt_num(y)
                        ),
                    )
                } else {
                    (
                        "same",
                        format!(
                            "{} still {}",
                            k.name,
                            if a.passed { "passing" } else { "failing" }
                        ),
                    )
                }
            }
        };
        deltas.push(Delta {
            id: k.id.clone(),
            name: k.name.clone(),
            gate: gate(&k.id),
            before,
            after,
            verdict: verdict.into(),
            text,
        });
    }
    let broken: Vec<&Delta> = deltas
        .iter()
        .filter(|d| d.verdict == "worse" && (d.gate || d.after.as_ref().is_some_and(|a| !a.passed)))
        .collect();
    let better: Vec<&Delta> = deltas.iter().filter(|d| d.verdict == "better").collect();
    let worse_any = deltas.iter().any(|d| d.verdict == "worse");
    let target = must_improve.map(|t| t.strip_prefix(CMD_PREFIX).unwrap_or(t));
    let target_delta = target.and_then(|t| deltas.iter().find(|d| d.id == t));
    let (keep, text) = if !broken.is_empty() {
        (
            false,
            format!(
                "Not kept: {}.",
                broken
                    .iter()
                    .map(|d| d.text.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
        )
    } else if worse_any {
        (
            false,
            format!(
                "Not kept: {}.",
                deltas
                    .iter()
                    .filter(|d| d.verdict == "worse")
                    .map(|d| d.text.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
        )
    } else if let Some(t) = target
        && target_delta.is_none_or(|d| d.verdict != "better")
    {
        (
            false,
            match target_delta {
                Some(d) => format!(
                    "Not kept: {}, and that's the number it had to move.",
                    d.text
                ),
                None => format!("Not kept: the charter has no command \"{t}\" to judge it by."),
            },
        )
    } else if !better.is_empty() {
        (
            true,
            format!(
                "{}, and nothing got worse.",
                better
                    .iter()
                    .map(|d| d.text.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
        )
    } else if check_passed {
        (
            true,
            "The item's check now passes, and every command is as good as before.".into(),
        )
    } else {
        (false, "Not kept: nothing measured got better.".into())
    };
    Judgement { keep, text, deltas }
}

// ---- Backlog items from Measure Now ----

/// A failing command becomes something to fix: lint and type errors go to
/// the tidy lane, everything else to fix. Its check is the command itself.
pub fn candidates(m: &Measurement, c: &Charter) -> Vec<crate::ratchet_backlog::Candidate> {
    m.results
        .iter()
        .filter(|r| !r.passed)
        // A held-out command is never shown to the worker as a check.
        .filter(|r| !c.commands.iter().any(|k| k.id == r.id && k.hidden))
        .map(|r| {
            let tidy = ["lint", "types", "clippy", "ruff", "go-vet", "typecheck"]
                .iter()
                .any(|t| r.id.contains(t))
                || r.run.contains("tsc")
                || r.run.contains("lint");
            let lane = if tidy && c.lanes.iter().any(|l| l == "tidy") {
                "tidy"
            } else {
                "fix"
            };
            let lines: Vec<&str> = r
                .tail
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            let gist: String = lines
                .iter()
                .rev()
                .take(3)
                .rev()
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            crate::ratchet_backlog::Candidate {
                dedupe: format!("commands:{}", r.id),
                title: format!("Make `{}` pass", r.run),
                lane: lane.into(),
                why: if r.timed_out {
                    format!("`{}` ran out of time on {}.", r.run, m.base)
                } else {
                    format!(
                        "`{}` fails on {}: {}",
                        r.run,
                        m.base,
                        gist.chars().take(280).collect::<String>()
                    )
                },
                check: r.run.clone(),
                target: Some(format!("{CMD_PREFIX}{}", r.id)),
                source: "commands".into(),
                model: None,
                evidence: 1,
                change: None,
            }
        })
        .collect()
}

// ---- Draft pull requests ----

/// Pushes a kept change's branch and opens a draft pull request with the
/// GitHub CLI. Returns its URL.
pub fn draft_pr(
    root: &Path,
    branch: &str,
    base: &str,
    title: &str,
    body: &str,
) -> Result<String, String> {
    let remote = git(root, &["remote"]).map_err(|e| e.to_string())?;
    if !remote.lines().any(|r| r == "origin") {
        return Err("the repository has no origin remote".into());
    }
    let gh = crate::gitops::gh_path().ok_or("the GitHub CLI (gh) isn't installed")?;
    git(root, &["push", "-u", "origin", branch]).map_err(|e| e.to_string())?;
    let out = Command::new(gh)
        .current_dir(root)
        .args([
            "pr", "create", "--draft", "--base", base, "--head", branch, "--title", title,
            "--body", body,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("gh: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .rev()
        .find(|l| l.starts_with("https://"))
        .map(str::to_string)
        .ok_or_else(|| "gh didn't say where the pull request is".into())
}

/// The project's folder, or a plain error.
fn folder_of(state: &crate::AppState, project: &str) -> AppResult<PathBuf> {
    let p = crate::projects::get(&state.db.lock().unwrap(), project)?
        .ok_or_else(|| AppError::Other("That project no longer exists.".into()))?;
    p.workspace
        .filter(|w| !w.trim().is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| {
            AppError::Other("Set the project's folder first: it's what gets measured.".into())
        })
}

/// What the project's folder offers, for Find Commands.
pub fn detect_saved(state: &crate::AppState, project: &str) -> AppResult<Detected> {
    Ok(detect(&folder_of(state, project)?))
}

/// Measure Now for a saved project and charter.
pub fn measure_saved(state: &crate::AppState, project: &str) -> AppResult<Measurement> {
    let root = folder_of(state, project)?;
    let r = crate::charter::load(state, project)?
        .ok_or_else(|| AppError::Other("Hone the goal into a charter first.".into()))?;
    let c = r.charter.unwrap_or_default();
    if c.target != TARGET_PROJECT {
        return Err(AppError::Other(
            "This charter is measured by the bench, not by project commands.".into(),
        ));
    }
    if crate::ratchet::run_active(&state.data_dir) {
        return Err(AppError::Other(
            "A Ratchet run is going. Measure when it ends.".into(),
        ));
    }
    // Each command has its own timeout; nothing else stops a measurement.
    let m = measure(&state.data_dir, project, &root, &c, &|| false, &|_, _| {})?;
    // What fails is the first thing worth fixing.
    let found = candidates(&m, &c);
    if !found.is_empty() {
        crate::ratchet_backlog::merge(&state.db.lock().unwrap(), project, Some(&c), found)?;
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rp-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn finds_a_next_site_s_commands() {
        let d = tmp("site");
        std::fs::write(
            d.join("package.json"),
            r#"{"scripts":{"dev":"next dev","test":"vitest run","build":"next build"},
               "devDependencies":{"typescript":"^7","vitest":"^5"}}"#,
        )
        .unwrap();
        std::fs::write(d.join("package-lock.json"), "{}").unwrap();
        std::fs::write(d.join("tsconfig.json"), "{}").unwrap();
        let got = detect(&d);
        assert_eq!(got.target, TARGET_PROJECT);
        assert_eq!(got.setup, "npm ci");
        let runs: Vec<&str> = got.commands.iter().map(|c| c.run.as_str()).collect();
        assert_eq!(runs, ["npm test", "npx tsc --noEmit", "npm run build"]);
        assert_eq!(got.commands[0].pattern, VITEST_COUNT, "vitest counts tests");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn finds_python_rust_and_go() {
        let d = tmp("poly");
        std::fs::write(d.join("pyproject.toml"), "[tool.ruff]\n").unwrap();
        std::fs::write(d.join("uv.lock"), "").unwrap();
        std::fs::write(d.join("Cargo.toml"), "[package]\n").unwrap();
        std::fs::write(d.join("go.mod"), "module x\n").unwrap();
        let got = detect(&d);
        let ids: Vec<&str> = got.commands.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "pytest",
                "ruff",
                "cargo-test",
                "clippy",
                "go-test",
                "go-vet"
            ]
        );
        assert_eq!(got.setup, "uv sync");
        assert!(
            got.commands
                .iter()
                .find(|c| c.id == "go-test")
                .unwrap()
                .pattern
                .is_empty()
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_empty_test_script_is_not_a_command() {
        let d = tmp("empty");
        std::fs::write(
            d.join("package.json"),
            r#"{"scripts":{"test":"echo \"Error: no test specified\" && exit 1"}}"#,
        )
        .unwrap();
        assert!(detect(&d).commands.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn reads_test_counts() {
        assert_eq!(
            read_value(
                VITEST_COUNT,
                " Test Files  6 passed (6)\n      Tests  41 passed (41)\n"
            ),
            Some(41.0)
        );
        assert_eq!(
            read_value(JEST_COUNT, "Tests:       2 skipped, 17 passed, 19 total"),
            Some(17.0)
        );
        assert_eq!(
            read_value(PYTEST_COUNT, "===== 12 passed in 0.31s ====="),
            Some(12.0)
        );
        assert_eq!(
            read_value(
                CARGO_COUNT,
                "test result: ok. 3 passed; 0 failed\ntest result: ok. 888 passed; 0 failed"
            ),
            Some(888.0),
            "the last summary wins"
        );
        assert_eq!(
            read_value(r"size: ([\d,]+) kB", "size: 1,204 kB"),
            Some(1204.0)
        );
        assert_eq!(read_value("(", "x"), None, "a bad pattern reads nothing");
    }

    #[test]
    fn detected_commands_become_metrics_gates_and_lanes() {
        let mut c = Charter {
            mission: "Keep the site fast and correct.".into(),
            gates: vec![
                "unit_tests".into(),
                "npm run e2e".into(),
                "the site looks good".into(),
            ],
            lanes: vec!["tune".into()],
            ..Default::default()
        };
        let d = Detected {
            target: TARGET_PROJECT.into(),
            setup: "npm ci".into(),
            commands: vec![
                cmd(
                    "tests",
                    "Unit tests",
                    "npm test".into(),
                    VITEST_COUNT,
                    "higher",
                ),
                cmd("build", "Build", "npm run build".into(), "", "higher"),
            ],
            found_in: vec![],
        };
        apply_detected(&mut c, &d);
        assert_eq!(c.target, TARGET_PROJECT);
        assert_eq!(c.metrics.len(), 2);
        assert!(c.metrics[0].primary && c.metrics[0].id == "cmd:tests");
        assert_eq!(
            c.gates,
            ["cmd:tests", "cmd:build", "npm run e2e"],
            "prose gates are dropped"
        );
        assert_eq!(c.lanes, ["fix", "tidy"]);
        assert_eq!(c.review.mode, "draftPr");
        assert!(
            crate::charter::lint(&c)
                .iter()
                .all(|f| f.level != "error" || f.text.contains("model")),
            "only the missing model blocks: {:?}",
            crate::charter::lint(&c)
        );
    }

    fn repo() -> Option<PathBuf> {
        let d = tmp("repo");
        let ok = |args: &[&str]| {
            Command::new("git")
                .arg("-C")
                .arg(&d)
                .args(args)
                .output()
                .is_ok_and(|o| o.status.success())
        };
        if !ok(&["init", "-q", "-b", "main"]) {
            return None;
        }
        std::fs::write(d.join("README.md"), "hi\n").unwrap();
        std::fs::write(d.join(".env.local"), "SECRET=1\n").unwrap();
        std::fs::write(d.join(".gitignore"), ".env.local\n").unwrap();
        ok(&["add", "."]);
        ok(&[
            "-c",
            "user.email=t@t",
            "-c",
            "user.name=t",
            "commit",
            "-qm",
            "one",
        ])
        .then_some(d)
    }

    #[test]
    fn measures_main_in_its_own_worktree() {
        let Some(root) = repo() else { return };
        let data = tmp("data");
        // The person's working tree has an uncommitted change; it must not show.
        std::fs::write(root.join("README.md"), "edited, not committed\n").unwrap();
        let c = Charter {
            target: TARGET_PROJECT.into(),
            setup: "echo installed > setup.txt".into(),
            commands: vec![
                cmd(
                    "tests",
                    "Tests",
                    "echo 'Tests  5 passed (5)'; cat README.md".into(),
                    VITEST_COUNT,
                    "higher",
                ),
                cmd("env", "Env", "grep SECRET .env.local".into(), "", "higher"),
                cmd("broken", "Broken", "echo nope; exit 2".into(), "", "higher"),
            ],
            ..Default::default()
        };
        let never = || false;
        let m = measure(&data, "p1", &root, &c, &never, &|_, _| {}).unwrap();
        assert_eq!(m.base, "main");
        assert!(
            m.setup.as_ref().is_some_and(|s| s.passed),
            "setup ran the first time"
        );
        assert_eq!(m.results[0].value, Some(5.0));
        assert!(
            m.results[0].tail.contains("hi"),
            "measured the commit, not the edit"
        );
        assert!(m.results[1].passed, "gitignored .env files are copied");
        assert_eq!(m.results[2].exit, Some(2));
        assert_eq!(m.passed(), 2);
        assert_eq!(last(&data, "p1"), Some(m));
        assert!(
            !root.join("setup.txt").exists(),
            "nothing ran in the person's folder"
        );

        let again = measure(&data, "p1", &root, &c, &never, &|_, _| {}).unwrap();
        assert!(
            again.setup.is_none(),
            "setup is skipped while the lockfiles are the same"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&data);
    }

    fn result(id: &str, passed: bool, value: Option<f64>) -> CommandResult {
        CommandResult {
            id: id.into(),
            name: id.into(),
            run: id.into(),
            passed,
            exit: Some(if passed { 0 } else { 1 }),
            seconds: 1.0,
            value,
            timed_out: false,
            tail: "line one\nerror: two".into(),
            values: vec![],
        }
    }

    fn repeated(id: &str, values: &[f64]) -> CommandResult {
        CommandResult {
            value: median(values),
            values: values.to_vec(),
            ..result(id, true, None)
        }
    }

    fn meas(results: Vec<CommandResult>) -> Measurement {
        Measurement {
            project_id: "p".into(),
            base: "main".into(),
            sha: "abc".into(),
            at: String::new(),
            setup: None,
            results,
            seconds: 1.0,
        }
    }

    fn site() -> Charter {
        Charter {
            target: TARGET_PROJECT.into(),
            commands: vec![
                cmd(
                    "tests",
                    "Unit tests",
                    "npm test".into(),
                    VITEST_COUNT,
                    "higher",
                ),
                cmd(
                    "types",
                    "Type check",
                    "npx tsc --noEmit".into(),
                    "",
                    "higher",
                ),
                cmd("size", "Bundle size", "du".into(), r"(\d+)", "lower"),
            ],
            gates: vec!["cmd:tests".into(), "cmd:types".into()],
            lanes: vec!["fix".into(), "tidy".into()],
            ..Default::default()
        }
    }

    #[test]
    fn a_fix_that_makes_a_failing_check_pass_is_kept() {
        let c = site();
        let before = meas(vec![
            result("tests", true, Some(41.0)),
            result("types", false, None),
            result("size", true, Some(900.0)),
        ]);
        let after = meas(vec![
            result("tests", true, Some(42.0)),
            result("types", true, None),
            result("size", true, Some(900.0)),
        ]);
        let j = judge(&c, &before, &after, true, None);
        assert!(j.keep, "{}", j.text);
        assert_eq!(
            j.text,
            "Unit tests 41 → 42; Type check now passing, and nothing got worse."
        );
    }

    #[test]
    fn breaking_a_gate_or_dropping_tests_is_not_kept() {
        let c = site();
        let before = meas(vec![
            result("tests", true, Some(41.0)),
            result("types", false, None),
            result("size", true, Some(900.0)),
        ]);
        let broke = meas(vec![
            result("tests", false, Some(40.0)),
            result("types", true, None),
            result("size", true, Some(900.0)),
        ]);
        let j = judge(&c, &before, &broke, true, None);
        assert!(!j.keep);
        assert!(j.text.contains("Unit tests now failing"), "{}", j.text);
        let fewer = meas(vec![
            result("tests", true, Some(39.0)),
            result("types", true, None),
            result("size", true, Some(900.0)),
        ]);
        let j = judge(&c, &before, &fewer, true, None);
        assert!(
            !j.keep && j.text.contains("Unit tests 41 → 39"),
            "fewer tests is worse: {}",
            j.text
        );
        let bigger = meas(vec![
            result("tests", true, Some(41.0)),
            result("types", true, None),
            result("size", true, Some(950.0)),
        ]);
        assert!(
            !judge(&c, &before, &bigger, true, None).keep,
            "lower-is-better numbers count too"
        );
    }

    #[test]
    fn nothing_better_is_not_kept_unless_the_check_passed() {
        let c = site();
        let m = meas(vec![
            result("tests", true, Some(41.0)),
            result("types", false, None),
            result("size", true, Some(900.0)),
        ]);
        assert!(!judge(&c, &m, &m, false, None).keep);
        assert!(
            judge(&c, &m, &m, true, None).keep,
            "the item's own check passing is the improvement"
        );
    }

    #[test]
    fn failing_commands_become_fix_and_tidy_items() {
        let c = site();
        let m = meas(vec![
            result("tests", false, None),
            result("types", false, None),
            result("size", true, Some(1.0)),
        ]);
        let found = candidates(&m, &c);
        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[0].lane.as_str(), found[0].check.as_str()),
            ("fix", "tests")
        );
        assert_eq!(found[1].lane, "tidy", "a type check goes to tidy");
        assert_eq!(found[1].dedupe, "commands:types");
        assert!(found[1].why.contains("error: two"));
    }

    #[test]
    fn repeated_runs_only_move_when_they_do_not_overlap() {
        let c = site();
        let before = meas(vec![
            result("tests", true, Some(41.0)),
            result("types", true, None),
            repeated("size", &[900.0, 910.0, 905.0]),
        ]);
        let overlap = meas(vec![
            result("tests", true, Some(41.0)),
            result("types", true, None),
            repeated("size", &[895.0, 903.0, 899.0]),
        ]);
        let j = judge(&c, &before, &overlap, false, Some("cmd:size"));
        assert!(!j.keep);
        assert!(j.text.contains("within the noise"), "{}", j.text);
        let apart = meas(vec![
            result("tests", true, Some(41.0)),
            result("types", true, None),
            repeated("size", &[850.0, 860.0, 855.0]),
        ]);
        let j = judge(&c, &before, &apart, false, Some("cmd:size"));
        assert!(j.keep, "{}", j.text);
        assert!(j.text.contains("Bundle size 905 → 855"), "{}", j.text);
    }

    #[test]
    fn a_targeted_lane_must_move_its_own_number() {
        let c = site();
        let before = meas(vec![
            result("tests", true, Some(41.0)),
            result("types", false, None),
            result("size", true, Some(900.0)),
        ]);
        let other = meas(vec![
            result("tests", true, Some(41.0)),
            result("types", true, None),
            result("size", true, Some(900.0)),
        ]);
        let j = judge(&c, &before, &other, true, Some("cmd:tests"));
        assert!(!j.keep, "fixing something else isn't adding tests");
        assert!(j.text.contains("the number it had to move"), "{}", j.text);
        let more = meas(vec![
            result("tests", true, Some(44.0)),
            result("types", false, None),
            result("size", true, Some(900.0)),
        ]);
        assert!(judge(&c, &before, &more, true, Some("cmd:tests")).keep);
    }

    #[test]
    fn a_held_out_command_never_becomes_an_item() {
        let mut c = site();
        c.commands[1].hidden = true;
        let m = meas(vec![
            result("tests", false, None),
            result("types", false, None),
            result("size", true, Some(1.0)),
        ]);
        let found = candidates(&m, &c);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].dedupe, "commands:tests");
    }

    #[test]
    fn median_and_repeats() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&[1.0, 4.0]), Some(2.5));
        assert_eq!(median(&[]), None);
    }

    #[test]
    fn knows_a_test_file() {
        for t in [
            "test/zeta.test.ts",
            "src/a.spec.tsx",
            "tests/test_x.py",
            "pkg/x_test.go",
            "src/__tests__/a.ts",
            "app/foo_test.py",
        ] {
            assert!(is_test_path(t), "{t}");
        }
        for f in [
            "src/lib/zeta.ts",
            "src/testing.ts",
            "README.md",
            "src/contest/a.ts",
        ] {
            assert!(!is_test_path(f), "{f}");
        }
    }

    #[test]
    fn existing_tests_are_protected_and_silencing_is_caught() {
        let Some(root) = repo() else { return };
        std::fs::create_dir_all(root.join("test")).unwrap();
        std::fs::write(root.join("test/a.test.ts"), "it('a')\n").unwrap();
        std::fs::write(root.join("src.ts"), "let x = 1\n").unwrap();
        let ok = |args: &[&str]| {
            Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(args)
                .output()
                .unwrap()
                .status
                .success()
        };
        ok(&["add", "."]);
        ok(&[
            "-c",
            "user.email=t@t",
            "-c",
            "user.name=t",
            "commit",
            "-qm",
            "two",
        ]);
        let base = git(&root, &["rev-parse", "HEAD"]).unwrap();
        let c = Charter {
            off_limits: vec!["data/**".into()],
            ..site()
        };
        let p = protected_paths(&root, &c, &base);
        assert!(p.contains(&"test/a.test.ts".to_string()));
        assert!(p.contains(&"data/**".to_string()) && p.contains(&"package.json".to_string()));
        assert!(!p.contains(&"src.ts".to_string()));

        std::fs::write(root.join("src.ts"), "// @ts-ignore\nlet x = 1\n").unwrap();
        ok(&[
            "-c",
            "user.email=t@t",
            "-c",
            "user.name=t",
            "commit",
            "-qam",
            "three",
        ]);
        let hits = suppressions(&root, &base, "HEAD");
        assert_eq!(hits, ["src.ts: // @ts-ignore"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_command_that_runs_too_long_is_stopped() {
        let d = tmp("slow");
        let mut c = cmd("slow", "Slow", "sleep 30".into(), "", "higher");
        c.timeout_min = 1;
        let start = Instant::now();
        let stop_after = || start.elapsed() > Duration::from_millis(300);
        let r = run_command(&d, &c, &stop_after);
        assert!(!r.passed && r.exit.is_none());
        assert!(start.elapsed() < Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(&d);
    }
}
