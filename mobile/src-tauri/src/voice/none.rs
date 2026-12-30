//! Where there is no microphone or voice for the app yet.

use tauri::AppHandle;
use tokio::sync::oneshot;

pub const CAN: bool = false;

const NO: &str = "Outrein can’t do that on this kind of phone yet.";

pub async fn may_listen() -> Result<(), String> {
    Err(NO.into())
}

pub fn listen(_: AppHandle) -> Result<(), String> {
    Err(NO.into())
}

pub fn finish() -> Option<oneshot::Receiver<()>> {
    None
}

pub fn close() -> String {
    String::new()
}

pub fn play(_: &[u8]) -> Result<(), String> {
    Err(NO.into())
}

pub fn speak(_: &str, _: &str) -> Result<(), String> {
    Err(NO.into())
}

pub fn speaking() -> bool {
    false
}

pub fn hush() {}

pub fn rest() {}
