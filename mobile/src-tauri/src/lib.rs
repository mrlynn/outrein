//! The phone's shell. The screens are in `mobile/src`; this keeps the link to
//! the Mac (`keeper`) and hands them what it hears.

mod keep;
mod keeper;

use std::sync::Arc;

use keeper::Keeper;
use outrein_phone_link::Request;
use tauri::{Emitter, Manager, State};

type Link<'a> = State<'a, Arc<Keeper>>;

/// The Mac's name, if this phone has one, once the screens hear `link` events.
/// Everything else comes as those.
#[tauri::command]
fn link_begin(link: Link) -> Option<String> {
    link.begin();
    link.mac()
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

#[tauri::command]
async fn link_please(link: Link<'_>, what: Request) -> Result<(), String> {
    link.please(what).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default();
    #[cfg(mobile)]
    let app = app
        .plugin(tauri_plugin_haptics::init())
        .plugin(tauri_plugin_barcode_scanner::init());
    app.setup(|app| {
        let handle = app.handle().clone();
        let keeper = Keeper::new(app.path().app_data_dir()?, move |news| {
            let _ = handle.emit("link", news);
        });
        app.manage(keeper.clone());
        tauri::async_runtime::spawn(keeper.run());
        Ok(())
    })
    .invoke_handler(tauri::generate_handler![
        link_begin,
        link_pair,
        link_cancel,
        link_forget,
        link_wake,
        link_please
    ])
    .run(tauri::generate_context!())
    .expect("Outrein could not start");
}
