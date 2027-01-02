//! What the window's settings ask for.

use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use super::hub;
use super::roost::{self, Answers};
use super::serve::{self, AnyHost, Host, Status};
use super::tailscale::{self, Tailscale};
use crate::AppState;
use crate::error::{AppError, AppResult};

struct App(AppHandle);

impl Host for App {
    fn state(&self) -> &AppState {
        self.0.state::<AppState>().inner()
    }

    fn emit(&self, event: &str, payload: Value) {
        let _ = self.0.emit(event, payload);
    }

    fn stop(&self, job: &str) -> bool {
        crate::activity::stop(&self.0, self.state(), job)
    }

    fn settled(&self) {
        crate::tell_of_assistants(&self.0);
    }
}

pub fn host(app: AppHandle) -> AnyHost {
    Arc::new(App(app))
}

#[tauri::command]
pub async fn phone_status(app: AppHandle) -> AppResult<Status> {
    serve::status(&host(app)).await
}

/// Lets phones reach this Mac, or stops that. Phones stay paired.
#[tauri::command]
pub async fn phone_turn(app: AppHandle, on: bool) -> AppResult<Status> {
    let host = host(app);
    if on {
        serve::open(&host).await?;
    } else {
        serve::close(&host).await?;
    }
    serve::status(&host).await
}

/// Lets phones reach this Mac from other networks too, through `relay` or the
/// usual ones when it is empty.
#[tauri::command]
pub async fn phone_away(app: AppHandle, on: bool, relay: String) -> AppResult<Status> {
    let host = host(app);
    serve::away(&host, on, &relay).await?;
    serve::status(&host).await
}

/// Whether this Mac stays awake for phones while it is plugged in.
#[tauri::command]
pub async fn phone_awake(app: AppHandle, on: bool) -> AppResult<Status> {
    let host = host(app);
    serve::stay_awake(&host, on)?;
    serve::status(&host).await
}

/// Whether phones may answer Claude Code and Codex, and what they answered.
#[tauri::command]
pub async fn phone_answers(app: AppHandle) -> AppResult<Answers> {
    roost::answers(host(app).state())
}

/// Lets phones answer them, which only a click in Roost can.
#[tauri::command]
pub async fn phone_let_answer(
    app: AppHandle,
    window: tauri::WebviewWindow,
    on: bool,
) -> AppResult<Answers> {
    if window.label() != "main" {
        return Err(AppError::Other("Change it in Roost.".into()));
    }
    let host = host(app);
    roost::let_answer(host.state(), on)?;
    hub::changed();
    roost::answers(host.state())
}

/// Lets phones start and stop work on a card, which only a click in Roost can.
#[tauri::command]
pub async fn phone_let_start(
    app: AppHandle,
    window: tauri::WebviewWindow,
    on: bool,
) -> AppResult<Answers> {
    if window.label() != "main" {
        return Err(AppError::Other("Change it in Roost.".into()));
    }
    let host = host(app);
    roost::let_start(host.state(), on)?;
    hub::changed();
    roost::answers(host.state())
}

#[tauri::command]
pub async fn phone_tailscale() -> AppResult<Tailscale> {
    Ok(tailscale::look().await)
}

#[tauri::command]
pub async fn phone_tailscale_show() -> AppResult<bool> {
    let shown = tokio::task::spawn_blocking(tailscale::show).await;
    Ok(shown.unwrap_or(false))
}

/// Shows a code for one phone.
#[tauri::command]
pub async fn phone_invite(app: AppHandle) -> AppResult<Status> {
    let host = host(app);
    serve::invite(&host).await?;
    serve::status(&host).await
}

#[tauri::command]
pub async fn phone_uninvite(app: AppHandle) -> AppResult<Status> {
    serve::uninvite();
    serve::status(&host(app)).await
}

/// Whether the words on the phone are the ones on this Mac.
#[tauri::command]
pub async fn phone_confirm(app: AppHandle, yes: bool) -> AppResult<Status> {
    serve::confirm(yes);
    serve::status(&host(app)).await
}

#[tauri::command]
pub async fn phone_remove(app: AppHandle, id: String) -> AppResult<Status> {
    let host = host(app);
    serve::remove(&host, &id)?;
    serve::status(&host).await
}
