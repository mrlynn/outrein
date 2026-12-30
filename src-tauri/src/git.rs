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
pub const BRANCH_PREFIX: &str = "outrein/";

/// The prefix branches had before the app was renamed from OpenHarness. They
/// still count as the app's own.
pub const OLD_BRANCH_PREFIX: &str = "openharness/";

/// Whether the app made this branch, under its current name or its old one.
pub fn is_app_branch(branch: &str) -> bool {
    branch.starts_with(BRANCH_PREFIX) || branch.starts_with(OLD_BRANCH_PREFIX)
}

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
    add_worktree_at(repo, parent, name, "HEAD")
}

/// [`add_worktree`] starting from `base` (a branch, tag or commit) instead of HEAD.
pub fn add_worktree_at(
    repo: &Path,
    parent: &Path,
    name: &str,
    start: &str,
) -> Result<Worktree, String> {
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
        git(&root, &["worktree", "add", "-b", &branch, &path_str, start])?;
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

/// The full commit id of HEAD.
/// The commit `rev` names, in full.
pub fn rev_parse(dir: &Path, rev: &str) -> Result<String, String> {
    git(
        dir,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{rev}^{{commit}}"),
        ],
    )
    .map(|s| s.trim().to_string())
}

/// Adds a detached worktree at `rev`, for building a commit as it is.
pub fn add_detached_worktree(repo: &Path, path: &Path, rev: &str) -> Result<(), String> {
    let path_str = path.display().to_string();
    git(repo, &["worktree", "add", "--detach", &path_str, rev]).map(|_| ())
}

/// Removes a worktree whatever its state. For throwaway build trees only.
pub fn force_remove_worktree(repo: &Path, path: &Path) -> Result<(), String> {
    let path_str = path.display().to_string();
    git(repo, &["worktree", "remove", "--force", &path_str]).map(|_| ())
}

/// Files that differ between two commits.
pub fn changed_between(dir: &Path, from: &str, to: &str) -> Result<Vec<String>, String> {
    Ok(
        git(dir, &["diff", "--name-only", &format!("{from}..{to}")])?
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect(),
    )
}

pub fn head_sha(dir: &Path) -> Result<String, String> {
    git(dir, &["rev-parse", "HEAD"])
}

/// Stages everything (respecting .gitignore) and commits it. `Ok(None)` when
/// there was nothing to commit. Returns the short commit id.
pub fn commit_all(dir: &Path, message: &str) -> Result<Option<String>, String> {
    git(dir, &["add", "-A"])?;
    if git(dir, &["diff", "--cached", "--quiet"]).is_ok() {
        return Ok(None);
    }
    git(dir, &["commit", "-q", "--no-verify", "-m", message.trim()])?;
    git(dir, &["rev-parse", "--short", "HEAD"]).map(Some)
}

/// Files that differ between `base` and the working tree, tracked or new.
pub fn changed_files(dir: &Path, base: &str) -> Result<Vec<String>, String> {
    let mut files: Vec<String> = git(dir, &["diff", "--name-only", base])?
        .lines()
        .map(str::to_string)
        .collect();
    for f in git(dir, &["ls-files", "--others", "--exclude-standard"])?.lines() {
        if !files.iter().any(|x| x == f) {
            files.push(f.to_string());
        }
    }
    files.retain(|f| !f.trim().is_empty());
    Ok(files)
}

/// `git diff --stat` and the full diff from `base` to the working tree.
pub fn diff_since(dir: &Path, base: &str) -> Result<(String, String), String> {
    let stat = git(dir, &["diff", "--stat", base])?;
    let patch = git(dir, &["diff", base])?;
    Ok((stat, patch))
}

/// Merges `branch` into whatever `main_root` has checked out, with a merge
/// commit. Refuses when that checkout has uncommitted changes, and aborts
/// a merge that conflicts so the checkout is left as it was.
pub fn merge_branch(main_root: &Path, branch: &str, message: &str) -> Result<String, String> {
    let dirty = git(
        main_root,
        &["status", "--porcelain", "--untracked-files=no"],
    )?;
    if !dirty.trim().is_empty() {
        return Err(format!(
            "{} has uncommitted changes in {}. Commit or stash them, then merge again.",
            main_root.display(),
            name_files(&dirty)
        ));
    }
    if let Err(e) = git(main_root, &["merge", "--no-ff", "-m", message, branch]) {
        let _ = git(main_root, &["merge", "--abort"]);
        return Err(format!(
            "the merge did not go through, so it was undone: {e}"
        ));
    }
    git(main_root, &["rev-parse", "--short", "HEAD"])
}

/// The files in `git status --porcelain` output, the first three by name.
fn name_files(status: &str) -> String {
    // Each line is two letters of state, a space, then the path.
    let files: Vec<&str> = status.lines().filter_map(|l| l.get(3..)).collect();
    let shown = files[..files.len().min(3)].join(", ");
    match files.len().saturating_sub(3) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

/// Removes a linked worktree even with uncommitted changes, then deletes its
/// branch. Only for branches the app made.
pub fn discard_worktree(main_root: &Path, path: &Path, branch: &str) -> Result<(), String> {
    if !is_app_branch(branch) {
        return Err(format!(
            "{branch} was not made by Outrein, so it was left alone"
        ));
    }
    if path.exists() {
        git(
            main_root,
            &["worktree", "remove", "--force", &path.display().to_string()],
        )?;
    }
    let _ = git(main_root, &["worktree", "prune"]);
    git(main_root, &["branch", "-D", branch])?;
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
    fn names_the_files_in_the_way() {
        assert_eq!(name_files(" M a.txt\n M dir/b c.txt"), "a.txt, dir/b c.txt");
        assert_eq!(
            name_files(" M a\nMM b\n D c\n M d\n M e"),
            "a, b, c and 2 more"
        );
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
        assert_eq!(wt.branch, "outrein/fix-the-csv-parser");
        let wt_info = info(Path::new(&wt.path));
        assert!(wt_info.is_worktree);
        assert_eq!(wt_info.branch.as_deref(), Some(wt.branch.as_str()));
        let again = add_worktree(&dir, &parent, "Fix the CSV parser!").unwrap();
        assert_eq!(again.branch, "outrein/fix-the-csv-parser-2");
        assert!(remove_worktree(&dir).is_err());
        remove_worktree(Path::new(&wt.path)).unwrap();
        assert!(!Path::new(&wt.path).exists());
        // The branch stays.
        assert!(
            git(
                &dir,
                &["rev-parse", "--verify", "outrein/fix-the-csv-parser"]
            )
            .is_ok()
        );
    }

    #[test]
    fn commits_everything_diffs_and_merges_a_goal_branch() {
        let Some(dir) = repo() else { return };
        let parent = dir.with_extension("wt");
        let base = head_sha(&dir).unwrap();
        let wt = add_worktree(&dir, &parent, "goal: fix it").unwrap();
        let wt_path = PathBuf::from(&wt.path);
        assert_eq!(commit_all(&wt_path, "nothing").unwrap(), None);
        std::fs::write(wt_path.join("a.txt"), "fixed\n").unwrap();
        std::fs::write(wt_path.join("c.txt"), "new\n").unwrap();
        let mut files = changed_files(&wt_path, &base).unwrap();
        files.sort();
        assert_eq!(files, vec!["a.txt".to_string(), "c.txt".to_string()]);
        assert!(commit_all(&wt_path, "Goal turn 1").unwrap().is_some());
        assert!(changed_files(&wt_path, "HEAD").unwrap().is_empty());
        let (stat, patch) = diff_since(&wt_path, &base).unwrap();
        assert!(stat.contains("2 files changed"), "{stat}");
        assert!(patch.contains("+fixed"), "{patch}");

        // A dirty main checkout refuses the merge.
        std::fs::write(dir.join("b.txt"), "dirty\n").unwrap();
        let refused = merge_branch(&dir, &wt.branch, "Merge goal").unwrap_err();
        assert!(refused.contains("changes in b.txt. Commit"), "{refused}");
        git(&dir, &["checkout", "--", "b.txt"]).unwrap();
        merge_branch(&dir, &wt.branch, "Merge goal").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt")).unwrap(),
            "fixed\n"
        );
        discard_worktree(&dir, &wt_path, &wt.branch).unwrap();
        assert!(git(&dir, &["rev-parse", "--verify", "--quiet", &wt.branch]).is_err());
    }

    #[test]
    fn discards_a_dirty_goal_worktree_and_its_branch() {
        let Some(dir) = repo() else { return };
        let parent = dir.with_extension("wt");
        let wt = add_worktree(&dir, &parent, "goal: throw away").unwrap();
        let wt_path = PathBuf::from(&wt.path);
        std::fs::write(wt_path.join("a.txt"), "half done\n").unwrap();
        assert!(discard_worktree(&dir, &wt_path, "main").is_err());
        discard_worktree(&dir, &wt_path, &wt.branch).unwrap();
        assert!(!wt_path.exists());
        assert!(git(&dir, &["rev-parse", "--verify", "--quiet", &wt.branch]).is_err());
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "one\n");
    }

    #[test]
    fn slugs_make_branch_names() {
        assert_eq!(slug("Add a --json flag"), "add-a-json-flag");
        assert_eq!(slug("???"), "chat");
    }
}
