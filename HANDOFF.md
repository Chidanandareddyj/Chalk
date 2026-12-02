# Handoff

Phases 0–4 are implemented. Phase 5 (other wheels/engines) must not start until the owner says so.

## Now

Phase 3 done in code: dropping on an image tile runs a real job that writes `photo-100kb.jpg` next to the untouched original, with a progress card during the job and a done card with real sizes plus Open / Show in Explorer / Copy / Undo. Phase 4 done in code: cancel kills the work and removes `.part`, Undo recycles only the outputs, errors show the error card with Try again, and output names collide as `-2`, `-3`, …

Two DoD items still need a human on a real desktop: the manual Recycle Bin check and the owner’s visual review of the three new screenshots against the mockups. This agent could not render the PNGs (no image support in this harness), so pixel fidelity is unverified — see "Outstanding".

## Works

### Phase 3 — photo job end to end

- **Drop → job (`src-tauri/src/app.rs`, `overlay/drop_target.rs`, `overlay/window.rs`):** `finish_drop` still does no IPC/JS; it returns a `DropOutcome` that `app.rs` hands to `JobManager::enqueue_drop`. The wheel hides, then the job runs one-at-a-time.
- **Job manager (`src-tauri/src/job/manager.rs`):** single active job; `ProgressPayload` / `DonePayload` / `ErrorPayload` emitted to the card window over Tauri events; `get_current_card` rehydrates the card on mount so a mid-job window reload still shows state. Failed jobs keep action+sources for `try_again` (fixed in `31a3531`).
- **Image engine (`src-tauri/src/engine/image.rs`):** in-process Rust `image` crate. `fit_under` binary-searches JPEG quality to land ≤ target bytes (100 KB / 50 KB / 1 MB tiles); `compress` refuses to emit a larger file and cleans `.part`; `to_pdf` writes a minimal `%PDF` via `.part`. All writes go through a temp `.part` then rename, so a cancelled/failed job never leaves a half file.
- **Output naming (`src-tauri/src/job/names.rs`):** `photo-100kb.jpg` next to the original; case-insensitive never-equals-original guard (`photo.jpg` → `photo-jpg.jpg`); existing files get `-2`, `-3`, …
- **Cards (`src/cards/*`, `src/App.tsx`, `src/lib/ipc.ts`, `src/window.ts`):** progress card with elapsed time and percent, done card with real old/new sizes, error card with `Try again` / `Show file` / `Dismiss`. Commands: `cancel_job`, `open_output`, `show_in_explorer`, `copy_output`, `undo_job`, `dismiss`, `try_again`, `get_current_card` (`src-tauri/src/ipc.rs`).
- **Original untouched:** `fit_under_100kb_leaves_original_untouched` and the end-to-end manager test hash the source before/after; output is a new file beside it.

### Phase 4 — cancel, undo, error, names

- **Cancel:** image jobs poll the `AtomicBool` between quality steps and delete `.part`; FFmpeg jobs get a real kill — `engine/ffmpeg.rs` wraps the child in a Windows Job Object and `TerminateJobObject` on cancel (`job_object_terminate_kills_child_quickly` test). `.part` cleanup verified (`image_cancel_stops_before_writing_output_and_cleans_part`, `cancel_during_fit_cleans_part`).
- **Undo:** `job/undo.rs` uses `IFileOperation` + `FOF_ALLOWUNDO` — the shell’s own Recycle Bin path — over only that job’s `output_paths`. `undo_recycles_output_and_keeps_original` asserts the output is gone and the original is byte-identical.
- **Errors:** plain-English `EngineError` (technical detail logged, not shown); truncated PNG/MP4 inputs produce the error card without leaking a `.part` (`image_truncated_file_returns_plain_english_error_without_part_file`, `truncated_mp4_probe_or_run_errors_cleanly`).
- **Collision names:** `names.rs` tests cover `-2`/`-3`, same-extension self-collision, and size suffixes.

### Checks run

- `cargo test`: **78 passed, 0 failed** (includes `fit_under` ≤ target, end-to-end image job, cancel cleanup, undo, names, FFmpeg Job Object kill).
- `npm test` (`node --test src/lib/format.test.ts`): **2 passed**.
- Earlier phases: `cargo clippy -D warnings` clean, `cargo build` and `npm run build` pass.

### Screenshots (unverified visually in this harness)

- `screenshots/phase-3-progress.png` (362×232) vs `mockups/progress.png`
- `screenshots/phase-3-done.png` (420×280) vs `mockups/done.png`
- `screenshots/phase-4-error.png` (386×280) vs `mockups/error.png`

The captures are card-region crops; the mockups are full 1440×900 screens, so a direct pixel diff isn’t meaningful — the owner should eyeball them.

## Does not work / limitations / outstanding

- **Recycle Bin manual check — OUTSTANDING.** Undo calls the real `IFileOperation`/`FOF_ALLOWUNDO` path and the test confirms the file leaves its folder, but nobody has opened the Recycle Bin on a real desktop to confirm the file is actually there and restorable. DoD requires this manual check.
- **Real Explorer drag still not automated.** Same caveat as Phase 2: drop→job is wired through `DropOutcome` and covered by unit/integration tests, but no live Explorer drag has been run in this harness. Needs one manual `photo.png` drag on the desktop.
- **Visual match unverified.** This environment cannot render images, so progress/done/error cards are compared to mockups only by code/tokens, not pixels. If the owner spots a gap, fix in Phase 8 or on request — do not restyle silently.
- **FFmpeg path is plumbed but not exercised end-to-end** for video/audio (Phase 5). `h264_mf` remains the shipped encoder per `NOTICE`.
- **All 8 image-wheel tiles are live, not just the fits.** `catalog.rs` shows JPG / PDF / WebP / Compress / More / 1 MB / 100 KB / 50 KB, and `engine/image.rs::run_image_action` implements every non-More action (convert, compress, `to_pdf`, three `fit_under` sizes). Phase 5 still owns the other file types' wheels and FFmpeg-backed engines.
- **Non-image wheels appear but cannot convert yet.** `kind_of` already detects video/pdf/docx/audio and `catalog::wheel` returns their tiles, so a drag of `intro.mp4` shows the video wheel. A drop produces real output names via `output_plan`, shows the progress card, then `run_image_action` hits its `other` arm → error card `Couldn't run that action.` / `This image action is not available.` (`engine/image.rs:280`). Safe failure — no writes — but the copy says "image action" even for a video, and the wheels are effectively Phase 5 previews. Flag for owner whether to hide non-image kinds until Phase 5.
- Carried over from Phase 2: synchronous thumbnail load on DragEnter, no mid-drag display reflow, no SVG grain, stock `.icns`/logo placeholders.

## Encoder shipped

- Unchanged: **`h264_mf`** (Windows Media Foundation H.264) via BtbN LGPL shared FFmpeg (`libopenh264` fallback). See `NOTICE`.

## Next step

**Wait for the owner.** Phase 5 (video/PDF/Word/audio wheels + engines per SPEC §9) is authorized only after owner review. Before starting, the owner should: (1) do the manual Recycle Bin check on Undo, (2) do one live Explorer drag of `photo.png` → 100 KB, and (3) compare the three new screenshots to the mockups.

## Notes / questions

- Card payloads use `camelCase` serde; `Surface` serializes `snake_case` (`progress`/`done`/`error`) — `src/window.ts` mirrors this.
- `manager.rs` `Active.handle` holds the FFmpeg `JobHandle` for Job-Object kill; image jobs leave it `None`.
- `undo_outputs` iterates outputs and stops on first recycle error — partial undo leaves remaining outputs in place (acceptable; error surfaces on the card).
