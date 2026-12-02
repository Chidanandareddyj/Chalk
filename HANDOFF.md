# Handoff

Based on branch `fix-and-phase-5-6`. The HANDOFF bugs are fixed and Phases 5 and 6 are implemented. Everything that can run on Linux was verified there (Windows-target clippy, plus the unit tests running under Wine). Nothing has been run on a real Windows desktop yet; that is the checklist below.

**Windows verification status for `finish-phases-7-8`:** The owner asked to skip the Phase 0–6 real-desktop checklist. `npm install` completed and `npm run tauri dev` compiled and launched the app on Windows, but the tray, Explorer drag/drop, conversions, DPI placement, Recycle Bin, and Task Manager checks below were not performed. Do not treat those unchecked items as passes.

### `finish-phases-7-8` current status
- More and question-card requests now use a separate UI task, so they can appear while the single conversion worker remains occupied. Windows interaction still needs verification.
- The SVG grain from the mockups is now a shared Slate token used by board cards.
- Windows AppX/MSIX square icons and StoreLogo now use the Slate mark instead of the Tauri logo. The tray and executable icons already use that same mark.
- Thumbnail decode now runs off the drag path; a kind icon remains until the thumbnail is ready. Open wheels recalculate when display or DPI messages arrive. Unit tests cover asynchronous results and reflow; a real Explorer drag was skipped at the owner's request.
- More and question cards can open while a conversion runs; conversion jobs remain serialized.
- HEIC encoding now uses WIC and is listed only after a complete HEVC encode succeeds on a temporary image. This PC has no usable HEIF/HEVC encoder, so HEIC stays hidden here.
- Phase 6b OCR uses Windows.Media.Ocr and writes `{stem}.txt`; Searchable PDF writes `{stem}-searchable.pdf` with the image and invisible OCR text. Both are in image More. Remove background stays hidden because no bundled ONNX runtime/model is available.
- Image More currently offers 19 actions on this PC: 17 existing actions plus Text (OCR) and Searchable PDF. HEIC is hidden because the codec probe failed; Remove background is hidden because its engine/model is unavailable.
- Phase 7 Settings is implemented: the corner and Start with Windows choice persist in `%APPDATA%\Chalk\settings.json`; changing the corner updates the puck and job-card placement; Start with Windows writes/removes the current user's HKCU Run value. The locked rows are muted text, and the privacy footer matches the mockup copy. Live tray interaction, registry write/removal, and restart persistence have not been manually exercised.
- Fixed installed FFmpeg sidecar loading: the previous Tauri resource list placed the shared DLLs under `$INSTDIR\binaries`, while `ffmpeg.exe` and `ffprobe.exe` are placed at `$INSTDIR`. That mismatch caused the reported `avfilter-11.dll` system error and blocked video and AVIF actions. Resources now map `binaries/*.dll` to the install root beside both sidecars; `FFMPEG-LICENSE.txt` is included under `licenses/`.
- Static implementation refinements: WIC HEIC availability now also requires a nonempty encoded probe file; Word list rendering preserves ordered versus bullet list metadata where available; OCR checks cancellation after recognition before returning text or a missing-language error. Settings corner diagrams, spacing, taskbar marker, and dividers were adjusted against `settings.png`.
- Word's HTML print path has clearer font fallbacks, heading/paragraph/list/table spacing, print margins, and bounded images. It remains an approximation: exact pagination, floating images, headers/footers, columns, text boxes, and advanced section layout may differ from Word.
- All real-desktop checks remain unverified because the owner asked to skip Step 1. Phase 8 screenshots and Task Manager CPU measurement are still pending.

## What works

### Bugs fixed from the old HANDOFF
| Old issue | Fix |
|---|---|
| FFmpeg deleted the destination before running | Never deletes it. Output goes to a fresh `.part`, then a no-replace `MoveFileW` serialized with Cancel (`engine/ffmpeg.rs`, `engine/commit.rs`). |
| Cancel cleanup tracked paths, not files | Each commit records its volume + file index. Cancel deletes through a handle only if the file is still ours (`commit.rs`). |
| Cleanup failure only logged while Cancel hid the card | The error card says "You cancelled, but X was already saved and couldn't be removed." |
| Non-Windows hard-link fallback could leave a destination | Rolled back if unlinking `.part` fails. |
| Non-image wheels showed "This image action is not available." | Every wheel and More action runs through `engine::run::run_job`. |
| Progress/error screenshots clipped on the right | Cause: cards used content-box sizing and were 36–38 px wider than the 330/386/350 mockups and the card window. Fixed with global border-box. Recaptured headless. |
| Undo test failed under Wine | Wine has no `IFileOperation`. Skipped when `CHALK_UNDER_WINE=1`. Still needs the manual Recycle Bin check. |
| (found) `size_label(1 MB)` said "1024 KB" | Fixed and tested. |
| (found) Merge/Join with one file looked enabled | Text is faded, and hovering shows "needs more than one PDF / audio file". |
| (found) Product name in three error messages | Removed. |

### Phase 5: other wheels and engines
- **Video** (`engine/media.rs`): MP4, MOV, MKV, WebM, GIF; MP3/M4A/WAV audio only; fit under 10/20/25 MB and custom (bitrate math, up to 3 retries, size checked before commit); Compress (must end up smaller); Trim (stream copy, re-encode fallback). H.264 is `h264_mf` with a `libopenh264` fallback picked by probe. Never libx264 (tested).
- **Audio**: M4A, MP3, WAV, FLAC, Trim, Even out (loudnorm), Join (concat, needs ≥2).
- **PDF** (`engine/pdf.rs`, lopdf): Text, Merge (keeps page order), Split (`{stem}-page-N.pdf`), Compress (must be smaller), Password (AES-128; the password is never logged or stored; `Debug` hides it), JPG/PNG of each page through Windows.Data.Pdf at 150 dpi.
- **Word** (`engine/docx.rs`): Text, HTML (headings, bold/italic/underline, lists, tables, embedded images), ZIP. PDF and PNG print that HTML with a hidden WebView2 `PrintToPdf` (`src/webprint.rs`), using temp files in `%TEMP%\Chalk`.
- **Image extras**: AVIF (libaom still), TIFF, GIF, BMP, ICO (≤256 px), fit 200 KB/500 KB/2 MB/custom, exact resize (lanczos).
- **Question card** (`src/cards/AskCard.tsx`): password, trim start/end (`m:ss`), custom size (KB/MB), W×H. Rust checks every answer (`validate_answer`) and errors show under the field. Try again asks again, so the password is never kept.
- The Done card shows the real outputs: `N pages` for page outputs from one file, `N files` otherwise.

### Phase 6: More
- `catalog::more` / `search_more` / `more_description`, with IPC `search_more`, `run_more_action`, `submit_question`.
- `src/cards/MorePanel.tsx` matches `more.png` / `more-search.png`: groups with counts, `Search N actions`, `N of M`, yellow underline on the match, arrow keys / Enter / Esc, hint line. Custom size and Resize open their question inside the same panel.
- Lists: Image 17 when HEIF/HEVC is unavailable and 18 when the WIC encode probe succeeds; Video 14, PDF 7 (Merge only with ≥2), Word 5, Audio 6 (Join only with ≥2).
- Word PDF/PNG output uses CSS-based HTML rather than a Word renderer. Common headings, lists, tables, and images have improved spacing and sizing; exact pagination, floating images, headers/footers, columns, text boxes, and advanced section layout may differ.

## Verified on Linux (results)
- `scripts/verify-linux.sh`:
  - npm build and `npm test` (6 pass).
  - `cargo fmt --check` and `cargo clippy --target x86_64-pc-windows-msvc --all-targets -D warnings` are clean.
  - **111 Rust tests pass under Wine.**
  - Covered end to end: audio and video recipes through the real FFmpeg sidecar, the PDF engine, the Word engine, all new image formats, More/search/question logic, commit/cancel identity, and rendering every wheel from the painted frame.
- Headless Chrome screenshots (`?demo=`) of every React surface:
  - `screenshots/phase-3-*.png` and `phase-4-error.png` (recaptured).
  - `phase-5-questions.png`, `phase-6-more*.png`.
  - `phase-5-wheels-wine.png`. Wine's Direct2D draws arcs as straight edges; the labels, order, captions and muting are correct.

## Verified on Windows (automated; not real-desktop QA)
- Before Phase 6b integration, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (**115 passed**), `npm run build`, and `npm test` (**6 passed**) passed on the Phase 2 tree.
- Phase 6b integration: `cargo check`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `npm run build`, and `npm test` (**6 passed**) completed. The Rust test suite was interrupted at the owner's request and has no result for this revision. The engine contributor separately reported passing OCR and searchable-PDF tests, including recognized generated text and `pdftotext` extraction.
- Phase 7 additions: `cargo check`, `cargo clippy --all-targets -- -D warnings`, and `npm run build` completed. Tests were deferred at the owner's request.
- After the parallel implementation audits: `cargo fmt -- --check`, `cargo check`, `cargo clippy --all-targets -- -D warnings`, and `npm run build` completed. No tests were run at the owner's instruction. The final `npm run tauri build` also completed; install/run is deferred.
- Final `npm run tauri build` completed. It produced `src-tauri/target/release/bundle/msi/Chalk_0.1.0_x64_en-US.msi` (72.35 MiB) and `src-tauri/target/release/bundle/nsis/Chalk_0.1.0_x64-setup.exe` (53.41 MiB). Neither installer has been installed or launched. The final branch's Rust tests have no result; one attempted invocation was stopped at the owner's request. No final-branch npm tests were run after the owner asked to skip tests.
- After fixing FFmpeg resources, inspected the generated NSIS and WiX files: the DLLs are installed at the same root as both sidecars, and the LGPL license is included. Focused temporary-file smoke checks passed from the release output directory: `ffprobe -version`, an `h264_mf` MP4 encode, ffprobe reading that MP4, and a libaom AVIF encode. The installer has not been installed, so post-install interaction remains unverified.
- The HEIF/HEVC probe ran on this PC and returned unavailable. The More catalog omits HEIC. No Explorer drag, live display change, DPI switch, or screenshot was manually exercised.

## Needs Windows (not verifiable here)
WebView2 PrintToPdf (Word→PDF/PNG), Windows.Data.Pdf page images, `h264_mf`, real Explorer drag/drop, card focus after a drop, Recycle Bin Undo, Job Object kill on a real long encode, and DPI/multi-monitor placement.

The owner asked to skip testing for now. Therefore each Step 1 desktop item is **SKIPPED / not verified**: Word→PDF/PNG through WebView2 print; PDF page images through Windows.Data.Pdf; h264_mf encode; Explorer drag onto the puck; automatic More search focus; Undo to and restore from the Recycle Bin; Cancel during a long encode and no `.part`; placement at 100% and 150% DPI; and Show desktop behavior. The release installers are built but not installed or exercised. No phase-8 desktop screenshots were captured, and idle CPU was not measured.

## Manual Windows test checklist
Use the sample files from SPEC §1 (`photo.png`, `intro.mp4`, `resume.pdf`, `notes.docx`, `talk.m4a`).

**Phase 0–1**
- [ ] The app starts as a tray icon with the working name only in the tooltip.
- [ ] Running as admin shows the warning box and exits.
- [ ] A second launch does not start a second puck.
- [ ] The puck sits 24/16 px from the bottom-right corner. Idle CPU is about 0% for 30 s.

**Phase 2**
- [ ] Dragging `photo.png` from Explorer opens the wheel. Hover lifts a tile yellow and the caption says `makes photo-100kb.jpg`.
- [ ] Dragging away hides it. No lag during the drag.

**Phase 3**
- [ ] Drop on 100 KB → progress card → Done shows real sizes. The output is ≤100 KB next to the original, and the original is byte-identical.
- [ ] Open, Show in Explorer, Copy and Undo all work. After Undo, the file is **in the Recycle Bin and restorable**.

**Phase 4**
- [ ] Cancel during a long video fit leaves no output and no `.part`.
- [ ] An existing `photo-100kb.jpg` is kept and the new file becomes `-2`.
- [ ] A truncated mp4 shows the error card. Try again works.

**Phase 5, one action per wheel (compare each wheel to its `mockups/*-wheel.png`)**
- [ ] Video: 10 MB → `intro-10mb.mp4` ≤10 MB and plays. MP3 plays.
- [ ] PDF: JPG → `resume.jpg` (or `-page-N.jpg`, Done says `N pages`). Password asks, and the output asks for that password in Edge. Merge is faded for one file and works with two.
- [ ] Word: PDF → `notes.pdf` opens and looks like the document. PNG gives page images.
- [ ] Audio: Trim asks for start/end and the output length matches. Join is faded for one file and gives `-joined.m4a` with two.

**Phase 6**
- [ ] Drop on More shows the panel. The search box has focus without a click.
- [ ] Typing `pdf` shows matching rows and a total that agrees with offered chips. Arrow keys, Enter and Esc work.
- [ ] Custom size… asks inside the panel. `300 KB` gives `photo-300kb.jpg` ≤300 KB.
- [ ] Resize to exact size… 800×600 gives `photo-800x600.png`.
- [ ] Video More → MOV and WebM play. PDF/Word/Audio More each run one action.
- [ ] Image Text (OCR) writes `{stem}.txt`; without an installed OCR language the card explains the Windows setting to change. Searchable PDF has searchable text.

**Phase 7**
- [ ] Select each corner and confirm the puck moves above the taskbar and clear of Show desktop.
- [ ] Turn Start with Windows off/on and confirm the HKCU Run value is removed/written; restart and confirm both settings persist.
- [ ] Compare Settings to `mockups/settings.png`; the two always-on rows are text, not toggles, and the privacy footer is present.

**Phase 8 / release test pass (deferred)**
- [ ] Capture real-desktop screenshots for idle, every wheel, progress, done, error, More, More search, question card, and Settings as `screenshots/phase-8-*.png`.
- [ ] Compare to the mockups and correct any visual differences; measure idle CPU in Task Manager after 30 seconds.
- [ ] Install the MSI or EXE as a normal user, launch once, and verify one photo, video, PDF, and Word action.

## Known issues / spec questions
- **HEIC hidden on this PC.** The WIC HEIF encoder plus an actual temporary HEVC encode is probed once per run. This PC's probe failed, so image More shows 19 actions with OCR and Searchable PDF; a successful codec probe adds one.
- **Remove background hidden.** No redistributable offline ONNX Runtime and u2net-class model are bundled, so its action is not offered.
- PDF More has no fit-under sizes, because there is no reliable size target (SPEC allows omitting them).
- More/Ask opening was queued behind a running job on `fix-and-phase-5-6`; it is fixed on `finish-phases-7-8`. The queue behavior is covered by code and tests but still needs a real Windows interaction check.
- The card window height for More is an estimate, and long search results scroll.
- Word→PDF is a simple HTML layout, not Word-exact (SPEC §9.5 option 2). Advanced page layout and floating objects may differ; no full Word renderer is bundled.
- The Phase 2 screenshot test rewrites `screenshots/phase-2-wheel.png`. The verify script restores it.

## Next step
Phase 6b OCR/Searchable PDF and Phase 7 Settings are implemented; Remove background remains hidden. The release MSI and EXE are built. PR #2 is open into `main` and must not be merged by this task: https://github.com/Chidanandareddyj/Chalk/pull/2. Phase 8 real-desktop screenshots, idle CPU, installer run and sample conversions are deferred at the owner's request. Do not claim these as verified; capture screenshots and complete the Windows checklist in a later test pass.
