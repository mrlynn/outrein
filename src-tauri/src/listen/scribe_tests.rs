use super::super::Who;
use super::super::notes::tests::call;
use super::*;

const PART_ONE: &str = r#"{"title": "Beta date", "about": "They moved the beta.",
 "decided": [{"text": "The beta opens January 13", "time": "00:10"}],
 "follow_ups": [
   {"text": "Record the video", "owner": "Michael", "due": "Thursday", "time": "[00:20]"},
   {"text": "Hire a band", "owner": "Zelda", "due": "next year", "time": "47:11"}],
 "open": []}"#;
const PART_TWO: &str = r#"Here you go: {"title": "Later", "about": "They changed the date.",
 "decided": [{"text": "The beta opens January 20", "time": "10:00"}],
 "follow_ups": [{"text": "record the video.", "owner": "You", "due": "", "time": "10:05"}],
 "open": [{"text": "Who pays?", "time": "10:05"}]}"#;
const REVIEW: &str =
    r#"{"title": "Launch planning", "about": "The beta opens January 20.", "drop": ["1", 99]}"#;

/// A server that gives the answers in order and keeps what it was asked.
async fn server(answers: Vec<&'static str>) -> (String, Arc<Mutex<Vec<String>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let keep = seen.clone();
    tokio::spawn(async move {
        let mut answers = answers.into_iter();
        loop {
            let (mut sock, _) = listener.accept().await.unwrap();
            let (mut buf, mut chunk) = (Vec::new(), [0u8; 8192]);
            let text = loop {
                let n = sock.read(&mut chunk).await.unwrap();
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf).to_string();
                let long = text.to_ascii_lowercase();
                let long = long
                    .split("content-length:")
                    .nth(1)
                    .and_then(|v| v.lines().next()?.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                let head = text.find("\r\n\r\n").map(|h| h + 4);
                if n == 0 || head.is_some_and(|h| buf.len() >= h + long) {
                    break text;
                }
            };
            let (status, body) = if text.starts_with("POST /api/chat") {
                keep.lock().unwrap().push(text);
                match answers.next() {
                    Some(a) => (
                        "200 OK",
                        json!({ "message": { "role": "assistant", "content": a }, "done": true })
                            .to_string(),
                    ),
                    None => ("500 Down", r#"{"error":"out of memory"}"#.into()),
                }
            } else {
                ("200 OK", "{}".into())
            };
            let head = format!(
                "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            let _ = sock.write_all((head + &body).as_bytes()).await;
        }
    });
    (url, seen)
}

async fn desk(answers: Vec<&'static str>) -> (AppState, Arc<Mutex<Vec<String>>>) {
    let dir = std::env::temp_dir().join(format!("oh-notes-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let (url, seen) = server(answers).await;
    let state = AppState::open(dir).unwrap();
    {
        let conn = state.db.lock().unwrap();
        let mut servers = crate::backend::load(&conn).unwrap();
        servers
            .iter_mut()
            .find(|s| s.id == "ollama")
            .unwrap()
            .base_url = url;
        crate::backend::save(&conn, &servers).unwrap();
        let me = crate::memory::MemorySettings {
            name: "Michael".into(),
            ..Default::default()
        };
        crate::memory::save(&conn, me).unwrap();
    }
    (state, seen)
}

/// A call too long for one question, with a pause of ten minutes in it.
fn long_call(state: &AppState) -> String {
    let conn = state.db.lock().unwrap();
    let filler = "and so on ".repeat(600);
    let id = call(
        &conn,
        &[
            (Some(1), 10.0, "Is January thirteenth fine?"),
            (None, 20.0, "I can record the video on Thursday."),
            (Some(1), 30.0, &filler),
            (Some(1), 600.0, "January twentieth, then."),
            (None, 605.0, "I still have to record the video. Who pays?"),
            (Some(1), 610.0, &filler),
        ],
    );
    notes::ask(&conn, &id, Some("ollama::m"), false).unwrap();
    id
}

fn read(state: &AppState, id: &str) -> notes::Notes {
    notes::get(&state.db.lock().unwrap(), id).unwrap().unwrap()
}

#[tokio::test]
async fn a_long_call_is_read_in_parts_and_put_together() {
    let (state, seen) = desk(vec![PART_ONE, PART_TWO, REVIEW]).await;
    let id = long_call(&state);
    write_up(&state, &id, &|| {}).await;
    let got = read(&state, &id);
    assert_eq!(got.state, State::Done, "{:?}", got.problem);
    let lines: Vec<(Kind, &str, Option<&str>, Option<f64>)> = got
        .items
        .iter()
        .map(|i| (i.kind, i.text.as_str(), i.owner.as_deref(), i.at))
        .collect();
    assert_eq!(
        lines,
        [
            (Kind::Summary, "The beta opens January 20.", None, None),
            (
                Kind::Decided,
                "The beta opens January 20",
                None,
                Some(600.0)
            ),
            // The person's own name means them, and said twice is there once.
            (Kind::Todo, "Record the video", Some("You"), Some(20.0)),
            // Nobody said this name or this time.
            (Kind::Todo, "Hire a band", None, None),
            (Kind::Open, "Who pays?", None, Some(605.0)),
        ]
    );
    assert_eq!(got.items[2].due.as_deref(), Some("Thursday"));
    assert_eq!(got.items[3].due, None);
    let title = |state: &AppState| {
        crate::db::conversation_title_model(&state.db.lock().unwrap(), &id)
            .unwrap()
            .unwrap()
            .0
    };
    assert_eq!(title(&state), "Launch planning");
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 3);
    assert!(seen[0].contains("[00:10]") && !seen[0].contains("[10:00]"));
    assert!(seen[1].contains("[10:00]") && !seen[1].contains("[00:10]"));
    assert!(seen[0].contains("one part of a longer call"));
}

#[tokio::test]
async fn it_goes_on_where_it_broke_off_and_keeps_a_name_the_person_gave() {
    let (state, _) = desk(vec![PART_ONE]).await;
    let id = long_call(&state);
    crate::search::rename_by_person(&state.db.lock().unwrap(), &id, "Mine").unwrap();
    write_up(&state, &id, &|| {}).await;
    let got = read(&state, &id);
    assert_eq!(got.state, State::Failed);
    assert_eq!((got.parts_done, got.parts_total), (1, 2));
    assert!(got.items.is_empty());

    let (url, seen) = server(vec![PART_TWO, "no idea"]).await;
    {
        let conn = state.db.lock().unwrap();
        let mut servers = crate::backend::load(&conn).unwrap();
        servers
            .iter_mut()
            .find(|s| s.id == "ollama")
            .unwrap()
            .base_url = url;
        crate::backend::save(&conn, &servers).unwrap();
        notes::ask(&conn, &id, Some("ollama::m"), false).unwrap();
    }
    write_up(&state, &id, &|| {}).await;
    let got = read(&state, &id);
    assert_eq!(got.state, State::Done, "{:?}", got.problem);
    assert!(seen.lock().unwrap()[0].contains("[10:00]"));
    // No last look came, so nothing was dropped and both parts speak.
    assert_eq!(
        got.items[0].text,
        "They moved the beta. They changed the date."
    );
    assert_eq!(
        got.items.iter().filter(|i| i.kind == Kind::Decided).count(),
        2
    );
    let conn = state.db.lock().unwrap();
    let title = crate::db::conversation_title_model(&conn, &id).unwrap();
    assert_eq!(title.unwrap().0, "Mine");
}

#[tokio::test]
async fn stopping_leaves_the_notes_from_before() {
    let (state, seen) = desk(vec![]).await;
    let id = long_call(&state);
    let stop = Arc::new(AtomicBool::new(true));
    assert!(write(&state, &id, &stop, &|| {}).await.is_err());
    assert!(seen.lock().unwrap().is_empty());
    // Nothing is running, so this has nothing to stop.
    super::stop(&id);
}

#[tokio::test]
async fn someone_named_while_the_notes_are_written_is_named_in_them() {
    const ONE: &str = r#"{"title": "T", "about": "Speaker 1 leads.", "decided": [], "open": [],
     "follow_ups": [{"text": "Ask Speaker 1", "owner": "Speaker 2", "due": "", "time": "00:10"}]}"#;
    let (state, _) = desk(vec![ONE]).await;
    let id = {
        let conn = state.db.lock().unwrap();
        let said = [(Some(1), 1.0, "Hello."), (Some(2), 10.0, "I will ask.")];
        let id = call(&conn, &said);
        notes::ask(&conn, &id, Some("ollama::m"), false).unwrap();
        id
    };
    let times = std::sync::atomic::AtomicUsize::new(0);
    // Told a second time when the first part is about to be read.
    let name = || {
        if times.fetch_add(1, Ordering::SeqCst) == 1 {
            let conn = state.db.lock().unwrap();
            notes::name_speaker(&conn, &id, 1, "Dana").unwrap();
            notes::name_speaker(&conn, &id, 2, "Theo").unwrap();
        }
    };
    write_up(&state, &id, &name).await;
    let got = read(&state, &id);
    assert_eq!(got.state, State::Done, "{:?}", got.problem);
    assert_eq!(got.items[0].text, "Dana leads.");
    assert_eq!(got.items[1].text, "Ask Dana");
    assert_eq!(got.items[1].owner.as_deref(), Some("Theo"));
}

#[test]
fn parts_end_at_the_longest_pause() {
    let line = |start: f64, long: usize| Line {
        who: Who::Them,
        speaker: None,
        start,
        end: start + 5.0,
        text: "x".repeat(long),
    };
    let mut lines: Vec<Line> = (0..10).map(|i| line(f64::from(i) * 5.0, 70)).collect();
    // Room for six lines each; the subject changes after the fifth.
    for l in &mut lines[5..] {
        l.start += 30.0;
        l.end += 30.0;
    }
    assert_eq!(cuts(&lines, 0, 600), [5, 10]);
    assert_eq!(cuts(&lines, 5, 600), [10]);
    assert_eq!(cuts(&lines, 0, 10_000), [10]);
    // A line longer than the room still gets read.
    assert_eq!(cuts(&[line(0.0, 5_000), line(9.0, 10)], 0, 600), [1, 2]);
    assert!(cuts(&lines, 10, 600).is_empty());
}

#[test]
fn a_model_that_drops_most_lines_is_not_believed() {
    assert_eq!(dropped(&json!({ "drop": [2, "3", 2, 0, 9] }), 5), [2, 3]);
    assert!(dropped(&json!({ "drop": [1, 2, 3] }), 5).is_empty());
    assert!(dropped(&json!({}), 5).is_empty());
}
