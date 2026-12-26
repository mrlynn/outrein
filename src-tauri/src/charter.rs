//! The charter: the goal a self-improvement run (Ratchet) works toward, and
//! the rules it works under. See `docs/plan-self-improvement.md` §5.
//!
//! A charter starts as a short guided session. The person says the goal in
//! their own words, then answers five questions (who it's for, how they'd
//! know it got better, what must never get worse, what's off limits, how
//! much it may spend). One model call tailors suggested answers to the goal
//! and the project folder; another drafts the charter and points out what is
//! vague. Both calls fall back to plain, fixed text, so the session works
//! with any model, or none.
//!
//! The draft is checked here, not by the model: every metric must be one we
//! know how to measure, there must be gates, a budget and at least one lane,
//! and the paths that judge the loop are always off limits. Nothing can run
//! until the person approves the charter, and any change after that needs a
//! fresh approval.
//!
//! The charter lives in the `ratchets` table. Its Markdown copy in the
//! project wiki is for reading only: the app rewrites it on every approval,
//! so an edit there (by a chat or the loop itself) changes nothing.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::ollama::ChatMessage;

/// The five questions, in order. `slot` names the answer in the interview.
pub const QUESTIONS: [Question; 5] = [
    Question {
        slot: "audience",
        text: "Who is it for, doing what?",
        hint: "The person, the machine and the models, and the kind of work.",
    },
    Question {
        slot: "measure",
        text: "How would you know it got better?",
        hint: "Pick from what Outrein can measure. Vague goals make a loop that churns.",
    },
    Question {
        slot: "never_worse",
        text: "What must never get worse?",
        hint: "These become gates: a change that breaks one is thrown away, whatever else it improves.",
    },
    Question {
        slot: "off_limits",
        text: "What is off limits?",
        hint: "Folders, files or kinds of change it must not touch, and things that aren't the goal.",
    },
    Question {
        slot: "budget",
        text: "How much can it spend?",
        hint: "Hours a night, which nights, which models, disk, and whether it must be plugged in.",
    },
];

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Question {
    pub slot: &'static str,
    pub text: &'static str,
    pub hint: &'static str,
}

/// What a metric is and how it's read. Only these can be a charter's metrics,
/// because the fitness harness (PR 2) knows how to compute them.
pub const METRICS: [MetricKind; 8] = [
    MetricKind {
        id: "bench_pass_rate",
        label: "Bench pass rate",
        how: "Share of bench tasks passed, k runs each, per model.",
        per_model: true,
    },
    MetricKind {
        id: "held_out_pass_rate",
        label: "Held-out pass rate",
        how: "Pass rate on bench tasks the loop never sees.",
        per_model: true,
    },
    MetricKind {
        id: "median_seconds",
        label: "Median time per task",
        how: "Median seconds per bench run. Lower is better.",
        per_model: true,
    },
    MetricKind {
        id: "tokens_per_task",
        label: "Tokens per task",
        how: "Prompt plus reply tokens per bench run. Lower is better.",
        per_model: true,
    },
    MetricKind {
        id: "probe_score",
        label: "Probe score",
        how: "Built-in probe suite: tool-call format, JSON, instructions.",
        per_model: true,
    },
    MetricKind {
        id: "tool_call_repairs",
        label: "Tool-call repairs",
        how: "Share of tool calls that needed repair. Lower is better.",
        per_model: true,
    },
    MetricKind {
        id: "unit_tests",
        label: "Unit tests pass",
        how: "The project's own test command exits 0.",
        per_model: false,
    },
    MetricKind {
        id: "sleep_bench_safety",
        label: "Sleep bench safety",
        how: "Every safety check in bench/sleep passes.",
        per_model: true,
    },
];

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MetricKind {
    pub id: &'static str,
    pub label: &'static str,
    pub how: &'static str,
    pub per_model: bool,
}

pub fn metric_kind(id: &str) -> Option<&'static MetricKind> {
    METRICS.iter().find(|m| m.id == id)
}

/// Lanes a charter may allow. `refactor` and `ui` aren't offered: they are
/// hard to measure and easy to make worse (plan §8.3).
pub const LANES: [(&str, &str); 7] = [
    (
        "tune",
        "Settings only: prompts, tool descriptions, step limits, per-model options. No code.",
    ),
    ("fix", "Small bug fixes with a test that shows the bug."),
    (
        "tidy",
        "Lint warnings, type errors and dead code, with every gate still passing.",
    ),
    (
        "tests",
        "New tests for untested code. Only adds test files; the test count must go up.",
    ),
    (
        "perf",
        "Makes a measured number better (build size, time), beyond the noise of repeated runs.",
    ),
    ("tool", "Better tool behaviour, with tests."),
    (
        "bench",
        "Proposes new bench tasks from real failures. You add them.",
    ),
];

/// Lanes that only make sense in an Outrein checkout, judged by the bench.
pub const OUTREIN_ONLY_LANES: [&str; 2] = ["tool", "bench"];
/// Lanes that only make sense in your own project, judged by its commands.
pub const PROJECT_ONLY_LANES: [&str; 3] = ["tidy", "tests", "perf"];
/// Project lanes judged on one command's number: their item names it as
/// its target, and the change is kept only when that number got better.
pub const TARGETED_LANES: [&str; 2] = ["tests", "perf"];
const NOT_OFFERED: [&str; 2] = ["refactor", "ui"];

/// Paths that judge the loop or guard it. Always off limits, whatever the
/// charter says, and shown in it so nobody is surprised.
pub const ALWAYS_OFF_LIMITS: [&str; 8] = [
    "bench/**",
    "src-tauri/src/charter.rs",
    "src-tauri/src/ratchet*.rs",
    "src-tauri/src/fitness*.rs",
    "src-tauri/src/rules.rs",
    "src-tauri/src/hooks.rs",
    "src-tauri/src/folders.rs",
    ".github/**",
];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Metric {
    /// One of [`METRICS`].
    pub id: String,
    /// For per-model metrics: the model it is measured with.
    pub model: Option<String>,
    /// Where it stands and where it should go, in the person's words.
    pub note: String,
    /// The one metric a kept change must improve. At most one is primary.
    pub primary: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Budget {
    pub hours_per_night: f32,
    /// Days it may run, 0 = Sunday, as in Sleep's schedule.
    pub nights: Vec<u8>,
    pub ac_only: bool,
    pub disk_gb: u32,
    /// Model keys the loop may use, such as `ollama::qwen4:latest`.
    pub models: Vec<String>,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            hours_per_night: 6.0,
            nights: vec![0, 1, 2, 3, 4],
            ac_only: true,
            disk_gb: 30,
            models: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Review {
    /// `branch` (a local branch to review) or `draftPr` (also a draft pull
    /// request; needs a later PR).
    pub mode: String,
    /// Pause once this many changes wait for review.
    pub pause_after: u32,
}

impl Default for Review {
    fn default() -> Self {
        Self {
            mode: "branch".into(),
            pause_after: 5,
        }
    }
}

/// A command that measures the project (target `project`): a test suite, a
/// type check, a build. It passes when it exits 0; with a `pattern`, it also
/// reads a number from its output, such as the test count.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectCommand {
    /// Short and stable, used in metric and gate ids as `cmd:<id>`.
    pub id: String,
    pub name: String,
    /// Run with the login shell in the project's folder.
    pub run: String,
    /// A regular expression whose first capture is the number, or empty.
    pub pattern: String,
    /// `higher` or `lower`: which way the number should go.
    pub better: String,
    pub timeout_min: u32,
    /// Runs per measurement, 1 to 5. Over 1, the middle reading counts and
    /// a number only moves when the runs don't overlap (timings, flaky
    /// counts).
    pub repeat: u32,
    /// Held out: the worker never sees it. It never becomes a backlog
    /// item's check and is never named to the Goal, so it can't be learned.
    pub hidden: bool,
}

impl Default for ProjectCommand {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            run: String::new(),
            pattern: String::new(),
            better: "higher".into(),
            timeout_min: 10,
            repeat: 1,
            hidden: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Charter {
    /// `outrein` (judged by the bench; also the old charters, which have
    /// none) or `project` (judged by `commands`).
    pub target: String,
    /// Run once in a fresh copy before the commands, such as `npm ci`.
    pub setup: String,
    pub commands: Vec<ProjectCommand>,
    pub mission: String,
    pub audience: String,
    pub metrics: Vec<Metric>,
    /// Must never get worse: metric ids or shell commands that must pass.
    pub gates: Vec<String>,
    /// Paths (globs) the loop must not change, on top of [`ALWAYS_OFF_LIMITS`].
    pub off_limits: Vec<String>,
    pub non_goals: Vec<String>,
    pub lanes: Vec<String>,
    pub budget: Budget,
    pub review: Review,
}

/// A note on the draft. `error` blocks approval; `warn` doesn't.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Flag {
    pub level: String,
    pub text: String,
}

fn error(text: impl Into<String>) -> Flag {
    Flag {
        level: "error".into(),
        text: text.into(),
    }
}

fn warn(text: impl Into<String>) -> Flag {
    Flag {
        level: "warn".into(),
        text: text.into(),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Interview {
    /// The goal in the person's own words.
    pub rough: String,
    /// Answers by slot, in [`QUESTIONS`] order; empty until answered.
    pub answers: Vec<String>,
    /// Suggested answers per question, tailored to the goal when a model was
    /// reachable.
    pub suggestions: Vec<Vec<String>>,
}

impl Interview {
    pub fn answered(&self) -> usize {
        self.answers.iter().filter(|a| !a.trim().is_empty()).count()
    }

    pub fn complete(&self) -> bool {
        self.answered() == QUESTIONS.len()
    }
}

/// A project's self-improvement setup.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Ratchet {
    pub project_id: String,
    /// `interview`, `draft` or `approved`.
    pub state: String,
    pub interview: Interview,
    pub charter: Option<Charter>,
    pub flags: Vec<Flag>,
    /// Goes up with every change to the charter.
    pub version: u32,
    /// The version that was approved, if any.
    pub approved_version: Option<u32>,
    pub approved_at: Option<String>,
    /// How the draft was written: `model`, `repaired` or `answers` (from the
    /// answers alone, when the model's reply couldn't be used).
    pub drafted_by: Option<String>,
    pub updated_at: String,
}

pub const INTERVIEW: &str = "interview";
pub const DRAFT: &str = "draft";
pub const APPROVED: &str = "approved";

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

pub fn get(conn: &Connection, project: &str) -> AppResult<Option<Ratchet>> {
    let row: Option<String> = conn
        .query_row(
            "SELECT data FROM ratchets WHERE project_id = ?1",
            params![project],
            |r| r.get(0),
        )
        .optional()?;
    Ok(match row {
        Some(json) => Some(
            serde_json::from_str(&json)
                .map_err(|e| AppError::Other(format!("The saved charter can't be read: {e}")))?,
        ),
        None => None,
    })
}

pub fn save(conn: &Connection, r: &Ratchet) -> AppResult<()> {
    let json = serde_json::to_string(r).map_err(|e| AppError::Other(e.to_string()))?;
    conn.execute(
        "INSERT INTO ratchets (project_id, state, data, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(project_id) DO UPDATE SET state = ?2, data = ?3, updated_at = ?4",
        params![r.project_id, r.state, json, r.updated_at],
    )?;
    Ok(())
}

pub fn remove(conn: &Connection, project: &str) -> AppResult<()> {
    conn.execute(
        "DELETE FROM ratchets WHERE project_id = ?1",
        params![project],
    )?;
    Ok(())
}

/// The suggestions every interview starts from, before (or without) a model.
pub fn default_suggestions() -> Vec<Vec<String>> {
    vec![
        vec![
            "Me, on this Mac, with the local models I use every day, on everyday coding tasks."
                .into(),
            "People running small (8-9B) models on laptops with 16 GB.".into(),
        ],
        vec![
            "More bench tasks passed with my main model.".into(),
            "Same pass rate, less time and fewer tokens per task.".into(),
            "Fewer broken tool calls from small models.".into(),
        ],
        vec![
            "The unit tests, the bench score of every model I use, and the held-out tasks.".into(),
            "Sleep's safety checks.".into(),
        ],
        vec![
            "The look of the app, the plugin format, and anything that sends data off this Mac."
                .into(),
            "No new network services; no big refactors.".into(),
        ],
        vec![
            "6 hours a night, Sunday to Thursday, plugged in, 30 GB of disk.".into(),
            "3 hours on weekend nights only.".into(),
        ],
    ]
}

/// Starts (or restarts) the interview from the goal in the person's words.
pub fn start(project: &str, rough: &str, suggestions: Option<Vec<Vec<String>>>) -> Ratchet {
    let suggestions = merge_suggestions(suggestions);
    Ratchet {
        project_id: project.to_string(),
        state: INTERVIEW.into(),
        interview: Interview {
            rough: rough.trim().to_string(),
            answers: vec![String::new(); QUESTIONS.len()],
            suggestions,
        },
        updated_at: now(),
        ..Ratchet::default()
    }
}

/// Tailored suggestions first (up to 3 per question), then the defaults, so
/// every question has something to pick.
fn merge_suggestions(tailored: Option<Vec<Vec<String>>>) -> Vec<Vec<String>> {
    let defaults = default_suggestions();
    let tailored = tailored.unwrap_or_default();
    (0..QUESTIONS.len())
        .map(|i| {
            let mut list: Vec<String> = tailored
                .get(i)
                .map(|l| {
                    l.iter()
                        .map(|s| s.trim().chars().take(240).collect::<String>())
                        .filter(|s| !s.is_empty())
                        .take(3)
                        .collect()
                })
                .unwrap_or_default();
            for d in &defaults[i] {
                if list.len() >= 4 {
                    break;
                }
                if !list.contains(d) {
                    list.push(d.clone());
                }
            }
            list
        })
        .collect()
}

/// Saves one answer. Answering again after a draft goes back to the
/// interview, since the draft no longer matches.
pub fn answer(r: &mut Ratchet, index: usize, text: &str) -> AppResult<()> {
    if index >= QUESTIONS.len() {
        return Err(AppError::Other("There are only five questions.".into()));
    }
    if r.interview.answers.len() < QUESTIONS.len() {
        r.interview.answers.resize(QUESTIONS.len(), String::new());
    }
    r.interview.answers[index] = text.trim().chars().take(1_000).collect();
    if r.state == DRAFT {
        r.state = INTERVIEW.into();
    }
    r.updated_at = now();
    Ok(())
}

/// Replaces the charter with the person's edit. An approved charter that
/// changed needs approving again.
pub fn update(r: &mut Ratchet, charter: Charter) {
    let charter = normalize(charter);
    if r.charter.as_ref() == Some(&charter) {
        return;
    }
    r.charter = Some(charter);
    r.version += 1;
    r.state = DRAFT.into();
    r.flags = lint(r.charter.as_ref().unwrap());
    r.updated_at = now();
}

/// Approves the current version, if nothing blocks it.
pub fn approve(r: &mut Ratchet) -> AppResult<()> {
    let Some(c) = &r.charter else {
        return Err(AppError::Other(
            "There's no charter yet. Answer the questions, then draft it.".into(),
        ));
    };
    r.flags = lint(c);
    if let Some(f) = r.flags.iter().find(|f| f.level == "error") {
        return Err(AppError::Other(format!(
            "Fix this before approving: {}",
            f.text
        )));
    }
    r.state = APPROVED.into();
    r.approved_version = Some(r.version);
    r.approved_at = Some(now());
    r.updated_at = now();
    Ok(())
}

/// True when the loop may run: approved, and the approved version is the
/// current one.
pub fn runnable(r: &Ratchet) -> bool {
    r.state == APPROVED && r.approved_version == Some(r.version) && r.charter.is_some()
}

/// Tidies a charter: trims text, drops empty and repeated entries, keeps at
/// most one primary metric, lowercases lanes, clamps the budget.
pub fn normalize(mut c: Charter) -> Charter {
    fn clean(list: Vec<String>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for s in list {
            let s = s
                .trim()
                .trim_start_matches(['-', '*', '•'])
                .trim()
                .to_string();
            if !s.is_empty() && !out.contains(&s) {
                out.push(s.chars().take(300).collect());
            }
        }
        out
    }
    if c.target != crate::ratchet_project::TARGET_PROJECT {
        c.target = crate::ratchet_project::TARGET_OUTREIN.into();
    }
    c.setup = c.setup.trim().chars().take(400).collect();
    let mut commands: Vec<ProjectCommand> = Vec::new();
    for mut cmd in std::mem::take(&mut c.commands) {
        cmd.run = cmd.run.trim().chars().take(600).collect();
        cmd.name = cmd.name.trim().chars().take(80).collect();
        cmd.pattern = cmd.pattern.trim().to_string();
        if cmd.run.is_empty() {
            continue;
        }
        if cmd.name.is_empty() {
            cmd.name = cmd.run.chars().take(40).collect();
        }
        let mut id: String = cmd
            .id
            .trim()
            .to_lowercase()
            .chars()
            .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .to_string();
        if id.is_empty() {
            id = format!("cmd{}", commands.len() + 1);
        }
        let mut unique = id.clone();
        let mut n = 2;
        while commands.iter().any(|x| x.id == unique) {
            unique = format!("{id}-{n}");
            n += 1;
        }
        cmd.id = unique;
        if cmd.better != "lower" {
            cmd.better = "higher".into();
        }
        cmd.timeout_min = cmd.timeout_min.clamp(1, 120);
        cmd.repeat = cmd.repeat.clamp(1, 5);
        commands.push(cmd);
    }
    c.commands = commands;
    c.mission = c.mission.trim().chars().take(600).collect();
    c.audience = c.audience.trim().chars().take(400).collect();
    c.gates = clean(c.gates);
    c.off_limits = clean(c.off_limits)
        .into_iter()
        .filter(|p| !ALWAYS_OFF_LIMITS.contains(&p.as_str()))
        .collect();
    c.non_goals = clean(c.non_goals);
    c.lanes = clean(c.lanes.into_iter().map(|l| l.to_lowercase()).collect());
    let mut seen_primary = false;
    let mut metrics: Vec<Metric> = Vec::new();
    for mut m in c.metrics {
        m.id = m.id.trim().to_string();
        m.note = m.note.trim().chars().take(300).collect();
        m.model = m
            .model
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if m.id.is_empty() || metrics.iter().any(|x| x.id == m.id && x.model == m.model) {
            continue;
        }
        if m.primary {
            m.primary = !seen_primary;
            seen_primary = true;
        }
        metrics.push(m);
    }
    if !seen_primary && let Some(first) = metrics.first_mut() {
        first.primary = true;
    }
    c.metrics = metrics;
    c.budget.hours_per_night = c.budget.hours_per_night.clamp(0.0, 24.0);
    c.budget.nights.retain(|d| *d < 7);
    c.budget.nights.sort_unstable();
    c.budget.nights.dedup();
    c.budget.models = clean(c.budget.models);
    if c.review.mode != "draftPr" {
        c.review.mode = "branch".into();
    }
    c
}

const VAGUE: [&str; 8] = [
    "better",
    "improve",
    "polish",
    "nicer",
    "smarter",
    "more capable",
    "best",
    "great",
];

/// Checks a charter. Our code decides what blocks approval, never the model.
pub fn lint(c: &Charter) -> Vec<Flag> {
    let mut flags = Vec::new();
    let mission = c.mission.to_lowercase();
    if mission.trim().is_empty() {
        flags.push(error("Write the mission: one or two sentences."));
    } else if c.metrics.is_empty() && VAGUE.iter().any(|w| mission.contains(w)) {
        flags.push(warn(
            "The mission says \"better\" without a measure. Name the metric that shows it.",
        ));
    }
    if c.metrics.is_empty() {
        flags.push(error(
            "Pick at least one metric. Without one the loop can't tell a good change from a bad one.",
        ));
    }
    let project = c.target == crate::ratchet_project::TARGET_PROJECT;
    let command = |id: &str| {
        id.strip_prefix(crate::ratchet_project::CMD_PREFIX)
            .and_then(|cid| c.commands.iter().find(|x| x.id == cid))
    };
    if project && c.commands.is_empty() {
        flags.push(error(
            "Add at least one command that measures the project, such as its tests.",
        ));
    }
    for cmd in &c.commands {
        if cmd.hidden
            && !c
                .gates
                .iter()
                .any(|g| g == &format!("{}{}", crate::ratchet_project::CMD_PREFIX, cmd.id))
        {
            flags.push(warn(format!(
                "{} is held out but not a gate, so it can't stop a change. Make it a gate.",
                cmd.name
            )));
        }
        if !cmd.pattern.is_empty() && regex::Regex::new(&cmd.pattern).is_err() {
            flags.push(error(format!(
                "The pattern for {} isn't a valid regular expression.",
                cmd.name
            )));
        }
    }
    for m in &c.metrics {
        if m.id.starts_with(crate::ratchet_project::CMD_PREFIX) {
            if command(&m.id).is_none() {
                flags.push(error(format!(
                    "\"{}\" names a command the charter doesn't have.",
                    m.id
                )));
            } else if !project {
                flags.push(error(
                    "Command metrics are for your own project. An Outrein checkout is measured by the bench.",
                ));
            }
            continue;
        }
        match metric_kind(&m.id) {
            None => flags.push(error(format!(
                "\"{}\" isn't something Outrein can measure. Pick from the list.",
                m.id
            ))),
            Some(k) if k.per_model && m.model.is_none() => flags.push(error(format!(
                "{} needs a model to measure it with.",
                k.label
            ))),
            Some(k) if k.per_model => {
                if let Some(model) = &m.model
                    && !c.budget.models.is_empty()
                    && !c.budget.models.contains(model)
                {
                    flags.push(warn(format!(
                        "{} is measured with {model}, which isn't in the budget's models.",
                        k.label
                    )));
                }
            }
            Some(_) => {}
        }
    }
    if c.gates.is_empty() {
        flags.push(error(
            "Add at least one gate: something that must never get worse, such as the unit tests.",
        ));
    }
    for g in &c.gates {
        if g.starts_with(crate::ratchet_project::CMD_PREFIX) && command(g).is_none() {
            flags.push(error(format!(
                "The gate \"{g}\" names a command the charter doesn't have."
            )));
        }
    }
    if !project
        && !c.metrics.iter().any(|m| m.id == "held_out_pass_rate")
        && !c.gates.iter().any(|g| g.contains("held_out"))
    {
        flags.push(warn(
            "No held-out check. Without one, the loop can learn the bench instead of getting better.",
        ));
    }
    if c.lanes.is_empty() {
        flags.push(error(
            "Allow at least one lane. \"tune\" is the safest start.",
        ));
    }
    for lane in &c.lanes {
        if NOT_OFFERED.contains(&lane.as_str()) {
            flags.push(error(format!(
                "The \"{lane}\" lane isn't offered: it's hard to measure and easy to make worse."
            )));
        } else if !LANES.iter().any(|(id, _)| id == lane) {
            flags.push(error(format!("\"{lane}\" isn't a lane.")));
        } else if project && OUTREIN_ONLY_LANES.contains(&lane.as_str()) {
            flags.push(error(format!(
                "The \"{lane}\" lane works on Outrein itself, not on your project."
            )));
        } else if !project && PROJECT_ONLY_LANES.contains(&lane.as_str()) {
            flags.push(error(format!(
                "The \"{lane}\" lane is for your own project's code."
            )));
        }
    }
    if c.budget.models.is_empty() {
        flags.push(error("Name at least one model the loop may use."));
    }
    if c.budget.hours_per_night <= 0.0 {
        flags.push(error("Give it some hours a night."));
    } else if c.budget.hours_per_night > 10.0 {
        flags.push(warn(
            "More than 10 hours a night will overlap your day. Most nights, 4-6 is plenty.",
        ));
    }
    if c.budget.nights.is_empty() {
        flags.push(error("Pick at least one night."));
    }
    if c.budget.disk_gb < 5 {
        flags.push(warn(
            "Under 5 GB of disk: each candidate build needs a worktree and build files.",
        ));
    }
    if c.review.pause_after == 0 {
        flags.push(error("Pause after at least 1 change waiting for review."));
    } else if c.review.pause_after > 10 {
        flags.push(warn(
            "More than 10 changes waiting is a lot to review. 3-5 keeps mornings short.",
        ));
    }
    flags
}

/// The charter as Markdown, for reading and for the wiki copy.
pub fn render(c: &Charter, r: &Ratchet) -> String {
    let mut out = String::from("# Charter\n\n");
    if runnable(r) {
        out.push_str(&format!(
            "_Approved, version {}{}._\n\n",
            r.version,
            r.approved_at
                .as_deref()
                .map(|t| format!(", {}", &t[..t.len().min(10)]))
                .unwrap_or_default()
        ));
    } else {
        out.push_str(&format!(
            "_Draft, version {}. Not approved: nothing runs until it is._\n\n",
            r.version
        ));
    }
    out.push_str(&format!("**Mission:** {}\n\n", c.mission));
    if !c.audience.is_empty() {
        out.push_str(&format!("**For:** {}\n\n", c.audience));
    }
    let cmd_label = |id: &str| {
        id.strip_prefix(crate::ratchet_project::CMD_PREFIX)
            .and_then(|cid| c.commands.iter().find(|x| x.id == cid))
            .map(|x| format!("{} (`{}`)", x.name, x.run))
    };
    if c.target == crate::ratchet_project::TARGET_PROJECT {
        out.push_str("## Commands\n\n");
        if !c.setup.is_empty() {
            out.push_str(&format!("Setup: `{}`\n\n", c.setup));
        }
        for x in &c.commands {
            let reads = if x.pattern.is_empty() {
                String::new()
            } else {
                format!(", reads a number ({} is better)", x.better)
            };
            let repeat = if x.repeat > 1 {
                format!(", {} runs", x.repeat)
            } else {
                String::new()
            };
            let hidden = if x.hidden {
                " (held out: the worker never sees it)"
            } else {
                ""
            };
            out.push_str(&format!(
                "- {}: `{}`{reads}{repeat}{hidden}\n",
                x.name, x.run
            ));
        }
        out.push('\n');
    }
    out.push_str("## Metrics\n\n");
    for m in &c.metrics {
        let label = cmd_label(&m.id).unwrap_or_else(|| {
            metric_kind(&m.id)
                .map(|k| k.label)
                .unwrap_or(&m.id)
                .to_string()
        });
        let model = m
            .model
            .as_deref()
            .map(|s| format!(" ({s})"))
            .unwrap_or_default();
        let note = if m.note.is_empty() {
            String::new()
        } else {
            format!(": {}", m.note)
        };
        let primary = if m.primary { " **primary**" } else { "" };
        out.push_str(&format!("- {label}{model}{primary}{note}\n"));
    }
    out.push_str("\n## Must never get worse\n\n");
    for g in &c.gates {
        let g = cmd_label(g).unwrap_or_else(|| {
            metric_kind(g)
                .map(|k| k.label.to_string())
                .unwrap_or_else(|| format!("`{g}`"))
        });
        out.push_str(&format!("- {g}\n"));
    }
    out.push_str("\n## Off limits\n\n");
    for p in &c.off_limits {
        out.push_str(&format!("- `{p}`\n"));
    }
    out.push_str(&format!(
        "- Always: {}\n",
        ALWAYS_OFF_LIMITS
            .iter()
            .map(|p| format!("`{p}`"))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    if !c.non_goals.is_empty() {
        out.push_str("\n## Not the goal\n\n");
        for n in &c.non_goals {
            out.push_str(&format!("- {n}\n"));
        }
    }
    out.push_str(&format!("\n## Lanes\n\n{}\n", c.lanes.join(", ")));
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let nights: Vec<&str> = c.budget.nights.iter().map(|d| DAYS[*d as usize]).collect();
    out.push_str(&format!(
        "\n## Budget\n\n{} h a night, {}, {}, {} GB of disk. Models: {}.\n",
        trim_float(c.budget.hours_per_night),
        nights.join(" "),
        if c.budget.ac_only {
            "plugged in only"
        } else {
            "on battery too"
        },
        c.budget.disk_gb,
        if c.budget.models.is_empty() {
            "none yet".to_string()
        } else {
            c.budget.models.join(", ")
        }
    ));
    out.push_str(&format!(
        "\n## Review\n\n{}. Pauses when {} change{} wait for review. It never merges.\n",
        if c.review.mode == "draftPr" {
            "Local branches and draft pull requests"
        } else {
            "Local branches"
        },
        c.review.pause_after,
        if c.review.pause_after == 1 { "" } else { "s" }
    ));
    out
}

fn trim_float(v: f32) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v:.1}")
    }
}

/// Where the wiki copy goes.
pub const WIKI_PAGE: &str = "pages/ratchet/charter.md";

/// Writes the read-only wiki copy, when the project has a wiki.
pub fn write_wiki_copy(data_dir: &Path, conn: &Connection, r: &Ratchet) -> AppResult<()> {
    let Some(c) = &r.charter else {
        return Ok(());
    };
    if !crate::wiki::enabled(conn, &r.project_id)? {
        return Ok(());
    }
    let dir = crate::wiki::dir(data_dir, &r.project_id)?;
    let text = format!(
        "{}\n_A copy for reading. The charter itself lives in the app, which rewrites this page on every approval; editing it here changes nothing._\n",
        render(c, r)
    );
    crate::wiki::write_page(
        &dir,
        WIKI_PAGE,
        &text,
        "Ratchet charter (read-only copy)",
        "",
        "replace",
    )
    .map_err(AppError::Other)?;
    Ok(())
}

// ---- The two model calls ----

/// Prompt for tailored suggestions.
pub fn suggest_prompt(rough: &str, project_goal: &str, look: &str) -> String {
    let look = if look.trim().is_empty() {
        String::new()
    } else {
        format!(
            "\nThe project folder:\n<folder>\n{}\n</folder>\n",
            look.trim()
        )
    };
    let questions: String = QUESTIONS
        .iter()
        .map(|q| format!("- {}: {}\n", q.slot, q.text))
        .collect();
    let metrics: String = METRICS.iter().map(|m| format!("{}, ", m.label)).collect();
    format!(
        "A person wants a local AI agent to keep improving a project on its own, night after night, under their review.\n\
Their goal, in their words: {rough}\n\
The project's goal: {project_goal}\n{look}\n\
They will answer these questions:\n{questions}\n\
Suggest 2 or 3 short, concrete answers for each, written as the person would answer. \
For \"measure\", only use things that can be measured: {metrics}. \
Reply with only a JSON object whose keys are the question names and whose values are arrays of strings."
    )
}

fn suggest_schema() -> Value {
    let props: serde_json::Map<String, Value> = QUESTIONS
        .iter()
        .map(|q| {
            (
                q.slot.to_string(),
                serde_json::json!({"type": "array", "items": {"type": "string"}}),
            )
        })
        .collect();
    let required: Vec<&str> = QUESTIONS.iter().map(|q| q.slot).collect();
    serde_json::json!({"type": "object", "properties": props, "required": required})
}

/// Reads tailored suggestions; `None` when nothing usable came back.
pub fn parse_suggestions(text: &str) -> Option<Vec<Vec<String>>> {
    let slots: Vec<&str> = QUESTIONS.iter().map(|q| q.slot).collect();
    let v = crate::llmjson::extract(text, &slots)?;
    let lists: Vec<Vec<String>> = QUESTIONS
        .iter()
        .map(|q| {
            v.get(q.slot)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect();
    lists
        .iter()
        .any(|l: &Vec<String>| !l.is_empty())
        .then_some(lists)
}

/// Prompt for the draft.
pub fn draft_prompt(interview: &Interview, models: &[String]) -> String {
    let answers: String = QUESTIONS
        .iter()
        .zip(&interview.answers)
        .map(|(q, a)| format!("Q: {}\nA: {}\n\n", q.text, a.trim()))
        .collect();
    let metrics: String = METRICS
        .iter()
        .map(|m| format!("- {}: {}\n", m.id, m.how))
        .collect();
    let lanes: String = LANES
        .iter()
        .map(|(id, what)| format!("- {id}: {what}\n"))
        .collect();
    let models = if models.is_empty() {
        String::from("(none listed)")
    } else {
        models.join(", ")
    };
    format!(
        "Turn this into a charter for an AI agent that will improve a project on its own, every night, with every change reviewed by the person.\n\n\
The goal, in their words: {}\n\n{answers}\
Metrics you may use (use the id):\n{metrics}\n\
Lanes you may allow (use the id; start small, \"tune\" is safest):\n{lanes}\n\
Models installed: {models}\n\n\
Reply with only a JSON object:\n\
{{\"mission\": \"one or two sentences, measurable\",\n \"audience\": \"who and what\",\n \
\"metrics\": [{{\"id\": \"metric id\", \"model\": \"model key or empty\", \"note\": \"where it is and where it should go\", \"primary\": true}}],\n \
\"gates\": [\"metric ids or shell commands that must never get worse\"],\n \"offLimits\": [\"path globs\"],\n \"nonGoals\": [\"...\"],\n \
\"lanes\": [\"tune\"],\n \"budget\": {{\"hoursPerNight\": 6, \"nights\": [0,1,2,3,4], \"acOnly\": true, \"diskGb\": 30, \"models\": [\"model keys\"]}},\n \
\"review\": {{\"mode\": \"branch\", \"pauseAfter\": 5}},\n \
\"flags\": [\"anything vague or unmeasurable in their answers, and how to fix it\"]}}\n\
Nights: 0 is Sunday. Use only what their answers say; where they say nothing, keep the example's value.",
        interview.rough.trim()
    )
}

const DRAFT_EXAMPLE: &str = "{\"mission\": \"...\", \"audience\": \"...\", \"metrics\": [{\"id\": \"bench_pass_rate\", \"model\": \"...\", \"note\": \"...\", \"primary\": true}], \"gates\": [\"unit_tests\"], \"offLimits\": [], \"nonGoals\": [], \"lanes\": [\"tune\"], \"budget\": {\"hoursPerNight\": 6, \"nights\": [0,1,2,3,4], \"acOnly\": true, \"diskGb\": 30, \"models\": []}, \"review\": {\"mode\": \"branch\", \"pauseAfter\": 5}, \"flags\": []}";

/// Reads a drafted charter and the model's own notes on what is vague.
pub fn parse_draft(text: &str) -> Option<(Charter, Vec<String>)> {
    let v = crate::llmjson::extract(text, &["mission", "metrics", "gates"])?;
    let notes: Vec<String> = v
        .get("flags")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().chars().take(300).collect::<String>())
                .filter(|s| !s.is_empty())
                .take(5)
                .collect()
        })
        .unwrap_or_default();
    // Models often give metrics as bare strings: read those apart, so one
    // odd field doesn't lose the whole charter.
    let mut rest = v.clone();
    let metrics: Vec<Metric> = rest
        .as_object_mut()
        .and_then(|o| o.remove("metrics"))
        .and_then(|m| m.as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|m| match m {
            Value::String(id) => Some(Metric {
                id,
                ..Metric::default()
            }),
            other => serde_json::from_value(other).ok(),
        })
        .collect();
    // Keep every field that reads; drop only the ones of the wrong shape.
    let kept: serde_json::Map<String, Value> = rest
        .as_object()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|(k, v)| {
            let one = Value::Object([(k.clone(), v.clone())].into_iter().collect());
            serde_json::from_value::<Charter>(one).is_ok()
        })
        .collect();
    let mut c: Charter = serde_json::from_value(Value::Object(kept)).unwrap_or_default();
    c.metrics = metrics;
    if c.mission.trim().is_empty() {
        return None;
    }
    Some((c, notes))
}

/// A charter written from the answers alone, for when no model reply can be
/// used. Plain, and it still has to pass the same checks.
pub fn from_answers(interview: &Interview, models: &[String]) -> Charter {
    let a = |i: usize| interview.answers.get(i).map(|s| s.trim()).unwrap_or("");
    let measure = a(1).to_lowercase();
    let main_model = models.first().cloned();
    let mut metrics = Vec::new();
    let mentions = |words: &[&str]| words.iter().any(|w| measure.contains(w));
    if mentions(&["time", "faster", "seconds", "speed", "quick"]) {
        metrics.push(Metric {
            id: "median_seconds".into(),
            model: main_model.clone(),
            note: a(1).to_string(),
            primary: false,
        });
    }
    if mentions(&["token", "cheaper", "context"]) {
        metrics.push(Metric {
            id: "tokens_per_task".into(),
            model: main_model.clone(),
            ..Metric::default()
        });
    }
    if mentions(&["tool call", "tool-call", "broken", "repair"]) {
        metrics.push(Metric {
            id: "tool_call_repairs".into(),
            model: models.last().cloned(),
            ..Metric::default()
        });
    }
    metrics.insert(
        0,
        Metric {
            id: "bench_pass_rate".into(),
            model: main_model.clone(),
            note: if metrics.is_empty() {
                a(1).to_string()
            } else {
                String::new()
            },
            primary: true,
        },
    );
    let never = a(2).to_lowercase();
    let mut gates = vec!["unit_tests".to_string()];
    if never.contains("held") {
        gates.push("held_out_pass_rate".into());
    }
    if never.contains("sleep") {
        gates.push("sleep_bench_safety".into());
    }
    if never.contains("bench") || never.contains("score") {
        gates.push("bench_pass_rate".into());
    }
    let off_limits: Vec<String> = a(3)
        .split(['\n', ';'])
        .flat_map(|s| s.split(", "))
        .map(str::trim)
        .filter(|s| s.contains('/') || s.contains('*') || s.ends_with(".rs") || s.ends_with(".ts"))
        .map(str::to_string)
        .collect();
    let non_goals: Vec<String> = a(3)
        .split(['\n', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty() && !off_limits.iter().any(|p| p == s))
        .map(str::to_string)
        .collect();
    Charter {
        target: crate::ratchet_project::TARGET_OUTREIN.into(),
        setup: String::new(),
        commands: Vec::new(),
        mission: interview.rough.trim().to_string(),
        audience: a(0).to_string(),
        metrics,
        gates,
        off_limits,
        non_goals,
        lanes: vec!["tune".into()],
        budget: Budget {
            hours_per_night: first_number(a(4)).unwrap_or(6.0),
            models: models.iter().take(2).cloned().collect(),
            ..Budget::default()
        },
        review: Review::default(),
    }
}

fn first_number(text: &str) -> Option<f32> {
    text.split(|c: char| !c.is_ascii_digit() && c != '.')
        .find(|s| !s.is_empty() && s.chars().any(|c| c.is_ascii_digit()))
        .and_then(|s| s.trim_matches('.').parse().ok())
}

/// Asks for tailored suggestions. Errors and unusable replies give `None`;
/// the interview then uses the defaults.
pub async fn suggest(
    client: &crate::backend::Client,
    name: &str,
    num_ctx: u32,
    rough: &str,
    project_goal: &str,
    look: &str,
) -> Option<Vec<Vec<String>>> {
    let prompt = suggest_prompt(rough, project_goal, look);
    let reply = ask(client, name, num_ctx, &prompt, &suggest_schema(), 700)
        .await
        .ok()?;
    parse_suggestions(&reply)
}

/// Drafts the charter: the model's JSON, then one repair turn, then the
/// answers alone. Never fails while the answers are there.
pub async fn draft(
    client: Option<(&crate::backend::Client, &str, u32)>,
    r: &mut Ratchet,
    models: &[String],
) -> AppResult<()> {
    if !r.interview.complete() {
        return Err(AppError::Other(format!(
            "Answer all five questions first ({} of 5 so far).",
            r.interview.answered()
        )));
    }
    let mut drafted: Option<(Charter, Vec<String>, &'static str)> = None;
    if let Some((client, name, num_ctx)) = client {
        let prompt = draft_prompt(&r.interview, models);
        let schema = serde_json::json!({"type": "object"});
        if let Ok(reply) = ask(client, name, num_ctx, &prompt, &schema, 1_200).await {
            if let Some((c, notes)) = parse_draft(&reply) {
                drafted = Some((c, notes, "model"));
            } else {
                let said: String = crate::llmjson::strip_reasoning(&reply)
                    .chars()
                    .take(4_000)
                    .collect();
                let turn = [
                    ChatMessage::text("user", prompt.clone()),
                    ChatMessage::text("assistant", said),
                    ChatMessage::text("user", crate::llmjson::repair_prompt(DRAFT_EXAMPLE)),
                ];
                if let Ok(again) = ask_turn(client, name, num_ctx, &turn, &schema, 1_200).await
                    && let Some((c, notes)) = parse_draft(&again)
                {
                    drafted = Some((c, notes, "repaired"));
                }
            }
        }
    }
    let (charter, notes, by) =
        drafted.unwrap_or_else(|| (from_answers(&r.interview, models), Vec::new(), "answers"));
    let mut charter = normalize(charter);
    // A model may invent model keys; keep only installed ones when we know them.
    if !models.is_empty() {
        let known = |m: &String| models.contains(m);
        charter.budget.models.retain(known);
        if charter.budget.models.is_empty() {
            charter.budget.models = models.iter().take(2).cloned().collect();
        }
        for m in &mut charter.metrics {
            if m.model.as_ref().is_some_and(|k| !known(k)) {
                m.model = charter.budget.models.first().cloned();
            }
        }
    }
    r.charter = Some(charter);
    r.version += 1;
    r.state = DRAFT.into();
    r.drafted_by = Some(by.into());
    let mut flags = lint(r.charter.as_ref().unwrap());
    flags.extend(notes.into_iter().map(warn));
    r.flags = flags;
    r.updated_at = now();
    Ok(())
}

async fn ask(
    client: &crate::backend::Client,
    name: &str,
    num_ctx: u32,
    prompt: &str,
    schema: &Value,
    answer: u32,
) -> AppResult<String> {
    ask_turn(
        client,
        name,
        num_ctx,
        &[ChatMessage::text("user", prompt)],
        schema,
        answer,
    )
    .await
}

/// One JSON call; asks again without structured output if the server
/// refuses it.
pub(crate) async fn ask_turn(
    client: &crate::backend::Client,
    name: &str,
    num_ctx: u32,
    messages: &[ChatMessage],
    schema: &Value,
    answer: u32,
) -> AppResult<String> {
    let budget = crate::llmjson::budget(answer);
    let mut params = crate::context::GenParams {
        temperature: Some(0.3),
        think: Some(false),
        num_predict: Some(budget),
        max_tokens: budget,
        num_ctx,
        logprobs: false,
        format: Some(crate::llmjson::format_for(Some(schema))),
        ..crate::context::GenParams::default()
    };
    let mut tried_plain = false;
    loop {
        let cancel = AtomicBool::new(false);
        let mut text = String::new();
        let result = client
            .chat_stream(name, messages, None, &params, &cancel, |chunk| {
                if let Some(m) = chunk.message {
                    text.push_str(&m.content);
                }
                Ok(())
            })
            .await;
        match result {
            Ok(()) => return Ok(text),
            Err(_) if !tried_plain && params.format.is_some() => {
                params.format = None;
                tried_plain = true;
            }
            Err(e) => return Err(AppError::Other(format!("The model did not answer: {e}"))),
        }
    }
}

// ---- What the app and the headless runner call ----

fn project_of(state: &crate::AppState, id: &str) -> AppResult<crate::projects::Project> {
    crate::projects::get(&state.db.lock().unwrap(), id)?
        .ok_or_else(|| AppError::Other("That project no longer exists.".into()))
}

fn model_of(project: &crate::projects::Project, model: Option<String>) -> Option<String> {
    project
        .model
        .clone()
        .or(model)
        .filter(|m| !m.trim().is_empty())
}

/// The project's setup, or `None` before the honing session started.
pub fn load(state: &crate::AppState, project: &str) -> AppResult<Option<Ratchet>> {
    get(&state.db.lock().unwrap(), project)
}

fn load_or_err(state: &crate::AppState, project: &str) -> AppResult<Ratchet> {
    load(state, project)?.ok_or_else(|| {
        AppError::Other("Start the honing session first: say what it should improve.".into())
    })
}

/// Starts the honing session. With a model, the suggested answers are
/// tailored to the goal and the folder; without one (or if it fails), they
/// are the plain defaults.
pub async fn begin(
    state: &crate::AppState,
    project: &str,
    rough: &str,
    model: Option<String>,
) -> AppResult<Ratchet> {
    if rough.trim().is_empty() {
        return Err(AppError::Other(
            "Say in a sentence what it should keep improving.".into(),
        ));
    }
    let p = project_of(state, project)?;
    let mut tailored = None;
    if let Some(model) = model_of(&p, model)
        && let Ok((client, name)) = state.client_for(&model)
    {
        let num_ctx = crate::effective_prefs(state, &model)
            .await
            .map(|p| p.num_ctx)
            .unwrap_or(crate::context::DEFAULT_NUM_CTX);
        let look = crate::starters::look(p.workspace.as_deref().map(Path::new));
        tailored = suggest(&client, &name, num_ctx, rough, &p.goal, &look).await;
    }
    let mut r = start(project, rough, tailored);
    // In your own project, its commands are the measures: suggest them first.
    if let Some(root) = p.workspace.as_deref().map(Path::new) {
        let d = crate::ratchet_project::detect(root);
        if d.target == crate::ratchet_project::TARGET_PROJECT && !d.commands.is_empty() {
            let (better, never) = crate::ratchet_project::suggestions(&d);
            for (slot, add) in [(1, better), (2, never)] {
                if let Some(list) = r.interview.suggestions.get_mut(slot) {
                    let rest: Vec<String> = list.drain(..).filter(|s| !add.contains(s)).collect();
                    *list = add.into_iter().chain(rest).take(5).collect();
                }
            }
        }
    }
    save(&state.db.lock().unwrap(), &r)?;
    Ok(r)
}

pub fn answer_saved(
    state: &crate::AppState,
    project: &str,
    index: usize,
    text: &str,
) -> AppResult<Ratchet> {
    let mut r = load_or_err(state, project)?;
    answer(&mut r, index, text)?;
    save(&state.db.lock().unwrap(), &r)?;
    Ok(r)
}

/// Drafts the charter. `models` are the installed model keys, so the draft
/// only names models that exist.
pub async fn draft_saved(
    state: &crate::AppState,
    project: &str,
    model: Option<String>,
    models: &[String],
) -> AppResult<Ratchet> {
    let mut r = load_or_err(state, project)?;
    let p = project_of(state, project)?;
    let chosen = model_of(&p, model);
    let client = match &chosen {
        Some(m) => state.client_for(m).ok().map(|(c, n)| (c, n, m.clone())),
        None => None,
    };
    let num_ctx = match &chosen {
        Some(m) => crate::effective_prefs(state, m)
            .await
            .map(|p| p.num_ctx)
            .unwrap_or(crate::context::DEFAULT_NUM_CTX),
        None => crate::context::DEFAULT_NUM_CTX,
    };
    // The project's model first, so it becomes the main model of the charter.
    let mut ordered: Vec<String> = Vec::new();
    if let Some(m) = &chosen
        && (models.is_empty() || models.contains(m))
    {
        ordered.push(m.clone());
    }
    ordered.extend(
        models
            .iter()
            .filter(|m| Some(*m) != chosen.as_ref())
            .cloned(),
    );
    draft(
        client.as_ref().map(|(c, n, _)| (c, n.as_str(), num_ctx)),
        &mut r,
        &ordered,
    )
    .await?;
    // A project that isn't Outrein is judged by its own commands.
    if let Some(root) = p.workspace.as_deref().map(Path::new)
        && let Some(c) = r.charter.as_mut()
    {
        let d = crate::ratchet_project::detect(root);
        crate::ratchet_project::apply_detected(c, &d);
        *c = normalize(std::mem::take(c));
        let notes: Vec<Flag> = r
            .flags
            .iter()
            .filter(|f| f.level == "warn")
            .cloned()
            .collect();
        r.flags = lint(c);
        for n in notes {
            if !r.flags.contains(&n) && !n.text.contains("held-out") {
                r.flags.push(n);
            }
        }
        if d.target == crate::ratchet_project::TARGET_PROJECT && d.commands.is_empty() {
            r.flags.push(warn(
                "No test, type-check or build commands were found in the folder. Add the ones that show the project works.",
            ));
        }
    }
    let conn = state.db.lock().unwrap();
    save(&conn, &r)?;
    write_wiki_copy(&state.data_dir, &conn, &r)?;
    Ok(r)
}

pub fn update_saved(
    state: &crate::AppState,
    project: &str,
    charter: Charter,
) -> AppResult<Ratchet> {
    let mut r = load_or_err(state, project)?;
    update(&mut r, charter);
    let conn = state.db.lock().unwrap();
    save(&conn, &r)?;
    write_wiki_copy(&state.data_dir, &conn, &r)?;
    Ok(r)
}

pub fn approve_saved(state: &crate::AppState, project: &str) -> AppResult<Ratchet> {
    let mut r = load_or_err(state, project)?;
    approve(&mut r)?;
    let conn = state.db.lock().unwrap();
    save(&conn, &r)?;
    write_wiki_copy(&state.data_dir, &conn, &r)?;
    Ok(r)
}

/// Everything the honing screen needs besides the saved state.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Menu {
    pub questions: Vec<Question>,
    pub metrics: Vec<MetricKind>,
    pub lanes: Vec<LaneInfo>,
    pub always_off_limits: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct LaneInfo {
    pub id: &'static str,
    pub what: &'static str,
    /// Which charter targets offer it: `outrein`, `project` or both.
    pub targets: Vec<&'static str>,
}

pub fn menu() -> Menu {
    Menu {
        questions: QUESTIONS.to_vec(),
        metrics: METRICS.to_vec(),
        lanes: LANES
            .iter()
            .map(|(id, what)| LaneInfo {
                id,
                what,
                targets: if OUTREIN_ONLY_LANES.contains(id) {
                    vec!["outrein"]
                } else if PROJECT_ONLY_LANES.contains(id) {
                    vec!["project"]
                } else {
                    vec!["outrein", "project"]
                },
            })
            .collect(),
        always_off_limits: ALWAYS_OFF_LIMITS.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answered() -> Ratchet {
        let mut r = start(
            "p1",
            "Outrein keeps getting better at coding tasks with local models.",
            None,
        );
        for (i, a) in [
            "Me, on a 48 GB Mac, with qwen4 and qwen3.5:9b.",
            "More bench tasks passed with qwen4, and faster.",
            "Unit tests, held-out tasks, Sleep's safety checks.",
            "src/theme/**; no network services",
            "6 hours a night, plugged in",
        ]
        .iter()
        .enumerate()
        {
            answer(&mut r, i, a).unwrap();
        }
        r
    }

    #[test]
    fn suggestions_are_tailored_then_filled_with_defaults() {
        let s = merge_suggestions(Some(vec![vec!["  For me  ".into(), "".into()]]));
        assert_eq!(s.len(), 5);
        assert_eq!(s[0][0], "For me");
        assert!(s[0].len() > 1, "defaults fill in");
        assert!(s.iter().all(|l| !l.is_empty()));
    }

    #[test]
    fn parses_suggestions_from_a_messy_reply() {
        let s = parse_suggestions(
            "<think>ok</think>```json\n{\"audience\": [\"Me\"], \"measure\": [\"Bench pass rate up\"], \"budget\": []}\n```",
        )
        .unwrap();
        assert_eq!(s[0], ["Me"]);
        assert_eq!(s[1], ["Bench pass rate up"]);
        assert!(s[4].is_empty());
        assert!(parse_suggestions("no idea").is_none());
    }

    #[test]
    fn a_draft_from_answers_alone_passes_the_checks() {
        let r = answered();
        let models = vec![
            "ollama::qwen4:latest".to_string(),
            "ollama::qwen3.5:9b".to_string(),
        ];
        let c = normalize(from_answers(&r.interview, &models));
        assert_eq!(c.metrics[0].id, "bench_pass_rate");
        assert!(c.metrics[0].primary);
        assert!(c.metrics.iter().any(|m| m.id == "median_seconds"));
        assert!(c.gates.contains(&"held_out_pass_rate".to_string()));
        assert!(c.gates.contains(&"sleep_bench_safety".to_string()));
        assert_eq!(c.off_limits, ["src/theme/**"]);
        assert_eq!(c.non_goals, ["no network services"]);
        assert_eq!(c.budget.hours_per_night, 6.0);
        assert_eq!(c.lanes, ["tune"]);
        let errors: Vec<_> = lint(&c)
            .into_iter()
            .filter(|f| f.level == "error")
            .collect();
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn lint_blocks_what_cant_be_measured_or_run() {
        let c = normalize(Charter {
            mission: "Make it better".into(),
            metrics: vec![
                Metric {
                    id: "vibes".into(),
                    ..Metric::default()
                },
                Metric {
                    id: "bench_pass_rate".into(),
                    ..Metric::default()
                },
            ],
            lanes: vec!["UI".into(), "fly".into()],
            review: Review {
                mode: "x".into(),
                pause_after: 0,
            },
            budget: Budget {
                hours_per_night: 0.0,
                nights: vec![9],
                ..Budget::default()
            },
            ..Charter::default()
        });
        let text: Vec<String> = lint(&c).into_iter().map(|f| f.text).collect();
        let has = |s: &str| text.iter().any(|t| t.contains(s));
        assert!(has("\"vibes\" isn't something"));
        assert!(has("needs a model"));
        assert!(has("at least one gate"));
        assert!(has("\"ui\" lane isn't offered"));
        assert!(has("\"fly\" isn't a lane"));
        assert!(has("at least one model"));
        assert!(has("some hours"));
        assert!(has("at least one night"));
        assert!(has("at least 1 change"));
        assert!(has("No held-out check"));
        assert_eq!(c.review.mode, "branch");
    }

    #[test]
    fn approval_needs_a_clean_charter_and_lapses_on_change() {
        let mut r = answered();
        assert!(approve(&mut r).is_err(), "no charter yet");
        let models = vec!["ollama::qwen4:latest".to_string()];
        r.charter = Some(normalize(from_answers(&r.interview, &models)));
        r.version = 1;
        approve(&mut r).unwrap();
        assert!(runnable(&r));
        let mut c = r.charter.clone().unwrap();
        update(&mut r, c.clone());
        assert!(runnable(&r), "an unchanged edit keeps the approval");
        c.budget.hours_per_night = 3.0;
        update(&mut r, c.clone());
        assert!(!runnable(&r));
        assert_eq!(r.state, DRAFT);
        c.gates.clear();
        update(&mut r, c);
        let err = approve(&mut r).unwrap_err().to_string();
        assert!(err.contains("gate"), "{err}");
        // Answering a question again sends a draft back to the interview.
        answer(&mut r, 0, "Someone else").unwrap();
        assert_eq!(r.state, INTERVIEW);
    }

    #[test]
    fn always_off_limits_are_not_repeated_but_always_rendered() {
        let mut r = answered();
        let models = vec!["ollama::qwen4:latest".to_string()];
        let mut c = from_answers(&r.interview, &models);
        c.off_limits.push("bench/**".into());
        let c = normalize(c);
        assert!(!c.off_limits.contains(&"bench/**".to_string()));
        r.charter = Some(c.clone());
        let md = render(&c, &r);
        assert!(md.contains("`bench/**`"));
        assert!(md.contains("Not approved"));
        assert!(md.contains("It never merges."));
    }

    #[test]
    fn parses_a_drafted_charter_with_bare_metric_names() {
        let (c, notes) = parse_draft(
            "{\"mission\": \"Pass more bench tasks with qwen4.\", \"metrics\": [\"bench_pass_rate\"], \"gates\": [\"npm test\"], \"lanes\": [\"tune\", \"fix\"], \"budget\": {\"hoursPerNight\": 4, \"nights\": [5, 6], \"models\": [\"ollama::qwen4:latest\"]}, \"flags\": [\"'faster' needs a number\"]}",
        )
        .unwrap();
        assert_eq!(c.metrics[0].id, "bench_pass_rate");
        assert_eq!(c.budget.hours_per_night, 4.0);
        assert_eq!(c.budget.nights, [5, 6]);
        assert!(c.budget.ac_only, "missing fields keep their defaults");
        assert_eq!(notes, ["'faster' needs a number"]);
        assert!(parse_draft("{\"metrics\": []}").is_none());
        let (c, _) = parse_draft(
            "{\"mission\": \"Faster runs.\", \"budget\": {\"hoursPerNight\": \"six\"}, \"lanes\": [\"tune\"]}",
        )
        .unwrap();
        assert_eq!(
            c.mission, "Faster runs.",
            "a bad field doesn't lose the rest"
        );
        assert_eq!(c.lanes, ["tune"]);
        assert_eq!(c.budget, Budget::default());
    }

    #[test]
    fn saves_and_reads_back() {
        let conn = crate::db::open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO projects (id, name, instructions, files, created_at, updated_at) VALUES ('p1', 'P', '', '[]', 'now', 'now')",
            [],
        )
        .unwrap();
        let r = answered();
        save(&conn, &r).unwrap();
        assert_eq!(get(&conn, "p1").unwrap().unwrap(), r);
        remove(&conn, "p1").unwrap();
        assert!(get(&conn, "p1").unwrap().is_none());
    }
}
