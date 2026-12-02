//! FFmpeg / ffprobe sidecar with Win32 Job Object cancel. SPEC.md §9.2.

use super::commit::JobCancellation;
use super::{EngineError, cancelled_error, display_name, log_technical_error};
use serde_json::Value;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// Shared Job Object handle: Cancel calls [`JobHandle::terminate`] from another thread.
#[derive(Clone)]
pub struct JobHandle {
    inner: Arc<JobInner>,
}

struct JobInner {
    handle: HANDLE,
}

// HANDLE is a pointer-sized value; TerminateJobObject is safe across threads.
unsafe impl Send for JobInner {}
unsafe impl Sync for JobInner {}

impl JobHandle {
    fn create() -> Result<Self, EngineError> {
        unsafe {
            let handle = CreateJobObjectW(None, None).map_err(|e| {
                EngineError::new(
                    "Couldn't start the converter.",
                    "Something went wrong before work began. Nothing was made.",
                    format!("CreateJobObjectW: {e}"),
                )
            })?;

            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of_val(&info) as u32,
            )
            .map_err(|e| {
                let _ = CloseHandle(handle);
                EngineError::new(
                    "Couldn't start the converter.",
                    "Something went wrong before work began. Nothing was made.",
                    format!("SetInformationJobObject: {e}"),
                )
            })?;

            Ok(Self {
                inner: Arc::new(JobInner { handle }),
            })
        }
    }

    fn assign(&self, process: HANDLE) -> Result<(), EngineError> {
        unsafe {
            AssignProcessToJobObject(self.inner.handle, process).map_err(|e| {
                EngineError::new(
                    "Couldn't start the converter.",
                    "Something went wrong before work began. Nothing was made.",
                    format!("AssignProcessToJobObject: {e}"),
                )
            })
        }
    }

    /// Kill every process in the job (Cancel).
    pub fn terminate(&self) {
        unsafe {
            let _ = TerminateJobObject(self.inner.handle, 1);
        }
    }
}

impl Drop for JobInner {
    fn drop(&mut self) {
        unsafe {
            // With KILL_ON_JOB_CLOSE, closing the last handle kills remaining children.
            let _ = CloseHandle(self.handle);
        }
    }
}

impl std::fmt::Debug for JobHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JobHandle")
            .field("handle", &self.inner.handle.0)
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct ProbeInfo {
    pub duration_ms: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub size_bytes: u64,
}

/// Locate `ffmpeg` / `ffprobe` next to the exe, with `src-tauri/binaries/` fallback for tests.
pub fn ffmpeg_path() -> Result<PathBuf, EngineError> {
    find_sidecar("ffmpeg")
}

pub fn ffprobe_path() -> Result<PathBuf, EngineError> {
    find_sidecar("ffprobe")
}

fn find_sidecar(stem: &str) -> Result<PathBuf, EngineError> {
    let candidates = sidecar_candidates(stem);
    for path in &candidates {
        if path.is_file() {
            return Ok(path.clone());
        }
    }
    Err(EngineError::new(
        "Couldn't find the converter.",
        "A required tool is missing from this install. Nothing was made.",
        format!("sidecar '{stem}' not found; tried {candidates:?}"),
    ))
}

fn sidecar_candidates(stem: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let named = format!("{stem}-x86_64-pc-windows-msvc.exe");
    let plain = format!("{stem}.exe");

    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        out.push(dir.join(&named));
        out.push(dir.join(&plain));
    }

    // cargo test / cargo run from the crate: binaries/ beside Cargo.toml
    let manifest_bin = Path::new(env!("CARGO_MANIFEST_DIR")).join("binaries");
    out.push(manifest_bin.join(&named));
    out.push(manifest_bin.join(&plain));

    out
}

/// Probe media with ffprobe (JSON). Maps truncated / unreadable files to plain English.
pub fn probe(path: &Path) -> Result<ProbeInfo, EngineError> {
    let name = display_name(path);
    let ffprobe = ffprobe_path()?;
    let size_bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0);

    let output = Command::new(&ffprobe)
        .creation_flags(CREATE_NO_WINDOW.0)
        .args([
            OsStr::new("-v"),
            OsStr::new("error"),
            OsStr::new("-print_format"),
            OsStr::new("json"),
            OsStr::new("-show_format"),
            OsStr::new("-show_streams"),
            path.as_os_str(),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| {
            log_technical_error("ffprobe/spawn", &e.to_string());
            EngineError::new(
                format!("Couldn't read {name}"),
                "The file could not be opened. Nothing was made.",
                e.to_string(),
            )
        })?;

    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if !output.status.success() {
        log_technical_error("ffprobe/exit", &stderr);
        return Err(map_media_read_error(&name, true, &stderr));
    }

    let json: Value = serde_json::from_slice(&output.stdout).map_err(|e| {
        log_technical_error("ffprobe/json", &format!("{e}; stderr={stderr}"));
        map_media_read_error(&name, true, &format!("invalid ffprobe json: {e}"))
    })?;

    if looks_truncated(&stderr) {
        log_technical_error("ffprobe/truncated", &stderr);
        return Err(map_media_read_error(&name, true, &stderr));
    }

    let duration_ms = json
        .pointer("/format/duration")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<f64>().ok())
        .map(|secs| (secs * 1000.0).round() as u64);

    let size_bytes = json
        .pointer("/format/size")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(size_bytes);

    let mut width = None;
    let mut height = None;
    let mut video_codec = None;
    let mut audio_codec = None;

    if let Some(streams) = json.get("streams").and_then(|s| s.as_array()) {
        for stream in streams {
            let codec_type = stream.get("codec_type").and_then(|v| v.as_str());
            let codec_name = stream
                .get("codec_name")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            match codec_type {
                Some("video") if video_codec.is_none() => {
                    video_codec = codec_name;
                    width = stream
                        .get("width")
                        .and_then(|v| v.as_u64())
                        .map(|n| n as u32);
                    height = stream
                        .get("height")
                        .and_then(|v| v.as_u64())
                        .map(|n| n as u32);
                }
                Some("audio") if audio_codec.is_none() => {
                    audio_codec = codec_name;
                }
                _ => {}
            }
        }
    }

    Ok(ProbeInfo {
        duration_ms,
        width,
        height,
        video_codec,
        audio_codec,
        size_bytes,
    })
}

/// Run ffmpeg writing to `part_path`, then move it to `final_path` on success.
///
/// Injects `-nostdin` and `-progress pipe:1`. Assigns the child to a Job Object and
/// hands a [`JobHandle`] to `on_job_handle` so Cancel can kill it from another thread.
///
/// `part_path` must be a fresh name from [`super::commit::fresh_part_path`]
/// and the args must name the muxer with `-f`, because `.part` has no
/// extension ffmpeg can guess from. The final move goes through
/// [`JobCancellation::commit_part_file`]: it never replaces an existing file at
/// `final_path` and is serialized with Cancel. Nothing at `final_path` is ever
/// deleted here. Returns the size of the new file.
#[allow(clippy::too_many_arguments)]
pub fn run_ffmpeg<F, R>(
    args: &[OsString],
    src_for_err: &Path,
    part_path: &Path,
    final_path: &Path,
    total_duration_ms: Option<u64>,
    cancel: &JobCancellation,
    on_job_handle: R,
    mut on_progress: F,
) -> Result<u64, EngineError>
where
    F: FnMut(Option<u8>),
    R: FnOnce(JobHandle),
{
    run_ffmpeg_to_part(
        args,
        src_for_err,
        part_path,
        final_path,
        total_duration_ms,
        cancel,
        on_job_handle,
        &mut on_progress,
    )?;
    let size = super::commit::commit_or_cleanup(src_for_err, part_path, final_path, cancel)?;
    on_progress(Some(100));
    Ok(size)
}

/// Like [`run_ffmpeg`] but stops once ffmpeg wrote `part_path` successfully;
/// the caller checks it (for example a size target) and commits or removes it.
#[allow(clippy::too_many_arguments)]
pub fn run_ffmpeg_to_part<R>(
    args: &[OsString],
    src_for_err: &Path,
    part_path: &Path,
    final_path: &Path,
    total_duration_ms: Option<u64>,
    cancel: &JobCancellation,
    on_job_handle: R,
    on_progress: &mut dyn FnMut(Option<u8>),
) -> Result<(), EngineError>
where
    R: FnOnce(JobHandle),
{
    let name = display_name(src_for_err);
    if cancel.is_cancelled() {
        return Err(cancelled_error(src_for_err));
    }

    let ffmpeg = ffmpeg_path()?;
    let job = JobHandle::create()?;
    // Caller keeps a clone for Cancel; we keep one for local cancel checks.
    on_job_handle(job.clone());

    if part_path.exists() {
        // Never let `-y` overwrite a file we did not create.
        return Err(EngineError::new(
            format!("Couldn't write {}", display_name(final_path)),
            "Something went wrong while saving the new file. Nothing was made.",
            format!("part path already exists: {}", part_path.display()),
        ));
    }

    let mut cmd = Command::new(&ffmpeg);
    cmd.creation_flags(CREATE_NO_WINDOW.0)
        .arg("-nostdin")
        .arg("-progress")
        .arg("pipe:1")
        .arg("-y")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| {
        cleanup_part(part_path);
        log_technical_error("ffmpeg/spawn", &e.to_string());
        EngineError::new(
            format!("Couldn't read {name}"),
            "The converter could not be started. Nothing was made.",
            e.to_string(),
        )
    })?;

    let process = HANDLE(child.as_raw_handle() as *mut _);
    if let Err(e) = job.assign(process) {
        let _ = child.kill();
        let _ = child.wait();
        cleanup_part(part_path);
        return Err(e);
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let (tx, rx) = mpsc::channel::<Option<u64>>();
    if let Some(stdout) = stdout {
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                if let Some(ms) = parse_out_time_ms(&line) {
                    let _ = tx.send(Some(ms));
                }
            }
            let _ = tx.send(None);
        });
    }

    let stderr_handle = stderr.map(|s| {
        std::thread::spawn(move || {
            let mut buf = String::new();
            let mut reader = BufReader::new(s);
            let _ = reader.read_to_string(&mut buf);
            buf
        })
    });

    let mut last_pct: Option<u8> = None;
    let status = loop {
        if cancel.is_cancelled() {
            job.terminate();
            let _ = child.wait();
            cleanup_part(part_path);
            return Err(cancelled_error(src_for_err));
        }

        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(Some(out_ms)) => {
                if let Some(total) = total_duration_ms.filter(|t| *t > 0) {
                    let pct = ((out_ms.min(total) as f64 / total as f64) * 100.0).round() as u8;
                    let pct = pct.min(99);
                    if last_pct != Some(pct) {
                        last_pct = Some(pct);
                        on_progress(Some(pct));
                    }
                } else {
                    on_progress(None);
                }
            }
            Ok(None) | Err(RecvTimeoutError::Disconnected) => {
                break child.wait().map_err(|e| {
                    cleanup_part(part_path);
                    log_technical_error("ffmpeg/wait", &e.to_string());
                    EngineError::new(
                        format!("Couldn't read {name}"),
                        "The converter stopped unexpectedly. Nothing was made.",
                        e.to_string(),
                    )
                })?;
            }
            Err(RecvTimeoutError::Timeout) => {
                if let Some(st) = child.try_wait().map_err(|e| {
                    cleanup_part(part_path);
                    log_technical_error("ffmpeg/try_wait", &e.to_string());
                    EngineError::new(
                        format!("Couldn't read {name}"),
                        "The converter stopped unexpectedly. Nothing was made.",
                        e.to_string(),
                    )
                })? {
                    break st;
                }
            }
        }
    };

    let stderr_text = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    if cancel.is_cancelled() {
        cleanup_part(part_path);
        return Err(cancelled_error(src_for_err));
    }

    if !status.success() {
        cleanup_part(part_path);
        log_technical_error("ffmpeg/exit", &stderr_text);
        return Err(map_media_read_error(&name, true, &stderr_text));
    }

    // Atomic finish: part -> final
    if !part_path.is_file() {
        cleanup_part(part_path);
        log_technical_error(
            "ffmpeg/missing_part",
            &format!("expected part at {}", part_path.display()),
        );
        return Err(EngineError::new(
            format!("Couldn't make a file from {name}"),
            "The converter finished but no new file was written. Nothing was made.",
            "part file missing after success exit",
        ));
    }

    // Ensure the part is durable before rename.
    if let Ok(file) = File::open(part_path) {
        let _ = file.sync_all();
    }

    let _ = final_path;
    Ok(())
}

pub(crate) fn cleanup_part(part: &Path) {
    let _ = fs::remove_file(part);
}

fn parse_out_time_ms(line: &str) -> Option<u64> {
    let line = line.trim();
    if let Some(v) = line.strip_prefix("out_time_us=") {
        return v.parse::<u64>().ok().map(|us| us / 1000);
    }
    if let Some(v) = line.strip_prefix("out_time_ms=") {
        // Historically misnamed: many builds report microseconds here.
        let n = v.parse::<u64>().ok()?;
        return Some(if n > 86_400_000 { n / 1000 } else { n });
    }
    if let Some(v) = line.strip_prefix("out_time=") {
        return parse_hms_to_ms(v);
    }
    None
}

fn parse_hms_to_ms(v: &str) -> Option<u64> {
    // HH:MM:SS.microseconds
    let mut parts = v.split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let s: f64 = parts.next()?.parse().ok()?;
    Some(((h * 3600.0 + m * 60.0 + s) * 1000.0).round() as u64)
}

fn looks_truncated(stderr: &str) -> bool {
    let s = stderr.to_ascii_lowercase();
    s.contains("invalid data")
        || s.contains("end of file")
        || s.contains("partial file")
        || s.contains("truncat")
        || s.contains("moov atom not found")
        || s.contains("failed to read")
        || s.contains("error reading")
        || s.contains("could not find codec")
        || s.contains("invalid argument")
}

fn map_media_read_error(name: &str, is_video_like: bool, technical: &str) -> EngineError {
    let body = if is_video_like {
        "The video stops partway through, so it may be damaged or still downloading. Nothing was made."
    } else {
        "The file stops partway through, so it may be damaged or incomplete. Nothing was made."
    };
    EngineError::new(format!("Couldn't read {name}"), body, technical.to_string())
}

/// Create a Job Object and assign an already-spawned process (test helper / advanced use).
pub fn assign_child_to_new_job(child: &std::process::Child) -> Result<JobHandle, EngineError> {
    let job = JobHandle::create()?;
    let process = HANDLE(child.as_raw_handle() as *mut _);
    job.assign(process)?;
    Ok(job)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "chalk-ffmpeg-{}-{tag}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn job_object_terminate_kills_child_quickly() {
        let dir = temp_dir("job-cancel");
        let part = dir.join("out.part");
        fs::write(&part, b"partial").unwrap();

        // Long-running child with no window.
        let mut child = Command::new("ping")
            .creation_flags(CREATE_NO_WINDOW.0)
            .args(["-t", "127.0.0.1"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn ping");

        let job = assign_child_to_new_job(&child).expect("job");
        let started = std::time::Instant::now();
        job.terminate();
        let status = child.wait().expect("wait");
        let elapsed = started.elapsed();

        assert!(
            elapsed < Duration::from_secs(5),
            "child should die quickly after TerminateJobObject, took {elapsed:?}"
        );
        assert!(!status.success() || elapsed < Duration::from_secs(5));

        // Simulate cancel cleanup of the .part file.
        cleanup_part(&part);
        assert!(!part.exists(), ".part must be removed on cancel");

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn truncated_mp4_probe_or_run_errors_cleanly() {
        let Ok(ffmpeg) = ffmpeg_path() else {
            eprintln!("skip: ffmpeg sidecar not found");
            return;
        };
        let Ok(_) = ffprobe_path() else {
            eprintln!("skip: ffprobe sidecar not found");
            return;
        };
        let _ = ffmpeg;

        let dir = temp_dir("trunc-mp4");
        let src = dir.join("intro.mp4");
        // Minimal / truncated ISO BMFF-looking bytes.
        let mut bytes = b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom".to_vec();
        bytes.extend_from_slice(&[0u8; 32]);
        fs::write(&src, &bytes).unwrap();

        let final_path = dir.join("intro-mp4.mp4");
        let part = crate::engine::commit::fresh_part_path(&final_path);
        let cancel = JobCancellation::new();

        // probe should fail with plain English
        let probe_err = probe(&src);
        if let Err(e) = &probe_err {
            assert!(e.title.contains("Couldn't read"), "probe title={}", e.title);
            assert!(
                e.body.contains("Nothing was made."),
                "probe body={}",
                e.body
            );
        }

        let args = vec![
            OsString::from("-i"),
            src.as_os_str().to_os_string(),
            OsString::from("-c"),
            OsString::from("copy"),
            OsString::from("-f"),
            OsString::from("mp4"),
            part.as_os_str().to_os_string(),
        ];

        let handle_slot: Arc<Mutex<Option<JobHandle>>> = Arc::new(Mutex::new(None));
        let handle_slot2 = handle_slot.clone();
        let run_err = run_ffmpeg(
            &args,
            &src,
            &part,
            &final_path,
            None,
            &cancel,
            move |h| {
                *handle_slot2.lock().unwrap() = Some(h);
            },
            |_| {},
        );

        assert!(run_err.is_err(), "expected failure on truncated mp4");
        let e = run_err.unwrap_err();
        assert!(e.title.contains("Couldn't read"), "run title={}", e.title);
        assert!(
            e.body.contains("damaged")
                || e.body.contains("downloading")
                || e.body.contains("Nothing was made."),
            "run body={}",
            e.body
        );
        assert!(!part.exists(), ".part must not remain");
        assert!(!final_path.exists());

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sidecar_discovery_finds_binaries_folder() {
        let path = ffmpeg_path().expect("ffmpeg in src-tauri/binaries");
        assert!(path.is_file(), "{}", path.display());
        let path = ffprobe_path().expect("ffprobe in src-tauri/binaries");
        assert!(path.is_file(), "{}", path.display());
    }
}
