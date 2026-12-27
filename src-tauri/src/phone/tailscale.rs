//! Whether Tailscale is on this Mac. It puts the person's devices on one
//! private network, so a phone reaches the Mac from anywhere without a relay
//! of ours. Outrein only looks, and never turns it on or off.

use std::path::Path;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

const APP: &str = "/Applications/Tailscale.app";
/// The app answers for itself. The others come from Homebrew or from source.
const COMMANDS: [&str; 3] = [
    "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
    "/opt/homebrew/bin/tailscale",
    "/usr/local/bin/tailscale",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Mac {
    Absent,
    Off,
    On,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Tailscale {
    mac: Mac,
    /// A phone or tablet is signed in to the same account.
    phone: bool,
}

pub async fn look() -> Tailscale {
    let Some(command) = COMMANDS.iter().find(|c| Path::new(c).exists()) else {
        return Tailscale {
            mac: Mac::Absent,
            phone: false,
        };
    };
    let ask = tokio::process::Command::new(command)
        .args(["status", "--json"])
        // Without it the app would open its window.
        .env("TAILSCALE_BE_CLI", "1")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let said = tokio::time::timeout(Duration::from_secs(5), ask).await;
    let said = said.ok().and_then(Result::ok).map(|o| o.stdout);
    read(&said.unwrap_or_default())
}

fn read(said: &[u8]) -> Tailscale {
    let said: Value = serde_json::from_slice(said).unwrap_or_default();
    let on = said["BackendState"] == "Running";
    let phone = said["Peer"].as_object().is_some_and(|all| {
        let mut all = all.values().filter_map(|p| p["OS"].as_str());
        all.any(|os| os.eq_ignore_ascii_case("ios") || os.eq_ignore_ascii_case("android"))
    });
    Tailscale {
        mac: if on { Mac::On } else { Mac::Off },
        phone,
    }
}

/// Brings its window to the front, where the person turns it on.
pub fn show() -> bool {
    let shown = std::process::Command::new("open").arg(APP).status();
    shown.is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_what_tailscale_says() {
        let on = br#"{"BackendState":"Running","Peer":{"a":{"OS":"macOS"},"b":{"OS":"iOS"}}}"#;
        assert_eq!(
            read(on),
            Tailscale {
                mac: Mac::On,
                phone: true
            }
        );
        let off = Tailscale {
            mac: Mac::Off,
            phone: false,
        };
        assert_eq!(read(br#"{"BackendState":"Stopped","Peer":null}"#), off);
        assert_eq!(read(b"failed to connect"), off);
    }
}
