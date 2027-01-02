//! Open pull requests on GitHub that need the person, once they turn it on.
//!
//! It asks through the `gh` command, with the sign-in that `gh` already has.
//! Outrein never sees the sign-in, and only reads. Nothing is stored: the
//! last answer is kept in memory. A pull request doesn't say which assistant
//! wrote it, so Roost doesn't either.

use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rusqlite::Connection;
use serde_json::Value;

use super::proof::{self, Proof};
use super::start::{self, Started};
use super::status::{self, Asks};
use super::tools::Status;
use super::{Project, Stage, Work, alerts, belongs_to_origin, blank, projects};
use crate::error::AppResult;
use crate::{db, gitops};

pub const ID: &str = "github";
pub const NAME: &str = "GitHub";
const SETTING: &str = "roost_github";
/// Older ones are left alone, or they would fill the list for ever.
const DAYS: i64 = 14;
/// An answer older than this says too little about now.
const STALE: Duration = Duration::from_secs(30 * 60);

const QUERY: &str = "query($mine: String!, $asked: String!) {
  mine: search(type: ISSUE, first: 30, query: $mine) { nodes { ...pr } }
  asked: search(type: ISSUE, first: 30, query: $asked) { nodes { ...pr } }
}
fragment pr on PullRequest {
  id url title number isDraft isCrossRepository headRefName headRefOid createdAt mergeable reviewDecision
  repository { nameWithOwner }
  commits(last: 1) { nodes { commit { committedDate authors(first: 5) { nodes { name } } statusCheckRollup { state contexts(last: 60) { nodes {
    __typename
    ... on CheckRun { name conclusion completedAt }
    ... on StatusContext { context state createdAt }
  } } } } } }
  comments(last: 30) { nodes { body authorAssociation createdAt url } }
  reviews(last: 15) { nodes { body authorAssociation createdAt url } }
  files(first: 100) { nodes { path changeType } pageInfo { hasNextPage } }
  timelineItems(last: 1, itemTypes: [REVIEW_REQUESTED_EVENT]) { nodes { ... on ReviewRequestedEvent { createdAt } } }
}";

/// One pull request, and what it needs.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Pull {
    pub id: String,
    pub url: String,
    pub title: String,
    /// `owner/name`.
    pub repo: String,
    pub number: i64,
    /// The person opened it.
    pub mine: bool,
    pub branch: String,
    /// Its branch is in another repository than the pull request.
    pub fork: bool,
    pub draft: bool,
    /// Who its newest commit says wrote it.
    pub authors: Vec<String>,
    /// Its newest commit.
    pub commit: String,
    /// When that was made.
    pub pushed: Option<i64>,
    /// What testing and reviewing it showed.
    pub proofs: Vec<Proof>,
    /// What deserves a look before it is merged.
    pub look: Vec<String>,
    /// The question an assistant waits with.
    pub asks: Option<Asks>,
    pub stage: Stage,
    pub detail: String,
    /// When it began to need the person, or when its checks began.
    pub since: Option<i64>,
}

impl Pull {
    /// A draft that is fine: nobody has to do anything, so only the board shows it.
    fn quiet(&self) -> bool {
        self.draft && self.since.is_none()
    }
}

static LAST: Mutex<Option<(Instant, Vec<Pull>)>> = Mutex::new(None);

pub fn is_on(conn: &Connection) -> AppResult<bool> {
    Ok(db::get_setting(conn, SETTING)?.as_deref() == Some("on"))
}

pub fn choose(conn: &Connection, on: bool) -> AppResult<()> {
    if !on {
        *LAST.lock().unwrap() = None;
        super::board::forget();
    }
    db::set_setting(conn, SETTING, if on { "on" } else { "off" })
}

pub fn status(conn: &Connection, signed_in: bool) -> AppResult<Status> {
    let ago = LAST.lock().unwrap().as_ref().map(|(at, _)| at.elapsed());
    let now = chrono::Utc::now().timestamp_millis();
    Ok(Status {
        id: ID.into(),
        name: NAME.into(),
        found: signed_in,
        choice: db::get_setting(conn, SETTING)?.unwrap_or_default(),
        plugin: true,
        heard: ago.is_some(),
        last: ago.map(|a| now - i64::try_from(a.as_millis()).unwrap_or(0)),
        reports: false,
        alerts: alerts::wanted(conn, ID)?,
        answers: None,
    })
}

/// Whether `gh` is there and signed in. It looks on this Mac only, and what
/// it would print is thrown away.
pub fn signed_in() -> bool {
    gitops::gh_path().is_some_and(|gh| {
        std::process::Command::new(gh)
            .args(["auth", "token", "--hostname", "github.com"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

/// Asks GitHub, and says whether it answered. When it can't be reached, the
/// last answer stays for a while.
pub async fn look() -> bool {
    let Some(gh) = gitops::gh_path() else {
        return false;
    };
    let after = (chrono::Utc::now() - chrono::Duration::days(DAYS)).format("%Y-%m-%d");
    let base = format!("is:pr is:open archived:false updated:>={after} sort:updated-desc");
    let fields = [
        ("query", QUERY.to_string()),
        ("mine", format!("{base} author:@me")),
        ("asked", format!("{base} review-requested:@me")),
    ];
    let Some(all) = ask(&gh, &fields).await.and_then(|v| parse(&v)) else {
        return false;
    };
    *LAST.lock().unwrap() = Some((Instant::now(), all));
    true
}

/// What GitHub answers to a query and its variables.
pub(super) async fn ask(gh: &std::path::Path, fields: &[(&str, String)]) -> Option<Value> {
    let ask = tokio::process::Command::new(gh)
        .args(["api", "graphql", "--hostname", "github.com"])
        .args(
            fields
                .iter()
                .flat_map(|(name, value)| ["-f".to_string(), format!("{name}={value}")]),
        )
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(Duration::from_secs(30), ask)
        .await
        .ok()?
        .ok()?;
    // One organization that refuses makes `gh` fail, and the rest still stands.
    let answer: Value = serde_json::from_slice(&out.stdout).ok()?;
    answer.get("data").cloned()
}

pub(super) fn time(v: &Value) -> Option<i64> {
    let at = chrono::DateTime::parse_from_rfc3339(v.as_str()?).ok()?;
    Some(at.timestamp_millis())
}

fn parse(data: &Value) -> Option<Vec<Pull>> {
    let nodes = |list: &str| data[list]["nodes"].as_array().cloned();
    let (mine, asked) = (nodes("mine")?, nodes("asked")?);
    let mut out: Vec<Pull> = mine
        .iter()
        .filter_map(|n| pull(n, false).or_else(|| draft(n)))
        .collect();
    for p in &mut out {
        p.mine = true;
    }
    for p in asked.iter().filter_map(|n| pull(n, true)) {
        if !out.iter().any(|o| o.id == p.id) {
            out.push(p);
        }
    }
    Some(out)
}

/// What a pull request needs, if anything. `asked` is one from somebody else
/// that waits for the person's review.
fn pull(n: &Value, asked: bool) -> Option<Pull> {
    let commit = &n["commits"]["nodes"][0]["commit"];
    let rollup = &commit["statusCheckRollup"];
    let checks = rollup["contexts"]["nodes"].as_array();
    let checks = || checks.into_iter().flatten();
    let pushed = time(&commit["committedDate"]).max(time(&n["createdAt"]));
    let done = checks()
        .filter_map(|c| time(&c["completedAt"]).or_else(|| time(&c["createdAt"])))
        .max()
        .max(pushed);
    let draft = n["isDraft"] == true;
    // An assistant stands still, so its question comes before anything else.
    // The words stay out of `detail`, which goes to lists and to other assistants.
    if !asked && let Some(a) = status::asks(n, pushed) {
        let detail = format!("{} waits for your answer", a.by);
        let since = Some(a.at);
        return Some(Pull {
            asks: Some(a),
            ..made(n, Stage::Waiting, detail, since)?
        });
    }
    let (stage, detail, since) = if asked {
        let at = time(&n["timelineItems"]["nodes"][0]["createdAt"]).or(pushed);
        (Stage::Waiting, "It asks for your review".into(), at)
    } else {
        match rollup["state"].as_str() {
            Some("FAILURE" | "ERROR") => {
                let failed: Vec<&str> = checks()
                    .filter(|c| {
                        matches!(
                            c["conclusion"].as_str().or(c["state"].as_str()),
                            Some(
                                "FAILURE"
                                    | "ERROR"
                                    | "TIMED_OUT"
                                    | "STARTUP_FAILURE"
                                    | "ACTION_REQUIRED"
                                    | "CANCELLED"
                            )
                        )
                    })
                    .filter_map(|c| c["name"].as_str().or(c["context"].as_str()))
                    .collect();
                let detail = match failed.as_slice() {
                    [] => "Its checks failed".into(),
                    [one] => format!("A check failed: {one}"),
                    [one, rest @ ..] => {
                        format!("{} checks failed: {one} and others", rest.len() + 1)
                    }
                };
                (Stage::Waiting, detail, done)
            }
            Some("PENDING" | "EXPECTED") => {
                (Stage::Working, "Its checks are running".into(), pushed)
            }
            // A draft that is fine isn't ready for anyone yet.
            _ if draft => {
                let (detail, _, at) = proof::verdict(&proof::proofs(n)).filter(|v| v.1)?;
                (Stage::Waiting, detail, at.max(done))
            }
            checked => {
                let blocked =
                    n["mergeable"] == "CONFLICTING" || n["reviewDecision"] == "CHANGES_REQUESTED";
                let approved = n["reviewDecision"] == "APPROVED";
                if !blocked
                    && let Some((detail, bad, at)) = proof::verdict(&proof::proofs(n))
                    && (bad || !approved)
                {
                    return made(n, Stage::Waiting, detail, at.max(done));
                }
                let detail = if n["mergeable"] == "CONFLICTING" {
                    "It conflicts with newer work"
                } else if n["reviewDecision"] == "CHANGES_REQUESTED" {
                    "A reviewer asked for changes"
                } else if n["reviewDecision"] == "APPROVED" {
                    "It is approved and ready to merge"
                } else if checked == Some("SUCCESS") {
                    "Its checks passed. It is ready for a review"
                } else {
                    "It is ready for a review"
                };
                (Stage::Waiting, detail.into(), done)
            }
        }
    };
    made(n, stage, detail, since)
}

/// A draft that needs nothing yet.
fn draft(n: &Value) -> Option<Pull> {
    (n["isDraft"] == true)
        .then(|| made(n, Stage::Working, "It is a draft".into(), None))
        .flatten()
}

fn made(n: &Value, stage: Stage, detail: String, since: Option<i64>) -> Option<Pull> {
    let authors = n["commits"]["nodes"][0]["commit"]["authors"]["nodes"].as_array();
    Some(Pull {
        id: n["id"].as_str()?.into(),
        url: address(n)?,
        title: n["title"].as_str()?.trim().into(),
        repo: n["repository"]["nameWithOwner"].as_str()?.into(),
        number: n["number"].as_i64().unwrap_or(0),
        mine: false,
        branch: n["headRefName"].as_str().unwrap_or_default().into(),
        fork: n["isCrossRepository"] != false,
        draft: n["isDraft"] == true,
        authors: authors
            .into_iter()
            .flatten()
            .filter_map(|a| Some(a["name"].as_str()?.into()))
            .collect(),
        commit: n["headRefOid"].as_str().unwrap_or_default().into(),
        pushed: time(&n["commits"]["nodes"][0]["commit"]["committedDate"]),
        proofs: proof::proofs(n),
        look: proof::look(n),
        asks: None,
        stage,
        detail,
        since,
    })
}

/// Where it is on GitHub. Any other address is refused.
pub(super) fn address(n: &Value) -> Option<String> {
    let url = n["url"].as_str()?;
    url.starts_with("https://github.com/").then(|| url.into())
}

pub(super) fn work(p: &Pull, projects: &[Project]) -> Work {
    let place = belongs_to_origin(&format!("github.com/{}", p.repo), projects);
    let name = p.repo.rsplit('/').next().unwrap_or(&p.repo);
    Work {
        source: ID.into(),
        app: Some(NAME.into()),
        detail: p.detail.clone(),
        project_id: place.map(|(id, _, _)| id.clone()),
        project_name: Some(place.map_or(name, |(_, n, _)| n).to_string()),
        started_at: (p.stage == Stage::Working).then_some(p.since).flatten(),
        since: (p.stage == Stage::Waiting).then_some(p.since).flatten(),
        action: Some("link".into()),
        link: Some(p.url.clone()),
        ..blank(
            format!("{ID}:{}", p.id),
            "pullRequest".into(),
            p.title.clone(),
            p.stage,
        )
    }
}

/// The pull requests from the last answer, while it is fresh enough.
pub fn pulls(conn: &Connection) -> AppResult<Vec<Work>> {
    if !is_on(conn)? {
        return Ok(Vec::new());
    }
    let projects = projects(conn)?;
    let all = seen(conn)?;
    let loud = all.iter().filter(|p| !p.quiet());
    Ok(loud.map(|p| work(p, &projects)).collect())
}

/// Every open one, quiet drafts too. A draft that an assistant left when it was
/// done with what Roost started waits for the person, like any other.
pub(super) fn seen(conn: &Connection) -> AppResult<Vec<Pull>> {
    let mut all = last();
    if all.iter().any(Pull::quiet) {
        let done = start::done(conn, chrono::Utc::now().timestamp_millis())?;
        for p in &mut all {
            finished(p, &done);
        }
    }
    Ok(all)
}

fn finished(p: &mut Pull, done: &[(Started, i64)]) {
    if !p.quiet() || !p.mine || p.fork {
        return;
    }
    let here = |s: &Started| {
        // `owner/name#12`, or a card of the person's own.
        let repo = s.card.rsplit_once('#').map(|(repo, _)| repo);
        s.branch == p.branch && repo.is_none_or(|r| r.eq_ignore_ascii_case(&p.repo))
    };
    let Some((_, at)) = done.iter().find(|(s, _)| here(s)) else {
        return;
    };
    let checked = proof::verdict(&p.proofs);
    p.draft = false;
    p.stage = Stage::Waiting;
    p.since = Some(*at).max(checked.as_ref().and_then(|c| c.2));
    p.detail = checked.map_or_else(
        || "The work is done, and its draft waits for you".into(),
        |c| c.0,
    );
}

fn last() -> Vec<Pull> {
    match LAST.lock().unwrap().as_ref() {
        Some((at, all)) if at.elapsed() < STALE => all.clone(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn node(id: &str, more: Value) -> Value {
        let mut n = json!({
            "id": id, "url": format!("https://github.com/Me/Garden/pull/{id}"), "title": "Sort seeds",
            "isDraft": false, "createdAt": "2026-01-01T10:00:00Z", "mergeable": "MERGEABLE",
            "reviewDecision": null, "repository": { "nameWithOwner": "Me/Garden" },
            "commits": { "nodes": [{ "commit": { "committedDate": "2026-01-01T09:00:00Z", "statusCheckRollup": null } }] },
            "timelineItems": { "nodes": [] },
        });
        n.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        n
    }

    fn checks(state: &str, list: Value) -> Value {
        json!({ "nodes": [{ "commit": { "committedDate": "2026-01-01T11:00:00Z",
            "statusCheckRollup": { "state": state, "contexts": { "nodes": list } } } }] })
    }

    fn says(n: &Value, asked: bool) -> Option<(Stage, String)> {
        pull(n, asked).map(|p| (p.stage, p.detail))
    }

    #[test]
    fn only_what_needs_the_person_waits() {
        let failed = json!([
            { "__typename": "CheckRun", "name": "Lint", "conclusion": "SUCCESS", "completedAt": "2026-01-01T11:05:00Z" },
            { "__typename": "CheckRun", "name": "Tests", "conclusion": "FAILURE", "completedAt": "2026-01-01T11:09:00Z" },
        ]);
        let red = node(
            "1",
            json!({ "commits": checks("FAILURE", failed), "isDraft": true }),
        );
        assert_eq!(
            says(&red, false),
            Some((Stage::Waiting, "A check failed: Tests".into()))
        );
        // It has waited since the last check was done, not since it was opened.
        assert_eq!(
            pull(&red, false).unwrap().since,
            time(&json!("2026-01-01T11:09:00Z"))
        );
        let going = node("1", json!({ "commits": checks("PENDING", json!([])) }));
        assert_eq!(says(&going, false).unwrap().0, Stage::Working);
        assert_eq!(says(&node("1", json!({ "isDraft": true })), false), None);
        assert_eq!(
            says(&node("1", json!({})), false).unwrap().1,
            "It is ready for a review"
        );
        assert_eq!(
            says(&node("1", json!({ "mergeable": "CONFLICTING" })), false)
                .unwrap()
                .1,
            "It conflicts with newer work"
        );
        assert_eq!(says(&going, true).unwrap().1, "It asks for your review");
    }

    #[test]
    fn a_draft_waits_once_what_roost_started_is_done() {
        use super::super::start;
        let conn = db::open_in_memory().unwrap();
        for (card, at) in [("me/garden#12", 5), ("me/other#12", 6), ("roost-7", 7)] {
            conn.execute("INSERT INTO board_starts (folder, card, job, session, branch, at) VALUES (?1, ?1, 'build', 'aaaaaaaa', 'outrein/' || ?1, ?2)", rusqlite::params![card, at]).unwrap();
        }
        let done = start::done(&conn, 1_000_000).unwrap();
        let on = |branch: &str, more: Value| {
            let mut n = node("1", more);
            (n["isDraft"], n["isCrossRepository"]) = (json!(true), json!(false));
            n["headRefName"] = json!(branch);
            let mut p = pull(&n, false).or_else(|| draft(&n)).unwrap();
            p.mine = true;
            finished(&mut p, &done);
            p
        };
        for (branch, at) in [("outrein/me/garden#12", 5), ("outrein/roost-7", 7)] {
            let p = on(branch, json!({}));
            assert_eq!(
                (p.stage, p.since, p.draft),
                (Stage::Waiting, Some(at), false)
            );
        }
        // Somebody else's branch, and one that only looks the same.
        for branch in ["codex/x", "outrein/me/other#12"] {
            assert!(on(branch, json!({})).quiet());
        }
        let going = json!({ "commits": checks("PENDING", json!([])) });
        assert!(on("outrein/roost-7", going).draft);
        // A result that found something waits in any draft.
        let bad = json!({ "headRefOid": "bbbbbbb222", "comments": { "nodes": [{ "body": "<!-- roost:test fail bbbbbbb -->",
            "authorAssociation": "OWNER", "createdAt": "2026-01-01T12:00:00Z", "url": "https://github.com/Me/Garden/pull/1" }] } });
        let p = on("codex/x", bad);
        assert_eq!(p.pushed, time(&json!("2026-01-01T09:00:00Z")));
        assert!(p.stage == Stage::Waiting && p.detail.starts_with("Testing found"));
    }

    #[test]
    fn a_result_speaks_for_a_pull_request_unless_its_checks_or_a_reviewer_say_no() {
        let with = |result: &str, more: Value| {
            let mut n = node("1", more);
            n["headRefOid"] = json!("bbbbbbb222");
            n["comments"] = json!({ "nodes": [{ "body": format!("<!-- roost:test {result} bbbbbbb -->"),
                "authorAssociation": "OWNER", "createdAt": "2026-01-01T12:00:00Z", "url": "https://github.com/Me/Garden/pull/1" }] });
            pull(&n, false).unwrap()
        };
        let p = with("fail", json!({}));
        assert_eq!(p.detail, "Testing found problems. Send it back to be fixed");
        assert_eq!(p.since, time(&json!("2026-01-01T12:00:00Z")));
        let red = json!({ "commits": checks("FAILURE", json!([])) });
        assert_eq!(with("pass", red).detail, "Its checks failed");
        let approved = || json!({ "reviewDecision": "APPROVED" });
        assert_eq!(
            with("pass", approved()).detail,
            "It is approved and ready to merge"
        );
        assert!(with("fail", approved()).detail.starts_with("Testing found"));
    }

    #[test]
    fn a_question_comes_first_and_its_words_stay_on_the_board() {
        let mut n = node(
            "1",
            json!({ "isDraft": true, "commits": checks("FAILURE", json!([])) }),
        );
        n["comments"] = json!({ "nodes": [{ "body": "<!-- roost:status waiting claude -->\nKeep the SECRET labels?",
            "authorAssociation": "OWNER", "createdAt": "2026-01-01T12:00:00Z", "url": "https://github.com/Me/Garden/pull/1#c" }] });
        let p = pull(&n, false).unwrap();
        assert!(!p.quiet());
        assert_eq!(p.since, time(&json!("2026-01-01T12:00:00Z")));
        assert_eq!(p.asks.as_ref().unwrap().text, "Keep the SECRET labels?");
        let w = work(&p, &[]);
        assert_eq!(
            (w.stage, w.detail.as_str()),
            (Stage::Waiting, "Claude waits for your answer")
        );
        assert!(!format!("{w:?}").contains("SECRET"));
        // Somebody else's pull request still asks for the review.
        assert_eq!(says(&n, true).unwrap().1, "It asks for your review");
    }

    #[test]
    fn a_pull_request_goes_to_the_project_with_its_repository() {
        let data = json!({
            "mine": { "nodes": [node("1", json!({})), {}] },
            "asked": { "nodes": [node("1", json!({})), node("2", json!({ "url": "javascript:alert(1)" }))] },
        });
        let all = parse(&data).unwrap();
        assert_eq!(all.len(), 1);
        assert!(all[0].mine);
        assert!(parse(&json!({ "mine": null })).is_none());
        // One that only asks for a review was opened by somebody else.
        let data = json!({ "mine": { "nodes": [] }, "asked": { "nodes": [node("1", json!({}))] } });
        assert!(!parse(&data).unwrap()[0].mine);

        let t = super::super::notes::tests::Temp::new();
        let git = |args: &[&str]| {
            let mut run = std::process::Command::new("git");
            run.arg("-C").arg(&t.0).args(args);
            assert!(run.output().unwrap().status.success());
        };
        git(&["init", "-q"]);
        git(&["remote", "add", "origin", "git@github.com:me/garden.git"]);
        let mine = [(
            "p1".to_string(),
            "My garden".to_string(),
            t.0.to_string_lossy().into_owned(),
        )];
        let w = work(&all[0], &mine);
        assert_eq!(
            (w.project_id.as_deref(), w.project_name.as_deref()),
            (Some("p1"), Some("My garden"))
        );
        assert!(w.who.is_none());
        let w = work(&all[0], &[]);
        assert_eq!(
            (w.project_id, w.project_name.as_deref()),
            (None, Some("Garden"))
        );
    }
}
