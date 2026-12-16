//! Turns an app's accessibility tree into a short numbered outline a small
//! model can read, and works out what changed between two reads.
//!
//! ```text
//! Calculator
//! window "Calculator"
//!   [e1] text "0"
//!   [e2] button "All Clear"
//!   [e3] button "7"
//! ```
//!
//! Refs (`e3`) stay the same across reads of the same app as long as the
//! element is still at the same place in the tree, so a model can keep
//! using a ref after a click.

use super::Node;

/// Roughly 3,000 tokens: what one read may add to the context.
pub const MAX_CHARS: usize = 12_000;
const MAX_NAME: usize = 80;
const MAX_VALUE: usize = 200;
const MAX_INDENT: usize = 8;
/// How many changed lines a click reports before summing up the rest.
const MAX_CHANGES: usize = 8;

/// An element the model can act on, by ref.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: u32,
    /// Child indexes from the app's roots (windows first, then the menu bar).
    pub path: Vec<usize>,
    pub role: String,
    pub name: String,
    /// The line as the model saw it, without indent.
    pub line: String,
    pub pressable: bool,
    /// x, y, width, height on screen, when the app reports it.
    pub frame: Option<(f64, f64, f64, f64)>,
}

impl Entry {
    pub fn tag(&self) -> String {
        format!("e{}", self.id)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Outline {
    pub text: String,
    /// Every element with a ref, shown or not, so a ref from a filtered read still works.
    pub entries: Vec<Entry>,
    pub windows: Vec<String>,
    /// Elements left out for the budget.
    pub hidden: usize,
}

/// Plain names for AX roles.
pub fn role_name(role: &str, subrole: &str) -> String {
    if subrole == "AXSecureTextField" {
        return "password field".into();
    }
    match role {
        "AXButton" => "button",
        "AXStaticText" => "text",
        "AXTextField" => "text field",
        "AXTextArea" => "text area",
        "AXCheckBox" => {
            if subrole == "AXSwitch" {
                "switch"
            } else {
                "checkbox"
            }
        }
        "AXRadioButton" => "radio button",
        "AXPopUpButton" => "pop-up button",
        "AXMenuButton" => "menu button",
        "AXComboBox" => "combo box",
        "AXMenuBarItem" => "menu",
        "AXMenuItem" => "menu item",
        "AXMenu" => "menu",
        "AXLink" => "link",
        "AXSlider" => "slider",
        "AXIncrementor" => "stepper",
        "AXTabGroup" => "tabs",
        "AXTab" => "tab",
        "AXTable" => "table",
        "AXOutline" => "outline",
        "AXRow" => "row",
        "AXCell" => "cell",
        "AXList" => "list",
        "AXImage" => "image",
        "AXToolbar" => "toolbar",
        "AXGroup" => "group",
        "AXSplitGroup" => "split group",
        "AXScrollArea" => "scroll area",
        "AXWindow" => "window",
        "AXSheet" => "sheet",
        "AXDialog" => "dialog",
        "AXMenuBar" => "menu bar",
        "AXDisclosureTriangle" => "disclosure triangle",
        "AXColorWell" => "color well",
        "AXHeading" => "heading",
        "AXWebArea" => "web area",
        other => return other.trim_start_matches("AX").to_lowercase(),
    }
    .into()
}

fn is_input(role: &str) -> bool {
    matches!(
        role,
        "AXTextField"
            | "AXTextArea"
            | "AXComboBox"
            | "AXCheckBox"
            | "AXRadioButton"
            | "AXSlider"
            | "AXPopUpButton"
    )
}

/// Containers whose name helps the model find its way, shown without a ref.
fn is_heading(role: &str) -> bool {
    matches!(
        role,
        "AXWindow"
            | "AXSheet"
            | "AXDialog"
            | "AXGroup"
            | "AXToolbar"
            | "AXTabGroup"
            | "AXScrollArea"
            | "AXSplitGroup"
            | "AXTable"
            | "AXOutline"
            | "AXList"
            | "AXMenuBar"
            | "AXWebArea"
    )
}

fn clip(s: &str, max: usize) -> String {
    let one_line = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() <= max {
        return one_line;
    }
    let cut: String = one_line.chars().take(max).collect();
    format!("{cut}…")
}

/// The name a person would use: the title, else the description, else the
/// value of plain text.
pub fn name_of(n: &Node) -> String {
    let title = n.title.trim();
    let desc = n.description.trim();
    if !title.is_empty() {
        return clip(title, MAX_NAME);
    }
    if !desc.is_empty() {
        return clip(desc, MAX_NAME);
    }
    if n.role == "AXStaticText" && !n.secure {
        return n
            .value
            .as_deref()
            .map(|v| clip(v, MAX_NAME))
            .unwrap_or_default();
    }
    String::new()
}

/// Whether the element gets a ref: something to press, a field, or text.
fn wants_ref(n: &Node) -> bool {
    if n.pressable || is_input(&n.role) {
        return true;
    }
    n.role == "AXStaticText" && !name_of(n).is_empty()
}

/// The text after the ref, such as `button "Save" (disabled)`.
pub fn line_of(n: &Node) -> String {
    let role = role_name(&n.role, &n.subrole);
    let name = name_of(n);
    let mut line = if name.is_empty() {
        role.clone()
    } else {
        format!("{role} \"{name}\"")
    };
    if n.secure {
        line.push_str(" (value hidden)");
    } else if let Some(v) = n.value.as_deref() {
        match n.role.as_str() {
            "AXCheckBox" | "AXRadioButton" => line.push_str(if v == "1" || v == "true" {
                " (on)"
            } else {
                " (off)"
            }),
            "AXStaticText" if !n.title.trim().is_empty() || !n.description.trim().is_empty() => {
                if !v.trim().is_empty() {
                    line.push_str(&format!(" = \"{}\"", clip(v, MAX_VALUE)));
                }
            }
            "AXStaticText" => {}
            _ if !v.trim().is_empty() => line.push_str(&format!(" = \"{}\"", clip(v, MAX_VALUE))),
            _ => {}
        }
    }
    if !n.enabled {
        line.push_str(" (disabled)");
    }
    if n.focused {
        line.push_str(" (focused)");
    }
    line
}

/// A subtree that is not drawn: zero size (collapsed, offscreen) and not part
/// of a menu, whose items report no size until opened.
fn hidden(n: &Node) -> bool {
    matches!(n.size, Some((w, h)) if w <= 0.0 && h <= 0.0) && !n.role.starts_with("AXMenu")
}

struct Walk<'a> {
    prior: &'a [Entry],
    next_id: &'a mut u32,
    entries: Vec<Entry>,
    /// (indent, line, ref id) in tree order.
    lines: Vec<(usize, String, Option<u32>)>,
}

impl Walk<'_> {
    fn id_for(&mut self, path: &[usize], role: &str) -> u32 {
        if let Some(e) = self.prior.iter().find(|e| e.path == path && e.role == role) {
            return e.id;
        }
        *self.next_id += 1;
        *self.next_id
    }

    fn node(&mut self, n: &Node, path: &mut Vec<usize>, depth: usize) {
        if hidden(n) {
            return;
        }
        let mut child_depth = depth;
        if wants_ref(n) {
            let id = self.id_for(path, &n.role);
            let line = line_of(n);
            self.entries.push(Entry {
                id,
                path: path.clone(),
                role: n.role.clone(),
                name: name_of(n),
                line: line.clone(),
                pressable: n.pressable,
                frame: n.frame(),
            });
            self.lines.push((depth, line, Some(id)));
            child_depth += 1;
        } else if is_heading(&n.role) && !name_of(n).is_empty() {
            self.lines.push((depth, line_of(n), None));
            child_depth += 1;
        }
        for (i, c) in n.children.iter().enumerate() {
            path.push(i);
            self.node(c, path, child_depth);
            path.pop();
        }
    }
}

/// Builds the outline. `prior` is the last read of the same app, so refs
/// keep their numbers; `next_id` is the highest ref handed out so far.
pub fn build(
    app_name: &str,
    roots: &[Node],
    prior: &[Entry],
    next_id: &mut u32,
    filter: Option<&str>,
    max_chars: usize,
) -> Outline {
    let mut walk = Walk {
        prior,
        next_id,
        entries: Vec::new(),
        lines: Vec::new(),
    };
    let mut windows = Vec::new();
    for (i, root) in roots.iter().enumerate() {
        let mut path = vec![i];
        let header = if root.role == "AXMenuBar" {
            "menu bar".to_string()
        } else {
            let title = name_of(root);
            windows.push(title.clone());
            if title.is_empty() {
                role_name(&root.role, &root.subrole)
            } else {
                format!("{} \"{title}\"", role_name(&root.role, &root.subrole))
            }
        };
        walk.lines.push((0, header, None));
        for (j, c) in root.children.iter().enumerate() {
            path.push(j);
            walk.node(c, &mut path, 1);
            path.pop();
        }
    }
    let filter = filter.map(str::trim).filter(|f| !f.is_empty());
    let needle = filter.map(str::to_lowercase);
    let mut text = String::new();
    text.push_str(app_name);
    text.push('\n');
    let mut shown = 0usize;
    let mut hidden = 0usize;
    let total_refs = walk.lines.iter().filter(|l| l.2.is_some()).count();
    for (depth, line, id) in &walk.lines {
        let is_window = *depth == 0;
        if let Some(needle) = &needle
            && !is_window
            && (id.is_none() || !line.to_lowercase().contains(needle))
        {
            continue;
        }
        let indent = if needle.is_some() && !is_window {
            1
        } else {
            (*depth).min(MAX_INDENT)
        };
        let row = match id {
            Some(id) => format!("{}[e{id}] {line}\n", "  ".repeat(indent)),
            None => format!("{}{line}\n", "  ".repeat(indent)),
        };
        if text.len() + row.len() > max_chars {
            hidden += 1;
            continue;
        }
        if id.is_some() {
            shown += 1;
        }
        text.push_str(&row);
    }
    if total_refs == 0 {
        text.push_str(
            "(No buttons, fields or text were found. The app may draw its own controls, \
             which the accessibility tree can't see.)\n",
        );
    } else if let Some(f) = filter
        && shown == 0
    {
        text.push_str(&format!(
            "(Nothing matches \"{f}\". Read again without a filter to see everything.)\n"
        ));
    }
    if hidden > 0 {
        text.push_str(&format!(
            "… {hidden} more lines not shown. Call ui_read again with a filter, such as filter: \"save\".\n"
        ));
    }
    Outline {
        text,
        entries: walk.entries,
        windows,
        hidden,
    }
}

/// What changed between two reads of the same app, in a few short lines.
pub fn diff(before: &Outline, after: &Outline) -> Vec<String> {
    let mut out = Vec::new();
    if before.windows != after.windows {
        let names = |w: &[String]| {
            if w.is_empty() {
                "no windows".to_string()
            } else {
                w.iter()
                    .map(|t| format!("\"{t}\""))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        };
        out.push(format!(
            "Windows: {} → {}",
            names(&before.windows),
            names(&after.windows)
        ));
    }
    let mut changed = 0usize;
    for b in &before.entries {
        let Some(a) = after.entries.iter().find(|a| a.id == b.id) else {
            continue;
        };
        if a.line != b.line {
            changed += 1;
            if changed <= MAX_CHANGES {
                out.push(format!("[{}] {} → {}", a.tag(), b.line, a.line));
            }
        }
    }
    if changed > MAX_CHANGES {
        out.push(format!("… and {} more changed", changed - MAX_CHANGES));
    }
    let added = after
        .entries
        .iter()
        .filter(|a| !before.entries.iter().any(|b| b.id == a.id))
        .count();
    let removed = before
        .entries
        .iter()
        .filter(|b| !after.entries.iter().any(|a| a.id == b.id))
        .count();
    if added > 0 {
        out.push(format!("{added} new elements"));
    }
    if removed > 0 {
        out.push(format!("{removed} elements gone"));
    }
    out
}

/// Where the element behind `entry` is now: at the same path if it is still
/// there, else the one element anywhere with the same role and name.
pub fn locate(roots: &[Node], entry: &Entry) -> Result<Vec<usize>, String> {
    if let Some(n) = at(roots, &entry.path)
        && n.role == entry.role
        && name_of(n) == entry.name
    {
        return Ok(entry.path.clone());
    }
    let mut found = Vec::new();
    for (i, r) in roots.iter().enumerate() {
        let mut path = vec![i];
        search(r, &mut path, entry, &mut found);
    }
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(format!(
            "{} ({}) is no longer in the window. Call ui_read again and use a new ref.",
            entry.tag(),
            entry.line
        )),
        _ => Err(format!(
            "The window changed and {} ({}) now matches more than one element. Call ui_read again.",
            entry.tag(),
            entry.line
        )),
    }
}

fn search(n: &Node, path: &mut Vec<usize>, entry: &Entry, found: &mut Vec<Vec<usize>>) {
    if path.len() > 1 && n.role == entry.role && name_of(n) == entry.name && !entry.name.is_empty()
    {
        found.push(path.clone());
    }
    for (i, c) in n.children.iter().enumerate() {
        path.push(i);
        search(c, path, entry, found);
        path.pop();
    }
}

pub fn at<'a>(roots: &'a [Node], path: &[usize]) -> Option<&'a Node> {
    let (first, rest) = path.split_first()?;
    let mut n = roots.get(*first)?;
    for i in rest {
        n = n.children.get(*i)?;
    }
    Some(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::computer::fake::calculator;

    #[test]
    fn outline_numbers_controls_and_names_windows() {
        let mut next = 0;
        let o = build(
            "Calculator",
            &calculator("0"),
            &[],
            &mut next,
            None,
            MAX_CHARS,
        );
        assert!(
            o.text.starts_with("Calculator\nwindow \"Calculator\"\n"),
            "{}",
            o.text
        );
        assert!(o.text.contains("[e1] text \"0\""), "{}", o.text);
        assert!(o.text.contains("button \"7\""));
        assert!(o.text.contains("button \"Equals\""));
        // The unnamed group in between adds no line of its own.
        assert!(!o.text.contains("group\n"));
        assert_eq!(o.windows, vec!["Calculator".to_string()]);
        assert_eq!(next as usize, o.entries.len());
    }

    #[test]
    fn refs_stay_put_across_reads() {
        let mut next = 0;
        let a = build(
            "Calculator",
            &calculator("0"),
            &[],
            &mut next,
            None,
            MAX_CHARS,
        );
        let b = build(
            "Calculator",
            &calculator("7"),
            &a.entries,
            &mut next,
            None,
            MAX_CHARS,
        );
        let seven = |o: &Outline| {
            o.entries
                .iter()
                .find(|e| e.name == "7" && e.role == "AXButton")
                .unwrap()
                .id
        };
        assert_eq!(seven(&a), seven(&b));
        assert_eq!(a.entries.len(), b.entries.len());
        let changes = diff(&a, &b);
        assert_eq!(changes, vec!["[e1] text \"0\" → text \"7\"".to_string()]);
    }

    #[test]
    fn filter_lists_only_matches() {
        let mut next = 0;
        let o = build(
            "Calculator",
            &calculator("0"),
            &[],
            &mut next,
            Some("equ"),
            MAX_CHARS,
        );
        assert!(o.text.contains("button \"Equals\""));
        assert!(!o.text.contains("button \"7\""));
        // Refs of hidden elements still resolve.
        assert!(o.entries.iter().any(|e| e.name == "7"));
        let none = build(
            "Calculator",
            &calculator("0"),
            &[],
            &mut next,
            Some("zebra"),
            MAX_CHARS,
        );
        assert!(none.text.contains("Nothing matches \"zebra\""));
    }

    #[test]
    fn budget_cuts_and_says_how_to_narrow() {
        let mut next = 0;
        let o = build("Calculator", &calculator("0"), &[], &mut next, None, 120);
        assert!(o.text.len() < 300);
        assert!(o.hidden > 0);
        assert!(o.text.contains("more lines not shown"));
    }

    #[test]
    fn secure_fields_never_show_a_value() {
        let field = Node {
            role: "AXTextField".into(),
            subrole: "AXSecureTextField".into(),
            title: "Password".into(),
            value: Some("hunter2".into()),
            secure: true,
            ..Node::default()
        };
        let line = line_of(&field);
        assert_eq!(line, "password field \"Password\" (value hidden)");
        assert!(!line.contains("hunter2"));
    }

    #[test]
    fn checkbox_and_flags() {
        let n = Node {
            role: "AXCheckBox".into(),
            title: "Bold".into(),
            value: Some("1".into()),
            enabled: false,
            ..Node::default()
        };
        assert_eq!(line_of(&n), "checkbox \"Bold\" (on) (disabled)");
    }

    #[test]
    fn locate_follows_a_moved_element() {
        let mut next = 0;
        let roots = calculator("0");
        let o = build("Calculator", &roots, &[], &mut next, None, MAX_CHARS);
        let seven = o.entries.iter().find(|e| e.name == "7").unwrap().clone();
        assert_eq!(locate(&roots, &seven).unwrap(), seven.path);
        // Move the keypad one place down: the button is found by role and name.
        let mut moved = roots.clone();
        moved[0].children.insert(
            0,
            Node {
                role: "AXGroup".into(),
                ..Node::default()
            },
        );
        let path = locate(&moved, &seven).unwrap();
        assert_ne!(path, seven.path);
        assert_eq!(at(&moved, &path).unwrap().title, "7");
        // Gone entirely.
        let mut gone = roots.clone();
        gone[0].children.clear();
        assert!(
            locate(&gone, &seven)
                .unwrap_err()
                .contains("no longer in the window")
        );
    }

    #[test]
    fn empty_tree_suggests_why() {
        let mut next = 0;
        let roots = vec![Node {
            role: "AXWindow".into(),
            title: "Game".into(),
            ..Node::default()
        }];
        let o = build("Game", &roots, &[], &mut next, None, MAX_CHARS);
        assert!(o.text.contains("draw its own controls"));
    }
}
