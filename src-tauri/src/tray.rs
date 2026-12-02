//! Slate tray icon and settings/quit entry points.

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime, include_image};

use crate::app::AppState;

const TRAY_PNG: Image<'_> = include_image!("icons/32x32.png");

pub fn create<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&settings, &quit])?;

    TrayIconBuilder::with_id("chalk")
        .icon(TRAY_PNG)
        .menu(&menu)
        .tooltip("Chalk")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "settings" => open_settings(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                open_settings(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn open_settings<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let settings = state
        .settings
        .lock()
        .map(|settings| *settings)
        .unwrap_or_default();
    state.jobs.open_settings(settings);
}
