//! Quick Ask: a global hotkey opens a small floating window that answers with
//! one model and no tools. ⌘↩ there moves the exchange into a full chat. A menu
//! bar icon opens the panel, the main window, and any chat whose agent is
//! still working.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use chrono::Timelike;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::db;
use crate::error::{AppError, AppResult};

const KEY: &str = "quick_ask";
pub const WINDOW: &str = "quick";
pub const TRAY: &str = "outrein-tray";
pub const DEFAULT_SHORTCUT: &str = "Alt+Space";
/// Shortcuts offered in Settings. Free-form strings work too, as long as the
/// global-hotkey parser takes them.
pub const SHORTCUTS: &[&str] = &[
    "Alt+Space",
    "Control+Space",
    "Alt+Shift+Space",
    "Super+Shift+Space",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickAskSettings {
    pub enabled: bool,
    pub shortcut: String,
    /// `backend::model`; empty means the model the panel used last, or the first one listed.
    pub model: String,
    /// Shows the menu bar icon.
    pub menu_bar: bool,
    /// The menu bar icon: `pip` (animated), `still` or `brackets`.
    #[serde(default = "default_menu_icon")]
    pub menu_icon: String,
}

fn default_menu_icon() -> String {
    "pip".into()
}

impl Default for QuickAskSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            shortcut: DEFAULT_SHORTCUT.into(),
            model: String::new(),
            menu_bar: true,
            menu_icon: default_menu_icon(),
        }
    }
}

pub fn load(conn: &Connection) -> AppResult<QuickAskSettings> {
    Ok(db::get_setting(conn, KEY)?
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default())
}

/// Checks the shortcut before saving it, so a typo can't leave the panel unreachable.
pub fn save(conn: &Connection, mut s: QuickAskSettings) -> AppResult<QuickAskSettings> {
    s.shortcut = s.shortcut.trim().to_string();
    if s.shortcut.is_empty() {
        s.shortcut = DEFAULT_SHORTCUT.into();
    }
    parse_shortcut(&s.shortcut)?;
    s.model = s.model.trim().to_string();
    if !matches!(s.menu_icon.as_str(), "pip" | "still" | "brackets") {
        s.menu_icon = default_menu_icon();
    }
    db::set_setting(
        conn,
        KEY,
        &serde_json::to_string(&s).map_err(|e| AppError::Other(e.to_string()))?,
    )?;
    Ok(s)
}

fn parse_shortcut(s: &str) -> AppResult<tauri_plugin_global_shortcut::Shortcut> {
    s.parse().map_err(|e| {
        AppError::Other(format!(
            "\"{s}\" isn't a shortcut the system can register: {e}"
        ))
    })
}

/// `Alt+Space` as a Mac user reads it: `⌥Space`.
pub fn display_shortcut(s: &str) -> String {
    let mut mods = String::new();
    let mut key = String::new();
    for part in s.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "control" | "ctrl" => mods.push('⌃'),
            "alt" | "option" => mods.push('⌥'),
            "shift" => mods.push('⇧'),
            "super" | "cmd" | "command" | "commandorcontrol" | "cmdorctrl" => mods.push('⌘'),
            _ => key = part.to_string(),
        }
    }
    // macOS lists modifiers in this order.
    let order = ['⌃', '⌥', '⇧', '⌘'];
    let mut sorted: Vec<char> = mods.chars().collect();
    sorted.sort_by_key(|c| order.iter().position(|o| o == c));
    format!("{}{}", sorted.into_iter().collect::<String>(), key)
}

/// One message of the panel's exchange, as the window keeps it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickMessage {
    pub role: String,
    pub content: String,
    /// The assistant that wrote a reply, by id. Without one it was Pip.
    #[serde(default)]
    pub who: Option<String>,
    /// The model that wrote it, when it isn't the panel's current one.
    #[serde(default)]
    pub model: Option<String>,
}

/// What a Quick Ask stream sends the panel.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", content = "data", rename_all = "camelCase")]
pub enum QuickEvent {
    Delta { text: String },
    Done,
    Error { message: String },
}

/// Stop flags for streams in flight, by the panel's request id.
fn running() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    static RUNNING: OnceLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = OnceLock::new();
    RUNNING.get_or_init(Default::default)
}

pub fn start_stream(id: &str) -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    running()
        .lock()
        .unwrap()
        .insert(id.to_string(), flag.clone());
    flag
}

pub fn end_stream(id: &str) {
    running().lock().unwrap().remove(id);
}

pub fn cancel(id: &str) {
    if let Some(flag) = running().lock().unwrap().get(id) {
        flag.store(true, Ordering::SeqCst);
    }
}

/// The system prompt: short answers, since the panel is small.
pub const SYSTEM: &str = "You answer in a small floating window on the person's Mac. Be brief and direct: lead with the answer, use a short list or a code block only when it helps, and skip preamble. If the question needs files, tools or a long back and forth, answer what you can and say that the person can press ⌘Return to continue in a full chat. If they ask what Outrein can do, do not invent a feature; say you are not sure of the details and they can continue in a full chat.";

pub fn wire(messages: &[QuickMessage], personal: Option<&str>) -> Vec<crate::ollama::ChatMessage> {
    let system = match personal {
        Some(p) => format!("{SYSTEM}\n\n{p}"),
        None => SYSTEM.to_string(),
    };
    let mut out = vec![crate::ollama::ChatMessage::text("system", system)];
    out.extend(
        messages
            .iter()
            .filter(|m| (m.role == "user" || m.role == "assistant") && !m.content.trim().is_empty())
            .map(|m| crate::ollama::ChatMessage::text(&m.role, m.content.clone())),
    );
    out
}

/// The exchange with one of the person's assistants. The panel's own rules come
/// first, so the assistant knows it is in a small window without tools.
pub fn wire_as(
    messages: &[QuickMessage],
    personal: Option<&str>,
    who: &crate::profiles::Profile,
    library: Option<&str>,
) -> Vec<crate::ollama::ChatMessage> {
    let mut out = wire(messages, personal);
    let prompt = who.prompt();
    for part in [Some(prompt.as_str()), library].into_iter().flatten() {
        if !part.is_empty() {
            out[0].content.push_str("\n\n");
            out[0].content.push_str(part);
        }
    }
    out
}

/// What an assistant reads from its library here, where it has no tools:
/// its short files, and what matches the last question.
pub fn library(
    data_dir: &std::path::Path,
    who: &crate::profiles::Profile,
    messages: &[QuickMessage],
    num_ctx: u32,
) -> Option<String> {
    let ask = messages.iter().rfind(|m| m.role == "user")?;
    let room = crate::budget::Budgets::for_window(num_ctx).library;
    crate::shelf::Shelf::of(data_dir, &who.id)
        .ok()?
        .prompt(crate::shelf::Reach::Ask(&ask.content), room)
}

/// Told to an assistant that is being tried out before it is saved.
const TRY_NOTE: &str = "This is a short try-out. You can't open files, go online or use tools here, so work with what the person writes and what is written below.";

/// The exchange with an assistant that may not be saved yet.
pub fn wire_try(
    messages: &[QuickMessage],
    personal: Option<&str>,
    who: &crate::profiles::Profile,
    library: Option<&str>,
) -> Vec<crate::ollama::ChatMessage> {
    let mut out = wire(messages, None);
    let system: Vec<String> = [
        personal.map(str::to_string),
        Some(TRY_NOTE.to_string()),
        Some(who.prompt()),
        library.map(str::to_string),
    ]
    .into_iter()
    .flatten()
    .filter(|s| !s.is_empty())
    .collect();
    out[0] = crate::ollama::ChatMessage::text("system", system.join("\n\n"));
    out
}

/// Makes the assistant the last question asks for, if it asks for one, and
/// says what it can do. The new one then stands beside the others here.
pub async fn make_assistant(
    state: &crate::AppState,
    model: &str,
    messages: &[QuickMessage],
    cancel: &AtomicBool,
) -> AppResult<Option<String>> {
    let Some((last, before)) = messages.split_last() else {
        return Ok(None);
    };
    if last.role != "user" || !crate::maker::asks(&last.content) {
        return Ok(None);
    }
    let earlier =
        crate::maker::earlier(before.iter().map(|m| (m.role.as_str(), m.content.as_str())));
    let made = crate::maker::make(state, model, &last.content, &earlier, cancel, &mut None).await?;
    Ok(made.map(|m| m.answer))
}

/// Whether the last question is the one Roost answers by itself.
pub fn asks_roost(messages: &[QuickMessage]) -> bool {
    messages.last().is_some_and(|m| {
        m.role == "user" && crate::roost::ask::asks(&m.content, messages.len() == 1)
    })
}

/// A chat title from the first question.
pub fn title(messages: &[QuickMessage]) -> String {
    let first = messages
        .iter()
        .find(|m| m.role == "user")
        .map(|m| m.content.as_str())
        .unwrap_or("");
    crate::title_from(first)
}

// ---- Windows, hotkey and menu bar ----

/// Kept open while the person works in another app.
static PINNED: AtomicBool = AtomicBool::new(false);

pub fn pin(on: bool) {
    PINNED.store(on, Ordering::SeqCst);
}

/// Who the menu bar asked for. The panel picks it up when it shows: on first
/// use its page isn't there yet to be told.
static ASKED_FOR: Mutex<Option<String>> = Mutex::new(None);
/// How the menu and the panel name "no assistant".
pub const PIP: &str = "pip";

pub fn take_asked_for() -> Option<String> {
    ASKED_FOR.lock().unwrap().take()
}

pub fn show_with<R: Runtime>(app: &AppHandle<R>, who: &str) {
    *ASKED_FOR.lock().unwrap() = Some(who.to_string());
    show(app);
}

/// Shows the panel, making it on first use, or hides it when it is in front.
pub fn toggle<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window(WINDOW) {
        if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) {
            let _ = w.hide();
        } else {
            show(app);
        }
    } else {
        show(app);
    }
}

pub fn show<R: Runtime>(app: &AppHandle<R>) {
    let w = match app.get_webview_window(WINDOW) {
        Some(w) => w,
        None => match build_window(app) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("Quick Ask window: {e}");
                return;
            }
        },
    };
    // A pinned panel is where the person put it.
    if !(PINNED.load(Ordering::SeqCst) && w.is_visible().unwrap_or(false)) {
        let _ = w.center();
    }
    let _ = w.show();
    let _ = w.set_focus();
    let _ = w.emit_to(WINDOW, "quick-ask-shown", ());
}

pub fn hide<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window(WINDOW) {
        let _ = w.hide();
    }
}

fn build_window<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<tauri::WebviewWindow<R>> {
    let builder = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::default())
        .title("Quick Ask")
        .inner_size(680.0, 72.0)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible_on_all_workspaces(true)
        .shadow(true)
        .visible(false)
        .focused(true)
        .disable_drag_drop_handler();
    #[cfg(target_os = "macos")]
    let builder = builder.effects(
        tauri::window::EffectsBuilder::new()
            .effect(tauri::window::Effect::Popover)
            .state(tauri::window::EffectState::Active)
            .radius(14.0)
            .build(),
    );
    let w = builder.build()?;
    let handle = w.clone();
    // A panel that stays up behind other windows is clutter: clicking away hides it,
    // unless it is pinned.
    w.on_window_event(move |e| {
        if let tauri::WindowEvent::Focused(false) = e
            && !PINNED.load(Ordering::SeqCst)
        {
            let _ = handle.hide();
        }
    });
    Ok(w)
}

/// Brings the main window forward, showing it if it was closed to the menu bar.
pub fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Registers the hotkey from settings, replacing any earlier one. Returns the
/// error text when the system refused it (another app may own it).
pub fn register<R: Runtime>(app: &AppHandle<R>, s: &QuickAskSettings) -> Option<String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    if !s.enabled {
        return None;
    }
    let shortcut = match parse_shortcut(&s.shortcut) {
        Ok(sc) => sc,
        Err(e) => return Some(e.to_string()),
    };
    gs.on_shortcut(shortcut, |app, _, event| {
        if event.state == ShortcutState::Pressed {
            toggle(app);
        }
    })
    .err()
    .map(|e| {
        format!(
            "Couldn't use {}: {e}. Another app may already use it.",
            display_shortcut(&s.shortcut)
        )
    })
}

/// A chat the menu bar lists while its agent is working.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunningChat {
    pub id: String,
    pub title: String,
}

fn tray_menu<R: Runtime>(
    app: &AppHandle<R>,
    s: &QuickAskSettings,
    running: &[RunningChat],
) -> tauri::Result<Menu<R>> {
    let menu = Menu::new(app)?;
    let label = |id: &str, text: &str| MenuItem::with_id(app, id, text, false, None::<&str>);
    let item = |id: String, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let sep = || PredefinedMenuItem::separator(app);
    // A greeting and one line on what Pip is doing, as the home screen does.
    menu.append(&label("tray:hello", greeting(chrono::Local::now().hour()))?)?;
    menu.append(&label("tray:status", &crate::menubar::summary(app))?)?;
    menu.append(&sep()?)?;
    // While the agent uses another app: say so first, with a way to stop it.
    if let Some(using) = crate::computer::driving_label() {
        menu.append(&label("tray:using", &format!("{using} · Esc to stop"))?)?;
        menu.append(&item("tray:stop-computer".into(), "Stop Using Apps")?)?;
        menu.append(&sep()?)?;
    }
    if crate::listen::session::current().is_some() {
        menu.append(&item("tray:show-call".into(), "Show the Transcript")?)?;
        menu.append(&item("tray:stop-listening".into(), "Stop Listening")?)?;
        menu.append(&sep()?)?;
    }
    let titles = chat_titles(app);
    let title_of = |id: &str| -> String {
        let t = titles.get(id).cloned().unwrap_or_else(|| "Chat".into());
        t.chars().take(40).collect()
    };
    // Needs You: answer an ask right here, or open the chat for a review.
    let asks = crate::menubar::asks(app);
    // The sessions of other tools come after, and lead to their own window.
    let elsewhere = crate::roost::alerts::elsewhere();
    if !asks.is_empty() || !elsewhere.is_empty() {
        menu.append(&label("tray:needs", "Needs You")?)?;
        for a in asks.iter().take(3) {
            let text = format!("{}\t{}", a.label, title_of(&a.conversation_id));
            match a.kind {
                Some(kind) => {
                    let sub =
                        Submenu::with_id(app, format!("tray:asksub:{}", a.call_id), &text, true)?;
                    for (answer, code) in crate::menubar::answers(kind) {
                        sub.append(&item(format!("tray:ask:{code}:{}", a.call_id), answer)?)?;
                    }
                    sub.append(&sep()?)?;
                    sub.append(&item(
                        format!("tray:chat:{}", a.conversation_id),
                        "Show in Chat",
                    )?)?;
                    menu.append(&sub)?;
                }
                None => menu.append(&item(format!("tray:chat:{}", a.conversation_id), &text)?)?,
            }
        }
        if asks.len() > 3 {
            menu.append(&item(
                "tray:open".into(),
                &format!("{} more…", asks.len() - 3),
            )?)?;
        }
        for w in elsewhere.iter().take(3) {
            let title: String = w.title.chars().take(40).collect();
            let id = match &w.go_to {
                Some((source, session)) => format!("tray:goto:{source}:{session}"),
                None => "tray:go:roost".into(),
            };
            menu.append(&item(id, &format!("{title}\t{}", w.app))?)?;
        }
        if elsewhere.len() > 3 {
            menu.append(&item(
                "tray:go:roost".into(),
                &format!("{} more in Roost…", elsewhere.len() - 3),
            )?)?;
        }
        menu.append(&sep()?)?;
    }
    // This Morning: what the night and the release feed left to look at.
    let ctx = crate::menubar::context().lock().unwrap().clone();
    let journal = app
        .try_state::<crate::AppState>()
        .and_then(|st| crate::night::pending_count(&st.db.lock().unwrap()).ok())
        .unwrap_or(0);
    if journal > 0 || ctx.new_models > 0 {
        let hour = chrono::Local::now().hour();
        let head = if hour < 12 {
            "This Morning"
        } else {
            "To Look At"
        };
        menu.append(&label("tray:morning", head)?)?;
        if journal > 0 {
            menu.append(&item(
                "tray:go:journal".into(),
                &format!("Dream Journal\t{journal} to review"),
            )?)?;
        }
        if ctx.new_models > 0 {
            menu.append(&item(
                "tray:go:releases".into(),
                &format!("New Models\t{} new", ctx.new_models),
            )?)?;
        }
        menu.append(&sep()?)?;
    }
    // Ratchet: what it's trying now, and changes waiting.
    let ratchet = app
        .try_state::<crate::AppState>()
        .and_then(|st| crate::ratchet::overview(&st.db.lock().unwrap(), &st.data_dir).ok())
        .map(|o| crate::ratchet::menu_lines(&o))
        .unwrap_or_default();
    if !ratchet.is_empty() {
        menu.append(&label("tray:ratchet", "Ratchet")?)?;
        for (i, (text, id)) in ratchet.iter().enumerate() {
            if id.is_empty() {
                menu.append(&label(&format!("tray:ratchet-note:{i}"), text)?)?;
            } else {
                menu.append(&item(id.clone(), text)?)?;
            }
        }
        menu.append(&sep()?)?;
    }
    let jobs = crate::menubar::other_jobs().lock().unwrap().clone();
    if !running.is_empty() || !jobs.is_empty() {
        menu.append(&label("tray:working", "Working")?)?;
        for c in running.iter().take(8) {
            let title: String = c.title.chars().take(40).collect();
            menu.append(&item(format!("tray:chat:{}", c.id), &title)?)?;
            // Shown instead of the row above while Option is held (macOS 14+ dressing).
            menu.append(&item(
                format!("tray:stop:{}", c.id),
                &format!("{}{title}”", crate::menubar::STOP_PREFIX),
            )?)?;
        }
        for (i, j) in jobs.iter().take(5).enumerate() {
            let title: String = j.title.chars().take(40).collect();
            menu.append(&item(format!("tray:running:{i}"), &title)?)?;
        }
        menu.append(&sep()?)?;
    }
    let recent = recent_chats(app, running);
    if !recent.is_empty() {
        menu.append(&label("tray:recent", "Recent")?)?;
        let unseen = crate::menubar::unseen_chats().lock().unwrap().clone();
        for r in recent {
            let title: String = r.title.chars().take(40).collect();
            let mark = if unseen.contains(&r.id) { "• " } else { "" };
            menu.append(&item(
                format!("tray:chat:{}", r.id),
                &format!("{mark}{title}\t{}", r.ago),
            )?)?;
        }
        menu.append(&sep()?)?;
    }
    let quick = if s.enabled {
        format!("Quick Ask\t{}", display_shortcut(&s.shortcut))
    } else {
        "Quick Ask".to_string()
    };
    menu.append(&item("tray:quick".into(), &quick)?)?;
    if let Some(assistants) = assistant_menu(app)? {
        menu.append(&assistants)?;
    }
    menu.append(&item("tray:new".into(), "New Chat")?)?;
    if crate::listen::session::current().is_none() && crate::listen::problem().is_none() {
        menu.append(&item("tray:listen".into(), "Listen to a Call…")?)?;
    }
    if let Some(models) = model_menu(app, &ctx)? {
        menu.append(&models)?;
    }
    if crate::night::status().state == "awake" {
        menu.append(&item("tray:sleep".into(), "Go to Sleep…")?)?;
    } else {
        menu.append(&item("tray:wake".into(), "Wake Pip")?)?;
    }
    menu.append(&sep()?)?;
    menu.append(&item("tray:open".into(), "Open Outrein")?)?;
    menu.append(&item("tray:settings".into(), "Settings…")?)?;
    menu.append(&PredefinedMenuItem::quit(app, Some("Quit Outrein"))?)?;
    Ok(menu)
}

/// "Ask an Assistant ▸": opens the panel with one of them.
fn assistant_menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Option<Submenu<R>>> {
    let Some(state) = app.try_state::<crate::AppState>() else {
        return Ok(None);
    };
    let assistants = crate::profiles::list(&state.db.lock().unwrap()).unwrap_or_default();
    if assistants.is_empty() {
        return Ok(None);
    }
    let sub = Submenu::with_id(app, "tray:assistants", "Ask an Assistant", true)?;
    let item = |id: String, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    sub.append(&item(format!("tray:who:{PIP}"), "Pip")?)?;
    for a in &assistants {
        let name: String = a.name.chars().take(40).collect();
        sub.append(&item(format!("tray:who:{}", a.id), &name)?)?;
    }
    sub.append(&PredefinedMenuItem::separator(app)?)?;
    sub.append(&item("tray:new-assistant".into(), "New Assistant…")?)?;
    Ok(Some(sub))
}

/// "Model: qwen4 ▸": the window's models with a check on the one new chats
/// use, what Ollama holds in memory, and a way to free it.
fn model_menu<R: Runtime>(
    app: &AppHandle<R>,
    ctx: &crate::menubar::MenuContext,
) -> tauri::Result<Option<Submenu<R>>> {
    if ctx.models.is_empty() {
        return Ok(None);
    }
    let current = ctx
        .models
        .iter()
        .find(|m| m.key == ctx.model)
        .map_or("None", |m| m.name.as_str());
    let sub = Submenu::with_id(app, "tray:models", format!("Model: {current}"), true)?;
    let server = if crate::menubar::offline() {
        "Ollama · not answering"
    } else {
        "Ollama · running"
    };
    sub.append(&MenuItem::with_id(
        app,
        "tray:server",
        server,
        false,
        None::<&str>,
    )?)?;
    for m in ctx.models.iter().take(12) {
        let text = match crate::menubar::loaded_bytes(&m.key) {
            Some(bytes) => format!("{}\tLoaded · {}", m.name, crate::menubar::gigabytes(bytes)),
            None => m.name.clone(),
        };
        sub.append(&CheckMenuItem::with_id(
            app,
            format!("tray:model:{}", m.key),
            text,
            true,
            m.key == ctx.model,
            None::<&str>,
        )?)?;
    }
    sub.append(&PredefinedMenuItem::separator(app)?)?;
    let held: u64 = crate::menubar::loaded()
        .lock()
        .unwrap()
        .iter()
        .map(|m| m.size.max(m.size_vram))
        .sum();
    let unload = if held > 0 {
        format!(
            "Unload All Models\tFrees {}",
            crate::menubar::gigabytes(held)
        )
    } else {
        "Unload All Models".to_string()
    };
    sub.append(&MenuItem::with_id(
        app,
        "tray:unload",
        unload,
        held > 0,
        None::<&str>,
    )?)?;
    sub.append(&MenuItem::with_id(
        app,
        "tray:go:models",
        "Manage Models…",
        true,
        None::<&str>,
    )?)?;
    Ok(Some(sub))
}

/// Chat titles by id, for the menu's ask lines.
fn chat_titles<R: Runtime>(app: &AppHandle<R>) -> HashMap<String, String> {
    let Some(state) = app.try_state::<crate::AppState>() else {
        return HashMap::new();
    };
    db::list_conversations(&state.db.lock().unwrap())
        .map(|cs| cs.into_iter().map(|c| (c.id, c.title)).collect())
        .unwrap_or_default()
}

/// Brings the window forward and runs one of its menu commands.
fn window_command<R: Runtime>(app: &AppHandle<R>, command: &str) {
    show_main(app);
    let _ = app.emit_to("main", "menu", command);
}

/// "Good morning" and so on, by the local hour.
fn greeting(hour: u32) -> &'static str {
    match hour {
        4..=11 => "Good morning",
        12..=16 => "Good afternoon",
        17..=21 => "Good evening",
        _ => "Up late",
    }
}

/// A chat the menu lists under Recent.
struct RecentChat {
    id: String,
    title: String,
    ago: String,
}

/// "just now", "18 min ago", "3 h ago": how long ago an RFC 3339 time was.
fn ago(then: &str, now: chrono::DateTime<chrono::Utc>) -> Option<String> {
    let then = chrono::DateTime::parse_from_rfc3339(then).ok()?;
    let mins = (now - then.with_timezone(&chrono::Utc)).num_minutes();
    Some(match mins {
        i64::MIN..=0 => "just now".into(),
        1..=59 => format!("{mins} min ago"),
        60..=1439 => format!("{} h ago", mins / 60),
        _ => return None,
    })
}

/// The five chats touched most recently in the past day that aren't working.
fn recent_chats<R: Runtime>(app: &AppHandle<R>, running: &[RunningChat]) -> Vec<RecentChat> {
    let Some(state) = app.try_state::<crate::AppState>() else {
        return Vec::new();
    };
    let Ok(chats) = db::list_conversations(&state.db.lock().unwrap()) else {
        return Vec::new();
    };
    let now = chrono::Utc::now();
    chats
        .into_iter()
        .filter(|c| c.archived_at.is_none() && !running.iter().any(|r| r.id == c.id))
        .filter_map(|c| {
            Some(RecentChat {
                ago: ago(&c.updated_at, now)?,
                id: c.id,
                title: c.title,
            })
        })
        .take(5)
        .collect()
}

/// The menu bar icon setting as last saved, for the icon loop.
fn settings_cache() -> &'static Mutex<QuickAskSettings> {
    static S: OnceLock<Mutex<QuickAskSettings>> = OnceLock::new();
    S.get_or_init(Default::default)
}

pub fn current_style() -> crate::menubar::Style {
    crate::menubar::Style::parse(&settings_cache().lock().unwrap().menu_icon)
}

/// Rebuilds the menu from the last settings and running chats.
pub fn rebuild_tray<R: Runtime>(app: &AppHandle<R>) {
    let s = settings_cache().lock().unwrap().clone();
    let running = running_chats().lock().unwrap().clone();
    if let Err(e) = refresh_tray(app, &s, &running) {
        eprintln!("menu bar: {e}");
    }
}

/// The classic menu bar icon: a bracket pair, drawn as a template so macOS tints it.
pub fn tray_image() -> tauri::image::Image<'static> {
    const N: u32 = 36;
    let mut px = vec![0u8; (N * N * 4) as usize];
    let mut dot = |x: u32, y: u32| {
        let i = ((y * N + x) * 4) as usize;
        px[i + 3] = 255;
    };
    // Two square brackets, 3 px strokes, with a dot between them.
    for y in 6..30 {
        for t in 0..3 {
            dot(6 + t, y);
            dot(N - 7 - t, y);
        }
    }
    for x in 6..14 {
        for t in 0..3 {
            dot(x, 6 + t);
            dot(x, 27 + t);
            dot(N - 1 - x, 6 + t);
            dot(N - 1 - x, 27 + t);
        }
    }
    for y in 15..21 {
        for x in 15..21 {
            dot(x, y);
        }
    }
    tauri::image::Image::new_owned(px, N, N)
}

/// Adds, updates or removes the menu bar icon to match the settings.
pub fn refresh_tray<R: Runtime>(
    app: &AppHandle<R>,
    s: &QuickAskSettings,
    running: &[RunningChat],
) -> tauri::Result<()> {
    let changed = *settings_cache().lock().unwrap() != *s;
    *settings_cache().lock().unwrap() = s.clone();
    if !s.menu_bar {
        let _ = app.remove_tray_by_id(TRAY);
        return Ok(());
    }
    let menu = tray_menu(app, s, running)?;
    if let Some(tray) = app.tray_by_id(TRAY) {
        tray.set_menu(Some(menu))?;
        if changed {
            crate::menubar::changed();
        }
        return Ok(());
    }
    // The icon loop in menubar.rs takes over the icon and tooltip from here.
    let icon = match crate::menubar::Style::parse(&s.menu_icon) {
        crate::menubar::Style::Brackets => tray_image(),
        _ => crate::menubar::image("idle").unwrap_or_else(tray_image),
    };
    TrayIconBuilder::with_id(TRAY)
        .icon_templated(icon)
        .tooltip("Outrein")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_tray_icon_event(|_, event| {
            if matches!(event, TrayIconEvent::Click { .. }) {
                crate::menubar::seen();
            }
        })
        .on_menu_event(|app, event| {
            let id = event.id().0.as_str();
            match id {
                "tray:quick" => show(app),
                "tray:open" => show_main(app),
                "tray:stop-computer" => crate::computer::stop_all(),
                "tray:listen" => window_command(app, "listen"),
                "tray:show-call" => window_command(app, "show-call"),
                "tray:stop-listening" => crate::listen::session::stop(),
                "tray:new" => window_command(app, "new-chat"),
                "tray:new-assistant" => window_command(app, "new-assistant"),
                "tray:settings" => window_command(app, "settings"),
                "tray:sleep" => window_command(app, "go-to-sleep"),
                "tray:go:roost" => window_command(app, "go-roost"),
                "tray:go:journal" => window_command(app, "go-journal"),
                "tray:go:releases" => window_command(app, "see-releases"),
                "tray:go:models" => window_command(app, "settings-models"),
                "tray:wake" => {
                    crate::night::wake();
                }
                "tray:unload" => crate::menubar::unload_all(app),
                _ => {
                    if let Some(rest) = id.strip_prefix("tray:ask:") {
                        if let Some((code, call)) = rest.split_once(':') {
                            crate::menubar::answer(app, call, code);
                        }
                    } else if let Some(chat) = id.strip_prefix("tray:stop:") {
                        if let Some(state) = app.try_state::<crate::AppState>() {
                            crate::stop_chat(&state, chat);
                        }
                    } else if let Some((source, session)) = id
                        .strip_prefix("tray:goto:")
                        .and_then(|rest| rest.split_once(':'))
                    {
                        let (app, source, session) =
                            (app.clone(), source.to_string(), session.to_string());
                        tauri::async_runtime::spawn(async move {
                            // Roost says what it knows when the window can't be found.
                            if crate::go_to_work(app.clone(), source, session)
                                .await
                                .is_err()
                            {
                                window_command(&app, "go-roost");
                            }
                        });
                    } else if let Some(who) = id.strip_prefix("tray:who:") {
                        show_with(app, who);
                    } else if let Some(key) = id.strip_prefix("tray:model:") {
                        let _ = app.emit_to("main", "tray-model", key);
                    } else if id.starts_with("tray:running:") {
                        window_command(app, "whats-running");
                    } else if id == "tray:ratchet:stop" {
                        if let Some(st) = app.try_state::<crate::AppState>() {
                            let _ = crate::ratchet::request_stop(&st.data_dir);
                        }
                        rebuild_tray(app);
                    } else if let Some(project) = id.strip_prefix("tray:ratchet:") {
                        show_main(app);
                        let _ = app.emit_to("main", "open-ratchet", project);
                    } else if let Some(chat) = id.strip_prefix("tray:chat:") {
                        crate::menubar::opened(chat);
                        show_main(app);
                        let _ = app.emit_to("main", "open-chat", chat);
                    }
                }
            }
        })
        .build(app)?;
    Ok(())
}

/// The chats the main window last reported as working, so a settings change can rebuild the menu.
pub fn running_chats() -> &'static Mutex<Vec<RunningChat>> {
    static RUNNING_CHATS: OnceLock<Mutex<Vec<RunningChat>>> = OnceLock::new();
    RUNNING_CHATS.get_or_init(Default::default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_default_and_round_trip() {
        let conn = db::open_in_memory().unwrap();
        let s = load(&conn).unwrap();
        assert!(s.enabled && s.menu_bar);
        assert_eq!(s.shortcut, "Alt+Space");
        let saved = save(
            &conn,
            QuickAskSettings {
                enabled: true,
                shortcut: "  Control+Space ".into(),
                model: " ollama::qwen3:4b ".into(),
                menu_bar: false,
                menu_icon: "sparkles".into(),
            },
        )
        .unwrap();
        assert_eq!(saved.shortcut, "Control+Space");
        assert_eq!(saved.menu_icon, "pip");
        assert_eq!(saved.model, "ollama::qwen3:4b");
        assert_eq!(load(&conn).unwrap(), saved);
    }

    #[test]
    fn refuses_a_shortcut_the_system_cannot_parse() {
        let conn = db::open_in_memory().unwrap();
        let err = save(
            &conn,
            QuickAskSettings {
                shortcut: "Alt+Banana".into(),
                ..Default::default()
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("Alt+Banana"));
        // Empty falls back to the default rather than failing.
        let s = save(
            &conn,
            QuickAskSettings {
                shortcut: " ".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(s.shortcut, DEFAULT_SHORTCUT);
        for s in SHORTCUTS {
            assert!(parse_shortcut(s).is_ok(), "{s}");
        }
    }

    #[test]
    fn older_settings_get_the_pip_icon() {
        let s: QuickAskSettings = serde_json::from_str(
            r#"{"enabled":true,"shortcut":"Alt+Space","model":"","menuBar":true}"#,
        )
        .unwrap();
        assert_eq!(s.menu_icon, "pip");
    }

    #[test]
    fn says_how_long_ago() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-16T16:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        assert_eq!(
            ago("2026-12-16T16:00:20Z", now).as_deref(),
            Some("just now")
        );
        assert_eq!(
            ago("2026-12-16T15:42:00Z", now).as_deref(),
            Some("18 min ago")
        );
        assert_eq!(ago("2026-12-16T13:00:00Z", now).as_deref(), Some("3 h ago"));
        assert_eq!(ago("2026-12-14T13:00:00Z", now), None);
        assert_eq!(ago("yesterday", now), None);
        assert_eq!(greeting(9), "Good morning");
        assert_eq!(greeting(23), "Up late");
    }

    #[test]
    fn shows_shortcuts_the_mac_way() {
        assert_eq!(display_shortcut("Alt+Space"), "⌥Space");
        assert_eq!(display_shortcut("Super+Shift+Space"), "⇧⌘Space");
        assert_eq!(display_shortcut("Shift+Control+K"), "⌃⇧K");
    }

    #[test]
    fn wire_keeps_the_exchange_after_a_system_prompt() {
        let m = |role: &str, content: &str| QuickMessage {
            role: role.into(),
            content: content.into(),
            who: None,
            model: None,
        };
        let w = wire(
            &[
                m("user", "hi"),
                m("assistant", ""),
                m("tool", "x"),
                m("assistant", "hello"),
            ],
            Some("About the person: likes tea."),
        );
        assert!(w[0].content.ends_with("likes tea."));
        let roles: Vec<&str> = w.iter().map(|m| m.role.as_str()).collect();
        assert_eq!(roles, ["system", "user", "assistant"]);
        assert_eq!(
            title(&[m("user", "What is the capital of France?")]),
            "What is the capital of France?"
        );
    }

    #[test]
    fn trying_an_assistant_uses_its_own_prompt() {
        let who: crate::profiles::Profile = serde_json::from_str(
            r#"{"id":"","name":"Wren","systemPrompt":"Edit what I write.","model":null,"useTools":true,"allowedTools":null,"tone":["plain"]}"#,
        )
        .unwrap();
        let ask = QuickMessage {
            role: "user".into(),
            content: "hi".into(),
            who: None,
            model: None,
        };
        let panel = wire_as(std::slice::from_ref(&ask), Some("Likes tea."), &who, None);
        assert!(panel[0].content.starts_with(SYSTEM));
        assert!(panel[0].content.contains("Likes tea."));
        assert!(panel[0].content.ends_with("You sound plain."));
        let w = wire_try(&[ask], Some("Likes tea."), &who, Some("Be plain."));
        assert_eq!(w.len(), 2);
        assert!(w[0].content.starts_with("Likes tea."));
        assert!(
            w[0].content
                .ends_with("Your name is Wren. Edit what I write.\nYou sound plain.\n\nBe plain.")
        );
        assert!(!w[0].content.contains("floating window"));
    }

    #[test]
    fn cancel_sets_the_flag_of_that_stream_only() {
        let a = start_stream("a");
        let b = start_stream("b");
        cancel("a");
        assert!(a.load(Ordering::SeqCst));
        assert!(!b.load(Ordering::SeqCst));
        end_stream("a");
        end_stream("b");
        cancel("a");
    }
}
