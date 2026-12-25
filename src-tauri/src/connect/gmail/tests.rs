use super::*;
use std::sync::{Arc, Mutex};

/// (email, thread, from, subject, labels)
type Mail = (String, String, String, String, Vec<String>);

/// Gmail's API, made up, with a mailbox in memory.
#[derive(Clone, Default)]
pub struct Box {
    pub mail: Arc<Mutex<Vec<Mail>>>,
    labels: Arc<Mutex<Vec<(String, String)>>>,
    /// Every change it was asked for, as [address, body].
    pub changes: Arc<Mutex<Vec<Value>>>,
    /// Answers to give before it does its work.
    pub first: Arc<Mutex<Vec<(u16, &'static str)>>>,
}

impl Box {
    pub fn add(&self, id: &str, thread: &str, from: &str, subject: &str, labels: &[&str]) {
        let mut all = vec!["INBOX".to_string()];
        all.extend(labels.iter().map(|l| l.to_string()));
        self.mail.lock().unwrap().push((
            id.into(),
            thread.into(),
            from.into(),
            subject.into(),
            all,
        ));
    }

    pub fn inbox(&self) -> Vec<String> {
        let mail = self.mail.lock().unwrap();
        mail.iter()
            .filter(|m| m.4.contains(&"INBOX".to_string()))
            .map(|m| m.0.clone())
            .collect()
    }

    fn answer(&self, line: &str, body: &str) -> (u16, String) {
        if let Some((status, said)) = self.first.lock().unwrap().pop() {
            return (status, said.into());
        }
        let mut words = line.split(' ');
        let (method, to) = (words.next().unwrap(), words.next().unwrap());
        let url = reqwest::Url::parse(&format!("http://x{to}")).unwrap();
        let ask: Vec<(String, String)> = url.query_pairs().into_owned().collect();
        let body: Value = serde_json::from_str(body).unwrap_or_default();
        let path = url.path().trim_start_matches('/');
        if method == "POST" {
            self.changes
                .lock()
                .unwrap()
                .push(json!([path, body.clone()]));
        }
        let mut mail = self.mail.lock().unwrap();
        let mut relabel = |pick: &dyn Fn(&Mail) -> bool| {
            for m in mail.iter_mut().filter(|m| pick(m)) {
                let list = |name: &str| super::super::google::strings(&body[name]);
                m.4.retain(|l| !list("removeLabelIds").contains(l));
                for l in list("addLabelIds") {
                    if !m.4.contains(&l) {
                        m.4.push(l);
                    }
                }
            }
        };
        let said = match (method, path) {
            ("POST", "messages/batchModify") => {
                let ids = body["ids"].as_array().unwrap();
                assert!(ids.len() <= PER_CHANGE);
                relabel(&|m| ids.iter().any(|i| *i == *m.0));
                json!({})
            }
            ("GET", "labels") => {
                let own = self.labels.lock().unwrap();
                let mut all = vec![json!({ "id": "TRASH", "name": "TRASH", "type": "system" })];
                all.extend(
                    own.iter()
                        .map(|(id, name)| json!({ "id": id, "name": name, "type": "user" })),
                );
                json!({ "labels": all })
            }
            ("POST", "labels") => {
                let name = body["name"].as_str().unwrap();
                if name.eq_ignore_ascii_case("trash") {
                    return (
                        400,
                        json!({ "error": { "message": "Invalid label name" } }).to_string(),
                    );
                }
                let mut own = self.labels.lock().unwrap();
                let id = format!("Label_{}", own.len() + 1);
                own.push((id.clone(), name.into()));
                json!({ "id": id })
            }
            ("GET", "messages") => {
                let narrow = ask
                    .iter()
                    .any(|(k, v)| k == "q" || (k == "labelIds" && v != "INBOX"));
                assert!(narrow, "never reads the whole inbox");
                let from = ask
                    .iter()
                    .find(|(k, _)| k == "q")
                    .map(|(_, q)| q.strip_prefix("from:").unwrap().to_string());
                let hits: Vec<&Mail> = mail
                    .iter()
                    .filter(|m| {
                        ask.iter()
                            .filter(|(k, _)| k == "labelIds")
                            .all(|(_, l)| m.4.contains(l))
                            && from.as_ref().is_none_or(|f| m.2.contains(f))
                    })
                    .collect();
                let at: usize = ask
                    .iter()
                    .find(|(k, _)| k == "pageToken")
                    .map_or(0, |(_, t)| t.parse().unwrap());
                let page: Vec<Value> = hits
                    .iter()
                    .skip(at)
                    .take(PER_PAGE)
                    .map(|m| json!({ "id": m.0, "threadId": m.1 }))
                    .collect();
                let mut out = json!({ "messages": page });
                if at + PER_PAGE < hits.len() {
                    out["nextPageToken"] = json!((at + PER_PAGE).to_string());
                }
                out
            }
            ("GET", one) if one.starts_with("threads/") => {
                let id = one.strip_prefix("threads/").unwrap();
                let all: Vec<Value> = mail
                    .iter()
                    .filter(|m| m.1 == id)
                    .map(|m| {
                        json!({ "id": m.0, "labelIds": m.4, "payload": { "headers": [
                            { "name": "From", "value": m.2 }, { "name": "Subject", "value": m.3 },
                        ]}})
                    })
                    .collect();
                if all.is_empty() {
                    let no = json!({ "error": { "message": "Requested entity was not found." } });
                    return (404, no.to_string());
                }
                json!({ "messages": all })
            }
            ("GET", one) => {
                let id = one.strip_prefix("messages/").unwrap();
                let m = mail.iter().find(|m| m.0 == id).unwrap();
                json!({ "payload": { "headers": [
                    { "name": "From", "value": m.2 }, { "name": "Subject", "value": m.3 },
                ]}})
            }
            (_, one) => {
                let id = one.strip_prefix("threads/").unwrap();
                let id = id.strip_suffix("/modify").unwrap();
                relabel(&|m| m.1 == id);
                json!({})
            }
        };
        (200, said.to_string())
    }

    /// Listens, and gives the address for [`FAKE`].
    pub async fn open(&self) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let own = self.clone();
        tokio::spawn(async move {
            loop {
                let (mut sock, _) = listener.accept().await.unwrap();
                let own = own.clone();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 8192];
                    let (head, body) = loop {
                        let n = sock.read(&mut chunk).await.unwrap_or(0);
                        if n == 0 {
                            return;
                        }
                        buf.extend_from_slice(&chunk[..n]);
                        let text = String::from_utf8_lossy(&buf).to_string();
                        let Some((head, body)) = text.split_once("\r\n\r\n") else {
                            continue;
                        };
                        let long = head
                            .to_lowercase()
                            .lines()
                            .find_map(|l| {
                                l.strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if body.len() >= long {
                            break (head.to_string(), body.to_string());
                        }
                    };
                    let (status, said) = own.answer(head.lines().next().unwrap(), &body);
                    let answer = format!(
                        "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{said}",
                        said.len()
                    );
                    let _ = sock.write_all(answer.as_bytes()).await;
                });
            }
        });
        url
    }
}

fn state() -> (AppState, String) {
    let dir = std::env::temp_dir().join(format!("oh-gmail-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let state = AppState::open(dir).unwrap();
    let conv = crate::db::create_conversation(&state.db.lock().unwrap(), None, None)
        .unwrap()
        .id;
    (state, conv)
}

fn own(name: &str) -> McpTool {
    let all = tools("app:gmail", "Gmail");
    all.into_iter().find(|t| t.tool_name == name).unwrap()
}

fn move_in(said: &str) -> &str {
    said.rsplit_once('[').unwrap().1.trim_end_matches(']')
}

#[tokio::test]
async fn thousands_leave_with_one_yes_and_come_back() {
    let gmail = Box::default();
    for i in 0..1200 {
        gmail.add(
            &format!("m{i}"),
            &format!("t{i}"),
            "Shop <a@shop.example>",
            "Sale",
            &[],
        );
    }
    gmail.add("s1", "s", "Shop <a@shop.example>", "Receipt", &["STARRED"]);
    gmail.add("a1", "a", "Ann <ann@example.com>", "Lunch?", &[]);
    gmail.add("m0b", "t0", "Shop <a@shop.example>", "Re: Sale", &[]);
    let before = gmail.inbox();
    let (state, conv) = state();
    let app = web::by_id("gmail").unwrap();
    let url = gmail.open().await;
    FAKE.scope(url, async {
        let mut args = json!({ "query": "from:shop.example", "label": "Shops" });
        let ask = prepare(&own(ARCHIVE), &mut args).await.unwrap();
        assert_eq!(ask.action, "archive 1,200 emails");
        let shown = ask.emails.unwrap();
        assert_eq!((shown.list.len(), shown.more), (NAMED, 1200 - NAMED));
        assert_eq!(shown.list[0].from, "Shop <a@shop.example>");
        assert_eq!(ask.details[2].value, "1 email with a star");
        assert!(
            gmail.changes.lock().unwrap().is_empty(),
            "asking moves nothing"
        );

        // One that comes in after the card stays.
        gmail.add("late", "late", "Shop <a@shop.example>", "Last call", &[]);
        let (ok, said) = run(&state, app, &own(ARCHIVE), &conv, &args).await.unwrap();
        assert!(ok, "{said}");
        assert_eq!(gmail.inbox(), ["s1", "a1", "late"]);
        let sizes: Vec<usize> = gmail.changes.lock().unwrap()[1..]
            .iter()
            .map(|c| c[1]["ids"].as_array().unwrap().len())
            .collect();
        assert_eq!(sizes, [1000, 201]);

        let id = move_in(&said);
        assert!(!get(&state, id).unwrap().unwrap().back);
        assert!(undo(&state, id).await.unwrap().back);
        assert_eq!(gmail.inbox().len(), before.len() + 1);
        let mail = gmail.mail.lock().unwrap();
        assert!(mail.iter().all(|m| !m.4.contains(&"Label_1".to_string())));
    })
    .await;
}

#[tokio::test]
async fn picked_emails_are_the_only_ones_that_go() {
    let gmail = Box::default();
    for n in ["1", "2", "3"] {
        gmail.add(&format!("m{n}"), &format!("t{n}"), "x@example.com", n, &[]);
    }
    let (state, conv) = state();
    let app = web::by_id("gmail").unwrap();
    let url = gmail.open().await;
    FAKE.scope(url, async {
        // A search beside the ids doesn't widen them, and a made-up id is nothing.
        // Some models write the list as text.
        let mut args = json!({ "query": "from:example.com", "threadIds": "[\"t2\", \"t9\"]" });
        let ask = prepare(&own(ARCHIVE), &mut args).await.unwrap();
        assert_eq!(ask.action, "archive 1 email");
        // Gmail is busy at first.
        gmail.first.lock().unwrap().push((429, "{}"));
        assert!(
            run(&state, app, &own(ARCHIVE), &conv, &args)
                .await
                .unwrap()
                .0
        );
        assert_eq!(gmail.inbox(), ["m1", "m3"]);

        assert!(
            prepare(&own(ARCHIVE), &mut json!({ "threadIds": ["t2"] }))
                .await
                .is_err()
        );
        assert!(
            prepare(&own(ARCHIVE), &mut json!({ "label": "x" }))
                .await
                .is_err()
        );
        // Without the card's list nothing is moved.
        let (ok, _) = run(
            &state,
            app,
            &own(ARCHIVE),
            &conv,
            &json!({ "query": "from:x" }),
        )
        .await
        .unwrap();
        assert!(!ok);

        // "Trash" is Gmail's own label, and would throw them away.
        let mut args = json!({ "threadIds": ["t1"], "label": "Trash" });
        prepare(&own(ARCHIVE), &mut args).await.unwrap();
        let (ok, said) = run(&state, app, &own(ARCHIVE), &conv, &args).await.unwrap();
        assert!(!ok && said.contains("Nothing was moved"), "{said}");
        assert_eq!(gmail.inbox(), ["m1", "m3"]);
    })
    .await;
}

#[tokio::test]
async fn the_trash_takes_one_yes_too_and_gives_them_back() {
    let gmail = Box::default();
    gmail.add("m1", "t1", "x@casino.example", "Win", &[]);
    gmail.add("m2", "t2", "x@casino.example", "Win more", &[]);
    gmail.add("s", "s", "x@casino.example", "My account", &["STARRED"]);
    gmail.add("a", "a", "ann@example.com", "Lunch?", &[]);
    let (state, conv) = state();
    let app = web::by_id("gmail").unwrap();
    let url = gmail.open().await;
    FAKE.scope(url, async {
        let tool = own(TRASH);
        let mut args = json!({ "query": "from:casino.example" });
        let ask = prepare(&tool, &mut args).await.unwrap();
        assert_eq!(ask.action, "move 2 emails to the trash");
        assert!(ask.caution.unwrap().contains("30 days"));
        let (ok, said) = run(&state, app, &tool, &conv, &args).await.unwrap();
        assert!(ok && said.contains("2 emails moved to the trash"), "{said}");
        assert_eq!(gmail.inbox(), ["s", "a"]);
        let trashed = || {
            let mail = gmail.mail.lock().unwrap();
            mail.iter()
                .filter(|m| m.4.contains(&"TRASH".into()))
                .count()
        };
        assert_eq!(trashed(), 2);
        let id = move_in(&said);
        assert!(get(&state, id).unwrap().unwrap().trash);
        assert!(undo(&state, id).await.unwrap().back);
        assert_eq!((trashed(), gmail.inbox().len()), (0, 4));
    })
    .await;
}

#[test]
fn a_switched_off_api_says_where_to_switch_it_on() {
    let said = r#"{"error":{"message":"Gmail API has not been used","details":[{"reason":"SERVICE_DISABLED"}]}}"#;
    assert!(refused(403, said).contains("console.cloud.google.com"));
    assert!(refused(401, "").contains("sign in again"));
}
