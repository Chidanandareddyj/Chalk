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

/// Pure gate helper: if `settings.first_run_done` is false, marks it true,
/// runs `trigger`, saves via `persist`, and returns `true`.
pub(crate) fn run_first_time_with(
    settings: &mut crate::settings::Settings,
    trigger: impl FnOnce(),
    persist: impl FnOnce(&crate::settings::Settings) -> Result<(), String>,
) -> bool {
    if settings.first_run_done {
        return false;
    }
    trigger();
    settings.first_run_done = true;
    if let Err(error) = persist(settings) {
        eprintln!("chalk: couldn't save first-run flag: {error}");
    }
    true
}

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

    let mut did_run = false;
    if let Ok(mut settings) = state.settings.lock() {
        did_run = run_first_time_with(&mut settings, || {}, crate::settings::save);
    }
    if did_run {
        run_welcome(app, state);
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
        // Slide-in + double yellow-ring pulse cue on the puck.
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

#[cfg(test)]
mod tests {
    use super::run_first_time_with;
    use crate::settings::Settings;

    #[test]
    fn first_run_runs_welcome_once_and_flips_flag() {
        let mut settings = Settings::default();
        assert!(!settings.first_run_done);

        let mut runs = 0usize;
        let mut saves = 0usize;
        let first = run_first_time_with(
            &mut settings,
            || runs += 1,
            |saved| {
                assert!(saved.first_run_done);
                saves += 1;
                Ok(())
            },
        );
        assert!(first);
        assert_eq!(runs, 1);
        assert_eq!(saves, 1);
        assert!(settings.first_run_done);

        // Second start skips welcome and does not re-save.
        let second = run_first_time_with(
            &mut settings,
            || runs += 1,
            |_| {
                saves += 1;
                Ok(())
            },
        );
        assert!(!second);
        assert_eq!(runs, 1);
        assert_eq!(saves, 1);
    }
}
