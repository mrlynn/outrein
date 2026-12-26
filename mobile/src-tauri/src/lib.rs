//! The phone's shell. The screens are in `mobile/src`. The link to the Mac will
//! live here (docs/plan-mobile-app.md, phase 1); until then the screens talk to a demo.

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default();
    #[cfg(mobile)]
    let app = app.plugin(tauri_plugin_haptics::init());
    app.run(tauri::generate_context!())
        .expect("Outrein could not start");
}
