//! The phone's shell. The screens are in `mobile/src`; this keeps the link to
//! the Mac (`keeper`) and hands them what it hears.

mod bag;
mod keep;
mod keeper;
mod shared;
mod voice;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use keeper::{Keeper, News};
use outrein_phone_link::Request;
use tauri::{Emitter, Manager, State};

/// When the person last showed the phone it was them. Good for one yes.
#[derive(Default)]
struct Shown(Mutex<Option<(Instant, Look)>>);

/// Long enough for the feather to lift after Face ID.
const SHOWN_FOR: Duration = Duration::from_secs(30);

impl Shown {
    fn set(&self, look: Look) {
        *self.0.lock().unwrap() = Some((Instant::now(), look));
    }

    /// Whether the last look lets this through. It is used up either way.
    fn take(&self, what: &Request) -> bool {
        let last = self.0.lock().unwrap().take();
        let last = last.filter(|(at, _)| at.elapsed() < SHOWN_FOR);
        last.is_some_and(|(_, look)| look.allows(what))
    }
}

/// What the phone said about who holds it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Look {
    Them,
    /// It has no passcode, so nobody was asked. The feather and the phone's
    /// own key still stand.
    #[cfg_attr(desktop, allow(dead_code))]
    NoPasscode,
    NotThem,
}

impl Look {
    /// What Claude Code or Codex does may reach further than Pip's work, so a
    /// phone that anyone can open doesn't allow or start it (docs/roost.md).
    fn allows(self, what: &Request) -> bool {
        match self {
            Self::Them => true,
            Self::NoPasscode => !matches!(what, Request::Command { .. } | Request::Start { .. }),
            Self::NotThem => false,
        }
    }
}

/// Whether a request needs a look at the person first.
fn is_yes(what: &Request) -> bool {
    matches!(
        what,
        Request::Answer { yes: true, .. }
            | Request::Apply { .. }
            | Request::Command { yes: true, .. }
            | Request::Start { .. }
    )
}

type Link<'a> = State<'a, Arc<Keeper>>;

/// The Mac's name, if this phone has one, once the screens hear `link` events.
/// Everything else comes as those.
#[tauri::command]
fn link_begin(link: Link) -> Option<News> {
    link.begin();
    link.mac().map(|m| News::Mac {
        tailscale: m.on_tailscale(),
        name: Some(m.name),
    })
}

#[tauri::command]
fn link_pair(link: Link, code: String) {
    link.pair(&code);
}

#[tauri::command]
fn link_cancel(link: Link) {
    link.cancel();
}

#[tauri::command]
fn link_forget(link: Link) -> Result<(), String> {
    link.forget()
}

#[tauri::command]
fn link_wake(link: Link) {
    link.wake();
}

/// Recent chats, as the screens last wrote them. They are in the cache folder,
/// so they aren't in a backup, and the phone may clear them to make room.
fn shelf(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    Ok(dir.join("chats.json"))
}

#[tauri::command]
async fn shelf_read(app: tauri::AppHandle) -> Option<String> {
    std::fs::read_to_string(shelf(&app).ok()?).ok()
}

/// Replaces them, or with nothing, forgets them.
#[tauri::command]
async fn shelf_write(app: tauri::AppHandle, text: Option<String>) -> Result<(), String> {
    let file = shelf(&app)?;
    let write = || match &text {
        Some(text) => {
            std::fs::create_dir_all(file.parent().unwrap_or(&file))?;
            let new = file.with_extension("new");
            std::fs::write(&new, text)?;
            std::fs::rename(new, &file)
        }
        None if file.exists() => std::fs::remove_file(&file),
        None => Ok(()),
    };
    write().map_err(|e: std::io::Error| e.to_string())
}

/// Where photos and files wait. Not the cache folder, since the phone may clear
/// that before the Mac has them.
fn bag_folder(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(dir.join("bag"))
}

/// Keeps a photo or file. Its bytes are the body, and its id is a header.
#[tauri::command]
async fn bag_put(app: tauri::AppHandle, request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let id = request.headers().get("id").and_then(|v| v.to_str().ok());
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("That couldn’t be kept on this phone.".into());
    };
    bag::put(&bag_folder(&app)?, id.unwrap_or_default(), bytes)
}

/// To show a picture that is still waiting. Empty when it is gone.
#[tauri::command]
async fn bag_get(app: tauri::AppHandle, id: String) -> Result<tauri::ipc::Response, String> {
    let bytes = bag::get(&bag_folder(&app)?, &id).unwrap_or_default();
    Ok(tauri::ipc::Response::new(bytes))
}

/// Forgets all but these.
#[tauri::command]
async fn bag_keep(app: tauri::AppHandle, ids: Vec<String>) -> Result<(), String> {
    bag::keep(&bag_folder(&app)?, &ids);
    Ok(())
}

#[tauri::command]
async fn bag_send(
    app: tauri::AppHandle,
    link: Link<'_>,
    id: String,
    name: String,
) -> Result<(), String> {
    bag::send(&link, &bag_folder(&app)?, &id, &name).await
}

/// What other apps shared to Pip, oldest first.
#[tauri::command]
async fn shared_read(app: tauri::AppHandle) -> Result<Vec<shared::Shared>, String> {
    let bag = bag_folder(&app)?;
    Ok(shared::folder()
        .map(|f| shared::read(&f, &bag))
        .unwrap_or_default())
}

/// The screens have it now.
#[tauri::command]
async fn shared_drop(id: String) -> Result<(), String> {
    match shared::folder() {
        Some(folder) => shared::drop(&folder, &id).map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

/// Face ID, a fingerprint or the phone's passcode. False when it wasn't them,
/// or they changed their mind.
#[tauri::command]
async fn link_person(app: tauri::AppHandle, shown: State<'_, Shown>) -> Result<bool, String> {
    let them = tauri::async_runtime::spawn_blocking(move || is_them(&app));
    let them = them.await.map_err(|e| e.to_string())?;
    shown.set(them);
    Ok(them != Look::NotThem)
}

#[cfg(mobile)]
fn is_them(app: &tauri::AppHandle) -> Look {
    use tauri::plugin::mobile::PluginInvokeError::InvokeRejected;
    use tauri_plugin_biometric::{AuthOptions, BiometricExt, Error};

    let options = AuthOptions {
        allow_device_credential: true,
        title: Some("Allow this on your Mac".into()),
        ..Default::default()
    };
    match app
        .biometric()
        .authenticate("Allow this on your Mac".into(), options)
    {
        Ok(()) => Look::Them,
        Err(Error::PluginInvoke(InvokeRejected(e)))
            if e.code.as_deref() == Some("passcodeNotSet") =>
        {
            Look::NoPasscode
        }
        Err(_) => Look::NotThem,
    }
}

#[cfg(not(mobile))]
fn is_them(_: &tauri::AppHandle) -> Look {
    Look::Them
}

#[tauri::command]
async fn link_please(link: Link<'_>, shown: State<'_, Shown>, what: Request) -> Result<(), String> {
    if is_yes(&what) && !shown.take(&what) {
        return Err(match &what {
            Request::Command { .. } | Request::Start { .. } => "That needs Face ID, a fingerprint or a passcode on this phone. Set one up, then hold the feather again.",
            _ => "Hold the feather again, so Pip knows it is you.",
        }
        .into());
    }
    link.please(what).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default();
    #[cfg(mobile)]
    let app = app
        .plugin(tauri_plugin_biometric::init())
        .plugin(tauri_plugin_haptics::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_barcode_scanner::init());
    app.setup(|app| {
        let handle = app.handle().clone();
        let keeper = Keeper::new(app.path().app_data_dir()?, move |news| {
            let _ = handle.emit("link", news);
        });
        app.manage(keeper.clone());
        app.manage(Shown::default());
        tauri::async_runtime::spawn(keeper.run());
        Ok(())
    })
    .invoke_handler(tauri::generate_handler![
        link_begin,
        link_pair,
        link_cancel,
        link_forget,
        link_wake,
        shelf_read,
        shelf_write,
        bag_put,
        bag_get,
        bag_keep,
        bag_send,
        shared_read,
        shared_drop,
        voice::voice_can,
        voice::voice_listen,
        voice::voice_done,
        voice::voice_cancel,
        voice::voice_fetch,
        voice::voice_play,
        voice::voice_speak,
        voice::voice_quiet,
        link_person,
        link_please
    ])
    .run(tauri::generate_context!())
    .expect("Outrein could not start");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yes() -> Request {
        Request::Answer {
            id: "a".into(),
            yes: true,
        }
    }

    fn command(yes: bool) -> Request {
        Request::Command {
            id: "a".into(),
            yes,
        }
    }

    #[test]
    fn one_look_is_good_for_one_yes() {
        let shown = Shown::default();
        assert!(!shown.take(&yes()));
        shown.set(Look::Them);
        assert!(shown.take(&yes()));
        assert!(!shown.take(&yes()));
        shown.set(Look::NotThem);
        assert!(!shown.take(&yes()));
        let long_ago = Instant::now().checked_sub(SHOWN_FOR).unwrap();
        *shown.0.lock().unwrap() = Some((long_ago, Look::Them));
        assert!(!shown.take(&yes()));
    }

    #[test]
    fn a_phone_without_a_passcode_cannot_allow_a_command() {
        let shown = Shown::default();
        shown.set(Look::NoPasscode);
        assert!(shown.take(&yes()));
        shown.set(Look::NoPasscode);
        assert!(!shown.take(&command(true)));
        shown.set(Look::Them);
        assert!(shown.take(&command(true)));
        assert!(is_yes(&command(true)) && !is_yes(&command(false)));
    }
}
