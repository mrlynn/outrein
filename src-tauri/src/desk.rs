//! The project chat: a coordinator you talk to about the whole project.
//!
//! It reads the goal, the brief and one short card per thread, never a
//! thread's transcript, so a small model can run it. It answers in one JSON
//! object: a reply plus actions (start or queue a thread, stop one, remember
//! a line in the brief). The person's working-style dials decide which
//! actions run at once and which come back as proposals with a Start button.
//! A model that can't write the JSON still answers: its text is the reply
//! and nothing is done, which is the "suggest mode" fallback. Routing never
//! depends on the model being good.
//!
//! Off by default; a project turns it on in Working style. See
//! `docs/plan-projects-redesign.md` §5.5 and §6.2.

use std::sync::atomic::AtomicBool;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::AppState;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::ollama::ChatMessage;
use crate::threads::{self, Thread};

/// Cards in the prompt: every open thread, and the most recent finished ones.
const MAX_CARDS: usize = 12;
const CARD_REPORT_CHARS: usize = 600;
/// Project chat messages the coordinator sees.
const HISTORY: usize = 10;
const MAX_MESSAGE: usize = 4_000;
/// Threads one reply may create.
const MAX_NEW_THREADS: usize = 3;
const REPLY_TOKENS: u32 = 900;

/// How the person wants the project run. Stored as JSON on the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Style {
    /// The project chat is on.
    pub coordinator: bool,
    /// "rarely" | "matters" | "often": how often threads stop to ask.
    pub check_in: String,
    /// "ask" | "helps" | "freely": whether the coordinator may start threads itself.
    pub new_threads: String,
    /// "brief" | "normal" | "detailed": reply length and which thread changes it posts.
    pub updates: String,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            coordinator: false,
            check_in: "matters".into(),
            new_threads: "helps".into(),
            updates: "normal".into(),
        }
    }
}

impl Style {
    pub fn parse(json: Option<&str>) -> Self {
        json.and_then(|j| serde_json::from_str::<Style>(j).ok())
            .map(Style::clean)
            .unwrap_or_default()
    }

    /// Unknown values fall back to the default for that dial.
    pub fn clean(self) -> Self {
        let d = Style::default();
        let pick = |v: String, ok: &[&str], def: String| {
            if ok.contains(&v.as_str()) { v } else { def }
        };
        Self {
            coordinator: self.coordinator,
            check_in: pick(self.check_in, &["rarely", "matters", "often"], d.check_in),
            new_threads: pick(self.new_threads, &["ask", "helps", "freely"], d.new_threads),
            updates: pick(self.updates, &["brief", "normal", "detailed"], d.updates),
        }
    }
}

pub fn style_of(conn: &Connection, project: &str) -> AppResult<Style> {
    let json: Option<String> = conn
        .query_row("SELECT style FROM projects WHERE id = ?1", [project], |r| {
            r.get(0)
        })
        .map_err(AppError::from)?;
    Ok(Style::parse(json.as_deref()))
}

/// Saves the dials and the coordinator's model.
pub fn set_style(
    conn: &Connection,
    project: &str,
    style: Style,
    coordinator_model: Option<String>,
) -> AppResult<()> {
    let json = serde_json::to_string(&style.clean()).map_err(|e| AppError::Other(e.to_string()))?;
    let model = coordinator_model.filter(|m| !m.trim().is_empty());
    let n = conn.execute(
        "UPDATE projects SET style = ?2, coordinator_model = ?3, updated_at = ?4 WHERE id = ?1",
        params![project, json, model, db::now()],
    )?;
    if n == 0 {
        return Err(AppError::Other("That project no longer exists.".into()));
    }
    Ok(())
}

/// Whether a thread may write files without asking: the project checks in
/// rarely, and the thread works on its own branch, so nothing lands until
/// the person merges it.
pub fn edits_without_asking(conn: &Connection, conv: &str) -> bool {
    let row: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT project_id, thread_branch FROM conversations WHERE id = ?1 AND thread_state IS NOT NULL AND project_id IS NOT NULL",
            [conv],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    let Some((project, Some(_branch))) = row else {
        return false;
    };
    style_of(conn, &project).is_ok_and(|s| s.check_in == "rarely")
}

/// Whether a new thread starts with a plan for the person to approve.
pub fn plan_first_for(style: &Style) -> bool {
    style.check_in == "often"
}

// --- Messages -------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    /// "start" | "queue" | "stop" | "remember"
    pub kind: String,
    #[serde(default)]
    pub title: String,
    /// The thread's brief, or the line to remember.
    #[serde(default)]
    pub brief: String,
    /// The thread a stop is for, or the thread an action made.
    #[serde(default)]
    pub thread_id: Option<String>,
    /// "proposed" | "done" | "dismissed" | "failed"
    pub status: String,
    /// Why it failed, or what was done.
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeskMessage {
    pub id: String,
    pub project_id: String,
    /// "person" | "coordinator" | "event"
    pub role: String,
    pub text: String,
    pub actions: Vec<Action>,
    /// The thread an event is about.
    pub thread_id: Option<String>,
    pub created_at: String,
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<DeskMessage> {
    let actions: String = r.get(4)?;
    Ok(DeskMessage {
        id: r.get(0)?,
        project_id: r.get(1)?,
        role: r.get(2)?,
        text: r.get(3)?,
        actions: serde_json::from_str(&actions).unwrap_or_default(),
        thread_id: r.get(5)?,
        created_at: r.get(6)?,
    })
}

const COLUMNS: &str = "id, project_id, role, text, actions, thread_id, created_at";

pub fn list(conn: &Connection, project: &str) -> AppResult<Vec<DeskMessage>> {
    let mut st = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM desk_messages WHERE project_id = ?1 ORDER BY created_at, rowid"
    ))?;
    let rows = st.query_map([project], row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn get(conn: &Connection, id: &str) -> AppResult<DeskMessage> {
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM desk_messages WHERE id = ?1"),
        [id],
        row,
    )
    .map_err(|_| AppError::Other("That message no longer exists.".into()))
}

fn add(
    conn: &Connection,
    project: &str,
    role: &str,
    text: &str,
    actions: &[Action],
    thread: Option<&str>,
) -> AppResult<DeskMessage> {
    let id = uuid::Uuid::new_v4().to_string();
    let json = serde_json::to_string(actions).map_err(|e| AppError::Other(e.to_string()))?;
    conn.execute(
        "INSERT INTO desk_messages (id, project_id, role, text, actions, thread_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id, project, role, text, json, thread, db::now()],
    )?;
    get(conn, &id)
}

fn save_actions(conn: &Connection, id: &str, actions: &[Action]) -> AppResult<()> {
    let json = serde_json::to_string(actions).map_err(|e| AppError::Other(e.to_string()))?;
    conn.execute(
        "UPDATE desk_messages SET actions = ?2 WHERE id = ?1",
        params![id, json],
    )?;
    Ok(())
}

pub fn clear(conn: &Connection, project: &str) -> AppResult<()> {
    conn.execute("DELETE FROM desk_messages WHERE project_id = ?1", [project])?;
    Ok(())
}

// --- Thread events --------------------------------------------------------

/// A short line in the project chat when a thread changes state, if the
/// updates dial wants it. Costs no model call.
pub fn post_event(conn: &Connection, t: &Thread) -> AppResult<Option<DeskMessage>> {
    let style = style_of(conn, &t.project_id)?;
    if !style.coordinator {
        return Ok(None);
    }
    let wanted = match style.updates.as_str() {
        "brief" => matches!(t.state.as_str(), threads::REVIEW | threads::FAILED),
        "detailed" => true,
        _ => matches!(
            t.state.as_str(),
            threads::REVIEW | threads::FAILED | threads::DONE
        ),
    };
    if !wanted {
        return Ok(None);
    }
    let first = t
        .report
        .as_deref()
        .map(first_sentence)
        .filter(|s| !s.is_empty());
    let text = match t.state.as_str() {
        threads::WORKING => format!("Started “{}”.", t.title),
        threads::QUEUED => format!("Queued “{}”.", t.title),
        threads::REVIEW => {
            let files = match t.changed.len() {
                0 => String::new(),
                1 => " (1 file changed)".into(),
                n => format!(" ({n} files changed)"),
            };
            format!(
                "“{}” is ready for review{files}.{}",
                t.title,
                first.map(|s| format!(" It says: {s}")).unwrap_or_default()
            )
        }
        threads::DONE => format!(
            "“{}” is done.{}",
            t.title,
            first.map(|s| format!(" {s}")).unwrap_or_default()
        ),
        threads::FAILED => format!("“{}” failed. Open it to see why.", t.title),
        _ => format!("“{}” stopped.", t.title),
    };
    add(conn, &t.project_id, "event", &text, &[], Some(&t.id)).map(Some)
}

fn first_sentence(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let end = flat
        .char_indices()
        .find(|(i, c)| matches!(c, '.' | '!' | '?') && *i > 10)
        .map(|(i, _)| i + 1)
        .unwrap_or(flat.len());
    clip(&flat[..end], 200)
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max).collect();
    format!("{}…", cut.trim_end())
}

// --- The prompt -----------------------------------------------------------

fn state_label(state: &str) -> &str {
    match state {
        threads::WORKING => "working",
        threads::QUEUED => "queued",
        threads::REVIEW => "ready for review",
        threads::DONE => "done",
        threads::FAILED => "failed",
        _ => "stopped",
    }
}

/// One short card per thread: open ones first, then recent finished ones.
pub fn cards(list: &[Thread]) -> String {
    let open = |t: &&Thread| {
        matches!(
            t.state.as_str(),
            threads::WORKING | threads::QUEUED | threads::REVIEW
        )
    };
    let mut picked: Vec<&Thread> = list.iter().filter(open).collect();
    let mut rest: Vec<&Thread> = list.iter().filter(|t| !open(t)).collect();
    rest.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    picked.extend(rest);
    picked.truncate(MAX_CARDS);
    if picked.is_empty() {
        return "No threads yet.".into();
    }
    picked
        .iter()
        .map(|t| {
            let mut card = format!(
                "- id {} · “{}” · {}\n  Brief: {}",
                short_id(&t.id),
                t.title,
                state_label(&t.state),
                clip(t.brief.lines().next().unwrap_or(""), 200)
            );
            if let Some(r) = t.report.as_deref().filter(|r| !r.trim().is_empty()) {
                card.push_str(&format!(
                    "\n  Report: {}",
                    clip(
                        &r.split_whitespace().collect::<Vec<_>>().join(" "),
                        CARD_REPORT_CHARS
                    )
                ));
            }
            if !t.changed.is_empty() {
                let files: Vec<&str> = t.changed.iter().take(6).map(String::as_str).collect();
                card.push_str(&format!("\n  Changed: {}", files.join(", ")));
            }
            card
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn short_id(id: &str) -> &str {
    &id[..id.len().min(8)]
}

pub struct PromptParts<'a> {
    pub name: &'a str,
    pub goal: &'a str,
    pub brief: &'a str,
    pub cards: &'a str,
    pub style: &'a Style,
    pub history: &'a [DeskMessage],
    pub message: &'a str,
    /// Wiki lines found for a search the model asked for.
    pub found: Option<&'a str>,
}

pub fn system_prompt(p: &PromptParts<'_>) -> String {
    let length = match p.style.updates.as_str() {
        "brief" => "one or two sentences",
        "detailed" => "up to eight sentences",
        _ => "at most four sentences",
    };
    let starting = match p.style.new_threads.as_str() {
        "ask" => {
            "The person starts threads themselves: any thread you name is shown to them as a suggestion with a Start button."
        }
        "freely" => "You may start and stop threads yourself when it helps the goal.",
        _ => {
            "You may queue threads yourself when the person asks for work. Only one thread runs at a time; the rest wait their turn."
        }
    };
    let goal = if p.goal.trim().is_empty() {
        "(no goal set)"
    } else {
        p.goal.trim()
    };
    format!(
        "You coordinate the project “{name}”. You talk with the person about the project as a whole and hand real work to threads. A thread is a separate agent with tools that works on one job, in its own branch when the folder is a git repository. You can't read files or run commands yourself, and you never see a thread's chat, only its card.

Goal: {goal}

<brief>
{brief}
</brief>

<threads>
{cards}
</threads>

{starting}

Answer with one JSON object and nothing else:
{{\"reply\": \"what you say to the person, {length}, plain text\",
 \"actions\": [
   {{\"do\": \"start\", \"title\": \"3-6 word title\", \"brief\": \"what the thread must do and how to tell it's done, in a short paragraph\"}},
   {{\"do\": \"queue\", \"title\": \"…\", \"brief\": \"…\"}},
   {{\"do\": \"stop\", \"thread\": \"thread id from a card\"}},
   {{\"do\": \"remember\", \"text\": \"one line every future thread must know\"}}
 ],
 \"search\": \"words to look up in the project wiki, only if you need it before answering\"}}

Rules:
- \"actions\" may be empty. Make a thread only for real work (code, files, research); answer questions from the brief and the cards yourself.
- One thread per separate job, at most {max}. Don't repeat a thread that is already working, queued or waiting for review.
- \"remember\" only what the person tells you to keep, or a decision they made.
- Use \"search\" only when the brief and cards don't answer the question; leave it out otherwise.
- Never claim a thread finished or a check passed unless its card says so.",
        name = p.name,
        brief = if p.brief.trim().is_empty() {
            "(empty)"
        } else {
            p.brief.trim()
        },
        cards = p.cards,
        max = MAX_NEW_THREADS,
    )
}

pub fn messages(p: &PromptParts<'_>) -> Vec<ChatMessage> {
    let mut out = vec![ChatMessage::text("system", system_prompt(p))];
    let start = p.history.len().saturating_sub(HISTORY);
    for m in &p.history[start..] {
        let (role, text) = match m.role.as_str() {
            "person" => ("user", m.text.clone()),
            "event" => ("user", format!("[update] {}", m.text)),
            _ => {
                let did: Vec<String> = m
                    .actions
                    .iter()
                    .map(|a| format!("{} “{}” ({})", a.kind, a.title, a.status))
                    .collect();
                let text = if did.is_empty() {
                    m.text.clone()
                } else {
                    format!("{}\n[actions: {}]", m.text, did.join("; "))
                };
                ("assistant", text)
            }
        };
        out.push(ChatMessage::text(role, text));
    }
    let mut msg = p.message.to_string();
    if let Some(found) = p.found {
        msg.push_str(&format!(
            "\n\n<wiki-search>\n{found}\n</wiki-search>\nNow answer; don't search again."
        ));
    }
    out.push(ChatMessage::text("user", msg));
    out
}

// --- Parsing --------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Reply {
    pub text: String,
    pub actions: Vec<Action>,
    pub search: Option<String>,
    /// The reply was the JSON we asked for.
    pub structured: bool,
}

fn str_of(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").trim().to_string()
}

/// Reads the model's answer. Anything that isn't the JSON becomes a plain
/// reply with no actions.
pub fn parse(raw: &str) -> Reply {
    let text = crate::llmjson::strip_reasoning(raw);
    let json = crate::llmjson::extract(raw, &["reply", "actions"]);
    let Some(v) = json.filter(|v| v.get("reply").is_some() || v.get("actions").is_some()) else {
        return Reply {
            text: text.trim().to_string(),
            ..Reply::default()
        };
    };
    let mut actions = Vec::new();
    for a in v
        .get("actions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let kind = str_of(a.get("do").or_else(|| a.get("kind"))).to_lowercase();
        let action = match kind.as_str() {
            "start" | "queue" => {
                let brief = str_of(a.get("brief"));
                if brief.is_empty() {
                    continue;
                }
                let mut title = str_of(a.get("title"));
                if title.is_empty() {
                    title = threads::title_from(&brief);
                }
                Action {
                    kind,
                    title: clip(&title, 80),
                    brief: clip(&brief, MAX_MESSAGE),
                    thread_id: None,
                    status: "proposed".into(),
                    note: None,
                }
            }
            "stop" => {
                let thread = str_of(a.get("thread").or_else(|| a.get("thread_id")));
                if thread.is_empty() {
                    continue;
                }
                Action {
                    kind,
                    title: String::new(),
                    brief: String::new(),
                    thread_id: Some(thread),
                    status: "proposed".into(),
                    note: None,
                }
            }
            "remember" => {
                let line = str_of(a.get("text").or_else(|| a.get("brief")));
                let line = line.lines().next().unwrap_or("").trim().to_string();
                if line.is_empty() {
                    continue;
                }
                Action {
                    kind,
                    title: String::new(),
                    brief: clip(&line, 300),
                    thread_id: None,
                    status: "proposed".into(),
                    note: None,
                }
            }
            _ => continue,
        };
        actions.push(action);
    }
    let new = actions
        .iter()
        .filter(|a| a.kind == "start" || a.kind == "queue")
        .count();
    if new > MAX_NEW_THREADS {
        let mut seen = 0;
        actions.retain(|a| {
            if a.kind == "start" || a.kind == "queue" {
                seen += 1;
                seen <= MAX_NEW_THREADS
            } else {
                true
            }
        });
    }
    let search = Some(str_of(v.get("search"))).filter(|s| !s.is_empty());
    Reply {
        text: str_of(v.get("reply")),
        actions,
        search,
        structured: true,
    }
}

// --- Acting ---------------------------------------------------------------

/// What the dials let the coordinator do on its own. The rest stay proposals.
pub fn may_run(style: &Style, kind: &str) -> bool {
    match kind {
        "remember" => true,
        "start" | "queue" => style.new_threads != "ask",
        "stop" => style.new_threads == "freely",
        _ => false,
    }
}

/// Finds the thread a card id (or a title) names.
fn resolve<'a>(list: &'a [Thread], key: &str) -> Option<&'a Thread> {
    let key = key.trim().trim_start_matches("id ").trim();
    list.iter()
        .find(|t| t.id == key || (key.len() >= 6 && t.id.starts_with(key)))
        .or_else(|| list.iter().find(|t| t.title.eq_ignore_ascii_case(key)))
}

/// Runs one action. New threads always join the queue: the app starts the
/// next one when nothing in the project is working, so one model runs at a time.
pub fn perform(
    conn: &Connection,
    data_dir: &std::path::Path,
    project: &crate::projects::Project,
    style: &Style,
    action: &mut Action,
    stop: &mut Vec<String>,
) {
    let result: Result<String, String> = match action.kind.as_str() {
        "start" | "queue" => {
            let open = threads::list(conn, &project.id).unwrap_or_default();
            if open.iter().any(|t| {
                matches!(t.state.as_str(), threads::WORKING | threads::QUEUED)
                    && t.title.eq_ignore_ascii_case(&action.title)
            }) {
                Err("A thread with that title is already working or queued.".into())
            } else {
                threads::create(
                    conn,
                    data_dir,
                    threads::NewThread {
                        project: &project.id,
                        title: &action.title,
                        brief: &action.brief,
                        queued: true,
                        isolate: true,
                        model: project.model.clone(),
                    },
                )
                .map_err(|e| e.to_string())
                .map(|t| {
                    if plan_first_for(style) {
                        let _ = db::set_plan_first(conn, &t.id, Some(true));
                    }
                    action.thread_id = Some(t.id.clone());
                    "Queued.".into()
                })
            }
        }
        "stop" => {
            let list = threads::list(conn, &project.id).unwrap_or_default();
            match action.thread_id.as_deref().and_then(|k| resolve(&list, k)) {
                Some(t) if t.state == threads::WORKING || t.state == threads::QUEUED => {
                    action.thread_id = Some(t.id.clone());
                    action.title = t.title.clone();
                    if t.state == threads::WORKING {
                        stop.push(t.id.clone());
                    } else {
                        let _ = threads::unqueue(conn, &t.id);
                    }
                    Ok("Stopped.".into())
                }
                Some(t) => {
                    action.title = t.title.clone();
                    Err("That thread isn't running.".into())
                }
                None => Err("No thread has that id.".into()),
            }
        }
        "remember" => {
            let current = crate::brief::read(data_dir, &project.id);
            let current = if current.trim().is_empty() {
                crate::brief::seed(&project.name, project.workspace.as_deref())
            } else {
                current
            };
            let date = db::now().chars().take(10).collect::<String>();
            let next = threads::add_to_brief(
                &current,
                std::slice::from_ref(&action.brief),
                &date,
                "project chat",
            );
            let ok = crate::wiki::enabled(conn, &project.id).unwrap_or(false)
                || crate::wiki::set_enabled(conn, data_dir, &project.id, true).is_ok();
            if ok {
                crate::brief::write(data_dir, &project.id, &next)
                    .map(|_| "Added to the brief.".to_string())
                    .map_err(|e| e.to_string())
            } else {
                Err("The project's memory couldn't be turned on.".into())
            }
        }
        _ => Err("Unknown action.".into()),
    };
    match result {
        Ok(note) => {
            action.status = "done".into();
            action.note = Some(note);
        }
        Err(e) => {
            action.status = "failed".into();
            action.note = Some(e);
        }
    }
}

/// What a project chat turn produced.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub messages: Vec<DeskMessage>,
    /// Threads were queued, so the app should start the next one if idle.
    pub queued: bool,
    /// Working threads to stop.
    pub stop: Vec<String>,
}

/// The model the project chat runs on.
pub fn model_for(
    conn: &Connection,
    project: &crate::projects::Project,
    fallback: Option<&str>,
) -> Option<String> {
    let own: Option<String> = conn
        .query_row(
            "SELECT coordinator_model FROM projects WHERE id = ?1",
            [&project.id],
            |r| r.get(0),
        )
        .ok()
        .flatten();
    own.or_else(|| project.model.clone())
        .or_else(|| fallback.map(str::to_string))
        .filter(|m| !m.trim().is_empty())
}

/// The reply's shape, sent as structured output so a model that can be
/// constrained always answers in it.
fn schema() -> Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "reply": {"type": "string"},
            "actions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "do": {"type": "string", "enum": ["start", "queue", "stop", "remember"]},
                        "title": {"type": "string"},
                        "brief": {"type": "string"},
                        "thread": {"type": "string"},
                        "text": {"type": "string"}
                    },
                    "required": ["do"]
                }
            },
            "search": {"type": "string"}
        },
        "required": ["reply", "actions"]
    })
}

async fn ask(state: &AppState, model: &str, messages: &[ChatMessage]) -> AppResult<String> {
    let (client, name) = state.client_for(model)?;
    // Room for thinking a reasoning model does even when asked not to.
    let budget = crate::llmjson::budget(REPLY_TOKENS);
    let mut params = crate::context::GenParams {
        temperature: Some(0.3),
        think: Some(false),
        num_predict: Some(budget),
        max_tokens: budget,
        num_ctx: crate::effective_prefs(state, model).await?.num_ctx,
        logprobs: false,
        format: Some(schema()),
        ..crate::context::GenParams::default()
    };
    loop {
        let cancel = AtomicBool::new(false);
        let mut text = String::new();
        let result = client
            .chat_stream(&name, messages, None, &params, &cancel, |chunk| {
                if let Some(m) = chunk.message {
                    text.push_str(&m.content);
                }
                Ok(())
            })
            .await;
        match result {
            Ok(()) => return Ok(text),
            // A server that refuses structured output still gets asked.
            Err(_) if params.format.is_some() => params.format = None,
            Err(e) => return Err(AppError::Other(format!("The model did not answer: {e}"))),
        }
    }
}

/// One turn of the project chat: saves the person's message, asks the
/// coordinator (with at most one wiki lookup), and runs what the dials allow.
pub async fn turn(
    state: &AppState,
    project_id: &str,
    text: &str,
    fallback_model: Option<&str>,
) -> AppResult<Turn> {
    let text = text.trim();
    if text.is_empty() {
        return Err(AppError::Other("Write something first.".into()));
    }
    let text = clip(text, MAX_MESSAGE);
    let (project, style, model, history, person, list, brief) = {
        let conn = state.db.lock().unwrap();
        let project = crate::projects::get(&conn, project_id)?
            .ok_or_else(|| AppError::Other("That project no longer exists.".into()))?;
        let style = style_of(&conn, project_id)?;
        let model = model_for(&conn, &project, fallback_model).ok_or_else(|| {
            AppError::Other("Pick a model for the project chat in Working style.".into())
        })?;
        let history = list(&conn, project_id)?;
        let person = add(&conn, project_id, "person", &text, &[], None)?;
        let threads_now = threads::list(&conn, project_id)?;
        let brief = crate::brief::read(&state.data_dir, project_id);
        (project, style, model, history, person, threads_now, brief)
    };
    if crate::maker::asks(&text) {
        let earlier = crate::maker::earlier(history.iter().map(|m| {
            let role = match m.role.as_str() {
                "person" => "user",
                "coordinator" => "assistant",
                _ => "event",
            };
            (role, m.text.as_str())
        }));
        let never = AtomicBool::new(false);
        let made = crate::maker::make(state, &model, &text, &earlier, &never, &mut None).await;
        let (role, said) = match made {
            Ok(None) => (None, String::new()),
            Ok(Some(made)) => (Some("coordinator"), made.answer),
            Err(e) => (Some("event"), e.to_string()),
        };
        if let Some(role) = role {
            let answer = add(
                &state.db.lock().unwrap(),
                project_id,
                role,
                &said,
                &[],
                None,
            )?;
            return Ok(Turn {
                messages: vec![person, answer],
                queued: false,
                stop: Vec::new(),
            });
        }
    }
    let cards = cards(&list);
    let budget =
        crate::budget::Budgets::for_window(crate::effective_prefs(state, &model).await?.num_ctx);
    // The brief is most of what the coordinator knows, so it gets twice a chat's share.
    let brief = crate::budget::clip(&brief, budget.brief * 2, "brief");
    let mut parts = PromptParts {
        name: &project.name,
        goal: &project.goal,
        brief: &brief,
        cards: &cards,
        style: &style,
        history: &history,
        message: &text,
        found: None,
    };
    let raw = ask(state, &model, &messages(&parts)).await;
    let raw = match raw {
        Ok(r) => r,
        Err(e) => {
            let conn = state.db.lock().unwrap();
            let note = add(&conn, project_id, "event", &e.to_string(), &[], None)?;
            return Ok(Turn {
                messages: vec![person, note],
                queued: false,
                stop: Vec::new(),
            });
        }
    };
    let mut reply = parse(&raw);
    if let Some(query) = reply.search.clone() {
        let found = crate::wiki::dir(&state.data_dir, project_id)
            .map(|d| crate::wiki::search(&d, &query))
            .unwrap_or_else(|_| "The project has no wiki yet.".into());
        parts.found = Some(&found);
        if let Ok(again) = ask(state, &model, &messages(&parts)).await {
            let second = parse(&again);
            if !second.text.is_empty() || !second.actions.is_empty() {
                reply = second;
            }
        }
    }
    if reply.text.is_empty() {
        reply.text = if reply.actions.is_empty() {
            "I don't have an answer for that.".into()
        } else {
            "Here's what I'd do.".into()
        };
    }
    let conn = state.db.lock().unwrap();
    let mut stop = Vec::new();
    let mut queued = false;
    for a in reply.actions.iter_mut() {
        if may_run(&style, &a.kind) {
            perform(&conn, &state.data_dir, &project, &style, a, &mut stop);
            queued |= a.status == "done" && (a.kind == "start" || a.kind == "queue");
        } else if a.kind == "stop" {
            // Show which thread a proposed stop is about.
            let list = threads::list(&conn, project_id).unwrap_or_default();
            if let Some(t) = a.thread_id.as_deref().and_then(|k| resolve(&list, k)) {
                a.thread_id = Some(t.id.clone());
                a.title = t.title.clone();
            }
        }
    }
    let answer = add(
        &conn,
        project_id,
        "coordinator",
        &reply.text,
        &reply.actions,
        None,
    )?;
    Ok(Turn {
        messages: vec![person, answer],
        queued,
        stop,
    })
}

/// The person's answer to a proposed action: run it, or dismiss it.
pub fn decide(
    conn: &Connection,
    data_dir: &std::path::Path,
    message: &str,
    index: usize,
    accept: bool,
    queue_only: bool,
) -> AppResult<(DeskMessage, Turn)> {
    let mut m = get(conn, message)?;
    let project = crate::projects::get(conn, &m.project_id)?
        .ok_or_else(|| AppError::Other("That project no longer exists.".into()))?;
    let style = style_of(conn, &m.project_id)?;
    let a = m
        .actions
        .get_mut(index)
        .ok_or_else(|| AppError::Other("That suggestion no longer exists.".into()))?;
    if a.status != "proposed" {
        return Err(AppError::Other(
            "That suggestion was already answered.".into(),
        ));
    }
    let mut stop = Vec::new();
    let mut queued = false;
    if accept {
        if queue_only && a.kind == "start" {
            a.kind = "queue".into();
        }
        perform(conn, data_dir, &project, &style, a, &mut stop);
        queued = a.status == "done" && (a.kind == "start" || a.kind == "queue");
    } else {
        a.status = "dismissed".into();
    }
    save_actions(conn, &m.id, &m.actions)?;
    let m = get(conn, &m.id)?;
    Ok((
        m,
        Turn {
            messages: Vec::new(),
            queued,
            stop,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thread(id: &str, title: &str, state: &str) -> Thread {
        Thread {
            id: id.into(),
            project_id: "p".into(),
            title: title.into(),
            state: state.into(),
            brief: format!("Do {title}.\nMore detail."),
            report: None,
            branch: None,
            workspace: None,
            changed: Vec::new(),
            queue_pos: None,
            updated_at: "2026-12-15T10:00:00Z".into(),
        }
    }

    #[test]
    fn style_defaults_and_cleans() {
        let s = Style::parse(None);
        assert!(!s.coordinator, "opt-in");
        assert_eq!(
            (
                s.check_in.as_str(),
                s.new_threads.as_str(),
                s.updates.as_str()
            ),
            ("matters", "helps", "normal")
        );
        let s = Style::parse(Some(
            r#"{"coordinator":true,"checkIn":"loud","updates":"brief"}"#,
        ));
        assert!(s.coordinator);
        assert_eq!(s.check_in, "matters");
        assert_eq!(s.updates, "brief");
        assert_eq!(Style::parse(Some("nonsense")), Style::default());
    }

    #[test]
    fn parses_actions_and_drops_junk() {
        let r = parse(
            "<think>hmm</think>```json\n{\"reply\": \"Two jobs.\", \"actions\": [\
             {\"do\": \"queue\", \"title\": \"Fix paddle\", \"brief\": \"The ball sticks on level 3.\"},\
             {\"do\": \"start\", \"brief\": \"Add sound effects for hits.\"},\
             {\"do\": \"start\", \"title\": \"empty\", \"brief\": \"\"},\
             {\"do\": \"stop\", \"thread\": \"abc12345\"},\
             {\"do\": \"remember\", \"text\": \"Levels live in src/levels.ts\\nsecond line\"},\
             {\"do\": \"delete_everything\"}]}\n```",
        );
        assert!(r.structured);
        assert_eq!(r.text, "Two jobs.");
        let kinds: Vec<&str> = r.actions.iter().map(|a| a.kind.as_str()).collect();
        assert_eq!(kinds, ["queue", "start", "stop", "remember"]);
        assert_eq!(
            r.actions[1].title, "Add sound effects for hits",
            "title from the brief"
        );
        assert_eq!(r.actions[3].brief, "Levels live in src/levels.ts");
        assert!(r.actions.iter().all(|a| a.status == "proposed"));
    }

    #[test]
    fn plain_text_is_a_reply_with_no_actions() {
        let r = parse("Sure, the paddle code is in game.ts.");
        assert!(!r.structured);
        assert_eq!(r.text, "Sure, the paddle code is in game.ts.");
        assert!(r.actions.is_empty());
        let r = parse("{\"search\": \"paddle speed\", \"reply\": \"\"}");
        assert_eq!(r.search.as_deref(), Some("paddle speed"));
    }

    #[test]
    fn caps_new_threads_per_reply() {
        let many: Vec<String> = (0..6)
            .map(|i| format!("{{\"do\":\"queue\",\"title\":\"T{i}\",\"brief\":\"b{i}\"}}"))
            .collect();
        let r = parse(&format!(
            "{{\"reply\":\"ok\",\"actions\":[{},{{\"do\":\"remember\",\"text\":\"x\"}}]}}",
            many.join(",")
        ));
        assert_eq!(r.actions.len(), MAX_NEW_THREADS + 1);
        assert_eq!(r.actions.last().unwrap().kind, "remember");
    }

    #[test]
    fn dials_decide_what_runs() {
        let mut s = Style::default();
        assert!(may_run(&s, "queue") && may_run(&s, "start") && !may_run(&s, "stop"));
        s.new_threads = "ask".into();
        assert!(!may_run(&s, "queue") && may_run(&s, "remember"));
        s.new_threads = "freely".into();
        assert!(may_run(&s, "stop"));
    }

    #[test]
    fn cards_put_open_threads_first_and_clip_reports() {
        let mut done = thread("d0000000-1", "Map code", threads::DONE);
        done.report = Some("word ".repeat(400));
        let mut review = thread("r0000000-1", "Add scores", threads::REVIEW);
        review.changed = vec!["src/score.ts".into()];
        let c = cards(&[
            done,
            review,
            thread("w0000000-1", "Fix paddle", threads::WORKING),
        ]);
        let first = c.lines().next().unwrap();
        assert!(
            first.contains("Add scores") && first.contains("ready for review"),
            "{c}"
        );
        assert!(c.contains("Changed: src/score.ts"));
        assert!(c.contains("id w0000000"));
        assert!(c.contains("Brief: Do Fix paddle."), "first brief line only");
        assert!(!c.contains("More detail"));
        let report = c.lines().find(|l| l.contains("Report:")).unwrap();
        assert!(report.chars().count() < CARD_REPORT_CHARS + 20);
        assert_eq!(cards(&[]), "No threads yet.");
    }

    #[test]
    fn prompt_carries_goal_cards_and_dials() {
        let s = Style {
            new_threads: "ask".into(),
            updates: "brief".into(),
            ..Style::default()
        };
        let history = vec![DeskMessage {
            id: "1".into(),
            project_id: "p".into(),
            role: "coordinator".into(),
            text: "Queued it.".into(),
            actions: vec![Action {
                kind: "queue".into(),
                title: "Fix paddle".into(),
                brief: "b".into(),
                thread_id: None,
                status: "done".into(),
                note: None,
            }],
            thread_id: None,
            created_at: "t".into(),
        }];
        let p = PromptParts {
            name: "Breakout",
            goal: "Ship five levels",
            brief: "# Brief",
            cards: "- id 1 · “Fix paddle” · working",
            style: &s,
            history: &history,
            message: "status?",
            found: Some("pages/levels.md:3: five levels"),
        };
        let m = messages(&p);
        assert_eq!(m.len(), 3);
        let sys = &m[0].content;
        assert!(sys.contains("Goal: Ship five levels"));
        assert!(sys.contains("“Fix paddle” · working"));
        assert!(sys.contains("suggestion with a Start button"));
        assert!(sys.contains("one or two sentences"));
        assert!(
            m[1].content
                .contains("[actions: queue “Fix paddle” (done)]")
        );
        assert!(m[2].content.contains("<wiki-search>") && m[2].content.contains("five levels"));
    }

    #[test]
    fn first_sentence_of_a_report() {
        assert_eq!(
            first_sentence("Added the high-score table. Left: tests."),
            "Added the high-score table."
        );
        assert_eq!(first_sentence("ok"), "ok");
    }
}
