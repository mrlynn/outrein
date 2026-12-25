//! Secrets: values the app must keep but never show, write to the database,
//! or hand to a model. Plugin settings marked `sensitive` and MCP server
//! auth tokens live here.
//!
//! On macOS they are generic passwords in the login Keychain, under the
//! service `com.outrein.app`. Elsewhere (Linux builds for development and
//! CI) they go to `secrets.json` in the data folder, readable only by the
//! user. Tests use a map in memory, so they never touch either.
//!
//! The Keychain is one for all of a person's data folders. So a folder made by
//! Start fresh (backup/switch.rs) has a file, [`SCOPE_FILE`], whose text goes
//! in front of its account names. It starts without keys, and what is saved or
//! deleted there never reaches the keys of the data that was set aside.

use std::path::Path;
use std::sync::Mutex;

use crate::error::AppResult;

/// In a data folder: what sets its keys apart. Missing in the first one.
pub const SCOPE_FILE: &str = "key-scope";

static SCOPE: Mutex<Option<String>> = Mutex::new(None);

/// The scope of a data folder, if it has one.
pub fn scope_of(data_dir: &Path) -> Option<String> {
    std::fs::read_to_string(data_dir.join(SCOPE_FILE))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Uses `data_dir`'s keys from here on.
pub fn open_scope(data_dir: &Path) {
    // Tests share one process, and with it one scope.
    if !cfg!(test) {
        *SCOPE.lock().unwrap() = scope_of(data_dir);
    }
}

fn scoped(scope: Option<&str>, account: &str) -> String {
    match scope {
        Some(scope) => format!("{scope}/{account}"),
        None => account.into(),
    }
}

fn here(account: &str) -> String {
    scoped(SCOPE.lock().unwrap().as_deref(), account)
}

#[cfg_attr(any(test, not(target_os = "macos")), allow(dead_code))]
pub const SERVICE: &str = "com.outrein.app";

/// The service name from before the rename from OpenHarness. A value found only
/// there is copied to [`SERVICE`] the first time it is read.
#[cfg_attr(any(test, not(target_os = "macos")), allow(dead_code))]
pub const OLD_SERVICE: &str = "dev.openharness.app";

/// The account name for a plugin setting.
pub fn plugin_account(plugin: &str, key: &str) -> String {
    format!("plugin.{plugin}.{key}")
}

/// The account name for an MCP server's auth token.
pub fn mcp_account(server_id: &str) -> String {
    format!("mcp.{server_id}")
}

pub fn set(account: &str, value: &str) -> AppResult<()> {
    store::set(&here(account), value)
}

pub fn get(account: &str) -> Option<String> {
    store::get(&here(account))
}

/// A key of another data folder.
pub fn get_in(scope: Option<&str>, account: &str) -> Option<String> {
    store::get(&scoped(scope, account))
}

pub fn delete(account: &str) {
    store::delete(&here(account))
}

/// Makes reading one key take this long, as when macOS asks the person first.
#[cfg(test)]
pub fn answer_slowly(account: &str, wait: std::time::Duration) {
    store::SLOW.lock().unwrap().push((here(account), wait));
}

#[cfg(test)]
mod store {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    static MAP: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    pub static SLOW: Mutex<Vec<(String, std::time::Duration)>> = Mutex::new(Vec::new());

    pub fn set(account: &str, value: &str) -> AppResult<()> {
        MAP.lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .insert(account.into(), value.into());
        Ok(())
    }
    pub fn get(account: &str) -> Option<String> {
        let slow = SLOW
            .lock()
            .unwrap()
            .iter()
            .find(|(a, _)| a == account)
            .map(|(_, w)| *w);
        if let Some(wait) = slow {
            std::thread::sleep(wait);
        }
        MAP.lock().unwrap().as_ref()?.get(account).cloned()
    }
    pub fn delete(account: &str) {
        if let Some(m) = MAP.lock().unwrap().as_mut() {
            m.remove(account);
        }
    }
}

#[cfg(all(not(test), target_os = "macos"))]
mod store {
    use super::*;
    use crate::error::AppError;
    use security_framework::passwords;

    pub fn set(account: &str, value: &str) -> AppResult<()> {
        passwords::set_generic_password(SERVICE, account, value.as_bytes())
            .map_err(|e| AppError::Other(format!("could not save to the Keychain: {e}")))
    }
    pub fn get(account: &str) -> Option<String> {
        if let Ok(b) = passwords::get_generic_password(SERVICE, account) {
            return String::from_utf8(b).ok();
        }
        // Saved before the rename: carry it over so the old entry isn't needed again.
        let b = passwords::get_generic_password(OLD_SERVICE, account).ok()?;
        let value = String::from_utf8(b).ok()?;
        let _ = passwords::set_generic_password(SERVICE, account, value.as_bytes());
        Some(value)
    }
    pub fn delete(account: &str) {
        let _ = passwords::delete_generic_password(SERVICE, account);
    }
}

#[cfg(all(not(test), not(target_os = "macos")))]
mod store {
    use super::*;
    use crate::error::AppError;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    fn path() -> AppResult<PathBuf> {
        crate::folders::app_data_dir()
            .map(|d| d.join("secrets.json"))
            .ok_or_else(|| AppError::Other("the app data folder isn't open".into()))
    }
    fn read() -> BTreeMap<String, String> {
        path()
            .ok()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }
    fn write(map: &BTreeMap<String, String>) -> AppResult<()> {
        let p = path()?;
        std::fs::write(&p, serde_json::to_string_pretty(map).unwrap_or_default())
            .map_err(|e| AppError::Other(e.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
    pub fn set(account: &str, value: &str) -> AppResult<()> {
        let mut m = read();
        m.insert(account.into(), value.into());
        write(&m)
    }
    pub fn get(account: &str) -> Option<String> {
        read().get(account).cloned()
    }
    pub fn delete(account: &str) {
        let mut m = read();
        if m.remove(account).is_some() {
            let _ = write(&m);
        }
    }
}
