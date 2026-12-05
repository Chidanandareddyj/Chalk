//! Persistent settings and the per-user Start with Windows value.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::geometry::Corner;
use crate::ux_timing::GLOBAL_SHORTCUT;

const APP_DIR: &str = "Chalk";
const SETTINGS_FILE: &str = "settings.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub corner: Corner,
    pub start_with_windows: bool,
    /// True once the welcome sequence has run at least once.
    pub first_run_done: bool,
    /// Whether the puck auto-hides into the screen edge when idle.
    pub auto_hide_idle: bool,
    /// Whether the puck is hidden (tucked into the edge).
    pub hide_puck: bool,
    /// The global shortcut that toggles the puck shown/hidden.
    pub toggle_shortcut: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            corner: Corner::BottomRight,
            start_with_windows: true,
            first_run_done: false,
            auto_hide_idle: true,
            hide_puck: false,
            toggle_shortcut: GLOBAL_SHORTCUT.to_string(),
        }
    }
}

pub fn load() -> Settings {
    settings_path()
        .ok()
        .map(|path| load_from(&path))
        .unwrap_or_default()
}

pub fn save(settings: &Settings) -> Result<(), String> {
    let path = settings_path()?;
    save_to(&path, settings)
}

fn settings_path() -> Result<PathBuf, String> {
    let app_data = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "Windows did not provide an AppData folder.".to_string())?;
    Ok(app_data.join(APP_DIR).join(SETTINGS_FILE))
}

fn load_from(path: &Path) -> Settings {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_to(path: &Path, settings: &Settings) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "Couldn't find the settings folder.".to_string())?;
    fs::create_dir_all(parent).map_err(|_| "Couldn't create the settings folder.".to_string())?;
    let bytes = serde_json::to_vec_pretty(settings)
        .map_err(|_| "Couldn't prepare the settings file.".to_string())?;
    fs::write(path, bytes).map_err(|_| "Couldn't save the settings file.".to_string())
}

/// Add or remove Chalk's own value under HKCU\...\Run. This never requests
/// elevation and never writes to the machine-wide registry.
pub fn apply_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
        use windows::Win32::System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
            RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW,
        };
        use windows::core::{PCWSTR, w};

        const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        const VALUE_NAME: PCWSTR = w!("Chalk");

        unsafe {
            let mut key = HKEY::default();
            if enabled {
                // A dev/`--debug` binary lives under `target\debug\…`; it
                // must never claim the autostart slot. Only an installed
                // release build writes the Run entry (pointing at itself).
                if cfg!(debug_assertions) {
                    return Ok(());
                }
                let status = RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    RUN_KEY,
                    None,
                    PCWSTR::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_SET_VALUE,
                    None,
                    &mut key,
                    None,
                );
                if status != ERROR_SUCCESS {
                    return Err(format!(
                        "Couldn't enable Start with Windows (Windows error {}).",
                        status.0
                    ));
                }

                let exe = std::env::current_exe()
                    .map_err(|_| "Couldn't find the Chalk application file.".to_string())?;
                let command = quoted_exe(&exe);
                let wide: Vec<u16> = command.encode_utf16().chain(Some(0)).collect();
                let data = std::slice::from_raw_parts(
                    wide.as_ptr().cast::<u8>(),
                    wide.len() * std::mem::size_of::<u16>(),
                );
                let status = RegSetValueExW(key, VALUE_NAME, None, REG_SZ, Some(data));
                let _ = RegCloseKey(key);
                if status != ERROR_SUCCESS {
                    return Err(format!(
                        "Couldn't enable Start with Windows (Windows error {}).",
                        status.0
                    ));
                }
                Ok(())
            } else {
                let status =
                    RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, KEY_SET_VALUE, &mut key);
                if status == ERROR_FILE_NOT_FOUND {
                    return Ok(());
                }
                if status != ERROR_SUCCESS {
                    return Err(format!(
                        "Couldn't update Start with Windows (Windows error {}).",
                        status.0
                    ));
                }
                let status = RegDeleteValueW(key, VALUE_NAME);
                let _ = RegCloseKey(key);
                if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
                    Ok(())
                } else {
                    Err(format!(
                        "Couldn't turn off Start with Windows (Windows error {}).",
                        status.0
                    ))
                }
            }
        }
    }

    #[cfg(not(windows))]
    {
        let _ = enabled;
        Err("Start with Windows is only available on Windows.".into())
    }
}

#[cfg(windows)]
fn quoted_exe(path: &Path) -> String {
    format!("\"{}\"", path.display())
}

#[cfg(test)]
mod tests {
    use super::{Settings, load_from, save_to};
    use crate::geometry::Corner;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_settings_path() -> std::path::PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir()
            .join(format!("chalk-settings-{}-{stamp}", std::process::id()))
            .join("settings.json")
    }

    #[test]
    fn settings_round_trip_uses_spec_schema() {
        let path = temp_settings_path();
        let value = Settings {
            corner: Corner::TopLeft,
            start_with_windows: false,
            ..Settings::default()
        };
        save_to(&path, &value).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("\"corner\": \"top_left\""));
        assert!(saved.contains("\"start_with_windows\": false"));
        assert_eq!(load_from(&path), value);
        let parent = path.parent().unwrap();
        std::fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn missing_or_invalid_settings_use_the_spec_default() {
        assert_eq!(load_from(&temp_settings_path()), Settings::default());
        let path = temp_settings_path();
        let parent = path.parent().unwrap();
        std::fs::create_dir_all(parent).unwrap();
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(load_from(&path), Settings::default());
        std::fs::remove_dir_all(parent).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn autostart_command_quotes_paths_with_spaces() {
        assert_eq!(
            super::quoted_exe(std::path::Path::new(r"C:\Program Files\Chalk\chalk.exe")),
            r#""C:\Program Files\Chalk\chalk.exe""#
        );
    }
    #[test]
    fn default_settings_have_first_run_and_hide_puck_flags() {
        let s = Settings::default();
        assert!(!s.first_run_done);
        assert!(s.auto_hide_idle);
        assert!(!s.hide_puck);
        assert_eq!(s.toggle_shortcut, "Control+Alt+C");
    }
}
