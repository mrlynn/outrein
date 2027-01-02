//! Roost's board: a card for each piece of work, in the stage it has reached.
//!
//! The open issues of the person's repositories are cards, and so is what the
//! person wrote here (own.rs). Pull requests
//! (github.rs) and sessions of the assistants (outside.rs) are put on the card
//! of the issue they are for, and get a card of their own when there is none.
//! That moves a card by itself. Of GitHub's cards, only "Ready" and who should
//! work on them are stored, the person's own choices. Choosing somebody starts
//! nothing. Only the Start button does (start.rs). Roost never changes anything on GitHub.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::Value;

use super::branches::{self, Branch, CardBranch};
use super::github::{self, Pull, address, time};
use super::hand::{self, Handed};
use super::own::{self, Own};
use super::proof::{self, Proof};
use super::start::{self, Started};
use super::status::Asks;
use super::tools;
use super::{
    OUTREIN, Project, Stage, Who, Work, belongs_to_origin, projects, reporters, repository,
};
use crate::db;
use crate::error::{AppError, AppResult};
use crate::gitops;

/// More repositories than this make the question too big for GitHub.
const REPOS: usize = 10;
/// Repositories of sessions this old still count.
const DAYS: i64 = 14;
const STALE: Duration = Duration::from_secs(30 * 60);
/// Outrein's own work that belongs on a board. Downloads and checks don't.
const KINDS: [&str; 6] = ["chat", "recipe", "goal", "ratchet", "project", "assistant"];

const ISSUE: &str = "fragment issue on Issue {
  id url title number state stateReason closedAt viewerDidAuthor
  repository { nameWithOwner }
  closedByPullRequestsReferences(first: 5, includeClosedPrs: true) { nodes { id url title number state isDraft headRefName } }
}";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Column {
    Ideas,
    Ready,
    Working,
    Checking,
    Done,
}

/// The pull request of a card.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardPull {
    pub number: i64,
    /// The person opened it, so an assistant may be started on it.
    pub mine: bool,
    pub branch: String,
    /// When its newest commit was made.
    pub pushed: Option<i64>,
    #[serde(skip)]
    pub fork: bool,
    pub link: String,
    pub detail: String,
    /// It can't go on without the person.
    pub waiting: bool,
    pub since: Option<i64>,
    pub commit: String,
    pub proofs: Vec<Proof>,
    /// How many commits failed testing or a review.
    pub rounds: usize,
    /// What deserves a look before it is merged.
    pub look: Vec<String>,
    /// The question an assistant waits with.
    pub asks: Option<Asks>,
}

/// An assistant that a commit names as its author.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct By {
    pub source: String,
    pub app: String,
}

/// An assistant that can be chosen for work.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hand {
    /// Its source, and for an assistant of Outrein's its id: `outrein:w`.
    pub key: String,
    pub name: String,
    pub who: Option<Who>,
    /// Empty for Outrein's own.
    pub app: Option<String>,
}

/// Who the person wants for a job on a card.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    /// Empty for every card that has no choice of its own.
    pub card: String,
    /// `build`, `test` or `review`.
    pub job: String,
    pub who: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    /// `owner/name#12`, `roost-7`, or the id of the session.
    pub id: String,
    pub column: Column,
    /// `issue`, `own`, `pullRequest` or `session`.
    pub kind: String,
    pub title: String,
    /// What the person wrote on a card of their own.
    pub note: String,
    /// The person wrote it, so what it says can be handed to an assistant.
    pub mine: bool,
    pub number: Option<i64>,
    pub link: Option<String>,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub pulls: Vec<CardPull>,
    /// Its branches on GitHub, while there is no pull request. The newest
    /// comes first.
    pub branches: Vec<CardBranch>,
    /// The sessions at work on it now.
    pub work: Vec<Work>,
    pub by: Vec<By>,
    /// The session Roost started that is at work on it, or else the
    /// newest.
    pub started: Option<Started>,
    /// `owner/name` on GitHub, where its work would go.
    pub repo: Option<String>,
    /// The assistant in the cloud that got it, while nothing was heard.
    pub handed: Option<Handed>,
    /// When it was finished.
    pub ended: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    /// `off`, `asking`, `silent` when it didn't answer, or `on`.
    pub github: String,
    pub cards: Vec<Card>,
    /// Everyone who can be chosen.
    pub crew: Vec<Hand>,
    pub choices: Vec<Choice>,
    /// The projects a card can be for.
    pub projects: Vec<Place>,
    /// The assistants that can be started from a card.
    pub can_start: Vec<String>,
    /// The assistants in the cloud that can get a card.
    pub can_hand: Vec<String>,
    /// The branches on GitHub that belong to no card. The newest comes first.
    pub branches: Vec<Loose>,
}

/// A branch without a card, so that work under way isn't missed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Loose {
    #[serde(flatten)]
    pub branch: CardBranch,
    pub by: Vec<By>,
    pub project_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Place {
    pub id: String,
    pub name: String,
    /// Left off the board, the menu and Today. GitHub isn't asked about it either.
    pub hidden: bool,
}

/// A pull request as an issue names it.
#[derive(Debug, Clone, PartialEq)]
struct Linked {
    id: String,
    number: i64,
    link: String,
    branch: String,
    open: bool,
    draft: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct Issue {
    number: i64,
    link: String,
    title: String,
    /// `owner/name`.
    repo: String,
    closed: Option<i64>,
    mine: bool,
    pulls: Vec<Linked>,
}

/// A pull request of the person's that was merged.
#[derive(Debug, Clone, PartialEq)]
struct Merged {
    id: String,
    number: i64,
    link: String,
    title: String,
    repo: String,
    branch: String,
    at: i64,
    authors: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Answer {
    issues: Vec<Issue>,
    merged: Vec<Merged>,
    branches: Vec<Branch>,
}

/// When GitHub was last asked, and its last answer.
type Last = (Option<Instant>, Option<(Instant, Answer)>);
static LAST: Mutex<Last> = Mutex::new((None, None));
static WATCHED_AT: Mutex<Option<Instant>> = Mutex::new(None);

pub fn watched() {
    *WATCHED_AT.lock().unwrap() = Some(Instant::now());
}

pub fn on_screen() -> bool {
    let at = *WATCHED_AT.lock().unwrap();
    at.is_some_and(|t| t.elapsed() < Duration::from_secs(8))
}

pub fn forget() {
    *LAST.lock().unwrap() = (None, None);
}

/// The ones the person hid, as a JSON list of project ids.
const HIDDEN: &str = "roost_projects_hidden";

/// The projects hidden from the board, the menu and Today.
pub fn hidden_projects(conn: &Connection) -> AppResult<Vec<String>> {
    Ok(db::get_setting(conn, HIDDEN)?
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default())
}

/// Hides a project, or brings it back.
pub fn hide_project(conn: &Connection, id: &str, hidden: bool) -> AppResult<()> {
    let mut ids = hidden_projects(conn)?;
    ids.retain(|p| p != id);
    if hidden {
        ids.push(id.into());
    }
    db::set_setting(conn, HIDDEN, &serde_json::json!(ids).to_string())
}

/// The folders whose repositories the board is about: those of the projects,
/// and those the other tools worked in lately. A hidden project is left out,
/// so GitHub isn't asked about it and there is room for the rest.
pub fn folders(conn: &Connection) -> AppResult<Vec<String>> {
    let hidden = hidden_projects(conn)?;
    let mut out: Vec<String> = projects(conn)?
        .into_iter()
        .filter(|(id, _, _)| !hidden.contains(id))
        .map(|(_, _, at)| at)
        .collect();
    let after = chrono::Utc::now().timestamp_millis() - DAYS * 24 * 3_600_000;
    let mut stmt = conn.prepare(
        "SELECT folder FROM outside_work WHERE folder <> '' AND seen_at > ?1
         GROUP BY folder ORDER BY max(seen_at) DESC",
    )?;
    for folder in stmt.query_map([after], |r| r.get(0))? {
        out.push(folder?);
    }
    Ok(out)
}

/// `owner/name` of the GitHub repositories the folders were cloned from.
fn repositories(folders: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for folder in folders {
        let Some(name) = repository(folder)
            .and_then(|(_, origin)| Some(origin.strip_prefix("github.com/")?.to_string()))
        else {
            continue;
        };
        if name.split('/').count() == 2 && !out.contains(&name) {
            out.push(name);
        }
        if out.len() == REPOS {
            break;
        }
    }
    out
}

/// The query for these repositories, and its variables.
fn question(repos: &[String], day: &str) -> Vec<(String, String)> {
    let mut vars = String::from("$assigned: String!, $merged: String!");
    let mut parts = String::new();
    let mut fields = Vec::new();
    for (i, repo) in repos.iter().enumerate() {
        let (owner, name) = repo.split_once('/').unwrap_or((repo, ""));
        vars += &format!(", $o{i}: String!, $n{i}: String!");
        parts += &format!(
            "r{i}: repository(owner: $o{i}, name: $n{i}) {{ viewerPermission
               open: issues(first: 50, states: OPEN, orderBy: {{field: UPDATED_AT, direction: DESC}}) {{ nodes {{ ...issue }} }}
               closed: issues(first: 20, states: CLOSED, orderBy: {{field: UPDATED_AT, direction: DESC}}) {{ nodes {{ ...issue }} }} }}\n"
        );
        fields.push((format!("o{i}"), owner.to_string()));
        fields.push((format!("n{i}"), name.to_string()));
    }
    let query = format!(
        "query({vars}) {{
  {parts}  assigned: search(type: ISSUE, first: 30, query: $assigned) {{ nodes {{ ...issue }} }}
  merged: search(type: ISSUE, first: 30, query: $merged) {{ nodes {{ ... on PullRequest {{
    id url title number headRefName mergedAt repository {{ nameWithOwner }}
    commits(last: 1) {{ nodes {{ commit {{ authors(first: 5) {{ nodes {{ name }} }} }} }} }}
  }} }} }}
}}
{ISSUE}"
    );
    fields.push(("query".into(), query));
    fields.push((
        "assigned".into(),
        "is:issue is:open archived:false assignee:@me sort:updated-desc".into(),
    ));
    fields.push((
        "merged".into(),
        format!("is:pr is:merged author:@me merged:>={day} sort:updated-desc"),
    ));
    fields
}

/// Asks GitHub. When it can't be reached, the last answer stays for a while.
pub async fn look(folders: Vec<String>) {
    let repos = tokio::task::spawn_blocking(move || repositories(&folders))
        .await
        .unwrap_or_default();
    // A card of the person's own can have been finished while nobody looked.
    let day = (chrono::Utc::now() - chrono::Duration::days(7))
        .format("%Y-%m-%d")
        .to_string();
    let fields = question(&repos, &day);
    let fields: Vec<(&str, String)> = fields
        .iter()
        .map(|(k, v)| (k.as_str(), v.clone()))
        .collect();
    let (answer, found) = match gitops::gh_path() {
        Some(gh) => {
            // The issues don't wait long for the branches.
            let found = tokio::time::timeout(Duration::from_secs(20), branches::look(&gh, &repos));
            let (answer, found) = tokio::join!(github::ask(&gh, &fields), found);
            (answer.and_then(|v| parse(&v)), found.ok().flatten())
        }
        None => (None, None),
    };
    let mut last = LAST.lock().unwrap();
    last.0 = Some(Instant::now());
    if let Some(mut a) = answer {
        let before = || last.1.take().map(|(_, a)| a.branches);
        a.branches = found.or_else(before).unwrap_or_default();
        last.1 = Some((Instant::now(), a));
    }
}

fn parse(data: &Value) -> Option<Answer> {
    let all = data.as_object()?;
    // Without this one, the whole question failed.
    data["merged"]["nodes"].as_array()?;
    let mut issues: Vec<Issue> = Vec::new();
    let mut add = |list: &Value| {
        for i in list["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(issue)
        {
            if !issues.iter().any(|o| o.link == i.link) {
                issues.push(i);
            }
        }
    };
    add(&data["assigned"]);
    for (_, repo) in all.iter().filter(|(k, _)| k.starts_with('r')) {
        // The issues of a repository somebody else keeps aren't the person's work.
        if matches!(
            repo["viewerPermission"].as_str(),
            Some("ADMIN" | "MAINTAIN" | "WRITE" | "TRIAGE")
        ) {
            add(&repo["open"]);
            add(&repo["closed"]);
        }
    }
    let merged = data["merged"]["nodes"].as_array().into_iter().flatten();
    let merged = merged.filter_map(|n| {
        let authors = n["commits"]["nodes"][0]["commit"]["authors"]["nodes"].as_array();
        Some(Merged {
            id: n["id"].as_str()?.into(),
            number: n["number"].as_i64()?,
            link: address(n)?,
            title: n["title"].as_str()?.trim().into(),
            repo: n["repository"]["nameWithOwner"].as_str()?.into(),
            branch: n["headRefName"].as_str().unwrap_or_default().into(),
            at: time(&n["mergedAt"])?,
            authors: authors
                .into_iter()
                .flatten()
                .filter_map(|a| Some(a["name"].as_str()?.into()))
                .collect(),
        })
    });
    let merged = merged.collect();
    Some(Answer {
        issues,
        merged,
        branches: Vec::new(),
    })
}

fn issue(n: &Value) -> Option<Issue> {
    let closed = n["state"] == "CLOSED";
    if closed && n["stateReason"] != "COMPLETED" {
        return None;
    }
    let pulls = n["closedByPullRequestsReferences"]["nodes"].as_array();
    let pulls = pulls.into_iter().flatten().filter_map(|p| {
        Some(Linked {
            id: p["id"].as_str()?.into(),
            number: p["number"].as_i64()?,
            link: address(p)?,
            branch: p["headRefName"].as_str().unwrap_or_default().into(),
            open: p["state"] == "OPEN",
            draft: p["isDraft"] == true,
        })
    });
    Some(Issue {
        number: n["number"].as_i64()?,
        link: address(n)?,
        title: n["title"].as_str()?.trim().into(),
        repo: n["repository"]["nameWithOwner"].as_str()?.into(),
        closed: if closed {
            Some(time(&n["closedAt"])?)
        } else {
            None
        },
        mine: n["viewerDidAuthor"] == true,
        pulls: pulls.collect(),
    })
}

/// The branch checked out in a folder, read from Git's own file so that it can
/// be asked every few seconds.
fn branch(folder: &str) -> Option<String> {
    let git = Path::new(folder)
        .ancestors()
        .map(|d| d.join(".git"))
        .find(|g| g.exists())?;
    let dir = if git.is_file() {
        // A worktree points to its own folder.
        let text = std::fs::read_to_string(&git).ok()?;
        let to = text.strip_prefix("gitdir:")?.trim();
        git.parent()?.join(to)
    } else {
        git
    };
    let head = std::fs::read_to_string(dir.join("HEAD")).ok()?;
    Some(head.trim().strip_prefix("ref: refs/heads/")?.to_string())
}

/// Whether a branch is named after an issue: `12-sort-seeds`, `me/12-sort`,
/// `fix/issue-12`. A number anywhere else says too little.
fn names(branch: &str, number: i64) -> bool {
    let last = branch.rsplit('/').next().unwrap_or(branch);
    let mut before = "";
    for (i, part) in last.split(['-', '_', '.']).enumerate() {
        let of_issue = matches!(before, "issue" | "issues" | "gh");
        let digits = part.strip_prefix("issue").unwrap_or(part);
        if (i == 0 || of_issue || digits != part) && digits.parse() == Ok(number) {
            return true;
        }
        before = part;
    }
    false
}

/// Whether a title has `#12` in it.
fn mentions(title: &str, number: i64) -> bool {
    let tag = format!("#{number}");
    title
        .match_indices(&tag)
        .any(|(at, _)| !title[at + tag.len()..].starts_with(|c: char| c.is_ascii_digit()))
}

/// The assistants a commit can name: how they sign, their source and name.
const SIGN: [(&str, &str, &str); 5] = [
    ("claude", "claude-code", "Claude Code"),
    ("codex", "codex", "Codex"),
    ("cursor", "cursor", "Cursor"),
    ("copilot", "copilot", "Copilot"),
    ("grok", "grok-bot", "Grok Bot"),
];

/// The assistants among a commit's authors. Only a name they sign with counts.
fn by(authors: &[String]) -> Vec<By> {
    let mut out: Vec<By> = Vec::new();
    for name in authors {
        let first = name.split([' ', '[', '-']).next().unwrap_or_default();
        let Some((_, source, app)) = SIGN.iter().find(|(n, _, _)| first.eq_ignore_ascii_case(n))
        else {
            continue;
        };
        if !out.iter().any(|b| b.source == *source) {
            out.push(By {
                source: (*source).into(),
                app: (*app).into(),
            });
        }
    }
    out
}

pub fn set_ready(conn: &Connection, card: &str, ready: bool) -> AppResult<()> {
    if ready {
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "INSERT OR IGNORE INTO board_ready (card, at) VALUES (?1, ?2)",
            params![card, now],
        )?;
    } else {
        conn.execute("DELETE FROM board_ready WHERE card = ?1", [card])?;
    }
    Ok(())
}

fn ready(conn: &Connection) -> AppResult<HashSet<String>> {
    let mut stmt = conn.prepare("SELECT card FROM board_ready")?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Everyone who can be chosen: Outrein and its assistants, those a commit can
/// name, and the tools that leave notes.
fn crew(conn: &Connection, data_dir: &Path) -> AppResult<Vec<Hand>> {
    let mut out = vec![Hand {
        key: OUTREIN.into(),
        name: "Outrein".into(),
        who: None,
        app: None,
    }];
    let mut stmt =
        conn.prepare("SELECT id, name, icon, look FROM profiles ORDER BY name COLLATE NOCASE")?;
    let own = stmt.query_map([], |r| {
        Ok(Who {
            id: r.get(0)?,
            name: r.get(1)?,
            icon: r.get(2)?,
            look: r.get(3)?,
        })
    })?;
    for who in own {
        let who = who?;
        out.push(Hand {
            key: format!("{OUTREIN}:{}", who.id),
            name: who.name.clone(),
            who: Some(who),
            app: None,
        });
    }
    let mut add = |key: &str, name: &str| {
        if !out.iter().any(|h| h.key == key) {
            out.push(Hand {
                key: key.into(),
                name: name.into(),
                who: None,
                app: Some(name.into()),
            });
        }
    };
    for (_, source, app) in SIGN {
        add(source, app);
    }
    for tool in reporters::statuses(conn, data_dir)? {
        if tool.choice == "on" {
            add(&tool.id, &tool.name);
        }
    }
    Ok(out)
}

fn choices(conn: &Connection) -> AppResult<Vec<Choice>> {
    let mut stmt = conn.prepare("SELECT card, job, who FROM board_crew ORDER BY card, job")?;
    let rows = stmt.query_map([], |r| {
        Ok(Choice {
            card: r.get(0)?,
            job: r.get(1)?,
            who: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(),
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Keeps who the person wants for a job, on one card or, with an empty `card`,
/// on all. Nobody means that there is no choice.
pub fn choose(conn: &Connection, card: &str, job: &str, who: &[String]) -> AppResult<()> {
    if !matches!(job, "build" | "test" | "review") {
        return Err(AppError::Other(format!("The board has no job {job}.")));
    }
    if who.is_empty() {
        conn.execute(
            "DELETE FROM board_crew WHERE card = ?1 AND job = ?2",
            params![card, job],
        )?;
    } else {
        conn.execute(
            "INSERT OR REPLACE INTO board_crew (card, job, who) VALUES (?1, ?2, ?3)",
            params![card, job, serde_json::json!(who).to_string()],
        )?;
    }
    Ok(())
}

/// The projects a card can be for, and which are hidden.
pub fn places(conn: &Connection) -> AppResult<Vec<Place>> {
    let hidden = hidden_projects(conn)?;
    let mut stmt = conn.prepare("SELECT id, name FROM projects ORDER BY name COLLATE NOCASE")?;
    let rows = stmt.query_map([], |r| {
        let id: String = r.get(0)?;
        Ok(Place {
            hidden: hidden.contains(&id),
            id,
            name: r.get(1)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Whether work in this repository, on this branch or with this title, is for
/// a card of the person's own.
fn for_own(o: &Own, repo: &str, branch: &str, title: &str, projects: &[Project]) -> bool {
    let here = match &o.project_id {
        None => true,
        Some(id) => projects
            .iter()
            .find(|(p, _, _)| p == id)
            .and_then(|(_, _, at)| repository(at))
            .is_some_and(|(_, origin)| origin == format!("github.com/{}", repo.to_lowercase())),
    };
    here && (own::named(branch, o.number) || own::named(title, o.number))
}

/// Ends the cards of the person's own whose pull request was merged. One that
/// still has an open pull request goes on.
fn end_merged(
    conn: &Connection,
    cards: &mut [Own],
    answer: &Answer,
    pulls: &[Pull],
    projects: &[Project],
) -> AppResult<()> {
    for o in cards.iter_mut().filter(|o| o.done.is_none()) {
        let open = pulls
            .iter()
            .any(|p| for_own(o, &p.repo, &p.branch, &p.title, projects) && !merged(answer, &p.id));
        let at = answer
            .merged
            .iter()
            .filter(|m| m.at > o.since && for_own(o, &m.repo, &m.branch, &m.title, projects))
            .map(|m| m.at)
            .max();
        if let Some(at) = at.filter(|_| !open) {
            own::finish(conn, o.number, true, at)?;
            o.done = Some(at);
        }
    }
    Ok(())
}

/// Just merged, one may still be in the list of open ones for a moment.
fn merged(answer: &Answer, id: &str) -> bool {
    answer.merged.iter().any(|m| m.id == id)
}

/// The board as it is now, from today's work and GitHub's last answer.
pub fn board(
    conn: &Connection,
    data_dir: &Path,
    work: Vec<Work>,
    day_start: i64,
) -> AppResult<Board> {
    let on = github::is_on(conn)?;
    let (asked, answer) = {
        let last = LAST.lock().unwrap();
        let fresh = last.1.as_ref().filter(|(at, _)| at.elapsed() < STALE);
        (last.0.is_some(), fresh.map(|(_, a)| a.clone()))
    };
    let state = match (on, asked, &answer) {
        (false, _, _) => "off",
        (_, _, Some(_)) => "on",
        (_, false, _) => "asking",
        _ => "silent",
    };
    let answer = answer.filter(|_| on).unwrap_or_default();
    let pulls = if on { github::seen(conn)? } else { Vec::new() };
    let started = start::all(conn)?;
    let work = work
        .into_iter()
        .filter(|w| going(w, chrono::Utc::now().timestamp_millis()))
        .filter(|w| w.app.is_some() || KINDS.contains(&w.kind.as_str()))
        .map(|w| session(w, &started))
        .collect();
    let projects = projects(conn)?;
    let mut own = own::list(conn, day_start)?;
    end_merged(conn, &mut own, &answer, &pulls, &projects)?;
    own.retain(|o| o.done.is_none_or(|at| at >= day_start));
    let mut cards = cards(
        &answer,
        &pulls,
        &own,
        work,
        &ready(conn)?,
        day_start,
        &projects,
    );
    start::mark(&mut cards, started);
    hand::mark(conn, &mut cards, &projects)?;
    Ok(Board {
        github: state.into(),
        branches: loose(&answer, &pulls, &cards, &projects),
        cards,
        crew: crew(conn, data_dir)?,
        choices: choices(conn)?,
        projects: places(conn)?,
        can_start: starters(conn)?,
        can_hand: hand::ready(conn)?,
    })
}

/// How long after it was last heard an assistant still counts as at work, when
/// it can't say so itself. Codex can't until its hooks are trusted.
const LATELY: i64 = 10 * 60_000;

fn going(w: &Work, now: i64) -> bool {
    match w.stage {
        Stage::Working | Stage::Waiting => true,
        Stage::Unheard => w.ended_at.is_some_and(|at| now - at < LATELY),
        _ => false,
    }
}

/// Who can be started from a card.
fn starters(conn: &Connection) -> AppResult<Vec<String>> {
    let mut on = Vec::new();
    for tool in tools::ALL {
        if tool.is_on(conn)? {
            on.push(tool.id().to_string());
        }
    }
    Ok(on)
}

/// A session, with the repository and the branch it works on.
struct Session {
    work: Work,
    repo: Option<String>,
    branch: Option<String>,
    /// The card that Roost started it for.
    card: Option<String>,
}

fn session(mut work: Work, started: &[Started]) -> Session {
    let card = start::card_of(started, &work).map(Into::into);
    let folder = work.folder.clone().filter(|f| !f.is_empty());
    work.branch = folder.as_deref().and_then(branch);
    Session {
        repo: folder
            .as_deref()
            .and_then(repository)
            .and_then(|(_, o)| Some(o.strip_prefix("github.com/")?.to_string())),
        branch: work.branch.clone(),
        card,
        work,
    }
}

fn id_of(repo: &str, number: i64) -> String {
    format!("{}#{number}", repo.to_lowercase())
}

/// The project of a repository, or else the repository's own name.
fn home(repo: &str, projects: &[Project]) -> (Option<String>, Option<String>) {
    match belongs_to_origin(&format!("github.com/{repo}"), projects) {
        Some((id, name, _)) => (Some(id.clone()), Some(name.clone())),
        None => (None, repo.rsplit('/').next().map(Into::into)),
    }
}

/// Who a branch says works on it: its newest commit, or else its name.
fn by_branch(b: &Branch) -> Vec<By> {
    let named = by(&b.authors);
    if named.is_empty() {
        by(&b.owner().into_iter().collect::<Vec<_>>())
    } else {
        named
    }
}

/// Whether nothing but the branch tells of its work. One whose pull request
/// came a moment ago is told by that.
fn bare(b: &Branch, answer: &Answer, pulls: &[Pull]) -> bool {
    let here = |repo: &str, branch: &str| repo.eq_ignore_ascii_case(&b.repo) && branch == b.name;
    !pulls.iter().any(|p| !p.fork && here(&p.repo, &p.branch))
        && !answer.merged.iter().any(|m| here(&m.repo, &m.branch))
}

/// The branches that no card shows, the newest first.
fn loose(answer: &Answer, pulls: &[Pull], cards: &[Card], projects: &[Project]) -> Vec<Loose> {
    let shown = |b: &Branch| {
        cards.iter().any(|c| {
            c.branches
                .iter()
                .any(|o| o.name == b.name && o.repo.eq_ignore_ascii_case(&b.repo))
                || c.work.iter().any(|w| w.branch.as_ref() == Some(&b.name))
        })
    };
    let free = answer.branches.iter().filter(|b| bare(b, answer, pulls));
    let mut out: Vec<Loose> = free
        .filter(|b| !shown(b))
        .map(|b| Loose {
            branch: b.shown(),
            by: by_branch(b),
            project_name: home(&b.repo, projects).1,
        })
        .collect();
    out.sort_by_key(|l| std::cmp::Reverse(l.branch.at));
    out
}

fn cards(
    answer: &Answer,
    pulls: &[Pull],
    own: &[Own],
    sessions: Vec<Session>,
    ready: &HashSet<String>,
    day_start: i64,
    projects: &[Project],
) -> Vec<Card> {
    let card = |repo: &str, number: i64, kind: &str, title: &str, link: &str, column: Column| {
        let (project_id, project_name) = home(repo, projects);
        Card {
            id: id_of(repo, number),
            column,
            kind: kind.into(),
            title: title.into(),
            note: String::new(),
            mine: false,
            number: Some(number),
            link: Some(link.into()),
            project_id,
            project_name,
            pulls: Vec::new(),
            branches: Vec::new(),
            work: Vec::new(),
            by: Vec::new(),
            started: None,
            repo: None,
            handed: None,
            ended: None,
        }
    };
    let line = |p: &Pull| CardPull {
        number: p.number,
        mine: p.mine,
        branch: p.branch.clone(),
        fork: p.fork,
        link: p.url.clone(),
        detail: p.detail.clone(),
        waiting: p.stage == Stage::Waiting,
        since: p.since,
        commit: p.commit.clone(),
        pushed: p.pushed,
        proofs: p.proofs.clone(),
        rounds: proof::rounds(&p.proofs),
        look: p.look.clone(),
        asks: p.asks.clone(),
    };
    let bare = |b: &&Branch| bare(b, answer, pulls);
    // Work that can only be seen by its branch has begun too.
    let begin = |c: &mut Card, mut found: Vec<&Branch>| {
        found.sort_by_key(|b| std::cmp::Reverse(b.at));
        for b in found {
            c.by.extend(by_branch(b));
            c.branches.push(b.shown());
            c.column = Column::Working;
        }
    };
    // Each card with its repository and the branches of its pull requests.
    let mut all: Vec<(Card, String, Vec<String>)> = Vec::new();
    let mut placed: HashSet<&str> = HashSet::new();
    for o in own {
        let mut c = Card {
            id: own::id(o.number),
            column: if o.done.is_some() {
                Column::Done
            } else if ready.contains(&own::id(o.number)) {
                Column::Ready
            } else {
                Column::Ideas
            },
            kind: "own".into(),
            title: o.title.clone(),
            note: o.note.clone(),
            mine: true,
            number: Some(o.number),
            link: None,
            project_id: o.project_id.clone(),
            project_name: o.project_name.clone(),
            pulls: Vec::new(),
            branches: Vec::new(),
            work: Vec::new(),
            by: Vec::new(),
            started: None,
            repo: None,
            handed: None,
            ended: o.done,
        };
        let mine =
            |repo: &str, branch: &str, title: &str| for_own(o, repo, branch, title, projects);
        for m in answer.merged.iter().filter(|m| m.at > o.since) {
            if o.done.is_some() && mine(&m.repo, &m.branch, &m.title) {
                placed.insert(&m.id);
                c.by.extend(by(&m.authors));
            }
        }
        let open = pulls.iter().filter(|p| {
            o.done.is_none() && !merged(answer, &p.id) && mine(&p.repo, &p.branch, &p.title)
        });
        for p in open {
            placed.insert(&p.id);
            c.pulls.push(line(p));
            c.by.extend(by(&p.authors));
            c.column = if p.draft && c.column != Column::Checking {
                Column::Working
            } else {
                Column::Checking
            };
        }
        if o.done.is_none() && c.pulls.is_empty() {
            let found = answer.branches.iter().filter(bare);
            let found = found.filter(|b| mine(&b.repo, &b.name, ""));
            begin(&mut c, found.collect());
        }
        all.push((c, String::new(), Vec::new()));
    }
    let linked: HashSet<&str> = answer
        .issues
        .iter()
        .flat_map(|i| i.pulls.iter().map(|l| l.id.as_str()))
        .collect();
    for i in &answer.issues {
        if i.closed.is_some_and(|at| at < day_start) {
            continue;
        }
        let mut c = card(&i.repo, i.number, "issue", &i.title, &i.link, Column::Ideas);
        c.mine = i.mine;
        c.ended = i.closed;
        let done = i.closed.is_some();
        let mut open = Vec::new();
        let draft = |l: &Linked| {
            let known = pulls.iter().find(|p| p.id == l.id);
            known.map_or(l.draft, |p| p.draft)
        };
        for l in &i.pulls {
            if let Some(m) = answer.merged.iter().find(|m| done && m.id == l.id) {
                c.by.extend(by(&m.authors));
            }
            if done {
                placed.insert(&l.id);
            }
            if done || !l.open {
                continue;
            }
            placed.insert(&l.id);
            open.push(l);
            // One of somebody else's is known only by what the issue says.
            match pulls.iter().find(|p| p.id == l.id) {
                Some(p) => {
                    c.pulls.push(line(p));
                    c.by.extend(by(&p.authors));
                }
                None => c.pulls.push(CardPull {
                    number: l.number,
                    mine: false,
                    branch: l.branch.clone(),
                    fork: true,
                    link: l.link.clone(),
                    detail: if l.draft {
                        "It is a draft"
                    } else {
                        "It is open"
                    }
                    .into(),
                    waiting: false,
                    since: None,
                    commit: String::new(),
                    pushed: None,
                    proofs: Vec::new(),
                    rounds: 0,
                    look: Vec::new(),
                    asks: None,
                }),
            }
        }
        // One that doesn't say what it closes goes by its branch, or the card
        // would fall back when the branch gets its pull request.
        let named: Vec<&Pull> = pulls
            .iter()
            .filter(|p| !done && !p.fork && p.repo.eq_ignore_ascii_case(&i.repo))
            .filter(|p| !linked.contains(p.id.as_str()) && !placed.contains(p.id.as_str()))
            .filter(|p| names(&p.branch, i.number))
            .collect();
        for p in &named {
            placed.insert(&p.id);
            c.pulls.push(line(p));
            c.by.extend(by(&p.authors));
        }
        c.column = if done {
            Column::Done
        } else if open.iter().any(|l| !draft(l)) || named.iter().any(|p| !p.draft) {
            Column::Checking
        } else if !c.pulls.is_empty() {
            Column::Working
        } else if ready.contains(&c.id) {
            Column::Ready
        } else {
            Column::Ideas
        };
        if !done && c.pulls.is_empty() {
            let found = answer.branches.iter().filter(bare);
            let found =
                found.filter(|b| b.repo.eq_ignore_ascii_case(&i.repo) && names(&b.name, i.number));
            begin(&mut c, found.collect());
        }
        let named = named.iter().map(|p| p.branch.clone());
        let branches = open.iter().map(|l| l.branch.clone()).chain(named).collect();
        all.push((c, i.repo.to_lowercase(), branches));
    }
    for p in pulls.iter().filter(|p| !placed.contains(p.id.as_str())) {
        let column = if p.draft {
            Column::Working
        } else {
            Column::Checking
        };
        let mut c = card(&p.repo, p.number, "pullRequest", &p.title, &p.url, column);
        c.pulls.push(line(p));
        c.by = by(&p.authors);
        all.push((c, p.repo.to_lowercase(), vec![p.branch.clone()]));
    }
    for m in answer.merged.iter().filter(|m| m.at >= day_start) {
        // Just merged, it may still be in the other list for a moment.
        let id = id_of(&m.repo, m.number);
        all.retain(|(c, _, _)| c.id != id);
        if placed.contains(m.id.as_str()) {
            continue;
        }
        let mut c = card(
            &m.repo,
            m.number,
            "pullRequest",
            &m.title,
            &m.link,
            Column::Done,
        );
        c.by = by(&m.authors);
        c.ended = Some(m.at);
        all.push((c, m.repo.to_lowercase(), Vec::new()));
    }
    let mut loose = Vec::new();
    for s in sessions {
        let for_it = |(c, repo, branches): &&mut (Card, String, Vec<String>)| {
            if let Some(id) = &s.card {
                return c.id == *id && c.column != Column::Done;
            }
            if c.kind == "own" {
                let n = c.number.unwrap_or(0);
                return c.column != Column::Done
                    && (c.project_id.is_none() || c.project_id == s.work.project_id)
                    && (own::named(&s.work.title, n)
                        || s.branch.as_ref().is_some_and(|b| own::named(b, n)));
            }
            let here = match &s.repo {
                Some(r) => r == repo,
                // Outrein's own work says only which project it is for.
                None => c.project_id.is_some() && c.project_id == s.work.project_id,
            };
            let number = c.number.unwrap_or(0);
            here && c.column != Column::Done
                && (s.branch.as_ref().is_some_and(|b| {
                    branches.contains(b) || (c.kind == "issue" && names(b, number))
                }) || mentions(&s.work.title, number))
        };
        if let Some((c, _, _)) = all.iter_mut().find(for_it) {
            if c.column != Column::Checking {
                c.column = Column::Working;
            }
            c.work.push(s.work);
        } else {
            loose.push(Card {
                id: s.work.id.clone(),
                column: Column::Working,
                kind: "session".into(),
                title: s.work.title.clone(),
                note: String::new(),
                mine: false,
                number: None,
                link: None,
                project_id: s.work.project_id.clone(),
                project_name: s.work.project_name.clone(),
                pulls: Vec::new(),
                branches: Vec::new(),
                work: vec![s.work],
                by: Vec::new(),
                started: None,
                repo: None,
                handed: None,
                ended: None,
            });
        }
    }
    let mut out: Vec<Card> = all.into_iter().map(|(c, _, _)| c).collect();
    out.extend(loose);
    for c in &mut out {
        let mut seen = HashSet::new();
        c.by.retain(|b| seen.insert(b.source.clone()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::blank;
    use super::super::notes::tests::Temp;
    use super::*;
    use crate::db;
    use serde_json::json;

    fn node(number: i64, more: Value) -> Value {
        let mut n = json!({
            "id": format!("I{number}"), "url": format!("https://github.com/Me/Garden/issues/{number}"),
            "title": format!("Issue {number}"), "number": number, "state": "OPEN",
            "repository": { "nameWithOwner": "Me/Garden" },
            "closedByPullRequestsReferences": { "nodes": [] },
        });
        n.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        n
    }

    fn linked(number: i64, state: &str, draft: bool) -> Value {
        json!({ "closedByPullRequestsReferences": { "nodes": [{
            "id": format!("P{number}"), "url": format!("https://github.com/Me/Garden/pull/{number}"),
            "number": number, "state": state, "isDraft": draft, "headRefName": format!("work-{number}"),
        }] } })
    }

    fn answer(open: Value, merged: Value) -> Answer {
        parse(&json!({
            "r0": { "viewerPermission": "ADMIN", "open": { "nodes": open }, "closed": { "nodes": [] } },
            "assigned": { "nodes": [] }, "merged": { "nodes": merged },
        }))
        .unwrap()
    }

    fn pull(number: i64, draft: bool) -> Pull {
        Pull {
            id: format!("P{number}"),
            url: format!("https://github.com/Me/Garden/pull/{number}"),
            title: format!("Pull {number}"),
            repo: "Me/Garden".into(),
            number,
            mine: true,
            branch: format!("work-{number}"),
            fork: false,
            draft,
            authors: vec!["Dana".into(), "Claude Opus 5".into()],
            commit: String::new(),
            pushed: None,
            proofs: Vec::new(),
            look: Vec::new(),
            asks: None,
            stage: Stage::Waiting,
            detail: "It is ready for a review".into(),
            since: Some(5),
        }
    }

    fn at_work(title: &str, branch: Option<&str>) -> Session {
        Session {
            work: blank(title.into(), "outside".into(), title.into(), Stage::Working),
            repo: Some("me/garden".into()),
            branch: branch.map(Into::into),
            card: None,
        }
    }

    fn of(cards: &[Card], id: &str) -> Card {
        let found = cards.iter().find(|c| c.id == id);
        found.unwrap_or_else(|| panic!("no card {id}")).clone()
    }

    #[test]
    fn a_session_roost_started_is_on_its_card_whatever_its_branch() {
        let conn = crate::db::open_in_memory().unwrap();
        conn.execute("INSERT INTO board_starts (folder, card, job, session, branch, at) VALUES ('/c', 'me/garden#40', 'test', 'aaaaaaaa', 'x', 1)", []).unwrap();
        let started = start::all(&conn).unwrap();
        let mut s = at_work("Test it", Some("outrein/test-pull-40-4c1d2e3"));
        (s.work.source, s.work.session) = ("claude-code".into(), Some("aaaaaaaa-1".into()));
        s.card = start::card_of(&started, &s.work).map(Into::into);
        let a = answer(json!([]), json!([]));
        let all = cards(
            &a,
            &[pull(40, false)],
            &[],
            vec![s],
            &HashSet::new(),
            0,
            &[],
        );
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].column, all[0].work.len()), (Column::Checking, 1));
        assert!(all[0].pulls[0].mine);
    }

    #[test]
    fn a_card_moves_with_what_happens_to_it() {
        let a = answer(
            json!([
                node(1, json!({})),
                node(2, json!({})),
                node(3, linked(30, "OPEN", true)),
                node(4, linked(40, "OPEN", false)),
                node(5, linked(50, "MERGED", false)),
                node(6, json!({})),
                node(
                    7,
                    json!({ "state": "CLOSED", "stateReason": "COMPLETED", "closedAt": "2026-01-02T10:00:00Z" })
                ),
                node(
                    8,
                    json!({ "state": "CLOSED", "stateReason": "COMPLETED", "closedAt": "2026-01-01T10:00:00Z" })
                ),
                node(
                    9,
                    json!({ "state": "CLOSED", "stateReason": "NOT_PLANNED", "closedAt": "2026-01-02T10:00:00Z" })
                ),
            ]),
            json!([]),
        );
        let day = time(&json!("2026-01-02T00:00:00Z")).unwrap();
        let ready = HashSet::from(["me/garden#2".to_string(), "me/garden#4".to_string()]);
        let all = cards(
            &a,
            &[pull(40, false)],
            &[],
            vec![at_work("Session in garden", Some("fix/issue-6"))],
            &ready,
            day,
            &[],
        );
        let columns: Vec<(Option<i64>, Column)> =
            all.iter().map(|c| (c.number, c.column)).collect();
        assert_eq!(
            columns,
            [
                (Some(1), Column::Ideas),
                (Some(2), Column::Ready),
                (Some(3), Column::Working),
                (Some(4), Column::Checking),
                (Some(5), Column::Ideas),
                (Some(6), Column::Working),
                (Some(7), Column::Done),
            ]
        );
        let seven = of(&all, "me/garden#7").ended;
        assert_eq!(seven, time(&json!("2026-01-02T10:00:00Z")));
        let four = of(&all, "me/garden#4");
        assert!(four.pulls[0].waiting);
        assert_eq!(four.by[0].app, "Claude Code");
        assert_eq!(four.project_name.as_deref(), Some("Garden"));
        assert_eq!(of(&all, "me/garden#6").work.len(), 1);
        // The issue still calls it a draft, and its work is done (github.rs).
        let all = cards(&a, &[pull(30, false)], &[], vec![], &ready, day, &[]);
        assert_eq!(of(&all, "me/garden#3").column, Column::Checking);
    }

    #[test]
    fn one_that_was_heard_lately_is_on_the_board_and_one_that_ended_isnt() {
        let on = |stage, ended_at| {
            let w = Work {
                ended_at,
                ..blank("w".into(), "outside".into(), "w".into(), stage)
            };
            going(&w, LATELY + 100)
        };
        assert!(on(Stage::Working, None) && on(Stage::Waiting, None));
        assert!(on(Stage::Unheard, Some(101)));
        assert!(!on(Stage::Unheard, Some(100)) && !on(Stage::Unheard, None));
        assert!(!on(Stage::Finished, Some(LATELY + 99)));
    }

    #[test]
    fn work_without_an_issue_gets_a_card_of_its_own() {
        let merged = json!([{ "id": "P9", "url": "https://github.com/Me/Garden/pull/9", "number": 9, "title": "Old",
            "mergedAt": "2026-01-02T10:00:00Z", "repository": { "nameWithOwner": "Me/Garden" } }]);
        let a = answer(json!([]), merged);
        // GitHub's two lists can be a minute apart.
        let pulls = [pull(8, false), pull(9, false), pull(10, true)];
        let sessions = vec![
            at_work("On eight", Some("work-8")),
            at_work("Something else", Some("main")),
        ];
        let all = cards(&a, &pulls, &[], sessions, &HashSet::new(), 0, &[]);
        assert_eq!(all.len(), 4);
        // A session that fixes an open pull request doesn't take it back.
        let eight = of(&all, "me/garden#8");
        assert_eq!((eight.column, eight.work.len()), (Column::Checking, 1));
        assert_eq!(of(&all, "me/garden#9").column, Column::Done);
        assert_eq!(of(&all, "me/garden#10").column, Column::Working);
        let loose = of(&all, "Something else");
        assert_eq!(
            (loose.kind.as_str(), loose.column),
            ("session", Column::Working)
        );
    }

    #[test]
    fn a_card_of_the_persons_own_moves_by_its_name_and_ends_when_it_is_merged() {
        let conn = db::open_in_memory().unwrap();
        for title in ["Labels", "Jars", "Shelf", "Seeds"] {
            own::save(&conn, None, title, "", None).unwrap();
        }
        conn.execute("UPDATE board_cards SET since = 1", [])
            .unwrap();
        let merged = |id: &str, branch: &str| {
            json!({ "id": id, "url": "https://github.com/Me/Garden/pull/9", "number": 9, "title": "Old", "headRefName": branch,
                "mergedAt": "2026-01-02T10:00:00Z", "repository": { "nameWithOwner": "Me/Garden" } })
        };
        let a = answer(
            json!([]),
            json!([
                merged("P9", "roost-1-labels"),
                merged("P5", "roost-4-seeds")
            ]),
        );
        let mut open = pull(40, false);
        open.branch = "roost-2-jars".into();
        // A second part of card 4 isn't merged yet.
        let mut part = pull(41, true);
        part.title = "Seeds, second part (roost-4)".into();
        let pulls = [open, part];
        let show = || {
            let mut own = own::list(&conn, 0).unwrap();
            end_merged(&conn, &mut own, &a, &pulls, &[]).unwrap();
            let work = vec![at_work("Session", Some("me/roost-3"))];
            cards(&a, &pulls, &own, work, &HashSet::new(), 0, &[])
        };
        let all = show();
        let column = |n: i64| of(&all, &own::id(n)).column;
        assert_eq!(
            [column(1), column(2), column(3), column(4)],
            [
                Column::Done,
                Column::Checking,
                Column::Working,
                Column::Working
            ]
        );
        // None of it has a second card, except the merged part of card 4.
        assert_eq!(all.len(), 5);
        // Opened again, the old merge doesn't end it a second time.
        let now = chrono::Utc::now().timestamp_millis();
        own::finish(&conn, 1, false, now).unwrap();
        assert_eq!(of(&show(), "roost-1").column, Column::Ideas);
    }

    #[test]
    fn a_pull_request_that_closes_nothing_goes_by_its_branch() {
        let open = json!([
            node(1, json!({})),
            node(2, linked(40, "OPEN", false)),
            node(3, json!({})),
            node(4, json!({})),
        ]);
        let a = answer(open, json!([]));
        let on = |n: i64, draft: bool, branch: &str, fork: bool| Pull {
            branch: branch.into(),
            fork,
            ..pull(n, draft)
        };
        let pulls = [
            on(41, true, "claude/1-sort", false),
            // GitHub says that this one is for issue 2.
            on(40, false, "3-other", false),
            on(42, false, "4-theirs", true),
        ];
        let all = cards(&a, &pulls, &[], vec![], &HashSet::new(), 0, &[]);
        let one = of(&all, "me/garden#1");
        assert_eq!((one.column, one.pulls[0].number), (Column::Working, 41));
        assert!(all.iter().all(|c| c.id != "me/garden#41"));
        assert_eq!(of(&all, "me/garden#2").pulls[0].number, 40);
        assert_eq!(of(&all, "me/garden#3").column, Column::Ideas);
        assert_eq!(of(&all, "me/garden#4").column, Column::Ideas);
        assert_eq!(of(&all, "me/garden#42").kind, "pullRequest");
        let ready = [on(41, false, "claude/1-sort", false)];
        let all = cards(&a, &ready, &[], vec![], &HashSet::new(), 0, &[]);
        assert_eq!(of(&all, "me/garden#1").column, Column::Checking);
    }

    #[test]
    fn a_branch_moves_its_card_until_there_is_a_pull_request() {
        let conn = db::open_in_memory().unwrap();
        own::save(&conn, None, "Labels", "", None).unwrap();
        let own = own::list(&conn, 0).unwrap();
        let on = |repo: &str, name: &str, at: i64, author: &str| Branch {
            repo: repo.into(),
            base: "main".into(),
            name: name.into(),
            at,
            authors: vec![author.into()],
        };
        let mut a = answer(
            json!([
                node(1, json!({})),
                node(2, json!({})),
                node(3, linked(30, "OPEN", false)),
                node(4, json!({})),
            ]),
            json!([]),
        );
        a.branches = vec![
            on("me/garden", "1-sort", 5, "Dana"),
            on("Me/Garden", "claude/1-sort", 9, "Claude"),
            on("me/other", "2-sort", 9, "Claude"),
            on("me/garden", "3-sort", 9, "Claude"),
            on("me/garden", "work-4", 9, "Claude"),
            on("me/garden", "codex/roost-1-labels", 9, "Dana"),
        ];
        let show = |pulls: &[Pull]| cards(&a, pulls, &own, vec![], &HashSet::new(), 0, &[]);
        let all = show(&[]);
        let one = of(&all, "me/garden#1");
        assert_eq!(one.column, Column::Working);
        let names: Vec<&str> = one.branches.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["claude/1-sort", "1-sort"]);
        // The ones without a card are told apart, and no branch is told twice.
        let free = loose(&a, &[], &all, &[]);
        let names: Vec<&str> = free.iter().map(|l| l.branch.name.as_str()).collect();
        assert_eq!(names, ["2-sort", "3-sort", "work-4"]);
        assert_eq!(free[0].by[0].app, "Claude Code");
        assert_eq!(free[0].project_name.as_deref(), Some("other"));
        // One that a session here works on is told by its card.
        let mut here = at_work("Here", Some("work-4"));
        here.work.branch = Some("work-4".into());
        let with = cards(&a, &[], &own, vec![here], &HashSet::new(), 0, &[]);
        assert_eq!(loose(&a, &[], &with, &[]).len(), 2);
        assert_eq!(one.by[0].app, "Claude Code");
        // In another repository, or with a name that says too little.
        for id in ["me/garden#2", "me/garden#4"] {
            assert_eq!(of(&all, id).column, Column::Ideas, "{id}");
        }
        let three = of(&all, "me/garden#3");
        assert_eq!((three.column, three.branches.len()), (Column::Checking, 0));
        // The person's commits, on a branch that says who it is for.
        let labels = of(&all, "roost-1");
        assert_eq!(labels.column, Column::Working);
        assert_eq!(labels.by[0].app, "Codex");
        // GitHub's two lists can be a minute apart.
        let mut new = pull(40, false);
        new.branch = "codex/roost-1-labels".into();
        let labels = of(&show(&[new]), "roost-1");
        assert_eq!(
            (labels.column, labels.branches.len()),
            (Column::Checking, 0)
        );
    }

    #[test]
    fn a_card_for_a_project_takes_only_work_from_there() {
        let o = Own {
            number: 7,
            title: "Labels".into(),
            note: String::new(),
            project_id: Some("p".into()),
            project_name: Some("Garden".into()),
            since: 1,
            done: None,
        };
        let mut other = pull(40, false);
        other.branch = "roost-7".into();
        let mut here = at_work("Here", Some("roost-7"));
        here.work.project_id = Some("p".into());
        let all = cards(
            &Answer::default(),
            &[other],
            &[o],
            vec![at_work("Elsewhere", Some("roost-7")), here],
            &HashSet::new(),
            0,
            &[],
        );
        let card = of(&all, "roost-7");
        assert!(card.pulls.is_empty());
        let titles: Vec<&str> = card.work.iter().map(|w| w.title.as_str()).collect();
        assert_eq!(titles, ["Here"]);
    }

    #[test]
    fn issues_of_other_peoples_repositories_are_left_out() {
        let data = json!({
            "r0": { "viewerPermission": "READ", "open": { "nodes": [node(1, json!({}))] }, "closed": { "nodes": [] } },
            "r1": null,
            "assigned": { "nodes": [node(2, json!({})), node(3, json!({ "url": "javascript:alert(1)" }))] },
            "merged": { "nodes": [] },
        });
        let numbers: Vec<i64> = parse(&data)
            .unwrap()
            .issues
            .iter()
            .map(|i| i.number)
            .collect();
        assert_eq!(numbers, [2]);
        assert!(parse(&json!({ "merged": null })).is_none());
    }

    #[test]
    fn only_a_clear_name_ties_a_branch_or_a_title_to_an_issue() {
        for b in ["12-sort", "me/12-sort", "fix/issue-12", "issue12", "gh-12"] {
            assert!(names(b, 12), "{b}");
        }
        for b in ["fix-12-beds", "main", "120-sort", "12/sort", "v2.12"] {
            assert!(!names(b, 12), "{b}");
        }
        assert!(mentions("Fix #12, then rest", 12));
        assert!(!mentions("Fix #123", 12));
        assert!(by(&["Claudette".into(), "Dana".into()]).is_empty());
    }

    #[test]
    fn the_branch_is_read_from_a_folder_inside_and_from_a_worktree() {
        let t = Temp::new();
        let main = t.0.join("garden");
        std::fs::create_dir_all(main.join("src")).unwrap();
        let git = |args: &[&str]| {
            let mut run = std::process::Command::new("git");
            run.arg("-C").arg(&main).args(args);
            assert!(run.output().unwrap().status.success());
        };
        git(&["init", "-q", "-b", "trunk"]);
        git(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "a",
        ]);
        git(&["worktree", "add", "-q", "../side", "-b", "me/12-sort"]);
        let of = |p: &Path| branch(&p.to_string_lossy());
        assert_eq!(of(&main.join("src")).as_deref(), Some("trunk"));
        assert_eq!(of(&t.0.join("side")).as_deref(), Some("me/12-sort"));
    }

    #[test]
    fn an_older_database_gets_the_ready_cards_and_keeps_its_work() {
        let conn = Connection::open_in_memory().unwrap();
        db::migrate_to(&conn, 61).unwrap();
        conn.execute(
            "INSERT INTO projects (id, name, created_at, updated_at) VALUES ('p', 'Old', '', '')",
            [],
        )
        .unwrap();
        assert!(set_ready(&conn, "me/garden#1", true).is_err());
        db::migrate(&conn).unwrap();
        set_ready(&conn, "me/garden#1", true).unwrap();
        set_ready(&conn, "me/garden#1", true).unwrap();
        set_ready(&conn, "me/garden#2", true).unwrap();
        set_ready(&conn, "me/garden#2", false).unwrap();
        assert_eq!(
            ready(&conn).unwrap(),
            HashSet::from(["me/garden#1".to_string()])
        );
        let kept: i64 = conn
            .query_row("SELECT count(*) FROM projects", [], |r| r.get(0))
            .unwrap();
        assert_eq!(kept, 1);
    }

    #[test]
    fn without_github_the_board_still_has_the_sessions() {
        let conn = db::open_in_memory().unwrap();
        let t = Temp::new();
        let work = |kind: &str, stage| blank(kind.into(), kind.into(), kind.into(), stage);
        let b = board(
            &conn,
            &t.0,
            vec![
                work("chat", Stage::Working),
                work("download", Stage::Working),
                work("goal", Stage::Finished),
            ],
            0,
        )
        .unwrap();
        assert_eq!(b.github, "off");
        let titles: Vec<&str> = b.cards.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["chat"]);
    }

    #[test]
    fn who_is_chosen_is_kept_for_a_card_or_for_all_through_the_upgrade() {
        let conn = Connection::open_in_memory().unwrap();
        db::migrate_to(&conn, 62).unwrap();
        set_ready(&conn, "me/garden#1", true).unwrap();
        db::migrate(&conn).unwrap();
        assert_eq!(ready(&conn).unwrap().len(), 1);

        let two = ["claude-code".to_string(), "outrein:w".to_string()];
        choose(&conn, "", "test", &two[..1]).unwrap();
        choose(&conn, "me/garden#1", "build", &two[..1]).unwrap();
        choose(&conn, "me/garden#1", "build", &two).unwrap();
        choose(&conn, "me/garden#2", "build", &two).unwrap();
        choose(&conn, "me/garden#2", "build", &[]).unwrap();
        assert!(choose(&conn, "", "merge", &two).is_err());
        let kept: Vec<(String, String, usize)> = choices(&conn)
            .unwrap()
            .into_iter()
            .map(|c| (c.card, c.job, c.who.len()))
            .collect();
        assert_eq!(
            kept,
            [
                (String::new(), "test".into(), 1),
                ("me/garden#1".into(), "build".into(), 2)
            ]
        );
    }

    #[test]
    fn whoever_checked_tests_and_reviews_after_the_upgrade() {
        let conn = Connection::open_in_memory().unwrap();
        db::migrate_to(&conn, 63).unwrap();
        conn.execute_batch(
            "INSERT INTO board_crew VALUES ('', 'build', '[\"a\"]'), ('', 'check', '[\"b\"]')",
        )
        .unwrap();
        db::migrate(&conn).unwrap();
        let kept: Vec<(String, Vec<String>)> = choices(&conn)
            .unwrap()
            .into_iter()
            .map(|c| (c.job, c.who))
            .collect();
        let row = |job: &str, who: &str| (job.to_string(), vec![who.to_string()]);
        assert_eq!(
            kept,
            [row("build", "a"), row("review", "b"), row("test", "b")]
        );
    }

    #[test]
    fn outreins_assistants_and_tools_with_notes_can_be_chosen() {
        let conn = db::open_in_memory().unwrap();
        let t = Temp::new();
        conn.execute_batch(
            "DELETE FROM profiles;
             INSERT INTO profiles (id, name, system_prompt, use_tools, created_at) VALUES ('w', 'Wren', '', 1, '');
             INSERT INTO outside_work (id, source, app, session, folder, title, stage, started_at, seen_at)
                VALUES ('1', 'robin', 'Robin', 's', '', '', 'finished', 1, 1);",
        )
        .unwrap();
        let keys = |conn: &Connection| -> Vec<String> {
            crew(conn, &t.0)
                .unwrap()
                .into_iter()
                .map(|h| h.key)
                .collect()
        };
        let all = keys(&conn);
        assert_eq!(all[..3], ["outrein", "outrein:w", "claude-code"]);
        assert_eq!(all.last().unwrap(), "robin");
        reporters::choose(&conn, &t.0, "robin", false).unwrap();
        assert!(!keys(&conn).contains(&"robin".to_string()));
    }

    #[test]
    fn a_hidden_project_is_left_out_of_the_folders_github_is_asked_about() {
        let conn = db::open_in_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, workspace, created_at, updated_at)
                VALUES ('p1', 'Garden', '/garden', '', ''),
                       ('p2', 'Shed', '/shed', '', '')",
        )
        .unwrap();
        assert_eq!(folders(&conn).unwrap(), ["/garden", "/shed"]);
        assert!(!places(&conn).unwrap().iter().any(|p| p.hidden));

        hide_project(&conn, "p1", true).unwrap();
        assert_eq!(folders(&conn).unwrap(), ["/shed"]);
        let places = places(&conn).unwrap();
        assert!(places.iter().find(|p| p.id == "p1").unwrap().hidden);
        assert!(!places.iter().find(|p| p.id == "p2").unwrap().hidden);

        hide_project(&conn, "p1", false).unwrap();
        assert_eq!(folders(&conn).unwrap(), ["/garden", "/shed"]);
    }

    /// Writes the question out, so that it can be checked against GitHub's schema.
    #[test]
    fn the_question_names_each_repository_once() {
        let fields = question(&["me/garden".into(), "me/site".into()], "2026-01-01");
        let query = &fields.iter().find(|(k, _)| k == "query").unwrap().1;
        assert_eq!(query.matches("viewerPermission").count(), 2);
        assert!(!query.contains("garden"));
        assert!(fields.contains(&("n1".into(), "site".into())));
        if let Ok(to) = std::env::var("OUTREIN_WRITE_QUESTION") {
            std::fs::write(to, query).unwrap();
        }
    }
}
