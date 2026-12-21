// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Move data saved under the old name (OpenHarness) before anything opens it.
    outrein_lib::rename::migrate();
    if let Some(code) = outrein_lib::tui::main_from_args() {
        stop_engine();
        std::process::exit(code);
    }
    // `outrein run|probes|lab|card|list ...` runs headless and prints JSON.
    if let Some(code) = outrein_lib::headless::main_from_args() {
        stop_engine();
        std::process::exit(code);
    }
    outrein_lib::run()
}

/// The terminal modes may have started the built-in engine; it goes with them.
fn stop_engine() {
    if let Some(engine) = outrein_lib::llamaengine::get() {
        engine.stop_now();
    }
}
