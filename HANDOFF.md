# Handoff

## Card and file handling update on `polish-card-experience`

Based on `main` at `6a5dd7d`. The older verification notes below describe earlier builds.

- More filters the displayed catalog locally, including native keywords. Arrow navigation keeps the selected result in view. Enter respects focused buttons. Consecutive drops reset question fields, even if the filenames match.
- The card window fits the monitor work area. The settings header and search controls stay visible while their contents scroll. Card copy and layout changes include supported types on the welcome card, inline failure messages, long filename tooltips, larger file units, and stable Copy feedback.
- Settings writes run in order. Progress snapshots survive a slow first WebView load and can return after closing a panel. The worker no longer hides a cancellation warning during cleanup. Question submission reuses the file information collected off the UI thread.
- Undo checks recorded file IDs before recycling any output, then rechecks each item. The Shell still acts by path, so a concurrent swap between the final check and the Shell operation is possible. The manager keeps one result for Undo or retry. Copy supplies the card window as clipboard owner and frees allocations on failure.
- The wheel capture test now uses its own temporary directory unless `CHALK_SHOT_DIR` is set. The Linux verification script leaves tracked screenshots alone.

### Verification

The frontend build and all 12 Node tests passed on the original local implementation. Headless Chromium with a simulated Tauri bridge passed checks for rapid filtering and Enter, keyboard scrolling and Tab, custom units, repeated submissions, trim correction, clipboard feedback, rejected Undo, stale progress, long filenames, consecutive settings edits, and eight constrained window sizes. Browser captures are card fixtures only.

The GitHub commits were reconstructed from the same base after the workspace became unavailable. The build and integration checks have not been repeated on the reconstructed commits. The Linux workspace could not finish downloading Rust dependencies. The temporary compiler then failed to start and the distribution server returned HTTP 502 during recovery. The native changes have not been compiled or run. No new installer was produced.

### Next Windows checks

Run `npm ci` and `npm run verify:windows` on Windows x64. Then test the per-user NSIS build as a regular user.

1. Drop a photo onto the wheel from Explorer. Check the top and bottom corners at 100%, 150% and 200% scaling. Use More to select a size by keyboard.
2. Try a long filename and two different files named the same. Check that an earlier password or size does not reappear. While encoding a video, open and close Settings and confirm progress and Cancel are accessible.
3. Copy a single file and a batch into a temporary folder in Explorer. Verify Undo recycles only outputs. Rename an output and create a replacement with the previous name before trying Undo again. Check the replacement survives.
4. Cancel a live encode and check for partial files. Verify the other outstanding desktop checks recorded below.

## Earlier Windows verification history

The final source branch is finish-phases-7-8. The app and NSIS package are installed per user at %LOCALAPPDATA%\Chalk. The FFmpeg DLL placement fix is installed, and the installed ffprobe now launches successfully. PR #2 remains open into main and must not be merged by this task: https://github.com/Chidanandareddyj/Chalk/pull/2.

The Windows Computer Use helper failed with: Computer Use native pipe is unavailable: failed to connect native pipe: The system cannot find the file specified. (os error 2). It failed again after retry and after resetting/reinitializing the helper. No GUI actions were performed afterward. Real Explorer interaction, card visibility, desktop screenshots, and Task Manager inspection remain unverified.

## Implemented

- Native Win32 puck and wheels, async thumbnail decode, and display/DPI reflow while the wheel is open.
- Image, video, audio, PDF, and Word actions; More search; question cards; queued single-worker jobs; cancellation, collision-safe outputs, and Undo logic.
- Word PDF/PNG uses hidden WebView2 printing of simplified HTML. Common headings, lists, tables, fonts, spacing, and bounded images are improved; exact Word pagination, floating images, headers/footers, columns, and text boxes are not supported.
- Windows.Media.Ocr writes {stem}.txt; Searchable PDF writes {stem}-searchable.pdf. Remove background is hidden because a bundled local ONNX runtime/model is not available.
- HEIC is offered only after a WIC HEIF/HEVC encode probe. The probe reports unavailable on this PC, so HEIC is hidden. Image More currently offers 19 actions here, including OCR and Searchable PDF.
- Settings persist the corner and Start with Windows choice. Start with Windows uses the per-user HKCU Run key. The two locked rows are plain muted text and the privacy footer is present.
- FFmpeg and ffprobe are external sidecars. Shared DLLs are now installed beside them; the LGPL notice is included under licenses.

## Windows verification

All commands ran on the final branch unless noted.

- cargo fmt --check — PASS.
- cargo clippy --all-targets -- -D warnings — PASS.
- cargo test — PASS, 121 passed, 0 failed.
- npm test — PASS, 6 passed, 0 failed.
- npm run build — PASS.
- npm run tauri build — PASS.
- MSI: src-tauri/target/release/bundle/msi/Chalk_0.1.0_x64_en-US.msi (75,862,016 bytes / 72.35 MiB).
- NSIS: src-tauri/target/release/bundle/nsis/Chalk_0.1.0_x64-setup.exe (56,010,658 bytes / 53.42 MiB). NSIS is currentUser and is the no-admin installer tested here; the generated MSI WiX package is perMachine.
- The NSIS package was installed over the existing per-user install as a standard user. The app process remained alive for 30 seconds when launched. Required sidecars, DLLs, fonts, and licenses/FFMPEG-LICENSE.txt were present at the installed paths.
- From the installed directory, ffprobe -version passed. A generated JPEG converted to AVIF and probed as AV1 with an avif brand. A generated h264_mf MP4 encoded and probed as H.264. These fixtures and outputs were in a temp folder.
- With an isolated APPDATA profile, app startup wrote the installed executable path to HKCU Run when enabled and removed the value when disabled. The original HKCU Run state was restored afterward.
- A 30-second process CPU-time sample of the installed app reported 0.00%. Task Manager was not available, so this is not the requested Task Manager measurement.
- The existing %APPDATA%\Chalk\settings.json SHA-256 was unchanged. No conversion test read or changed a real user file.

## Desktop checks still unverified

| Check | Result |
|---|---|
| Word to PDF and PNG through hidden WebView2 print | NOT VERIFIED; requires an in-app drop. |
| PDF page images through Windows.Data.Pdf | NOT VERIFIED on the installed app. |
| h264_mf video action | Installed sidecar encode PASS; wheel/drop action NOT VERIFIED. |
| Real Explorer drag onto puck | NOT VERIFIED. |
| More search box focus immediately after drop | NOT VERIFIED. |
| Undo output to Recycle Bin and restore | Rust undo tests passed; real Recycle Bin restore NOT VERIFIED. |
| Cancel long in-app encode and confirm no .part file | Cancellation/cleanup tests passed; live UI action NOT VERIFIED. |
| Puck position at 100% and 150% DPI; Show desktop strip | NOT VERIFIED. |
| Settings corner movement and persistence after UI change/restart | Serialization and Run-key tests passed; real panel/restart behavior NOT VERIFIED. |
| Tray and puck visible after installed app launch | Process survived 30 seconds; visibility NOT VERIFIED. |
| Idle CPU in Task Manager after 30 seconds | NOT VERIFIED in Task Manager; process sample was 0.00%. |
| Phase 8 real-desktop screenshots | NOT COMPLETE; no screenshots/phase-8-*.png files exist. |

## Visual audit

Stored screenshots are earlier headless or Wine captures, not real-desktop QA. The More and More-search screenshots show 17 actions and are stale: this PC currently offers 19, including OCR and Searchable PDF. There is no Settings screenshot. The Wine wheel collage has straight-edged arcs and cannot establish how the native Windows wheel looks.

Two mockup differences follow the written rules: the Settings mockup shows muted switches for locked rows, while SPEC requires text; the mockup uses an italic serif Settings title, while AGENT.md restricts Fraunces italic to the makes caption and Done. The image wheel mockup says ALL 61, while AGENT.md/SPEC require All actions.

## Known limits and remaining work

- HEIC remains hidden because this PC lacks a usable WIC HEIF/HEVC encoder.
- Remove background remains hidden because no redistributable local ONNX runtime/model is bundled.
- Word to PDF/PNG is simplified HTML printing, not full Word layout.
- The existing Rust test writes screenshots/phase-2-wheel.png; restore that generated artifact after running the test suite.
- Restore the Windows Computer Use native pipe, then finish the desktop checklist, capture the Phase 8 screenshots, inspect Settings/corner behavior, and run one installed photo, video, PDF, and Word action. Do not mark visual QA complete until these pass.

## Tray hint card (branch `tray-hint-card`, PR into `finish-phases-7-8`)

What changed:
- **Hint card** (`src/cards/HintCard.tsx`, surface `hint`): "Drop a file on the puck" and a Settings button. Shown by tray left-click, a click on the puck, or a second launch of the app (`app.rs` posts `WM_CHALK_SHOW_HINT` to the running puck window). It never replaces a progress, question, More, done or error card; if Settings is open it only takes focus.
- **Close rules** (`src/App.tsx`, `src/lib/away.ts`): hint and Settings close on Esc and on click-away (window blur, ignored for the first 600 ms after opening because the tray can take focus back). Hint also closes after 4 s, paused while the mouse is over it.
- **Pause** (`tray.rs`, `Overlay::set_visible`): tray menu is Settings, Pause, Quit. Pause hides the puck window for this session only (not saved); the item reads Resume. The hint card in the paused state says "The puck is paused" with Resume and Settings.
- **Puck click** (`overlay/window.rs`): press and release on the puck window, with `SetCapture`, fires one click. A press that ends outside the puck is not a click. The drag-and-drop code is not changed.
- SPEC §7 said right-click: Settings, Quit. It is now Settings, Pause, Quit by owner request.

Windows test checklist (not run on a real desktop yet):
- [ ] Left-click the tray icon: hint card appears above the puck, no product name on it. It hides after about 4 s.
- [ ] Hover the card: it stays. Move away: it hides after about 4 s.
- [ ] Esc closes the hint card. Clicking the desktop closes it. (If it vanishes at once after a tray click, the 600 ms grace in `away.ts` is too short.)
- [ ] Click the puck (no drag): same card appears.
- [ ] Settings button on the card opens Settings. Esc closes Settings; clicking the desktop closes Settings.
- [ ] Drag a file from Explorer to the puck: wheel still opens, drop still works, no hint card flashes.
- [ ] While a job runs (progress card up), click the puck and the tray: the progress card stays.
- [ ] Right-click tray: Settings, Pause, Quit. Pause hides the puck; Explorer can no longer drop on the corner; the item now says Resume.
- [ ] While paused, left-click tray: card says paused, Resume brings the puck back and the menu item says Pause again.
- [ ] Start Chalk a second time (double-click the exe or Start menu): the first copy shows the hint card; no second tray icon; no error dialog.
- [ ] Quit from the tray while paused works. Restart: puck is visible (Pause is not remembered).
- [ ] Puck click at 150% DPI and in each of the four corners lands on the puck.


## UX launch/drop/hide fixes (branch `ux-launch-drop-hide`, PR into `main`)

What changed:
- **Fix 1**: NSIS finish page shows a ticked "Launch Chalk" checkbox (`src-tauri/windows/installer-hooks.nsh`, `NSIS_HOOK_PREFINISHPAGE`; silent `/S` installs skip it). First run (`settings.first_run_done`) opens a welcome card (Got it / Settings, 12 s), plays a 250 ms corner slide-in + 600 ms double yellow-ring pulse (`PuckMotion`) and sends one Windows toast; "Show me how" in the tray replays it. Later launches show only the puck; a second launch still shows the hint card.
- **Fix 2**: an invisible ~220-DIP catch zone arms via raw input once any drag passes the system drag threshold (suppressed when paused or hidden); `DragEnter` opens the wheel immediately with deferred `DragLeave` handoff across `catch`/`wheel`/`puck`. The wheel rotates toward the drag entry (`aimed_wheel_start_deg`), syncs corner changes, picks tiles by closest angle with 8° hysteresis (`select_tile`), and runs fan-out / drop-pulse / collapse animations via a `DwmFlush()` vsync ticker that only runs while animating.
- **Fix 3**: puck auto-hides after 8 s idle (`auto_hide_idle`, default on) into a 6-DIP yellow sliver and slides out in 150 ms on sliver hover or drag start; Hide puck persists (`hide_puck`), syncs live to open Settings (`ui://settings`), and blocks drops; puck right-click shows a native menu (Hide puck / Pause / Settings / Quit Chalk); Ctrl+Alt+C toggles the puck (editable in Settings, conflicts shown via `get_shortcut_status`); Quit confirms only while a conversion runs, cancels active jobs, and kills FFmpeg sidecars first.

Windows test checklist (not run on a real desktop yet):
- [ ] Fresh install with "Launch Chalk" ticked: 250 ms slide-in + double pulse cue, welcome card, one toast. Second start: puck only. `/S` install: no launch.
- [ ] Drag a file from Explorer toward the corner at 100/150/200% DPI, all four corners, two monitors: wheel opens before the cursor reaches the puck; one short move highlights a tile; drop pulses and starts the job. DragLeave/Esc collapses cleanly.
- [ ] Idle 8 s: puck slides into 6 px yellow sliver; hovering the sliver or starting a file drag slides it out in 150 ms. Settings toggles for auto-hide and Hide puck persist across restart.
- [ ] Right-click the puck: menu at cursor with Hide puck / Pause / Settings / Quit Chalk. Ctrl+Alt+C toggles; a conflicting shortcut shows the error in Settings.
- [ ] Quit with a running conversion asks "Quit anyway?"; without one it exits and kills sidecars.
