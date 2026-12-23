//! The live log of a Ratchet cycle: what it is doing now, and what it did.
//!
//! Each cycle appends JSON lines to `<data>/ratchet/logs/<cycle>.jsonl` as it
//! goes, so the app can show a run started in a terminal too. A step is
//! written when it starts and again, with the same key, when it ends; [`read`]
//! folds the two into one line. Logging never fails a cycle: a line that
//! can't be written is dropped.
//!
//! Held-out tasks are logged by number only, without how they went, so the
//! log can't teach anyone (or any model) what they are.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::fitness::Progress;
use crate::ratchet_project::CommandResult;

/// Logs older than this are removed at the next run.
pub const KEEP_DAYS: u64 = 30;
/// The most characters a line's text or detail keeps.
const MAX_TEXT: usize = 240;

/// One line of the log.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Line {
    pub at: String,
    /// When a step ended.
    pub ended_at: Option<String>,
    /// `stage` (a heading), `step` or `note`.
    pub kind: String,
    /// Steps only: `running`, `ok`, `bad` or `done` (ended, no verdict).
    pub state: String,
    pub text: String,
    pub detail: String,
    /// Which of how many, for a bench task or a Goal turn.
    pub n: Option<u32>,
    pub total: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("ratchet").join("logs")
}

/// The log of `cycle`. `None` for anything that isn't a cycle id, so an id
/// can't name a file elsewhere.
fn path(data_dir: &Path, cycle: &str) -> Option<PathBuf> {
    uuid::Uuid::parse_str(cycle).ok()?;
    Some(dir(data_dir).join(format!("{cycle}.jsonl")))
}

/// Text cut to one readable line.
fn short(s: &str) -> String {
    let line = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= MAX_TEXT {
        return line;
    }
    let cut: String = line.chars().take(MAX_TEXT - 1).collect();
    format!("{cut}…")
}

fn model_name(key: &str) -> &str {
    key.split_once("::").map(|(_, n)| n).unwrap_or(key)
}

/// Writes one cycle's log. Cheap to clone; clones write to the same file.
#[derive(Clone)]
pub struct CycleLog(Arc<Mutex<Option<std::fs::File>>>);

impl CycleLog {
    pub fn open(data_dir: &Path, cycle: &str) -> Self {
        let file = path(data_dir, cycle).and_then(|p| {
            std::fs::create_dir_all(p.parent()?).ok()?;
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
                .ok()
        });
        Self(Arc::new(Mutex::new(file)))
    }

    fn write(&self, line: Line) {
        let line = Line {
            at: chrono::Utc::now().to_rfc3339(),
            text: short(&line.text),
            detail: short(&line.detail),
            ..line
        };
        if let Some(f) = self.0.lock().unwrap().as_mut()
            && let Ok(mut json) = serde_json::to_string(&line)
        {
            // One write per line, so a reader never sees half of two lines.
            json.push('\n');
            let _ = f.write_all(json.as_bytes());
        }
    }

    /// A heading: a new part of the cycle.
    pub fn stage(&self, text: &str) {
        self.write(Line {
            kind: "stage".into(),
            text: text.into(),
            ..Line::default()
        });
    }

    pub fn note(&self, text: &str) {
        if !text.trim().is_empty() {
            self.write(Line {
                kind: "note".into(),
                text: text.into(),
                ..Line::default()
            });
        }
    }

    /// A step that takes a while. End it with [`Self::end`] and the same key.
    pub fn start(&self, key: &str, text: &str) {
        self.count(key, text, None);
    }

    fn count(&self, key: &str, text: &str, of: Option<(u32, u32)>) {
        self.write(Line {
            kind: "step".into(),
            state: "running".into(),
            key: Some(key.into()),
            text: text.into(),
            n: of.map(|o| o.0),
            total: of.map(|o| o.1),
            ..Line::default()
        });
    }

    /// `ok` is `None` when the step has no good or bad.
    pub fn end(&self, key: &str, ok: Option<bool>, detail: &str) {
        self.write(Line {
            kind: "step".into(),
            state: match ok {
                Some(true) => "ok",
                Some(false) => "bad",
                None => "done",
            }
            .into(),
            key: Some(key.into()),
            detail: detail.into(),
            ..Line::default()
        });
    }

    /// The bench's progress. `titles` names a task by its id.
    pub fn bench(&self, tiers: u8, titles: &HashMap<String, String>, p: Progress<'_>) {
        match p {
            Progress::Side {
                level,
                model,
                candidate,
                cached,
            } => {
                let side = if candidate {
                    "with the change"
                } else {
                    "what you have now"
                };
                self.stage(&format!(
                    "Tier {level} of {tiers} · {side} · {}",
                    model_name(model)
                ));
                if cached {
                    self.note("Measured before with the same settings and model, so those results are used again.");
                }
            }
            Progress::Start {
                level,
                candidate,
                model,
                n,
                total,
                task,
            } => {
                let text = titles.get(task).map(String::as_str).unwrap_or(task);
                self.count(
                    &bench_key(level, candidate, model, n),
                    text,
                    Some((n, total)),
                );
            }
            Progress::End {
                level,
                candidate,
                model,
                n,
                task,
                outcome,
            } => {
                let key = bench_key(level, candidate, model, n);
                if task.starts_with("held-out") {
                    self.end(&key, None, "");
                } else {
                    self.end(&key, Some(outcome.starts_with("pass ")), outcome);
                }
            }
            Progress::Output(text) => self.note(text),
            Progress::Verdict { level, text } => {
                self.note(&format!("Tier {level}: {text}"));
            }
        }
    }

    /// One of the project's own commands, as it starts (`None`) and ends.
    pub fn command(&self, side: &str, name: &str, run: &str, result: Option<&CommandResult>) {
        let key = format!("{side}:{name}");
        let Some(r) = result else {
            return self.start(&key, &format!("{name}: `{run}`"));
        };
        let detail = if r.passed {
            match r.value {
                Some(v) => format!("passed, {v}"),
                None => "passed".into(),
            }
        } else if r.timed_out {
            "took too long".into()
        } else {
            let last = r.tail.lines().rev().find(|l| !l.trim().is_empty());
            format!("failed: {}", last.unwrap_or("no output").trim())
        };
        self.end(&key, Some(r.passed), &detail);
    }

    /// Follows the Goal that makes a code change: its turns, tool calls and
    /// checks. Notices also go to stderr, for a run in a terminal.
    pub fn goal(&self) -> crate::goal::Emit {
        let log = self.clone();
        let seen = Mutex::new(GoalSeen::default());
        Arc::new(move |v: Value| log.goal_event(&mut seen.lock().unwrap(), &v))
    }

    fn goal_event(&self, seen: &mut GoalSeen, v: &Value) {
        let data = &v["data"];
        match v["event"].as_str() {
            Some("notice") => {
                if let Some(t) = data["text"].as_str() {
                    eprintln!("ratchet: {t}");
                    self.note(t);
                }
            }
            Some("goal") => self.goal_state(seen, data),
            Some("assistant") => {
                let m = &data["message"];
                self.note(crate::think::strip(m["content"].as_str().unwrap_or("")).trim());
                for call in m["toolCalls"].as_array().into_iter().flatten() {
                    if let Some(id) = call["id"].as_str() {
                        self.start(id, &call_label(call));
                    }
                }
            }
            Some("toolResult") => {
                let m = &data["message"];
                if let Some(id) = m["toolCallId"].as_str() {
                    let ok = m["toolOk"].as_bool();
                    let detail = if ok == Some(false) {
                        let text = m["content"].as_str().unwrap_or("");
                        text.lines().find(|l| !l.trim().is_empty()).unwrap_or("")
                    } else {
                        ""
                    };
                    self.end(id, ok, detail);
                }
            }
            _ => {}
        }
    }

    fn goal_state(&self, seen: &mut GoalSeen, g: &Value) {
        let phase = g["phase"].as_str().unwrap_or("");
        let turns = g["turns"].as_u64().unwrap_or(0) as u32;
        let progress = g["progress"].as_array();
        let checks = progress.map_or(0, Vec::len);
        // What the last phase started has ended.
        if let Some(key) = seen.open.clone() {
            if key == "setup" && phase != "setup" {
                self.end(&key, Some(g["status"] != "failed"), "");
                seen.open = None;
            } else if key.starts_with("check") && checks > seen.checks {
                let passed = progress
                    .and_then(|p| p.last())
                    .and_then(|p| p["checkPassed"].as_bool())
                    .unwrap_or(false);
                let detail = if passed { "passed" } else { "not passing yet" };
                self.end(&key, Some(passed), detail);
                seen.open = None;
            }
        }
        seen.checks = checks;
        if (phase, turns) == (seen.phase.as_str(), seen.turns) {
            return;
        }
        seen.phase = phase.into();
        seen.turns = turns;
        match phase {
            "setup" => {
                let cmd = g["spec"]["setupCommand"].as_str().unwrap_or("");
                self.start("setup", &format!("Setting up: `{cmd}`"));
                seen.open = Some("setup".into());
            }
            "checking" => {
                let cmd = g["spec"]["checkCommand"].as_str().unwrap_or("");
                let key = format!("check-{turns}");
                self.start(&key, &format!("Running the check: `{cmd}`"));
                seen.open = Some(key);
            }
            "working" => {
                let limit = g["turnLimit"].as_u64().unwrap_or(0);
                self.stage(&format!(
                    "Making the change · turn {} of {limit}",
                    turns + 1
                ));
            }
            _ => {}
        }
    }
}

#[derive(Default)]
struct GoalSeen {
    phase: String,
    turns: u32,
    checks: usize,
    open: Option<String>,
}

fn bench_key(level: u8, candidate: bool, model: &str, n: u32) -> String {
    let side = if candidate { "change" } else { "now" };
    format!("bench-{level}-{side}-{model}-{n}")
}

/// "run_shell `npm test`" or "read_file src/app.ts".
pub(crate) fn call_label(call: &Value) -> String {
    let name = call["name"].as_str().unwrap_or("tool");
    let args = &call["arguments"];
    if let Some(cmd) = args["command"].as_str() {
        return format!("{name} `{cmd}`");
    }
    let what = ["path", "file", "pattern", "query", "url"]
        .iter()
        .find_map(|k| args[*k].as_str());
    match what {
        Some(w) => format!("{name} {w}"),
        None => name.to_string(),
    }
}

/// Each bench task's title by id, for the log.
pub fn task_titles(bench: &Path) -> HashMap<String, String> {
    let Ok(tasks) = std::fs::read_dir(bench.join("tasks")) else {
        return HashMap::new();
    };
    tasks
        .flatten()
        .filter_map(|t| {
            let json = std::fs::read_to_string(t.path().join("task.json")).ok()?;
            let v: Value = serde_json::from_str(&json).ok()?;
            let id = t.file_name().to_string_lossy().into_owned();
            Some((id, v["title"].as_str()?.to_string()))
        })
        .collect()
}

/// A cycle's log so far, oldest first. Empty when there is none: cycles from
/// before logs were kept, or a log that was cleared.
pub fn read(data_dir: &Path, cycle: &str) -> Vec<Line> {
    let Some(text) = path(data_dir, cycle).and_then(|p| std::fs::read(p).ok()) else {
        return Vec::new();
    };
    fold(&String::from_utf8_lossy(&text))
}

fn fold(text: &str) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut open: HashMap<String, usize> = HashMap::new();
    for line in text.lines() {
        // The last line may still be on its way to the disk.
        let Ok(l) = serde_json::from_str::<Line>(line) else {
            continue;
        };
        match l.key.clone() {
            Some(k) if l.state != "running" => {
                if let Some(i) = open.remove(&k) {
                    out[i].state = l.state;
                    out[i].detail = l.detail;
                    out[i].ended_at = Some(l.at);
                }
            }
            Some(k) => {
                open.insert(k, out.len());
                out.push(l);
            }
            None => out.push(l),
        }
    }
    out
}

/// Removes logs not written to for [`KEEP_DAYS`].
pub fn prune(data_dir: &Path) {
    let keep = std::time::Duration::from_secs(KEEP_DAYS * 24 * 3600);
    for f in std::fs::read_dir(dir(data_dir))
        .into_iter()
        .flatten()
        .flatten()
    {
        let old = f
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|e| e > keep));
        if old && f.path().extension().is_some_and(|e| e == "jsonl") {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp() -> (PathBuf, String) {
        let id = uuid::Uuid::new_v4().to_string();
        (std::env::temp_dir().join(format!("ratchet-log-{id}")), id)
    }

    #[test]
    fn a_step_is_one_line_from_start_to_end() {
        let (d, id) = temp();
        let log = CycleLog::open(&d, &id);
        log.stage("Measuring");
        log.start("a", "First");
        log.start("b", "Second");
        log.end("a", Some(true), "passed");
        let got = read(&d, &id);
        assert_eq!(got.len(), 3);
        assert_eq!(
            (got[1].state.as_str(), got[1].text.as_str()),
            ("ok", "First")
        );
        assert_eq!(got[1].detail, "passed");
        assert!(got[1].ended_at.is_some());
        assert_eq!(got[2].state, "running");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_a_cycle_id_names_a_log_and_half_a_line_is_skipped() {
        let (d, id) = temp();
        assert!(path(&d, "../../secrets").is_none());
        assert!(read(&d, "../../secrets").is_empty());
        assert!(read(&d, &id).is_empty());
        assert!(fold("{\"kind\":\"note\",\"te").is_empty());
    }

    #[test]
    fn held_out_tasks_never_say_how_they_went() {
        let (d, id) = temp();
        let log = CycleLog::open(&d, &id);
        let titles = HashMap::from([("01-fix".to_string(), "Fix a failing test".to_string())]);
        for (n, task) in [(1, "01-fix"), (2, "held-out-01")] {
            log.bench(
                3,
                &titles,
                Progress::Start {
                    level: 3,
                    candidate: true,
                    model: "ollama::m",
                    n,
                    total: 2,
                    task,
                },
            );
            log.bench(
                3,
                &titles,
                Progress::End {
                    level: 3,
                    candidate: true,
                    model: "ollama::m",
                    n,
                    task,
                    outcome: "fail in 12s, 5 steps",
                },
            );
        }
        let got = read(&d, &id);
        assert_eq!(got[0].text, "Fix a failing test");
        assert_eq!((got[0].state.as_str(), got[0].n), ("bad", Some(1)));
        assert_eq!(got[1].text, "held-out-01");
        assert_eq!(
            (got[1].state.as_str(), got[1].detail.as_str()),
            ("done", "")
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn follows_a_goal_through_its_turns_tools_and_checks() {
        let (d, id) = temp();
        let log = CycleLog::open(&d, &id);
        let emit = log.goal();
        let goal = |phase: &str, turns: u32, progress: Value| {
            json!({ "event": "goal", "data": {
                "phase": phase, "turns": turns, "turnLimit": 12, "status": "running",
                "spec": { "checkCommand": "npm test", "setupCommand": "npm ci" },
                "progress": progress,
            }})
        };
        let no = json!({ "checkPassed": false });
        emit(goal("setup", 0, json!([])));
        emit(goal("checking", 0, json!([])));
        emit(goal("working", 0, json!([no])));
        emit(json!({ "event": "assistant", "data": { "message": {
            "content": "<think>hm</think>Reading it first.",
            "toolCalls": [{ "id": "c1", "name": "read_file", "arguments": { "path": "a.ts" } }],
        }}}));
        emit(json!({ "event": "toolResult", "data": { "message": {
            "toolCallId": "c1", "toolOk": false, "content": "No such file: a.ts\nmore",
        }}}));
        emit(goal("checking", 1, json!([no])));
        emit(goal("", 1, json!([no, { "checkPassed": true }])));
        let got: Vec<String> = read(&d, &id)
            .into_iter()
            .map(|l| {
                format!("{} {} {}", l.state, l.text, l.detail)
                    .trim()
                    .to_string()
            })
            .collect();
        assert_eq!(
            got,
            [
                "ok Setting up: `npm ci`",
                "bad Running the check: `npm test` not passing yet",
                "Making the change · turn 1 of 12",
                "Reading it first.",
                "bad read_file a.ts No such file: a.ts",
                "ok Running the check: `npm test` passed",
            ]
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
