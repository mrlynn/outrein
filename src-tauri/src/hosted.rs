//! Bigger models from a cloud provider the person has their own account with.
//!
//! Outrein runs no service of its own and takes no cut: a request goes straight
//! from this Mac to the provider, on a key the person made by signing in there.
//! What a provider needs is described once, in [`PROVIDERS`], so another one is
//! a new entry and not a new feature.
//!
//! Three promises hold for every request to a connected provider:
//!
//! - It asks for hosts that keep nothing and don't train on it ([`privacy`]).
//! - It stops at the month's limit the person set ([`allow`]).
//! - It only happens because a person asked (`place.rs`). There is no switch to
//!   let Outrein spend money by itself.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use chrono::Datelike;
use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::AppState;
use crate::backend::{self, BackendConfig, KEY_SEP, Kind};
use crate::error::{AppError, AppResult};

/// A cloud provider with OpenAI's API and a sign-in that hands out a key.
pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    base_url: &'static str,
    /// Where the person signs in, in their own browser.
    sign_in: &'static str,
    /// A key's own page, which goes by the key's SHA-256.
    key_page: &'static str,
    /// Added to by default when they are on offer, the first one for big jobs.
    /// Chosen by running Outrein's job kits, not by size.
    suggested: &'static [&'static str],
}

pub const PROVIDERS: &[Provider] = &[Provider {
    id: "openrouter",
    name: "OpenRouter",
    base_url: "https://openrouter.ai/api/v1",
    sign_in: "https://openrouter.ai/auth",
    key_page: "https://openrouter.ai/keys/",
    suggested: &["z-ai/glm-5.3-flash", "z-ai/glm-5.3"],
}];

const START_LIMIT: f64 = 5.0;
const MOST: f64 = 1_000.0;
const TIMEOUT: Duration = Duration::from_secs(20);
/// Long enough to make an account there first.
const SIGN_IN_TIME: Duration = Duration::from_secs(10 * 60);

fn provider(id: &str) -> AppResult<&'static Provider> {
    PROVIDERS
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| AppError::Other(format!("Outrein doesn't know a provider called {id}.")))
}

/// A model the person can pick, as the provider described it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub context: Option<u32>,
    #[serde(default)]
    pub vision: bool,
    /// Dollars for a million tokens, read and written.
    pub prompt: f64,
    pub completion: f64,
}

impl Model {
    pub fn info(&self) -> crate::ollama::ModelInfo {
        crate::ollama::ModelInfo {
            name: self.id.clone(),
            capabilities: backend::ModelCapabilities {
                chat: Some(true),
                vision: Some(self.vision),
                tools: Some(true),
                embeddings: Some(false),
                model_type: None,
                context_length: self.context,
            },
            ..Default::default()
        }
    }
}

/// What the person decided about a connected provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hosted {
    pub provider: String,
    /// Dollars a month. Outrein sends nothing more once they are spent.
    pub limit: f64,
    /// The models in the picker. The first is the one Pip offers.
    pub models: Vec<Model>,
    /// Whether saved memories and About you go along.
    #[serde(default)]
    pub memories: bool,
    /// Whether Pip may suggest it when a model here falls short.
    pub offer: bool,
}

impl Hosted {
    fn valid(&self) -> AppResult<()> {
        if !(self.limit.is_finite() && self.limit > 0.0 && self.limit <= MOST) {
            return Err(AppError::Other(format!(
                "Choose a monthly limit between $0.01 and ${MOST:.0}."
            )));
        }
        Ok(())
    }

    pub fn name(&self) -> &str {
        PROVIDERS
            .iter()
            .find(|p| p.id == self.provider)
            .map_or(self.provider.as_str(), |p| p.name)
    }
}

/// The provider settings that ask for hosts which keep nothing.
pub fn privacy() -> Value {
    json!({ "zdr": true, "data_collection": "deny" })
}

/// Whether a server is a provider Outrein knows, also when its address was
/// typed in by hand. Its requests then get [`privacy`] too.
pub fn known_address(url: &str) -> bool {
    let host = |url: &str| {
        reqwest::Url::parse(url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_lowercase))
    };
    host(url).is_some_and(|h| {
        PROVIDERS
            .iter()
            .any(|p| host(p.base_url).as_deref() == Some(h.as_str()))
    })
}

// ---- The month's limit

struct Spend {
    month: (i32, u32),
    used: f64,
    /// `None` asks the provider again before the next request.
    checked: Option<Instant>,
}

/// By Keychain account, so a new key starts over.
static SPENT: LazyLock<Mutex<HashMap<String, Spend>>> = LazyLock::new(Mutex::default);
const RECHECK: Duration = Duration::from_secs(5 * 60);

/// Providers count months in UTC.
fn this_month() -> (i32, u32) {
    let now = chrono::Utc::now();
    (now.year(), now.month())
}

/// What a key has used and may use, from the provider.
#[derive(Debug, Clone, Default, Deserialize)]
struct KeyFacts {
    #[serde(default)]
    usage_monthly: f64,
    #[serde(default)]
    limit: Option<f64>,
    #[serde(default)]
    limit_remaining: Option<f64>,
}

#[derive(Deserialize)]
struct Data<T> {
    data: T,
}

async fn key_facts(base: &str, key: &str, name: &str) -> AppResult<KeyFacts> {
    let res = reqwest::Client::new()
        .get(format!("{base}/key"))
        .bearer_auth(key)
        .timeout(TIMEOUT)
        .send()
        .await
        .map_err(|_| unreachable_now(name))?;
    let status = res.status();
    if !status.is_success() {
        let text = res.text().await.unwrap_or_default();
        return Err(explain(name, status.as_u16(), &text)
            .unwrap_or_else(|| AppError::Other(format!("{name} answered {status}."))));
    }
    Ok(res.json::<Data<KeyFacts>>().await?.data)
}

fn unreachable_now(name: &str) -> AppError {
    AppError::Other(format!(
        "Outrein couldn't reach {name}. Check your internet connection."
    ))
}

/// Notes what the provider says was used. Its count can trail behind the
/// replies that just came in, so within a month it never goes down.
fn note_used(account: &str, used: f64) -> f64 {
    let month = this_month();
    let mut all = SPENT.lock().unwrap();
    let before = all
        .get(account)
        .filter(|s| s.month == month)
        .map_or(0.0, |s| s.used);
    let used = used.max(before);
    all.insert(
        account.into(),
        Spend {
            month,
            used,
            checked: Some(Instant::now()),
        },
    );
    used
}

fn known_use(account: &str) -> Option<f64> {
    let all = SPENT.lock().unwrap();
    all.get(account)
        .filter(|s| s.month == this_month())
        .map(|s| s.used)
}

/// Refuses a request once the month's limit is used up. Asks the provider how
/// much that is, so a reinstall or a second data folder can't lose count.
/// The request that crosses the line still finishes.
pub async fn allow(base: &str, key: &str, account: &str, hosted: &Hosted) -> AppResult<()> {
    let fresh = {
        let all = SPENT.lock().unwrap();
        all.get(account)
            .filter(|s| s.month == this_month())
            .filter(|s| s.checked.is_some_and(|at| at.elapsed() < RECHECK))
            .map(|s| s.used)
    };
    let used = match fresh {
        Some(used) => used,
        None => note_used(
            account,
            key_facts(base, key, hosted.name()).await?.usage_monthly,
        ),
    };
    if used >= hosted.limit {
        return Err(AppError::Other(format!(
            "You've reached your ${:.2} limit for {} this month, so nothing was sent. Raise it in Settings › Models, or carry on with a model on this Mac.",
            hosted.limit,
            hosted.name()
        )));
    }
    Ok(())
}

/// Adds what a reply cost. Without a cost, such as after a stop halfway, the
/// provider is asked before the next request.
pub fn add_cost(account: &str, cost: Option<f64>) {
    if let Some(spend) = SPENT.lock().unwrap().get_mut(account) {
        match cost.filter(|c| c.is_finite() && *c >= 0.0) {
            Some(cost) => spend.used += cost,
            None => spend.checked = None,
        }
    }
}

/// A provider's refusal in plain words. `None` when it isn't one we know.
pub fn explain(name: &str, status: u16, text: &str) -> Option<AppError> {
    let lower = text.to_lowercase();
    let says = match status {
        401 => format!(
            "{name} no longer accepts the key Outrein has. Connect {name} again in Settings › Models."
        ),
        402 => format!(
            "Your {name} account is out of credit, or its key has reached its own limit. Add credit there, or carry on with a model on this Mac."
        ),
        404 if lower.contains("endpoint")
            || lower.contains("provider")
            || lower.contains("data policy") =>
        {
            "Nobody offers this model right now with a promise to keep nothing you send, so nothing was sent. Choose another model.".into()
        }
        429 => format!("{name} is busy with this model. Try again in a minute, or choose another."),
        _ => return None,
    };
    Some(AppError::Other(says))
}

// ---- The models on offer

/// "Z.AI: GLM 5.3 Flash" without the maker, which the id already has.
fn short_name(name: &str) -> &str {
    name.split_once(": ").map_or(name, |(_, rest)| rest)
}

/// Chat models that can use tools, at a fixed price.
fn read_catalog(body: &Value) -> Vec<Model> {
    let price = |v: &Value| {
        let each: f64 = v.as_str()?.parse().ok()?;
        (each.is_finite() && each >= 0.0).then_some(each * 1e6)
    };
    body["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let has = |list: &Value, what: &str| {
                list.as_array()
                    .is_some_and(|all| all.iter().any(|x| x == what))
            };
            if !has(&m["supported_parameters"], "tools") {
                return None;
            }
            let id = m["id"].as_str()?;
            Some(Model {
                id: id.into(),
                name: short_name(m["name"].as_str().unwrap_or(id)).into(),
                context: m["context_length"].as_u64().map(|n| n.min(1 << 30) as u32),
                vision: has(&m["architecture"]["input_modalities"], "image"),
                prompt: price(&m["pricing"]["prompt"])?,
                completion: price(&m["pricing"]["completion"])?,
            })
        })
        .collect()
}

/// Everything the provider can run without keeping what it is sent.
async fn catalog(base: &str, name: &str) -> AppResult<Vec<Model>> {
    let res = reqwest::Client::new()
        .get(format!("{base}/models?zdr=true&supported_parameters=tools"))
        .timeout(TIMEOUT)
        .send()
        .await
        .map_err(|_| unreachable_now(name))?;
    if !res.status().is_success() {
        return Err(AppError::Other(format!(
            "{name} didn't send its list of models ({}).",
            res.status()
        )));
    }
    Ok(read_catalog(&res.json().await?))
}

// ---- Connecting

fn base64url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// 244 random bits, as letters and digits.
fn random() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

/// One sign-in, tied to this Mac: only whoever holds `verifier` can turn the
/// code the browser brings back into a key (PKCE).
struct SignIn {
    verifier: String,
    state: String,
}

impl SignIn {
    fn new() -> Self {
        Self {
            verifier: random(),
            state: random(),
        }
    }

    fn url(&self, page: &str, port: u16) -> AppResult<String> {
        let challenge = base64url(&Sha256::digest(self.verifier.as_bytes()));
        reqwest::Url::parse_with_params(
            page,
            &[
                (
                    "callback_url",
                    format!("http://localhost:{port}/callback").as_str(),
                ),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
                ("key_label", "Outrein"),
                ("state", &self.state),
            ],
        )
        .map(String::from)
        .map_err(|e| AppError::Other(e.to_string()))
    }

    /// The code in a request the browser made, if it answers this sign-in.
    fn code(&self, request: &str) -> Option<String> {
        let path = request.strip_prefix("GET ")?.split(' ').next()?;
        let url = reqwest::Url::parse(&format!("http://localhost{path}")).ok()?;
        let get = |name: &str| {
            url.query_pairs()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.into_owned())
                .filter(|v| !v.is_empty())
        };
        (url.path() == "/callback" && get("state")? == self.state).then(|| get("code"))?
    }

    async fn answer(&self, mut stream: TcpStream) -> Option<String> {
        let mut request = Vec::new();
        let mut part = [0u8; 2048];
        while request.len() < 16 * 1024 && !request.windows(4).any(|w| w == b"\r\n\r\n") {
            let read = tokio::time::timeout(Duration::from_secs(30), stream.read(&mut part)).await;
            match read {
                Ok(Ok(n)) if n > 0 => request.extend_from_slice(&part[..n]),
                _ => return None,
            }
        }
        let code = self.code(&String::from_utf8_lossy(&request));
        let (status, says) = match code {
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
        code
    }

    /// Waits for the browser to come back. It may open more connections than it
    /// uses, so each is heard out on its own.
    async fn wait(&self, listener: &TcpListener) -> AppResult<String> {
        let mut open = FuturesUnordered::new();
        loop {
            tokio::select! {
                new = listener.accept() => open.push(self.answer(new?.0)),
                Some(code) = open.next(), if !open.is_empty() => {
                    if let Some(code) = code {
                        return Ok(code);
                    }
                }
            }
        }
    }

    async fn exchange(&self, base: &str, name: &str, code: &str) -> AppResult<String> {
        let res = reqwest::Client::new()
            .post(format!("{base}/auth/keys"))
            .json(&json!({
                "code": code,
                "code_verifier": self.verifier,
                "code_challenge_method": "S256",
            }))
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(|_| unreachable_now(name))?;
        let status = res.status();
        let body: Value = res.json().await.unwrap_or_default();
        match body["key"].as_str().filter(|k| !k.is_empty()) {
            Some(key) if status.is_success() => Ok(key.into()),
            _ => Err(AppError::Other(format!(
                "{name} didn't finish the sign-in ({status}). Try connecting again."
            ))),
        }
    }
}

/// Ends the sign-in that is waiting for the browser, when dropped or sent to.
static WAITING: Mutex<Option<tokio::sync::oneshot::Sender<()>>> = Mutex::new(None);

/// Signs in with the person's browser and returns a new key. `None` when they
/// stopped it.
async fn sign_in(
    p: &Provider,
    open: impl FnOnce(&str) -> AppResult<()>,
) -> AppResult<Option<String>> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let this = SignIn::new();
    let (stop, stopped) = tokio::sync::oneshot::channel();
    *WAITING.lock().unwrap() = Some(stop);
    open(&this.url(p.sign_in, listener.local_addr()?.port())?)?;
    let code = tokio::select! {
        _ = stopped => return Ok(None),
        code = tokio::time::timeout(SIGN_IN_TIME, this.wait(&listener)) => code.map_err(|_| {
            AppError::Other(format!("The {} sign-in took too long. Try connecting again.", p.name))
        })??,
    };
    this.exchange(p.base_url, p.name, &code).await.map(Some)
}

fn find(list: &[BackendConfig], id: &str) -> Option<usize> {
    list.iter()
        .position(|c| c.hosted.as_ref().is_some_and(|h| h.provider == id))
}

/// Saves the key and turns the provider on. Connecting again keeps the
/// person's choices.
fn add(conn: &Connection, p: &Provider, key: &str, models: Vec<Model>) -> AppResult<()> {
    let mut list = backend::load(conn)?;
    if let Some(i) = find(&list, p.id) {
        list[i].api_key = Some(key.into());
        if let Some(hosted) = list[i].hosted.as_mut().filter(|h| h.models.is_empty()) {
            hosted.models = models;
        }
        return backend::save(conn, &list);
    }
    let mut id = p.id.to_string();
    for n in 2.. {
        if !list.iter().any(|c| c.id == id) {
            break;
        }
        id = format!("{}-{n}", p.id);
    }
    list.push(BackendConfig {
        id,
        name: p.name.into(),
        kind: Kind::OpenAi,
        base_url: p.base_url.into(),
        api_key: Some(key.into()),
        key_ref: None,
        enabled: true,
        builtin: false,
        auto: false,
        hosted: Some(Hosted {
            provider: p.id.into(),
            limit: START_LIMIT,
            models,
            memories: false,
            offer: true,
        }),
    });
    backend::save(conn, &list)
}

/// Settings saves the list of servers as it was when it opened. The connected
/// providers aren't in that form, so they stay as they are.
pub fn keep(before: &[BackendConfig], edited: &mut Vec<BackendConfig>) {
    edited.retain(|c| c.hosted.is_none());
    let connected = before.iter().filter(|c| c.hosted.is_some()).cloned();
    edited.extend(connected);
}

// ---- What the app shows

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub provider: &'static str,
    pub name: &'static str,
    /// The person's choices, once it is connected.
    pub settings: Option<Hosted>,
    /// Dollars used this month, when the provider could say.
    pub spent: Option<f64>,
    /// The limit the provider itself keeps for this key, and what is left.
    pub key_limit: Option<f64>,
    pub key_left: Option<f64>,
    /// The key's own page, where that limit is set and the key deleted.
    pub key_page: Option<String>,
    pub problem: Option<String>,
}

async fn status_of(p: &'static Provider, cfg: Option<BackendConfig>) -> Status {
    let mut status = Status {
        provider: p.id,
        name: p.name,
        settings: cfg.as_ref().and_then(|c| c.hosted.clone()),
        spent: None,
        key_limit: None,
        key_left: None,
        key_page: None,
        problem: None,
    };
    let Some(cfg) = cfg else {
        return status;
    };
    let (Some(key), Some(account)) = (cfg.key(), cfg.key_ref.as_deref()) else {
        status.problem = Some(format!(
            "Outrein has no key for {} on this Mac. Connect it again.",
            p.name
        ));
        return status;
    };
    status.key_page = Some(format!(
        "{}{:x}",
        p.key_page,
        Sha256::digest(key.as_bytes())
    ));
    match key_facts(&cfg.base_url, &key, p.name).await {
        Ok(facts) => {
            status.spent = Some(note_used(account, facts.usage_monthly));
            status.key_limit = facts.limit;
            status.key_left = facts.limit_remaining;
        }
        Err(e) => {
            status.spent = known_use(account);
            status.problem = Some(e.to_string());
        }
    }
    status
}

/// What saying yes to one job in the cloud means, before the yes.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub to: String,
    pub to_name: String,
    pub provider: String,
    /// Dollars, going by what the turn just now read and wrote.
    pub estimate: Option<f64>,
    /// How many messages of the chat go along.
    pub messages: u32,
    pub memories: bool,
}

/// The model Pip may offer for a job in this chat. Nothing is sent to find out.
pub fn offer(conn: &Connection, conv: &str) -> AppResult<Option<Offer>> {
    let Some(cfg) = backend::load(conn)?
        .into_iter()
        .find(|c| c.enabled && c.key_ref.is_some() && c.hosted.as_ref().is_some_and(|h| h.offer))
    else {
        return Ok(None);
    };
    let Some(hosted) = &cfg.hosted else {
        return Ok(None);
    };
    let Some(model) = hosted.models.first() else {
        return Ok(None);
    };
    let spent = cfg.key_ref.as_deref().and_then(known_use);
    if spent.is_some_and(|used| used >= hosted.limit) {
        return Ok(None);
    }
    let messages = conn.query_row(
        "SELECT COUNT(*) FROM messages WHERE conversation_id = ?1 AND role IN ('user', 'assistant')",
        [conv],
        |r| r.get(0),
    )?;
    Ok(Some(Offer {
        to: format!("{}{KEY_SEP}{}", cfg.id, model.id),
        to_name: model.name.clone(),
        provider: hosted.name().into(),
        estimate: estimate(conn, conv, model)?,
        messages,
        memories: hosted.memories,
    }))
}

/// A bigger model thinks more before it writes.
const WRITES_MORE: f64 = 2.0;

fn estimate(conn: &Connection, conv: &str, model: &Model) -> AppResult<Option<f64>> {
    let last: Option<(Option<i64>, Option<i64>)> = conn
        .query_row(
            "SELECT SUM(prompt_tokens), SUM(output_tokens) FROM usage
             WHERE conversation_id = ?1 AND created_at >=
               (SELECT MAX(created_at) FROM messages WHERE conversation_id = ?1 AND role = 'user')",
            params![conv],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((Some(read), Some(wrote))) = last else {
        return Ok(None);
    };
    Ok(Some(
        (read as f64 * model.prompt + wrote as f64 * WRITES_MORE * model.completion) / 1e6,
    ))
}

/// Whether a model is one of a connected provider's, by the server's id.
pub fn of_model(conn: &Connection, model_key: &str) -> AppResult<Option<Hosted>> {
    let id = backend::split_key(model_key).0;
    Ok(backend::load(conn)?
        .into_iter()
        .find(|c| c.id == id)
        .and_then(|c| c.hosted))
}

tokio::task_local! {
    /// Set for a message that goes to another model once.
    static ONE_JOB: bool;
}

/// Runs one job on another model. The chat stays on the model it had, so the
/// next message goes there and not to the cloud.
pub async fn one_job<F: std::future::Future>(on: bool, fut: F) -> F::Output {
    ONE_JOB.scope(on, fut).await
}

pub fn is_one_job() -> bool {
    ONE_JOB.try_with(|on| *on).unwrap_or(false)
}

// ---- Commands

fn config_of(state: &AppState, id: &str) -> AppResult<Option<BackendConfig>> {
    let mut list = backend::load(&state.db.lock().unwrap())?;
    Ok(find(&list, id).map(|i| list.swap_remove(i)))
}

#[tauri::command]
pub async fn hosted_status(state: tauri::State<'_, AppState>) -> AppResult<Vec<Status>> {
    let mut all = Vec::new();
    for p in PROVIDERS {
        all.push(status_of(p, config_of(&state, p.id)?).await);
    }
    Ok(all)
}

/// Connects a provider: with a key the person pasted, or by signing in with
/// their browser. False when they stopped the sign-in.
#[tauri::command]
pub async fn hosted_connect(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    provider_id: String,
    key: Option<String>,
) -> AppResult<bool> {
    use tauri_plugin_opener::OpenerExt;
    let p = provider(&provider_id)?;
    let key = match key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty()) {
        Some(key) => key,
        None => {
            let open = |url: &str| {
                app.opener()
                    .open_url(url, None::<&str>)
                    .map_err(|e| AppError::Other(e.to_string()))
            };
            match sign_in(p, open).await? {
                Some(key) => key,
                None => return Ok(false),
            }
        }
    };
    key_facts(p.base_url, &key, p.name).await?;
    // Connected all the same without the list. Models can be added later.
    let on_offer = catalog(p.base_url, p.name).await.unwrap_or_default();
    let models = p
        .suggested
        .iter()
        .filter_map(|id| on_offer.iter().find(|m| m.id == *id).cloned())
        .collect();
    add(&state.db.lock().unwrap(), p, &key, models)?;
    state.ctx_windows.lock().unwrap().clear();
    Ok(true)
}

#[tauri::command]
pub fn hosted_cancel() {
    WAITING.lock().unwrap().take();
}

#[tauri::command]
pub async fn hosted_catalog(
    state: tauri::State<'_, AppState>,
    provider_id: String,
) -> AppResult<Vec<Model>> {
    let p = provider(&provider_id)?;
    let on_offer = catalog(p.base_url, p.name).await?;
    // Prices change. The models already chosen get today's.
    if let Some(mut hosted) = config_of(&state, p.id)?.and_then(|c| c.hosted) {
        for m in &mut hosted.models {
            if let Some(now) = on_offer.iter().find(|x| x.id == m.id) {
                m.clone_from(now);
            }
        }
        change(&state, p.id, hosted)?;
    }
    Ok(on_offer)
}

fn change(state: &AppState, id: &str, hosted: Hosted) -> AppResult<()> {
    hosted.valid()?;
    let conn = state.db.lock().unwrap();
    let mut list = backend::load(&conn)?;
    if let Some(i) = find(&list, id) {
        list[i].hosted = Some(hosted);
        backend::save(&conn, &list)?;
        state.ctx_windows.lock().unwrap().clear();
    }
    Ok(())
}

#[tauri::command]
pub fn hosted_change(state: tauri::State<'_, AppState>, settings: Hosted) -> AppResult<()> {
    let id = provider(&settings.provider)?.id;
    change(&state, id, settings)
}

/// Forgets the key and the choices. The key itself lives on at the provider
/// until the person deletes it there, which the app says.
#[tauri::command]
pub fn hosted_disconnect(state: tauri::State<'_, AppState>, provider_id: String) -> AppResult<()> {
    let conn = state.db.lock().unwrap();
    let mut list = backend::load(&conn)?;
    if let Some(i) = find(&list, &provider_id) {
        list.remove(i);
        backend::save(&conn, &list)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn model(id: &str) -> Model {
        Model {
            id: id.into(),
            name: id.into(),
            context: None,
            vision: false,
            prompt: 0.5,
            completion: 2.0,
        }
    }

    #[test]
    fn a_sign_in_takes_only_its_own_answer() {
        let this = SignIn::new();
        assert!((43..=128).contains(&this.verifier.len()));
        let url = reqwest::Url::parse(&this.url(PROVIDERS[0].sign_in, 51423).unwrap()).unwrap();
        let sent: HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(sent["callback_url"], "http://localhost:51423/callback");
        assert_eq!(sent["code_challenge_method"], "S256");
        assert!(!url.as_str().contains(&this.verifier));

        let ask = |path: String| this.code(&format!("GET {path} HTTP/1.1\r\n\r\n"));
        let state = &this.state;
        assert_eq!(
            ask(format!("/callback?code=a%2Fb&state={state}")).as_deref(),
            Some("a/b")
        );
        for path in [
            "/callback?code=x".into(),
            "/callback?code=x&state=other".into(),
            format!("/callback?state={state}"),
            format!("/callback?code=&state={state}"),
            format!("/favicon.ico?code=x&state={state}"),
        ] {
            assert_eq!(ask(path.clone()), None, "{path}");
        }
        // From the example in RFC 7636.
        assert_eq!(
            base64url(&Sha256::digest(
                "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"
            )),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[tokio::test]
    async fn an_idle_connection_does_not_hold_up_the_sign_in() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let this = SignIn::new();
        let browser = async {
            let _idle = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            let get = |path: String| async move {
                let url = format!("http://127.0.0.1:{port}{path}");
                reqwest::get(url).await.unwrap().status().as_u16()
            };
            assert_eq!(get("/favicon.ico".into()).await, 404);
            get(format!("/callback?code=c1&state={}", this.state)).await
        };
        let (code, status) = tokio::join!(this.wait(&listener), browser);
        assert_eq!((code.unwrap().as_str(), status), ("c1", 200));
    }

    #[test]
    fn only_models_that_can_do_the_job_are_on_offer() {
        let on_offer = read_catalog(&json!({ "data": [
            { "id": "z-ai/glm", "name": "Z.AI: GLM", "context_length": 200000,
              "supported_parameters": ["tools"], "architecture": { "input_modalities": ["text", "image"] },
              "pricing": { "prompt": "0.0000005", "completion": "0.000002" } },
            { "id": "a/no-tools", "supported_parameters": [], "pricing": { "prompt": "0", "completion": "0" } },
            { "id": "a/router", "supported_parameters": ["tools"], "pricing": { "prompt": "-1", "completion": "-1" } },
        ]}));
        assert_eq!(on_offer.len(), 1);
        let glm = &on_offer[0];
        assert_eq!((glm.name.as_str(), glm.vision), ("GLM", true));
        assert!((glm.prompt - 0.5).abs() < 1e-9 && (glm.completion - 2.0).abs() < 1e-9);
    }

    #[test]
    fn connecting_again_keeps_choices_and_settings_cannot_drop_them() {
        let conn = db::open_in_memory().unwrap();
        let p = &PROVIDERS[0];
        add(&conn, p, "key-1", vec![model("a/b")]).unwrap();
        let mut list = backend::load(&conn).unwrap();
        let i = find(&list, p.id).unwrap();
        assert_eq!(list[i].key().as_deref(), Some("key-1"));
        list[i].hosted.as_mut().unwrap().limit = 12.0;
        backend::save(&conn, &list).unwrap();
        add(&conn, p, "key-2", vec![model("c/d")]).unwrap();
        let list = backend::load(&conn).unwrap();
        let cfg = &list[find(&list, p.id).unwrap()];
        let hosted = cfg.hosted.as_ref().unwrap();
        assert_eq!((hosted.limit, hosted.models[0].id.as_str()), (12.0, "a/b"));
        assert_eq!(cfg.key().as_deref(), Some("key-2"));

        // Settings that opened before the sign-in finished don't know of it.
        let mut edited: Vec<_> = list
            .iter()
            .filter(|c| c.hosted.is_none())
            .cloned()
            .collect();
        keep(&list, &mut edited);
        assert_eq!(edited, list);
    }

    #[test]
    fn the_count_never_goes_down_within_a_month() {
        let account = "test.count";
        assert_eq!(note_used(account, 1.0), 1.0);
        add_cost(account, Some(0.5));
        assert_eq!(note_used(account, 1.2), 1.5);
        assert_eq!(note_used(account, 2.0), 2.0);
        // A reply that broke off has no cost: ask before the next one.
        add_cost(account, None);
        assert!(SPENT.lock().unwrap()[account].checked.is_none());
        assert_eq!(known_use(account), Some(2.0));
        // Last month's use doesn't count.
        SPENT.lock().unwrap().get_mut(account).unwrap().month = (2000, 1);
        assert_eq!(known_use(account), None);
        assert_eq!(note_used(account, 0.1), 0.1);
    }

    #[test]
    fn an_offer_says_what_it_takes() {
        let conn = db::open_in_memory().unwrap();
        let chat = db::create_conversation(&conn, None, None).unwrap().id;
        assert_eq!(offer(&conn, &chat).unwrap(), None);
        add(&conn, &PROVIDERS[0], "key", vec![model("a/b")]).unwrap();
        db::insert_message(&conn, &chat, "user", "hi", None).unwrap();
        assert_eq!(offer(&conn, &chat).unwrap().unwrap().estimate, None);
        let stats = crate::ollama::TurnStats {
            prompt_eval_count: Some(10_000),
            eval_count: Some(1_000),
            ..Default::default()
        };
        crate::usage::record(&conn, &chat, "ollama::small", &stats, 10).unwrap();
        crate::usage::record(&conn, &chat, "ollama::small", &stats, 10).unwrap();
        let made = offer(&conn, &chat).unwrap().unwrap();
        assert_eq!((made.to.as_str(), made.messages), ("openrouter::a/b", 1));
        assert!((made.estimate.unwrap() - 0.018).abs() < 1e-9);

        let mut list = backend::load(&conn).unwrap();
        let i = find(&list, "openrouter").unwrap();
        list[i].hosted.as_mut().unwrap().offer = false;
        backend::save(&conn, &list).unwrap();
        assert_eq!(offer(&conn, &chat).unwrap(), None);
    }

    #[test]
    fn refusals_are_put_in_plain_words() {
        for (status, text, says) in [
            (401, "", "Connect OpenRouter again"),
            (402, "Insufficient credits", "out of credit"),
            (
                404,
                "No endpoints found matching your data policy",
                "Choose another model",
            ),
            (429, "", "Try again"),
        ] {
            let e = explain("OpenRouter", status, text).unwrap().to_string();
            assert!(e.contains(says), "{e}");
        }
        assert!(explain("OpenRouter", 404, "no such page").is_none());
        assert!(explain("OpenRouter", 500, "").is_none());
    }

    #[test]
    fn a_provider_is_known_by_its_address() {
        assert!(known_address("https://openrouter.ai/api/v1"));
        assert!(!known_address("https://openrouter.ai.example.com/v1"));
        assert!(!known_address("http://localhost:1234/v1"));
    }
}
