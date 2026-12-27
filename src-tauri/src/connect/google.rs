//! Gmail and Google Drive, through the MCP servers Google runs for them.
//!
//! Three things set them apart from the other web apps ([`super::web`]):
//!
//! - Google doesn't let an app register itself. Outrein is registered there
//!   once, as a desktop app. The person signs in with their browser as usual.
//! - Google describes its tools at a length that fills a small model's window:
//!   one search takes 2,000 tokens. [`Slim`] keeps the tools and values that
//!   matter and says them in a line.
//! - An email is named by an id, which tells the person nothing. The card looks
//!   up what the id stands for. Google may ask the person once more by itself.

use rmcp::model::{CallToolRequestParams, InputRequiredResult};
use serde_json::{Map, Value, json};

use super::{Ask, Detail, detail};
use crate::mcp::{McpManager, McpTool};

/// An app Outrein is registered with by hand.
pub struct Known {
    /// Who Outrein is there. Public by design.
    pub client_id: &'static str,
    /// Google wants one. It is in every copy of the app, so it guards nothing.
    /// Empty in a copy that was built without it, which can't sign in.
    pub secret: &'static str,
    /// Asked for, and all needed.
    pub scopes: &'static [&'static str],
}

/// Outrein at Google, for Gmail and Drive.
const CLIENT_ID: &str = "410687536709-1apkuafm48upagkl1mvnth0rmbr3tn00.apps.googleusercontent.com";

/// See `google_secret` in build.rs.
const SECRET: &str = env!("OUTREIN_GOOGLE_SECRET");

/// Reads, drafts, sends, labels and moves to the trash. Can't delete for good.
pub const GMAIL: Known = Known {
    client_id: CLIENT_ID,
    secret: SECRET,
    scopes: &["https://www.googleapis.com/auth/gmail.modify"],
};

/// Reads everything, and changes only files Outrein made.
pub const DRIVE: Known = Known {
    client_id: CLIENT_ID,
    secret: SECRET,
    scopes: &[
        "https://www.googleapis.com/auth/drive.readonly",
        "https://www.googleapis.com/auth/drive.file",
    ],
};

/// A tool as the model gets it. Everything else the app offers is left out.
pub struct Slim {
    name: &'static str,
    about: &'static str,
    /// The values the model may give, and what they mean.
    takes: &'static [(&'static str, &'static str)],
    needs: &'static [&'static str],
    /// Sent along each time, unless the model gave its own. A JSON object.
    adds: &'static str,
}

const TO: (&str, &str) = ("to", "Email addresses.");
const CC: (&str, &str) = ("cc", "Email addresses.");
const BCC: (&str, &str) = ("bcc", "Email addresses.");
const BODY: (&str, &str) = ("body", "Plain text, no Markdown.");
const THREAD: (&str, &str) = ("threadId", "From search_threads.");
const MESSAGE: (&str, &str) = ("messageId", "From search_threads or get_thread.");
const PAGE: (&str, &str) = ("pageToken", "nextPageToken of the answer before, for more.");

pub const GMAIL_TOOLS: &[Slim] = &[
    Slim {
        name: "search_threads",
        about: "Search email in Gmail, or list the inbox. Gives one line for each thread: its id, date, sender, subject and first words. Use get_thread to read one.",
        takes: &[
            (
                "query",
                "Gmail search words, such as `in:inbox is:unread`, `from:ann newer_than:7d`, `subject:invoice has:attachment`, `after:2026/02/01`.",
            ),
            ("pageSize", "How many, 50 at most. Usually 10."),
            PAGE,
        ],
        needs: &["query"],
        adds: r#"{"pageSize":10}"#,
    },
    Slim {
        name: "get_thread",
        about: "Read an email thread in Gmail, newest email first.",
        takes: &[THREAD],
        needs: &["threadId"],
        adds: "{}",
    },
    Slim {
        name: "get_message",
        about: "Read one email in Gmail in full.",
        takes: &[MESSAGE],
        needs: &["messageId"],
        adds: "{}",
    },
    Slim {
        name: "list_labels",
        about: "List the labels in Gmail with their ids.",
        takes: &[],
        needs: &[],
        adds: "{}",
    },
    Slim {
        name: "create_draft",
        about: "Write a draft email in Gmail, for the user to send. Sends nothing.",
        takes: &[
            TO,
            CC,
            BCC,
            ("subject", "The subject line."),
            BODY,
            ("replyToMessageId", "The email this answers, if any."),
        ],
        needs: &["body"],
        adds: "{}",
    },
    Slim {
        name: "send_message",
        about: "Send a new email with Gmail. To answer an email, use reply.",
        takes: &[TO, CC, BCC, ("subject", "The subject line."), BODY],
        needs: &["to", "subject", "body"],
        adds: "{}",
    },
    Slim {
        name: "reply",
        about: "Send an answer to an email with Gmail.",
        takes: &[
            MESSAGE,
            BODY,
            ("replyAll", "true to answer everyone on the email."),
            ("to", "Only to answer someone other than the sender."),
            CC,
            BCC,
        ],
        needs: &["messageId", "body"],
        adds: "{}",
    },
    Slim {
        name: "forward",
        about: "Forward an email, with its attachments, with Gmail.",
        takes: &[
            MESSAGE,
            TO,
            CC,
            BCC,
            ("forwardText", "Plain text to put above it."),
        ],
        needs: &["messageId", "to"],
        adds: "{}",
    },
    Slim {
        name: "label_thread",
        about: "Add labels to an email thread in Gmail. STARRED stars it, UNREAD marks it unread, INBOX brings it back from the archive.",
        takes: &[THREAD, ("labelIds", "Ids, not names. See list_labels.")],
        needs: &["threadId", "labelIds"],
        adds: "{}",
    },
    Slim {
        name: "unlabel_thread",
        about: "Remove labels from an email thread in Gmail. Removing UNREAD marks it read. To archive, use archive_emails.",
        takes: &[THREAD, ("labelIds", "Ids, not names. See list_labels.")],
        needs: &["threadId", "labelIds"],
        adds: "{}",
    },
    Slim {
        name: super::gmail::ARCHIVE,
        about: "Archive emails in Gmail: clear them out of the inbox, one or thousands at once. Call it once for all of them, since the user says yes to the whole list. Deletes nothing, and the user can undo it.",
        takes: &[
            (
                "query",
                "Gmail search words, for every email in the inbox that matches, such as `category:promotions`, `from:shop.example`, `older_than:1y`.",
            ),
            (
                "threadIds",
                "Or the ids of the emails you picked, from search_threads. All of them in one call.",
            ),
            ("label", "The name of a label to put them under. Optional."),
        ],
        needs: &[],
        adds: "{}",
    },
    Slim {
        name: super::gmail::TRASH,
        about: "Delete emails in Gmail: move them from the inbox to the trash, one or thousands at once. Only when the user asked to delete; to clear or tidy, use archive_emails. Call it once for all of them, since the user says yes to the whole list. They can undo it for 30 days.",
        takes: &[
            (
                "query",
                "Gmail search words, for every email in the inbox that matches, such as `from:shop.example`.",
            ),
            (
                "threadIds",
                "Or the ids of the emails you picked, from search_threads. All of them in one call.",
            ),
        ],
        needs: &[],
        adds: "{}",
    },
    Slim {
        name: "trash_thread",
        about: "Move one email thread that isn't in the inbox to the trash in Gmail. For emails in the inbox, use trash_emails.",
        takes: &[THREAD],
        needs: &["threadId"],
        adds: "{}",
    },
];

pub const DRIVE_TOOLS: &[Slim] = &[
    Slim {
        name: "search_files",
        about: "Search files in Google Drive: docs, sheets, slides, PDFs. Use read_file_content to read one.",
        takes: &[
            (
                "query",
                "Such as `title contains 'budget'`, `fullText contains 'roof repair'`, `modifiedTime > '2026-01-01T00:00:00Z'`, `sharedWithMe = true`. Join with and, or, not.",
            ),
            ("pageSize", "How many. Usually 10."),
            PAGE,
        ],
        needs: &["query"],
        adds: r#"{"pageSize":10,"snippetVerbosity":"BRIEF"}"#,
    },
    Slim {
        name: "list_recent_files",
        about: "List the files in Google Drive that were used last.",
        takes: &[
            ("orderBy", "recency, lastModified or lastModifiedByMe."),
            ("pageSize", "How many. Usually 10."),
            PAGE,
        ],
        needs: &[],
        adds: r#"{"pageSize":10,"snippetVerbosity":"BRIEF"}"#,
    },
    Slim {
        name: "read_file_content",
        about: "Read a file in Google Drive as text.",
        takes: &[
            ("fileId", "From search_files or list_recent_files."),
            ("includeComments", "true to get its comments too."),
        ],
        needs: &["fileId"],
        adds: "{}",
    },
    Slim {
        name: "create_file",
        about: "Make a new Google Doc in Google Drive.",
        takes: &[
            ("title", "Its name."),
            ("textContent", "What is in it, in Markdown."),
        ],
        needs: &["title", "textContent"],
        adds: r#"{"contentMimeType":"text/markdown"}"#,
    },
];

/// Leaves only the tools in `slim`, each in few words. What a tool does to the
/// data, and the kinds of its values, stay as the app says them.
pub fn fit(slim: &[Slim], tools: Vec<McpTool>) -> Vec<McpTool> {
    tools
        .into_iter()
        .filter_map(|mut tool| {
            let slim = find(slim, &tool.tool_name)?;
            let mut takes = Map::new();
            for (name, about) in slim.takes {
                let theirs = &tool.input_schema["properties"][name];
                let mut one = json!({ "type": theirs["type"].as_str()?, "description": about });
                if let Some(of) = theirs["items"]["type"].as_str() {
                    one["items"] = json!({ "type": of });
                }
                takes.insert((*name).into(), one);
            }
            tool.input_schema =
                json!({ "type": "object", "properties": takes, "required": slim.needs });
            tool.description = slim.about.into();
            Some(tool)
        })
        .collect()
}

fn find<'a>(slim: &'a [Slim], name: &str) -> Option<&'a Slim> {
    slim.iter().find(|s| s.name == name)
}

/// What to send for a call: only values the model was offered, so the card
/// can't miss one, and what goes along each time.
pub fn arguments(slim: &[Slim], tool: &str, args: &Value) -> Value {
    let Some(slim) = find(slim, tool) else {
        return args.clone();
    };
    let mut all: Map<String, Value> = serde_json::from_str(slim.adds).unwrap_or_default();
    for (name, _) in slim.takes {
        if let Some(value) = args.get(name).filter(|v| !v.is_null()) {
            all.insert((*name).into(), value.clone());
        }
    }
    Value::Object(all)
}

/// Values the card doesn't show: they are the same each time, or [`about`]
/// says what they stand for.
pub fn unsaid(slim: &[Slim], tool: &str, name: &str) -> bool {
    let same = find(slim, tool).is_some_and(|s| {
        !s.takes.iter().any(|(taken, _)| *taken == name) && s.adds.contains(&format!("\"{name}\""))
    });
    same || ["messageId", "replyToMessageId", "threadId", "labelIds"].contains(&name)
}

/// Something the tool can't do without and the model left out.
pub fn missing(slim: &[Slim], tool: &str, args: &Value) -> Option<&'static str> {
    let needs = find(slim, tool)?.needs;
    needs.iter().copied().find(|name| args.get(name).is_none())
}

/// Whether a yes sends an email.
pub fn sends(tool: &str) -> bool {
    ["send_message", "reply", "forward"].contains(&tool)
}

/// Looks up what a change is about, for its card. An answer to the sender gets
/// their address filled in, so what the card says is what happens.
pub async fn about(
    mcp: &McpManager,
    server: &str,
    tool: &str,
    args: &mut Value,
) -> Result<Vec<Detail>, String> {
    let given = args.clone();
    let id = |name: &str| given[name].as_str().map(str::to_string);
    let mut out = Vec::new();
    if let Some(id) = id("messageId").or_else(|| id("replyToMessageId")) {
        let look = json!({ "messageId": id, "messageFormat": "MINIMAL" });
        let email = tidied(mcp.look(server, "get_message", look).await?);
        let from = text(&email, "sender");
        if from.is_empty() {
            return Err(format!("there is no email {id}. Search for it again."));
        }
        out.push(detail("Email", subject(&email)));
        out.push(detail("From", from.clone()));
        if tool == "reply" && args.get("to").is_none() {
            if args["replyAll"] == true {
                let mut all = vec![from];
                for list in ["toRecipients", "ccRecipients"] {
                    all.extend(strings(&email[list]));
                }
                out.push(detail("Goes to everyone on it", all.join(", ")));
            } else {
                args["to"] = json!([address(&from)]);
            }
        }
    }
    if let Some(id) = id("threadId") {
        let look = json!({ "threadId": id, "messageFormat": "MINIMAL" });
        let thread = tidied(mcp.look(server, "get_thread", look).await?);
        let Some(first) = thread["messages"].get(0) else {
            return Err(format!("there is no thread {id}. Search for it again."));
        };
        out.push(detail("Email", subject(first)));
        out.push(detail("From", text(first, "sender")));
        let count = thread["messages"].as_array().map_or(0, Vec::len);
        if count > 1 {
            out.push(detail("Emails in it", count.to_string()));
        }
    }
    let labels = strings(&args["labelIds"]);
    if !labels.is_empty() {
        // The person's own labels have names only Gmail knows.
        let own = labels.iter().any(|l| l.starts_with("Label_"));
        let known = if own {
            mcp.look(server, "list_labels", json!({})).await?
        } else {
            Value::Null
        };
        let named = |id: &String| {
            known["labels"]
                .as_array()
                .and_then(|all| all.iter().find(|l| l["labelId"] == **id))
                .and_then(|l| l["name"].as_str())
                .map_or_else(|| id.to_lowercase(), str::to_string)
        };
        let names: Vec<String> = labels.iter().map(named).collect();
        out.push(detail("Labels", names.join(", ")));
    }
    Ok(out)
}

fn text(of: &Value, name: &str) -> String {
    of[name].as_str().unwrap_or("").trim().to_string()
}

fn subject(email: &Value) -> String {
    match text(email, "subject") {
        none if none.is_empty() => "(no subject)".into(),
        subject => subject,
    }
}

pub(super) fn strings(list: &Value) -> Vec<String> {
    let all = list.as_array().into_iter().flatten();
    all.filter_map(|v| v.as_str().map(str::to_string)).collect()
}

/// "Ann Lee <ann@example.com>" to "ann@example.com".
fn address(who: &str) -> &str {
    who.rsplit_once('<')
        .map_or(who, |(_, rest)| rest.trim_end_matches('>'))
}

/// What one email in a thread may take, so that a long one leaves room.
const LONGEST: usize = 5_000;
/// Said by Google and of no use to a model.
const NOISE: &[&str] = &[
    "addressDisplayNames",
    "attachmentIds",
    "color",
    "colorPreset",
    "historyId",
    "internalDate",
    "labelListVisibility",
    "messageListVisibility",
    "sizeEstimate",
];

/// An answer without what only takes room. Other text is left as it is.
pub fn tidy(answer: String) -> String {
    match serde_json::from_str::<Value>(&answer) {
        Ok(value) if value["threads"].is_array() => lines(tidied(value)),
        Ok(value) if value.is_object() => tidied(value).to_string(),
        _ => answer,
    }
}

/// A thread's first words in a list. Enough to tell what it is.
const START: usize = 70;

/// A list of threads, a line each. As JSON, with a link and every id, 50 of
/// them fill a third of a small model's window, and are cut half way.
fn lines(list: Value) -> String {
    let short = |text: &str, most: usize| -> String {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        match text.chars().count() > most {
            true => format!(
                "{}…",
                text.chars().take(most).collect::<String>().trim_end()
            ),
            false => text,
        }
    };
    let mut out = vec!["threadId | date | from | subject | first words".to_string()];
    for thread in list["threads"].as_array().into_iter().flatten() {
        let messages: Vec<&Value> = thread["messages"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        let Some(last) = messages.last() else {
            continue;
        };
        let has = |label: &str| {
            let mut all = messages.iter().flat_map(|m| strings(&m["labelIds"]));
            all.any(|l| l == label)
        };
        let mut line = format!(
            "{} | {} | {} | {} | {}",
            text(thread, "id"),
            text(last, "date").chars().take(10).collect::<String>(),
            short(&text(last, "sender"), 70),
            short(&subject(last), 90),
            short(&text(last, "snippet"), START),
        );
        let count = thread["messageCount"]
            .as_u64()
            .unwrap_or(0)
            .max(messages.len() as u64);
        let mut marks = Vec::new();
        if count > 1 {
            marks.push(format!("{count} emails"));
        }
        for (label, mark) in [
            ("UNREAD", "unread"),
            ("STARRED", "starred"),
            ("IMPORTANT", "important"),
        ] {
            if has(label) {
                marks.push(mark.into());
            }
        }
        if !marks.is_empty() {
            line.push_str(&format!(" | {}", marks.join(", ")));
        }
        out.push(line);
    }
    if out.len() == 1 {
        return "No threads match.".into();
    }
    let next = text(&list, "nextPageToken");
    if !next.is_empty() {
        out.push(format!(
            "There are more. For the next page: pageToken {next}"
        ));
    }
    out.join("\n")
}

fn tidied(mut value: Value) -> Value {
    clean(&mut value);
    value
}

fn clean(value: &mut Value) {
    match value {
        Value::Array(all) => all.iter_mut().for_each(clean),
        Value::Object(all) => {
            for who in all
                .get("addressDisplayNames")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
            {
                let (name, at) = (text(&who, "displayName"), text(&who, "emailAddress"));
                if !name.is_empty() && all.get("sender").is_some_and(|s| *s == *at) {
                    all.insert("sender".into(), json!(format!("{name} <{at}>")));
                }
            }
            all.retain(|key, v| {
                let empty = v.is_null() || v.as_array().is_some_and(Vec::is_empty);
                !empty && !NOISE.contains(&key.as_str())
            });
            if all.contains_key("sender") {
                // The thread has a link of its own.
                all.remove("viewUrl");
            }
            if all.contains_key("plaintextBody") {
                all.remove("snippet");
            }
            if let Some(Value::Array(emails)) = all.get_mut("messages")
                && emails.iter().any(|m| m["plaintextBody"].is_string())
            {
                // A long answer is cut at its end, and the last email matters most.
                emails.reverse();
                for email in emails {
                    shorten(email);
                }
            }
            all.values_mut().for_each(clean);
        }
        _ => {}
    }
}

fn shorten(email: &mut Value) {
    let Some(body) = email["plaintextBody"].as_str() else {
        return;
    };
    if body.chars().count() > LONGEST {
        let start: String = body.chars().take(LONGEST).collect();
        email["plaintextBody"] = json!(format!("{start}… [cut, get_message has all of it]"));
    }
}

// ---------------------------------------------------------------------------
// Google's own question

/// Google wants the person's word before it does what was asked.
#[derive(Debug, Clone)]
pub struct Question {
    message: String,
    /// Each question's key, the value to fill in, and whether a plain "yes,
    /// once" is among the answers.
    parts: Vec<(String, String, bool)>,
    state: Option<String>,
}

const ONCE: &str = "ALLOW_ONCE";
const NO: &str = "DENY_ONCE";

impl Question {
    pub fn read(asked: InputRequiredResult) -> Option<Self> {
        let mut messages = Vec::new();
        let mut parts = Vec::new();
        for (key, request) in asked.input_requests? {
            let request = serde_json::to_value(request).ok()?;
            let form = &request["params"];
            let (field, choice) = form["requestedSchema"]["properties"]
                .as_object()?
                .iter()
                .find(|(_, v)| v["enum"].is_array())?;
            let once = strings(&choice["enum"]).iter().any(|c| c == ONCE);
            messages.push(text(form, "message"));
            parts.push((key, field.clone(), once));
        }
        (!parts.is_empty()).then(|| Self {
            message: messages.join("\n\n"),
            parts,
            state: asked.request_state,
        })
    }

    /// `what` is what the yes is for, such as "move thread to Trash".
    pub fn ask(&self, app: &'static str, name: &str, what: &str) -> Ask {
        Ask {
            app,
            action: format!("{what} in {name}"),
            details: vec![detail("Google asks", self.message.replace("**", ""))],
            emails: None,
            caution: Some("Google checks this one with you itself.".into()),
        }
    }

    /// The same call again, with the person's answer. Google offers to remember
    /// a yes. Outrein doesn't take that up: every change asks.
    pub fn answer(&self, call: CallToolRequestParams, yes: bool) -> CallToolRequestParams {
        let answers = self
            .parts
            .iter()
            .map(|(key, field, once)| {
                let answer = match (yes && *once, yes) {
                    (true, _) => json!({ "action": "accept", "content": { field: ONCE } }),
                    (false, true) => json!({ "action": "cancel" }),
                    (false, false) => json!({ "action": "accept", "content": { field: NO } }),
                };
                (key.clone(), answer)
            })
            .collect();
        let call = call.with_input_responses(answers);
        match &self.state {
            Some(state) => call.with_request_state(state.clone()),
            None => call,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connect::web;

    #[test]
    fn a_search_is_sent_with_a_size_and_only_what_was_offered() {
        let given = json!({ "query": "in:inbox", "includeTrash": true, "pageToken": null });
        assert_eq!(
            arguments(GMAIL_TOOLS, "search_threads", &given),
            json!({ "query": "in:inbox", "pageSize": 10 })
        );
        let given = json!({ "query": "x", "pageSize": 3 });
        let sent = arguments(GMAIL_TOOLS, "search_threads", &given);
        assert_eq!(sent["pageSize"], 3);
        assert!(unsaid(DRIVE_TOOLS, "create_file", "contentMimeType"));
        assert!(!unsaid(DRIVE_TOOLS, "create_file", "title"));
        for slim in GMAIL_TOOLS.iter().chain(DRIVE_TOOLS) {
            assert!(serde_json::from_str::<Map<String, Value>>(slim.adds).is_ok());
            let offered = |n: &&str| slim.takes.iter().any(|(t, _)| t == n);
            assert!(slim.needs.iter().all(offered), "{}", slim.name);
        }
    }

    #[test]
    fn a_page_of_threads_is_short_and_whole() {
        let thread = |n: u32| {
            json!({ "id": format!("1a2af18de32bb{n:03}"), "messageCount": 1,
            "viewUrl": "https://mail.google.com/mail/u/0/#inbox/1a2af18de32bb901",
            "messages": [{
                "id": "1a2af18de32bb901", "sender": "news@shop.example", "date": "2026-12-25T10:00:00Z",
                "subject": "Half price | today", "snippet": "word ".repeat(60),
                "labelIds": ["INBOX", "UNREAD", "CATEGORY_PROMOTIONS"], "toRecipients": ["me@example.com"],
                "addressDisplayNames": [{ "displayName": "Shop", "emailAddress": "news@shop.example" }],
            }]})
        };
        let page =
            json!({ "threads": (0..50).map(thread).collect::<Vec<_>>(), "nextPageToken": "abc" });
        let got = tidy(page.to_string());
        assert!(got.len() < 9_000, "{}", got.len());
        let first = got.lines().nth(1).unwrap();
        assert!(
            first.starts_with(
                "1a2af18de32bb000 | 2026-12-25 | Shop <news@shop.example> | Half price"
            )
        );
        assert!(first.ends_with("| unread"));
        assert_eq!(got.lines().count(), 52);
        assert!(got.ends_with("pageToken abc"));
        assert_eq!(
            tidy(json!({ "threads": [] }).to_string()),
            "No threads match."
        );
    }

    #[test]
    fn a_thread_starts_with_its_last_email() {
        let email = |day: u32, body: String| {
            json!({
                "id": format!("m{day}"), "sender": "ann@example.com", "historyId": "9",
                "plaintextBody": body, "snippet": "s", "viewUrl": "u", "ccRecipients": [],
                "addressDisplayNames": [{ "displayName": "Ann", "emailAddress": "ann@example.com" }],
            })
        };
        let thread = json!({ "id": "t", "viewUrl": "link",
            "messages": [email(1, "x".repeat(LONGEST + 1)), email(2, "Bye".into())] });
        let got: Value = serde_json::from_str(&tidy(thread.to_string())).unwrap();
        assert_eq!(got["viewUrl"], "link");
        assert_eq!(
            got["messages"][0],
            json!({ "id": "m2", "sender": "Ann <ann@example.com>", "plaintextBody": "Bye" })
        );
        let old = got["messages"][1]["plaintextBody"].as_str().unwrap();
        assert!(old.ends_with("has all of it]"));
        assert_eq!(tidy("Not found".into()), "Not found");
    }

    /// Google lists its tools without a sign-in. Run by hand:
    /// `cargo test --lib live_google_tools -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "asks Google"]
    async fn live_google_tools() {
        for (id, slim) in [("app:gmail", GMAIL_TOOLS), ("app:drive", DRIVE_TOOLS)] {
            let mcp = McpManager::default();
            let mut cfg = web::of_server(id).unwrap().server();
            // Any other id connects without a key, and gets the whole list.
            cfg.id = "test".into();
            mcp.start(&cfg).await.unwrap();
            println!("{:?}", mcp.status("test"));
            let all = mcp.tools().await;
            let size = |t: &[McpTool]| -> usize {
                let one = |t| crate::mcp::tool_def(t).to_string().len() / 4;
                t.iter().map(one).sum()
            };
            println!("{id}: {} tools, {} tokens", all.len(), size(&all));
            let fitted = fit(slim, all);
            println!("  now {}, {} tokens", fitted.len(), size(&fitted));
            let own = 2 * usize::from(id == "app:gmail");
            assert_eq!(fitted.len() + own, slim.len(), "two are Outrein's");
            for tool in &fitted {
                let own = find(slim, &tool.tool_name).unwrap();
                let takes = tool.input_schema["properties"].as_object().unwrap();
                assert_eq!(takes.len(), own.takes.len());
                let looks = ["search", "get", "list", "read"]
                    .iter()
                    .any(|w| tool.tool_name.starts_with(w));
                assert_eq!(web::reads(tool), looks, "{}", tool.tool_name);
            }
        }
    }
}
