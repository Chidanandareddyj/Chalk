//! Job queue: one conversion at a time. SPEC.md §9.1.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;

use crate::catalog::{ActionId, FileKind};
use crate::engine::commit::{Committed, JobCancellation};
use crate::engine::ffmpeg::JobHandle;
use crate::engine::{EngineError, JobParams};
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
    More,
    /// Small question before a job (password, trim, custom size, resize).
    Ask,
    Settings,
    /// Small idle card from a tray or puck click: "Drop a file on the puck".
    Hint,
    /// First-run / "Show me how" card next to the puck.
    Welcome,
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
    id: String,
    action: ActionId,
    sources: Vec<PathBuf>,
    outputs: Vec<Committed>,
}

struct Active {
    id: String,
    action: ActionId,
    sources: Vec<PathBuf>,
    cancel: Arc<JobCancellation>,
    /// FFmpeg Job Object handle while a child is running.
    handle: Arc<Mutex<Option<JobHandle>>>,
}

#[derive(Default)]
struct ManagerState {
    active: Option<Active>,
    // Only the current result has Undo/Retry controls. Don't retain a
    // session-long history of the user's filenames.
    last_job: Option<JobRecord>,
    current_card: Option<UiShowPayload>,
    /// Files waiting on the More panel or a question card.
    pending: Option<Pending>,
    /// Latest progress while a temporary panel is covering the conversion.
    progress: Option<UiShowPayload>,
}

struct Pending {
    sources: Vec<PathBuf>,
    action: ActionId,
    facts: AskFacts,
}

impl ManagerState {
    fn update_progress(&mut self, progress: &ProgressPayload) -> bool {
        let Some(snapshot) = self.progress.as_mut() else {
            return false;
        };
        if snapshot.payload["jobId"] != progress.job_id {
            return false;
        }
        snapshot.payload = serde_json::to_value(progress).unwrap_or_default();
        if let Some(card) = self.current_card.as_mut()
            && card.surface == Surface::Progress
        {
            card.payload = snapshot.payload.clone();
            return true;
        }
        false
    }

    fn record_job(
        &mut self,
        id: String,
        action: ActionId,
        sources: Vec<PathBuf>,
        outputs: Vec<Committed>,
    ) {
        self.last_job = Some(JobRecord {
            id,
            action,
            sources,
            outputs,
        });
    }

    fn job(&self, id: &str) -> Result<&JobRecord, String> {
        self.last_job
            .as_ref()
            .filter(|job| job.id == id)
            .ok_or_else(|| "This job is no longer available.".to_string())
    }
}

/// Conversion jobs share one worker so they execute in order.
enum JobRequest {
    Run {
        action: ActionId,
        sources: Vec<PathBuf>,
        params: JobParams,
    },
}

/// Opening More or a question card is independent of the conversion queue.
enum CardRequest {
    More {
        sources: Vec<PathBuf>,
    },
    Ask {
        action: ActionId,
        sources: Vec<PathBuf>,
        in_more: bool,
    },
}

/// Owns the tokio runtime and the job-request channel. `enqueue_drop` is
/// non-blocking so `IDropTarget::Drop` never waits on work.
#[derive(Clone)]
pub struct JobManager {
    app: AppHandle,
    tx: mpsc::UnboundedSender<JobRequest>,
    card_tx: mpsc::UnboundedSender<CardRequest>,
    state: Arc<Mutex<ManagerState>>,
    puck: Arc<AtomicIsize>,
    corner: Arc<Mutex<Corner>>,
}

impl JobManager {
    pub fn new(app: AppHandle, corner: Corner) -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel::<JobRequest>();
        let (card_tx, mut card_rx) = mpsc::unbounded_channel::<CardRequest>();
        let state = Arc::new(Mutex::new(ManagerState::default()));
        let puck = Arc::new(AtomicIsize::new(0));

        let worker_state = state.clone();
        let worker_app = app.clone();
        let worker_puck = puck.clone();
        let shared_corner = Arc::new(Mutex::new(corner));
        let worker_corner = shared_corner.clone();

        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("job runtime");

        rt.spawn(async move {
            while let Some(req) = rx.recv().await {
                let puck = worker_puck.load(Ordering::Relaxed);
                let corner = load_corner(&worker_corner);
                match req {
                    JobRequest::Run {
                        action,
                        sources,
                        params,
                    } => {
                        let id = next_job_id();
                        let cancel = Arc::new(JobCancellation::new());
                        let handle = Arc::new(Mutex::new(None));
                        if let Ok(mut s) = worker_state.lock() {
                            s.pending = None;
                            s.active = Some(Active {
                                id: id.clone(),
                                action,
                                sources: sources.clone(),
                                cancel: cancel.clone(),
                                handle: handle.clone(),
                            });
                        }
                        execute_job(
                            &worker_app,
                            corner,
                            puck,
                            Job {
                                id: id.clone(),
                                action,
                                sources,
                                params,
                                cancel,
                                handle,
                            },
                            worker_state.clone(),
                        )
                        .await;
                        if let Ok(mut s) = worker_state.lock()
                            && s.active.as_ref().is_some_and(|a| a.id == id)
                        {
                            s.active = None;
                        }
                    }
                }
            }
        });

        // Card requests use a separate task. A conversion may occupy the job
        // worker for minutes, but More and question cards still open now.
        let card_state = state.clone();
        let card_app = app.clone();
        let card_puck = puck.clone();
        let card_corner = shared_corner.clone();
        rt.spawn(async move {
            while let Some(req) = card_rx.recv().await {
                let puck = card_puck.load(Ordering::Relaxed);
                match req {
                    CardRequest::More { sources } => {
                        show_more(&card_app, load_corner(&card_corner), &card_state, sources);
                    }
                    CardRequest::Ask {
                        action,
                        sources,
                        in_more,
                    } => {
                        let probe_src = sources.clone();
                        let facts =
                            tokio::task::spawn_blocking(move || ask_facts(action, &probe_src))
                                .await
                                .unwrap_or_default();
                        let payload = ask_payload(action, &sources, &facts, in_more);
                        if let Ok(mut s) = card_state.lock() {
                            s.pending = Some(Pending {
                                sources,
                                action,
                                facts,
                            });
                        }
                        post_puck_state(puck, PuckState::Idle);
                        show(
                            &card_app,
                            &card_state,
                            UiShowPayload {
                                surface: Surface::Ask,
                                payload: serde_json::to_value(&payload).unwrap_or_default(),
                            },
                        );
                        if !in_more {
                            crate::card_window::show_card(
                                &card_app,
                                load_corner(&card_corner),
                                ASK_W,
                                ASK_H,
                            );
                        }
                        crate::card_window::focus_card(&card_app);
                    }
                }
            }
        });

        // Keep the runtime alive for the process lifetime.
        std::mem::forget(rt);

        Self {
            app,
            tx,
            card_tx,
            state,
            puck,
            corner: shared_corner,
        }
    }

    pub fn set_puck_hwnd(&self, hwnd: isize) {
        self.puck.store(hwnd, Ordering::Relaxed);
    }

    pub fn set_corner(&self, corner: Corner) {
        if let Ok(mut current) = self.corner.lock() {
            *current = corner;
        }
    }

    fn current_corner(&self) -> Corner {
        load_corner(&self.corner)
    }

    /// Show the idle hint card above the puck. Never replaces a card that
    /// belongs to a job (progress, question, More, done, error): those keep
    /// the card window and the click is ignored. An open Settings card just
    /// gets keyboard focus back.
    pub fn open_hint(&self, paused: bool) {
        let current = self
            .state
            .lock()
            .ok()
            .and_then(|s| s.current_card.as_ref().map(|c| c.surface));
        match hint_decision(current) {
            HintDecision::Show => {}
            HintDecision::FocusExisting => {
                crate::card_window::focus_card(&self.app);
                return;
            }
            HintDecision::Ignore => return,
        }
        show(
            &self.app,
            &self.state,
            UiShowPayload {
                surface: Surface::Hint,
                payload: serde_json::json!({ "paused": paused }),
            },
        );
        crate::card_window::show_card(&self.app, self.current_corner(), HINT_W, HINT_H);
        crate::card_window::focus_card(&self.app);
    }

    /// Show the welcome card. It may replace idle/settings cards, but never a
    /// card that belongs to a job or an open question/More panel.
    pub fn open_welcome(&self, paused: bool) {
        let current = self
            .state
            .lock()
            .ok()
            .and_then(|s| s.current_card.as_ref().map(|c| c.surface));
        if welcome_decision(current) == HintDecision::Ignore {
            return;
        }
        show(
            &self.app,
            &self.state,
            UiShowPayload {
                surface: Surface::Welcome,
                payload: serde_json::json!({ "paused": paused, "welcome": true }),
            },
        );
        crate::card_window::show_card(&self.app, self.current_corner(), WELCOME_W, WELCOME_H);
        crate::card_window::focus_card(&self.app);
    }

    /// Hide the card only when it is a transient hint/welcome card (used by
    /// Pause / Resume so the card does not say the wrong thing).
    pub fn close_hint(&self) {
        let is_transient = self
            .state
            .lock()
            .ok()
            .and_then(|s| s.current_card.as_ref().map(|c| c.surface))
            .is_some_and(|surface| matches!(surface, Surface::Hint | Surface::Welcome));
        if is_transient {
            self.dismiss(&self.app);
        }
    }

    pub fn open_settings(&self, settings: crate::settings::Settings) {
        show(
            &self.app,
            &self.state,
            UiShowPayload {
                surface: Surface::Settings,
                payload: serde_json::to_value(settings).unwrap_or_default(),
            },
        );
        crate::card_window::show_card(&self.app, self.current_corner(), SETTINGS_W, SETTINGS_H);
        crate::card_window::focus_card(&self.app);
    }

    /// Called from `IDropTarget::Drop`: only queues, never blocks.
    pub fn enqueue_drop(&self, outcome: DropOutcome) {
        let sources = outcome.paths;
        if outcome.action == ActionId::More {
            let _ = self.card_tx.send(CardRequest::More { sources });
        } else if crate::catalog::needs_question(outcome.action) {
            let _ = self.card_tx.send(CardRequest::Ask {
                action: outcome.action,
                sources,
                in_more: false,
            });
        } else {
            let _ = self.tx.send(JobRequest::Run {
                action: outcome.action,
                sources,
                params: JobParams::default(),
            });
        }
    }

    pub fn current_card(&self) -> Option<UiShowPayload> {
        self.state.lock().ok()?.current_card.clone()
    }

    fn pending_sources(&self, action: ActionId) -> Result<(Vec<PathBuf>, AskFacts), String> {
        let state = self.state.lock().map_err(|e| e.to_string())?;
        let pending = state
            .pending
            .as_ref()
            .filter(|p| p.action == action)
            .ok_or_else(|| "Drop a file on the puck first.".to_string())?;
        Ok((pending.sources.clone(), pending.facts.clone()))
    }

    /// A chip or result row was picked in More.
    pub fn run_more_action(&self, action: ActionId) -> Result<(), String> {
        let (sources, _) = self.pending_sources(ActionId::More)?;
        let kind = crate::catalog::kind_of(&sources).ok_or("Unknown file type")?;
        let listed = crate::catalog::more(kind, &sources)
            .groups
            .iter()
            .any(|g| g.rows.iter().any(|r| r.id == action));
        if !listed {
            return Err("That action isn't available for these files.".into());
        }
        if crate::catalog::needs_question(action) {
            self.card_tx
                .send(CardRequest::Ask {
                    action,
                    sources,
                    in_more: true,
                })
                .map_err(|e| e.to_string())
        } else {
            self.tx
                .send(JobRequest::Run {
                    action,
                    sources,
                    params: JobParams::default(),
                })
                .map_err(|e| e.to_string())?;
            self.restore_progress();
            Ok(())
        }
    }

    /// The question card was answered. Bad answers come back as a short
    /// message the card shows under the field; nothing is queued.
    pub fn submit_question(&self, action: ActionId, params: JobParams) -> Result<(), String> {
        if !crate::catalog::needs_question(action) {
            return Err("That action doesn't ask anything.".into());
        }
        // Reuse the duration/dimensions already read off the UI thread.
        let (sources, facts) = self.pending_sources(action)?;
        let params = validate_answer(action, &params, &facts)?;
        self.tx
            .send(JobRequest::Run {
                action,
                sources,
                params,
            })
            .map_err(|e| e.to_string())?;
        self.restore_progress();
        Ok(())
    }

    pub fn cancel(&self, id: &str) {
        let active = self.state.lock().ok().and_then(|s| {
            s.active
                .as_ref()
                .filter(|a| a.id == id)
                .map(|a| {
                    (
                        a.cancel.clone(),
                        a.handle.clone(),
                        a.sources.clone(),
                        a.action,
                    )
                })
        });
        let Some((cancel, handle, sources, action)) = active else {
            return;
        };

        // Serialized with each `.part` → output commit. If the job already
        // finished, cancel is no longer accepted and Done is allowed to show.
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
                s.record_job(id.to_string(), action, sources, Vec::new());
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
            crate::card_window::show_card(&self.app, self.current_corner(), 350.0, 260.0);
            return;
        }

        if let Ok(mut s) = self.state.lock() {
            if s.progress.as_ref().is_none_or(|p| p.payload["jobId"] != id) {
                return;
            }
            s.progress = None;
            if !matches!(
                s.current_card.as_ref().map(|c| c.surface),
                Some(Surface::Progress)
            ) {
                return;
            }
            s.current_card = None;
        }
        let _ = self.app.emit("ui://hide", ());
        crate::card_window::hide_card(&self.app);
        post_puck_state(self.puck.load(Ordering::Relaxed), PuckState::Idle);
    }

    /// Return to a running job when the user exits a panel or queues another conversion.
    fn restore_progress(&self) -> bool {
        let progress = self.state.lock().ok().and_then(|mut s| {
            let surface = s.current_card.as_ref()?.surface;
            if !matches!(surface, Surface::Ask | Surface::More | Surface::Settings) {
                return None;
            }
            let progress = s.progress.clone()?;
            s.pending = None;
            s.current_card = Some(progress.clone());
            Some(progress)
        });
        if let Some(progress) = progress {
            let _ = self.app.emit("ui://show", &progress);
            crate::card_window::show_card(&self.app, self.current_corner(), 330.0, 200.0);
            return true;
        }
        false
    }

    pub fn dismiss(&self, _app: &AppHandle) {
        if self.restore_progress() {
            return;
        }
        if let Ok(mut s) = self.state.lock() {
            if s.progress.is_some() {
                return;
            }
            s.pending = None;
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
            .job(id)?
            .outputs
            .clone();
        crate::job::undo::undo_outputs(&outputs)?;
        self.dismiss(app);
        Ok(())
    }

    /// Re-run a failed job. Actions with a question ask again, so a
    /// password is never kept after its job.
    pub fn try_again(&self, id: &str) -> Result<(), String> {
        let (action, sources) = {
            let s = self.state.lock().map_err(|e| e.to_string())?;
            let r = s.job(id)?;
            (r.action, r.sources.clone())
        };
        if crate::catalog::needs_question(action) {
            self.card_tx
                .send(CardRequest::Ask {
                    action,
                    sources,
                    in_more: false,
                })
                .map_err(|e| e.to_string())
        } else {
            self.tx
                .send(JobRequest::Run {
                    action,
                    sources,
                    params: JobParams::default(),
                })
                .map_err(|e| e.to_string())
        }
    }

    pub fn outputs_for(&self, primary: &str) -> Vec<PathBuf> {
        self.state
            .lock()
            .ok()
            .and_then(|s| {
                let job = s.last_job.as_ref()?;
                let outputs = &job.outputs;
                (outputs.first()?.path.to_string_lossy() == primary)
                    .then(|| outputs.iter().map(|output| output.path.clone()).collect())
            })
            .unwrap_or_else(|| vec![PathBuf::from(primary)])
    }

    /// True while a conversion job is running (used by Quit confirmation).
    pub fn has_running_job(&self) -> bool {
        self.state
            .lock()
            .map(|s| s.active.is_some())
            .unwrap_or(false)
    }

    /// Cancel any active job and kill any running FFmpeg sidecar before process exit.
    pub fn terminate_active_sidecars(&self) {
        let active = self.state.lock().ok().and_then(|s| {
            s.active
                .as_ref()
                .map(|active| (active.cancel.clone(), active.handle.clone()))
        });
        if let Some((cancel, handle)) = active {
            let _ = cancel.cancel();
            if let Ok(guard) = handle.lock()
                && let Some(job) = guard.as_ref()
            {
                job.terminate();
            }
        }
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

fn load_corner(corner: &Arc<Mutex<Corner>>) -> Corner {
    corner.lock().map(|value| *value).unwrap_or_default()
}

#[derive(Debug, PartialEq, Eq)]
enum HintDecision {
    Show,
    FocusExisting,
    Ignore,
}

/// What a tray or puck click does given the card that is up right now.
fn hint_decision(current: Option<Surface>) -> HintDecision {
    match current {
        None | Some(Surface::Hint) | Some(Surface::Welcome) => HintDecision::Show,
        Some(Surface::Settings) => HintDecision::FocusExisting,
        Some(_) => HintDecision::Ignore,
    }
}

/// Welcome may replace an idle/settings card, but not job-owned surfaces.
fn welcome_decision(current: Option<Surface>) -> HintDecision {
    match current {
        None | Some(Surface::Hint) | Some(Surface::Welcome) | Some(Surface::Settings) => {
            HintDecision::Show
        }
        Some(_) => HintDecision::Ignore,
    }
}

fn show(app: &AppHandle, state: &Arc<Mutex<ManagerState>>, payload: UiShowPayload) {
    if let Ok(mut s) = state.lock() {
        if !matches!(payload.surface, Surface::Ask | Surface::More) {
            s.pending = None;
        }
        match payload.surface {
            Surface::Progress => s.progress = Some(payload.clone()),
            Surface::Done | Surface::Error => s.progress = None,
            _ => {}
        }
        s.current_card = Some(payload.clone());
    }
    let _ = app.emit("ui://show", &payload);
}

fn emit_progress(app: &AppHandle, payload: &ProgressPayload) {
    let _ = app.emit("ui://progress", payload);
}

/// Card sizes in DIP (the window adds its own shadow pad).
const ASK_W: f32 = 340.0;
const ASK_H: f32 = 292.0;
const MORE_W: f32 = 440.0;
const HINT_W: f32 = 300.0;
const HINT_H: f32 = 124.0;
const WELCOME_W: f32 = 320.0;
const WELCOME_H: f32 = 168.0;
const SETTINGS_W: f32 = 560.0;
const SETTINGS_H: f32 = 736.0;

struct Job {
    id: String,
    action: ActionId,
    sources: Vec<PathBuf>,
    params: JobParams,
    cancel: Arc<JobCancellation>,
    handle: Arc<Mutex<Option<JobHandle>>>,
}

#[allow(clippy::too_many_arguments)]
fn show_error(
    app: &AppHandle,
    corner: Corner,
    puck: isize,
    state: &Arc<Mutex<ManagerState>>,
    id: String,
    action: ActionId,
    sources: Vec<PathBuf>,
    e: EngineError,
    elapsed_ms: u64,
) {
    if let Ok(mut s) = state.lock() {
        s.record_job(id.clone(), action, sources.clone(), Vec::new());
    }
    post_puck_state(puck, PuckState::Error);
    let first_name = sources.first().map(|p| display_name(p)).unwrap_or_default();
    let unchanged = if sources.len() > 1 {
        format!("{first_name} and the others are unchanged")
    } else {
        format!("{first_name} is unchanged")
    };
    let payload = ErrorPayload {
        job_id: id,
        title: e.title,
        body: e.body,
        meta: format!("{unchanged} · {}", short_action(action)),
        elapsed_ms,
        original_path: sources
            .first()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
    };
    show(
        app,
        state,
        UiShowPayload {
            surface: Surface::Error,
            payload: serde_json::to_value(&payload).unwrap_or_default(),
        },
    );
    crate::card_window::show_card(app, corner, 350.0, 260.0);
}

async fn execute_job(
    app: &AppHandle,
    corner: Corner,
    puck: isize,
    job: Job,
    state: Arc<Mutex<ManagerState>>,
) {
    let Job {
        id,
        action,
        sources,
        params,
        cancel,
        handle,
    } = job;

    if action == ActionId::More {
        cancel.finish();
        show_more(app, corner, &state, sources);
        return;
    }

    let planned = match crate::catalog::output_plan_with(action, &sources, &params) {
        Ok(v) => v,
        Err(e) => {
            if !cancel.finish() {
                return;
            }
            crate::engine::log_technical_error("job::output_plan", &e);
            let err = EngineError::new(
                "Couldn't plan where to save.",
                "Something went wrong before work began. Nothing was made.",
                e,
            );
            show_error(app, corner, puck, &state, id, action, sources, err, 0);
            return;
        }
    };

    post_puck_state(puck, PuckState::Live);
    let started = Instant::now();
    let n = sources.len();
    let title = progress_title(action, &params);

    let progress = ProgressPayload {
        job_id: id.clone(),
        title: title.clone(),
        subtitle: subtitle_for(&sources, &planned, 0),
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
    crate::card_window::show_card(app, corner, 330.0, 200.0);

    let srcs = sources.clone();
    let plan = planned.clone();
    // The answer only travels into the engine; history never keeps it.
    let job_params = params.clone();
    let c = cancel.clone();
    let app_for_cb = app.clone();
    let state_for_cb = state.clone();
    let id_for_cb = id.clone();

    let result = tokio::task::spawn_blocking(move || {
        let print_app = app_for_cb.clone();
        let print =
            move |html: &Path, pdf: &Path| crate::webprint::html_to_pdf(&print_app, html, pdf);
        let job_ctl = c.clone();
        let on_handle = move |job: JobHandle| {
            if job_ctl.is_cancelled() {
                job.terminate();
            }
            if let Ok(mut h) = handle.lock() {
                *h = Some(job);
            }
        };
        let mut last: Option<(usize, Option<u8>)> = None;
        let mut on_progress = |i: usize, pct: Option<u8>| {
            if last == Some((i, pct)) {
                return;
            }
            last = Some((i, pct));
            let payload = ProgressPayload {
                job_id: id_for_cb.clone(),
                title: title.clone(),
                subtitle: subtitle_for(&srcs, &plan, i),
                percent: pct,
                elapsed_ms: started.elapsed().as_millis() as u64,
                n_files: n,
            };
            // A lazy WebView can miss early updates. Keep its startup snapshot
            // current, without stealing focus from a newer card or job.
            let visible = state_for_cb
                .lock()
                .is_ok_and(|mut state| state.update_progress(&payload));
            if visible {
                emit_progress(&app_for_cb, &payload);
            }
        };
        crate::engine::run::run_job(
            action,
            &srcs,
            &plan,
            &job_params,
            &c,
            &on_handle,
            &mut on_progress,
            &print,
        )
    })
    .await;

    if !cancel.finish() {
        // cancel() owns the final UI, including any cleanup warning.
        return;
    }

    let elapsed_ms = started.elapsed().as_millis() as u64;
    match result {
        Ok(Ok(out)) => {
            let payload = done_payload(&id, action, &params, &sources, &out);
            let outputs = cancel.committed_outputs();
            if let Ok(mut s) = state.lock() {
                s.record_job(id.clone(), action, sources, outputs);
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
            if cancel.is_cancelled() {
                return;
            }
            show_error(
                app, corner, puck, &state, id, action, sources, e, elapsed_ms,
            );
        }
        Err(join_err) => {
            crate::engine::log_technical_error("job::join", &join_err.to_string());
            let err = EngineError::new(
                "Something went wrong.",
                "The job stopped unexpectedly. Nothing was changed.",
                join_err.to_string(),
            );
            show_error(
                app, corner, puck, &state, id, action, sources, err, elapsed_ms,
            );
        }
    }
}

fn is_per_page(action: ActionId) -> bool {
    matches!(
        action,
        ActionId::PdfJpg | ActionId::PdfPng | ActionId::PdfSplit | ActionId::DocxPng
    )
}

fn done_payload(
    id: &str,
    action: ActionId,
    params: &JobParams,
    sources: &[PathBuf],
    out: &crate::engine::run::JobOutput,
) -> DonePayload {
    let outputs = &out.outputs;
    let output_name = match outputs.len() {
        1 => display_name(&outputs[0]),
        k if is_per_page(action) && sources.len() == 1 => format!("{k} pages"),
        k => format!("{k} files"),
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
    DonePayload {
        job_id: id.to_string(),
        badge: badge(action, params),
        output_name,
        source_label,
        old_size_bytes: out.old_total,
        new_size_bytes: out.new_total,
        primary_output_path: outputs
            .first()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
        output_paths: outputs
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
        n_files: outputs.len(),
    }
}

// --- More panel -------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoreRowPayload {
    pub id: ActionId,
    pub label: String,
    pub tag: String,
    pub mono: bool,
    pub asks: bool,
    pub desc: String,
    pub keywords: &'static str,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoreGroupPayload {
    pub title: String,
    pub rows: Vec<MoreRowPayload>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MorePayload {
    pub title: String,
    pub meta: String,
    pub total: usize,
    pub hint: String,
    pub groups: Vec<MoreGroupPayload>,
}

fn kind_word(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Image => "images",
        FileKind::Video => "videos",
        FileKind::Pdf => "PDFs",
        FileKind::Docx => "documents",
        FileKind::Audio => "audio files",
    }
}

fn more_hint(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Image => "Not it? Try “ico”, “webp” or “kb”.",
        FileKind::Video => "Not it? Try “mov”, “mp3” or “mb”.",
        FileKind::Pdf => "Not it? Try “png”, “split” or “lock”.",
        FileKind::Docx => "Not it? Try “html”, “png” or “zip”.",
        FileKind::Audio => "Not it? Try “wav”, “trim” or “volume”.",
    }
}

pub fn more_payload(kind: FileKind, sources: &[PathBuf]) -> MorePayload {
    let cat = crate::catalog::more(kind, sources);
    let total_bytes: u64 = sources
        .iter()
        .map(|s| std::fs::metadata(s).map(|m| m.len()).unwrap_or(0))
        .sum();
    let (title, meta) = if sources.len() == 1 {
        let ext = sources[0]
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_uppercase())
            .unwrap_or_default();
        (
            format!("What should {} become?", display_name(&sources[0])),
            format!("{ext} · {}", human_size(total_bytes)),
        )
    } else {
        (
            format!(
                "What should these {} {} become?",
                sources.len(),
                kind_word(kind)
            ),
            format!("{} files · {}", sources.len(), human_size(total_bytes)),
        )
    };
    MorePayload {
        title,
        meta,
        total: cat.total(),
        hint: more_hint(kind).to_string(),
        groups: cat
            .groups
            .iter()
            .map(|g| MoreGroupPayload {
                title: g.title.to_string(),
                rows: g
                    .rows
                    .iter()
                    .map(|r| MoreRowPayload {
                        id: r.id,
                        label: r.label.to_string(),
                        tag: r.tag.to_string(),
                        mono: r.mono,
                        asks: r.asks,
                        keywords: r.keywords,
                        desc: crate::catalog::more_description(r, sources),
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// `2.4 MB` / `186 KB` for the panel header.
fn human_size(bytes: u64) -> String {
    const MB: f64 = 1_048_576.0;
    if bytes as f64 >= MB {
        format!("{:.1} MB", bytes as f64 / MB)
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

/// Rough panel height so the card window fits the chips (DIP).
fn more_height(p: &MorePayload) -> f32 {
    let groups: f32 = p
        .groups
        .iter()
        .map(|g| {
            let chars: usize = g.rows.iter().map(|r| r.label.len() + 4).sum();
            let lines = chars.div_ceil(44).max(1);
            34.0 + 38.0 * lines as f32
        })
        .sum();
    (200.0 + groups).max(360.0)
}

fn show_more(
    app: &AppHandle,
    corner: Corner,
    state: &Arc<Mutex<ManagerState>>,
    sources: Vec<PathBuf>,
) {
    let Some(kind) = crate::catalog::kind_of(&sources) else {
        return;
    };
    let payload = more_payload(kind, &sources);
    let height = more_height(&payload);
    if let Ok(mut s) = state.lock() {
        s.pending = Some(Pending {
            sources,
            action: ActionId::More,
            facts: AskFacts::default(),
        });
    }
    show(
        app,
        state,
        UiShowPayload {
            surface: Surface::More,
            payload: serde_json::to_value(&payload).unwrap_or_default(),
        },
    );
    crate::card_window::show_card(app, corner, MORE_W, height);
    crate::card_window::focus_card(app);
}

// --- Question card (password, trim, custom size, exact size) ----------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AskFacts {
    pub duration_ms: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

fn ask_facts(action: ActionId, sources: &[PathBuf]) -> AskFacts {
    let Some(first) = sources.first() else {
        return AskFacts::default();
    };
    match action {
        ActionId::AudioTrim | ActionId::VideoTrim => AskFacts {
            duration_ms: crate::engine::ffmpeg::probe(first)
                .ok()
                .and_then(|p| p.duration_ms),
            ..Default::default()
        },
        ActionId::ImageResize => {
            let (width, height) = image::image_dimensions(first)
                .map(|(w, h)| (Some(w), Some(h)))
                .unwrap_or((None, None));
            AskFacts {
                width,
                height,
                ..Default::default()
            }
        }
        _ => AskFacts::default(),
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AskPayload {
    pub action: ActionId,
    /// `password` | `trim` | `size` | `resize`
    pub question: &'static str,
    pub title: String,
    pub meta: String,
    /// Output name; `{size}`, `{w}`, `{h}` are filled in by the card.
    pub makes: String,
    /// `kb` or `mb` default unit for custom sizes.
    pub unit: &'static str,
    pub duration_ms: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub in_more: bool,
}

fn ask_payload(
    action: ActionId,
    sources: &[PathBuf],
    facts: &AskFacts,
    in_more: bool,
) -> AskPayload {
    use ActionId::*;
    let name = sources.first().map(|p| display_name(p)).unwrap_or_default();
    let stem = sources
        .first()
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let plain = crate::catalog::output_plan(action, sources)
        .ok()
        .and_then(|v| v.first().map(|p| display_name(p)))
        .unwrap_or_default();
    let others = if sources.len() > 1 {
        format!(" (+{} more)", sources.len() - 1)
    } else {
        String::new()
    };
    let (question, title, meta, makes, unit) = match action {
        PdfPassword => (
            "password",
            format!("Lock {name}{others}"),
            "Needed to open the copy · never saved".to_string(),
            plain,
            "",
        ),
        AudioTrim | VideoTrim => (
            "trim",
            format!("Trim {name}{others}"),
            match facts.duration_ms {
                Some(d) => format!("Length {}", clock(d)),
                None => "Type start and end as m:ss".to_string(),
            },
            plain,
            "",
        ),
        ImageFitCustom | VideoFitCustom => {
            let ext = if action == ImageFitCustom {
                "jpg"
            } else {
                "mp4"
            };
            (
                "size",
                format!("Fit {name}{others} under…"),
                format!(
                    "Now {}",
                    human_size(
                        sources
                            .first()
                            .and_then(|s| std::fs::metadata(s).ok())
                            .map(|m| m.len())
                            .unwrap_or(0)
                    )
                ),
                format!("{stem}{{size}}.{ext}"),
                if action == ImageFitCustom { "kb" } else { "mb" },
            )
        }
        _ => {
            let ext = sources
                .first()
                .and_then(|p| p.extension())
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .map(|e| {
                    if e == "jpg" || e == "jpeg" {
                        "jpg"
                    } else {
                        "png"
                    }
                })
                .unwrap_or("png");
            (
                "resize",
                format!("Resize {name}{others} to…"),
                match (facts.width, facts.height) {
                    (Some(w), Some(h)) => format!("Now {w} × {h} px"),
                    _ => "Width × height in pixels".to_string(),
                },
                format!("{stem}-{{w}}x{{h}}.{ext}"),
                "",
            )
        }
    };
    AskPayload {
        action,
        question,
        title,
        meta,
        makes,
        unit,
        duration_ms: facts.duration_ms,
        width: facts.width,
        height: facts.height,
        in_more,
    }
}

/// `m:ss` (or `h:mm:ss`) for the trim card.
fn clock(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Check the answer and keep only the fields this action uses.
pub fn validate_answer(
    action: ActionId,
    params: &JobParams,
    facts: &AskFacts,
) -> Result<JobParams, String> {
    use ActionId::*;
    match action {
        PdfPassword => {
            let pw = params.password.clone().unwrap_or_default();
            if pw.is_empty() {
                return Err("Type a password.".into());
            }
            if pw.chars().count() > 127 {
                return Err("Use 127 characters or fewer.".into());
            }
            Ok(JobParams {
                password: Some(pw),
                ..Default::default()
            })
        }
        AudioTrim | VideoTrim => {
            let (Some(start), Some(end)) = (params.start_ms, params.end_ms) else {
                return Err("Type a start and an end, like 0:30.".into());
            };
            if end <= start {
                return Err("The end has to be after the start.".into());
            }
            if let Some(d) = facts.duration_ms
                && start >= d
            {
                return Err(format!("The file is only {} long.", clock(d)));
            }
            let end = facts.duration_ms.map_or(end, |d| end.min(d));
            Ok(JobParams {
                start_ms: Some(start),
                end_ms: Some(end),
                ..Default::default()
            })
        }
        ImageFitCustom | VideoFitCustom => {
            let target = params.target_bytes.unwrap_or(0);
            let min = if action == ImageFitCustom {
                5 * 1024
            } else {
                200 * 1024
            };
            if target < min {
                return Err(format!("Pick at least {}.", crate::engine::size_label(min)));
            }
            if target > 4 * 1024 * 1024 * 1024 {
                return Err("Pick 4096 MB or less.".into());
            }
            Ok(JobParams {
                target_bytes: Some(target),
                ..Default::default()
            })
        }
        ImageResize => {
            let (Some(w), Some(h)) = (params.width, params.height) else {
                return Err("Type a width and a height.".into());
            };
            if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) {
                return Err("Use 1 to 16384 pixels.".into());
            }
            Ok(JobParams {
                width: Some(w),
                height: Some(h),
                ..Default::default()
            })
        }
        _ => Ok(JobParams::default()),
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

/// Name of what is being made, for titles: `JPG`, `100 KB`, `a password`.
fn target_word(action: ActionId) -> &'static str {
    use ActionId::*;
    match action {
        ImageJpg | PdfJpg => "JPG",
        ImagePdf | DocxPdf => "PDF",
        ImageWebp => "WebP",
        ImageAvif => "AVIF",
        ImageHeic => "HEIC",
        ImageTiff => "TIFF",
        ImageGif | VideoGif => "GIF",
        ImageBmp => "BMP",
        ImageIco => "ICO",
        PdfPng | DocxPng => "PNG",
        VideoMp4 => "MP4",
        VideoMov => "MOV",
        VideoMkv => "MKV",
        VideoWebm => "WebM",
        VideoMp3 | AudioMp3 => "MP3",
        VideoM4a | AudioM4a => "M4A",
        VideoWav | AudioWav => "WAV",
        AudioFlac => "FLAC",
        PdfText | DocxText | ImageOcr => "text",
        ImageSearchablePdf => "searchable PDF",
        DocxHtml => "HTML",
        DocxZip => "ZIP",
        _ => "",
    }
}

fn fit_target(action: ActionId, params: &JobParams) -> Option<String> {
    use ActionId::*;
    let bytes = match action {
        ImageFit50Kb => 50 * 1024,
        ImageFit100Kb => 100 * 1024,
        ImageFit200Kb => 200 * 1024,
        ImageFit500Kb => 500 * 1024,
        ImageFit1Mb => 1024 * 1024,
        ImageFit2Mb => 2 * 1024 * 1024,
        VideoFit10Mb => 10 * 1024 * 1024,
        VideoFit20Mb => 20 * 1024 * 1024,
        VideoFit25Mb => 25 * 1024 * 1024,
        ImageFitCustom | VideoFitCustom => params.target_bytes?,
        _ => return None,
    };
    Some(crate::engine::size_label(bytes))
}

fn progress_title(action: ActionId, params: &JobParams) -> String {
    use ActionId::*;
    if let Some(size) = fit_target(action, params) {
        return format!("Shrinking to fit {size}");
    }
    match action {
        ImageCompress | VideoCompress | PdfCompress => "Compressing".into(),
        ImageResize => "Resizing".into(),
        PdfText | DocxText => "Pulling out the text".into(),
        ImageOcr => "Reading text".into(),
        ImageSearchablePdf => "Making a searchable PDF".into(),
        PdfPassword => "Adding a password".into(),
        PdfMerge => "Merging".into(),
        PdfSplit => "Splitting into pages".into(),
        DocxZip => "Zipping".into(),
        VideoMp3 | VideoM4a | VideoWav => "Pulling out the sound".into(),
        VideoTrim | AudioTrim => "Trimming".into(),
        AudioEvenOut => "Evening out the volume".into(),
        AudioJoin => "Joining".into(),
        More => "Working".into(),
        _ => format!("Converting to {}", target_word(action)),
    }
}

fn short_action(action: ActionId) -> String {
    use ActionId::*;
    match action {
        ImageFit50Kb => "Fit under 50 KB".into(),
        ImageFit100Kb => "Fit under 100 KB".into(),
        ImageFit200Kb => "Fit under 200 KB".into(),
        ImageFit500Kb => "Fit under 500 KB".into(),
        ImageFit1Mb => "Fit under 1 MB".into(),
        ImageFit2Mb => "Fit under 2 MB".into(),
        VideoFit10Mb => "Fit under 10 MB".into(),
        VideoFit20Mb => "Fit under 20 MB".into(),
        VideoFit25Mb => "Fit under 25 MB".into(),
        ImageFitCustom | VideoFitCustom => "Fit under a size".into(),
        ImageCompress | VideoCompress | PdfCompress => "Compress".into(),
        ImageResize => "Resize".into(),
        PdfText | DocxText | ImageOcr => "Text".into(),
        ImageSearchablePdf => "Searchable PDF".into(),
        PdfPassword => "Password".into(),
        PdfMerge => "Merge".into(),
        PdfSplit => "Split".into(),
        VideoTrim | AudioTrim => "Trim".into(),
        AudioEvenOut => "Even out".into(),
        AudioJoin => "Join".into(),
        More => "Save".into(),
        _ => format!("Convert to {}", target_word(action)),
    }
}

fn badge(action: ActionId, params: &JobParams) -> Option<String> {
    use ActionId::*;
    if let Some(size) = fit_target(action, params) {
        return Some(format!("UNDER {size}"));
    }
    match action {
        PdfPassword => Some("LOCKED".into()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    #[test]
    fn progress_tracks_the_active_job_without_replacing_a_form() {
        let mut state = ManagerState {
            current_card: Some(UiShowPayload {
                surface: Surface::Ask,
                payload: serde_json::Value::Null,
            }),
            progress: Some(UiShowPayload {
                surface: Surface::Progress,
                payload: serde_json::json!({"jobId": "active"}),
            }),
            ..Default::default()
        };
        let mut tick = ProgressPayload {
            job_id: "active".into(),
            title: String::new(),
            subtitle: String::new(),
            percent: Some(45),
            elapsed_ms: 500,
            n_files: 1,
        };
        assert!(!state.update_progress(&tick));
        assert_eq!(state.current_card.as_ref().unwrap().surface, Surface::Ask);
        state.current_card = state.progress.clone();
        assert_eq!(state.current_card.as_ref().unwrap().payload["percent"], 45);
        tick.job_id = "old".into();
        assert!(!state.update_progress(&tick));
    }

    #[test]
    fn hint_only_replaces_nothing_or_itself() {
        assert_eq!(hint_decision(None), HintDecision::Show);
        assert_eq!(hint_decision(Some(Surface::Hint)), HintDecision::Show);
        assert_eq!(hint_decision(Some(Surface::Welcome)), HintDecision::Show);
        assert_eq!(
            hint_decision(Some(Surface::Settings)),
            HintDecision::FocusExisting
        );
        for busy in [
            Surface::Progress,
            Surface::Done,
            Surface::Error,
            Surface::More,
            Surface::Ask,
        ] {
            assert_eq!(hint_decision(Some(busy)), HintDecision::Ignore, "{busy:?}");
        }
    }

    #[test]
    fn welcome_replaces_idle_cards_but_not_job_cards() {
        for idle in [
            None,
            Some(Surface::Hint),
            Some(Surface::Welcome),
            Some(Surface::Settings),
        ] {
            assert_eq!(welcome_decision(idle), HintDecision::Show, "{idle:?}");
        }
        for busy in [
            Surface::Progress,
            Surface::Done,
            Surface::Error,
            Surface::More,
            Surface::Ask,
        ] {
            assert_eq!(
                welcome_decision(Some(busy)),
                HintDecision::Ignore,
                "{busy:?}"
            );
        }
    }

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
            .job("failed-job")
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
        let job = crate::engine::commit::JobCancellation::new();
        let part = dir.join("photo.part");
        fs::write(&part, b"fake-jpeg-bytes").unwrap();
        job.commit_part_file(&part, &output).unwrap();
        assert!(output.exists());

        crate::job::undo::undo_outputs(&job.committed_outputs()).unwrap();

        assert!(!output.exists(), "output should be recycled");
        assert_eq!(fs::read(&src).unwrap(), before, "original untouched");

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn answers_are_checked_and_trimmed_to_what_the_action_uses() {
        let facts = AskFacts {
            duration_ms: Some(60_000),
            ..Default::default()
        };
        let none = JobParams::default();
        assert!(validate_answer(ActionId::PdfPassword, &none, &facts).is_err());
        let pw = JobParams {
            password: Some("s3cret".into()),
            start_ms: Some(5),
            ..Default::default()
        };
        let ok = validate_answer(ActionId::PdfPassword, &pw, &facts).unwrap();
        assert_eq!(ok.password.as_deref(), Some("s3cret"));
        assert_eq!(ok.start_ms, None, "only the password travels");
        assert!(!format!("{ok:?}").contains("s3cret"), "Debug hides it");

        let trim = |s, e| JobParams {
            start_ms: Some(s),
            end_ms: Some(e),
            ..Default::default()
        };
        assert!(validate_answer(ActionId::AudioTrim, &trim(10, 5), &facts).is_err());
        assert!(validate_answer(ActionId::AudioTrim, &trim(70_000, 80_000), &facts).is_err());
        let clamped = validate_answer(ActionId::VideoTrim, &trim(1_000, 90_000), &facts).unwrap();
        assert_eq!(clamped.end_ms, Some(60_000));

        let size = |b| JobParams {
            target_bytes: Some(b),
            ..Default::default()
        };
        assert!(validate_answer(ActionId::ImageFitCustom, &size(1024), &facts).is_err());
        assert!(validate_answer(ActionId::ImageFitCustom, &size(300 * 1024), &facts).is_ok());
        assert!(validate_answer(ActionId::VideoFitCustom, &size(100 * 1024), &facts).is_err());

        let wh = |w, h| JobParams {
            width: Some(w),
            height: Some(h),
            ..Default::default()
        };
        assert!(validate_answer(ActionId::ImageResize, &wh(0, 10), &facts).is_err());
        assert!(validate_answer(ActionId::ImageResize, &wh(800, 600), &facts).is_ok());
    }

    #[test]
    fn more_payload_counts_match_the_chips() {
        let dir = temp_dir("more");
        let src = dir.join("photo.png");
        write_noisy_png(&src, 64, 48);
        let p = more_payload(FileKind::Image, std::slice::from_ref(&src));
        assert_eq!(p.title, "What should photo.png become?");
        assert!(p.meta.starts_with("PNG · "), "{}", p.meta);
        let shown: usize = p.groups.iter().map(|g| g.rows.len()).sum();
        assert_eq!(p.total, shown);
        let pdf = p.groups[0].rows.iter().find(|r| r.label == "PDF").unwrap();
        assert_eq!(pdf.desc, "One page, the photo at full size → photo.pdf");
        let json = serde_json::to_value(&p).unwrap();
        assert_eq!(json["groups"][0]["rows"][0]["id"], "imageJpg");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn titles_badges_and_done_names_cover_new_actions() {
        let none = JobParams::default();
        assert_eq!(
            progress_title(ActionId::VideoMov, &none),
            "Converting to MOV"
        );
        assert_eq!(
            progress_title(ActionId::ImageFit200Kb, &none),
            "Shrinking to fit 200 KB"
        );
        let custom = JobParams {
            target_bytes: Some(300 * 1024),
            ..Default::default()
        };
        assert_eq!(
            badge(ActionId::ImageFitCustom, &custom).as_deref(),
            Some("UNDER 300 KB")
        );
        assert_eq!(short_action(ActionId::AudioTrim), "Trim");

        let out = crate::engine::run::JobOutput {
            outputs: vec![p("resume-page-1.pdf"), p("resume-page-2.pdf")],
            old_total: 10,
            new_total: 12,
        };
        let done = done_payload("j", ActionId::PdfSplit, &none, &[p("resume.pdf")], &out);
        assert_eq!(done.output_name, "2 pages");
        assert_eq!(done.n_files, 2);
        let ask = ask_payload(
            ActionId::ImageResize,
            &[p("photo.jpeg")],
            &AskFacts {
                width: Some(4032),
                height: Some(3024),
                ..Default::default()
            },
            true,
        );
        assert_eq!(ask.makes, "photo-{w}x{h}.jpg");
        assert_eq!(ask.meta, "Now 4032 × 3024 px");
    }

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }
}
