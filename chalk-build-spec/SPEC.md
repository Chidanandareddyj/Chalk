# Chalk: Windows corner file app. Build spec

Working name **Chalk** (crate `chalk`). Change both if another name is chosen. Date of this spec: 1 Dec 2026. Status: design locked (Slate mockups). No app code exists yet. This document is written so a smaller coding model can implement it without inventing product decisions.

Companion files in this folder:

- `AGENT.md`: paste this into the coding agent first.
- `mockups/`: every Slate screen as PNG. Source of truth for look and copy.
- `src-ref/`: Python that generated the mockups (`d2.py`, `d2more.py`, `common.py`). Geometry and copy live here. Do not ship these. Use them to check numbers.

Related Windows apps that already exist, so do **not** copy their UX: OrbitDrop, Chango, Pomelo, Filee, FileFlipper, DragDone. Those open a wheel under the cursor when you hold Shift/Ctrl *during* a drag. This app does not do that. This app is an always-on corner puck. You drag onto the puck. No modifier key. No mouse hook.

---

## 1. What it is

A resident Windows tray app with no main window and no taskbar button.

1. A 66×66 DIP round **puck** sits in one screen corner, just inside the monitor work area (above the taskbar if the corner is at the bottom).
2. User drags one or more files from Explorer (or the desktop) onto the puck.
3. On drag enter, a **wheel** of separate slate tiles appears around the puck. Tiles depend on the file type. A yellow caption above the wheel reads `makes <output-name>`. A tilted thumbnail of the file follows the cursor, with a yellow `+` badge.
4. Moving the cursor over a tile turns that tile yellow and lifts it outward. The caption updates.
5. Dropping on a tile starts the job. Dropping on the hub, on a gap, or leaving the wheel cancels. The original drag can also just continue if they leave.
6. A **progress** card appears above the puck: "Working · N file(s)", elapsed `m:ss`, what it is doing, `src → dst`, a chalk bar, percent, **Cancel**.
7. On success, a paper **Done** card: "Done.", a badge if it was a size target, output name, "Saved next to X. Original unchanged.", old size struck through in pink, arrow, new size highlighted in yellow, buttons **Open**, **Show in Explorer**, **Copy**, **Undo**. Close X.
8. On failure, a pink **Didn't finish** card. Original unchanged. **Try again**, **Show file**, **Dismiss**. No error codes on the card.
9. **More** is a small panel above the puck, not a full window. Search, grouped actions, Enter runs the yellow row.
10. **Settings**: which corner, Start with Windows, and a privacy line. No account, no price, no license screen in v1.

Everything runs on the PC. No upload. No admin.

## 2. What v1 includes, and what it does not

**Build all of this (the mockups):**

| Area | Scope |
|---|---|
| Puck | Idle, live (yellow ring while dragging), error (pink ring). Mark: 8 chalk dashes in a ring, one yellow. |
| Image wheel | JPG, PDF, WebP, Compress, More, 1 MB, 100 KB, 50 KB. Sample in mockup: `photo.png` / 2.4 MB, 100 KB active, caption `makes photo-100kb.jpg`. |
| Image More | 21 actions, listed in §6. Search. Keyboard. |
| Video wheel | MP4, GIF, MP3 (audio only), Compress, More, 25 MB, 10 MB, 20 MB. `intro.mp4` 20.3 MB. |
| PDF wheel | JPG (each page), PNG (each page), Text, Password, More, Merge, Compress, Split. `resume.pdf` 186 KB. |
| Word wheel | 6 tiles, not 8: PDF, Text, HTML, PNG, ZIP, More. `notes.docx`. |
| Audio wheel | M4A, WAV, FLAC, Trim, More, Join, MP3, Even out. `talk.m4a` 8.6 MB. |
| Progress / Done / Error | As mockups. |
| Settings | Four corners. Start with Windows. See §7 for the two locked rows. |
| Tray | Icon, Open settings, Quit. Tooltip can be the name. |
| Autostart | HKCU Run, no admin. |

**Do not build in v1:**

- "Fit the form" (paste an upload rule).
- Drag the Done file out into a browser. Done.Copy puts the file on the clipboard; drag-out is later.
- History page, onboarding fake-drag, sounds, license, updater UI, account.
- Excel, Markdown, CSV, archives (zip/7z/tar/dmg), ICNS, PSD, SVG, JPEG 2000, TGA, EXR, app icon set.
- Global "wheel under cursor" and any `WH_MOUSE_LL` hook.
- Explorer context menu. Later, maybe.

**Judgement calls already made (do not reopen them):**

- Photo More tile label is **All actions**, not All 61. Other wheels already say All actions.
- Settings rows "Open the wheel when a file reaches the corner" and "Save new files next to the original" are **not toggles**. Render them as two lines of muted text under the real toggle. They are always on.
- **Merge** on the PDF wheel is shown only when the drag contains **two or more PDFs**. For one PDF, that tile is **Split** still present; replace Merge with a second useful tile? No. For one PDF keep the 8-tile layout from the mockup but disable Merge visually (muted tile, caption `needs more than one PDF`) OR swap Merge for nothing and keep 8 including Merge greyed. Prefer: keep the tile, muted, not droppable. Same for audio **Join**: only enabled when two or more audio files are dragged. Otherwise muted, caption `needs more than one audio file`.
- Video tile **MP4** on an `.mp4` is a re-encode to H.264/AAC `.mp4` (compatible MP4). Caption `makes intro.mp4` would clash, so name it `intro-mp4.mp4` if the source is already `.mp4`. Prefer keeping the tile. Do not replace it with MOV unless told.
- Extra More sizes 200 KB, 500 KB, 2 MB stay in the photo More list. They are easy.
- **Remove background**, **Text (OCR)** and **Searchable PDF** stay in the photo More design. Implement them in phase 6b. v1 rule: do not show an action that cannot run. Do not show a chip that only leads to "Not available yet". Until phase 6b lands, hide those 3, show 18 actions, and the search placeholder says `Search 18 actions`. When they land, it becomes 21. The count on screen must match the chips that are actually shown.
- Word wheel stays at 6 tiles.
- No product name on puck, wheel, or cards.

## 3. Architecture (locked)

### Why

The moment that must feel instant is **while the mouse button is still down**. Explorer will call `DragOver` hundreds of times. That loop must be: Windows → our `IDropTarget` → hit-test math → repaint one tile. No WebView2, no IPC, no JS.

Cards may appear a frame late after drop. That is fine.

Pattern: resident light process, native window already created, idle does nothing, heavy work in another process.

### Process layout

```
chalk.exe  (one process, never elevated)
├── UI thread (STA, OleInitialize)
│   ├── puck HWND          layered, topmost, toolwindow, noactivate
│   ├── wheel HWND         same styles, created at startup, hidden
│   ├── IDropTarget on puck and on wheel
│   └── Direct2D / DirectWrite
├── Tauri / WebView2       one card window, created lazily, hidden with
│                           ICoreWebView2Controller::SetIsVisible(false)
│   React: progress, done, error, more, settings
├── tokio worker           jobs, not on the UI thread
└── child processes        ffmpeg.exe (+ ffprobe) in a Win32 Job Object
```

Tray icon lives on the UI thread. Settings and cards are the WebView2 window, positioned above the puck, not a full-screen app.

### Locked technical choices

| Topic | Choice | Do not |
|---|---|---|
| App framework | Tauri 2, Rust, React, Vite | Electron |
| Overlay | `windows` crate, Win32, D2D, DirectWrite | HTML wheel, WinUI 3, Flutter, GPUI |
| Drop | `RegisterDragDrop` + `IDropTarget` | `WH_MOUSE_LL`, polling, Tauri `onDragDropEvent` for the wheel |
| Window styles | `WS_EX_TOPMOST \| WS_EX_TOOLWINDOW \| WS_EX_NOACTIVATE \| WS_EX_LAYERED` | Activate on drag, taskbar button, WS_EX_TRANSPARENT (click-through) |
| Create overlay | Once at startup, keep hidden | Create the wheel when the drag starts |
| WebView2 | Cards only. `SetIsVisible(false)` when hidden. Create via async Tauri command only | Create any webview during DragEnter/Over/Drop; leave a hidden webview visible to the compositor |
| DPI | Per-monitor v2. Layout in DIPs, hit-test in physical px | Assume 96 DPI |
| Elevation | Refuse to run elevated | Require admin, write to HKLM |
| FFmpeg | LGPL shared build as Tauri sidecar, separate process | Link ffmpeg into the exe, GPL build if you can avoid it |
| Cancel | Job Object, `TerminateJobObject` | Hope the child dies |
| Output | Same folder as original, never overwrite | Write into the original, temp-then-replace the original |
| Undo | `IFileOperation` delete with `FOF_ALLOWUNDO` on the output only | Delete forever, touch the original |
| Fonts | Private fonts from bundled TTF/OTF | Google Fonts URL at runtime |
| Idle | No timers, no hooks, no polling | A 16 ms tick "just in case" |

### Staged fallback (only if native wheel is blocked)

If the coding agent cannot get a layered D2D wheel working after a real attempt, they may temporarily draw the wheel in a **pre-created** Tauri webview that is never created at drag time, using Tauri `onDragDropEvent` positions, and must write in HANDOFF.md that this is the slow path and must be replaced. They must still not create the webview during the drag. Prefer fixing the native wheel. Do not ship the fallback as the plan.

### Why not other stacks

- Electron: extra Chromium, no benefit for a resident tray tool.
- WinUI 3: no public fully transparent window, so a round wheel with gaps will not work.
- Flutter: multi-window, transparency, and drop all need plugins.
- Raw C++: fastest, slowest to write for this owner and for an AI agent.
- A JS wheel inside DragOver: OS → Rust → IPC → JS → layout. Inferred lag, not measured. Do not take the risk on the hot path.

## 4. Visual system (Slate)

Copy from `src-ref/d2.py` and the PNGs. Do not "improve" it.

```
slate   #1A2421   puck fill, chip fill, search field
board   #22302C   tile fill, card fill
line    #3A4A45   tile stroke, borders
chalk   #EEE9DA   primary text on slate
muted   #AAB5AC   secondary text, small labels
yellow  #F4D35E   active tile, caption, live ring, Done highlight
pink    #F4A3A3   error, strike-through of old size
paper   #F7F1E1   Done card
pen     #24324A   Done card text
```

Fonts (bundle OFL files in `src-tauri/assets/fonts/`):

- **Fraunces** italic, weight 500, only for `makes photo-100kb.jpg` and the word `Done.`
- **Atkinson Hyperlegible** 400/700, UI.
- **Space Mono** 400/700, sizes (`100 KB`, `2.4 MB`, `96 KB`, `0:01`, `58%`), group labels in small caps / uppercase tracking.

Mark (puck icon): 8 short chalk arcs around a small dot, the left/down one (180°) yellow and slightly thicker. See `mark()` in `d2.py`.

Puck: 66×66 DIP, circle, slate fill, 1px `#0F1614` border, inner highlight, drop shadow. Sits `right: 24px`, `bottom: workArea.bottom - 16px` from the work area edge (mockup: `bottom: taskbar+16`). Never on the Show desktop strip at the far right of the taskbar. Bottom corners sit *above* the taskbar. Top corners sit just inside the work area, 24px in from the corner.

Wheel geometry (from `d2.py`, DIPs, 8 tiles). Centre of wheel = centre of puck at the moment of DragEnter. Keep that centre fixed while the wheel is open.

```
R0 = 98          // inner radius (hub)
R1 = 214         // outer radius of a resting tile
R1_active = 226  // active tile grows outward by 12
gap = 2.0 deg    // each tile is 45° minus 2° each side → 41° of fill
start = -90 deg  // first tile centred at 12 o'clock, then +45° each
```

8-tile order, clockwise from 12 o'clock, image wheel:

```
0 JPG      Convert     -90
1 PDF      Convert     -45
2 WebP     Convert       0
3 Compress Edit         45
4 More     All actions  90
5 1 MB     Fit under   135
6 100 KB   Fit under   180
7 50 KB    Fit under   225
```

Other wheels: see §6. Word has 6 tiles. For n tiles, sweep = 360/n, still with a 2° gap each side. Word `start = -90 - 120` as in `d2more.py` so the 6 tiles sit the way the mockup does. Recheck against `word-wheel.png`.

Active tile: fill yellow, stroke yellow, text slate. Resting tile: fill board, stroke line, label chalk, sublabel muted, dashed chalk arc near the outer edge.

Hub: circle radius `R0 - 14`, slate, dashed chalk ring inside, the 8-dash mark centred.

Caption: Fraunces italic 21px yellow, centred above the wheel, about 62px above the outer edge. A short yellow handwritten underline between caption and wheel. Copy is always `makes <exact output file name>`.

Drag ghost: the OS already shows Explorer's drag image. Additionally draw our thumbnail near the cursor, rotated 6°, chalk border, filename in a small slate label, yellow circle badge with `+`. Follow the cursor on DragOver. Do not fight Explorer's ghost; place our thumb so it sits like the mockup (offset down-left of the cursor). If the two ghosts feel doubled on a real PC, keep ours (the mockup has it) and note it in HANDOFF.md. Do not remove it without being asked.

Cards sit above the puck with a 14px gap: `bottom = puck.top - 14`. Right-aligned with the puck (`right: 24px`). Widths from mockups: progress ~330, Done ~386, error ~350, More ~440, settings ~560.

Progress bar: full track chalk at 25% opacity, round cap, thickness 8. Fill yellow to percent. Timer `0:08` not `0:81`. Space Mono.

Done card: paper, faint blue ruled lines every 27px (`#D9E2EE`). "Done." Fraunces. Badge e.g. `UNDER 100 KB` when the action was a size target. Old size Space Mono with pink chalk strike. New size large Space Mono with yellow highlighter behind the glyphs (not a box behind the whole line). Buttons: primary **Open** (pen fill, paper text), then ghost pills **Show in Explorer**, **Copy**, **Undo**.

Error card: board card, pink border, pink label `● Didn't finish`, pink ring on the puck. Buttons Try again (pink fill, slate text), Show file, Dismiss.

More panel: title `What should <filename> become?`, muted line `PNG · 2.4 MB`. Search field. Groups with Space Mono uppercase labels and a count. Chips. Footer `Type to filter · ↑↓ to move` and `Enter makes it`. Esc closes. Search match: underline in yellow. Active row: yellow fill, slate text, Enter hint.

Do not use: wood frame, Caveat, Nunito, glassmorphism, purple gradients, a full-screen window, a product wordmark.

## 5. Repository layout

Create with `npm create tauri-app@latest` (Tauri 2, React, TypeScript, Vite), then reshape:

```
chalk/
  AGENT.md
  SPEC.md
  HANDOFF.md                 // agent rewrites this after every phase
  mockups/                   // the PNGs, not shipped
  README.md                  // how to build, how to run, not a marketing page
  package.json
  vite.config.ts
  index.html
  src/                       // React, cards only
    main.tsx
    App.tsx
    tokens.css
    window.ts                // which card to show; listen to Rust events
    cards/
      ProgressCard.tsx
      DoneCard.tsx
      ErrorCard.tsx
      MorePanel.tsx
      SettingsPanel.tsx
    lib/
      format.ts              // 2.4 MB, 96 KB, 0:08  (never 0:81)
      ipc.ts
  src-tauri/
    Cargo.toml
    tauri.conf.json
    capabilities/default.json
    build.rs
    icons/
    assets/
      fonts/Fraunces-Italic.ttf
      fonts/AtkinsonHyperlegible-Regular.ttf
      fonts/AtkinsonHyperlegible-Bold.ttf
      fonts/SpaceMono-Regular.ttf
      fonts/SpaceMono-Bold.ttf
    binaries/
      ffmpeg-x86_64-pc-windows-msvc.exe     // Tauri sidecar naming
      ffprobe-x86_64-pc-windows-msvc.exe
    src/
      main.rs
      lib.rs
      app.rs                 // setup, single instance, refuse elevated
      dpi.rs
      geometry.rs            // DIP/px, corner rect, wheel maths
      overlay/
        mod.rs
        window.rs            // create/hide/move layered HWNDs
        paint.rs             // D2D puck, wheel, caption, thumb
        drop_target.rs       // IDropTarget
        hit.rs
        fonts.rs             // AddFontResourceEx / DWrite private font
      catalog.rs             // file kind → tiles and more actions
      job/
        mod.rs
        manager.rs
        names.rs
        progress.rs
        undo.rs
        shell.rs             // Open, Show in Explorer, Copy, Recycle
      engine/
        mod.rs
        ffmpeg.rs
        image.rs
        pdf.rs
        docx.rs
        audio.rs             // thin, uses ffmpeg.rs
        video.rs             // thin, uses ffmpeg.rs
      settings.rs
      tray.rs
      ipc.rs                 // Tauri commands + events to the card window
```

`tauri.conf.json` must set:

- `"app": { "windows": [] }` or a hidden window that is not shown. No visible main window on launch.
- `"withGlobalTauri"` not required.
- sidecar externalBin for ffmpeg and ffprobe.
- `dragDropEnabled` does not matter for the native HWNDs. Do not rely on it for the wheel.

Cargo features on `windows` crate: at least `Win32_Foundation`, `Win32_Graphics_Direct2D`, `Win32_Graphics_DirectWrite`, `Win32_Graphics_Dxgi`, `Win32_Graphics_Gdi`, `Win32_System_Com`, `Win32_System_Ole`, `Win32_UI_Shell`, `Win32_UI_WindowsAndMessaging`, `Win32_System_JobObjects`, `Win32_Storage_FileSystem`, `Win32_System_Threading`, `Win32_UI_HiDpi`.

## 6. Actions

Identify kind from extension, then from `ffprobe` / file header if the extension lies. A `.jpg` that is actually a PNG still runs as an image if the header says so; use the real kind. If kind is unknown, do not open a fake wheel. Hide the wheel and do nothing to the file (the drag continues). Later we could show a small "Can't use this file" card. Not in the mockups, so do not add it in v1.

### 6.1 Image

Extensions: `png jpg jpeg jfif jpe webp heic heif tif tiff bmp gif ico avif`.

**Wheel (8):**

| Tile | Sublabel | Output name | Engine |
|---|---|---|---|
| JPG | Convert | `{stem}.jpg` | image.rs |
| PDF | Convert | `{stem}.pdf` | pdf.rs one-page PDF of the image at full pixel size |
| WebP | Convert | `{stem}.webp` | image.rs |
| Compress | Edit | `{stem}-compressed.{ext}` | image.rs, keep format if jpg/webp/png, else jpg |
| More | All actions | (opens More after drop) | |
| 1 MB | Fit under | `{stem}-1mb.jpg` | image.rs |
| 100 KB | Fit under | `{stem}-100kb.jpg` | image.rs |
| 50 KB | Fit under | `{stem}-50kb.jpg` | image.rs |

If the source is already `.jpg` and the tile is JPG, name `{stem}-jpg.jpg`. Never `{stem}.jpg` onto the original path.

**More (21 when 6b is done, else 18):**

Convert to: JPG, PDF, WebP, HEIC, AVIF, TIFF, GIF, BMP, ICO.
Fit under a size: 50 KB, 100 KB, 200 KB, 500 KB, 1 MB, 2 MB, Custom size….
Edit: Compress, Resize to exact size…, Remove background.
Read the text: Text (OCR), Searchable PDF.

Custom size and Resize open a small question on the same panel (not a new window style): a number field and a unit, then Enter. Copy should stay in Atkinson/Space Mono. Keep it tiny. If this needs a new mockup, implement a minimal field that still uses Slate tokens and note it in HANDOFF.md.

Search: case-insensitive substring on tile label + sublabel + "kb"/"mb"/"pdf" etc. Show `N of 21`. Arrow keys move. Enter runs. Yellow underline on the match. Placeholder `Search 21 actions` (or 18). Esc closes without running.

### 6.2 Video

Extensions: `mp4 mov mkv webm avi m4v gif` (gif can also be image; if ffprobe says video stream with duration, treat as video).

**Wheel:** MP4 Convert, GIF Convert, MP3 Audio only, Compress Edit, More All actions, 25 MB / 10 MB / 20 MB Fit under.

Names: `{stem}.mp4`, `{stem}.gif`, `{stem}.mp3`, `{stem}-compressed.mp4`, `{stem}-10mb.mp4`, etc. If source is already that name, add the suffix as in §6.1.

v1 video More (define now so the tile is not a dead end):

- Convert to: MP4, MOV, MKV, WebM, GIF
- Audio only: MP3, M4A, WAV
- Fit under: 10 MB, 20 MB, 25 MB, Custom size…
- Edit: Compress, Trim…

Trim opens start/end times. If Trim UI is not built, hide Trim from More (do not show a broken action). The wheel does not have Trim.

### 6.3 PDF

Extensions: `pdf`.

**Wheel:** JPG Each page, PNG Each page, Text Extract, Password Protect, More All actions, Merge Join files, Compress Smaller, Split Into pages.

Names:

- JPG/PNG, one page: `{stem}.jpg` / `{stem}.png`. Several pages: `{stem}-page-1.jpg` … and also? Mockup does not show a zip. Write the page images next to the original, Done card says `N pages`. Do not zip unless asked.
- Text: `{stem}.txt`
- Password: `{stem}-protected.pdf` (user must type a password; question field on the card)
- Merge: `{stem}-merged.pdf` from the first file's folder, only if ≥2 PDFs
- Compress: `{stem}-compressed.pdf`
- Split: `{stem}-page-1.pdf` …

v1 PDF More: the wheel actions plus Fit under 50 KB / 100 KB / 200 KB / 500 KB / 1 MB / 2 MB / Custom if compression can target a size. If size-targeted PDF is unreliable, omit those chips until it works.

### 6.4 Word

Extensions: `docx` only in v1. Not `.doc`.

**Wheel (6):** PDF Convert, Text Convert, HTML Web page, PNG Image, ZIP Archive, More All actions.

Names: `{stem}.pdf`, `{stem}.txt`, `{stem}.html`, `{stem}.png` (page 1; if multiple pages, `{stem}-page-1.png` …), `{stem}.zip` (the docx bytes inside a zip, original still untouched).

### 6.5 Audio

Extensions: `m4a mp3 wav flac aac ogg opus wma`.

**Wheel:** M4A, WAV, FLAC, Trim, More, Join, MP3, Even out.

Names: `{stem}.m4a` etc., `{stem}-trim.m4a` (keep source container unless they picked a format), `{stem}-joined.m4a`, `{stem}-even.m4a` (loudnorm, same format).

Join muted unless ≥2 audio files. Trim needs start/end; if that field is not built, hide Trim from the wheel? The mockup shows Trim on the wheel. Implement a simple start/end field after drop, Slate-styled, or the agent must build it. Do not drop the tile.

### 6.6 Several files at once

v1 rules:

- All images: run the image action on each. Progress `Working · N files`. One Done card at the end listing N outputs, or the last one plus a count. Keep the Done card as in the mockup for N=1; for N>1 say `N files` and the buttons act on the folder (`Show in Explorer` selects all outputs).
- All PDFs: Merge enabled. Other PDF actions run per file, except Merge.
- All audio: Join enabled. Other actions per file, except Join.
- Mixed kinds: do not guess. Cancel the wheel (do not open it). Note in HANDOFF.md. Do not invent a "mixed" wheel.

### 6.7 Output path rules (`job/names.rs`)

```
fn output_path(original: &Path, stem_suffix: Option<&str>, ext: &str) -> PathBuf
```

- Directory = `original.parent()`. If parent is not writable, fail with the error card. Do not write to Temp and call it done. Do not write to the user's Desktop as a fallback unless that *is* the parent.
- File name = `{stem}{suffix}.{ext}` e.g. `photo-100kb.jpg`, `intro-10mb.mp4`, `notes.pdf`.
- If that path equals `original`, add a suffix (`-jpg`, `-mp4`, …) so it cannot be the original.
- If the path exists, use `{stem}{suffix}-2.{ext}`, then `-3`, and so on. Never overwrite.
- Write to a temp name in the same directory (`{name}.part`) then `rename` into place so a crash does not leave a fake "finished" file. On failure delete the `.part`.
- After success, record `(original, output, action_id)` for Undo.

## 7. Settings, tray, autostart

Settings panel as `settings.png`, with the change in §2:

- Title `Settings`, close X, mark.
- **Which corner:** four mini screens with a taskbar drawn in. Options: Top left, Top right, Bottom left, Bottom right. Default **Bottom right**. Selected has yellow border and a dashed gap showing the puck sits above the taskbar.
- Note: `Bottom corners sit just above the taskbar, clear of the Show desktop strip at the far right.`
- Toggle **Start with Windows** / `Rests in the corner when you sign in.` Default on.
- Not toggles, muted text:
  - `Open the wheel when a file reaches the corner. This is how it works, so it stays on.`
  - `Save new files next to the original. Originals are never changed or moved.`
- Footer: `Everything runs on this PC. No account, and no files are uploaded.`

Persist JSON in `%APPDATA%\Chalk\settings.json` (use the final name). Schema:

```json
{
  "corner": "bottom_right",
  "start_with_windows": true
}
```

Autostart: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value name = product name, data = quoted path to the exe. Remove the value when the toggle is off. No Task Scheduler, no HKLM.

Tray: Shell_NotifyIcon. Right-click: Settings, Quit. Left-click: Settings. No balloon spam.

Multi-monitor: place the puck on the **primary** monitor's work area in v1 (`MonitorFromPoint` of the primary, `GetMonitorInfoW` `rcWork`). If the user has the taskbar on another monitor, still use primary in v1 and note it. Recompute on `WM_DISPLAYCHANGE` and `WM_DPICHANGED` and work-area changes (`WM_SETTINGCHANGE` SPI_SETWORKAREA).

Refuse elevated: `OpenProcessToken` + `TokenElevation`. If elevated, MessageBox (this is the one allowed native dialog) "Chalk cannot run as administrator. Explorer will not drop files on it." and exit. Do not draw this in Slate; it happens before the UI.

Single instance: a named mutex. Second launch just focuses/shows settings of the first, or exits. Prefer tell the first instance to show settings.

## 8. Native overlay: how to write it

### 8.1 Window creation (`overlay/window.rs`)

Call from the UI thread at setup, after `OleInitialize`.

```rust
fn create_layered_hwnd(title: &str, dip_w: i32, dip_h: i32, dpi: u32) -> Result<HWND>

fn puck_rect(corner: Corner, work: RECT, dpi: u32) -> RECT
// 66x66 DIP, 24 DIP inset from the right/left work edge,
// 16 DIP inset from the bottom/top work edge.

fn wheel_rect(puck_center_px: POINT, dpi: u32) -> RECT
// Enough to hold R1_active + caption + shadow. Centre stays on the puck centre.

fn show_puck(idle | live | error)
fn show_wheel(state: &WheelState)
fn hide_wheel()
fn destroy_all()
```

Use `CreateWindowExW` with the styles in §3. Class: own `WNDCLASSEXW`, `lpfnWndProc` in Rust, `CS_DBLCLKS` not needed. `SetWindowPos` HWND_TOPMOST, no activate (`SWP_NOACTIVATE`).

Per-pixel alpha: either

- `WS_EX_LAYERED` + `UpdateLayeredWindow` with a D2D bitmap rendered to a DC-compatible BGRA buffer, or
- `D2D1_ALPHA_MODE_PREMULTIPLIED` HWND render target on a layered window with `SetLayeredWindowAttributes` / `UpdateLayeredWindow`.

Pick **UpdateLayeredWindow** from a software or D2D bitmap. It is the well-known path for a round window with holes (the gaps between tiles must be click-through to the desktop *only outside the window*; inside the window, gaps are still our pixels, fully transparent). Hits on fully transparent pixels should not count as a tile; they are "gap", which cancels on drop. The window itself still receives DragOver so we can hit-test.

Do not use `WS_EX_TRANSPARENT` (that sends mouse to whatever is below).

`RegisterDragDrop(puck)` and `RegisterDragDrop(wheel)` at create. `RevokeDragDrop` on destroy.

Hide with `SW_HIDE`. Do not destroy/recreate. Do not move the puck during a drag except to stay on the work area if the display changes.

### 8.2 IDropTarget (`overlay/drop_target.rs`)

Implement `IDropTarget` with the `windows` crate. Keep a `RefCell`/`Mutex` of drag session state. `DragOver` must not allocate heavily, must not wait on tokio, must not call into WebView2.

```rust
struct DragSession {
    paths: Vec<PathBuf>,
    kind: FileKind,
    tiles: Vec<Tile>,          // from catalog.rs
    hover: Option<TileId>,
    cursor_px: POINT,
}

// IDropTarget
fn DragEnter(&self, data: IDataObject, key: MODIFIERKEYS_FLAGS, pt: POINTL, effect: *mut DROPEFFECT) -> HRESULT
fn DragOver(&self, key: MODIFIERKEYS_FLAGS, pt: POINTL, effect: *mut DROPEFFECT) -> HRESULT
fn DragLeave(&self) -> HRESULT
fn Drop(&self, data: IDataObject, key: MODIFIERKEYS_FLAGS, pt: POINTL, effect: *mut DROPEFFECT) -> HRESULT
```

`DragEnter`:

1. `paths = hdrop_paths(data)`. If empty or not files, set effect `DROPEFFECT_NONE`, return.
2. `kind = catalog::kind_of(&paths)`. If none, effect NONE, do not show the wheel.
3. `tiles = catalog::wheel(kind, &paths)` (Merge/Join enabled flags).
4. Show wheel, live puck, hover = tile under cursor or none.
5. `*effect = DROPEFFECT_COPY`. We never move the source. Do not use DROPEFFECT_MOVE.

`hdrop_paths`: `data.QueryGetData` / `GetData` for `CF_HDROP` (`RegisterClipboardFormat` not needed, use `CF_HDROP`). `DragQueryFileW`. Also accept `CFSTR_FILENAMEW` if HDROP is missing. Do not read file bytes on the UI thread beyond a tiny header if you must; extension is enough at enter. `ffprobe` happens after drop if needed.

`DragOver`: convert `pt` (screen px) to wheel centre space. `hit::hit_test`. If hover changed, repaint. Update thumb position. Effect COPY if on a enabled tile, NONE if on hub/gap/disabled tile (so the cursor shows "cannot drop" on Merge with one PDF). Still keep the wheel open.

`DragLeave`: hide wheel, idle puck, clear session.

`Drop`:

1. Read paths again from `IDataObject` (do not trust a stale list).
2. Hit-test. If hub, gap, disabled tile, or no tile: hide, idle, return OK, do nothing to files.
3. If tile is More: hide wheel, open More panel in the card window for these paths. Do not start a convert.
4. Else: hide wheel, `job::manager::start(paths, action)`.
5. Effect COPY.

`QueryContinueDrag` is on the source, not us. Esc is handled by Explorer (drag cancelled → DragLeave). Do not install a keyboard hook to catch Esc.

COM: `#[implement(IDropTarget)]` or manual vtable. The object must stay alive while registered. `CoInitializeEx` / `OleInitialize` on the window thread. Tauri's main thread is fine if you create the HWNDs there.

### 8.3 Hit test (`overlay/hit.rs`)

```rust
pub enum Hit { Hub, Gap, Tile(usize) }

pub fn hit_test(x: f32, y: f32, cx: f32, cy: f32, n: usize, start_deg: f32, r0: f32, r1: f32) -> Hit {
    let dx = x - cx; let dy = y - cy;
    let r = dx.hypot(dy);
    if r < r0 { return Hit::Hub; }
    if r > r1 { return Hit::Gap; } // outside ring, still in window
    let mut deg = dy.atan2(dx).to_degrees(); // screen y grows down; match how you painted
    // Convert to the same angle system used to draw tiles (CSS-like -90 = up).
    let sweep = 360.0 / n as f32;
    let gap = 2.0;
    // For each i, tile covers [start + i*sweep - sweep/2 + gap, start + i*sweep + sweep/2 - gap]
    // If in a gap between tiles, Hit::Gap.
}
```

Get the y-axis right. Direct2D y grows down, `atan2` of (dy, dx) with dy down is not math-class atan2. Write a unit test with the 8 image tiles: a point at 12 o'clock just outside R0 must be JPG; 3 o'clock WebP; 6 o'clock 100 KB; 9 o'clock More. Test Word's 6-tile start too.

Active tile uses `r1 + 12` for *drawing* only. Hit-test uses resting `r1` so the tile does not steal the next tile's hover as it grows. (If that feels tight, hit-test the active tile at r1+12 and others at r1. Prefer stable resting r1. Note it.)

### 8.4 Paint (`overlay/paint.rs`)

```rust
fn paint_puck(rt: &ID2D1RenderTarget, state: PuckState, dpi: f32)
fn paint_wheel(rt, WheelState)  // tiles, hub, mark, caption, underline, thumb, + badge, filename tag
```

Load fonts via DirectWrite private font collection from the bundled files (`IDWriteFactory::CreateCustomFontFileReference` / in-memory loader, or `AddFontMemResourceEx` then the family name). Family names must be Fraunces, Atkinson Hyperlegible, Space Mono.

Draw the dashed chalk arc on resting tiles as in the mockup. Grain/noise is in the HTML via SVG turbulence. A very light noise is optional. Do not spend phase 1 on noise. Solid slate/board fills plus the dash marks are enough if the geometry, colors, and fonts match. Add a subtle noise overlay later if the PNG still looks richer. Do not add a drop shadow so heavy it looks like a different product.

Repaint only when hover, cursor (for the thumb), or state changes. `DragOver` without a hover change still moves the thumb, so repaint the thumb layer. You may split: static wheel bitmap + a small thumb update, if that is easy. Correctness first.

### 8.5 Geometry helpers (`geometry.rs`)

```rust
fn dip_to_px(dip: f32, dpi: u32) -> i32
fn px_to_dip(px: i32, dpi: u32) -> f32
fn primary_work_area() -> RECT
fn corner_puck_rect(corner: Corner) -> RECT
```

DPI from `GetDpiForWindow` after create, and `WM_DPICHANGED`.

## 9. Jobs and engines

### 9.1 Manager (`job/manager.rs`)

```rust
pub struct Job {
    pub id: JobId,
    pub action: Action,
    pub sources: Vec<PathBuf>,
    pub outputs: Vec<PathBuf>,
    pub started: Instant,
}

fn start(sources, action) -> JobId
fn cancel(id)
fn on_progress(id, Progress)      // emit to the card window
fn on_done(id, outputs, src_size, dst_size)
fn on_error(id, message)          // plain English, no HRESULT, no ffmpeg dump
```

One job at a time in v1. If a second drop happens while working, queue it and keep showing the current progress. Do not start a second FFmpeg that fights the first. Simple mutex queue.

Progress card copy:

- Header `Working · 1 file` (or `N files`)
- Title from the action, e.g. `Shrinking to fit 100 KB`, `Converting to PDF`, `Compressing`
- Line `photo.png → photo-100kb.jpg`
- Bar and percent if known; if FFmpeg has no percent yet, still show the timer and an indeterminate yellow pulse. Prefer real percent from `-progress`.
- `Cancel`

Never show a command line on the card.

### 9.2 FFmpeg sidecar (`engine/ffmpeg.rs`)

```rust
fn ffmpeg_path() -> PathBuf  // tauri::process::Command::new_sidecar("ffmpeg")
fn ffprobe_path() -> PathBuf

fn run(args: Vec<OsString>, job: JobId) -> Result<PathBuf>
fn probe(path: &Path) -> Result<Probe>  // duration, width, height, video/audio codec, size
```

Always:

- Create the child in a Job Object assigned to this job. Cancel = `TerminateJobObject`.
- `-y` only on the `.part` path, never on the original.
- `-nostdin`
- `-progress pipe:1` and parse `out_time_ms` / `total` from probe duration to get percent.
- On non-zero exit, map stderr to a short reason. Example from the mockup: if the file is truncated, `Couldn't read intro.mp4. The video stops partway through, so it may be damaged or still downloading. Nothing was made.` Do not paste stderr. Keep a log file in `%APPDATA%\Chalk\logs\` for debugging, never shown on the card.

Hardware encode: optional. Try `h264_nvenc` / `h264_qsv` / `h264_amf` only as a fallback after software works. v1 may use `libx264` only. Do not block v1 on GPU.

**Video recipes** (source `in`, dest `.part`):

```
# MP4 (H.264 + AAC, yuv420p, +faststart)
ffmpeg -i in -map 0:v:0 -map 0:a:0? -c:v libx264 -preset medium -crf 23 -pix_fmt yuv420p -c:a aac -b:a 160k -movflags +faststart -progress pipe:1 out.part

# GIF
ffmpeg -i in -vf "fps=12,scale=480:-1:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse" -loop 0 out.part

# MP3 audio only
ffmpeg -i in -vn -c:a libmp3lame -q:a 2 out.part

# Compress (smaller mp4, keep reasonable quality)
ffmpeg -i in -c:v libx264 -preset medium -crf 28 -pix_fmt yuv420p -c:a aac -b:a 128k -movflags +faststart out.part

# Fit under N MB: binary search CRF or bitrate.
# First estimate: bitrate = (target_bytes * 8 / duration_s) - audio_bitrate, with 5% headroom.
# Two-pass libx264. If still over, lower bitrate and retry, max 3 tries.
# If duration unknown, error card.
```

Fit-under must actually be `<=` the target. Check `metadata.len()` after. If a 10 MB target cannot be met even at very low bitrate (e.g. target smaller than a few seconds of audio), error: `Couldn't fit intro.mp4 under 10 MB.` Original unchanged.

**Audio recipes:**

```
# m4a
ffmpeg -i in -c:a aac -b:a 192k out.part
# mp3
ffmpeg -i in -c:a libmp3lame -q:a 2 out.part
# wav
ffmpeg -i in -c:a pcm_s16le out.part
# flac
ffmpeg -i in -c:a flac out.part
# even out volume
ffmpeg -i in -af loudnorm=I=-16:TP=-1.5:LRA=11 -c:a <same codec as source or aac> out.part
# trim
ffmpeg -ss START -to END -i in -c copy out.part
# if -c copy fails (keyframes), re-encode with the source's codec
# join: concat demuxer list of the inputs, then encode to m4a
```

### 9.3 Images (`engine/image.rs`)

Use a Rust stack. Suggested: `image` crate + `jpeg_encoder` or `mozjpeg` if easy, `webp` / `libwebp`, `png`, `tiff`, `bmp`, `gif`, `ico`. HEIC decode: `libheif` is painful on Windows. Acceptable v1 path: `ffprobe`/`ffmpeg` to decode HEIC/AVIF to PNG in a temp file, then the Rust encoder. Encode HEIC/AVIF via ffmpeg as well if no native encoder. That is still out of process and fine.

```rust
fn decode(path) -> Result<RgbaImage>
fn encode(img, format, quality, path) -> Result<u64>  // returns byte size
fn fit_under(img, target_bytes, out_jpeg_path) -> Result<()>
fn compress(img, src_format, out_path) -> Result<()>
fn resize_exact(img, w, h) -> RgbaImage
fn to_pdf(img, out_path) -> Result<()>  // one page, image at pixel size, 72 dpi or 96, do not upscale
```

`fit_under`:

1. Convert to JPEG (mockup outputs `.jpg` even from `.png`).
2. Binary search quality 20..=92. Optionally downscale if quality 20 is still too big (longest side × 0.85, repeat).
3. Stop when `size <= target` and quality is the highest that fits.
4. If the original is already under the target and the action is "fit under", still produce a JPEG named `{stem}-100kb.jpg` that is under the target. Do not skip and claim success on the original. Do not replace the original.

`compress`: keep format when it is jpeg/png/webp. PNG: recompress (oxipng if you add it, else png crate). JPEG: re-encode around q=75, must be smaller or report that it could not get smaller, and still do not touch the original. If the new file would be larger, fail with `Couldn't make photo.png smaller.` rather than writing a bigger file.

`Resize to exact size…`: width × height, exact, lanczos. Output PNG unless source is JPEG, then JPEG. Name `{stem}-{w}x{h}.{ext}`.

GIF/ICO/BMP/TIFF/WebP/JPG as convert: reasonable defaults, no settings panel.

### 9.4 PDF (`engine/pdf.rs`)

Pick one library and stay on it. Suggested:

- Render pages: `pdfium-render` with a bundled `pdfium.dll`, or `mupdf` if easier to vendor. Need this for JPG/PNG each page.
- Split / merge / password: `qpdf` as a second sidecar is OK (Artifex qpdf is Apache). Or `lopdf` for merge/split. Password protect: qpdf `--encrypt`.
- Text extract: `lopdf` or pdfium text page. If the PDF has no text (scanned), the txt may be empty. Error card: `Couldn't find text in resume.pdf.` Do not pretend OCR unless OCR is implemented.
- Compress: qpdf or rewrite images at lower JPEG quality via pdfium/lopdf. Must be smaller. If not, same "couldn't make smaller" error.

Do **not** use Ghostscript until its license is checked. Do not add it in v1.

Password: the user types it. Do not log it. Do not put it on the command line if qpdf can read it from stdin or an env the log does not print. If the command line would show it, use stdin. Never write the password into HANDOFF.md, logs, or the Done card.

### 9.5 Word (`engine/docx.rs`)

`docx` is a zip of XML.

- **Text:** read `word/document.xml`, emit paragraphs. Good enough for v1.
- **ZIP:** zip the original file as a single entry `{original.file_name}` into `{stem}.zip`. Original stays. This matches the mockup tile "ZIP / Archive".
- **HTML:** convert document.xml to simple HTML, write `{stem}.html`. Images in `word/media/` copied to `{stem}_files/` or embedded. Keep it simple. It will not look like Word. That is OK for v1. Note the limit in HANDOFF.md.
- **PDF and PNG:** need a real layout engine. Options, in order of preference:
  1. If the machine has Word or LibreOffice, call it headless. Do not require the user to install it. If not present, do not show a "install LibreOffice" wizard in v1.
  2. Render the HTML through the already-warmed WebView2 `PrintToPdf` / capture. This is allowed **after drop**, never during drag.
  3. If neither works, hide PDF and PNG from the Word wheel until they work. Then the wheel would not match the mockup. Prefer option 2 so the 6-tile wheel stays.

PNG is page raster of the PDF or of the HTML. Page 1 at a readable resolution (~150 dpi).

### 9.6 Phase 6b engines (hide until they work)

- **Remove background:** ONNX Runtime + a small u2net/rembg-class model, bundled, local, any PC (not Copilot+ only). Output PNG with alpha, `{stem}-nobg.png`. Large download; keep the model in the installer only when this ships.
- **Text (OCR):** Windows.Media.Ocr (`windows` crate) for the installed language. Write `{stem}.txt`. If no OCR language, error card in plain English.
- **Searchable PDF:** OCR then a PDF with the image and invisible text. `{stem}-searchable.pdf`.

### 9.7 Undo, Open, Show, Copy (`job/shell.rs`, `job/undo.rs`)

```rust
fn open(path)            // ShellExecuteW "open"
fn show_in_explorer(path) // SHOpenFolderAndSelectItems / explorer.exe /select,
fn copy_file(path)       // CF_HDROP on clipboard so Ctrl+V in Explorer pastes the file
fn recycle(path)         // IFileOperation::DeleteItem with FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT
fn undo(job)             // recycle every output we created for that job; never the original
```

Show file on the error card: `show_in_explorer(original)`.

After Undo, the Done card closes. Do not also delete anything else in the folder.

## 10. React cards (`src/`)

One Tauri webview, no router library required. Rust emits:

```
event "ui://show"  { surface: "progress"|"done"|"error"|"more"|"settings", payload }
event "ui://progress" { jobId, percent?, title, subtitle, elapsedMs, nFiles }
event "ui://hide"
```

Commands:

```
cancel_job(id)
open_output(path)
show_in_explorer(path)
copy_output(path)
undo_job(id)
dismiss()
try_again(jobId)
run_more_action(paths, actionId)
list_more(paths, query) -> { groups, total }
get_settings() / set_settings()
pick_corner(corner)
```

Position the webview in Rust to the card rect above the puck. The HTML is the card only, with a transparent window background so the rounded slate/paper shape shows. `SetIsVisible(false)` when hidden. Do not leave a 1×1 visible window "for speed".

CSS: `tokens.css` with the §4 colors and font-family names. No Tailwind theme of purple. No shadcn defaults. Hand-write the card CSS to match the PNG. Use the HTML mockups in `src-ref` as a reference for structure; those HTML files also exist next to the PNGs in the original mockup folder if you copy them in. Pixel-compare with a screenshot of the real window vs the PNG.

Copy is already written in the mockups. Do not rewrite it to sound "friendlier". Do not add emoji. Do not add a logo word.

Elapsed format: `m:ss` with the minute, `0:08`. Implement `formatElapsed(ms)` with tests.

## 11. IPC and thread rules

- `IDropTarget` methods run on the UI thread. They may `try_send` a job to a channel. They may not `.blocking_wait` on a job.
- `job::start` shows the progress card by emitting an event. Creating the webview, if needed, is an async command / `app.run_on_main_thread` following Tauri's rule: do not create `WebviewWindow` from a sync command.
- Overlay paint never waits on FFmpeg.
- Settings changes that move the puck happen on the UI thread.

## 12. Build order and Definition of Done

Commit after each phase. Update `HANDOFF.md`. Do not start phase n+1 if phase n is not done.

**Phase 0. Skeleton.** Tauri 2 + React. Fonts bundled. Tokens file. Empty overlay module. `ffmpeg` sidecar present and `ffmpeg -version` runs. App starts, no window, tray Quit works. Not elevated. Mutex. **DoD:** `cargo build` and `npm run tauri dev` work on Windows. HANDOFF.md says so.

**Phase 1. Puck.** Layered puck at bottom-right above the taskbar, 66 DIP, mark drawn, idle. Moves correctly at 100% and 150% DPI. Display change repositions. **DoD:** screenshot on a real Windows PC, next to `mockups/idle.png`. Taskbar Show desktop still works (puck is not on that strip).

**Phase 2. Drop + wheel, no convert yet.** IDropTarget. Drag `photo.png` from Explorer, wheel appears as in `wheel.png` (image tiles). Hover 100 KB turns it yellow and lifts it. Caption `makes photo-100kb.jpg`. Thumb follows. Leave hides. Drop on 100 KB logs the action and hides. Drop on hub does nothing. **DoD:** no JS in the drag path. Hit-test unit tests pass. Screenshot vs `wheel.png` and `wheel-crop.png`.

**Phase 3. Photo job end to end.** Fit under 100 KB actually produces `photo-100kb.jpg` next to the original, size ≤ 100 KB. Progress card during the job. Done card with real sizes. Original byte-for-byte unchanged (test that). **DoD:** screenshot vs `progress.png` and `done.png`. Open, Show in Explorer, Copy work.

**Phase 4. Cancel, Undo, error, names.** Cancel kills the child, deletes `.part`, original unchanged. Undo recycles the output only. Force an error (truncated file) and match `error.png` copy style. Collision names `-2`. **DoD:** tests for `output_path`. Manual check of Recycle Bin.

**Phase 5. Other wheels.** Catalog + paint for video, PDF, Word, audio. Engines as §9. **DoD:** each mockup wheel appears for the sample type. One successful action per wheel. Merge/Join muted on a single file.

**Phase 6. More.** Photo More 18 actions + search + keyboard, match `more.png` and `more-search.png`. Then other types' More lists from §6. Phase 6b OCR / rembg / searchable PDF only if the rest is done.

**Phase 7. Settings.** Corner picker actually moves the puck. Start with Windows writes HKCU Run. Text rows not toggles. Privacy footer. Match `settings.png` plus the text-row change.

**Phase 8. Visual QA.** Screenshot every surface. Compare to mockups. Fix fonts, radii, gaps, the 24/16 inset, yellow lift, paper rules, highlighter, pink strike. Idle CPU: with the app sitting for 30 s, Task Manager should not show a busy process. Record the number; do not invent one.

## 13. Tests the agent must write

- `hit.rs`: 8-tile and 6-tile points, hub, gap, outside.
- `names.rs`: same ext as original, existing file, `-2`, never equals original, suffix `100kb` / `1mb` / `10mb`.
- `format.ts`: `0:00`, `0:08`, `1:05`, `2.4 MB`, `96 KB`, `186 KB`.
- Image `fit_under` on a generated image: result bytes ≤ target.
- Catalog: Merge enabled iff ≥2 PDFs; Join iff ≥2 audio; Word has 6 tiles; image More count matches what is actually implemented.
- Elevation check function (can be tested with a stub).

No test may delete a real user file. Use temp dirs.

## 14. How the owner will review

They will run the exe on a Windows PC and compare it to the PNGs. They will also come back to the person who wrote this spec. So:

- Keep `HANDOFF.md` current.
- Screenshot each phase into `screenshots/phase-N.png`.
- If you diverge from a mockup, say so in one line. Do not silently restyle.

## 15. Licenses to ship

- App code: owner's choice; default MIT is fine unless they say otherwise.
- FFmpeg: use an **LGPL** build, dynamic libs, ship the LGPL notice and source offer as required. Do not enable GPL-only features (`libx264` is GPL. This matters.)

**Stop and read this.** `libx264` is GPL. If you bundle libx264, the app's effective obligations change. v1 options:

1. Use an LGPL FFmpeg with `-c:v libopenh264` or MPEG-4 / VP9 / the Windows Media Foundation encoder via ffmpeg `h264_mf` (`-c:v h264_mf`) which is available on Windows and avoids shipping x264. **Prefer `h264_mf` for MP4** on Windows. If `h264_mf` fails on a machine, fall back to another LGPL encoder, not to a quiet GPL binary.
2. If the owner later accepts GPL, they can switch to libx264. Do not do that silently.

Write which encoder you shipped in HANDOFF.md and in a `NOTICE` file.

- Fonts: OFL. Include the OFL text.
- pdfium / qpdf / onnx: follow their licenses in NOTICE.
- Do not copy source from the Mac app. Do not decompile anything.

## 16. Explicit function list (Rust)

This is the shape. Names may change slightly, but the boundaries may not.

```rust
// app.rs
fn run() -> Result<()>
fn is_elevated() -> bool
fn ensure_single_instance() -> Result<OwnedMutex>

// settings.rs
struct Settings { corner: Corner, start_with_windows: bool }
fn load() -> Settings
fn save(&Settings) -> Result<()>
fn apply_autostart(on: bool) -> Result<()>

// dpi.rs / geometry.rs
fn dip_to_px(dip: f32, dpi: u32) -> i32
fn primary_work_area() -> RECT
fn puck_rect(corner: Corner) -> RECT
fn wheel_window_rect(puck_center: POINT, dpi: u32) -> RECT

// overlay/window.rs
fn create(app: &AppHandle) -> Result<Overlay>
impl Overlay {
    fn set_corner(&self, corner: Corner)
    fn set_puck(&self, PuckState)
    fn open_wheel(&self, DragSession)
    fn update_hover_and_cursor(&self, hover: Option<usize>, cursor: POINT)
    fn close_wheel(&self)
}

// overlay/drop_target.rs
fn hdrop_paths(data: &IDataObject) -> Result<Vec<PathBuf>>
impl IDropTarget for DropTarget { DragEnter, DragOver, DragLeave, Drop }

// overlay/hit.rs
fn hit_test(...) -> Hit

// overlay/paint.rs
fn paint_puck(...)
fn paint_wheel(...)

// overlay/fonts.rs
fn load_private_fonts() -> Result<IDWriteFontCollection>

// catalog.rs
enum FileKind { Image, Video, Pdf, Docx, Audio }
struct Tile { id: ActionId, label: &'static str, sub: &'static str, enabled: bool }
fn kind_of(paths: &[PathBuf]) -> Option<FileKind>
fn wheel(kind: FileKind, paths: &[PathBuf]) -> Vec<Tile>
fn more(kind: FileKind, paths: &[PathBuf]) -> MoreCatalog
fn search_more(cat: &MoreCatalog, q: &str) -> Vec<MoreRow>
fn caption(action: &Action, sources: &[PathBuf]) -> String  // "makes photo-100kb.jpg"
fn output_plan(action: &Action, sources: &[PathBuf]) -> Result<Vec<PathBuf>>

// job/names.rs
fn output_path(original: &Path, suffix: &str, ext: &str) -> PathBuf
fn unique(path: PathBuf) -> PathBuf

// job/manager.rs
fn start(...)
fn cancel(...)
fn undo(...)

// job/shell.rs
fn open, show_in_explorer, copy_file, recycle

// engine/ffmpeg.rs, image.rs, pdf.rs, docx.rs
// as §9

// ipc.rs  Tauri commands listed in §10
```

## 17. Later, not now

Do not implement: fit-the-form checklist, drag the Done file into Chrome, history, learning tile order, Explorer context menu, batch "5 photos to one PDF under 2 MB" beyond the rules in §6.6, sounds, mascot, licensing. The owner will ask for these after the core matches the mockups.
