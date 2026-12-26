//! Taking many emails out of the inbox at once, to the archive or the trash, through Gmail's own API.
//!
//! Google's MCP server changes one email per call, and has the person confirm
//! each of them. That is no way to clear an inbox. The API moves a thousand per
//! call with the permission the sign-in already gave, so here the asking is
//! Outrein's: one card says how many emails leave and lists them, and what was
//! allowed is exactly what is moved. Every move is kept, so Undo can take it
//! back.
//!
//! Only labels change here, the trash being one of them. Nothing in this file
//! sends or deletes for good.

use std::collections::HashSet;
use std::time::Duration;

use futures_util::{StreamExt, TryStreamExt, stream};
use reqwest::Method;
use rmcp::transport::auth::AuthClient;
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};

use super::web::{self, WebApp};
use super::{Ask, Email, Emails, detail};
use crate::AppState;
use crate::error::{AppError, AppResult};
use crate::mcp::McpTool;

/// The tools for it. Outrein's own, listed among Gmail's.
pub const ARCHIVE: &str = "archive_emails";
pub const TRASH: &str = "trash_emails";
/// Gmail's label for what is in the trash.
const IN_TRASH: &str = "TRASH";

#[cfg(not(test))]
const API: &str = "https://gmail.googleapis.com/gmail/v1/users/me";
/// Gmail takes this many emails per change.
const PER_CHANGE: usize = 1000;
/// And lists this many per page.
const PER_PAGE: usize = 500;
/// Pages of a search read before giving up: 100,000 emails.
const PAGES: usize = 200;
/// Emails the card names. Each takes a request, and Gmail allows a person
/// about 300 of those a minute.
const NAMED: usize = 200;
const AT_ONCE: usize = 10;
/// Seconds between tries when Gmail says it is too much. Its limit is per minute.
const WAITS: [u64; 6] = [1, 2, 4, 8, 16, 32];

/// Whether this is one of the tools above.
pub fn is_own(tool: &McpTool) -> bool {
    [ARCHIVE, TRASH].contains(&tool.tool_name.as_str()) && tool.server_id == "app:gmail"
}

/// The tools as if Gmail had offered them.
pub fn tools(server_id: &str, server_name: &str) -> [McpTool; 2] {
    let tool = |name: &str, title: &str| McpTool {
        exposed_name: crate::mcp::exposed_name(server_name, name),
        server_id: server_id.into(),
        server_name: server_name.into(),
        tool_name: name.into(),
        description: String::new(),
        input_schema: json!({ "type": "object", "properties": {
            "query": { "type": "string" },
            "threadIds": { "type": "array", "items": { "type": "string" } },
            "label": { "type": "string" },
        }}),
        hints: rmcp::model::ToolAnnotations::with_title(title).read_only(false),
    };
    [
        tool(ARCHIVE, "Archive emails"),
        tool(TRASH, "Move emails to the trash"),
    ]
}

// ---------------------------------------------------------------------------
// The API

pub struct Gmail {
    http: reqwest::Client,
    base: String,
    /// `None` only in tests.
    key: Option<AuthClient<reqwest::Client>>,
}

#[cfg(test)]
tokio::task_local! {
    /// Where the made-up Gmail of a test listens.
    pub static FAKE: String;
}

impl Gmail {
    /// Uses the sign-in Gmail was connected with.
    pub async fn open() -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| e.to_string())?;
        #[cfg(test)]
        return Ok(Self {
            http,
            base: FAKE.try_with(Clone::clone).map_err(|e| e.to_string())?,
            key: None,
        });
        #[cfg(not(test))]
        {
            let app = web::by_id("gmail").map_err(|e| e.to_string())?;
            let server = app.server();
            let url = server.url.unwrap_or_default();
            let key = web::client(&server.id, app.name, &url)
                .await
                .map_err(|e| e.to_string())?;
            Ok(Self {
                http,
                base: API.into(),
                key: Some(key),
            })
        }
    }

    /// One request. Everything asked for here may be repeated without harm.
    async fn send(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<Value, String> {
        let mut waits = WAITS.iter();
        loop {
            let mut ask = self
                .http
                .request(method.clone(), format!("{}/{path}", self.base))
                .query(query);
            if let Some(key) = &self.key {
                let token = key.get_access_token().await;
                ask = ask.bearer_auth(
                    token.map_err(|_| "Gmail needs you to sign in again.".to_string())?,
                );
            }
            if let Some(body) = body {
                ask = ask.json(body);
            }
            let (status, said) = match ask.send().await {
                Ok(got) => (
                    got.status().as_u16(),
                    got.text().await.map_err(|e| lost(&e))?,
                ),
                Err(e) => return Err(lost(&e)),
            };
            if (200..300).contains(&status) {
                return Ok(serde_json::from_str(&said).unwrap_or(Value::Null));
            }
            let busy = status == 429
                || status >= 500
                || (status == 403 && said.to_lowercase().contains("ratelimitexceeded"));
            match waits.next().filter(|_| busy) {
                Some(secs) => tokio::time::sleep(Duration::from_secs(*secs)).await,
                None => return Err(refused(status, &said)),
            }
        }
    }

    /// The emails in the inbox that have all of `labels` and match `query`, as
    /// (email, thread), newest first.
    async fn inbox(
        &self,
        labels: &[&str],
        query: Option<&str>,
    ) -> Result<Vec<(String, String)>, String> {
        let size = PER_PAGE.to_string();
        let mut out = Vec::new();
        let mut page = String::new();
        for _ in 0..PAGES {
            // The inbox is asked for as a label, so no search can reach past it.
            let mut ask = vec![("maxResults", size.as_str()), ("labelIds", "INBOX")];
            ask.extend(labels.iter().map(|l| ("labelIds", *l)));
            ask.extend(query.map(|q| ("q", q)));
            if !page.is_empty() {
                ask.push(("pageToken", page.as_str()));
            }
            let got = self.send(Method::GET, "messages", &ask, None).await?;
            for m in got["messages"].as_array().into_iter().flatten() {
                if let (Some(id), Some(thread)) = (m["id"].as_str(), m["threadId"].as_str()) {
                    out.push((id.to_string(), thread.to_string()));
                }
            }
            page = got["nextPageToken"].as_str().unwrap_or("").to_string();
            if page.is_empty() {
                return Ok(out);
            }
        }
        Err(
            "More than 100,000 emails match. Use a narrower search, such as one year at a time."
                .into(),
        )
    }

    /// What a search finds in the inbox. Only the search's own hits are read:
    /// an inbox can hold hundreds of thousands of emails.
    async fn search(&self, query: &str) -> Result<Found, String> {
        let hits = self.inbox(&[], Some(query)).await?;
        let starred: HashSet<String> = match hits.is_empty() {
            true => HashSet::new(),
            false => {
                let all = self.inbox(&["STARRED"], Some(query)).await?;
                all.into_iter().map(|(_, thread)| thread).collect()
            }
        };
        let mut found = Found::default();
        let mut seen: HashSet<String> = HashSet::new();
        let mut kept: HashSet<String> = HashSet::new();
        let mut first = Vec::new();
        for (id, thread) in hits {
            if starred.contains(&thread) {
                kept.insert(thread);
                continue;
            }
            if seen.insert(thread) && first.len() < NAMED {
                first.push(id.clone());
            }
            found.messages.push(id);
        }
        found.threads = seen.len();
        found.starred = kept.len();
        let mut named = Vec::new();
        for id in &first {
            named.push(self.email(id));
        }
        found.named = stream::iter(named).buffered(AT_ONCE).try_collect().await?;
        Ok(found)
    }

    /// The threads the model picked, as far as they are in the inbox.
    async fn pick(&self, ids: &[String]) -> Result<Found, String> {
        let mut asked = Vec::new();
        for id in ids.iter().filter(|id| plain_id(id)) {
            asked.push(self.open_thread(id));
        }
        let all: Vec<Value> = stream::iter(asked).buffered(AT_ONCE).try_collect().await?;
        let mut found = Found::default();
        for thread in all {
            let has = |m: &Value, label: &str| {
                super::google::strings(&m["labelIds"]).contains(&label.to_string())
            };
            let messages: Vec<&Value> = thread["messages"]
                .as_array()
                .into_iter()
                .flatten()
                .collect();
            let inside: Vec<&&Value> = messages.iter().filter(|m| has(m, "INBOX")).collect();
            let Some(last) = inside.last() else {
                continue;
            };
            if messages.iter().any(|m| has(m, "STARRED")) {
                found.starred += 1;
                continue;
            }
            found.threads += 1;
            if found.named.len() < NAMED {
                found.named.push(headers(last));
            }
            found.messages.extend(
                inside
                    .iter()
                    .filter_map(|m| m["id"].as_str().map(String::from)),
            );
        }
        Ok(found)
    }

    /// A thread with its labels and headers. An id Gmail doesn't know is no
    /// reason to leave the others, so it comes back empty.
    async fn open_thread(&self, id: &str) -> Result<Value, String> {
        let path = format!("threads/{id}");
        match self.send(Method::GET, &path, HEADERS, None).await {
            Err(e) if e.contains("not found") || e.contains("Invalid id") => Ok(Value::Null),
            other => other,
        }
    }

    async fn email(&self, id: &str) -> Result<Email, String> {
        let path = format!("messages/{id}");
        Ok(headers(
            &self.send(Method::GET, &path, HEADERS, None).await?,
        ))
    }

    async fn change(&self, emails: &[String], add: &[&str], remove: &[&str]) -> Result<(), String> {
        for some in emails.chunks(PER_CHANGE) {
            let body = json!({ "ids": some, "addLabelIds": add, "removeLabelIds": remove });
            self.send(Method::POST, "messages/batchModify", &[], Some(&body))
                .await?;
        }
        Ok(())
    }

    /// Changes the labels of one whole thread, in one step.
    pub async fn thread(&self, id: &str, add: &[&str], remove: &[&str]) -> Result<(), String> {
        if !plain_id(id) {
            return Err(format!("there is no thread {id}."));
        }
        let body = json!({ "addLabelIds": add, "removeLabelIds": remove });
        let path = format!("threads/{id}/modify");
        self.send(Method::POST, &path, &[], Some(&body))
            .await
            .map(|_| ())
    }

    /// The id of the person's own label by this name. Gmail's labels don't
    /// count: putting an email under "Trash" would throw it away.
    async fn find_label(&self, name: &str) -> Result<Option<String>, String> {
        let got = self.send(Method::GET, "labels", &[], None).await?;
        let all = got["labels"].as_array().into_iter().flatten();
        Ok(all
            .filter(|l| l["type"] != "system")
            .find(|l| {
                l["name"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
            })
            .and_then(|l| l["id"].as_str().map(String::from)))
    }

    /// The same, and makes the label when it isn't there.
    pub async fn label(&self, name: &str) -> Result<String, String> {
        if let Some(id) = self.find_label(name).await? {
            return Ok(id);
        }
        let body = json!({ "name": name });
        let made = self.send(Method::POST, "labels", &[], Some(&body)).await;
        let made = made.map_err(|e| format!("The label \"{name}\" couldn't be made. {e}"))?;
        made["id"]
            .as_str()
            .map(String::from)
            .ok_or_else(|| "Gmail didn't make the label.".into())
    }
}

/// Asks for an email's sender and subject, and nothing it says.
const HEADERS: &[(&str, &str)] = &[
    ("format", "metadata"),
    ("metadataHeaders", "From"),
    ("metadataHeaders", "Subject"),
];

fn headers(message: &Value) -> Email {
    let header = |name: &str| {
        message["payload"]["headers"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|h| {
                h["name"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
            })
            .and_then(|h| h["value"].as_str())
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    Email {
        from: header("From").unwrap_or_else(|| "(no sender)".into()),
        subject: header("Subject").unwrap_or_else(|| "(no subject)".into()),
    }
}

/// What will leave the inbox.
#[derive(Default)]
struct Found {
    messages: Vec<String>,
    threads: usize,
    /// Threads that stay because of a star.
    starred: usize,
    /// The first of them, for the card.
    named: Vec<Email>,
}

/// The ids a model gave. Some models write a list as text.
fn ids(given: &Value) -> Vec<String> {
    let mut out = super::google::strings(given);
    if let Some(text) = given.as_str() {
        out = text
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|t| !t.is_empty())
            .map(String::from)
            .collect();
    }
    let mut seen = HashSet::new();
    out.retain(|id| seen.insert(id.clone()));
    out
}

/// The address of a request can say what was searched for, so it stays out.
fn lost(e: &reqwest::Error) -> String {
    match e.is_timeout() {
        true => "Gmail took too long to answer.".into(),
        false => "Gmail couldn't be reached.".into(),
    }
}

fn refused(status: u16, said: &str) -> String {
    if said.contains("SERVICE_DISABLED") || said.contains("accessNotConfigured") {
        return "The Gmail API is switched off in Outrein's Google Cloud project. Whoever runs the project can switch it on at https://console.cloud.google.com/apis/library/gmail.googleapis.com".into();
    }
    if status == 401 {
        return "Gmail needs you to sign in again.".into();
    }
    let body: Value = serde_json::from_str(said).unwrap_or_default();
    match body["error"]["message"].as_str() {
        Some(why) => format!("Gmail said no: {}.", why.trim_end_matches('.')),
        None => format!("Gmail said no ({status})."),
    }
}

/// An id goes into an address, so it can't be just anything.
fn plain_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric())
}

// ---------------------------------------------------------------------------
// The tool

/// Finds the emails and writes the card. What it found goes into `args`, so
/// what the card says is what is moved, whatever arrives in the meantime.
pub async fn prepare(tool: &McpTool, args: &mut Value) -> Result<Ask, String> {
    let trash = tool.tool_name == TRASH;
    let text = |name: &str| {
        args[name]
            .as_str()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(String::from)
    };
    let picked = ids(&args["threadIds"]);
    let (query, label) = (text("query"), text("label"));
    if picked.is_empty() && query.is_none() {
        return Err("say which emails: a query, or threadIds from search_threads.".into());
    }

    let gmail = Gmail::open().await?;
    // The ids say more exactly what is meant than a search beside them.
    let by_search = query.as_deref().filter(|_| picked.is_empty());
    let found = match by_search {
        Some(query) => gmail.search(query).await?,
        None => gmail.pick(&picked).await?,
    };
    let count = found.threads;
    if count == 0 {
        return Err(match found.starred {
            0 => "none of the emails in the inbox match, so there is nothing to move.".into(),
            _ => "only starred emails match, and those stay in the inbox.".to_string(),
        });
    }
    let mut details = vec![detail(
        "Which",
        match by_search {
            Some(query) => format!("Everything in your inbox that matches {query}"),
            None => "The ones listed here".into(),
        },
    )];
    if let Some(label) = &label {
        details.push(detail("Label", label.clone()));
    }
    if found.starred > 0 {
        details.push(detail(
            "Staying",
            format!("{} with a star", emails(found.starred)),
        ));
    }
    args["messages"] = json!(found.messages);
    args["count"] = json!(count);
    Ok(Ask {
        app: "gmail",
        action: match trash {
            true => format!("move {} to the trash", emails(count)),
            false => format!("archive {}", emails(count)),
        },
        details,
        emails: Some(Emails {
            more: count - found.named.len(),
            list: found.named,
        }),
        caution: Some(
            match trash {
                true => "Gmail deletes what is in the trash for good after 30 days. Until then you can undo it.",
                false => "They leave your inbox and stay in All Mail. Nothing is deleted, and you can undo it.",
            }
            .into(),
        ),
    })
}

fn emails(n: usize) -> String {
    match n {
        1 => "1 email".into(),
        n if n < 1000 => format!("{n} emails"),
        n => format!("{},{:03} emails", n / 1000, n % 1000),
    }
}

/// Moves what the person said yes to. The answer ends in the id Undo needs.
pub async fn run(
    state: &AppState,
    app: &WebApp,
    tool: &McpTool,
    conv: &str,
    args: &Value,
) -> AppResult<(bool, String)> {
    let messages: Vec<String> =
        serde_json::from_value(args["messages"].clone()).unwrap_or_default();
    let count = args["count"].as_u64().unwrap_or(0) as usize;
    if messages.is_empty() {
        return Ok((
            false,
            "Error: nobody was asked about this, so it was not done.".into(),
        ));
    }
    let (to, done) = match tool.tool_name == TRASH {
        true => (To::Trash, "moved to the trash"),
        false => (To::Archive(args["label"].as_str()), "archived"),
    };
    match moved(state, conv, to, &messages, count).await? {
        Ok(id) => Ok((
            true,
            format!(
                "{}Done: {} {done}. The user has an Undo button for it. [{id}]",
                app.header(),
                emails(count)
            ),
        )),
        Err((None, e)) => Ok((false, format!("Error: {e} Nothing was moved."))),
        Err((Some(id), e)) => Ok((
            false,
            format!(
                "Error: {e} Some of the {} may be {done}. The user has an Undo button that brings back all of them. [{id}]",
                emails(count)
            ),
        )),
    }
}

/// What went wrong, with the move's id if some of it may have been done.
type Stuck = (Option<String>, String);

/// Where emails go from the inbox.
enum To<'a> {
    /// Under a label by this name, if any.
    Archive(Option<&'a str>),
    Trash,
}

async fn moved(
    state: &AppState,
    conv: &str,
    to: To<'_>,
    messages: &[String],
    count: usize,
) -> AppResult<Result<String, Stuck>> {
    let ready = async {
        let gmail = Gmail::open().await?;
        let name = match to {
            To::Trash => return Ok((gmail, Some(IN_TRASH.to_string()), HashSet::new())),
            To::Archive(label) => label.map(str::trim).filter(|l| !l.is_empty()),
        };
        let Some(name) = name else {
            return Ok((gmail, None, HashSet::new()));
        };
        // Undo takes the label off again, but not where it already was.
        let mut had = HashSet::new();
        let id = match gmail.find_label(name).await? {
            Some(id) => {
                let all = gmail.inbox(&[&id], None).await?;
                had.extend(all.into_iter().map(|(email, _)| email));
                id
            }
            None => gmail.label(name).await?,
        };
        Ok::<_, String>((gmail, Some(id), had))
    };
    let (gmail, label, had) = match ready.await {
        Ok(ready) => ready,
        Err(e) => return Ok(Err((None, e))),
    };
    let labelled: Vec<&String> = messages
        .iter()
        .filter(|m| label.is_some() && !had.contains(*m))
        .collect();
    let id = uuid::Uuid::new_v4().to_string();
    // Kept first, so that Undo covers it if Outrein quits half way.
    state.db.lock().unwrap().execute(
        "INSERT INTO mail_moves (id, conversation_id, moved_at, emails, label_id, messages, labelled, state)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'moved')",
        params![
            id,
            conv,
            chrono::Utc::now().to_rfc3339(),
            count as i64,
            label,
            json!(messages).to_string(),
            json!(labelled).to_string()
        ],
    )?;
    let add: Vec<&str> = label.as_deref().into_iter().collect();
    Ok(match gmail.change(messages, &add, &["INBOX"]).await {
        Ok(()) => Ok(id),
        Err(e) => Err((Some(id), e)),
    })
}

// ---------------------------------------------------------------------------
// Undo

/// A move for the window.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Move {
    pub id: String,
    pub emails: usize,
    /// To the trash, not the archive.
    pub trash: bool,
    /// It was undone.
    pub back: bool,
}

pub fn get(state: &AppState, id: &str) -> AppResult<Option<Move>> {
    let conn = state.db.lock().unwrap();
    Ok(conn
        .query_row(
            "SELECT id, emails, state, label_id FROM mail_moves WHERE id = ?1",
            [id],
            |r| {
                Ok(Move {
                    id: r.get(0)?,
                    emails: r.get::<_, i64>(1)? as usize,
                    back: r.get::<_, String>(2)? == "back",
                    trash: r.get::<_, Option<String>>(3)?.as_deref() == Some(IN_TRASH),
                })
            },
        )
        .optional()?)
}

/// Brings a move's emails back to the inbox.
pub async fn undo(state: &AppState, id: &str) -> AppResult<Move> {
    let row = {
        let conn = state.db.lock().unwrap();
        conn.query_row(
            "SELECT label_id, messages, labelled FROM mail_moves WHERE id = ?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            },
        )
        .optional()?
    };
    let gone = || AppError::Other("That is too long ago to undo.".into());
    let (label, messages, labelled) = row.ok_or_else(gone)?;
    let messages: Vec<String> = serde_json::from_str(&messages).unwrap_or_default();
    let labelled: Vec<String> = serde_json::from_str(&labelled).unwrap_or_default();
    let gmail = Gmail::open().await.map_err(AppError::Other)?;
    // Out of the trash in the same step, since an email left there is lost.
    let trash = label.as_deref().filter(|l| *l == IN_TRASH);
    let off: Vec<&str> = trash.into_iter().collect();
    gmail
        .change(&messages, &["INBOX"], &off)
        .await
        .map_err(AppError::Other)?;
    if let Some(label) = label.as_ref().filter(|_| trash.is_none()) {
        // They are back either way. A label left on does no harm.
        let _ = gmail.change(&labelled, &[], &[label]).await;
    }
    state
        .db
        .lock()
        .unwrap()
        .execute("UPDATE mail_moves SET state = 'back' WHERE id = ?1", [id])?;
    get(state, id)?.ok_or_else(gone)
}

#[cfg(test)]
pub mod tests;
