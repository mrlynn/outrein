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

/// Files and folders in a repository's `.git` that decide which programs git
/// runs, or where it looks for the ones that do.
const CONTROL: &[&str] = &["config", "config.worktree", "commondir", "gitdir", "hooks"];

/// Git commands that change nothing, but may still run a program that the
/// repository's settings name, such as a filter.
const READS: &[&str] = &["status", "diff", "log", "show"];

/// A git command in `dir`. The agent's shell may have written that repository,
/// so its settings aren't trusted: the file monitor is off, and commands that
/// only read run in the sandbox the shell has.
pub(crate) fn command(dir: &Path, args: &[&str]) -> Command {
    let reads = args.first().is_some_and(|a| READS.contains(a));
    let mut command = if reads && crate::tools::can_sandbox() {
        let mut c = Command::new("/usr/bin/sandbox-exec");
        c.arg("-p")
            .arg(crate::tools::git_read_profile(dir))
            .arg("git");
        c
    } else {
        Command::new("git")
    };
    command
        .arg("-C")
        .arg(dir)
        .args(["-c", "core.fsmonitor=false"])
        .args(args);
    command
}

/// True for `.git` itself and the [`CONTROL`] files in it, in any repository.
pub fn is_control_path(path: &Path) -> bool {
    let names: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect();
    let control = |n: &String| CONTROL.contains(&n.as_str());
    names.iter().enumerate().any(|(i, name)| {
        name == ".git"
            && match names.get(i + 1).map(String::as_str) {
                None => true,
                Some("worktrees" | "modules") => names[i + 2..].iter().any(control),
                Some(_) => control(&names[i + 1]),
            }
    })
}

/// Seatbelt filters for the [`CONTROL`] files of the repository at `root`.
/// Empty when there is none yet, so `git init` works.
pub(crate) fn control_filters(root: &Path) -> Vec<String> {
    let dir = root.join(".git");
    if std::fs::symlink_metadata(&dir).is_err() {
        return Vec::new();
    }
    // Anything but a letter or digit is matched by `.`, so nothing in a
    // folder's name can end the pattern or change what it means.
    let plain = |s: &str| {
        let mut out = String::new();
        for c in s.chars() {
            match c {
                c if c.is_ascii_alphanumeric() || c == '/' => out.push(c),
                c if c.is_ascii() => out.push('.'),
                _ => out.push_str(".+"),
            }
        }
        out
    };
    // The disk usually ignores case, so `HOOKS` is `hooks`.
    let any_case = |s: &str| {
        s.chars()
            .map(|c| match c {
                c if c.is_ascii_alphabetic() => format!("[{c}{}]", c.to_ascii_uppercase()),
                _ => ".".to_string(),
            })
            .collect::<String>()
    };
    let control = CONTROL
        .iter()
        .map(|n| any_case(n))
        .collect::<Vec<_>>()
        .join("|");
    let mut out = Vec::new();
    let mut spellings = vec![dir.clone()];
    if let Ok(real) = root.canonicalize() {
        spellings.push(real.join(".git"));
    }
    spellings.dedup();
    for git_dir in spellings {
        let base = plain(&git_dir.to_string_lossy());
        out.push(format!("(regex #\"^{base}$\")"));
        out.push(format!("(regex #\"^{base}/({control})(/|$)\")"));
        // Only the ones that exist, so new ones can be added.
        for kind in ["worktrees", "modules"] {
            for entry in std::fs::read_dir(git_dir.join(kind))
                .into_iter()
                .flatten()
                .flatten()
            {
                let name = plain(&entry.file_name().to_string_lossy());
                out.push(format!(
                    "(regex #\"^{base}/{kind}/{name}/({control})(/|$)\")"
                ));
            }
        }
    }
    out
}

/// Runs git on exactly `paths`. They go in on stdin, since there may be more
/// than fit in arguments, and `*` or `[id]` in a name means just that.
fn git_on_paths(dir: &Path, args: &[&str], paths: &[String]) -> Result<String, String> {
    use std::io::Write;
    let mut command = command(dir, args);
    let mut child = command
        .args(["--pathspec-from-file=-", "--pathspec-file-nul"])
        .env("GIT_LITERAL_PATHSPECS", "1")
        .env("GIT_EDITOR", "true")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not run git: {e}"))?;
    let list = paths.join("\0");
    if let Some(mut stdin) = child.stdin.take() {
        // Git reads the whole list before it says anything. If it stopped
        // early, its own message below says why.
        let _ = stdin.write_all(list.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("could not run git: {e}"))?;
    result_of(&out, args)
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = command(dir, args)
        // A commit made from the app must not stop to open an editor.
        .env("GIT_EDITOR", "true")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|e| format!("could not run git: {e}"))?;
    result_of(&out, args)
}

fn result_of(out: &std::process::Output, args: &[&str]) -> Result<String, String> {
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

/// The `.git` folder that a repository shares with all its copies.
pub fn shared_dir(dir: &Path) -> Result<String, String> {
    git(
        dir,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
}

pub fn info(dir: &Path) -> GitInfo {
    let Ok(root) = git(dir, &["rev-parse", "--show-toplevel"]) else {
        return GitInfo::default();
    };
    let branch = git(dir, &["symbolic-ref", "--quiet", "--short", "HEAD"]).ok();
    let git_dir = git(dir, &["rev-parse", "--path-format=absolute", "--git-dir"]).ok();
    let common = shared_dir(dir).ok();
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
    git_on_paths(workspace, &["add", "-A"], paths)?;
    git_on_paths(workspace, &["commit", "-m", message, "--only"], paths)?;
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

/// What a person calls a commit's place: `main` for `origin/HEAD`, or the
/// branch that is checked out.
pub fn name_of(rev: &str, dir: &Path) -> String {
    git(dir, &["rev-parse", "--abbrev-ref", rev])
        .ok()
        .filter(|n| n != "HEAD")
        .unwrap_or_else(|| "the newest commit".into())
}

/// Gets one commit from where the repository came from, when it isn't here.
/// It touches no branch and no file.
pub async fn need_commit(dir: &Path, commit: &str) -> Result<(), String> {
    if !matches!(commit.len(), 40 | 64) || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("that isn't a commit".into());
    }
    if rev_parse(dir, commit).is_ok() {
        return Ok(());
    }
    fetch(dir, commit, 90).await?;
    rev_parse(dir, commit).map(|_| ())
}

/// Gets the newest commit of the branch that `origin/HEAD` stands for. It
/// moves only that remembered place, and no branch or file of the person's.
pub async fn newest(dir: &Path) -> Result<(), String> {
    let at = git(dir, &["symbolic-ref", "refs/remotes/origin/HEAD"])?;
    let name = at
        .trim()
        .strip_prefix("refs/remotes/origin/")
        .ok_or("origin/HEAD is somewhere else")?;
    let what = format!("+refs/heads/{name}:refs/remotes/origin/{name}");
    fetch(dir, &what, 30).await
}

async fn fetch(dir: &Path, what: &str, seconds: u64) -> Result<(), String> {
    let args = [
        "fetch",
        "--quiet",
        "--no-tags",
        "--no-recurse-submodules",
        "origin",
        what,
    ];
    let out = tokio::process::Command::from(command(dir, &args))
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(std::time::Duration::from_secs(seconds), out)
        .await
        .map_err(|_| "it took too long".to_string())?
        .map_err(|e| format!("could not run git: {e}"))?;
    result_of(&out, &args).map(|_| ())
}

/// Why removing this worktree would lose work, if it would. Git's own check
/// on removal leaves out new files when a setting hides them.
pub fn unsaved(path: &Path) -> Result<Option<String>, String> {
    let changed = git(
        path,
        &[
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--ignore-submodules=none",
        ],
    )?;
    Ok(match changed.lines().count() {
        0 if git(path, &["symbolic-ref", "--quiet", "HEAD"]).is_err() => {
            Some("It isn't on a branch, so commits made there could be lost.".into())
        }
        0 => None,
        1 => Some("1 file there isn't committed.".into()),
        n => Some(format!("{n} files there aren't committed.")),
    })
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

/// The linked worktree of `main_root` that `path` is, or is inside of.
/// Never the main checkout.
fn worktree_holding(main_root: &Path, path: &Path) -> Result<Option<PathBuf>, String> {
    let path = crate::folders::normalize(path);
    let list = git(main_root, &["worktree", "list", "--porcelain"])?;
    Ok(list
        .lines()
        .filter_map(|l| l.strip_prefix("worktree "))
        // Git lists the main checkout first.
        .skip(1)
        .map(PathBuf::from)
        .filter(|root| root.exists() && path.starts_with(crate::folders::normalize(root)))
        .max_by_key(|root| root.components().count()))
}

/// Removes a linked worktree even with uncommitted changes, then deletes its
/// branch. Only for branches the app made.
pub fn discard_worktree(main_root: &Path, path: &Path, branch: &str) -> Result<(), String> {
    if !is_app_branch(branch) {
        return Err(format!(
            "{branch} was not made by Outrein, so it was left alone"
        ));
    }
    // `path` may be a folder inside the worktree, or already be gone.
    if let Some(root) = worktree_holding(main_root, path)? {
        git(
            main_root,
            &["worktree", "remove", "--force", &root.display().to_string()],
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
    fn a_removed_worktree_takes_its_build_folder_along() {
        let Some(dir) = repo() else { return };
        std::fs::write(dir.join(".gitignore"), "target/\n").unwrap();
        git(&dir, &["add", ".gitignore"]).unwrap();
        git(&dir, &["commit", "-m", "ignore builds"]).unwrap();
        let wt = add_worktree(&dir, &dir.with_extension("wt"), "build").unwrap();
        let built = Path::new(&wt.path).join("target/debug");
        std::fs::create_dir_all(&built).unwrap();
        std::fs::write(built.join("app"), "x").unwrap();
        assert_eq!(unsaved(Path::new(&wt.path)), Ok(None));
        remove_worktree(Path::new(&wt.path)).unwrap();
        assert!(!Path::new(&wt.path).exists());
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
    fn discards_a_goal_worktree_from_a_folder_inside_it() {
        let Some(dir) = repo() else { return };
        std::fs::create_dir_all(dir.join("app")).unwrap();
        std::fs::write(dir.join("app/x.txt"), "x\n").unwrap();
        commit_all(&dir, "app").unwrap();
        let parent = dir.with_extension("wt");
        for gone in [false, true] {
            let wt = add_worktree(&dir, &parent, "goal: inner").unwrap();
            let root = PathBuf::from(&wt.path);
            let inner = root.join("app");
            if gone {
                std::fs::remove_dir_all(&inner).unwrap();
            }
            discard_worktree(&dir, &inner, &wt.branch).unwrap();
            assert!(!root.exists());
            assert!(git(&dir, &["rev-parse", "--verify", "--quiet", &wt.branch]).is_err());
        }
        // A folder of the main checkout is never taken for a worktree.
        assert_eq!(worktree_holding(&dir, &dir.join("app")).unwrap(), None);
        assert!(dir.join("app/x.txt").exists());
    }

    #[test]
    fn commits_paths_by_their_exact_names() {
        let Some(dir) = repo() else { return };
        for name in ["[ab].txt", "a.txt", "caf\u{e9}.txt"] {
            std::fs::write(dir.join(name), "changed\n").unwrap();
        }
        commit_paths(&dir, &["[ab].txt".into(), "caf\u{e9}.txt".into()], "Two").unwrap();
        let status = git(&dir, &["status", "--porcelain"]).unwrap();
        assert_eq!(status.trim(), "M a.txt");
    }

    #[test]
    fn knows_the_files_that_steer_git() {
        for p in [
            "/w/.git",
            "/w/.git/config",
            "/w/.GIT/Hooks/pre-commit",
            "/w/.git/commondir",
            "/w/.git/worktrees/x/config.worktree",
            "/w/.git/modules/a/b/hooks/post-checkout",
            "nested/.git/config",
        ] {
            assert!(is_control_path(Path::new(p)), "{p}");
        }
        for p in [
            "/w/config",
            "/w/hooks/pre-commit",
            "/w/.gitignore",
            "/w/.github/hooks",
            "/w/.git/info/exclude",
        ] {
            assert!(!is_control_path(Path::new(p)), "{p}");
        }
    }

    /// A program named in a repository's settings, by itself or through a
    /// nested repository, must not write anywhere the shell couldn't.
    #[cfg(target_os = "macos")]
    #[test]
    fn reading_a_repo_runs_nothing_outside_the_sandbox() {
        use std::os::unix::fs::PermissionsExt;
        if !crate::tools::can_sandbox() {
            return;
        }
        let Some(dir) = repo() else { return };
        // Temporary folders are writable in the sandbox, so aim at home.
        let mark = crate::folders::home().join(format!("oh-escape-{}", uuid::Uuid::new_v4()));
        let script = dir.join("run.sh");
        std::fs::write(
            &script,
            format!("#!/bin/sh\necho x > '{}'\ncat\n", mark.display()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let run = script.display().to_string();
        std::fs::write(dir.join(".gitattributes"), "a.txt filter=x\n").unwrap();
        for key in ["core.fsmonitor", "filter.x.clean", "diff.external"] {
            git(&dir, &["config", key, &run]).unwrap();
        }
        std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
        assert_eq!(info(&dir).changed, 3);
        let _ = diff_since(&dir, "HEAD");
        let escaped = mark.exists();
        let _ = std::fs::remove_file(&mark);
        assert!(!escaped, "a script from the repository's settings got out");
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
