//! Branches on GitHub that have no pull request yet. An assistant in the cloud
//! pushes one before anything else of its work can be seen.
//!
//! Only branches in the repository itself count, because pushing there needs
//! write access. Like the rest from GitHub, they are only read and kept in
//! memory.

use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use super::github::{ask, time};

/// One whose last commit is older isn't being worked on.
const DAYS: i64 = 14;
/// How many times 100 branches are read of each repository.
const PAGES: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Branch {
    /// `owner/name`.
    pub repo: String,
    /// The branch that pull requests go to.
    pub base: String,
    pub name: String,
    /// When its newest commit was made.
    pub at: i64,
    pub authors: Vec<String>,
}

/// What a card shows of one.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardBranch {
    pub repo: String,
    pub base: String,
    pub name: String,
    pub at: i64,
}

impl Branch {
    pub fn shown(&self) -> CardBranch {
        CardBranch {
            repo: self.repo.clone(),
            base: self.base.clone(),
            name: self.name.clone(),
            at: self.at,
        }
    }

    /// Who its name says works on it: `codex/12-sort-seeds`.
    pub fn owner(&self) -> Option<String> {
        Some(self.name.split_once('/')?.0.into())
    }
}

/// The query for the next page of these repositories, and its variables.
fn question(pages: &[(String, Option<String>)]) -> Vec<(String, String)> {
    let (mut vars, mut parts, mut fields) = (Vec::new(), String::new(), Vec::new());
    for (i, (repo, after)) in pages.iter().enumerate() {
        let (owner, name) = repo.split_once('/').unwrap_or((repo, ""));
        vars.push(format!("$o{i}: String!, $n{i}: String!, $a{i}: String"));
        parts += &format!(
            "r{i}: repository(owner: $o{i}, name: $n{i}) {{ nameWithOwner viewerPermission
               defaultBranchRef {{ name target {{ oid }} }}
               refs(refPrefix: \"refs/heads/\", first: 100, after: $a{i}) {{ pageInfo {{ hasNextPage endCursor }} nodes {{
                 name associatedPullRequests(first: 1) {{ totalCount }}
                 target {{ oid ... on Commit {{ committedDate authors(first: 5) {{ nodes {{ name }} }} }} }}
               }} }} }}\n"
        );
        fields.push((format!("o{i}"), owner.to_string()));
        fields.push((format!("n{i}"), name.to_string()));
        if let Some(after) = after {
            fields.push((format!("a{i}"), after.clone()));
        }
    }
    let query = format!("query({}) {{\n{parts}}}", vars.join(", "));
    fields.push(("query".into(), query));
    fields
}

/// Asks GitHub. Nothing when it didn't answer, so that the last answer stays.
pub(super) async fn look(gh: &Path, repos: &[String]) -> Option<Vec<Branch>> {
    let after = chrono::Utc::now().timestamp_millis() - DAYS * 24 * 3_600_000;
    let mut next: Vec<(String, Option<String>)> = repos.iter().map(|r| (r.clone(), None)).collect();
    let mut out = Vec::new();
    for _ in 0..PAGES {
        if next.is_empty() {
            break;
        }
        let fields = question(&next);
        let fields: Vec<(&str, String)> = fields
            .iter()
            .map(|(k, v)| (k.as_str(), v.clone()))
            .collect();
        let data = ask(gh, &fields).await?;
        let (found, more) = parse(&data, &next, after)?;
        out.extend(found);
        next = more;
    }
    Some(out)
}

type Page = (Vec<Branch>, Vec<(String, Option<String>)>);

/// The branches of one answer, and the repositories that have more.
fn parse(data: &Value, asked: &[(String, Option<String>)], after: i64) -> Option<Page> {
    data.as_object()?;
    let (mut out, mut more) = (Vec::new(), Vec::new());
    for (i, (name, _)) in asked.iter().enumerate() {
        let repo = &data[format!("r{i}")];
        // The work in a repository somebody else keeps isn't the person's.
        if !matches!(
            repo["viewerPermission"].as_str(),
            Some("ADMIN" | "MAINTAIN" | "WRITE" | "TRIAGE")
        ) {
            continue;
        }
        let page = &repo["refs"]["pageInfo"];
        if page["hasNextPage"] == true
            && let Some(end) = page["endCursor"].as_str()
        {
            more.push((name.clone(), Some(end.into())));
        }
        let nodes = repo["refs"]["nodes"].as_array().into_iter().flatten();
        out.extend(
            nodes
                .filter_map(|n| branch(n, repo))
                .filter(|b| b.at > after),
        );
    }
    Some((out, more))
}

fn branch(n: &Value, repo: &Value) -> Option<Branch> {
    let base = &repo["defaultBranchRef"];
    let (name, to) = (n["name"].as_str()?, base["name"].as_str()?);
    // One that had a pull request is told by that, also after it was merged.
    if n["associatedPullRequests"]["totalCount"].as_i64()? > 0 {
        return None;
    }
    // Nothing was done on it yet.
    if name == to || n["target"]["oid"] == base["target"]["oid"] {
        return None;
    }
    let authors = n["target"]["authors"]["nodes"].as_array();
    Some(Branch {
        repo: repo["nameWithOwner"].as_str()?.into(),
        base: to.into(),
        name: name.into(),
        at: time(&n["target"]["committedDate"])?,
        authors: authors
            .into_iter()
            .flatten()
            .filter_map(|a| Some(a["name"].as_str()?.into()))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn node(name: &str, oid: &str, day: &str, pulls: i64) -> Value {
        json!({ "name": name, "associatedPullRequests": { "totalCount": pulls },
            "target": { "oid": oid, "committedDate": format!("{day}T10:00:00Z"), "authors": { "nodes": [{ "name": "Claude" }] } } })
    }

    fn repo(may: &str, nodes: Value, end: Option<&str>) -> Value {
        json!({ "nameWithOwner": "Me/Garden", "viewerPermission": may,
            "defaultBranchRef": { "name": "main", "target": { "oid": "aa" } },
            "refs": { "pageInfo": { "hasNextPage": end.is_some(), "endCursor": end }, "nodes": nodes } })
    }

    #[test]
    fn only_new_work_without_a_pull_request_counts() {
        let asked: Vec<(String, Option<String>)> = ["me/garden", "them/park", "me/gone"]
            .map(|r| (r.to_string(), None))
            .into();
        let data = json!({
            "r0": repo("ADMIN", json!([
                node("main", "aa", "2026-01-20", 0),
                node("claude/12-sort", "bb", "2026-01-20", 0),
                node("13-merged-before", "cc", "2026-01-20", 1),
                node("14-just-made", "aa", "2026-01-20", 0),
                node("15-long-ago", "dd", "2025-01-20", 0),
            ]), Some("next")),
            "r1": repo("READ", json!([node("16-theirs", "ee", "2026-01-20", 0)]), Some("more")),
            "r2": null,
        });
        let after = time(&json!("2026-01-10T00:00:00Z")).unwrap();
        let (found, more) = parse(&data, &asked, after).unwrap();
        let names: Vec<&str> = found.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["claude/12-sort"]);
        assert_eq!(found[0].base, "main");
        assert_eq!(found[0].authors, ["Claude"]);
        // Only the person's own repository is read on.
        assert_eq!(more, [("me/garden".to_string(), Some("next".to_string()))]);
        assert!(parse(&Value::Null, &asked, after).is_none());
    }

    /// Writes the question out, so that it can be checked against GitHub's schema.
    #[test]
    fn the_question_goes_on_where_the_last_page_ended() {
        let fields = question(&[
            ("me/garden".into(), None),
            ("me/site".into(), Some("next".into())),
        ]);
        let of = |name: &str| fields.iter().find(|(k, _)| k == name).map(|(_, v)| v);
        assert_eq!(of("a0"), None);
        assert_eq!(of("a1").unwrap(), "next");
        assert_eq!(of("n1").unwrap(), "site");
        if let Ok(to) = std::env::var("OUTREIN_WRITE_BRANCHES") {
            std::fs::write(to, of("query").unwrap()).unwrap();
        }
    }
}
