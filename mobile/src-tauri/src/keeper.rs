//! Keeps the link to the Mac: calls it, calls again when it went away, and
//! passes on what it says. The screens hear all of it as [`News`].

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use outrein_phone_link::{
    Connection, Invite, Receiver, Refusal, Request, Sender, ToMac, ToPhone, VERSION, connect,
    endpoint, lost,
};
use serde::Serialize;
use tokio::sync::{Notify, mpsc, oneshot, watch};

use crate::keep::{self, Mac};
use crate::voice::Sounds;

/// The person may first have to let the phone use the network.
const PAIRING_FOR: Duration = Duration::from_secs(45);
const LONGEST_WAIT: Duration = Duration::from_secs(12);
/// How often it checks that the app wasn't asleep, and how long counts as that.
const LOOK: Duration = Duration::from_secs(1);
const SLEPT: Duration = Duration::from_secs(4);
/// How long the Mac may be silent after it was asked whether it is there.
const ANSWER: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "is", rename_all = "camelCase")]
pub enum News {
    /// The Mac's name, or nothing when this phone belongs to none.
    Mac {
        name: Option<String>,
        /// Tailscale would reach it from another network.
        tailscale: bool,
    },
    Here {
        here: bool,
        /// What the Mac can do. `LEVEL` in phone-link.
        level: u32,
    },
    /// How pairing goes: the words to compare, or why it ended.
    Words {
        words: String,
    },
    Refused {
        why: Why,
    },
    Said {
        what: ToPhone,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    /// Not a code from Outrein.
    NotACode,
    /// Nobody answered at the addresses in the code.
    Unreachable,
    BadCode,
    Declined,
    /// The Mac removed this phone.
    Removed,
    Version,
    /// This phone couldn't keep its key.
    Locked,
}

type Tell = Arc<dyn Fn(News) + Send + Sync>;

struct Asked {
    what: Request,
    done: oneshot::Sender<Result<(), String>>,
}

pub struct Keeper {
    dir: PathBuf,
    tell: Tell,
    /// Goes to the link while there is one.
    out: Mutex<Option<mpsc::Sender<Asked>>>,
    /// Which Mac to call. Counts up when it should start over.
    turn: watch::Sender<u64>,
    invited: Mutex<Option<Invite>>,
    wake: Notify,
    /// What the Mac said aloud, until it is played.
    pub sounds: Sounds,
}

enum End {
    /// Call again.
    Lost,
    /// The Mac doesn't want this phone.
    Refused(Why),
}

impl Keeper {
    pub fn new(dir: PathBuf, tell: impl Fn(News) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            dir,
            tell: Arc::new(tell),
            out: Mutex::default(),
            turn: watch::Sender::new(0),
            invited: Mutex::default(),
            wake: Notify::new(),
            sounds: Sounds::default(),
        })
    }

    fn say(&self, news: News) {
        (self.tell)(news);
    }

    /// The Mac's name, when there is one.
    pub fn mac(&self) -> Option<Mac> {
        keep::mac(&self.dir)
    }

    /// The screens are listening. Before that, what the Mac says would be lost,
    /// so it is called now, or again if the page was loaded anew.
    pub fn begin(&self) {
        self.turn.send_modify(|n| *n += 1);
    }

    /// Starts pairing with the code from a Mac's screen.
    pub fn pair(&self, code: &str) {
        let invite = Invite::parse(code);
        if invite.is_none() {
            return self.say(News::Refused { why: Why::NotACode });
        }
        *self.invited.lock().unwrap() = invite;
        self.turn.send_modify(|n| *n += 1);
    }

    /// Stops pairing. Paired or not, it goes back to what it was.
    pub fn cancel(&self) {
        if self.invited.lock().unwrap().take().is_some() {
            self.turn.send_modify(|n| *n += 1);
        }
    }

    pub fn forget(&self) -> Result<(), String> {
        keep::set_mac(&self.dir, None).map_err(|e| e.to_string())?;
        self.invited.lock().unwrap().take();
        self.turn.send_modify(|n| *n += 1);
        self.say(News::Mac {
            name: None,
            tailscale: false,
        });
        Ok(())
    }

    /// The app is on screen again, or the phone changed networks. A wait
    /// between calls is over, and a link must show that it still works.
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    /// Asks the Mac for something. Nothing is kept for later: a yes that waits
    /// could answer a question that has changed.
    pub async fn please(&self, what: Request) -> Result<(), String> {
        let away = || "away".to_string();
        let out = self.out.lock().unwrap().clone().ok_or_else(away)?;
        let (done, answer) = oneshot::channel();
        out.send(Asked { what, done }).await.map_err(|_| away())?;
        answer.await.map_err(|_| away())?
    }

    pub async fn run(self: Arc<Self>) {
        let mut turn = self.turn.subscribe();
        let mut wait = Duration::ZERO;
        // `begin` may have come before this did.
        let _ = turn.wait_for(|n| *n > 0).await;
        loop {
            turn.mark_unchanged();
            let invite = self.invited.lock().unwrap().clone();
            let work = async {
                match invite {
                    Some(invite) => {
                        self.introduce(invite).await;
                        Duration::ZERO
                    }
                    None => match keep::mac(&self.dir) {
                        Some(mac) => self.visit(mac, wait).await,
                        None => std::future::pending().await,
                    },
                }
            };
            tokio::select! {
                next = work => wait = next,
                _ = turn.changed() => wait = Duration::ZERO,
            }
            if self.out.lock().unwrap().take().is_some() {
                self.say(News::Here {
                    here: false,
                    level: 0,
                });
            }
        }
    }

    /// Calls a Mac this phone knows. Says how long to wait before the next call.
    async fn visit(&self, mac: Mac, wait: Duration) -> Duration {
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            () = self.wake.notified() => {}
        }
        let next = (wait * 2).clamp(Duration::from_secs(1), LONGEST_WAIT);
        let hello = ToMac::Hello { version: VERSION };
        let Ok(id) = mac.id.parse() else {
            return next;
        };
        let to = Invite {
            mac: id,
            at: mac.at,
            secret: String::new(),
        };
        let mut met = false;
        match self.call(&to, &mac.relays, hello, &mut met).await {
            Ok(End::Refused(why)) => {
                if why == Why::Removed {
                    let _ = keep::set_mac(&self.dir, None);
                    self.say(News::Mac {
                        name: None,
                        tailscale: false,
                    });
                }
                self.say(News::Refused { why });
                LONGEST_WAIT
            }
            // It was there just now, so try again at once.
            Ok(End::Lost) if met => Duration::ZERO,
            _ => {
                self.say(News::Here {
                    here: false,
                    level: 0,
                });
                next
            }
        }
    }

    async fn introduce(&self, invite: Invite) {
        let until = tokio::time::Instant::now() + PAIRING_FOR;
        let mut met = false;
        let why = loop {
            let hello = ToMac::Pair {
                version: VERSION,
                name: device().into(),
                secret: invite.secret.clone(),
            };
            match self.call(&invite, &[], hello, &mut met).await {
                Ok(End::Refused(why)) => break Some(why),
                // Paired, and then the link went: the usual calls take over.
                _ if met => break None,
                Ok(End::Lost) => break Some(Why::Declined),
                Err(why @ Why::Locked) => break Some(why),
                Err(why) if tokio::time::Instant::now() > until => break Some(why),
                Err(_) => tokio::time::sleep(Duration::from_millis(700)).await,
            }
        };
        self.invited.lock().unwrap().take();
        if let Some(why) = why {
            self.say(News::Refused { why });
        }
    }

    /// One link, from the first word to the last. `met` says the Mac let this
    /// phone in.
    async fn call(
        &self,
        to: &Invite,
        relays: &[String],
        hello: ToMac,
        met: &mut bool,
    ) -> Result<End, Why> {
        let pairing = matches!(hello, ToMac::Pair { .. });
        let key = keep::key(&self.dir).map_err(|_| Why::Locked)?;
        // A new one each time: phones take sockets away from apps that sleep.
        let own = endpoint(key, 0, relays)
            .await
            .map_err(|_| Why::Unreachable)?;
        let end = async {
            let found = connect(&own, to.mac, &to.at, relays).await;
            let (conn, mut tx, rx) = found.map_err(|_| Why::Unreachable)?;
            if tx.send(&hello).await.is_err() {
                return Ok(End::Lost);
            }
            Ok(self.talk(to, &conn, tx, rx, pairing, met).await)
        };
        let end = end.await;
        // A link that slept can't say goodbye, and the next call shouldn't wait.
        let _ = tokio::time::timeout(Duration::from_millis(500), own.close()).await;
        end
    }

    async fn talk(
        &self,
        to: &Invite,
        conn: &Connection,
        mut tx: Sender,
        mut rx: Receiver,
        pairing: bool,
        met: &mut bool,
    ) -> End {
        let (heard, mut hears) = mpsc::channel::<ToPhone>(64);
        // On its own, since a message that is half read can't be put back.
        let reads = async move {
            while let Ok(said) = rx.next().await {
                if heard.send(said).await.is_err() {
                    break;
                }
            }
            drop(heard);
            std::future::pending::<()>().await;
        };
        let mut reads = std::pin::pin!(reads);
        let mut slept = std::pin::pin!(asleep(LOOK, SLEPT));
        let (out, mut asked) = mpsc::channel::<Asked>(16);
        let mut open: HashMap<u32, oneshot::Sender<Result<(), String>>> = HashMap::new();
        let mut re = 0u32;
        // Set while a sign of life is due.
        let mut due: Option<tokio::time::Instant> = None;
        loop {
            let silent = async {
                match due {
                    Some(at) => tokio::time::sleep_until(at).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = &mut reads => {}
                () = silent => return End::Lost,
                () = self.wake.notified(), if *met => {
                    re += 1;
                    due = Some(tokio::time::Instant::now() + ANSWER);
                    if tx.send(&ToMac::Please { re, what: Request::Ping }).await.is_err() {
                        return End::Lost;
                    }
                }
                said = hears.recv() => match said.inspect(|_| due = None) {
                    None => return End::Lost,
                    Some(ToPhone::Done { re, error }) => {
                        if let Some(done) = open.remove(&re) {
                            let _ = done.send(error.map_or(Ok(()), Err));
                        }
                    }
                    Some(ToPhone::Sound { id, data }) if *met => self.sounds.came(&id, &data),
                    Some(ToPhone::Words { words }) if pairing => self.say(News::Words { words }),
                    Some(ToPhone::Refused { why }) => return End::Refused(match why {
                        Refusal::Stranger => Why::Removed,
                        Refusal::BadCode => Why::BadCode,
                        Refusal::Declined => Why::Declined,
                        Refusal::Version => Why::Version,
                    }),
                    Some(ToPhone::Welcome { mac, at, relays, level }) => {
                        *met = true;
                        let mut at = at;
                        for old in &to.at {
                            if at.len() < 8 && !at.contains(old) {
                                at.push(old.clone());
                            }
                        }
                        let kept = Mac { id: to.mac.to_string(), name: mac.clone(), at, relays };
                        let _ = keep::set_mac(&self.dir, Some(&kept));
                        *self.out.lock().unwrap() = Some(out.clone());
                        self.say(News::Mac { name: Some(mac), tailscale: kept.on_tailscale() });
                        self.say(News::Here { here: true, level });
                    }
                    Some(what) if *met => self.say(News::Said { what }),
                    Some(_) => {}
                },
                Some(Asked { what, done }) = asked.recv() => {
                    re += 1;
                    open.insert(re, done);
                    if tx.send(&ToMac::Please { re, what }).await.is_err() {
                        return End::Lost;
                    }
                }
                () = lost(conn) => return End::Lost,
                // Its sockets are likely gone, which takes the link many seconds
                // to notice. Someone is looking at the screen, so call again now.
                () = &mut slept, if *met => return End::Lost,
            }
        }
    }
}

/// Comes back once the app was put to sleep for longer than `gap` and woke up.
/// By the clock on the wall, as the other one stops while the phone sleeps.
async fn asleep(look: Duration, gap: Duration) {
    let mut last = SystemTime::now();
    loop {
        tokio::time::sleep(look).await;
        let now = SystemTime::now();
        if now.duration_since(last).is_ok_and(|d| d > gap) {
            return;
        }
        last = now;
    }
}

/// What the Mac calls this phone. iPhones no longer tell apps the name their
/// owner gave them.
fn device() -> &'static str {
    match std::env::consts::OS {
        "ios" => "iPhone",
        "android" => "Android phone",
        _ => "Phone",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use outrein_phone_link::{Home, SecretKey, accept};

    type Heard = Arc<Mutex<Vec<News>>>;

    fn phone() -> (Arc<Keeper>, Heard, PathBuf) {
        let dir = std::env::temp_dir().join(format!("phone-{}", SecretKey::generate().public()));
        let heard = Heard::default();
        let log = heard.clone();
        let keeper = Keeper::new(dir.clone(), move |n| log.lock().unwrap().push(n));
        tokio::spawn(keeper.clone().run());
        (keeper, heard, dir)
    }

    async fn until(heard: &Heard, what: impl Fn(&News) -> bool) {
        let look = async {
            while !heard.lock().unwrap().iter().any(&what) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let look = tokio::time::timeout(Duration::from_secs(20), look).await;
        assert!(look.is_ok(), "{:?}", heard.lock().unwrap());
    }

    #[tokio::test]
    async fn it_notices_that_it_was_asleep() {
        let ms = Duration::from_millis;
        let slept = asleep(ms(10), ms(300));
        let mut slept = std::pin::pin!(slept);
        assert!(tokio::time::timeout(ms(100), &mut slept).await.is_err());
        // Nothing runs meanwhile, as when the phone puts the app to sleep.
        std::thread::sleep(ms(500));
        assert!(tokio::time::timeout(ms(100), slept).await.is_ok());
    }

    /// The page may be there before the keeper is.
    #[tokio::test]
    async fn it_calls_when_the_page_was_first() {
        let (keeper, heard, dir) = phone();
        keeper.begin();
        // At an address with nobody there. What counts is that it tries.
        let id = SecretKey::generate().public();
        keep::set_mac(
            &dir,
            Some(&Mac {
                id: id.to_string(),
                name: "Studio".into(),
                at: Vec::new(),
                relays: Vec::new(),
            }),
        )
        .unwrap();
        until(&heard, |n| matches!(n, News::Here { here: false, .. })).await;
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn it_pairs_comes_back_and_leaves_when_it_is_told_to() {
        let mac = endpoint(SecretKey::generate(), 0, &[]).await.unwrap();
        let port = mac.bound_sockets()[0].port();
        let invite = Invite {
            mac: mac.id(),
            at: vec![format!("127.0.0.1:{port}")],
            secret: "s".into(),
        };
        let (keeper, heard, dir) = phone();
        keeper.begin();
        assert_eq!(keeper.please(Request::Ping).await, Err("away".into()));
        keeper.pair("https://example.com");
        until(&heard, |n| *n == News::Refused { why: Why::NotACode }).await;

        keeper.pair(&invite.to_string());
        let conn = mac.accept().await.unwrap().await.unwrap();
        let (mut tx, mut rx) = accept(&conn).await.unwrap();
        let first: ToMac = rx.next().await.unwrap();
        assert!(matches!(first, ToMac::Pair { secret, .. } if secret == "s"));
        // Nothing is believed before the welcome.
        tx.send(&ToPhone::Home(Home::default())).await.unwrap();
        let words = "marsh, wren, copper".to_string();
        tx.send(&ToPhone::Words { words }).await.unwrap();
        until(&heard, |n| matches!(n, News::Words { .. })).await;
        assert!(keeper.mac().is_none());
        let welcome = ToPhone::Welcome {
            mac: "Studio".into(),
            at: vec![format!("127.0.0.1:{port}")],
            relays: Vec::new(),
            level: 1,
        };
        tx.send(&welcome).await.unwrap();
        until(&heard, |n| {
            *n == News::Here {
                here: true,
                level: 1,
            }
        })
        .await;
        assert_eq!(keeper.mac().unwrap().name, "Studio");
        assert!(
            !heard
                .lock()
                .unwrap()
                .iter()
                .any(|n| matches!(n, News::Said { .. }))
        );

        // Each answer goes to the one who asked.
        let ask = tokio::spawn({
            let keeper = keeper.clone();
            async move { keeper.please(Request::Ping).await }
        });
        let ToMac::Please { re, .. } = rx.next().await.unwrap() else {
            panic!()
        };
        let error = Some("no".to_string());
        tx.send(&ToPhone::Done { re, error }).await.unwrap();
        assert_eq!(ask.await.unwrap(), Err("no".into()));

        // Asked whether it is there, it says so, and nothing changes.
        keeper.wake();
        let ToMac::Please { re, what } = rx.next().await.unwrap() else {
            panic!()
        };
        assert_eq!(what, Request::Ping);
        tx.send(&ToPhone::Done { re, error: None }).await.unwrap();
        let quiet = tokio::time::timeout(ANSWER + Duration::from_secs(1), lost(&conn));
        assert!(quiet.await.is_err());
        // Without an answer the phone lets go long before the link itself would.
        keeper.wake();
        let gone = tokio::time::timeout(ANSWER + Duration::from_secs(2), lost(&conn));
        assert!(gone.await.is_ok());
        heard.lock().unwrap().clear();
        let conn = mac.accept().await.unwrap().await.unwrap();
        let (mut tx, mut rx) = accept(&conn).await.unwrap();
        let _: ToMac = rx.next().await.unwrap();
        tx.send(&welcome).await.unwrap();
        until(&heard, |n| matches!(n, News::Here { here: true, .. })).await;

        // It calls again by itself when the link goes, as the phone it was.
        let id = conn.remote_id();
        conn.close(0u32.into(), b"");
        until(&heard, |n| {
            *n == News::Here {
                here: false,
                level: 0,
            }
        })
        .await;
        let conn = mac.accept().await.unwrap().await.unwrap();
        assert_eq!(conn.remote_id(), id);
        let (mut tx, mut rx) = accept(&conn).await.unwrap();
        let first: ToMac = rx.next().await.unwrap();
        assert_eq!(first, ToMac::Hello { version: VERSION });

        // Removed on the Mac, it forgets the Mac too.
        let why = Refusal::Stranger;
        tx.send(&ToPhone::Refused { why }).await.unwrap();
        until(&heard, |n| *n == News::Refused { why: Why::Removed }).await;
        assert_eq!(keeper.mac(), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
