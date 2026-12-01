//! Tray icon. Phase 0: Quit only. Settings is Phase 7.

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{include_image, AppHandle, Runtime};

const TRAY_PNG: Image<'_> = include_image!("icons/32x32.png");

pub fn create<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&quit])?;

    let icon = app.default_window_icon().cloned().unwrap_or(TRAY_PNG);

    TrayIconBuilder::with_id("chalk")
        .icon(icon)
        .menu(&menu)
        .tooltip("Chalk")
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| {
            if event.id.as_ref() == "quit" {
                app.exit(0);
            }
        })
        .build(app)?;
    Ok(())
}
