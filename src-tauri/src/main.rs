// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `openharness run|probes|lab|card|list ...` runs headless and prints JSON.
    if let Some(code) = openharness_lib::headless::main_from_args() {
        std::process::exit(code);
    }
    openharness_lib::run()
}
