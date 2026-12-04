//! Global shortcut registration and conflict reporting.

use std::sync::Mutex;

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::app::AppState;

/// Runtime state for the user-configurable puck toggle shortcut.
#[derive(Default)]
pub struct ShortcutState {
    /// Accelerator string currently registered with the OS, if any.
    pub registered: Mutex<Option<String>>,
    /// User-facing problem to show in Settings (parse or registration failure).
    pub error: Mutex<Option<String>>,
}

/// Empty disables the shortcut; anything else must parse as a hotkey.
pub fn valid(shortcut: &str) -> bool {
    let shortcut = shortcut.trim();
    shortcut.is_empty() || shortcut.parse::<Shortcut>().is_ok()
}

/// Reconcile the OS registration with `settings.toggle_shortcut`. Registration
/// failures are stored for Settings instead of failing the settings save.
pub fn sync(app: &AppHandle, state: &AppState) {
    let desired = state
        .settings
        .lock()
        .map(|settings| settings.toggle_shortcut.trim().to_string())
        .unwrap_or_default();
    let current = state
        .shortcut
        .registered
        .lock()
        .ok()
        .and_then(|registered| (*registered).clone());

    if desired.is_empty() {
        if let Some(old) = current
            && let Ok(shortcut) = old.parse::<Shortcut>()
        {
            let _ = app.global_shortcut().unregister(shortcut);
        }
        if let Ok(mut registered) = state.shortcut.registered.lock() {
            *registered = None;
        }
        set_error(state, None);
        return;
    }

    if current.as_deref() == Some(desired.as_str()) {
        set_error(state, None);
        return;
    }

    if let Some(old) = current
        && let Ok(shortcut) = old.parse::<Shortcut>()
    {
        let _ = app.global_shortcut().unregister(shortcut);
    }
    if let Ok(mut registered) = state.shortcut.registered.lock() {
        *registered = None;
    }

    if !valid(&desired) {
        set_error(state, Some("That shortcut isn't recognised.".to_string()));
        return;
    }

    match app.global_shortcut().register(desired.as_str()) {
        Ok(()) => {
            if let Ok(mut registered) = state.shortcut.registered.lock() {
                *registered = Some(desired);
            }
            set_error(state, None);
        }
        Err(_) => {
            set_error(
                state,
                Some(format!(
                    "{desired} is already used by another app, so Chalk can't use it."
                )),
            );
        }
    }
}

fn set_error(state: &AppState, error: Option<String>) {
    if let Ok(mut slot) = state.shortcut.error.lock() {
        *slot = error;
    }
}

pub fn status(state: &AppState) -> Option<String> {
    state
        .shortcut
        .error
        .lock()
        .ok()
        .and_then(|error| (*error).clone())
}

#[cfg(test)]
mod tests {
    use super::valid;

    #[test]
    fn shortcut_validation_accepts_empty_and_parsable_accelerators() {
        assert!(valid(""));
        assert!(valid("   "));
        assert!(valid("Control+Alt+C"));
        assert!(!valid("not a shortcut"));
    }
}
