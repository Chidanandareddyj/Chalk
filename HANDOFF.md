# Handoff

## Current status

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
