//! What a phone is shown, made from what the Mac keeps.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use outrein_phone_link::{
    Ask, Assistant, BREATH, Change, ChatLine, ChatUpdate, Choices, ENTRIES, Entry, File,
    FileChange, Home, Job, KEPT, Model, Request, Step, StepState, Voice,
};
use serde_json::Value;

use super::hub;
use crate::agent::{AskKind, Decision};
use crate::changeset::{self, ChangesetDecision, ChangesetView};
use crate::db::{self, Message, StoredToolCall};
use crate::error::AppResult;
use crate::plan::PlanDecision;
use crate::speak::natural;
use crate::{AppState, activity, attach, backend, menubar, place, profiles, runtime, vision};

const CHATS: usize = 30;
/// An ask whose text is longer than this is answered on the Mac. Cutting it
/// would hide part of what a yes allows.
const LONGEST_ASK: usize = 40_000;
/// Longer replies are cut on the phone, which says so.
const LONGEST_TEXT: usize = 60_000;

fn cut(text: &str) -> String {
    if text.chars().count() <= LONGEST_TEXT {
        return text.into();
    }
    let start: String = text.chars().take(LONGEST_TEXT).collect();
    format!("{start}…\n\nThe rest is on your Mac.")
}

fn millis(iso: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(iso).map_or(0, |t| t.timestamp_millis())
}

/// A folder as a person writes it: `~/code/outrein`.
pub(super) fn folder(path: &str) -> String {
    match dirs::home_dir().and_then(|h| h.to_str().map(str::to_string)) {
        Some(home) if path == home => "~".into(),
        Some(home) => path
            .strip_prefix(&format!("{home}/"))
            .map_or_else(|| path.into(), |rest| format!("~/{rest}")),
        None => path.into(),
    }
}

pub fn home(state: &AppState) -> AppResult<Home> {
    let running: HashSet<String> = hub::running().into_iter().collect();
    let asks = asks(state)?;
    let mut jobs: Vec<Job> = Vec::new();
    for j in activity::now(state).jobs {
        // What waits for an answer is at the top already.
        if j.state == activity::State::Waiting {
            continue;
        }
        jobs.push(job(j));
    }
    let conn = state.db.lock().unwrap();
    let mut find = conn.prepare(
        "SELECT id, title, updated_at FROM conversations
         WHERE archived_at IS NULL AND id NOT LIKE 'kit-%'
         ORDER BY updated_at DESC LIMIT ?1",
    )?;
    let chats = find
        .query_map([CHATS as i64], |r| {
            let (id, at): (String, String) = (r.get(0)?, r.get(2)?);
            Ok(ChatLine {
                busy: running.contains(&id),
                at: millis(&at),
                title: r.get(1)?,
                id,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    // The window reports the chats it runs. One a phone or a goal started may
    // not be listed yet.
    for c in chats.iter().filter(|c| c.busy) {
        let known = jobs
            .iter()
            .any(|j| j.chat_id.as_deref() == Some(c.id.as_str()));
        if !known && !asks.iter().any(|a| a.chat_id == c.id) {
            jobs.push(Job {
                id: format!("chat:{}", c.id),
                title: c.title.clone(),
                status: "Thinking".into(),
                done: None,
                chat_id: Some(c.id.clone()),
                can_stop: true,
            });
        }
    }
    drop(find);
    drop(conn);
    // The chats matter more than this line.
    let roost = super::roost::glance(state).ok();
    Ok(Home {
        asks,
        jobs,
        chats,
        roost,
    })
}

fn job(j: activity::View) -> Job {
    let done = match (j.done, j.total) {
        (Some(done), Some(total)) if total > 0 => Some((done as f64 / total as f64).min(1.0)),
        _ => None,
    };
    let counted = match (j.done, j.total, j.unit) {
        (Some(d), Some(t), activity::Unit::Steps) if t > 0 => format!("{d} of {t}"),
        _ => done.map_or_else(String::new, |d| format!("{:.0}%", d * 100.0)),
    };
    let status = if j.state == activity::State::Stopping {
        "Stopping".into()
    } else if !counted.is_empty() {
        counted
    } else {
        j.detail
    };
    Job {
        id: j.id,
        title: j.title,
        status,
        done,
        chat_id: j.chat_id,
        can_stop: j.can_stop,
    }
}

/// An ask's id on the phone. It changes when the Mac asks something new about
/// the same call, so a late yes can't answer a question nobody saw.
fn tool_id(call: &str, turn: u64) -> String {
    format!("tool:{turn}:{call}")
}

pub fn asks(state: &AppState) -> AppResult<Vec<Ask>> {
    let mut waiting: Vec<(String, String, String, AskKind)> = {
        let pending = state.pending.lock().unwrap();
        pending
            .iter()
            .map(|(id, p)| {
                (
                    id.clone(),
                    p.conversation_id.clone(),
                    p.label.clone(),
                    p.kind,
                )
            })
            .collect()
    };
    waiting.sort_by(|a, b| a.0.cmp(&b.0));
    let plans: Vec<(String, String)> = {
        let plans = state.plans.lock().unwrap();
        let all = plans.iter();
        all.map(|(id, p)| (id.clone(), p.conversation_id.clone()))
            .collect()
    };
    let reviews: Vec<(String, String)> = {
        let reviews = state.reviews.lock().unwrap();
        let all = reviews.iter();
        all.map(|(id, r)| (id.clone(), r.conversation_id.clone()))
            .collect()
    };
    let conn = state.db.lock().unwrap();
    let place = |chat: &str| -> AppResult<String> {
        Ok(db::get_workspace(&conn, chat)?.map_or_else(String::new, |p| folder(&p)))
    };
    let mut out = Vec::new();
    for (call_id, chat, label, kind) in waiting {
        let more = hub::ask(&chat, &call_id);
        let (said, call) = match &more {
            Some(hub::More { call: Some(c), .. }) => (String::new(), Some(c.clone())),
            _ => find_call(&db::list_messages(&conn, &chat)?, &call_id),
        };
        let command = call
            .as_ref()
            .filter(|c| c.name == "run_shell")
            .and_then(|c| c.arguments["command"].as_str());
        let detail = more
            .as_ref()
            .and_then(|m| m.detail.clone())
            .or_else(|| call.as_ref().map(all_of));
        let more = more.unwrap_or_default();
        let (yes, no) = match kind {
            AskKind::Branch => ("make the branch", "Stay on this branch"),
            _ => ("allow once", "Deny"),
        };
        let diff = call.as_ref().and_then(|c| c.diff.as_deref());
        let too_much = detail
            .as_ref()
            .is_none_or(|d| d.chars().count() > LONGEST_ASK)
            || diff.is_some_and(|d| !crate::diff::is_whole(d));
        let files = match (&call, diff) {
            (Some(c), Some(d)) if !too_much && more.detail.is_none() => {
                path_of(&c.arguments).and_then(|p| one_file(p, d))
            }
            _ => None,
        };
        out.push(Ask {
            id: tool_id(&call_id, more.turn),
            title: match (kind, command) {
                (AskKind::Tool, Some(_)) => "Run this command?".into(),
                _ => label,
            },
            why: match (more.reason, said) {
                (Some(reason), said) if said.is_empty() => sentence(&reason),
                (Some(reason), said) => format!("{said}\n{}", sentence(&reason)),
                (None, said) => said,
            },
            detail: if too_much {
                "This one is too long to read on a phone. Have a look at it on your Mac.".into()
            } else {
                detail.unwrap_or_default()
            },
            place: place(&chat)?,
            yes: yes.into(),
            no: no.into(),
            mac_only: too_much,
            files: files.into_iter().collect(),
            pick: false,
            chat_id: chat,
        });
    }
    for (id, chat) in plans {
        let plan = hub::plan(&chat, &id);
        out.push(Ask {
            id: format!("plan:{id}"),
            title: "Go ahead with this plan?".into(),
            why: "Nothing changes until you say yes.".into(),
            mac_only: plan.is_none(),
            detail: plan.unwrap_or_else(|| "The plan is on your Mac.".into()),
            place: place(&chat)?,
            yes: "approve the plan".into(),
            no: "Reject the plan".into(),
            files: Vec::new(),
            pick: false,
            chat_id: chat,
        });
    }
    for (id, chat) in reviews {
        let files = match changeset::load(&conn, &id) {
            Ok(review) => changes(&review),
            Err(_) => None,
        };
        let mac_only = files.is_none();
        let files = files.unwrap_or_default();
        out.push(Ask {
            id: format!("review:{id}"),
            title: match files.as_slice() {
                [] => "Changes to look at".into(),
                [one] => format!("Change {}?", name_of(&one.path)),
                all => format!("Change {} files?", all.len()),
            },
            why: "Nothing is written until you say yes.".into(),
            detail: if mac_only {
                "These are easier to compare on a big screen, so they wait on your Mac.".into()
            } else {
                let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
                paths.join("\n")
            },
            place: place(&chat)?,
            yes: "apply".into(),
            no: "Turn down".into(),
            mac_only,
            pick: !mac_only,
            files,
            chat_id: chat,
        });
    }
    Ok(out)
}

fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    let text = format!("{}{}", first.unwrap_or_default(), letters.as_str());
    if text.ends_with(['.', '!', '?']) {
        text
    } else {
        format!("{text}.")
    }
}

/// The call, and what Pip said before making it.
fn find_call(messages: &[Message], id: &str) -> (String, Option<StoredToolCall>) {
    for m in messages.iter().rev() {
        let calls = m.tool_calls.iter().flatten();
        if let Some(c) = calls.into_iter().find(|c| c.id == id) {
            return (
                crate::think::strip(&m.content).trim().into(),
                Some(c.clone()),
            );
        }
    }
    (String::new(), None)
}

/// Everything a call would do.
fn all_of(call: &StoredToolCall) -> String {
    if let Some(command) = call.arguments["command"].as_str() {
        let others = call.arguments.as_object().map_or(0, |o| o.len()) > 1;
        if !others {
            return command.into();
        }
    }
    if let Some(diff) = call.diff.as_ref().filter(|d| !d.trim().is_empty()) {
        return match path_of(&call.arguments) {
            Some(path) if !diff.contains(path) => format!("{path}\n{diff}"),
            _ => diff.clone(),
        };
    }
    let Some(args) = call.arguments.as_object() else {
        return format!("{} {}", call.name, call.arguments);
    };
    let mut lines = vec![call.name.replace('_', " ")];
    lines.extend(args.iter().map(|(k, v)| match v {
        Value::String(s) => format!("{k}: {s}"),
        v => format!("{k}: {v}"),
    }));
    lines.join("\n")
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// All of a review, or none when a phone can't show all of it.
fn changes(review: &ChangesetView) -> Option<Vec<FileChange>> {
    let mut size = 0;
    let mut files = Vec::new();
    for f in &review.files {
        if f.binary {
            return None;
        }
        let diff = if f.hunks.is_empty() {
            f.unified.clone()
        } else {
            let hunks = f.hunks.iter().map(|h| format!("{}\n{}", h.header, h.body));
            hunks.collect()
        };
        size += diff.chars().count();
        files.push(FileChange {
            path: f.path.clone(),
            what: match (f.deleted, f.existed) {
                (true, _) => Change::Deleted,
                (_, false) => Change::New,
                _ => Change::Changed,
            },
            added: f.additions,
            removed: f.deletions,
            diff,
        });
    }
    (size <= LONGEST_ASK && !files.is_empty()).then_some(files)
}

/// The one file a call would write, from the diff kept with it.
fn one_file(path: &str, diff: &str) -> Option<FileChange> {
    let hunks = &diff[diff.find("@@ ")?..];
    let count = |c: char| hunks.lines().filter(|l| l.starts_with(c)).count() as u32;
    Some(FileChange {
        path: path.into(),
        what: if diff.starts_with("--- /dev/null") {
            Change::New
        } else {
            Change::Changed
        },
        added: count('+'),
        removed: count('-'),
        diff: hunks.into(),
    })
}

/// Yes to these files of a waiting review, and no to its others. None of them
/// is a no to all. False when it isn't waiting, or has no such file.
pub fn apply(state: &AppState, id: &str, files: &[String], phone: &str) -> bool {
    let Some(id) = id.strip_prefix("review:") else {
        return false;
    };
    let waiting = state.reviews.lock().unwrap();
    let Some(chat) = waiting.get(id).map(|r| r.conversation_id.clone()) else {
        return false;
    };
    drop(waiting);
    let Ok(review) = changeset::load(&state.db.lock().unwrap(), id) else {
        return false;
    };
    let known = |path: &String| review.files.iter().any(|f| f.path == *path);
    if !files.is_empty() && (changes(&review).is_none() || !files.iter().all(known)) {
        return false;
    }
    let mut decision = ChangesetDecision::apply_all(&review);
    decision.files.retain(|f| files.contains(&f.path));
    note(state, &chat, !files.is_empty(), phone);
    runtime::respond_waiting_changeset(state, id, decision)
}

/// A phone's answer. Only a yes to this one ask, or a no: "always" can't be
/// said here. False when it isn't waiting any more. Gives back the call it
/// answered, so the window can drop its buttons.
pub fn answer(state: &AppState, id: &str, yes: bool, phone: &str) -> Option<String> {
    if let Some(id) = id.strip_prefix("plan:") {
        let chat = state.plans.lock().unwrap().get(id)?.conversation_id.clone();
        let decision = match yes {
            true => PlanDecision::Approve {
                plan: hub::plan(&chat, id)?,
            },
            false => PlanDecision::Reject,
        };
        note(state, &chat, yes, phone);
        return runtime::respond_plan(state, id.into(), decision).then(String::new);
    }
    if id.starts_with("review:") {
        // A yes names its files, so it comes as `apply`.
        return (!yes && apply(state, id, &[], phone)).then(String::new);
    }
    let (turn, call) = id.strip_prefix("tool:")?.split_once(':')?;
    if yes && asks(state).ok()?.iter().any(|a| a.id == id && a.mac_only) {
        return None;
    }
    let mut pending = state.pending.lock().unwrap();
    let p = pending.get(call)?;
    let (chat, kind) = (p.conversation_id.clone(), p.kind);
    // The question it answers must be the one that is waiting now.
    if hub::ask(&chat, call)?.turn.to_string() != turn {
        return None;
    }
    let decision = match (kind, yes) {
        (AskKind::Branch, true) => Decision::Branch,
        (AskKind::Branch, false) => Decision::Stay,
        (_, true) => Decision::Approve,
        (_, false) => Decision::Deny,
    };
    let p = pending.remove(call)?;
    drop(pending);
    note(state, &chat, yes, phone);
    p.tx.send(decision).ok().map(|()| call.into())
}

/// Keeps in the run's record that the answer came from a phone, and which.
fn note(state: &AppState, chat: &str, yes: bool, phone: &str) {
    let said = if yes { "Yes" } else { "No" };
    crate::trace::record_note(
        state,
        chat,
        "permission",
        &format!("{said}, from a phone"),
        phone,
    );
}

/// A chat's saved part, so a reply being written doesn't read it all again.
#[derive(Clone, Default)]
pub struct Saved {
    pub title: String,
    model: Option<String>,
    cloud: Option<String>,
    assistant: Option<Assistant>,
    entries: Vec<Entry>,
    /// Entries before the first one that is sent.
    before: usize,
    waits: bool,
    doing: String,
}

pub fn saved(state: &AppState, chat: &str) -> AppResult<Option<Saved>> {
    let conn = state.db.lock().unwrap();
    let Some((title, model)) = db::conversation_title_model(&conn, chat)? else {
        return Ok(None);
    };
    let messages = db::messages_with_tool_results_in_order(&db::list_messages(&conn, chat)?);
    let cloud = away(&conn, &model)?;
    let assistant = profiles::for_conversation(&conn, chat)?.map(|p| assistant(&p));
    drop(conn);
    let live = hub::live(chat);
    let waiting: HashSet<String> = {
        let pending = state.pending.lock().unwrap();
        let here = pending.iter().filter(|(_, p)| p.conversation_id == chat);
        here.map(|(id, _)| id.clone()).collect()
    };
    let waits = !waiting.is_empty()
        || menubar::asks_in(state)
            .iter()
            .any(|a| a.conversation_id == chat);
    let (mut entries, doing) = entries(&messages, live.running, &waiting, &small(&messages));
    let before = entries.len().saturating_sub(ENTRIES);
    entries.drain(..before);
    Ok(Some(Saved {
        title,
        model: (!model.is_empty()).then_some(model),
        cloud,
        assistant,
        entries,
        before,
        waits,
        doing,
    }))
}

/// The name of the cloud server a model is on, or nothing.
fn away(conn: &rusqlite::Connection, model: &str) -> AppResult<Option<String>> {
    let (server, name) = backend::split_key(model);
    let all = backend::load(conn)?;
    let on = all.iter().find(|b| b.id == server);
    Ok(on
        .filter(|b| place::of_model(b, name) == place::Place::Cloud)
        .map(|b| b.name.clone()))
}

fn assistant(p: &profiles::Profile) -> Assistant {
    let said = |s: &Option<String>| s.clone().filter(|s| !s.trim().is_empty());
    let job = p.system_prompt.trim().lines().next().unwrap_or_default();
    Assistant {
        id: p.id.clone(),
        name: p.name.clone(),
        about: said(&p.tagline).unwrap_or_else(|| job.chars().take(90).collect()),
        look: said(&p.look),
        icon: said(&p.icon),
        model: said(&p.model).map(|m| short_model(&m)),
    }
}

/// Whether an assistant brings a cloud model, which a phone never starts.
pub fn costs(conn: &rusqlite::Connection, p: &profiles::Profile) -> AppResult<bool> {
    for m in [&p.model, &p.fast_model, &p.heavy_model]
        .into_iter()
        .flatten()
    {
        if away(conn, m)?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether a phone may pick this model: its server is on, and isn't in the cloud.
pub fn may_pick(conn: &rusqlite::Connection, model: &str) -> AppResult<bool> {
    let (server, _) = backend::split_key(model);
    let on = backend::load(conn)?
        .iter()
        .any(|b| b.id == server && b.enabled);
    Ok(on && away(conn, model)?.is_none())
}

/// Who can answer, as far as the phone may choose.
pub fn choices(state: &AppState, list: &backend::ModelList) -> AppResult<Choices> {
    let usual = model_for_new_chat(state).map_or_else(
        |_| String::new(),
        |(model, auto)| match auto {
            true => "Auto".into(),
            false => short_model(&model),
        },
    );
    let conn = state.db.lock().unwrap();
    let mut assistants = Vec::new();
    for p in profiles::list(&conn)? {
        if !costs(&conn, &p)? {
            assistants.push(assistant(&p));
        }
    }
    let talks = |m: &&backend::ModelEntry| {
        m.capabilities.chat != Some(false)
            && m.capabilities.embeddings != Some(true)
            && m.place != place::Place::Cloud
            && m.price.is_none()
    };
    let models = list.models.iter().filter(talks).map(|m| Model {
        key: m.key.clone(),
        name: short_model(&m.key),
        on: m.backend_name.clone(),
    });
    Ok(Choices {
        assistants,
        models: models.collect(),
        usual,
        voices: voices(state),
    })
}

/// The natural voices. The Mac's own stay out: a phone has the same ones.
fn voices(state: &AppState) -> Vec<Voice> {
    natural::voices(&state.data_dir)
        .into_iter()
        .map(|v| Voice {
            id: v.id,
            name: v.name,
            language: v.language,
        })
        .collect()
}

/// The model a chat started on a phone uses: the one the window has picked,
/// or else the last one used. Never a cloud model, which would cost money
/// nobody agreed to on this screen.
pub fn model_for_new_chat(state: &AppState) -> AppResult<(String, bool)> {
    let picked = menubar::context().lock().unwrap().clone();
    let conn = state.db.lock().unwrap();
    if !picked.model.is_empty() && away(&conn, &picked.model)?.is_none() {
        return Ok((picked.model, picked.auto));
    }
    let last = db::list_conversations(&conn)?;
    for c in last.into_iter().take(100) {
        if let Some(m) = c.model.filter(|m| !m.is_empty())
            && away(&conn, &m)?.is_none()
        {
            return Ok((m, c.auto_model));
        }
    }
    Err(crate::error::AppError::Other(
        "Pick a model for chats on your Mac first.".into(),
    ))
}

impl Saved {
    /// The whole chat, with what is being written right now.
    pub fn with(&self, id: &str, live: &hub::Live, mac: &str) -> ChatUpdate {
        let mut entries = self.entries.clone();
        let text = crate::think::strip(&live.text);
        let writing = live.running && !text.trim().is_empty();
        if writing {
            entries.push(Entry::Pip {
                id: entry_id(self.before + entries.len()),
                text: cut(text.trim_start()),
                writing: true,
            });
        }
        if let Some(why) = live.trouble.as_ref().filter(|_| !live.running) {
            entries.push(Entry::Note {
                id: entry_id(self.before + entries.len()),
                text: why.clone(),
            });
        }
        let made_by = match (&self.model, &self.cloud) {
            (None, _) => String::new(),
            (Some(m), Some(cloud)) => format!("{} on {cloud}, in the cloud", short_model(m)),
            (Some(m), None) => format!("{} on {mac}", short_model(m)),
        };
        ChatUpdate {
            id: id.into(),
            title: self.title.clone(),
            made_by,
            assistant: self.assistant.clone(),
            busy: live.running,
            status: match (live.running, self.waits, writing) {
                (true, true, _) => "Waiting for you".into(),
                (true, false, false) => self.doing.clone(),
                _ => String::new(),
            },
            order: Some(entries.iter().map(|e| e.id().to_string()).collect()),
            entries,
        }
    }
}

/// Only what the phone doesn't have yet. `None` when it has everything.
pub fn since(before: Option<&ChatUpdate>, now: &ChatUpdate) -> Option<ChatUpdate> {
    let Some(before) = before.filter(|b| b.id == now.id) else {
        return Some(now.clone());
    };
    if before == now {
        return None;
    }
    let had: HashMap<&str, &Entry> = before.entries.iter().map(|e| (e.id(), e)).collect();
    Some(ChatUpdate {
        order: now
            .order
            .clone()
            .filter(|o| Some(o) != before.order.as_ref()),
        entries: now
            .entries
            .iter()
            .filter(|e| had.get(e.id()) != Some(e))
            .cloned()
            .collect(),
        ..now.clone()
    })
}

/// Entries are numbered, so a reply keeps its place when it is saved.
fn entry_id(n: usize) -> String {
    format!("e{n}")
}

/// `ollama::qwen3.5:9b` as `qwen3.5:9b`, and a file or repository by its name.
fn short_model(key: &str) -> String {
    let (_, name) = backend::split_key(key);
    let name = name.rsplit('/').next().unwrap_or(name);
    name.trim_end_matches(".gguf").into()
}

/// Pictures of a chat that a phone is shown. Older ones are only named.
const SHOWN: usize = 8;

/// The latest pictures the person sent, made small, by message and place.
/// A message never changes, so each is made once.
fn small(messages: &[Message]) -> HashMap<(String, usize), String> {
    type Made = HashMap<(String, usize), Option<String>>;
    static MADE: LazyLock<Mutex<Made>> = LazyLock::new(Default::default);
    let sent = messages.iter().rev().filter(|m| m.role == "user");
    let pictures = sent.flat_map(|m| {
        let all = m.images.as_deref().unwrap_or_default().iter().enumerate();
        all.rev().map(|(n, b64)| ((m.id.clone(), n), b64))
    });
    let mut out = HashMap::new();
    for (key, b64) in pictures.take(SHOWN) {
        let known = MADE.lock().unwrap().get(&key).cloned();
        let made = known.unwrap_or_else(|| {
            let made = crate::imagegen::thumbnail(b64);
            let mut all = MADE.lock().unwrap();
            if all.len() > 200 {
                all.clear();
            }
            all.insert(key.clone(), made.clone());
            made
        });
        if let Some(made) = made {
            out.insert(key, made);
        }
    }
    out
}

fn entries(
    messages: &[Message],
    running: bool,
    waiting: &HashSet<String>,
    small: &HashMap<(String, usize), String>,
) -> (Vec<Entry>, String) {
    let results: HashMap<&str, bool> = messages
        .iter()
        .filter_map(|m| Some((m.tool_call_id.as_deref()?, m.tool_ok.unwrap_or(true))))
        .collect();
    let mut out: Vec<Entry> = Vec::new();
    let mut doing = String::from("Thinking");
    let mut open = false;
    let last_turn = messages.iter().rposition(|m| m.role == "user");
    for (n, m) in messages.iter().enumerate() {
        let id = entry_id(out.len());
        let text = crate::think::strip(&m.content).trim().to_string();
        let calls = m.tool_calls.as_deref().unwrap_or_default();
        match m.role.as_str() {
            "user" => {
                let pictures = m.images.as_ref().map_or(0, Vec::len);
                let pictures = (0..pictures).map(|n| File {
                    name: String::new(),
                    picture: true,
                    small: small.get(&(m.id.clone(), n)).cloned(),
                });
                let others = m.attachments.iter().flatten().map(|a| File {
                    name: a.name.clone(),
                    picture: false,
                    small: None,
                });
                let files: Vec<File> = pictures.chain(others).collect();
                if text.is_empty() && files.is_empty() {
                    continue;
                }
                let text = cut(&text);
                out.push(Entry::Person { id, text, files });
            }
            "assistant" if calls.is_empty() => {
                if !text.is_empty() {
                    out.push(Entry::Pip {
                        id,
                        text: cut(&text),
                        writing: false,
                    });
                }
            }
            "assistant" => {
                // The line before a call says what it is for, and the step does
                // too. Anything longer is an answer in itself.
                if text.chars().count() > 280 || text.contains("\n\n") {
                    out.push(Entry::Pip {
                        id,
                        text: cut(&text),
                        writing: false,
                    });
                }
                if !matches!(out.last(), Some(Entry::Work { .. })) {
                    let id = entry_id(out.len());
                    out.push(Entry::Work {
                        id,
                        steps: Vec::new(),
                    });
                }
                let Some(Entry::Work { steps, .. }) = out.last_mut() else {
                    continue;
                };
                let now = running && last_turn.is_none_or(|t| n > t);
                for c in calls {
                    let state = match results.get(c.id.as_str()) {
                        Some(true) => StepState::Done,
                        Some(false) => StepState::Failed,
                        None if waiting.contains(&c.id) => StepState::Waiting,
                        // Calls run in turn, so only the first is under way.
                        None if now && !open => {
                            open = true;
                            doing = describe(c);
                            StepState::Running
                        }
                        None if now => continue,
                        None => StepState::Failed,
                    };
                    steps.push(Step {
                        id: c.id.clone(),
                        text: describe(c),
                        state,
                    });
                }
            }
            _ => {}
        }
    }
    (out, doing)
}

fn path_of(args: &Value) -> Option<&str> {
    ["path", "file_path", "file"]
        .iter()
        .find_map(|k| args[*k].as_str())
}

fn short(text: &str, most: usize) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    if line.chars().count() > most {
        format!("{}…", line.chars().take(most).collect::<String>())
    } else {
        line.into()
    }
}

/// A call in plain words, as the window says it (`describeCall` in work.ts).
fn describe(call: &StoredToolCall) -> String {
    let args = &call.arguments;
    let path = path_of(args).map(|p| {
        let parts: Vec<&str> = p.split('/').filter(|s| !s.is_empty()).collect();
        match p.starts_with('/') && parts.len() > 3 {
            true => format!("…/{}", parts[parts.len() - 3..].join("/")),
            false => p.to_string(),
        }
    });
    let get = |k: &str| {
        args[k]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(|s| short(s, 48))
    };
    let with = |some: Option<String>, say: &str, none: &str| {
        some.map_or_else(|| none.to_string(), |s| format!("{say} {s}"))
    };
    let quoted = |s: String| format!("“{s}”");
    match call.name.as_str() {
        "read_file" => with(path, "Reading", "Reading a file"),
        "list_dir" => with(
            path.filter(|p| p != "."),
            "Looking in",
            "Looking at the files",
        ),
        "glob" => with(get("pattern"), "Finding files like", "Finding files"),
        "grep" | "search_code" => with(
            get("pattern").or_else(|| get("query")).map(quoted),
            "Searching for",
            "Searching the code",
        ),
        "write_file" => with(path, "Writing", "Writing a file"),
        "search_replace" => with(path, "Editing", "Editing a file"),
        "run_shell" => with(get("command"), "Running", "Running a command"),
        "web_search" => with(
            get("query").map(quoted),
            "Searching the web for",
            "Searching the web",
        ),
        "fetch_url" => with(get("url"), "Reading", "Reading a web page"),
        "image_generate" => "Making an image".into(),
        "image_edit" | "transform_image" => "Changing an image".into(),
        "delegate" => "Handing a task to a helper".into(),
        "load_skill" => "Loading a skill".into(),
        "verify" => "Checking the work".into(),
        "plan" => "Making a plan".into(),
        "changeset" => "Showing you the changes".into(),
        name => format!("Using {}", name.replace('_', " ")),
    }
}

/// Whether a request is one the phone may make at all, before anything reads it.
pub fn sensible(what: &Request) -> bool {
    let id = |s: &str| !s.is_empty() && s.len() <= 200 && !s.starts_with("kit-");
    match what {
        Request::Open { chat } => chat.as_deref().is_none_or(id),
        Request::Keep { chats } => chats.len() <= KEPT && chats.iter().all(|c| id(c)),
        Request::Say {
            chat,
            id: said,
            with,
            files,
            ..
        } => {
            let picked = with.iter().flat_map(|w| [&w.assistant, &w.model]);
            id(chat)
                && id(said)
                && picked.flatten().all(|p| id(p))
                && files.len() <= vision::MAX_IMAGES + attach::MAX_FILES
        }
        Request::Bring { file, .. } => id(file),
        Request::Answer { id: ask, .. } => id(ask),
        Request::Apply { id: ask, files } => id(ask) && !files.is_empty(),
        Request::Stop { job } => id(job),
        Request::Sound {
            id: sound, text, ..
        } => id(sound) && !text.trim().is_empty() && text.chars().count() <= BREATH,
        Request::Command { id: ask, .. } => id(ask),
        Request::Plan { card, tool, job } => id(card) && id(tool) && id(job),
        Request::Start { plan } => id(plan),
        Request::Halt { card } => id(card),
        Request::Ready { card, .. } => id(card),
        Request::Ping | Request::Choices | Request::Roost { .. } => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_that_is_cut_short_stays_on_the_mac() {
        let whole = crate::diff::unified("notes/a.md", "one\ntwo\n", "one\n-- 2\n", true);
        let file = one_file("notes/a.md", &whole).unwrap();
        assert_eq!(
            (file.what, file.added, file.removed),
            (Change::Changed, 1, 1)
        );
        assert!(file.diff.starts_with("@@ "));
        let long = crate::diff::unified("a", "", &"a line of text\n".repeat(3000), false);
        assert!(crate::diff::is_whole(&whole) && !crate::diff::is_whole(&long));
    }
}
