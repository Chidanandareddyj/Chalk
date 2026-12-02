mod app;
mod catalog;
mod dpi;
pub mod engine;
mod geometry;
mod job;
mod overlay;
mod tray;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    app::run();
}
