# Handoff

Phase 1 is done. Do not start Phase 2 until the owner says so.

## Now

Phase 1 complete: native layered Direct2D corner puck (`ChalkPuckWindow`) at bottom-right above the taskbar, DPI/display-change repositioning, and real 8-dash Chalk tray/app icons.

## Works

- **Native layered puck (`src-tauri/src/overlay/window.rs`, `paint.rs`):**
  - Created at startup on the UI thread (`WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED`, `WS_POPUP`, `ex = 0x08080088`, `vis = True`, no taskbar button, `WM_MOUSEACTIVATE` -> `MA_NOACTIVATE`).
  - Direct2D `ID2D1DCRenderTarget` + 32-bit premultiplied DIB + `UpdateLayeredWindow`. Draws the 66×66 DIP slate (`#1A2421`) disc, `#0F1614` 1px border, subtle inner top highlight / bottom shade, soft drop shadow (within 20 DIP transparent padding -> `106×106` DIP window), and the 8-dash Chalk mark (`#EEE9DA` + thicker `#F4D35E` yellow dash at 180° left + center dot).
  - Positioned in the primary monitor work area (`rcWork`), inset 24 DIP from right and 16 DIP from bottom (above the taskbar, clear of the Show desktop strip). Verified on `1366×768` (`rcWork = (0,0)-(1366,720)` at 96 DPI): window rect `(1256,618)-(1362,724)` -> visual 66×66 puck at `(1276,638)-(1342,704)`.
  - Handles `WM_DPICHANGED`, `WM_DISPLAYCHANGE`, and `WM_SETTINGCHANGE` (`SPI_SETWORKAREA`) to reposition and repaint automatically. Also supports `Overlay::set_puck` and `Overlay::set_corner`.
- **DPI & geometry (`src-tauri/src/dpi.rs`, `geometry.rs`):**
  - `dip_to_px`, `px_to_dip`, `window_dpi`, `primary_monitor_dpi`, `primary_work_area`, `puck_rect`, `puck_window_rect`, `puck_center_px`, `Corner`.
- **Tray & app icons (`src-tauri/icons/`, `tray.rs`, `scripts/gen_icons.py`):**
  - Replaced placeholder Tauri icons (`32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, `icon.ico`) with the 8-dash Chalk mark on the `#1A2421` slate disc.
  - `tray.rs` embeds `icons/32x32.png` directly via `include_image!("icons/32x32.png")`.
- **Checks:**
  - `cargo test`: **31 passed, 0 failed** (including `puck_repositions_and_resizes_on_dpi_and_display_change` verifying 150% / 144 DPI `159×159` and `WM_DISPLAYCHANGE` restore, plus 96/144 DPI geometry tests for all 4 corners).
  - `cargo clippy --all-targets -- -D warnings`: **0 warnings**.
  - `cargo build` and `npm run build`: **pass**.

## Does not work / limitations

- No `IDropTarget`, no radial wheel, no cards, no file conversion yet (Phase 2+).
- `src-tauri/icons/icon.icns` and the unused Store/Square logo PNGs remain stock Tauri placeholders; Windows `.ico` and PNG icons are updated.
- Full-desktop screenshot vs `mockups/idle.png` could not be captured from this automated harness because `run_command` executes in an isolated `exebox` desktop (`WinSta0\exebox-...`) where `CopyFromScreen` fails (`The handle is invalid`) and the interactive Explorer taskbar is absent. The rendered `ChalkPuckWindow` itself was captured via `PrintWindow` (`screenshots/phase-1-puck.png`) and verified against `rcWork` coordinates. Run `npm run tauri dev` on the interactive desktop to inspect it live above the real taskbar and verify the Show desktop strip.

## Encoder shipped

- Unchanged from Phase 0: **`h264_mf`** (Windows Media Foundation H.264) via BtbN LGPL shared FFmpeg (`libopenh264` fallback). See `NOTICE`.

## Screenshot

- `screenshots/phase-1-puck.png` — live `PrintWindow` capture of the rendered 106×106 `ChalkPuckWindow` (66×66 DIP puck + shadow margin) from `chalk.exe` at 96 DPI.

## Next step

Phase 2 only, when asked: `IDropTarget` (`RegisterDragDrop` on puck and wheel), `overlay/fonts.rs` (DirectWrite private font collection for Fraunces, Atkinson Hyperlegible, Space Mono), `overlay/hit.rs` (sector hit-test + unit tests), `catalog.rs` (file kind detection + wheel tiles), and Direct2D radial wheel + caption + drag thumbnail ghost (`mockups/wheel.png`).

## Notes / questions

- `HANDOFF.md` Phase 0 note about the stock Tauri tray icon is resolved in Phase 1 (`32x32.png` + `icon.ico` now render the 8-dash Chalk mark).
- `Paint` currently uses solid slate fill + top/bottom inner gradient + soft radial shadow without SVG turbulence noise (`SPEC.md §8.4`: noise is optional; solid slate + dash marks are sufficient if geometry/colors match).
