//! Codex's shared server on this Mac, for the threads that Roost starts.
//!
//! Codex runs one server in the background for all of its windows. It listens
//! on a socket in Codex's own folder, which only the person can open. A thread
//! that starts there goes on without a window, and waits there for an answer.
//!
//! Roost asks it to start a thread, how its own threads are, and to stop one.
//! When Codex asks something, that is left unanswered here: the person answers
//! in Codex.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use super::claude::Session;

const LIMIT: Duration = Duration::from_secs(20);
/// More than any answer that is asked for here.
const LARGEST: u64 = 64 * 1024 * 1024;

fn socket() -> Option<PathBuf> {
    let home = std::env::var_os("CODEX_HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(dirs::home_dir()?.join(".codex")))?;
    Some(home.join("app-server-control/app-server-control.sock"))
}

/// A talk with the server. It speaks JSON in the frames of a WebSocket.
pub struct Server<S> {
    io: S,
    asked: u64,
}

/// The talk, or `None` when no server runs.
#[cfg(unix)]
pub async fn connect() -> Result<Option<Server<tokio::net::UnixStream>>, String> {
    use std::io::ErrorKind::{ConnectionRefused, NotFound};
    let at = socket().ok_or("There is no home folder.")?;
    // The path of a socket has to be short, and this may be a link to one.
    let at = at.canonicalize().unwrap_or(at);
    match tokio::net::UnixStream::connect(&at).await {
        Ok(io) => Server::greet(io).await.map(Some),
        Err(e) if matches!(e.kind(), NotFound | ConnectionRefused) => Ok(None),
        Err(e) => Err(format!("Couldn't reach Codex: {e}")),
    }
}

#[cfg(not(unix))]
pub async fn connect() -> Result<Option<Server<tokio::net::TcpStream>>, String> {
    let _ = socket();
    Ok(None)
}

impl<S: AsyncRead + AsyncWrite + Unpin> Server<S> {
    async fn greet(io: S) -> Result<Self, String> {
        let mut me = Self { io, asked: 0 };
        tokio::time::timeout(LIMIT, me.upgrade())
            .await
            .map_err(|_| "Codex took too long to answer.".to_string())?
            .map_err(|e| format!("Couldn't talk to Codex: {e}"))?;
        let who =
            json!({ "name": "outrein", "title": "Outrein", "version": env!("CARGO_PKG_VERSION") });
        let can = json!({ "experimentalApi": true });
        me.call(
            "initialize",
            json!({ "clientInfo": who, "capabilities": can }),
        )
        .await?;
        me.send(&json!({ "method": "initialized" })).await?;
        Ok(me)
    }

    async fn upgrade(&mut self) -> std::io::Result<()> {
        use base64::Engine;
        let key =
            base64::engine::general_purpose::STANDARD.encode(uuid::Uuid::new_v4().into_bytes());
        let ask = format!(
            "GET / HTTP/1.1\r\nHost: localhost\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\r\n"
        );
        self.io.write_all(ask.as_bytes()).await?;
        // One byte at a time, so that nothing of the first frame is taken.
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            if head.len() > 16 * 1024 {
                return Err(std::io::Error::other("its answer was too long"));
            }
            head.push(self.io.read_u8().await?);
        }
        if head.starts_with(b"HTTP/1.1 101") {
            Ok(())
        } else {
            Err(std::io::Error::other("it refused"))
        }
    }

    async fn frame(&mut self, kind: u8, text: &[u8]) -> std::io::Result<()> {
        let mut out = vec![0x80 | kind];
        match text.len() {
            n @ 0..=125 => out.push(0x80 | n as u8),
            n @ 126..=0xffff => {
                out.push(0x80 | 126);
                out.extend((n as u16).to_be_bytes());
            }
            n => {
                out.push(0x80 | 127);
                out.extend((n as u64).to_be_bytes());
            }
        }
        let id = uuid::Uuid::new_v4().into_bytes();
        let mask = [id[0], id[1], id[2], id[3]];
        out.extend(mask);
        out.extend(text.iter().zip(mask.iter().cycle()).map(|(b, m)| b ^ m));
        self.io.write_all(&out).await?;
        self.io.flush().await
    }

    /// The next message, put together from its frames.
    async fn message(&mut self) -> std::io::Result<Vec<u8>> {
        let mut whole = Vec::new();
        loop {
            let (first, second) = (self.io.read_u8().await?, self.io.read_u8().await?);
            let size = match second & 0x7f {
                126 => u64::from(self.io.read_u16().await?),
                127 => self.io.read_u64().await?,
                n => u64::from(n),
            };
            // A server never masks, and never sends this much.
            if second & 0x80 != 0 || size + whole.len() as u64 > LARGEST {
                return Err(std::io::Error::other("it sent something unexpected"));
            }
            let mut part = vec![0; size as usize];
            self.io.read_exact(&mut part).await?;
            match first & 0x0f {
                0..=2 => whole.extend(part),
                8 => return Err(std::io::Error::other("it hung up")),
                9 => {
                    self.frame(10, &part).await?;
                    continue;
                }
                _ => continue,
            }
            if first & 0x80 != 0 {
                return Ok(whole);
            }
        }
    }

    async fn send(&mut self, what: &Value) -> Result<(), String> {
        self.frame(1, what.to_string().as_bytes())
            .await
            .map_err(|e| format!("Couldn't talk to Codex: {e}"))
    }

    /// Asks, and waits for the answer to that. What the server says or asks
    /// meanwhile is passed over.
    pub async fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.asked += 1;
        let id = self.asked;
        self.send(&json!({ "id": id, "method": method, "params": params }))
            .await?;
        let answer = async {
            loop {
                let said = self
                    .message()
                    .await
                    .map_err(|e| format!("Couldn't talk to Codex: {e}"))?;
                let Ok(said) = serde_json::from_slice::<Value>(&said) else {
                    continue;
                };
                if said["id"] != id || said.get("method").is_some() {
                    continue;
                }
                return match said.get("error") {
                    Some(e) => Err(e["message"]
                        .as_str()
                        .unwrap_or("Codex said no.")
                        .to_string()),
                    None => Ok(said["result"].clone()),
                };
            }
        };
        tokio::time::timeout(LIMIT, answer)
            .await
            .map_err(|_| "Codex took too long to answer.".to_string())?
    }

    /// How a thread is, in the words of Claude Code's list. `None` when the
    /// server doesn't have it open.
    async fn thread(&mut self, id: &str) -> Option<Session> {
        // Without its turns: nothing that was said is asked for.
        let said = self
            .call("thread/read", json!({ "threadId": id }))
            .await
            .ok()?;
        session(&said["thread"])
    }

    pub async fn sessions(&mut self) -> Result<Vec<Session>, String> {
        let open = self.call("thread/loaded/list", json!({})).await?;
        let ids = open["data"]
            .as_array()
            .ok_or("Codex's list wasn't one Outrein can read.")?;
        let mut all = Vec::new();
        for id in ids.iter().filter_map(Value::as_str) {
            all.extend(self.thread(id).await);
        }
        Ok(all)
    }

    /// Starts a thread that may write only in `folder` and where temporary
    /// files go, has no network, and asks the person for anything more. When
    /// Codex says it would be otherwise, it gets no task. Says the thread's id.
    pub async fn start(
        &mut self,
        project: &str,
        folder: &Path,
        name: &str,
        text: &str,
    ) -> Result<String, String> {
        // Codex would trust the project by itself, and write that down.
        let seen = json!({ "cwd": folder, "includeLayers": false, "excludeOrigins": true });
        let config = self.call("config/read", seen).await?;
        if config["config"]["projects"][project]["trust_level"] != "trusted" {
            return Err(NOT_TRUSTED.into());
        }
        let made = self.call("thread/start", asks(folder)).await?;
        if !locked(&made) {
            return Err(
                "Codex's settings don't let Roost keep it inside the copy, so nothing was started. Copy the task instead."
                    .into(),
            );
        }
        let id = made["thread"]["id"]
            .as_str()
            .filter(|id| is_id(id))
            .ok_or("Codex didn't say which thread it started.")?
            .to_string();
        // Without a name it still runs.
        let _ = self
            .call("thread/name/set", json!({ "threadId": id, "name": name }))
            .await;
        let say = json!([{ "type": "text", "text": text }]);
        self.call("turn/start", json!({ "threadId": id, "input": say }))
            .await?;
        Ok(id)
    }

    /// Ends what a thread does now, and the commands it left running.
    pub async fn stop(&mut self, id: &str) -> Result<(), String> {
        if !matches!(self.thread(id).await, Some(s) if s.status != "idle") {
            return Ok(());
        }
        let ask = json!({ "threadId": id, "limit": 1, "sortDirection": "desc", "itemsView": "notLoaded" });
        let turns = self.call("thread/turns/list", ask).await?;
        let turn = turns["data"][0]["id"]
            .as_str()
            .ok_or("Codex didn't say what it is doing. Stop it in Codex.")?;
        self.call("turn/interrupt", json!({ "threadId": id, "turnId": turn }))
            .await?;
        self.call(
            "thread/backgroundTerminals/clean",
            json!({ "threadId": id }),
        )
        .await?;
        Ok(())
    }
}

pub const NOT_TRUSTED: &str = "not trusted";

/// What a thread is started with. The person chose this for Codex: it works by
/// itself inside its copy, and asks them before anything else. Their own
/// settings for the lock may be wider, so those are set here too.
fn asks(folder: &Path) -> Value {
    json!({
        "cwd": folder,
        "sandbox": "workspace-write",
        "approvalPolicy": "on-request",
        // Not another model in their place.
        "approvalsReviewer": "user",
        "config": { "sandbox_workspace_write": { "network_access": false, "writable_roots": [] } },
    })
}

/// Whether the thread is as it was asked for.
fn locked(made: &Value) -> bool {
    let lock = &made["sandbox"];
    lock["type"] == "workspaceWrite"
        && lock["networkAccess"] == false
        && lock["writableRoots"].as_array().is_some_and(Vec::is_empty)
        && made["approvalPolicy"] == "on-request"
        && made["approvalsReviewer"] == "user"
}

fn session(thread: &Value) -> Option<Session> {
    let flags = thread["status"]["activeFlags"].as_array();
    let has = |flag: &str| flags.is_some_and(|f| f.iter().any(|f| f == flag));
    let status = match thread["status"]["type"].as_str()? {
        "active" if flags.is_some_and(|f| !f.is_empty()) => "waiting",
        "active" => "busy",
        "idle" => "idle",
        "systemError" => "failed",
        _ => return None,
    };
    Some(Session {
        pid: None,
        session_id: thread["id"].as_str()?.into(),
        cwd: thread["cwd"].as_str().unwrap_or_default().into(),
        name: thread["name"].as_str().unwrap_or_default().into(),
        status: status.into(),
        waiting_for: if has("waitingOnApproval") {
            "permission prompt"
        } else if has("waitingOnUserInput") {
            "input needed"
        } else {
            ""
        }
        .into(),
    })
}

/// A thread's id is a UUID. Nothing else ever reaches a command.
pub fn is_id(word: &str) -> bool {
    word.len() == 36
        && word.char_indices().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == '-'
            } else {
                matches!(c, '0'..='9' | 'a'..='f')
            }
        })
}

/// The threads that are open on the server. None when it doesn't run.
pub async fn sessions() -> Result<Vec<Session>, String> {
    match connect().await? {
        Some(mut s) => s.sessions().await,
        None => Ok(Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    const ID: &str = "01a2d0b2-e158-7f30-9fe8-d5414b363993";

    /// A server that answers with `say`, and the calls it got.
    async fn with(
        say: impl Fn(&str) -> Value + Send + 'static,
    ) -> (Server<tokio::io::DuplexStream>, Arc<Mutex<Vec<Value>>>) {
        let (near, far) = tokio::io::duplex(1 << 20);
        let got = Arc::new(Mutex::new(Vec::new()));
        let kept = got.clone();
        tokio::spawn(async move {
            let mut far = far;
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                head.push(far.read_u8().await.unwrap());
            }
            far.write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n")
                .await
                .unwrap();
            loop {
                let Ok(_) = far.read_u8().await else { return };
                let size = match far.read_u8().await.unwrap() & 0x7f {
                    126 => far.read_u16().await.unwrap() as usize,
                    127 => far.read_u64().await.unwrap() as usize,
                    n => n as usize,
                };
                let mut mask = [0; 4];
                far.read_exact(&mut mask).await.unwrap();
                let mut text = vec![0; size];
                far.read_exact(&mut text).await.unwrap();
                for (i, b) in text.iter_mut().enumerate() {
                    *b ^= mask[i % 4];
                }
                let Ok(ask) = serde_json::from_slice::<Value>(&text) else {
                    continue;
                };
                kept.lock().unwrap().push(ask.clone());
                let (Some(id), Some(method)) = (ask["id"].as_u64(), ask["method"].as_str()) else {
                    continue;
                };
                // First a ping, and a question with the same number, which is
                // for the person. The answer comes in two parts.
                let question = json!({ "id": id, "method": "item/commandExecution/requestApproval", "params": {} });
                let mut answer = say(method);
                answer["id"] = id.into();
                let (question, answer) = (question.to_string(), answer.to_string());
                let (a, b) = answer.as_bytes().split_at(3);
                let mut out = vec![0x89, 1, b'x'];
                for (kind, part) in [(0x81, question.as_bytes()), (0x01, a), (0x80, b)] {
                    out.extend([kind, 126]);
                    out.extend((part.len() as u16).to_be_bytes());
                    out.extend(part);
                }
                far.write_all(&out).await.unwrap();
            }
        });
        (Server::greet(near).await.unwrap(), got)
    }

    fn made() -> Value {
        json!({ "thread": { "id": ID }, "approvalPolicy": "on-request", "approvalsReviewer": "user",
            "sandbox": { "type": "workspaceWrite", "writableRoots": [], "networkAccess": false } })
    }

    fn methods(got: &Mutex<Vec<Value>>) -> Vec<String> {
        let got = got.lock().unwrap();
        got.iter()
            .filter_map(|g| Some(g["method"].as_str()?.to_string()))
            .filter(|m| !m.starts_with("initialize"))
            .collect()
    }

    /// Starts one, where Codex trusts `/garden` that much and makes `thread`.
    async fn try_start(
        trust: &str,
        thread: Value,
        text: &str,
    ) -> (Result<String, String>, Vec<Value>, Vec<String>) {
        let trust = json!({ "/garden": { "trust_level": trust } });
        let (mut s, got) = with(move |m| match m {
            "config/read" => json!({ "result": { "config": { "projects": trust } } }),
            "thread/start" => json!({ "result": thread }),
            _ => json!({ "result": {} }),
        })
        .await;
        let out = s.start("/garden", Path::new("/copy"), "Name", text).await;
        let all = got.lock().unwrap().clone();
        (out, all, methods(&got))
    }

    #[tokio::test]
    async fn it_starts_locked_in_and_every_question_is_left_to_the_person() {
        // Longer than a short frame, and nothing in it is read as anything else.
        let text = format!("--yolo $(rm -rf ~) \"é\"\n{}", "x".repeat(70_000));
        let (id, got, calls) = try_start("trusted", made(), &text).await;
        assert_eq!(id.unwrap(), ID);
        assert_eq!(
            calls,
            [
                "config/read",
                "thread/start",
                "thread/name/set",
                "turn/start"
            ]
        );
        let of = |m: &str| got.iter().find(|g| g["method"] == m).unwrap()["params"].clone();
        let start = of("thread/start");
        assert_eq!(start["cwd"], "/copy");
        assert_eq!(start["sandbox"], "workspace-write");
        assert_eq!(start["approvalPolicy"], "on-request");
        assert_eq!(start["approvalsReviewer"], "user");
        let lock = &start["config"]["sandbox_workspace_write"];
        assert_eq!(
            *lock,
            json!({ "network_access": false, "writable_roots": [] })
        );
        assert_eq!(of("turn/start")["input"][0]["text"], text);
        // Codex asked with each answer, and nothing was ever said to that.
        assert!(
            got.iter()
                .all(|g| g.get("result").is_none() && g.get("error").is_none())
        );
    }

    #[tokio::test]
    async fn a_project_that_is_not_trusted_starts_no_thread() {
        for trust in ["untrusted", ""] {
            let (e, _, calls) = try_start(trust, made(), "x").await;
            assert_eq!(e.unwrap_err(), NOT_TRUSTED);
            assert_eq!(calls, ["config/read"]);
        }
    }

    #[tokio::test]
    async fn a_wider_lock_or_another_reviewer_gets_no_task() {
        for (at, other) in [
            ("/sandbox/type", json!("dangerFullAccess")),
            ("/sandbox/networkAccess", json!(true)),
            ("/sandbox/writableRoots", json!(["/home"])),
            ("/approvalPolicy", json!("never")),
            ("/approvalsReviewer", json!("auto_review")),
        ] {
            let mut wide = made();
            *wide.pointer_mut(at).unwrap() = other;
            let (e, _, calls) = try_start("trusted", wide, "x").await;
            assert!(e.unwrap_err().contains("inside the copy"), "{at}");
            assert!(!calls.contains(&"turn/start".to_string()));
        }
    }

    #[tokio::test]
    async fn only_a_thread_at_work_is_stopped_with_the_commands_it_left() {
        let stop = async |status: Value| {
            let (mut s, got) = with(move |m| match m {
                "thread/read" => json!({ "result": { "thread": { "id": ID, "status": status } } }),
                "thread/turns/list" => json!({ "result": { "data": [{ "id": "t9" }] } }),
                _ => json!({ "result": {} }),
            })
            .await;
            s.stop(ID).await.unwrap();
            methods(&got)
        };
        let waits = json!({ "type": "active", "activeFlags": ["waitingOnApproval"] });
        assert_eq!(
            stop(waits).await[1..],
            [
                "thread/turns/list",
                "turn/interrupt",
                "thread/backgroundTerminals/clean"
            ]
        );
        assert_eq!(stop(json!({ "type": "idle" })).await, ["thread/read"]);
        assert_eq!(stop(json!({ "type": "notLoaded" })).await, ["thread/read"]);
    }

    #[test]
    fn a_status_is_put_in_the_words_of_the_other_list() {
        let of = |status: Value| {
            session(
                &json!({ "id": ID, "cwd": "/copy", "name": "Labels", "preview": "PRIVATE", "status": status }),
            )
        };
        let active = |flags: &[&str]| {
            let s = of(json!({ "type": "active", "activeFlags": flags })).unwrap();
            (s.status, s.waiting_for)
        };
        assert_eq!(active(&[]), ("busy".into(), String::new()));
        assert_eq!(
            active(&["waitingOnApproval"]),
            ("waiting".into(), "permission prompt".into())
        );
        assert_eq!(
            active(&["waitingOnUserInput"]),
            ("waiting".into(), "input needed".into())
        );
        assert_eq!(of(json!({ "type": "idle" })).unwrap().status, "idle");
        assert!(of(json!({ "type": "notLoaded" })).is_none());
        assert!(!format!("{:?}", of(json!({ "type": "idle" }))).contains("PRIVATE"));
    }

    #[test]
    fn only_a_thread_id_is_one() {
        assert!(is_id(ID));
        for bad in [
            "",
            "--last",
            "60f79f07",
            "01a2d0b2-e158-7f30-9fe8-d5414b36399;",
            "01a2d0b2-e158-7f30-9fe8-d5414b3639931",
        ] {
            assert!(!is_id(bad));
        }
    }
}
