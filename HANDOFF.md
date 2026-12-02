# Handoff

Phase 2 is done. Do not start Phase 3 until the owner says so.

## Now

Phase 2 complete: native `IDropTarget` on the puck and wheel, the image radial wheel from `mockups/wheel.png`, hover lift/yellow highlight, Fraunces caption, a shell-backed drag thumbnail, and drop logging. No conversion or card window yet.

## Works

- **Drop path (`src-tauri/src/overlay/drop_target.rs`, `window.rs`):**
  - `RegisterDragDrop` on the puck and wheel HWNDs; `RevokeDragDrop` on shutdown.
  - `DragEnter` reads `CF_HDROP` (falling back to `FileNameW`) only; never reads image/video bytes and never touches WebView2/JS/IPC.
  - `DragEnter` detects the file kind with `catalog::kind_of`; unknown or mixed drags stay hidden with `DROPEFFECT_NONE`.
  - `DragOver` converts the screen point to DIPs, hit-tests the wheel, repaints on hover change, and moves the thumbnail every message. Effect is `COPY` only over an enabled tile; `NONE` on hub, gap, or disabled tile.
  - `DragLeave` hides the wheel and thumbnail and returns the puck to idle. Esc is left to Explorer.
  - `Drop` re-reads the path list (never trusts a stale list), resolves the tile, logs `chalk: drop action <Action> on N file(s): ...`, and hides. Hub/gap/disabled drops do nothing.
  - All callbacks run on the UI thread. `Rc<RefCell<WheelUi>>` is used deliberately instead of `Arc<Mutex<_>>`; OLE calls the target on the STA that registered it.
- **Wheel (`src-tauri/src/overlay/paint.rs`, `catalog.rs`, `geometry.rs`, `hit.rs`):**
  - Image wheel: JPG, PDF, WebP, Compress, More, 1 MB, 100 KB, 50 KB at 45° each, starting at 12 o'clock so 100 KB lands at 9 o'clock as in the mockup.
  - Resting radius 214 DIP, active radius 226 DIP, inner radius 98 DIP, 2° half-gap. Hover tile fills `#F4D35E`, text goes slate, label shifts 4 DIP outward.
  - Dashed chalk guide near the outer edge on resting tiles; hub disc + dashed inner ring + 60 DIP Chalk mark with the yellow dash at 180°.
  - Caption uses Fraunces italic 21 in yellow plus the hand-drawn underline. Active caption is `makes photo-100kb.jpg`.
  - More is labelled `All actions` (not `All 61`).
  - Hit-test uses the resting `WHEEL_R1_DIP` so the grown active tile does not steal the neighbouring hover.
  - Unit tests cover 8-tile and 6-tile wheels, gaps, hub, outside radius, tile mapping, catalog captions, naming, geometry, and the 150% DPI puck layout.
- **Drag thumbnail (`src-tauri/src/overlay/thumb.rs`, `paint.rs`):**
  - `IShellItemImageFactory::GetImage` gets the same shell thumbnail Explorer caches, decoded through WIC into a D2D bitmap.
  - Painted as a 6°-rotated 96×72 DIP card with a 3 DIP chalk border, soft shadow, yellow `+` badge, and a `Space Mono` filename tag beneath it.
  - Thumb HWND is `WS_EX_TRANSPARENT` and is *not* a drop target; the wheel underneath handles the drag. The wheel window covers the puck so moving from the puck to the wheel never crosses a dead gap.
- **Fonts (`src-tauri/src/overlay/fonts.rs`):**
  - DirectWrite private collection loaded from the bundled Fraunces, Atkinson Hyperlegible, and Space Mono files, with the `Fraunces` → `Fraunces 9pt` alias.
  - Fraunces italic is used only for `makes ...`; UI labels are Atkinson; sizes and sublabels are Space Mono.
- **Puck (unchanged Phase 1 behaviour):**
  - Direct2D `ID2D1DCRenderTarget` + premultiplied DIB + `UpdateLayeredWindow`; idle/live/error states via `WM_CHALK_SET_PUCK`.
  - `WM_DPICHANGED`, `WM_DISPLAYCHANGE`, and `WM_SETTINGCHANGE` still reposition/reflow the puck.
- **Checks run at the end of this phase:**
  - `cargo test`: **62 passed, 0 failed**.
  - `cargo clippy --all-targets -- -D warnings`: **0 warnings**.
  - `cargo build`: **pass**.
  - `npm run build`: unchanged from Phase 1; no frontend source changed in Phase 2.

## Does not work / limitations

- **No conversion yet.** A drop logs the action and hides the wheel; no output file is written. That is Phase 3.
- **No real Explorer drag was automated in this harness.** The native target is registered and the wheel/drop paths are exercised by in-process hooks and unit tests, but the DoD still needs one manual drag of `photo.png` from Explorer on the interactive desktop.
- **Wheel centre differs from the SPEC §4 sentence.** The SPEC says the wheel centre is the puck centre; the mockup shows it inset inward so the caption and full ring fit on screen. Implemented per the mockup: wheel centre at `work.right - 260 DIP`, `work.bottom - 254 DIP`; confirmed against `mockups/wheel.png` (1440×900, 48 px taskbar → 1180, 598).
- **Thumbnail is loaded synchronously on DragEnter.** A large/network/slow file could briefly stall the drag thread while the shell renders the thumbnail. Acceptable for Phase 2; move it behind a tiny cache or an async prewarm if it shows up in Phase 3.
- **More does not open a panel yet.** Dropping on More logs `More`; the panel is Phase 6. Other enabled tiles log their action too, by design until Phase 3.
- **Drop effect on an inert drop.** `DragOver` returns `DROPEFFECT_NONE` for hub/gap/disabled, so Explorer normally never calls `Drop` there. If it does, the wheel hides with no action and the effect stays `NONE` (not `COPY` as the step-5 shorthand in §8.2 could be read).
- **No grain/turbulence.** Solid slate/board fills plus dashes match geometry, colours, and fonts; the SVG grain is still optional.
- **No mid-drag display-change reflow.** The puck keeps its position during a drag; a monitor/work-area change while the wheel is open is not re-laid out.
- **Thumbnail preview quality** depends on the shell thumbnail cache; the saved screenshot uses a small generated landscape placeholder, not the user's file.
- `src-tauri/icons/icon.icns` and unused Store/Square logos are still stock Tauri placeholders; the Windows `.ico`/PNG icons are the Chalk mark.

## Encoder shipped

- Unchanged from Phase 0: **`h264_mf`** (Windows Media Foundation H.264) via BtbN LGPL shared FFmpeg (`libopenh264` fallback). See `NOTICE`.

## Screenshot

- `screenshots/phase-2-wheel.png` — the real layered wheel + drag thumbnail + live puck captured with `BitBlt` from the screen at 96 DPI, over a test-only opaque matte so the caption is readable. Compare with `mockups/wheel.png` and `mockups/wheel-crop.png`.
- `screenshots/phase-1-puck.png` — Phase 1 puck capture.

## Next step

Phase 3 only, when asked: job manager + image `Fit under 100 KB` end to end. Run the FFmpeg sidecar with `h264_mf` for video later; for the image wheel, produce `photo-100kb.jpg` next to the untouched original, enforce the 100 KB ceiling, show the progress card during the job and the done card with real sizes, and add Open / Show in Explorer / Copy. Keep the original byte-for-byte unchanged (test it).

## Notes / questions

- The wheel window covers the puck (`wheel_window_rect` unions the wheel, caption, shadow, and puck). Do not shrink it to the ring only: the drag would fall into a dead gap while moving from the puck to the wheel.
- The thumb window sits above the wheel in z-order but is `WS_EX_TRANSPARENT`; `WindowFromPoint` skips it, so the wheel remains the effective drop target.
- `D2DPainter::render_target()` exists only to create the thumbnail bitmap outside a draw pass; it is the same `ID2D1DCRenderTarget` cast to `ID2D1RenderTarget`.
- The screenshot test creates a temporary backdrop window; production never creates it. Its generated landscape is only a placeholder for the thumbnail.
- `paint.rs` draws the active tile at 226 DIP but hit-tests at 214 DIP; see SPEC §8.3.
- Phase 2 tests are 62 total, up from 31 at Phase 1.
