//! The macOS menu bar. Custom items send their id to the window as a `menu`
//! event; the interface runs the matching command, so every shortcut is listed
//! where Mac users look for it.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager, Runtime};

pub fn build<R: Runtime>(app: &AppHandle<R>, lab: bool) -> tauri::Result<Menu<R>> {
    let item =
        |id: &str, text: &str, accel: Option<&str>| MenuItem::with_id(app, id, text, true, accel);
    let sep = || PredefinedMenuItem::separator(app);

    let app_menu = Submenu::with_items(
        app,
        "Outrein",
        true,
        &[
            &item("about", "About Outrein", None)?,
            &item("check-updates", "Check for Updates…", None)?,
            &item("cli-tool", &crate::cli_install::menu_label(), None)?,
            &sep()?,
            &item("settings", "Settings…", Some("CmdOrCtrl+,"))?,
            &sep()?,
            &PredefinedMenuItem::services(app, None)?,
            &sep()?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &sep()?,
            &PredefinedMenuItem::quit(app, None)?,
        ],
    )?;

    let file = Submenu::with_items(
        app,
        "File",
        true,
        &[&item("new-chat", "New Chat", Some("CmdOrCtrl+N"))?],
    )?;
    if lab {
        file.append(&item(
            "new-comparison",
            "New Comparison",
            Some("CmdOrCtrl+Shift+N"),
        )?)?;
    }
    file.append_items(&[
        &sep()?,
        &item(
            "export-chat",
            "Export Chat as Markdown…",
            Some("CmdOrCtrl+Shift+E"),
        )?,
        &item("import-history", "Import from ChatGPT or Claude…", None)?,
        &item("import-recipe", "Import recipe…", None)?,
        &sep()?,
        &item("back-up", "Back Up Outrein…", None)?,
        &item("restore-backup", "Restore From a Backup…", None)?,
        &sep()?,
        &PredefinedMenuItem::close_window(app, None)?,
    ])?;

    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &sep()?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
            &sep()?,
            &item("find", "Find Chats…", Some("CmdOrCtrl+F"))?,
            &item("search-all", "Search All Chats…", Some("CmdOrCtrl+Shift+F"))?,
        ],
    )?;

    let view = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &item("toggle-sidebar", "Toggle Sidebar", Some("Ctrl+Cmd+S"))?,
            &item("toggle-files", "Toggle Files Pane", Some("Ctrl+Cmd+I"))?,
            &item("palette", "Command Palette…", Some("CmdOrCtrl+K"))?,
            &item("whats-running", "Running Now", Some("CmdOrCtrl+Shift+A"))?,
            &sep()?,
            &item("go-chat", "Chat", Some("CmdOrCtrl+5"))?,
            &item("go-explore", "Models", Some("CmdOrCtrl+1"))?,
        ],
    )?;
    if lab {
        // The Lab and learning sections only appear when Settings › General
        // › Show Lab and learning is on.
        view.append_items(&[
            &item("go-compare", "Compare", Some("CmdOrCtrl+2"))?,
            &item("go-test", "Test", Some("CmdOrCtrl+3"))?,
            &item("go-lab", "Harness Lab", None)?,
            &item("go-runs", "Runs", Some("CmdOrCtrl+4"))?,
            &item("go-learn", "Lessons", None)?,
        ])?;
    }
    view.append_items(&[
        &sep()?,
        &item(
            "toggle-lab",
            if lab {
                "Hide Lab and Learning"
            } else {
                "Show Lab and Learning"
            },
            None,
        )?,
        &sep()?,
        &PredefinedMenuItem::fullscreen(app, None)?,
    ])?;

    let chat = Submenu::with_items(
        app,
        "Chat",
        true,
        &[
            &item("focus-composer", "Write a Message", Some("CmdOrCtrl+L"))?,
            &item(
                "dictate",
                "Start or Finish Dictation",
                Some("CmdOrCtrl+Shift+D"),
            )?,
            &item("choose-model", "Choose Model…", Some("CmdOrCtrl+Shift+M"))?,
            &item(
                "toggle-tools",
                "Next Mode (Chat, Plan, Goal)",
                Some("CmdOrCtrl+Shift+T"),
            )?,
            &item("retry", "Retry Reply", Some("CmdOrCtrl+R"))?,
            &item("stop", "Stop Generating", Some("CmdOrCtrl+."))?,
            &sep()?,
            &item("prev-chat", "Previous Chat", Some("Alt+CmdOrCtrl+Up"))?,
            &item("next-chat", "Next Chat", Some("Alt+CmdOrCtrl+Down"))?,
        ],
    )?;

    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
        ],
    )?;

    Menu::with_items(app, &[&app_menu, &file, &edit, &view, &chat, &window])
}

pub fn install<R: Runtime>(app: &AppHandle<R>, lab: bool) -> tauri::Result<()> {
    app.set_menu(build(app, lab)?)?;
    app.on_menu_event(|app, event| {
        let id = event.id().0.as_str();
        // The menu bar icon handles its own items.
        if id.starts_with("tray:") {
            return;
        }
        if id == "about" || id == "check-updates" || id == "cli-tool" {
            crate::quickask::show_main(app);
            let _ = app.emit_to("main", "menu", id);
            return;
        }
        // Shortcuts go to the window in front, so ⌘N in Quick Ask clears the
        // panel instead of starting a chat behind it.
        let target = app
            .webview_windows()
            .into_iter()
            .find(|(_, w)| w.is_focused().unwrap_or(false))
            .map(|(label, _)| label)
            .unwrap_or_else(|| "main".to_string());
        let _ = app.emit_to(target.as_str(), "menu", id);
    });
    Ok(())
}

/// Rebuilds the menu bar after the Lab switch changes.
pub fn refresh<R: Runtime>(app: &AppHandle<R>, lab: bool) -> tauri::Result<()> {
    app.set_menu(build(app, lab)?)?;
    Ok(())
}
