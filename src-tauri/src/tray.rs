//! Slate tray icon: left-click shows the idle hint card, right-click opens
//! Settings / Pause / Quit.

use std::sync::atomic::Ordering;

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry, include_image};

use crate::app::AppState;

const TRAY_PNG: Image<'_> = include_image!("icons/32x32.png");

/// Keeps the Pause menu item so its label can flip to Resume.
struct PauseMenuItem(MenuItem<Wry>);

/// Menu text for the Pause item.
pub fn pause_label(paused: bool) -> &'static str {
    if paused { "Resume" } else { "Pause" }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", pause_label(false), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&settings, &pause, &quit])?;
    app.manage(PauseMenuItem(pause));

    TrayIconBuilder::with_id("chalk")
        .icon(TRAY_PNG)
        .menu(&menu)
        .tooltip("Chalk")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "settings" => open_settings(app),
            "pause" => toggle_pause(app),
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
                show_hint(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// Left-click on the tray, click on the puck, or a second launch.
pub fn show_hint(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    state.jobs.open_hint(state.paused.load(Ordering::SeqCst));
}

pub fn open_settings(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let settings = state
        .settings
        .lock()
        .map(|settings| settings.clone())
        .unwrap_or_default();
    state.jobs.open_settings(settings);
}

fn toggle_pause(app: &AppHandle) {
    let paused = app
        .try_state::<AppState>()
        .is_some_and(|state| state.paused.load(Ordering::SeqCst));
    set_paused(app, !paused);
}

/// Pause hides the puck for this session only (nothing is saved). While
/// paused no drop target is on screen, so Explorer cannot drop on Chalk.
pub fn set_paused(app: &AppHandle, paused: bool) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    state.paused.store(paused, Ordering::SeqCst);
    if let Ok(overlay) = state.overlay.lock()
        && let Some(overlay) = overlay.as_ref()
    {
        overlay.set_visible(!paused);
    }
    if let Some(item) = app.try_state::<PauseMenuItem>() {
        let _ = item.0.set_text(pause_label(paused));
    }
    state.jobs.close_hint();
}

#[cfg(test)]
mod tests {
    use super::pause_label;

    #[test]
    fn pause_item_flips_to_resume() {
        assert_eq!(pause_label(false), "Pause");
        assert_eq!(pause_label(true), "Resume");
    }
}
