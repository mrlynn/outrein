//! Claude Code's sessions on this Mac, once the person turns them on.
//!
//! Two things are put together. `claude agents --json` lists the sessions that
//! are open, and whether each is busy, idle or waiting. A small plugin adds
//! what it is waiting for, through notes (notes.rs). The list also ends a
//! wait: Claude Code has no hook for when the person says no.
//!
//! Neither keeps what was said in a session.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::notes::{self, CLAUDE, Note};
use super::outside::{self, Now, Seen};
use crate::error::{AppError, AppResult};

/// How long the list may lag behind a hook.
const SETTLES: i64 = 2_000;

const PLUGIN: &str = "outrein-roost";
const MARKET: &str = "outrein-app";
/// `on` or `off`. Without it, the person hasn't been asked.
pub const SETTING: &str = "roost_claude_code";
/// Set once Claude Code has taken the plugin.
pub const SETTING_PLUGIN: &str = "roost_claude_code_plugin";

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    #[serde(default)]
    pub pid: Option<u32>,
    pub session_id: String,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub waiting_for: String,
}

/// Sessions this version doesn't understand are left out, not guessed at.
pub fn parse(text: &str) -> Option<Vec<Session>> {
    let all: Vec<serde_json::Value> = serde_json::from_str(text).ok()?;
    Some(
        all.into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect(),
    )
}

/// The `claude` command: on PATH, and where its installers put it, since an
/// app opened from the Finder gets a short PATH.
pub fn path() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(home) = dirs::home_dir() {
        dirs.extend([home.join(".local/bin"), home.join(".claude/local")]);
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    dirs.into_iter()
        .map(|d| d.join("claude"))
        .find(|p| p.is_file())
}

async fn claude(args: &[&std::ffi::OsStr], limit: Duration) -> Result<String, String> {
    let bin = path().ok_or("Claude Code isn't installed where Outrein looks for it.")?;
    let mut cmd = tokio::process::Command::new(&bin);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    if let Some(home) = dirs::home_dir() {
        cmd.current_dir(home);
    }
    // One installed with npm needs the node beside it.
    let old = std::env::var_os("PATH").unwrap_or_default();
    let near = bin.parent().map(Path::to_path_buf);
    if let Ok(all) = std::env::join_paths(near.into_iter().chain(std::env::split_paths(&old))) {
        cmd.env("PATH", all);
    }
    let out = tokio::time::timeout(limit, cmd.output())
        .await
        .map_err(|_| "Claude Code took too long to answer.".to_string())?
        .map_err(|e| format!("Couldn't start Claude Code: {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    let last = said.lines().rev().find(|l| !l.trim().is_empty());
    Err(last.unwrap_or("Claude Code didn't say why.").trim().into())
}

pub async fn sessions() -> Result<Vec<Session>, String> {
    let text = claude(
        &["agents".as_ref(), "--json".as_ref()],
        Duration::from_secs(10),
    )
    .await?;
    parse(&text).ok_or_else(|| "Claude Code's list wasn't one Outrein can read.".into())
}

/// Claude Code names a session after its folder, as in `garden-e9`. That says
/// nothing new, so only a name somebody chose is a title.
fn title(s: &Session) -> String {
    let folder = Path::new(&s.cwd)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let own = s
        .name
        .strip_prefix(folder.as_str())
        .and_then(|rest| rest.strip_prefix('-'))
        .is_some_and(|rest| rest.len() <= 4 && rest.chars().all(|c| c.is_ascii_hexdigit()));
    match (s.name.trim(), folder.as_str()) {
        (name, _) if !name.is_empty() && !own => name.into(),
        (_, "") => "Claude Code session".into(),
        (_, folder) => format!("Session in {folder}"),
    }
}

fn asks(s: &Session) -> &'static str {
    match s.waiting_for.as_str() {
        "permission prompt" => "It asks for your permission",
        "input needed" => "It has a question for you",
        _ => "It waits for you",
    }
}

/// The process of each session last listed, to bring its window forward.
fn pids() -> &'static Mutex<HashMap<String, u32>> {
    static PIDS: std::sync::OnceLock<Mutex<HashMap<String, u32>>> = std::sync::OnceLock::new();
    PIDS.get_or_init(Default::default)
}

/// Keeps what the list and the notes say together. `asked` is when the list
/// was asked for and `at` when it came.
pub fn keep(
    conn: &Connection,
    data_dir: &Path,
    list: &[Session],
    all: &[Note],
    asked: i64,
    at: i64,
) -> AppResult<()> {
    *pids().lock().unwrap() = list
        .iter()
        .filter_map(|s| Some((s.session_id.clone(), s.pid?)))
        .collect();
    let mine: HashMap<&str, &Note> = all
        .iter()
        .filter(|n| n.from == CLAUDE)
        .map(|n| (n.id.as_str(), n))
        .collect();
    for s in list {
        let note = mine.get(s.session_id.as_str()).copied();
        let now = match s.status.as_str() {
            "busy" => Now::Working,
            "waiting" => Now::Waiting,
            "idle" => Now::Over {
                failed: note.is_some_and(|n| n.state == notes::State::Failed),
            },
            // A word this version doesn't know. Say nothing.
            _ => continue,
        };
        // The hook speaks a moment before the list changes, and the list may
        // have been asked for before the hook spoke. Look again next time.
        let agrees = match note.map(|n| n.state) {
            Some(notes::State::Waiting) => now == Now::Waiting,
            Some(notes::State::Finished | notes::State::Failed) => {
                matches!(now, Now::Over { .. })
            }
            _ => true,
        };
        if !agrees && note.is_some_and(|n| n.time >= asked - SETTLES) {
            continue;
        }
        outside::observe(
            conn,
            &Seen {
                source: CLAUDE,
                app: "Claude Code",
                session: &s.session_id,
                folder: &s.cwd,
                title: &title(s),
                asks: asks(s),
                now,
                note,
            },
            at,
        )?;
        if let Some(n) = note
            && now != Now::Waiting
        {
            notes::settle(data_dir, n);
        }
    }
    // Closed since the last look.
    let listed = |id: &str| list.iter().any(|s| s.session_id == id);
    for id in outside::open_sessions(conn, CLAUDE)? {
        let note = mine.get(id.as_str()).copied();
        if listed(&id) || note.is_some_and(|n| n.time >= asked) {
            continue;
        }
        outside::observe(
            conn,
            &Seen {
                source: CLAUDE,
                app: "Claude Code",
                session: &id,
                folder: "",
                title: "",
                asks: "",
                now: Now::Over { failed: false },
                note,
            },
            at,
        )?;
    }
    for n in mine.values().filter(|n| !listed(&n.id)) {
        if n.time < asked {
            n.remove(data_dir);
        }
    }
    Ok(())
}

// ---- The plugin ----

fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join("roost").join("claude-code")
}

fn quoted(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}

/// The script the hooks run. It lives outside the plugin, so that it can
/// follow the app when it moves without installing the plugin again.
fn script(data_dir: &Path) -> PathBuf {
    data_dir.join("roost").join("note.sh")
}

/// Writes the plugin and its script. Done again each time the app opens.
pub fn write_plugin(data_dir: &Path, app: &Path) -> std::io::Result<()> {
    let root = folder(data_dir);
    let plugin = root.join("plugin");
    let hook = |timeout: u32| {
        json!([{ "hooks": [{
            "type": "command",
            "command": format!("s={}; [ ! -f \"$s\" ] || sh \"$s\" {CLAUDE}", quoted(&script(data_dir))),
            "timeout": timeout,
        }]}])
    };
    let files = [
        (
            root.join(".claude-plugin/marketplace.json"),
            json!({ "name": MARKET, "owner": { "name": "Outrein" }, "plugins": [{
                "name": PLUGIN, "source": "./plugin",
                "description": "Tells Outrein on this Mac when Claude Code starts, needs you and finishes.",
            }]}),
        ),
        (
            plugin.join(".claude-plugin/plugin.json"),
            json!({ "name": PLUGIN, "version": "1.0.0",
                "description": "Tells Outrein on this Mac when Claude Code starts, needs you and finishes." }),
        ),
        (
            plugin.join("hooks/hooks.json"),
            json!({ "hooks": {
                "UserPromptSubmit": hook(5), "PermissionRequest": hook(5), "Stop": hook(5),
                "StopFailure": hook(5), "SessionEnd": hook(5),
            }}),
        ),
    ];
    for (path, text) in files {
        std::fs::create_dir_all(path.parent().expect("inside the plugin"))?;
        std::fs::write(path, format!("{text:#}\n"))?;
    }
    std::fs::write(
        script(data_dir),
        format!(
            "#!/bin/sh\n# Written by Outrein. Leaves a note for Roost, and never holds up the tool that runs it.\n\
             a={}\n[ -x \"$a\" ] && \"$a\" --data-dir {} note \"$1\" >/dev/null 2>&1\nexit 0\n",
            quoted(app),
            quoted(data_dir)
        ),
    )
}

pub async fn add_plugin(data_dir: &Path) -> Result<(), String> {
    let app = crate::cli_install::running_binary()?;
    write_plugin(data_dir, &app).map_err(|e| format!("Couldn't write the plugin: {e}"))?;
    let limit = Duration::from_secs(60);
    let place = folder(data_dir);
    claude(
        &[
            "plugin".as_ref(),
            "marketplace".as_ref(),
            "add".as_ref(),
            place.as_os_str(),
        ],
        limit,
    )
    .await?;
    let name = format!("{PLUGIN}@{MARKET}");
    claude(
        &["plugin".as_ref(), "install".as_ref(), name.as_ref()],
        limit,
    )
    .await?;
    Ok(())
}

pub async fn remove_plugin(data_dir: &Path) -> Result<(), String> {
    let limit = Duration::from_secs(60);
    let name = format!("{PLUGIN}@{MARKET}");
    let plugin = claude(
        &["plugin".as_ref(), "uninstall".as_ref(), name.as_ref()],
        limit,
    )
    .await;
    let market = claude(
        &[
            "plugin".as_ref(),
            "marketplace".as_ref(),
            "remove".as_ref(),
            MARKET.as_ref(),
        ],
        limit,
    )
    .await;
    // Without the script, a plugin that is left behind does nothing.
    let _ = std::fs::remove_file(script(data_dir));
    for n in notes::all(data_dir).iter().filter(|n| n.from == CLAUDE) {
        n.remove(data_dir);
    }
    plugin.and(market).map(|_| ())
}

// ---- Going to a session ----

/// The app that a chain of processes belongs to, from `ps` lines of
/// `pid ppid path`, starting at `pid`.
fn app_of(ps: &str, pid: u32) -> Option<PathBuf> {
    let all: HashMap<u32, (u32, &str)> = ps
        .lines()
        .filter_map(|l| {
            let (pid, rest) = l.trim_start().split_once(' ')?;
            let (parent, path) = rest.trim_start().split_once(' ')?;
            Some((pid.parse().ok()?, (parent.parse().ok()?, path.trim_start())))
        })
        .collect();
    let mut at = pid;
    for _ in 0..40 {
        let (parent, path) = all.get(&at)?;
        // The first `.app` in the path, since helpers sit inside the main one.
        if let Some(end) = path.find(".app/Contents/") {
            return Some(PathBuf::from(&path[..end + 4]));
        }
        at = *parent;
    }
    None
}

/// Brings forward the app a session runs in: a terminal, an editor or Claude.
pub async fn go_to(session: &str) -> AppResult<()> {
    let gone = || AppError::Other("That session isn't open any more.".into());
    let pid = pids()
        .lock()
        .unwrap()
        .get(session)
        .copied()
        .ok_or_else(gone)?;
    let run = |bin: &str, args: Vec<std::ffi::OsString>| {
        tokio::process::Command::new(bin).args(args).output()
    };
    let ps = run(
        "/bin/ps",
        ["-axo", "pid=,ppid=,comm="].map(Into::into).to_vec(),
    )
    .await
    .map_err(|e| AppError::Other(e.to_string()))?;
    let app = app_of(&String::from_utf8_lossy(&ps.stdout), pid).ok_or_else(|| {
        AppError::Other(
            "Outrein can't tell which window that session is in. Look in your terminal.".into(),
        )
    })?;
    let opened = run("/usr/bin/open", vec![app.into_os_string()]).await;
    match opened {
        Ok(out) if out.status.success() => Ok(()),
        _ => Err(AppError::Other("Couldn't bring that app forward.".into())),
    }
}

// ---- When to look ----

/// How often to ask for the list: often while Roost is on screen.
const WATCHED: Duration = Duration::from_secs(3);
const UNWATCHED: Duration = Duration::from_secs(15);

static WATCHED_AT: Mutex<Option<Instant>> = Mutex::new(None);

/// Roost is on screen.
pub fn watched() {
    *WATCHED_AT.lock().unwrap() = Some(Instant::now());
}

/// Whether it is time to ask again, `last` ago. A new note asks at once, and
/// while something waits, the answer should show soon.
pub fn due(last: Option<Duration>, new_note: bool, waits: bool) -> bool {
    let on_screen = WATCHED_AT
        .lock()
        .unwrap()
        .is_some_and(|t| t.elapsed() < Duration::from_secs(5));
    let every = if on_screen || waits {
        WATCHED
    } else {
        UNWATCHED
    };
    new_note || last.is_none_or(|l| l >= every)
}

/// What the Roost screen says about Claude Code.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub found: bool,
    /// `on`, `off`, or empty when the person hasn't been asked.
    pub choice: String,
    pub plugin: bool,
}

#[cfg(test)]
mod tests {
    use super::super::notes::tests::Temp;
    use super::*;
    use crate::db;

    const LIST: &str = r#"[
        {"pid": 7, "cwd": "/g/garden", "kind": "interactive", "startedAt": 1, "sessionId": "a", "name": "garden-e9", "status": "waiting", "waitingFor": "permission prompt"},
        {"pid": 8, "cwd": "/g/garden", "sessionId": "b", "name": "New layout", "status": "busy"},
        {"cwd": "/g/x", "sessionId": "c", "status": "dreaming"},
        {"odd": true}]"#;

    fn stages(conn: &Connection, now: i64) -> Vec<(String, String, String)> {
        let mut out: Vec<_> = outside::rows(conn, 0, now)
            .unwrap()
            .into_iter()
            .map(|r| (r.session, r.stage, r.title))
            .collect();
        out.sort();
        out
    }

    fn row(session: &str, stage: &str, title: &str) -> (String, String, String) {
        (session.into(), stage.into(), title.into())
    }

    fn asks_note(time: i64) -> Note {
        Note {
            version: 1,
            from: CLAUDE.into(),
            app: String::new(),
            id: "a".into(),
            folder: "/g/garden".into(),
            title: String::new(),
            state: notes::State::Waiting,
            needs: "Run npm run migrate".into(),
            started: 10,
            time,
        }
    }

    #[test]
    fn the_list_is_kept_and_a_word_it_does_not_know_is_left_out() {
        let (t, conn) = (Temp::new(), db::open_in_memory().unwrap());
        let list = parse(LIST).unwrap();
        keep(&conn, &t.0, &list, &[], 100, 110).unwrap();
        assert_eq!(
            stages(&conn, 110),
            [
                row("a", "waiting", "Session in garden"),
                row("b", "working", "New layout")
            ]
        );
        assert_eq!(
            outside::rows(&conn, 0, 110)
                .unwrap()
                .iter()
                .find(|r| r.session == "a")
                .unwrap()
                .asks,
            "It asks for your permission"
        );
        keep(&conn, &t.0, &[], &[], 200, 210).unwrap();
        assert!(stages(&conn, 210).iter().all(|s| s.1 == "finished"));
        assert!(parse("Error: no").is_none());
    }

    #[test]
    fn a_no_ends_the_wait_and_the_words_go_with_it() {
        let (t, conn) = (Temp::new(), db::open_in_memory().unwrap());
        asks_note(90).write(&t.0).unwrap();
        let mut list = parse(LIST).unwrap();
        list.truncate(1);
        keep(&conn, &t.0, &list, &notes::all(&t.0), 100, 110).unwrap();
        assert_eq!(notes::all(&t.0)[0].needs, "Run npm run migrate");
        // Claude Code says nothing after a no, but the list shows it idle.
        list[0].status = "idle".into();
        // A list from just after the question may not know of it yet.
        keep(&conn, &t.0, &list, &notes::all(&t.0), 1_000, 1_020).unwrap();
        assert_eq!(stages(&conn, 1_020)[0].1, "waiting");
        keep(&conn, &t.0, &list, &notes::all(&t.0), 3_000, 3_010).unwrap();
        assert_eq!(stages(&conn, 3_010)[0].1, "finished");
        assert_eq!(notes::all(&t.0)[0].needs, "");
        // The note goes when the session does.
        keep(&conn, &t.0, &[], &notes::all(&t.0), 4_000, 4_010).unwrap();
        assert!(notes::all(&t.0).is_empty());
    }

    #[test]
    fn a_list_that_lags_does_not_start_a_turn_again() {
        let (t, conn) = (Temp::new(), db::open_in_memory().unwrap());
        let mut list = parse(LIST).unwrap();
        list.truncate(1);
        list[0].status = "busy".into();
        let done = Note {
            state: notes::State::Finished,
            needs: String::new(),
            ..asks_note(500)
        };
        keep(&conn, &t.0, &list, &[done], 510, 600).unwrap();
        assert!(stages(&conn, 600).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn the_hook_runs_the_app_with_odd_paths_and_never_fails() {
        use std::os::unix::fs::PermissionsExt;
        let t = Temp::new();
        let data = t.0.join("Bob's Application Support");
        let app = t.0.join("My App");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(
            &app,
            "#!/bin/sh\nprintf '%s|' \"$@\" > \"$2/got\"\ncat >> \"$2/got\"\nexit 3\n",
        )
        .unwrap();
        std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();
        write_plugin(&data, &app).unwrap();
        let hooks: serde_json::Value = serde_json::from_slice(
            &std::fs::read(folder(&data).join("plugin/hooks/hooks.json")).unwrap(),
        )
        .unwrap();
        let command = hooks["hooks"]["Stop"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        let run = || {
            let mut child = std::process::Command::new("sh")
                .args(["-c", command])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            let _ = std::io::Write::write_all(&mut child.stdin.take().unwrap(), b"{}");
            let out = child.wait_with_output().unwrap();
            assert!(out.status.success() && out.stdout.is_empty());
        };
        run();
        let got = std::fs::read_to_string(data.join("got")).unwrap();
        assert_eq!(
            got,
            format!("--data-dir|{}|note|{CLAUDE}|{{}}", data.display())
        );
        // The app is gone, then the script too: still quiet.
        std::fs::remove_file(&app).unwrap();
        run();
        std::fs::remove_file(script(&data)).unwrap();
        run();
    }

    #[test]
    fn a_session_leads_to_the_app_it_runs_in() {
        let ps = "  1     0 /sbin/launchd\n 50 1 /Applications/Visual Studio Code.app/Contents/MacOS/Electron\n 60 50 /Applications/Visual Studio Code.app/Contents/Frameworks/Code Helper.app/Contents/MacOS/Code Helper\n 70 60 -zsh\n 80 70 claude\n 90 1 tmux\n 91 90 claude\n";
        assert_eq!(
            app_of(ps, 80),
            Some("/Applications/Visual Studio Code.app".into())
        );
        assert_eq!(app_of(ps, 91), None);
        assert_eq!(app_of(ps, 5), None);
    }
}
