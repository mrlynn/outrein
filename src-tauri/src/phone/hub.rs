//! What every run is saying right now, whoever started it. A run reports to
//! the window or terminal it was started from; this keeps enough of the same
//! events for a phone to follow along and to join late.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use tokio::sync::watch;

use crate::agent::ChatEvent;
use crate::db::StoredToolCall;

/// What an ask is about, as far as the event says. The label and kind are in
/// `AppState::pending`.
#[derive(Clone, Default)]
pub struct More {
    /// Tells this ask from an earlier one about the same call.
    pub turn: u64,
    /// Why it has to ask, in Outrein's words.
    pub reason: Option<String>,
    /// All of what a yes allows, when it isn't the call itself.
    pub detail: Option<String>,
    /// A subagent's call, which isn't in the chat.
    pub call: Option<StoredToolCall>,
}

#[derive(Default)]
struct Chat {
    /// Runs going on in it. A goal's turns follow each other.
    runs: usize,
    /// The reply being written, as far as it isn't saved yet.
    text: String,
    asks: HashMap<String, More>,
    /// Plans waiting for an answer, by id.
    plans: HashMap<String, String>,
    /// Why the last run stopped, when it went wrong.
    trouble: Option<String>,
    /// Counts what changed besides the text being written.
    saved: u64,
}

static CHATS: LazyLock<Mutex<HashMap<String, Chat>>> = LazyLock::new(Default::default);
static NEWS: LazyLock<watch::Sender<u64>> = LazyLock::new(|| watch::Sender::new(0));

/// Counts everything but the text being written.
static FACTS: AtomicU64 = AtomicU64::new(0);

/// Wakes whoever follows along.
pub fn changed() {
    FACTS.fetch_add(1, Ordering::Relaxed);
    wrote();
}

fn wrote() {
    NEWS.send_modify(|n| *n += 1);
}

pub fn facts() -> u64 {
    FACTS.load(Ordering::Relaxed)
}

pub fn news() -> watch::Receiver<u64> {
    NEWS.subscribe()
}

/// One chat as it is now.
#[derive(Clone, Default)]
pub struct Live {
    pub running: bool,
    pub text: String,
    pub trouble: Option<String>,
    pub saved: u64,
}

pub fn live(chat: &str) -> Live {
    let chats = CHATS.lock().unwrap();
    chats.get(chat).map_or_else(Live::default, |c| Live {
        running: c.runs > 0,
        text: c.text.clone(),
        trouble: c.trouble.clone(),
        saved: c.saved,
    })
}

pub fn running() -> Vec<String> {
    let chats = CHATS.lock().unwrap();
    let on = chats.iter().filter(|(_, c)| c.runs > 0);
    on.map(|(id, _)| id.clone()).collect()
}

pub fn ask(chat: &str, call: &str) -> Option<More> {
    CHATS.lock().unwrap().get(chat)?.asks.get(call).cloned()
}

pub fn plan(chat: &str, id: &str) -> Option<String> {
    CHATS.lock().unwrap().get(chat)?.plans.get(id).cloned()
}

/// Says in the chat on the phone why nothing came of a message.
pub fn trouble(chat: &str, why: &str) {
    CHATS
        .lock()
        .unwrap()
        .entry(chat.into())
        .or_default()
        .trouble = Some(why.into());
    changed();
}

/// Listens to one run until it is dropped.
pub struct Ear(String);

pub fn listen(chat: &str) -> Ear {
    let mut chats = CHATS.lock().unwrap();
    let c = chats.entry(chat.into()).or_default();
    c.runs += 1;
    c.text.clear();
    c.trouble = None;
    c.saved += 1;
    drop(chats);
    changed();
    Ear(chat.into())
}

impl Drop for Ear {
    fn drop(&mut self) {
        let mut chats = CHATS.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(c) = chats.get_mut(&self.0) {
            c.runs = c.runs.saturating_sub(1);
            c.text.clear();
            c.asks.clear();
            c.plans.clear();
            c.saved += 1;
        }
        drop(chats);
        changed();
    }
}

impl Ear {
    pub fn hear(&self, event: &ChatEvent) {
        let mut chats = CHATS.lock().unwrap();
        let Some(c) = chats.get_mut(&self.0) else {
            return;
        };
        match event {
            ChatEvent::Delta { text } => {
                c.text.push_str(text);
                drop(chats);
                return wrote();
            }
            ChatEvent::Step { .. } | ChatEvent::Assistant { .. } => c.text.clear(),
            ChatEvent::ApprovalNeeded { call_id, .. } => {
                let turn = c.saved;
                c.asks.insert(call_id.clone(), more(event, turn));
            }
            ChatEvent::PlanReady { plan } => {
                c.plans.insert(plan.id.clone(), plan.plan.clone());
            }
            // Nothing a phone shows.
            ChatEvent::ThinkDelta { .. }
            | ChatEvent::Context { .. }
            | ChatEvent::Cost { .. }
            | ChatEvent::Suggesting
            | ChatEvent::Suggestion { .. } => return,
            _ => {}
        }
        c.saved += 1;
        drop(chats);
        changed();
    }
}

fn more(event: &ChatEvent, turn: u64) -> More {
    let ChatEvent::ApprovalNeeded {
        rule,
        hook,
        subagent,
        folder,
        git_safety,
        branch,
        app,
        connect,
        ..
    } = event
    else {
        return More::default();
    };
    let mut lines: Vec<String> = Vec::new();
    if let Some(f) = folder {
        lines.extend(f.paths.iter().cloned());
    }
    if let Some(b) = branch {
        lines.push(format!("New branch: {}", b.proposed));
        lines.push(format!("Instead of: {}", b.current));
        if b.changed > 0 {
            lines.push(format!("Uncommitted files that come along: {}", b.changed));
        }
    }
    if let Some(a) = app {
        lines.push(a.name.clone());
    }
    if let Some(c) = connect {
        lines.push(format!("{}: {}", c.app, c.action));
        for d in &c.details {
            lines.push(match &d.was {
                Some(was) => format!("{}: {} (was {was})", d.label, d.value),
                None => format!("{}: {}", d.label, d.value),
            });
        }
        if let Some(e) = &c.emails {
            let list = e.list.iter();
            lines.extend(list.map(|m| format!("{}: {}", m.from, m.subject)));
            if e.more > 0 {
                lines.push(format!("and {} more", e.more));
            }
        }
    }
    let reason = [
        connect.as_ref().and_then(|c| c.caution.clone()),
        git_safety.clone(),
        hook.clone(),
        rule.as_ref()
            .map(|r| format!("Your rule for {r} says to ask.")),
    ];
    More {
        turn,
        reason: reason.into_iter().flatten().next(),
        detail: (!lines.is_empty()).then(|| lines.join("\n")),
        call: subagent.as_ref().map(|s| s.call.clone()),
    }
}
