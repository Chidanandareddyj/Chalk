//! Processing engines (image in-process, FFmpeg out of process).
//! See SPEC.md §9.2, §9.3, Phase 3 & 4.

pub mod commit;
pub mod docx;
pub mod ffmpeg;
pub mod image;
pub mod pdf;

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

/// Plain-English failure for the error card, plus a technical line for the log.
///
/// `title` and `body` are shown on the UI. `technical` is written under
/// `%APPDATA%\Chalk\logs\` and must never appear on a card.
#[derive(Debug, Clone)]
pub struct EngineError {
    pub title: String,
    pub body: String,
    pub technical: String,
}

impl EngineError {
    pub fn new(
        title: impl Into<String>,
        body: impl Into<String>,
        technical: impl Into<String>,
    ) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            technical: technical.into(),
        }
    }
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.title, self.body)
    }
}

impl std::error::Error for EngineError {}

/// Append a timestamped diagnostic line to `%APPDATA%\Chalk\logs\chalk.log`.
pub fn log_technical_error(context: &str, detail: &str) {
    let Some(mut path) = chalk_log_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let ts = chrono_like_timestamp();
    let line = format!("[{ts}] {context}: {detail}\n");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&mut path) {
        let _ = file.write_all(line.as_bytes());
        let _ = file.flush();
    }
}

fn chalk_log_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(appdata)
            .join("Chalk")
            .join("logs")
            .join("chalk.log"),
    )
}

fn chrono_like_timestamp() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Local formatting without an extra chrono dep: YYYY-MM-DD HH:MM:SS-ish UTC.
    let days = secs / 86_400;
    let tod = secs % 86_400;
    let h = tod / 3600;
    let m = (tod % 3600) / 60;
    let s = tod % 60;
    // Civil date from days since epoch (proleptic Gregorian).
    let (y, mo, d) = civil_from_days(days as i64);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02}:{s:02}Z")
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    // Algorithm from Howard Hinnant (public domain).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let y = (y + if m <= 2 { 1 } else { 0 }) as i32;
    (y, m, d)
}

pub(crate) fn display_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

pub(crate) fn cancelled_error(path: &std::path::Path) -> EngineError {
    let name = display_name(path);
    EngineError::new(
        format!("Stopped working on {name}."),
        "You cancelled, so nothing was made.",
        "cancelled by AtomicBool",
    )
}
