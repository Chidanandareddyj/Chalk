mod app;
mod dpi;
mod geometry;
mod overlay;
mod tray;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    app::run();
}
