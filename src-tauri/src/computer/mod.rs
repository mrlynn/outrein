//! Computer use, part 1: the agent reads another Mac app through the
//! accessibility tree and presses its controls (docs/plan-computer-use.md).
//!
//! Text first: `ui_read` returns a numbered outline of an app's windows,
//! and `ui_click` presses an element by its ref with `AXPress`. There are no
//! synthetic mouse or key events yet, and no screenshots.
//!
//! Safety: off by default; only apps the person allowed (in Settings, for a
//! chat, or once); a fixed list of apps that can never be used; nothing for
//! headless runs, goals, threads or subagents; Esc anywhere stops the run.

pub mod actions;
pub mod outline;
mod overlay;

#[cfg(test)]
pub mod fake;
#[cfg(target_os = "macos")]
mod macos;

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db;
use crate::error::{AppError, AppResult};
use crate::tools::Permission;
use outline::Outline;

pub const READ_TOOL: &str = "ui_read";
pub const CLICK_TOOL: &str = "ui_click";
pub const TYPE_TOOL: &str = "ui_type";
pub const KEY_TOOL: &str = "ui_key";
pub const SCROLL_TOOL: &str = "ui_scroll";
pub const MENU_TOOL: &str = "ui_menu";
pub const OPEN_TOOL: &str = "open_app";
pub const TOOLS: &[&str] = &[
    READ_TOOL,
    CLICK_TOOL,
    TYPE_TOOL,
    KEY_TOOL,
    SCROLL_TOOL,
    MENU_TOOL,
    OPEN_TOOL,
];
pub const SETTING: &str = "computer_use";
/// Apps allowed for one chat: `computer_apps.<chat id>`, a JSON list of bundle ids.
const CHAT_PREFIX: &str = "computer_apps.";
/// How long the app gets to update after a press before it is read again.
pub(crate) const SETTLE: Duration = Duration::from_millis(350);

/// Bundle ids the agent may never use, whatever the person allows, and why.
/// Shells and script runners would get round the command sandbox and rules;
/// the rest hold passwords or change the system.
pub const NEVER: &[(&str, &str)] = &[
    ("dev.openharness.app", "OpenHarness can't drive itself"),
    (
        "com.apple.systempreferences",
        "System Settings changes the whole Mac",
    ),
    (
        "com.apple.SystemSettings",
        "System Settings changes the whole Mac",
    ),
    (
        "com.apple.keychainaccess",
        "Keychain Access holds passwords",
    ),
    ("com.apple.Passwords", "Passwords holds passwords"),
    (
        "com.apple.securityagent",
        "security prompts are for you to answer",
    ),
    (
        "com.apple.Terminal",
        "a terminal would get round the command sandbox",
    ),
    (
        "com.googlecode.iterm2",
        "a terminal would get round the command sandbox",
    ),
    (
        "com.mitchellh.ghostty",
        "a terminal would get round the command sandbox",
    ),
    (
        "dev.warp.Warp-Stable",
        "a terminal would get round the command sandbox",
    ),
    (
        "net.kovidgoyal.kitty",
        "a terminal would get round the command sandbox",
    ),
    (
        "org.alacritty",
        "a terminal would get round the command sandbox",
    ),
    (
        "com.github.wez.wezterm",
        "a terminal would get round the command sandbox",
    ),
    ("com.apple.ScriptEditor2", "Script Editor runs scripts"),
    ("com.apple.Automator", "Automator runs scripts"),
    ("com.apple.shortcuts", "Shortcuts runs scripts"),
    ("com.apple.installer", "installers change the system"),
    ("com.1password.1password", "1Password holds passwords"),
    ("com.agilebits.onepassword7", "1Password holds passwords"),
    ("com.bitwarden.desktop", "Bitwarden holds passwords"),
    ("org.keepassxc.keepassxc", "KeePassXC holds passwords"),
    ("com.lastpass.LastPass", "LastPass holds passwords"),
];

/// Why an app can never be used, if it can't.
pub fn never_allowed(bundle_id: &str) -> Option<&'static str> {
    NEVER
        .iter()
        .find(|(id, _)| id.eq_ignore_ascii_case(bundle_id))
        .map(|(_, why)| *why)
}

// ---------------------------------------------------------------------------
// Settings

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Offer the computer tools in chats.
    pub enabled: bool,
    /// Apps allowed in every chat.
    pub apps: Vec<AllowedApp>,
    /// When an action in an allowed app asks first.
    pub approve: Approve,
    /// Draw a border and a "using" label around the app's window.
    pub overlay: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            enabled: false,
            apps: Vec::new(),
            approve: Approve::Each,
            overlay: true,
        }
    }
}

/// When an action (anything but reading) asks first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Approve {
    /// Every press, keystroke, scroll and menu pick.
    #[default]
    Each,
    /// Typing, shortcuts, Return, and presses whose name sounds final
    /// (Send, Delete, Buy…).
    Risky,
    /// Never: only the app grant.
    None,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AllowedApp {
    pub bundle_id: String,
    pub name: String,
}

pub fn load(conn: &Connection) -> AppResult<Settings> {
    Ok(db::get_setting(conn, SETTING)?
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default())
}

pub fn save(conn: &Connection, settings: &Settings) -> AppResult<Settings> {
    let mut s = settings.clone();
    let mut seen = HashSet::new();
    s.apps.retain(|a| {
        !a.bundle_id.trim().is_empty()
            && never_allowed(&a.bundle_id).is_none()
            && seen.insert(a.bundle_id.to_lowercase())
    });
    let raw = serde_json::to_string(&s).map_err(|e| AppError::Other(e.to_string()))?;
    db::set_setting(conn, SETTING, &raw)?;
    Ok(s)
}

fn chat_apps(conn: &Connection, conv: &str) -> AppResult<Vec<String>> {
    Ok(db::get_setting(conn, &format!("{CHAT_PREFIX}{conv}"))?
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default())
}

/// Whether the agent may use the app in this chat without asking first.
pub fn granted(conn: &Connection, conv: &str, bundle_id: &str) -> AppResult<bool> {
    if never_allowed(bundle_id).is_some() {
        return Ok(false);
    }
    let same = |id: &str| id.eq_ignore_ascii_case(bundle_id);
    Ok(load(conn)?.apps.iter().any(|a| same(&a.bundle_id))
        || chat_apps(conn, conv)?.iter().any(|id| same(id)))
}

pub fn grant_chat(conn: &Connection, conv: &str, bundle_id: &str) -> AppResult<()> {
    let mut ids = chat_apps(conn, conv)?;
    if !ids.iter().any(|id| id.eq_ignore_ascii_case(bundle_id)) {
        ids.push(bundle_id.to_string());
    }
    let raw = serde_json::to_string(&ids).map_err(|e| AppError::Other(e.to_string()))?;
    db::set_setting(conn, &format!("{CHAT_PREFIX}{conv}"), &raw)
}

pub fn grant_always(conn: &Connection, app: &AppInfo) -> AppResult<()> {
    let mut s = load(conn)?;
    s.apps.push(AllowedApp {
        bundle_id: app.bundle_id.clone(),
        name: app.name.clone(),
    });
    save(conn, &s).map(|_| ())
}

/// Whether to offer the tools in this chat. Threads run with nobody
/// watching, so they get none.
pub fn offered(conn: &Connection, conv: &str) -> AppResult<bool> {
    Ok(load(conn)?.enabled && system().supported() && crate::threads::get(conn, conv)?.is_none())
}

// ---------------------------------------------------------------------------
// The desktop

/// A running app with a window of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub bundle_id: String,
    pub pid: i32,
}

/// One accessibility element, read once.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub role: String,
    pub subrole: String,
    pub title: String,
    pub description: String,
    pub value: Option<String>,
    pub enabled: bool,
    pub focused: bool,
    /// A password field. Its value is never read.
    pub secure: bool,
    /// Has an `AXPress` action.
    pub pressable: bool,
    pub size: Option<(f64, f64)>,
    /// Top-left corner in screen points.
    pub position: Option<(f64, f64)>,
    pub children: Vec<Node>,
}

impl Node {
    /// The middle of the element on screen, if it has a frame.
    pub fn center(&self) -> Option<(f64, f64)> {
        let (x, y) = self.position?;
        let (w, h) = self.size?;
        (w > 0.0 && h > 0.0).then_some((x + w / 2.0, y + h / 2.0))
    }

    /// x, y, width, height.
    pub fn frame(&self) -> Option<(f64, f64, f64, f64)> {
        let (x, y) = self.position?;
        let (w, h) = self.size?;
        Some((x, y, w, h))
    }
}

impl Default for Node {
    fn default() -> Self {
        Node {
            role: String::new(),
            subrole: String::new(),
            title: String::new(),
            description: String::new(),
            value: None,
            enabled: true,
            focused: false,
            secure: false,
            pressable: false,
            size: None,
            position: None,
            children: Vec::new(),
        }
    }
}

/// What the tools need from the Mac. The macOS one talks to the
/// accessibility API; tests use a fake.
pub trait Desktop: Send + Sync {
    /// Computer use works on this platform at all.
    fn supported(&self) -> bool;
    /// macOS has given the app Accessibility access.
    fn trusted(&self) -> bool;
    /// Apps with a Dock icon, in no special order.
    fn apps(&self) -> Vec<AppInfo>;
    /// The app's windows (at most a few), then its menu bar when `menus`.
    fn read(&self, app: &AppInfo, menus: bool) -> Result<Vec<Node>, String>;
    /// Presses the element at `path` (from `read` with menus on), after
    /// checking it still has `role`.
    fn press(&self, app: &AppInfo, path: &[usize], role: &str) -> Result<(), String>;
    /// Gives the element keyboard focus.
    fn focus(&self, app: &AppInfo, path: &[usize], role: &str) -> Result<(), String>;
    /// Replaces a field's text.
    fn set_value(
        &self,
        app: &AppInfo,
        path: &[usize],
        role: &str,
        text: &str,
    ) -> Result<(), String>;
    /// The app's focused element is a password field.
    fn focused_secure(&self, app: &AppInfo) -> bool;
    /// Types text into the app, at its focused element.
    fn type_text(&self, app: &AppInfo, text: &str) -> Result<(), String>;
    /// Presses a key, with modifiers, in the app.
    fn key(&self, app: &AppInfo, key: &actions::Key) -> Result<(), String>;
    /// Scrolls at a point on screen, in lines (down and right are positive).
    fn scroll(&self, app: &AppInfo, at: (f64, f64), dx: i32, dy: i32) -> Result<(), String>;
    /// Brings the app forward and clicks a point on screen, then puts the
    /// pointer back.
    fn click_at(&self, app: &AppInfo, at: (f64, f64)) -> Result<(), String>;
    /// An installed app by name or bundle id, running or not (pid 0 if not).
    fn installed(&self, query: &str) -> Option<AppInfo>;
    /// Opens the app and waits for it.
    fn launch(&self, app: &AppInfo) -> Result<AppInfo, String>;
}

#[cfg(not(target_os = "macos"))]
struct Unsupported;

#[cfg(not(target_os = "macos"))]
impl Desktop for Unsupported {
    fn supported(&self) -> bool {
        false
    }
    fn trusted(&self) -> bool {
        false
    }
    fn apps(&self) -> Vec<AppInfo> {
        Vec::new()
    }
    fn read(&self, _: &AppInfo, _: bool) -> Result<Vec<Node>, String> {
        Err("Computer use only works on macOS.".into())
    }
    fn press(&self, _: &AppInfo, _: &[usize], _: &str) -> Result<(), String> {
        Err(MAC_ONLY.into())
    }
    fn focus(&self, _: &AppInfo, _: &[usize], _: &str) -> Result<(), String> {
        Err(MAC_ONLY.into())
    }
    fn set_value(&self, _: &AppInfo, _: &[usize], _: &str, _: &str) -> Result<(), String> {
        Err(MAC_ONLY.into())
    }
    fn focused_secure(&self, _: &AppInfo) -> bool {
        false
    }
    fn type_text(&self, _: &AppInfo, _: &str) -> Result<(), String> {
        Err(MAC_ONLY.into())
    }
    fn key(&self, _: &AppInfo, _: &actions::Key) -> Result<(), String> {
        Err(MAC_ONLY.into())
    }
    fn scroll(&self, _: &AppInfo, _: (f64, f64), _: i32, _: i32) -> Result<(), String> {
        Err(MAC_ONLY.into())
    }
    fn click_at(&self, _: &AppInfo, _: (f64, f64)) -> Result<(), String> {
        Err(MAC_ONLY.into())
    }
    fn installed(&self, _: &str) -> Option<AppInfo> {
        None
    }
    fn launch(&self, _: &AppInfo) -> Result<AppInfo, String> {
        Err(MAC_ONLY.into())
    }
}

#[cfg(not(target_os = "macos"))]
const MAC_ONLY: &str = "Computer use only works on macOS.";

/// The real desktop on macOS; elsewhere one that refuses politely.
pub fn system() -> &'static dyn Desktop {
    #[cfg(target_os = "macos")]
    {
        static MAC: macos::Mac = macos::Mac;
        &MAC
    }
    #[cfg(not(target_os = "macos"))]
    {
        static NONE: Unsupported = Unsupported;
        &NONE
    }
}

/// Asks macOS to list the app in Privacy & Security › Accessibility, and
/// opens that pane so the person can switch it on.
pub fn request_access() {
    #[cfg(target_os = "macos")]
    macos::request_access();
}

/// Finds a running app by name or bundle id, case ignored.
pub fn find_app(apps: &[AppInfo], query: &str) -> Result<AppInfo, String> {
    let q = query.trim().trim_end_matches(".app");
    if q.is_empty() {
        return Err("Error: name the app, such as \"Calculator\".".into());
    }
    let lower = q.to_lowercase();
    let by = |f: &dyn Fn(&AppInfo) -> bool| apps.iter().find(|a| f(a)).cloned();
    by(&|a| a.bundle_id.eq_ignore_ascii_case(q))
        .or_else(|| by(&|a| a.name.eq_ignore_ascii_case(q)))
        .or_else(|| by(&|a| a.name.to_lowercase().starts_with(&lower)))
        .ok_or_else(|| {
            let mut names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            format!(
                "Error: \"{q}\" isn't open. Ask the person to open it; this tool can't launch apps yet. Open apps: {}.",
                names.join(", ")
            )
        })
}

// ---------------------------------------------------------------------------
// Reads, kept per chat so refs work across calls

struct Read {
    app: AppInfo,
    outline: Outline,
    next_id: u32,
    /// The read listed the menu bar.
    menus: bool,
}

/// The app's last read, or a fresh one when there is none yet, so an
/// action can report what it changed.
pub(crate) fn baseline(
    desktop: &dyn Desktop,
    conv: &str,
    app: &AppInfo,
) -> Result<(Outline, bool), String> {
    {
        let reads = reads().lock().unwrap();
        if let Some(r) = reads.get(conv)
            && r.app.bundle_id == app.bundle_id
        {
            return Ok((r.outline.clone(), r.menus));
        }
    }
    let roots = desktop.read(app, false)?;
    note_window(app, &roots);
    let mut next_id = 0;
    let o = outline::build(
        &app.name,
        &roots,
        &[],
        &mut next_id,
        None,
        outline::MAX_CHARS,
    );
    reads().lock().unwrap().insert(
        conv.to_string(),
        Read {
            app: app.clone(),
            outline: o.clone(),
            next_id,
            menus: false,
        },
    );
    Ok((o, false))
}

/// The entry for a ref from the chat's last read.
pub(crate) fn entry_for(conv: &str, raw: &str) -> Result<outline::Entry, String> {
    let raw = raw
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_lowercase();
    let reads = reads().lock().unwrap();
    let Some(r) = reads.get(conv) else {
        return Err("Error: call ui_read first, then use a ref from it.".into());
    };
    let id: Option<u32> = raw.strip_prefix('e').unwrap_or(&raw).parse().ok();
    id.and_then(|id| r.outline.entries.iter().find(|e| e.id == id))
        .cloned()
        .ok_or_else(|| {
            format!(
                "Error: there is no ref \"{raw}\" in the last read of {}. Use a ref from it, such as e3, or read again.",
                r.app.name
            )
        })
}

fn reads() -> &'static Mutex<HashMap<String, Read>> {
    static READS: OnceLock<Mutex<HashMap<String, Read>>> = OnceLock::new();
    READS.get_or_init(Default::default)
}

pub fn forget(conv: &str) {
    reads().lock().unwrap().remove(conv);
}

/// The app a call acts on, for the app grant check before it runs.
pub fn target(
    desktop: &dyn Desktop,
    conv: &str,
    name: &str,
    args: &Value,
) -> Result<AppInfo, String> {
    if !desktop.supported() {
        return Err("Error: computer use only works on macOS.".into());
    }
    if !desktop.trusted() {
        return Err(NOT_TRUSTED.into());
    }
    let named = args
        .get("app")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|a| !a.is_empty());
    let app = match (name, named) {
        (OPEN_TOOL, query) => {
            let query = query.unwrap_or_default();
            match find_app(&desktop.apps(), query) {
                Ok(app) => app,
                Err(_) => desktop
                    .installed(query)
                    .ok_or_else(|| format!("Error: no app called \"{query}\" is installed."))?,
            }
        }
        (READ_TOOL, query) => find_app(&desktop.apps(), query.unwrap_or_default())?,
        (_, Some(query)) => find_app(&desktop.apps(), query)?,
        _ => {
            let reads = reads().lock().unwrap();
            match reads.get(conv) {
                Some(r) => r.app.clone(),
                None => {
                    return Err(
                        "Error: call ui_read first to see the app, then act on it by ref.".into(),
                    );
                }
            }
        }
    };
    if let Some(why) = never_allowed(&app.bundle_id) {
        return Err(format!(
            "Error: {} can never be used here: {why}. Don't try again.",
            app.name
        ));
    }
    if app.pid != 0 && app.pid == std::process::id() as i32 {
        return Err("Error: OpenHarness can't drive itself.".into());
    }
    Ok(app)
}

const NOT_TRUSTED: &str = "Error: OpenHarness doesn't have Accessibility access yet. Tell the person to turn it on in Settings › Agent & Tools › Computer use, then try again.";

/// `ui_read`: the outline of the app's windows.
pub fn read(desktop: &dyn Desktop, conv: &str, app: &AppInfo, args: &Value) -> (bool, String) {
    let filter = args.get("filter").and_then(Value::as_str);
    let menus = args.get("menus").and_then(Value::as_bool).unwrap_or(false);
    let roots = match desktop.read(app, menus) {
        Ok(r) => r,
        Err(e) => return (false, format!("Error: {e}")),
    };
    let mut reads = reads().lock().unwrap();
    let (prior, mut next_id) = match reads.get(conv) {
        Some(r) if r.app.bundle_id == app.bundle_id => (r.outline.entries.clone(), r.next_id),
        _ => (Vec::new(), 0),
    };
    note_window(app, &roots);
    let o = outline::build(
        &app.name,
        &roots,
        &prior,
        &mut next_id,
        filter,
        outline::MAX_CHARS,
    );
    let mut text = o.text.clone();
    if !o.entries.is_empty() {
        text.push_str("\nPress an element with ui_click and its ref, such as ref: \"e3\".");
    }
    reads.insert(
        conv.to_string(),
        Read {
            app: app.clone(),
            outline: o,
            next_id,
            menus,
        },
    );
    (true, text)
}

/// `ui_click`: presses an element by ref, then reports what changed.
pub fn click(desktop: &dyn Desktop, conv: &str, args: &Value) -> (bool, String) {
    let raw = args
        .get("ref")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_lowercase();
    let (app, entry, before, menus) = {
        let reads = reads().lock().unwrap();
        let Some(r) = reads.get(conv) else {
            return (
                false,
                "Error: call ui_read first, then press an element by its ref.".into(),
            );
        };
        let id: Option<u32> = raw.strip_prefix('e').unwrap_or(&raw).parse().ok();
        let Some(entry) = id.and_then(|id| r.outline.entries.iter().find(|e| e.id == id)) else {
            return (
                false,
                format!(
                    "Error: there is no ref \"{raw}\" in the last read of {}. Use a ref from it, such as e3, or read again.",
                    r.app.name
                ),
            );
        };
        (r.app.clone(), entry.clone(), r.outline.clone(), r.menus)
    };
    if entry.role == "AXTextField" || entry.role == "AXTextArea" {
        return (
            false,
            format!(
                "Error: {} is a text field. To type in it, call ui_type with ref \"{}\".",
                entry.tag(),
                entry.tag()
            ),
        );
    }
    let roots = match desktop.read(&app, true) {
        Ok(r) => r,
        Err(e) => return (false, format!("Error: {e}")),
    };
    let path = match outline::locate(&roots, &entry) {
        Ok(p) => p,
        Err(e) => return (false, format!("Error: {e}")),
    };
    let node = outline::at(&roots, &path);
    if node.is_some_and(|n| !n.enabled) {
        return (
            false,
            format!("Error: {} ({}) is disabled.", entry.tag(), entry.line),
        );
    }
    let how = if node.is_some_and(|n| n.pressable) {
        if let Err(e) = desktop.press(&app, &path, &entry.role) {
            return (false, format!("Error: {e}"));
        }
        "Pressed"
    } else if let Some(at) = node.and_then(Node::center) {
        // No press action (a row, a cell, a picture): click its middle.
        if let Err(e) = desktop.click_at(&app, at) {
            return (false, format!("Error: {e}"));
        }
        "Clicked"
    } else {
        return (
            false,
            format!(
                "Error: {} ({}) can't be pressed or clicked. Pick a button, checkbox or menu item.",
                entry.tag(),
                entry.line
            ),
        );
    };
    let out = format!("{how} {} {} in {}.", entry.tag(), entry.line, app.name);
    finish(desktop, conv, app, &before, menus, out)
}

/// After an action: waits for the app to settle, reads it again and adds
/// what changed. Refs keep their numbers.
pub(crate) fn finish(
    desktop: &dyn Desktop,
    conv: &str,
    app: AppInfo,
    before: &Outline,
    menus: bool,
    mut out: String,
) -> (bool, String) {
    std::thread::sleep(SETTLE);
    let after_roots = match desktop.read(&app, menus) {
        Ok(r) => r,
        Err(_) => {
            forget(conv);
            out.push_str(" The app can't be read now; it may have closed its window.");
            return (true, out);
        }
    };
    let mut reads = reads().lock().unwrap();
    let mut next_id = reads.get(conv).map(|r| r.next_id).unwrap_or(0);
    let after = outline::build(
        &app.name,
        &after_roots,
        &before.entries,
        &mut next_id,
        None,
        outline::MAX_CHARS,
    );
    let changes = outline::diff(before, &after);
    note_window(&app, &after_roots);
    if changes.is_empty() {
        out.push_str(" Nothing visible changed.");
    } else {
        out.push_str(" Changes:\n");
        for c in &changes {
            out.push_str("- ");
            out.push_str(c);
            out.push('\n');
        }
    }
    if after.hidden == 0 && after.entries.len() != before.entries.len() {
        out.push_str("Call ui_read to see the new elements.");
    }
    reads.insert(
        conv.to_string(),
        Read {
            app,
            outline: after,
            next_id,
            menus,
        },
    );
    (true, out.trim_end().to_string())
}

// ---------------------------------------------------------------------------
// Tools

fn def(name: &str, description: &str, parameters: Value) -> Value {
    json!({
        "type": "function",
        "function": { "name": name, "description": description, "parameters": parameters }
    })
}

pub fn tool_defs(settings: &Settings) -> Vec<Value> {
    let allowed = if settings.apps.is_empty() {
        "No app is allowed in advance, so the person is asked the first time.".to_string()
    } else {
        format!(
            "Allowed without asking: {}. Other apps ask the person first.",
            settings
                .apps
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let app = json!({ "type": "string", "description": "Optional app name; defaults to the app you read last" });
    vec![
        def(
            READ_TOOL,
            &format!(
                "Read a Mac app that is open on the person's screen: its windows, buttons, fields and text, as a numbered outline from the accessibility tree. Each control gets a ref like e12 to use with the other ui_ tools. Read again after things change. Use filter to find something in a long window. {allowed}"
            ),
            json!({
                "type": "object",
                "required": ["app"],
                "properties": {
                    "app": { "type": "string", "description": "The app's name, such as \"Calculator\", or its bundle id" },
                    "filter": { "type": "string", "description": "Optional words to look for; lists only matching controls" },
                    "menus": { "type": "boolean", "description": "Also list the app's menu bar. Defaults to false." }
                }
            }),
        ),
        def(
            CLICK_TOOL,
            "Press a button, checkbox, tab, row or menu item by its ref from the latest ui_read, such as \"e12\". Returns what changed in the app.",
            json!({
                "type": "object",
                "required": ["ref"],
                "properties": {
                    "ref": { "type": "string", "description": "A ref from the latest ui_read, such as \"e12\"" }
                }
            }),
        ),
        def(
            TYPE_TOOL,
            "Type text into a field in the app. Pass the field's ref to type there; without one, the text goes where the app's cursor is. replace: true swaps the field's whole text for yours. Never types into password fields. Returns what changed.",
            json!({
                "type": "object",
                "required": ["text"],
                "properties": {
                    "text": { "type": "string", "description": "What to type. Use ui_key for Return, Tab and shortcuts." },
                    "ref": { "type": "string", "description": "Optional ref of a text field from the latest ui_read" },
                    "replace": { "type": "boolean", "description": "Replace the field's text instead of adding to it. Needs ref." },
                    "app": app
                }
            }),
        ),
        def(
            KEY_TOOL,
            "Press a key or shortcut in the app, such as \"return\", \"tab\", \"escape\", \"down\", \"cmd+s\" or \"cmd+shift+z\". Returns what changed.",
            json!({
                "type": "object",
                "required": ["keys"],
                "properties": {
                    "keys": { "type": "string", "description": "Modifiers (cmd, shift, option, ctrl) and one key, joined with +" },
                    "app": app
                }
            }),
        ),
        def(
            SCROLL_TOOL,
            "Scroll the app's window, or the list or area with the given ref, to see more. Then call ui_read to see what came into view.",
            json!({
                "type": "object",
                "required": ["direction"],
                "properties": {
                    "direction": { "type": "string", "enum": ["up", "down", "left", "right"] },
                    "amount": { "type": "integer", "description": "Lines to scroll, 1 to 30. Defaults to 5." },
                    "ref": { "type": "string", "description": "Optional ref of the area to scroll" },
                    "app": app
                }
            }),
        ),
        def(
            MENU_TOOL,
            "Pick an item from the app's menu bar by its path, such as \"File > Export…\" or \"Format > Font > Bold\". Returns what changed.",
            json!({
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "description": "Menu names from the menu bar down, joined with >" },
                    "app": app
                }
            }),
        ),
        def(
            OPEN_TOOL,
            "Open an installed Mac app, or bring it forward if it is already open. Then call ui_read to see it.",
            json!({
                "type": "object",
                "required": ["app"],
                "properties": {
                    "app": { "type": "string", "description": "The app's name, such as \"Notes\", or its bundle id" }
                }
            }),
        ),
    ]
}

pub fn default_permission(name: &str) -> Permission {
    if name == READ_TOOL {
        Permission::Allow
    } else {
        Permission::Ask
    }
}

/// Whether an action asks first under the approve setting. Reading never
/// does; the tool's own permission still decides when this says yes.
pub fn needs_ok(mode: Approve, conv: &str, name: &str, args: &Value) -> bool {
    match mode {
        Approve::Each => true,
        Approve::None => false,
        Approve::Risky => actions::risky(conv, name, args),
    }
}

/// For Settings › Agent & Tools: name, description, risk.
pub fn describe() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        (
            READ_TOOL,
            "Read an open Mac app's buttons, fields and text. Offered when computer use is on.",
            "Reads what an allowed app shows, including text in its windows. Password fields are never read.",
        ),
        (
            CLICK_TOOL,
            "Press a button or menu item in an open Mac app.",
            "Acts in an allowed app as if you pressed it, such as Send or Delete.",
        ),
        (
            TYPE_TOOL,
            "Type text into a field in an open Mac app.",
            "Types into an allowed app as if you did. Never into password fields.",
        ),
        (
            KEY_TOOL,
            "Press a key or shortcut in an open Mac app.",
            "Shortcuts can save, send or close things in an allowed app.",
        ),
        (
            SCROLL_TOOL,
            "Scroll an open Mac app's window.",
            "Scrolls an allowed app. Changes nothing in it.",
        ),
        (
            MENU_TOOL,
            "Pick an item from an open Mac app's menu bar.",
            "Menu items can do anything the app can, such as Delete or Quit.",
        ),
        (
            OPEN_TOOL,
            "Open an installed Mac app.",
            "Launches an allowed app.",
        ),
    ]
}

/// The card shown before the agent first uses an app in a chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppAsk {
    pub name: String,
    pub bundle_id: String,
}

// ---------------------------------------------------------------------------
// Driving: which chats are using an app now, the Esc kill switch and the
// menu bar.

fn driving() -> &'static Mutex<HashMap<String, String>> {
    static DRIVING: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    DRIVING.get_or_init(Default::default)
}

static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

/// Called once at startup by the window app (not the headless runner), so
/// Esc and the menu bar can stop runs.
pub fn init(app: tauri::AppHandle) {
    let _ = APP.set(app);
}

/// The menu bar line while the agent uses an app, such as "Using Calculator".
pub fn driving_label() -> Option<String> {
    let d = driving().lock().unwrap();
    let mut names: Vec<&str> = d.values().map(String::as_str).collect();
    names.sort_unstable();
    names.dedup();
    (!names.is_empty()).then(|| format!("Using {}", names.join(", ")))
}

/// Marks the chat as using `app`. True the first time in a run, so the
/// caller can tell the person how to stop it.
pub fn start_driving(conv: &str, app: &str, overlay: bool) -> bool {
    let first = driving()
        .lock()
        .unwrap()
        .insert(conv.to_string(), app.to_string())
        .is_none();
    OVERLAY_ON.store(overlay, std::sync::atomic::Ordering::SeqCst);
    #[cfg(target_os = "macos")]
    macos::watch_input();
    if first {
        refresh_menu_bar();
    }
    first
}

/// The run ended.
pub fn stop_driving(conv: &str) {
    interrupts().lock().unwrap().remove(conv);
    let none_left = {
        let mut d = driving().lock().unwrap();
        let removed = d.remove(conv).is_some();
        if !removed {
            return;
        }
        d.is_empty()
    };
    if none_left {
        *window().lock().unwrap() = None;
        overlay::hide(APP.get());
    }
    refresh_menu_bar();
}

/// The window being driven: the app's pid, name and frame on screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Driven {
    pub pid: i32,
    pub app: String,
    pub frame: (f64, f64, f64, f64),
}

fn window() -> &'static Mutex<Option<Driven>> {
    static WINDOW: OnceLock<Mutex<Option<Driven>>> = OnceLock::new();
    WINDOW.get_or_init(Default::default)
}

static OVERLAY_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// The window the agent is acting in now, if any chat is using an app.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn driven() -> Option<Driven> {
    if driving().lock().unwrap().is_empty() {
        return None;
    }
    window().lock().unwrap().clone()
}

/// After each read: where the app's front window is, so the overlay can
/// frame it and a click of the person's inside it pauses the agent.
fn note_window(app: &AppInfo, roots: &[Node]) {
    let Some(frame) = roots
        .iter()
        .find(|r| r.role != "AXMenuBar")
        .and_then(Node::frame)
    else {
        return;
    };
    let next = Driven {
        pid: app.pid,
        app: app.name.clone(),
        frame,
    };
    let changed = {
        let mut w = window().lock().unwrap();
        let changed = w.as_ref() != Some(&next);
        *w = Some(next.clone());
        changed
    };
    if changed
        && OVERLAY_ON.load(std::sync::atomic::Ordering::SeqCst)
        && !driving().lock().unwrap().is_empty()
    {
        overlay::show(APP.get(), &next);
    }
}

fn interrupts() -> &'static Mutex<HashMap<String, String>> {
    static INTERRUPTS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    INTERRUPTS.get_or_init(Default::default)
}

/// The person clicked or typed in the app the agent is using: every chat
/// using an app stops acting until the person says to go on.
pub fn interrupt_all(what: &str) {
    let convs: Vec<String> = driving().lock().unwrap().keys().cloned().collect();
    let mut i = interrupts().lock().unwrap();
    for c in convs {
        i.entry(c).or_insert_with(|| what.to_string());
    }
}

/// Why the agent should stop acting in this run, if the person took over.
pub fn interrupted(conv: &str) -> Option<String> {
    interrupts().lock().unwrap().get(conv).map(|what| {
        format!(
            "Paused: the person {what} in the app you are using, so they may be working in it. Don't act in it again this turn. Tell them where you stopped and ask whether to go on."
        )
    })
}

/// Esc or the menu bar's Stop: stops every chat that is using an app.
pub fn stop_all() {
    let convs: Vec<String> = driving().lock().unwrap().keys().cloned().collect();
    if convs.is_empty() {
        return;
    }
    if let Some(app) = APP.get() {
        use tauri::{Emitter, Manager};
        let state = app.state::<crate::AppState>();
        for c in &convs {
            crate::stop_chat(&state, c);
        }
        let _ = app.emit("computer-stopped", &convs);
    }
}

fn refresh_menu_bar() {
    let Some(app) = APP.get().cloned() else {
        return;
    };
    // Off the agent's thread: the tray is rebuilt on the main thread.
    std::thread::spawn(move || {
        use tauri::Manager;
        let state = app.state::<crate::AppState>();
        let settings = crate::quickask::load(&state.db.lock().unwrap()).unwrap_or_default();
        let running = crate::quickask::running_chats().lock().unwrap().clone();
        let _ = crate::quickask::refresh_tray(&app, &settings, &running);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::computer::fake::Fake;

    fn calc() -> AppInfo {
        AppInfo {
            name: "Calculator".into(),
            bundle_id: "com.apple.calculator".into(),
            pid: 4242,
        }
    }

    #[test]
    fn settings_round_trip_and_drop_never_allowed() {
        let conn = db::open_in_memory().unwrap();
        assert_eq!(load(&conn).unwrap(), Settings::default());
        let saved = save(
            &conn,
            &Settings {
                enabled: true,
                apps: vec![
                    AllowedApp {
                        bundle_id: "com.apple.calculator".into(),
                        name: "Calculator".into(),
                    },
                    AllowedApp {
                        bundle_id: "com.apple.Terminal".into(),
                        name: "Terminal".into(),
                    },
                    AllowedApp {
                        bundle_id: "COM.APPLE.CALCULATOR".into(),
                        name: "Calculator".into(),
                    },
                ],
                ..Settings::default()
            },
        )
        .unwrap();
        assert_eq!(saved.apps.len(), 1);
        assert_eq!(load(&conn).unwrap(), saved);
    }

    #[test]
    fn grants_by_setting_chat_or_never() {
        let conn = db::open_in_memory().unwrap();
        assert!(!granted(&conn, "c1", "com.apple.calculator").unwrap());
        grant_chat(&conn, "c1", "com.apple.calculator").unwrap();
        assert!(granted(&conn, "c1", "com.apple.calculator").unwrap());
        assert!(!granted(&conn, "c2", "com.apple.calculator").unwrap());
        grant_always(&conn, &calc()).unwrap();
        assert!(granted(&conn, "c2", "com.apple.calculator").unwrap());
        // A never-allowed app stays out even if a grant slipped in.
        grant_chat(&conn, "c1", "com.apple.Terminal").unwrap();
        assert!(!granted(&conn, "c1", "com.apple.Terminal").unwrap());
    }

    #[test]
    fn never_list_covers_shells_and_passwords() {
        for id in [
            "com.apple.Terminal",
            "com.googlecode.iterm2",
            "com.apple.keychainaccess",
            "dev.openharness.app",
            "com.apple.systempreferences",
        ] {
            assert!(never_allowed(id).is_some(), "{id}");
        }
        assert!(never_allowed("com.apple.calculator").is_none());
        assert!(never_allowed("com.apple.TextEdit").is_none());
    }

    #[test]
    fn find_app_by_name_bundle_or_prefix() {
        let apps = vec![
            calc(),
            AppInfo {
                name: "TextEdit".into(),
                bundle_id: "com.apple.TextEdit".into(),
                pid: 7,
            },
        ];
        assert_eq!(find_app(&apps, "calculator").unwrap().pid, 4242);
        assert_eq!(find_app(&apps, "com.apple.textedit").unwrap().pid, 7);
        assert_eq!(find_app(&apps, "Calculator.app").unwrap().pid, 4242);
        assert_eq!(find_app(&apps, "Text").unwrap().pid, 7);
        let err = find_app(&apps, "Notes").unwrap_err();
        assert!(
            err.contains("isn't open") && err.contains("Calculator, TextEdit"),
            "{err}"
        );
    }

    #[test]
    fn target_refuses_never_allowed_and_untrusted() {
        let fake = Fake::new(vec![
            calc(),
            AppInfo {
                name: "Terminal".into(),
                bundle_id: "com.apple.Terminal".into(),
                pid: 9,
            },
        ]);
        let err = target(&fake, "t1", READ_TOOL, &json!({"app": "Terminal"})).unwrap_err();
        assert!(err.contains("can never be used"), "{err}");
        assert_eq!(
            target(&fake, "t1", READ_TOOL, &json!({"app": "Calculator"}))
                .unwrap()
                .pid,
            4242
        );
        let err = target(&fake, "t1-none", CLICK_TOOL, &json!({"ref": "e1"})).unwrap_err();
        assert!(err.contains("ui_read first"));
        let mut untrusted = Fake::new(vec![calc()]);
        untrusted.trusted = false;
        assert!(
            target(&untrusted, "t1", READ_TOOL, &json!({"app": "Calculator"}))
                .unwrap_err()
                .contains("Accessibility")
        );
    }

    #[test]
    fn read_then_click_adds_seven_and_two() {
        let fake = Fake::new(vec![calc()]);
        let conv = "calc-run";
        let app = target(&fake, conv, READ_TOOL, &json!({"app": "Calculator"})).unwrap();
        let (ok, text) = read(&fake, conv, &app, &json!({"app": "Calculator"}));
        assert!(ok, "{text}");
        let ref_of = |label: &str| {
            let line = text
                .lines()
                .find(|l| l.ends_with(&format!("button \"{label}\"")))
                .unwrap_or_else(|| panic!("{label} in {text}"));
            line.trim()
                .split(']')
                .next()
                .unwrap()
                .trim_start_matches('[')
                .to_string()
        };
        for key in ["7", "Add", "2", "Equals"] {
            let (ok, out) = click(&fake, conv, &json!({ "ref": ref_of(key) }));
            assert!(ok, "{out}");
        }
        assert_eq!(fake.display(), "9");
        let (_, last) = click(&fake, conv, &json!({ "ref": ref_of("Equals") }));
        assert!(last.starts_with("Pressed"), "{last}");
        // The result line from the press before shows the display change.
        let (ok, out) = click(&fake, conv, &json!({ "ref": ref_of("1") }));
        assert!(ok);
        assert!(out.contains("text \"9\" → text \"1\""), "{out}");
        forget(conv);
    }

    #[test]
    fn click_refuses_bad_refs_and_text_fields() {
        let fake = Fake::new(vec![calc()]);
        let conv = "calc-bad";
        let (ok, out) = click(&fake, conv, &json!({"ref": "e1"}));
        assert!(!ok && out.contains("ui_read first"));
        let app = calc();
        read(&fake, conv, &app, &json!({}));
        let (ok, out) = click(&fake, conv, &json!({"ref": "e999"}));
        assert!(!ok && out.contains("no ref"), "{out}");
        // e1 is the display: text, not a button.
        let (ok, out) = click(&fake, conv, &json!({"ref": "e1"}));
        assert!(!ok && out.contains("can't be pressed"), "{out}");
        forget(conv);
    }

    #[test]
    fn tools_and_permissions() {
        let defs = tool_defs(&Settings {
            enabled: true,
            apps: vec![AllowedApp {
                bundle_id: "com.apple.calculator".into(),
                name: "Calculator".into(),
            }],
            ..Settings::default()
        });
        assert_eq!(defs.len(), TOOLS.len());
        assert!(
            defs[0]["function"]["description"]
                .as_str()
                .unwrap()
                .contains("Allowed without asking: Calculator")
        );
        assert_eq!(default_permission(READ_TOOL), Permission::Allow);
        assert_eq!(default_permission(CLICK_TOOL), Permission::Ask);
    }

    fn notes_app() -> AppInfo {
        AppInfo {
            name: "Notes".into(),
            bundle_id: "com.apple.Notes".into(),
            pid: 5151,
        }
    }

    fn ref_in(text: &str, line_end: &str) -> String {
        let line = text
            .lines()
            .find(|l| l.contains(line_end))
            .unwrap_or_else(|| panic!("{line_end} in {text}"));
        line.trim()
            .split(']')
            .next()
            .unwrap()
            .trim_start_matches('[')
            .to_string()
    }

    #[test]
    fn types_into_a_field_and_refuses_passwords() {
        let fake = Fake::new(vec![notes_app()]);
        let conv = "notes-type";
        let app = notes_app();
        let (_, text) = read(&fake, conv, &app, &json!({}));
        let body = ref_in(&text, "text area \"Note body\"");
        let (ok, out) =
            actions::type_text(&fake, conv, &app, &json!({"text": "Milk", "ref": body}));
        assert!(ok, "{out}");
        assert_eq!(fake.body(), "Milk");
        assert!(
            out.contains("→ text area \"Note body\" = \"Milk\""),
            "{out}"
        );
        let (ok, _) = actions::type_text(
            &fake,
            conv,
            &app,
            &json!({"text": "Eggs", "ref": body, "replace": true}),
        );
        assert!(ok);
        assert_eq!(fake.body(), "Eggs");
        let pw = ref_in(&text, "password field");
        let (ok, out) =
            actions::type_text(&fake, conv, &app, &json!({"text": "hunter2", "ref": pw}));
        assert!(!ok && out.contains("password"), "{out}");
        // Focus moved to the password field some other way: typing blind refuses too.
        *fake.focused_secure.lock().unwrap() = true;
        let (ok, out) = actions::type_text(&fake, conv, &app, &json!({"text": "hunter2"}));
        assert!(!ok && out.contains("password"), "{out}");
        assert_eq!(fake.body(), "Eggs");
        forget(conv);
    }

    #[test]
    fn keys_menus_scroll_and_click_fallback() {
        let fake = Fake::new(vec![notes_app()]);
        let conv = "notes-keys";
        let app = notes_app();
        // No read first: the action reads a baseline itself.
        let (ok, out) = actions::key(&fake, conv, &app, &json!({"keys": "cmd+b"}));
        assert!(ok, "{out}");
        assert!(fake.log().contains(&format!("key 11+{}", actions::COMMAND)));
        let (ok, out) = actions::key(&fake, conv, &app, &json!({"keys": "cmd+tab"}));
        assert!(!ok && out.contains("switches apps"));
        let (ok, out) = actions::menu(&fake, conv, &app, &json!({"path": "Format > Bold"}));
        assert!(ok, "{out}");
        assert!(fake.log().contains(&"press Bold".to_string()));
        let (ok, out) = actions::scroll(
            &fake,
            conv,
            &app,
            &json!({"direction": "down", "amount": 3}),
        );
        assert!(ok, "{out}");
        // The window's middle: 300 + 800/2, 80 + 600/2.
        assert!(
            fake.log().contains(&"scroll 0,3 at 700,380".to_string()),
            "{:?}",
            fake.log()
        );
        let (_, text) = read(&fake, conv, &app, &json!({}));
        assert!(
            !text.contains("image \"Attachment\""),
            "pictures get no ref:\n{text}"
        );
        forget(conv);
    }

    #[test]
    fn open_app_finds_installed_apps() {
        let mut fake = Fake::new(vec![calc()]);
        fake.installed.push(AppInfo {
            pid: 0,
            ..notes_app()
        });
        let app = target(&fake, "open", OPEN_TOOL, &json!({"app": "Notes"})).unwrap();
        assert_eq!(app.pid, 0);
        let (ok, out) = actions::open(&fake, &app);
        assert!(ok && out.contains("Notes is open"), "{out}");
        assert!(
            target(&fake, "open", OPEN_TOOL, &json!({"app": "Nope"}))
                .unwrap_err()
                .contains("installed")
        );
    }

    #[test]
    fn approve_modes() {
        let args = json!({"keys": "down"});
        assert!(needs_ok(Approve::Each, "c", KEY_TOOL, &args));
        assert!(!needs_ok(Approve::Risky, "c", KEY_TOOL, &args));
        assert!(needs_ok(
            Approve::Risky,
            "c",
            KEY_TOOL,
            &json!({"keys": "cmd+s"})
        ));
        assert!(!needs_ok(
            Approve::None,
            "c",
            TYPE_TOOL,
            &json!({"text": "x"})
        ));
        let s: Settings = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
        assert_eq!(s.approve, Approve::Each);
        assert!(s.overlay);
    }

    #[test]
    fn taking_over_pauses_the_run() {
        start_driving("take1", "Notes", false);
        assert!(interrupted("take1").is_none());
        interrupt_all("clicked");
        let msg = interrupted("take1").unwrap();
        assert!(msg.starts_with("Paused: the person clicked"), "{msg}");
        stop_driving("take1");
        assert!(interrupted("take1").is_none());
    }

    #[test]
    fn driving_label_lists_apps() {
        assert!(start_driving("d1", "Calculator", false));
        assert!(!start_driving("d1", "Calculator", false));
        start_driving("d2", "TextEdit", false);
        let label = driving_label().unwrap();
        assert!(
            label.contains("Calculator") && label.contains("TextEdit"),
            "{label}"
        );
        stop_driving("d1");
        stop_driving("d2");
        assert!(driving_label().is_none_or(|l| !l.contains("Calculator")));
    }
}

/// Against the real Calculator. Needs Accessibility access for whatever runs
/// the tests (Terminal, or the app hosting the shell):
/// `cargo test --lib computer::mac_e2e -- --ignored --nocapture`
#[cfg(all(test, target_os = "macos"))]
mod mac_e2e {
    use super::*;

    #[test]
    #[ignore]
    fn calculator_adds_seven_and_two() {
        let desktop = system();
        assert!(
            desktop.trusted(),
            "give the test runner Accessibility access first"
        );
        std::process::Command::new("open")
            .args(["-a", "Calculator"])
            .status()
            .unwrap();
        std::thread::sleep(Duration::from_secs(2));
        let conv = "mac-e2e";
        let app = target(desktop, conv, READ_TOOL, &json!({"app": "Calculator"})).unwrap();
        let (ok, text) = read(desktop, conv, &app, &json!({}));
        println!("{text}");
        assert!(ok, "{text}");
        let ref_of = |words: &[&str]| -> String {
            let line = text
                .lines()
                .find(|l| {
                    l.contains("button")
                        && words
                            .iter()
                            .any(|w| l.to_lowercase().contains(&format!("\"{w}\"")))
                })
                .unwrap_or_else(|| panic!("no button for {words:?} in\n{text}"));
            line.trim()
                .split(']')
                .next()
                .unwrap()
                .trim_start_matches('[')
                .to_string()
        };
        let clear = ref_of(&["all clear", "clear", "ac"]);
        let (ok, out) = click(desktop, conv, &json!({ "ref": clear }));
        println!("{out}");
        assert!(ok, "{out}");
        for key in [
            &["7", "seven"][..],
            &["add", "plus", "+"],
            &["2", "two"],
            &["equals", "="],
        ] {
            let (ok, out) = click(desktop, conv, &json!({ "ref": ref_of(key) }));
            println!("{out}");
            assert!(ok, "{out}");
        }
        let (_, after) = read(desktop, conv, &app, &json!({}));
        println!("{after}");
        assert!(after.contains("\"9\""), "display should show 9:\n{after}");
        forget(conv);
    }

    #[test]
    #[ignore]
    fn textedit_types_and_reads_back() {
        let desktop = system();
        assert!(
            desktop.trusted(),
            "give the test runner Accessibility access first"
        );
        let conv = "mac-e2e-textedit";
        let app = target(desktop, conv, OPEN_TOOL, &json!({"app": "TextEdit"})).unwrap();
        let (ok, out) = actions::open(desktop, &app);
        assert!(ok, "{out}");
        let app = target(desktop, conv, READ_TOOL, &json!({"app": "TextEdit"})).unwrap();
        let (ok, out) = actions::key(desktop, conv, &app, &json!({"keys": "cmd+n"}));
        println!("{out}");
        assert!(ok, "{out}");
        std::thread::sleep(Duration::from_secs(1));
        let (_, text) = read(desktop, conv, &app, &json!({}));
        println!("{text}");
        let area = text
            .lines()
            .find(|l| l.contains("text area"))
            .and_then(|l| l.trim().split(']').next())
            .map(|r| r.trim_start_matches('[').to_string())
            .expect("a text area");
        let (ok, out) = actions::type_text(
            desktop,
            conv,
            &app,
            &json!({"ref": area, "text": "Hello from OpenHarness"}),
        );
        println!("{out}");
        assert!(ok, "{out}");
        let (_, after) = read(desktop, conv, &app, &json!({}));
        assert!(after.contains("Hello from OpenHarness"), "{after}");
        forget(conv);
    }
}
