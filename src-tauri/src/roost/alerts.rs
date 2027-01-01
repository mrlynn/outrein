//! Telling the person, once, that something began to wait for them, and what
//! the menu bar lists from other tools.
//!
//! An alert names the work and never says what it asks, because macOS keeps
//! notifications, and a command or question is kept no longer than the wait.

use std::collections::HashSet;
use std::sync::Mutex;

use rusqlite::Connection;
use serde::Serialize;

use super::{OUTREIN, Stage, Work, github};
use crate::db;
use crate::error::AppResult;

/// Somebody who sits in front of it answers sooner than this.
const GRACE: i64 = 15_000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Alert {
    pub id: String,
    /// Who asks: another tool, one of the person's assistants, or Pip.
    pub from: String,
    pub title: String,
    pub project: Option<String>,
    pub chat_id: Option<String>,
}

fn setting(source: &str) -> String {
    format!("roost_alert:{source}")
}

/// Whether waits of `source` are told. Pull requests aren't unless the person
/// asks for it, because no assistant stands still for them.
pub fn wanted(conn: &Connection, source: &str) -> AppResult<bool> {
    Ok(match db::get_setting(conn, &setting(source))?.as_deref() {
        Some(choice) => choice == "on",
        None => source != github::ID,
    })
}

pub fn want(conn: &Connection, source: &str, on: bool) -> AppResult<()> {
    db::set_setting(conn, &setting(source), if on { "on" } else { "off" })
}

/// Which waits were told. What waited before the app opened isn't news.
pub struct Teller {
    opened: i64,
    told: HashSet<(String, i64)>,
}

impl Teller {
    pub fn new(opened: i64) -> Self {
        Self {
            opened,
            told: HashSet::new(),
        }
    }

    /// The waits to tell about now.
    pub fn due(&mut self, waits: &[Work], now: i64) -> Vec<Alert> {
        let mut here = HashSet::new();
        let mut out = Vec::new();
        for w in waits.iter().filter(|w| w.stage == Stage::Waiting) {
            let Some(since) = w.since.filter(|s| *s >= self.opened) else {
                continue;
            };
            let key = (w.id.clone(), since);
            if !self.told.contains(&key) {
                if now - since < GRACE {
                    continue;
                }
                out.push(Alert {
                    id: w.id.clone(),
                    from: match (&w.app, &w.who) {
                        (Some(app), _) => app.clone(),
                        (None, Some(who)) => who.name.clone(),
                        (None, None) => "Pip".into(),
                    },
                    title: w.title.clone(),
                    project: w.project_name.clone(),
                    chat_id: w.chat_id.clone(),
                });
            }
            here.insert(key);
        }
        // The rest is over, and needs no remembering.
        self.told = here;
        out
    }
}

/// A session of another tool that waits, as the menu bar lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Elsewhere {
    pub title: String,
    pub app: String,
    /// Source and session, when its window can be brought forward.
    pub go_to: Option<(String, String)>,
}

static ELSEWHERE: Mutex<Vec<Elsewhere>> = Mutex::new(Vec::new());

/// What waits in other tools, as last looked up.
pub fn elsewhere() -> Vec<Elsewhere> {
    ELSEWHERE.lock().unwrap().clone()
}

/// Pull requests are left out: they can wait for days, and Pip in the menu bar
/// would never look calm.
fn sessions(waits: &[Work]) -> Vec<Elsewhere> {
    waits
        .iter()
        .filter(|w| w.stage == Stage::Waiting && w.source != OUTREIN && w.source != github::ID)
        .map(|w| Elsewhere {
            title: w.title.clone(),
            app: w.app.clone().unwrap_or_else(|| w.source.clone()),
            go_to: match (&w.action, &w.session) {
                (Some(a), Some(s)) if a == "goTo" => Some((w.source.clone(), s.clone())),
                _ => None,
            },
        })
        .collect()
}

/// Keeps what the menu bar lists. True when that changed.
pub fn keep(waits: &[Work]) -> bool {
    let found = sessions(waits);
    let mut last = ELSEWHERE.lock().unwrap();
    let changed = *last != found;
    *last = found;
    changed
}

#[cfg(test)]
mod tests {
    use super::super::blank;
    use super::*;

    fn wait(id: &str, source: &str, since: i64) -> Work {
        Work {
            source: source.into(),
            app: Some("Robin".into()),
            detail: "PRIVATE".into(),
            since: Some(since),
            session: Some(id.into()),
            action: Some("goTo".into()),
            ..blank(id.into(), "outside".into(), "Seeds".into(), Stage::Waiting)
        }
    }

    #[test]
    fn each_wait_is_told_once_and_not_what_it_asks() {
        let mut t = Teller::new(1_000);
        let first = [wait("a", "robin", 2_000)];
        assert!(t.due(&first, 2_000 + GRACE - 1).is_empty());
        let told = t.due(&first, 2_000 + GRACE);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].from, "Robin");
        assert!(!serde_json::to_string(&told).unwrap().contains("PRIVATE"));
        assert!(t.due(&first, 90_000).is_empty());
        // Another question in the same work is another wait.
        let next = [wait("a", "robin", 95_000)];
        assert_eq!(t.due(&next, 95_000 + GRACE).len(), 1);
    }

    #[test]
    fn a_wait_from_before_the_app_opened_is_not_news() {
        let mut t = Teller::new(1_000);
        assert!(t.due(&[wait("a", "robin", 999)], 900_000).is_empty());
        let mut timeless = wait("b", "robin", 0);
        timeless.since = None;
        assert!(t.due(&[timeless], 900_000).is_empty());
    }

    #[test]
    fn pull_requests_are_quiet_until_asked_for_and_the_rest_until_turned_off() {
        let conn = db::open_in_memory().unwrap();
        assert!(wanted(&conn, "robin").unwrap());
        assert!(!wanted(&conn, github::ID).unwrap());
        want(&conn, "robin", false).unwrap();
        want(&conn, github::ID, true).unwrap();
        assert!(!wanted(&conn, "robin").unwrap());
        assert!(wanted(&conn, github::ID).unwrap());
    }

    #[test]
    fn the_menu_lists_sessions_of_other_tools_only() {
        let mut own = wait("o", OUTREIN, 1);
        own.app = None;
        let all = [
            wait("a", "robin", 1),
            wait("g", github::ID, 1),
            own,
            Work {
                action: None,
                ..wait("b", "wren", 1)
            },
        ];
        let listed = sessions(&all);
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].go_to, Some(("robin".into(), "a".into())));
        assert_eq!(listed[1].go_to, None);
    }
}
