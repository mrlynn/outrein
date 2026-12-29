//! Listening from the app's window: one call at a time, saved as it goes and
//! told to every window.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

use super::models::{self, Models};
use super::seat::{self, Invite, Patience, Seat};
use super::{CallApp, Line, Mic, Microphone, Options, Target, Update, Who, meeting};
use crate::AppState;
use crate::awake::{Awake, When};
use crate::db::Conversation;
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    /// The models are loading.
    Preparing,
    Listening,
    /// Stopped, with the last lines on their way.
    Finishing,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listening {
    pub conversation_id: String,
    pub app: String,
    pub phase: Phase,
    /// When listening began, in Unix milliseconds.
    pub since: Option<i64>,
    /// The last thing worth saying, such as which microphone it uses.
    pub note: Option<String>,
    /// Sides that give only silence, probably for want of permission.
    pub silent: Vec<Who>,
    /// Why nobody is told apart on this call, when that failed.
    pub mixed_up: Option<String>,
    /// Pip has a seat of its own, and goes by this name there.
    pub seat: Option<&'static str>,
}

struct Session {
    now: Listening,
    stop: Arc<Notify>,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

pub fn current() -> Option<Listening> {
    SESSION.lock().unwrap().as_ref().map(|s| s.now.clone())
}

/// "24:10" while listening, for the menu bar.
pub fn clock() -> Option<String> {
    let now = current()?;
    let since = now.since.filter(|_| now.phase == Phase::Listening)?;
    let ms = chrono::Utc::now().timestamp_millis() - since;
    Some(super::stamp(ms as f64 / 1000.0))
}

pub fn stop() {
    let stop = {
        let mut slot = SESSION.lock().unwrap();
        let Some(s) = slot.as_mut() else { return };
        s.now.phase = Phase::Finishing;
        s.stop.clone()
    };
    stop.notify_one();
}

/// What the start panel shows.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sources {
    pub problem: Option<String>,
    pub apps: Vec<CallApp>,
    pub microphones: Vec<Microphone>,
    /// The models Pip needs, and how far they are.
    pub models: Models,
}

pub fn sources(state: &AppState) -> Sources {
    Sources {
        problem: super::problem(),
        apps: super::call_apps(&super::programs().unwrap_or_default()),
        microphones: super::microphones(),
        models: models::state(&state.data_dir),
    }
}

/// Gets the models of `wanted` that are missing, on its own time, and tells
/// every window how it goes until they are here.
pub fn get_models(app: &AppHandle, wanted: &'static [models::Kind]) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        models::get_missing(&state.data_dir, &state.http, wanted, |m| {
            let _ = app.emit("listen-models", m);
        })
        .await;
    });
}

/// Changes what windows know, and tells them.
fn change(app: &AppHandle, f: impl FnOnce(&mut Listening)) {
    let now = {
        let mut slot = SESSION.lock().unwrap();
        let Some(s) = slot.as_mut() else { return };
        f(&mut s.now);
        s.now.clone()
    };
    let _ = app.emit("listen-state", Some(now));
    crate::menubar::changed();
}

/// Starts listening in a new chat and returns it. Everything after that
/// comes as events. With a `link`, Pip takes a seat of its own in that call,
/// and `target` and `mic` have no say.
pub fn start(
    app: &AppHandle,
    target: Option<&str>,
    mic: Mic,
    link: Option<&str>,
    project: Option<&str>,
    model: Option<String>,
) -> AppResult<Conversation> {
    if let Some(p) = super::problem() {
        return Err(AppError::Other(p));
    }
    let invite = link
        .map(Invite::read)
        .transpose()
        .map_err(AppError::Other)?;
    let mut target = Target::parse(target).map_err(AppError::Other)?;
    let name = match (&invite, &target) {
        (Some(i), _) => i.service.into(),
        (None, Target::App { name, .. }) => name.clone(),
        _ => "call".into(),
    };
    let state = app.state::<AppState>();
    if !models::state(&state.data_dir).ready() {
        return Err(AppError::Other(
            "Pip needs its models for calls first. Open Listen to a Call to get them.".into(),
        ));
    }
    let stop = Arc::new(Notify::new());
    let mut slot = SESSION.lock().unwrap();
    if slot.is_some() {
        return Err(AppError::Other(
            "Pip is already listening to a call. Stop that one first.".into(),
        ));
    }
    if super::dictate::current().is_some() {
        return Err(AppError::Other(
            "Pip is taking dictation. Finish that first.".into(),
        ));
    }
    let mut taken = None;
    if let Some(i) = &invite {
        let s = Seat::open(i, &state.data_dir).map_err(AppError::Other)?;
        target = Target::Seat {
            service: i.service,
            pid: s.pid(),
        };
        taken = Some(s);
    }
    let chat = {
        let conn = state.db.lock().unwrap();
        let mut chat = match project {
            Some(p) => crate::projects::new_chat(&conn, p, model)?,
            None => crate::db::create_conversation(&conn, model, None)?,
        };
        chat.title = title(&name, chrono::Local::now());
        crate::db::rename_conversation(&conn, &chat.id, &chat.title)?;
        meeting::create(&conn, &chat.id, &name)?;
        chat.meeting = true;
        // Other people's words stay out of Sleep and what it remembers.
        crate::night::set_chat_excluded(&conn, &chat.id, true)?;
        chat
    };
    let now = Listening {
        conversation_id: chat.id.clone(),
        app: name,
        phase: Phase::Preparing,
        since: None,
        note: None,
        silent: Vec::new(),
        mixed_up: None,
        seat: invite.is_some().then_some(seat::NAME),
    };
    *slot = Some(Session {
        now: now.clone(),
        stop: stop.clone(),
    });
    drop(slot);
    // Pip doesn't talk over a call, or write down its own voice.
    let quiet = app.clone();
    tauri::async_runtime::spawn(async move { crate::speak::stop(&quiet).await });
    let _ = app.emit("listen-state", Some(now));
    crate::menubar::changed();
    let options = Options {
        target,
        // The person's voice reaches Pip through the call, like everyone's.
        mic: if taken.is_some() { Mic::Off } else { mic },
        file: None,
        you_file: None,
        minutes: None,
        out: None,
        keep_audio: None,
        fetch: false,
        stop,
    };
    tauri::async_runtime::spawn(work(app.clone(), chat.id.clone(), options, taken));
    Ok(chat)
}

fn title(app: &str, at: chrono::DateTime<chrono::Local>) -> String {
    let day = at.format("%a %b %-d, %-I:%M %p");
    if app == "call" {
        format!("Call, {day}")
    } else {
        format!("{app} call, {day}")
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct NewLine<'a> {
    conversation_id: &'a str,
    line: &'a Line,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Ended {
    conversation_id: String,
    /// Why it ended, when it wasn't on purpose.
    error: Option<String>,
    /// Nothing was written down, so the chat was removed again.
    removed: bool,
}

/// Comes back when Pip's window is gone, or the call has gone quiet for good.
async fn left(seat: &mut Seat, patience: &Mutex<Patience>) {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        if seat.closed() || patience.lock().unwrap().over(Instant::now()) {
            return;
        }
    }
}

async fn work(app: AppHandle, id: String, options: Options, mut seat: Option<Seat>) {
    let state = app.state::<AppState>();
    let patience = Mutex::new(Patience::new(Instant::now()));
    // The person may be away, and a Mac that sleeps drops out of the call.
    let _awake = seat.as_ref().map(|_| Awake::hold(When::Always));
    let tell = |update: Update| match update {
        Update::Note(n) => change(&app, |s| s.note = Some(n.to_string())),
        Update::MixedUp(why) => change(&app, |s| s.mixed_up = Some(why.to_string())),
        // The app gets the models before a call, not during one.
        Update::Download(_) => {}
        Update::Started => change(&app, |s| {
            s.phase = Phase::Listening;
            s.since = Some(chrono::Utc::now().timestamp_millis());
            s.note = None;
        }),
        Update::Level { you, them } => {
            let heard = |who, level: f32| level > 0.0 && current_silent(who);
            if heard(Who::You, you) || heard(Who::Them, them) {
                change(&app, |s| {
                    s.silent.retain(|w| match w {
                        Who::You => you <= 0.0,
                        Who::Them => them <= 0.0,
                    });
                });
            }
            let _ = app.emit(
                "listen-level",
                serde_json::json!({ "you": you, "them": them }),
            );
        }
        Update::Silent(who) => change(&app, |s| {
            if !s.silent.contains(&who) {
                s.silent.push(who);
            }
        }),
        Update::Line(line) => {
            patience.lock().unwrap().heard(Instant::now());
            let saved = meeting::add_line(&state.db.lock().unwrap(), &id, line);
            if let Err(e) = saved {
                change(&app, |s| {
                    s.note = Some(format!("Couldn't save a line: {e}"))
                });
            }
            let _ = app.emit(
                "listen-line",
                NewLine {
                    conversation_id: &id,
                    line,
                },
            );
        }
    };
    let run = super::run(&state.data_dir, &state.http, &options, &tell);
    let result = match seat.as_mut() {
        None => run.await,
        Some(s) => {
            tokio::pin!(run);
            tokio::select! {
                r = &mut run => r,
                () = left(s, &patience) => {
                    stop();
                    run.await
                }
            }
        }
    };
    // Pip gets up. That can take a moment, and other work goes on meanwhile.
    let _ = tokio::task::spawn_blocking(move || drop(seat)).await;
    let (seconds, error) = match result {
        Ok(report) => (report.seconds, None),
        Err(e) if e == super::STOPPED => (0.0, None),
        Err(e) => (0.0, Some(e)),
    };
    let removed = {
        let conn = state.db.lock().unwrap();
        let _ = meeting::finish(&conn, &id, seconds);
        // It never got as far as listening, so there is nothing to keep.
        let empty = seconds == 0.0
            && meeting::get(&conn, &id).is_ok_and(|m| m.is_none_or(|m| m.lines.is_empty()))
            && crate::db::list_messages(&conn, &id).is_ok_and(|m| m.is_empty());
        let removed = empty && crate::db::delete_conversation(&conn, &id).is_ok();
        if !removed {
            let _ = super::notes::ask_after_call(&conn, &id);
        }
        removed
    };
    *SESSION.lock().unwrap() = None;
    let _ = app.emit("listen-state", None::<Listening>);
    let _ = app.emit(
        "listen-ended",
        Ended {
            conversation_id: id,
            error,
            removed,
        },
    );
    crate::menubar::changed();
    super::scribe::wake();
}

fn current_silent(who: Who) -> bool {
    current().is_some_and(|s| s.silent.contains(&who))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn titles_say_which_call_and_when() {
        let at = chrono::Local
            .with_ymd_and_hms(2026, 12, 23, 14, 2, 0)
            .unwrap();
        assert_eq!(title("Zoom", at), "Zoom call, Wed Dec 23, 2:02 PM");
        assert_eq!(title("call", at), "Call, Wed Dec 23, 2:02 PM");
    }

    #[test]
    fn nothing_is_listening_until_something_starts() {
        assert!(current().is_none() && clock().is_none());
        stop();
    }
}
