# Handoff

Phase 3 and Phase 4 implementation work is concluded at the current commits. Phase 5 (other wheels/engines) must not start until the owner says so.

## Now

Phase 3: dropping on an image tile runs a real job that writes `photo-100kb.jpg` next to the untouched original, with a progress card during work and a done card with real sizes plus Open / Show in Explorer / Copy / Undo. Phase 4: cancel and output commit are synchronized in `1424c87`; Undo recycles only recorded outputs, errors show the error card with Try again, and output names collide as `-2`, `-3`, …

The owner asked to skip further tests and desktop acceptance checks and conclude Phases 3/4. The last recorded checks at `1424c87` were 80 Rust tests, formatting, Clippy, and build; no further checks were run. This closes implementation work, but does not claim the remaining manual DoD items passed. See "Outstanding" for the known cancellation cleanup risks, live checks, and clipped screenshots.

## Works

### Phase 3 — photo job end to end

- **Drop → job (`src-tauri/src/app.rs`, `overlay/drop_target.rs`, `overlay/window.rs`):** `finish_drop` still does no IPC/JS; it returns a `DropOutcome` that `app.rs` hands to `JobManager::enqueue_drop`. The wheel hides, then the job runs one-at-a-time.
- **Job manager (`src-tauri/src/job/manager.rs`):** single active job; `ProgressPayload` / `DonePayload` / `ErrorPayload` emitted to the card window over Tauri events; `get_current_card` rehydrates the card on mount so a mid-job window reload still shows state. Failed jobs keep action+sources for `try_again` (fixed in `31a3531`).
- **Image engine (`src-tauri/src/engine/image.rs`):** in-process Rust `image` crate. `fit_under` binary-searches JPEG quality to land ≤ target bytes (100 KB / 50 KB / 1 MB tiles); `compress` refuses to emit a larger file and cleans `.part`; `to_pdf` writes a minimal `%PDF` via `.part`. All writes go through a temp `.part` then rename, so a cancelled/failed job never leaves a half file.
- **Output naming (`src-tauri/src/job/names.rs`):** `photo-100kb.jpg` next to the original; case-insensitive never-equals-original guard (`photo.jpg` → `photo-jpg.jpg`); existing files get `-2`, `-3`, …
- **Cards (`src/cards/*`, `src/App.tsx`, `src/lib/ipc.ts`, `src/window.ts`):** progress card with elapsed time and percent, done card with real old/new sizes, error card with `Try again` / `Show file` / `Dismiss`. Commands: `cancel_job`, `open_output`, `show_in_explorer`, `copy_output`, `undo_job`, `dismiss`, `try_again`, `get_current_card` (`src-tauri/src/ipc.rs`).
- **Original untouched:** `fit_under_100kb_leaves_original_untouched` and the end-to-end manager test hash the source before/after; output is a new file beside it.

### Phase 4 — cancel, undo, error, names

- **Cancel:** image jobs poll the `JobCancellation` flag between quality steps and delete `.part`, with `1424c87` making the final rename atomic against cancel; FFmpeg jobs get a real kill — `engine/ffmpeg.rs` wraps the child in a Windows Job Object and `TerminateJobObject` on cancel (`job_object_terminate_kills_child_quickly` test). `.part` cleanup verified (`image_cancel_stops_before_writing_output_and_cleans_part`, `cancel_during_fit_cleans_part`).
- **Undo:** `job/undo.rs` uses `IFileOperation` + `FOF_ALLOWUNDO` — the shell’s own Recycle Bin path — over only that job’s `output_paths`. `undo_recycles_output_and_keeps_original` asserts the output is gone and the original is byte-identical.
- **Errors:** plain-English `EngineError` (technical detail logged, not shown); truncated PNG/MP4 inputs produce the error card without leaking a `.part` (`image_truncated_file_returns_plain_english_error_without_part_file`, `truncated_mp4_probe_or_run_errors_cleanly`).
- **Collision names:** `names.rs` tests cover `-2`/`-3`, same-extension self-collision, and size suffixes.
- **Atomic cancel/commit (`1424c87` "Make image cancellation atomic with output commit"):** `engine/image.rs` `JobCancellation` replaces the bare `AtomicBool` — a fast flag is still polled during encoding, and a mutex serializes the final `.part` → output rename against `cancel()`. If cancel wins, committed outputs from that job are removed; if the commit already landed, cancel is refused and the Done card proceeds. `MoveFileW` (no-replace) on Windows so a pre-existing destination is never overwritten. Covered by `cancel_between_final_check_and_commit_leaves_no_output_or_part` (deterministic finalization-boundary race) and `cancel_cleanup_never_removes_a_preexisting_destination`. `manager.rs` routes `cancel()`/`finish()` through the same control object; a cancelled job can no longer show a Done card.

### Checks run

- `cargo test`: **80 passed, 0 failed** at `1424c87` (includes `fit_under` ≤ target, end-to-end image job, cancel cleanup, atomic cancel/commit race, pre-existing-destination preservation, undo, names, FFmpeg Job Object kill).
- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo build`: all clean at `1424c87`.
- `npm test` (`node --test src/lib/format.test.ts`): **2 passed**.
- Earlier phases: `cargo clippy -D warnings` clean, `cargo build` and `npm run build` pass.

### Screenshots (unverified visually in this harness)

- `screenshots/phase-3-progress.png` (362×232) vs `mockups/progress.png`
- `screenshots/phase-3-done.png` (420×280) vs `mockups/done.png`
- `screenshots/phase-4-error.png` (386×280) vs `mockups/error.png`

The captures are card-region crops; the mockups are full 1440×900 screens, so a direct pixel diff isn’t meaningful — the owner should eyeball them. Note: the existing `phase-3-progress.png` and `phase-4-error.png` captures are cropped at the right edge — the full card controls and right-side text are not visible — so they must be recaptured before the visual DoD can be judged.

## Does not work / limitations / outstanding

- **Recycle Bin manual check — OUTSTANDING.** Undo calls the real `IFileOperation`/`FOF_ALLOWUNDO` path and the test confirms the file leaves its folder, but nobody has opened the Recycle Bin on a real desktop to confirm the file is actually there and restorable. DoD requires this manual check.
- **Real Explorer drag still not automated.** Same caveat as Phase 2: drop→job is wired through `DropOutcome` and covered by unit/integration tests, but no live Explorer drag has been run in this harness. Needs one manual `photo.png` drag on the desktop.
- **Card actions not exercised live.** Open / Show in Explorer / Copy / Undo and the UI-level Cancel / Try again buttons are wired and unit-tested at the manager/engine layer, but no one has clicked them on the real desktop against a real done/error card. The owner asked to skip the acceptance pass; do not treat these as verified.
- **Cancellation cleanup risks remain in the committed code (`1424c87`).** The Copilot review found that cleanup tracks output paths rather than file identities, so an externally replaced destination could be deleted; cleanup failures are logged while Cancel still hides the card; and the non-Windows hard-link fallback can leave a destination if unlinking `.part` fails. These were not changed after the owner asked to stop further checks and conclude the phases.
- **Visual match unverified.** The progress and error crops omit right-side card content and controls, so the screenshots cannot establish a visual match. The owner asked to skip further acceptance checks; recapture and compare before visual sign-off.
- **FFmpeg path is plumbed but not exercised end-to-end** for video/audio (Phase 5). `h264_mf` remains the shipped encoder per `NOTICE`.
- **Pre-Phase-5 blocker — FFmpeg deletes the destination before running** (`engine/ffmpeg.rs` ~line 295: `let _ = fs::remove_file(final_path)`). If the job is then cancelled or fails, a pre-existing user file at that path is already gone. The image engine now uses no-replace `MoveFileW`; the FFmpeg path needs the same treatment (planned unique temp output + atomic no-replace commit) before Phase 5 video/audio work. Not changed in `1424c87`.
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
