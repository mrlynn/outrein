//! Notes: how another tool on this Mac tells Roost what it is doing.
//!
//! A note is one small JSON file in `<data>/roost/notes/`, replaced each time
//! something changes. docs/roost.md describes it for other tools. `outrein
//! note` writes one from what a Claude Code or Codex hook says.
//!
//! What a tool needs can hold a command, and a command can hold a secret. So
//! `needs` is only ever kept here, never in the database, and [`settle`]
//! takes it out when the wait is over.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const CLAUDE: &str = "claude-code";
pub const CODEX: &str = "codex";

/// A note is a few lines. Anything bigger isn't one.
const MAX_BYTES: u64 = 16 * 1024;
const MAX_NOTES: usize = 200;
const MAX_NEEDS: usize = 500;
const MAX_LINE: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Working,
    Waiting,
    Finished,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    /// The format, 1 for now.
    pub version: u32,
    /// The tool, such as `claude-code`: letters, digits, `-` and `_`.
    pub from: String,
    /// The tool's name for people. Without one, `from` is shown.
    #[serde(default)]
    pub app: String,
    /// The tool's own id for this piece of work, in the same letters.
    pub id: String,
    /// The folder it works in.
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub title: String,
    pub state: State,
    /// What it asks, while it waits.
    #[serde(default)]
    pub needs: String,
    /// When this piece of work began, in Unix milliseconds.
    pub started: i64,
    /// When `state` began.
    pub time: i64,
    /// The process that does the work, to find its window and to notice when
    /// it is gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
}

/// What a session does right now, in words of ours, beside its note. It has a
/// file of its own, so that it can never end a wait or start one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub text: String,
    /// When it began, in Unix milliseconds.
    pub at: i64,
    /// Claude Code is in a mode in which it runs commands without asking.
    #[serde(default)]
    pub free: bool,
}

fn step_path(data_dir: &Path, from: &str, id: &str) -> PathBuf {
    dir(data_dir).join(format!("{from}.{id}.step"))
}

/// The last step of a session, when one was told since `started`.
pub fn step(data_dir: &Path, from: &str, id: &str, started: i64) -> Option<Step> {
    if !plain_id(from) || !plain_id(id) {
        return None;
    }
    let step: Step = serde_json::from_slice(&small(&step_path(data_dir, from, id))?).ok()?;
    (step.at >= started && !step.text.is_empty()).then(|| Step {
        text: line(&step.text, MAX_LINE),
        ..step
    })
}

pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("roost").join("notes")
}

pub(super) fn plain_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 80
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// One line of at most `max` characters, without control characters.
pub(super) fn line(s: &str, max: usize) -> String {
    let words: Vec<&str> = s
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect();
    let one = words.join(" ");
    if one.chars().count() <= max {
        return one;
    }
    let cut: String = one.chars().take(max - 1).collect();
    format!("{}…", cut.trim_end())
}

impl Note {
    fn tidy(mut self) -> Option<Self> {
        if self.version != 1 || !plain_id(&self.from) || !plain_id(&self.id) {
            return None;
        }
        self.app = line(&self.app, 40);
        self.title = line(&self.title, MAX_LINE);
        self.needs = match self.state {
            State::Waiting => line(&self.needs, MAX_NEEDS),
            _ => String::new(),
        };
        self.started = self.started.min(self.time);
        Some(self)
    }

    fn path(&self, data_dir: &Path) -> PathBuf {
        dir(data_dir).join(format!("{}.{}.json", self.from, self.id))
    }

    pub fn write(&self, data_dir: &Path) -> std::io::Result<()> {
        put(data_dir, &self.path(data_dir), self)
    }

    pub fn remove(&self, data_dir: &Path) {
        let _ = std::fs::remove_file(self.path(data_dir));
        let _ = std::fs::remove_file(step_path(data_dir, &self.from, &self.id));
    }
}

/// Writes a small file that only the person's account can read.
fn put(data_dir: &Path, path: &Path, what: &impl Serialize) -> std::io::Result<()> {
    let dir = dir(data_dir);
    std::fs::create_dir_all(&dir)?;
    // Moved into place, so a reader never sees half of it.
    let part = dir.join(format!("{}.part", uuid::Uuid::new_v4()));
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        open.mode(0o600);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    }
    let done = open
        .open(&part)
        .and_then(|mut f| std::io::Write::write_all(&mut f, &serde_json::to_vec(what)?))
        .and_then(|()| std::fs::rename(&part, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

fn small(path: &Path) -> Option<Vec<u8>> {
    let about = std::fs::symlink_metadata(path).ok()?;
    if !about.is_file() || about.len() > MAX_BYTES {
        return None;
    }
    std::fs::read(path).ok()
}

fn read(path: &Path) -> Option<Note> {
    serde_json::from_slice::<Note>(&small(path)?).ok()?.tidy()
}

/// Every note that can be read. A file that isn't one is left alone.
pub fn all(data_dir: &Path) -> Vec<Note> {
    except(data_dir, &[])
}

/// Every note but those from `off`. A file that carries such a name isn't
/// even opened.
pub fn except(data_dir: &Path, off: &[String]) -> Vec<Note> {
    let theirs = |p: &PathBuf| {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        off.iter().any(|o| {
            name.strip_prefix(o.as_str())
                .is_some_and(|r| r.starts_with('.'))
        })
    };
    let mut out: Vec<Note> = std::fs::read_dir(dir(data_dir))
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json") && !theirs(p))
        .filter_map(|p| read(&p))
        .filter(|n| !off.contains(&n.from))
        .collect();
    out.sort_by_key(|n| std::cmp::Reverse(n.time));
    out.truncate(MAX_NOTES);
    out
}

/// Takes out what was asked, once the wait is over. A newer note is kept.
pub fn settle(data_dir: &Path, note: &Note) {
    if note.needs.is_empty() || read(&note.path(data_dir)).as_ref() != Some(note) {
        return;
    }
    let _ = Note {
        needs: String::new(),
        state: State::Working,
        ..note.clone()
    }
    .write(data_dir);
}

/// The files in a patch. Its command is the whole patch.
fn patched(input: &Value) -> Vec<&str> {
    input["command"]
        .as_str()
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("*** ")?.split_once(" File: "))
        .map(|(_, file)| file.trim())
        .collect()
}

/// The kind of step that a tool is, with the name of the file it is on. What
/// it runs, looks for or writes could hold anything, so that is never said.
fn doing(tool: &str, input: &Value) -> Option<String> {
    let name = |path: &str| {
        let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
        line(name, 60)
    };
    let file = input["file_path"]
        .as_str()
        .or_else(|| input["notebook_path"].as_str());
    let on = |verb: &str, files: &[&str]| match files {
        [one] if !name(one).is_empty() => format!("{verb} {}", name(one)),
        [] | [_] => format!("{verb} a file"),
        many => format!("{verb} {} files", many.len()),
    };
    let one: Vec<&str> = file.into_iter().collect();
    Some(match tool {
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => on("Editing", &one),
        "apply_patch" => on("Editing", &patched(input)),
        "Read" => on("Reading", &one),
        "Grep" | "Glob" | "LS" => "Looking through the files".into(),
        "Bash" => "Running a command".into(),
        "WebFetch" | "WebSearch" => "Looking something up on the web".into(),
        "Task" | "Agent" => "Handing work to a helper".into(),
        // Those ask the person, and then it waits.
        "AskUserQuestion" | "ExitPlanMode" => return None,
        t if t.starts_with("mcp__") => "Using a connected app".into(),
        _ => "Using one of its tools".into(),
    })
}

/// Whether the session goes on without asking before its commands. The person
/// can choose that in Claude Code's own question, and it lasts.
fn free(from: &str, input: &Value) -> bool {
    from == CLAUDE
        && matches!(
            input["permission_mode"].as_str(),
            Some("auto" | "bypassPermissions")
        )
}

/// What a tool asks for, in a line.
fn asked_for(tool: &str, input: &Value) -> String {
    if tool == "apply_patch" {
        let files = patched(input);
        return match files.is_empty() {
            true => "Change files".into(),
            false => format!("Change {}", files.join(", ")),
        };
    }
    let text = |key: &str| input[key].as_str().filter(|s| !s.trim().is_empty());
    if tool == "AskUserQuestion" {
        let asked: Vec<&str> = input["questions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|q| q["question"].as_str())
            .collect();
        if !asked.is_empty() {
            return asked.join(" ");
        }
    }
    if tool == "ExitPlanMode" {
        return "Review the plan".into();
    }
    if let Some(command) = text("command") {
        return format!("Run {command}");
    }
    let target = text("file_path")
        .or_else(|| text("notebook_path"))
        .or_else(|| text("url"));
    match target {
        Some(target) => format!("Use {tool} on {target}"),
        None => format!("Use {tool}"),
    }
}

/// Whether a Claude Code session's note says that it waits with this command.
/// Each question replaces the note, also while the app is closed.
pub(super) fn waits_with(data_dir: &Path, id: &str, command: &str) -> bool {
    let asked = asked_for("Bash", &serde_json::json!({ "command": command }));
    plain_id(id)
        && read(&dir(data_dir).join(format!("{CLAUDE}.{id}.json")))
            .is_some_and(|n| n.state == State::Waiting && n.needs == line(&asked, MAX_NEEDS))
}

/// The note that a hook's input makes, if any. `before` is the
/// session's last note. What was said is in the input too, and is never kept.
fn from_hook(
    from: &str,
    input: &Value,
    before: Option<&Note>,
    pid: Option<u32>,
    now: i64,
) -> Option<Note> {
    let state = match input["hook_event_name"].as_str()? {
        "UserPromptSubmit" => State::Working,
        // Codex ran what it asked for.
        "PostToolUse" if before.is_some_and(|b| b.state == State::Waiting) => State::Working,
        "PermissionRequest" => State::Waiting,
        "Stop" | "Interrupt" | "SessionEnd" => State::Finished,
        "StopFailure" => State::Failed,
        _ => return None,
    };
    if input["hook_event_name"] == "SessionEnd"
        && before.is_none_or(|b| matches!(b.state, State::Finished | State::Failed))
    {
        return None;
    }
    Note {
        version: 1,
        from: from.into(),
        app: super::tools::Tool::from_id(from)?.name().into(),
        id: input["session_id"].as_str()?.into(),
        folder: input["cwd"].as_str().unwrap_or_default().into(),
        title: String::new(),
        state,
        needs: match state {
            State::Waiting => asked_for(
                input["tool_name"].as_str().unwrap_or("a tool"),
                &input["tool_input"],
            ),
            _ => String::new(),
        },
        started: match before {
            Some(b) if input["hook_event_name"] != "UserPromptSubmit" => b.started,
            _ => now,
        },
        time: now,
        pid,
    }
    .tidy()
}

/// `outrein note <tool>`. It says nothing and never fails, because a hook
/// that does could hold up the tool that called it.
pub fn take(data_dir: &Path, from: &str, pid: Option<u32>, input: impl std::io::Read) {
    if from != CLAUDE && from != CODEX {
        return;
    }
    let mut text = Vec::new();
    // A big edit can be in the input. Past this it isn't worth reading.
    let read_all =
        std::io::Read::read_to_end(&mut std::io::Read::take(input, 32 * 1024 * 1024), &mut text);
    let Ok(input) = serde_json::from_slice::<Value>(&text) else {
        return;
    };
    if read_all.is_err() {
        return;
    }
    if input["hook_event_name"] == "PreToolUse" {
        let id = input["session_id"].as_str().filter(|id| plain_id(id));
        let text = doing(
            input["tool_name"].as_str().unwrap_or_default(),
            &input["tool_input"],
        );
        if let (Some(id), Some(text)) = (id, text) {
            let at = chrono::Utc::now().timestamp_millis();
            let free = free(from, &input);
            let step = Step { text, at, free };
            let _ = put(data_dir, &step_path(data_dir, from, id), &step);
        }
        return;
    }
    let before = input["session_id"]
        .as_str()
        .filter(|id| plain_id(id))
        .and_then(|id| read(&dir(data_dir).join(format!("{from}.{id}.json"))));
    if let Some(note) = from_hook(
        from,
        &input,
        before.as_ref(),
        pid,
        chrono::Utc::now().timestamp_millis(),
    ) {
        let _ = note.write(data_dir);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    pub struct Temp(pub PathBuf);
    impl Temp {
        pub fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("outrein-roost-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn hook(event: &str, more: Value) -> Value {
        let mut v = json!({"hook_event_name": event, "session_id": "s-1", "cwd": "/tmp/garden",
            "prompt": "PRIVATE", "last_assistant_message": "PRIVATE", "transcript_path": "PRIVATE"});
        v.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        v
    }

    fn take_it(t: &Temp, input: &Value) -> Option<Note> {
        take(&t.0, CLAUDE, None, input.to_string().as_bytes());
        all(&t.0).into_iter().next()
    }

    #[test]
    fn hooks_become_one_note_that_never_holds_what_was_said() {
        let t = Temp::new();
        let began = take_it(&t, &hook("UserPromptSubmit", json!({}))).unwrap();
        assert_eq!((began.state, began.started), (State::Working, began.time));
        let ask = json!({"tool_name": "Bash", "tool_input": {"command": "npm run\n migrate"}});
        let waits = take_it(&t, &hook("PermissionRequest", ask)).unwrap();
        assert_eq!(
            (waits.state, waits.needs.as_str()),
            (State::Waiting, "Run npm run migrate")
        );
        assert_eq!(waits.started, began.started);
        let done = take_it(&t, &hook("Stop", json!({}))).unwrap();
        assert_eq!((done.state, done.needs.as_str()), (State::Finished, ""));
        let files: Vec<_> = std::fs::read_dir(dir(&t.0)).unwrap().flatten().collect();
        assert_eq!(files.len(), 1);
        let text = std::fs::read_to_string(files[0].path()).unwrap();
        assert!(!text.contains("PRIVATE") && !text.contains("migrate"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = files[0].metadata().unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0);
        }
    }

    #[test]
    fn a_step_says_its_kind_and_file_and_nothing_else() {
        let t = Temp::new();
        let began = take_it(&t, &hook("UserPromptSubmit", json!({}))).unwrap();
        let now = |tool: &str, input: Value| {
            let h = json!({ "tool_name": tool, "tool_input": input });
            take_it(&t, &hook("PreToolUse", h));
            step(&t.0, CLAUDE, "s-1", began.time).map(|s| s.text)
        };
        for (tool, input, says) in [
            (
                "Edit",
                json!({"file_path": "/g/PRIVATE/search.rs", "new_string": "PRIVATE"}),
                "Editing search.rs",
            ),
            ("Read", json!({"file_path": "C:\\g\\a.md"}), "Reading a.md"),
            (
                "apply_patch",
                json!({"command": "*** Begin Patch\n*** Update File: PRIVATE/a.md\n+PRIVATE\n*** End Patch"}),
                "Editing a.md",
            ),
            (
                "apply_patch",
                json!({"command": "*** Update File: a\n*** Add File: b"}),
                "Editing 2 files",
            ),
            (
                "Bash",
                json!({"command": "echo PRIVATE", "description": "PRIVATE"}),
                "Running a command",
            ),
            (
                "Grep",
                json!({"pattern": "PRIVATE"}),
                "Looking through the files",
            ),
            (
                "WebFetch",
                json!({"url": "https://PRIVATE"}),
                "Looking something up on the web",
            ),
            (
                "mcp__PRIVATE__send",
                json!({"to": "PRIVATE"}),
                "Using a connected app",
            ),
            (
                "Brandnew",
                json!({"x": "PRIVATE"}),
                "Using one of its tools",
            ),
            ("Edit", json!({}), "Editing a file"),
        ] {
            assert_eq!(now(tool, input).as_deref(), Some(says));
            for f in std::fs::read_dir(dir(&t.0)).unwrap().flatten() {
                let text = std::fs::read_to_string(f.path()).unwrap();
                assert!(!text.contains("PRIVATE"), "{text}");
            }
        }
        // One from before this turn says nothing about it.
        let later = chrono::Utc::now().timestamp_millis() + 1;
        assert_eq!(step(&t.0, CLAUDE, "s-1", later), None);
        assert_eq!(step(&t.0, CLAUDE, "../s-1", 0), None);
    }

    #[test]
    fn a_step_says_when_claude_code_no_longer_asks() {
        let t = Temp::new();
        let free = |from: &str, mode: Option<&str>| {
            let mut more = json!({"tool_name": "Bash", "tool_input": {"command": "ls"}});
            if let Some(mode) = mode {
                more["permission_mode"] = mode.into();
            }
            let input = hook("PreToolUse", more).to_string();
            take(&t.0, from, None, input.as_bytes());
            step(&t.0, from, "s-1", 0).unwrap().free
        };
        assert!(free(CLAUDE, Some("auto")));
        // Going back to being asked shows too.
        assert!(!free(CLAUDE, Some("acceptEdits")));
        assert!(free(CLAUDE, Some("bypassPermissions")));
        for mode in [None, Some("default"), Some("plan"), Some("dontAsk")] {
            assert!(!free(CLAUDE, mode), "{mode:?}");
        }
        // Codex has its own lock, and its modes mean something else.
        assert!(!free(CODEX, Some("bypassPermissions")));
        // One that an earlier version wrote.
        let old: Step = serde_json::from_str(r#"{"text":"Reading a file","at":5}"#).unwrap();
        assert!(!old.free);
    }

    #[test]
    fn a_step_never_touches_a_wait_and_goes_with_its_note() {
        let t = Temp::new();
        let ask = json!({"tool_name": "Bash", "tool_input": {"command": "ls"}});
        let waits = take_it(&t, &hook("PermissionRequest", ask.clone())).unwrap();
        // A helper goes on meanwhile.
        assert_eq!(take_it(&t, &hook("PreToolUse", ask)).unwrap(), waits);
        assert!(step(&t.0, CLAUDE, "s-1", 0).is_some());
        waits.remove(&t.0);
        assert_eq!(std::fs::read_dir(dir(&t.0)).unwrap().count(), 0);
    }

    #[test]
    fn a_question_is_shown_as_it_was_asked() {
        let q = json!({"questions": [{"question": "Which colour?"}, {"question": "How big?"}]});
        assert_eq!(asked_for("AskUserQuestion", &q), "Which colour? How big?");
        let edit = json!({"file_path": "a.md", "content": "long"});
        assert_eq!(asked_for("Write", &edit), "Use Write on a.md");
        assert_eq!(asked_for("mcp__x__y", &json!({})), "Use mcp__x__y");
    }

    #[test]
    fn settling_takes_out_the_words_but_not_a_newer_question() {
        let t = Temp::new();
        let ask = |c: &str| {
            hook(
                "PermissionRequest",
                json!({"tool_name": "Bash", "tool_input": {"command": c}}),
            )
        };
        let old = take_it(&t, &ask("one")).unwrap();
        let new = take_it(&t, &ask("two")).unwrap();
        settle(&t.0, &old);
        assert_eq!(all(&t.0)[0].needs, "Run two");
        settle(&t.0, &new);
        assert_eq!(all(&t.0)[0].needs, "");
    }

    #[test]
    fn what_is_not_a_note_is_left_out() {
        let t = Temp::new();
        take(&t.0, CLAUDE, None, "not json".as_bytes());
        take(
            &t.0,
            "someone",
            None,
            hook("Stop", json!({})).to_string().as_bytes(),
        );
        take_it(&t, &{
            let mut h = hook("Stop", json!({}));
            h["session_id"] = json!("../../up");
            h
        });
        assert!(all(&t.0).is_empty());
        std::fs::create_dir_all(dir(&t.0)).unwrap();
        std::fs::write(dir(&t.0).join("big.json"), "x".repeat(20_000)).unwrap();
        std::fs::write(dir(&t.0).join("v2.json"), r#"{"version":2}"#).unwrap();
        assert!(all(&t.0).is_empty());
    }

    #[test]
    fn codex_says_itself_when_a_wait_is_over() {
        let t = Temp::new();
        let tell = |event: &str| {
            let ask = json!({"tool_name": "Bash", "tool_input": {"command": "ls"}});
            take(
                &t.0,
                CODEX,
                Some(7),
                hook(event, ask).to_string().as_bytes(),
            );
            all(&t.0).remove(0)
        };
        let began = tell("UserPromptSubmit");
        assert_eq!((began.app.as_str(), began.pid), ("Codex", Some(7)));
        assert_eq!(tell("PostToolUse"), began);
        assert_eq!(tell("PermissionRequest").state, State::Waiting);
        let yes = tell("PostToolUse");
        assert_eq!((yes.state, yes.needs.as_str()), (State::Working, ""));
        assert_eq!(yes.started, began.started);
        assert_eq!(tell("PermissionRequest").needs, "Run ls");
        assert_eq!(tell("Interrupt").state, State::Finished);
        let patch = json!({"command": "*** Begin Patch\n*** Update File: a.md\n+SECRET\n*** Add File: b.md\n*** End Patch"});
        assert_eq!(asked_for("apply_patch", &patch), "Change a.md, b.md");
    }
}
