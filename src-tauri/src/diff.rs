//! Unified diffs for edit previews. The approval card and the tool card render
//! this instead of the raw tool arguments.

use std::path::Path;

use serde_json::Value;

use crate::tools;

const CONTEXT: usize = 3;
const MAX_DIFF: usize = 24_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
    Keep,
    Del,
    Ins,
}

struct LineOp<'a> {
    op: Op,
    text: &'a str,
}

/// Builds a unified diff of `old` against `new`.
/// `old_existed` selects a `/dev/null` header for files the edit would create.
pub fn unified(path: &str, old: &str, new: &str, old_existed: bool) -> String {
    if old == new {
        return format!("No changes to `{path}`.");
    }
    let (old_lines, old_nl) = split_lines(old);
    let (new_lines, new_nl) = split_lines(new);
    let ops = lcs_ops(&old_lines, &new_lines);
    let hunks = hunks(&ops);
    if hunks.is_empty() {
        return format!("Only the trailing newline of `{path}` would change.");
    }
    let mut out = String::new();
    if old_existed {
        out.push_str(&format!("--- a/{path}\n"));
    } else {
        out.push_str("--- /dev/null\n");
    }
    out.push_str(&format!("+++ b/{path}\n"));
    for hunk in hunks {
        let (old_start, old_count) = range(hunk.old_start, hunk.old_lines.len());
        let (new_start, new_count) = range(hunk.new_start, hunk.new_lines.len());
        out.push_str(&format!(
            "@@ -{old_start},{old_count} +{new_start},{new_count} @@\n"
        ));
        for (marker, text) in &hunk.body {
            out.push(*marker);
            out.push_str(text);
            out.push('\n');
        }
    }
    if old_nl != new_nl {
        out.push_str("\\ No newline at end of file\n");
    }
    cap(out)
}

struct Hunk<'a> {
    old_start: usize,
    new_start: usize,
    old_lines: Vec<&'a str>,
    new_lines: Vec<&'a str>,
    body: Vec<(char, &'a str)>,
}

fn range(start: usize, count: usize) -> (usize, usize) {
    if count == 0 { (0, 0) } else { (start, count) }
}

fn split_lines(s: &str) -> (Vec<&str>, bool) {
    if s.is_empty() {
        return (Vec::new(), true);
    }
    let ended = s.ends_with('\n');
    let mut lines: Vec<&str> = s.split('\n').collect();
    if ended {
        lines.pop();
    }
    for line in &mut lines {
        if let Some(stripped) = line.strip_suffix('\r') {
            *line = stripped;
        }
    }
    (lines, ended)
}

fn lcs_ops<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<LineOp<'a>> {
    let n = old.len();
    let m = new.len();
    if n.saturating_mul(m) > 1_500 * 1_500 {
        return coarse(old, new);
    }
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if old[i] == new[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut ops = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if old[i] == new[j] {
            ops.push(LineOp {
                op: Op::Keep,
                text: old[i],
            });
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            ops.push(LineOp {
                op: Op::Del,
                text: old[i],
            });
            i += 1;
        } else {
            ops.push(LineOp {
                op: Op::Ins,
                text: new[j],
            });
            j += 1;
        }
    }
    while i < n {
        ops.push(LineOp {
            op: Op::Del,
            text: old[i],
        });
        i += 1;
    }
    while j < m {
        ops.push(LineOp {
            op: Op::Ins,
            text: new[j],
        });
        j += 1;
    }
    ops
}

/// Too large for a full LCS: show the file as removed and added.
fn coarse<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<LineOp<'a>> {
    let mut ops = Vec::with_capacity(old.len() + new.len());
    for text in old {
        ops.push(LineOp { op: Op::Del, text });
    }
    for text in new {
        ops.push(LineOp { op: Op::Ins, text });
    }
    ops
}

fn hunks<'a>(ops: &[LineOp<'a>]) -> Vec<Hunk<'a>> {
    let changes: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|(_, op)| op.op != Op::Keep)
        .map(|(i, _)| i)
        .collect();
    if changes.is_empty() {
        return Vec::new();
    }
    let mut groups = Vec::new();
    let mut start = changes[0];
    let mut end = changes[0];
    for &idx in &changes[1..] {
        let gap = ops[end + 1..idx]
            .iter()
            .filter(|op| op.op == Op::Keep)
            .count();
        if gap <= CONTEXT * 2 {
            end = idx;
        } else {
            groups.push((start, end));
            start = idx;
            end = idx;
        }
    }
    groups.push((start, end));

    groups
        .into_iter()
        .map(|(start, end)| {
            let from = start.saturating_sub(CONTEXT);
            let to = (end + 1 + CONTEXT).min(ops.len());
            let (old_start, new_start) = line_numbers_at(ops, from);
            let slice = &ops[from..to];
            let mut old_lines = Vec::new();
            let mut new_lines = Vec::new();
            let mut body = Vec::new();
            for op in slice {
                match op.op {
                    Op::Keep => {
                        old_lines.push(op.text);
                        new_lines.push(op.text);
                        body.push((' ', op.text));
                    }
                    Op::Del => {
                        old_lines.push(op.text);
                        body.push(('-', op.text));
                    }
                    Op::Ins => {
                        new_lines.push(op.text);
                        body.push(('+', op.text));
                    }
                }
            }
            Hunk {
                old_start,
                new_start,
                old_lines,
                new_lines,
                body,
            }
        })
        .collect()
}

fn line_numbers_at(ops: &[LineOp<'_>], idx: usize) -> (usize, usize) {
    let mut old = 1usize;
    let mut new = 1usize;
    for op in &ops[..idx] {
        match op.op {
            Op::Keep => {
                old += 1;
                new += 1;
            }
            Op::Del => old += 1,
            Op::Ins => new += 1,
        }
    }
    (old, new)
}

fn cap(mut diff: String) -> String {
    if diff.len() <= MAX_DIFF {
        return diff;
    }
    let mut end = MAX_DIFF;
    while !diff.is_char_boundary(end) {
        end -= 1;
    }
    diff.truncate(end);
    diff.push_str("\n… [diff truncated]");
    diff
}

fn path_arg(args: &Value) -> Option<&str> {
    args.get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn raw<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

/// Diff the model is about to apply, or `None` when this tool does not edit a file.
pub fn preview(workspace: Option<&Path>, tool: &str, args: &Value) -> Option<String> {
    match tool {
        "write_file" => Some(preview_write(workspace, args)),
        "search_replace" => Some(preview_replace(workspace, args)),
        _ => None,
    }
}

fn preview_write(workspace: Option<&Path>, args: &Value) -> String {
    let Some(path) = path_arg(args) else {
        return "Could not preview this edit: missing `path`.".into();
    };
    let Some(content) = raw(args, "content").map(str::trim) else {
        return "Could not preview this edit: missing `content`.".into();
    };
    let Some(ws) = workspace else {
        return unified(path, "", content, false);
    };
    match read_text(ws, path) {
        Read::Missing => unified(path, "", content, false),
        Read::Text(old) => unified(path, &old, content, true),
        Read::Binary { bytes } => format!(
            "`{path}` is a binary file ({bytes} bytes). The new text is {} bytes.",
            content.len()
        ),
        Read::Error(e) => e,
    }
}

fn preview_replace(workspace: Option<&Path>, args: &Value) -> String {
    let Some(path) = path_arg(args) else {
        return "Could not preview this edit: missing `path`.".into();
    };
    let (Some(old), Some(new)) = (raw(args, "old_string"), raw(args, "new_string")) else {
        return "Could not preview this edit: missing `old_string` or `new_string`.".into();
    };
    let Some(ws) = workspace else {
        return format!("No workspace is set.\n\n{}", unified(path, old, new, true));
    };
    match read_text(ws, path) {
        Read::Missing => {
            format!("`{path}` does not exist. search_replace only edits existing files.")
        }
        Read::Binary { bytes } => {
            format!("`{path}` is a binary file ({bytes} bytes) and cannot be edited as text.")
        }
        Read::Error(e) => e,
        Read::Text(text) => match text.matches(old).count() {
            1 => {
                let updated = text.replacen(old, new, 1);
                unified(path, &text, &updated, true)
            }
            0 => format!(
                "`old_string` was not found in `{path}`. The edit would fail.\n\n{}",
                unified(path, old, new, true)
            ),
            n => format!(
                "`old_string` matched {n} times in `{path}`. The edit would fail.\n\n{}",
                unified(path, old, new, true)
            ),
        },
    }
}

enum Read {
    Missing,
    Text(String),
    Binary { bytes: usize },
    Error(String),
}

fn read_text(workspace: &Path, path: &str) -> Read {
    let abs = match tools::resolve(workspace, path) {
        Ok(p) => p,
        Err(e) => return Read::Error(e),
    };
    match std::fs::read(&abs) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => Read::Text(text),
            Err(e) => Read::Binary {
                bytes: e.into_bytes().len(),
            },
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Read::Missing,
        Err(e) => Read::Error(format!("Could not read `{path}`: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn replaces_one_line_with_context() {
        let old = "alpha\nbeta\ngamma\n";
        let new = "alpha\nBETA\ngamma\n";
        let diff = unified("src/a.txt", old, new, true);
        assert!(
            diff.starts_with("--- a/src/a.txt\n+++ b/src/a.txt\n"),
            "{diff}"
        );
        assert!(diff.contains("@@ -1,3 +1,3 @@\n"), "{diff}");
        assert!(diff.contains("\n alpha\n-beta\n+BETA\n gamma\n"), "{diff}");
    }

    #[test]
    fn new_file_uses_dev_null() {
        let diff = unified("hello.txt", "", "hello\nworld\n", false);
        assert!(diff.contains("--- /dev/null\n+++ b/hello.txt\n"), "{diff}");
        assert!(diff.contains("@@ -0,0 +1,2 @@\n"), "{diff}");
        assert!(diff.contains("+hello\n+world\n"), "{diff}");
    }

    #[test]
    fn identical_text_has_no_hunks() {
        let diff = unified("a.txt", "same\n", "same\n", true);
        assert_eq!(diff, "No changes to `a.txt`.");
    }

    #[test]
    fn inserts_and_deletes() {
        let diff = unified("a.txt", "a\nb\nc\n", "a\nc\nd\n", true);
        assert!(diff.contains("-b\n"), "{diff}");
        assert!(diff.contains("+d\n"), "{diff}");
        assert!(!diff.contains("-c\n"), "{diff}");
    }

    #[test]
    fn preview_write_and_replace_read_the_workspace() {
        let dir = std::env::temp_dir().join(format!("oh-diff-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("note.txt"), "one\ntwo\nthree\n").unwrap();

        let created = preview(
            Some(&dir),
            "write_file",
            &json!({"path": "fresh.txt", "content": "new\n"}),
        )
        .unwrap();
        assert!(created.contains("--- /dev/null"), "{created}");
        assert!(created.contains("+new"), "{created}");

        let overwritten = preview(
            Some(&dir),
            "write_file",
            &json!({"path": "note.txt", "content": "one\nTWO\nthree\n"}),
        )
        .unwrap();
        assert!(overwritten.contains("-two\n+TWO\n"), "{overwritten}");

        let replaced = preview(
            Some(&dir),
            "search_replace",
            &json!({"path": "note.txt", "old_string": "two", "new_string": "TWO"}),
        )
        .unwrap();
        assert!(replaced.contains("-two\n+TWO\n"), "{replaced}");

        let missing = preview(
            Some(&dir),
            "search_replace",
            &json!({"path": "note.txt", "old_string": "nope", "new_string": "x"}),
        )
        .unwrap();
        assert!(missing.contains("was not found"), "{missing}");

        assert!(preview(Some(&dir), "read_file", &json!({"path": "note.txt"})).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn distant_hunks_stay_separate() {
        let old: String = (1..=20).map(|n| format!("l{n}\n")).collect();
        let mut lines: Vec<_> = old.lines().map(str::to_string).collect();
        lines[1] = "CHANGED".into();
        lines[18] = "ALSO".into();
        let new = lines.join("\n") + "\n";
        let diff = unified("t.txt", &old, &new, true);
        assert_eq!(diff.matches("@@ -").count(), 2, "{diff}");
    }
}
