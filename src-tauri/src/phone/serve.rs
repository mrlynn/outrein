//! Answers phones: who may come in, and what happens when they ask.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use outrein_phone_link::{
    BUSY, ChatUpdate, Connection, Endpoint, Home, Invite, LEVEL, Receiver, Refusal, Request, Roost,
    SecretKey, Sender, ToMac, ToPhone, VERSION, With, accept, endpoint, lost, relay, relayed,
    usual_relays, watch_relays, words,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{Semaphore, mpsc, oneshot};

use super::bag::{self, Bag};
use super::{hub, roost, view};
use crate::agent::{ChatEvent, RunArgs};
use crate::awake::{Awake, When};
use crate::error::{AppError, AppResult};
use crate::speak::natural;
use crate::{AppState, auto, db, menubar, place, profiles, secrets, vision};

const SETTING: &str = "phones";
const KEY: &str = "phone.key";
/// Tried first, so the port is the same after the data is moved to a new Mac.
const PORT: u16 = 47_310;
const INVITED_FOR: Duration = Duration::from_secs(5 * 60);
const TRIES: u8 = 5;
/// Links at the same time, strangers included.
const LINKS: usize = 12;
/// A first word is short, and so is anything a phone asks but a message.
const FIRST_WORD: usize = 4 * 1024;
const LONGEST: usize = 512 * 1024;
/// A reply being written is sent this often.
const PACE: Duration = Duration::from_millis(90);

/// What the app does for a phone. A test has a smaller one.
pub trait Host: Send + Sync + 'static {
    fn state(&self) -> &AppState;
    fn emit(&self, event: &str, payload: Value);
    fn stop(&self, job: &str) -> bool;
    /// After a run, which may have made an assistant.
    fn settled(&self);
}

pub type AnyHost = Arc<dyn Host>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Known {
    pub id: String,
    pub name: String,
    pub paired_at: String,
    #[serde(default)]
    pub last_seen: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Config {
    on: bool,
    port: u16,
    phones: Vec<Known>,
    /// Phones may come from other networks too.
    away: bool,
    /// The person's own relay, or empty for the usual ones.
    relay: String,
    /// Don't fall asleep while plugged in, so phones can always reach it.
    awake: bool,
}

impl Config {
    /// Who helps phones find this Mac. Nobody, unless the person wants that.
    fn relays(&self) -> Vec<String> {
        match (self.away, self.relay.is_empty()) {
            (false, _) => Vec::new(),
            (true, true) => usual_relays(),
            (true, false) => vec![self.relay.clone()],
        }
    }
}

fn config(state: &AppState) -> Config {
    let saved = db::get_setting(&state.db.lock().unwrap(), SETTING);
    let saved = saved.ok().flatten();
    saved
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn change(state: &AppState, f: impl FnOnce(&mut Config)) -> AppResult<()> {
    let conn = state.db.lock().unwrap();
    let mut c: Config = db::get_setting(&conn, SETTING)?
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    f(&mut c);
    let text = serde_json::to_string(&c).map_err(|e| AppError::Other(e.to_string()))?;
    db::set_setting(&conn, SETTING, &text)
}

struct Waiting {
    phone: String,
    name: String,
    words: String,
    tell: oneshot::Sender<bool>,
}

struct Invited {
    secret: String,
    until: Instant,
    until_ms: i64,
    wrong: u8,
    waiting: Option<Waiting>,
}

/// Running, when phones are on.
struct Open {
    endpoint: Endpoint,
    name: String,
    /// Names and addresses with the port, best first.
    host: String,
    relays: Vec<String>,
}

/// A phone that leaves may be back in a moment: phones hang up when their
/// screen goes dark.
const BACK_SOON: Duration = Duration::from_secs(10 * 60);

/// What keeps the Mac awake for phones.
#[derive(Default)]
struct Held {
    /// The person asked for it.
    always: Option<Awake>,
    /// A phone is here, or was a moment ago.
    visit: Option<Awake>,
    last: Option<Instant>,
}

static HELD: LazyLock<Mutex<Held>> = LazyLock::new(Default::default);

/// Keeps the Mac awake if a phone needs it now, and lets it sleep if not.
fn settle(host: &AnyHost) {
    let c = config(host.state());
    let on = c.on && !c.phones.is_empty();
    let here = !HERE.lock().unwrap().is_empty();
    let mut held = HELD.lock().unwrap();
    if here {
        held.last = Some(Instant::now());
    }
    let soon = held.last.is_some_and(|t| t.elapsed() < BACK_SOON);
    let hold = |slot: &mut Option<Awake>, want: bool, when: When| match want {
        true => drop(slot.get_or_insert_with(|| Awake::hold(when))),
        false => *slot = None,
    };
    hold(&mut held.always, on && c.awake, When::PluggedIn);
    hold(&mut held.visit, on && soon, When::Always);
}

static OPEN: LazyLock<tokio::sync::Mutex<Option<Open>>> = LazyLock::new(Default::default);
static INVITED: Mutex<Option<Invited>> = Mutex::new(None);
/// Links with phones that were let in, by phone.
static HERE: LazyLock<Mutex<HashMap<String, Vec<Connection>>>> = LazyLock::new(Default::default);
/// Messages already taken, so one that is sent again isn't said again.
static SAID: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
/// Why phones can't come in although they are on.
static TROUBLE: Mutex<Option<String>> = Mutex::new(None);

/// At launch: opens the door if it was left open.
pub async fn start(host: AnyHost) {
    let on = {
        let c = config(host.state());
        c.on && !c.phones.is_empty()
    };
    if on && let Err(e) = open(&host).await {
        eprintln!("phones: {e}");
    }
    settle(&host);
}

/// This Mac's own key. The Keychain may ask the person first, and that can
/// take as long as they like.
async fn own_key() -> AppResult<SecretKey> {
    tokio::task::spawn_blocking(|| {
        let saved = secrets::get(KEY).and_then(|k| B64.decode(k).ok());
        if let Some(bytes) = saved.and_then(|b| <[u8; 32]>::try_from(b).ok()) {
            return Ok(SecretKey::from_bytes(&bytes));
        }
        let key = SecretKey::generate();
        secrets::set(KEY, &B64.encode(key.to_bytes()))?;
        Ok(key)
    })
    .await
    .map_err(|e| AppError::Other(e.to_string()))?
}

fn ask_mac(what: &str) -> Option<String> {
    let out = std::process::Command::new("scutil")
        .args(["--get", what])
        .output()
        .ok()?;
    let name = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !name.is_empty()).then_some(name)
}

pub async fn open(host: &AnyHost) -> AppResult<()> {
    let done = open_door(host).await;
    *TROUBLE.lock().unwrap() = done.as_ref().err().map(ToString::to_string);
    host.emit("phones-changed", Value::Null);
    done
}

async fn open_door(host: &AnyHost) -> AppResult<()> {
    let mut door = OPEN.lock().await;
    if door.is_some() {
        return Ok(());
    }
    let key = own_key().await?;
    let (name, local) = tokio::task::spawn_blocking(|| {
        let name = ask_mac("ComputerName").unwrap_or_else(|| "your Mac".into());
        (name, ask_mac("LocalHostName"))
    })
    .await
    .map_err(|e| AppError::Other(e.to_string()))?;
    let c = config(host.state());
    let relays = c.relays();
    let kept = match c.port {
        0 => PORT,
        port => port,
    };
    let endpoint = match endpoint(key.clone(), kept, &relays).await {
        Ok(e) => e,
        Err(_) => endpoint(key, 0, &relays)
            .await
            .map_err(|e| AppError::Other(e.to_string()))?,
    };
    let port = endpoint.bound_sockets().first().map_or(0, |a| a.port());
    change(host.state(), |c| {
        c.on = true;
        c.port = port;
    })?;
    tokio::spawn(answer_the_door(
        host.clone(),
        endpoint.clone(),
        name.clone(),
    ));
    if !relays.is_empty() {
        let host = host.clone();
        tokio::spawn(watch_relays(endpoint.clone(), move || {
            host.emit("phones-changed", Value::Null);
        }));
    }
    *door = Some(Open {
        relays,
        endpoint,
        name,
        host: local.map_or_else(String::new, |l| format!("{l}.local:{port}")),
    });
    Ok(())
}

pub async fn close(host: &AnyHost) -> AppResult<()> {
    uninvite();
    change(host.state(), |c| c.on = false)?;
    if let Some(open) = OPEN.lock().await.take() {
        open.endpoint.close().await;
    }
    *TROUBLE.lock().unwrap() = None;
    settle(host);
    host.emit("phones-changed", Value::Null);
    Ok(())
}

/// Whether the Mac stays awake for phones while it is plugged in.
pub fn stay_awake(host: &AnyHost, on: bool) -> AppResult<()> {
    change(host.state(), |c| c.awake = on)?;
    settle(host);
    host.emit("phones-changed", Value::Null);
    Ok(())
}

/// Lets phones come from other networks, or only from this one. `with` is the
/// person's own relay, or empty for the usual ones. Phones that are here come
/// back by themselves and learn the new way in.
pub async fn away(host: &AnyHost, on: bool, with: &str) -> AppResult<()> {
    let with = match with.trim() {
        "" => String::new(),
        text => relay(text).ok_or_else(|| {
            AppError::Other(
                "That isn’t a relay’s address. It looks like https://relay.example.com.".into(),
            )
        })?,
    };
    let old = config(host.state()).relays();
    change(host.state(), |c| {
        c.away = on;
        c.relay = with;
    })?;
    if config(host.state()).relays() != old {
        // On its own, so the door is free again when it opens.
        let door = OPEN.lock().await.take();
        if let Some(door) = door {
            door.endpoint.close().await;
            open(host).await?;
        }
    }
    host.emit("phones-changed", Value::Null);
    Ok(())
}

/// Where phones find this Mac.
fn places(open: &Open) -> Vec<String> {
    places_of(&open.endpoint, &open.host)
}

fn places_of(endpoint: &Endpoint, host: &str) -> Vec<String> {
    let port = endpoint.bound_sockets().first().map_or(0, |a| a.port());
    let addr = endpoint.addr();
    let mut ips = ways(addr.ip_addrs().map(|a| a.ip()));
    ips.iter_mut().for_each(|ip| *ip = format!("{ip}:{port}"));
    if !host.is_empty() {
        ips.push(host.into());
    }
    ips
}

/// The addresses worth telling a phone: at home first, then over Tailscale.
fn ways(all: impl Iterator<Item = IpAddr>) -> Vec<String> {
    let mut all: Vec<Ipv4Addr> = all
        .filter_map(|ip| match ip {
            IpAddr::V4(v4) => Some(v4),
            IpAddr::V6(_) => None,
        })
        .collect();
    all.sort();
    all.dedup();
    let home = all.iter().filter(|ip| ip.is_private()).take(4);
    let far = all.iter().filter(|ip| place::is_tailscale(**ip)).take(1);
    home.chain(far).map(ToString::to_string).collect()
}

/// What a phone that is let in keeps, to find this Mac next time.
async fn welcome(door: &Endpoint, mac: &str) -> ToPhone {
    let (local, relays) = {
        let open = OPEN.lock().await;
        let open = open.as_ref().map(|o| (o.host.clone(), o.relays.clone()));
        open.unwrap_or_default()
    };
    ToPhone::Welcome {
        mac: mac.to_string(),
        at: places_of(door, &local),
        relays,
        level: LEVEL,
    }
}

pub async fn invite(host: &AnyHost) -> AppResult<()> {
    open(host).await?;
    let secret = uuid::Uuid::new_v4().simple().to_string();
    *INVITED.lock().unwrap() = Some(Invited {
        secret,
        until: Instant::now() + INVITED_FOR,
        until_ms: chrono::Utc::now().timestamp_millis() + INVITED_FOR.as_millis() as i64,
        wrong: 0,
        waiting: None,
    });
    host.emit("phones-changed", Value::Null);
    Ok(())
}

pub fn uninvite() {
    *INVITED.lock().unwrap() = None;
}

/// The person compared the words. False when no phone is waiting any more.
pub fn confirm(yes: bool) -> bool {
    let mut invited = INVITED.lock().unwrap();
    let waiting = invited.as_mut().and_then(|i| i.waiting.take());
    // The code is used up either way.
    *invited = None;
    waiting.is_some_and(|w| w.tell.send(yes).is_ok())
}

/// Whether the phone with this key may still come in.
pub fn knows(state: &AppState, id: &str) -> bool {
    config(state).phones.iter().any(|p| p.id == id)
}

pub fn remove(host: &AnyHost, id: &str) -> AppResult<()> {
    change(host.state(), |c| c.phones.retain(|p| p.id != id))?;
    if config(host.state()).phones.is_empty() {
        roost::forget_phones(host.state())?;
    }
    let links = HERE.lock().unwrap().remove(id).unwrap_or_default();
    for link in links {
        link.close(0u32.into(), b"removed");
    }
    settle(host);
    host.emit("phones-changed", Value::Null);
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Phone {
    #[serde(flatten)]
    known: Known,
    here: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Asking {
    name: String,
    words: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Invitation {
    /// The same as the code, to paste.
    link: String,
    /// The code's rows, `1` for a dark square.
    code: Vec<String>,
    /// Unix milliseconds.
    until: i64,
    asking: Option<Asking>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    on: bool,
    mac: String,
    phones: Vec<Phone>,
    invitation: Option<Invitation>,
    trouble: Option<String>,
    away: bool,
    /// The person's own relay, or empty.
    relay: String,
    /// A phone on another network could come in right now.
    reachable: bool,
    awake: bool,
}

pub async fn status(host: &AnyHost) -> AppResult<Status> {
    let open = OPEN.lock().await;
    let c = config(host.state());
    let (away, relay, awake) = (c.away, c.relay, c.awake);
    let here = HERE.lock().unwrap();
    let phones = c
        .phones
        .into_iter()
        .map(|known| Phone {
            here: here.contains_key(&known.id),
            known,
        })
        .collect();
    drop(here);
    let mut invited = INVITED.lock().unwrap();
    if invited.as_ref().is_some_and(|i| i.until < Instant::now()) {
        *invited = None;
    }
    let invitation = match (&*open, &*invited) {
        (Some(open), Some(i)) => {
            let link = Invite {
                mac: open.endpoint.id(),
                at: places(open),
                secret: i.secret.clone(),
            }
            .to_string();
            Some(Invitation {
                code: rows(&link)?,
                link,
                until: i.until_ms,
                asking: i.waiting.as_ref().map(|w| Asking {
                    name: w.name.clone(),
                    words: w.words.clone(),
                }),
            })
        }
        _ => None,
    };
    Ok(Status {
        on: c.on,
        mac: open.as_ref().map_or_else(String::new, |o| o.name.clone()),
        phones,
        invitation,
        trouble: TROUBLE.lock().unwrap().clone(),
        away,
        relay,
        awake,
        reachable: open.as_ref().is_some_and(|o| relayed(&o.endpoint)),
    })
}

fn rows(link: &str) -> AppResult<Vec<String>> {
    // A forgiving level, since Pip sits in the middle of it.
    let code = qrcode::QrCode::with_error_correction_level(link, qrcode::EcLevel::Q)
        .map_err(|e| AppError::Other(e.to_string()))?;
    let dark = |c: &qrcode::Color| match c {
        qrcode::Color::Dark => '1',
        qrcode::Color::Light => '0',
    };
    let all = code.to_colors();
    let width = code.width();
    Ok(all
        .chunks(width)
        .map(|r| r.iter().map(dark).collect())
        .collect())
}

async fn answer_the_door(host: AnyHost, endpoint: Endpoint, mac: String) {
    let room = Arc::new(Semaphore::new(LINKS));
    while let Some(coming) = endpoint.accept().await {
        let Ok(seat) = room.clone().try_acquire_owned() else {
            coming.refuse();
            continue;
        };
        let (host, mac, door) = (host.clone(), mac.clone(), endpoint.clone());
        tokio::spawn(async move {
            let _seat = seat;
            let coming = tokio::time::timeout(Duration::from_secs(10), async { coming.await });
            if let Ok(Ok(conn)) = coming.await {
                visit(&host, &door, &mac, &conn).await;
                conn.close(0u32.into(), b"");
            }
        });
    }
}

/// Compares every character, so how long it takes says nothing.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0
}

/// A phone's own name for itself, without anything that isn't a name.
fn tidy(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
    match name.trim() {
        "" => "Phone".into(),
        name => name.into(),
    }
}

/// Lets the phone in, or says why not.
async fn greet(
    host: &AnyHost,
    door: &Endpoint,
    conn: &Connection,
    tx: &mut Sender,
    first: ToMac,
) -> Result<(), Refusal> {
    let id = conn.remote_id().to_string();
    let (ToMac::Hello { version } | ToMac::Pair { version, .. }) = &first else {
        return Err(Refusal::Stranger);
    };
    if *version != VERSION {
        return Err(Refusal::Version);
    }
    let ToMac::Pair { name, secret, .. } = first else {
        let known = config(host.state()).phones.iter().any(|p| p.id == id);
        return known.then_some(()).ok_or(Refusal::Stranger);
    };
    let words = words(&door.id(), &conn.remote_id(), &secret);
    let name = tidy(&name);
    let answer = {
        let mut invited = INVITED.lock().unwrap();
        let i = invited
            .as_mut()
            .filter(|i| i.until > Instant::now() && i.waiting.is_none())
            .ok_or(Refusal::BadCode)?;
        if !same(&i.secret, &secret) {
            i.wrong += 1;
            if i.wrong >= TRIES {
                *invited = None;
            }
            return Err(Refusal::BadCode);
        }
        let (tell, answer) = oneshot::channel();
        i.waiting = Some(Waiting {
            phone: id.clone(),
            name: name.clone(),
            words: words.clone(),
            tell,
        });
        // The person may need a moment to walk over.
        i.until = i.until.max(Instant::now() + Duration::from_secs(120));
        answer
    };
    host.emit("phones-changed", Value::Null);
    let _ = tx.send(&ToPhone::Words { words }).await;
    let yes = tokio::select! {
        yes = answer => yes.unwrap_or(false),
        () = lost(conn) => false,
        () = tokio::time::sleep(INVITED_FOR) => false,
    };
    if let Some(i) = INVITED.lock().unwrap().as_mut() {
        i.waiting.take_if(|w| w.phone == id);
    }
    if yes {
        let now = db::now();
        let saved = change(host.state(), |c| {
            c.phones.retain(|p| p.id != id);
            c.phones.push(Known {
                id,
                name,
                paired_at: now.clone(),
                last_seen: now,
            });
        });
        saved.map_err(|_| Refusal::Declined)?;
    }
    host.emit("phones-changed", Value::Null);
    yes.then_some(()).ok_or(Refusal::Declined)
}

async fn visit(host: &AnyHost, door: &Endpoint, mac: &str, conn: &Connection) {
    let Ok((mut tx, mut rx)) = accept(conn).await else {
        return;
    };
    let first = rx.next_within::<ToMac>(FIRST_WORD);
    let Ok(Ok(first)) = tokio::time::timeout(Duration::from_secs(10), first).await else {
        return;
    };
    if let Err(why) = greet(host, door, conn, &mut tx, first).await {
        let _ = tx.send(&ToPhone::Refused { why }).await;
        return tx.finish().await;
    }
    let id = conn.remote_id().to_string();
    let told = welcome(door, mac).await;
    if tx.send(&told).await.is_err() {
        return;
    }
    let me = conn.stable_id();
    HERE.lock()
        .unwrap()
        .entry(id.clone())
        .or_default()
        .push(conn.clone());
    settle(host);
    seen(host, &id);
    // Removed between the greeting and now.
    if config(host.state()).phones.iter().any(|p| p.id == id) {
        follow(host, &id, door, conn, tx, rx, told).await;
    }
    {
        let mut here = HERE.lock().unwrap();
        if let Some(links) = here.get_mut(&id) {
            links.retain(|c| c.stable_id() != me);
            if links.is_empty() {
                here.remove(&id);
            }
        }
    }
    HELD.lock().unwrap().last = Some(Instant::now());
    seen(host, &id);
    let host = host.clone();
    tokio::spawn(async move {
        tokio::time::sleep(BACK_SOON).await;
        settle(&host);
    });
}

fn seen(host: &AnyHost, id: &str) {
    let _ = change(host.state(), |c| {
        for p in c.phones.iter_mut().filter(|p| p.id == id) {
            p.last_seen = db::now();
        }
    });
    host.emit("phones-changed", Value::Null);
}

/// What this link has been sent.
#[derive(Default)]
struct Sent {
    home: Option<Home>,
    facts: Option<u64>,
    open: Option<String>,
    chat: Option<ChatUpdate>,
    saved: Option<(u64, view::Saved)>,
    /// The phone shows Roost.
    roost: bool,
    board: Option<Roost>,
}

pub async fn on_host<T: Send + 'static>(
    host: &AnyHost,
    f: impl FnOnce(&AnyHost) -> T + Send + 'static,
) -> Option<T> {
    let host = host.clone();
    tokio::task::spawn_blocking(move || f(&host)).await.ok()
}

impl Sent {
    /// Sends what is new. `check` looks at everything again, for what changes
    /// without a run saying so.
    async fn update(
        &mut self,
        host: &AnyHost,
        mac: &str,
        tx: &mut Sender,
        check: bool,
    ) -> Result<(), outrein_phone_link::Error> {
        let facts = hub::facts();
        let fresh = check || self.facts != Some(facts);
        if fresh {
            self.facts = Some(facts);
            if let Some(Ok(home)) = on_host(host, |h| view::home(h.state())).await
                && self.home.as_ref() != Some(&home)
            {
                tx.send(&ToPhone::Home(home.clone())).await?;
                self.home = Some(home);
            }
        }
        if self.roost
            && (fresh || self.board.is_none())
            && let Some(Ok(board)) = on_host(host, |h| roost::board(h.state())).await
            && self.board.as_ref() != Some(&board)
        {
            tx.send(&ToPhone::Roost(board.clone())).await?;
            self.board = Some(board);
        }
        let Some(open) = self.open.clone() else {
            return Ok(());
        };
        let live = hub::live(&open);
        if check || self.saved.as_ref().is_none_or(|(n, _)| *n != live.saved) {
            let id = open.clone();
            let saved = on_host(host, move |h| view::saved(h.state(), &id)).await;
            self.saved = match saved {
                Some(Ok(Some(s))) => Some((live.saved, s)),
                _ => None,
            };
        }
        if let Some((_, saved)) = &self.saved {
            let now = saved.with(&open, &live, mac);
            if let Some(news) = view::since(self.chat.as_ref(), &now) {
                tx.send(&ToPhone::Chat(news)).await?;
                self.chat = Some(now);
            }
        }
        Ok(())
    }
}

async fn follow(
    host: &AnyHost,
    phone: &str,
    door: &Endpoint,
    conn: &Connection,
    mut tx: Sender,
    rx: Receiver,
    mut told: ToPhone,
) {
    let mac = {
        let open = OPEN.lock().await;
        open.as_ref().map_or("your Mac".into(), |o| o.name.clone())
    };
    let name = {
        let known = config(host.state()).phones;
        let me = known.into_iter().find(|p| p.id == phone);
        me.map_or_else(String::new, |p| p.name)
    };
    let mut news = hub::news();
    let mut asked = listen_to(rx);
    let (done, mut answers) = mpsc::channel(32);
    let mut tick = tokio::time::interval(Duration::from_secs(2));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut sent = Sent::default();
    let bag = Arc::new(Mutex::new(Bag::default()));
    loop {
        let mut check = false;
        tokio::select! {
            ask = asked.recv() => match ask {
                Some((re, what)) => {
                    if let Request::Open { chat } = &what {
                        sent.open = chat.clone().filter(|_| view::sensible(&what));
                        sent.chat = None;
                        sent.saved = None;
                    }
                    if let Request::Roost { on } = &what {
                        sent.roost = *on;
                        sent.board = None;
                    }
                    let keep = match &what {
                        Request::Keep { chats } if view::sensible(&what) => chats.clone(),
                        _ => Vec::new(),
                    };
                    for chat in keep {
                        let id = chat.clone();
                        let saved = on_host(host, move |h| view::saved(h.state(), &id)).await;
                        let Some(Ok(Some(saved))) = saved else {
                            continue;
                        };
                        let all = saved.with(&chat, &hub::live(&chat), &mac);
                        if tx.send(&ToPhone::Kept(all)).await.is_err() {
                            return;
                        }
                    }
                    please(host, (phone, &name), &bag, re, what, done.clone());
                }
                None => return,
            },
            Some(answer) = answers.recv() => {
                if tx.send(&answer).await.is_err() {
                    return;
                }
            }
            new = news.changed() => {
                if new.is_err() {
                    return;
                }
                tokio::time::sleep(PACE).await;
                news.mark_unchanged();
            }
            _ = tick.tick() => check = true,
            () = lost(conn) => return,
        }
        if check {
            // Tailscale was turned on, or the Mac moved to another network.
            let now = welcome(door, &mac).await;
            if now != told {
                if tx.send(&now).await.is_err() {
                    return;
                }
                told = now;
            }
        }
        if sent.update(host, &mac, &mut tx, check).await.is_err() {
            return;
        }
    }
}

/// Reads on its own, since a message that is half read can't be put back.
fn listen_to(mut rx: Receiver) -> mpsc::Receiver<(u32, Request)> {
    let (tx, asked) = mpsc::channel(16);
    tokio::spawn(async move {
        while let Ok(ToMac::Please { re, what }) = rx.next_within(LONGEST).await {
            if tx.send((re, what)).await.is_err() {
                return;
            }
        }
    });
    asked
}

fn please(
    host: &AnyHost,
    (key, phone): (&str, &str),
    bag: &Arc<Mutex<Bag>>,
    re: u32,
    what: Request,
    done: mpsc::Sender<ToPhone>,
) {
    let (host, phone, bag) = (host.clone(), phone.to_string(), bag.clone());
    let key = key.to_string();
    tokio::spawn(async move {
        let error = if !view::sensible(&what) {
            Some("That can't be done from a phone.".into())
        } else {
            match what {
                Request::Open { .. }
                | Request::Ping
                | Request::Keep { .. }
                | Request::Roost { .. } => None,
                Request::Ready { card, ready } => {
                    let moved = on_host(&host, move |h| roost::ready(h.state(), &card, ready));
                    let moved = moved.await;
                    hub::changed();
                    match moved {
                        Some(Ok(())) => None,
                        Some(Err(e)) => Some(e.to_string()),
                        None => Some("Something went wrong.".into()),
                    }
                }
                Request::Command { id, yes } => {
                    let passed = roost::answer(&host, &key, &phone, id, yes).await;
                    hub::changed();
                    passed.err()
                }
                Request::Plan { card, tool, job } => {
                    let plan = on_host(&host, move |h| {
                        roost::plan(h.state(), &key, &card, &tool, &job)
                    });
                    match plan.await {
                        Some(Ok(plan)) => {
                            let _ = done.send(ToPhone::Plan(plan)).await;
                            None
                        }
                        Some(Err(e)) => Some(e.to_string()),
                        None => Some("Something went wrong.".into()),
                    }
                }
                Request::Start { plan } => {
                    let begun = roost::begin(&host, &key, &phone, &plan).await;
                    hub::changed();
                    begun.err().map(|e| e.to_string())
                }
                Request::Halt { card } => {
                    let ended = roost::halt(&host, &key, &phone, card).await;
                    hub::changed();
                    ended.err().map(|e| e.to_string())
                }
                Request::Answer { id, yes } => {
                    let call = on_host(&host, move |h| view::answer(h.state(), &id, yes, &phone));
                    let call = call.await.flatten();
                    if let Some(call) = &call {
                        host.emit("approval-answered", json!(call));
                        menubar::changed();
                        hub::changed();
                    }
                    let over = "Pip isn't waiting for that any more.";
                    call.is_none().then(|| over.into())
                }
                Request::Apply { id, files } => {
                    let done = on_host(&host, move |h| view::apply(h.state(), &id, &files, &phone));
                    let done = done.await == Some(true);
                    menubar::changed();
                    hub::changed();
                    let over = "Pip isn't waiting for that any more.";
                    (!done).then(|| over.into())
                }
                Request::Stop { job } => {
                    let stopped = on_host(&host, move |h| h.stop(&job)).await;
                    hub::changed();
                    let over = "That has already stopped.";
                    (stopped != Some(true)).then(|| over.into())
                }
                Request::Choices => {
                    let list = crate::models_within(host.state(), Duration::from_secs(5)).await;
                    let all = match list {
                        Ok(list) => on_host(&host, move |h| view::choices(h.state(), &list)).await,
                        Err(e) => Some(Err(e)),
                    };
                    match all {
                        Some(Ok(all)) => {
                            let _ = done.send(ToPhone::Choices(all)).await;
                            None
                        }
                        Some(Err(e)) => Some(e.to_string()),
                        None => Some("Something went wrong.".into()),
                    }
                }
                Request::Sound { id, text, voice } => {
                    match sound(host.state(), &text, &voice).await {
                        Ok(wav) => {
                            let data = B64.encode(wav.as_slice());
                            let _ = done.send(ToPhone::Sound { id, data }).await;
                            None
                        }
                        Err(why) => Some(why),
                    }
                }
                Request::Bring {
                    file,
                    name,
                    at,
                    data,
                } => bag.lock().unwrap().add(&file, &name, at, &data).err(),
                Request::Say {
                    chat,
                    id,
                    text,
                    with,
                    files,
                } => {
                    let said = format!("{phone}/{id}");
                    let again = {
                        let mut all = SAID.lock().unwrap();
                        let again = all.contains(&said);
                        if !again {
                            all.push_back(said.clone());
                            if all.len() > 500 {
                                all.pop_front();
                            }
                        }
                        again
                    };
                    if again {
                        None
                    } else {
                        let brought = bag.lock().unwrap().get(&files);
                        let error = match brought {
                            Some(brought) => say(host, chat, text, with, brought).await.err(),
                            None => Some(AppError::Other(MISSING.into())),
                        };
                        if error.is_none() {
                            bag.lock().unwrap().forget(&files);
                        }
                        if error.is_some() {
                            // It wasn't said, so it may be tried again.
                            SAID.lock().unwrap().retain(|s| *s != said);
                        }
                        error.map(|e| e.to_string())
                    }
                }
            }
        };
        let _ = done.send(ToPhone::Done { re, error }).await;
    });
}

/// Words in Pip's natural voice. The phone's own voice says them when there is
/// a reason not to.
async fn sound(state: &AppState, text: &str, voice: &str) -> Result<Arc<Vec<u8>>, String> {
    let voice = natural::voice_of(voice).ok_or("That voice isn't on your Mac.")?;
    if natural::resting() {
        return Err("The natural voice didn't work a moment ago.".into());
    }
    natural::sound(&state.data_dir, text.trim(), voice, 1.0)
        .await
        .map_err(|no| match no {
            natural::No::Loading => "The natural voice is still loading.".into(),
            natural::No::Failed(why) => {
                natural::failed(why.clone());
                why
            }
        })
}

/// The link was new since they were brought.
const MISSING: &str = "What goes with this didn't arrive. Send it again.";

/// Says something in a chat, new or not. Comes back once it is saved, and the
/// reply goes on by itself, also when the phone is gone.
async fn say(
    host: AnyHost,
    chat: String,
    text: String,
    with: Option<With>,
    files: Vec<(String, Arc<Vec<u8>>)>,
) -> AppResult<()> {
    let other = |s: &str| AppError::Other(s.into());
    if text.trim().is_empty() && files.is_empty() {
        return Err(other("There is nothing to send."));
    }
    // Before anything is saved, so what can't be read leaves no trace.
    let read = on_host(&host, move |_| bag::read(&files)).await;
    let bag::Read {
        images,
        attachments,
    } = read.ok_or_else(|| other("Something went wrong."))??;
    let named = with.as_ref().is_some_and(|w| w.model.is_some());
    let id = chat.clone();
    let ready = on_host(&host, move |h| prepare(h.state(), &id, with)).await;
    let Ready {
        mut model,
        auto,
        tools,
        new,
    } = ready.ok_or_else(|| other("Something went wrong."))??;
    if !images.is_empty() && !auto {
        match sees(host.state(), &model, new && !named).await {
            Ok(m) => model = m,
            Err(e) => {
                if new {
                    let conn = host.state().db.lock().unwrap();
                    let _ = db::delete_conversation(&conn, &chat);
                }
                return Err(e);
            }
        }
    }
    let (saved, wait) = oneshot::channel();
    tokio::spawn(async move {
        // The phone may be gone long before the reply is done.
        let _awake = Awake::hold(When::Always);
        let begun = AtomicBool::new(false);
        let saved = Mutex::new(Some(saved));
        let sink = |event: ChatEvent| {
            // The window takes over from the first thing that happens.
            if !begun.swap(true, Ordering::Relaxed) {
                host.emit("phone-run", json!({ "chat": chat, "is": "start" }));
            }
            if matches!(event, ChatEvent::Started { .. })
                && let Some(saved) = saved.lock().unwrap().take()
            {
                let _ = saved.send(Ok(()));
            }
            host.emit(
                "phone-run",
                json!({ "chat": chat, "is": "event", "event": event }),
            );
            Ok(())
        };
        let args = RunArgs {
            conversation_id: chat.clone(),
            model,
            content: text,
            use_tools: tools,
            images,
            attachments,
        };
        let run = auto::run(host.state(), args, auto.then_some(true), &sink);
        let error = place::asked(crate::agent::from_phone(run)).await.err();
        if begun.load(Ordering::Relaxed) {
            let error = error.as_ref().map(ToString::to_string);
            let end = json!({ "chat": chat, "is": "end", "error": error });
            host.emit("phone-run", end);
        }
        if let Some(e) = error {
            match saved.lock().unwrap().take() {
                Some(saved) => {
                    if new {
                        let conn = host.state().db.lock().unwrap();
                        let _ = db::delete_conversation(&conn, &chat);
                    }
                    let _ = saved.send(Err(e));
                }
                None => hub::trouble(&chat, &e.to_string()),
            }
        }
        host.settled();
        hub::changed();
    });
    wait.await
        .unwrap_or_else(|_| Err(other("Something went wrong.")))
}

/// The model for a message with pictures: this one if it sees, or with `any`
/// another that does.
async fn sees(state: &AppState, model: &str, any: bool) -> AppResult<String> {
    if vision::detect(state, model).await?.supported {
        return Ok(model.into());
    }
    if !any {
        return Err(AppError::Other(
            "This chat's model can't see pictures. Pick another at the top, or start a new chat."
                .into(),
        ));
    }
    let list = crate::models_within(state, Duration::from_secs(5)).await?;
    let mut others = view::choices(state, &list)?.models;
    others.sort_by_key(|m| !vision::name_suggests_vision(&m.name));
    for m in others {
        let look = vision::detect(state, &m.key);
        let look = tokio::time::timeout(Duration::from_secs(3), look).await;
        if matches!(look, Ok(Ok(v)) if v.supported) {
            return Ok(m.key);
        }
    }
    Err(AppError::Other(
        "No model on your Mac can see pictures yet. You can get one there, under Explore.".into(),
    ))
}

struct Ready {
    model: String,
    auto: bool,
    tools: bool,
    new: bool,
}

fn prepare(state: &AppState, chat: &str, with: Option<With>) -> AppResult<Ready> {
    if state.running.lock().unwrap().contains_key(chat) || hub::live(chat).running {
        return Err(AppError::Other(BUSY.into()));
    }
    let known = {
        let conn = state.db.lock().unwrap();
        db::conversation_title_model(&conn, chat)?
            .map(|(_, model)| db::auto_model(&conn, chat).map(|auto| (model, auto)))
            .transpose()?
    };
    let new = known.is_none();
    if new && uuid::Uuid::parse_str(chat).is_err() {
        return Err(AppError::Other("That chat isn't on your Mac.".into()));
    }
    let picked = with
        .as_ref()
        .map(|w| pick(state, chat, w))
        .transpose()?
        .flatten();
    let (model, auto) = match (picked, known) {
        (Some(model), _) => (model, false),
        (None, Some((model, auto))) if !model.is_empty() => (model, auto),
        _ => view::model_for_new_chat(state)?,
    };
    let conn = state.db.lock().unwrap();
    if new {
        db::create_conversation_as(&conn, chat.into(), Some(model.clone()), None)?;
    }
    if new || with.is_some() {
        db::set_auto_model(&conn, chat, auto)?;
    }
    if let Some(w) = with {
        profiles::set_for_conversation(&conn, chat, w.assistant.as_deref())?;
    }
    let tools = match profiles::for_conversation(&conn, chat)? {
        Some(p) => p.use_tools,
        None => !menubar::context().lock().unwrap().no_tools,
    };
    Ok(Ready {
        model,
        auto,
        tools,
        new,
    })
}

/// The model that comes with what the person picked, if that says one. Never
/// one that costs money, whatever the phone asks for.
fn pick(state: &AppState, chat: &str, with: &With) -> AppResult<Option<String>> {
    let no = |s: &str| Err(AppError::Other(s.into()));
    let conn = state.db.lock().unwrap();
    let mut brings = None;
    if let Some(id) = &with.assistant {
        let Some(p) = profiles::get(&conn, id)? else {
            return no("That assistant isn't on your Mac any more.");
        };
        if view::costs(&conn, &p)? {
            return no("That assistant uses a cloud model. Ask it on your Mac.");
        }
        let before = profiles::for_conversation(&conn, chat)?;
        if before.is_none_or(|b| b.id != p.id) {
            brings = p.model.filter(|m| !m.trim().is_empty());
        }
    }
    if let Some(m) = &with.model
        && !view::may_pick(&conn, m)?
    {
        return no("That model can't be used from a phone.");
    }
    Ok(with.model.clone().or(brings))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::tests::{fake_ollama, fake_ollama_with, state_for, workspace_with};
    use outrein_phone_link::{Change, Choices, Entry, KEPT, Plan, Stage, StepState, connect};

    struct Bench {
        state: AppState,
        events: Mutex<Vec<(String, Value)>>,
    }

    impl Host for Bench {
        fn state(&self) -> &AppState {
            &self.state
        }

        fn emit(&self, event: &str, payload: Value) {
            self.events.lock().unwrap().push((event.into(), payload));
        }

        fn stop(&self, job: &str) -> bool {
            let chat = job.strip_prefix("chat:");
            chat.is_some_and(|c| {
                crate::stop_chat(&self.state, c);
                true
            })
        }

        fn settled(&self) {}
    }

    struct Pocket {
        conn: Connection,
        tx: Sender,
        rx: Receiver,
        home: Home,
        chat: ChatUpdate,
        done: HashMap<u32, Option<String>>,
        words: Option<String>,
        welcome: bool,
        relays: Vec<String>,
        kept: Vec<ChatUpdate>,
        choices: Choices,
        roost: Option<Roost>,
        plan: Option<Plan>,
        refused: Option<Refusal>,
        re: u32,
        /// The key's own end, which must live as long as the link.
        _own: Endpoint,
    }

    impl Pocket {
        async fn call(key: &SecretKey, to: &Invite, first: ToMac) -> Self {
            let own = endpoint(key.clone(), 0, &[]).await.unwrap();
            let port = to.at[0].rsplit(':').next().unwrap();
            let at = [format!("127.0.0.1:{port}")];
            let (conn, mut tx, rx) = connect(&own, to.mac, &at, &[]).await.unwrap();
            tx.send(&first).await.unwrap();
            Self {
                conn,
                tx,
                rx,
                home: Home::default(),
                chat: ChatUpdate::default(),
                done: HashMap::new(),
                words: None,
                welcome: false,
                relays: Vec::new(),
                kept: Vec::new(),
                choices: Choices::default(),
                roost: None,
                plan: None,
                refused: None,
                re: 0,
                _own: own,
            }
        }

        /// Reads until `enough`, keeping what a phone keeps.
        async fn until(&mut self, what: &str, enough: impl Fn(&Self) -> bool) {
            let wait = async {
                while !enough(self) {
                    match self.rx.next::<ToPhone>().await.expect(what) {
                        ToPhone::Words { words } => self.words = Some(words),
                        ToPhone::Welcome { relays, .. } => {
                            self.welcome = true;
                            self.relays = relays;
                        }
                        ToPhone::Refused { why } => self.refused = Some(why),
                        ToPhone::Home(home) => self.home = home,
                        ToPhone::Kept(chat) => self.kept.push(chat),
                        ToPhone::Choices(all) => self.choices = all,
                        ToPhone::Roost(board) => self.roost = Some(board),
                        ToPhone::Plan(plan) => self.plan = Some(plan),
                        ToPhone::Sound { .. } => panic!("no voice is here"),
                        ToPhone::Done { re, error } => {
                            self.done.insert(re, error);
                        }
                        ToPhone::Chat(new) => {
                            let order = new.order.clone().or(self.chat.order.clone());
                            let find = |id: &String| {
                                let all = new.entries.iter().chain(&self.chat.entries);
                                all.clone().find(|e| e.id() == id).cloned()
                            };
                            let entries = order.iter().flatten().filter_map(find).collect();
                            self.chat = ChatUpdate {
                                order: order.clone(),
                                entries,
                                ..new.clone()
                            };
                        }
                    }
                }
            };
            let wait = tokio::time::timeout(Duration::from_secs(20), wait);
            assert!(wait.await.is_ok(), "never: {what}");
        }

        async fn please(&mut self, what: Request) -> Option<String> {
            self.re += 1;
            let re = self.re;
            self.tx.send(&ToMac::Please { re, what }).await.unwrap();
            self.until("done", |p| p.done.contains_key(&re)).await;
            self.done.remove(&re).unwrap()
        }
    }

    fn pair(secret: &str) -> ToMac {
        ToMac::Pair {
            version: VERSION,
            name: "Pocket\n".into(),
            secret: secret.into(),
        }
    }

    fn hello() -> ToMac {
        ToMac::Hello { version: VERSION }
    }

    /// One test, since a Mac has one door.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_phone_pairs_follows_a_chat_answers_and_is_removed() {
        let step = |command: &str| {
            let call =
                json!({ "function": { "name": "run_shell", "arguments": { "command": command } } });
            let say = json!({ "role": "assistant", "content": "I'll write it down.", "tool_calls": [call] });
            format!("{}\n", json!({ "message": say, "done": true }))
        };
        let end = |text: &str| {
            let say = json!({ "role": "assistant", "content": text });
            format!("{}\n", json!({ "message": say, "done": true }))
        };
        let edit = |path: &str, content: &str| json!({ "function": { "name": "write_file", "arguments": { "path": path, "content": content } } });
        let edits = {
            let calls = [edit("a.txt", "b"), edit("new.txt", "n")];
            let say = json!({ "role": "assistant", "content": "", "tool_calls": calls });
            format!("{}\n", json!({ "message": say, "done": true }))
        };
        let (url, heard) = fake_ollama(vec![
            step("echo yes > said.txt"),
            end("It is written."),
            step("echo no > never.txt"),
            end("Then I won't."),
            edits,
            end("Both are ready."),
            end("Only the first, then."),
            end("Two seeds and a windowsill."),
        ])
        .await;
        let state = state_for(&url);
        let ws = workspace_with("a.txt", "a");
        let chat = {
            let conn = state.db.lock().unwrap();
            // "Always allow" on the Mac doesn't reach the phone: it still asks below.
            db::set_setting(&conn, &crate::agent::permission_key("run_shell"), "allow").unwrap();
            let chat = db::create_conversation(&conn, Some("m".into()), Some(ws.clone())).unwrap();
            db::set_review_edits(&conn, &chat.id, Some(true)).unwrap();
            chat
        };
        let bench = Arc::new(Bench {
            state,
            events: Mutex::default(),
        });
        let host: AnyHost = bench.clone();
        assert!(!status(&host).await.unwrap().on);

        invite(&host).await.unwrap();
        let shown = status(&host).await.unwrap().invitation.unwrap();
        assert!(shown.code.iter().all(|r| r.len() == shown.code.len()));
        // A machine in a cloud may have no address at home.
        let mut to = {
            let open = OPEN.lock().await;
            let open = open.as_ref().unwrap();
            let port = open.endpoint.bound_sockets()[0].port();
            let secret = INVITED.lock().unwrap().as_ref().unwrap().secret.clone();
            assert!(shown.link.contains(&secret));
            Invite {
                mac: open.endpoint.id(),
                at: vec![format!("mac:{port}")],
                secret,
            }
        };

        // Strangers and wrong codes stay out.
        let key = SecretKey::generate();
        let mut p = Pocket::call(&key, &to, hello()).await;
        p.until("refused", |p| p.refused.is_some()).await;
        assert_eq!(p.refused, Some(Refusal::Stranger));
        let mut p = Pocket::call(&key, &to, pair("guess")).await;
        p.until("refused", |p| p.refused.is_some()).await;
        assert_eq!(p.refused, Some(Refusal::BadCode));

        // The right code isn't enough: the person says so on the Mac.
        let mut p = Pocket::call(&key, &to, pair(&to.secret)).await;
        p.until("words", |p| p.words.is_some()).await;
        let asking = status(&host).await.unwrap().invitation.unwrap().asking;
        let asking = asking.unwrap();
        assert_eq!(Some(asking.words), p.words);
        assert_eq!(asking.name, "Pocket");
        assert!(config(host.state()).phones.is_empty());
        assert!(confirm(true));
        p.until("home", |p| p.home.chats.len() == 1).await;
        assert!(p.welcome);
        assert!(status(&host).await.unwrap().phones[0].here);

        // The code was for one phone.
        let other = SecretKey::generate();
        let mut q = Pocket::call(&other, &to, pair(&to.secret)).await;
        q.until("refused", |q| q.refused.is_some()).await;
        assert_eq!(q.refused, Some(Refusal::BadCode));

        // It knows the phone from now on.
        p.conn.close(0u32.into(), b"");
        let mut p = Pocket::call(&key, &to, hello()).await;
        p.until("welcome", |p| p.welcome).await;

        let open = Request::Open {
            chat: Some(chat.id.clone()),
        };
        assert_eq!(p.please(open).await, None);
        let write = |id: &str| Request::Say {
            chat: chat.id.clone(),
            id: id.into(),
            text: "Write it down".into(),
            with: None,
            files: Vec::new(),
        };
        assert_eq!(p.please(write("1")).await, None);
        p.until("an ask", |p| p.home.asks.len() == 1).await;
        let ask = p.home.asks[0].clone();
        assert_eq!(ask.detail, "echo yes > said.txt");
        assert_eq!(ask.why, "I'll write it down.");
        assert!(!ask.mac_only);
        // Sent again after a dropped link, it isn't said twice.
        assert_eq!(p.please(write("1")).await, None);
        // Anything else waits for the reply.
        assert!(p.please(write("2")).await.is_some());
        let yes = Request::Answer {
            id: ask.id.clone(),
            yes: true,
        };
        assert_eq!(p.please(yes.clone()).await, None);
        assert!(p.please(yes.clone()).await.is_some());
        let over = |p: &Pocket| {
            let last = p.chat.entries.last();
            !p.chat.busy && matches!(last, Some(Entry::Pip { writing: false, .. }))
        };
        p.until("the reply", over).await;
        let kept: Vec<&str> = p.chat.entries.iter().map(Entry::id).collect();
        assert_eq!(kept.len(), 3, "{:?}", p.chat.entries);
        assert!(matches!(
            &p.chat.entries[0],
            Entry::Person { text, .. } if text == "Write it down"
        ));
        let Entry::Work { steps, .. } = &p.chat.entries[1] else {
            panic!("{:?}", p.chat.entries);
        };
        assert_eq!(steps[0].state, StepState::Done);
        assert_eq!(steps[0].text, "Running echo yes > said.txt");
        let at = |f: &str| std::path::Path::new(&ws).join(f);
        assert!(at("said.txt").exists());

        // A no is a no, and an old yes doesn't answer a new question.
        assert_eq!(p.please(write("3")).await, None);
        p.until("another ask", |p| {
            p.home.asks.first().is_some_and(|a| a.id != ask.id)
        })
        .await;
        assert!(p.please(yes).await.is_some());
        let no = Request::Answer {
            id: p.home.asks[0].id.clone(),
            yes: false,
        };
        assert_eq!(p.please(no).await, None);
        p.until("the second reply", |p| over(p) && p.chat.entries.len() == 6)
            .await;
        assert!(!at("never.txt").exists());

        // The window heard all of it, and nothing was allowed for good.
        let events = bench.events.lock().unwrap().clone();
        let of = |is: &str| {
            let runs = events.iter().filter(|(n, _)| n == "phone-run");
            runs.filter(|(_, v)| v["is"] == is).count()
        };
        assert_eq!((of("start"), of("end")), (2, 2));
        let answered = events.iter().filter(|(n, _)| n == "approval-answered");
        assert_eq!(answered.count(), 2);

        // Files are read on the phone, and said yes to one by one.
        assert_eq!(p.please(write("4")).await, None);
        for file in ["a.txt", "new.txt"] {
            p.until("an edit", |p| {
                let ask = p.home.asks.first();
                ask.is_some_and(|a| !a.pick && a.files.first().is_some_and(|f| f.path == file))
            })
            .await;
            let yes = Request::Answer {
                id: p.home.asks[0].id.clone(),
                yes: true,
            };
            assert_eq!(p.please(yes).await, None);
        }
        assert!(!at("new.txt").exists());
        p.until("a review", |p| p.home.asks.first().is_some_and(|a| a.pick))
            .await;
        let ask = p.home.asks[0].clone();
        assert!(!ask.mac_only);
        assert_eq!(ask.title, "Change 2 files?");
        let file = &ask.files[0];
        assert_eq!((file.path.as_str(), file.what), ("a.txt", Change::Changed));
        assert_eq!((file.added, file.removed), (1, 1));
        assert!(file.diff.contains("\n-a\n+b\n"), "{}", file.diff);
        assert_eq!(ask.files[1].what, Change::New);
        let apply = |files: &[&str]| Request::Apply {
            id: ask.id.clone(),
            files: files.iter().map(ToString::to_string).collect(),
        };
        // A yes that doesn't say to what, or names something else.
        let blind = Request::Answer {
            id: ask.id.clone(),
            yes: true,
        };
        assert!(p.please(blind).await.is_some());
        assert!(p.please(apply(&[])).await.is_some());
        assert!(p.please(apply(&["a.txt", "c.txt"])).await.is_some());
        assert!(!at("new.txt").exists());
        assert_eq!(p.please(apply(&["a.txt"])).await, None);
        assert!(p.please(apply(&["new.txt"])).await.is_some());
        p.until("the third reply", over).await;
        assert_eq!(std::fs::read_to_string(at("a.txt")).unwrap(), "b");
        assert!(!at("new.txt").exists());

        // What a phone brings goes with the message that names it.
        let mut picture = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(900, 600)
            .write_to(&mut picture, image::ImageFormat::Png)
            .unwrap();
        let bring = |file: &str, name: &str, bytes: &[u8]| Request::Bring {
            file: file.into(),
            name: name.into(),
            at: 0,
            data: B64.encode(bytes),
        };
        let with = |id: &str, files: &[&str]| Request::Say {
            chat: chat.id.clone(),
            id: id.into(),
            text: String::new(),
            with: None,
            files: files.iter().map(ToString::to_string).collect(),
        };
        let mode = |mode: &str| {
            let conn = host.state().db.lock().unwrap();
            db::set_setting(&conn, &vision::mode_key("m"), mode).unwrap();
        };
        let before = p.chat.entries.len();
        assert_eq!(p.please(with("5", &["gone"])).await, Some(MISSING.into()));
        for ask in [
            bring("f1", "seeds.md", b"Beans, then peas"),
            bring("f2", "Photo", picture.get_ref()),
        ] {
            assert_eq!(p.please(ask).await, None);
        }
        mode("off");
        let blind = p.please(with("5", &["f1", "f2"])).await.unwrap();
        assert!(blind.contains("can't see pictures"), "{blind}");
        assert_eq!(p.chat.entries.len(), before);
        // They are still there for the next try, and not after that.
        mode("on");
        assert_eq!(p.please(with("5", &["f1", "f2"])).await, None);
        p.until("a look at them", |p| {
            over(p) && p.chat.entries.len() == before + 2
        })
        .await;
        let Entry::Person { text, files, .. } = &p.chat.entries[before] else {
            panic!("{:?}", p.chat.entries);
        };
        assert_eq!((text.as_str(), files.len()), ("", 2));
        assert!(files[0].picture && files[0].small.is_some());
        assert_eq!(files[1].name, "seeds.md");
        let last = heard.lock().unwrap().last().unwrap().clone();
        assert!(last.contains("Beans, then peas") && last.contains("images"));
        assert_eq!(p.please(with("6", &["f1"])).await, Some(MISSING.into()));

        // A phone may keep a chat to read later, whole, but not all there are.
        let keep = |chats: Vec<String>| Request::Keep { chats };
        assert_eq!(
            p.please(keep(vec![chat.id.clone(), "gone".into()])).await,
            None
        );
        assert_eq!(p.kept.len(), 1);
        assert_eq!(p.kept[0].id, chat.id);
        assert!(p.kept[0].order.as_ref().unwrap().len() == p.kept[0].entries.len());
        assert!(
            p.please(keep(vec!["x".into(); KEPT + 1])).await.is_some(),
            "too many"
        );
        assert!(!status(&host).await.unwrap().awake);
        stay_awake(&host, true).unwrap();
        assert!(status(&host).await.unwrap().awake);
        assert!(HELD.lock().unwrap().always.is_some());
        assert!(HELD.lock().unwrap().visit.is_some());

        // Letting it in from elsewhere starts the door again, and the phone
        // comes back and learns the way. No relay is really there.
        assert!(p.relays.is_empty());
        assert!(away(&host, true, "http://relay.example.com").await.is_err());
        assert!(!status(&host).await.unwrap().away);
        for (on, relays) in [(true, vec!["http://127.0.0.1:9/"]), (false, vec![])] {
            away(&host, on, "http://127.0.0.1:9").await.unwrap();
            tokio::time::timeout(Duration::from_secs(5), lost(&p.conn))
                .await
                .unwrap();
            let open = OPEN.lock().await;
            let port = open.as_ref().unwrap().endpoint.bound_sockets()[0].port();
            drop(open);
            to.at = vec![format!("mac:{port}")];
            p = Pocket::call(&key, &to, hello()).await;
            p.until("in again", |p| p.welcome).await;
            assert_eq!(p.relays, relays);
            assert_eq!(status(&host).await.unwrap().away, on);
        }

        // Roost comes only when it is asked for, and again when it changed.
        {
            let conn = host.state().db.lock().unwrap();
            crate::roost::own::save(&conn, None, "Print labels", "", None).unwrap();
        }
        p.until("the line about Roost", |p| p.home.roost.is_some())
            .await;
        assert!(p.roost.is_none());
        assert_eq!(p.please(Request::Roost { on: true }).await, None);
        let mine = |p: &Pocket| {
            let mut cards = p.roost.iter().flat_map(|r| &r.cards);
            cards.find(|c| c.title == "Print labels").cloned()
        };
        let stage = |p: &Pocket| mine(p).map(|c| c.stage);
        p.until("the board", |p| stage(p) == Some(Stage::Ideas))
            .await;
        let card = mine(&p).unwrap().id;
        let ready = |card: &str| Request::Ready {
            card: card.into(),
            ready: true,
        };
        assert!(p.please(ready("roost-99")).await.is_some());
        assert_eq!(p.please(ready(&card)).await, None);
        p.until("the move", |p| stage(p) == Some(Stage::Ready))
            .await;

        claude_code_hears_the_phone(&host, &mut p).await;
        a_card_is_started_and_stopped(&host, &mut p).await;

        // Removing it ends the link, and it is a stranger again.
        let id = key.public().to_string();
        remove(&host, &id).unwrap();
        tokio::time::timeout(Duration::from_secs(5), lost(&p.conn))
            .await
            .unwrap();
        let mut p = Pocket::call(&key, &to, hello()).await;
        p.until("refused", |p| p.refused.is_some()).await;
        assert_eq!(p.refused, Some(Refusal::Stranger));
        // The next phone asks for that again.
        let may = roost::answers(host.state()).unwrap();
        assert!(!may.on && !may.starts);
        close(&host).await.unwrap();
        assert!(!status(&host).await.unwrap().on);
        assert!(HELD.lock().unwrap().always.is_none());
        std::fs::remove_dir_all(ws).unwrap();
    }

    /// Commands that two sessions of Claude Code ask about, answered from afar.
    async fn claude_code_hears_the_phone(host: &AnyHost, p: &mut Pocket) {
        use crate::roost::{answer, claude};
        let _turn = answer::tests::TURN.lock().await;
        let listed = r#"[{"sessionId":"s1","status":"waiting","waitingFor":"permission prompt"},
            {"sessionId":"s2","status":"busy"}]"#;
        *claude::PRETEND.lock().unwrap() = Some(listed);
        for session in ["s1", "s2"] {
            let conn = host.state().db.lock().unwrap();
            crate::roost::tools::Tool::Claude
                .choose(&conn, true)
                .unwrap();
            let sql = "INSERT INTO outside_work (id, source, app, session, folder, title, stage, asks, started_at, seen_at)
                       VALUES (?1, 'claude-code', 'Claude Code', ?1, '/g/garden', ?1, 'waiting', ?2, ?3, ?3)";
            let now = chrono::Utc::now().timestamp_millis();
            let asks = "It asks for your permission";
            conn.execute(sql, rusqlite::params![session, asks, now])
                .unwrap();
        }
        let command = |p: &Pocket, session: &str| {
            let mut cards = p.roost.iter().flat_map(|r| &r.cards);
            let card = cards.find(|c| c.title == session)?;
            card.needs.clone()?.command
        };
        let say = |id: &str, yes: bool| Request::Command { id: id.into(), yes };

        // The phone sees it, and learns how to answer only when it may.
        let first = answer::pretend("s1", "npm publish");
        let real = answer::of("s1").unwrap().id;
        p.until("the command", |p| command(p, "s1").is_some()).await;
        let seen = command(p, "s1").unwrap();
        assert_eq!((seen.text.as_str(), seen.ask), ("npm publish", None));
        let refused = p.please(say(&real, true)).await.unwrap();
        assert!(refused.contains("Connections"), "{refused}");
        roost::let_answer(host.state(), true).unwrap();
        hub::changed();
        let may = |p: &Pocket, s: &str| command(p, s).and_then(|c| c.ask);
        p.until("its question", |p| may(p, "s1").is_some()).await;
        assert_eq!(may(p, "s1").unwrap(), real);

        // It asks something else meanwhile, so the old answer goes nowhere.
        let second = answer::pretend("s1", "npm test");
        assert_eq!(first.await.unwrap(), None);
        assert_eq!(p.please(say(&real, true)).await.unwrap(), answer::GONE);
        p.until("the new one", |p| may(p, "s1").is_some_and(|id| id != real))
            .await;
        let id = may(p, "s1").unwrap();
        assert!(roost::answers(host.state()).unwrap().said.is_empty());
        assert_eq!(p.please(say(&id, true)).await, None);
        assert_eq!(second.await.unwrap(), Some(true));
        // One answer for one question.
        assert_eq!(p.please(say(&id, false)).await.unwrap(), answer::GONE);

        // A no, and one to a session that doesn't wait any more.
        let third = answer::pretend("s1", "npm test");
        let id = answer::of("s1").unwrap().id;
        assert_eq!(p.please(say(&id, false)).await, None);
        assert_eq!(third.await.unwrap(), Some(false));
        let late = answer::pretend("s2", "npm test");
        let id = answer::of("s2").unwrap().id;
        assert_eq!(p.please(say(&id, true)).await.unwrap(), answer::GONE);
        assert_eq!(late.await.unwrap(), None);

        // The Mac lists both, without what was asked.
        let kept = roost::answers(host.state()).unwrap().said;
        let short: Vec<_> = kept.iter().map(|s| (s.title.as_str(), s.yes)).collect();
        assert_eq!(short, [("s1", false), ("s1", true)]);
        assert!(kept.iter().all(|s| s.arrived && s.phone == "Pocket"));

        // Turned off again on the Mac.
        let last = answer::pretend("s1", "npm test");
        let id = answer::of("s1").unwrap().id;
        roost::let_answer(host.state(), false).unwrap();
        assert!(p.please(say(&id, true)).await.is_some());
        assert!(!last.is_finished());
        last.abort();
        roost::let_answer(host.state(), true).unwrap();
        *claude::PRETEND.lock().unwrap() = None;
    }

    /// A card of the person's own, built by a stand-in for Claude Code.
    async fn a_card_is_started_and_stopped(host: &AnyHost, p: &mut Pocket) {
        use crate::roost::{answer, claude, start};
        let _turn = answer::tests::TURN.lock().await;
        *claude::PRETEND.lock().unwrap() = Some("[]");
        let garden = workspace_with("a.txt", "a");
        start::tests::repo(std::path::Path::new(&garden));
        let id = {
            let conn = host.state().db.lock().unwrap();
            let sql = "INSERT INTO projects (id, name, workspace, created_at, updated_at) VALUES ('g', 'Garden', ?1, '', '')";
            conn.execute(sql, [&garden]).unwrap();
            let project = Some("g".to_string());
            crate::roost::own::save(&conn, None, "Water the beans", "", project.as_deref()).unwrap()
        };
        let id = format!("roost-{id}");
        let card = |p: &Pocket| {
            let mut all = p.roost.iter().flat_map(|r| &r.cards);
            all.find(|c| c.title == "Water the beans").cloned()
        };
        let plan = || Request::Plan {
            card: id.clone(),
            tool: "claude-code".into(),
            job: "build".into(),
        };
        let yes = |plan: &str| Request::Start { plan: plan.into() };
        p.until("the card", |p| card(p).is_some()).await;
        assert!(card(p).unwrap().could.is_empty());
        let refused = p.please(plan()).await.unwrap();
        assert!(refused.contains("Connections"), "{refused}");

        roost::let_start(host.state(), true).unwrap();
        hub::changed();
        p.until("what could start", |p| !card(p).unwrap().could.is_empty())
            .await;
        assert_eq!(p.please(plan()).await, None);
        let first = p.plan.take().unwrap();
        assert!(first.text.contains("Water the beans"));
        // Only the plan that was shown last, and only as long as it holds.
        assert!(p.please(yes("another")).await.is_some());
        let note = "And the peas";
        {
            let conn = host.state().db.lock().unwrap();
            let sql = "UPDATE board_cards SET note = ?1 WHERE title = 'Water the beans'";
            assert_eq!(conn.execute(sql, [note]).unwrap(), 1);
        }
        let refused = p.please(yes(&first.id)).await.unwrap();
        assert!(refused.contains("changed"), "{refused}");
        assert_eq!(p.please(plan()).await, None);
        let second = p.plan.take().unwrap();
        assert!(second.text.contains(note));
        // Turned off between the look and the yes.
        roost::let_start(host.state(), false).unwrap();
        assert!(p.please(yes(&second.id)).await.is_some());
        roost::let_start(host.state(), true).unwrap();
        assert_eq!(p.please(yes(&second.id)).await, None);
        assert!(p.please(yes(&second.id)).await.is_some(), "only once");

        // It is at work, so it can be stopped, and nothing else can.
        {
            let conn = host.state().db.lock().unwrap();
            let sql = "INSERT INTO outside_work (id, source, app, session, folder, title, stage, started_at, seen_at)
                       VALUES ('w', 'claude-code', 'Claude Code', 'abcdef12-1', '', 'Beans', 'working', ?1, ?1)";
            let now = chrono::Utc::now().timestamp_millis();
            conn.execute(sql, [now]).unwrap();
        }
        p.until("it at work", |p| card(p).unwrap().halt.is_some())
            .await;
        let halt = |card: &str| Request::Halt { card: card.into() };
        assert!(p.please(halt("s1")).await.is_some());
        assert_eq!(p.please(halt(&id)).await, None);
        let did: Vec<_> = roost::answers(host.state()).unwrap().said;
        let did: Vec<_> = did.iter().take(2).map(|s| s.did.as_str()).collect();
        assert_eq!(did, ["stop", "start"]);

        let conn = host.state().db.lock().unwrap();
        let copy = start::all(&conn).unwrap().pop().unwrap().folder;
        *claude::PRETEND.lock().unwrap() = None;
        std::fs::remove_dir_all(copy).unwrap();
        std::fs::remove_dir_all(garden).unwrap();
    }

    /// A Mac for a phone or simulator to visit, with a scripted model behind
    /// it. The link to paste goes to the file OUTREIN_PHONE_LINK names, and
    /// "They match" comes by itself. mobile/README.md says how to run it.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "waits for a real phone"]
    async fn a_mac_for_a_real_phone() {
        let link = std::env::var("OUTREIN_PHONE_LINK").expect("where to write the link");
        let command = "echo 'Broad beans first, tomatoes last' > garden.txt";
        let call =
            json!({ "function": { "name": "run_shell", "arguments": { "command": command } } });
        let ask = json!({ "role": "assistant", "content": "I'll note the order down for you.", "tool_calls": [call] });
        let edit = |path: &str, content: &str| json!({ "function": { "name": "write_file", "arguments": { "path": path, "content": content } } });
        let march = "# March\n\n1. Broad beans, outside\n2. Peas, along the south fence where it stays dry\n3. Tomatoes, on the windowsill\n";
        let edits = json!({ "role": "assistant", "content": "I'll put the plan in order.", "tool_calls": [
            edit("seeds.txt", "beans, peas\ntomatoes, not before May"),
            edit("plan/march.md", march),
        ] });
        let reply = json!({ "role": "assistant", "content": "Broad beans and peas can go out in early March." });
        let mut says = vec![ask, reply, edits];
        says.extend((0..20).map(|_| {
            json!({ "role": "assistant", "content": "Broad beans and peas can go out in early March.\n\nKeep the tomatoes on a windowsill until the frosts are over." })
        }));
        let says = says.into_iter();
        let says = says.map(|m| format!("{}\n", json!({ "message": m, "done": true })));
        let model = |name: &str| json!({ "name": name, "size": 6_600_000_000_u64 });
        let models = json!([model("qwen3.5:9b"), model("gemma4:12b")]);
        let (url, _) = fake_ollama_with(says.collect(), Some(models)).await;
        let mut state = state_for(&url);
        // A copy of a data folder with the natural voice in it.
        if let Ok(voice) = std::env::var("OUTREIN_PHONE_VOICE") {
            state.data_dir = voice.into();
        }
        let ws = workspace_with("seeds.txt", "beans, peas, tomatoes");
        {
            let conn = state.db.lock().unwrap();
            let chat = db::create_conversation(&conn, Some("m".into()), Some(ws.clone())).unwrap();
            db::rename_conversation(&conn, &chat.id, "Garden plan for March").unwrap();
            db::set_review_edits(&conn, &chat.id, Some(true)).unwrap();
            db::set_setting(&conn, &crate::agent::permission_key("write_file"), "allow").unwrap();
            profiles::install_starters(&conn).unwrap();
        }
        let host: AnyHost = Arc::new(Bench {
            state,
            events: Mutex::default(),
        });
        if let Ok(relay) = std::env::var("OUTREIN_PHONE_RELAY") {
            away(&host, true, &relay).await.unwrap();
        }
        invite(&host).await.unwrap();
        let shown = status(&host).await.unwrap().invitation.unwrap();
        std::fs::write(&link, shown.link).unwrap();
        let minutes = std::env::var("OUTREIN_PHONE_MINUTES").map_or(5, |m| m.parse().unwrap());
        let until = Instant::now() + Duration::from_secs(minutes * 60);
        while Instant::now() < until {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let asking = status(&host).await.unwrap().invitation;
            if let Some(asking) = asking.and_then(|i| i.asking) {
                eprintln!("{} shows {}", asking.name, asking.words);
                // Long enough to read them on the phone.
                tokio::time::sleep(Duration::from_secs(4)).await;
                confirm(true);
            }
        }
        close(&host).await.unwrap();
        let _ = std::fs::remove_file(link);
        std::fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn a_phone_learns_the_way_home_and_the_way_over_tailscale() {
        let all = [
            "100.101.7.8",
            "192.168.1.20",
            "8.8.8.8",
            "10.0.0.4",
            "fd7a:115c:a1e0::1",
            "100.128.0.1",
            "192.168.1.20",
        ];
        let all = all.iter().map(|ip| ip.parse().unwrap());
        assert_eq!(ways(all), ["10.0.0.4", "192.168.1.20", "100.101.7.8"]);
    }

    #[tokio::test]
    async fn a_picture_in_a_new_chat_goes_to_a_model_that_sees() {
        let model = |name: &str| json!({ "name": name, "size": 4_000_000_000_u64 });
        let models = json!([model("small:4b"), model("llava:13b")]);
        // What each model can do isn't said, so its name decides.
        let says = (0..9).map(|_| "{}\n".to_string()).collect();
        let (url, _) = fake_ollama_with(says, Some(models)).await;
        let state = state_for(&url);
        let found = sees(&state, "ollama::small:4b", true).await.unwrap();
        assert!(found.ends_with("llava:13b"), "{found}");
        assert_eq!(sees(&state, &found, false).await.unwrap(), found);
        let no = sees(&state, "ollama::small:4b", false).await.unwrap_err();
        assert!(no.to_string().contains("can't see pictures"));
    }

    #[tokio::test]
    async fn a_phone_picks_who_answers_but_never_a_cloud_model() {
        let state = state_for("http://127.0.0.1:9");
        let (wren, dear, chat) = {
            let conn = state.db.lock().unwrap();
            let mut all = crate::backend::load(&conn).unwrap();
            let mut cloud = all[0].clone();
            cloud.id = "far".into();
            cloud.kind = crate::backend::Kind::OpenAi;
            cloud.base_url = "https://models.example.com/v1".into();
            cloud.enabled = true;
            all.push(cloud);
            crate::backend::save(&conn, &all).unwrap();
            let new = |name: &str, model: Option<&str>, heavy: Option<&str>| {
                let p = json!({ "id": "", "name": name, "systemPrompt": "Write.", "model": model, "heavyModel": heavy, "useTools": false, "allowedTools": null });
                profiles::save(&conn, serde_json::from_value(p).unwrap()).unwrap()
            };
            let wren = new("Wren", Some("ollama::small"), None);
            let dear = new("Dear", None, Some("far::huge"));
            let chat = db::create_conversation(&conn, Some("ollama::m".into()), None).unwrap();
            (wren.id, dear.id, chat.id)
        };
        let list = crate::backend::ModelList {
            models: Vec::new(),
            unreachable: Vec::new(),
            warnings: Vec::new(),
        };
        let all = view::choices(&state, &list).unwrap();
        let names: Vec<_> = all.assistants.iter().map(|a| a.name.as_str()).collect();
        assert!(names.contains(&"Wren") && !names.contains(&"Dear"));

        let with = |assistant: Option<&String>, model: Option<&str>| {
            Some(With {
                assistant: assistant.cloned(),
                model: model.map(Into::into),
            })
        };
        let who = |chat: &str| {
            let conn = state.db.lock().unwrap();
            profiles::for_conversation(&conn, chat)
                .unwrap()
                .map(|p| p.name)
        };
        // Nobody picked: it stays as it is.
        assert_eq!(prepare(&state, &chat, None).unwrap().model, "ollama::m");
        let ready = prepare(&state, &chat, with(Some(&wren), None)).unwrap();
        assert_eq!(
            (ready.model.as_str(), ready.tools),
            ("ollama::small", false)
        );
        assert_eq!(who(&chat).as_deref(), Some("Wren"));
        let ready = prepare(&state, &chat, with(None, Some("ollama::other"))).unwrap();
        assert_eq!(ready.model, "ollama::other");
        assert_eq!(who(&chat), None);

        let new = uuid::Uuid::new_v4().to_string();
        for no in [
            with(Some(&dear), None),
            with(None, Some("far::huge")),
            with(None, Some("nowhere::x")),
            with(Some(&"gone".to_string()), None),
        ] {
            assert!(prepare(&state, &new, no).is_err());
        }
        assert!(prepare(&state, &new, with(Some(&wren), None)).unwrap().new);
        assert_eq!(who(&new).as_deref(), Some("Wren"));
    }

    #[test]
    fn names_are_only_names() {
        assert_eq!(tidy(" My\u{7} iPhone\n"), "My iPhone");
        assert_eq!(tidy("\n"), "Phone");
        assert_eq!(tidy(&"x".repeat(200)).len(), 40);
    }
}
