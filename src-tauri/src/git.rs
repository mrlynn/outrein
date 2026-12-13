//! Git, where the workspace is a repository: commit what a changeset applied,
//! and run a chat in its own worktree so the agent's edits stay on a branch.
//!
//! Everything goes through the `git` command line the user already has, with
//! their own config, so commits carry their name and hooks run as usual.
//! Pull requests are out of scope.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

/// Branches the app creates for worktrees start with this.
pub const BRANCH_PREFIX: &str = "openharness/";

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitInfo {
    pub is_repo: bool,
    /// The top of the working tree.
    pub root: Option<String>,
    pub branch: Option<String>,
    /// True when this folder is a linked worktree, not the main checkout.
    pub is_worktree: bool,
    /// The main checkout, when this is a linked worktree.
    pub main_root: Option<String>,
    /// Files with uncommitted changes.
    pub changed: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    pub path: String,
    pub branch: String,
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        // A commit made from the app must not stop to open an editor.
        .env("GIT_EDITOR", "true")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|e| format!("could not run git: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let err = if err.is_empty() {
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        } else {
            err
        };
        Err(if err.is_empty() {
            format!("git {} failed", args.first().unwrap_or(&""))
        } else {
            err
        })
    }
}

pub fn info(dir: &Path) -> GitInfo {
    let Ok(root) = git(dir, &["rev-parse", "--show-toplevel"]) else {
        return GitInfo::default();
    };
    let branch = git(dir, &["symbolic-ref", "--quiet", "--short", "HEAD"]).ok();
    let git_dir = git(dir, &["rev-parse", "--path-format=absolute", "--git-dir"]).ok();
    let common = git(
        dir,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .ok();
    let is_worktree = matches!((&git_dir, &common), (Some(a), Some(b)) if a != b);
    let main_root = if is_worktree {
        common
            .as_deref()
            .map(Path::new)
            .and_then(Path::parent)
            .map(|p| p.display().to_string())
    } else {
        None
    };
    let changed = git(dir, &["status", "--porcelain"])
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count() as u32)
        .unwrap_or(0);
    GitInfo {
        is_repo: true,
        root: Some(root),
        branch,
        is_worktree,
        main_root,
        changed,
    }
}

/// Commits exactly `paths` (relative to `workspace`), including deletions,
/// and nothing else that happens to be staged. Returns the short commit id.
pub fn commit_paths(workspace: &Path, paths: &[String], message: &str) -> Result<String, String> {
    let message = message.trim();
    if message.is_empty() {
        return Err("write a commit message".into());
    }
    if paths.is_empty() {
        return Err("nothing was applied, so there is nothing to commit".into());
    }
    let mut add = vec!["add", "-A", "--"];
    add.extend(paths.iter().map(String::as_str));
    git(workspace, &add)?;
    let mut commit = vec!["commit", "-m", message, "--only", "--"];
    commit.extend(paths.iter().map(String::as_str));
    git(workspace, &commit)?;
    git(workspace, &["rev-parse", "--short", "HEAD"])
}

/// A branch name from free text: lowercase words joined by `-`.
pub fn slug(text: &str) -> String {
    let words: Vec<String> = text
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(6)
        .map(str::to_string)
        .collect();
    let joined = words.join("-");
    if joined.is_empty() {
        "chat".into()
    } else {
        joined
            .chars()
            .take(40)
            .collect::<String>()
            .trim_end_matches('-')
            .to_string()
    }
}

/// Adds a worktree for `repo` on a new branch from its current HEAD, under
/// `parent`. The branch name gets a number when one is taken.
pub fn add_worktree(repo: &Path, parent: &Path, name: &str) -> Result<Worktree, String> {
    let info = info(repo);
    let root = info
        .root
        .ok_or_else(|| "this folder is not in a git repository".to_string())?;
    let root = PathBuf::from(root);
    let repo_name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "repo".into());
    let base = slug(name);
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    for n in 1..100 {
        let suffix = if n == 1 {
            String::new()
        } else {
            format!("-{n}")
        };
        let branch = format!("{BRANCH_PREFIX}{base}{suffix}");
        let path = parent.join(format!("{repo_name}-{base}{suffix}"));
        if path.exists() || git(&root, &["rev-parse", "--verify", "--quiet", &branch]).is_ok() {
            continue;
        }
        let path_str = path.display().to_string();
        git(
            &root,
            &["worktree", "add", "-b", &branch, &path_str, "HEAD"],
        )?;
        return Ok(Worktree {
            path: path_str,
            branch,
        });
    }
    Err("could not find a free branch name".into())
}

/// Removes a linked worktree. The branch and its commits stay. Refuses when
/// the worktree has uncommitted changes, as git does.
pub fn remove_worktree(path: &Path) -> Result<(), String> {
    let info = info(path);
    if !info.is_worktree {
        return Err("this folder is not a linked worktree, so it was left alone".into());
    }
    let main = info
        .main_root
        .ok_or_else(|| "could not find the main checkout".to_string())?;
    git(
        Path::new(&main),
        &["worktree", "remove", &path.display().to_string()],
    )?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A fresh repository with one commit, or `None` when git is missing.
    pub(crate) fn repo() -> Option<PathBuf> {
        let dir = std::env::temp_dir().join(format!("oh-git-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).ok()?;
        git(&dir, &["init", "-q", "-b", "main"]).ok()?;
        git(&dir, &["config", "user.email", "test@example.com"]).ok()?;
        git(&dir, &["config", "user.name", "Test"]).ok()?;
        git(&dir, &["config", "commit.gpgsign", "false"]).ok()?;
        std::fs::write(dir.join("a.txt"), "one\n").ok()?;
        std::fs::write(dir.join("b.txt"), "two\n").ok()?;
        git(&dir, &["add", "."]).ok()?;
        git(&dir, &["commit", "-q", "-m", "init"]).ok()?;
        Some(dir)
    }

    #[test]
    fn info_on_a_plain_folder_says_not_a_repo() {
        let dir = std::env::temp_dir().join(format!("oh-nogit-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!info(&dir).is_repo);
    }

    #[test]
    fn commits_only_the_applied_paths() {
        let Some(dir) = repo() else { return };
        std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
        std::fs::write(dir.join("new.txt"), "new\n").unwrap();
        std::fs::remove_file(dir.join("b.txt")).unwrap();
        // The user's own unrelated edit, staged, must stay out of the commit.
        std::fs::write(dir.join("mine.txt"), "mine\n").unwrap();
        git(&dir, &["add", "mine.txt"]).unwrap();
        let info_before = info(&dir);
        assert!(info_before.is_repo);
        assert_eq!(info_before.branch.as_deref(), Some("main"));
        assert_eq!(info_before.changed, 4);

        let sha = commit_paths(
            &dir,
            &["a.txt".into(), "new.txt".into(), "b.txt".into()],
            "Apply edits",
        )
        .unwrap();
        assert!(!sha.is_empty());
        let files = git(&dir, &["show", "--name-status", "--format=", "HEAD"]).unwrap();
        assert!(files.contains("M\ta.txt"), "{files}");
        assert!(files.contains("A\tnew.txt"), "{files}");
        assert!(files.contains("D\tb.txt"), "{files}");
        assert!(!files.contains("mine.txt"), "{files}");
        let status = git(&dir, &["status", "--porcelain"]).unwrap();
        assert!(status.contains("A  mine.txt"), "{status}");
        assert!(commit_paths(&dir, &["a.txt".into()], "  ").is_err());
    }

    #[test]
    fn adds_and_removes_a_worktree_on_its_own_branch() {
        let Some(dir) = repo() else { return };
        let parent = dir.with_extension("wt");
        let wt = add_worktree(&dir, &parent, "Fix the CSV parser!").unwrap();
        assert_eq!(wt.branch, "openharness/fix-the-csv-parser");
        let wt_info = info(Path::new(&wt.path));
        assert!(wt_info.is_worktree);
        assert_eq!(wt_info.branch.as_deref(), Some(wt.branch.as_str()));
        let again = add_worktree(&dir, &parent, "Fix the CSV parser!").unwrap();
        assert_eq!(again.branch, "openharness/fix-the-csv-parser-2");
        assert!(remove_worktree(&dir).is_err());
        remove_worktree(Path::new(&wt.path)).unwrap();
        assert!(!Path::new(&wt.path).exists());
        // The branch stays.
        assert!(
            git(
                &dir,
                &["rev-parse", "--verify", "openharness/fix-the-csv-parser"]
            )
            .is_ok()
        );
    }

    #[test]
    fn slugs_make_branch_names() {
        assert_eq!(slug("Add a --json flag"), "add-a-json-flag");
        assert_eq!(slug("???"), "chat");
    }
}
