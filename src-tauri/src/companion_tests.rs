use super::*;
use crate::agent::tests::{fake_ollama_with, state_for};
use std::sync::{Arc, Mutex};

fn reply(words: &[&str]) -> String {
    let mut lines: Vec<String> = words
        .iter()
        .map(|w| json!({ "message": { "role": "assistant", "content": w }, "done": false }))
        .map(|v| v.to_string())
        .collect();
    lines.push(
        json!({ "message": { "role": "assistant", "content": "" }, "done": true }).to_string(),
    );
    lines.join("\n") + "\n"
}

fn installed(names: &[&str]) -> Value {
    names
        .iter()
        .map(|n| json!({ "name": n, "size": 1_000 }))
        .collect()
}

/// Makes "sound" that says what was asked for, without a model.
#[derive(Default)]
struct Parrot {
    mute: bool,
    /// What goes wrong at the second piece.
    trouble: Option<No>,
    /// Never gets past the first piece.
    stuck: bool,
    said: RefCell<Vec<String>>,
}

impl Mouth for Parrot {
    fn voices(&self) -> Vec<Voice> {
        let names = if self.mute {
            vec![]
        } else {
            vec!["Heart", "Emma"]
        };
        let voice = |name: &str| Voice {
            id: format!("kokoro:{name}"),
            name: name.into(),
            language: "en-US".into(),
            quality: speak::Quality::Natural,
        };
        names.into_iter().map(voice).collect()
    }

    fn warm(&self) -> LocalBoxFuture<'_, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn sound<'a>(
        &'a self,
        text: &'a str,
        voice: &'a str,
        speed: f32,
    ) -> LocalBoxFuture<'a, Result<Sound, No>> {
        Box::pin(async move {
            let second = !self.said.borrow().is_empty();
            if second && self.stuck {
                std::future::pending::<()>().await;
            }
            if let Some(no) = self.trouble.clone().filter(|_| second) {
                return Err(no);
            }
            let said = format!("{voice} {speed} {text}");
            self.said.borrow_mut().push(said.clone());
            Ok(Sound::new(said.into_bytes()))
        })
    }
}

/// A companion with a pretend other app at the end of the line.
struct App {
    to: Option<mpsc::UnboundedSender<String>>,
    from: mpsc::UnboundedReceiver<Value>,
}

impl App {
    fn send(&self, line: Value) {
        self.to.as_ref().unwrap().send(line.to_string()).unwrap();
    }

    async fn next(&mut self) -> Value {
        tokio::time::timeout(Duration::from_secs(20), self.from.recv())
            .await
            .expect("an answer in time")
            .expect("the companion is still there")
    }

    /// Sends a request and returns its text and its last line.
    async fn ask(&mut self, line: Value) -> (String, Value) {
        let id = line["id"].clone();
        self.send(line);
        let mut text = String::new();
        loop {
            let line = self.next().await;
            assert_eq!(line["id"], id);
            match line["type"].as_str().unwrap() {
                "text" => text += line["text"].as_str().unwrap(),
                _ => return (text, line),
            }
        }
    }
}

/// Runs `test` against a companion that was greeted, and waits for it to end
/// once the test closes its input.
async fn with(state: &AppState, test: impl AsyncFnOnce(&mut App)) {
    with_voice(state, &Parrot::default(), test).await;
}

async fn with_voice(state: &AppState, mouth: &Parrot, test: impl AsyncFnOnce(&mut App)) {
    let (to, lines) = mpsc::unbounded_channel();
    let (out, from) = mpsc::unbounded_channel();
    let say = move |line: Value| {
        let _ = out.send(line);
    };
    let mut app = App { to: Some(to), from };
    let serve = serve(state, mouth, lines, &say);
    let test = async {
        let (_, hello) = app
            .ask(json!({ "id": 0, "type": "hello", "version": VERSION }))
            .await;
        assert_eq!(hello["type"], "hello");
        test(&mut app).await;
        app.to = None;
    };
    tokio::time::timeout(Duration::from_secs(60), async { tokio::join!(serve, test) })
        .await
        .expect("it ends when its input closes");
}

fn chats(state: &AppState) -> Vec<db::Conversation> {
    db::list_conversations(&state.db.lock().unwrap()).unwrap()
}

fn chat_requests(seen: &Arc<Mutex<Vec<String>>>) -> Vec<Value> {
    let seen = seen.lock().unwrap();
    seen.iter()
        .filter_map(|b| serde_json::from_str::<Value>(b).ok())
        .filter(|b| b["messages"].is_array())
        .collect()
}

fn set_assistant(state: &AppState, name: &str, prompt: &str, model: &str) {
    let conn = state.db.lock().unwrap();
    conn.execute(
        "UPDATE profiles SET name = ?1, system_prompt = ?2, model = ?3 WHERE id = (SELECT id FROM profiles LIMIT 1)",
        [name, prompt, model],
    )
    .unwrap();
}

#[tokio::test]
async fn an_answer_comes_word_by_word_and_the_chat_goes_on() {
    let (url, seen) = fake_ollama_with(
        vec![reply(&["Hello", " there."]), reply(&["Still here."])],
        Some(installed(&["m"])),
    )
    .await;
    let state = state_for(&url);
    with(&state, async |app| {
        let (text, done) = app
            .ask(json!({ "id": 1, "type": "ask", "text": "Hi", "job": "You are Wren." }))
            .await;
        assert_eq!(text, "Hello there.");
        assert_eq!(done["type"], "done", "{done}");
        assert_eq!(done["saved"], true);
        let again = json!({ "id": 2, "type": "ask", "text": "And now?", "chat": done["chat"] });
        let (text, more) = app.ask(again).await;
        assert_eq!(text, "Still here.");
        assert_eq!(more["chat"], done["chat"]);
    })
    .await;

    let sent = chat_requests(&seen);
    let said: Vec<_> = sent[1]["messages"].as_array().unwrap()[1..]
        .iter()
        .map(|m| m["content"].as_str().unwrap())
        .collect();
    assert_eq!(said, ["Hi", "Hello there.", "And now?"]);
    let system = sent[0]["messages"][0]["content"].as_str().unwrap();
    assert!(system.starts_with("You are Wren.") && system.contains("read aloud"));
    assert_eq!(sent[0]["think"], false);

    let kept = chats(&state);
    assert_eq!((kept.len(), kept[0].title.as_str()), (1, "Hi"));
    let messages = db::list_messages(&state.db.lock().unwrap(), &kept[0].id).unwrap();
    assert_eq!(messages.len(), 4);
}

#[tokio::test]
async fn a_chat_that_is_not_kept_never_reaches_the_disk() {
    let (url, seen) = fake_ollama_with(
        vec![reply(&["One."]), reply(&["Two."])],
        Some(installed(&["m"])),
    )
    .await;
    let state = state_for(&url);
    with(&state, async |app| {
        let ask = json!({ "id": 1, "type": "ask", "text": "Secret", "save": false });
        let (_, done) = app.ask(ask).await;
        assert_eq!(done["saved"], false);
        let chat = done["chat"].clone();
        let again = json!({ "id": 2, "type": "ask", "text": "More", "save": false, "chat": chat });
        app.ask(again).await;
        // Turning saving on doesn't bring the earlier words along.
        let kept = json!({ "id": 3, "type": "ask", "text": "Now", "chat": chat });
        assert_eq!(app.ask(kept).await.1["code"], "no-chat");
    })
    .await;
    assert!(chat_requests(&seen)[1].to_string().contains("Secret"));
    let conn = state.db.lock().unwrap();
    for table in ["conversations", "messages"] {
        let rows: i64 = conn
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0, "{table}");
    }
}

#[tokio::test]
async fn only_a_model_on_this_mac_answers() {
    let (url, seen) = fake_ollama_with(
        vec![reply(&["Home."])],
        Some(installed(&["big:cloud", "m"])),
    )
    .await;
    let state = state_for(&url);
    profiles::install_starters(&state.db.lock().unwrap()).unwrap();
    set_assistant(&state, "Tester", "You write.", "ollama::big:cloud");
    with(&state, async |app| {
        let (_, ready) = app.ask(json!({ "id": 1, "type": "list" })).await;
        assert_eq!(ready["type"], "ready");
        let all = ready["assistants"].as_array().unwrap();
        let tester = all.iter().find(|a| a["name"] == "Tester").unwrap();
        assert_eq!(tester["model"], "ollama::m");
        let ask = json!({ "id": 2, "type": "ask", "text": "Hi", "assistant": "tester" });
        let (text, done) = app.ask(ask).await;
        assert_eq!(
            (text.as_str(), &done["model"]),
            ("Home.", &json!("ollama::m"))
        );
    })
    .await;
    let sent = chat_requests(&seen);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["model"], "m");
    assert!(sent[0]["messages"][0].to_string().contains("You write."));

    // Even asked for by name, and even for work a person started.
    let say = |_| {};
    let companion = Companion {
        state: &state,
        say: &say,
        mouth: &Parrot::default(),
        passing: RefCell::default(),
        begun: RefCell::default(),
        models: RefCell::default(),
        turn: tokio::sync::Mutex::new(()),
        breath: tokio::sync::Mutex::new(()),
    };
    let asked = place::asked(async { companion.client("ollama::big:cloud").is_err() });
    assert!(asked.await);
}

#[tokio::test]
async fn it_only_talks() {
    let call = json!({ "message": { "role": "assistant", "content": "", "tool_calls": [
        { "function": { "name": "run_shell", "arguments": { "command": "touch gone" } } }
    ] }, "done": true });
    let (url, seen) = fake_ollama_with(vec![format!("{call}\n")], Some(installed(&["m"]))).await;
    let state = state_for(&url);
    with(&state, async |app| {
        let ask = json!({ "id": 1, "type": "ask", "text": "Create me an assistant that cooks" });
        let (text, end) = app.ask(ask).await;
        assert_eq!((text.as_str(), &end["code"]), ("", &json!("no-answer")));
    })
    .await;
    let sent = chat_requests(&seen);
    assert_eq!(sent.len(), 1, "a tool call is not run or answered");
    assert!(sent[0]["tools"].is_null());
    assert!(chats(&state).is_empty(), "no answer leaves nothing behind");
}

#[tokio::test]
async fn thinking_is_not_said_or_kept() {
    let (url, seen) = fake_ollama_with(
        vec![reply(&["<thi", "nk>hmm</think>\n\n", "Four", "."])],
        Some(installed(&["m"])),
    )
    .await;
    let state = state_for(&url);
    with(&state, async |app| {
        let ask = json!({ "id": 1, "type": "ask", "text": "2+2?", "think": true });
        assert_eq!(app.ask(ask).await.0, "Four.");
    })
    .await;
    assert_eq!(chat_requests(&seen)[0]["think"], true);
    let id = &chats(&state)[0].id;
    let messages = db::list_messages(&state.db.lock().unwrap(), id).unwrap();
    assert_eq!(messages[1].content, "Four.");
}

/// Says one word and then nothing more, and counts the callers that hang up.
async fn slow_ollama() -> (String, Arc<Mutex<usize>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", server.local_addr().unwrap());
    let gone = Arc::new(Mutex::new(0));
    let count = gone.clone();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = server.accept().await {
            let count = count.clone();
            tokio::spawn(async move {
                let mut buf = vec![0; 65_536];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                if !buf[..n].starts_with(b"POST /api/chat") {
                    let models = json!({ "models": installed(&["m"]) }).to_string();
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        models.len()
                    );
                    let _ = sock.write_all((head + &models).as_bytes()).await;
                    return;
                }
                let word =
                    json!({ "message": { "role": "assistant", "content": "Well" }, "done": false });
                let head = "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\n\r\n";
                let _ = sock.write_all(format!("{head}{word}\n").as_bytes()).await;
                while sock.read(&mut buf).await.unwrap_or(0) > 0 {}
                *count.lock().unwrap() += 1;
            });
        }
    });
    (url, gone)
}

async fn hung_up(gone: &Arc<Mutex<usize>>, wanted: usize) {
    for _ in 0..500 {
        if *gone.lock().unwrap() >= wanted {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the model was left writing");
}

#[tokio::test]
async fn stop_ends_the_answer_and_the_model() {
    let (url, gone) = slow_ollama().await;
    let state = state_for(&url);
    with(&state, async |app| {
        app.send(json!({ "id": 1, "type": "ask", "text": "Go on" }));
        assert_eq!(app.next().await["text"], "Well");
        // One that is still waiting for its turn can be stopped too.
        app.send(json!({ "id": 2, "type": "ask", "text": "Next" }));
        app.send(json!({ "id": 3, "type": "stop", "of": 2 }));
        app.send(json!({ "id": 4, "type": "stop", "of": 1 }));
        let mut ends = HashMap::new();
        while ends.len() < 4 {
            let line = app.next().await;
            assert_eq!(line["type"], "done", "{line}");
            ends.insert(line["id"].as_u64().unwrap(), line);
        }
        assert_eq!(ends[&1]["stopped"], true);
        assert_eq!(ends[&2]["stopped"], true);
        assert!(ends[&2]["chat"].is_null());
        hung_up(&gone, 1).await;
    })
    .await;
    let kept = chats(&state);
    assert_eq!(kept.len(), 1, "what was said before the stop is kept");
}

#[tokio::test]
async fn it_ends_when_the_other_app_goes_away() {
    let (url, gone) = slow_ollama().await;
    let state = state_for(&url);
    with(&state, async |app| {
        app.send(json!({ "id": 1, "type": "ask", "text": "Go on" }));
        assert_eq!(app.next().await["text"], "Well");
    })
    .await;
    hung_up(&gone, 1).await;
    assert!(chats(&state).is_empty());
}

#[tokio::test]
async fn what_it_cannot_do_has_a_code() {
    let (url, _) = fake_ollama_with(vec![], Some(json!([]))).await;
    let state = state_for(&url);
    let long = "a".repeat(LONGEST_QUESTION + 1);
    with(&state, async |app| {
        for (i, (line, code)) in [
            (json!({ "type": "ask", "text": "Hi" }), "no-model"),
            (json!({ "type": "warm" }), "no-model"),
            (
                json!({ "type": "ask", "text": "Hi", "assistant": "Nobody" }),
                "no-assistant",
            ),
            (
                json!({ "type": "ask", "text": "Hi", "chat": "someone-elses" }),
                "no-chat",
            ),
            (json!({ "type": "ask", "text": long }), "too-long"),
            (json!({ "type": "ask", "text": " " }), "bad-request"),
            (json!({ "type": "fly" }), "bad-request"),
            (json!({ "type": "hello", "version": 99 }), "version"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut line = line;
            line["id"] = json!(i + 1);
            let (_, end) = app.ask(line).await;
            assert_eq!(
                (&end["type"], &end["code"]),
                (&json!("problem"), &json!(code))
            );
        }
    })
    .await;
}

/// The pieces of a `say`, decoded, and its last line.
async fn hear(app: &mut App, line: Value) -> (Vec<String>, Value) {
    app.send(line);
    let mut heard = Vec::new();
    loop {
        let line = app.next().await;
        if line["type"] != "sound" {
            return (heard, line);
        }
        let wav = B64.decode(line["wav"].as_str().unwrap()).unwrap();
        let wav = String::from_utf8(wav).unwrap();
        assert!(wav.ends_with(line["text"].as_str().unwrap()));
        heard.push(wav);
    }
}

#[tokio::test]
async fn text_comes_back_as_sound_in_pieces() {
    let (url, _) = fake_ollama_with(vec![], Some(installed(&["m"]))).await;
    let state = state_for(&url);
    with(&state, async |app| {
        let (_, ready) = app.ask(json!({ "id": 1, "type": "list" })).await;
        assert_eq!(
            ready["voices"][1],
            json!({ "id": "kokoro:Emma", "name": "Emma", "language": "en-US" })
        );
        let say = json!({ "id": 2, "type": "say", "text": "Hi there. Sit down.", "voice": "emma", "speed": 9 });
        let (heard, done) = hear(app, say).await;
        assert_eq!(heard, ["kokoro:Emma 1.4 Hi there.", "kokoro:Emma 1.4 Sit down."]);
        assert_eq!((&done["type"], &done["voice"]), (&json!("done"), &json!("kokoro:Emma")));
        let say = json!({ "id": 3, "type": "say", "text": "Bye." });
        assert_eq!(hear(app, say).await.0, ["kokoro:Heart 1 Bye."]);
    })
    .await;
    assert!(chats(&state).is_empty());
}

#[tokio::test]
async fn a_voice_that_cannot_speak_says_why() {
    let state = state_for("http://127.0.0.1:1");
    let say = |id: u32, text: &str| json!({ "id": id, "type": "say", "text": text });
    with(&state, async |app| {
        let mut wrong = say(1, "Hi.");
        wrong["voice"] = json!("Zoe");
        assert_eq!(hear(app, wrong).await.1["code"], "no-voice");
        assert_eq!(hear(app, say(2, " - ")).await.1["code"], "bad-request");
        let long = "a".repeat(LONGEST_SPEECH + 1);
        assert_eq!(hear(app, say(3, &long)).await.1["code"], "too-long");
    })
    .await;
    let mute = Parrot {
        mute: true,
        ..Parrot::default()
    };
    with_voice(&state, &mute, async |app| {
        assert_eq!(hear(app, say(1, "Hi.")).await.1["code"], "no-voice");
    })
    .await;
    for (no, code) in [(No::Loading, "loading"), (No::Failed("x".into()), "failed")] {
        let hoarse = Parrot {
            trouble: Some(no),
            ..Parrot::default()
        };
        with_voice(&state, &hoarse, async |app| {
            let (heard, end) = hear(app, say(1, "One. Two.")).await;
            assert_eq!((heard.len(), &end["code"]), (1, &json!(code)));
        })
        .await;
    }
}

#[tokio::test]
async fn it_speaks_while_the_model_writes_and_stops_at_once() {
    let (url, _) = slow_ollama().await;
    let state = state_for(&url);
    let stuck = Parrot {
        stuck: true,
        ..Parrot::default()
    };
    with_voice(&state, &stuck, async |app| {
        app.send(json!({ "id": 1, "type": "ask", "text": "Go on", "save": false }));
        assert_eq!(app.next().await["text"], "Well");
        app.send(json!({ "id": 2, "type": "say", "text": "Well. Then." }));
        assert_eq!(app.next().await["type"], "sound");
        app.send(json!({ "id": 3, "type": "say", "text": "Next." }));
        for (id, of) in [(4, 3), (5, 2)] {
            app.send(json!({ "id": id, "type": "stop", "of": of }));
            let mut ended = [app.next().await, app.next().await];
            ended.sort_by_key(|l| l["id"].as_u64());
            assert_eq!(
                (&ended[0]["id"], &ended[0]["stopped"]),
                (&json!(of), &json!(true))
            );
        }
    })
    .await;
    assert_eq!(stuck.said.borrow().len(), 1);
}

#[tokio::test]
async fn the_voice_loads_only_when_asked_for() {
    let (url, _) = fake_ollama_with(vec![reply(&[]), reply(&[])], Some(installed(&["m"]))).await;
    let state = state_for(&url);
    with(&state, async |app| {
        let (_, done) = app.ask(json!({ "id": 1, "type": "warm" })).await;
        assert_eq!(
            (&done["model"], &done["voice"]),
            (&json!("ollama::m"), &json!(false))
        );
        let (_, done) = app
            .ask(json!({ "id": 2, "type": "warm", "voice": true }))
            .await;
        assert_eq!(done["voice"], true);
    })
    .await;
}

#[tokio::test]
async fn without_the_app_nobody_is_sent_to_it() {
    let (url, seen) = fake_ollama_with(
        vec![reply(&["Yes."]), reply(&["Yes."])],
        Some(installed(&["m"])),
    )
    .await;
    let state = state_for(&url);
    with(&state, async |app| {
        app.ask(json!({ "id": 1, "type": "ask", "text": "Hi" }))
            .await;
        let hello = json!({ "id": 2, "type": "hello", "version": VERSION, "standalone": true });
        app.ask(hello).await;
        app.ask(json!({ "id": 3, "type": "ask", "text": "Hi" }))
            .await;
    })
    .await;
    let sent = chat_requests(&seen);
    let system = |i: usize| sent[i]["messages"][0]["content"].as_str().unwrap();
    assert!(system(0).contains("suggest doing it in Outrein"));
    assert!(!system(1).contains("Outrein"), "{}", system(1));
    assert!(system(1).contains("read aloud") && system(1).contains("say so"));
}

#[tokio::test]
async fn hello_comes_first() {
    let state = state_for("http://127.0.0.1:1");
    let (to, lines) = mpsc::unbounded_channel();
    to.send("not json".to_string()).unwrap();
    to.send(json!({ "id": 7, "type": "list" }).to_string())
        .unwrap();
    drop(to);
    let said = RefCell::new(Vec::new());
    serve(&state, &Parrot::default(), lines, &|line| {
        said.borrow_mut().push(line)
    })
    .await;
    let said = said.into_inner();
    assert_eq!(said.len(), 2);
    assert!(said.iter().all(|l| l["code"] == "bad-request"));
    assert_eq!((&said[0]["id"], &said[1]["id"]), (&Value::Null, &json!(7)));
}

#[test]
fn an_old_chat_keeps_its_end() {
    let all: Vec<ChatMessage> = ["user", "assistant", "user", "assistant"]
        .iter()
        .map(|r| ChatMessage::text(r, "word ".repeat(40)))
        .collect();
    let one = context::estimate_tokens(&all[0].content);
    assert_eq!(latest(&all, one * 4).0.len(), 4);
    let (end, used) = latest(&all, one * 3);
    assert_eq!((end.len(), used), (2, one * 2));
    assert_eq!(latest(&all, 0).0.len(), 0);
}

#[tokio::test]
async fn the_model_is_one_that_answers_quickly() {
    let sizes = json!([
        { "name": "huge", "size": 900 },
        { "name": "mid", "size": 90 },
        { "name": "small", "size": 9 },
    ]);
    let (url, _) = fake_ollama_with(vec![], Some(sizes)).await;
    let servers = backend::load(&state_for(&url).db.lock().unwrap()).unwrap();
    let ollama = servers.into_iter().filter(|s| s.id == "ollama").collect();
    let mut here = backend::list_within(ollama, LISTING).await.models;
    let last = ["ollama::gone", "ollama::huge", "small"].map(String::from);

    let own = pick(Some("ollama::huge"), &last, &here, 100);
    assert_eq!(own.as_deref(), Some("ollama::huge"));
    let recent = pick(Some("ollama::gone"), &last, &here, 100);
    assert_eq!(recent.as_deref(), Some("ollama::small"));
    assert_eq!(pick(None, &[], &here, 100).as_deref(), Some("ollama::mid"));
    assert_eq!(pick(None, &[], &here, 1).as_deref(), Some("ollama::small"));
    assert_eq!(pick(None, &[], &[], 100), None);

    let small = here.iter_mut().find(|m| m.name == "small").unwrap();
    small.backend_id = crate::llamaengine::BACKEND_ID.into();
    assert_eq!(
        pick(None, &[], &here, 100).as_deref(),
        Some("ollama::small")
    );
}

#[tokio::test]
async fn saved_chats_can_be_listed_loaded_and_continued_after_a_restart() {
    let (url, seen) = fake_ollama_with(
        vec![reply(&["First."]), reply(&["Second."]), reply(&["Third."])],
        Some(installed(&["m"])),
    )
    .await;
    let state = state_for(&url);
    profiles::install_starters(&state.db.lock().unwrap()).unwrap();
    set_assistant(&state, "Wren", "You write.", "ollama::m");
    let assistant = profiles::list(&state.db.lock().unwrap())
        .unwrap()
        .into_iter()
        .find(|p| p.name == "Wren")
        .unwrap()
        .id;
    let mut chat = String::new();
    with(&state, async |app| {
        let ask = json!({ "id": 1, "type": "ask", "text": "Hello there", "assistant": "Wren" });
        let (_, done) = app.ask(ask).await;
        chat = done["chat"].as_str().unwrap().to_string();
        let (_, ready) = app.ask(json!({ "id": 2, "type": "chats" })).await;
        assert_eq!(ready["type"], "ready", "{ready}");
        let listed = ready["chats"].as_array().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0]["id"], chat);
        assert_eq!(listed[0]["title"], "Hello there");
        assert_eq!(listed[0]["assistant"], assistant);
        assert!(listed[0]["updated"].as_str().unwrap().len() > 8);
        assert_eq!(ready["more"], false);
    })
    .await;

    with(&state, async |app| {
        let (_, ready) = app.ask(json!({ "id": 1, "type": "chats" })).await;
        assert_eq!(ready["chats"][0]["id"], chat);
        let (_, loaded) = app
            .ask(json!({ "id": 2, "type": "load", "chat": chat }))
            .await;
        assert_eq!(loaded["type"], "done", "{loaded}");
        assert_eq!(loaded["chat"], chat);
        assert_eq!(loaded["assistant"], assistant);
        assert_eq!(
            loaded["messages"],
            json!([
                { "role": "user", "text": "Hello there" },
                { "role": "assistant", "text": "First." }
            ])
        );
        let again = json!({ "id": 3, "type": "ask", "text": "And now?", "chat": chat });
        let (text, more) = app.ask(again).await;
        assert_eq!(text, "Second.");
        assert_eq!(more["chat"], chat);
    })
    .await;

    with(&state, async |app| {
        // Continuing after a restart does not need load first.
        let again = json!({ "id": 1, "type": "ask", "text": "Once more", "chat": chat });
        assert_eq!(app.ask(again).await.0, "Third.");
        let (_, ready) = app
            .ask(json!({ "id": 2, "type": "chats", "limit": 1, "offset": 0 }))
            .await;
        assert_eq!(ready["chats"].as_array().unwrap().len(), 1);
    })
    .await;

    let sent = chat_requests(&seen);
    let said: Vec<_> = sent[2]["messages"].as_array().unwrap()[1..]
        .iter()
        .map(|m| m["content"].as_str().unwrap())
        .collect();
    assert_eq!(
        said,
        ["Hello there", "First.", "And now?", "Second.", "Once more"]
    );
}

#[tokio::test]
async fn chats_from_the_app_unsaved_deleted_or_busy_stay_out() {
    let (url, _) = fake_ollama_with(
        vec![reply(&["Kept."]), reply(&["Gone."])],
        Some(installed(&["m"])),
    )
    .await;
    let state = state_for(&url);
    let app_chat = {
        let conn = state.db.lock().unwrap();
        let chat = db::create_conversation(&conn, Some("ollama::m".into()), None).unwrap();
        db::insert_message(&conn, &chat.id, "user", "From the app", None).unwrap();
        chat.id
    };
    let mut saved = String::new();
    with(&state, async |app| {
        let (_, done) = app
            .ask(json!({ "id": 1, "type": "ask", "text": "Keep this" }))
            .await;
        saved = done["chat"].as_str().unwrap().to_string();
        let (_, secret) = app
            .ask(json!({ "id": 2, "type": "ask", "text": "Secret", "save": false }))
            .await;
        let unsaved = secret["chat"].as_str().unwrap().to_string();

        let (_, ready) = app.ask(json!({ "id": 3, "type": "chats" })).await;
        let ids: Vec<_> = ready["chats"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(ids, [saved.clone()]);
        assert!(!ids.iter().any(|id| id == &app_chat || id == &unsaved));

        for (i, chat) in [app_chat.as_str(), unsaved.as_str(), "missing"]
            .into_iter()
            .enumerate()
        {
            let load = json!({ "id": 10 + i, "type": "load", "chat": chat });
            assert_eq!(app.ask(load).await.1["code"], "no-chat");
            let ask = json!({ "id": 20 + i, "type": "ask", "text": "Hi", "chat": chat });
            assert_eq!(app.ask(ask).await.1["code"], "no-chat");
        }
    })
    .await;

    db::delete_conversation(&state.db.lock().unwrap(), &saved).unwrap();
    with(&state, async |app| {
        let (_, ready) = app.ask(json!({ "id": 1, "type": "chats" })).await;
        assert!(ready["chats"].as_array().unwrap().is_empty());
        assert_eq!(
            app.ask(json!({ "id": 2, "type": "load", "chat": saved }))
                .await
                .1["code"],
            "no-chat"
        );
        assert_eq!(
            app.ask(json!({ "id": 3, "type": "ask", "text": "Hi", "chat": saved }))
                .await
                .1["code"],
            "no-chat"
        );
    })
    .await;

    let (url, _) = fake_ollama_with(vec![reply(&["Busy."])], Some(installed(&["m"]))).await;
    let state = state_for(&url);
    let mut busy = String::new();
    with(&state, async |app| {
        let (_, done) = app
            .ask(json!({ "id": 1, "type": "ask", "text": "Hold this" }))
            .await;
        busy = done["chat"].as_str().unwrap().to_string();
    })
    .await;
    let held = crate::runtime::conversation_lock(&state, &busy).unwrap();
    with(&state, async |app| {
        assert_eq!(
            app.ask(json!({ "id": 1, "type": "load", "chat": busy }))
                .await
                .1["code"],
            "busy"
        );
        assert_eq!(
            app.ask(json!({ "id": 2, "type": "ask", "text": "Hi", "chat": busy }))
                .await
                .1["code"],
            "busy"
        );
        let (_, ready) = app.ask(json!({ "id": 3, "type": "chats" })).await;
        assert_eq!(ready["chats"][0]["id"], busy);
    })
    .await;
    drop(held);
}

#[test]
fn there_is_one_seat() {
    let dir = tempfile_dir();
    let seat = take_seat(&dir).unwrap();
    assert!(take_seat(&dir).is_err());
    drop(seat);
    assert!(take_seat(&dir).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

fn tempfile_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("outrein-seat-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn what_needs_me_is_answered_by_roost_and_a_model_can_go_on() {
    let (url, seen) = fake_ollama_with(
        vec![reply(&["The gate."]), reply(&["The gate."])],
        Some(installed(&["m"])),
    )
    .await;
    let t = crate::roost::notes::tests::Temp::new();
    let mut state = state_for(&url);
    state.data_dir = t.0.clone();
    let now = chrono::Utc::now().timestamp_millis();
    let note = json!({
        "version": 1, "from": "robin", "app": "Robin", "id": "j1", "title": "Paint the gate",
        "state": "waiting", "needs": "Which green?", "started": now, "time": now,
    });
    let dir = crate::roost::notes::dir(&state.data_dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("robin.j1.json"), note.to_string()).unwrap();

    with(&state, async |app| {
        for (id, save) in [(1, true), (3, false)] {
            let ask =
                json!({ "id": id, "type": "ask", "text": "Pip, what needs me?", "save": save });
            let (text, done) = app.ask(ask).await;
            assert!(text.starts_with("One thing needs you, from Robin."));
            assert!(text.contains("“Paint the gate”") && !text.contains("green"));
            assert_eq!((&done["type"], &done["model"]), (&json!("done"), &Value::Null));
            assert_eq!(done["saved"], save);
            let on = json!({ "id": id + 1, "type": "ask", "text": "Which one?", "save": save, "chat": done["chat"] });
            assert_eq!(app.ask(on).await.1["type"], "done");
        }
    })
    .await;

    // No model heard the question itself, and both follow-ups knew the work.
    let sent = chat_requests(&seen);
    assert_eq!(sent.len(), 2);
    for request in &sent {
        assert!(request["messages"].to_string().contains("Paint the gate"));
    }
    // The chat's own words leave the name to the step.
    let kept = chats(&state);
    assert_eq!(kept.len(), 1);
    let messages = db::list_messages(&state.db.lock().unwrap(), &kept[0].id).unwrap();
    let step = crate::roost::ask::STEP;
    for m in &messages {
        let is_step = m.role == "tool" && m.tool_name.as_deref() == Some(step);
        assert_eq!(
            m.content.contains("Paint the gate"),
            is_step,
            "{}",
            m.content
        );
        assert!(!m.content.contains("green"));
    }
    assert!(messages[3].content.starts_with("One thing") && messages[3].model.is_none());
}

#[tokio::test]
async fn an_app_without_outrein_does_not_claim_that_nothing_waits() {
    let (url, seen) = fake_ollama_with(vec![], Some(installed(&["m"]))).await;
    let state = state_for(&url);
    with(&state, async |app| {
        let hello = json!({ "id": 1, "type": "hello", "version": VERSION, "standalone": true });
        app.ask(hello).await;
        let ask = json!({ "id": 2, "type": "ask", "text": "What needs me?", "save": false });
        assert_eq!(app.ask(ask).await.0, aside::BLIND);
    })
    .await;
    assert!(chat_requests(&seen).is_empty());
}
