//! What shows that a pull request is good: the results of testing and of
//! reviewing it, which assistants leave as comments on it, and the parts of the
//! change that deserve a look before it is merged.
//!
//! A result counts only from the owner, a member or a collaborator, and only
//! for the commit it names. Its words are shown as plain text and kept in memory.

use std::collections::HashSet;

use serde::Serialize;
use serde_json::Value;

use super::github::{address, time};

/// After this many commits that failed, the person decides how to go on.
pub const ROUNDS: usize = 2;
const LINES: usize = 12;
const LINE: usize = 240;

/// One result, from a comment that has a line such as
/// `<!-- roost:test pass f4e8e95 codex -->`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proof {
    /// `test` or `review`.
    pub job: String,
    pub pass: bool,
    /// Whether it is about the newest commit.
    pub current: bool,
    /// Who the comment says did it: the key of an assistant.
    pub by: Option<String>,
    pub at: Option<i64>,
    pub link: String,
    /// What was tried and what happened.
    pub lines: Vec<String>,
    #[serde(skip)]
    commit: String,
}

/// Every result on a pull request, the newest last.
pub fn proofs(n: &Value) -> Vec<Proof> {
    let head = n["headRefOid"].as_str().unwrap_or_default();
    let list = |name: &str| n[name]["nodes"].as_array().into_iter().flatten();
    let mut out: Vec<Proof> = list("comments")
        .chain(list("reviews"))
        .filter(|c| trusted(c))
        .filter_map(|c| proof(c, head))
        .collect();
    out.sort_by_key(|p| p.at);
    out
}

/// Whether somebody with a role in the repository wrote it. Anyone can comment
/// on a public one.
pub(super) fn trusted(c: &Value) -> bool {
    matches!(
        c["authorAssociation"].as_str(),
        Some("OWNER" | "MEMBER" | "COLLABORATOR")
    )
}

fn proof(c: &Value, head: &str) -> Option<Proof> {
    let body = c["body"].as_str()?;
    // Only a line of its own counts, so that quoting one changes nothing.
    let (at, mark) = body.lines().enumerate().find_map(|(i, l)| {
        let l = l.trim().strip_prefix("<!-- roost:")?;
        Some((i, l.strip_suffix("-->")?.trim()))
    })?;
    let words: Vec<&str> = mark.split_whitespace().collect();
    let (job, result, commit) = (*words.first()?, *words.get(1)?, *words.get(2)?);
    if !matches!(job, "test" | "review") || !matches!(result, "pass" | "fail") {
        return None;
    }
    if commit.len() < 7 || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let commit = commit.to_lowercase();
    let lines = body.lines().skip(at + 1).map(|l| {
        let l = l.trim();
        let l = l.strip_prefix("- ").or(l.strip_prefix("* ")).unwrap_or(l);
        l.chars().take(LINE).collect::<String>()
    });
    Some(Proof {
        job: job.into(),
        pass: result == "pass",
        current: head.starts_with(&commit),
        by: words.get(3).map(|w| (*w).to_string()),
        at: time(&c["createdAt"]),
        link: address(c)?,
        lines: lines
            .filter(|l| !l.is_empty() && !l.starts_with("<!--"))
            .take(LINES)
            .collect(),
        commit,
    })
}

/// The newest result of a job for the newest commit.
fn now<'a>(all: &'a [Proof], job: &str) -> Option<&'a Proof> {
    all.iter().rev().find(|p| p.job == job && p.current)
}

/// The results that say what is wrong with the newest commit.
pub fn bad(all: &[Proof]) -> Vec<&Proof> {
    let both = ["test", "review"].into_iter().filter_map(|j| now(all, j));
    both.filter(|p| !p.pass).collect()
}

/// How many commits failed so far. The same commit can be named shorter.
pub fn rounds(all: &[Proof]) -> usize {
    all.iter()
        .filter(|p| !p.pass)
        .map(|p| &p.commit[..7])
        .collect::<HashSet<_>>()
        .len()
}

/// What the results say about a pull request that is ready otherwise, whether
/// that is bad news, and since when. Nothing when nobody checked it.
pub fn verdict(all: &[Proof]) -> Option<(String, bool, Option<i64>)> {
    let (test, review) = (now(all, "test"), now(all, "review"));
    let failed = |p: Option<&Proof>| p.is_some_and(|p| !p.pass);
    let at = test.map(|p| p.at).max(review.map(|p| p.at)).flatten();
    if failed(test) || failed(review) {
        let n = rounds(all);
        let what = match (failed(test), failed(review)) {
            (true, true) => "Testing and the review found problems",
            (true, false) => "Testing found problems",
            _ => "The review found problems",
        };
        let next = if n >= ROUNDS {
            format!("{what}, for the {} time. Decide how to go on", nth(n))
        } else {
            format!("{what}. Send it back to be fixed")
        };
        return Some((next, true, at));
    }
    let text = match (test, review) {
        (Some(_), Some(_)) => "Tested and reviewed. It is ready to merge",
        (Some(_), None) => "Tested. It isn't reviewed yet",
        (None, Some(_)) => "Reviewed. It isn't tested yet",
        (None, None) if all.is_empty() => return None,
        (None, None) => "It changed since it was checked",
    };
    Some((text.into(), false, at))
}

fn nth(n: usize) -> String {
    match n {
        2 => "second".into(),
        3 => "third".into(),
        _ => format!("{n}th"),
    }
}

/// Parts of the change that are easy to miss and hard to take back.
pub fn look(n: &Value) -> Vec<String> {
    let files: Vec<(&str, bool)> = n["files"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| Some((f["path"].as_str()?, f["changeType"] == "DELETED")))
        .collect();
    let any = |f: &dyn Fn(&str) -> bool| files.iter().any(|(p, _)| f(&p.to_lowercase()));
    let name = |p: &str| p.rsplit('/').next().unwrap_or(p).to_string();
    let mut out: Vec<String> = Vec::new();
    if any(&|p| p.starts_with(".github/workflows/") || p.starts_with(".github/actions/")) {
        out.push("It changes the checks that run on GitHub".into());
    }
    let test = |p: &str| {
        let p = p.to_lowercase();
        p.contains(".test.")
            || p.contains(".spec.")
            || p.contains("_test.")
            || p.split('/')
                .any(|d| matches!(d, "test" | "tests" | "__tests__"))
    };
    if files.iter().any(|(p, gone)| *gone && test(p)) {
        out.push("It deletes tests".into());
    }
    if any(&|p| {
        p.split('/')
            .any(|d| matches!(d, "migrations" | "migrate") || name(d).starts_with("schema."))
    }) {
        out.push("It changes the layout of the database".into());
    }
    if any(&|p| {
        matches!(
            name(p).as_str(),
            "package.json"
                | "cargo.toml"
                | "go.mod"
                | "pyproject.toml"
                | "requirements.txt"
                | "gemfile"
        )
    }) {
        out.push("It changes a file that lists dependencies".into());
    }
    if n["files"]["pageInfo"]["hasNextPage"] == true {
        out.push(format!(
            "It has many files, and only the first {} were looked at",
            files.len()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn comment(who: &str, minute: u32, body: &str) -> Value {
        json!({ "body": body, "authorAssociation": who, "createdAt": format!("2026-01-01T10:{minute:02}:00Z"),
            "url": "https://github.com/me/garden/pull/1#issuecomment-1" })
    }

    fn all(comments: Value) -> Vec<Proof> {
        proofs(&json!({ "headRefOid": "bbbbbbb222", "comments": { "nodes": comments } }))
    }

    #[test]
    fn a_result_says_who_did_it_and_what_was_tried() {
        let p = all(json!([comment(
            "OWNER",
            1,
            "Done.\n<!-- roost:test pass BBBBBBB codex -->\n**Tested**\n\n- Search for é: found\n<!-- more -->",
        )]));
        assert_eq!(p.len(), 1);
        assert!(p[0].pass && p[0].current);
        assert_eq!(p[0].by.as_deref(), Some("codex"));
        assert_eq!(p[0].lines, ["**Tested**", "Search for é: found"]);
        // One left as a review counts too.
        let r = proofs(&json!({ "headRefOid": "bbbbbbb222", "reviews": { "nodes": [
            comment("MEMBER", 1, "<!-- roost:review fail bbbbbbb -->") ] } }));
        assert_eq!(
            (r[0].job.as_str(), r[0].pass, &r[0].by),
            ("review", false, &None)
        );
    }

    #[test]
    fn a_result_from_a_stranger_or_without_its_commit_counts_for_nothing() {
        let good = "<!-- roost:test pass bbbbbbb -->";
        for (who, body) in [
            ("NONE", good),
            ("CONTRIBUTOR", good),
            ("OWNER", "> <!-- roost:test pass bbbbbbb -->"),
            ("OWNER", "<!-- roost:test pass -->"),
            ("OWNER", "<!-- roost:test pass b -->"),
            ("OWNER", "<!-- roost:test maybe bbbbbbb -->"),
            ("OWNER", "<!-- roost:merge pass bbbbbbb -->"),
        ] {
            assert!(
                all(json!([comment(who, 1, body)])).is_empty(),
                "{who} {body}"
            );
        }
    }

    #[test]
    fn the_verdict_goes_by_the_newest_result_for_the_newest_commit() {
        let say = |bodies: &[&str]| {
            let list: Vec<Value> = bodies
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    comment(
                        "OWNER",
                        u32::try_from(i).unwrap(),
                        &format!("<!-- roost:{b} -->"),
                    )
                })
                .collect();
            verdict(&all(json!(list))).map(|(text, bad, _)| (text, bad))
        };
        let is = |text: &str, bad: bool| Some((text.to_string(), bad));
        assert_eq!(say(&[]), None);
        assert_eq!(
            say(&["test pass bbbbbbb"]),
            is("Tested. It isn't reviewed yet", false)
        );
        assert_eq!(
            say(&[
                "test fail bbbbbbb",
                "test pass bbbbbbb",
                "review pass bbbbbbb"
            ]),
            is("Tested and reviewed. It is ready to merge", false)
        );
        assert_eq!(
            say(&["test pass aaaaaaa", "review pass aaaaaaa"]),
            is("It changed since it was checked", false)
        );
        // Two jobs that fail on one commit are one round.
        assert_eq!(
            say(&["test fail bbbbbbb", "review fail bbbbbbb22"]),
            is(
                "Testing and the review found problems. Send it back to be fixed",
                true
            )
        );
        assert_eq!(
            say(&["test fail aaaaaaa", "review fail bbbbbbb"]),
            is(
                "The review found problems, for the second time. Decide how to go on",
                true
            )
        );
    }

    #[test]
    fn what_deserves_a_look_comes_from_the_files() {
        let of = |files: Value| look(&json!({ "files": { "nodes": files } }));
        assert!(
            of(json!([
                { "path": "src/latest.rs", "changeType": "DELETED" },
                { "path": "src/schematic.ts", "changeType": "MODIFIED" },
                { "path": "tests/a.rs", "changeType": "MODIFIED" },
            ]))
            .is_empty()
        );
        assert_eq!(
            of(json!([
                { "path": ".github/workflows/ci.yml", "changeType": "MODIFIED" },
                { "path": "src/a.test.ts", "changeType": "DELETED" },
                { "path": "db/migrations/2.sql", "changeType": "ADDED" },
                { "path": "site/package.json", "changeType": "MODIFIED" },
            ]))
            .len(),
            4
        );
    }
}
