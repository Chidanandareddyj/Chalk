//! Atomic output commit and cancellation shared by every engine.
//! SPEC.md §6.7 (write `.part`, rename into place, never overwrite) and §9.1.
//!
//! Every engine writes to a fresh `.part` file in the output folder and then
//! calls [`JobCancellation::commit_part_file`]. The commit moves the part into
//! place without replacing an existing file and remembers the committed file's
//! identity (volume + file index on Windows). Cancel runs under the same lock,
//! so a job either commits or is cancelled, never both. When cancel wins after
//! some outputs were already committed (multi-file jobs), only files that still
//! have the recorded identity are removed, so a file someone else put at that
//! path in the meantime is never deleted.

use super::{EngineError, cancelled_error, display_name, log_technical_error};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JobPhase {
    Running,
    Cancelled,
    Completed,
}

/// Stable identity of a file on disk, independent of its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileIdentity {
    volume: u64,
    index: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct Committed {
    pub path: PathBuf,
    pub identity: Option<FileIdentity>,
}

struct JobControlState {
    phase: JobPhase,
    committed: Vec<Committed>,
}

/// Result of a Cancel request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CancelOutcome {
    /// The job already finished (success or error). Nothing changed.
    TooLate,
    /// Cancel won. `leftovers` lists committed outputs that could not be
    /// removed; the card should say so instead of silently hiding.
    Cancelled { leftovers: Vec<PathBuf> },
}

impl CancelOutcome {
    pub fn won(&self) -> bool {
        matches!(self, CancelOutcome::Cancelled { .. })
    }
}

/// Coordinates cancellation with atomic output commits. The fast atomic flag is
/// polled during work; the mutex makes the final rename and cancellation
/// request mutually exclusive.
pub struct JobCancellation {
    cancelled: AtomicBool,
    state: Mutex<JobControlState>,
}

impl JobCancellation {
    pub fn new() -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            state: Mutex::new(JobControlState {
                phase: JobPhase::Running,
                committed: Vec::new(),
            }),
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    /// Cancel the job if it is still running. Outputs this job already
    /// committed are removed, but only while they still are the exact files
    /// this job wrote.
    pub fn cancel(&self) -> CancelOutcome {
        let committed = {
            let Ok(mut state) = self.state.lock() else {
                return CancelOutcome::TooLate;
            };
            if state.phase != JobPhase::Running {
                return CancelOutcome::TooLate;
            }
            state.phase = JobPhase::Cancelled;
            self.cancelled.store(true, Ordering::Relaxed);
            std::mem::take(&mut state.committed)
        };

        let mut leftovers = Vec::new();
        for output in committed {
            match remove_if_same_file(&output.path, output.identity) {
                Ok(()) => {}
                Err(error) => {
                    log_technical_error(
                        "commit::cancel_cleanup",
                        &format!("{}: {error}", output.path.display()),
                    );
                    if output.path.exists() {
                        leftovers.push(output.path);
                    }
                }
            }
        }
        CancelOutcome::Cancelled { leftovers }
    }

    /// Marks a finished success or error as terminal. If cancellation already
    /// won, returns false so the manager can keep the card hidden.
    pub fn finish(&self) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        match state.phase {
            JobPhase::Running => {
                state.phase = JobPhase::Completed;
                true
            }
            JobPhase::Completed => true,
            JobPhase::Cancelled => false,
        }
    }

    /// Preserve the original file IDs for Undo, even if a path is reused later.
    pub(crate) fn committed_outputs(&self) -> Vec<Committed> {
        self.state
            .lock()
            .map(|s| s.committed.clone())
            .unwrap_or_default()
    }

    /// Outputs committed so far, in commit order.
    pub fn committed_paths(&self) -> Vec<PathBuf> {
        self.state
            .lock()
            .map(|s| s.committed.iter().map(|c| c.path.clone()).collect())
            .unwrap_or_default()
    }

    /// Move a finished `.part` into place without replacing anything and
    /// record it as this job's output. Fails when the job was cancelled.
    pub fn commit_part_file(&self, part: &Path, dst: &Path) -> Result<u64, String> {
        let mut state = self.state.lock().map_err(|e| e.to_string())?;
        if state.phase != JobPhase::Running {
            return Err("job was cancelled or already completed".into());
        }

        move_part_no_replace(part, dst)?;
        let metadata = match fs::metadata(dst) {
            Ok(metadata) => metadata,
            Err(error) => {
                // We just created `dst`; nobody else can own it yet.
                if let Err(cleanup_error) = fs::remove_file(dst) {
                    log_technical_error("commit::metadata_cleanup", &cleanup_error.to_string());
                }
                return Err(error.to_string());
            }
        };
        state.committed.push(Committed {
            path: dst.to_path_buf(),
            identity: file_identity(dst),
        });
        Ok(metadata.len())
    }
}

impl Default for JobCancellation {
    fn default() -> Self {
        Self::new()
    }
}

/// Write `bytes` as a brand-new file at `dst`: fresh `.part`, fsync, cancel
/// check, then [`JobCancellation::commit_part_file`]. Never touches `src`
/// (used only for error copy) and never replaces anything at `dst`.
pub fn write_new_file(
    src: &Path,
    dst: &Path,
    bytes: &[u8],
    ctl: &JobCancellation,
) -> Result<u64, EngineError> {
    if ctl.is_cancelled() {
        return Err(cancelled_error(src));
    }
    let part = fresh_part_path(dst);
    let written = (|| -> Result<(), String> {
        let file = File::create_new(&part).map_err(|e| e.to_string())?;
        let mut writer = BufWriter::new(file);
        writer.write_all(bytes).map_err(|e| e.to_string())?;
        writer.flush().map_err(|e| e.to_string())?;
        writer.get_ref().sync_all().map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Err(e) = written {
        let _ = fs::remove_file(&part);
        log_technical_error("commit::write_new_file", &e);
        return Err(save_failed(dst, e));
    }
    commit_or_cleanup(src, &part, dst, ctl)
}

/// Commit an already-written `.part`, removing it on failure.
pub fn commit_or_cleanup(
    src: &Path,
    part: &Path,
    dst: &Path,
    ctl: &JobCancellation,
) -> Result<u64, EngineError> {
    if ctl.is_cancelled() {
        let _ = fs::remove_file(part);
        return Err(cancelled_error(src));
    }
    ctl.commit_part_file(part, dst).map_err(|e| {
        let _ = fs::remove_file(part);
        if ctl.is_cancelled() {
            return cancelled_error(src);
        }
        log_technical_error("commit::commit", &e);
        save_failed(dst, e)
    })
}

/// The standard "couldn't save" error for `dst`.
pub fn save_failed(dst: &Path, technical: impl Into<String>) -> EngineError {
    EngineError::new(
        format!("Couldn't write {}", display_name(dst)),
        "Something went wrong while saving the new file. Nothing was made.",
        technical,
    )
}

/// The conventional `.part` name for `dst` (`photo-100kb.jpg.part`).
pub fn part_path_for(dst: &Path) -> PathBuf {
    let parent = dst.parent().unwrap_or_else(|| Path::new("."));
    let mut name = dst
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| std::ffi::OsString::from("out"));
    name.push(".part");
    parent.join(name)
}

/// A `.part` path next to `dst` that does not exist yet, so writing it can
/// never clobber a file that is not ours. Normally the conventional name;
/// `name.2.part`, `name.3.part`, … only if that is taken.
pub fn fresh_part_path(dst: &Path) -> PathBuf {
    let first = part_path_for(dst);
    if !first.exists() {
        return first;
    }
    let parent = dst.parent().unwrap_or_else(|| Path::new("."));
    let base = dst
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "out".into());
    for n in 2..10_000u32 {
        let candidate = parent.join(format!("{base}.{n}.part"));
        if !candidate.exists() {
            return candidate;
        }
    }
    first
}

/// Identity of the file at `path`, if it can be read.
pub fn file_identity(path: &Path) -> Option<FileIdentity> {
    imp::file_identity(path)
}

/// Remove `path` only if it is still the file with `identity`. A missing file
/// counts as removed. Without a recorded identity nothing is removed.
pub fn remove_if_same_file(path: &Path, identity: Option<FileIdentity>) -> Result<(), String> {
    let Some(identity) = identity else {
        return if path.exists() {
            Err("no recorded identity; left in place".into())
        } else {
            Ok(())
        };
    };
    imp::remove_if_same_file(path, identity)
}

fn move_part_no_replace(part: &Path, dst: &Path) -> Result<(), String> {
    imp::move_part_no_replace(part, dst)
}

#[cfg(windows)]
mod imp {
    use super::FileIdentity;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CreateFileW, DELETE, FILE_ATTRIBUTE_NORMAL,
        FILE_DISPOSITION_INFO, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, FileDispositionInfo, GetFileInformationByHandle, MoveFileW,
        OPEN_EXISTING, SetFileInformationByHandle,
    };
    use windows::core::PCWSTR;

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain(Some(0)).collect()
    }

    struct Handle(HANDLE);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    fn open(path: &Path, access: u32) -> Result<Handle, String> {
        let w = wide(path);
        let handle = unsafe {
            CreateFileW(
                PCWSTR(w.as_ptr()),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT,
                None,
            )
        }
        .map_err(|e| e.to_string())?;
        Ok(Handle(handle))
    }

    fn identity_of(handle: &Handle) -> Result<FileIdentity, String> {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        unsafe { GetFileInformationByHandle(handle.0, &mut info) }.map_err(|e| e.to_string())?;
        Ok(FileIdentity {
            volume: u64::from(info.dwVolumeSerialNumber),
            index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        })
    }

    pub fn file_identity(path: &Path) -> Option<FileIdentity> {
        let handle = open(path, GENERIC_READ.0).ok()?;
        identity_of(&handle).ok()
    }

    pub fn remove_if_same_file(path: &Path, identity: FileIdentity) -> Result<(), String> {
        if !path.exists() {
            return Ok(());
        }
        // Open once, check identity and mark for deletion through the same
        // handle, so a swap between the check and the delete is impossible.
        let handle = open(path, DELETE.0 | GENERIC_READ.0)?;
        if identity_of(&handle)? != identity {
            return Err("a different file now has this name; left in place".into());
        }
        let info = FILE_DISPOSITION_INFO { DeleteFile: true };
        unsafe {
            SetFileInformationByHandle(
                handle.0,
                FileDispositionInfo,
                &info as *const _ as *const _,
                std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        }
        .map_err(|e| e.to_string())
    }

    pub fn move_part_no_replace(part: &Path, dst: &Path) -> Result<(), String> {
        let part_wide = wide(part);
        let dst_wide = wide(dst);
        // MoveFileW never replaces an existing destination.
        unsafe { MoveFileW(PCWSTR(part_wide.as_ptr()), PCWSTR(dst_wide.as_ptr())) }
            .map_err(|e| e.to_string())
    }
}

#[cfg(not(windows))]
mod imp {
    use super::FileIdentity;
    use std::fs;
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

    pub fn file_identity(path: &Path) -> Option<FileIdentity> {
        let m = fs::symlink_metadata(path).ok()?;
        Some(FileIdentity {
            volume: m.dev(),
            index: m.ino(),
        })
    }

    pub fn remove_if_same_file(path: &Path, identity: FileIdentity) -> Result<(), String> {
        match file_identity(path) {
            None => Ok(()),
            Some(found) if found == identity => fs::remove_file(path).map_err(|e| e.to_string()),
            Some(_) => Err("a different file now has this name; left in place".into()),
        }
    }

    pub fn move_part_no_replace(part: &Path, dst: &Path) -> Result<(), String> {
        // Hard-link creation is atomic and fails if `dst` already exists. The
        // product targets Windows; this keeps the same semantics for tests.
        fs::hard_link(part, dst).map_err(|e| e.to_string())?;
        if let Err(e) = fs::remove_file(part) {
            // Undo the link so a failed commit never leaves a destination.
            let _ = fs::remove_file(dst);
            return Err(e.to_string());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "chalk-commit-{}-{tag}-{}",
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
    fn commit_never_replaces_an_existing_destination() {
        let dir = temp_dir("noreplace");
        let dst = dir.join("photo-100kb.jpg");
        fs::write(&dst, b"user file").unwrap();
        let part = fresh_part_path(&dst);
        fs::write(&part, b"ours").unwrap();

        let ctl = JobCancellation::new();
        assert!(ctl.commit_part_file(&part, &dst).is_err());
        assert_eq!(fs::read(&dst).unwrap(), b"user file");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cancel_removes_committed_outputs_that_are_still_ours() {
        let dir = temp_dir("cancel-ours");
        let dst = dir.join("resume-page-1.png");
        let part = fresh_part_path(&dst);
        fs::write(&part, b"page").unwrap();

        let ctl = JobCancellation::new();
        ctl.commit_part_file(&part, &dst).unwrap();
        assert_eq!(ctl.committed_paths(), vec![dst.clone()]);
        assert_eq!(
            ctl.cancel(),
            CancelOutcome::Cancelled {
                leftovers: Vec::new()
            }
        );
        assert!(!dst.exists());
        assert!(!ctl.finish(), "a cancelled job never finishes");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cancel_leaves_a_replaced_destination_alone_and_reports_it() {
        let dir = temp_dir("cancel-replaced");
        let dst = dir.join("intro-10mb.mp4");
        let part = fresh_part_path(&dst);
        fs::write(&part, b"ours").unwrap();

        let ctl = JobCancellation::new();
        ctl.commit_part_file(&part, &dst).unwrap();

        // Someone replaces our output with their own file (created first, so
        // it cannot reuse our file's inode/index).
        let theirs = dir.join("theirs.tmp");
        fs::write(&theirs, b"someone else's file").unwrap();
        fs::rename(&theirs, &dst).unwrap();

        match ctl.cancel() {
            CancelOutcome::Cancelled { leftovers } => assert_eq!(leftovers, vec![dst.clone()]),
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(fs::read(&dst).unwrap(), b"someone else's file");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cancel_after_finish_is_too_late() {
        let ctl = JobCancellation::new();
        assert!(ctl.finish());
        assert_eq!(ctl.cancel(), CancelOutcome::TooLate);
    }

    #[test]
    fn fresh_part_path_skips_existing_part_files() {
        let dir = temp_dir("fresh-part");
        let dst = dir.join("talk.m4a");
        assert_eq!(fresh_part_path(&dst), dir.join("talk.m4a.part"));
        fs::write(dir.join("talk.m4a.part"), b"not ours").unwrap();
        assert_eq!(fresh_part_path(&dst), dir.join("talk.m4a.2.part"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
