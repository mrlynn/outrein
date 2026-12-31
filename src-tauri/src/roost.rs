//! Roost: one list of today's work and of what waits for the person.
//!
//! Every source gives its work in the same shape, [`Work`], so the screen
//! doesn't have to know where it came from. Outrein's own work is the first
//! source. It comes from the live jobs (activity.rs) and the finished ones
//! (activity_log.rs), and this adds who did it and for which project.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::activity::{State, View};
use crate::activity_log::{self, Need, Record};
use crate::error::AppResult;

const OUTREIN: &str = "outrein";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Working,
    /// It can't go on until the person answers.
    Waiting,
    Finished,
    /// The person or a quit ended it early.
    Stopped,
    Failed,
}

/// The assistant that did the work. Work without one is Pip's.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Who {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub look: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Work {
    pub id: String,
    /// The app it comes from.
    pub source: &'static str,
    pub who: Option<Who>,
    pub kind: String,
    pub title: String,
    /// What it is on, what it asks, or how it ended.
    pub detail: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub chat_id: Option<String>,
    pub stage: Stage,
    /// Unix milliseconds, like the other times. Empty when nobody knows.
    pub started_at: Option<i64>,
    /// When it began to wait.
    pub since: Option<i64>,
    pub ended_at: Option<i64>,
    /// How a wait is answered here: `allow`, `approve`, `resume` or `open`.
    pub action: Option<String>,
    pub ask_id: Option<String>,
    pub recipe_run_id: Option<String>,
    pub terminal: bool,
}

/// Who and which project a chat belongs to.
#[derive(Clone, Default)]
struct Place {
    who: Option<Who>,
    project: Option<String>,
}

struct Lookup<'a> {
    conn: &'a Connection,
    chats: HashMap<String, Place>,
    projects: HashMap<String, Option<String>>,
}

impl Lookup<'_> {
    fn chat(&mut self, id: &str) -> AppResult<Place> {
        if let Some(p) = self.chats.get(id) {
            return Ok(p.clone());
        }
        let found = self
            .conn
            .query_row(
                "SELECT c.project_id, p.id, p.name, p.icon, p.look FROM conversations c
                 LEFT JOIN profiles p ON p.id = c.profile_id WHERE c.id = ?1",
                params![id],
                |r| {
                    let who = match r.get::<_, Option<String>>(1)? {
                        Some(id) => Some(Who {
                            id,
                            name: r.get(2)?,
                            icon: r.get(3)?,
                            look: r.get(4)?,
                        }),
                        None => None,
                    };
                    Ok(Place {
                        who,
                        project: r.get(0)?,
                    })
                },
            )
            .optional()?
            .unwrap_or_default();
        self.chats.insert(id.into(), found.clone());
        Ok(found)
    }

    fn project(&mut self, id: &str) -> AppResult<Option<String>> {
        if let Some(name) = self.projects.get(id) {
            return Ok(name.clone());
        }
        let name: Option<String> = self
            .conn
            .query_row(
                "SELECT name FROM projects WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        self.projects.insert(id.into(), name.clone());
        Ok(name)
    }

    /// Fills in who did it and the project's name. A project that is gone
    /// leaves the work without one.
    fn place(&mut self, mut w: Work) -> AppResult<Work> {
        if let Some(chat) = &w.chat_id {
            let place = self.chat(chat)?;
            w.who = place.who;
            w.project_id = w.project_id.or(place.project);
        }
        if let Some(id) = &w.project_id {
            w.project_name = self.project(id)?;
            if w.project_name.is_none() {
                w.project_id = None;
            }
        }
        Ok(w)
    }
}

fn blank(id: String, kind: String, title: String, stage: Stage) -> Work {
    Work {
        id,
        source: OUTREIN,
        who: None,
        kind,
        title,
        detail: String::new(),
        project_id: None,
        project_name: None,
        chat_id: None,
        stage,
        started_at: None,
        since: None,
        ended_at: None,
        action: None,
        ask_id: None,
        recipe_run_id: None,
        terminal: false,
    }
}

fn waiting(n: Need, live: &[View], waits: &HashMap<String, i64>) -> Work {
    let job = live.iter().find(|j| j.id == n.id);
    Work {
        detail: n.detail,
        project_id: n.project_id,
        chat_id: n.chat_id,
        started_at: job.and_then(|j| j.started_at),
        since: n.since.or_else(|| waits.get(&n.id).copied()),
        action: Some(n.action),
        ask_id: n.ask_id,
        recipe_run_id: n.recipe_run_id,
        terminal: job.is_some_and(|j| j.terminal),
        ..blank(n.id, n.kind, n.title, Stage::Waiting)
    }
}

fn working(j: &View) -> Work {
    Work {
        detail: j.detail.clone(),
        project_id: j.project_id.clone(),
        chat_id: j.chat_id.clone(),
        started_at: j.started_at,
        terminal: j.terminal,
        ..blank(
            j.id.clone(),
            activity_log::kind_name(j.kind),
            j.title.clone(),
            Stage::Working,
        )
    }
}

fn ended(r: Record) -> Work {
    let stage = match r.outcome.as_str() {
        "failed" => Stage::Failed,
        "stopped" | "interrupted" => Stage::Stopped,
        _ => Stage::Finished,
    };
    Work {
        detail: if r.reason.is_empty() {
            r.summary
        } else {
            r.reason
        },
        project_id: r.project_id,
        chat_id: r.chat_id,
        started_at: Some(r.started_at),
        ended_at: r.ended_at,
        terminal: r.terminal,
        ..blank(r.id, r.kind, r.title, stage)
    }
}

/// Outrein's own work: what waits, what is going, and what ended since
/// `day_start`. Call [`activity_log::sync`] with the same jobs first.
pub fn outrein(conn: &Connection, live: &[View], day_start: i64) -> AppResult<Vec<Work>> {
    let waits = activity_log::waits(conn)?;
    let mut needs = activity_log::needs_from_live(live);
    needs.extend(activity_log::extra_needs(conn, live)?);
    let mut look = Lookup {
        conn,
        chats: HashMap::new(),
        projects: HashMap::new(),
    };
    needs
        .into_iter()
        .map(|n| waiting(n, live, &waits))
        .chain(
            live.iter()
                .filter(|j| j.state != State::Waiting)
                .map(working),
        )
        .chain(
            activity_log::done_since(conn, day_start)?
                .into_iter()
                .map(ended),
        )
        .map(|w| look.place(w))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity::Kind;
    use crate::db;

    fn chat(id: &str, title: &str, state: State) -> View {
        let mut v = View::new(format!("chat:{id}"), Kind::Chat, title);
        v.chat_id = Some(id.into());
        v.started_at = Some(1_000);
        v.state = state;
        v
    }

    /// A project "Garden", an assistant "Wren", and Wren's chat `c1` in it.
    fn garden() -> Connection {
        let conn = db::open_in_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, created_at, updated_at) VALUES ('p1', 'Garden', '', '');
             INSERT INTO profiles (id, name, system_prompt, use_tools, look, created_at)
                VALUES ('w', 'Wren', '', 1, 'reader', '');
             INSERT INTO conversations (id, title, project_id, profile_id, created_at, updated_at)
                VALUES ('c1', 'Sowing plan', 'p1', 'w', '', ''), ('c2', 'Loose', NULL, NULL, '', '');",
        )
        .unwrap();
        conn
    }

    #[test]
    fn work_says_who_did_it_and_for_which_project() {
        let conn = garden();
        let mut ask = chat("c1", "Sowing plan", State::Waiting);
        ask.ask_id = Some("call-1".into());
        ask.detail = "Run npm test".into();
        let live = [ask, chat("c2", "Loose", State::Running)];
        activity_log::sync(&conn, &live).unwrap();
        let all = outrein(&conn, &live, 0).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].stage, Stage::Waiting);
        assert_eq!(all[0].who.as_ref().unwrap().name, "Wren");
        assert_eq!(all[0].project_name.as_deref(), Some("Garden"));
        assert_eq!(all[0].action.as_deref(), Some("allow"));
        assert_eq!(all[0].started_at, Some(1_000));
        assert!(all[0].since.is_some());
        assert_eq!(all[1].stage, Stage::Working);
        assert!(all[1].who.is_none() && all[1].project_name.is_none());
    }

    #[test]
    fn finished_work_is_only_todays_and_says_how_it_ended() {
        let conn = garden();
        for id in ["c1", "c2"] {
            activity_log::sync(&conn, &[chat(id, id, State::Running)]).unwrap();
        }
        activity_log::sync(&conn, &[]).unwrap();
        activity_log::note_failure(&conn, "chat:c2", "The disk is full.").unwrap();
        conn.execute(
            "UPDATE activity_log SET ended_at = 10 WHERE id = 'chat:c1'",
            [],
        )
        .unwrap();
        let today = outrein(&conn, &[], 11).unwrap();
        assert_eq!(today.len(), 1);
        assert_eq!(today[0].stage, Stage::Failed);
        assert_eq!(today[0].detail, "The disk is full.");
        let both = outrein(&conn, &[], 10).unwrap();
        assert_eq!(both[1].project_name.as_deref(), Some("Garden"));
    }

    #[test]
    fn a_project_that_is_gone_leaves_the_work_without_one() {
        let conn = garden();
        let mut job = View::new("m1", Kind::Measure, "Measuring");
        job.project_id = Some("gone".into());
        let all = outrein(&conn, &[job], 0).unwrap();
        assert_eq!((&all[0].project_id, &all[0].project_name), (&None, &None));
    }
}
