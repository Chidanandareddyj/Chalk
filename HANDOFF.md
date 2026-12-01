# Handoff

Phase 0 is done. Do not start Phase 1 until the owner says so.

## Now

Phase 0 complete: Tauri 2 + React + TypeScript + Vite skeleton named `chalk`. Tray-only process. No puck yet.

## Works

- `cargo build` (Rust 1.100.1, `x86_64-pc-windows-msvc`)
- `npm run tauri dev` (Vite on :1420, then `chalk.exe`)
- App starts with no main window. The only visible HWND is a 16×16 Tao event-target, not a UI window
- Tray icon with tooltip `Chalk` and a **Quit** item. Left-click opens the same menu. Quit exits
- Process refuses to run elevated (`OpenProcessToken` + `TokenElevation`). MessageBox then exit, before UI
- Named mutex `Local\ChalkSingleInstance`. A second launch exits; the first stays. Phase 0 has no settings window to focus
- Fonts bundled in `src-tauri/assets/fonts/` (Fraunces italic variable, Atkinson Hyperlegible 400/700, Space Mono 400/700) plus OFL text
- `src/tokens.css` uses the Slate colours from SPEC.md §4
- Empty overlay module layout: `window`, `paint`, `drop_target`, `hit`, `fonts`
- FFmpeg / ffprobe sidecars with shared DLLs. `ffmpeg -version` runs

## Does not work

- No puck, no wheel, no cards, no convert. That is Phase 1+
- Second instance does not tell the first to open Settings (Settings is Phase 7). It just exits
- Tray icon is still the default Tauri 32×32 PNG, not the chalk mark. Not drawn on the puck
- `src-tauri/binaries/*.dll` are large (avcodec ~90 MB). Restore with `scripts/fetch-ffmpeg.ps1` if they are missing
- Card components exist as `return null` stubs so the folder layout matches SPEC.md §5. They are not screens

## Encoder shipped

- **MP4 video: `h264_mf`** (Windows Media Foundation H.264). This is what we will ship
- FFmpeg: BtbN **LGPL shared** `n8.1.3-1018-g945159fc5b-20261130`, `ffmpeg-n8.1-latest-win64-lgpl-shared-8.1`, `--disable-libx264 --disable-libx265 --enable-libopenh264 --enable-version3`
- `libx264` is **not** in this binary. `libopenh264` is present as an LGPL fallback if `h264_mf` fails on a machine later
- See `NOTICE` and `src-tauri/binaries/FFMPEG-LICENSE.txt`

## Screenshot

- `screenshots/phase-0.png` — taskbar while the tray process is running (no main window, no puck)
- `screenshots/phase-0-tray-icon.png` — overflow flyout; the selected icon is the placeholder Tauri mark (Chalk)

## Next step

Phase 1 only, when asked: native layered puck, 66 DIP, bottom-right above the taskbar, idle mark, DPI 100% and 150%, display-change reposition. Screenshot next to `mockups/idle.png`. Do not start drop/wheel.

## Notes / questions

- `chalk-build-spec/` is the original spec pack and must stay in the tree. Root also has copies of `AGENT.md`, `SPEC.md`, `mockups/`, `src-ref/` as SPEC.md §5 describes. Do not delete either
- `create-tauri-app --force` on the repo root previously wiped untracked files. Never use `--force` or recursive delete on this repo again
- Tray still uses the stock Tauri icon. Replace with the 8-dash mark when we have a D2D painter in Phase 1, or sooner if the owner wants a PNG
- Fraunces is the Google Fonts variable italic (`Fraunces-Italic[SOFT,WONK,opsz,wght].ttf`) renamed to `Fraunces-Italic.ttf`. Weight 500 is on the axis. If DirectWrite in Phase 1 will not pick weight 500 from the variable file, swap in a static 500 italic
