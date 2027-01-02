//! The bundled user guide: short sections about this installed version.
//! Hand-written pages live in `src-tauri/guide/`. Facts that drift (tools,
//! settings tabs, shortcuts, backends, connectors) are filled in from the
//! same catalogs the app uses, so the guide matches the binary.

use std::sync::OnceLock;

/// Stable note for the system prompt. Same text every turn, so the prompt
/// cache can keep it. Details belong in [`crate::help`], not here.
pub const ABOUT_ME: &str = "\
# About Outrein

Outrein is a Mac app for open-weight models. Chat, files, memory and tests stay on this machine unless you connect an outside service.

Main areas: Chat; Models; Connect apps (Calendar, Reminders, Contacts, and signed-in web apps); Memory and Sleep; Recipes; Roost; Listen; Talk and dictation with Pip; Settings. Compare, Test and Runs appear when Lab is on.

When tools are offered, Outrein can work in a chosen folder, run allowed commands, fetch pages, and use optional search, images, git, computer use and connected apps. It cannot do what this version does not offer.

If outrein_help is among your tools, call it with a short question when the user asks what Outrein can do, how to change a setting such as the voice, or whether something is supported. Answer from the sections it returns. If they do not cover it, or the tool is not offered, say you don't know or that it isn't supported. Do not invent features. Do not guess the current model, voice or connections, and never reveal secrets.";

const HANDWRITTEN: &str = include_str!("../guide/user-guide.md");
const MENU_RS: &str = include_str!("menu.rs");
const SETTINGS_TS: &str = include_str!("../../src/components/SettingsDialog.tsx");

/// One guide section the help tool can return.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub id: String,
    pub title: String,
    pub covers: Vec<String>,
    pub body: String,
}

impl Section {
    /// Title, covers and body, for search.
    pub fn search_text(&self) -> String {
        format!("{} {} {}", self.title, self.covers.join(" "), self.body)
    }
}

static SECTIONS: OnceLock<Vec<Section>> = OnceLock::new();

/// Every section of this version's guide, handwritten plus generated.
pub fn sections() -> &'static [Section] {
    SECTIONS.get_or_init(load_sections)
}

/// Word count of the about-me note, splitting on whitespace.
#[cfg(test)]
pub fn about_me_words() -> usize {
    ABOUT_ME.split_whitespace().count()
}

fn load_sections() -> Vec<Section> {
    let mut out = parse_handwritten(HANDWRITTEN);
    out.extend(generated_sections());
    out
}

fn parse_handwritten(raw: &str) -> Vec<Section> {
    let mut sections = Vec::new();
    let mut current_id: Option<String> = None;
    let mut buf = String::new();
    for line in raw.lines() {
        if let Some(id) = line
            .trim()
            .strip_prefix("<!-- section ")
            .and_then(|s| s.strip_suffix(" -->"))
        {
            if let Some(prev) = current_id.take() {
                sections.push(section_from_block(prev, &buf));
            }
            current_id = Some(id.trim().to_string());
            buf.clear();
            continue;
        }
        if current_id.is_some() {
            buf.push_str(line);
            buf.push('\n');
        }
    }
    if let Some(prev) = current_id {
        sections.push(section_from_block(prev, &buf));
    }
    sections
}

fn section_from_block(id: String, block: &str) -> Section {
    let mut title = id.clone();
    let mut covers = Vec::new();
    let mut body = String::new();
    for (i, line) in block.lines().enumerate() {
        if i == 0
            && let Some(rest) = line.strip_prefix("# ")
        {
            title = rest.trim().to_string();
            continue;
        }
        if let Some(rest) = line.strip_prefix("covers:") {
            covers = rest
                .split_whitespace()
                .map(|w| w.trim_matches(',').to_string())
                .filter(|w| !w.is_empty())
                .collect();
            continue;
        }
        if !body.is_empty() || !line.trim().is_empty() {
            body.push_str(line);
            body.push('\n');
        }
    }
    Section {
        id,
        title,
        covers,
        body: body.trim().to_string(),
    }
}

fn generated_sections() -> Vec<Section> {
    vec![
        generated_tools(),
        generated_settings(),
        generated_shortcuts(),
        generated_backends(),
        generated_connectors(),
    ]
}

fn generated_tools() -> Section {
    let mut body = String::from(
        "These tools belong to this version. A tool is offered only when its setting is on and the chat allows it.\n\n",
    );
    for spec in crate::tools::specs() {
        body.push_str(&format!("- `{}`: {}\n", spec.name, spec.description));
    }
    let extras: &[(&str, &str)] = &[
        (
            crate::subagent::DELEGATE_TOOL,
            "Hand a task to a subagent. Offered when subagents are on.",
        ),
        (
            crate::skills::LOAD_SKILL_TOOL,
            "Load a skill's instructions. Offered when skills are on.",
        ),
        (
            crate::websearch::WEB_SEARCH_TOOL,
            "Search the web. Offered when a search provider is set up.",
        ),
        (
            crate::imagegen::GENERATE_TOOL,
            "Make an image. Offered when an image backend is set up.",
        ),
        (
            crate::imagegen::EDIT_TOOL,
            "Change an image. Offered when the image backend can edit.",
        ),
        (
            crate::dreams::DREAM_TOOL,
            "Read the Dream Journal. Read only.",
        ),
        (
            crate::recall::RECALL_TOOL,
            "Search earlier chats. Offered when looking back is on.",
        ),
        (
            crate::memory::REMEMBER_TOOL,
            "Suggest a lasting memory. The person approves each one.",
        ),
        (crate::wiki::READ_TOOL, "Read a project wiki page."),
        (crate::wiki::SEARCH_TOOL, "Search the project wiki."),
        (crate::wiki::WRITE_TOOL, "Create or update a wiki page."),
        (
            crate::library::SEARCH_TOOL,
            "Search the project or assistant library.",
        ),
        (
            crate::library::READ_TOOL,
            "Read a file from the project or assistant library.",
        ),
        (
            crate::shelf::SAVE_TOOL,
            "Keep a file in the assistant's library.",
        ),
        (
            crate::shelf::COPY_TOOL,
            "Copy a file from the assistant's library into the chat folder.",
        ),
        (
            crate::imageops::TRANSFORM_TOOL,
            "Resize, crop, rotate, flip, convert or annotate an image. Needs no model.",
        ),
        (
            crate::help::HELP_TOOL,
            "Search this guide for how Outrein works. Read only.",
        ),
    ];
    for (name, description) in extras {
        body.push_str(&format!("- `{name}`: {description}\n"));
    }
    for (name, description, _) in crate::gitops::describe()
        .into_iter()
        .chain(crate::computer::describe())
        .chain(crate::connect::describe())
    {
        body.push_str(&format!("- `{name}`: {description}\n"));
    }
    Section {
        id: "generated-tools".into(),
        title: "Tools in this version".into(),
        covers: user_visible_tools(),
        body: body.trim().to_string(),
    }
}

fn generated_settings() -> Section {
    let tabs = settings_tabs();
    let mut body = String::from("Settings tabs in this version, opened with ⌘, :\n\n");
    for (id, label) in &tabs {
        body.push_str(&format!("- {label} (`{id}`)\n"));
    }
    body.push_str(
        "\nThe Servers tab is named Servers & Search. Agent & Tools holds tool permissions.",
    );
    Section {
        id: "generated-settings".into(),
        title: "Settings tabs in this version".into(),
        covers: tabs.into_iter().map(|(_, label)| label).collect(),
        body,
    }
}

fn generated_shortcuts() -> Section {
    let shortcuts = menu_shortcuts();
    let mut body = String::from("Keyboard shortcuts from the menu bar of this version:\n\n");
    for (accel, label) in &shortcuts {
        body.push_str(&format!("- {accel}: {label}\n"));
    }
    Section {
        id: "generated-shortcuts".into(),
        title: "Keyboard shortcuts in this version".into(),
        covers: shortcuts.into_iter().map(|(accel, _)| accel).collect(),
        body,
    }
}

fn generated_backends() -> Section {
    let names = crate::backend::builtin_labels();
    let mut body = String::from("Model servers this version knows as built-in presets:\n\n");
    for name in &names {
        body.push_str(&format!("- {name}\n"));
    }
    body.push_str(
        "\nA custom OpenAI-compatible server can be added. OpenRouter is optional and hosted.",
    );
    Section {
        id: "generated-backends".into(),
        title: "Model servers in this version".into(),
        covers: names,
        body,
    }
}

fn generated_connectors() -> Section {
    let mut names = vec![
        "Calendar".to_string(),
        "Reminders".to_string(),
        "Contacts".to_string(),
    ];
    for app in crate::connect::web::WEB_APPS {
        names.push(app.name.to_string());
    }
    let mut body = String::from(
        "Connect apps in this version. Mac apps: Calendar, Reminders, Contacts. Signed-in web apps:\n\n",
    );
    for app in crate::connect::web::WEB_APPS {
        body.push_str(&format!("- {}\n", app.name));
    }
    body.push_str("\nEach stays off until you connect or sign in.");
    Section {
        id: "generated-connectors".into(),
        title: "Connectors in this version".into(),
        covers: names,
        body,
    }
}

/// User-visible tool names Settings can list, plus the help tool.
pub fn user_visible_tools() -> Vec<String> {
    let mut names: Vec<String> = crate::tools::specs()
        .into_iter()
        .map(|s| s.name.to_string())
        .collect();
    names.extend(
        [
            crate::subagent::DELEGATE_TOOL,
            crate::skills::LOAD_SKILL_TOOL,
            crate::websearch::WEB_SEARCH_TOOL,
            crate::imagegen::GENERATE_TOOL,
            crate::imagegen::EDIT_TOOL,
            crate::dreams::DREAM_TOOL,
            crate::recall::RECALL_TOOL,
            crate::memory::REMEMBER_TOOL,
            crate::imageops::TRANSFORM_TOOL,
            crate::help::HELP_TOOL,
        ]
        .into_iter()
        .map(str::to_string),
    );
    names.extend(crate::wiki::TOOLS.iter().map(|s| (*s).to_string()));
    names.extend(crate::library::TOOLS.iter().map(|s| (*s).to_string()));
    names.extend(crate::shelf::TOOLS.iter().map(|s| (*s).to_string()));
    names.extend(crate::gitops::TOOLS.iter().map(|s| (*s).to_string()));
    names.extend(crate::computer::TOOLS.iter().map(|s| (*s).to_string()));
    names.extend(crate::connect::TOOLS.iter().map(|s| (*s).to_string()));
    names.sort();
    names.dedup();
    names
}

/// Settings tab id and label, read from the Settings dialog source.
pub fn settings_tabs() -> Vec<(String, String)> {
    let mut tabs = Vec::new();
    for line in SETTINGS_TS.lines() {
        let line = line.trim();
        if !line.starts_with("{ id:") {
            continue;
        }
        let Some(id) = quoted_after(line, "id:") else {
            continue;
        };
        let label = quoted_after(line, "name:").or_else(|| quoted_after(line, "label:"));
        if let Some(label) = label {
            tabs.push((id, label));
        }
    }
    tabs
}

/// Menu-bar shortcut and item title, read from `menu.rs`.
pub fn menu_shortcuts() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut pending_label: Option<String> = None;
    let mut in_item = false;
    for line in MENU_RS.lines() {
        let trimmed = line.trim();
        if trimmed.contains("item(") {
            in_item = true;
        }
        if in_item && pending_label.is_none() {
            let quotes: Vec<&str> = trimmed.split('"').skip(1).step_by(2).collect();
            // First quoted string on an item line is usually the id; the next is the title.
            if quotes.len() >= 2 {
                pending_label = Some(quotes[1].to_string());
            } else if quotes.len() == 1 && !quotes[0].contains("Cmd") && !quotes[0].contains("Ctrl")
            {
                // Title may sit on the line after the id.
                if trimmed.contains(',') {
                    pending_label = Some(quotes[0].to_string());
                }
            }
        }
        if let Some(accel) = quoted_after(trimmed, "Some(")
            && (accel.contains("Cmd") || accel.contains("Ctrl") || accel.contains("Alt"))
        {
            let label = pending_label.clone().unwrap_or_else(|| accel.clone());
            out.push((accel, label));
            pending_label = None;
            in_item = false;
        }
        if trimmed.ends_with(")?;") || trimmed.ends_with(")?]") {
            in_item = false;
        }
    }
    out
}

fn quoted_after(line: &str, key: &str) -> Option<String> {
    let rest = line.split(key).nth(1)?;
    let start = rest.find('"')?;
    let rest = &rest[start + 1..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// True when every user-visible tool, setting, shortcut, backend and
/// connector is named in the guide.
#[cfg(test)]
pub fn drift_problems() -> Vec<String> {
    let text = sections()
        .iter()
        .map(|s| format!("{} {} {}", s.id, s.title, s.search_text()))
        .collect::<Vec<_>>()
        .join("\n")
        .to_lowercase();
    let mut problems = Vec::new();
    for name in user_visible_tools() {
        if !text.contains(&name.to_lowercase()) {
            problems.push(format!("tool `{name}` has no guide entry"));
        }
    }
    for (_, label) in settings_tabs() {
        if !text.contains(&label.to_lowercase()) {
            problems.push(format!("setting `{label}` has no guide entry"));
        }
    }
    for (accel, label) in menu_shortcuts() {
        if !text.contains(&accel.to_lowercase()) && !text.contains(&label.to_lowercase()) {
            problems.push(format!("shortcut `{accel}` ({label}) has no guide entry"));
        }
    }
    for name in crate::backend::builtin_labels() {
        if !text.contains(&name.to_lowercase()) {
            problems.push(format!("backend `{name}` has no guide entry"));
        }
    }
    for name in ["Calendar", "Reminders", "Contacts"] {
        if !text.contains(&name.to_lowercase()) {
            problems.push(format!("connector `{name}` has no guide entry"));
        }
    }
    for app in crate::connect::web::WEB_APPS {
        if !text.contains(&app.name.to_lowercase()) {
            problems.push(format!("connector `{}` has no guide entry", app.name));
        }
    }
    let banned = [
        "docs/plan-",
        "project-bootstrap",
        "docs/prd-",
        "verification-planning",
    ];
    for needle in banned {
        if text.contains(needle) {
            problems.push(format!("guide exposes internal docs ({needle})"));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_me_note_is_short_and_stable() {
        assert!(
            about_me_words() <= 250,
            "about-me note is {} words",
            about_me_words()
        );
        assert!(about_me_words() >= 80, "about-me note is too thin");
        assert_eq!(ABOUT_ME, ABOUT_ME);
        assert!(!ABOUT_ME.contains('\0'));
        let a = crate::agent::styled_system_prompt(None, false, 8192, false);
        let b = crate::agent::styled_system_prompt(None, false, 8192, false);
        assert!(a.contains(ABOUT_ME));
        assert_eq!(a, b);
        let short = crate::agent::styled_system_prompt(Some("/tmp/ws"), false, 4096, true);
        assert!(short.contains(ABOUT_ME));
        assert!(!ABOUT_ME.to_lowercase().contains("docs/plan-"));
    }

    #[test]
    fn handwritten_guide_covers_the_main_areas() {
        let ids: Vec<_> = sections().iter().map(|s| s.id.as_str()).collect();
        for id in [
            "what-is-outrein",
            "calendar",
            "talk",
            "not-supported",
            "help",
            "generated-tools",
            "generated-settings",
            "generated-shortcuts",
            "generated-backends",
            "generated-connectors",
        ] {
            assert!(ids.contains(&id), "missing section {id}");
        }
        assert!(sections().len() >= 20);
    }

    #[test]
    fn drift_check_finds_no_missing_guide_entry() {
        let problems = drift_problems();
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn settings_and_shortcuts_were_read_from_source() {
        let tabs = settings_tabs();
        assert!(tabs.iter().any(|(_, label)| label == "General"), "{tabs:?}");
        assert!(
            tabs.iter().any(|(_, label)| label.contains("Servers")),
            "{tabs:?}"
        );
        let shortcuts = menu_shortcuts();
        assert!(
            shortcuts
                .iter()
                .any(|(accel, _)| accel.contains("CmdOrCtrl+K")),
            "{shortcuts:?}"
        );
        assert!(
            shortcuts
                .iter()
                .any(|(accel, _)| accel.contains("CmdOrCtrl+,")),
            "{shortcuts:?}"
        );
    }
}
