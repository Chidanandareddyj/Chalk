Tauri sidecar names for Windows MSVC x64:

- `ffmpeg-x86_64-pc-windows-msvc.exe`
- `ffprobe-x86_64-pc-windows-msvc.exe`

Shared LGPL DLLs must sit next to these executables (`avcodec-62.dll` and the rest). The Tauri resource map installs every DLL beside `chalk.exe` and both sidecars; the license is installed under `licenses/`. The Cargo build script also copies DLLs beside `chalk.exe` for development builds.

Source: BtbN `ffmpeg-n8.1-latest-win64-lgpl-shared-8.1`. Restore with `scripts/fetch-ffmpeg.ps1`.
