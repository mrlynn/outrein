//! What the phone keeps: its own key, and which Mac it belongs to.

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use outrein_phone_link::SecretKey;
use serde::{Deserialize, Serialize};

/// The Mac this phone was let in by, and where it was last seen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mac {
    pub id: String,
    pub name: String,
    pub at: Vec<String>,
    /// Relays that reach it from another network, when its owner allows that.
    #[serde(default)]
    pub relays: Vec<String>,
}

impl Mac {
    /// It can be reached from anywhere while Tailscale is on.
    pub fn on_tailscale(&self) -> bool {
        self.at.iter().any(|a| {
            let ip = a.rsplit_once(':').map(|(ip, _)| ip.parse::<Ipv4Addr>());
            // 100.64.0.0/10 is what Tailscale hands out.
            matches!(ip, Some(Ok(ip)) if ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64)
        })
    }
}

fn file(dir: &Path) -> PathBuf {
    dir.join("mac.json")
}

pub fn mac(dir: &Path) -> Option<Mac> {
    serde_json::from_slice(&std::fs::read(file(dir)).ok()?).ok()
}

pub fn set_mac(dir: &Path, mac: Option<&Mac>) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    match mac {
        Some(mac) => std::fs::write(file(dir), serde_json::to_vec(mac)?),
        None => match std::fs::remove_file(file(dir)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

/// This phone's key, made the first time. A Mac lets in whoever holds it.
pub fn key(dir: &Path) -> Result<SecretKey, String> {
    if let Some(bytes) = store::read(dir)
        && let Ok(bytes) = <[u8; 32]>::try_from(bytes)
    {
        return Ok(SecretKey::from_bytes(&bytes));
    }
    let key = SecretKey::generate();
    store::write(dir, &key.to_bytes())?;
    Ok(key)
}

#[cfg(target_os = "ios")]
mod store {
    use security_framework::passwords::{get_generic_password, set_generic_password};
    use std::path::Path;

    const SERVICE: &str = "com.outrein.mobile";
    const ACCOUNT: &str = "phone.key";

    pub fn read(_: &Path) -> Option<Vec<u8>> {
        get_generic_password(SERVICE, ACCOUNT).ok()
    }

    pub fn write(_: &Path, key: &[u8]) -> Result<(), String> {
        set_generic_password(SERVICE, ACCOUNT, key).map_err(|e| e.to_string())
    }
}

/// A file only this app can read. Android keeps apps' folders apart.
#[cfg(not(target_os = "ios"))]
mod store {
    use std::path::Path;

    pub fn read(dir: &Path) -> Option<Vec<u8>> {
        std::fs::read(dir.join("phone.key")).ok()
    }

    pub fn write(dir: &Path, key: &[u8]) -> Result<(), String> {
        let write = || {
            std::fs::create_dir_all(dir)?;
            std::fs::write(dir.join("phone.key"), key)
        };
        write().map_err(|e: std::io::Error| e.to_string())
    }
}
