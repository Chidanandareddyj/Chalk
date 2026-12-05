//! Setup, single instance, refuse elevated. See SPEC.md §7 and §16.

use std::ffi::c_void;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use tauri::Manager;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, MUTEX_ALL_ACCESS, OpenMutexW, OpenProcessToken,
};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
use windows::core::w;

use crate::job::manager::JobManager;
use crate::overlay::window::Overlay;
use crate::settings::Settings;
use crate::shortcuts::ShortcutState;
use crate::tray;

const MUTEX_NAME: windows::core::PCWSTR = w!("Local\\ChalkSingleInstance");

/// Named mutex held for the life of the process.
pub struct SingleInstanceGuard {
    handle: isize,
}

unsafe impl Send for SingleInstanceGuard {}
unsafe impl Sync for SingleInstanceGuard {}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if self.handle != 0 {
            unsafe {
                let _ = CloseHandle(HANDLE(self.handle as *mut c_void));
            }
        }
    }
}

pub struct AppState {
    _single_instance: SingleInstanceGuard,
    pub(crate) overlay: Mutex<Option<Overlay>>,
    pub jobs: JobManager,
    pub settings: Mutex<Settings>,
    /// Session-only Pause: the puck is hidden until Resume.
    pub paused: AtomicBool,
    /// Global shortcut registration state and user-facing errors.
    pub shortcut: ShortcutState,
}

pub fn run() {
    if is_elevated() {
        show_elevation_error();
        std::process::exit(1);
    }

    let Some(guard) = ensure_single_instance() else {
        // Already running: ask that copy to show its hint card, then leave.
        crate::overlay::window::request_hint_from_running_instance();
        std::process::exit(0);
    };

    let settings = crate::settings::load();
    if let Err(err) = crate::settings::apply_autostart(settings.start_with_windows) {
        eprintln!("chalk: {err}");
    }

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        tray::toggle_hide(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            crate::ipc::cancel_job,
            crate::ipc::open_output,
            crate::ipc::show_in_explorer,
            crate::ipc::copy_output,
            crate::ipc::undo_job,
            crate::ipc::dismiss,
            crate::ipc::try_again,
            crate::ipc::get_current_card,
            crate::ipc::search_more,
            crate::ipc::run_more_action,
            crate::ipc::submit_question,
            crate::ipc::get_settings,
            crate::ipc::pick_corner,
            crate::ipc::set_settings,
            crate::ipc::open_settings_card,
            crate::ipc::set_paused,
            crate::ipc::get_shortcut_status,
        ])
        .setup(move |app| {
            tray::create(app.handle())?;
            let hint_app = app.handle().clone();
            crate::overlay::window::set_puck_click_handler(move || tray::show_hint(&hint_app));
            let menu_app = app.handle().clone();
            crate::overlay::window::set_puck_menu_handler(move || tray::show_puck_menu(&menu_app));

            let jobs = JobManager::new(app.handle().clone(), settings.corner);
            let jobs_for_drop = jobs.clone();
            let overlay = Overlay::create_with_handler(
                settings.corner,
                Some(Arc::new(move |outcome| {
                    jobs_for_drop.enqueue_drop(outcome);
                })),
            )
            .map_err(|err| {
                std::io::Error::other(format!("failed to create puck overlay: {err}"))
            })?;
            jobs.set_puck_hwnd(overlay.puck_hwnd_raw());

            app.manage(AppState {
                _single_instance: guard,
                overlay: Mutex::new(Some(overlay)),
                jobs,
                settings: Mutex::new(settings),
                paused: AtomicBool::new(false),
                shortcut: ShortcutState::default(),
            });

            let state = app.state::<AppState>();
            crate::shortcuts::sync(app.handle(), state.inner());
            crate::tray::apply_puck_visibility(app.handle(), state.inner());
            crate::welcome::maybe_run_welcome(app.handle(), state.inner());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Chalk");

    app.run(|app_handle, event| match event {
        tauri::RunEvent::ExitRequested { api, code, .. } => {
            // No main window. Stay resident until Quit (app.exit sets a code).
            if code.is_none() {
                api.prevent_exit();
            }
        }
        tauri::RunEvent::Exit => {
            if let Some(overlay) = app_handle
                .state::<AppState>()
                .overlay
                .lock()
                .unwrap()
                .take()
            {
                overlay.destroy_all();
            }
        }
        _ => {}
    });
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }

        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(std::ptr::from_mut(&mut elevation).cast::<c_void>()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        let _ = CloseHandle(token);
        ok.is_ok() && elevation.TokenIsElevated != 0
    }
}

/// `None` means another instance already holds the mutex.
pub fn ensure_single_instance() -> Option<SingleInstanceGuard> {
    unsafe {
        if let Ok(existing) = OpenMutexW(MUTEX_ALL_ACCESS, false, MUTEX_NAME) {
            let _ = CloseHandle(existing);
            return None;
        }
        let handle = CreateMutexW(None, true, MUTEX_NAME).ok()?;
        Some(SingleInstanceGuard {
            handle: handle.0 as isize,
        })
    }
}

fn show_elevation_error() {
    unsafe {
        let _ = MessageBoxW(
            None,
            w!("Chalk cannot run as administrator. Explorer will not drop files on it."),
            w!("Chalk"),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::is_elevated;

    #[test]
    fn elevation_check_does_not_panic() {
        let _ = is_elevated();
    }
}
