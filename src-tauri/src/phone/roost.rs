//! Roost on a phone: the board to look at, cards to line up, and the commands
//! that Claude Code and Codex ask about to answer.
//!
//! A phone answers only while the person lets it, with a switch of its own on
//! the Mac (docs/roost.md). It says yes or no to one question that it was
//! shown, and the answer then goes the same way as a click in Roost. Nothing
//! here can start an assistant.

use std::cmp::Reverse;

use outrein_phone_link::{
    Bird, CARDS, Command, Counts, Doing, Glance, Last, Needs, Proof, PullRequest, Roost, Stage,
};

use super::view::folder;
use serde::{Deserialize, Serialize};

use super::{hub, serve};
use crate::AppState;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::roost::board::{self, Board, By, Card, CardPull, Column};
use crate::roost::{self as mac, Work, answer, github};

/// A longer note is read on the Mac.
const NOTE: usize = 2_000;

/// When today began here, in Unix milliseconds.
fn midnight() -> i64 {
    let day = chrono::Local::now()
        .date_naive()
        .and_time(chrono::NaiveTime::MIN);
    day.and_local_timezone(chrono::Local)
        .earliest()
        .unwrap_or_else(chrono::Local::now)
        .timestamp_millis()
}

/// The line on the first screen, about everybody but Outrein itself.
pub fn glance(state: &AppState) -> AppResult<Glance> {
    let work = crate::all_work(state, midnight())?;
    let hidden = board::hidden_projects(&state.db.lock().unwrap())?;
    Ok(in_short(&work, &hidden))
}

fn in_short(work: &[Work], hidden: &[String]) -> Glance {
    let mut out = Glance::default();
    for w in work.iter().filter(|w| !is_in(&w.project_id, hidden)) {
        match (w.app.as_ref(), w.stage) {
            (_, mac::Stage::Waiting) if w.source == github::ID => out.pulls += 1,
            _ if w.source == github::ID => {}
            (Some(app), mac::Stage::Waiting) => out.waiting.push(app.clone()),
            (Some(app), mac::Stage::Working) => out.working.push(app.clone()),
            _ => {}
        }
    }
    out.waiting.sort();
    out.working.sort();
    out
}

fn is_in(project: &Option<String>, hidden: &[String]) -> bool {
    project.as_ref().is_some_and(|p| hidden.contains(p))
}

/// The board, looked at now. GitHub and the assistants are asked as often as
/// when Roost is open on the Mac.
pub fn board(state: &AppState) -> AppResult<Roost> {
    mac::tools::watched();
    board::watched();
    let may = answers(state)?.on;
    Ok(shown(&crate::board_now(state, midnight())?, may))
}

// ---- Answering ----

const SETTING: &str = "roost_phone_answers";
/// Answers that the Mac lists.
const LISTED: usize = 20;

/// Whether phones may answer Claude Code and Codex, and what they answered.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Answers {
    pub on: bool,
    /// The newest first.
    pub said: Vec<Said>,
}

/// One answer. What was asked isn't kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Said {
    /// Unix milliseconds.
    pub at: i64,
    pub phone: String,
    /// The assistant and the title of its card or session.
    pub who: String,
    pub title: String,
    pub yes: bool,
    /// False when the Mac can't tell whether the answer arrived.
    pub arrived: bool,
}

pub fn answers(state: &AppState) -> AppResult<Answers> {
    let saved = db::get_setting(&state.db.lock().unwrap(), SETTING)?;
    Ok(saved
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default())
}

fn change(state: &AppState, f: impl FnOnce(&mut Answers)) -> AppResult<()> {
    let conn = state.db.lock().unwrap();
    let mut all: Answers = db::get_setting(&conn, SETTING)?
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    f(&mut all);
    let text = serde_json::to_string(&all).map_err(|e| AppError::Other(e.to_string()))?;
    db::set_setting(&conn, SETTING, &text)
}

/// Lets phones answer, or stops that.
pub fn let_answer(state: &AppState, on: bool) -> AppResult<()> {
    change(state, |a| a.on = on)
}

/// Who asks question `id`, and on which card, if a phone is shown it.
fn asker(b: &Board, id: &str) -> Option<(String, String)> {
    let hidden = hidden(b);
    let cards = b.cards.iter().filter(|c| !is_in(&c.project_id, &hidden));
    let mut all = cards.flat_map(|c| c.work.iter().map(move |w| (c, w)));
    let (c, w) = all.find(|(_, w)| w.ask.as_ref().is_some_and(|a| a.id == id))?;
    Some((name(w), c.title.clone()))
}

/// Passes on the yes or no of the phone with this key, to the one question
/// that `id` names.
pub async fn answer(
    host: &serve::AnyHost,
    key: &str,
    phone: &str,
    id: String,
    yes: bool,
) -> Result<(), String> {
    let asked = id.clone();
    let asks = serve::on_host(host, move |h| {
        let board = crate::board_now(h.state(), midnight())?;
        AppResult::Ok(asker(&board, &asked))
    });
    let asks = asks.await.ok_or("Something went wrong.")?;
    let asks = asks.map_err(|e| e.to_string())?;
    // Looked at last, so that turning it off or removing the phone counts.
    let state = host.state();
    if !answers(state).map_err(|e| e.to_string())?.on || !serve::knows(state, key) {
        return Err("Your Mac doesn’t let this phone answer that. You can turn it on there, in Roost under Connections.".into());
    }
    let (who, title) = asks.ok_or(answer::GONE)?;
    let passed = crate::pass_answer(state, &id, yes).await;
    if !matches!(&passed, Err(e) if e == answer::GONE || e == answer::JUST_CAME) {
        let said = Said {
            at: chrono::Utc::now().timestamp_millis(),
            phone: phone.into(),
            who,
            title,
            yes,
            arrived: passed.is_ok(),
        };
        let kept = change(state, |a| {
            a.said.insert(0, said);
            a.said.truncate(LISTED);
        });
        if let Err(e) = kept {
            eprintln!("phones: an answer isn't listed: {e}");
        }
    }
    let tool = passed?;
    let host = host.clone();
    tokio::spawn(async move {
        crate::look_after_answer(host.state(), tool).await;
        hub::changed();
    });
    Ok(())
}

/// Moves a card between Ideas and Ready.
pub fn ready(state: &AppState, card: &str, ready: bool) -> AppResult<()> {
    let now = crate::board_now(state, midnight())?;
    if !now.cards.iter().any(|c| c.id == card && movable(c)) {
        return Err(AppError::Other(
            "That card can’t be moved any more. Somebody may have begun it.".into(),
        ));
    }
    board::set_ready(&state.db.lock().unwrap(), card, ready)
}

fn movable(c: &Card) -> bool {
    matches!(c.kind.as_str(), "issue" | "own") && matches!(c.column, Column::Ideas | Column::Ready)
}

fn stage(c: Column) -> Stage {
    match c {
        Column::Ideas => Stage::Ideas,
        Column::Ready => Stage::Ready,
        Column::Working => Stage::Working,
        Column::Checking => Stage::Checking,
        Column::Done => Stage::Done,
    }
}

fn hidden(b: &Board) -> Vec<String> {
    let hidden = b.projects.iter().filter(|p| p.hidden);
    hidden.map(|p| p.id.clone()).collect()
}

/// `may` says whether phones may answer.
fn shown(b: &Board, may: bool) -> Roost {
    let hidden = hidden(b);
    let (away, mut cards): (Vec<_>, Vec<_>) = b
        .cards
        .iter()
        .map(|c| (is_in(&c.project_id, &hidden), card(c, may)))
        .partition(|(hidden, _)| *hidden);
    // The longest wait first, then what goes on. The rest stays as it came.
    cards.sort_by_key(|(_, c)| match &c.needs {
        Some(n) => (0, n.since.unwrap_or(i64::MAX)),
        None => (if c.doing.is_empty() { 2 } else { 1 }, 0),
    });
    let mut counts = Counts::default();
    cards.retain(|(_, c)| {
        let n = match c.stage {
            Stage::Ideas => &mut counts.ideas,
            Stage::Ready => &mut counts.ready,
            Stage::Working => &mut counts.working,
            Stage::Checking => &mut counts.checking,
            Stage::Done => &mut counts.done,
        };
        *n += 1;
        *n <= CARDS
    });
    Roost {
        github: b.github.clone(),
        counts,
        hidden: away.iter().filter(|(_, c)| c.needs.is_some()).count(),
        cards: cards.into_iter().map(|(_, c)| c).collect(),
    }
}

fn card(c: &Card, may: bool) -> outrein_phone_link::Card {
    let mut note: String = c.note.chars().take(NOTE).collect();
    if note.len() < c.note.len() {
        note.push('…');
    }
    let kind = match c.kind.as_str() {
        "issue" => "Issue",
        "pullRequest" => "Pull request",
        _ => "Card",
    };
    let number = c.number.map(|n| format!("{kind} {n}"));
    let place = c.project_name.iter().cloned().chain(number);
    outrein_phone_link::Card {
        id: c.id.clone(),
        stage: stage(c.column),
        title: c.title.clone(),
        note,
        place: place.collect::<Vec<_>>().join(" · "),
        link: c.link.clone(),
        movable: movable(c),
        who: who(c),
        needs: needs(c, may),
        doing: doing(c),
        pulls: c.pulls.iter().map(pull).collect(),
        last: last(c),
    }
}

fn name(w: &Work) -> String {
    let own = || w.who.as_ref().map(|p| p.name.clone());
    w.app.clone().or_else(own).unwrap_or_else(|| "Pip".into())
}

/// Those at work on it, then those its commits name.
fn who(c: &Card) -> Vec<Bird> {
    let at_work = c.work.iter().map(|w| Bird {
        name: name(w),
        app: w.app.clone(),
        look: w.who.as_ref().and_then(|p| p.look.clone()),
        icon: w.who.as_ref().and_then(|p| p.icon.clone()),
    });
    let named = c.by.iter().map(|By { app, .. }| Bird {
        name: app.clone(),
        app: Some(app.clone()),
        look: None,
        icon: None,
    });
    let mut out: Vec<Bird> = Vec::new();
    for bird in at_work.chain(named) {
        if !out.iter().any(|o| o.name == bird.name) {
            out.push(bird);
        }
    }
    out
}

/// A session that waits comes before a pull request that does.
fn needs(c: &Card, may: bool) -> Option<Needs> {
    if let Some(w) = c.work.iter().find(|w| w.stage == mac::Stage::Waiting) {
        let command = w.ask.as_ref().map(|a| Command {
            text: a.command.clone(),
            folder: folder(&a.folder),
            reason: a.reason.clone(),
            outside: a.outside,
            ask: may.then(|| a.id.clone()),
        });
        return Some(Needs {
            text: match &command {
                Some(_) => format!("{} wants to run this command", name(w)),
                None => w.detail.clone(),
            },
            since: w.since,
            command,
            chat: w.chat_id.clone().filter(|_| w.app.is_none()),
            link: w.link.clone(),
        });
    }
    let asked = c.pulls.iter().find(|p| p.waiting && p.asks.is_some());
    let p = asked.or_else(|| c.pulls.iter().find(|p| p.waiting))?;
    Some(Needs {
        text: match &p.asks {
            Some(a) if !a.text.is_empty() => a.text.clone(),
            _ => p.detail.clone(),
        },
        since: p.since,
        command: None,
        chat: None,
        link: Some(p.asks.as_ref().map_or(&p.link, |a| &a.link).clone()),
    })
}

/// The job is known only of a session that Roost started.
fn doing(c: &Card) -> Vec<Doing> {
    let live = c.work.iter().filter(|w| w.stage == mac::Stage::Working);
    live.map(|w| {
        let started = c.started.as_ref().filter(|s| {
            let session = w.session.as_deref();
            session.is_some_and(|id| s.made(&w.source, id))
        });
        let job = match started.map(|s| s.job.as_str()) {
            Some("build") => "building",
            Some("test") => "testing",
            Some("review") => "reviewing",
            Some("fix") => "fixing what was found",
            _ => "at work",
        };
        Doing {
            text: format!("{} is {job}", name(w)),
            step: w.step.as_ref().map_or(&w.detail, |s| &s.text).clone(),
            at: w.step.as_ref().map(|s| s.at).or(w.started_at),
        }
    })
    .collect()
}

fn pull(p: &CardPull) -> PullRequest {
    let proof = |job: &str| {
        let all = || p.proofs.iter().rev().filter(|r| r.job == job);
        let r = all().find(|r| r.current).or_else(|| all().next())?;
        Some(match (r.current, r.pass) {
            (false, _) => Proof::Old,
            (true, true) => Proof::Good,
            (true, false) => Proof::Bad,
        })
    };
    PullRequest {
        number: p.number,
        link: p.link.clone(),
        text: p.detail.clone(),
        test: proof("test"),
        review: proof("review"),
    }
}

fn last(c: &Card) -> Option<Last> {
    let mut all: Vec<(i64, String)> = Vec::new();
    let mut add = |at: Option<i64>, text: String| all.extend(at.map(|at| (at, text)));
    for w in c.work.iter().filter(|w| w.stage == mac::Stage::Unheard) {
        add(w.ended_at, format!("{} was last heard", name(w)));
    }
    for p in &c.pulls {
        add(p.pushed, "Last commit".into());
        for r in &p.proofs {
            let did = if r.job == "test" {
                "Tested"
            } else {
                "Reviewed"
            };
            add(r.at, did.into());
        }
    }
    add(c.branches.iter().map(|b| b.at).max(), "Last commit".into());
    add(c.handed.as_ref().map(|h| h.at), "Handed over".into());
    add(c.ended, "Finished".into());
    all.sort_by_key(|(at, _)| Reverse(*at));
    all.into_iter().next().map(|(at, text)| Last { text, at })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roost::board::Place;

    fn work(app: Option<&str>, stage: mac::Stage) -> Work {
        let mut w = mac::blank("w".into(), "outside".into(), "Session".into(), stage);
        w.app = app.map(Into::into);
        if app.is_some() {
            w.source = "claude-code".into();
        }
        w
    }

    fn card_of(id: &str, column: Column, work: Vec<Work>) -> Card {
        Card {
            id: id.into(),
            column,
            kind: "issue".into(),
            title: format!("Card {id}"),
            note: String::new(),
            mine: true,
            number: Some(12),
            link: None,
            project_id: Some("g".into()),
            project_name: Some("Garden".into()),
            pulls: Vec::new(),
            branches: Vec::new(),
            work,
            by: vec![By {
                source: "claude-code".into(),
                app: "Claude Code".into(),
            }],
            started: None,
            repo: None,
            handed: None,
            ended: None,
        }
    }

    fn board_of(cards: Vec<Card>, hidden: bool) -> Board {
        Board {
            github: "on".into(),
            cards,
            crew: Vec::new(),
            choices: Vec::new(),
            projects: vec![Place {
                id: "g".into(),
                name: "Garden".into(),
                hidden,
            }],
            can_start: Vec::new(),
            can_hand: Vec::new(),
            branches: Vec::new(),
        }
    }

    fn waits() -> Work {
        let mut w = work(Some("Claude Code"), mac::Stage::Waiting);
        w.since = Some(5);
        w.ask = Some(answer::Ask {
            id: "secret-id".into(),
            command: "npm test\nnpm run build".into(),
            folder: "/garden".into(),
            reason: "Check it".into(),
            outside: true,
            remember: true,
        });
        w
    }

    #[test]
    fn a_wait_comes_first_with_all_of_its_command() {
        let busy = work(Some("Codex"), mac::Stage::Working);
        let b = board_of(
            vec![
                card_of("a", Column::Ideas, vec![]),
                card_of("b", Column::Working, vec![busy]),
                card_of("c", Column::Working, vec![waits()]),
            ],
            false,
        );
        let r = shown(&b, false);
        let ids: Vec<&str> = r.cards.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["c", "b", "a"]);
        assert_eq!((r.counts.working, r.counts.ideas, r.hidden), (2, 1, 0));
        let needs = r.cards[0].needs.clone().unwrap();
        assert_eq!(needs.text, "Claude Code wants to run this command");
        let command = needs.command.unwrap();
        assert_eq!(command.text, "npm test\nnpm run build");
        assert!(command.outside);
        // Only a phone that may answer learns which question it is.
        assert!(!serde_json::to_string(&r).unwrap().contains("secret-id"));
        let may = shown(&b, true).cards[0].needs.clone().unwrap();
        assert_eq!(may.command.unwrap().ask.unwrap(), "secret-id");
        let who = ("Claude Code".into(), "Card c".into());
        assert_eq!(asker(&b, "secret-id"), Some(who));
        assert_eq!(asker(&b, "another"), None);
        assert_eq!(r.cards[0].who.len(), 1);
        assert_eq!(r.cards[0].place, "Garden · Issue 12");
        assert_eq!(r.cards[1].doing[0].text, "Codex is at work");
        assert!(r.cards[2].movable && !r.cards[1].movable);
    }

    #[test]
    fn a_hidden_project_is_only_counted_and_a_long_stage_is_cut() {
        let away = board_of(
            vec![
                card_of("a", Column::Ideas, vec![]),
                card_of("c", Column::Working, vec![waits()]),
            ],
            true,
        );
        assert_eq!(asker(&away, "secret-id"), None);
        let r = shown(&away, true);
        assert_eq!((r.cards.len(), r.hidden, r.counts.ideas), (0, 1, 0));
        let many = (0..CARDS + 5).map(|i| card_of(&i.to_string(), Column::Ideas, vec![]));
        let r = shown(&board_of(many.collect(), false), true);
        assert_eq!((r.cards.len(), r.counts.ideas), (CARDS, CARDS + 5));
    }

    #[test]
    fn the_line_on_the_first_screen_leaves_out_outreins_own() {
        let mut pull = work(Some("GitHub"), mac::Stage::Waiting);
        pull.source = github::ID.into();
        let mut away = waits();
        away.project_id = Some("g".into());
        let all = [
            waits(),
            away,
            work(None, mac::Stage::Waiting),
            work(Some("Codex"), mac::Stage::Working),
            pull,
        ];
        let g = in_short(&all, &["g".into()]);
        assert_eq!(
            (g.waiting, g.working),
            (vec!["Claude Code".into()], vec!["Codex".into()])
        );
        assert_eq!(g.pulls, 1);
    }
}
