# Progress log (branch `fix-and-phase-5-6`)

Times are IST (UTC+5:30). Newest at the bottom.

## 2 Dec 2026

- **17:35** Cloned, read HANDOFF/SPEC/AGENT. Branch `fix-and-phase-5-6` off `main`.
- **17:50** Linux verification set up (`scripts/verify-linux.sh`): `npm run build`, `npm test`, `cargo fmt`, `cargo clippy --target x86_64-pc-windows-msvc -D warnings`, and the Rust unit tests cross-built for `x86_64-pc-windows-gnu` and run under Wine. Baseline at `main`: 79/80 pass under Wine; the one failure is the Undo test, because Wine has no `IFileOperation` (E_NOTIMPL), not a Chalk bug. That test now skips under Wine.
- **18:05** HANDOFF bugs fixed:
  - FFmpeg deleted the destination before running → now never deletes it; `.part` is committed with a no-replace move serialized with Cancel.
  - Cancel cleanup tracked paths, not files → it now records file identity and deletes through a handle only if it is still our file.
  - Cleanup failure was only logged while Cancel hid the card → the error card now says the file was already saved and couldn't be removed.
  - Non-Windows hard-link fallback could leave a destination → undone if unlinking `.part` fails.
  - 85/85 tests pass under Wine.

## Next

Phase 5: video, PDF, Word, audio engines (SPEC §9), then Phase 6 More panel.
