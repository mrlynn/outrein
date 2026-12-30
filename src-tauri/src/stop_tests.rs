//! Pressing Stop on a Lab run, a bake-off and an Ollama pull, against a
//! pretend Ollama and with the real Stop of Running now.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tauri::ipc::{Channel, InvokeResponseBody, IpcResponse};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

use crate::{AppState, PullEvent, activity, bakeoff, db, lab};

/// What the pretend Ollama and the test share.
#[derive(Default)]
struct Seen {
    /// The requests that reached a model, or asked for one.
    asked: Vec<String>,
    events: Vec<Value>,
    job: String,
    /// Set when the app closed the request that it was left waiting on.
    hung_up: bool,
}

struct Rig {
    state: AppState,
    dir: PathBuf,
    seen: Arc<Mutex<Seen>>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Rig {
    /// Presses Stop as the request with that number arrives, and never answers it.
    async fn new(stop_at: Option<usize>) -> Self {
        let dir = std::env::temp_dir().join(format!("outrein-stop-{}", uuid::Uuid::new_v4()));
        let state = AppState::open(dir.clone()).unwrap();
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", server.local_addr().unwrap());
        db::set_setting(&state.db.lock().unwrap(), "ollama_base_url", &url).unwrap();
        let seen = Arc::new(Mutex::new(Seen::default()));
        let shared = seen.clone();
        tokio::spawn(async move {
            while let Ok((sock, _)) = server.accept().await {
                tokio::spawn(answer(sock, shared.clone(), stop_at));
            }
        });
        Self { state, dir, seen }
    }

    fn channel<T: IpcResponse>(&self) -> Channel<T> {
        let seen = self.seen.clone();
        Channel::new(move |body| {
            if let InvokeResponseBody::Json(text) = body {
                let event: Value = serde_json::from_str(&text).unwrap();
                let mut seen = seen.lock().unwrap();
                if event["event"] == "started" {
                    seen.job = event["data"]["jobId"].as_str().unwrap().to_string();
                }
                seen.events.push(event);
            }
            Ok(())
        })
    }

    fn asked(&self) -> usize {
        self.seen.lock().unwrap().asked.len()
    }

    fn had(&self, event: &str) -> bool {
        self.seen
            .lock()
            .unwrap()
            .events
            .iter()
            .any(|e| e["event"] == event)
    }

    fn count(&self, table: &str) -> i64 {
        self.state
            .db
            .lock()
            .unwrap()
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    async fn hung_up(&self) -> bool {
        for _ in 0..200 {
            if self.seen.lock().unwrap().hung_up {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        false
    }
}

async fn answer(sock: tokio::net::TcpStream, seen: Arc<Mutex<Seen>>, stop_at: Option<usize>) {
    let mut sock = BufReader::new(sock);
    let (mut head, mut length) = (String::new(), 0);
    while sock.read_line(&mut head).await.unwrap_or(0) > 2 {
        let last = head.lines().last().unwrap_or("").to_ascii_lowercase();
        if let Some(n) = last.strip_prefix("content-length:") {
            length = n.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; length];
    let _ = sock.read_exact(&mut body).await;
    let pull = head.starts_with("POST /api/pull");
    let mut reply = "{}\n";
    if pull || head.starts_with("POST /api/chat") {
        let (n, job) = {
            let mut seen = seen.lock().unwrap();
            seen.asked.push(String::from_utf8_lossy(&body).into_owned());
            (seen.asked.len(), seen.job.clone())
        };
        if Some(n) == stop_at {
            if pull {
                let line = "{\"status\":\"pulling abc\",\"completed\":5,\"total\":10}\n";
                let part = format!(
                    "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{line}\r\n",
                    line.len()
                );
                let _ = sock.write_all(part.as_bytes()).await;
                while !seen
                    .lock()
                    .unwrap()
                    .events
                    .iter()
                    .any(|e| e["event"] == "progress")
                {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
            assert!(activity::press(&job), "Running now offers no Stop");
            if sock.read(&mut [0; 1]).await.unwrap_or(0) == 0 {
                seen.lock().unwrap().hung_up = true;
            }
            return;
        }
        reply = if pull {
            "{\"status\":\"success\"}\n"
        } else {
            "{\"message\":{\"role\":\"assistant\",\"content\":\"pong\"},\"done\":true}\n"
        };
    }
    let text = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
        reply.len()
    );
    let _ = sock.write_all(text.as_bytes()).await;
}

fn flag() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

/// One probe, twice on each side: four trials.
fn spec() -> lab::LabSpec {
    let side = |temperature: f64| {
        let mut side = serde_json::to_value(lab::Variant::default()).unwrap();
        side["temperature"] = json!(temperature);
        side
    };
    serde_json::from_value(json!({
        "model": "ollama::fake",
        "variantA": side(0.1),
        "variantB": side(0.9),
        "repetitions": 2,
        "probeIds": ["latency.pong"],
    }))
    .unwrap()
}

#[tokio::test]
async fn a_stopped_lab_run_saves_nothing() {
    // In the middle, and in the very last trial.
    for stop_at in [2, 4] {
        let rig = Rig::new(Some(stop_at)).await;
        let done = crate::execute_lab(&rig.state, spec(), &rig.channel(), flag())
            .await
            .unwrap();
        assert!(done.is_none());
        assert!(rig.hung_up().await, "the model was left answering");
        assert_eq!(rig.asked(), stop_at);
        assert!(!rig.had("finished"));
        for table in ["lab_experiments", "lab_trials", "harness_traces"] {
            assert_eq!(rig.count(table), 0, "{table}");
        }
    }
}

#[tokio::test]
async fn a_stopped_lab_rerun_keeps_the_earlier_results() {
    // The first run asks four times, so this stops the rerun in its second trial.
    let rig = Rig::new(Some(6)).await;
    let first = crate::execute_lab(&rig.state, spec(), &rig.channel(), flag())
        .await
        .unwrap()
        .expect("nobody stopped the first run");
    assert_eq!(first.trials.len(), 4);
    assert!(rig.had("finished"));

    let again = crate::rerun_lab_with(&rig.state, first.id.clone(), &rig.channel(), flag())
        .await
        .unwrap();
    assert!(again.is_none());
    let kept = lab::get_experiment(&rig.state.db.lock().unwrap(), &first.id).unwrap();
    assert_eq!(
        serde_json::to_value(&kept).unwrap(),
        serde_json::to_value(&first).unwrap()
    );
    assert_eq!(rig.count("harness_traces"), 4);
}

fn copies_with(marker: &str) -> usize {
    std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("oh-bake-"))
        .filter(|e| e.path().join(marker).exists())
        .count()
}

async fn bake(rig: &Rig, workspace: &Path) -> Option<bakeoff::BakeoffDetail> {
    bakeoff::execute(
        &rig.state,
        bakeoff::Spec {
            prompt: "say pong".into(),
            workspace: workspace.to_path_buf(),
            profile_id: None,
            models: vec!["ollama::one".into(), "ollama::two".into()],
            use_tools: false,
        },
        &rig.channel(),
        flag(),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn a_stopped_bakeoff_saves_nothing_and_removes_its_copies() {
    // While the first model answers, and while the second does.
    for stop_at in [1, 2] {
        let rig = Rig::new(Some(stop_at)).await;
        let marker = format!("{}.txt", uuid::Uuid::new_v4());
        let workspace = rig.dir.join("work");
        std::fs::create_dir_all(&workspace).unwrap();
        std::fs::write(workspace.join(&marker), "stay").unwrap();
        assert!(bake(&rig, &workspace).await.is_none());
        assert!(rig.hung_up().await, "the model was left answering");
        assert_eq!(rig.asked(), stop_at);
        assert!(!rig.had("finished"));
        for table in ["bakeoffs", "bakeoff_runs", "bakeoff_files", "conversations"] {
            assert_eq!(rig.count(table), 0, "{table}");
        }
        assert_eq!(copies_with(&marker), 0);
        assert!(workspace.join(&marker).exists());
    }
}

#[tokio::test]
async fn a_stopped_pull_ends_the_request_and_is_not_reported_as_installed() {
    let rig = Rig::new(Some(1)).await;
    let on_event: Channel<PullEvent> = rig.channel();
    let installed = crate::execute_pull(&rig.state, "qwen3:8b".into(), &on_event, flag())
        .await
        .unwrap();
    assert!(!installed);
    assert!(rig.hung_up().await, "Ollama was left downloading");
    assert!(!rig.had("finished"));
}

#[tokio::test]
async fn a_pull_nobody_stops_finishes() {
    let rig = Rig::new(None).await;
    let on_event: Channel<PullEvent> = rig.channel();
    let installed = crate::execute_pull(&rig.state, "qwen3:8b".into(), &on_event, flag())
        .await
        .unwrap();
    assert!(installed);
    assert!(rig.had("finished"));
}
