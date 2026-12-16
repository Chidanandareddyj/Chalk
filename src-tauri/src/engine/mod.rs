//! Processing engines (image in-process, FFmpeg out of process).
//! See SPEC.md §9.2, §9.3, Phase 3 & 4.

pub mod commit;
pub mod docx;
pub mod ffmpeg;
pub mod image;
pub mod media;
pub mod ocr;
pub mod pdf;
pub mod rembg;
pub mod run;

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

/// Answers from the small question card (SPEC.md §6.1 Custom size / Resize,
/// §6.3 Password, §6.5 Trim). `Debug` never prints the password.
#[derive(Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobParams {
    pub password: Option<String>,
    pub start_ms: Option<u64>,
    pub end_ms: Option<u64>,
    pub target_bytes: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

impl std::fmt::Debug for JobParams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JobParams")
            .field("password", &self.password.as_ref().map(|_| "***"))
            .field("start_ms", &self.start_ms)
            .field("end_ms", &self.end_ms)
            .field("target_bytes", &self.target_bytes)
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
}

/// `1 MB` / `300 KB` for copy, from bytes (1 KB = 1024 bytes, as the tiles).
pub fn size_label(bytes: u64) -> String {
    const MB: u64 = 1_048_576;
    // Decimal targets such as 1.2 MB round to a whole byte. Only use
    // the decimal label if it rounds back to this exact byte count.
    let tenths = (u128::from(bytes) * 10 + u128::from(MB / 2)) / u128::from(MB);
    if bytes >= MB && (tenths * u128::from(MB) + 5) / 10 == u128::from(bytes) {
        if tenths.is_multiple_of(10) {
            format!("{} MB", tenths / 10)
        } else {
            format!("{}.{} MB", tenths / 10, tenths % 10)
        }
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

/// File-name suffix for a size target: `300 KB` → `-300kb`, `1.5 MB` → `-1.5mb`.
pub fn size_suffix(bytes: u64) -> String {
    format!(
        "-{}",
        size_label(bytes).replace(' ', "").to_ascii_lowercase()
    )
}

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

#[cfg(test)]
mod tests {
    use super::{size_label, size_suffix};

    #[test]
    fn size_labels_use_whole_tenths_of_a_megabyte() {
        assert_eq!(size_label(1_048_576), "1 MB");
        assert_eq!(size_label(2 * 1_048_576), "2 MB");
        assert_eq!(size_label(25 * 1_048_576), "25 MB");
        assert_eq!(size_suffix(1_258_291), "-1.2mb");
        assert_eq!(size_label(1_258_292), "1229 KB");
        assert_eq!(size_label(1_572_864), "1.5 MB");
        assert_eq!(size_label(100 * 1024), "100 KB");
        assert_eq!(size_suffix(300 * 1024), "-300kb");
        assert_eq!(size_suffix(1_572_864), "-1.5mb");
    }
}
