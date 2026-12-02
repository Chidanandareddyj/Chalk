# Progress log (branch `finish-phases-7-8`)

Times are IST (UTC+5:30). Newest at the bottom.

## 2 Dec 2026 — `finish-phases-7-8`

- **19:12** Windows Phase 0–6 checklist skipped at the owner's request. `npm install` passed; `npm run tauri dev` compiled and launched the app. No real-desktop checklist item was verified. Baseline checks passed: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, 111 `cargo test` tests, `npm run build`, and 6 `npm test` tests. Proceeding with implementation under that limitation.
- **19:32** Root Phase 2 batch: separated More/question card handling from the serial conversion queue; centralized the mockup's SVG grain; replaced remaining Tauri-branded Windows package icons with the Slate mark. Checks passed: fmt, clippy, 111 Rust tests, frontend build, and 6 frontend tests. Real UI behavior remains unverified.
- **20:20** Phase 2 WIC/Word batch: added a WIC HEIF encoder probe that writes a small temporary HEIC and hides the action when the HEIF/HEVC encoder is unavailable; this PC's probe returned unavailable. Word print HTML now has more consistent fonts, spacing, headings, lists, tables, and bounded images. Overlay async thumbnails and display/DPI reflow are still pending merge.
- **20:24** Phase 2 complete in code: merged async thumbnail decode and live display/DPI wheel reflow. Full checks passed after the merge: fmt, clippy, 115 Rust tests, frontend build, and 6 frontend tests. UI drag behavior remains unverified because Step 1 testing was skipped.
- **20:42** Phase 6b OCR/Searchable PDF wired into image More and the job runner. Output names are `{stem}.txt` and `{stem}-searchable.pdf`; Remove background remains hidden because no bundled ONNX runtime/model is available. HEIC is also hidden on this PC, so the live image More list is 19 actions. `cargo check`, fmt, clippy, frontend build, and 6 frontend tests completed; the full Rust test run was stopped at the owner's request, so its result is unknown. Real-desktop QA remains skipped.
- **20:49** Phase 7 Settings implemented: four-corner selection persists in `%APPDATA%\Chalk\settings.json`, updates the native puck/job-card corner, and Start with Windows adds/removes the per-user HKCU Run value. The two always-on rows are muted text and the privacy footer is present. `cargo check`, clippy, and the frontend build completed; tests and live UI/registry interaction were deferred at the owner's request.
- **21:14** Integrated the parallel static audits: HEIC probe now requires a nonempty WIC output, Word lists preserve ordered numbering where metadata is present, OCR checks cancellation after recognition, and Settings corner diagrams/dividers better match `settings.png`. `cargo fmt --check`, `cargo check`, `cargo clippy --all-targets -- -D warnings`, and `npm run build` passed. No tests were run per the owner's instruction. The final release packaging is being rebuilt from the merged tree; installer execution and Phase 8 desktop screenshots/CPU measurement remain deferred.
- **21:36** `npm run tauri build` succeeded for the final merged tree. Artifacts: `src-tauri/target/release/bundle/msi/Chalk_0.1.0_x64_en-US.msi` (72.35 MiB) and `src-tauri/target/release/bundle/nsis/Chalk_0.1.0_x64-setup.exe` (53.42 MiB). Per the owner's instruction, neither installer was run; installed photo/video/PDF/Word actions remain unverified. Phase 8 real-desktop screenshots and idle CPU were not collected. The Step 1 checklist remains skipped in full: Word print PDF/PNG, Windows PDF page images, h264_mf encode, Explorer drag, automatic More search focus, Recycle Bin Undo/restore, long-encode Cancel/no `.part`, 100%/150% puck placement, and Show desktop behavior. No final-branch Rust test result is available.
- **21:37** Opened PR #2 into `main`: https://github.com/Chidanandareddyj/Chalk/pull/2. Left it open and unmerged.
- **22:03** Fixed the installed FFmpeg sidecar DLL path after the supplied screenshot showed `ffprobe.exe` unable to find `avfilter-11.dll`: the old Tauri bundle put DLLs under `$INSTDIR\binaries`, but sidecars were at `$INSTDIR`. Changed the resource map to install DLLs beside `chalk.exe`, `ffmpeg.exe`, and `ffprobe.exe`; included `FFMPEG-LICENSE.txt` under `licenses/`. `npm run tauri build` succeeded (MSI 72.35 MiB, NSIS 53.41 MiB). Generated WiX and NSIS layouts confirm the DLLs share the sidecar directory and the license is packaged. Temporary smoke checks passed for `ffprobe -version`, synthetic `h264_mf` MP4 encode + ffprobe read, and synthetic AVIF encode. The new installer was not installed or launched; no suite tests were run.

## 2 Dec 2026

- **17:35** Cloned, read HANDOFF/SPEC/AGENT. Branch `fix-and-phase-5-6` off `main`.
- **17:50** Linux verification set up (`scripts/verify-linux.sh`): `npm run build`, `npm test`, `cargo fmt`, `cargo clippy --target x86_64-pc-windows-msvc -D warnings`, and the Rust unit tests cross-built for `x86_64-pc-windows-gnu` and run under Wine. Baseline at `main`: 79/80 pass under Wine; the one failure is the Undo test, because Wine has no `IFileOperation` (E_NOTIMPL), not a Chalk bug. That test now skips under Wine.
- **18:05** HANDOFF bugs fixed:
  - FFmpeg deleted the destination before running → now never deletes it; `.part` is committed with a no-replace move serialized with Cancel.
  - Cancel cleanup tracked paths, not files → it now records file identity and deletes through a handle only if it is still our file.
  - Cleanup failure was only logged while Cancel hid the card → the error card now says the file was already saved and couldn't be removed.
  - Non-Windows hard-link fallback could leave a destination → undone if unlinking `.part` fails.
  - 85/85 tests pass under Wine.

- **17:55** PDF engine (lopdf): text, merge, split, compress, password (AES-128), page images through Windows.Data.Pdf.
- **17:58** Word engine: text, HTML with embedded images, ZIP. Word → PDF/PNG prints that HTML with a hidden WebView2 (PrintToPdf).
- **18:09** Video/audio recipes (h264_mf → libopenh264 fallback, never libx264), fit-under retries, trim, even out, join. Extra image formats (AVIF, TIFF, GIF, BMP, ICO), exact resize, 200 KB / 500 KB / 2 MB / custom fit. A single `run_job` handles every action. The manager now runs every wheel and More action, and the Done card shows the real outputs ("N pages" / "N files").
- **18:14** Question card (password, trim, custom size, W×H) and the More panel with search, matching `more.png` / `more-search.png`. Fixed `size_label`, which showed "1024 KB" for 1 MB.
- **18:19** Merge/Join now look muted on a single file, and the caption says why. All four new wheels render in a test. New image format tests.
- **18:20** Cards use border-box sizing. Progress, Done and Error were 36–38 px wider than the mockups and got clipped; recaptured the screenshots.
- **18:25** Took the product name out of three error messages (AGENT rule). Rewrote HANDOFF.md and opened the PR.

## 2 Dec 2026 - final Windows verification

- **23:00** Final branch checks passed: cargo fmt --check, cargo clippy --all-targets -- -D warnings, cargo test (121/121), npm test (6/6), npm run build, and npm run tauri build. Updated NSIS current-user install succeeded over the existing Local\Chalk app as a standard user. Installed ffprobe launched; temp JPEG-to-AVIF (AV1) and h264_mf MP4 encode/probe checks passed. Installed app stayed alive for 30 seconds; process CPU-time sample was 0.00%, not a Task Manager reading. Isolated startup tests verified HKCU Run add/remove; original settings hash and Run state were restored. Computer Use native pipe remained unavailable, so desktop interactions were not verified; phase-8 screenshots are absent, and existing More screenshots are stale (17 actions vs current 19).
- **23:03** Final handoff and PR notes updated with installed-app results, complete automated test outcomes, visual-audit gaps, and the still-unverified real-desktop checklist.

## 2 Dec 2026 - tray hint card (branch tray-hint-card, stacks on PR #2)

- **23:27 IST** Added: a click on the puck or a left-click on the tray icon shows a small Slate hint card ("Drop a file on the puck" + Settings). It hides after about 4 s, on Esc, or on click-away. A second launch shows the same card in the first copy instead of exiting silently. Settings also closes on Esc and click-away. Tray right-click is now Settings, Pause, Quit; Pause hides the puck for the session and the item becomes Resume. While paused the hint card says so and offers Resume.
- **23:27 IST** The puck click is a plain `WM_LBUTTONDOWN`/`WM_LBUTTONUP` pair on the puck window (with mouse capture). The drag path (`IDropTarget`) is untouched. No JS in the drag path, no `WH_MOUSE_LL`. The hint never replaces a card that belongs to a job.

