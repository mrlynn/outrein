//! "What needs me?", asked from outside the window: `outrein companion`, and
//! so Orbs, where the answer is read out loud.
//!
//! The window knows the most, and writes it down every two seconds. While it is
//! open, that is read here. While it isn't, nobody keeps an eye on the other
//! tools, so they are asked now. One that doesn't answer is named, since
//! "nothing needs you" would be a guess then.

use std::time::Duration;

use super::tools::Tool;
use super::{Work, ask, claude, codex, github, reporters, server};
use crate::error::AppResult;
use crate::{AppState, activity, activity_log};

/// Someone is waiting to hear it.
const PATIENCE: Duration = Duration::from_secs(6);

/// For an app that brought its own copy of this command. There is no Roost
/// then, and "nothing needs you" would be wrong.
pub const BLIND: &str =
    "I can't see that from here. I don't know what your other assistants are doing.";

pub struct Said {
    /// For the person who asked. It names the work that waits.
    pub aloud: String,
    /// For the chat's history, which a model in the cloud may read one day.
    pub kept: String,
    /// For the step in the chat, like in any chat (ask.rs).
    pub note: String,
}

/// Whether a message asks it, when `name` is spoken to. A spoken question
/// often begins with a name, and one that was misheard ends in a comma too:
/// "Look, what needs me?" was said to Rook.
pub fn asks(message: &str, name: Option<&str>, opening: bool) -> bool {
    if ask::asks(message, opening) {
        return true;
    }
    if let Some((called, rest)) = message.split_once(',')
        && called.split_whitespace().count() <= 2
        && ask::asks(rest, opening)
    {
        return true;
    }
    let Some(name) = name.map(str::to_lowercase).filter(|n| !n.is_empty()) else {
        return false;
    };
    let text = message.trim().to_lowercase();
    let text = text.trim_end_matches(|c: char| !c.is_alphanumeric());
    let first = ["hey ", "hi ", "hello ", "ok ", "okay "]
        .iter()
        .find_map(|hey| text.strip_prefix(hey))
        .unwrap_or(text);
    let apart = |rest: &&str| !rest.starts_with(char::is_alphanumeric);
    first
        .strip_prefix(&*name)
        .filter(apart)
        .or_else(|| text.strip_suffix(&*name))
        .is_some_and(|rest| ask::asks(rest, opening))
}

pub async fn answer(state: &AppState) -> AppResult<Said> {
    let open = activity::window_is_open(&state.data_dir);
    let missed = look(state, open).await;
    let now = chrono::Utc::now().timestamp_millis();
    let said = ask::answer(&work(state, open, now)?, None, now);
    Ok(say(said, &missed))
}

fn say(said: ask::Answer, missed: &[&str]) -> Said {
    let mut kept = said.text;
    let mut aloud = [kept.as_str(), &said.names]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let mut note = said.note;
    if !missed.is_empty() {
        let why = format!("I couldn't check {} just now.", missed.join(" or "));
        for text in [&mut kept, &mut aloud] {
            *text = format!("{text} {why}");
        }
        note = format!("{note}\nNot checked: {}.", missed.join(", "));
    }
    Said { aloud, kept, note }
}

/// Asks the tools that the window doesn't ask for us, and returns the ones
/// that didn't answer.
async fn look(state: &AppState, open: bool) -> Vec<&'static str> {
    let (claude, codex, github) = {
        let conn = state.db.lock().unwrap();
        (
            !open && Tool::Claude.is_on(&conn).unwrap_or(false),
            !open && Tool::Codex.is_on(&conn).unwrap_or(false),
            // The window keeps what GitHub said to itself.
            github::is_on(&conn).unwrap_or(false),
        )
    };
    let (claude, codex, github) = tokio::join!(
        within(claude, ask_claude(state)),
        within(codex, ask_codex(state)),
        within(github, github::look()),
    );
    [
        (claude, Tool::Claude.name()),
        (codex, Tool::Codex.name()),
        (github, github::NAME),
    ]
    .into_iter()
    .filter_map(|(answered, name)| (!answered).then_some(name))
    .collect()
}

/// What isn't turned on has nothing to answer.
async fn within(on: bool, look: impl Future<Output = bool>) -> bool {
    !on || tokio::time::timeout(PATIENCE, look).await.unwrap_or(false)
}

async fn ask_claude(state: &AppState) -> bool {
    let asked = chrono::Utc::now().timestamp_millis();
    let Ok(list) = claude::sessions().await else {
        return false;
    };
    let at = chrono::Utc::now().timestamp_millis();
    let (conn, dir) = (state.db.lock().unwrap(), &state.data_dir);
    reporters::notes(&conn, dir)
        .and_then(|all| claude::keep(&conn, dir, &list, &all, asked, at))
        .is_ok()
}

/// The threads Roost started. What the person started in Codex is in its
/// notes, which are always read.
async fn ask_codex(state: &AppState) -> bool {
    let started = {
        let conn = state.db.lock().unwrap();
        super::start::all(&conn).is_ok_and(|all| all.iter().any(|s| s.codex().is_some()))
    };
    if !started {
        return true;
    }
    let asked = chrono::Utc::now().timestamp_millis();
    let Ok(list) = server::sessions().await else {
        return false;
    };
    let (conn, dir) = (state.db.lock().unwrap(), &state.data_dir);
    reporters::notes(&conn, dir)
        .and_then(|all| codex::keep_started(&conn, dir, &list, &all, asked))
        .is_ok()
}

/// Everything Roost would show. It must not write down Outrein's own jobs:
/// that would end the ones only the window can see.
fn work(state: &AppState, open: bool, now: i64) -> AppResult<Vec<Work>> {
    let mut live = activity::now(state).jobs;
    let conn = state.db.lock().unwrap();
    if open {
        for job in activity_log::open_jobs(&conn)? {
            if !live.iter().any(|j| j.id == job.id) {
                live.push(job);
            }
        }
    }
    let mut work = super::outrein(&conn, &live, now)?;
    work.extend(super::others(&conn, &state.data_dir, now, now)?);
    if github::is_on(&conn)? {
        work.extend(github::pulls(&conn)?);
    }
    Ok(work)
}

#[cfg(test)]
mod tests {
    use super::super::notes;
    use super::*;
    use crate::activity::{Kind, State, View};
    use crate::agent::tests::state_for;

    #[test]
    fn a_spoken_question_may_begin_or_end_with_a_name() {
        for yes in [
            "What needs me?",
            "Rook, what needs me?",
            "Hey Rook what needs me",
            "Look, what needs me?",
            "What needs me, Rook?",
            "Pip, what's waiting for me?",
        ] {
            assert!(asks(yes, Some("Rook"), false), "{yes}");
        }
        for no in [
            "Rook, what needs me to restart the server?",
            "Rookery what needs me",
            "If you look at the plan, what needs me?",
            "Rook",
            "",
        ] {
            assert!(!asks(no, Some("Rook"), true), "{no}");
        }
        assert!(!asks("Rook what needs me", None, true));
        assert!(!asks("Rook, what needs my attention?", Some("Rook"), false));
    }

    #[test]
    fn what_could_not_be_checked_is_said() {
        let quiet = say(ask::answer(&[], None, 0), &[]);
        assert_eq!(quiet.aloud, "Nothing needs you right now.");
        let blind = say(ask::answer(&[], None, 0), &["Claude Code", "GitHub"]);
        assert_eq!(
            blind.aloud,
            "Nothing needs you right now. I couldn't check Claude Code or GitHub just now."
        );
        assert!(blind.note.contains("Not checked: Claude Code, GitHub."));
    }

    #[tokio::test]
    async fn what_the_window_is_doing_counts_only_while_it_is_open() {
        let t = notes::tests::Temp::new();
        let mut state = state_for("http://127.0.0.1:9");
        state.data_dir = t.0.clone();
        let mut ask = View::new("chat:c1", Kind::Chat, "Sowing plan");
        ask.state = State::Waiting;
        ask.detail = "SECRET command".into();
        let job = View::new("j1", Kind::Goal, "Water the beds");
        activity_log::sync(&state.db.lock().unwrap(), &[ask, job]).unwrap();

        let shut = answer(&state).await.unwrap();
        assert_eq!(shut.aloud, "Nothing needs you right now.");

        let mark = activity::mark_window(&state.data_dir).unwrap();
        let open = answer(&state).await.unwrap();
        assert_eq!(
            open.aloud,
            "One thing needs you, from Pip. It has waited less than a minute. \
             1 job is going without you, from Pip. Pip asks about “Sowing plan”."
        );
        assert!(!open.kept.contains("Sowing") && open.note.contains("Sowing"));
        assert!(!open.note.contains("SECRET") && !open.aloud.contains("SECRET"));
        // Asking ended nothing that the window is doing.
        let conn = state.db.lock().unwrap();
        assert_eq!(activity_log::open_jobs(&conn).unwrap().len(), 2);
        drop((conn, mark));
        assert!(!activity::window_is_open(&state.data_dir));
    }

    #[tokio::test]
    async fn a_note_of_another_tool_is_read_with_the_window_shut() {
        let t = notes::tests::Temp::new();
        let mut state = state_for("http://127.0.0.1:9");
        state.data_dir = t.0.clone();
        let now = chrono::Utc::now().timestamp_millis();
        notes::Note {
            version: 1,
            from: "robin".into(),
            app: "Robin".into(),
            id: "1".into(),
            folder: String::new(),
            title: "Paint the gate".into(),
            state: notes::State::Waiting,
            needs: "Which green?".into(),
            started: now,
            time: now,
            pid: None,
        }
        .write(&state.data_dir)
        .unwrap();
        let said = answer(&state).await.unwrap();
        assert!(said.aloud.contains("Robin asks about “Paint the gate”."));
        assert!(!said.aloud.contains("green") && !said.kept.contains("gate"));
    }
}
