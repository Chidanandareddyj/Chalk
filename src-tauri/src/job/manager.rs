//! Job queue: one image (or future FFmpeg) job at a time. SPEC.md §9.1.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;

use crate::catalog::ActionId;
use crate::engine::EngineError;
use crate::engine::ffmpeg::JobHandle;
use crate::geometry::Corner;
use crate::overlay::paint::PuckState;
use crate::overlay::window::{DropOutcome, post_puck_state};

/// Card surface names matching `src/window.ts`.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    Progress,
    Done,
    Error,
    /// Phase 6 More panel.
    #[allow(dead_code)]
    More,
    /// Settings card (later phase).
    #[allow(dead_code)]
    Settings,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiShowPayload {
    pub surface: Surface,
    pub payload: serde_json::Value,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressPayload {
    pub job_id: String,
    pub title: String,
    pub subtitle: String,
    pub percent: Option<u8>,
    pub elapsed_ms: u64,
    pub n_files: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DonePayload {
    pub job_id: String,
    pub badge: Option<String>,
    pub output_name: String,
    pub source_label: String,
    pub old_size_bytes: u64,
    pub new_size_bytes: u64,
    pub primary_output_path: String,
    pub output_paths: Vec<String>,
    pub n_files: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorPayload {
    pub job_id: String,
    pub title: String,
    pub body: String,
    pub meta: String,
    pub elapsed_ms: u64,
    pub original_path: String,
}

#[derive(Clone)]
struct JobRecord {
    action: ActionId,
    sources: Vec<PathBuf>,
    outputs: Vec<PathBuf>,
}

struct Active {
    id: String,
    action: ActionId,
    sources: Vec<PathBuf>,
    cancel: Arc<crate::engine::image::JobCancellation>,
    /// FFmpeg Job Object handle when a child is running (Phase 4/5).
    handle: Arc<Mutex<Option<JobHandle>>>,
}

#[derive(Default)]
struct ManagerState {
    active: Option<Active>,
    history: HashMap<String, JobRecord>,
    by_primary_output: HashMap<String, Vec<PathBuf>>,
    current_card: Option<UiShowPayload>,
}

impl ManagerState {
    fn record_job(
        &mut self,
        id: String,
        action: ActionId,
        sources: Vec<PathBuf>,
        outputs: Vec<PathBuf>,
    ) {
        self.history.insert(
            id,
            JobRecord {
                action,
                sources,
                outputs,
            },
        );
    }
}

struct Request {
    action: ActionId,
    sources: Vec<PathBuf>,
}

/// Owns the tokio runtime and the job-request channel. `enqueue_drop` is
/// non-blocking so `IDropTarget::Drop` never waits on work.
#[derive(Clone)]
pub struct JobManager {
    app: AppHandle,
    tx: mpsc::UnboundedSender<Request>,
    state: Arc<Mutex<ManagerState>>,
    puck: Arc<AtomicIsize>,
    corner: Corner,
}

impl JobManager {
    pub fn new(app: AppHandle, corner: Corner) -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel::<Request>();
        let state = Arc::new(Mutex::new(ManagerState::default()));
        let puck = Arc::new(AtomicIsize::new(0));

        let worker_state = state.clone();
        let worker_app = app.clone();
        let worker_puck = puck.clone();
        let worker_corner = corner;

        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("job runtime");

        rt.spawn(async move {
            while let Some(req) = rx.recv().await {
                let id = next_job_id();
                let cancel = Arc::new(crate::engine::image::JobCancellation::new());
                let handle = Arc::new(Mutex::new(None));

                if let Ok(mut s) = worker_state.lock() {
                    s.active = Some(Active {
                        id: id.clone(),
                        action: req.action,
                        sources: req.sources.clone(),
                        cancel: cancel.clone(),
                        handle: handle.clone(),
                    });
                }

                execute_image_job(
                    &worker_app,
                    worker_corner,
                    worker_puck.load(Ordering::Relaxed),
                    req.action,
                    req.sources,
                    id.clone(),
                    cancel,
                    worker_state.clone(),
                )
                .await;

                if let Ok(mut s) = worker_state.lock()
                    && s.active.as_ref().is_some_and(|a| a.id == id)
                {
                    s.active = None;
                }
            }
        });

        // Keep the runtime alive for the process lifetime.
        std::mem::forget(rt);

        Self {
            app,
            tx,
            state,
            puck,
            corner,
        }
    }

    pub fn set_puck_hwnd(&self, hwnd: isize) {
        self.puck.store(hwnd, Ordering::Relaxed);
    }

    pub fn enqueue_drop(&self, outcome: DropOutcome) {
        let _ = self.tx.send(Request {
            action: outcome.action,
            sources: outcome.paths,
        });
    }

    pub fn current_card(&self) -> Option<UiShowPayload> {
        self.state.lock().ok()?.current_card.clone()
    }

    pub fn cancel(&self, id: &str) {
        let active = self.state.lock().ok().and_then(|s| {
            s.active
                .as_ref()
                .filter(|a| a.id == id)
                .map(|a| (a.cancel.clone(), a.handle.clone()))
        });
        let Some((cancel, handle)) = active else {
            return;
        };

        // The image engine serializes this request with its final `.part` →
        // output rename. If the job already committed successfully, cancel is
        // no longer accepted and the Done card is allowed to appear.
        let crate::engine::commit::CancelOutcome::Cancelled { leftovers } = cancel.cancel() else {
            return;
        };
        if let Ok(h) = handle.lock()
            && let Some(job) = h.as_ref()
        {
            job.terminate();
        }

        if !leftovers.is_empty() {
            // Cleanup could not remove something this job already saved. Say
            // so on the error card instead of hiding as if nothing was made.
            let (sources, action) = self
                .state
                .lock()
                .ok()
                .and_then(|s| s.active.as_ref().map(|a| (a.sources.clone(), a.action)))
                .unwrap_or((Vec::new(), ActionId::More));
            let first_name = sources.first().map(|p| display_name(p)).unwrap_or_default();
            let left = leftovers
                .first()
                .map(|p| display_name(p))
                .unwrap_or_default();
            let more = if leftovers.len() > 1 {
                format!(" and {} more", leftovers.len() - 1)
            } else {
                String::new()
            };
            let payload = ErrorPayload {
                job_id: id.to_string(),
                title: format!("Stopped working on {first_name}."),
                body: format!(
                    "You cancelled, but {left}{more} was already saved and couldn't be removed."
                ),
                meta: format!("{first_name} is unchanged · {}", short_action(action)),
                elapsed_ms: 0,
                original_path: leftovers[0].to_string_lossy().into_owned(),
            };
            if let Ok(mut s) = self.state.lock() {
                s.record_job(id.to_string(), action, sources, leftovers.clone());
            }
            post_puck_state(self.puck.load(Ordering::Relaxed), PuckState::Error);
            show(
                &self.app,
                &self.state,
                UiShowPayload {
                    surface: Surface::Error,
                    payload: serde_json::to_value(&payload).unwrap_or_default(),
                },
            );
            crate::card_window::show_card(&self.app, self.corner, 350.0, 260.0);
            return;
        }

        if let Ok(mut s) = self.state.lock()
            && s.active.as_ref().is_some_and(|a| a.id == id)
        {
            s.current_card = None;
        }
        let _ = self.app.emit("ui://hide", ());
        crate::card_window::hide_card(&self.app);
        post_puck_state(self.puck.load(Ordering::Relaxed), PuckState::Idle);
    }

    pub fn dismiss(&self, _app: &AppHandle) {
        if let Ok(mut s) = self.state.lock() {
            s.current_card = None;
        }
        let _ = self.app.emit("ui://hide", ());
        crate::card_window::hide_card(&self.app);
        post_puck_state(self.puck.load(Ordering::Relaxed), PuckState::Idle);
    }

    pub fn undo(&self, id: &str, app: &AppHandle) -> Result<(), String> {
        let outputs = self
            .state
            .lock()
            .map_err(|e| e.to_string())?
            .history
            .get(id)
            .ok_or_else(|| "Unknown job".to_string())?
            .outputs
            .clone();
        crate::job::undo::undo_outputs(&outputs)?;
        self.dismiss(app);
        Ok(())
    }

    pub fn try_again(&self, id: &str) -> Result<(), String> {
        let (action, sources) = {
            let s = self.state.lock().map_err(|e| e.to_string())?;
            let r = s.history.get(id).ok_or_else(|| "Unknown job".to_string())?;
            (r.action, r.sources.clone())
        };
        self.tx
            .send(Request { action, sources })
            .map_err(|e| e.to_string())
    }

    pub fn outputs_for(&self, path: &str) -> Vec<PathBuf> {
        self.state
            .lock()
            .ok()
            .and_then(|s| s.by_primary_output.get(path).cloned())
            .unwrap_or_else(|| vec![PathBuf::from(path)])
    }
}

/// Synchronous batch runner for integration tests: `output_plan` +
/// `run_image_action` + size sums, with no live `AppHandle`.
#[allow(dead_code)] // exercised by unit tests; kept public for future harnesses
pub fn run_image_batch_sync(
    action: ActionId,
    sources: &[PathBuf],
    cancel: &crate::engine::image::JobCancellation,
    mut on_progress: impl FnMut(u8, usize),
) -> Result<(Vec<PathBuf>, u64, u64), EngineError> {
    let outputs = crate::catalog::output_plan(action, sources).map_err(|e| {
        EngineError::new(
            "Couldn't plan where to save.",
            "Something went wrong before work began. Nothing was made.",
            e,
        )
    })?;

    let n = sources.len().max(1);
    let mut old_total = 0u64;
    let mut new_total = 0u64;

    for (i, (src, dst)) in sources.iter().zip(outputs.iter()).enumerate() {
        if cancel.is_cancelled() {
            return Err(crate::engine::cancelled_error(src));
        }
        let old = std::fs::metadata(src).map(|m| m.len()).unwrap_or(0);
        old_total += old;

        let new_size = crate::engine::image::run_image_action(action, src, dst, cancel, |pct| {
            if let Some(p) = pct {
                let overall = scale_percent(i, n, p);
                on_progress(overall, i);
            }
        })?;
        new_total += new_size;
        on_progress(scale_percent(i, n, 100), i);
    }

    if !cancel.finish() {
        return Err(crate::engine::cancelled_error(
            sources
                .first()
                .map(PathBuf::as_path)
                .unwrap_or_else(|| Path::new("file")),
        ));
    }

    Ok((outputs, old_total, new_total))
}

fn scale_percent(file_index: usize, n_files: usize, file_pct: u8) -> u8 {
    let n = n_files.max(1) as u32;
    let overall = (file_index as u32 * 100 + u32::from(file_pct)) / n;
    overall.min(100) as u8
}

fn next_job_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{nanos}")
}

fn show(app: &AppHandle, state: &Arc<Mutex<ManagerState>>, payload: UiShowPayload) {
    if let Ok(mut s) = state.lock() {
        s.current_card = Some(payload.clone());
    }
    let _ = app.emit("ui://show", &payload);
}

fn emit_progress(app: &AppHandle, payload: &ProgressPayload) {
    let _ = app.emit("ui://progress", payload);
}

#[allow(clippy::too_many_arguments)]
async fn execute_image_job(
    app: &AppHandle,
    corner: Corner,
    puck: isize,
    action: ActionId,
    sources: Vec<PathBuf>,
    id: String,
    cancel: Arc<crate::engine::image::JobCancellation>,
    state: Arc<Mutex<ManagerState>>,
) {
    if matches!(action, ActionId::More) {
        eprintln!("chalk: More panel is Phase 6 — drop ignored");
        cancel.finish();
        return;
    }

    let outputs = match crate::catalog::output_plan(action, &sources) {
        Ok(v) => v,
        Err(e) => {
            if !cancel.finish() {
                if let Ok(mut s) = state.lock() {
                    s.current_card = None;
                }
                let _ = app.emit("ui://hide", ());
                crate::card_window::hide_card(app);
                post_puck_state(puck, PuckState::Idle);
                return;
            }
            eprintln!("chalk: output_plan failed: {e}");
            let first_name = sources.first().map(|p| display_name(p)).unwrap_or_default();
            let payload = ErrorPayload {
                job_id: id.clone(),
                title: "Couldn't plan where to save.".into(),
                body: "Something went wrong before work began. Nothing was made.".into(),
                meta: format!("{} is unchanged · {}", first_name, short_action(action)),
                elapsed_ms: 0,
                original_path: sources
                    .first()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            };
            if let Ok(mut s) = state.lock() {
                s.record_job(id, action, sources, Vec::new());
            }
            show(
                app,
                &state,
                UiShowPayload {
                    surface: Surface::Error,
                    payload: serde_json::to_value(&payload).unwrap_or_default(),
                },
            );
            crate::card_window::show_card(app, corner, 350.0, 260.0);
            post_puck_state(puck, PuckState::Error);
            return;
        }
    };

    post_puck_state(puck, PuckState::Live);
    let started = Instant::now();
    let n = sources.len();
    let title = progress_title(action).to_string();
    let subtitle = subtitle_for(&sources, &outputs, 0);

    let progress = ProgressPayload {
        job_id: id.clone(),
        title: title.clone(),
        subtitle: subtitle.clone(),
        percent: Some(0),
        elapsed_ms: 0,
        n_files: n,
    };
    show(
        app,
        &state,
        UiShowPayload {
            surface: Surface::Progress,
            payload: serde_json::to_value(&progress).unwrap_or_default(),
        },
    );
    emit_progress(app, &progress);
    crate::card_window::show_card(app, corner, 330.0, 200.0);

    let act = action;
    let srcs = sources.clone();
    let dsts = outputs.clone();
    let c = cancel.clone();
    let app_for_cb = app.clone();
    let id_for_cb = id.clone();
    let title_for_cb = title.clone();
    let started_for_cb = started;
    let n_for_cb = n;

    let result = tokio::task::spawn_blocking(move || {
        let mut last_pct: Option<u8> = None;
        let mut old_total = 0u64;
        let mut new_total = 0u64;

        for (i, (src, dst)) in srcs.iter().zip(dsts.iter()).enumerate() {
            if c.is_cancelled() {
                return Err(crate::engine::cancelled_error(src));
            }

            let old = std::fs::metadata(src).map(|m| m.len()).unwrap_or(0);
            old_total += old;

            let subtitle = format!("{} → {}", display_name(src), display_name(dst));
            let new_size = crate::engine::image::run_image_action(act, src, dst, &c, |pct| {
                let Some(p) = pct else {
                    return;
                };
                let overall = scale_percent(i, n_for_cb, p);
                if last_pct == Some(overall) {
                    return;
                }
                last_pct = Some(overall);
                let payload = ProgressPayload {
                    job_id: id_for_cb.clone(),
                    title: title_for_cb.clone(),
                    subtitle: subtitle.clone(),
                    percent: Some(overall),
                    elapsed_ms: started_for_cb.elapsed().as_millis() as u64,
                    n_files: n_for_cb,
                };
                emit_progress(&app_for_cb, &payload);
            })?;
            new_total += new_size;
        }

        Ok::<_, EngineError>((old_total, new_total))
    })
    .await;

    if !cancel.finish() {
        if let Ok(mut s) = state.lock() {
            s.current_card = None;
        }
        let _ = app.emit("ui://hide", ());
        crate::card_window::hide_card(app);
        post_puck_state(puck, PuckState::Idle);
        return;
    }

    match result {
        Ok(Ok((old_size, new_size))) => {
            let output_paths: Vec<String> = outputs
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            let output_name = if outputs.len() == 1 {
                display_name(&outputs[0])
            } else {
                format!("{} files", outputs.len())
            };
            let source_label = if sources.len() == 1 {
                format!(
                    "Saved next to {}. Original unchanged.",
                    display_name(&sources[0])
                )
            } else {
                format!(
                    "Saved next to {} (+{} more). Originals unchanged.",
                    display_name(&sources[0]),
                    sources.len() - 1
                )
            };
            let primary = outputs
                .first()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();

            let payload = DonePayload {
                job_id: id.clone(),
                badge: badge(action),
                output_name,
                source_label,
                old_size_bytes: old_size,
                new_size_bytes: new_size,
                primary_output_path: primary.clone(),
                output_paths,
                n_files: n,
            };

            if let Ok(mut s) = state.lock() {
                s.record_job(id.clone(), action, sources.clone(), outputs.clone());
                if !primary.is_empty() {
                    s.by_primary_output.insert(primary, outputs);
                }
            }

            post_puck_state(puck, PuckState::Idle);
            show(
                app,
                &state,
                UiShowPayload {
                    surface: Surface::Done,
                    payload: serde_json::to_value(&payload).unwrap_or_default(),
                },
            );
            crate::card_window::show_card(app, corner, 386.0, 250.0);
        }
        Ok(Err(e)) => {
            // Cancelled mid-flight surfaces as EngineError from the engine.
            if cancel.is_cancelled()
                || e.technical.contains("cancelled")
                || e.title.contains("Stopped")
            {
                if let Ok(mut s) = state.lock() {
                    s.current_card = None;
                }
                let _ = app.emit("ui://hide", ());
                crate::card_window::hide_card(app);
                post_puck_state(puck, PuckState::Idle);
                return;
            }

            if let Ok(mut s) = state.lock() {
                s.record_job(id.clone(), action, sources.clone(), Vec::new());
            }
            post_puck_state(puck, PuckState::Error);
            let first_name = sources.first().map(|p| display_name(p)).unwrap_or_default();
            let payload = ErrorPayload {
                job_id: id,
                title: e.title,
                body: e.body,
                meta: format!("{} is unchanged · {}", first_name, short_action(action)),
                elapsed_ms: started.elapsed().as_millis() as u64,
                original_path: sources
                    .first()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            };
            show(
                app,
                &state,
                UiShowPayload {
                    surface: Surface::Error,
                    payload: serde_json::to_value(&payload).unwrap_or_default(),
                },
            );
            crate::card_window::show_card(app, corner, 350.0, 260.0);
        }
        Err(join_err) => {
            eprintln!("chalk: job task join error: {join_err}");
            post_puck_state(puck, PuckState::Idle);
        }
    }
}

fn display_name(p: &Path) -> String {
    p.file_name()
        .map(|v| v.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn subtitle_for(sources: &[PathBuf], outputs: &[PathBuf], index: usize) -> String {
    let src = sources
        .get(index)
        .or_else(|| sources.first())
        .map(|p| display_name(p))
        .unwrap_or_default();
    let dst = outputs
        .get(index)
        .or_else(|| outputs.first())
        .map(|p| display_name(p))
        .unwrap_or_default();
    if sources.len() > 1 && index == 0 {
        format!("{src} → {dst} (+{} more)", sources.len() - 1)
    } else {
        format!("{src} → {dst}")
    }
}

fn progress_title(action: ActionId) -> &'static str {
    match action {
        ActionId::ImageFit100Kb => "Shrinking to fit 100 KB",
        ActionId::ImageFit1Mb => "Shrinking to fit 1 MB",
        ActionId::ImageFit50Kb => "Shrinking to fit 50 KB",
        ActionId::ImageJpg => "Converting to JPG",
        ActionId::ImagePdf => "Converting to PDF",
        ActionId::ImageWebp => "Converting to WebP",
        ActionId::ImageCompress => "Compressing",
        _ => "Working",
    }
}

fn short_action(action: ActionId) -> &'static str {
    match action {
        ActionId::ImageFit100Kb => "Fit under 100 KB",
        ActionId::ImageFit1Mb => "Fit under 1 MB",
        ActionId::ImageFit50Kb => "Fit under 50 KB",
        ActionId::ImageJpg => "Convert to JPG",
        ActionId::ImagePdf => "Convert to PDF",
        ActionId::ImageWebp => "Convert to WebP",
        ActionId::ImageCompress => "Compress",
        _ => "Save",
    }
}

fn badge(action: ActionId) -> Option<String> {
    match action {
        ActionId::ImageFit100Kb => Some("UNDER 100 KB".into()),
        ActionId::ImageFit1Mb => Some("UNDER 1 MB".into()),
        ActionId::ImageFit50Kb => Some("UNDER 50 KB".into()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};
    use std::fs;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "chalk-job-{}-{tag}-{}",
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

    fn write_noisy_png(path: &Path, w: u32, h: u32) {
        let mut img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(w, h);
        for (x, y, px) in img.enumerate_pixels_mut() {
            let r = ((x * 37 + y * 17) % 255) as u8;
            let g = ((x * 13 + y * 53) % 255) as u8;
            let b = ((x * 7 + y * 29) % 255) as u8;
            *px = Rgba([r, g, b, 255]);
        }
        img.save(path).unwrap();
    }

    fn part_path_for(dst: &Path) -> PathBuf {
        let parent = dst.parent().unwrap_or_else(|| Path::new("."));
        let mut name = dst
            .file_name()
            .map(|n| n.to_os_string())
            .unwrap_or_else(|| std::ffi::OsString::from("out"));
        name.push(".part");
        parent.join(name)
    }

    #[test]
    fn payloads_serialize_with_window_camel_case_keys() {
        let progress = serde_json::to_value(ProgressPayload {
            job_id: "j".into(),
            title: "t".into(),
            subtitle: "s".into(),
            percent: Some(1),
            elapsed_ms: 2,
            n_files: 3,
        })
        .unwrap();
        assert_eq!(
            progress
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            [
                "elapsedMs",
                "jobId",
                "nFiles",
                "percent",
                "subtitle",
                "title"
            ]
        );

        let done = serde_json::to_value(DonePayload {
            job_id: "j".into(),
            badge: None,
            output_name: "o".into(),
            source_label: "s".into(),
            old_size_bytes: 1,
            new_size_bytes: 2,
            primary_output_path: "p".into(),
            output_paths: vec!["p".into()],
            n_files: 1,
        })
        .unwrap();
        assert_eq!(
            done.as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            [
                "badge",
                "jobId",
                "nFiles",
                "newSizeBytes",
                "oldSizeBytes",
                "outputName",
                "outputPaths",
                "primaryOutputPath",
                "sourceLabel"
            ]
        );

        let error = serde_json::to_value(ErrorPayload {
            job_id: "j".into(),
            title: "t".into(),
            body: "b".into(),
            meta: "m".into(),
            elapsed_ms: 1,
            original_path: "p".into(),
        })
        .unwrap();
        assert_eq!(
            error
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            [
                "body",
                "elapsedMs",
                "jobId",
                "meta",
                "originalPath",
                "title"
            ]
        );
    }

    #[test]
    fn failed_job_record_keeps_action_and_sources_for_retry() {
        let mut state = ManagerState::default();
        let sources = vec![PathBuf::from("input.png")];
        state.record_job(
            "failed-job".into(),
            ActionId::ImageJpg,
            sources.clone(),
            Vec::new(),
        );
        let retry = state
            .history
            .get("failed-job")
            .expect("failed job is retryable");
        assert_eq!(retry.action, ActionId::ImageJpg);
        assert_eq!(retry.sources, sources);
        assert!(retry.outputs.is_empty());
    }

    #[test]
    fn image_fit_100kb_end_to_end_preserves_original_and_handles_collisions() {
        let dir = temp_dir("fit-e2e");
        let src = dir.join("photo.png");
        write_noisy_png(&src, 1200, 900);
        let before = fs::read(&src).unwrap();
        assert!(
            before.len() > 150_000,
            "fixture PNG should be > 150 KB, got {}",
            before.len()
        );

        let cancel = crate::engine::image::JobCancellation::new();
        let (outputs, _old, new_size) = run_image_batch_sync(
            ActionId::ImageFit100Kb,
            std::slice::from_ref(&src),
            &cancel,
            |_, _| {},
        )
        .unwrap();

        assert_eq!(outputs.len(), 1);
        let out = &outputs[0];
        assert_eq!(
            out.file_name().and_then(|n| n.to_str()),
            Some("photo-100kb.jpg")
        );
        assert!(new_size <= 102_400, "output {new_size} exceeds 100 KB");
        assert!(out.exists());
        assert_eq!(
            fs::read(&src).unwrap(),
            before,
            "original must be unchanged"
        );
        assert!(!part_path_for(out).exists(), ".part must be gone");

        let cancel2 = crate::engine::image::JobCancellation::new();
        let (outputs2, _, new_size2) = run_image_batch_sync(
            ActionId::ImageFit100Kb,
            std::slice::from_ref(&src),
            &cancel2,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(
            outputs2[0].file_name().and_then(|n| n.to_str()),
            Some("photo-100kb-2.jpg")
        );
        assert!(new_size2 <= 102_400);
        assert_eq!(fs::read(&src).unwrap(), before);

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn image_truncated_file_returns_plain_english_error_without_part_file() {
        let dir = temp_dir("trunc");
        let src = dir.join("broken.png");
        let mut bytes = vec![
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, // signature
            0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D', b'R',
        ];
        bytes.extend_from_slice(&[0u8; 8]);
        fs::write(&src, &bytes).unwrap();
        let before = fs::read(&src).unwrap();

        let cancel = crate::engine::image::JobCancellation::new();
        let err = run_image_batch_sync(
            ActionId::ImageJpg,
            std::slice::from_ref(&src),
            &cancel,
            |_, _| {},
        )
        .unwrap_err();

        assert!(err.title.contains("Couldn't read"), "title={}", err.title);
        assert!(
            err.body.contains("damaged") || err.body.contains("incomplete"),
            "body={}",
            err.body
        );
        assert!(err.body.contains("Nothing was made."));

        let planned =
            crate::catalog::output_plan(ActionId::ImageJpg, std::slice::from_ref(&src)).unwrap();
        for p in &planned {
            assert!(!p.exists(), "no output should exist: {}", p.display());
            assert!(!part_path_for(p).exists(), "no .part left");
        }
        assert_eq!(fs::read(&src).unwrap(), before);

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn image_cancel_stops_before_writing_output_and_cleans_part() {
        let dir = temp_dir("cancel");
        let src = dir.join("photo.png");
        write_noisy_png(&src, 800, 600);
        let before = fs::read(&src).unwrap();

        let cancel = crate::engine::image::JobCancellation::new();
        assert!(cancel.cancel().won());
        let err = run_image_batch_sync(
            ActionId::ImageFit100Kb,
            std::slice::from_ref(&src),
            &cancel,
            |_, _| {},
        )
        .unwrap_err();
        assert!(
            err.title.contains("Stopped")
                || err.body.contains("cancelled")
                || err.body.contains("Nothing"),
            "title={} body={}",
            err.title,
            err.body
        );

        let planned =
            crate::catalog::output_plan(ActionId::ImageFit100Kb, std::slice::from_ref(&src))
                .unwrap();
        for p in &planned {
            assert!(!p.exists(), "no output: {}", p.display());
            assert!(!part_path_for(p).exists(), "no .part");
        }
        assert_eq!(fs::read(&src).unwrap(), before);

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn undo_recycles_output_and_keeps_original() {
        if std::env::var_os("CHALK_UNDER_WINE").is_some() {
            eprintln!("skip: Wine has no IFileOperation (E_NOTIMPL)");
            return;
        }
        let dir = temp_dir("undo");
        let src = dir.join("photo.png");
        write_noisy_png(&src, 64, 48);
        let before = fs::read(&src).unwrap();

        let output = dir.join("photo-100kb.jpg");
        fs::write(&output, b"fake-jpeg-bytes").unwrap();
        assert!(output.exists());

        crate::job::undo::undo_outputs(std::slice::from_ref(&output)).unwrap();

        assert!(!output.exists(), "output should be recycled");
        assert_eq!(fs::read(&src).unwrap(), before, "original untouched");

        fs::remove_dir_all(&dir).unwrap();
    }
}
