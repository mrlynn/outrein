//! Signing in with the person's own browser: it comes back to a small server
//! that listens on this Mac only, and only for as long as the sign-in takes.

use std::sync::Mutex;
use std::time::Duration;

use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

use crate::error::{AppError, AppResult};

/// Long enough to make an account there first.
const SIGN_IN_TIME: Duration = Duration::from_secs(10 * 60);

/// Ends the sign-in that is waiting for the browser, when dropped or sent to.
/// There is one at a time: starting another stops the one before.
static WAITING: Mutex<Option<oneshot::Sender<()>>> = Mutex::new(None);

pub fn cancel() {
    WAITING.lock().unwrap().take();
}

/// Opens the browser and waits for its answer. `None` when the person stopped
/// it. `name` is where they are signing in.
pub async fn answer<T>(
    listener: &TcpListener,
    name: &str,
    open: impl FnOnce() -> AppResult<()>,
    read: impl Fn(&reqwest::Url) -> Option<T>,
) -> AppResult<Option<T>> {
    stoppable(async {
        open()?;
        tokio::time::timeout(SIGN_IN_TIME, wait(listener, &read))
            .await
            .map_err(|_| {
                AppError::Other(format!(
                    "The {name} sign-in took too long. Try connecting again."
                ))
            })?
    })
    .await
}

/// Runs a sign-in until it ends or [`cancel`] stops it, which gives `None`.
pub async fn stoppable<T>(sign_in: impl Future<Output = AppResult<T>>) -> AppResult<Option<T>> {
    let (stop, stopped) = oneshot::channel();
    *WAITING.lock().unwrap() = Some(stop);
    tokio::select! {
        biased;
        _ = stopped => Ok(None),
        got = sign_in => got.map(Some),
    }
}

/// Waits for a request `read` understands. The browser may open more
/// connections than it uses, so each is heard out on its own.
pub async fn wait<T>(
    listener: &TcpListener,
    read: &impl Fn(&reqwest::Url) -> Option<T>,
) -> AppResult<T> {
    let mut open = FuturesUnordered::new();
    loop {
        tokio::select! {
            new = listener.accept() => open.push(hear(new?.0, read)),
            Some(got) = open.next(), if !open.is_empty() => {
                if let Some(got) = got {
                    return Ok(got);
                }
            }
        }
    }
}

/// The address a request asks for.
pub fn address(request: &str) -> Option<reqwest::Url> {
    let path = request.strip_prefix("GET ")?.split(' ').next()?;
    reqwest::Url::parse(&format!("http://localhost{path}")).ok()
}

/// One value from an address, if it isn't empty.
pub fn value(url: &reqwest::Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.into_owned())
        .filter(|v| !v.is_empty())
}

async fn hear<T>(mut stream: TcpStream, read: &impl Fn(&reqwest::Url) -> Option<T>) -> Option<T> {
    let mut request = Vec::new();
    let mut part = [0u8; 2048];
    while request.len() < 16 * 1024 && !request.windows(4).any(|w| w == b"\r\n\r\n") {
        let got = tokio::time::timeout(Duration::from_secs(30), stream.read(&mut part)).await;
        match got {
            Ok(Ok(n)) if n > 0 => request.extend_from_slice(&part[..n]),
            _ => return None,
        }
    }
    let got = address(&String::from_utf8_lossy(&request)).and_then(|url| read(&url));
    let (status, says) = match got {
        Some(_) => (
            "200 OK",
            "<h1>You can close this tab</h1><p>Outrein has what it needs. The rest is in the app.</p>",
        ),
        None => ("404 Not Found", "<h1>Nothing here</h1>"),
    };
    let page = format!(
        "<!doctype html><meta charset=utf-8><title>Outrein</title><style>body{{font:17px/1.5 ui-serif,Georgia,serif;max-width:30em;margin:20vh auto;padding:0 1em;color-scheme:light dark}}</style>{says}"
    );
    let _ = stream
        .write_all(
            format!(
                "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{page}",
                page.len()
            )
            .as_bytes(),
        )
        .await;
    got
}
