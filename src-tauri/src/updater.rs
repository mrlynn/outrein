//! App updates through Tauri's updater plugin.
//!
//! Headless mode and the terminal never call [`crate::run`], so they never
//! check for or install an update. The window checks shortly after launch and
//! every few hours, downloads in the background when that setting is on, and
//! never restarts until the person asks.

use std::cmp::Ordering;
use std::sync::Mutex;
use std::time::Duration;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::UpdaterExt;

use crate::AppState;
use crate::db;
use crate::error::{AppError, AppResult};

pub const SETTING_CHECK: &str = "update_check_automatically";
pub const SETTING_DOWNLOAD: &str = "update_download_automatically";
pub const PUBKEY_PLACEHOLDER: &str = "REPLACE_WITH_TAURI_UPDATER_PUBLIC_KEY";
pub const LAUNCH_DELAY: Duration = Duration::from_secs(12);
pub const CHECK_EVERY: Duration = Duration::from_secs(4 * 60 * 60);

/// Empty and anything other than an explicit off means the setting is on.
pub fn setting_enabled(value: &str) -> bool {
    !matches!(value.trim(), "off" | "false" | "0")
}

pub fn pubkey_configured(pubkey: &str) -> bool {
    let key = pubkey.trim();
    !key.is_empty() && key != PUBKEY_PLACEHOLDER && !key.starts_with("REPLACE_")
}

/// True when `latest` is a higher dotted version than `current`. A leading `v` is ignored.
#[cfg_attr(not(test), allow(dead_code))]
pub fn is_newer(current: &str, latest: &str) -> bool {
    compare_versions(latest, current) == Ordering::Greater
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let left = parts(a);
    let right = parts(b);
    let n = left.len().max(right.len());
    for i in 0..n {
        let l = left.get(i).copied().unwrap_or(0);
        let r = right.get(i).copied().unwrap_or(0);
        match l.cmp(&r) {
            Ordering::Equal => {}
            other => return other,
        }
    }
    Ordering::Equal
}

#[cfg_attr(not(test), allow(dead_code))]
fn parts(version: &str) -> Vec<u64> {
    version
        .trim()
        .trim_start_matches('v')
        .trim_start_matches('V')
        .split(['.', '-', '+'])
        .map(|p| {
            p.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
        })
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse().ok())
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct PlatformAsset {
    pub signature: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct LatestManifest {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub pub_date: String,
    pub platforms: std::collections::BTreeMap<String, PlatformAsset>,
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn parse_manifest(json: &str) -> Result<LatestManifest, String> {
    let manifest: LatestManifest = serde_json::from_str(json)
        .map_err(|e| format!("The update list could not be read: {e}"))?;
    if manifest.version.trim().is_empty() {
        return Err("The update list has no version.".into());
    }
    for key in ["darwin-aarch64", "darwin-x86_64"] {
        let Some(asset) = manifest.platforms.get(key) else {
            return Err(format!("The update list has no {key} download."));
        };
        if asset.url.trim().is_empty() || asset.signature.trim().is_empty() {
            return Err(format!("The update list's {key} entry is incomplete."));
        }
    }
    Ok(manifest)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Busy {
    pub agent: bool,
    pub download: bool,
    pub ratchet: bool,
}

impl Busy {
    pub fn any(self) -> bool {
        self.agent || self.download || self.ratchet
    }

    pub fn message(self) -> Option<String> {
        if self.agent {
            Some("Outrein is still working on a reply. Restart when it finishes.".into())
        } else if self.download {
            Some("A model is still downloading. Restart when it finishes.".into())
        } else if self.ratchet {
            Some("A Ratchet run is still going. Restart when it finishes.".into())
        } else {
            None
        }
    }
}

pub fn friendly_error(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("placeholder") || lower.contains("public key") && lower.contains("replace") {
        return "This copy of Outrein isn't set up to update itself.".into();
    }
    if lower.contains("sign")
        || lower.contains("minisign")
        || lower.contains("signature")
        || lower.contains("checksum")
    {
        return "This update couldn't be verified, so it wasn't installed.".into();
    }
    if lower.contains("permission")
        || lower.contains("os error 13")
        || lower.contains("read-only")
        || lower.contains("readonly")
        || lower.contains("operation not permitted")
    {
        return "Outrein couldn't replace the app. Move Outrein to Applications, or install the new version from the disk image.".into();
    }
    if lower.contains("404") || lower.contains("not found") {
        return "No published update is available yet.".into();
    }
    if lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("dns")
        || lower.contains("connect")
        || lower.contains("network")
        || lower.contains("offline")
        || lower.contains("error sending request")
    {
        return "Outrein couldn't reach the update server. Check the internet connection and try again.".into();
    }
    "Outrein couldn't check for updates. Try again in a little while.".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettings {
    pub check_automatically: bool,
    pub download_automatically: bool,
}

pub fn load_settings(conn: &Connection) -> AppResult<UpdateSettings> {
    Ok(UpdateSettings {
        check_automatically: setting_enabled(
            &db::get_setting(conn, SETTING_CHECK)?.unwrap_or_default(),
        ),
        download_automatically: setting_enabled(
            &db::get_setting(conn, SETTING_DOWNLOAD)?.unwrap_or_default(),
        ),
    })
}

pub fn save_settings(conn: &Connection, settings: &UpdateSettings) -> AppResult<()> {
    db::set_setting(
        conn,
        SETTING_CHECK,
        if settings.check_automatically {
            "on"
        } else {
            "off"
        },
    )?;
    db::set_setting(
        conn,
        SETTING_DOWNLOAD,
        if settings.download_automatically {
            "on"
        } else {
            "off"
        },
    )?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub status: String,
    pub current_version: String,
    pub version: Option<String>,
    pub notes: Option<String>,
    pub downloaded: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BusyView {
    pub busy: bool,
    pub message: Option<String>,
}

pub struct PendingUpdate(pub Mutex<Option<Held>>);

pub struct Held {
    update: tauri_plugin_updater::Update,
    bytes: Option<Vec<u8>>,
}

impl Default for PendingUpdate {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

pub fn current_busy(state: &AppState) -> Busy {
    let agent =
        !state.running.lock().unwrap().is_empty() || crate::kittest::state().running.is_some();
    let download = crate::llamaengine::get()
        .map(|engine| engine.downloading.load(std::sync::atomic::Ordering::SeqCst))
        .unwrap_or(false)
        || crate::modelslocation::moving(&state.data_dir);
    let ratchet = crate::ratchet::run_active(&state.data_dir);
    Busy {
        agent,
        download,
        ratchet,
    }
}

fn config_pubkey<R: tauri::Runtime>(app: &AppHandle<R>) -> String {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|v| v.get("pubkey"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn emit_status<R: tauri::Runtime>(app: &AppHandle<R>, result: &CheckResult) {
    let _ = app.emit_to("main", "updater", result);
}

pub fn start_background(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(LAUNCH_DELAY).await;
        loop {
            let auto = app
                .try_state::<AppState>()
                .and_then(|state| load_settings(&state.db.lock().unwrap()).ok())
                .map(|s| s.check_automatically)
                .unwrap_or(true);
            if auto {
                let _ = check_inner(&app, false).await;
            }
            tokio::time::sleep(CHECK_EVERY).await;
        }
    });
}

async fn check_inner(app: &AppHandle, manual: bool) -> AppResult<CheckResult> {
    let current = app.package_info().version.to_string();
    if !pubkey_configured(&config_pubkey(app)) {
        let result = CheckResult {
            status: "unavailable".into(),
            current_version: current,
            version: None,
            notes: None,
            downloaded: false,
            message: Some("This copy of Outrein isn't set up to update itself.".into()),
        };
        return Ok(result);
    }

    let updater = match app.updater() {
        Ok(updater) => updater,
        Err(err) => {
            let result = CheckResult {
                status: "error".into(),
                current_version: current,
                version: None,
                notes: None,
                downloaded: false,
                message: Some(friendly_error(&err.to_string())),
            };
            let _ = manual;
            return Ok(result);
        }
    };

    match updater.check().await {
        Ok(Some(update)) => {
            let version = update.version.clone();
            let notes = update.body.clone();
            let download = app
                .try_state::<AppState>()
                .and_then(|state| load_settings(&state.db.lock().unwrap()).ok())
                .map(|s| s.download_automatically)
                .unwrap_or(true);
            if let Some(pending) = app.try_state::<PendingUpdate>() {
                *pending.0.lock().unwrap() = Some(Held {
                    update,
                    bytes: None,
                });
            }
            let mut result = CheckResult {
                status: "available".into(),
                current_version: current,
                version: Some(version),
                notes,
                downloaded: false,
                message: None,
            };
            emit_status(app, &result);
            if download {
                match download_inner(app).await {
                    Ok(ready) => result = ready,
                    Err(err) => {
                        if manual {
                            result.status = "error".into();
                            result.message = Some(friendly_error(&err.to_string()));
                        }
                    }
                }
            }
            Ok(result)
        }
        Ok(None) => Ok(CheckResult {
            status: "upToDate".into(),
            current_version: current,
            version: None,
            notes: None,
            downloaded: false,
            message: Some("Outrein is up to date.".into()),
        }),
        Err(err) => Ok(CheckResult {
            status: "error".into(),
            current_version: current,
            version: None,
            notes: None,
            downloaded: false,
            message: Some(friendly_error(&err.to_string())),
        }),
    }
}

async fn download_inner(app: &AppHandle) -> AppResult<CheckResult> {
    let current = app.package_info().version.to_string();
    let pending = app
        .try_state::<PendingUpdate>()
        .ok_or_else(|| AppError::Other("No update is waiting.".into()))?;
    let mut held = pending
        .0
        .lock()
        .unwrap()
        .take()
        .ok_or_else(|| AppError::Other("No update is waiting.".into()))?;
    if held.bytes.is_some() {
        let result = CheckResult {
            status: "ready".into(),
            current_version: current,
            version: Some(held.update.version.clone()),
            notes: held.update.body.clone(),
            downloaded: true,
            message: None,
        };
        *pending.0.lock().unwrap() = Some(held);
        emit_status(app, &result);
        return Ok(result);
    }
    let version = held.update.version.clone();
    let notes = held.update.body.clone();
    let bytes = match held.update.download(|_, _| {}, || {}).await {
        Ok(bytes) => bytes,
        Err(err) => {
            *pending.0.lock().unwrap() = Some(held);
            return Err(AppError::Other(friendly_error(&err.to_string())));
        }
    };
    held.bytes = Some(bytes);
    let result = CheckResult {
        status: "ready".into(),
        current_version: current,
        version: Some(version),
        notes,
        downloaded: true,
        message: None,
    };
    *pending.0.lock().unwrap() = Some(held);
    emit_status(app, &result);
    Ok(result)
}

#[tauri::command]
pub fn get_update_settings(state: State<'_, AppState>) -> AppResult<UpdateSettings> {
    load_settings(&state.db.lock().unwrap())
}

#[tauri::command]
pub fn set_update_settings(
    state: State<'_, AppState>,
    check_automatically: bool,
    download_automatically: bool,
) -> AppResult<UpdateSettings> {
    let settings = UpdateSettings {
        check_automatically,
        download_automatically,
    };
    save_settings(&state.db.lock().unwrap(), &settings)?;
    Ok(settings)
}

#[tauri::command]
pub fn updater_busy(state: State<'_, AppState>) -> BusyView {
    let busy = current_busy(&state);
    BusyView {
        busy: busy.any(),
        message: busy.message(),
    }
}

#[tauri::command]
pub async fn check_for_update(app: AppHandle, manual: bool) -> AppResult<CheckResult> {
    check_inner(&app, manual).await
}

#[tauri::command]
pub async fn download_update(app: AppHandle) -> AppResult<CheckResult> {
    download_inner(&app).await
}

#[tauri::command]
pub async fn install_update(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    if let Some(message) = current_busy(&state).message() {
        return Err(AppError::Other(message));
    }
    let pending = app
        .try_state::<PendingUpdate>()
        .ok_or_else(|| AppError::Other("No update is waiting.".into()))?;
    let held = pending
        .0
        .lock()
        .unwrap()
        .take()
        .ok_or_else(|| AppError::Other("No update is waiting.".into()))?;
    if held.bytes.is_none() {
        *pending.0.lock().unwrap() = Some(held);
        return Err(AppError::Other(
            "The update hasn't finished downloading yet.".into(),
        ));
    }
    let installed = held
        .update
        .install(held.bytes.as_ref().expect("downloaded update bytes"));
    if let Err(err) = installed {
        *pending.0.lock().unwrap() = Some(held);
        return Err(AppError::Other(friendly_error(&err.to_string())));
    }
    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem() -> Connection {
        crate::db::open_in_memory().unwrap()
    }

    #[test]
    fn settings_default_on_and_round_trip() {
        let conn = mem();
        let defaults = load_settings(&conn).unwrap();
        assert!(defaults.check_automatically);
        assert!(defaults.download_automatically);
        save_settings(
            &conn,
            &UpdateSettings {
                check_automatically: false,
                download_automatically: true,
            },
        )
        .unwrap();
        let saved = load_settings(&conn).unwrap();
        assert!(!saved.check_automatically);
        assert!(saved.download_automatically);
        assert!(setting_enabled(""));
        assert!(setting_enabled("on"));
        assert!(!setting_enabled("off"));
    }

    #[test]
    fn version_compare_and_newer() {
        assert!(is_newer("0.3.0", "0.4.0"));
        assert!(is_newer("v0.3.0", "0.3.1"));
        assert!(!is_newer("0.4.0", "0.4.0"));
        assert!(!is_newer("0.4.0", "0.3.9"));
        assert_eq!(compare_versions("1.0", "1.0.0"), Ordering::Equal);
        assert_eq!(compare_versions("0.10.0", "0.9.0"), Ordering::Greater);
    }

    #[test]
    fn manifest_needs_both_mac_targets() {
        let json = r#"{
            "version": "0.4.0",
            "notes": "Fixes.",
            "pub_date": "2026-12-22T12:00:00Z",
            "platforms": {
                "darwin-aarch64": { "signature": "sig", "url": "https://example.test/Outrein.app.tar.gz" },
                "darwin-x86_64": { "signature": "sig", "url": "https://example.test/Outrein.app.tar.gz" }
            }
        }"#;
        let manifest = parse_manifest(json).unwrap();
        assert_eq!(manifest.version, "0.4.0");
        assert_eq!(
            manifest.platforms["darwin-aarch64"].url,
            manifest.platforms["darwin-x86_64"].url
        );

        let missing = r#"{
            "version": "0.4.0",
            "platforms": {
                "darwin-aarch64": { "signature": "sig", "url": "https://example.test/Outrein.app.tar.gz" }
            }
        }"#;
        assert!(
            parse_manifest(missing)
                .unwrap_err()
                .contains("darwin-x86_64")
        );
    }

    #[test]
    fn busy_defers_restart() {
        assert!(
            !Busy {
                agent: false,
                download: false,
                ratchet: false
            }
            .any()
        );
        let agent = Busy {
            agent: true,
            download: false,
            ratchet: false,
        };
        assert!(agent.any());
        assert!(agent.message().unwrap().contains("reply"));
        let download = Busy {
            agent: false,
            download: true,
            ratchet: false,
        };
        assert!(download.message().unwrap().contains("downloading"));
        let ratchet = Busy {
            agent: false,
            download: false,
            ratchet: true,
        };
        assert!(ratchet.message().unwrap().contains("Ratchet"));
    }

    #[test]
    fn errors_are_plain() {
        assert!(friendly_error("signature mismatch").contains("verified"));
        assert!(friendly_error("os error 13 Permission denied").contains("Applications"));
        assert!(friendly_error("error sending request for url").contains("internet"));
        assert!(friendly_error("404 Not Found").contains("published"));
        assert!(!pubkey_configured(PUBKEY_PLACEHOLDER));
        assert!(pubkey_configured(
            "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDVDRDg0MTQ5REVGRDVFQjcKUldTM1h2M2VTVUhZWE44WnRxSjNyTHdzMW1PeFhTMXFSL0V5SHdzNFR1RDdvQnErUC9kOG9yVlQK"
        ));
    }
}
