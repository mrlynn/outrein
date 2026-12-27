//! The self-improvement backlog (plan §8): what the loop could work on next.
//!
//! Items come from evidence the app already keeps (tool-call repairs in
//! traces, bench misses in the fitness cache, goals that got stuck) and from
//! the person. Each is vetted against the charter: a lane it doesn't allow,
//! or a file that is off limits, blocks the item. Dropped items are
//! remembered, so the same idea only comes back with clearly more evidence.
//!
//! Named `ratchet_*` so the `src-tauri/src/ratchet*.rs` rule in
//! [`crate::charter::ALWAYS_OFF_LIMITS`] keeps the loop from editing it.

use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::charter::{self, ALWAYS_OFF_LIMITS, Charter};
use crate::error::{AppError, AppResult};
use crate::ratchet_learning::{self as learning, Change};

pub const PROPOSED: &str = "proposed";
pub const APPROVED: &str = "approved";
pub const BLOCKED: &str = "blocked";
pub const PARKED: &str = "parked";
pub const DROPPED: &str = "dropped";
pub const DONE: &str = "done";

/// How the list is ordered: ready work first, the remembered rest last.
const STATE_ORDER: [&str; 6] = [APPROVED, PROPOSED, BLOCKED, PARKED, DROPPED, DONE];

/// Days of traces and goals a collection looks back over.
pub const LOOKBACK_DAYS: i64 = 14;
/// Repairs of one kind for one model before they become an item.
pub const MIN_REPAIRS: u32 = 3;
/// The project of an item that belongs to none: a suggestion about a model's
/// settings, which apply in every project.
pub const EVERYWHERE: &str = "";

/// A dropped idea comes back only with at least this much more evidence.
pub const REOPEN_FACTOR: u32 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Item {
    pub id: String,
    pub project_id: String,
    /// What the item is about, so collecting again updates it instead of
    /// adding a twin: `repairs:<model>:<kind>`, `bench:<model>:<task>`,
    /// `goal:<id>`, `person:<uuid>`, `tuning:<model>:<dial>:<value>`.
    pub dedupe: String,
    pub title: String,
    /// One of [`charter::LANES`].
    pub lane: String,
    /// The evidence, in a sentence.
    pub why: String,
    /// A command that fails now and should pass after. Required before a fix
    /// or tool item can be approved; tune items are judged by fitness.
    pub check: String,
    /// The charter metric it should move, if any.
    pub target: Option<String>,
    /// Files it expects to touch, if known.
    pub files: Vec<String>,
    /// S, M or L. Anything bigger than one Goal run should be split.
    pub size: String,
    /// `repairs`, `bench`, `goals`, `commands` (Measure Now), `lab` or `person`.
    pub source: String,
    pub model: Option<String>,
    /// How much evidence: repairs counted, failed runs, and so on.
    pub evidence: u32,
    pub state: String,
    /// Lower comes first within a state.
    pub rank: f64,
    /// The person moved it, so collecting again keeps its place.
    pub moved: bool,
    /// Why it is blocked, parked, dropped or back.
    pub note: Option<String>,
    /// Set on a suggestion: the tuned setting it changes when accepted.
    pub change: Option<Change>,
    pub created_at: String,
    pub updated_at: String,
}

impl Default for Item {
    fn default() -> Self {
        Self {
            id: String::new(),
            project_id: String::new(),
            dedupe: String::new(),
            title: String::new(),
            lane: "tune".into(),
            why: String::new(),
            check: String::new(),
            target: None,
            files: Vec::new(),
            size: "S".into(),
            source: "person".into(),
            model: None,
            evidence: 0,
            state: PROPOSED.into(),
            rank: 0.0,
            moved: false,
            note: None,
            change: None,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn short(model: &str) -> &str {
    model.split_once("::").map(|(_, m)| m).unwrap_or(model)
}

// ---- Storage ----

fn read_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<String> {
    r.get(0)
}

fn parse(json: &str) -> AppResult<Item> {
    serde_json::from_str(json)
        .map_err(|e| AppError::Other(format!("A backlog item can't be read: {e}")))
}

/// The project's items and the suggestions about models, which belong to every
/// project's list. An idea nobody has answered yet is left out while a
/// suggestion offers a simpler answer to the same failure.
pub fn list(conn: &Connection, project: &str) -> AppResult<Vec<Item>> {
    let mut items = everywhere(conn)?;
    if project != EVERYWHERE {
        let mut own = select(conn, "project_id = ?1", params![project])?;
        own.retain(|i| {
            !matches!(i.state.as_str(), PROPOSED | BLOCKED)
                || repair_kind(i)
                    .is_none_or(|(model, kind)| !answered(&items, model, kind, &since()))
        });
        items.extend(own);
    }
    sort(&mut items);
    Ok(items)
}

fn everywhere(conn: &Connection) -> AppResult<Vec<Item>> {
    select(conn, "project_id IS NULL", params![])
}

fn select(conn: &Connection, filter: &str, args: impl rusqlite::Params) -> AppResult<Vec<Item>> {
    let mut stmt = conn.prepare(&format!("SELECT data FROM ratchet_items WHERE {filter}"))?;
    let rows = stmt.query_map(args, read_row)?;
    let mut items = Vec::new();
    for row in rows {
        items.push(parse(&row?)?);
    }
    Ok(items)
}

fn since() -> String {
    (chrono::Utc::now() - chrono::Duration::days(LOOKBACK_DAYS)).to_rfc3339()
}

/// The model and failure kind of an item that came from repairs in Runs.
fn repair_kind(item: &Item) -> Option<(&str, &str)> {
    item.dedupe.strip_prefix("repairs:")?.rsplit_once(':')
}

fn answered(suggestions: &[Item], model: &str, kind: &str, since: &str) -> bool {
    suggestions
        .iter()
        .any(|s| learning::answers(s, model, kind, since))
}

/// The kinds of failure Ratchet is already dealing with for a model.
pub fn kinds_in_hand(conn: &Connection, model: &str, since: &str) -> AppResult<Vec<String>> {
    let items = select(conn, "dedupe LIKE 'repairs:%'", params![])?;
    Ok(items
        .iter()
        .filter(|i| learning::in_hand(i, since))
        .filter_map(repair_kind)
        .filter(|(m, _)| *m == model)
        .map(|(_, kind)| kind.to_string())
        .collect())
}

/// Deletes an item outright, with nothing remembered.
pub fn forget(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM ratchet_items WHERE id = ?1", params![id])?;
    Ok(())
}

fn sort(items: &mut [Item]) {
    let order = |s: &str| STATE_ORDER.iter().position(|x| *x == s).unwrap_or(9);
    items.sort_by(|a, b| {
        order(&a.state)
            .cmp(&order(&b.state))
            .then(a.rank.total_cmp(&b.rank))
            .then(a.created_at.cmp(&b.created_at))
    });
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Item> {
    let json: Option<String> = conn
        .query_row(
            "SELECT data FROM ratchet_items WHERE id = ?1",
            params![id],
            read_row,
        )
        .optional()?;
    parse(&json.ok_or_else(|| AppError::Other("That backlog item no longer exists.".into()))?)
}

fn by_dedupe(conn: &Connection, project: &str, dedupe: &str) -> AppResult<Option<Item>> {
    let json: Option<String> = conn
        .query_row(
            "SELECT data FROM ratchet_items WHERE project_id IS NULLIF(?1, '') AND dedupe = ?2",
            params![project, dedupe],
            read_row,
        )
        .optional()?;
    json.map(|j| parse(&j)).transpose()
}

pub fn save(conn: &Connection, item: &Item) -> AppResult<()> {
    let json = serde_json::to_string(item).map_err(|e| AppError::Other(e.to_string()))?;
    conn.execute(
        "INSERT INTO ratchet_items (id, project_id, dedupe, state, rank, data, created_at, updated_at)
         VALUES (?1, NULLIF(?2, ''), ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(id) DO UPDATE SET state = ?4, rank = ?5, data = ?6, updated_at = ?8",
        params![
            item.id,
            item.project_id,
            item.dedupe,
            item.state,
            item.rank,
            json,
            item.created_at,
            item.updated_at
        ],
    )?;
    Ok(())
}

fn min_rank(conn: &Connection, project: &str) -> AppResult<f64> {
    let r: Option<f64> = conn.query_row(
        "SELECT MIN(rank) FROM ratchet_items WHERE project_id IS NULLIF(?1, '')",
        params![project],
        |r| r.get(0),
    )?;
    Ok(r.unwrap_or(0.0))
}

// ---- Vetting against the charter ----

/// Whether `path` falls under `pattern`. `*` matches any run of characters,
/// `/` included, and a pattern without `*` also covers everything below it.
pub fn path_matches(pattern: &str, path: &str) -> bool {
    let clean = |s: &str| {
        s.trim()
            .trim_start_matches("./")
            .trim_end_matches('/')
            .to_string()
    };
    let (p, f) = (clean(pattern), clean(path));
    if p.is_empty() || f.is_empty() {
        return false;
    }
    if !p.contains('*') {
        return f == p || f.starts_with(&format!("{p}/"));
    }
    // `dir/**` covers `dir` itself too.
    if let Some(dir) = p.strip_suffix("/**")
        && f == dir
    {
        return true;
    }
    crate::rules::glob_match(&p, &f)
}

/// The first off-limits pattern a file hits, if any.
pub fn protected_hit(files: &[String], charter: Option<&Charter>) -> Option<(String, String)> {
    let extra = charter.map(|c| c.off_limits.as_slice()).unwrap_or(&[]);
    for f in files {
        for p in ALWAYS_OFF_LIMITS
            .iter()
            .map(|s| s.to_string())
            .chain(extra.iter().cloned())
        {
            if path_matches(&p, f) {
                return Some((f.clone(), p));
            }
        }
    }
    None
}

/// Why the charter blocks this item, or `None` if it may go ahead.
pub fn vet(item: &Item, charter: Option<&Charter>) -> Option<String> {
    if !charter::LANES.iter().any(|(id, _)| *id == item.lane) {
        return Some(format!("{} isn't a lane the loop offers.", item.lane));
    }
    if let Some(c) = charter
        && !c.lanes.iter().any(|l| l == &item.lane)
    {
        return Some(format!(
            "The charter doesn't allow the {} lane. Edit the charter to turn it on.",
            item.lane
        ));
    }
    if let Some((file, pattern)) = protected_hit(&item.files, charter) {
        return Some(format!(
            "It would touch {file}, which is off limits ({pattern})."
        ));
    }
    None
}

/// The charter's primary metric and its model, used to rank.
fn primary(charter: Option<&Charter>) -> Option<(String, Option<String>)> {
    charter?
        .metrics
        .iter()
        .find(|m| m.primary)
        .map(|m| (m.id.clone(), m.model.clone()))
}

/// Higher is more worth doing. Person items don't use this: they go on top.
pub fn score(item: &Item, charter: Option<&Charter>) -> f64 {
    let base = match item.source.as_str() {
        "bench" => 40.0,
        "commands" => 35.0,
        "model" => 25.0,
        "repairs" => 30.0,
        "goals" => 20.0,
        _ => 10.0,
    };
    let mut s = base + f64::from(item.evidence.min(50));
    if let Some((metric, model)) = primary(charter) {
        if item.target.as_deref() == Some(metric.as_str()) {
            s += 15.0;
        }
        if model.is_some() && item.model == model {
            s += 15.0;
        }
    }
    s
}

// ---- Collecting ----

/// What a collector found, before it is merged into the backlog.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub dedupe: String,
    pub title: String,
    pub lane: String,
    pub why: String,
    pub check: String,
    pub target: Option<String>,
    pub source: String,
    pub model: Option<String>,
    pub evidence: u32,
    /// Set when the answer is a tuned setting, not work for the loop.
    pub change: Option<Change>,
}

fn repair_title(kind: &str, model: &str) -> Option<(&'static str, String)> {
    let m = short(model);
    Some(match kind {
        "invalid_json" => ("fix", format!("Repair invalid JSON tool calls from {m}")),
        "unknown_tool" => ("tune", format!("Make tool names clearer to {m}")),
        "bad_arguments" => ("tune", format!("Make tool arguments clearer to {m}")),
        "truncation" => ("tune", format!("Stop {m}'s replies getting cut off")),
        "repetition" => ("tune", format!("Stop {m} repeating itself")),
        "ignored_instructions" => ("tune", format!("Get {m} to follow the system prompt")),
        _ => return None,
    })
}

/// Repairs in traces since `since`: (model, failure kind) → (repairs, traces).
pub fn count_repairs(
    conn: &Connection,
    since: &str,
) -> AppResult<BTreeMap<(String, String), (u32, u32)>> {
    let mut stmt = conn.prepare(
        "SELECT model, steps FROM harness_traces WHERE model IS NOT NULL AND created_at >= ?1",
    )?;
    let rows = stmt.query_map(params![since], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut out: BTreeMap<(String, String), (u32, u32)> = BTreeMap::new();
    for row in rows {
        let (model, steps) = row?;
        let Ok(Value::Array(steps)) = serde_json::from_str::<Value>(&steps) else {
            continue;
        };
        let mut kinds: BTreeMap<String, u32> = BTreeMap::new();
        for s in &steps {
            if s.get("kind").and_then(Value::as_str) != Some("repair") {
                continue;
            }
            if let Some(k) = s.pointer("/failure/kind").and_then(Value::as_str) {
                *kinds.entry(k.to_string()).or_default() += 1;
            }
        }
        for (k, n) in kinds {
            let e = out.entry((model.clone(), k)).or_default();
            e.0 += n;
            e.1 += 1;
        }
    }
    Ok(out)
}

pub fn from_repairs(counts: &BTreeMap<(String, String), (u32, u32)>) -> Vec<Candidate> {
    counts
        .iter()
        .filter(|(_, (n, _))| *n >= MIN_REPAIRS)
        .filter_map(|((model, kind), (n, traces))| {
            let (lane, title) = repair_title(kind, model)?;
            let label = kind.replace('_', " ");
            Some(Candidate {
                dedupe: format!("repairs:{model}:{kind}"),
                title,
                lane: lane.into(),
                why: format!(
                    "{n} {label} repairs in {traces} run{} over the last {LOOKBACK_DAYS} days.",
                    if *traces == 1 { "" } else { "s" }
                ),
                check: String::new(),
                target: Some("tool_call_repairs".into()),
                source: "repairs".into(),
                model: Some(model.clone()),
                evidence: *n,
                change: None,
            })
        })
        .collect()
}

/// The newest cached bench rows for each model, from the fitness harness.
pub fn latest_bench(conn: &Connection) -> AppResult<Vec<crate::fitness::Row>> {
    let mut stmt = conn.prepare(
        "SELECT model, rows FROM fitness_runs f
         WHERE settings IS NULL AND created_at = (
             SELECT MAX(created_at) FROM fitness_runs g WHERE g.model = f.model AND g.settings IS NULL
         )",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for row in rows {
        let (model, json) = row?;
        if !seen.insert(model) {
            continue;
        }
        if let Ok(rows) = serde_json::from_str::<Vec<crate::fitness::Row>>(&json) {
            out.extend(rows);
        }
    }
    Ok(out)
}

/// One item per (model, task) that didn't pass every run. Held-out rows are
/// never used: the loop must not learn what they are.
pub fn from_bench(rows: &[crate::fitness::Row]) -> Vec<Candidate> {
    let mut by: BTreeMap<(String, String), (u32, u32)> = BTreeMap::new();
    for r in rows.iter().filter(|r| !r.held_out) {
        let e = by.entry((r.model.clone(), r.task.clone())).or_default();
        e.0 += 1;
        if r.pass {
            e.1 += 1;
        }
    }
    by.into_iter()
        .filter(|(_, (runs, passed))| passed < runs)
        .map(|((model, task), (runs, passed))| {
            let id = task.split('-').next().unwrap_or(&task).to_string();
            Candidate {
                dedupe: format!("bench:{model}:{task}"),
                title: format!("Get {} to pass bench task {task}", short(&model)),
                // Never passing points at a bug; sometimes passing at tuning.
                lane: if passed == 0 { "fix" } else { "tune" }.into(),
                why: format!("Passed {passed} of {runs} runs in the last fitness run."),
                check: format!(
                    "npm run bench -- -t {id} -m {model} --repeat {}",
                    runs.max(1)
                ),
                target: Some("bench_pass_rate".into()),
                source: "bench".into(),
                model: Some(model),
                evidence: runs - passed,
                change: None,
            }
        })
        .collect()
}

/// Goals in this project's chats that ended stuck, failed or out of budget.
pub fn from_goals(conn: &Connection, project: &str, since: &str) -> AppResult<Vec<Candidate>> {
    let mut stmt = conn.prepare(
        "SELECT g.body FROM goals g JOIN conversations c ON c.id = g.conversation_id
         WHERE c.project_id = ?1 AND g.updated_at >= ?2",
    )?;
    let rows = stmt.query_map(params![project, since], read_row)?;
    let mut out = Vec::new();
    for row in rows {
        let Ok(goal) = serde_json::from_str::<crate::goal::Goal>(&row?) else {
            continue;
        };
        use crate::goal::GoalStatus as S;
        if !matches!(goal.status, S::Stuck | S::Failed | S::Budget) {
            continue;
        }
        let objective: String = goal.spec.objective.chars().take(80).collect();
        out.push(Candidate {
            dedupe: format!("goal:{}", goal.id),
            title: format!(
                "Find out why a goal ended {}: {objective}",
                goal.status.label()
            ),
            lane: "fix".into(),
            why: goal.reason.clone().unwrap_or_else(|| {
                format!("Ended {} after {} turns.", goal.status.label(), goal.turns)
            }),
            check: goal.spec.check_command.clone(),
            target: None,
            source: "goals".into(),
            model: None,
            evidence: 1,
            change: None,
        });
        // The same failure, kept as a bench task, stops it coming back.
        out.push(Candidate {
            dedupe: format!("bench-goal:{}", goal.id),
            title: format!(
                "Turn a goal that ended {} into a bench task: {objective}",
                goal.status.label()
            ),
            lane: "bench".into(),
            why: goal.reason.clone().unwrap_or_else(|| {
                format!("Ended {} after {} turns.", goal.status.label(), goal.turns)
            }),
            check: String::new(),
            target: None,
            source: "goals".into(),
            model: None,
            evidence: 1,
            change: None,
        });
    }
    Ok(out)
}

/// What a collection did, for the person and the logbook.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub found: BTreeMap<String, u32>,
    pub added: u32,
    pub updated: u32,
    pub reopened: u32,
    pub blocked: u32,
}

impl Report {
    pub fn add(&mut self, other: Report) {
        for (source, n) in other.found {
            *self.found.entry(source).or_default() += n;
        }
        self.added += other.added;
        self.updated += other.updated;
        self.reopened += other.reopened;
        self.blocked += other.blocked;
    }
}

/// Merges candidates into the project's backlog.
pub fn merge(
    conn: &Connection,
    project: &str,
    charter: Option<&Charter>,
    candidates: Vec<Candidate>,
) -> AppResult<Report> {
    let mut report = Report::default();
    let t = now();
    for c in candidates {
        *report.found.entry(c.source.clone()).or_default() += 1;
        match by_dedupe(conn, project, &c.dedupe)? {
            Some(mut item) => {
                // An accepted suggestion may be undone by hand later, so it can
                // come back like a dropped one.
                if item.state == DONE && item.change.is_none() {
                    continue;
                }
                let more = c.evidence > item.evidence;
                let old = item.evidence;
                item.why = c.why;
                item.source = c.source;
                item.change = c.change;
                item.evidence = c.evidence;
                item.updated_at = t.clone();
                match item.state.as_str() {
                    DROPPED | DONE => {
                        if c.evidence >= old.max(1) * REOPEN_FACTOR {
                            item.state = PROPOSED.into();
                            item.note =
                                Some(format!("Back with more evidence ({old} → {}).", c.evidence));
                            report.reopened += 1;
                        } else {
                            continue;
                        }
                    }
                    PARKED => {}
                    _ => {
                        // The charter may have changed since: vet again.
                        match vet(&item, charter) {
                            Some(why) => {
                                item.state = BLOCKED.into();
                                item.note = Some(why);
                            }
                            None if item.state == BLOCKED => {
                                item.state = PROPOSED.into();
                                item.note = None;
                            }
                            None => {}
                        }
                    }
                }
                if !item.moved && item.state != PARKED {
                    item.rank = -score(&item, charter);
                }
                if more || item.state != PARKED {
                    report.updated += 1;
                }
                save(conn, &item)?;
            }
            None => {
                let mut item = Item {
                    id: uuid::Uuid::new_v4().to_string(),
                    project_id: project.into(),
                    dedupe: c.dedupe,
                    title: c.title,
                    lane: c.lane,
                    why: c.why,
                    check: c.check,
                    target: c.target,
                    source: c.source,
                    model: c.model,
                    evidence: c.evidence,
                    change: c.change,
                    created_at: t.clone(),
                    updated_at: t.clone(),
                    ..Item::default()
                };
                if let Some(why) = vet(&item, charter) {
                    item.state = BLOCKED.into();
                    item.note = Some(why);
                    report.blocked += 1;
                }
                item.rank = -score(&item, charter);
                report.added += 1;
                save(conn, &item)?;
            }
        }
    }
    Ok(report)
}

/// Runs every collector and merges what they find.
pub fn collect(conn: &Connection, project: &str, charter: Option<&Charter>) -> AppResult<Report> {
    let since = since();
    // Suggestions first: a failure one of them answers isn't raised twice.
    let mut report = learning::collect_all(conn)?;
    let suggestions = everywhere(conn)?;
    let mut repairs = count_repairs(conn, &since)?;
    repairs.retain(|(model, kind), _| !answered(&suggestions, model, kind, &since));
    let mut all = from_repairs(&repairs);
    all.extend(from_bench(&latest_bench(conn)?));
    all.extend(from_goals(conn, project, &since)?);
    report.add(merge(conn, project, charter, all)?);
    Ok(report)
}

// ---- What the person does ----

/// A person's idea, or their edit to an item.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Input {
    pub title: String,
    pub lane: String,
    pub why: String,
    pub check: String,
    pub target: Option<String>,
    pub files: Vec<String>,
    pub size: String,
}

fn apply_input(item: &mut Item, input: Input) -> AppResult<()> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(AppError::Other("Give the idea a title.".into()));
    }
    item.title = title.into();
    item.lane = if input.lane.trim().is_empty() {
        "tune".into()
    } else {
        input.lane.trim().to_lowercase()
    };
    item.why = input.why.trim().into();
    item.check = input.check.trim().into();
    item.target = input.target.filter(|t| !t.trim().is_empty());
    item.files = input
        .files
        .into_iter()
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty())
        .collect();
    item.size = match input.size.trim().to_uppercase().as_str() {
        "M" => "M",
        "L" => "L",
        _ => "S",
    }
    .into();
    Ok(())
}

/// Adds the person's idea on top of the list.
pub fn add(
    conn: &Connection,
    project: &str,
    charter: Option<&Charter>,
    input: Input,
) -> AppResult<Item> {
    let t = now();
    let mut item = Item {
        id: uuid::Uuid::new_v4().to_string(),
        project_id: project.into(),
        dedupe: format!("person:{}", uuid::Uuid::new_v4()),
        source: "person".into(),
        moved: true,
        created_at: t.clone(),
        updated_at: t,
        ..Item::default()
    };
    apply_input(&mut item, input)?;
    item.rank = min_rank(conn, project)? - 1.0;
    if let Some(why) = vet(&item, charter) {
        item.state = BLOCKED.into();
        item.note = Some(why);
    }
    save(conn, &item)?;
    Ok(item)
}

pub fn edit(
    conn: &Connection,
    id: &str,
    charter: Option<&Charter>,
    input: Input,
) -> AppResult<Item> {
    let mut item = get(conn, id)?;
    if item.change.is_some() {
        return Err(AppError::Other(
            "A suggestion can be accepted or dismissed, not edited.".into(),
        ));
    }
    apply_input(&mut item, input)?;
    item.updated_at = now();
    if matches!(item.state.as_str(), PROPOSED | APPROVED | BLOCKED) {
        match vet(&item, charter) {
            Some(why) => {
                item.state = BLOCKED.into();
                item.note = Some(why);
            }
            None if item.state == BLOCKED => {
                item.state = PROPOSED.into();
                item.note = None;
            }
            None => {}
        }
    }
    save(conn, &item)?;
    Ok(item)
}

/// approve, park, drop, reopen, top, up or down.
pub fn act(
    conn: &Connection,
    id: &str,
    action: &str,
    note: Option<String>,
    charter: Option<&Charter>,
) -> AppResult<Item> {
    let mut item = get(conn, id)?;
    if item.change.is_some() {
        match action {
            "approve" => return learning::accept(conn, id),
            "drop" => return learning::dismiss(conn, id),
            _ => {}
        }
    }
    let note = note.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
    match action {
        "approve" => {
            if let Some(why) = vet(&item, charter) {
                return Err(AppError::Other(why));
            }
            if charter::TARGETED_LANES.contains(&item.lane.as_str())
                && let Some(c) = charter
                && let Err(why) = crate::ratchet::target_command(&item, c)
            {
                return Err(AppError::Other(why));
            }
            if let Some(c) = charter
                && let Some(k) = c.commands.iter().find(|k| {
                    k.hidden && !item.check.trim().is_empty() && k.run.trim() == item.check.trim()
                })
            {
                return Err(AppError::Other(format!(
                    "Its check is {}, which is held out: the worker must never see it. Give it another check.",
                    k.name
                )));
            }
            if matches!(item.lane.as_str(), "fix" | "tool") && item.check.trim().is_empty() {
                return Err(AppError::Other(
                    "Add a check first: a command that fails now and should pass after the change."
                        .into(),
                ));
            }
            item.state = APPROVED.into();
            item.note = None;
        }
        "park" => {
            item.state = PARKED.into();
            item.note = note;
        }
        "drop" => {
            item.state = DROPPED.into();
            item.note = Some(note.unwrap_or_else(|| "Dropped.".into()));
        }
        "reopen" => {
            item.state = PROPOSED.into();
            item.note = None;
            if let Some(why) = vet(&item, charter) {
                item.state = BLOCKED.into();
                item.note = Some(why);
            }
        }
        "top" => {
            item.rank = min_rank(conn, &item.project_id)? - 1.0;
            item.moved = true;
        }
        "up" | "down" => {
            let mut same: Vec<Item> = list(conn, &item.project_id)?
                .into_iter()
                .filter(|i| i.state == item.state)
                .collect();
            sort(&mut same);
            let at = same.iter().position(|i| i.id == item.id).unwrap_or(0);
            let other = if action == "up" {
                at.checked_sub(1)
            } else {
                Some(at + 1).filter(|j| *j < same.len())
            };
            if let Some(j) = other {
                let mut o = same[j].clone();
                // Equal ranks can't be swapped into an order: nudge apart.
                let (a, b) = (item.rank, o.rank);
                let (a, b) = if a == b {
                    if action == "up" {
                        (b - 0.5, a)
                    } else {
                        (b + 0.5, a)
                    }
                } else {
                    (b, a)
                };
                item.rank = a;
                o.rank = b;
                item.moved = true;
                o.moved = true;
                save(conn, &o)?;
            }
        }
        other => return Err(AppError::Other(format!("unknown action {other:?}"))),
    }
    item.updated_at = now();
    save(conn, &item)?;
    Ok(item)
}

/// Deletes one of the person's own ideas. Collected items are dropped
/// instead, so the same evidence doesn't bring them straight back.
pub fn remove(conn: &Connection, id: &str) -> AppResult<()> {
    if get(conn, id)?.source != "person" {
        return Err(AppError::Other(
            "Only your own ideas can be deleted. Drop this one instead, so it stays remembered."
                .into(),
        ));
    }
    conn.execute("DELETE FROM ratchet_items WHERE id = ?1", params![id])?;
    Ok(())
}

// ---- What the app and the headless runner call ----

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Backlog {
    pub items: Vec<Item>,
    pub counts: BTreeMap<String, u32>,
    pub report: Option<Report>,
}

fn charter_of(conn: &Connection, project: &str) -> AppResult<Option<Charter>> {
    Ok(charter::get(conn, project)?.and_then(|r| r.charter))
}

fn backlog(conn: &Connection, project: &str, report: Option<Report>) -> AppResult<Backlog> {
    let items = list(conn, project)?;
    let mut counts = BTreeMap::new();
    for i in &items {
        *counts.entry(i.state.clone()).or_default() += 1;
    }
    Ok(Backlog {
        items,
        counts,
        report,
    })
}

pub fn show(conn: &Connection, project: &str) -> AppResult<Backlog> {
    backlog(conn, project, None)
}

/// The backlog with a collector's report, for callers outside this module.
pub fn with_report(conn: &Connection, project: &str, report: Report) -> AppResult<Backlog> {
    backlog(conn, project, Some(report))
}

pub fn collect_saved(conn: &Connection, project: &str) -> AppResult<Backlog> {
    let charter = charter_of(conn, project)?.ok_or_else(|| {
        AppError::Other("Write the charter first: the backlog is checked against it.".into())
    })?;
    let report = collect(conn, project, Some(&charter))?;
    backlog(conn, project, Some(report))
}

pub fn add_saved(conn: &Connection, project: &str, input: Input) -> AppResult<Item> {
    let charter = charter_of(conn, project)?;
    add(conn, project, charter.as_ref(), input)
}

pub fn edit_saved(conn: &Connection, id: &str, input: Input) -> AppResult<Item> {
    let project = get(conn, id)?.project_id;
    let charter = charter_of(conn, &project)?;
    edit(conn, id, charter.as_ref(), input)
}

pub fn act_saved(
    conn: &Connection,
    id: &str,
    action: &str,
    note: Option<String>,
) -> AppResult<Item> {
    let project = get(conn, id)?.project_id;
    let charter = charter_of(conn, &project)?;
    act(conn, id, action, note, charter.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fitness::Row;

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        conn.execute(
            "INSERT INTO projects (id, name, instructions, files, created_at, updated_at) VALUES ('p1', 'P', '', '[]', 'x', 'x')",
            [],
        )
        .unwrap();
        conn
    }

    fn charter(lanes: &[&str]) -> Charter {
        Charter {
            lanes: lanes.iter().map(|s| s.to_string()).collect(),
            off_limits: vec!["src/theme".into()],
            ..Charter::default()
        }
    }

    fn cand(dedupe: &str, lane: &str, evidence: u32) -> Candidate {
        Candidate {
            dedupe: dedupe.into(),
            title: format!("Item {dedupe}"),
            lane: lane.into(),
            why: "because".into(),
            check: String::new(),
            target: None,
            source: "bench".into(),
            model: None,
            evidence,
            change: None,
        }
    }

    #[test]
    fn paths_match_globs_and_folders() {
        assert!(path_matches("bench/**", "bench/tasks/01/check.mjs"));
        assert!(path_matches("bench/**", "bench"));
        assert!(path_matches(
            "src-tauri/src/ratchet*.rs",
            "src-tauri/src/ratchet_backlog.rs"
        ));
        assert!(path_matches("src/theme", "./src/theme/colors.ts"));
        assert!(!path_matches("src/theme", "src/themes.ts"));
        assert!(!path_matches("bench/**", "src/bench.rs"));
    }

    #[test]
    fn vet_blocks_lanes_and_protected_files() {
        let c = charter(&["tune"]);
        let mut item = Item {
            lane: "fix".into(),
            ..Item::default()
        };
        assert!(vet(&item, Some(&c)).unwrap().contains("fix lane"));
        item.lane = "tune".into();
        assert_eq!(vet(&item, Some(&c)), None);
        item.files = vec!["src-tauri/src/fitness.rs".into()];
        assert!(vet(&item, Some(&c)).unwrap().contains("off limits"));
        item.files = vec!["src/theme/a.css".into()];
        assert!(vet(&item, Some(&c)).unwrap().contains("src/theme"));
        item.lane = "refactor".into();
        item.files.clear();
        assert!(vet(&item, None).unwrap().contains("isn't a lane"));
    }

    #[test]
    fn repairs_become_items_past_the_threshold() {
        let mut counts = BTreeMap::new();
        counts.insert(
            ("ollama::qwen3.5:9b".to_string(), "invalid_json".to_string()),
            (7, 3),
        );
        counts.insert(
            ("ollama::qwen4".to_string(), "truncation".to_string()),
            (2, 2),
        );
        let c = from_repairs(&counts);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].lane, "fix");
        assert_eq!(c[0].title, "Repair invalid JSON tool calls from qwen3.5:9b");
        assert!(c[0].why.starts_with("7 invalid json repairs in 3 runs"));
    }

    #[test]
    fn counts_repairs_from_traces() {
        let conn = db();
        let steps = r#"[{"kind":"model"},{"kind":"repair","failure":{"kind":"invalid_json"}},{"kind":"repair","failure":{"kind":"invalid_json"}}]"#;
        for (id, when) in [
            ("t1", now()),
            ("t2", now()),
            ("old", "2000-01-01T00:00:00+00:00".into()),
        ] {
            conn.execute(
                "INSERT INTO harness_traces (id, source, title, model, created_at, steps) VALUES (?1, 'chat', 't', 'm', ?2, ?3)",
                params![id, when, steps],
            )
            .unwrap();
        }
        let since = (chrono::Utc::now() - chrono::Duration::days(1)).to_rfc3339();
        let counts = count_repairs(&conn, &since).unwrap();
        assert_eq!(
            counts[&("m".to_string(), "invalid_json".to_string())],
            (4, 2)
        );
    }

    #[test]
    fn bench_misses_skip_held_out_rows() {
        let row = |task: &str, pass: bool, held_out: bool| Row {
            task: task.into(),
            model: "ollama::q".into(),
            pass,
            seconds: 1.0,
            prompt_tokens: 1,
            reply_tokens: 1,
            held_out,
        };
        let rows = vec![
            row("05-fences", false, false),
            row("05-fences", false, false),
            row("07-tests", true, false),
            row("07-tests", false, false),
            row("08-ok", true, false),
            row("held-out-01", false, true),
        ];
        let c = from_bench(&rows);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].lane, "fix");
        assert_eq!(c[0].check, "npm run bench -- -t 05 -m ollama::q --repeat 2");
        assert_eq!(c[1].lane, "tune");
        assert!(c.iter().all(|c| !c.dedupe.contains("held-out")));
    }

    #[test]
    fn merge_adds_updates_blocks_and_remembers_drops() {
        let conn = db();
        let c = charter(&["tune", "fix"]);
        let r = merge(
            &conn,
            "p1",
            Some(&c),
            vec![cand("a", "fix", 3), cand("b", "tool", 1)],
        )
        .unwrap();
        assert_eq!((r.added, r.blocked), (2, 1));
        let items = list(&conn, "p1").unwrap();
        assert_eq!(items[0].dedupe, "a");
        assert_eq!(items[1].state, BLOCKED);

        // Same evidence again: updated, not duplicated.
        let r = merge(&conn, "p1", Some(&c), vec![cand("a", "fix", 3)]).unwrap();
        assert_eq!((r.added, r.updated), (0, 1));
        assert_eq!(list(&conn, "p1").unwrap().len(), 2);

        // Dropped stays dropped until the evidence doubles.
        let a = list(&conn, "p1").unwrap()[0].clone();
        act(&conn, &a.id, "drop", Some("tried it".into()), Some(&c)).unwrap();
        merge(&conn, "p1", Some(&c), vec![cand("a", "fix", 5)]).unwrap();
        assert_eq!(get(&conn, &a.id).unwrap().state, DROPPED);
        let r = merge(&conn, "p1", Some(&c), vec![cand("a", "fix", 6)]).unwrap();
        assert_eq!(r.reopened, 1);
        let back = get(&conn, &a.id).unwrap();
        assert_eq!(back.state, PROPOSED);
        assert!(back.note.unwrap().contains("3 → 6"));

        // Allowing the lane unblocks on the next collection.
        let c2 = charter(&["tune", "fix", "tool"]);
        merge(&conn, "p1", Some(&c2), vec![cand("b", "tool", 1)]).unwrap();
        let b = list(&conn, "p1")
            .unwrap()
            .into_iter()
            .find(|i| i.dedupe == "b")
            .unwrap();
        assert_eq!(b.state, PROPOSED);
    }

    #[test]
    fn person_items_go_on_top_and_need_a_check_for_code_lanes() {
        let conn = db();
        let c = charter(&["tune", "fix"]);
        merge(&conn, "p1", Some(&c), vec![cand("a", "tune", 40)]).unwrap();
        let mine = add(
            &conn,
            "p1",
            Some(&c),
            Input {
                title: "Fix the fence bug".into(),
                lane: "fix".into(),
                ..Input::default()
            },
        )
        .unwrap();
        assert_eq!(list(&conn, "p1").unwrap()[0].id, mine.id);
        let err = act(&conn, &mine.id, "approve", None, Some(&c)).unwrap_err();
        assert!(err.to_string().contains("Add a check"));
        edit(
            &conn,
            &mine.id,
            Some(&c),
            Input {
                title: "Fix the fence bug".into(),
                lane: "fix".into(),
                check: "cargo test fences".into(),
                ..Input::default()
            },
        )
        .unwrap();
        let ok = act(&conn, &mine.id, "approve", None, Some(&c)).unwrap();
        assert_eq!(ok.state, APPROVED);
        assert!(add(&conn, "p1", Some(&c), Input::default()).is_err());
    }

    #[test]
    fn up_and_down_reorder_within_a_state() {
        let conn = db();
        let c = charter(&["tune"]);
        merge(
            &conn,
            "p1",
            Some(&c),
            vec![
                cand("a", "tune", 30),
                cand("b", "tune", 20),
                cand("c", "tune", 10),
            ],
        )
        .unwrap();
        let order = |conn: &Connection| -> Vec<String> {
            list(conn, "p1")
                .unwrap()
                .into_iter()
                .map(|i| i.dedupe)
                .collect()
        };
        assert_eq!(order(&conn), ["a", "b", "c"]);
        let c_id = list(&conn, "p1").unwrap()[2].id.clone();
        act(&conn, &c_id, "up", None, Some(&c)).unwrap();
        assert_eq!(order(&conn), ["a", "c", "b"]);
        act(&conn, &c_id, "top", None, Some(&c)).unwrap();
        assert_eq!(order(&conn), ["c", "a", "b"]);
        act(&conn, &c_id, "down", None, Some(&c)).unwrap();
        assert_eq!(order(&conn), ["a", "c", "b"]);
        // Collecting again keeps a moved item's place.
        merge(&conn, "p1", Some(&c), vec![cand("c", "tune", 10)]).unwrap();
        assert_eq!(order(&conn), ["a", "c", "b"]);
    }

    #[test]
    fn stuck_goals_in_the_project_become_items() {
        let conn = db();
        conn.execute(
            "INSERT INTO conversations (id, title, model, created_at, updated_at, project_id) VALUES ('c1', 't', 'm', 'x', 'x', 'p1')",
            [],
        )
        .unwrap();
        let goal = |id: &str, status: &str| {
            serde_json::json!({
                "id": id, "conversationId": "c1",
                "spec": {"objective": "Make the tests pass", "checkCommand": "npm test"},
                "status": status, "reason": "No progress in 3 turns.", "workspace": "/w",
                "commits": true, "turns": 4, "turnLimit": 20, "tokens": 0, "elapsedSecs": 0,
                "setupDone": true, "progress": [], "createdAt": "x", "updatedAt": "x"
            })
            .to_string()
        };
        for (id, status) in [("g1", "stuck"), ("g2", "passed")] {
            conn.execute(
                "INSERT INTO goals (id, conversation_id, body, created_at, updated_at) VALUES (?1, 'c1', ?2, ?3, ?3)",
                params![id, goal(id, status), now()],
            )
            .unwrap();
        }
        let since = (chrono::Utc::now() - chrono::Duration::days(1)).to_rfc3339();
        let c = from_goals(&conn, "p1", &since).unwrap();
        // A fix item, and a bench item to keep the failure from coming back.
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].dedupe, "goal:g1");
        assert_eq!(
            (c[1].dedupe.as_str(), c[1].lane.as_str()),
            ("bench-goal:g1", "bench")
        );
        assert_eq!(
            c[0].title,
            "Find out why a goal ended stuck: Make the tests pass"
        );
        assert_eq!(c[0].check, "npm test");
        assert!(from_goals(&conn, "other", &since).unwrap().is_empty());
    }

    #[test]
    fn latest_bench_reads_the_newest_run_per_model() {
        let conn = db();
        let rows = |pass: bool| {
            serde_json::json!([{"task": "01-a", "model": "m", "pass": pass, "seconds": 1.0}])
                .to_string()
        };
        for (key, when, pass) in [("k1", "2026-01-01", false), ("k2", "2026-02-01", true)] {
            conn.execute(
                "INSERT INTO fitness_runs (key, binary_hash, model, tier, repeat, rows, created_at) VALUES (?1, 'h', 'm', 2, 1, ?2, ?3)",
                params![key, rows(pass), when],
            )
            .unwrap();
        }
        let got = latest_bench(&conn).unwrap();
        assert_eq!(got.len(), 1);
        assert!(got[0].pass);
    }
}
