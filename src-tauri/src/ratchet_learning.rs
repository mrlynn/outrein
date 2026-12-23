//! Suggestions learned from use: failures that keep coming back in Runs, and
//! Lab results that compared two settings, become a change to one tuned
//! setting. Nothing changes until the person accepts it.
//!
//! Suggestions live in the same list as Ratchet's backlog (`ratchet_items`),
//! as items with no project, because a model's settings apply everywhere.
//! Ratchet doesn't raise a failure that a suggestion already answers, and a
//! failure Ratchet is working on gets no suggestion. See
//! `docs/adaptive-harness/learning.md`.
//!
//! Named `ratchet_*` so [`crate::charter::ALWAYS_OFF_LIMITS`] covers it: the
//! loop must not change how its own work is chosen.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::lab;
use crate::ratchet_backlog::{
    self as backlog, APPROVED, Candidate, DONE, DROPPED, Item, LOOKBACK_DAYS, PROPOSED, Report,
};
use crate::tuning::{self, DialId, Tally};

/// Failures of one kind before they count as a pattern.
const MIN_FAILURES: u32 = 3;
/// The same, when a retry put every one of them right: a smaller cost needs
/// more to go on.
const MIN_RECOVERED: u32 = 6;
/// A pattern has to show up in more than one run.
const MIN_RUNS: u32 = 2;
/// Tool calls made each way before the two ways are compared.
const MIN_CALLS: u32 = 10;
/// How much less often calls must fail one way before it is suggested.
const CLEAR_GAP: f64 = 0.2;
/// At or below this, a temperature already keeps replies steady.
const STEADY: f32 = 0.3;
/// Lab tests on each side before a result counts.
const MIN_TRIALS: usize = 6;
/// The newest runs read for one model.
const MAX_RUNS: u32 = 200;

const TOOL_KINDS: [&str; 3] = ["invalid_json", "unknown_tool", "bad_arguments"];

/// The change a suggestion makes when it is accepted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub dial: DialId,
    pub value: String,
    /// The setting's name and the new value, as the tuning panel words them.
    pub title: String,
    pub label: String,
    /// Failure kinds this answers, so Ratchet doesn't raise them too.
    #[serde(default)]
    pub kinds: Vec<String>,
}

// ---- What Runs say ----

// Only the parts of a step that matter here. Requests hold whole
// conversations, so the rest is skipped rather than loaded.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Step {
    kind: String,
    #[serde(default)]
    request: Option<Request>,
    #[serde(default)]
    failure: Option<Failure>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    #[serde(default)]
    tools: Option<serde::de::IgnoredAny>,
    #[serde(default)]
    known_tools: Vec<String>,
    options: Options,
}

#[derive(Deserialize)]
struct Options {
    #[serde(default)]
    temperature: Option<f32>,
}

#[derive(Deserialize)]
struct Failure {
    kind: String,
    #[serde(default)]
    recovered: Option<bool>,
}

/// One run, as far as the rules care.
#[derive(Debug, Clone, Default, PartialEq)]
struct Run {
    /// How it was offered tools: `native`, `prompt`, or nothing.
    mode: Option<&'static str>,
    temperature: Option<f32>,
    /// It could choose from tools the "fewer" setting leaves out.
    every_tool: bool,
    /// Tool calls made, failed ones included.
    calls: u32,
    /// Failure kinds, and whether a retry put each right.
    failures: Vec<(String, bool)>,
}

fn read_run(steps: &str) -> Option<Run> {
    let steps: Vec<Step> = serde_json::from_str(steps).ok()?;
    let mut run = Run::default();
    for step in steps {
        if let Some(r) = &step.request {
            run.temperature = r.options.temperature;
            if r.tools.is_some() {
                run.mode = Some("native");
            } else if !r.known_tools.is_empty() {
                run.mode = Some("prompt");
            }
            run.every_tool |= r.known_tools.iter().any(|t| tuning::is_extra_tool(t));
        }
        run.calls += u32::from(step.kind == "tool_result");
        if let Some(f) = step.failure {
            run.failures.push((f.kind, f.recovered == Some(true)));
        }
    }
    Some(run)
}

/// The person's own runs with this model. Lab, probe and forked runs try
/// settings on purpose, so their failures say nothing about daily use.
fn load_runs(conn: &Connection, model: &str, since: &str) -> AppResult<Vec<Run>> {
    let mut stmt = conn.prepare(
        "SELECT steps FROM harness_traces
         WHERE model = ?1 AND created_at >= ?2 AND source NOT IN ('lab', 'probe', 'fork')
         ORDER BY created_at DESC LIMIT ?3",
    )?;
    let rows = stmt.query_map(params![model, since, MAX_RUNS], |r| r.get::<_, String>(0))?;
    let mut runs = Vec::new();
    for row in rows {
        runs.extend(read_run(&row?));
    }
    Ok(runs)
}

/// The settings a model runs with now.
#[derive(Debug, Clone, PartialEq)]
struct Now {
    values: BTreeMap<DialId, String>,
    /// The server refused built-in tool calls, so they can't be suggested.
    native_refused: bool,
}

impl Now {
    fn get(&self, dial: DialId) -> &str {
        self.values.get(&dial).map_or("", String::as_str)
    }

    fn steady(&self) -> bool {
        steady(self.get(DialId::Temperature).parse().ok())
    }
}

fn steady(temperature: Option<f32>) -> bool {
    temperature.is_some_and(|t| t <= STEADY)
}

/// A change the evidence points to.
#[derive(Debug, Clone, PartialEq)]
struct Idea {
    dial: DialId,
    value: String,
    kinds: Vec<String>,
    why: String,
    evidence: u32,
    source: &'static str,
}

fn plural(n: u32, one: &str, many: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    }
}

/// What a kind of failure looks like, after "It" and before a count.
fn what(kind: &str) -> &'static str {
    match kind {
        "invalid_json" => "It wrote tool calls that couldn't be read",
        "unknown_tool" => "It called tools that don't exist",
        "bad_arguments" => "It called tools with details that didn't fit",
        "repetition" => "It repeated itself",
        _ => "It ignored an instruction it was given",
    }
}

/// A dial, the value to give it, and which runs count as evidence for that.
type Remedy = (DialId, &'static str, fn(&Run) -> bool);

/// The change that answers a kind of failure, and whether a run was made
/// without that change already in place. `None` leaves the kind to Ratchet.
fn remedy(kind: &str, now: &Now) -> Option<Remedy> {
    let warm = |r: &Run| !steady(r.temperature);
    let any = |_: &Run| true;
    let all_tools = now.get(DialId::ToolSet) != "fewer";
    match kind {
        "unknown_tool" if all_tools => Some((DialId::ToolSet, "fewer", |r| r.every_tool)),
        "invalid_json" | "bad_arguments" if !now.steady() => {
            Some((DialId::Temperature, "0.2", warm))
        }
        "bad_arguments" if all_tools => Some((DialId::ToolSet, "fewer", |r| {
            r.every_tool && steady(r.temperature)
        })),
        "repetition" if now.steady() => {
            Some((DialId::Temperature, "0.7", |r| steady(r.temperature)))
        }
        "ignored_instructions" if now.get(DialId::PromptStyle) != "short" => {
            Some((DialId::PromptStyle, "short", any))
        }
        "ignored_instructions" if now.get(DialId::SelfCheck) != "on" => {
            Some((DialId::SelfCheck, "on", any))
        }
        _ => None,
    }
}

fn recovery(failed: u32, recovered: u32) -> &'static str {
    match failed - recovered {
        0 => "A retry put it right each time, but cost extra time",
        n if n == failed => "Retries didn't put it right",
        _ => "Retries only put some of them right",
    }
}

fn from_failures(runs: &[Run], now: &Now) -> Vec<Idea> {
    let mut ideas = Vec::new();
    for kind in [
        "unknown_tool",
        "invalid_json",
        "bad_arguments",
        "repetition",
        "ignored_instructions",
    ] {
        let Some((dial, value, counts)) = remedy(kind, now) else {
            continue;
        };
        let (mut seen, mut failed, mut recovered) = (0, 0, 0);
        for run in runs.iter().filter(|r| counts(r)) {
            let mine = run.failures.iter().filter(|(k, _)| k == kind);
            let before = failed;
            for (_, ok) in mine {
                failed += 1;
                recovered += u32::from(*ok);
            }
            seen += u32::from(failed > before);
        }
        let enough = if failed == recovered {
            MIN_RECOVERED
        } else {
            MIN_FAILURES
        };
        if failed < enough || seen < MIN_RUNS {
            continue;
        }
        ideas.push(Idea {
            dial,
            value: value.into(),
            kinds: vec![kind.into()],
            why: format!(
                "{} {} in {} over the last {LOOKBACK_DAYS} days. {}.",
                what(kind),
                plural(failed, "time", "times"),
                plural(seen, "run", "runs"),
                recovery(failed, recovered),
            ),
            evidence: failed,
            source: "repairs",
        });
    }
    ideas
}

/// Compares the two ways of calling tools, when both were used for real work.
fn from_tool_modes(runs: &[Run], now: &Now) -> Option<Idea> {
    let current = now.get(DialId::ToolMode);
    let other = if current == "prompt" {
        "native"
    } else {
        "prompt"
    };
    if other == "native" && now.native_refused {
        return None;
    }
    // Calls that went through, out of all of them.
    let tally = |mode: &str| {
        let mut t = Tally::default();
        for run in runs.iter().filter(|r| r.mode == Some(mode)) {
            let bad = run
                .failures
                .iter()
                .filter(|(k, _)| TOOL_KINDS.contains(&k.as_str()))
                .count() as u32;
            let calls = run.calls.max(bad);
            t.total += calls;
            t.passed += calls - bad;
        }
        t
    };
    let (mine, theirs) = (tally(current), tally(other));
    let failed = mine.total - mine.passed;
    if mine.total < MIN_CALLS
        || theirs.total < MIN_CALLS
        || failed < MIN_FAILURES
        || theirs.rate() - mine.rate() < CLEAR_GAP
    {
        return None;
    }
    let (better, worse) = if other == "prompt" {
        ("Prompt-based tools", "built-in calling")
    } else {
        ("Built-in tool calls", "tools described in the prompt")
    };
    Some(Idea {
        dial: DialId::ToolMode,
        value: other.into(),
        kinds: TOOL_KINDS.iter().map(|k| (*k).into()).collect(),
        why: format!(
            "{better} failed less for this model: {} of {} calls over the last {LOOKBACK_DAYS} days, against {failed} of {} with {worse}.",
            theirs.total - theirs.passed,
            theirs.total,
            mine.total,
        ),
        evidence: failed,
        source: "repairs",
    })
}

// ---- What Lab says ----

/// The tuned setting a Lab dial stands for, and each side's value.
fn lab_values(e: &lab::Comparison) -> Option<(DialId, [String; 2])> {
    let both = |f: fn(&lab::Variant) -> String| [f(&e.variant_a), f(&e.variant_b)];
    match e.dial {
        lab::Dial::ToolMode => Some((DialId::ToolMode, both(|v| v.tool_mode.clone()))),
        lab::Dial::Temperature => Some((DialId::Temperature, both(|v| v.temperature.to_string()))),
        _ => None,
    }
}

/// The newest experiment for each setting, when one side clearly passed more.
/// "Clearly" is the rule Lab's own scorecard uses, so the two always agree.
/// Also returns the values that lost, which nothing else should suggest.
fn from_lab(experiments: &[lab::Comparison], now: &Now) -> (Vec<Idea>, Vec<(DialId, String)>) {
    let (mut ideas, mut lost, mut seen) = (Vec::new(), Vec::new(), Vec::new());
    for e in experiments {
        let Some((dial, values)) = lab_values(e) else {
            continue;
        };
        if seen.contains(&dial) {
            continue;
        }
        seen.push(dial);
        let Some(win) = winner(e) else {
            continue;
        };
        ideas.extend(lab_idea(e, dial, &values, win, now));
        let [a, b] = values;
        lost.push((dial, if win == 0 { b } else { a }));
    }
    (ideas, lost)
}

/// Which side clearly passed more: 0 for A, 1 for B.
fn winner(e: &lab::Comparison) -> Option<usize> {
    let score = |s: &[bool]| -> Vec<f64> { s.iter().map(|p| f64::from(u8::from(*p))).collect() };
    let (a, b) = (score(&e.passed_a), score(&e.passed_b));
    if a.len().min(b.len()) < MIN_TRIALS || lab::within_noise(&a, &b).0 {
        return None;
    }
    Some(usize::from(
        lab::summarize(&b).mean > lab::summarize(&a).mean,
    ))
}

fn lab_idea(
    e: &lab::Comparison,
    dial: DialId,
    values: &[String; 2],
    win: usize,
    now: &Now,
) -> Option<Idea> {
    let sides = [&e.passed_a, &e.passed_b];
    let lose = 1 - win;
    // It has to have beaten what the model uses now. The model's own default
    // temperature isn't known here, so any clear winner may replace it.
    let current = now.get(dial);
    if current != values[lose] && current != "default" {
        return None;
    }
    if dial == DialId::ToolMode && values[win] == "native" && now.native_refused {
        return None;
    }
    let count = |side: usize| sides[side].iter().filter(|p| **p).count();
    let name = |side: usize| match (dial, values[side].as_str()) {
        (DialId::ToolMode, "prompt") => "tools described in the prompt".to_string(),
        (DialId::ToolMode, _) => "built-in tool calling".to_string(),
        (_, t) => format!("temperature {t}"),
    };
    Some(Idea {
        dial,
        value: values[win].clone(),
        kinds: if dial == DialId::ToolMode {
            TOOL_KINDS.iter().map(|k| (*k).into()).collect()
        } else {
            Vec::new()
        },
        why: format!(
            "In Lab, it passed {} of {} tests with {}, and {} of {} with {}.",
            count(win),
            sides[win].len(),
            name(win),
            count(lose),
            sides[lose].len(),
            name(lose),
        ),
        evidence: (sides[0].len() + sides[1].len()) as u32,
        source: "lab",
    })
}

// ---- One suggestion for each setting ----

/// Joins ideas for the same change, and keeps one for each setting. A Lab
/// result is a direct comparison, so it settles a disagreement.
fn settle(ideas: Vec<Idea>) -> Vec<Idea> {
    let mut by: BTreeMap<DialId, Idea> = BTreeMap::new();
    for idea in ideas {
        let Some(kept) = by.get_mut(&idea.dial) else {
            by.insert(idea.dial, idea);
            continue;
        };
        if kept.value == idea.value {
            kept.why = format!("{} {}", kept.why, idea.why);
            kept.evidence += idea.evidence;
            for k in idea.kinds {
                if !kept.kinds.contains(&k) {
                    kept.kinds.push(k);
                }
            }
        } else if kept.source != "lab" && idea.evidence > kept.evidence {
            *kept = idea;
        }
    }
    by.into_values().collect()
}

fn now_for(conn: &Connection, model: &str) -> AppResult<Now> {
    Ok(Now {
        values: tuning::view(conn, model)?
            .dials
            .into_iter()
            .map(|d| (d.id, d.value))
            .collect(),
        native_refused: tuning::native_refused(conn, model)?,
    })
}

fn since() -> String {
    (chrono::Utc::now() - chrono::Duration::days(LOOKBACK_DAYS)).to_rfc3339()
}

/// Looks at the evidence again and brings the model's suggestions up to date.
fn collect(conn: &Connection, model: &str) -> AppResult<Report> {
    let since = since();
    let now = now_for(conn, model)?;
    let runs = load_runs(conn, model, &since)?;
    let (mut ideas, lost) = from_lab(&lab::comparisons(conn, model)?, &now);
    let mut learned = from_failures(&runs, &now);
    learned.extend(from_tool_modes(&runs, &now));
    learned.retain(|i| !lost.contains(&(i.dial, i.value.clone())));
    ideas.extend(learned);
    // A failure Ratchet is working on, or just fixed, is its to answer.
    let taken = backlog::kinds_in_hand(conn, model, &since)?;
    ideas.retain(|i| i.source == "lab" || !i.kinds.iter().any(|k| taken.contains(k)));
    let found: Vec<Candidate> = settle(ideas)
        .into_iter()
        .map(|i| {
            let label = i.dial.label(&i.value);
            Candidate {
                dedupe: format!("tuning:{model}:{}:{}", i.dial.key(), i.value),
                title: format!("{}: {label}", i.dial.title()),
                lane: "tune".into(),
                why: i.why,
                check: String::new(),
                target: None,
                source: i.source.into(),
                model: Some(model.into()),
                evidence: i.evidence,
                change: Some(Change {
                    dial: i.dial,
                    value: i.value,
                    title: i.dial.title().into(),
                    label,
                    kinds: i.kinds,
                }),
            }
        })
        .collect();
    // One the evidence no longer backs goes away. The person never answered
    // it, so there is nothing to remember.
    for item in open(conn, model)? {
        if !found.iter().any(|c| c.dedupe == item.dedupe) {
            backlog::forget(conn, &item.id)?;
        }
    }
    backlog::merge(conn, backlog::EVERYWHERE, None, found)
}

/// Does so for every model with recent runs, a Lab result or a suggestion
/// still waiting. Part of Ratchet's own Collect Ideas.
pub fn collect_all(conn: &Connection) -> AppResult<Report> {
    let mut stmt = conn.prepare(
        "SELECT model FROM harness_traces WHERE model IS NOT NULL AND created_at >= ?1
         UNION SELECT model FROM lab_experiments",
    )?;
    let mut models: BTreeSet<String> = stmt
        .query_map(params![since()], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    models.extend(
        backlog::list(conn, backlog::EVERYWHERE)?
            .into_iter()
            .filter(|i| i.state == PROPOSED)
            .filter_map(|i| i.model),
    );
    let mut all = Report::default();
    for model in models {
        all.add(collect(conn, &model)?);
    }
    Ok(all)
}

fn open(conn: &Connection, model: &str) -> AppResult<Vec<Item>> {
    Ok(backlog::list(conn, backlog::EVERYWHERE)?
        .into_iter()
        .filter(|i| i.state == PROPOSED && i.model.as_deref() == Some(model))
        .collect())
}

/// The suggestions waiting for an answer, after a fresh look.
pub fn suggestions(conn: &Connection, model: &str) -> AppResult<Vec<Item>> {
    let tx = conn.unchecked_transaction()?;
    collect(&tx, model)?;
    let items = open(&tx, model)?;
    tx.commit()?;
    Ok(items)
}

/// Makes the suggested change, as if the person had picked it themselves.
pub fn accept(conn: &Connection, id: &str) -> AppResult<Item> {
    let mut item = backlog::get(conn, id)?;
    let (Some(change), Some(model)) = (item.change.clone(), item.model.clone()) else {
        return Err(AppError::Other("That item isn't a suggestion.".into()));
    };
    if item.state != PROPOSED {
        return Err(AppError::Other(
            "That suggestion has already been answered.".into(),
        ));
    }
    let tx = conn.unchecked_transaction()?;
    tuning::set_dial(&tx, &model, change.dial, Some(&change.value))?;
    item.state = DONE.into();
    item.note = Some("Accepted. The model uses this setting now.".into());
    item.updated_at = chrono::Utc::now().to_rfc3339();
    backlog::save(&tx, &item)?;
    tx.commit()?;
    Ok(item)
}

/// Puts a suggestion away. It returns only with clearly more evidence.
pub fn dismiss(conn: &Connection, id: &str) -> AppResult<Item> {
    let mut item = backlog::get(conn, id)?;
    if item.change.is_none() {
        return Err(AppError::Other("That item isn't a suggestion.".into()));
    }
    if item.state == PROPOSED {
        item.state = DROPPED.into();
        item.note = Some("Dismissed.".into());
        item.updated_at = chrono::Utc::now().to_rfc3339();
        backlog::save(conn, &item)?;
    }
    Ok(item)
}

/// Whether a suggestion is already dealing with this kind of failure: it is
/// waiting for an answer, or was accepted too recently for the runs to show it.
pub fn answers(suggestion: &Item, model: &str, kind: &str, since: &str) -> bool {
    suggestion.model.as_deref() == Some(model)
        && suggestion
            .change
            .as_ref()
            .is_some_and(|c| c.kinds.iter().any(|k| k == kind))
        && (suggestion.state == PROPOSED
            || suggestion.state == DONE && suggestion.updated_at.as_str() >= since)
}

/// Whether Ratchet has this failure in hand: approved to work on, or a kept
/// change too recent for the runs to show it.
pub fn in_hand(item: &Item, since: &str) -> bool {
    item.state == APPROVED || item.state == DONE && item.updated_at.as_str() >= since
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const M: &str = "ollama::small";

    fn db() -> Connection {
        let conn = crate::db::open_in_memory().unwrap();
        for p in ["p1", "p2"] {
            conn.execute(
                "INSERT INTO projects (id, name, instructions, files, created_at, updated_at) VALUES (?1, 'P', '', '[]', 'x', 'x')",
                params![p],
            )
            .unwrap();
        }
        conn
    }

    /// Saves a run: how it was offered tools, its temperature, how many calls
    /// went through, and the failures with whether each recovered.
    fn run(
        conn: &Connection,
        source: &str,
        mode: &str,
        temperature: Option<f64>,
        good: usize,
        failures: &[(&str, bool)],
    ) {
        let mut request = json!({
            "modelKey": M, "model": "small", "messages": [{"role": "user", "content": "hi"}],
            "options": {"numCtx": 4096, "temperature": temperature},
            "knownTools": ["read_file", "search_code"],
        });
        if mode == "native" {
            request["tools"] = json!([{"function": {"name": "read_file"}}]);
        }
        let step = |kind: &str| json!({"kind": kind, "title": "", "body": "", "atMs": 0, "durationMs": null});
        let mut steps = vec![step("model")];
        steps[0]["request"] = request;
        for _ in 0..good {
            steps.push(step("tool_result"));
        }
        for (kind, recovered) in failures {
            let mut repair = step("repair");
            repair["failure"] = json!({"kind": kind, "recovered": recovered});
            steps.push(repair);
            if TOOL_KINDS.contains(kind) {
                steps.push(step("tool_result"));
            }
        }
        conn.execute(
            "INSERT INTO harness_traces (id, source, title, model, created_at, steps) VALUES (?1, ?2, 't', ?3, ?4, ?5)",
            params![
                uuid::Uuid::new_v4().to_string(),
                source,
                M,
                chrono::Utc::now().to_rfc3339(),
                Value::Array(steps).to_string()
            ],
        )
        .unwrap();
    }

    /// Two runs with `n` failures each.
    fn failing(conn: &Connection, kind: &str, n: usize, recovered: bool) {
        for _ in 0..2 {
            run(conn, "chat", "native", None, 1, &vec![(kind, recovered); n]);
        }
    }

    fn experiment(conn: &Connection, dial: &str, a: &str, b: &str, passed: [usize; 2], n: usize) {
        let id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO lab_experiments (id, title, model, dial, differing, confounded, repetitions, variant_a, variant_b, probe_ids, created_at, updated_at)
             VALUES (?1, 't', ?2, ?3, '[]', 0, 3, ?4, ?5, '[]', ?6, ?6)",
            params![id, M, dial, a, b, now],
        )
        .unwrap();
        for (side, variant) in ["a", "b"].into_iter().enumerate() {
            for i in 0..n {
                conn.execute(
                    "INSERT INTO lab_trials (id, experiment_id, variant, probe_id, title, category, repetition, passed, score, latency_ms, steps)
                     VALUES (?1, ?2, ?3, 'p', 'p', 'tool_calling', ?4, ?5, 0, 1, 1)",
                    params![
                        uuid::Uuid::new_v4().to_string(),
                        id,
                        variant,
                        i as i64,
                        i < passed[side]
                    ],
                )
                .unwrap();
            }
        }
    }

    fn value(conn: &Connection, dial: DialId) -> (String, bool) {
        let d = tuning::view(conn, M)
            .unwrap()
            .dials
            .into_iter()
            .find(|d| d.id == dial)
            .unwrap();
        (d.value, d.custom)
    }

    fn only(conn: &Connection) -> Item {
        let mut all = suggestions(conn, M).unwrap();
        assert_eq!(all.len(), 1, "{all:?}");
        all.remove(0)
    }

    #[test]
    fn repeated_failures_suggest_a_setting_and_accept_applies_it() {
        let conn = db();
        failing(&conn, "unknown_tool", 2, false);
        let s = only(&conn);
        assert_eq!(s.title, "Tools on offer: The essentials");
        assert_eq!(
            s.why,
            "It called tools that don't exist 4 times in 2 runs over the last 14 days. Retries didn't put it right."
        );
        // Nothing moves until it is accepted.
        assert_eq!(value(&conn, DialId::ToolSet), ("all".into(), false));
        accept(&conn, &s.id).unwrap();
        assert_eq!(value(&conn, DialId::ToolSet), ("fewer".into(), true));
        assert!(suggestions(&conn, M).unwrap().is_empty());
        assert!(accept(&conn, &s.id).is_err());
    }

    #[test]
    fn a_dismissed_one_stays_away_until_the_evidence_doubles() {
        let conn = db();
        failing(&conn, "bad_arguments", 2, false);
        let s = only(&conn);
        assert_eq!(s.change.as_ref().unwrap().value, "0.2");
        dismiss(&conn, &s.id).unwrap();
        assert_eq!(value(&conn, DialId::Temperature).0, "default");
        assert!(suggestions(&conn, M).unwrap().is_empty());
        run(
            &conn,
            "chat",
            "native",
            None,
            0,
            &[("bad_arguments", false); 3],
        );
        assert!(suggestions(&conn, M).unwrap().is_empty());
        run(
            &conn,
            "chat",
            "native",
            None,
            0,
            &[("bad_arguments", false)],
        );
        assert_eq!(only(&conn).id, s.id);
    }

    #[test]
    fn an_accepted_one_undone_by_hand_does_not_come_straight_back() {
        let conn = db();
        failing(&conn, "unknown_tool", 2, false);
        accept(&conn, &only(&conn).id).unwrap();
        tuning::set_dial(&conn, M, DialId::ToolSet, None).unwrap();
        assert!(suggestions(&conn, M).unwrap().is_empty());
    }

    #[test]
    fn one_run_or_a_few_recovered_failures_are_not_a_pattern() {
        let conn = db();
        run(
            &conn,
            "chat",
            "native",
            None,
            0,
            &[("unknown_tool", false); 9],
        );
        assert!(suggestions(&conn, M).unwrap().is_empty());
        let conn = db();
        failing(&conn, "unknown_tool", 2, true);
        assert!(suggestions(&conn, M).unwrap().is_empty());
        run(
            &conn,
            "chat",
            "native",
            None,
            0,
            &[("unknown_tool", true); 2],
        );
        assert!(only(&conn).why.contains("A retry put it right each time"));
    }

    #[test]
    fn runs_that_test_settings_do_not_count() {
        let conn = db();
        for source in ["lab", "probe", "fork"] {
            for _ in 0..3 {
                run(
                    &conn,
                    source,
                    "native",
                    None,
                    0,
                    &[("unknown_tool", false); 3],
                );
            }
        }
        assert!(suggestions(&conn, M).unwrap().is_empty());
    }

    #[test]
    fn a_suggestion_goes_away_once_the_setting_is_already_in_use() {
        let conn = db();
        failing(&conn, "unknown_tool", 2, false);
        only(&conn);
        tuning::set_dial(&conn, M, DialId::ToolSet, Some("fewer")).unwrap();
        assert!(suggestions(&conn, M).unwrap().is_empty());
        assert!(
            backlog::list(&conn, backlog::EVERYWHERE)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn runs_can_show_that_the_other_way_of_calling_tools_fails_less() {
        let conn = db();
        for _ in 0..2 {
            run(
                &conn,
                "chat",
                "native",
                Some(0.2),
                4,
                &[("invalid_json", true); 3],
            );
            run(&conn, "chat", "prompt", Some(0.2), 6, &[]);
        }
        tuning::set_dial(&conn, M, DialId::Temperature, Some("0.2")).unwrap();
        let s = only(&conn);
        assert_eq!(
            s.why,
            "Prompt-based tools failed less for this model: 0 of 12 calls over the last 14 days, against 6 of 14 with built-in calling."
        );
        accept(&conn, &s.id).unwrap();
        assert_eq!(value(&conn, DialId::ToolMode), ("prompt".into(), true));
    }

    #[test]
    fn built_in_calls_are_never_suggested_after_a_refusal() {
        let conn = db();
        tuning::note_refusal(&conn, M).unwrap();
        experiment(
            &conn,
            "toolMode",
            r#"{"toolMode":"prompt"}"#,
            r#"{"toolMode":"native"}"#,
            [0, 6],
            6,
        );
        assert!(suggestions(&conn, M).unwrap().is_empty());
    }

    #[test]
    fn a_clear_lab_result_is_suggested_and_a_noisy_one_is_not() {
        let conn = db();
        let (native, prompt) = (r#"{"toolMode":"native"}"#, r#"{"toolMode":"prompt"}"#);
        experiment(&conn, "toolMode", native, prompt, [2, 4], 6);
        assert!(suggestions(&conn, M).unwrap().is_empty());
        experiment(&conn, "toolMode", native, prompt, [0, 2], 2);
        assert!(suggestions(&conn, M).unwrap().is_empty(), "too few tests");
        experiment(&conn, "toolMode", native, prompt, [0, 6], 6);
        let s = only(&conn);
        assert_eq!(s.source, "lab");
        assert_eq!(
            s.why,
            "In Lab, it passed 6 of 6 tests with tools described in the prompt, and 0 of 6 with built-in tool calling."
        );
        // A newer result that isn't clear takes its place.
        experiment(&conn, "toolMode", native, prompt, [4, 4], 6);
        assert!(suggestions(&conn, M).unwrap().is_empty());
    }

    #[test]
    fn a_lab_result_overrules_a_guess_from_failures() {
        let conn = db();
        failing(&conn, "bad_arguments", 2, false);
        experiment(
            &conn,
            "temperature",
            r#"{"temperature":0.2}"#,
            r#"{"temperature":0.7}"#,
            [0, 6],
            6,
        );
        let s = only(&conn);
        assert_eq!(s.change.unwrap().value, "0.7");
    }

    #[test]
    fn ratchet_and_suggestions_share_one_list_without_twins() {
        let conn = db();
        failing(&conn, "unknown_tool", 2, false);
        failing(&conn, "truncation", 2, false);
        // Ratchet raised both before any suggestion existed.
        let seen = backlog::from_repairs(&backlog::count_repairs(&conn, "").unwrap());
        backlog::merge(&conn, "p1", None, seen).unwrap();
        assert_eq!(backlog::list(&conn, "p1").unwrap().len(), 2);

        backlog::collect(&conn, "p1", None).unwrap();
        backlog::collect(&conn, "p2", None).unwrap();
        for project in ["p1", "p2"] {
            let list = backlog::list(&conn, project).unwrap();
            assert_eq!(list.len(), 2, "{list:?}");
            assert_eq!(list.iter().filter(|i| i.change.is_some()).count(), 1);
            assert!(list.iter().any(|i| i.dedupe.ends_with(":truncation")));
        }
        // Approve in Ratchet's list is Accept.
        let s = only(&conn);
        let done = backlog::act(&conn, &s.id, "approve", None, None).unwrap();
        assert_eq!(done.state, DONE);
        assert_eq!(value(&conn, DialId::ToolSet), ("fewer".into(), true));
    }

    #[test]
    fn a_failure_ratchet_is_working_on_gets_no_suggestion() {
        let conn = db();
        failing(&conn, "unknown_tool", 2, false);
        let seen = backlog::from_repairs(&backlog::count_repairs(&conn, "").unwrap());
        backlog::merge(&conn, "p1", None, seen).unwrap();
        let item = backlog::list(&conn, "p1").unwrap().remove(0);
        backlog::act(&conn, &item.id, "approve", None, None).unwrap();
        assert!(suggestions(&conn, M).unwrap().is_empty());
    }

    #[test]
    fn deleting_a_project_keeps_suggestions() {
        let conn = db();
        failing(&conn, "unknown_tool", 2, false);
        only(&conn);
        conn.execute("DELETE FROM projects", []).unwrap();
        only(&conn);
    }

    #[test]
    fn the_migration_keeps_an_old_backlog() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        crate::db::migrate_to(&conn, 42).unwrap();
        conn.execute_batch(
            r#"INSERT INTO projects (id, name, instructions, files, created_at, updated_at) VALUES ('p1', 'P', '', '[]', 'x', 'x');
               INSERT INTO ratchet_items VALUES ('i', 'p1', 'd', 'dropped', 1, '{"id":"i","projectId":"p1","dedupe":"d","state":"dropped"}', 'x', 'x');"#,
        )
        .unwrap();
        crate::db::migrate(&conn).unwrap();
        let list = backlog::list(&conn, "p1").unwrap();
        assert_eq!((list.len(), list[0].state.as_str()), (1, DROPPED));
        conn.execute("DELETE FROM projects", []).unwrap();
        assert!(backlog::get(&conn, "i").is_err());
    }
}
