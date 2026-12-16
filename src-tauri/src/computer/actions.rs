//! The hands: typing, keys, scrolling, menus and opening apps. Each action
//! reports what changed, like `ui_click`.

use serde_json::Value;

use super::outline::{self, Outline};
use super::{AppInfo, Desktop, KEY_TOOL, MENU_TOOL, Node, TYPE_TOOL};

/// The longest text one `ui_type` call may type.
const MAX_TYPE: usize = 2_000;
const MAX_SCROLL: i64 = 30;

/// Words that make a press or menu pick ask first in "risky" mode.
const RISKY_WORDS: &[&str] = &[
    "send",
    "buy",
    "pay",
    "purchase",
    "order",
    "checkout",
    "delete",
    "remove",
    "erase",
    "trash",
    "empty",
    "submit",
    "confirm",
    "sign",
    "post",
    "publish",
    "share",
    "transfer",
    "install",
    "uninstall",
    "quit",
    "erase disk",
    "reset",
    "discard",
    "don't save",
    "replace",
    "overwrite",
    "accept",
    "approve",
    "unsubscribe",
    "log out",
    "sign out",
    "restart",
    "shut down",
];

// Modifier flags, as CGEventFlags.
pub const SHIFT: u64 = 1 << 17;
pub const CONTROL: u64 = 1 << 18;
pub const OPTION: u64 = 1 << 19;
pub const COMMAND: u64 = 1 << 20;

/// One key press: a macOS virtual key code and modifier flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub code: u16,
    pub flags: u64,
}

/// Virtual key codes for the US layout, which is what the codes name.
fn code_of(name: &str) -> Option<u16> {
    let code = match name {
        "a" => 0,
        "s" => 1,
        "d" => 2,
        "f" => 3,
        "h" => 4,
        "g" => 5,
        "z" => 6,
        "x" => 7,
        "c" => 8,
        "v" => 9,
        "b" => 11,
        "q" => 12,
        "w" => 13,
        "e" => 14,
        "r" => 15,
        "y" => 16,
        "t" => 17,
        "1" => 18,
        "2" => 19,
        "3" => 20,
        "4" => 21,
        "6" => 22,
        "5" => 23,
        "=" => 24,
        "9" => 25,
        "7" => 26,
        "-" => 27,
        "8" => 28,
        "0" => 29,
        "]" => 30,
        "o" => 31,
        "u" => 32,
        "[" => 33,
        "i" => 34,
        "p" => 35,
        "l" => 37,
        "j" => 38,
        "'" => 39,
        "k" => 40,
        ";" => 41,
        "\\" => 42,
        "," => 43,
        "/" => 44,
        "n" => 45,
        "m" => 46,
        "." => 47,
        "`" => 50,
        "return" | "enter" => 36,
        "tab" => 48,
        "space" => 49,
        "delete" | "backspace" => 51,
        "escape" | "esc" => 53,
        "forwarddelete" | "del" => 117,
        "home" => 115,
        "end" => 119,
        "pageup" => 116,
        "pagedown" => 121,
        "left" => 123,
        "right" => 124,
        "down" => 125,
        "up" => 126,
        "f1" => 122,
        "f2" => 120,
        "f3" => 99,
        "f4" => 118,
        "f5" => 96,
        "f6" => 97,
        "f7" => 98,
        "f8" => 100,
        "f9" => 101,
        "f10" => 109,
        "f11" => 103,
        "f12" => 111,
        _ => return None,
    };
    Some(code)
}

/// Parses `cmd+shift+s`, `return`, `⌘S` and the like.
pub fn parse_key(raw: &str) -> Result<Key, String> {
    let cleaned = raw
        .trim()
        .to_lowercase()
        .replace('⌘', "cmd+")
        .replace('⇧', "shift+")
        .replace('⌥', "option+")
        .replace('⌃', "ctrl+")
        .replace("page up", "pageup")
        .replace("page down", "pagedown")
        .replace("arrow", "")
        .replace(' ', "");
    if cleaned.is_empty() {
        return Err("Error: name a key, such as \"return\" or \"cmd+s\".".into());
    }
    let parts: Vec<&str> = if cleaned == "+" {
        vec!["+"]
    } else {
        cleaned.split('+').filter(|p| !p.is_empty()).collect()
    };
    let mut flags = 0;
    let mut code = None;
    for (i, part) in parts.iter().enumerate() {
        let last = i + 1 == parts.len();
        match *part {
            "cmd" | "command" | "meta" | "super" => flags |= COMMAND,
            "shift" => flags |= SHIFT,
            "option" | "opt" | "alt" => flags |= OPTION,
            "ctrl" | "control" => flags |= CONTROL,
            key if last => {
                code = Some(
                    code_of(key).ok_or_else(|| format!("Error: \"{key}\" isn't a key I know."))?,
                );
            }
            other => return Err(format!("Error: \"{other}\" isn't a modifier.")),
        }
    }
    let code = code.ok_or_else(|| format!("Error: \"{raw}\" has modifiers but no key."))?;
    let key = Key { code, flags };
    if let Some(why) = blocked(key) {
        return Err(format!("Error: {raw} isn't allowed: {why}."));
    }
    Ok(key)
}

/// Shortcuts that reach past the app: switching apps, Spotlight, locking,
/// force quitting, screenshots.
fn blocked(k: Key) -> Option<&'static str> {
    let cmd = k.flags & COMMAND != 0;
    let ctrl = k.flags & CONTROL != 0;
    let opt = k.flags & OPTION != 0;
    let shift = k.flags & SHIFT != 0;
    match k.code {
        48 if cmd => Some("it switches apps"),
        49 if cmd || ctrl => Some("it opens Spotlight or switches input"),
        53 if cmd && opt => Some("it opens Force Quit"),
        12 if cmd && ctrl => Some("it locks the screen"),
        20 | 21 | 23 if cmd && shift => Some("it takes a screenshot"),
        _ => None,
    }
}

fn sounds_risky(name: &str) -> bool {
    let lower = name.to_lowercase().replace('…', "").replace("...", "");
    RISKY_WORDS.iter().any(|w| {
        lower == *w || lower.starts_with(&format!("{w} ")) || lower.contains(&format!(" {w}"))
    })
}

/// In "risky" mode: typing, shortcuts and Return, and presses or menu
/// picks whose name sounds final, ask first.
pub fn risky(conv: &str, name: &str, args: &Value) -> bool {
    let s = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or_default();
    match name {
        TYPE_TOOL => true,
        KEY_TOOL => match parse_key(s("keys")) {
            Ok(k) => k.flags & (COMMAND | CONTROL) != 0 || k.code == 36,
            Err(_) => true,
        },
        MENU_TOOL => s("path").split(['>', '›']).any(sounds_risky),
        super::CLICK_TOOL => match super::entry_for(conv, s("ref")) {
            Ok(e) => sounds_risky(&e.name),
            Err(_) => true,
        },
        // A point is risky unless it lands on a named element that isn't.
        super::CLICK_AT_TOOL => {
            // Take the app out first: the reads lock must be free again
            // before element_at takes it.
            let app = super::reads()
                .lock()
                .unwrap()
                .get(conv)
                .map(|r| r.app.clone());
            match app
                .and_then(|app| super::click_target(conv, &app, args).ok())
                .and_then(|at| super::element_at(conv, at))
            {
                Some(e) => e.name.is_empty() || sounds_risky(&e.name),
                None => true,
            }
        }
        _ => false,
    }
}

fn args_app(desktop: &dyn Desktop, conv: &str, app: &AppInfo) -> Result<(Outline, bool), String> {
    super::baseline(desktop, conv, app).map_err(|e| format!("Error: {e}"))
}

/// Where a ref's element is now, and the element.
fn resolve(
    desktop: &dyn Desktop,
    app: &AppInfo,
    entry: &outline::Entry,
) -> Result<(Vec<usize>, Node), String> {
    let roots = desktop.read(app, true).map_err(|e| format!("Error: {e}"))?;
    let path = outline::locate(&roots, entry).map_err(|e| format!("Error: {e}"))?;
    let node = outline::at(&roots, &path)
        .cloned()
        .ok_or("Error: the element is gone. Read again.")?;
    Ok((path, node))
}

/// `ui_type`.
pub fn type_text(desktop: &dyn Desktop, conv: &str, app: &AppInfo, args: &Value) -> (bool, String) {
    let text = args.get("text").and_then(Value::as_str).unwrap_or_default();
    if text.is_empty() {
        return (false, "Error: give the text to type.".into());
    }
    if text.chars().count() > MAX_TYPE {
        return (
            false,
            format!("Error: that's more than {MAX_TYPE} characters. Type it in parts."),
        );
    }
    let replace = args
        .get("replace")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let (before, menus) = match args_app(desktop, conv, app) {
        Ok(b) => b,
        Err(e) => return (false, e),
    };
    let target = args
        .get("ref")
        .and_then(Value::as_str)
        .filter(|r| !r.trim().is_empty());
    let what = match target {
        Some(r) => {
            let entry = match super::entry_for(conv, r) {
                Ok(e) => e,
                Err(e) => return (false, e),
            };
            let (path, node) = match resolve(desktop, app, &entry) {
                Ok(x) => x,
                Err(e) => return (false, e),
            };
            if node.secure {
                return (
                    false,
                    "Error: that's a password field. Never type passwords; ask the person to type it."
                        .into(),
                );
            }
            if !matches!(
                node.role.as_str(),
                "AXTextField" | "AXTextArea" | "AXComboBox" | "AXSearchField"
            ) {
                return (
                    false,
                    format!(
                        "Error: {} ({}) isn't a text field. Pick a field from ui_read.",
                        entry.tag(),
                        entry.line
                    ),
                );
            }
            if !node.enabled {
                return (false, format!("Error: {} is disabled.", entry.tag()));
            }
            if let Err(e) = desktop.focus(app, &path, &node.role) {
                return (false, format!("Error: {e}"));
            }
            if replace {
                if let Err(e) = desktop.set_value(app, &path, &node.role, text) {
                    return (false, format!("Error: {e}"));
                }
            } else if let Err(e) = desktop.type_text(app, text) {
                return (false, format!("Error: {e}"));
            }
            format!("{} {}", entry.tag(), entry.line)
        }
        None => {
            if replace {
                return (false, "Error: replace needs the field's ref.".into());
            }
            if desktop.focused_secure(app) {
                return (
                    false,
                    "Error: the cursor is in a password field. Never type passwords; ask the person to type it."
                        .into(),
                );
            }
            if let Err(e) = desktop.type_text(app, text) {
                return (false, format!("Error: {e}"));
            }
            "the focused field".into()
        }
    };
    let verb = if replace {
        "Replaced the text of"
    } else {
        "Typed into"
    };
    let out = format!(
        "{verb} {what} in {} ({} characters).",
        app.name,
        text.chars().count()
    );
    super::finish(desktop, conv, app.clone(), &before, menus, out)
}

/// `ui_key`.
pub fn key(desktop: &dyn Desktop, conv: &str, app: &AppInfo, args: &Value) -> (bool, String) {
    let raw = args.get("keys").and_then(Value::as_str).unwrap_or_default();
    let k = match parse_key(raw) {
        Ok(k) => k,
        Err(e) => return (false, e),
    };
    let (before, menus) = match args_app(desktop, conv, app) {
        Ok(b) => b,
        Err(e) => return (false, e),
    };
    if let Err(e) = desktop.key(app, &k) {
        return (false, format!("Error: {e}"));
    }
    let out = format!("Pressed {} in {}.", raw.trim(), app.name);
    super::finish(desktop, conv, app.clone(), &before, menus, out)
}

/// `ui_scroll`.
pub fn scroll(desktop: &dyn Desktop, conv: &str, app: &AppInfo, args: &Value) -> (bool, String) {
    let direction = args
        .get("direction")
        .and_then(Value::as_str)
        .unwrap_or("down")
        .to_lowercase();
    let amount = args
        .get("amount")
        .and_then(Value::as_i64)
        .unwrap_or(5)
        .clamp(1, MAX_SCROLL) as i32;
    let (dx, dy) = match direction.as_str() {
        "up" => (0, -amount),
        "down" => (0, amount),
        "left" => (-amount, 0),
        "right" => (amount, 0),
        other => {
            return (
                false,
                format!("Error: \"{other}\" isn't a direction. Use up, down, left or right."),
            );
        }
    };
    let (before, menus) = match args_app(desktop, conv, app) {
        Ok(b) => b,
        Err(e) => return (false, e),
    };
    let at = match args
        .get("ref")
        .and_then(Value::as_str)
        .filter(|r| !r.trim().is_empty())
    {
        Some(r) => {
            let entry = match super::entry_for(conv, r) {
                Ok(e) => e,
                Err(e) => return (false, e),
            };
            match resolve(desktop, app, &entry) {
                Ok((_, node)) => node.center(),
                Err(e) => return (false, e),
            }
        }
        None => desktop
            .read(app, false)
            .ok()
            .and_then(|roots| roots.first().and_then(Node::center)),
    };
    let Some(at) = at else {
        return (
            false,
            "Error: couldn't find where that is on screen. Read the app again.".into(),
        );
    };
    if let Err(e) = desktop.scroll(app, at, dx, dy) {
        return (false, format!("Error: {e}"));
    }
    let out = format!("Scrolled {direction} {amount} lines in {}.", app.name);
    super::finish(desktop, conv, app.clone(), &before, menus, out)
}

fn same_title(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        s.trim()
            .trim_end_matches('…')
            .trim_end_matches("...")
            .trim()
            .to_lowercase()
    };
    norm(a) == norm(b)
}

/// The path to a menu item, such as "File > Export…", in the read with menus.
pub fn find_menu(roots: &[Node], path: &str) -> Result<Vec<usize>, String> {
    let names: Vec<&str> = path
        .split(['>', '›'])
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .collect();
    if names.is_empty() {
        return Err("Error: give a menu path, such as \"File > Save\".".into());
    }
    let Some(bar) = roots.iter().position(|r| r.role == "AXMenuBar") else {
        return Err("Error: the app has no menu bar to read.".into());
    };
    let mut path_out = vec![bar];
    let mut node = &roots[bar];
    for (depth, name) in names.iter().enumerate() {
        // Menu bar items and submenu items hold their items in an AXMenu.
        let items: Vec<(usize, Option<usize>, &Node)> = node
            .children
            .iter()
            .enumerate()
            .flat_map(|(i, c)| {
                if c.role == "AXMenu" {
                    c.children
                        .iter()
                        .enumerate()
                        .map(|(j, g)| (i, Some(j), g))
                        .collect::<Vec<_>>()
                } else {
                    vec![(i, None, c)]
                }
            })
            .collect();
        let Some((i, j, found)) = items
            .into_iter()
            .find(|(_, _, c)| same_title(&c.title, name))
        else {
            let have: Vec<String> = node
                .children
                .iter()
                .flat_map(|c| {
                    if c.role == "AXMenu" {
                        c.children.iter().collect::<Vec<_>>()
                    } else {
                        vec![c]
                    }
                })
                .map(|c| c.title.clone())
                .filter(|t| !t.is_empty())
                .take(30)
                .collect();
            let level = if depth == 0 { "menu bar" } else { "menu" };
            return Err(format!(
                "Error: no \"{name}\" in the {level}. It has: {}.",
                have.join(", ")
            ));
        };
        path_out.push(i);
        if let Some(j) = j {
            path_out.push(j);
        }
        node = found;
    }
    if !node.enabled {
        return Err(format!("Error: \"{path}\" is greyed out right now."));
    }
    Ok(path_out)
}

/// `ui_menu`.
pub fn menu(desktop: &dyn Desktop, conv: &str, app: &AppInfo, args: &Value) -> (bool, String) {
    let path = args.get("path").and_then(Value::as_str).unwrap_or_default();
    let (before, menus) = match args_app(desktop, conv, app) {
        Ok(b) => b,
        Err(e) => return (false, e),
    };
    let roots = match desktop.read(app, true) {
        Ok(r) => r,
        Err(e) => return (false, format!("Error: {e}")),
    };
    let at = match find_menu(&roots, path) {
        Ok(p) => p,
        Err(e) => return (false, e),
    };
    let node = outline::at(&roots, &at).cloned().unwrap_or_default();
    if let Err(e) = desktop.press(app, &at, &node.role) {
        return (false, format!("Error: {e}"));
    }
    let out = format!("Picked {} in {}.", path.trim(), app.name);
    super::finish(desktop, conv, app.clone(), &before, menus, out)
}

/// `open_app`.
pub fn open(desktop: &dyn Desktop, app: &AppInfo) -> (bool, String) {
    match desktop.launch(app) {
        Ok(running) => (
            true,
            format!(
                "{} is open. Call ui_read with app \"{}\" to see it.",
                running.name, running.name
            ),
        ),
        Err(e) => (false, format!("Error: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_keys_and_shortcuts() {
        assert_eq!(parse_key("return").unwrap(), Key { code: 36, flags: 0 });
        assert_eq!(
            parse_key("Cmd+S").unwrap(),
            Key {
                code: 1,
                flags: COMMAND
            }
        );
        assert_eq!(
            parse_key("cmd+shift+z").unwrap(),
            Key {
                code: 6,
                flags: COMMAND | SHIFT
            }
        );
        assert_eq!(parse_key("⌘⇧Z").unwrap(), parse_key("cmd+shift+z").unwrap());
        assert_eq!(parse_key("down arrow").unwrap().code, 125);
        assert_eq!(parse_key("page down").unwrap().code, 121);
        assert!(parse_key("cmd+").unwrap_err().contains("no key"));
        assert!(parse_key("hyper+x").unwrap_err().contains("modifier"));
        assert!(parse_key("cmd+tab").unwrap_err().contains("switches apps"));
        assert!(parse_key("cmd+space").unwrap_err().contains("Spotlight"));
        assert!(parse_key("cmd+shift+4").unwrap_err().contains("screenshot"));
        assert!(parse_key("ctrl+cmd+q").unwrap_err().contains("locks"));
    }

    #[test]
    fn risky_words_and_keys() {
        assert!(sounds_risky("Send"));
        assert!(sounds_risky("Move to Trash"));
        assert!(sounds_risky("Delete…"));
        assert!(!sounds_risky("Sender"));
        assert!(!sounds_risky("7"));
        assert!(risky("x", TYPE_TOOL, &json!({"text": "hi"})));
        assert!(risky("x", KEY_TOOL, &json!({"keys": "cmd+s"})));
        assert!(risky("x", KEY_TOOL, &json!({"keys": "return"})));
        assert!(!risky("x", KEY_TOOL, &json!({"keys": "down"})));
        assert!(risky("x", MENU_TOOL, &json!({"path": "File > Delete"})));
        assert!(!risky(
            "x",
            MENU_TOOL,
            &json!({"path": "Format > Font > Bold"})
        ));
        assert!(!risky(
            "x",
            super::super::SCROLL_TOOL,
            &json!({"direction": "down"})
        ));
    }

    fn menubar() -> Vec<Node> {
        let item = |t: &str, enabled: bool| Node {
            role: "AXMenuItem".into(),
            title: t.into(),
            enabled,
            pressable: true,
            ..Node::default()
        };
        let menu = |items: Vec<Node>| Node {
            role: "AXMenu".into(),
            children: items,
            ..Node::default()
        };
        let font = Node {
            role: "AXMenuItem".into(),
            title: "Font".into(),
            children: vec![menu(vec![item("Bold", true), item("Italic", true)])],
            ..Node::default()
        };
        vec![
            Node {
                role: "AXWindow".into(),
                title: "Untitled".into(),
                ..Node::default()
            },
            Node {
                role: "AXMenuBar".into(),
                children: vec![
                    Node {
                        role: "AXMenuBarItem".into(),
                        title: "File".into(),
                        children: vec![menu(vec![
                            item("Save…", true),
                            item("Export as PDF…", false),
                        ])],
                        ..Node::default()
                    },
                    Node {
                        role: "AXMenuBarItem".into(),
                        title: "Format".into(),
                        children: vec![menu(vec![font])],
                        ..Node::default()
                    },
                ],
                ..Node::default()
            },
        ]
    }

    #[test]
    fn finds_menu_items_by_path() {
        let roots = menubar();
        let save = find_menu(&roots, "File > Save").unwrap();
        assert_eq!(outline::at(&roots, &save).unwrap().title, "Save…");
        let bold = find_menu(&roots, "Format › Font › Bold").unwrap();
        assert_eq!(outline::at(&roots, &bold).unwrap().title, "Bold");
        assert!(
            find_menu(&roots, "File > Export as PDF…")
                .unwrap_err()
                .contains("greyed out")
        );
        let err = find_menu(&roots, "File > Print").unwrap_err();
        assert!(err.contains("Save…"), "{err}");
        assert!(find_menu(&roots, "Edit").unwrap_err().contains("menu bar"));
    }
}
