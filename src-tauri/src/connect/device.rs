//! Signing in with a short code the person types on the app's own page (OAuth
//! device flow). For apps that don't let Outrein register itself and want a
//! secret for the usual way: a secret in an app people download isn't one, and
//! this way needs none.

use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::loopback;

pub struct Device {
    /// Who Outrein is there. Public by design.
    pub client_id: &'static str,
    pub code_url: &'static str,
    pub key_url: &'static str,
}

/// What the person needs to finish the sign-in.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Code {
    pub app: &'static str,
    pub code: String,
    /// Where to type it.
    pub url: String,
}

/// Asks for a code, shows it, and waits until the person typed it there.
/// `None` when they stopped it, here or on the app's page.
pub async fn sign_in(
    app: &'static str,
    name: &str,
    device: &Device,
    show: impl FnOnce(Code),
) -> AppResult<Option<Value>> {
    Ok(loopback::stoppable(run(app, name, device, show))
        .await?
        .flatten())
}

async fn run(
    app: &'static str,
    name: &str,
    device: &Device,
    show: impl FnOnce(Code),
) -> AppResult<Option<Value>> {
    let failed = |why: &str| AppError::Other(format!("The {name} sign-in didn't work: {why}"));
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()?;
    let post = async |url: &str, form: &[(&str, &str)]| -> Result<Value, reqwest::Error> {
        http.post(url)
            .header("Accept", "application/json")
            .form(form)
            .send()
            .await?
            .json()
            .await
    };

    let start = post(device.code_url, &[("client_id", device.client_id)])
        .await
        .map_err(|e| failed(&e.to_string()))?;
    let text = |key: &str| start[key].as_str().unwrap_or("").to_string();
    let (code, url, secret) = (
        text("user_code"),
        text("verification_uri"),
        text("device_code"),
    );
    if code.is_empty() || secret.is_empty() || !url.starts_with("https://") {
        return Err(failed(
            start["error"].as_str().unwrap_or("no code came back"),
        ));
    }
    let ends = Instant::now() + Duration::from_secs(start["expires_in"].as_u64().unwrap_or(900));
    let mut pause = start["interval"].as_u64().unwrap_or(5);
    show(Code { app, code, url });

    while Instant::now() < ends {
        tokio::time::sleep(Duration::from_secs(pause)).await;
        let form = [
            ("client_id", device.client_id),
            ("device_code", &secret),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ];
        // The line can drop while the person is in the browser. Ask again.
        let Ok(got) = post(device.key_url, &form).await else {
            continue;
        };
        if got["access_token"].is_string() {
            return Ok(Some(got));
        }
        match got["error"].as_str().unwrap_or("") {
            "authorization_pending" => {}
            "slow_down" => pause = got["interval"].as_u64().unwrap_or(0).max(pause + 5),
            "access_denied" => return Ok(None),
            "expired_token" | "token_expired" => break,
            "" => return Err(failed("an answer Outrein doesn't know")),
            why => return Err(failed(why)),
        }
    }
    Err(AppError::Other(format!(
        "The {name} code ran out. Try connecting again."
    )))
}
