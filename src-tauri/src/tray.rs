//! Slate tray icon and shared puck visibility/menu actions.
//!
//! Left-click shows the idle hint card. Right-click opens Settings / Show me
//! how / Hide puck / Pause / Quit. Pause is session-only; Hide puck is saved.

use std::sync::atomic::Ordering;

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry, include_image};
#[cfg(windows)]
use windows::Win32::Foundation::{HWND, POINT};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, IDYES, MB_ICONWARNING, MB_YESNO,
    MF_SEPARATOR, MF_STRING, MessageBoxW, SetForegroundWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenu,
};
#[cfg(windows)]
use windows::core::{PCWSTR, w};

use crate::app::AppState;

const TRAY_PNG: Image<'_> = include_image!("icons/32x32.png");

/// Keeps menu items so their labels can flip with state.
struct PauseMenuItem(MenuItem<Wry>);
struct HideMenuItem(MenuItem<Wry>);

/// Menu text for the Pause item.
pub fn pause_label(paused: bool) -> &'static str {
    if paused { "Resume" } else { "Pause" }
}

/// Menu text for the persisted Hide puck item.
pub fn hide_label(hidden: bool) -> &'static str {
    if hidden { "Show puck" } else { "Hide puck" }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let show_me_how = MenuItem::with_id(app, "show_me_how", "Show me how", true, None::<&str>)?;
    let hide = MenuItem::with_id(app, "hide_puck", hide_label(false), true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", pause_label(false), true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit Chalk", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&settings, &show_me_how, &hide, &pause, &quit_item])?;
    app.manage(PauseMenuItem(pause));
    app.manage(HideMenuItem(hide));

    TrayIconBuilder::with_id("chalk")
        .icon(TRAY_PNG)
        .menu(&menu)
        .tooltip("Chalk")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "settings" => open_settings(app),
            "show_me_how" => show_welcome(app),
            "hide_puck" => toggle_hide(app),
            "pause" => toggle_pause(app),
            "quit" => quit(app),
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

/// Tray menu / puck menu "Show me how".
pub fn show_welcome(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    crate::welcome::show_welcome(app, state.inner());
}

// Puck right-click menu command ids (native TrackPopupMenu, TPM_RETURNCMD).
const PUCK_MENU_HIDE: usize = 1;
const PUCK_MENU_PAUSE: usize = 2;
const PUCK_MENU_SETTINGS: usize = 3;
const PUCK_MENU_QUIT: usize = 4;

/// Puck right-click: Hide puck / Pause / Settings / Quit Chalk at the cursor.
/// Installed as the overlay's puck menu handler; runs on the UI thread.
pub fn show_puck_menu(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let (paused, hidden, owner) = {
        let paused = state.paused.load(Ordering::SeqCst);
        let hidden = state
            .settings
            .lock()
            .map(|settings| settings.hide_puck)
            .unwrap_or(false);
        let owner = state
            .overlay
            .lock()
            .ok()
            .and_then(|overlay| overlay.as_ref().map(|o| o.puck_hwnd_raw()))
            .unwrap_or(0);
        (paused, hidden, owner)
    };
    if owner == 0 {
        return;
    }
    let command = puck_menu_command(paused, hidden, owner);
    match command {
        Some(PUCK_MENU_HIDE) => toggle_hide(app),
        Some(PUCK_MENU_PAUSE) => toggle_pause(app),
        Some(PUCK_MENU_SETTINGS) => open_settings(app),
        Some(PUCK_MENU_QUIT) => quit(app),
        _ => {}
    }
}

/// Builds and runs the popup menu; returns the chosen command id, if any.
#[cfg(windows)]
fn puck_menu_command(paused: bool, hidden: bool, owner: isize) -> Option<usize> {
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        let items: [(usize, String); 5] = [
            (PUCK_MENU_HIDE, hide_label(hidden).to_string()),
            (PUCK_MENU_PAUSE, pause_label(paused).to_string()),
            (PUCK_MENU_SETTINGS, "Settings".to_string()),
            (0, String::new()), // separator
            (PUCK_MENU_QUIT, "Quit Chalk".to_string()),
        ];
        for (id, text) in &items {
            if *id == 0 {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                continue;
            }
            let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
            if AppendMenuW(menu, MF_STRING, *id, PCWSTR::from_raw(wide.as_ptr())).is_err() {
                let _ = DestroyMenu(menu);
                return None;
            }
        }
        let mut pos = POINT::default();
        let _ = GetCursorPos(&mut pos);
        let owner_hwnd = HWND(owner as *mut std::ffi::c_void);
        // TrackPopupMenu needs a foreground owner or it dismisses instantly.
        let _ = SetForegroundWindow(owner_hwnd);
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pos.x,
            pos.y,
            None,
            owner_hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
        (command.0 > 0).then_some(command.0 as usize)
    }
}

#[cfg(not(windows))]
fn puck_menu_command(_paused: bool, _hidden: bool, _owner: isize) -> Option<usize> {
    None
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
    if let Some(state) = app.try_state::<AppState>() {
        apply_puck_visibility(app, state.inner());
    }
    if let Some(item) = app.try_state::<PauseMenuItem>() {
        let _ = item.0.set_text(pause_label(paused));
    }
    state.jobs.close_hint();
}

/// Global shortcut and tray/puck menu toggle for the persisted Hide puck.
pub fn toggle_hide(app: &AppHandle) {
    let hidden = app
        .try_state::<AppState>()
        .and_then(|state| state.settings.lock().ok().map(|s| s.hide_puck))
        .unwrap_or(false);
    set_hide(app, !hidden);
}

/// Save `hide_puck` and apply it immediately. Hide and Pause are different:
/// Pause is session-only, Hide puck persists across restarts.
pub fn set_hide(app: &AppHandle, hidden: bool) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let saved = {
        let Ok(mut current) = state.settings.lock() else {
            return;
        };
        let mut next = current.clone();
        next.hide_puck = hidden;
        if let Err(error) = crate::settings::save(&next) {
            eprintln!("chalk: couldn't save hide_puck: {error}");
            return;
        }
        *current = next.clone();
        next
    };
    let _ = app.emit("ui://settings", &saved);
    apply_puck_visibility(app, state.inner());
}

/// Push Pause / Hide puck / auto-hide to the overlay and refresh the tray
/// label. Pause is session-only (`set_visible`); Hide puck persists
/// (`set_user_hidden`); auto-hide is the idle tuck (`set_auto_hide`).
pub fn apply_puck_visibility(app: &AppHandle, state: &AppState) {
    let (paused, hidden, auto_hide) = {
        let paused = state.paused.load(Ordering::SeqCst);
        let (hidden, auto_hide) = state
            .settings
            .lock()
            .map(|settings| (settings.hide_puck, settings.auto_hide_idle))
            .unwrap_or((false, false));
        (paused, hidden, auto_hide)
    };
    if let Ok(overlay) = state.overlay.lock()
        && let Some(overlay) = overlay.as_ref()
    {
        overlay.set_visible(!paused);
        overlay.set_user_hidden(hidden);
        overlay.set_auto_hide(auto_hide);
    }
    if let Some(item) = app.try_state::<HideMenuItem>() {
        let _ = item.0.set_text(hide_label(hidden));
    }
}

fn quit(app: &AppHandle) {
    let running = app
        .try_state::<AppState>()
        .is_some_and(|state| state.jobs.has_running_job());
    if running && !confirm_quit_with_running_job() {
        return;
    }
    if let Some(state) = app.try_state::<AppState>() {
        state.jobs.terminate_active_sidecars();
    }
    app.exit(0);
}

fn confirm_quit_with_running_job() -> bool {
    unsafe {
        MessageBoxW(
            None,
            w!("A conversion is running. Quit anyway?"),
            w!("Quit Chalk"),
            MB_YESNO | MB_ICONWARNING,
        ) == IDYES
    }
}

#[cfg(test)]
mod tests {
    use super::{hide_label, pause_label};

    #[test]
    fn pause_item_flips_to_resume() {
        assert_eq!(pause_label(false), "Pause");
        assert_eq!(pause_label(true), "Resume");
    }

    #[test]
    fn hide_item_flips_to_show() {
        assert_eq!(hide_label(false), "Hide puck");
        assert_eq!(hide_label(true), "Show puck");
    }
}
