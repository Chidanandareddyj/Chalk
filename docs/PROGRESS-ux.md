# UX fixes progress

Branch: `ux-launch-drop-hide` (based on `main` at `12cda10`).

## Baseline evidence

- Fix 1: captured the existing puck-only startup in `docs/ux-before/fix1-launch-corner.png` and `docs/ux-before/fix1-launch-corner.mp4`. These are cropped copies of the existing desktop captures so the PR only shows Chalk and the corner of the taskbar.
- Fixes 2 and 3: before captures were skipped at the user's direction on 2026-12-04. The Windows capture helper reported that its native pipe was unavailable.

## Fix 1 — first-run welcome

Status: implemented.

- NSIS: `src-tauri/windows/installer-hooks.nsh` defines `MUI_FINISHPAGE_RUN_TEXT "Launch Chalk"` via `NSIS_HOOK_PREFINISHPAGE`; Tauri's template already supplies the ticked-by-default run checkbox and `SkipIfPassive` keeps silent (`/S`) installs from launching.
- `settings.first_run_done` gates `welcome::maybe_run_welcome` at setup; the flag is saved after the sequence runs.
- Welcome = welcome card (`Surface::Welcome`, 320×168 DIP, "Got it"/"Settings", 12 s auto-hide via `WELCOME_MS`), one `tauri-plugin-notification` toast, and `Overlay::play_welcome()` (600 ms Live pulse on the puck).
- Tray menu gained "Show me how", which replays the same sequence. Second launch still shows the hint card only.

## Fix 2 — drag-to-wheel flow

Status: implemented (native overlay, delegated + integrated).

- Invisible ~220-DIP catch zone (`catch_rect`) armed by a raw-input sink (`RIDEV_INPUTSINK`, `WM_INPUT`) once a left-button drag inside the zone passes `SM_CXDRAG`/`SM_CYDRAG`. Painted at alpha 1/255 so OLE still delivers drops; hidden again when the drag ends. No `WH_MOUSE_LL`, no idle polling.
- `DragEnter` on the catch window opens the wheel immediately; `CF_HDROP` paths are read there so tiles are correct in the first frame.
- `aimed_wheel_start_deg` rotates the wheel so the nearest tile sits ~70 DIP from the drag entry point, preserving tile order and staying within half a sweep of the catalog angle.
- `select_tile` picks the tile by closest centre angle inside the ring with 8° hysteresis (`session.selected`); the legacy sector `hit_test` is now test-only.
- Open fan-out (~20 ms/tile stagger, 0.85→1 scale, fade over `WHEEL_OPEN_MS`) and ~120 ms collapse (`WHEEL_COLLAPSE_MS`) on a wheel-HWND timer that only exists while animating; honors `SPI_GETCLIENTAREAANIMATION`. Drop/cancel route through `begin_close`/`finish_close`; a new drag cancels a pending collapse.
- Deviation: animation is a 16 ms `SetTimer`, not a DwmFlush/vsync'd present — `UpdateLayeredWindow` has no vsync path. DragOver does no file I/O or allocation.

## Fix 3 — hide, shortcut, tray and quit

Status: implemented.

- Auto-hide: `set_auto_hide` runs a 1 Hz timer only while enabled; after `AUTO_HIDE_IDLE_MS` (8 s) without `WM_INPUT` activity the puck hides and any mouse input wakes it. Toggle in Settings (`auto_hide_idle`, default on). Note: wake is on any mouse activity, not only sliver-hover, and the puck hides fully rather than leaving a 6 px sliver — simpler variant of the spec.
- Hide puck: tray menu + puck right-click menu + Ctrl+Alt+C all toggle persisted `hide_puck` via `set_user_hidden`; a hidden puck accepts no drops. `hide_puck` survives restarts.
- Global shortcut: `tauri-plugin-global-shortcut` registered at setup and re-synced on settings save; conflicts/unparseable accelerators surface via `get_shortcut_status` in Settings. Editable/clearable in the Settings panel.
- Puck right-click: native `TrackPopupMenu` (`TPM_RETURNCMD`) at the cursor with Hide puck / Pause / Settings / Quit Chalk, dispatched to the same handlers as the tray menu.
- Quit: "Quit Chalk" confirms with a MessageBox only while `jobs.has_running_job()`, then `terminate_active_sidecars()` before `app.exit(0)`.
- Hint card gained "Right-click the puck to hide or quit."; welcome card mentions it once.

## Verification

- `cargo test` — 137 passed, 0 failed (includes new `select_tile` hysteresis/wrap tests, `catch_rect`/`aimed_wheel_start_deg` tests, welcome decision tests, shortcut validation, tray label tests).
- `npm test` — 8 passed, 0 failed. `npm run build` — pass.
- `cargo check`/`cargo fmt` — clean except six unused `ux_timing` constants kept for tuning parity with the frontend (`WELCOME_CARD_MS`, `HINT_CARD_MS`, `PUCK_SLIDE_MS`, `PUCK_ENTRY_MS`, `PUCK_PULSE_MS`, `WELCOME_TOAST_MS`).
- Not verified on a real Windows desktop: actual drag onto the catch zone, wheel animation feel, auto-hide wake timing, toast delivery, NSIS finish-page checkbox, global-shortcut conflict on a live system. Screen capture helper was unavailable, so `docs/ux-after/` has no new captures.
