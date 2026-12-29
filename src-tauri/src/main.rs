// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    overseer_lib::run(
        tauri::generate_context!(),
        overseer_lib::Version {
            number: env!("CARGO_PKG_VERSION"),
            // Both are part of the program, so that the installer's signature covers them.
            news: include_str!("../news.json"),
            decoder: include_str!("../decoder.json"),
        },
    )
}
