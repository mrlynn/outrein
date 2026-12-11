//! `.gitignore` matching for workspace walks. Rules come from the workspace
//! root `.gitignore` and from `.gitignore` files in directories we enter.
//! A path is ignored when the last matching rule says so, and children of an
//! ignored directory are ignored unless a later rule puts them back.

use std::path::{Path, PathBuf};

use regex::Regex;

#[derive(Debug)]
struct Rule {
    /// Directory that owned the `.gitignore`, relative to the workspace, or empty for the root.
    prefix: String,
    negated: bool,
    dir_only: bool,
    regex: Regex,
}

#[derive(Debug, Default)]
pub struct Rules {
    rules: Vec<Rule>,
}

impl Rules {
    pub fn from_root(root: &Path) -> Self {
        let mut rules = Self::default();
        rules.add_dir(root, "");
        rules
    }

    /// Loads `.gitignore` files from the workspace root down to `dir`.
    pub fn covering(root: &Path, dir: &Path) -> Self {
        let mut rules = Self::from_root(root);
        let Ok(rel) = dir.strip_prefix(root) else {
            return rules;
        };
        let mut acc = PathBuf::from(root);
        let mut prefix = String::new();
        for part in rel.components() {
            let part = part.as_os_str().to_string_lossy();
            acc.push(part.as_ref());
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(&part);
            rules.add_dir(&acc, &prefix);
        }
        rules
    }

    /// Parses a directory's `.gitignore` and appends its rules. Returns how many
    /// rules were present before, so a walker can `truncate` when leaving the directory.
    pub fn add_dir(&mut self, dir: &Path, prefix: &str) -> usize {
        let mark = self.rules.len();
        let path = dir.join(".gitignore");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return mark;
        };
        let text = if text.len() > 64 * 1024 {
            text.chars().take(64 * 1024).collect()
        } else {
            text
        };
        self.rules.extend(compile(&text, prefix));
        mark
    }

    pub fn truncate(&mut self, len: usize) {
        self.rules.truncate(len);
    }

    pub fn ignored(&self, rel: &str, is_dir: bool) -> bool {
        let rel = rel.trim_matches('/');
        if rel.is_empty() {
            return false;
        }
        if rel.split('/').any(|p| p == ".git") {
            return true;
        }
        match self.last_match(rel, is_dir) {
            Some(ignored) => ignored,
            None => match rel.rsplit_once('/') {
                Some((parent, _)) => self.ignored(parent, true),
                None => false,
            },
        }
    }

    fn last_match(&self, rel: &str, is_dir: bool) -> Option<bool> {
        let mut found = None;
        for rule in &self.rules {
            if rule.matches(rel, is_dir) {
                found = Some(!rule.negated);
            }
        }
        found
    }
}

impl Rule {
    fn matches(&self, rel: &str, is_dir: bool) -> bool {
        let Some(local) = local_rel(rel, &self.prefix) else {
            return false;
        };
        if local.is_empty() {
            return false;
        }
        if self.regex.is_match(local) {
            return !self.dir_only || is_dir;
        }
        false
    }
}

fn local_rel<'a>(rel: &'a str, prefix: &str) -> Option<&'a str> {
    if prefix.is_empty() {
        return Some(rel);
    }
    if rel == prefix {
        return Some("");
    }
    let rest = rel.strip_prefix(prefix)?;
    rest.strip_prefix('/')
}

fn compile(text: &str, prefix: &str) -> Vec<Rule> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let Some(rule) = compile_line(raw, prefix) else {
            continue;
        };
        out.push(rule);
    }
    out
}

fn compile_line(raw: &str, prefix: &str) -> Option<Rule> {
    let mut line = raw.trim_end_matches(['\r', ' ']);
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let negated = line.starts_with('!');
    if negated {
        line = &line[1..];
    }
    let dir_only = line.ends_with('/');
    if dir_only {
        line = &line[..line.len() - 1];
    }
    if line.is_empty() {
        return None;
    }
    let anchored = line.starts_with('/');
    if anchored {
        line = &line[1..];
    }
    let any_level = !anchored && !line.contains('/');
    let source = if any_level {
        format!("**/{line}")
    } else {
        line.to_string()
    };
    let regex = Regex::new(&glob_to_regex(&source)).ok()?;
    Some(Rule {
        prefix: prefix.to_string(),
        negated,
        dir_only,
        regex,
    })
}

/// Turns a gitignore glob into an anchored regex. `**` crosses directories.
pub fn glob_to_regex(pat: &str) -> String {
    let mut re = String::from("^");
    let chars: Vec<char> = pat.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '*' && chars.get(i + 1) == Some(&'*') {
            if chars.get(i + 2) == Some(&'/') {
                re.push_str("(?:.*/)?");
                i += 3;
            } else {
                re.push_str(".*");
                i += 2;
            }
            continue;
        }
        match chars[i] {
            '*' => re.push_str("[^/]*"),
            '?' => re.push_str("[^/]"),
            c => re.push_str(&regex::escape(&c.to_string())),
        }
        i += 1;
    }
    re.push('$');
    re
}

/// Compiles a glob the way the `glob` tool interprets it: a pattern with no `/`
/// matches at any depth (`*.rs` finds `src/main.rs`).
pub fn glob_pattern(pattern: &str) -> Result<Regex, String> {
    let pattern = pattern.trim().trim_start_matches('/');
    if pattern.is_empty() {
        return Err("glob pattern is empty".into());
    }
    let source = if pattern.contains('/') {
        pattern.to_string()
    } else {
        format!("**/{pattern}")
    };
    Regex::new(&glob_to_regex(&source)).map_err(|e| e.to_string())
}

/// Workspace-relative path using `/`, for ignore checks and tool output.
pub fn rel_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(text: &str) -> Rules {
        Rules {
            rules: compile(text, ""),
        }
    }

    #[test]
    fn star_log_and_negation() {
        let r = rules("*.log\n!keep.log\n");
        assert!(r.ignored("debug.log", false));
        assert!(r.ignored("src/debug.log", false));
        assert!(!r.ignored("keep.log", false));
        assert!(!r.ignored("src/keep.log", false));
        assert!(!r.ignored("readme.md", false));
    }

    #[test]
    fn directory_only_and_anchored() {
        let r = rules("node_modules/\n/secret.txt\n");
        assert!(r.ignored("node_modules", true));
        assert!(r.ignored("src/node_modules", true));
        assert!(r.ignored("node_modules/leftpad/index.js", false));
        assert!(r.ignored("src/node_modules/pkg/a.js", false));
        assert!(!r.ignored("node_modules", false));
        assert!(r.ignored("secret.txt", false));
        assert!(!r.ignored("sub/secret.txt", false));
    }

    #[test]
    fn slash_pattern_is_relative_to_its_file() {
        let r = rules("src/*.rs\n");
        assert!(r.ignored("src/main.rs", false));
        assert!(!r.ignored("src/bin/main.rs", false));
        assert!(!r.ignored("main.rs", false));
    }

    #[test]
    fn nested_gitignore_can_unignore() {
        let dir = std::env::temp_dir().join(format!("oh-ign-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join(".gitignore"), "*.log\n").unwrap();
        std::fs::write(dir.join("sub/.gitignore"), "!keep.log\n").unwrap();
        let root = dir.canonicalize().unwrap();
        let rules = Rules::covering(&root, &root.join("sub"));
        assert!(rules.ignored("sub/debug.log", false));
        assert!(!rules.ignored("sub/keep.log", false));
        assert!(rules.ignored("debug.log", false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dot_git_is_always_ignored() {
        let r = rules("");
        assert!(r.ignored(".git", true));
        assert!(r.ignored(".git/config", false));
        assert!(r.ignored("src/.git/objects", false));
    }

    #[test]
    fn glob_pattern_matches_any_depth_without_a_slash() {
        let re = glob_pattern("*.rs").unwrap();
        assert!(re.is_match("main.rs"));
        assert!(re.is_match("src/main.rs"));
        assert!(!re.is_match("src/main.ts"));
        let nested = glob_pattern("src/*.rs").unwrap();
        assert!(nested.is_match("src/main.rs"));
        assert!(!nested.is_match("src/bin/main.rs"));
    }
}
