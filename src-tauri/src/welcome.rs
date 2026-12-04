//! First-run welcome sequence (Fix 1).
//!
//! Runs once after install and again from tray/puck "Show me how": opens the
//! welcome card next to the puck, plays the native slide-in/pulse, and sends
//! one Windows toast. Afterwards `first_run_done` is saved so later launches
//! show nothing.

use std::sync::atomic::Ordering;

use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

use crate::app::AppState;

/// Run the welcome sequence on first launch, then record that it has run.
/// Safe to call from the UI thread during setup.
pub fn maybe_run_welcome(app: &AppHandle, state: &AppState) {
    let should_run = state
        .settings
        .lock()
        .map(|settings| !settings.first_run_done)
        .unwrap_or(false);
    if !should_run {
        return;
    }

    run_welcome(app, state);

    if let Ok(mut settings) = state.settings.lock() {
        settings.first_run_done = true;
        if let Err(error) = crate::settings::save(&settings) {
            eprintln!("chalk: couldn't save first-run flag: {error}");
        }
    }
}

/// Tray menu / puck menu "Show me how" replays the same sequence.
pub fn show_welcome(app: &AppHandle, state: &AppState) {
    run_welcome(app, state);
}

fn run_welcome(app: &AppHandle, state: &AppState) {
    let paused = state.paused.load(Ordering::SeqCst);
    state.jobs.open_welcome(paused);

    if let Ok(overlay) = state.overlay.lock()
        && let Some(overlay) = overlay.as_ref()
    {
        // Slide-in/pulse cue on the puck; the welcome card is the card layer's
        // job (opened above). Honors Pause/Hide via the overlay's own state.
        overlay.play_welcome();
    }

    let result = app
        .notification()
        .builder()
        .title("Chalk")
        .body("Chalk is running in the corner. Right-click the puck or tray icon to hide or quit.")
        .show();
    if let Err(error) = result {
        eprintln!("chalk: welcome toast failed: {error}");
    }
}
