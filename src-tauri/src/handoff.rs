//! Suggests carrying on with a bigger installed model, and never switches on
//! its own in a chat.
//!
//! A suggestion needs a reason: the [guard](crate::guard) stopped a stuck
//! turn, or the turn needed something this model was measured as weak at, more
//! than once. It also needs somewhere to go: a bigger model that is installed,
//! fits in memory, and hasn't itself measured as weak at the same thing.
//!
//! In a chat the person says yes or no. Goals and `outrein run` have nobody to
//! ask, so they follow a setting that is off by default. Every other run
//! without a person, such as a bake-off, measures the model it was given and
//! never hands off. See `docs/adaptive-harness/handoff.md`.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::backend::ModelEntry;
use crate::db;
use crate::error::AppResult;
use crate::guard::StuckKind;
use crate::ollama::VramFit;
use crate::router::{PriorTool, canonical_key};
use crate::tuning::Tally;

/// Below this share of passes, measured more than once, a model is weak at it.
const WEAK: f64 = 0.7;
/// How much better a bigger model must have measured, when both were.
const CLEAR_GAP: f64 = 0.2;
/// How many times bigger a model must be to count as a step up.
const BIGGER: f64 = 1.2;

/// A slow server doesn't hold up the end of a turn for a suggestion.
const LIST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

const UNATTENDED_KEY: &str = "handoff_unattended";

/// An ability a turn can need, and that probes measure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Need {
    Tools,
    Code,
    Json,
}

impl Need {
    fn missed(self) -> &'static str {
        match self {
            Self::Tools => {
                "This needed tool calls, and {model} missed some of those in its probes."
            }
            Self::Code => "This needed code, and {model} got some of that wrong in its probes.",
            Self::Json => "This needed JSON, and {model} got some of that wrong in its probes.",
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Self::Tools => "tool calls",
            Self::Code => "code",
            Self::Json => "JSON",
        }
    }
}

/// Why a bigger model is worth suggesting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Stuck(StuckKind),
    Weak(Need),
}

impl Cause {
    fn id(self) -> &'static str {
        match self {
            Self::Stuck(_) => "stuck",
            Self::Weak(_) => "weak",
        }
    }

    /// What the bigger model should be good at. A runaway reply isn't about
    /// any ability the probes measure.
    fn need(self) -> Option<Need> {
        match self {
            Self::Stuck(StuckKind::Runaway) => None,
            Self::Stuck(_) => Some(Need::Tools),
            Self::Weak(need) => Some(need),
        }
    }
}

/// What a finished turn did, for judging what it needed.
pub struct Turn<'a> {
    pub request: &'a str,
    pub answer: &'a str,
    pub tools: &'a [PriorTool],
    pub edited_code: bool,
}

const CODE_EXTENSIONS: &[&str] = &[
    "c", "cc", "cpp", "cs", "css", "go", "h", "hpp", "html", "java", "js", "jsx", "kt", "lua",
    "mjs", "php", "py", "rb", "rs", "scala", "sh", "sql", "svelte", "swift", "ts", "tsx", "vue",
];
const CODE_FENCES: &[&str] = &[
    "bash",
    "javascript",
    "python",
    "ruby",
    "rust",
    "shell",
    "typescript",
];

pub fn is_code_path(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| CODE_EXTENSIONS.contains(&e.to_lowercase().as_str()))
}

/// The abilities a turn plainly used, the most telling first.
pub fn needs(turn: &Turn<'_>) -> Vec<Need> {
    let fenced = turn.answer.lines().any(|line| {
        line.trim_start().strip_prefix("```").is_some_and(|tag| {
            let tag = tag.trim().to_lowercase();
            CODE_EXTENSIONS.contains(&tag.as_str()) || CODE_FENCES.contains(&tag.as_str())
        })
    });
    let json = turn
        .request
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| word.eq_ignore_ascii_case("json"));
    let mut found = Vec::new();
    if !turn.tools.is_empty() {
        found.push(Need::Tools);
    }
    if turn.edited_code || fenced {
        found.push(Need::Code);
    }
    if json {
        found.push(Need::Json);
    }
    found
}

/// An installed model, with how it did at the ability in question.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub key: String,
    pub name: String,
    pub bytes: u64,
    pub params: Option<f64>,
    pub fit: Option<VramFit>,
    pub ability: Tally,
}

/// Billions of parameters from a server's label, such as "7.6B" or "596.05M".
pub(crate) fn billions(label: &str) -> Option<f64> {
    let label = label.trim();
    let unit = label.chars().last()?;
    let number: f64 = label[..label.len() - unit.len_utf8()].trim().parse().ok()?;
    match unit.to_ascii_uppercase() {
        'B' => Some(number),
        'M' => Some(number / 1000.0),
        _ => None,
    }
    .filter(|n| *n > 0.0)
}

/// How many times bigger `to` is. Parameters say more than the file does, as
/// files also differ in how far they were compressed.
fn times_bigger(from: &Candidate, to: &Candidate) -> Option<f64> {
    match (from.params, to.params) {
        (Some(a), Some(b)) => Some(b / a),
        _ if from.bytes > 0 && to.bytes > 0 => Some(to.bytes as f64 / from.bytes as f64),
        _ => None,
    }
}

/// The model to suggest: one that measured well first, then the next size up.
pub fn pick<'a>(
    cause: Cause,
    from: &Candidate,
    installed: &'a [Candidate],
) -> Option<&'a Candidate> {
    let mut found: Vec<(f64, &Candidate)> = installed
        .iter()
        .filter(|m| matches!(m.fit, Some(VramFit::Fits | VramFit::Tight)))
        .filter(|m| cause.need().is_none() || !m.ability.weak(WEAK))
        .filter(|m| {
            !matches!(cause, Cause::Weak(_))
                || !m.ability.solid()
                || m.ability.rate() - from.ability.rate() >= CLEAR_GAP
        })
        .filter_map(|m| Some((times_bigger(from, m)?, m)))
        .filter(|(times, _)| *times >= BIGGER)
        .collect();
    let rank = |m: &Candidate| {
        (
            cause.need().is_none() || !m.ability.solid(),
            m.fit == Some(VramFit::Tight),
        )
    };
    found.sort_by(|(a, x), (b, y)| rank(x).cmp(&rank(y)).then(a.total_cmp(b)));
    found.first().map(|(_, m)| *m)
}

/// A suggestion, as the chat and Runs show it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub id: String,
    /// `stuck` or `weak`.
    pub cause: &'static str,
    pub from: String,
    pub to: String,
    pub to_name: String,
    /// Why a bigger model might help.
    pub reason: String,
    /// What is known about the model suggested.
    pub detail: String,
    /// Sending this one job to the cloud, when the person connected a provider.
    /// With no bigger model on this Mac, `to` is this one too.
    pub cloud: Option<crate::hosted::Offer>,
}

fn describe(cause: Cause, from: &Candidate, to: &Candidate) -> Suggestion {
    let room = match to.fit {
        Some(VramFit::Tight) => "is installed and just fits in memory",
        _ => "is installed and fits in memory",
    };
    let known = match cause.need() {
        Some(need) if to.ability.solid() => {
            format!(" It did well with {} in its probes.", need.noun())
        }
        _ => " It's bigger, but it hasn't been measured on this, so it may not do better.".into(),
    };
    Suggestion {
        id: uuid::Uuid::new_v4().to_string(),
        cause: cause.id(),
        from: from.key.clone(),
        to: to.key.clone(),
        to_name: to.name.clone(),
        reason: reason(cause, from),
        detail: format!("{} {room}.{known}", to.name),
        cloud: None,
    }
}

/// The suggestion when nothing bigger on this Mac would do.
fn describe_cloud(cause: Cause, from: &Candidate, offer: crate::hosted::Offer) -> Suggestion {
    Suggestion {
        id: uuid::Uuid::new_v4().to_string(),
        cause: cause.id(),
        from: from.key.clone(),
        to: offer.to.clone(),
        to_name: offer.to_name.clone(),
        reason: reason(cause, from),
        detail: "No bigger model on this Mac fits the job. A cloud model might do better.".into(),
        cloud: Some(offer),
    }
}

fn reason(cause: Cause, from: &Candidate) -> String {
    match cause {
        Cause::Stuck(_) => format!("{} got stuck on this.", from.name),
        Cause::Weak(need) => need.missed().replace("{model}", &from.name),
    }
}

fn candidate(
    conn: &Connection,
    m: &ModelEntry,
    need: Option<Need>,
    budget: Option<u64>,
) -> AppResult<Candidate> {
    let fit = m.fit.or_else(|| {
        budget
            .filter(|_| m.size > 0)
            .map(|b| crate::ollama::classify_fit(m.size, b))
    });
    Ok(Candidate {
        key: m.key.clone(),
        name: m.name.clone(),
        bytes: m.size,
        params: m.parameter_size.as_deref().and_then(billions),
        fit,
        ability: match need {
            Some(need) => ability(conn, &m.key, need)?,
            None => Tally::default(),
        },
    })
}

/// Ollama's list doesn't say which models only embed text, but their names do.
pub(crate) fn can_chat(m: &ModelEntry) -> bool {
    m.capabilities.embeddings != Some(true)
        && m.capabilities.chat != Some(false)
        && !m.name.to_lowercase().contains("embed")
}

fn ability(conn: &Connection, model: &str, need: Need) -> AppResult<Tally> {
    match need {
        // The way of calling tools this model actually uses here.
        Need::Tools => crate::tuning::tool_calls(conn, model),
        Need::Json => axis(conn, model, "json"),
        Need::Code => axis(conn, model, "code"),
    }
}

fn axis(conn: &Connection, model: &str, id: &str) -> AppResult<Tally> {
    let print = crate::fingerprint::for_model(conn, model)?;
    Ok(print
        .axes
        .iter()
        .find(|a| a.id == id)
        .and_then(|a| {
            let passed = (a.value? * f64::from(a.samples)).round() as u32;
            Some(Tally {
                passed,
                total: a.samples,
            })
        })
        .unwrap_or_default())
}

fn same_model(a: &str, b: &str) -> bool {
    let (a, b) = (canonical_key(a), canonical_key(b));
    let ((server_a, name_a), (server_b, name_b)) =
        (crate::backend::split_key(&a), crate::backend::split_key(&b));
    server_a == server_b && crate::ollama::same_model(name_a, name_b)
}

/// The first need this model measured as weak at, if any.
fn weakness(conn: &Connection, model: &str, turn: &Turn<'_>) -> AppResult<Option<Need>> {
    for need in needs(turn) {
        if ability(conn, model, need)?.weak(WEAK) {
            return Ok(Some(need));
        }
    }
    Ok(None)
}

tokio::task_local! {
    /// Set for goals and `outrein run`, which may hand off without a person.
    static UNATTENDED: bool;
}

/// Runs `fut` where a stuck turn may lead to a handoff nobody is asked about.
pub async fn unattended<F: std::future::Future>(on: bool, fut: F) -> F::Output {
    UNATTENDED.scope(on, fut).await
}

/// Works out whether to suggest a bigger model after a turn, saves it, and
/// notes it in Runs. The servers are asked for their models only once there
/// is a reason to.
pub async fn after_turn(
    state: &AppState,
    conv: &str,
    model: &str,
    stuck: Option<StuckKind>,
    turn: Option<Turn<'_>>,
    attended: bool,
    // A person is reading along, so the cloud may be offered too.
    person: bool,
) -> AppResult<Option<Suggestion>> {
    if !attended && !(stuck.is_some() && UNATTENDED.try_with(|on| *on).unwrap_or(false)) {
        return Ok(None);
    }
    let cause = {
        let conn = state.db.lock().unwrap();
        if !crate::tuning::active(&conn, model)?.handoff {
            return Ok(None);
        }
        match (stuck, turn) {
            (Some(kind), _) => Cause::Stuck(kind),
            // One quiet suggestion for each model in a chat is enough.
            (None, Some(turn)) if !suggested_before(&conn, conv, model)? => {
                match weakness(&conn, model, &turn)? {
                    Some(need) => Cause::Weak(need),
                    None => return Ok(None),
                }
            }
            _ => return Ok(None),
        }
    };
    let listing = tokio::time::timeout(LIST_TIMEOUT, crate::models_with_runtime(state));
    let Ok(Ok(list)) = listing.await else {
        return Ok(None);
    };
    let conn = state.db.lock().unwrap();
    let budget = crate::ollama::effective_budget_bytes(&db::runtime_prefs(&conn)?.vram_budget);
    let Some(entry) = list.models.iter().find(|m| same_model(&m.key, model)) else {
        return Ok(None);
    };
    let need = cause.need();
    let mut from = candidate(&conn, entry, need, budget)?;
    if let Some(need) = need {
        from.ability = ability(&conn, model, need)?;
    }
    let installed = list
        .models
        .iter()
        .filter(|m| can_chat(m) && m.away.is_none())
        .map(|m| candidate(&conn, m, need, budget))
        .collect::<AppResult<Vec<_>>>()?;
    // From a cloud model there is nowhere further to go.
    let cloud = if person && entry.place != crate::place::Place::Cloud {
        crate::hosted::offer(&conn, conv)?
    } else {
        None
    };
    let found = match (pick(cause, &from, &installed), cloud) {
        (Some(to), cloud) => Suggestion {
            cloud,
            ..describe(cause, &from, to)
        },
        (None, Some(offer)) => describe_cloud(cause, &from, offer),
        (None, None) => return Ok(None),
    };
    save(&conn, conv, &found)?;
    drop(conn);
    crate::trace::record_note(
        state,
        conv,
        "handoff",
        &format!("Suggested {}", found.to_name),
        &format!("{} {}", found.reason, found.detail),
    );
    Ok(Some(found))
}

fn save(conn: &Connection, conv: &str, s: &Suggestion) -> AppResult<()> {
    // A newer suggestion takes the place of one nobody answered.
    settle(conn, conv, "passed")?;
    conn.execute(
        "INSERT INTO handoffs (id, conversation_id, cause, from_model, to_model, reason, status, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'waiting', ?7)",
        params![
            s.id,
            conv,
            s.cause,
            s.from,
            s.to,
            s.reason,
            chrono::Utc::now().to_rfc3339()
        ],
    )?;
    Ok(())
}

fn settle(conn: &Connection, conv: &str, status: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE handoffs SET status = ?2, decided_at = ?3 WHERE conversation_id = ?1 AND status = 'waiting'",
        params![conv, status, chrono::Utc::now().to_rfc3339()],
    )?;
    Ok(())
}

fn suggested_before(conn: &Connection, conv: &str, from: &str) -> AppResult<bool> {
    let mut stmt = conn
        .prepare("SELECT from_model FROM handoffs WHERE conversation_id = ?1 AND cause = 'weak'")?;
    let rows = stmt.query_map(params![conv], |r| r.get::<_, String>(0))?;
    for row in rows {
        if same_model(&row?, from) {
            return Ok(true);
        }
    }
    Ok(false)
}

struct Waiting {
    from: String,
    to: String,
    reason: String,
}

fn waiting(conn: &Connection, conv: &str) -> AppResult<Option<Waiting>> {
    Ok(conn
        .query_row(
            "SELECT from_model, to_model, reason FROM handoffs
             WHERE conversation_id = ?1 AND status = 'waiting'",
            params![conv],
            |r| {
                Ok(Waiting {
                    from: r.get(0)?,
                    to: r.get(1)?,
                    reason: r.get(2)?,
                })
            },
        )
        .optional()?)
}

/// Settles a waiting suggestion as the next turn starts, whichever way the
/// person went on: on the suggested model it was a yes, and Runs says so.
pub fn begin_turn(state: &AppState, conv: &str, model: &str) -> AppResult<()> {
    let taken = {
        let conn = state.db.lock().unwrap();
        let Some(w) = waiting(&conn, conv)? else {
            return Ok(());
        };
        // One job in the cloud is a yes too, whichever model came first.
        let taken = same_model(&w.to, model) || crate::hosted::is_one_job();
        settle(&conn, conv, if taken { "accepted" } else { "passed" })?;
        taken.then_some(w)
    };
    if let Some(w) = taken {
        let name = |key: &str| crate::backend::split_key(&canonical_key(key)).1.to_string();
        crate::trace::record_note(
            state,
            conv,
            "handoff",
            &format!("Continued with {}", name(model)),
            &format!("Handed off from {}. {}", name(&w.from), w.reason),
        );
    }
    Ok(())
}

/// The person said no. The same model isn't suggested against again here
/// unless a turn gets stuck.
pub fn decline(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE handoffs SET status = 'declined', decided_at = ?2 WHERE id = ?1 AND status = 'waiting'",
        params![id, chrono::Utc::now().to_rfc3339()],
    )?;
    Ok(())
}

/// The bigger model a run without a person carries on with.
pub fn next_model(conn: &Connection, conv: &str) -> AppResult<Option<String>> {
    Ok(waiting(conn, conv)?.map(|w| w.to))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandoffSettings {
    /// Goals and headless runs may carry on with a bigger model when stuck.
    pub unattended: bool,
}

pub fn load(conn: &Connection) -> AppResult<HandoffSettings> {
    Ok(HandoffSettings {
        unattended: db::get_setting(conn, UNATTENDED_KEY)?.as_deref() == Some("on"),
    })
}

pub fn save_settings(conn: &Connection, s: HandoffSettings) -> AppResult<HandoffSettings> {
    db::set_setting(
        conn,
        UNATTENDED_KEY,
        if s.unattended { "on" } else { "off" },
    )?;
    load(conn)
}

/// Sent to the bigger model when a run without a person hands off.
pub const CARRY_ON: &str = "Pick this up from where it stopped. Use the summary above, don't repeat what already failed, and finish what is left.";

#[cfg(test)]
mod tests {
    use super::*;

    fn model(name: &str, params: f64, fit: VramFit, passed: u32, total: u32) -> Candidate {
        Candidate {
            key: format!("ollama::{name}"),
            name: name.into(),
            bytes: (params * 1e9) as u64,
            params: Some(params),
            fit: Some(fit),
            ability: Tally { passed, total },
        }
    }

    const TOOLS: Cause = Cause::Weak(Need::Tools);

    #[test]
    fn needs_come_from_what_the_turn_did() {
        let turn = |request, answer, tools, edited_code| {
            needs(&Turn {
                request,
                answer,
                tools,
                edited_code,
            })
        };
        let called = [PriorTool {
            name: "read_file".into(),
            ok: true,
        }];
        assert!(turn("What is a fox?", "An animal.", &[], false).is_empty());
        assert_eq!(turn("Look at this", "Done.", &called, false), [Need::Tools]);
        assert_eq!(
            turn("Fix it", "Done.", &called, true),
            [Need::Tools, Need::Code]
        );
        assert_eq!(
            turn("Sort a list", "```python\nsorted(x)\n```", &[], false),
            [Need::Code]
        );
        assert!(turn("Plan it", "```\n1. a\n```", &[], false).is_empty());
        assert_eq!(turn("Reply as JSON.", "{}", &[], false), [Need::Json]);
        assert!(is_code_path("src/App.TSX") && !is_code_path("notes.md"));
    }

    #[test]
    fn picks_a_bigger_model_that_fits_and_prefers_one_that_measured_well() {
        let from = model("small", 4.0, VramFit::Fits, 1, 4);
        let list = [
            from.clone(),
            model("same-size", 4.3, VramFit::Fits, 4, 4),
            model("medium", 8.0, VramFit::Fits, 0, 0),
            model("large", 14.0, VramFit::Fits, 4, 4),
            model("huge", 70.0, VramFit::Spill, 4, 4),
        ];
        assert_eq!(pick(TOOLS, &from, &list).unwrap().name, "large");
        // With nothing measured, the next size up.
        assert_eq!(pick(TOOLS, &from, &list[..3]).unwrap().name, "medium");
        // The largest one here has nowhere to go.
        assert!(pick(TOOLS, &list[3], &list).is_none());
    }

    #[test]
    fn never_picks_one_that_measured_no_better_or_may_not_fit() {
        let from = model("small", 4.0, VramFit::Fits, 2, 3);
        let weak = model("weak", 8.0, VramFit::Fits, 1, 4);
        let little_better = model("meh", 9.0, VramFit::Fits, 3, 4);
        let mut unknown = model("unknown", 9.0, VramFit::Fits, 4, 4);
        unknown.fit = None;
        assert!(
            pick(
                TOOLS,
                &from,
                &[weak.clone(), little_better.clone(), unknown]
            )
            .is_none()
        );
        // A stuck turn is its own reason, so a small gain is enough, but not a weak model.
        let stuck = Cause::Stuck(StuckKind::Failing);
        assert_eq!(
            pick(stuck, &from, &[weak, little_better]).unwrap().name,
            "meh"
        );
    }

    #[test]
    fn size_is_parameters_when_known_and_the_file_otherwise() {
        assert_eq!(billions("7.6B"), Some(7.6));
        assert_eq!(billions("500M"), Some(0.5));
        assert_eq!(billions(""), None);
        assert_eq!(billions("big"), None);
        // A less compressed copy of the same model is a bigger file, not a bigger model.
        let from = model("m-q4", 8.0, VramFit::Fits, 0, 2);
        let mut q8 = model("m-q8", 8.0, VramFit::Fits, 0, 0);
        q8.bytes *= 2;
        assert!(pick(TOOLS, &from, &[q8.clone()]).is_none());
        q8.params = None;
        assert!(pick(TOOLS, &from, &[q8]).is_some());
    }

    #[test]
    fn says_what_is_known_and_what_is_not() {
        let from = model("small", 4.0, VramFit::Fits, 1, 4);
        let good = describe(TOOLS, &from, &model("large", 14.0, VramFit::Tight, 4, 4));
        assert_eq!(
            good.reason,
            "This needed tool calls, and small missed some of those in its probes."
        );
        assert_eq!(
            good.detail,
            "large is installed and just fits in memory. It did well with tool calls in its probes."
        );
        let new = describe(
            Cause::Stuck(StuckKind::Repeat),
            &from,
            &model("new", 8.0, VramFit::Fits, 1, 1),
        );
        assert_eq!(new.reason, "small got stuck on this.");
        assert!(new.detail.contains("hasn't been measured"));
    }

    #[test]
    fn a_suggestion_is_settled_once_and_remembered() {
        let conn = db::open_in_memory().unwrap();
        let conv = db::create_conversation(&conn, None, None).unwrap().id;
        let from = model("small", 4.0, VramFit::Fits, 1, 4);
        let s = describe(TOOLS, &from, &model("large", 14.0, VramFit::Fits, 4, 4));
        assert!(!suggested_before(&conn, &conv, "small").unwrap());
        save(&conn, &conv, &s).unwrap();
        assert_eq!(
            next_model(&conn, &conv).unwrap().as_deref(),
            Some("ollama::large")
        );
        decline(&conn, &s.id).unwrap();
        assert!(next_model(&conn, &conv).unwrap().is_none());
        assert!(suggested_before(&conn, &conv, "small").unwrap());
        assert!(!suggested_before(&conn, &conv, "ollama::other").unwrap());
    }

    #[test]
    fn unattended_handoffs_are_off_until_asked_for() {
        let conn = db::open_in_memory().unwrap();
        assert!(!load(&conn).unwrap().unattended);
        assert!(
            save_settings(&conn, HandoffSettings { unattended: true })
                .unwrap()
                .unattended
        );
    }
}
