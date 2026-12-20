// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Move data saved under the old name (OpenHarness) before anything opens it.
    outrein_lib::rename::migrate();
    if let Some(code) = outrein_lib::tui::main_from_args() {
        std::process::exit(code);
    }
    // `outrein run|probes|lab|card|list ...` runs headless and prints JSON.
    if let Some(code) = outrein_lib::headless::main_from_args() {
        std::process::exit(code);
    }
    outrein_lib::run()
}
