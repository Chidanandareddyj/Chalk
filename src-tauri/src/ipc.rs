//! Tauri commands for the React card window. SPEC.md §10–§11.

use std::path::PathBuf;

use tauri::{AppHandle, State};

use crate::app::AppState;
use crate::job::manager::UiShowPayload;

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
