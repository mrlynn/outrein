//! Chooses which outside tools a request gets.
//!
//! Every tool on offer is read by the model before it reads the question.
//! Three web apps can bring sixty tools and fill a small window by themselves,
//! and a small model picks worse from a long list. So once the tools of
//! connected apps, plugins and MCP servers are more than a model reads easily,
//! only those the request seems to need go along, with [`FIND_TOOLS`] to ask
//! for the rest. Outrein's own tools always go along.
//!
//! The choice is made by matching words, not by a model: it takes no time and
//! can be explained. A tool stays for the rest of the chat once it was chosen,
//! since a list that keeps changing makes a local model read the whole chat
//! again.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use serde_json::{Value, json};

pub const FIND_TOOLS: &str = "find_tools";

/// More outside tools than this are never on offer at once.
const MOST: usize = 12;
/// What one search adds.
const FOUND: usize = 5;
/// Tokens for outside tools: an eighth of the window, within these.
const TOKENS: (u32, u32) = (1_500, 8_000);

/// The outside tools chosen in each chat, oldest first.
static CHOSEN: LazyLock<Mutex<HashMap<String, Vec<String>>>> = LazyLock::new(Default::default);

fn name(def: &Value) -> &str {
    def["function"]["name"].as_str().unwrap_or("")
}

fn tokens(def: &Value) -> u32 {
    crate::context::estimate_tokens(&def.to_string())
}

/// Words that say the same thing, by their first.
const SAME: &[&[&str]] = &[
    &["task", "todo", "reminder"],
    &["issue", "ticket", "bug"],
    &["page", "doc", "document", "note", "wiki"],
    &["create", "add", "new", "write", "make"],
    &["update", "change", "edit", "move", "rename"],
    &["search", "find", "look"],
    &["comment", "reply"],
    &["user", "person", "people", "teammate", "assignee"],
    &["delete", "remove"],
    &["pull", "pr", "prs"],
    &["action", "workflow", "ci", "pipeline"],
    &["complete", "finish", "done", "close"],
    &["email", "mail", "gmail", "inbox"],
    &["file", "drive", "spreadsheet", "sheet", "slide", "pdf"],
];

const EMPTY: &[&str] = &[
    "the", "and", "for", "you", "your", "can", "with", "that", "this", "from", "what", "are",
    "was", "all", "any", "use", "not", "its", "has", "have", "will", "into", "when", "which",
    "please", "about", "them", "then", "should", "would", "could", "tool", "server", "mcp", "get",
];

fn words(text: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut before = ' ';
    let mut split = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_uppercase() && before.is_lowercase() {
            split.push(' ');
        }
        split.push(if c.is_alphanumeric() { c } else { ' ' });
        before = c;
    }
    for word in split.to_lowercase().split_whitespace() {
        let known = SAME.iter().any(|all| all.contains(&word));
        if (word.chars().count() < 3 && !known) || EMPTY.contains(&word) {
            continue;
        }
        let one = match word.strip_suffix('s') {
            Some(one) if one.len() > 2 && !one.ends_with('s') => one,
            _ => word,
        };
        let same = SAME.iter().find(|all| all.contains(&one));
        out.insert(same.map_or(one, |all| all[0]).to_string());
    }
    out
}

/// The tools `request` seems to be about, best first.
fn rank<'a>(tools: &[(&'a Value, &str)], request: &str) -> Vec<&'a Value> {
    let asked = words(request);
    let read: Vec<(HashSet<String>, HashSet<String>)> = tools
        .iter()
        .map(|(def, group)| {
            let start: String = def["function"]["description"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(300)
                .collect();
            (words(&format!("{group} {}", name(def))), words(&start))
        })
        .collect();
    // A word that most tools have says little about any of them.
    let rare = |word: &String| {
        let with = read
            .iter()
            .filter(|(own, about)| own.contains(word) || about.contains(word))
            .count();
        ((tools.len() + 1) as f64 / (with + 1) as f64).ln() + 0.1
    };
    let mut scored: Vec<(f64, usize)> = read
        .iter()
        .enumerate()
        .filter_map(|(i, (own, about))| {
            let named: f64 = asked.intersection(own).map(rare).sum();
            let told: Vec<f64> = asked.intersection(about).map(rare).collect();
            // One word in a description is chance.
            if named == 0.0 && told.len() < 2 {
                return None;
            }
            Some((3.0 * named + told.iter().sum::<f64>(), i))
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, i)| tools[i].0).collect()
}

/// The outside tools a turn left out, which the model can ask for.
pub struct Shelf {
    chat: String,
    room: u32,
    /// Each with the app or server it belongs to.
    left: Mutex<Vec<(Value, String)>>,
    found: Mutex<Vec<Value>>,
}

/// Leaves out the outside tools a request doesn't seem to need. `groups` names
/// the outside tools and whose they are; `used` are the tools this chat called
/// before. `None` when they all fit.
pub fn choose(
    chat: &str,
    defs: &mut Vec<Value>,
    groups: &HashMap<String, String>,
    request: &str,
    used: &HashSet<String>,
    window: u32,
) -> Option<Shelf> {
    let room = (window / 8).clamp(TOKENS.0, TOKENS.1);
    let (outside, own): (Vec<Value>, Vec<Value>) =
        defs.drain(..).partition(|d| groups.contains_key(name(d)));
    *defs = own;
    let total: u32 = outside.iter().map(tokens).sum();
    if outside.len() <= MOST && total <= room {
        defs.extend(outside);
        return None;
    }

    let mut chosen = CHOSEN.lock().unwrap();
    let before = chosen.entry(chat.to_string()).or_insert_with(|| {
        outside
            .iter()
            .map(|d| name(d).to_string())
            .filter(|n| used.contains(n))
            .collect()
    });
    let pairs: Vec<(&Value, &str)> = outside
        .iter()
        .map(|d| (d, groups[name(d)].as_str()))
        .collect();
    let ranked = rank(&pairs, request);
    // New matches first, so an old choice can't keep them out.
    let mut take: Vec<&Value> = Vec::new();
    let mut spent = 0;
    let stay = outside
        .iter()
        .filter(|d| before.iter().any(|n| n == name(d)));
    for def in ranked.into_iter().take(FOUND).chain(stay) {
        let cost = tokens(def);
        let there = take.iter().any(|t| name(t) == name(def));
        // The best match goes along even if it is long by itself.
        if there || take.len() >= MOST || (!take.is_empty() && spent + cost > room) {
            continue;
        }
        spent += cost;
        take.push(def);
    }
    let names: HashSet<String> = take.iter().map(|d| name(d).to_string()).collect();
    before.retain(|n| names.contains(n));
    for def in &take {
        if !before.iter().any(|n| n == name(def)) {
            before.push(name(def).to_string());
        }
    }
    drop(chosen);

    let (taken, left): (Vec<Value>, Vec<Value>) =
        outside.into_iter().partition(|d| names.contains(name(d)));
    // In a fixed order, so the same choice reads the same.
    defs.extend(taken);
    let left: Vec<(Value, String)> = left
        .into_iter()
        .map(|d| {
            let group = groups[name(&d)].clone();
            (d, group)
        })
        .collect();
    defs.push(find_def(&left));
    Some(Shelf {
        chat: chat.to_string(),
        room,
        left: Mutex::new(left),
        found: Mutex::new(Vec::new()),
    })
}

fn find_def(left: &[(Value, String)]) -> Value {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, group) in left {
        *count.entry(group).or_default() += 1;
    }
    let list: Vec<String> = count.iter().map(|(g, n)| format!("{g} ({n})")).collect();
    json!({
        "type": "function",
        "function": {
            "name": FIND_TOOLS,
            "description": format!(
                "Finds more tools. These have some that are not in your list: {}. Say what you want to do, and the tools that fit are added to your list for the next step. Use this before saying you can't do something with one of them.",
                list.join(", ")
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "need": { "type": "string", "description": "What you want to do, with the app's name, such as \"add a comment in Linear\"" }
                },
                "required": ["need"]
            }
        }
    })
}

impl Shelf {
    /// Answers a [`FIND_TOOLS`] call. What it finds joins with [`Self::take`].
    pub fn find(&self, args: &Value) -> (bool, String) {
        let need = args["need"].as_str().unwrap_or("").trim();
        if need.is_empty() {
            return (
                false,
                "Error: `need` is missing. Say what you want to do.".into(),
            );
        }
        let mut left = self.left.lock().unwrap();
        let pairs: Vec<(&Value, &str)> = left.iter().map(|(d, g)| (d, g.as_str())).collect();
        let mut names: Vec<String> = Vec::new();
        let mut spent = 0;
        for def in rank(&pairs, need).into_iter().take(FOUND) {
            let cost = tokens(def);
            if names.is_empty() || spent + cost <= self.room {
                spent += cost;
                names.push(name(def).to_string());
            }
        }
        if names.is_empty() {
            let all: Vec<&str> = left.iter().map(|(d, _)| name(d)).take(80).collect();
            return (
                true,
                format!(
                    "Nothing fits that. The tools not in your list are: {}. Call {FIND_TOOLS} again with the name of one to add it.",
                    all.join(", ")
                ),
            );
        }
        let mut lines = Vec::new();
        let mut found = self.found.lock().unwrap();
        for n in &names {
            if let Some(i) = left.iter().position(|(d, _)| name(d) == n) {
                let (def, _) = left.remove(i);
                let about = def["function"]["description"].as_str().unwrap_or("");
                let line = about.lines().next().unwrap_or("");
                let short: String = line.chars().take(160).collect();
                lines.push(format!("- {n}: {short}"));
                found.push(def);
            }
        }
        CHOSEN
            .lock()
            .unwrap()
            .entry(self.chat.clone())
            .or_default()
            .extend(names);
        (
            true,
            format!("Added to your tools. Call them now:\n{}", lines.join("\n")),
        )
    }

    /// The tools found since the last step.
    pub fn take(&self) -> Vec<Value> {
        std::mem::take(&mut self.found.lock().unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(name: &str, about: &str) -> Value {
        json!({ "type": "function", "function": {
            "name": name, "description": about, "parameters": { "type": "object" }
        }})
    }

    /// Two apps with ten tools each, and two of Outrein's own.
    fn tools() -> (Vec<Value>, HashMap<String, String>) {
        let mut defs = vec![def("read_file", "Reads a file"), def("grep", "Searches")];
        let mut groups = HashMap::new();
        for (app, things) in [
            ("Linear", ["issue", "project", "comment", "cycle", "label"]),
            ("Notion", ["page", "database", "view", "team", "meeting"]),
        ] {
            for thing in things {
                for verb in ["list", "create"] {
                    let name = format!("{app}__{verb}_{thing}");
                    defs.push(def(&name, &format!("{verb} a {thing} in the workspace")));
                    groups.insert(name, app.to_string());
                }
            }
        }
        (defs, groups)
    }

    fn names(defs: &[Value]) -> Vec<String> {
        defs.iter().map(|d| name(d).to_string()).collect()
    }

    fn pick(chat: &str, request: &str) -> (Vec<String>, Shelf) {
        let (mut defs, groups) = tools();
        let shelf = choose(chat, &mut defs, &groups, request, &HashSet::new(), 32_768).unwrap();
        (names(&defs), shelf)
    }

    #[test]
    fn a_few_tools_all_go_along() {
        let (mut defs, groups) = tools();
        defs.truncate(8);
        let before = defs.clone();
        let left = choose("few", &mut defs, &groups, "hi", &HashSet::new(), 32_768);
        assert!(left.is_none());
        assert_eq!(defs, before);
        // A small window can't take even these.
        for d in defs.iter_mut().skip(2) {
            d["function"]["description"] = json!("word ".repeat(400));
        }
        assert!(choose("few", &mut defs, &groups, "hi", &HashSet::new(), 8_192).is_some());
    }

    #[test]
    fn a_request_gets_the_tools_it_needs() {
        let (got, _) = pick("bug", "File a bug in Linear about the login page");
        assert_eq!(&got[..2], ["read_file", "grep"]);
        assert!(got.contains(&"Linear__create_issue".into()), "{got:?}");
        assert!(got.len() <= 2 + FOUND + 1, "{got:?}");
        assert_eq!(got.last().unwrap(), FIND_TOOLS);

        let (got, _) = pick("plain", "Why is my Rust build slow?");
        assert_eq!(got, ["read_file", "grep", FIND_TOOLS]);
    }

    #[test]
    fn a_choice_stays_for_the_rest_of_the_chat() {
        let (first, _) = pick("stay", "Show my Linear issues");
        let (next, _) = pick("stay", "Thanks, now shorten that");
        assert_eq!(first, next);
        let (more, _) = pick("stay", "Put it on a Notion page");
        assert!(more.contains(&"Linear__list_issue".into()));
        assert!(more.contains(&"Notion__create_page".into()), "{more:?}");
        let (all, _) = pick("stay", "Notion database view team meeting");
        assert!(all.len() <= 2 + MOST + 1, "{all:?}");
    }

    #[test]
    fn tools_a_chat_called_before_come_back() {
        let (mut defs, groups) = tools();
        let used = HashSet::from(["Notion__list_view".to_string()]);
        choose("back", &mut defs, &groups, "and now?", &used, 32_768);
        assert!(names(&defs).contains(&"Notion__list_view".into()));
    }

    #[test]
    fn the_model_can_ask_for_the_rest() {
        let (got, shelf) = pick("ask", "hello");
        assert_eq!(got.len(), 3);
        let (ok, says) = shelf.find(&json!({ "need": "reply to an issue in Linear" }));
        assert!(ok && says.contains("Linear__create_comment"), "{says}");
        let added = names(&shelf.take());
        assert!(added.contains(&"Linear__create_comment".into()));
        assert!(shelf.take().is_empty());
        // Found tools are there again next time.
        let (next, _) = pick("ask", "go on");
        assert!(next.contains(&"Linear__create_comment".into()));

        let (_, says) = shelf.find(&json!({ "need": "weather" }));
        assert!(says.contains("Notion__list_page"), "{says}");
        assert!(!shelf.find(&json!({})).0);
    }
}
