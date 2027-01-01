//! `outrein companion`: another app on this Mac asks a local model a
//! question and gets the words back as they are written.
//!
//! The other app starts this command and keeps it open. They talk through its
//! input and output, one JSON message per line (docs/companion.md), so there
//! is no port to open and no key to share. When the other app goes away its
//! end of the input closes, and this stops.
//!
//! With `say` it also turns text into sound, with Pip's natural voice. The other
//! app plays it, so it decides when, and when to be quiet.
//!
//! It can only talk. A question goes straight to the model, with no tools,
//! files, hooks, skills or memories around it, so there is nothing to approve.
//! "What needs me?" goes to Roost in its place, and no model is asked.
//! Only a model on this Mac may answer, whatever an assistant is set to.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs::{File, TryLockError};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use futures_util::StreamExt;
use futures_util::future::LocalBoxFuture;
use futures_util::stream::FuturesUnordered;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};

use crate::backend::{self, ModelEntry};
use crate::context::{self, GenParams};
use crate::error::{AppError, AppResult};
use crate::ollama::ChatMessage;
use crate::place::{self, Place};
use crate::roost::aside;
use crate::speak::natural::{self, No};
use crate::speak::{self, Voice};
use crate::{AppState, db, profiles, think};

/// The version of the messages. Within one version a message may gain a field,
/// but never loses one or changes what it means.
pub const VERSION: u32 = 1;
/// Names the engine this command starts, so it isn't taken for the app's own.
pub const SIDE: &str = "companion";

const LONGEST_QUESTION: usize = 20_000;
const LONGEST_JOB: usize = 2_000;
const LONGEST_SPEECH: usize = 5_000;
/// How many saved chats `chats` returns when no limit is given.
const CHATS_LIMIT: u32 = 20;
/// The most `chats` will return at once.
const CHATS_MOST: u32 = 100;
/// Said aloud, an answer is short. Thinking first needs room of its own.
const ANSWER_TOKENS: u32 = 1_024;
const THINKING_TOKENS: u32 = 4_096;
/// How long one server may take to say which models it has.
const LISTING: Duration = Duration::from_secs(5);
/// How long to wait for an earlier companion that is just closing.
const HANDOVER: Duration = Duration::from_secs(5);

const MANNER: &str = "You are in a spoken conversation. The user's words were written down by a speech model, so a word may be wrong: go by what they likely meant, and ask when it matters. Your reply is read aloud, so talk the way a person does: one to three short sentences, no lists, headings, tables, links or emoji. Ask at most one question at a time. Here you can only talk: you can't look anything up, open files or use apps. When that is needed, say so";
/// How `MANNER` ends for someone who has the app.
const ELSEWHERE: &str = " and suggest doing it in Outrein.";

#[derive(Debug, Deserialize)]
struct Line {
    id: u64,
    #[serde(flatten)]
    what: Request,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Request {
    Hello {
        version: u32,
        /// The other app brought its own copy of this command, so there is no
        /// Outrein to send anyone to.
        #[serde(default)]
        standalone: bool,
    },
    /// Which assistants there are, and which model would answer.
    List,
    /// Loads the model, because someone started talking.
    Warm {
        assistant: Option<String>,
        /// Loads the natural voice too.
        #[serde(default)]
        voice: bool,
    },
    Ask(Ask),
    /// Turns text into sound.
    Say(Speech),
    /// Ends another request early.
    Stop {
        of: u64,
    },
    /// Saved chats a companion began, newest first.
    Chats {
        #[serde(default)]
        limit: Option<u32>,
        #[serde(default)]
        offset: Option<u32>,
    },
    /// One saved companion chat, with its messages.
    Load {
        chat: String,
    },
}

#[derive(Debug, Deserialize)]
struct Ask {
    text: String,
    /// An assistant's id or name. Without one, the plain model answers.
    assistant: Option<String>,
    /// Who is speaking and what they are for, in the other app's words.
    job: Option<String>,
    /// The chat to go on with, as an earlier `done` named it.
    chat: Option<String>,
    #[serde(default)]
    think: bool,
    /// Whether the chat is kept in Outrein.
    #[serde(default = "yes")]
    save: bool,
}

#[derive(Debug, Deserialize)]
struct Speech {
    text: String,
    /// A voice's id or name. Without one, the first there is.
    voice: Option<String>,
    /// 1 is normal.
    speed: Option<f32>,
}

fn yes() -> bool {
    true
}

/// Something that went wrong, with a code the other app can act on.
#[derive(Debug)]
struct Problem {
    code: &'static str,
    message: String,
}

impl Problem {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl From<AppError> for Problem {
    fn from(e: AppError) -> Self {
        Self::new("failed", e.to_string())
    }
}

type Sound = std::sync::Arc<Vec<u8>>;

/// What makes the sound. A test has one that needs no model.
pub trait Mouth {
    fn voices(&self) -> Vec<Voice>;
    fn warm(&self) -> LocalBoxFuture<'_, Result<(), String>>;
    /// One piece of text as a WAV file. `voice` is an id from `voices`.
    fn sound<'a>(
        &'a self,
        text: &'a str,
        voice: &'a str,
        speed: f32,
    ) -> LocalBoxFuture<'a, Result<Sound, No>>;
}

/// Pip's natural voice, once it is downloaded in Outrein.
pub struct Natural<'a>(pub &'a Path);

impl Mouth for Natural<'_> {
    fn voices(&self) -> Vec<Voice> {
        natural::voices(self.0)
    }

    fn warm(&self) -> LocalBoxFuture<'_, Result<(), String>> {
        Box::pin(natural::warm(self.0))
    }

    fn sound<'a>(
        &'a self,
        text: &'a str,
        voice: &'a str,
        speed: f32,
    ) -> LocalBoxFuture<'a, Result<Sound, No>> {
        Box::pin(async move {
            let voice = natural::voice_of(voice)
                .ok_or_else(|| No::Failed(format!("there is no voice {voice}")))?;
            natural::sound(self.0, text, voice, speed).await
        })
    }
}

type Answer = Result<Value, Problem>;
type Say<'a> = &'a dyn Fn(Value);

struct Companion<'a> {
    state: &'a AppState,
    say: Say<'a>,
    mouth: &'a dyn Mouth,
    /// Chats that aren't kept. They are only ever here, never on disk.
    passing: RefCell<HashMap<String, Vec<ChatMessage>>>,
    /// Chats this command began in Outrein. It goes on with no others.
    begun: RefCell<HashSet<String>>,
    models: RefCell<Option<Vec<ModelEntry>>>,
    /// The engine answers one question at a time, so the next one waits here.
    turn: tokio::sync::Mutex<()>,
    /// The voice has an engine of its own, so it talks while the next words
    /// are being written.
    breath: tokio::sync::Mutex<()>,
}

/// Holds the only seat. Two of these would each load a model.
pub fn take_seat(data_dir: &Path) -> AppResult<File> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(data_dir.join("companion.lock"))?;
    let since = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if since.elapsed() < HANDOVER => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(TryLockError::WouldBlock) => {
                return Err(AppError::Other(
                    "Another app is already connected to Outrein this way. Quit it first.".into(),
                ));
            }
            Err(TryLockError::Error(e)) => return Err(e.into()),
        }
    }
}

/// Each line of this process's input, until the other app closes it.
pub fn input() -> mpsc::UnboundedReceiver<String> {
    let (tx, rx) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

/// Comes back when something asks this process to quit, so that it can stop its
/// engine on the way out.
pub async fn told_to_quit() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let (Ok(mut term), Ok(mut hup)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::hangup()),
        ) {
            tokio::select! {
                _ = term.recv() => {}
                _ = hup.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
            return;
        }
    }
    if tokio::signal::ctrl_c().await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// Answers until the input closes. What is still being written then is dropped.
pub async fn serve(
    state: &AppState,
    mouth: &dyn Mouth,
    mut lines: mpsc::UnboundedReceiver<String>,
    say: Say<'_>,
) {
    let companion = &Companion {
        state,
        say,
        mouth,
        passing: RefCell::default(),
        begun: RefCell::default(),
        models: RefCell::default(),
        turn: tokio::sync::Mutex::new(()),
        breath: tokio::sync::Mutex::new(()),
    };
    let mut greeted = false;
    let mut alone = false;
    let mut stops: HashMap<u64, oneshot::Sender<()>> = HashMap::new();
    let mut going: FuturesUnordered<LocalBoxFuture<'_, (u64, Answer)>> = FuturesUnordered::new();
    loop {
        let line = tokio::select! {
            line = lines.recv() => match line {
                Some(line) => line,
                None => return,
            },
            Some((id, answer)) = going.next() => {
                stops.remove(&id);
                finish(say, id, answer);
                continue;
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        let Line { id, what } = match serde_json::from_str(&line) {
            Ok(line) => line,
            Err(e) => {
                let id = serde_json::from_str::<Value>(&line)
                    .ok()
                    .and_then(|v| v["id"].as_u64());
                let why = Problem::new("bad-request", format!("Can't read this message: {e}"));
                say(problem(id, &why));
                continue;
            }
        };
        if stops.contains_key(&id) {
            let why = "This id belongs to a request that is still going.";
            say(problem(Some(id), &Problem::new("bad-request", why)));
            continue;
        }
        match what {
            Request::Hello {
                version,
                standalone,
            } if version == VERSION => {
                greeted = true;
                alone = standalone;
                say(json!({
                    "id": id,
                    "type": "hello",
                    "version": VERSION,
                    "outrein": env!("CARGO_PKG_VERSION"),
                }));
            }
            Request::Hello { version, .. } => {
                let why = format!(
                    "This Outrein speaks version {VERSION} of the connection, not {version}."
                );
                let mut line = problem(Some(id), &Problem::new("version", why));
                line["version"] = json!(VERSION);
                say(line);
            }
            _ if !greeted => {
                let why = "Say hello first, with the version you speak.";
                say(problem(Some(id), &Problem::new("bad-request", why)));
            }
            Request::Stop { of } => {
                // One that has just ended needs no stopping.
                if let Some(stop) = stops.remove(&of) {
                    let _ = stop.send(());
                }
                finish(say, id, Ok(json!({})));
            }
            Request::List => {
                going.push(Box::pin(async move { (id, companion.list().await) }));
            }
            Request::Warm { assistant, voice } => {
                let (stop, stopped) = oneshot::channel();
                stops.insert(id, stop);
                going.push(Box::pin(async move {
                    let work = companion.warm(assistant, voice);
                    (id, or_stopped(work, stopped).await)
                }));
            }
            Request::Say(speech) => {
                let (stop, stopped) = oneshot::channel();
                stops.insert(id, stop);
                going.push(Box::pin(async move {
                    let work = companion.speak(id, speech);
                    (id, or_stopped(work, stopped).await)
                }));
            }
            Request::Ask(ask) => {
                let (stop, stopped) = oneshot::channel();
                stops.insert(id, stop);
                going.push(Box::pin(async move {
                    (id, companion.ask(id, ask, alone, stopped).await)
                }));
            }
            Request::Chats { limit, offset } => {
                going.push(Box::pin(
                    async move { (id, companion.chats(limit, offset)) },
                ));
            }
            Request::Load { chat } => {
                going.push(Box::pin(async move { (id, companion.load(&chat)) }));
            }
        }
    }
}

/// Every request ends with exactly one of these.
fn finish(say: Say<'_>, id: u64, answer: Answer) {
    match answer {
        Ok(mut line) => {
            line["id"] = json!(id);
            if line["type"].is_null() {
                line["type"] = json!("done");
            }
            say(line);
        }
        Err(why) => say(problem(Some(id), &why)),
    }
}

fn problem(id: Option<u64>, why: &Problem) -> Value {
    json!({ "id": id, "type": "problem", "code": why.code, "message": why.message })
}

async fn or_stopped(work: impl Future<Output = Answer>, stopped: oneshot::Receiver<()>) -> Answer {
    tokio::select! {
        answer = work => answer,
        Ok(()) = stopped => Ok(json!({ "stopped": true })),
    }
}

impl Companion<'_> {
    async fn list(&self) -> Answer {
        self.models.take();
        let (all, starting) = {
            let conn = self.state.db.lock().unwrap();
            (profiles::list(&conn)?, last_used(&conn)?)
        };
        let models = self.models().await?;
        let room = room();
        let assistants: Vec<Value> = all
            .iter()
            .map(|p| {
                json!({
                    "id": p.id,
                    "name": p.name,
                    "about": p.tagline,
                    "model": pick(p.model.as_deref(), &starting, &models, room),
                })
            })
            .collect();
        Ok(json!({
            "type": "ready",
            "assistants": assistants,
            "model": pick(None, &starting, &models, room),
            "voices": self.mouth.voices().iter().map(|v| {
                json!({ "id": v.id, "name": v.name, "language": v.language })
            }).collect::<Vec<_>>(),
        }))
    }

    async fn warm(&self, assistant: Option<String>, voice: bool) -> Answer {
        let model = async {
            let model = self.model_for(self.assistant(assistant)?.as_ref()).await?;
            let _turn = self.turn.lock().await;
            crate::wake(self.state, &model).await?;
            Ok::<_, Problem>(model)
        };
        // Without its voice the model is still of use, so that is no problem.
        let voice =
            async { voice && !self.mouth.voices().is_empty() && self.mouth.warm().await.is_ok() };
        let (model, voice) = tokio::join!(model, voice);
        Ok(json!({ "model": model?, "voice": voice }))
    }

    /// Sends the sound of `speech` in pieces, so the first is soon there.
    async fn speak(&self, id: u64, speech: Speech) -> Answer {
        if speech.text.len() > LONGEST_SPEECH {
            return Err(Problem::new("too-long", "That is too long to say at once."));
        }
        let pieces = natural::pieces(&speak::breaths(&speech.text));
        if pieces.is_empty() {
            return Err(Problem::new("bad-request", "There is nothing to say."));
        }
        let speed = speech.speed.filter(|s| s.is_finite()).unwrap_or(1.0);
        let speed = (speed.clamp(0.6, 1.4) * 100.0).round() / 100.0;
        let voices = self.mouth.voices();
        if voices.is_empty() {
            let why = "The natural voice isn't on this Mac yet. Get it in Outrein, under Settings › General.";
            return Err(Problem::new("no-voice", why));
        }
        let voice = match &speech.voice {
            None => &voices[0],
            Some(wanted) => voices
                .iter()
                .find(|v| v.id == *wanted || v.name.eq_ignore_ascii_case(wanted))
                .ok_or_else(|| {
                    Problem::new("no-voice", format!("Outrein has no voice called {wanted}."))
                })?,
        };
        let _breath = self.breath.lock().await;
        for piece in &pieces {
            let wav = self.mouth.sound(piece, &voice.id, speed).await;
            let wav = wav.map_err(|no| match no {
                No::Loading => Problem::new("loading", "The voice is still loading."),
                No::Failed(why) => Problem::new("failed", format!("The voice failed: {why}")),
            })?;
            let wav = B64.encode(wav.as_slice());
            (self.say)(json!({ "id": id, "type": "sound", "text": piece, "wav": wav }));
        }
        Ok(json!({ "voice": voice.id }))
    }

    async fn ask(
        &self,
        id: u64,
        ask: Ask,
        alone: bool,
        mut stopped: oneshot::Receiver<()>,
    ) -> Answer {
        let text = ask.text.trim();
        if text.is_empty() {
            return Err(Problem::new("bad-request", "There is no question."));
        }
        let job = ask.job.as_deref().unwrap_or_default().trim();
        if text.len() > LONGEST_QUESTION || job.len() > LONGEST_JOB {
            return Err(Problem::new("too-long", "That is too long to ask here."));
        }
        let assistant = self.assistant(ask.assistant)?;
        let halted = || Ok(json!({ "stopped": true, "chat": ask.chat }));
        let _turn = tokio::select! {
            turn = self.turn.lock() => turn,
            Ok(()) = &mut stopped => return halted(),
        };
        // Held until the answer is saved, so the window can't write in between.
        let _lock = match &ask.chat {
            Some(chat) if ask.save => Some(
                crate::runtime::conversation_lock(self.state, chat)
                    .map_err(|e| Problem::new("busy", e.to_string()))?,
            ),
            _ => None,
        };
        let earlier = self.earlier(ask.chat.as_deref(), ask.save)?;
        if aside::asks(
            text,
            assistant.as_ref().map(|p| &*p.name),
            earlier.is_empty(),
        ) {
            return tokio::select! {
                done = self.what_needs_you(id, ask.chat.clone(), ask.save, assistant.as_ref(), text, alone) => done,
                Ok(()) = &mut stopped => halted(),
            };
        }

        let written = RefCell::new(String::new());
        let work = async {
            let model = self.model_for(assistant.as_ref()).await?;
            let elsewhere = if alone { "." } else { ELSEWHERE };
            let instructions = [
                assistant.as_ref().map(profiles::Profile::prompt),
                Some(job.to_string()),
                Some(format!("{MANNER}{elsewhere}")),
            ];
            let instructions: Vec<String> = instructions
                .into_iter()
                .flatten()
                .filter(|s| !s.is_empty())
                .collect();
            self.answer(
                id,
                &model,
                instructions.join("\n\n"),
                &earlier,
                text,
                ask.think,
                &written,
            )
            .await?;
            Ok::<_, Problem>(model)
        };
        let (model, was_stopped) = tokio::select! {
            model = work => (Some(model?), false),
            Ok(()) = &mut stopped => (None, true),
        };
        let answer = think::strip(&written.borrow());
        if answer.is_empty() {
            return if was_stopped {
                halted()
            } else {
                Err(Problem::new("no-answer", "The model had nothing to say."))
            };
        }
        // Stopped partway. The words came from the model that was picked then.
        let model = match model {
            Some(model) => model,
            None => self.model_for(assistant.as_ref()).await?,
        };
        let chat = if ask.save {
            self.keep(
                ask.chat,
                assistant.as_ref(),
                By::Model(&model),
                text,
                &answer,
            )?
        } else {
            self.pass(ask.chat, text, &answer)
        };
        Ok(json!({ "chat": chat, "saved": ask.save, "model": model, "stopped": was_stopped }))
    }

    /// "What needs me?" is answered by Roost, without a model. What is said
    /// names the work, since no list is shown beside it. What is kept doesn't,
    /// except in the step, which a model in the cloud doesn't get.
    async fn what_needs_you(
        &self,
        id: u64,
        chat: Option<String>,
        save: bool,
        assistant: Option<&profiles::Profile>,
        question: &str,
        alone: bool,
    ) -> Answer {
        let (said, kept, note) = if alone {
            // There is no Outrein here, so there is nothing to look at.
            (aside::BLIND.to_string(), aside::BLIND.to_string(), None)
        } else {
            let aside::Said { aloud, kept, note } = aside::answer(self.state).await?;
            (aloud, kept, Some(note))
        };
        (self.say)(json!({ "id": id, "type": "text", "text": said }));
        let chat = if save {
            self.keep(chat, assistant, By::Roost(note.as_deref()), question, &kept)?
        } else {
            self.pass(chat, question, &said)
        };
        Ok(json!({ "chat": chat, "saved": save, "model": null, "stopped": false }))
    }

    /// Goes on with a chat that isn't kept.
    fn pass(&self, chat: Option<String>, question: &str, answer: &str) -> String {
        let chat = chat.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let mut passing = self.passing.borrow_mut();
        passing.entry(chat.clone()).or_default().extend([
            ChatMessage::text("user", question),
            ChatMessage::text("assistant", answer),
        ]);
        chat
    }

    /// Streams the answer. `written` has all of it, thinking included.
    #[allow(clippy::too_many_arguments)]
    async fn answer(
        &self,
        id: u64,
        model: &str,
        instructions: String,
        earlier: &[ChatMessage],
        text: &str,
        thinks: bool,
        written: &RefCell<String>,
    ) -> AppResult<()> {
        let (client, name) = self.client(model)?;
        let prefs = crate::effective_prefs(self.state, model).await?;
        let system = ChatMessage::text("system", instructions);
        let question = ChatMessage::text("user", text);
        let taken = context::estimate_tokens(&system.content) + context::estimate_tokens(text);
        let room = context::input_budget_for(prefs).saturating_sub(taken);
        let (earlier, used) = latest(earlier, room);
        let mut messages = vec![system];
        messages.extend_from_slice(earlier);
        messages.push(question);

        let longest = if thinks {
            THINKING_TOKENS
        } else {
            ANSWER_TOKENS
        };
        let mut params = GenParams::from_prefs(prefs, taken + used);
        params.max_tokens = params.max_tokens.min(longest);
        params.num_predict = Some(params.max_tokens);
        params.think = Some(thinks);
        params.logprobs = false;
        params.keep_alive = Some(crate::agent::load_keep_alive(self.state));

        let cancel = AtomicBool::new(false);
        let mut said = 0;
        client
            .chat_stream(&name, &messages, None, &params, &cancel, |chunk| {
                let Some(message) = chunk.message else {
                    return Ok(());
                };
                let mut written = written.borrow_mut();
                written.push_str(&message.content);
                let visible = think::stream_view(&written, true).visible;
                // Nothing is said until there is a word to say.
                let from = if said == 0 {
                    visible.len() - visible.trim_start().len()
                } else {
                    said
                };
                if visible.len() > from {
                    (self.say)(json!({ "id": id, "type": "text", "text": &visible[from..] }));
                    said = visible.len();
                }
                Ok(())
            })
            .await
    }

    /// A client for a model on this Mac, and for no other.
    fn client(&self, model: &str) -> AppResult<(backend::Client, String)> {
        let (cfg, name) = self.state.server_of(model)?;
        if place::of_model(&cfg, &name) != Place::ThisMac {
            return Err(AppError::Other(format!(
                "{name} doesn't run on this Mac, so it can't answer here."
            )));
        }
        self.state.client_for(model)
    }

    fn assistant(&self, wanted: Option<String>) -> Result<Option<profiles::Profile>, Problem> {
        let Some(wanted) = wanted else {
            return Ok(None);
        };
        let all = profiles::list(&self.state.db.lock().unwrap())?;
        all.into_iter()
            .find(|p| p.id == wanted || p.name.eq_ignore_ascii_case(&wanted))
            .map(Some)
            .ok_or_else(|| {
                Problem::new(
                    "no-assistant",
                    format!("Outrein has no assistant called {wanted}."),
                )
            })
    }

    /// The chat models on this Mac. Servers elsewhere aren't even asked.
    async fn models(&self) -> AppResult<Vec<ModelEntry>> {
        if let Some(known) = self.models.borrow().clone() {
            return Ok(known);
        }
        // The engine's first start can take longer than a listing may.
        if let Some(engine) = crate::llamaengine::get()
            && !engine.models().is_empty()
        {
            let _ = engine.ensure_running().await;
        }
        let mut servers = backend::load(&self.state.db.lock().unwrap())?;
        servers.retain(|s| place::of_server(s) == Place::ThisMac);
        let mut models = backend::list_within(servers, LISTING).await.models;
        models.retain(|m| {
            m.place == Place::ThisMac
                && m.capabilities.chat != Some(false)
                && m.capabilities.embeddings != Some(true)
        });
        // An empty list is looked up again: a first model may be on its way.
        if !models.is_empty() {
            *self.models.borrow_mut() = Some(models.clone());
        }
        Ok(models)
    }

    async fn model_for(&self, assistant: Option<&profiles::Profile>) -> Result<String, Problem> {
        let last = last_used(&self.state.db.lock().unwrap())?;
        let models = self.models().await?;
        pick(
            assistant.and_then(|p| p.model.as_deref()),
            &last,
            &models,
            room(),
        )
        .ok_or_else(|| {
            Problem::new(
                "no-model",
                "There is no chat model on this Mac yet. Get one in Outrein, under Explore.",
            )
        })
    }

    /// Saved chats a companion began, newest first. Unsaved chats stay out.
    fn chats(&self, limit: Option<u32>, offset: Option<u32>) -> Answer {
        let limit = limit.unwrap_or(CHATS_LIMIT).clamp(1, CHATS_MOST) as usize;
        let offset = offset.unwrap_or(0) as usize;
        let conn = self.state.db.lock().unwrap();
        let mut chats = db::list_companion_chats(&conn, limit + 1, offset)?;
        let more = chats.len() > limit;
        chats.truncate(limit);
        Ok(json!({
            "type": "ready",
            "chats": chats.iter().map(|c| json!({
                "id": c.id,
                "title": c.title,
                "assistant": c.assistant,
                "updated": c.updated,
            })).collect::<Vec<_>>(),
            "more": more,
        }))
    }

    /// The user and assistant turns of a saved companion chat. After this, the
    /// chat may be continued even if this process did not begin it.
    fn load(&self, chat: &str) -> Answer {
        let gone = || Problem::new("no-chat", "That chat is gone. Start a new one.");
        let _lock = crate::runtime::conversation_lock(self.state, chat)
            .map_err(|e| Problem::new("busy", e.to_string()))?;
        let conn = self.state.db.lock().unwrap();
        let Some(meta) = db::companion_chat(&conn, chat)? else {
            return Err(gone());
        };
        let messages = spoken(&conn, chat)?;
        self.begun.borrow_mut().insert(chat.to_string());
        Ok(json!({
            "chat": chat,
            "title": meta.title,
            "assistant": meta.assistant,
            "updated": meta.updated,
            "messages": messages.iter().map(|m| json!({
                "role": m.role,
                "text": m.content,
            })).collect::<Vec<_>>(),
        }))
    }

    /// What was said before in a chat a companion began.
    fn earlier(&self, chat: Option<&str>, saved: bool) -> Result<Vec<ChatMessage>, Problem> {
        let Some(chat) = chat else {
            return Ok(Vec::new());
        };
        let gone = || Problem::new("no-chat", "That chat is gone. Start a new one.");
        if !saved {
            return self.passing.borrow().get(chat).cloned().ok_or_else(gone);
        }
        let conn = self.state.db.lock().unwrap();
        let ours = self.begun.borrow().contains(chat) || db::is_companion_chat(&conn, chat)?;
        if !ours || !db::conversation_exists(&conn, chat)? {
            return Err(gone());
        }
        Ok(with_roost(&conn, chat)?)
    }

    /// Writes down a question and its answer together, so a question that got
    /// no answer leaves nothing behind.
    fn keep(
        &self,
        chat: Option<String>,
        assistant: Option<&profiles::Profile>,
        by: By<'_>,
        question: &str,
        answer: &str,
    ) -> AppResult<String> {
        let model = match by {
            By::Model(model) => Some(model),
            By::Roost(_) => None,
        };
        let mut conn = self.state.db.lock().unwrap();
        let tx = conn.transaction()?;
        let id = match chat {
            Some(id) => id,
            None => {
                let id = db::create_conversation(&tx, model.map(Into::into), None)?.id;
                db::rename_conversation(&tx, &id, &crate::title_from(question))?;
                if let Some(p) = assistant {
                    profiles::set_for_conversation(&tx, &id, Some(&p.id))?;
                }
                id
            }
        };
        db::insert_message(&tx, &id, "user", question, None)?;
        if let By::Roost(Some(note)) = by {
            crate::agent::keep_synthetic(&tx, &id, crate::agent::roost_step(note))?;
        }
        db::insert_message(&tx, &id, "assistant", answer, model)?;
        match model {
            Some(model) => db::touch_conversation(&tx, &id, model)?,
            // The chat keeps the model it had.
            None => {
                tx.execute(
                    "UPDATE conversations SET updated_at = ?2 WHERE id = ?1",
                    rusqlite::params![id, db::now()],
                )?;
            }
        }
        db::mark_companion_chat(&tx, &id)?;
        tx.commit()?;
        self.begun.borrow_mut().insert(id.clone());
        Ok(id)
    }
}

/// Who wrote an answer: a model, or Roost, with what it found.
enum By<'a> {
    Model(&'a str),
    Roost(Option<&'a str>),
}

/// Like [`spoken`], with what Roost found before its answers, so that "Which
/// one is first?" can be answered. Only a model on this Mac reads it.
fn with_roost(conn: &rusqlite::Connection, chat: &str) -> AppResult<Vec<ChatMessage>> {
    let mut out: Vec<ChatMessage> = Vec::new();
    let mut found: Option<String> = None;
    for m in db::list_messages(conn, chat)? {
        if m.tool_name.as_deref() == Some(crate::roost::ask::STEP) {
            found = Some(m.content);
            continue;
        }
        let text = think::strip(&m.content);
        if text.is_empty() || !matches!(m.role.as_str(), "user" | "assistant") {
            continue;
        }
        let text = match found.take() {
            Some(found) => format!("{text}\n\n[{found}]"),
            None => text,
        };
        out.push(ChatMessage::text(&m.role, text));
    }
    Ok(out)
}

/// User and assistant turns of a saved chat, thinking stripped.
fn spoken(conn: &rusqlite::Connection, chat: &str) -> AppResult<Vec<ChatMessage>> {
    Ok(db::list_messages(conn, chat)?
        .into_iter()
        .filter(|m| m.role == "user" || m.role == "assistant")
        .map(|m| ChatMessage::text(&m.role, think::strip(&m.content)))
        .filter(|m| !m.content.is_empty())
        .collect())
}

/// The models of recent chats, newest first.
fn last_used(conn: &rusqlite::Connection) -> AppResult<Vec<String>> {
    let chats = db::list_conversations(conn)?;
    Ok(chats
        .into_iter()
        .take(100)
        .filter_map(|c| c.model)
        .collect())
}

/// The assistant's own model, or else the one last used, or else the biggest,
/// of the built-in engine first. Except for the assistant's own, it has to be
/// small enough to answer quickly: someone is waiting to hear it.
fn pick(own: Option<&str>, last: &[String], here: &[ModelEntry], room: u64) -> Option<String> {
    let find = |key: &str| {
        let wanted = backend::split_key(key);
        here.iter().find(|m| backend::split_key(&m.key) == wanted)
    };
    let quick = |m: &&ModelEntry| m.size <= room;
    own.and_then(find)
        .or_else(|| last.iter().find_map(|key| find(key).filter(quick)))
        .or_else(|| {
            let built_in = |m: &&ModelEntry| m.backend_id == crate::llamaengine::BACKEND_ID;
            here.iter()
                .filter(quick)
                .max_by_key(|m| (built_in(m), m.size))
        })
        .or_else(|| here.iter().min_by_key(|m| m.size))
        .map(|m| m.key.clone())
}

/// The most a model may take to be quick: a quarter of this Mac's memory.
fn room() -> u64 {
    crate::imageengine::ram_bytes().map_or(u64::MAX, |ram| ram / 4)
}

/// The end of a chat that fits in `room` tokens, from a question on, and how
/// many tokens it takes.
fn latest(all: &[ChatMessage], room: u32) -> (&[ChatMessage], u32) {
    let (mut from, mut used, mut sum) = (all.len(), 0, 0);
    for (i, m) in all.iter().enumerate().rev() {
        sum += context::estimate_tokens(&m.content);
        if sum > room {
            break;
        }
        if m.role == "user" {
            (from, used) = (i, sum);
        }
    }
    (&all[from..], used)
}

#[cfg(test)]
#[path = "companion_tests.rs"]
mod tests;
