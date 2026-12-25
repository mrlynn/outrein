//! "Create me an assistant that plans our dinners", typed in any chat.
//!
//! A message that asks for an assistant is noticed here, by its words, so it
//! works with every model, with tools off, and without another tool for a
//! small model to read past on every turn. The model in use then does the
//! thinking in one structured reply: whether this really asks for an
//! assistant, what it could and couldn't do here, and its settings. What comes
//! back is checked, never trusted: names, voices and permissions are held to
//! the ones that exist, and it may change files, go online or run commands only
//! when the draft asks for that. See `docs/assistants-by-asking.md`.

use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use regex::Regex;
use rusqlite::Connection;
use serde_json::{Value, json};

use crate::AppState;
use crate::connect;
use crate::context::GenParams;
use crate::error::{AppError, AppResult};
use crate::ollama::ChatMessage;
use crate::profiles::{self, Profile};

/// How the step is named in the chat's history. No model is offered it.
pub const STEP: &str = "create_assistant";

/// A longer message is work to do, not a request for an assistant.
const MAX_REQUEST: usize = 6_000;
/// What the model hears of the chat so far, for "an assistant that does this".
const MAX_EARLIER: usize = 2_000;
const ANSWER_TOKENS: u32 = 900;

const MAX_JOB: usize = 2_000;
const MAX_LINE: usize = 90;
const MAX_NAME: usize = 24;
const MAX_POINTS: usize = 5;

/// `TONES` in `ui/assistants.ts`.
const TONES: &[&str] = &[
    "warm", "plain", "brief", "calm", "exact", "curious", "playful", "blunt",
];
/// `LOOKS` in `AssistantBird.tsx`.
const LOOKS: &[&str] = &["reader", "lens", "glasses", "garden"];
/// For an assistant the model gave no name, or one that is taken.
const SPARE_NAMES: &[&str] = &[
    "Finch", "Robin", "Lark", "Heron", "Jay", "Plover", "Martin", "Kestrel", "Linnet", "Swift",
];

/// The switches in the assistant's settings, with their tools: `ABILITIES` in
/// `ui/assistants.ts`. Every new assistant may read, as a blank one there may.
const READ: &[&str] = &[
    "read_file",
    "list_dir",
    "glob",
    "grep",
    "search_code",
    "library_search",
    "library_read",
    "wiki_search",
    "wiki_read",
    "load_skill",
    "git_status",
    "git_diff",
    "git_log",
    crate::shelf::SAVE_TOOL,
];
const CHANGE: &[&str] = &[
    "write_file",
    "search_replace",
    "git_commit",
    "wiki_write",
    "library_copy",
    "transform_image",
    "image_generate",
    "image_edit",
];
const ONLINE: &[&str] = &["web_search", "fetch_url"];
const COMMANDS: &[&str] = &["run_shell", "git_push", "open_pull_request"];

// ---------------------------------------------------------------------------
// Noticing the request

static ASK: LazyLock<Regex> = LazyLock::new(|| {
    // A verb, up to two words ("me", "for me"), an article, up to five words
    // that describe it, "assistant", and what follows.
    Regex::new(
        r"(?x)
        (?P<before>(?:[\w'’]+[\s,]+){0,3}?)
        \b(?P<verb>create|make|build|set\s+up|setup|add|design|generate|give|get|need|want|like|love)
        \s+(?:(?:me|us|for\s+me|for\s+us|to\s+have|to\s+create|to\s+make|to\s+build|to\s+add|to\s+set\s+up|yourself)\s+){0,2}
        (?:an?\ other|another|an?|some|my\s+own|our\s+own|new)\s+
        (?P<kind>(?:[\w'’/&+-]+,?\s+){0,5}?)
        assistants?\b
        (?P<after>[^\n]*)",
    )
    .unwrap()
});

/// What makes it something other than an assistant here: "an assistant app".
static FOLLOWS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^\s*(?:$|[.,:;!?()"“”'’–—-]|(?:that|who|whose|which|to|for|named|called|with|please|so|because|specialized|specialised|focused|focussed|dedicated|capable|here|in\s+outrein|and\s+(?:call|name))\b)"#,
    )
    .unwrap()
});

/// Whether a message asks for a new assistant. It leans towards no, and the
/// model has the last word: a wrong yes costs a moment, a wrong no only means
/// the message is answered as usual.
pub fn asks(message: &str) -> bool {
    let text = message.trim();
    if text.starts_with('/') || text.contains("```") || text.len() > MAX_REQUEST {
        return false;
    }
    let text = text.to_lowercase();
    ASK.captures_iter(&text).any(|c| {
        let part = |name: &str| c.name(name).map_or("", |m| m.as_str());
        // The words before the verb, back to the start of the sentence.
        let start = c.name("verb").map_or(0, |m| m.start());
        let sentence = text[..start].rsplit(['.', '!', '?', '\n', ';']).next();
        let before: Vec<&str> = sentence
            .unwrap_or_default()
            .split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’'))
            .filter(|w| !w.is_empty())
            .collect();
        let last = before.last().copied().unwrap_or_default();
        let has = |words: &[&str]| before.iter().any(|w| words.contains(w));
        if has(&[
            "how", "why", "don't", "don’t", "not", "never", "did", "didn't", "didn’t", "should",
            "write", "explain", "story",
        ]) {
            return false;
        }
        let wish = matches!(part("verb"), "need" | "want" | "like" | "love");
        let who = ["i", "we", "i'd", "i’d", "we'd", "we’d", "would", "really"];
        if wish && (!who.contains(&last) || has(&["do", "if"])) {
            return false;
        }
        // "When I create an assistant" tells, it doesn't ask.
        if !wish && matches!(last, "i" | "we" | "they" | "he" | "she" | "it") {
            let lets = before.iter().rev().nth(1).copied().unwrap_or_default();
            if !(last == "we" && matches!(lets, "can" | "could")) {
                return false;
            }
        }
        // "A picture of an assistant", "an app for an assistant".
        let kind_ok = !part("kind").split([' ', ',']).any(|w| {
            matches!(
                w,
                "of" | "for" | "about" | "with" | "to" | "from" | "where" | "that" | "the" | "and"
            )
        });
        kind_ok && FOLLOWS.is_match(part("after"))
    })
}

// ---------------------------------------------------------------------------
// What an assistant could do on this Mac, today

/// An app the person can connect, and the tools it brings.
struct Reach {
    name: &'static str,
    connected: bool,
    tools: Vec<String>,
}

/// What the draft is held to.
pub struct Here {
    apps: Vec<Reach>,
    /// A search provider is set up. Without one, only pages by address.
    search: bool,
    sees: bool,
    taken: Vec<String>,
}

impl Here {
    async fn now(state: &AppState, model: &str) -> AppResult<Self> {
        let sees = crate::vision::detect(state, model)
            .await
            .is_ok_and(|v| v.supported);
        let conn = state.db.lock().unwrap();
        let settings = connect::load(&conn)?;
        let mut apps: Vec<Reach> = connect::App::ALL
            .into_iter()
            .map(|app| Reach {
                name: app.name(),
                connected: settings.on(app),
                tools: connect::TOOLS
                    .iter()
                    .filter(|t| connect::App::of_tool(t) == app)
                    .map(|t| t.to_string())
                    .collect(),
            })
            .collect();
        for app in connect::web::view(&conn, &state.mcp)? {
            apps.push(Reach {
                name: app.name,
                connected: app.on,
                tools: vec![crate::mcp::exposed_name(app.name, "") + "*"],
            });
        }
        Ok(Self {
            apps,
            search: crate::websearch::load(&conn)?.ready(),
            sees,
            taken: profiles::list(&conn)?.into_iter().map(|p| p.name).collect(),
        })
    }

    fn app(&self, name: &str) -> Option<&Reach> {
        self.apps
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(name.trim()))
    }
}

fn schema(here: &Here) -> Value {
    let text = json!({ "type": "string" });
    let points = json!({ "type": "array", "items": { "type": "string" } });
    let apps: Vec<&str> = here.apps.iter().map(|a| a.name).collect();
    json!({
        "type": "object",
        "properties": {
            "wants": { "type": "string", "enum": ["assistant", "code", "text", "answer"] },
            "can": points,
            "cannot": { "type": "array", "items": {
                "type": "object",
                "properties": { "asked": text, "what": text },
                "required": ["asked", "what"]
            } },
            "abilities": { "type": "array", "items": { "type": "string", "enum": ["change", "online", "commands"] } },
            "apps": { "type": "array", "items": { "type": "string", "enum": apps } },
            "name": text,
            "tagline": text,
            "job": text,
            "greeting": text,
            "tone": { "type": "array", "items": { "type": "string", "enum": TONES } },
            "sample": text,
            "look": { "type": "string", "enum": LOOKS }
        },
        "required": ["wants", "can", "cannot", "abilities", "apps", "name", "tagline", "job", "greeting", "tone", "sample", "look"]
    })
}

fn clip(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max - 1).collect();
    let whole = cut
        .rsplit_once(char::is_whitespace)
        .map_or(&*cut, |(a, _)| a);
    format!("{}…", whole.trim_end_matches([',', '.', ';', ' ']))
}

fn prompt(request: &str, earlier: &str, here: &Here) -> String {
    let online = if here.search {
        "search the web and open web pages"
    } else {
        "open a web page when it has the address (web search isn't set up)"
    };
    let apps = here
        .apps
        .iter()
        .map(|a| {
            let now = if a.connected {
                ""
            } else {
                " (not connected yet)"
            };
            format!("{}{now}", a.name)
        })
        .collect::<Vec<_>>()
        .join(", ");
    let sees = if here.sees {
        ""
    } else {
        ", or look at pictures"
    };
    let taken = here
        .taken
        .iter()
        .map(String::as_str)
        .chain(["Pip"])
        .collect::<Vec<_>>()
        .join(", ");
    let earlier = if earlier.is_empty() {
        String::new()
    } else {
        format!(
            "\n\nWhat was said before it, in case the request points back to it:\n<earlier>\n{earlier}\n</earlier>"
        )
    };
    format!(
        "Someone using Outrein, a Mac app for chatting with AI models, asked for a new assistant. \
Decide what is possible and draft its settings. You are the model that will run it.\n\n\
<request>\n{request}\n</request>{earlier}\n\n\
An assistant here is a saved set of instructions with a name and a voice. The person writes to it in a chat and it answers. \
Every assistant can write, plan, explain and talk things through, and can read files the person gives it.\n\n\
It can also be allowed to:\n\
- \"change\": write and edit files on the Mac\n\
- \"online\": {online}\n\
- \"commands\": run commands in a terminal, for code and technical work\n\
- use these apps: {apps}\n\n\
It works when the person writes to it, and only then. So it can't start by itself at a set time, watch for something, or send alerts. \
It can't send messages, call, pay or book, or use an app that isn't listed above{sees}. \
Planning, making lists, writing drafts and looking at what the person gives it are all fine.\n\n\
Reply with one JSON object:\n\
- wants: \"assistant\" when they want one of these assistants. \"code\" when they want a program or app written, \"text\" when they want a text about assistants, \"answer\" when they only have a question.\n\
- can: 2 to 4 things from the request it will do when asked, each a short phrase that starts with a verb. Leave it empty only if every part of the request is something it can't do.\n\
- cannot: what the request asks for that it can't do. In each, \"asked\" is the exact words copied from the request, and \"what\" finishes the sentence \"It can't ...\", like \"send emails\". Usually empty: leave out limits the request doesn't touch.\n\
- abilities: only what the job can't be done without. Most jobs need none.\n\
- apps: only apps the request needs.\n\
- name: the name they gave it. If they gave none, one short first name, like a pet or a person has, not a description. Not one of these: {taken}.\n\
- tagline: what it is for, in at most 8 words.\n\
- job: its instructions, written to it as \"You ...\", in 3 to 6 short sentences: what it does, how, what it gives back, and what it asks when something is missing. Keep every detail of the request. Don't make up facts about the person, and leave out what it can't do.\n\
- greeting: a short question it opens with.\n\
- tone: one or two words for how it sounds.\n\
- sample: one sentence it might really say while doing this job.\n\
- look: the bird that suits it: reader (words), lens (checking), glasses (finding out), garden (looking after things)."
    )
}

// ---------------------------------------------------------------------------
// The draft, checked

/// What the model made of the request.
#[derive(Debug)]
pub struct Draft {
    pub profile: Profile,
    can: Vec<String>,
    cannot: Vec<String>,
    /// What the person has to do before all of it works.
    first: Vec<String>,
}

#[derive(Debug)]
enum Read {
    /// It asked for something else after all.
    Other,
    /// All of it is out of reach.
    No(Vec<String>),
    Yes(Box<Draft>),
}

/// Words for a time or an event the assistant would have to start on.
static BY_ITSELF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:(?:every|each)\s+(?:single\s+)?(?:morning|evening|night|day|hour|week|month|minute|monday|tuesday|wednesday|thursday|friday|saturday|sunday)|(?:at|by)\s+\d{1,2}(?::\d\d)?\s*(?:am|pm)|automatically|notif(?:y|ies)|alerts?\s+me|reminds?\s+me|24/7|in the background)\b",
    )
    .unwrap()
});

/// Words for a set time, which the assistant's Schedule tab can give it.
static AT_TIMES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:(?:every|each)\s+(?:single\s+)?(?:morning|evening|night|day|hour|week|monday|tuesday|wednesday|thursday|friday|saturday|sunday)|(?:at|by)\s+\d{1,2}(?::\d\d)?\s*(?:am|pm))\b",
    )
    .unwrap()
});

/// A limit the model names that a schedule lifts: "start by itself at 7".
static NEEDS_A_START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:starts?|runs?|works?)\b.*\b(?:by itself|on its own|automatically|every|each|at)\b|\bschedul|\bset times?\b").unwrap()
});

/// "Writes a monthly report file": a job that can't be done without changing files.
static WRITES_FILES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:writ|sav|creat|edit|updat|renam|mov|sort|organi[sz])(?:e|es|ing|s)?\s+(?:[\w'’-]+\s+){0,5}?(?:files?|folders?|csvs?|spreadsheets?)\b",
    )
    .unwrap()
});

fn line(value: &Value, key: &str, max: usize) -> Option<String> {
    let text = value[key].as_str()?.split_whitespace().collect::<Vec<_>>();
    let text = text.join(" ");
    let text = text.trim_matches(['"', '“', '”', ' ']);
    (!text.is_empty()).then(|| clip(text, max))
}

fn words<'a>(value: &'a Value, key: &str) -> Vec<&'a str> {
    let all = value[key].as_array();
    all.into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn points(value: &Value, key: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in words(value, key) {
        let item = item.split_whitespace().collect::<Vec<_>>().join(" ");
        let item = item.trim_start_matches(['-', '*', '•', ' ']);
        let item = clip(item.trim_end_matches('.'), 140);
        if !item.is_empty() && !out.contains(&item) {
            out.push(item);
        }
    }
    out.truncate(MAX_POINTS);
    out
}

fn plain(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

/// What it can't do of what was asked. A small model likes to list every limit
/// there is, so one that doesn't quote the request is dropped.
fn missing(value: &Value, request: &str) -> Vec<String> {
    let request = format!(" {} ", plain(request).join(" "));
    let all = value["cannot"].as_array().into_iter().flatten();
    let quoted: Vec<Value> = all
        .filter(|item| {
            let asked = plain(item["asked"].as_str().unwrap_or_default()).join(" ");
            !asked.is_empty() && request.contains(&format!(" {asked} "))
        })
        .map(|item| item["what"].clone())
        .collect();
    points(&json!({ "cannot": quoted }), "cannot")
}

/// A name nobody has yet. One the person chose keeps its word: "Wren 2".
fn free_name(wanted: Option<String>, request: &str, taken: &[String]) -> String {
    let used = |name: &str| {
        name.eq_ignore_ascii_case("pip") || taken.iter().any(|t| t.eq_ignore_ascii_case(name))
    };
    if let Some(name) = wanted {
        if !used(&name) {
            return name;
        }
        if request.to_lowercase().contains(&name.to_lowercase()) {
            let next = (2..).map(|n| format!("{name} {n}")).find(|n| !used(n));
            return next.unwrap_or(name);
        }
    }
    let spare = SPARE_NAMES.iter().find(|n| !used(n));
    match spare {
        Some(name) => name.to_string(),
        None => (2..)
            .map(|n| format!("Assistant {n}"))
            .find(|n| !used(n))
            .unwrap_or_default(),
    }
}

fn read(reply: &str, request: &str, here: &Here) -> Option<Read> {
    let v = crate::llmjson::extract(reply, &["job", "wants"])?;
    if matches!(v["wants"].as_str(), Some("code" | "text" | "answer")) {
        return Some(Read::Other);
    }
    let mut cannot = missing(&v, request);
    let at_times = AT_TIMES.is_match(request);
    if at_times {
        cannot.retain(|c| !NEEDS_A_START.is_match(c));
    }
    // Refusing takes two answers that agree. Asked for a verdict of its own, a
    // small model said no to planning dinners.
    if points(&v, "can").is_empty() && !cannot.is_empty() {
        return Some(Read::No(cannot));
    }
    let job = v["job"].as_str().map(str::trim).filter(|j| !j.is_empty())?;
    // A small model can miss that nothing here starts by itself.
    if cannot.is_empty() && !at_times && BY_ITSELF.is_match(request) {
        cannot.push("start by itself or send you alerts. It works when you write to it".into());
    }

    let mut abilities = words(&v, "abilities");
    // The 4B starter left this out for a report it was asked to write to a file.
    if WRITES_FILES.is_match(request) {
        abilities.push("change");
    }
    let has = |a: &str| abilities.contains(&a);
    let mut tools: Vec<String> = READ.iter().map(|t| t.to_string()).collect();
    for (ability, more) in [
        ("change", CHANGE),
        ("online", ONLINE),
        ("commands", COMMANDS),
    ] {
        if has(ability) {
            tools.extend(more.iter().map(|t| t.to_string()));
        }
    }
    let mut first = Vec::new();
    if at_times {
        first.push(
            "Open **Edit › Schedule** and give it its days and times. Until then it works when you write to it."
                .into(),
        );
    }
    let mut apps = Vec::new();
    for app in words(&v, "apps").into_iter().filter_map(|a| here.app(a)) {
        if apps.contains(&app.name) {
            continue;
        }
        apps.push(app.name);
        tools.extend(app.tools.iter().cloned());
        if !app.connected {
            first.push(format!(
                "Connect {} on the **Connect apps** page.",
                app.name
            ));
        }
    }
    if has("online") && !here.search {
        first.push(
            "Set up web search in **Settings › Web search**. Until then it can only open pages you give it the address of."
                .into(),
        );
    }

    let mut tone: Vec<String> = Vec::new();
    for t in words(&v, "tone") {
        if TONES.contains(&t) && !tone.iter().any(|have| have == t) && tone.len() < 2 {
            tone.push(t.into());
        }
    }
    let look = v["look"].as_str().filter(|l| LOOKS.contains(l));
    let profile = Profile {
        id: String::new(),
        name: free_name(line(&v, "name", MAX_NAME), request, &here.taken),
        system_prompt: clip(job, MAX_JOB),
        // It answers with whichever model is in use, like a new one in the sheet.
        model: None,
        fast_model: None,
        heavy_model: None,
        verify_command: None,
        verify_max_retries: Some(2),
        // An edit it can make is shown first, unless the person says otherwise.
        review_edits: has("change"),
        plan_first: false,
        use_tools: true,
        allowed_tools: Some(tools),
        icon: None,
        tagline: line(&v, "tagline", MAX_LINE).map(|t| t.trim_end_matches('.').into()),
        look: Some(look.unwrap_or("reader").into()),
        greeting: line(&v, "greeting", MAX_LINE),
        tone,
        sample: line(&v, "sample", 200),
        kit: None,
    };
    Some(Read::Yes(Box::new(Draft {
        profile,
        can: points(&v, "can"),
        cannot,
        first,
    })))
}

fn bullets(items: &[String]) -> String {
    items
        .iter()
        .map(|i| {
            let mut c = i.chars();
            let start = c.next().map(|f| f.to_uppercase().to_string());
            format!("- {}{}\n", start.unwrap_or_default(), c.as_str())
        })
        .collect()
}

impl Draft {
    fn allowed(&self) -> String {
        let may = |tool: &str| self.profile.allows(tool);
        let mut out = vec!["read files you give it"];
        if may("write_file") {
            out.push("change files, showing you each edit first");
        }
        if may("fetch_url") {
            out.push("go online");
        }
        if may("run_shell") {
            out.push("run commands");
        }
        match out.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => out.concat(),
        }
    }

    /// What the person reads once it is made.
    fn told(&self) -> String {
        let name = &self.profile.name;
        let mut out = format!("**{name}** is ready.");
        if !self.can.is_empty() {
            out += &format!(" {name} can:\n\n{}", bullets(&self.can));
        }
        if !self.cannot.is_empty() {
            out += &format!("\nWhat {name} can't do:\n\n{}", bullets(&self.cannot));
        }
        if !self.first.is_empty() {
            out += &format!("\nTo get all of it working:\n\n{}", bullets(&self.first));
        }
        out.trim_end().to_string() + &format!("\n\n{name} may {}.", self.allowed())
    }
}

/// What came of a message that asks for an assistant.
#[derive(Debug)]
pub struct Made {
    /// The new assistant. Without one it wasn't possible, or the draft failed.
    pub profile: Option<Profile>,
    /// The answer to the person.
    pub answer: String,
    /// What the model reads about this step later in the chat.
    pub note: String,
}

/// Says that the list of assistants changed, for windows showing it.
static CHANGED: AtomicBool = AtomicBool::new(false);

pub fn take_changed() -> bool {
    CHANGED.swap(false, Ordering::SeqCst)
}

async fn ask(
    state: &AppState,
    model: &str,
    messages: &[ChatMessage],
    format: Value,
    cancel: &AtomicBool,
    cost: &mut Option<f64>,
) -> AppResult<String> {
    let (client, name) = state.client_for(model)?;
    let budget = crate::llmjson::budget(ANSWER_TOKENS);
    let mut params = GenParams {
        temperature: Some(0.4),
        think: Some(false),
        num_predict: Some(budget),
        max_tokens: budget,
        num_ctx: crate::effective_prefs(state, model).await?.num_ctx,
        logprobs: false,
        format: Some(format),
        ..GenParams::default()
    };
    loop {
        let mut text = String::new();
        let done = client
            .chat_stream(&name, messages, None, &params, cancel, |chunk| {
                if let Some(m) = chunk.message {
                    text.push_str(&m.content);
                }
                if let Some(more) = chunk.cost {
                    *cost = Some(cost.unwrap_or(0.0) + more);
                }
                Ok(())
            })
            .await;
        if cancel.load(Ordering::SeqCst) {
            return Err(AppError::Other("cancelled".into()));
        }
        match done {
            Ok(()) => return Ok(text),
            // A server that refuses structured output still gets asked.
            Err(_) if params.format.is_some() => params.format = None,
            Err(e) => return Err(e),
        }
    }
}

/// The last things said in a chat, newest last, for a request that points back.
pub fn earlier<'a>(messages: impl DoubleEndedIterator<Item = (&'a str, &'a str)>) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut room = MAX_EARLIER;
    for (role, text) in messages.rev() {
        let text = crate::think::strip(text);
        if !matches!(role, "user" | "assistant") || text.trim().is_empty() {
            continue;
        }
        let who = if role == "user" { "Person" } else { "You" };
        let said = format!("{who}: {}", clip(&text, 600));
        let long = said.chars().count();
        if long > room {
            break;
        }
        room -= long;
        out.push(said);
    }
    out.reverse();
    out.join("\n")
}

/// Has the model work out the assistant `request` asks for, and saves it.
/// `None` when the request turned out to be about something else.
pub async fn make(
    state: &AppState,
    model: &str,
    request: &str,
    earlier: &str,
    cancel: &AtomicBool,
    cost: &mut Option<f64>,
) -> AppResult<Option<Made>> {
    let here = Here::now(state, model).await?;
    let mut messages = vec![ChatMessage::text("user", prompt(request, earlier, &here))];
    let reply = ask(state, model, &messages, schema(&here), cancel, cost).await?;
    let mut found = read(&reply, request, &here);
    if found.is_none() {
        let said = crate::llmjson::strip_reasoning(&reply);
        messages.push(ChatMessage::text("assistant", clip(&said, 4_000)));
        messages.push(ChatMessage::text(
            "user",
            crate::llmjson::repair_prompt(
                r#"{"wants":"assistant","can":["Plan a week of dinners"],"cannot":[],"abilities":[],"apps":[],"name":"Olive","tagline":"Plans dinners for the week","job":"You plan dinners. ...","greeting":"What do you feel like eating?","tone":["warm"],"sample":"Soup on Monday uses up the leeks.","look":"garden"}"#,
            ),
        ));
        let again = ask(state, model, &messages, schema(&here), cancel, cost).await?;
        found = read(&again, request, &here);
    }
    Ok(match found {
        Some(Read::Other) => None,
        Some(Read::Yes(draft)) => Some(save(&state.db.lock().unwrap(), *draft)?),
        Some(Read::No(cannot)) => Some(Made {
            profile: None,
            answer: format!(
                "I haven't made this one, because an assistant here can't do what it needs:\n\n{}\nAn assistant works when you write to it, on this Mac and in the apps you connect. If part of this would still help, tell me which and I'll make that.",
                bullets(&cannot)
            ),
            note: format!("No assistant was made. It can't: {}.", cannot.join("; ")),
        }),
        None => Some(Made {
            profile: None,
            answer: "I couldn't work out the settings for this assistant with the model in use. Try again, pick a larger model, or fill them in yourself with **New assistant**.".into(),
            note: "No assistant was made: the settings could not be read.".into(),
        }),
    })
}

fn save(conn: &Connection, mut draft: Draft) -> AppResult<Made> {
    draft.profile = profiles::save(conn, draft.profile)?;
    CHANGED.store(true, Ordering::SeqCst);
    let p = &draft.profile;
    Ok(Made {
        answer: draft.told(),
        // The window finds the assistant by this id (`madeAssistant` in ui/made.ts).
        note: format!(
            "Made the assistant {} [{}]. The person can talk to it or change it with the buttons under the answer. You can't change it.",
            p.name, p.id
        ),
        profile: Some(draft.profile),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn notices_who_asks_for_an_assistant() {
        for yes in [
            "please create me an assistant that will plan our dinners",
            "Create an assistant to proofread my emails.",
            "Can you make me a new assistant?",
            "make a travel-planning assistant named Marco that knows we have two kids",
            "I'd like an assistant for my garden",
            "I want an assistant who quizzes me on Spanish verbs",
            "I need a patient math tutor assistant for my son",
            "Hey Pip, could you set up an assistant that reviews contracts?",
            "Let's build an assistant that writes release notes",
            "Can we create an assistant that keeps a reading list?",
            "Do this for me every time: create me an assistant that does what we just did",
            "Make another assistant, but for lunch",
            "This is great. Give me an assistant that does this",
        ] {
            assert!(asks(yes), "{yes}");
        }
        for no in [
            "How do I create an assistant that plans dinners?",
            "Don't create an assistant for this",
            "Build me an AI assistant app in React",
            "Create an assistant in Python code, using the OpenAI API",
            "Create an assistant role message for the OpenAI API",
            "Write a job ad for an assistant that can type",
            "Draw me a picture of an assistant to a wizard",
            "Create a picture of an assistant to a wizard",
            "Make the assistant shorter",
            "make my assistant blunter",
            "Do I need an assistant for this?",
            "When I make an assistant that searches, it stops",
            "I have an assistant that keeps crashing",
            "Did you create an assistant for me?",
            "I want to hire a personal assistant",
            "Add an assistant manager to the org chart",
            "/create an assistant that sings",
            "What is the capital of France?",
        ] {
            assert!(!asks(no), "{no}");
        }
    }

    fn here() -> Here {
        Here {
            apps: vec![
                Reach {
                    name: "Calendar",
                    connected: true,
                    tools: vec!["calendar_read".into()],
                },
                Reach {
                    name: "Google Drive",
                    connected: false,
                    tools: vec!["Google_Drive__*".into()],
                },
            ],
            search: false,
            sees: false,
            taken: vec!["Wren".into(), "Finch".into()],
        }
    }

    fn drafted(change: Value, request: &str) -> Draft {
        let mut v = json!({
            "wants": "assistant", "can": ["plan a week of dinners."], "cannot": [],
            "abilities": [], "apps": [], "name": "Olive",
            "tagline": "Plans dinners.", "job": "You plan dinners.", "greeting": "Hungry?",
            "tone": ["warm"], "sample": "Soup on Monday.", "look": "garden"
        });
        for (key, value) in change.as_object().unwrap() {
            v[key] = value.clone();
        }
        match read(&v.to_string(), request, &here()) {
            Some(Read::Yes(draft)) => *draft,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_plain_job_gets_no_more_than_reading() {
        let d = drafted(json!({}), "plan dinners");
        let p = &d.profile;
        assert_eq!((p.name.as_str(), p.model.as_deref()), ("Olive", None));
        assert_eq!(p.tagline.as_deref(), Some("Plans dinners"));
        assert!(p.allows("read_file") && p.allows(crate::shelf::SAVE_TOOL));
        for tool in ["write_file", "run_shell", "fetch_url", "calendar_read"] {
            assert!(!p.allows(tool), "{tool}");
        }
        let told = d.told();
        assert!(told.contains("Olive can:\n\n- Plan a week of dinners\n"));
        assert!(!told.contains("can't"));
        assert!(told.ends_with("Olive may read files you give it."));
    }

    #[test]
    fn what_it_may_do_follows_the_draft_and_what_is_set_up() {
        let d = drafted(
            json!({
                "abilities": ["online", "change", "everything"],
                "apps": ["calendar", "Google Drive", "Slack", "Calendar"],
                "tone": ["warm", "furious", "brief", "calm"], "look": "dragon"
            }),
            "look things up",
        );
        let p = &d.profile;
        assert!(p.allows("web_search") && p.allows("write_file") && p.review_edits);
        assert!(p.allows("calendar_read") && p.allows("Google_Drive__search_files"));
        assert!(!p.allows("run_shell"));
        assert_eq!(p.tone, ["warm", "brief"]);
        assert_eq!(p.look.as_deref(), Some("reader"));
        assert_eq!(d.first.len(), 2);
        assert!(d.first[0].contains("Google Drive") && d.first[1].contains("web search"));
    }

    #[test]
    fn a_job_that_writes_files_may_write_them() {
        for (request, may) in [
            (
                "reads my statements and writes a monthly spending report file",
                true,
            ),
            ("organizes my downloads folder", true),
            ("goes through my CSV files and explains them", false),
            ("writes birthday poems", false),
        ] {
            let p = drafted(json!({}), request).profile;
            assert_eq!(
                (p.allows("write_file"), p.review_edits),
                (may, may),
                "{request}"
            );
        }
    }

    #[test]
    fn a_schedule_the_model_missed_is_still_told() {
        let d = drafted(json!({}), "plan dinners, and alert me about sales");
        assert!(d.told().contains("- Start by itself"));
        // Set times are what the Schedule tab is for.
        let said =
            json!({"cannot": [{"asked": "every sunday", "what": "start by itself every Sunday"}]});
        for draft in [json!({}), said] {
            let d = drafted(draft, "make a dinner plan every Sunday");
            assert!(d.cannot.is_empty());
            assert!(d.told().contains("Edit › Schedule"));
        }
        let said = json!({"cannot": [
            {"asked": "every sunday", "what": "email you on Sundays"},
            {"asked": "book a table", "what": "book tables"},
            {"asked": "", "what": "phone"}
        ]});
        assert_eq!(
            drafted(said, "a plan, every Sunday!").cannot,
            ["email you on Sundays"]
        );
        assert!(drafted(json!({}), "plan each meal").cannot.is_empty());
    }

    #[test]
    fn names_are_never_shared() {
        let name =
            |wanted: &str, request: &str| drafted(json!({ "name": wanted }), request).profile.name;
        assert_eq!(name("Wren", "an assistant"), "Robin");
        assert_eq!(name("pip", "an assistant"), "Robin");
        assert_eq!(name("Wren", "an assistant called wren"), "Wren 2");
        assert_eq!(name(" ", "an assistant"), "Robin");
    }

    #[test]
    fn other_wishes_refusals_and_noise() {
        let of = |reply: &str| read(reply, "phones people", &here());
        assert!(matches!(
            of(r#"{"wants": "code", "job": ""}"#),
            Some(Read::Other)
        ));
        let no = r#"{"wants": "assistant", "can": [], "cannot": [{"asked": "phones people", "what": "call people"}], "job": "You call."}"#;
        assert!(matches!(of(no), Some(Read::No(cannot)) if cannot == ["call people"]));
        assert!(of("Sure! I'd love to.").is_none());
        assert!(of(r#"{"wants": "assistant", "job": " "}"#).is_none());
    }

    #[test]
    fn a_saved_one_can_be_found_from_the_note() {
        let conn = db::open_in_memory().unwrap();
        let made = save(&conn, drafted(json!({}), "x")).unwrap();
        let p = made.profile.unwrap();
        assert_eq!(profiles::get(&conn, &p.id).unwrap().unwrap(), p);
        assert!(made.note.contains(&format!("[{}]", p.id)));
    }

    #[test]
    fn the_chat_so_far_is_kept_short() {
        let long = "word ".repeat(400);
        let said = [("user", "first"), ("tool", "secret"), ("assistant", &*long)];
        let out = earlier(said.into_iter());
        assert!(out.starts_with("Person: first\nYou: word"));
        assert!(out.len() < 700 && !out.contains("secret"));
    }

    /// Prints what a real model makes of a few requests:
    /// `OUTREIN_MAKER_URL=http://127.0.0.1:8080/v1 cargo test maker::tests::real -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs a model server"]
    async fn real() {
        let url = std::env::var("OUTREIN_MAKER_URL").expect("OUTREIN_MAKER_URL");
        let only = std::env::var("OUTREIN_MAKER_ASK").ok();
        let asks: Vec<&str> = match &only {
            Some(ask) => vec![ask],
            None => vec![
                "Please create me an assistant that plans our dinners for the week. We're two adults and a toddler, no shellfish, and I want a shopping list.",
                "Create an assistant that watches the news on local AI and emails me a summary every morning at 7",
                "Make me an assistant called Ledger that goes through my bank statement CSVs and writes a monthly spending report file",
                "Create an assistant that phones restaurants and books me a table",
            ],
        };
        for ask in asks {
            assert!(super::asks(ask) || only.is_some());
            let state = crate::agent::tests::state_for("http://127.0.0.1:1");
            let server = json!([{ "id": "real", "name": "Real", "kind": "openai", "baseUrl": url, "enabled": true }]);
            crate::backend::save(
                &state.db.lock().unwrap(),
                &serde_json::from_value::<Vec<_>>(server).unwrap(),
            )
            .unwrap();
            let started = std::time::Instant::now();
            let stop = AtomicBool::new(false);
            let made = make(&state, "real::m", ask, "", &stop, &mut None)
                .await
                .unwrap();
            println!("\n=== {ask}  ({:.0?})", started.elapsed());
            match made {
                None => println!("(something else)"),
                Some(m) => println!("{}", m.answer),
            }
        }
    }
}
