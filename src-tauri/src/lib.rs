mod app;
mod card_window;
mod catalog;
mod dpi;
pub mod engine;
mod geometry;
mod ipc;
mod job;
mod overlay;
mod settings;
mod shortcuts;
mod tray;
mod ux_timing;
mod webprint;
mod welcome;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    app::run();
}
