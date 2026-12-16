# Chalk

Windows 10/11 tray app. A round slate puck sits in a screen corner. Drag a file onto it, drop on a tile, get a new file next to the original. The original is never changed.

Working name is Chalk. The name is not drawn on the puck, wheel, or cards.

## How to build

Prerequisites on Windows x64:

- Node 24 LTS
- Rust stable (`x86_64-pc-windows-msvc`)
- Visual Studio 2022 Build Tools with the MSVC C++ workload
- WebView2 Runtime (ships with Windows 11 and current Edge)

```
npm ci
cargo build --manifest-path src-tauri/Cargo.toml
npm run tauri dev
```

`cargo build` compiles the Rust crate. `npm run tauri dev` starts the tray process with no main window.

## Windows verification

Run `npm run verify:windows` from a regular user session on a Windows desktop after `npm ci`. It runs the frontend tests and build, runs the Rust tests serially, then builds the per-user NSIS installer in `src-tauri/target/release/bundle/nsis/`. It does not install the app.

The native tests briefly open windows and exercise the Recycle Bin using temporary files. To keep the wheel screenshots, set `CHALK_SHOT_DIR` to a dedicated output directory before running them. Otherwise the temporary screenshot is cleaned up with its test fixture. See `HANDOFF.md` for the remaining Explorer and DPI checks.

## Sidecars

FFmpeg and ffprobe are LGPL shared builds in `src-tauri/binaries/`, named for Tauri:

- `ffmpeg-x86_64-pc-windows-msvc.exe`
- `ffprobe-x86_64-pc-windows-msvc.exe`

plus the matching `av*.dll` / `sw*.dll`. Confirm with:

```
src-tauri\binaries\ffmpeg-x86_64-pc-windows-msvc.exe -version
```

If the binaries are missing, run `scripts/fetch-ffmpeg.ps1`.

Encoder for MP4: Windows Media Foundation via FFmpeg `h264_mf`. Not libx264. See `NOTICE`.

## Spec

Read `AGENT.md` then `SPEC.md` before changing behaviour. PNG files in `mockups/` are the UI source of truth. `chalk-build-spec/` is the original spec pack; leave it in the tree.
