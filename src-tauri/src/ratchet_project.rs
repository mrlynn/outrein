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
    if let Ok(entries) = std::fs::read_dir(root) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with(".env") && e.path().is_file() {
                let _ = std::fs::copy(e.path(), dir.join(&name));
            }
        }
    }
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
            let r = run_command(
                &dir,
                &ProjectCommand {
                    id: "setup".into(),
                    name: "Setup".into(),
                    run: c.setup.clone(),
                    pattern: String::new(),
                    better: "higher".into(),
                    timeout_min: 20,
                },
                stop,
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
        for cmd in &c.commands {
            if stop() {
                return Err(AppError::Other("Stopped.".into()));
            }
            results.push(run_command(&dir, cmd, stop));
        }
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
    measure(&state.data_dir, project, &root, &c, &|| false)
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
        let m = measure(&data, "p1", &root, &c, &never).unwrap();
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

        let again = measure(&data, "p1", &root, &c, &never).unwrap();
        assert!(
            again.setup.is_none(),
            "setup is skipped while the lockfiles are the same"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&data);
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
