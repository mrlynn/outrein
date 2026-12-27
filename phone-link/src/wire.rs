//! The link: one QUIC stream each way between two keys, carrying JSON with its
//! length in front. Everything on it is encrypted, and each end knows the
//! other's key before a word is said.
//!
//! Without relays it goes straight from one device to the other, and nothing
//! leaves the network they share. With relays, which the person turns on, the
//! two also find each other from different networks. No lookup service and no
//! router settings are used either way.

use std::net::SocketAddr;
use std::time::Duration;

use iroh::endpoint::{
    Connection, QuicTransportConfig, RecvStream, RelayMode, SendStream, VarInt, presets,
};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMap, RelayUrl, SecretKey, Watcher};
use serde::{Serialize, de::DeserializeOwned};

const ALPN: &[u8] = b"outrein/phone/1";
/// The longest message that is read. A chat's entries are cut well below it.
const LONGEST: usize = 4 * 1024 * 1024;
const FIND: Duration = Duration::from_secs(6);
/// Over mobile data, with a relay to reach first.
const FIND_AWAY: Duration = Duration::from_secs(12);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the other device didn't answer")]
    Unreachable,
    #[error("the link ended")]
    Ended,
    #[error("the link couldn't start: {0}")]
    Start(String),
    #[error("a message didn't make sense")]
    Garbled,
}

/// This device's end. `port` 0 takes any free one. A phone gives 0, the Mac
/// keeps the same port so phones find it again. It stays in touch with
/// `relays`, and with nobody when there are none.
pub async fn endpoint(key: SecretKey, port: u16, relays: &[String]) -> Result<Endpoint, Error> {
    let start = |e: &dyn std::fmt::Display| Error::Start(e.to_string());
    let transport = QuicTransportConfig::builder()
        .keep_alive_interval(Duration::from_secs(4))
        .max_idle_timeout(Some(VarInt::from_u32(15_000).into()))
        .max_concurrent_bidi_streams(VarInt::from_u32(1))
        .max_concurrent_uni_streams(VarInt::from_u32(0))
        .build();
    Endpoint::builder(presets::Minimal)
        .secret_key(key)
        .alpns(vec![ALPN.to_vec()])
        .relay_mode(match urls(relays) {
            urls if urls.is_empty() => RelayMode::Disabled,
            urls => RelayMode::Custom(RelayMap::from_iter(urls)),
        })
        .transport_config(transport)
        .bind_addr((std::net::Ipv4Addr::UNSPECIFIED, port))
        .map_err(|e| start(&e))?
        .bind()
        .await
        .map_err(|e| start(&e))
}

fn urls(relays: &[String]) -> Vec<RelayUrl> {
    relays.iter().filter_map(|r| r.parse().ok()).collect()
}

/// Whether the Mac can be found through a relay right now.
pub fn relayed(own: &Endpoint) -> bool {
    let now = own.home_relay_status().get();
    now.iter().any(|r| r.is_connected())
}

/// Calls `f` each time that may have changed, until the endpoint is closed.
pub async fn watch_relays(own: Endpoint, f: impl Fn()) {
    let mut status = own.home_relay_status();
    let mut last = false;
    loop {
        tokio::select! {
            next = status.updated() => if next.is_err() { return },
            () = own.closed() => return,
        }
        let now = relayed(&own);
        if now != last {
            last = now;
            f();
        }
    }
}

/// Calls a Mac at any of the places it was last seen, and through its relays.
/// Whichever answers first is used, and a straight way replaces a relay.
pub async fn connect(
    from: &Endpoint,
    mac: EndpointId,
    at: &[String],
    relays: &[String],
) -> Result<(Connection, Sender, Receiver), Error> {
    let relays = urls(relays);
    // A name such as `mini.local` is slow to fail on another network.
    let (look, find) = match relays.is_empty() {
        true => (Duration::from_secs(2), FIND),
        false => (Duration::from_millis(700), FIND_AWAY),
    };
    let found = find_all(at, look).await;
    if found.is_empty() && relays.is_empty() {
        return Err(Error::Unreachable);
    }
    let addr = found
        .into_iter()
        .fold(EndpointAddr::new(mac), |a, ip| a.with_ip_addr(ip));
    let addr = relays.into_iter().fold(addr, |a, r| a.with_relay_url(r));
    let conn = tokio::time::timeout(find, from.connect(addr, ALPN))
        .await
        .map_err(|_| Error::Unreachable)?
        .map_err(|_| Error::Unreachable)?;
    let (tx, rx) = conn.open_bi().await.map_err(|_| Error::Ended)?;
    Ok((conn, Sender(tx), Receiver(rx)))
}

/// The addresses behind these places, looked up side by side.
async fn find_all(at: &[String], within: Duration) -> Vec<SocketAddr> {
    let mut looks = tokio::task::JoinSet::new();
    for place in at.iter().cloned() {
        looks.spawn(async move {
            let look = tokio::net::lookup_host(place);
            let found = tokio::time::timeout(within, look).await;
            found.map_or_else(|_| Vec::new(), |all| all.into_iter().flatten().collect())
        });
    }
    looks.join_all().await.into_iter().flatten().collect()
}

/// The other end of [`connect`]. The caller speaks first, or it is hung up on.
pub async fn accept(conn: &Connection) -> Result<(Sender, Receiver), Error> {
    let (tx, rx) = tokio::time::timeout(FIND, conn.accept_bi())
        .await
        .map_err(|_| Error::Unreachable)?
        .map_err(|_| Error::Ended)?;
    Ok((Sender(tx), Receiver(rx)))
}

/// Resolves when the link is gone.
pub async fn lost(conn: &Connection) {
    conn.closed().await;
}

pub struct Sender(SendStream);

impl Sender {
    pub async fn send(&mut self, message: &impl Serialize) -> Result<(), Error> {
        let body = serde_json::to_vec(message).map_err(|_| Error::Garbled)?;
        if body.len() > LONGEST {
            return Err(Error::Garbled);
        }
        let mut frame = Vec::with_capacity(body.len() + 4);
        frame.extend((body.len() as u32).to_be_bytes());
        frame.extend(body);
        self.0.write_all(&frame).await.map_err(|_| Error::Ended)
    }

    /// Says nothing more, and waits a moment for the last words to arrive.
    pub async fn finish(mut self) {
        let _ = self.0.finish();
        let _ = tokio::time::timeout(Duration::from_secs(2), self.0.stopped()).await;
    }
}

pub struct Receiver(RecvStream);

impl Receiver {
    pub async fn next<T: DeserializeOwned>(&mut self) -> Result<T, Error> {
        self.next_within(LONGEST).await
    }

    /// Like [`Self::next`], for a caller that isn't trusted with a long one.
    pub async fn next_within<T: DeserializeOwned>(&mut self, longest: usize) -> Result<T, Error> {
        let mut length = [0; 4];
        self.0
            .read_exact(&mut length)
            .await
            .map_err(|_| Error::Ended)?;
        let length = u32::from_be_bytes(length) as usize;
        if length > longest {
            return Err(Error::Garbled);
        }
        let mut body = vec![0; length];
        self.0
            .read_exact(&mut body)
            .await
            .map_err(|_| Error::Ended)?;
        serde_json::from_slice(&body).map_err(|_| Error::Garbled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Request, ToMac, VERSION};

    #[tokio::test(flavor = "multi_thread")]
    async fn two_devices_find_each_other_and_talk() {
        let mac = endpoint(SecretKey::generate(), 0, &[]).await.unwrap();
        let phone = endpoint(SecretKey::generate(), 0, &[]).await.unwrap();
        let port = mac.bound_sockets()[0].port();
        let (id, phone_id) = (mac.id(), phone.id());
        let hears = tokio::spawn(async move {
            let conn = mac.accept().await.unwrap().await.unwrap();
            assert_eq!(conn.remote_id(), phone_id);
            let (mut tx, mut rx) = accept(&conn).await.unwrap();
            let first: ToMac = rx.next().await.unwrap();
            assert_eq!(first, ToMac::Hello { version: VERSION });
            tx.send(&"hello").await.unwrap();
            let long = rx.next_within::<ToMac>(16).await;
            assert!(matches!(long, Err(Error::Garbled)));
            lost(&conn).await;
        });
        let at = ["nobody.invalid:1".into(), format!("127.0.0.1:{port}")];
        let (conn, mut tx, mut rx) = connect(&phone, id, &at, &[]).await.unwrap();
        tx.send(&ToMac::Hello { version: VERSION }).await.unwrap();
        assert_eq!(rx.next::<String>().await.unwrap(), "hello");
        let what = Request::Ping;
        tx.send(&ToMac::Please { re: 1, what }).await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        conn.close(0u32.into(), b"");
        hears.await.unwrap();
    }

    #[tokio::test]
    async fn a_mac_that_is_away_is_unreachable() {
        let phone = endpoint(SecretKey::generate(), 0, &[]).await.unwrap();
        let mac = SecretKey::generate().public();
        let gone = connect(&phone, mac, &["nobody.invalid:1".into()], &[]).await;
        assert!(matches!(gone, Err(Error::Unreachable)));
    }

    /// A relay of its own, without a certificate.
    async fn relay() -> (iroh_relay::server::Server, Vec<String>) {
        use iroh_relay::server::{RelayConfig, Server, ServerConfig};
        let mut config = ServerConfig::default();
        config.relay = Some(RelayConfig::new((std::net::Ipv4Addr::LOCALHOST, 0)));
        let server = Server::spawn(config).await.unwrap();
        let at = format!("http://{}", server.http_addr().unwrap());
        (server, vec![crate::relay(&at).unwrap()])
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_relay_brings_together_devices_that_dont_know_where_the_other_is() {
        let (_relay, relays) = relay().await;
        meet_through(&relays).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "uses the internet"]
    async fn the_usual_relays_do_too() {
        meet_through(&crate::usual_relays()).await;
    }

    async fn meet_through(relays: &[String]) {
        let mac = endpoint(SecretKey::generate(), 0, relays).await.unwrap();
        let (seen, mut sees) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(watch_relays(mac.clone(), move || seen.send(()).unwrap()));
        let there = tokio::time::timeout(Duration::from_secs(20), sees.recv());
        assert_eq!(there.await.unwrap(), Some(()));
        assert!(relayed(&mac));
        let id = mac.id();
        tokio::spawn(async move {
            // As the Mac does, it goes on after a call that was given up. The
            // first one below can still get here, once there is a relay.
            while let Some(call) = mac.accept().await {
                let Ok(conn) = call.await else { continue };
                let (mut tx, mut rx) = accept(&conn).await.unwrap();
                let _: ToMac = rx.next().await.unwrap();
                tx.send(&"hello").await.unwrap();
                lost(&conn).await;
            }
        });
        let phone = endpoint(SecretKey::generate(), 0, relays).await.unwrap();
        // An address from another network leads nowhere.
        let at = ["192.0.2.1:47310".to_string()];
        assert!(connect(&phone, id, &at, &[]).await.is_err());
        let (_conn, mut tx, mut rx) = connect(&phone, id, &at, relays).await.unwrap();
        tx.send(&ToMac::Hello { version: VERSION }).await.unwrap();
        assert_eq!(rx.next::<String>().await.unwrap(), "hello");
    }
}
