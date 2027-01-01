//! The other assistants Roost knows by name: finding their command, adding a
//! small plugin whose hooks leave notes (notes.rs), and taking it away again.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{alerts, answer, claude, notes};
use crate::db;
use crate::error::{AppError, AppResult};

const PLUGIN: &str = "outrein-roost";
/// Raised when the hooks change, so that the tools take the new ones.
const VERSION: &str = "1.1.0";
/// Only there while the person lets Roost pass on answers (answer.rs).
const ANSWERS: &str = "outrein-roost-answers";
const MARKET: &str = "outrein-app";
const ABOUT: &str = "Tells Outrein on this Mac when work starts, needs you and finishes.";
const ABOUT_ANSWERS: &str = "Lets you allow or deny a command in Outrein on this Mac.";
/// Claude Code asks by itself too, so waiting long holds nothing up.
const WAITS: u32 = 12 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Claude,
    Codex,
}

pub const ALL: [Tool; 2] = [Tool::Claude, Tool::Codex];

/// What the Roost screen says about a tool.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub id: String,
    pub name: String,
    pub found: bool,
    /// `on`, `off`, or empty when the person hasn't been asked.
    pub choice: String,
    pub plugin: bool,
    /// The plugin has said something since it was added.
    pub heard: bool,
    /// When it last said anything, in Unix milliseconds.
    pub last: Option<i64>,
    /// It joined by leaving notes. Outrein has no code of its own for it.
    pub reports: bool,
    /// The person is told when its work begins to wait.
    pub alerts: bool,
    /// Its commands can be allowed or denied here. Empty when Outrein can't.
    pub answers: Option<bool>,
}

/// When any work of `source` was last seen.
pub fn last_heard(conn: &Connection, source: &str) -> AppResult<Option<i64>> {
    Ok(conn.query_row(
        "SELECT max(seen_at) FROM outside_work WHERE source = ?1",
        [source],
        |r| r.get(0),
    )?)
}

impl Tool {
    pub fn from_id(id: &str) -> Option<Self> {
        ALL.into_iter().find(|t| t.id() == id)
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => notes::CLAUDE,
            Self::Codex => notes::CODEX,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
        }
    }

    /// `on` or `off`. Without it, the person hasn't been asked.
    fn setting(self) -> &'static str {
        match self {
            Self::Claude => "roost_claude_code",
            Self::Codex => "roost_codex",
        }
    }

    /// Set once the tool has taken the plugin.
    fn setting_plugin(self) -> &'static str {
        match self {
            Self::Claude => "roost_claude_code_plugin",
            Self::Codex => "roost_codex_plugin",
        }
    }

    pub fn is_on(self, conn: &Connection) -> AppResult<bool> {
        Ok(db::get_setting(conn, self.setting())?.as_deref() == Some("on"))
    }

    pub fn choose(self, conn: &Connection, on: bool) -> AppResult<()> {
        db::set_setting(conn, self.setting(), if on { "on" } else { "off" })
    }

    pub fn has_plugin(self, conn: &Connection) -> AppResult<bool> {
        Ok(db::get_setting(conn, self.setting_plugin())?.is_some())
    }

    /// Whether the tool has the plugin as it is now. It keeps a copy.
    pub fn has_this_plugin(self, conn: &Connection) -> AppResult<bool> {
        Ok(db::get_setting(conn, self.setting_plugin())?.as_deref() == Some(VERSION))
    }

    pub fn set_plugin(self, conn: &Connection, there: bool) -> AppResult<()> {
        if there {
            db::set_setting(conn, self.setting_plugin(), VERSION)
        } else {
            db::delete_setting(conn, self.setting_plugin())
        }
    }

    /// Whether the plugin spoke for the last piece of work. Codex stops running
    /// hooks that changed until the person trusts them again.
    fn speaks(self, conn: &Connection) -> AppResult<bool> {
        Ok(conn
            .query_row(
                "SELECT stage <> 'unheard' FROM outside_work WHERE source = ?1
                 ORDER BY started_at DESC LIMIT 1",
                [self.id()],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(false))
    }

    pub fn status(self, conn: &Connection) -> AppResult<Status> {
        let heard = self.speaks(conn)?;
        Ok(Status {
            id: self.id().into(),
            name: self.name().into(),
            found: self.path().is_some(),
            choice: db::get_setting(conn, self.setting())?.unwrap_or_default(),
            plugin: self.has_plugin(conn)?,
            heard,
            last: last_heard(conn, self.id())?,
            reports: false,
            alerts: alerts::wanted(conn, self.id())?,
            answers: match self {
                Self::Claude => Some(answer::is_on(conn)?),
                Self::Codex => None,
            },
        })
    }

    /// Its command: on PATH, and where installers put it, since an app opened
    /// from the Finder gets a short PATH. Codex is also inside its Mac app.
    pub fn path(self) -> Option<PathBuf> {
        let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        let home = dirs::home_dir();
        dirs.extend(home.iter().map(|h| h.join(".local/bin")));
        if self == Self::Claude {
            dirs.extend(home.iter().map(|h| h.join(".claude/local")));
        }
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
        if self == Self::Codex {
            for apps in std::iter::once(PathBuf::from("/Applications"))
                .chain(home.iter().map(|h| h.join("Applications")))
            {
                dirs.extend(
                    ["ChatGPT.app", "Codex.app"].map(|a| apps.join(a).join("Contents/Resources")),
                );
            }
        }
        let command = match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        };
        dirs.into_iter()
            .map(|d| d.join(command))
            .find(|p| p.is_file())
    }

    /// The command with `args`, ready to start in the home folder.
    pub fn command(self, args: &[&OsStr]) -> Result<tokio::process::Command, String> {
        let bin = self.path().ok_or_else(|| {
            format!(
                "{} isn't installed where Outrein looks for it.",
                self.name()
            )
        })?;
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
        Ok(cmd)
    }

    pub async fn run(self, args: &[&OsStr], limit: Duration) -> Result<String, String> {
        let name = self.name();
        let out = tokio::time::timeout(limit, self.command(args)?.output())
            .await
            .map_err(|_| format!("{name} took too long to answer."))?
            .map_err(|e| format!("Couldn't start {name}: {e}"))?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
        }
        let said = String::from_utf8_lossy(&out.stderr);
        let last = said.lines().rev().find(|l| !l.trim().is_empty());
        Err(last.map_or_else(
            || format!("{name} didn't say why."),
            |l| l.trim().to_string(),
        ))
    }

    // ---- The plugin ----

    fn folder(self, data_dir: &Path) -> PathBuf {
        data_dir.join("roost").join(self.id())
    }

    /// The script the hooks run. It lives outside the plugin, so that it can
    /// follow the app when it moves without installing the plugin again.
    fn script(self, data_dir: &Path) -> PathBuf {
        data_dir.join("roost").join(match self {
            Self::Claude => "note.sh",
            Self::Codex => "note-codex.sh",
        })
    }

    /// The moments that say how work is going. Claude Code has none for a no,
    /// so its list tells that. Codex has no list, and says what ends a wait.
    fn hooks(self) -> &'static [&'static str] {
        match self {
            Self::Claude => &[
                "UserPromptSubmit",
                "PreToolUse",
                "PermissionRequest",
                "Stop",
                "StopFailure",
                "SessionEnd",
            ],
            Self::Codex => &[
                "UserPromptSubmit",
                "PreToolUse",
                "PermissionRequest",
                "PostToolUse",
                "Stop",
                "Interrupt",
                "SessionEnd",
            ],
        }
    }

    /// Writes the plugin and its script. Done again each time the app opens.
    pub fn write_plugin(self, data_dir: &Path, app: &Path) -> std::io::Result<()> {
        let root = self.folder(data_dir);
        let plugin = root.join("plugin");
        let script = self.script(data_dir);
        let hooks: serde_json::Map<String, serde_json::Value> = self
            .hooks()
            .iter()
            .map(|event| {
                // PPID is the tool itself, which leads to its window.
                let command = format!(
                    "s={}; [ ! -f \"$s\" ] || sh \"$s\" {} \"$PPID\"",
                    quoted(&script),
                    match *event {
                        "PreToolUse" => "step",
                        "PostToolUse" => "after",
                        _ => "tell",
                    },
                );
                let hook = json!({ "type": "command", "command": command, "timeout": 5 });
                ((*event).to_string(), json!([{ "hooks": [hook] }]))
            })
            .collect();
        let manifest = json!({ "name": PLUGIN, "version": VERSION, "description": ABOUT });
        let (market, manifest_at) = match self {
            Self::Claude => (
                (
                    root.join(".claude-plugin/marketplace.json"),
                    json!({ "name": MARKET, "owner": { "name": "Outrein" }, "plugins": [
                        { "name": PLUGIN, "source": "./plugin", "description": ABOUT },
                        { "name": ANSWERS, "source": "./answers", "description": ABOUT_ANSWERS },
                    ]}),
                ),
                ".claude-plugin/plugin.json",
            ),
            Self::Codex => (
                (
                    root.join(".agents/plugins/marketplace.json"),
                    json!({ "name": MARKET, "interface": { "displayName": "Outrein" }, "plugins": [{
                        "name": PLUGIN,
                        "source": { "source": "local", "path": "./plugin" },
                        "policy": { "installation": "AVAILABLE", "authentication": "ON_INSTALL" },
                        "category": "Productivity",
                    }]}),
                ),
                ".codex-plugin/plugin.json",
            ),
        };
        for (path, text) in [
            market,
            (plugin.join(manifest_at), manifest),
            (plugin.join("hooks/hooks.json"), json!({ "hooks": hooks })),
        ] {
            std::fs::create_dir_all(path.parent().expect("inside the plugin"))?;
            std::fs::write(path, format!("{text:#}\n"))?;
        }
        if self == Self::Claude {
            Self::write_answers(&root.join("answers"), data_dir, app)?;
        }
        // A tool that ran only matters when a question came before it, and
        // looking for one is much quicker than starting the app.
        let skip = format!(
            "[ \"$1\" = after ] && ! grep -qs '\"state\":\"waiting\"' {}/{}.*.json && exit 0\n",
            quoted(&notes::dir(data_dir)),
            self.id(),
        );
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\n# Written by Outrein. Leaves a note for Roost, and never holds up the tool that runs it.\n\
                 {skip}a={}\n[ -x \"$a\" ] || exit 0\nn() {{ \"$a\" --data-dir {} note {} --pid \"$2\" >/dev/null 2>&1; }}\n\
                 # A step is told on the side, so that the tool goes on at once.\n\
                 if [ \"$1\" = step ]; then exec 3<&0; (exec <&3 >/dev/null 2>&1; n \"$@\") & else n \"$@\"; fi\nexit 0\n",
                quoted(app),
                quoted(data_dir),
                self.id(),
            ),
        )
    }

    fn answers_script(data_dir: &Path) -> PathBuf {
        data_dir.join("roost").join("answer.sh")
    }

    /// The plugin that waits for an answer, and its script. What the script
    /// prints is the answer, so only Outrein may print there.
    fn write_answers(plugin: &Path, data_dir: &Path, app: &Path) -> std::io::Result<()> {
        let script = Self::answers_script(data_dir);
        let command = format!("s={}; [ ! -f \"$s\" ] || exec sh \"$s\"", quoted(&script));
        let hook = json!({ "type": "command", "command": command, "timeout": WAITS });
        for (at, text) in [
            (
                ".claude-plugin/plugin.json",
                json!({ "name": ANSWERS, "version": "1.0.0", "description": ABOUT_ANSWERS }),
            ),
            (
                "hooks/hooks.json",
                json!({ "hooks": { "PermissionRequest": [{ "hooks": [hook] }] } }),
            ),
        ] {
            let path = plugin.join(at);
            std::fs::create_dir_all(path.parent().expect("inside the plugin"))?;
            std::fs::write(path, format!("{text:#}\n"))?;
        }
        std::fs::write(
            script,
            format!(
                "#!/bin/sh\n# Written by Outrein. Waits for your answer in Roost. Claude Code asks you by itself too.\n\
                 a={}\n[ -x \"$a\" ] && \"$a\" --data-dir {} answer claude-code 2>/dev/null\nexit 0\n",
                quoted(app),
                quoted(data_dir),
            ),
        )
    }

    /// Adds the plugin that waits for an answer.
    pub async fn add_answers(data_dir: &Path) -> Result<(), String> {
        Self::Claude.add_market(data_dir).await?;
        Self::Claude
            .plugins(&["install"], format!("{ANSWERS}@{MARKET}").as_ref())
            .await
    }

    /// Without its script the plugin does nothing, so that goes first.
    pub async fn remove_answers(data_dir: &Path) -> Result<(), String> {
        let _ = std::fs::remove_file(Self::answers_script(data_dir));
        Self::Claude
            .plugins(&["uninstall"], format!("{ANSWERS}@{MARKET}").as_ref())
            .await
    }

    async fn add_market(self, data_dir: &Path) -> Result<(), String> {
        let app = crate::cli_install::running_binary()?;
        self.write_plugin(data_dir, &app)
            .map_err(|e| format!("Couldn't write the plugin: {e}"))?;
        let place = self.folder(data_dir);
        self.plugins(&["marketplace", "add"], place.as_os_str())
            .await
    }

    pub async fn add_plugin(self, data_dir: &Path) -> Result<(), String> {
        self.add_market(data_dir).await?;
        let add = match self {
            Self::Claude => "install",
            Self::Codex => "add",
        };
        self.plugins(&[add], format!("{PLUGIN}@{MARKET}").as_ref())
            .await
    }

    /// Has the tool copy the plugin again, after it changed.
    pub async fn renew_plugin(self, data_dir: &Path) -> Result<(), String> {
        match self {
            Self::Claude => {
                let app = crate::cli_install::running_binary()?;
                self.write_plugin(data_dir, &app)
                    .map_err(|e| format!("Couldn't write the plugin: {e}"))?;
                self.plugins(&["update"], format!("{PLUGIN}@{MARKET}").as_ref())
                    .await
            }
            Self::Codex => self.add_plugin(data_dir).await,
        }
    }

    pub async fn remove_plugin(self, data_dir: &Path) -> Result<(), String> {
        let remove = match self {
            Self::Claude => "uninstall",
            Self::Codex => "remove",
        };
        let plugin = self
            .plugins(&[remove], format!("{PLUGIN}@{MARKET}").as_ref())
            .await;
        let market = self
            .plugins(&["marketplace", "remove"], MARKET.as_ref())
            .await;
        // Without the script, a plugin that is left behind does nothing.
        let _ = std::fs::remove_file(self.script(data_dir));
        for n in notes::all(data_dir).iter().filter(|n| n.from == self.id()) {
            n.remove(data_dir);
        }
        plugin.and(market)
    }

    async fn plugins(self, verbs: &[&str], what: &OsStr) -> Result<(), String> {
        let mut args: Vec<&OsStr> = vec!["plugin".as_ref()];
        args.extend(verbs.iter().map(|v| OsStr::new(*v)));
        args.push(what);
        self.run(&args, Duration::from_secs(60)).await.map(|_| ())
    }
}

fn quoted(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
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

/// Brings forward the app a session runs in: a terminal, an editor or the
/// tool's own app.
pub async fn go_to(data_dir: &Path, source: &str, session: &str) -> AppResult<()> {
    let gone = || AppError::Other("That session isn't open any more.".into());
    let listed = || claude::pids().lock().unwrap().get(session).copied();
    let noted = || {
        notes::all(data_dir)
            .into_iter()
            .find(|n| n.from == source && n.id == session)?
            .pid
    };
    let pid = if source == notes::CLAUDE {
        listed()
    } else {
        noted()
    }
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
            "Outrein can't tell which window that session is in. Look in the app or terminal where you started it.".into(),
        )
    })?;
    let opened = run("/usr/bin/open", vec![app.into_os_string()]).await;
    match opened {
        Ok(out) if out.status.success() => Ok(()),
        _ => Err(AppError::Other("Couldn't bring that app forward.".into())),
    }
}

// ---- When to look ----

static WATCHED_AT: Mutex<Option<Instant>> = Mutex::new(None);

/// Roost is on screen.
pub fn watched() {
    *WATCHED_AT.lock().unwrap() = Some(Instant::now());
}

/// Whether the person looks at Roost now.
pub fn on_screen() -> bool {
    WATCHED_AT
        .lock()
        .unwrap()
        .is_some_and(|t| t.elapsed() < Duration::from_secs(5))
}

impl Tool {
    /// Whether it is time to ask again, `last` ago: often while Roost is on
    /// screen. Claude Code's list ends a wait, so a new note asks at once, and
    /// a wait asks often. Codex's only adds names and older threads, and takes
    /// a couple of seconds to start.
    pub fn due(self, last: Option<Duration>, new_note: bool, waits: bool) -> bool {
        let on_screen = on_screen();
        let every = Duration::from_secs(match self {
            Self::Claude if new_note => 0,
            Self::Claude if on_screen || waits => 3,
            Self::Claude => 15,
            Self::Codex if on_screen => 30,
            Self::Codex => 5 * 60,
        });
        last.is_none_or(|l| l >= every)
    }
}

/// Internal v1 adapter advertisement. Capabilities describe existing paths;
/// availability is a probe result, never permission or proof of completion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capability {
    pub version: u32,
    pub agent_id: String,
    pub adapter_id: String,
    pub enabled: bool,
    pub availability: String,
    pub start_jobs: Vec<String>,
    pub observe: bool,
    pub open_session: bool,
    pub stop_owned: bool,
    pub resume_owned: bool,
    pub evidence: Vec<String>,
    pub usage: bool,
    pub model: Option<String>,
}

pub fn capabilities(conn: &Connection, crew: &[super::board::Hand]) -> AppResult<Vec<Capability>> {
    let off = super::reporters::off(conn)?;
    crew.iter()
        .map(|hand| {
            let native = hand.key == "outrein" || hand.key.starts_with("outrein:");
            let tool = Tool::from_id(&hand.key);
            let profile = hand
                .key
                .strip_prefix("outrein:")
                .map(|id| crate::profiles::get(conn, id))
                .transpose()?
                .flatten();
            let enabled = native || !off.contains(&hand.key);
            Ok(Capability {
                version: 1,
                agent_id: hand.key.clone(),
                adapter_id: if native {
                    "outrein".into()
                } else if tool.is_some() {
                    hand.key.clone()
                } else {
                    "notes".into()
                },
                enabled,
                availability: if let Some(t) = tool {
                    if t.path().is_some() {
                        "available"
                    } else {
                        "unavailable"
                    }
                } else {
                    "unknown"
                }
                .into(),
                // Native launch is WP06. Observing a source never grants execution.
                start_jobs: if tool.is_some() {
                    ["build", "test", "review", "fix"]
                        .map(String::from)
                        .to_vec()
                } else {
                    Vec::new()
                },
                observe: true,
                open_session: true,
                stop_owned: tool.is_some(),
                resume_owned: false,
                evidence: if native {
                    vec!["nativeChecks".into()]
                } else {
                    vec!["importedReports".into()]
                },
                usage: native,
                model: profile.and_then(|p| p.model),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::notes::tests::Temp;
    use super::*;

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
        Tool::Claude.write_plugin(&data, &app).unwrap();
        let hooks: serde_json::Value = serde_json::from_slice(
            &std::fs::read(Tool::Claude.folder(&data).join("plugin/hooks/hooks.json")).unwrap(),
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
            format!(
                "--data-dir|{}|note|claude-code|--pid|{}|{{}}",
                data.display(),
                std::process::id()
            )
        );
        // The app is gone, then the script too: still quiet.
        std::fs::remove_file(&app).unwrap();
        run();
        std::fs::remove_file(Tool::Claude.script(&data)).unwrap();
        run();
    }

    #[cfg(unix)]
    #[test]
    fn the_plugin_for_answers_stands_alone_and_prints_what_the_app_says() {
        use std::os::unix::fs::PermissionsExt;
        let t = Temp::new();
        let app = t.0.join("My App");
        std::fs::write(
            &app,
            "#!/bin/sh\nshift 2\necho \"$@\"\necho no >&2\nexit 3\n",
        )
        .unwrap();
        std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();
        Tool::Claude.write_plugin(&t.0, &app).unwrap();
        let root = Tool::Claude.folder(&t.0);
        let hooks = |plugin: &str| -> serde_json::Value {
            let at = root.join(plugin).join("hooks/hooks.json");
            serde_json::from_slice(&std::fs::read(at).unwrap()).unwrap()
        };
        // The plugin that everybody has never waits.
        for (_, hook) in hooks("plugin")["hooks"].as_object().unwrap() {
            assert_eq!(hook[0]["hooks"][0]["timeout"], 5);
        }
        let hooks = hooks("answers");
        assert_eq!(hooks["hooks"].as_object().unwrap().len(), 1);
        let hook = &hooks["hooks"]["PermissionRequest"][0]["hooks"][0];
        let run = || {
            let out = std::process::Command::new("sh")
                .args(["-c", hook["command"].as_str().unwrap()])
                .output()
                .unwrap();
            assert!(out.status.success() && out.stderr.is_empty());
            String::from_utf8(out.stdout).unwrap()
        };
        assert_eq!(run(), "answer claude-code\n");
        std::fs::remove_file(Tool::answers_script(&t.0)).unwrap();
        assert_eq!(run(), "");
    }

    #[test]
    fn codex_isnt_heard_any_more_once_its_last_work_came_without_a_hook() {
        let conn = crate::db::open_in_memory().unwrap();
        let add = |stage: &str, at: i64| {
            conn.execute(
                "INSERT INTO outside_work (id, source, app, session, folder, title, stage, started_at, seen_at)
                 VALUES (?2, 'codex', 'Codex', ?2, '/g', '', ?1, ?2, ?2)",
                rusqlite::params![stage, at],
            )
            .unwrap();
            Tool::Codex.speaks(&conn).unwrap()
        };
        assert!(!Tool::Codex.speaks(&conn).unwrap());
        assert!(add("finished", 1));
        assert!(!add("unheard", 2));
        assert!(add("working", 3));
    }

    /// The app gets a step on the side, whole, while the script is done.
    #[cfg(unix)]
    #[test]
    fn a_step_doesnt_hold_up_the_tool() {
        use std::os::unix::fs::PermissionsExt;
        let t = Temp::new();
        let app = t.0.join("app");
        std::fs::write(&app, "#!/bin/sh\nsleep 1\ncat > \"$2/got\"\n").unwrap();
        std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();
        Tool::Claude.write_plugin(&t.0, &app).unwrap();
        let mut run = std::process::Command::new("sh")
            .arg(Tool::Claude.script(&t.0))
            .args(["step", "1"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(&mut run.stdin.take().unwrap(), b"{}").unwrap();
        assert!(run.wait_with_output().unwrap().status.success());
        let got = t.0.join("got");
        assert!(!got.exists());
        for _ in 0..100 {
            if std::fs::read(&got).is_ok_and(|g| g == b"{}") {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the step never came");
    }

    #[cfg(unix)]
    #[test]
    fn a_tool_that_ran_starts_the_app_only_when_something_waits() {
        use std::os::unix::fs::PermissionsExt;
        let t = Temp::new();
        let app = t.0.join("app");
        std::fs::write(&app, "#!/bin/sh\ntouch \"$2/ran\"\n").unwrap();
        std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();
        Tool::Codex.write_plugin(&t.0, &app).unwrap();
        let ran = |moment: &str| {
            let _ = std::fs::remove_file(t.0.join("ran"));
            let script = Tool::Codex.script(&t.0);
            let out = std::process::Command::new("sh")
                .arg(script)
                .args([moment, "1"])
                .output()
                .unwrap();
            assert!(out.status.success() && out.stdout.is_empty());
            t.0.join("ran").exists()
        };
        assert!(ran("tell"));
        assert!(!ran("after"));
        let ask = r#"{"hook_event_name":"PermissionRequest","session_id":"s","tool_name":"Bash","tool_input":{"command":"ls"}}"#;
        notes::take(&t.0, notes::CODEX, None, ask.as_bytes());
        assert!(ran("after"));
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
