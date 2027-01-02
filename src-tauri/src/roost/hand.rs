//! Handing a card to an assistant that works in the cloud. Roost gives the
//! person the words and opens the assistant's page. They send it there, so
//! nothing starts from here, and nothing in the cloud can reach this Mac.
//!
//! What is kept is only who got a card and when, in the card's history
//! (`store.rs`). It is over when something of the work appears on GitHub.

use rusqlite::Connection;
use serde::Serialize;

use super::board::{Card, Column};
use super::{Project, github, repository, store};
use crate::db;
use crate::error::{AppError, AppResult};

/// Who can get a card.
const TO: [&str; 3] = ["claude", "chatgpt", "grok-bot"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Handed {
    pub to: String,
    pub at: i64,
}

/// One that the person can turn on under Connections.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice {
    pub id: &'static str,
    pub on: bool,
}

fn setting(id: &str) -> String {
    format!("roost_hand:{id}")
}

fn known(id: &str) -> AppResult<()> {
    if TO.contains(&id) {
        return Ok(());
    }
    Err(AppError::Other("Roost doesn't know that assistant.".into()))
}

/// Off until the person turns it on, because a card's words leave the Mac.
fn is_on(conn: &Connection, id: &str) -> AppResult<bool> {
    Ok(db::get_setting(conn, &setting(id))?.as_deref() == Some("on"))
}

pub fn choices(conn: &Connection) -> AppResult<Vec<Choice>> {
    let all = TO.into_iter();
    all.map(|id| {
        let on = is_on(conn, id)?;
        Ok(Choice { id, on })
    })
    .collect()
}

pub fn choose(conn: &Connection, id: &str, on: bool) -> AppResult<()> {
    known(id)?;
    db::set_setting(conn, &setting(id), if on { "on" } else { "off" })
}

/// Who can get a card now. Without GitHub, Roost would never hear of the work.
pub(super) fn ready(conn: &Connection) -> AppResult<Vec<String>> {
    if !github::is_on(conn)? {
        return Ok(Vec::new());
    }
    let on = choices(conn)?.into_iter().filter(|c| c.on);
    Ok(on.map(|c| c.id.to_string()).collect())
}

/// Says where each card's work would go and who got it. A handover is over once
/// something of it can be seen, so that it doesn't come back later.
pub(super) fn mark(conn: &Connection, cards: &mut [Card], projects: &[Project]) -> AppResult<()> {
    let handed = store::handovers(conn)?;
    for c in cards {
        c.repo = repo(c, projects);
        let Some((_, to, at)) = handed.iter().find(|(card, _, _)| *card == c.id) else {
            continue;
        };
        if c.pulls.is_empty() && c.branches.is_empty() && c.column != Column::Done {
            c.handed = Some(Handed {
                to: to.clone(),
                at: *at,
            });
        } else {
            store::end_handover(conn, &c.id, chrono::Utc::now().timestamp_millis())?;
        }
    }
    Ok(())
}

/// `owner/name` on GitHub.
fn repo(c: &Card, projects: &[Project]) -> Option<String> {
    if c.kind == "issue" {
        let (repo, _) = c
            .link
            .as_deref()?
            .strip_prefix("https://github.com/")?
            .split_once("/issues/")?;
        return Some(repo.into());
    }
    let (_, _, folder) = projects
        .iter()
        .find(|(id, _, _)| c.project_id.as_ref() == Some(id))?;
    let (_, origin) = repository(folder)?;
    Some(origin.strip_prefix("github.com/")?.into())
}

/// Writes down that the person took a card's words to an assistant.
pub fn hand(conn: &Connection, c: &Card, to: &str) -> AppResult<()> {
    known(to)?;
    let no = |why: &str| Err(AppError::Other(why.into()));
    if !ready(conn)?.iter().any(|id| id == to) {
        return no("Turn it on under Connections first, and GitHub too.");
    }
    // Anyone can write an issue, and an assistant would follow it.
    if !c.mine || !matches!(c.kind.as_str(), "issue" | "own") {
        return no("You can hand over only your own cards and issues you wrote.");
    }
    if c.handed.is_some()
        || !c.work.is_empty()
        || !matches!(c.column, Column::Ideas | Column::Ready)
    {
        return no("Somebody is on this card already.");
    }
    if c.repo.is_none() {
        return no("The card needs a project whose repository is on GitHub.");
    }
    store::hand_over(conn, &c.id, to, chrono::Utc::now().timestamp_millis())
}

#[cfg(test)]
mod tests {
    use super::super::branches::CardBranch;
    use super::*;

    fn card() -> Card {
        Card {
            id: "me/garden#12".into(),
            column: Column::Ready,
            kind: "issue".into(),
            title: "Sort seeds".into(),
            note: String::new(),
            mine: true,
            number: Some(12),
            link: Some("https://github.com/Me/Garden/issues/12".into()),
            project_id: None,
            project_name: None,
            pulls: Vec::new(),
            branches: Vec::new(),
            work: Vec::new(),
            by: Vec::new(),
            started: None,
            repo: None,
            handed: None,
            ended: None,
        }
    }

    fn marked(conn: &Connection, c: Card) -> Card {
        let mut all = [c];
        mark(conn, &mut all, &[]).unwrap();
        let [c] = all;
        c
    }

    fn on(conn: &Connection) {
        github::choose(conn, true).unwrap();
        choose(conn, "claude", true).unwrap();
    }

    #[test]
    fn a_handover_lasts_until_the_work_shows_and_doesnt_come_back() {
        let conn = db::open_in_memory().unwrap();
        on(&conn);
        let c = marked(&conn, card());
        assert_eq!(c.repo.as_deref(), Some("Me/Garden"));
        hand(&conn, &c, "claude").unwrap();
        let c = marked(&conn, card());
        assert_eq!(c.handed.as_ref().unwrap().to, "claude");
        // Not to two at once.
        assert!(hand(&conn, &c, "claude").is_err());
        let mut pushed = card();
        pushed.column = Column::Working;
        pushed.branches.push(CardBranch {
            repo: "Me/Garden".into(),
            base: "main".into(),
            name: "claude/12-sort-seeds".into(),
            at: 1,
        });
        assert_eq!(marked(&conn, pushed).handed, None);
        assert_eq!(marked(&conn, card()).handed, None);
        // It can be handed over again, and taken back.
        hand(&conn, &marked(&conn, card()), "claude").unwrap();
        assert!(marked(&conn, card()).handed.is_some());
        store::end_handover(&conn, "me/garden#12", 5).unwrap();
        assert_eq!(marked(&conn, card()).handed, None);
        // The history keeps all of it.
        let task = store::legacy_task(&conn, "me/garden#12").unwrap().unwrap();
        let kinds: Vec<String> = store::history(&conn, &task.id, 0, 100)
            .unwrap()
            .into_iter()
            .map(|h| h.kind)
            .collect();
        let pair = ["handedOver", "handoverEnded"];
        assert_eq!(kinds, [pair, pair].concat());
    }

    #[test]
    fn only_a_free_card_of_the_persons_own_goes_to_one_that_is_on() {
        let conn = db::open_in_memory().unwrap();
        let good = marked(&conn, card());
        assert!(hand(&conn, &good, "claude").is_err());
        choose(&conn, "claude", true).unwrap();
        // GitHub isn't shown yet.
        assert!(hand(&conn, &good, "claude").is_err());
        on(&conn);
        assert_eq!(ready(&conn).unwrap(), ["claude"]);
        assert!(hand(&conn, &good, "chatgpt").is_err());
        assert!(hand(&conn, &good, "somebody").is_err());
        assert!(choose(&conn, "somebody", true).is_err());
        let bad = |change: &dyn Fn(&mut Card)| {
            let mut c = good.clone();
            change(&mut c);
            hand(&conn, &c, "claude").unwrap_err().to_string()
        };
        assert!(bad(&|c| c.mine = false).contains("issues you wrote"));
        assert!(bad(&|c| c.kind = "pullRequest".into()).contains("issues you wrote"));
        assert!(bad(&|c| c.column = Column::Working).contains("already"));
        assert!(bad(&|c| c.repo = None).contains("GitHub"));
        hand(&conn, &good, "claude").unwrap();
    }
}
