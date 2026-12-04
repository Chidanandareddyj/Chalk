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
    apply_registration(
        &state.shortcut,
        &desired,
        |acc| {
            app.global_shortcut()
                .register(acc)
                .map_err(|err| err.to_string())
        },
        |old| {
            if let Ok(shortcut) = old.parse::<Shortcut>() {
                let _ = app.global_shortcut().unregister(shortcut);
            }
        },
    );
}

fn apply_registration(
    shortcut_state: &ShortcutState,
    desired: &str,
    register: impl FnOnce(&str) -> Result<(), String>,
    mut unregister: impl FnMut(&str),
) {
    let desired = desired.trim();
    let current = shortcut_state
        .registered
        .lock()
        .ok()
        .and_then(|registered| (*registered).clone());

    if desired.is_empty() {
        if let Some(old) = current {
            unregister(&old);
        }
        if let Ok(mut registered) = shortcut_state.registered.lock() {
            *registered = None;
        }
        set_error(shortcut_state, None);
        return;
    }

    if current.as_deref() == Some(desired) {
        set_error(shortcut_state, None);
        return;
    }

    if let Some(old) = current {
        unregister(&old);
    }
    if let Ok(mut registered) = shortcut_state.registered.lock() {
        *registered = None;
    }

    if !valid(desired) {
        set_error(
            shortcut_state,
            Some("That shortcut isn't recognised.".to_string()),
        );
        return;
    }

    match register(desired) {
        Ok(()) => {
            if let Ok(mut registered) = shortcut_state.registered.lock() {
                *registered = Some(desired.to_string());
            }
            set_error(shortcut_state, None);
        }
        Err(_) => {
            set_error(
                shortcut_state,
                Some(format!(
                    "{desired} is already used by another app, so Chalk can't use it."
                )),
            );
        }
    }
}

fn set_error(shortcut_state: &ShortcutState, error: Option<String>) {
    if let Ok(mut slot) = shortcut_state.error.lock() {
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
    use super::{ShortcutState, apply_registration, valid};

    #[test]
    fn shortcut_validation_accepts_empty_and_parsable_accelerators() {
        assert!(valid(""));
        assert!(valid("   "));
        assert!(valid("Control+Alt+C"));
        assert!(!valid("not a shortcut"));
    }

    #[test]
    fn shortcut_conflict_reports_error_and_clears_previous_registration() {
        let state = ShortcutState::default();
        let mut unregistered = Vec::new();

        // Initial registration succeeds.
        apply_registration(
            &state,
            "Control+Alt+C",
            |_| Ok(()),
            |old| {
                unregistered.push(old.to_string());
            },
        );
        assert_eq!(
            state.registered.lock().unwrap().as_deref(),
            Some("Control+Alt+C")
        );
        assert_eq!(*state.error.lock().unwrap(), None);

        // Switching to a shortcut owned by another app unregisters the old one
        // and exposes a plain-English conflict message for Settings.
        apply_registration(
            &state,
            "Control+Alt+K",
            |_| Err("already registered".into()),
            |old| unregistered.push(old.to_string()),
        );
        assert_eq!(unregistered, vec!["Control+Alt+C".to_string()]);
        assert_eq!(*state.registered.lock().unwrap(), None);
        assert_eq!(
            state.error.lock().unwrap().as_deref(),
            Some("Control+Alt+K is already used by another app, so Chalk can't use it.")
        );

        // Clearing the shortcut disables registration and clears the error.
        apply_registration(
            &state,
            "",
            |_| Ok(()),
            |old| {
                unregistered.push(old.to_string());
            },
        );
        assert_eq!(*state.registered.lock().unwrap(), None);
        assert_eq!(*state.error.lock().unwrap(), None);
    }

    #[test]
    fn invalid_accelerator_sets_error_without_calling_register() {
        let state = ShortcutState::default();
        let mut called = false;
        apply_registration(
            &state,
            "not a shortcut",
            |_| {
                called = true;
                Ok(())
            },
            |_| {},
        );
        assert!(!called);
        assert_eq!(
            state.error.lock().unwrap().as_deref(),
            Some("That shortcut isn't recognised.")
        );
    }
}
