//! Where a model runs, and who may send it something.
//!
//! Outrein works on this Mac by default. A model somewhere else gets a chat only
//! when a person asked for that: they picked the model and sent something to it.
//! [`asked`] marks such work, and `AppState::client_for` refuses a cloud model
//! outside it. The mark has to be put there on purpose, so work that nobody is
//! watching (dreaming, goals, Ratchet, notes on a finished thread) stays home
//! even when someone adds a new kind of it and forgets this file.

use std::net::{IpAddr, Ipv4Addr};

use serde::{Deserialize, Serialize};

use crate::backend::{BackendConfig, Kind};
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    ThisMac,
    /// Another computer on the person's own network.
    Network,
    /// Anywhere else. An address Outrein can't tell counts as this too.
    Cloud,
}

/// Where a server is, going by its address.
fn of_address(url: &str) -> Place {
    let Some(host) = reqwest::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_lowercase))
    else {
        return Place::Cloud;
    };
    let host = host.trim_end_matches('.');
    if host == "localhost" {
        return Place::ThisMac;
    }
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>() {
        return of_ip(ip);
    }
    let own = !host.contains('.')
        || [
            ".local",
            ".lan",
            ".home",
            ".home.arpa",
            ".internal",
            ".ts.net",
        ]
        .iter()
        .any(|end| host.ends_with(end));
    if own { Place::Network } else { Place::Cloud }
}

/// 100.64.0.0/10 is what Tailscale hands out.
pub fn is_tailscale(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    a == 100 && (64..128).contains(&b)
}

fn of_ip(ip: IpAddr) -> Place {
    if ip.is_loopback() || ip.is_unspecified() {
        return Place::ThisMac;
    }
    let own = match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_link_local() || is_tailscale(ip),
        IpAddr::V6(ip) => ip.is_unique_local() || ip.is_unicast_link_local(),
    };
    if own { Place::Network } else { Place::Cloud }
}

pub fn of_server(cfg: &BackendConfig) -> Place {
    match cfg.kind {
        _ if cfg.hosted.is_some() => Place::Cloud,
        Kind::Engine => Place::ThisMac,
        _ => of_address(&cfg.base_url),
    }
}

/// Ollama passes some models on to its cloud, whichever computer Ollama is on.
pub fn of_model(cfg: &BackendConfig, name: &str) -> Place {
    if cfg.kind == Kind::Ollama && crate::ollama::named_as_cloud(name) {
        Place::Cloud
    } else {
        of_server(cfg)
    }
}

tokio::task_local! {
    /// True while doing something a person asked for with models they chose.
    static ASKED: bool;
}

/// Runs work a person started with a model they chose. Only this may reach a
/// cloud model. Never put it around work that starts by itself.
pub async fn asked<F: std::future::Future>(fut: F) -> F::Output {
    ASKED.scope(true, fut).await
}

/// Takes the mark off for one check inside [`asked`].
pub fn unasked<T>(f: impl FnOnce() -> T) -> T {
    ASKED.sync_scope(false, f)
}

/// Refuses a cloud model for work nobody asked for, unless the person has let
/// Outrein use that server by itself.
pub fn check(cfg: &BackendConfig, name: &str) -> AppResult<()> {
    if of_model(cfg, name) != Place::Cloud || ASKED.try_with(|on| *on).unwrap_or(false) {
        return Ok(());
    }
    // The switch is about the server. Ollama's cloud is behind another one.
    // A provider that charges for each reply has no switch.
    if cfg.auto && cfg.hosted.is_none() && of_server(cfg) == Place::Cloud {
        return Ok(());
    }
    Err(AppError::Other(format!(
        "{name} runs in the cloud, and work that goes on without you stays on your own computers. Choose a model on this Mac for it."
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(kind: Kind, url: &str) -> BackendConfig {
        BackendConfig {
            id: "x".into(),
            name: "X".into(),
            kind,
            base_url: url.into(),
            api_key: None,
            key_ref: None,
            enabled: true,
            builtin: false,
            auto: false,
            hosted: None,
        }
    }

    #[test]
    fn an_address_says_where_a_server_is() {
        for (place, urls) in [
            (
                Place::ThisMac,
                &[
                    "http://localhost:11434",
                    "http://127.0.0.1:1234/v1",
                    "http://127.0.0.2:1234/v1",
                    "http://[::1]:8000",
                    "http://0.0.0.0:8000",
                ][..],
            ),
            (
                Place::Network,
                &[
                    "http://studio.local:11434",
                    "http://studio:11434",
                    "http://192.168.1.20:11434",
                    "http://10.0.0.4/v1",
                    "http://100.101.102.103:1234/v1",
                    "http://[fd7a:115c:a1e0::1]:1234",
                    "https://studio.tail1234.ts.net/v1",
                ],
            ),
            (
                Place::Cloud,
                &[
                    "https://openrouter.ai/api/v1",
                    "http://localhost.example.com/v1",
                    "http://8.8.8.8/v1",
                    "http://100.128.0.1/v1",
                    "https://evil-local.com",
                    "not an address",
                    "",
                ],
            ),
        ] {
            for url in urls {
                assert_eq!(of_address(url), place, "{url}");
            }
        }
    }

    #[tokio::test]
    async fn only_what_a_person_asked_for_reaches_the_cloud() {
        let mut cloud = server(Kind::OpenAi, "https://api.example.com/v1");
        assert!(check(&cloud, "big").is_err());
        assert!(asked(async { check(&cloud, "big") }).await.is_ok());
        // Work handed to another task isn't covered by the mark.
        let copy = cloud.clone();
        let spawned = asked(async { tokio::spawn(async move { check(&copy, "big") }).await });
        assert!(spawned.await.unwrap().is_err());
        cloud.auto = true;
        assert!(check(&cloud, "big").is_ok());

        for url in ["http://localhost:1234/v1", "http://studio.local:1234/v1"] {
            assert!(check(&server(Kind::OpenAi, url), "m").is_ok(), "{url}");
        }
        let mut ollama = server(Kind::Ollama, "http://localhost:11434");
        ollama.auto = true;
        assert!(check(&ollama, "glm-5:cloud").is_err());
        assert!(check(&ollama, "qwen3.5:4b").is_ok());
    }
}
