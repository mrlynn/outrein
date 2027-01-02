//! Bounded, read-only GitHub REST observations. No token handling and no shell.
use super::*;
use std::{future::Future, process::Stdio, time::Duration};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Locator {
    pub repository: String,
    pub number: i64,
}
impl Locator {
    pub fn parse(text: &str) -> AppResult<Self> {
        let text = text.trim();
        let (repository, number) = if let Some(rest) = text.strip_prefix("https://github.com/") {
            let (repo, n) = rest
                .split_once("/issues/")
                .ok_or_else(|| error("Use a GitHub issue URL or owner/repo#number."))?;
            (repo, n)
        } else {
            text.split_once('#')
                .ok_or_else(|| error("Use a GitHub issue URL or owner/repo#number."))?
        };
        let parts: Vec<_> = repository.split('/').collect();
        if parts.len() != 2
            || parts.iter().any(|s| {
                s.is_empty()
                    || *s == "."
                    || *s == ".."
                    || !s
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
            })
        {
            return Err(error("Use a GitHub owner/repository."));
        }
        let number = number
            .parse::<i64>()
            .map_err(|_| error("Use a positive issue number."))?;
        if number <= 0 {
            return Err(error("Use a positive issue number."));
        }
        Ok(Self {
            repository: repository.into(),
            number,
        })
    }
    fn path(&self) -> String {
        format!("repos/{}/issues/{}", self.repository, self.number)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub identity: store::IssueIdentity,
    pub title: String,
    pub body: String,
    pub state: String,
    pub updated_at: String,
    pub milestone: Option<String>,
    pub labels: Vec<String>,
    pub sub_issue_count: Option<u64>,
}
impl Issue {
    fn parse(v: &serde_json::Value) -> AppResult<Self> {
        let string = |key| {
            v[key]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| error("GitHub returned an incomplete issue."))
        };
        if !v["pull_request"].is_null() {
            return Err(error("Import an issue, not a pull request."));
        }
        let locator = Locator::parse(&string("html_url")?)?;
        let number = v["number"]
            .as_i64()
            .ok_or_else(|| error("Missing issue number."))?;
        let state = string("state")?;
        if locator.number != number || !["open", "closed"].contains(&state.as_str()) {
            return Err(error("Unresolved issue identity or state."));
        }
        Ok(Self {
            identity: store::IssueIdentity {
                host: "github.com".into(),
                node_id: string("node_id")?,
                repository: locator.repository,
                number,
            },
            title: string("title")?,
            body: if v["body"].is_null() {
                String::new()
            } else {
                string("body")?
            },
            state,
            updated_at: string("updated_at")?,
            milestone: v["milestone"]["title"].as_str().map(str::to_owned),
            sub_issue_count: v["sub_issues_summary"]["total"].as_u64(),
            labels: v["labels"]
                .as_array()
                .ok_or_else(|| error("Missing issue labels."))?
                .iter()
                .map(|l| {
                    l["name"]
                        .as_str()
                        .map(str::to_owned)
                        .ok_or_else(|| error("Invalid issue label."))
                })
                .collect::<AppResult<_>>()?,
        })
    }
    pub fn content(&self, at: i64) -> store::RevisionInput {
        // Keep the complete bounded body; never truncate acceptance criteria.
        let criteria = self
            .body
            .lines()
            .filter_map(|line| {
                let s = line.trim();
                s.strip_prefix("- [ ] ")
                    .or_else(|| s.strip_prefix("- [x] "))
                    .map(str::to_owned)
            })
            .collect();
        store::RevisionInput {
            title: self.title.clone(),
            instructions: self.body.clone(),
            acceptance_criteria: criteria,
            project_id: None,
            source_snapshot_id: None,
            created_at: at,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Observation {
    pub parent: Option<Issue>,
    pub children: Vec<Issue>,
    pub children_complete: bool,
    pub blockers: BTreeMap<String, Vec<Issue>>,
    pub errors: Vec<String>,
}

/// Each endpoint has its own completeness: a failure never becomes an empty graph.
async fn pages<F, Fut>(path: &str, get: &mut F) -> (Vec<Issue>, bool)
where
    F: FnMut(String) -> Fut,
    Fut: Future<Output = AppResult<serde_json::Value>>,
{
    let mut issues = BTreeMap::new();
    for page in 1..=20 {
        let Ok(v) = get(format!("{path}?per_page=100&page={page}")).await else {
            return (issues.into_values().collect(), false);
        };
        let Some(rows) = v.as_array() else {
            return (issues.into_values().collect(), false);
        };
        for row in rows {
            let Ok(issue) = Issue::parse(row) else {
                return (issues.into_values().collect(), false);
            };
            if let Some(old) = issues.insert(issue.identity.node_id.clone(), issue.clone())
                && old != issue
            {
                return (issues.into_values().collect(), false);
            }
        }
        if rows.len() < 100 {
            return (issues.into_values().collect(), true);
        }
    }
    (issues.into_values().collect(), false)
}

pub async fn observe<F, Fut>(locator: &Locator, mut get: F) -> Observation
where
    F: FnMut(String) -> Fut,
    Fut: Future<Output = AppResult<serde_json::Value>>,
{
    let mut result = Observation::default();
    match get(locator.path()).await.and_then(|v| Issue::parse(&v)) {
        Ok(parent) => result.parent = Some(parent),
        Err(_) => {
            result
                .errors
                .push("Parent unavailable; retained the last observation.".into());
            return result;
        }
    }
    let (children, complete) = pages(&format!("{}/sub_issues", locator.path()), &mut get).await;
    result.children = children;
    let complete = complete
        && result
            .parent
            .as_ref()
            .and_then(|p| p.sub_issue_count)
            .is_none_or(|count| count == result.children.len() as u64);
    result.children_complete = complete;
    if !complete {
        result.errors.push(
            "Child list incomplete or over 2,000 entries; retained previously imported tasks."
                .into(),
        );
    }
    // Fetch relationship endpoints explicitly, including those of the integration issue.
    for issue in result.parent.iter().chain(result.children.iter()) {
        let path = Locator {
            repository: issue.identity.repository.clone(),
            number: issue.identity.number,
        }
        .path();
        let (blockers, complete) =
            pages(&format!("{path}/dependencies/blocked_by"), &mut get).await;
        if complete {
            result
                .blockers
                .insert(issue.identity.node_id.clone(), blockers);
        } else {
            result.errors.push(format!(
                "Dependencies unavailable for {}#{}; cached relationships remain last known.",
                issue.identity.repository, issue.identity.number
            ));
        }
    }
    result
}

pub async fn fetch(locator: &Locator) -> Observation {
    observe(locator, |path| async move {
        let gh = crate::gitops::gh_path().ok_or_else(|| error("GitHub CLI is unavailable."))?;
        let out = tokio::time::timeout(
            Duration::from_secs(30),
            tokio::process::Command::new(gh)
                .args(["api", "--method", "GET", "--hostname", "github.com", &path])
                .env("GH_PROMPT_DISABLED", "1")
                .stdin(Stdio::null())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .map_err(|_| error("GitHub timed out."))?
        .map_err(|_| error("GitHub is unavailable."))?;
        if !out.status.success() || out.stdout.len() > 8 * 1024 * 1024 {
            return Err(error("GitHub response unavailable or too large."));
        }
        serde_json::from_slice(&out.stdout).map_err(|_| error("GitHub returned invalid JSON."))
    })
    .await
}
