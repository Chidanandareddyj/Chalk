# Chalk: Microsoft Store listing (Partner Center, "EXE or MSI app" or "MSIX" submission)

Status: DRAFT for Chidananda to paste. Nothing is submitted.
Written in Simplified Technical English style (short sentences, active voice, one idea each). Feature claims come from `catalog.rs`, `SPEC.md` and `HANDOFF.md` on branch `tray-hint-card`. HEIC and Remove background are **not** listed (they are hidden in the app).

Limits come from Microsoft Learn, "Create an app submission for your MSI/EXE app":
https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msi/create-app-submission
(Description 10,000 · What's new 1,500 · 20 features of 200 chars · Short description 1,000 · 7 keywords of 40 chars, max 21 unique words · Copyright 200 · License terms 10,000 · Developed by 255 · Notes for certification 2,000 · 1 to 10 screenshots · 1:1 box art required).

> **Read this first:** the packaging route decides if this listing can ship at all. See `store-launch-steps.md`. An unsigned `.exe` is **not** accepted by the Store. The listing text below works for both routes (EXE/MSI or MSIX).

---

## 1. Product name

| Field | Value | Chars |
|---|---|---|
| Name to try first | `Chalk` | 5 |
| Fallback if taken | `Chalk - Corner File Converter` | 29 |
| More fallbacks | `Chalk File Corner` · `Chalk Drop Converter` · `Chalk Corner` | |

- I could not check the name for you. The check only works inside Partner Center ("New product" → "EXE or MSI app" → type the name → "Check availability"). A web search found no current "Chalk" app in the Store, but that does not prove the name is free. Another developer may hold a reservation (Microsoft says this on the reserve-a-name page).
- Reserve **two or three names** at the same time. Microsoft allows this. You pick the final name at publish time. A reservation lasts 3 months.
- The Store name does not have to match the name inside the app. The app never draws its name on the puck, wheel or cards.
- "Chalk" is also the name of other software companies (for example chalk.ai). That is not a Store rule, but it is a small trademark risk. The longer fallback is safer.
- The **publisher display name** must not equal the product name. Use `Chidananda Reddy Jonnala`, not `Chalk`.

## 2. Short description (field: "Short description", up to 1,000 chars)

One-line tagline (for the search card, and for other sites): 

> Drop a file on a corner puck to convert, shrink or read it. Works offline.

(74 chars)

Paste this in the Short description field:

> Chalk puts a small round puck in a corner of your screen. Drag a file onto it, drop it on a tile, and get a new file next to the original. It works with photos, video, audio, PDF and Word files. It runs on your PC and does not upload anything.

(243 chars)

## 3. Description (up to 10,000 chars)

Paste the text between the lines. It is 3066 characters. Plain text only, no Markdown. The Store shows blank lines and `-` bullets as written.

------ START ------
Chalk is a small tray app for Windows. A round puck sits in one corner of your screen. Drag a file from Explorer onto the puck. A wheel of actions opens. Drop the file on a tile. Chalk makes a new file next to the original. The original is never changed or moved.

Chalk runs on your PC. It has no account, no ads and no sign-in. It does not upload your files.

HOW IT WORKS
1. Drag one or more files onto the puck in the corner of your screen.
2. Drop them on a tile. A caption above the wheel shows the name of the new file before you let go.
3. A small card shows the progress. When it is done, you can open the new file, show it in Explorer, copy it, or undo it. Undo sends the new file to the Recycle Bin.

WHAT YOU CAN DO

Photos (PNG, JPG, WebP, TIFF, BMP, GIF, ICO, AVIF)
- Convert to JPG, PDF, WebP, AVIF, TIFF, GIF, BMP or ICO.
- Make a photo fit under a size: 50 KB, 100 KB, 200 KB, 500 KB, 1 MB, 2 MB, or a size you type.
- Compress a photo, or resize it to an exact width and height.
- Read the text in a photo (OCR) into a .txt file, or make a searchable PDF.

Video (MP4, MOV, MKV, WebM, AVI, M4V)
- Convert to MP4, MOV, MKV, WebM or GIF.
- Keep only the sound as MP3, M4A or WAV.
- Make a video fit under 10 MB, 20 MB, 25 MB, or a size you type. Compress a video. Trim a video.

Audio (M4A, MP3, WAV, FLAC, AAC, OGG, OPUS, WMA)
- Convert to M4A, MP3, WAV or FLAC.
- Trim a file, even out the volume, or join several files into one.

PDF
- Save each page as a JPG or PNG picture.
- Get the text from a PDF.
- Lock a PDF with a password, compress it, split it into pages, or merge several PDFs.

Word (.docx)
- Convert to PDF, plain text, HTML, PNG or ZIP.

The More panel lists every action for the file you dropped. Type a few letters to find one. Press Enter to run it.

DROP MANY FILES
You can drop several files of the same kind at one time. Chalk works on them one after the other.

SETTINGS
- Choose the corner for the puck: top left, top right, bottom left or bottom right.
- Choose if Chalk starts with Windows.
- Click the tray icon, or the puck, for a short reminder. Right-click the tray icon to open Settings, pause the puck, or quit.

PRIVATE BY DESIGN
Chalk does not collect your data and has no code that sends your files to the internet. It saves two settings on your PC: the corner and Start with Windows. A PDF password that you type is used once and is not saved.

GOOD TO KNOW
- Word to PDF and PNG use a simple page layout. They do not copy every detail of a Word page.
- Reading text from a photo uses Windows text recognition. Windows must have a text recognition language installed. If none is installed, Chalk shows a message.
- Chalk cannot run as administrator, because Explorer does not drop files on an elevated window.
- The puck shows on your main screen.
- Drop files of one kind at a time, for example all photos. A mix of kinds does not open the wheel.
- Some actions are hidden on PCs that cannot do them.

Chalk is free and open source (MIT license). Source code and help: https://github.com/Chidanandareddyj/Chalk
------ END ------

## 4. What's new in this version (up to 1,500 chars)

> First release. Convert, shrink, trim and read photos, video, audio, PDF and Word files. A More panel with search shows every action. Undo sends new files to the Recycle Bin. Click the tray icon or the puck for a short hint. Right-click the tray icon to pause the puck.

(268 chars)

## 5. App features (up to 20, each up to 200 chars)

1. A round puck in a screen corner. Drag a file onto it and pick a tile.  _( 69 chars )_
2. A new file is saved next to the original. The original is never changed.  _( 72 chars )_
3. Runs on your PC. No account. No ads. Your files are not uploaded.  _( 65 chars )_
4. Photos: convert to JPG, PDF, WebP, AVIF, TIFF, GIF, BMP or ICO.  _( 63 chars )_
5. Photos: fit under 50 KB to 2 MB, or a size you type. Compress or resize.  _( 72 chars )_
6. Read the text in a photo (OCR) as a .txt file, or make a searchable PDF.  _( 72 chars )_
7. Video: convert to MP4, MOV, MKV, WebM or GIF. Keep only the sound as MP3, M4A or WAV.  _( 85 chars )_
8. Video: fit under 10, 20 or 25 MB, or a size you type. Compress or trim.  _( 71 chars )_
9. Audio: convert to M4A, MP3, WAV or FLAC. Trim, even out volume, or join files.  _( 78 chars )_
10. PDF: save pages as JPG or PNG, get the text, add a password, compress, split or merge.  _( 86 chars )_
11. Word (.docx): convert to PDF, plain text, HTML, PNG or ZIP.  _( 59 chars )_
12. A More panel with search lists every action. Press Enter to run one.  _( 68 chars )_
13. A small card shows progress and has a Cancel button.  _( 52 chars )_
14. When it is done: Open, Show in Explorer, Copy or Undo. Undo uses the Recycle Bin.  _( 81 chars )_
15. Drop several files of one kind at once. Chalk does them one by one.  _( 67 chars )_
16. Choose the corner: top left, top right, bottom left or bottom right.  _( 68 chars )_
17. Start with Windows is optional. Pause the puck from the tray menu.  _( 66 chars )_
18. Free and open source under the MIT license.  _( 43 chars )_

## 6. Keywords / search terms (up to 7, each up to 40 chars, max 21 unique words)

- file converter
- image converter
- compress image
- pdf tools
- video converter
- audio converter
- ocr text

(10 unique words in total. Do not add words that name other products.)

## 7. Category

- **Category:** Utilities & tools
- **Subcategory:** pick "File management" if the list shows it. If it does not, leave the subcategory empty.
- Secondary category (optional): Photo & video (only if offered).

## 8. Screenshots and logos

Files are in `screenshots/` and `store-assets/`. Upload order:

| # | File | What it shows |
|---|---|---|
| 1 | `screenshots/chalk-store-01-drop-on-the-corner.png` | Drag a photo onto the puck. The wheel opens. |
| 2 | `screenshots/chalk-store-02-working.png` | The progress card with Cancel. |
| 3 | `screenshots/chalk-store-03-done.png` | The Done card: Open, Show in Explorer, Copy, Undo. |
| 4 | `screenshots/chalk-store-04-more-actions.png` | The More panel with search, 19 actions for a photo. |
| 5 | `screenshots/chalk-store-05-settings.png` | Settings: corner, Start with Windows. |
| 6 | `screenshots/chalk-store-06-tray-hint.png` | The hint card from the tray icon or the puck. |

All are PNG, 1920 x 1080 (the Store minimum is 1366 x 768, maximum file size 50 MB). Optional screenshot captions (up to 200 chars each) you can paste:

1. Drag a file onto the puck. A wheel of actions opens.
2. A small card shows progress. Cancel at any time.
3. Done. The new file sits next to the original. Undo is one click.
4. The More panel lists every action. Type a few letters to search.
5. Choose the corner and Start with Windows. No account.
6. Click the tray icon for a hint. Right-click to pause.

Store logos (Learn: "App screenshots and images for MSI/EXE app", https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msi/screenshots-and-images):

| Slot | File | Size |
|---|---|---|
| 1:1 box art (**required**) | `store-assets/box-art-1080x1080.png` | 1080 x 1080 |
| 2:3 poster art (recommended) | `store-assets/poster-720x1080.png` | 720 x 1080 |
| 1:1 app tile icon (recommended) | `store-assets/app-tile-300x300.png` | 300 x 300 |

How the screenshots were made: the cards (progress, done, More, Settings, hint) are the real React screens from the app, rendered in a browser with the app's demo mode and its own fonts. The wheel is the app's own render (`screenshots/phase-2-wheel.png` in the repo). The desktop backdrop is the project's mockup desktop. The More screenshot shows the 19 actions that this PC offers for a photo (HEIC hidden). **Before submission, replace them with real screenshots from a Windows PC** if you have time. Real screenshots are safer for the Store rule that screenshots must show the real product. These match the real UI closely, but they were not captured on a real desktop.

## 9. Support and website

| Field | Value |
|---|---|
| Website | https://github.com/Chidanandareddyj/Chalk |
| Support contact | https://github.com/Chidanandareddyj/Chalk/issues |
| Privacy policy URL | `https://github.com/Chidanandareddyj/Chalk/blob/main/PRIVACY.md` (works only after `PRIVACY.md` is added to the repo, see section 11) |

## 10. Legal fields

| Field | Value |
|---|---|
| Copyright and trademark info (up to 200) | © 2026 Chidananda Reddy Jonnala |
| Developed by (up to 255) | Chidananda Reddy Jonnala |
| Applicable license terms (required, up to 10,000) | Paste the text below. 1489 chars. |

------ START LICENSE TERMS ------
MIT License

Copyright (c) 2026 Chalk contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

Third-party software
Chalk includes FFmpeg (LGPL build, from BtbN FFmpeg-Builds), run as a separate program next to Chalk. FFmpeg is licensed under the GNU Lesser General Public License. Its licence text is installed with Chalk (licenses\FFMPEG-LICENSE.txt). Source for FFmpeg: https://ffmpeg.org/download.html
The fonts Fraunces, Atkinson Hyperlegible and Space Mono are licensed under the SIL Open Font License.
------ END LICENSE TERMS ------

> The repo `LICENSE` says "Copyright (c) 2026 Chalk contributors". The Store copyright line above names you. To make them agree, change the LICENSE line to `Copyright (c) 2026 Chidananda Reddy Jonnala` (your decision; I did not edit the repo).

## 11. Privacy policy

- The app collects no data. The code has no network calls, no analytics and no updater (checked by searching the Rust and TypeScript source on `tray-hint-card`; not checked with a network capture).
- The full text is in `PRIVACY.md` (this folder). It is 2 KB.
- To host it, pick one:
  1. **Easiest:** add `PRIVACY.md` to the root of the repo on `main`. The URL is `https://github.com/Chidanandareddyj/Chalk/blob/main/PRIVACY.md`.
  2. GitHub Pages: enable Pages for the repo and publish it as `https://chidanandareddyj.github.io/Chalk/privacy`. This reads better for a Store reviewer, but it needs more setup.
- Properties question "Does this product access, collect or transmit any personal information?" → answer **No**. A privacy policy URL is then optional, but add it anyway. It costs nothing and removes a common reason for questions.

## 12. Properties and declarations (Partner Center → Properties)

| Question | Answer |
|---|---|
| Depends on non-Microsoft drivers or NT services | No |
| Tested to meet accessibility guidelines | **Leave unticked.** It was not tested. Microsoft warns against claiming this without testing. |
| Supports pen and ink | No |
| Touch / keyboard / mouse | Mouse (needed for drag and drop). Others: leave empty. |
| Other hardware (camera, microphone, NFC, Bluetooth, telephony) | Leave empty |

Additional system requirements (each up to 200 chars):

- Minimum:
  - 64-bit (x64) processor
  - Mouse or trackpad (to drag and drop files)
  - Microsoft Edge WebView2 Runtime (already included in Windows 11)
- Recommended:
  - A Windows text recognition language, to read text from photos
  - The installer download is about 54 MB

OS: Windows 10 version 1809 or later, and Windows 11, 64-bit (`AGENT.md` target). Partner Center sets the OS list from the package for MSIX. For EXE/MSI it shows "Windows 10 and 11 desktop".

## 13. Age rating (IARC questionnaire)

Answer **No** to every content question. Chalk has no violence, fear, sexual content, strong language, drugs, gambling or user-to-user features.

| Question group | Answer |
|---|---|
| Violence, blood, fear | No |
| Sexual content or nudity | No |
| Profanity or crude humour | No |
| Alcohol, tobacco, drugs | No |
| Gambling, simulated gambling | No |
| In-app purchases, ads | No |
| Users can talk to or share content with other users | No |
| Shares the user's location | No |
| Collects personal information / needs an account | No |
| Web browsing or open internet access inside the app | No |
| Category (if asked) | Utility, productivity, reference or tool |

Expected result: lowest rating (IARC 3+, ESRB Everyone, PEGI 3). Be honest in the form. Microsoft re-checks answers.

## 14. Pricing and availability

- Pricing: **Free**. No in-app purchases. No free trial (not needed for Free).
- Markets: All possible markets (default). Remove a country only if you must.
- Discoverability: "Available in Microsoft Store" (default).
- Schedule: publish as soon as it passes certification.

## 15. Notes for certification (up to 2,000 chars)

860 chars. Paste:

------ START ------
Chalk is a tray app. It has no main window and no sign-in.
Install: the installer is per-user and installs silently with /S.
Start: open Chalk from the Start menu. A round puck appears in the bottom-right corner of the main screen, just above the taskbar. A tray icon appears too.
Test drag and drop: drag a .png, .jpg, .mp4, .pdf or .docx file from File Explorer onto the puck. A wheel of tiles opens. Drop the file on a tile (for example JPG or Compress). A progress card shows, then a Done card. The new file is saved next to the original.
Click the puck or the tray icon: a small hint card shows. Right-click the tray icon: Settings, Pause, Quit.
Chalk does not run as administrator and shows a message if it is started elevated.
The app makes no network connections and collects no data. Reading text from photos needs a Windows text recognition language.
------ END ------

(For the MSIX route, add the `runFullTrust` reason from `store-launch-steps.md` in Submission options.)

## 16. Things to check on a real Windows PC before you submit

These came from `HANDOFF.md` ("Desktop checks still unverified") and the release notes. The v0.1.0 installer was built on Linux and has not been run on a PC yet.

- [ ] The installer runs silently: `Chalk_0.1.0_x64-setup.exe /S`. Then Chalk appears in Start menu and Settings → Apps.
- [ ] The publisher shown in Settings → Apps is `Chidananda Reddy Jonnala`, not `chalk` (see blockers in `store-launch-steps.md`).
- [ ] The puck and the tray icon show after launch. Drag one photo, one video, one PDF and one Word file. All run.
- [ ] Undo, Cancel, and the hint card behave as the screenshots show.
- [ ] Uninstall removes the app and leaves no files behind.
