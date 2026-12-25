//! Auto: Pip picks the model for a message.
//!
//! The rule is one number, the seconds until a good answer: loading and
//! reading, then the work, then the chance of a poor answer times what that
//! costs. A model that can't take the message is out. The model already in use
//! stays unless another one saves enough to be worth the switch, and in a chat
//! that is under way it stays for as long as it is loaded and can do the job.
//!
//! [`decide`] is plain arithmetic over [`roster`](crate::roster) cards, so it
//! can be tested and explained. [`pick`] gathers what it needs. When a person
//! chose the model, [`watch`] notes what Auto would have done and changes
//! nothing. See `docs/auto.md`.

use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::activity::View;
use crate::agent::ChatEvent;
use crate::attach::Attachment;
use crate::backend::{Away, BackendConfig, Kind, ModelList};
use crate::db;
use crate::error::{AppError, AppResult};
use crate::ollama::VramFit;
use crate::roster::{self, Card};
use crate::router::canonical_key;
use crate::runtime::EventSink;

/// A switch has to save this share of the time, and this many seconds.
const WORTH_SHARE: f64 = 0.2;
const WORTH_SECONDS: f64 = 10.0;
/// Jobs tried before a model counts as tested.
const TESTED: u32 = 12;
/// How much of a guess is believed until a model has been tested. A new model
/// can still win on speed or size, but not by looking as good as a proven one.
const DOUBT: f64 = 0.85;
/// How many jobs a guess from the size is worth, and how many jobs a model's
/// overall score is worth against one kit's.
const GUESS_WEIGHT: f64 = 6.0;
const OVERALL_WEIGHT: f64 = 24.0;
/// What is left of a model's chances in a chat with tools when it wasn't made to
/// call them and hasn't been measured. Outrein can describe tools to it in words.
const NOT_FOR_TOOLS: f64 = 0.5;
/// Tokens written for one job, thinking included, when only the writing speed
/// is known. These are the averages of the two shipped runs that pass most of
/// their jobs. The time of a tested model is its middle job, which is shorter, so
/// this leans against a model nobody has timed: some write three times as much
/// as others for the same job.
const WRITTEN: &[(&str, f64)] = &[
    ("engineering", 2_200.0),
    ("writing", 500.0),
    ("knowledge", 650.0),
    ("science", 400.0),
    ("video", 750.0),
];
/// Tokens the instructions and tools take before the message itself.
const OVERHEAD: u32 = 3_000;
const IMAGE_TOKENS: u32 = 1_000;

/// A server that doesn't answer in time is left out of this choice.
const LIST_TIMEOUT: Duration = Duration::from_secs(4);
/// How long to wait for a model to leave memory before loading another anyway.
const LEAVE_TIMEOUT: Duration = Duration::from_secs(10);
const CARE_KEY: &str = "auto_care";

/// How much a poor answer costs, against waiting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "camelCase")]
pub enum Care {
    Quick,
    #[default]
    Balanced,
    Careful,
}

impl Care {
    fn miss_seconds(self) -> f64 {
        match self {
            Self::Quick => 20.0,
            Self::Balanced => 60.0,
            Self::Careful => 180.0,
        }
    }
}

/// What a message needs from a model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Need {
    pub images: bool,
    /// The message with its files. Older messages can be summarised; this can't.
    pub message_tokens: u32,
    /// Everything another model would have to read first.
    pub chat_tokens: u32,
    pub tools: bool,
    /// The job kit nearest to this work, when something says which.
    pub kit: Option<String>,
}

/// The chat's model, once it has one.
#[derive(Debug, Clone, Copy, Default)]
pub struct Underway<'a> {
    pub model: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// The chat's model carries on.
    Kept,
    /// It was in memory, and nothing else was worth loading.
    Loaded,
    /// The other one can't see the pictures.
    Sees,
    /// The message is too long for the other one.
    Longer,
    /// The chat's model isn't there any more.
    Gone,
    /// Worth the wait to load.
    Better,
    /// Nothing was loaded, and this one gets there soonest.
    Soonest,
    /// No other model can take this.
    Only,
}

/// One model as Auto saw it. The times are absent when it was ruled out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Considered {
    pub key: String,
    pub name: String,
    pub loaded: bool,
    /// Job kits say how good it is. Otherwise its size does, which is a guess.
    pub tested: bool,
    /// Why it was ruled out.
    pub out: Option<String>,
    pub wait_seconds: Option<f64>,
    pub work_seconds: Option<f64>,
    /// Chance of a good answer, 0 to 1.
    pub chance: Option<f64>,
    /// Seconds to a good answer, all told.
    pub total_seconds: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub model: String,
    pub name: String,
    /// The model this chat was on, when it changes.
    pub from_name: Option<String>,
    pub reason: Reason,
    pub text: String,
    /// About how long it takes to load. Absent when it is in memory.
    pub load_seconds: Option<f64>,
    pub care: Care,
    /// Loaded models of other servers that have to go first, by key.
    #[serde(default)]
    pub makes_room: Vec<String>,
    /// The best first, then those ruled out.
    pub considered: Vec<Considered>,
}

/// A choice and the message it was for.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    pub message_id: String,
    #[serde(flatten)]
    pub choice: Choice,
}

/// Passed jobs we would expect from its size alone, fitted loosely to the
/// three models with shipped scores.
fn guess(card: &Card) -> f64 {
    let billions = card.params.unwrap_or(card.bytes as f64 / 0.62e9).max(0.1);
    (0.15 + 0.35 * (billions / 3.0).log2()).clamp(0.05, 0.85)
}

fn jobs(card: &Card) -> u32 {
    card.scores.iter().map(|s| s.jobs).sum()
}

fn overall(card: &Card) -> f64 {
    let passed: f64 = card.scores.iter().map(|s| s.rate * f64::from(s.jobs)).sum();
    let doubted = guess(card) * DOUBT;
    (passed + doubted * GUESS_WEIGHT) / (f64::from(jobs(card)) + GUESS_WEIGHT)
}

fn unwritable(e: serde_json::Error) -> AppError {
    AppError::Other(format!("Couldn't save Auto's choice: {e}"))
}

/// Chance of a good answer. One kit's score moves it from the overall score
/// only so far, as twelve jobs leave a lot to luck.
fn chance(card: &Card, need: &Need) -> f64 {
    let all = overall(card);
    let kit = need
        .kit
        .as_ref()
        .and_then(|id| card.scores.iter().find(|s| s.kit == *id));
    let p = match kit {
        Some(s) => {
            let n = f64::from(s.jobs);
            (s.rate * n + all * OVERALL_WEIGHT) / (n + OVERALL_WEIGHT)
        }
        None => all,
    };
    match card.tools {
        Some(rate) if need.tools && rate < 0.7 => p * rate,
        None if need.tools && card.made_for_tools == Some(false) => p * NOT_FOR_TOOLS,
        _ => p,
    }
}

fn load_seconds(card: &Card) -> f64 {
    // Not measured yet: a disk that reads 1.5 GB a second, and a start.
    card.pace
        .load_seconds
        .unwrap_or(2.0 + card.bytes as f64 / 1.5e9)
}

fn wait(card: &Card, need: &Need, current: bool) -> f64 {
    if card.loaded && current {
        return 0.0;
    }
    let load = if card.loaded { 0.0 } else { load_seconds(card) };
    let tokens = need.chat_tokens + if need.tools { OVERHEAD } else { 500 };
    load + f64::from(tokens) / card.pace.reads.unwrap_or(400.0).max(20.0)
}

fn written(need: &Need) -> f64 {
    let kit = need.kit.as_deref();
    let same = WRITTEN.iter().find(|(id, _)| Some(*id) == kit);
    same.map_or_else(
        || WRITTEN.iter().map(|(_, n)| n).sum::<f64>() / WRITTEN.len() as f64,
        |(_, n)| *n,
    )
}

fn work(card: &Card, need: &Need) -> f64 {
    let timed = |s: &roster::Score| s.seconds;
    let kit = need
        .kit
        .as_ref()
        .and_then(|id| card.scores.iter().find(|s| s.kit == *id))
        .and_then(timed);
    if let Some(seconds) = kit {
        return seconds;
    }
    let all: Vec<f64> = card.scores.iter().filter_map(timed).collect();
    if !all.is_empty() {
        return all.iter().sum::<f64>() / all.len() as f64;
    }
    // Not measured yet: a Mac moves about 150 GB a second, once a token.
    let speed = card
        .pace
        .writes
        .unwrap_or_else(|| (150e9 / card.bytes.max(1) as f64).clamp(5.0, 80.0));
    written(need) / speed.max(1.0)
}

/// The rules a model can fail, the first given up last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bar {
    /// Privacy, so nothing makes this one give way.
    Away,
    Sees,
    Length,
    Fit,
    Room,
}

/// Loaded models of other servers that leave no room for this one. A server
/// makes room among its own.
fn crowd<'a>(card: &Card, cards: &'a [Card], budget: Option<u64>) -> Vec<&'a Card> {
    if card.loaded || card.fit.is_none() {
        return vec![];
    }
    let elsewhere: Vec<&Card> = cards
        .iter()
        .filter(|c| c.loaded && c.fit.is_some() && c.server != card.server)
        .collect();
    let held: u64 = elsewhere.iter().map(|c| c.bytes).sum();
    if budget.is_some_and(|b| card.bytes + held > b) {
        elsewhere
    } else {
        vec![]
    }
}

fn fails(card: &Card, need: &Need, cards: &[Card], budget: Option<u64>) -> Option<(Bar, String)> {
    match card.away {
        Some(Away::Server) => return Some((Bar::Away, "It's on another computer".into())),
        Some(Away::Cloud) => return Some((Bar::Away, "It runs in the cloud".into())),
        None => {}
    }
    if need.images && card.sees != Some(true) {
        return Some((Bar::Sees, "Can't see pictures".into()));
    }
    let least = need.message_tokens + if need.tools { OVERHEAD } else { 500 };
    if card.window.is_some_and(|w| least > w / 10 * 9) {
        return Some((Bar::Length, "The message is too long for it".into()));
    }
    if card.loaded {
        return None;
    }
    if card.fit == Some(VramFit::Spill) {
        return Some((Bar::Fit, "Too big for this Mac's memory".into()));
    }
    // Those that can be unloaded are, once this one is picked.
    let staying: Vec<&Card> = crowd(card, cards, budget)
        .into_iter()
        .filter(|c| !c.yields)
        .collect();
    let held: u64 = staying.iter().map(|c| c.bytes).sum();
    if held > 0 && budget.is_some_and(|b| card.bytes + held > b) {
        return Some((
            Bar::Room,
            format!("No room while {} is loaded", staying[0].name),
        ));
    }
    None
}

fn same(a: &str, b: &str) -> bool {
    canonical_key(a) == canonical_key(b)
}

/// "8 seconds", "about 2 minutes".
fn spell(seconds: f64) -> String {
    let s = seconds.round().max(1.0) as u64;
    match s {
        1 => "1 second".into(),
        2..=89 => format!("{s} seconds"),
        _ => format!("{} minutes", (s + 30) / 60),
    }
}

/// Picks a model, or `None` when there isn't one that can take the message.
pub fn decide(
    cards: &[Card],
    need: &Need,
    underway: Underway<'_>,
    care: Care,
    budget: Option<u64>,
) -> Option<Choice> {
    let is_current = |c: &Card| underway.model.is_some_and(|m| same(m, &c.key));
    let verdicts: Vec<Option<(Bar, String)>> = cards
        .iter()
        .map(|c| fails(c, need, cards, budget))
        .collect();
    // With nothing left, the memory rules give way: they rest on estimates.
    let allowed = [&[][..], &[Bar::Room], &[Bar::Room, Bar::Fit]]
        .into_iter()
        .find(|waived| {
            verdicts
                .iter()
                .any(|v| v.as_ref().is_none_or(|(bar, _)| waived.contains(bar)))
        })?;
    let passes = |i: usize| {
        verdicts[i]
            .as_ref()
            .is_none_or(|(bar, _)| allowed.contains(bar))
    };
    let tested = |c: &Card| jobs(c) >= TESTED;

    let mut considered: Vec<Considered> = Vec::new();
    for (i, c) in cards.iter().enumerate() {
        let mut row = Considered {
            key: c.key.clone(),
            name: c.name.clone(),
            loaded: c.loaded,
            tested: tested(c),
            out: None,
            wait_seconds: None,
            work_seconds: None,
            chance: None,
            total_seconds: None,
        };
        if !passes(i) {
            row.out = verdicts[i].as_ref().map(|(_, why)| why.clone());
        } else {
            let (wait, work, p) = (wait(c, need, is_current(c)), work(c, need), chance(c, need));
            row.wait_seconds = Some(wait);
            row.work_seconds = Some(work);
            row.chance = Some(p);
            row.total_seconds = Some(wait + work + (1.0 - p) * care.miss_seconds());
        }
        considered.push(row);
    }
    considered.sort_by(|a, b| {
        let key = |r: &Considered| r.total_seconds.unwrap_or(f64::INFINITY);
        key(a).total_cmp(&key(b)).then_with(|| a.name.cmp(&b.name))
    });

    let card = |key: &str| cards.iter().find(|c| c.key == key);
    let able = |r: &&Considered| r.total_seconds.is_some();
    let best = considered.iter().find(able)?;
    let current = considered
        .iter()
        .find(|r| underway.model.is_some_and(|m| same(m, &r.key)));
    let staying = match underway.model {
        Some(_) => current.filter(able),
        None => considered.iter().find(|r| r.loaded && able(r)),
    };
    let worth = |from: &Considered, to: &Considered| {
        let (a, b) = (
            from.total_seconds.unwrap_or(0.0),
            to.total_seconds.unwrap_or(0.0),
        );
        a - b >= WORTH_SECONDS && b <= a * (1.0 - WORTH_SHARE)
    };
    let saves = |from: &Considered, to: &Considered| {
        spell(from.total_seconds.unwrap_or(0.0) - to.total_seconds.unwrap_or(0.0))
    };

    let (picked, reason, mut text) = match (staying, underway.model) {
        (Some(now), Some(_)) if now.loaded => (
            now,
            Reason::Kept,
            format!("{} is loaded and can do this.", now.name),
        ),
        (Some(now), _) if !worth(now, best) => {
            if now.loaded {
                (
                    now,
                    Reason::Loaded,
                    format!(
                        "{} is already loaded, and no other model would save enough time to be worth loading.",
                        now.name
                    ),
                )
            } else {
                (
                    now,
                    Reason::Kept,
                    format!(
                        "{} has to load again, but no other model would be much quicker.",
                        now.name
                    ),
                )
            }
        }
        (Some(now), _) => (
            best,
            Reason::Better,
            format!(
                "{} should get to a good answer about {} sooner than {}, even with the time to load.",
                best.name,
                saves(now, best),
                now.name
            ),
        ),
        (None, Some(model)) => {
            let name = crate::backend::split_key(&canonical_key(model))
                .1
                .to_string();
            let bar = cards
                .iter()
                .position(is_current)
                .and_then(|i| verdicts[i].as_ref())
                .map(|(bar, _)| *bar);
            match bar {
                Some(Bar::Away) => (
                    best,
                    Reason::Gone,
                    format!("{name} isn't on this Mac, and Auto keeps your chats here."),
                ),
                Some(Bar::Sees) => (
                    best,
                    Reason::Sees,
                    format!("This message has a picture, and {name} can't see pictures."),
                ),
                Some(Bar::Length) => (
                    best,
                    Reason::Longer,
                    format!("This message is too long for {name}."),
                ),
                Some(_) => (
                    best,
                    Reason::Gone,
                    format!("There isn't room to load {name} again right now."),
                ),
                None => (
                    best,
                    Reason::Gone,
                    format!("{name} isn't available right now."),
                ),
            }
        }
        (None, None) if considered.iter().filter(able).count() == 1 => (
            best,
            Reason::Only,
            if cards.len() == 1 {
                format!("{} is the only model here.", best.name)
            } else {
                format!("{} is the only model that can take this.", best.name)
            },
        ),
        (None, None) => (
            best,
            Reason::Soonest,
            format!(
                "Nothing was loaded, and {} should get to a good answer soonest.",
                best.name
            ),
        ),
    };
    if !picked.tested && !matches!(reason, Reason::Kept | Reason::Only) {
        text.push_str(
            " It hasn't been tested on real jobs here, so this is partly a guess from its size.",
        );
    }
    let leaving: Vec<&Card> = card(&picked.key)
        .map(|c| crowd(c, cards, budget))
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c.yields)
        .collect();
    if !leaving.is_empty() {
        let names: Vec<&str> = leaving.iter().map(|c| c.name.as_str()).collect();
        text.push_str(&format!(
            " To make room, {} leaves memory first.",
            names.join(" and ")
        ));
    }
    let from_name = underway
        .model
        .filter(|m| !same(m, &picked.key))
        .map(|m| crate::backend::split_key(&canonical_key(m)).1.to_string());
    Some(Choice {
        model: picked.key.clone(),
        name: picked.name.clone(),
        from_name,
        reason,
        text,
        load_seconds: card(&picked.key).filter(|c| !c.loaded).map(load_seconds),
        care,
        makes_room: leaving.iter().map(|c| c.key.clone()).collect(),
        considered,
    })
}

/// Words that belong to one kind of work far more than to the others.
const SIGNS: &[(&str, &[&str])] = &[
    (
        "engineering",
        &[
            "bug",
            "compile",
            "refactor",
            "function",
            "unit test",
            "stack trace",
            "codebase",
            "repository",
            "typescript",
            "python",
            "rust",
            "javascript",
            "sql",
        ],
    ),
    (
        "video",
        &[
            "video",
            "subtitles",
            "captions",
            "storyboard",
            "shot list",
            "b-roll",
            "voiceover",
            "youtube",
            "footage",
        ],
    ),
    (
        "science",
        &[
            "hypothesis",
            "p-value",
            "regression",
            "data set",
            "dataset",
            "standard deviation",
            "experiment",
            "correlation",
            "sample size",
            "statistics",
        ],
    ),
    (
        "writing",
        &[
            "email",
            "rewrite",
            "shorten",
            "proofread",
            "tone",
            "newsletter",
            "press release",
            "cover letter",
            "blog post",
            "reply to",
        ],
    ),
    (
        "knowledge",
        &[
            "meeting",
            "minutes",
            "contract",
            "policy",
            "invoice",
            "action items",
            "compare",
            "extract",
            "summarise",
            "summarize",
        ],
    ),
];

/// The kit nearest to a message. The assistant's own kit comes first, then the
/// kind of files, then a few plain words. `None` when nothing stands out, and
/// it only shades the choice, so a wrong guess here costs little.
fn kit_for(assistant: Option<&str>, content: &str, files: &[Attachment]) -> Option<String> {
    if let Some(kit) = assistant.filter(|k| !k.is_empty()) {
        return Some(kit.into());
    }
    let names = files.iter().map(|f| f.name.as_str());
    let words = content
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| w.contains('.'));
    let named: Vec<&str> = names.chain(words).collect();
    if content.contains("```") || named.iter().any(|n| crate::handoff::is_code_path(n)) {
        return Some("engineering".into());
    }
    let ends = |kinds: &[&str]| {
        named.iter().any(|n| {
            n.rsplit_once('.')
                .is_some_and(|(_, e)| kinds.contains(&e.to_lowercase().as_str()))
        })
    };
    if ends(&["srt", "vtt"]) {
        return Some("video".into());
    }
    // Only the request, which is short. A pasted page would match everything.
    let start: String = content.chars().take(600).collect();
    let text = format!(
        " {} ",
        start
            .to_lowercase()
            .split(|c: char| !(c.is_alphanumeric() || c == '-'))
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    );
    let mut hits: Vec<(usize, &str)> = SIGNS
        .iter()
        .map(|(kit, signs)| {
            let found = signs
                .iter()
                .filter(|sign| text.contains(&format!(" {sign} ")))
                .count();
            (found, *kit)
        })
        .collect();
    hits.sort_by_key(|(found, _)| std::cmp::Reverse(*found));
    (hits[0].0 > hits[1].0).then(|| hits[0].1.into())
}

/// A message on its way, before anything about it is saved.
#[derive(Clone, Copy)]
pub struct Ask<'a> {
    pub conversation: Option<&'a str>,
    pub content: &'a str,
    pub images: usize,
    pub files: &'a [Attachment],
    pub tools: bool,
    /// A kit named by hand, from the command line.
    pub kit: Option<&'a str>,
}

struct Asked {
    need: Need,
    /// The model the chat last used, if anyone has answered in it.
    model: Option<String>,
    care: Care,
    budget: Option<u64>,
}

fn look(conn: &Connection, ask: &Ask<'_>) -> AppResult<Asked> {
    let count = crate::context::estimate_tokens;
    let files: u32 = ask.files.iter().map(|f| count(&f.text)).sum();
    let message = count(ask.content)
        .saturating_add(files)
        .saturating_add(ask.images as u32 * IMAGE_TOKENS);
    let (mut before, mut model, mut kit) = (0u32, None, None);
    if let Some(chat) = ask.conversation {
        for m in db::list_messages(conn, chat)? {
            before = before.saturating_add(count(&m.content));
            if m.role == "assistant" && m.route.as_deref() != Some("subagent") {
                model = m.model.or(model);
            }
        }
        kit = crate::profiles::for_conversation(conn, chat)?.and_then(|p| p.kit);
    }
    Ok(Asked {
        need: Need {
            images: ask.images > 0,
            message_tokens: message,
            chat_tokens: message.saturating_add(before),
            tools: ask.tools,
            kit: kit_for(ask.kit.or(kit.as_deref()), ask.content, ask.files),
        },
        model,
        care: care(conn)?,
        budget: crate::ollama::effective_budget_bytes(&db::runtime_prefs(conn)?.vram_budget),
    })
}

/// Which models see pictures. Asked only when there is one to look at.
async fn eyes(state: &AppState, cards: &mut [Card]) {
    let keys: Vec<String> = cards.iter().map(|c| c.key.clone()).collect();
    let found = futures_util::future::join_all(keys.iter().map(|key| async move {
        tokio::time::timeout(LIST_TIMEOUT, crate::vision::detect(state, key)).await
    }))
    .await;
    for (card, vision) in cards.iter_mut().zip(found) {
        if let Ok(Ok(vision)) = vision {
            card.sees = Some(vision.supported);
        }
    }
}

fn explain_none(list: &ModelList, need: &Need) -> AppError {
    AppError::Other(if list.models.is_empty() {
        match list.unreachable.first() {
            Some(u) => format!(
                "Auto found no models. {} isn't answering. Start it, or get a model in the Model hub.",
                u.backend_name
            ),
            None => "Auto found no models. Get one in the Model hub.".into(),
        }
    } else if list.models.iter().all(|m| m.away.is_some()) {
        "Auto keeps your chats on this Mac, and none of your models run here. Pick a model yourself, or let Outrein use a server by itself in Settings > Models.".into()
    } else if need.images {
        "None of your models can see pictures. Get one that can in the Model hub, or send the message without the picture.".into()
    } else {
        "This message is too long for every model you have. Send a shorter one, or fewer files."
            .into()
    })
}

/// Picks the model for a message in a chat.
pub async fn pick(state: &AppState, ask: &Ask<'_>, care: Option<Care>) -> AppResult<Choice> {
    let mut asked = look(&state.db.lock().unwrap(), ask)?;
    asked.care = care.unwrap_or(asked.care);
    let list = crate::models_within(state, LIST_TIMEOUT).await?;
    let mut cards = roster_of(state, &list)?;
    let servers = crate::backend::load(&state.db.lock().unwrap())?;
    let jobs = crate::activity::now(state).jobs;
    for card in &mut cards {
        card.yields = yields(card, &servers, &jobs, ask.conversation);
    }
    if asked.need.images {
        eyes(state, &mut cards).await;
    }
    decide(
        &cards,
        &asked.need,
        Underway {
            model: asked.model.as_deref(),
        },
        asked.care,
        asked.budget,
    )
    .ok_or_else(|| explain_none(&list, &asked.need))
}

/// Whether a loaded model can leave memory now. The built-in engine stops as a
/// whole, so work on any of its models holds them all.
fn yields(card: &Card, servers: &[BackendConfig], jobs: &[View], chat: Option<&str>) -> bool {
    let Some(server) = servers.iter().find(|s| s.id == card.server) else {
        return false;
    };
    let whole = server.kind == Kind::Engine;
    let busy = jobs
        .iter()
        // The chat being answered isn't in the way of its own next model.
        .filter(|j| chat.is_none() || j.chat_id.as_deref() != chat)
        .filter_map(|j| j.model.as_deref())
        .any(|m| {
            if whole {
                crate::backend::split_key(&canonical_key(m)).0 == card.server
            } else {
                same(m, &card.key)
            }
        });
    card.loaded
        && !busy
        && server.is_on_this_mac()
        && matches!(server.kind, Kind::Engine | Kind::Ollama)
}

/// Takes the models a choice named out of memory. When one won't go, the next
/// load is tried all the same, since the sizes are estimates.
pub async fn make_room(state: &AppState, choice: &Choice) {
    if choice.makes_room.is_empty() {
        return;
    }
    let Ok(servers) = crate::backend::load(&state.db.lock().unwrap()) else {
        return;
    };
    for key in &choice.makes_room {
        let (server, name) = crate::backend::split_key(key);
        match servers.iter().find(|s| s.id == server) {
            Some(s) if s.kind == Kind::Engine => {
                if let Some(engine) = crate::llamaengine::get() {
                    engine.stop().await;
                }
            }
            Some(s) if s.kind == Kind::Ollama => leave_ollama(&s.base_url, name).await,
            _ => {}
        }
    }
}

async fn leave_ollama(url: &str, name: &str) {
    let server = crate::ollama::Ollama::new(url);
    if server.unload(name).await.is_err() {
        return;
    }
    let gone = async {
        while let Ok(loaded) = server.ps().await {
            if !loaded.iter().any(|m| m.name == name) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    };
    let _ = tokio::time::timeout(LEAVE_TIMEOUT, gone).await;
}

fn roster_of(state: &AppState, list: &ModelList) -> AppResult<Vec<Card>> {
    let dir: &Path = &state.data_dir;
    roster::build(&state.db.lock().unwrap(), dir, list)
}

/// Passes a turn's events on. Once the message is saved it saves the choice
/// with it and shows it, and once the run's record is open it notes it there.
struct Told<'a> {
    state: &'a AppState,
    chat: &'a str,
    choice: Choice,
    noted: Mutex<bool>,
    to: &'a dyn EventSink,
}

impl<'a> Told<'a> {
    fn new(state: &'a AppState, chat: &'a str, choice: Choice, to: &'a dyn EventSink) -> Self {
        Self {
            state,
            chat,
            choice,
            noted: Mutex::new(false),
            to,
        }
    }
}

impl EventSink for Told<'_> {
    fn send(&self, event: ChatEvent) -> AppResult<()> {
        let message = match &event {
            ChatEvent::Started { user_message } => Some(user_message.id.clone()),
            _ => None,
        };
        if matches!(event, ChatEvent::Step { .. })
            && !std::mem::replace(&mut *self.noted.lock().unwrap(), true)
        {
            crate::trace::record_note(
                self.state,
                self.chat,
                "auto",
                &format!("Picked {}", self.choice.name),
                &record(&self.choice),
            );
        }
        self.to.send(event)?;
        let Some(message_id) = message else {
            return Ok(());
        };
        save(
            &self.state.db.lock().unwrap(),
            self.chat,
            Some(&message_id),
            &self.choice,
            &self.choice.model,
            true,
        )?;
        self.to.send(ChatEvent::AutoPicked {
            pick: Pick {
                message_id,
                choice: self.choice.clone(),
            },
        })
    }
}

/// The choice and its numbers, for Runs.
fn record(choice: &Choice) -> String {
    let mut lines = vec![choice.text.clone(), String::new()];
    for c in &choice.considered {
        lines.push(match (&c.out, c.total_seconds) {
            (Some(why), _) => format!("{}: {why}.", c.name),
            (None, Some(total)) => format!(
                "{}: {} in all. Wait {}, work {}, {:.0}% chance of a good answer{}.",
                c.name,
                spell(total),
                if c.wait_seconds.unwrap_or(0.0) < 0.5 {
                    "none".into()
                } else {
                    spell(c.wait_seconds.unwrap_or(0.0))
                },
                spell(c.work_seconds.unwrap_or(0.0)),
                c.chance.unwrap_or(0.0) * 100.0,
                if c.tested { "" } else { " (a guess)" }
            ),
            (None, None) => c.name.clone(),
        });
    }
    lines.join("\n")
}

/// Whether the assistant answering brings its own fast and heavy models, which
/// it uses step by step whatever the chat is on.
fn brings_models(conn: &Connection, chat: &str) -> AppResult<bool> {
    let set = |m: &Option<String>| m.as_deref().is_some_and(|m| !m.trim().is_empty());
    Ok(crate::profiles::for_conversation(conn, chat)?
        .is_some_and(|p| set(&p.fast_model) || set(&p.heavy_model)))
}

/// Runs a message. On Auto, Pip picks its model first. With `Some(false)` a
/// person picked it, and what Auto would have done is noted. With `None` it is
/// a one-off, such as a bigger model carrying on, and nothing is noted.
pub fn run<'a>(
    state: &'a AppState,
    args: crate::agent::RunArgs,
    auto: Option<bool>,
    on_event: &'a dyn EventSink,
) -> crate::agent::Turn<'a> {
    Box::pin(run_message(state, args, auto, on_event))
}

async fn run_message(
    state: &AppState,
    mut args: crate::agent::RunArgs,
    auto: Option<bool>,
    on_event: &dyn EventSink,
) -> AppResult<()> {
    let (chat, content, files) = (
        args.conversation_id.clone(),
        args.content.clone(),
        args.attachments.clone(),
    );
    let ask = Ask {
        conversation: Some(&chat),
        content: &content,
        images: args.images.len(),
        files: &files,
        tools: args.use_tools,
        kit: None,
    };
    let auto = match auto {
        Some(_) if brings_models(&state.db.lock().unwrap(), &chat)? => None,
        auto => auto,
    };
    if auto.is_none() {
        return crate::agent::run(state, args, on_event).await;
    }
    if auto == Some(false) {
        let used = args.model.clone();
        let turn = crate::agent::run(state, args, on_event);
        return watch(state, ask, &used, turn).await;
    }
    let choice = pick(state, &ask, None).await?;
    args.model.clone_from(&choice.model);
    make_room(state, &choice).await;
    let told = Told::new(state, &chat, choice, on_event);
    crate::agent::run(state, args, &told).await
}

/// Runs a turn on the model a person chose, and notes beside it what Auto
/// would have picked. The turn never waits for the note, and a turn that ends
/// first goes without one.
async fn watch<F>(state: &AppState, ask: Ask<'_>, used: &str, turn: F) -> AppResult<()>
where
    F: std::future::Future<Output = AppResult<()>>,
{
    let note = async {
        // Asked for first, before the turn loads anything.
        if let Ok(choice) = pick(state, &ask, None).await
            && let Some(chat) = ask.conversation
        {
            let _ = save(&state.db.lock().unwrap(), chat, None, &choice, used, false);
        }
    };
    let mut note = std::pin::pin!(note);
    let mut turn = std::pin::pin!(turn);
    let mut noted = false;
    loop {
        tokio::select! {
            biased;
            _ = &mut note, if !noted => noted = true,
            done = &mut turn => return done,
        }
    }
}

fn save(
    conn: &Connection,
    chat: &str,
    message: Option<&str>,
    choice: &Choice,
    used: &str,
    auto: bool,
) -> AppResult<()> {
    let reason = serde_json::to_value(choice.reason).map_err(unwritable)?;
    conn.execute(
        "INSERT INTO auto_choices (id, conversation_id, message_id, mode, picked, used, reason, choice, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            uuid::Uuid::new_v4().to_string(),
            chat,
            message,
            if auto { "auto" } else { "watch" },
            choice.model,
            used,
            reason.as_str().unwrap_or_default(),
            serde_json::to_string(choice).map_err(unwritable)?,
            db::now(),
        ],
    )?;
    Ok(())
}

/// Pip's choices in a chat, for the lines under its messages.
pub fn for_chat(conn: &Connection, chat: &str) -> AppResult<Vec<Pick>> {
    let mut st = conn.prepare(
        "SELECT message_id, choice FROM auto_choices
         WHERE conversation_id = ?1 AND mode = 'auto' AND message_id IS NOT NULL ORDER BY rowid",
    )?;
    let rows = st.query_map(params![chat], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut found = Vec::new();
    for row in rows {
        let (message_id, choice) = row?;
        // A row from a newer or older version that reads differently is left out.
        if let Ok(choice) = serde_json::from_str(&choice) {
            found.push(Pick { message_id, choice });
        }
    }
    Ok(found)
}

pub fn care(conn: &Connection) -> AppResult<Care> {
    Ok(db::get_setting(conn, CARE_KEY)?
        .and_then(|v| serde_json::from_value(serde_json::Value::String(v)).ok())
        .unwrap_or_default())
}

pub fn set_care(conn: &Connection, care: Care) -> AppResult<Care> {
    let value = serde_json::to_value(care).map_err(unwritable)?;
    db::set_setting(conn, CARE_KEY, value.as_str().unwrap_or_default())?;
    Ok(care)
}

/// What watching has shown: how often Auto and the person agreed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notes {
    pub messages: u32,
    pub agreed: u32,
    /// Messages where Auto would have loaded another model.
    pub switches: u32,
    /// The latest first.
    pub differed: Vec<Differed>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Differed {
    pub at: String,
    pub used: String,
    pub auto: String,
    pub why: String,
}

pub fn notes(conn: &Connection) -> AppResult<Notes> {
    let mut st = conn.prepare(
        "SELECT picked, used, choice, created_at FROM auto_choices WHERE mode = 'watch' ORDER BY rowid DESC",
    )?;
    let rows = st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    let mut out = Notes {
        messages: 0,
        agreed: 0,
        switches: 0,
        differed: Vec::new(),
    };
    for row in rows {
        let (auto, used, choice, at) = row?;
        let choice: Option<Choice> = serde_json::from_str(&choice).ok();
        out.messages += 1;
        if choice.as_ref().is_some_and(|c| c.load_seconds.is_some()) {
            out.switches += 1;
        }
        if same(&auto, &used) {
            out.agreed += 1;
        } else if out.differed.len() < 20 {
            out.differed.push(Differed {
                at,
                used,
                auto,
                why: choice.map(|c| c.text).unwrap_or_default(),
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::Score;
    use crate::usage::Pace;

    const GB: u64 = 1_000_000_000;

    fn card(key: &str, gb: f64) -> Card {
        let (server, name) = key.split_once("::").unwrap();
        Card {
            key: key.into(),
            name: name.into(),
            server: server.into(),
            bytes: (gb * GB as f64) as u64,
            params: None,
            loaded: false,
            fit: Some(VramFit::Fits),
            sees: None,
            window: Some(32_000),
            scores: vec![],
            made_for_tools: None,
            tools: None,
            pace: Pace::default(),
            away: None,
            yields: false,
        }
    }

    fn tested(mut card: Card, rate: f64, seconds: f64) -> Card {
        card.scores = ["engineering", "writing"]
            .map(|kit| Score {
                kit: kit.into(),
                jobs: 12,
                rate,
                seconds: Some(seconds),
            })
            .into();
        card
    }

    /// The two models from the job kits: the bigger one is better and faster.
    fn small() -> Card {
        tested(card("engine::small", 6.6), 0.7, 25.0)
    }

    fn big() -> Card {
        tested(card("ollama::big", 26.0), 0.85, 18.0)
    }

    fn loaded(mut c: Card) -> Card {
        c.loaded = true;
        c
    }

    fn ask() -> Need {
        Need {
            message_tokens: 200,
            chat_tokens: 200,
            tools: true,
            ..Default::default()
        }
    }

    fn choose(cards: &[Card], need: &Need, model: Option<&str>, care: Care) -> Choice {
        decide(cards, need, Underway { model }, care, Some(32 * GB)).unwrap()
    }

    #[test]
    fn a_model_off_this_mac_is_never_picked() {
        for why in [Away::Server, Away::Cloud] {
            let far = Card {
                away: Some(why),
                ..loaded(tested(card("box::far", 0.0), 1.0, 1.0))
            };
            let choice = choose(&[far.clone(), small()], &ask(), None, Care::Careful);
            assert_eq!(choice.name, "small");
            assert!(choice.considered.iter().any(|c| c.out.is_some()));
            // Not even to carry on a chat that was there.
            let choice = choose(
                &[far.clone(), small()],
                &ask(),
                Some("box::far"),
                Care::Careful,
            );
            assert_eq!(
                (choice.name.as_str(), choice.reason),
                ("small", Reason::Gone)
            );
            assert!(choice.text.contains("isn't on this Mac"));
            // A model here that is too big is still tried first.
            let mut huge = card("ollama::huge", 90.0);
            huge.fit = Some(VramFit::Spill);
            let choice = choose(&[far.clone(), huge], &ask(), None, Care::Balanced);
            assert_eq!(choice.name, "huge");
            assert!(decide(&[far], &ask(), Underway::default(), Care::Balanced, None).is_none());
        }
    }

    #[test]
    fn a_model_not_made_for_tools_has_to_be_measured() {
        let mut old = card("ollama::old", 6.6);
        old.made_for_tools = Some(false);
        let plain = Need {
            tools: false,
            ..ask()
        };
        assert!(chance(&old, &ask()) < chance(&old, &plain));
        old.tools = Some(0.95);
        assert_eq!(chance(&old, &ask()), chance(&old, &plain));
    }

    #[test]
    fn a_loaded_model_is_not_left_for_a_small_gain() {
        let cards = [loaded(small()), big()];
        let choice = choose(&cards, &ask(), None, Care::Balanced);
        assert_eq!(
            (choice.name.as_str(), choice.reason),
            ("small", Reason::Loaded)
        );
        assert_eq!(choice.load_seconds, None);
    }

    #[test]
    fn care_decides_how_much_waiting_a_better_answer_is_worth() {
        let mut slow_start = tested(card("ollama::big", 24.0), 0.95, 30.0);
        slow_start.pace.load_seconds = Some(15.0);
        let cards = [
            loaded(tested(card("ollama::small", 6.0), 0.5, 20.0)),
            slow_start,
        ];
        assert_eq!(choose(&cards, &ask(), None, Care::Quick).name, "small");
        let careful = choose(&cards, &ask(), None, Care::Careful);
        assert_eq!(
            (careful.name.as_str(), careful.reason),
            ("big", Reason::Better)
        );
        assert_eq!(careful.load_seconds, Some(15.0));
    }

    #[test]
    fn a_chat_keeps_its_loaded_model() {
        let cards = [
            loaded(tested(card("ollama::weak", 6.0), 0.1, 90.0)),
            loaded(big()),
        ];
        let choice = choose(&cards, &ask(), Some("weak"), Care::Careful);
        assert_eq!(
            (choice.name.as_str(), choice.reason),
            ("weak", Reason::Kept)
        );
        assert_eq!(choice.from_name, None);
    }

    #[test]
    fn a_picture_moves_a_chat_to_a_model_that_sees() {
        let mut seer = card("engine::seer", 5.0);
        seer.sees = Some(true);
        let need = Need {
            images: true,
            ..ask()
        };
        let cards = [loaded(big()), seer];
        let choice = choose(&cards, &need, Some("ollama::big"), Care::Balanced);
        assert_eq!(
            (choice.name.as_str(), choice.reason),
            ("seer", Reason::Sees)
        );
        assert_eq!(choice.from_name.as_deref(), Some("big"));
        let out = choice.considered.iter().find(|c| c.name == "big").unwrap();
        assert_eq!(out.out.as_deref(), Some("Can't see pictures"));
        assert!(decide(&[big()], &need, Underway::default(), Care::Quick, None).is_none());
    }

    #[test]
    fn a_long_message_needs_a_long_window() {
        let need = Need {
            message_tokens: 40_000,
            chat_tokens: 40_000,
            ..ask()
        };
        let mut long = card("ollama::long", 8.0);
        long.window = Some(128_000);
        let cards = [loaded(big()), long];
        let choice = choose(&cards, &need, Some("ollama::big"), Care::Balanced);
        assert_eq!(
            (choice.name.as_str(), choice.reason),
            ("long", Reason::Longer)
        );
    }

    #[test]
    fn another_servers_model_takes_up_room() {
        let cards = [loaded(small()), big()];
        let tight = |budget| {
            decide(
                &cards,
                &ask(),
                Underway::default(),
                Care::Balanced,
                Some(budget),
            )
            .unwrap()
        };
        let out = |c: &Choice| {
            c.considered
                .iter()
                .find(|c| c.name == "big")
                .unwrap()
                .out
                .clone()
        };
        assert_eq!(out(&tight(40 * GB)), None);
        assert_eq!(
            out(&tight(30 * GB)).as_deref(),
            Some("No room while small is loaded")
        );
    }

    #[test]
    fn an_idle_model_makes_room_for_a_better_one() {
        let mut weak = loaded(tested(card("engine::weak", 7.0), 0.2, 60.0));
        let pick = |weak: &Card| {
            decide(
                &[weak.clone(), big()],
                &ask(),
                Underway::default(),
                Care::Balanced,
                Some(30 * GB),
            )
            .unwrap()
        };
        assert_eq!(pick(&weak).name, "weak");
        weak.yields = true;
        let choice = pick(&weak);
        assert_eq!(
            (choice.name.as_str(), choice.reason),
            ("big", Reason::Better)
        );
        assert_eq!(choice.makes_room, ["engine::weak"]);
        assert!(choice.text.ends_with("weak leaves memory first."));
        // Nothing has to leave when both fit.
        let roomy = choose(
            &[weak, tested(card("ollama::big", 20.0), 0.85, 18.0)],
            &ask(),
            None,
            Care::Balanced,
        );
        assert_eq!((roomy.name.as_str(), roomy.makes_room.len()), ("big", 0));
    }

    #[test]
    fn only_an_idle_model_of_ours_or_ollamas_yields() {
        let conn = db::open_in_memory().unwrap();
        let server = |id: &str, kind: Kind, url: &str| BackendConfig {
            id: id.into(),
            kind,
            base_url: url.into(),
            ..crate::backend::load(&conn).unwrap().remove(0)
        };
        let servers = [
            server("engine", Kind::Engine, ""),
            server("ollama", Kind::Ollama, "http://localhost:11434"),
            server("box", Kind::Ollama, "http://192.168.1.9:11434"),
            server("omlx", Kind::OpenAi, "http://localhost:8000/v1"),
        ];
        let job = |model: &str| {
            let mut v = View::new("chat:a", crate::activity::Kind::Chat, "A");
            v.model = Some(model.into());
            v.chat_id = Some("a".into());
            v
        };
        let can =
            |key: &str, jobs: &[View], chat| yields(&loaded(card(key, 5.0)), &servers, jobs, chat);
        assert!(can("engine::m", &[], None) && can("ollama::m", &[], None));
        assert!(!can("box::m", &[], None) && !can("omlx::m", &[], None));
        assert!(!yields(&card("ollama::m", 5.0), &servers, &[], None));
        assert!(!can("ollama::m", &[job("m")], None));
        assert!(can("ollama::m", &[job("ollama::other")], None));
        // The engine stops as a whole.
        assert!(!can("engine::m", &[job("engine::other")], Some("b")));
        assert!(can("engine::m", &[job("engine::m")], Some("a")));
    }

    #[test]
    fn a_model_nobody_timed_does_not_win_on_a_long_job_by_looking_quick() {
        // As on a real Mac: the new one had taken 160 seconds a job, not 21.
        let mut proven = tested(card("ollama::proven", 35.9), 0.85, 32.0);
        proven.pace.load_seconds = Some(26.0);
        let mut fresh = card("engine::fresh-12b", 7.0);
        fresh.params = Some(12.0);
        let need = Need {
            kit: Some("engineering".into()),
            ..ask()
        };
        assert!(work(&fresh, &need) > 90.0);
        let cards = [proven, fresh];
        assert_eq!(choose(&cards, &need, None, Care::Balanced).name, "proven");
    }

    #[test]
    fn a_model_too_big_for_memory_is_the_last_resort() {
        let mut huge = card("ollama::huge", 60.0);
        huge.fit = Some(VramFit::Spill);
        let choice = choose(&[huge.clone(), small()], &ask(), None, Care::Careful);
        assert_eq!(
            (choice.name.as_str(), choice.reason),
            ("small", Reason::Only)
        );
        assert_eq!(choose(&[huge], &ask(), None, Care::Careful).name, "huge");
    }

    #[test]
    fn a_new_model_can_win_before_it_is_tested() {
        // Nobody has heard of either name. Size and speed are all there is.
        let mut fresh = card("engine::made-up-30b", 18.0);
        fresh.params = Some(30.0);
        fresh.pace.writes = Some(60.0);
        let weak = tested(card("engine::old-3b", 2.0), 0.1, 40.0);
        let choice = choose(&[weak, fresh.clone()], &ask(), None, Care::Balanced);
        assert_eq!(choice.name, "made-up-30b");
        assert!(choice.text.contains("hasn't been tested"));
        // The same size, tested and good, is the safer pick.
        let mut proven = tested(card("engine::proven", 18.0), 0.9, 10.0);
        proven.params = Some(30.0);
        assert_eq!(
            choose(&[fresh, proven], &ask(), None, Care::Balanced).name,
            "proven"
        );
    }

    #[test]
    fn bad_tool_calls_count_when_tools_are_on() {
        let mut clumsy = small();
        clumsy.tools = Some(0.4);
        let without = Need {
            tools: false,
            ..ask()
        };
        assert!(chance(&clumsy, &ask()) < chance(&small(), &ask()) / 2.0);
        assert_eq!(chance(&clumsy, &without), chance(&small(), &without));
    }

    #[test]
    fn a_deleted_model_is_replaced() {
        let choice = choose(&[small()], &ask(), Some("ollama::old"), Care::Balanced);
        assert_eq!(choice.reason, Reason::Gone);
        assert_eq!(choice.from_name.as_deref(), Some("old"));
        assert!(decide(&[], &ask(), Underway::default(), Care::Quick, None).is_none());
    }

    #[test]
    fn the_kind_of_work_is_read_from_plain_signs() {
        let file = |name: &str| vec![crate::attach::read(name, b"1").unwrap()];
        let kit = |text: &str, files: &[Attachment]| kit_for(None, text, files);
        let is = |k: &str| Some(k.to_string());
        assert_eq!(kit("why does src/main.rs fail", &[]), is("engineering"));
        assert_eq!(kit("tidy this", &file("talk.srt")), is("video"));
        assert_eq!(kit("Shorten this email for me", &[]), is("writing"));
        assert_eq!(
            kit("Compare these two contracts: which policy?", &[]),
            is("knowledge")
        );
        assert_eq!(
            kit("What is the p-value for this experiment?", &[]),
            is("science")
        );
        assert_eq!(kit("hello there", &[]), None);
        assert_eq!(kit("Write an email about the video", &[]), None);
        assert_eq!(kit_for(Some("video"), "fix main.rs", &[]), is("video"));
        for (kit, _) in SIGNS {
            assert!(crate::kits::find(kit).unwrap().is_some(), "{kit}");
        }
    }

    #[test]
    fn choices_are_kept_with_the_chat_and_notes_apart() {
        let conn = db::open_in_memory().unwrap();
        let chat = db::create_conversation(&conn, None, None).unwrap().id;
        let choice = choose(&[loaded(small()), big()], &ask(), None, Care::Balanced);
        save(&conn, &chat, Some("m1"), &choice, &choice.model, true).unwrap();
        save(&conn, &chat, None, &choice, "ollama::big", false).unwrap();
        save(&conn, &chat, None, &choice, "engine::small", false).unwrap();
        let kept = for_chat(&conn, &chat).unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(
            (kept[0].message_id.as_str(), &kept[0].choice),
            ("m1", &choice)
        );
        let notes = notes(&conn).unwrap();
        assert_eq!((notes.messages, notes.agreed, notes.switches), (2, 1, 0));
        assert_eq!(notes.differed[0].used, "ollama::big");
        assert_eq!(care(&conn).unwrap(), Care::Balanced);
        set_care(&conn, Care::Careful).unwrap();
        assert_eq!(care(&conn).unwrap(), Care::Careful);
    }
}
