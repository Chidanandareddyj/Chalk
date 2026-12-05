//! Tauri commands for the React card window. SPEC.md §10–§11.

use std::path::PathBuf;

use tauri::{AppHandle, State};

use crate::app::AppState;
use crate::geometry::Corner;
use crate::job::manager::UiShowPayload;
use crate::settings::Settings;

#[tauri::command]
pub fn cancel_job(id: String, state: State<'_, AppState>) -> Result<(), String> {
    state.jobs.cancel(&id);
    Ok(())
}

#[tauri::command]
pub fn open_output(path: String) -> Result<(), String> {
    crate::job::shell::open(PathBuf::from(path).as_path())
}

#[tauri::command]
pub fn show_in_explorer(path: String, state: State<'_, AppState>) -> Result<(), String> {
    let outputs = state.jobs.outputs_for(&path);
    if outputs.len() > 1 {
        crate::job::shell::show_multiple_in_explorer(&outputs)
    } else {
        crate::job::shell::show_in_explorer(PathBuf::from(path).as_path())
    }
}

#[tauri::command]
pub fn copy_output(path: String, state: State<'_, AppState>) -> Result<(), String> {
    let outputs = state.jobs.outputs_for(&path);
    if outputs.len() > 1 {
        crate::job::shell::copy_files(&outputs)
    } else {
        crate::job::shell::copy_file(PathBuf::from(path).as_path())
    }
}

#[tauri::command]
pub fn undo_job(id: String, app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.jobs.undo(&id, &app)
}

#[tauri::command]
pub fn dismiss(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.jobs.dismiss(&app);
    Ok(())
}

#[tauri::command]
pub fn try_again(job_id: String, state: State<'_, AppState>) -> Result<(), String> {
    state.jobs.try_again(&job_id)
}

#[tauri::command]
pub fn get_current_card(state: State<'_, AppState>) -> Option<UiShowPayload> {
    state.jobs.current_card()
}

/// Action ids in More that match `query`, in panel order.
#[tauri::command]
pub fn search_more(
    query: String,
    state: State<'_, AppState>,
) -> Result<Vec<crate::catalog::ActionId>, String> {
    state.jobs.search_more(&query)
}

/// Run an action picked in More (or open its question).
#[tauri::command]
pub fn run_more_action(
    action: crate::catalog::ActionId,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.jobs.run_more_action(action)
}

/// Answer to the question card. The password is never logged or stored.
#[tauri::command]
pub fn submit_question(
    action: crate::catalog::ActionId,
    params: crate::engine::JobParams,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.jobs.submit_question(action, params)
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    state
        .settings
        .lock()
        .map(|settings| settings.clone())
        .map_err(|_| "Settings are unavailable.".to_string())
}

#[tauri::command]
pub fn set_settings(
    settings: Settings,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    apply_settings(&app, state.inner(), settings)
}

#[tauri::command]
pub fn pick_corner(
    corner: Corner,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    let mut settings = state
        .settings
        .lock()
        .map(|settings| settings.clone())
        .map_err(|_| "Settings are unavailable.".to_string())?;
    settings.corner = corner;
    apply_settings(&app, state.inner(), settings)
}

fn apply_settings(
    app: &AppHandle,
    state: &AppState,
    settings: Settings,
) -> Result<Settings, String> {
    if !crate::shortcuts::valid(&settings.toggle_shortcut) {
        return Err("That shortcut isn't recognised.".to_string());
    }
    let previous = state
        .settings
        .lock()
        .map(|current| current.clone())
        .map_err(|_| "Settings are unavailable.".to_string())?;
    let autostart_changed = previous.start_with_windows != settings.start_with_windows;
    if autostart_changed {
        crate::settings::apply_autostart(settings.start_with_windows)?;
    }
    if let Err(error) = crate::settings::save(&settings) {
        if autostart_changed {
            let _ = crate::settings::apply_autostart(previous.start_with_windows);
        }
        return Err(error);
    }

    *state
        .settings
        .lock()
        .map_err(|_| "Settings are unavailable.".to_string())? = settings.clone();
    state.jobs.set_corner(settings.corner);
    {
        let overlay = state
            .overlay
            .lock()
            .map_err(|_| "The puck is unavailable.".to_string())?;
        if let Some(overlay) = overlay.as_ref() {
            overlay.set_corner(settings.corner);
        }
    }
    crate::tray::apply_puck_visibility(app, state);
    crate::shortcuts::sync(app, state);
    Ok(settings)
}

#[tauri::command]
pub fn get_shortcut_status(state: State<'_, AppState>) -> Option<String> {
    crate::shortcuts::status(state.inner())
}

#[tauri::command]
pub fn open_settings_card(app: AppHandle) {
    crate::tray::open_settings(&app);
}

#[tauri::command]
pub fn set_paused(paused: bool, app: AppHandle) {
    crate::tray::set_paused(&app, paused);
}
