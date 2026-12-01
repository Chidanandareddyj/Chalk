# Agent brief: Windows corner file app (Slate UI)

Read `SPEC.md` in full before writing any code. The PNG files in `mockups/` are the only UI source of truth. Do not invent screens, colors, fonts, copy, or actions that are not in SPEC.md or those PNGs.

You are building a Windows 10/11 tray app. A small round slate puck sits in a screen corner. The user drags a file from Explorer onto it. A ring of tiles appears. They drop on a tile. A new file is written next to the original. The original is never changed.

## Non-negotiable rules

1. Do not name or copy the Mac app that inspired this. No mascot, no slurp sound, no "All 61", no Nunito, no sky/shredder wheel. The UI is the Slate mockups only. Do not put a product name on any in-app screen. The installer, tray tooltip, and window title may use the working name.
2. Never require Administrator. Never call ShellExecute "runas". Never write under Program Files at runtime. If the process is elevated, show a plain error and exit; Explorer drag-drop will not work.
3. Never modify, move, or rename the original file. Write a new file next to it. Undo sends only that new file to the Recycle Bin.
4. Never upload a file. No account, no analytics, no network during convert. Offline must work.
5. The drag path is native Win32. No WebView, no JavaScript, no IPC inside DragEnter/DragOver/DragLeave/Drop. Do not use WH_MOUSE_LL. Do not poll the mouse when idle.
6. Do not use Electron, WinUI 3, Flutter, or in-process FFmpeg. FFmpeg is a sidecar process inside a Job Object so Cancel can kill it.
7. Match Slate tokens exactly (SPEC.md §4). Fraunces italic only for the "makes …" caption and the word "Done." Atkinson Hyperlegible for UI. Space Mono for sizes and small labels. Bundle the font files. Do not load Google Fonts at runtime.
8. Photo wheel More tile says "All actions", not "All 61".
9. Work in small commits. One phase per commit series. After each phase, write `HANDOFF.md` with what works, what does not, and the exact next step. Do not start the next phase until the current phase's Definition of Done is true.
10. If something in this spec is ambiguous, pick the option that matches the mockup. If the mockup does not show it, do the safe thing (do not touch the original, do not upload, do not require admin) and write the question in HANDOFF.md. Do not invent a new UI.

## Working name

Working product name: **Chalk**. Crate/package/dir: `chalk`. Replace both if the owner picks another name. Still never draw the name on the puck, wheel, or cards.

## Stack (locked)

- One Rust process, Tauri 2 + React (Vite) for cards only.
- Corner puck + radial wheel: native Win32 layered windows via the `windows` crate. Direct2D + DirectWrite. Own `IDropTarget`.
- Jobs: tokio, FFmpeg sidecar, Job Object. Image work in-process with Rust image crates is allowed. Video/audio always FFmpeg out of process.
- Target: Windows 10 1809+ and Windows 11, x64. Per-monitor DPI aware v2.

## Order of work (do not skip ahead)

See SPEC.md §12. Short version:

0. Repo skeleton, fonts, tokens, `HANDOFF.md`.
1. Native puck in the corner, above the taskbar. Idle does nothing. Tray icon. Not elevated.
2. `IDropTarget` on the puck. DragEnter shows the type-aware wheel. DragOver hit-tests and repaints only the active tile. DragLeave hides the wheel. Drop on a tile starts a job. Drop on the hub or a gap cancels.
3. Photo path end to end: wheel as mockup `wheel.png`, fit under 100 KB, progress card, Done card. Output `photo-100kb.jpg` next to the original.
4. Cancel, Undo, error card, output naming collisions.
5. Video, PDF, Word, audio wheels and their engines.
6. More panel + search for photo (21 actions). Then More lists for other types as specified.
7. Settings (corner, Start with Windows). Locked items are text, not toggles.
8. Pixel-check every screen against `mockups/`. Fix until they match.

## What "done" looks like for the owner

A Windows exe the owner can run without admin. Drag `photo.png` from Explorer to the bottom-right puck, drop on 100 KB, get a new jpg next to it, original unchanged, Done card with Open / Show in Explorer / Copy / Undo. Same for the other file types in the mockups. Idle CPU near zero. Wheel highlight tracks the cursor with no visible lag.

Do not add "fit the form", drag-the-result-out, history, onboarding tours, licensing, or other novelties. Those come later.
