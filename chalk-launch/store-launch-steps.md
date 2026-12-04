# How to launch Chalk in the Microsoft Store

Checked on 3 December 2026 against Microsoft Learn and Tauri docs (links at each step and in section 9). Nothing here is submitted. No account was created.

## 0. The one thing to know first

**Chalk's installer cannot go to the Store as it is.** The Store rule for "EXE or MSI" apps (Store Policy 10.2.9) says the installer **and every program file inside it** must be digitally signed with a certificate from a trusted authority. Self-signed or unsigned files are not accepted.
Sources: https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msi/app-package-requirements · https://learn.microsoft.com/en-us/windows/apps/publish/store-policies (10.2.9) · https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options

`Chalk_0.1.0_x64-setup.exe` is unsigned. It also contains many other program files (`chalk.exe`, `ffmpeg.exe`, `ffprobe.exe`, five `av*/sw*.dll` files), and none of them is signed.
(One Microsoft page, "The app certification process for MSI/EXE app", says signing is "highly recommended". The package-requirements page and the policy say "must". Plan for "must". Tauri's own Store guide and a Tauri GitHub issue also report rejections for no signature: https://v2.tauri.app/distribute/microsoft-store/ )

So you have two real routes:

| | **Route A: EXE installer (what we have)** | **Route B: MSIX package (recommended)** |
|---|---|---|
| Who signs | **You**, with a paid certificate | **Microsoft**, free, after certification |
| Cost | About $150–300 a year for an OV certificate. Needs a hardware token or cloud HSM. | $0 |
| Azure Artifact Signing ($9.99 a month) | Not open to individuals in India (individuals: USA and Canada only) | not needed |
| Free signing for open source | SignPath Foundation may sign open-source projects for free. You must apply and be accepted. | not needed |
| Work needed | Sign 10+ files and the installer, build an offline WebView2 installer | Build an MSIX (new build step), fix "Start with Windows", write a `runFullTrust` reason |
| Store submission type | "EXE or MSI app" | "MSIX or PWA app" |
| SmartScreen "unknown publisher" warning for Store installs | None (Store installs) | None |
| Other | The Store always installs your hosted file. You must host a new versioned URL for every update. | The Store hosts the file and updates it for you |

**My advice: Route B.** It costs nothing and the Store handles signing and updates. The price is some packaging work (section 5). If you want to ship this week with no code change, use **winget + GitHub Releases** first (see `winget/`) and do the Store when MSIX is ready.

## 1. Your part vs what is ready

| Who | Item | Status |
|---|---|---|
| **You** | Create the Partner Center developer account, verify your ID | To do (section 2) |
| **You** | Test the installer on a real Windows PC (it was built on Linux and never run) | To do |
| **You** | Decide Route A or B, and (Route A) buy or apply for a signing certificate | To do |
| **You** | Approve small repo changes: publisher name, LICENSE copyright line, add `PRIVACY.md` | To do (section 3) |
| **You** | Click "Submit" in Partner Center | To do |
| Ready | Store listing text (`store-listing.md`) | Done |
| Ready | 6 screenshots, box art, poster, tile icon (`screenshots/`, `store-assets/`) | Done |
| Ready | Privacy policy text (`PRIVACY.md`) | Done, not in the repo yet |
| Ready | winget manifest (`winget/`) | Done, not submitted |
| Ready | Draft MSIX manifest (`msix-draft/`) | Draft, **untested** |

## 2. Create the developer account (free)

Source: https://learn.microsoft.com/en-us/windows/apps/publish/partner-center/open-a-developer-account

1. Open https://storedeveloper.microsoft.com . Use this link. Microsoft says other entry points show the old flow, which may ask for a fee.
2. Click "Get started for free". Choose **Individual developer**. (Choose Company only if you have a registered business. You cannot change later.)
3. Sign in with a personal Microsoft account (create one if needed). A work or school account does not work for Individual.
4. Verify your identity: a government ID and a selfie, taken on your phone, in good light, with the original ID.
5. Check the profile details that are filled in. Finish the setup. Click "Go to Partner Center dashboard".
6. Pick the same Microsoft account. You land on "Apps & Games". If you do not see it, wait about 5 minutes and refresh. Microsoft says it can take up to 30 minutes.

There is no registration fee in this flow.

## 3. Small repo fixes before any Store route (need your OK)

These are changes in the repo. I did not make them.

1. **Set the publisher.** `src-tauri/tauri.conf.json` has no `bundle.publisher`. Tauri then uses the second part of the identifier (`com.chalk.app` → `chalk`). `Cargo.toml` also says `authors = ["you"]`. The Store checks that the installer shows a real Product name and Publisher name in Settings → Apps, and Tauri says the publisher name cannot equal the product name. Add:
   ```json
   "bundle": { "publisher": "Chidananda Reddy Jonnala", "copyright": "Copyright (c) 2026 Chidananda Reddy Jonnala",
               "shortDescription": "Drop a file on a corner puck to convert it.", "homepage": "https://github.com/Chidanandareddyj/Chalk" }
   ```
   and set `authors = ["Chidananda Reddy Jonnala"]` in `Cargo.toml`.
   This changes the installer, so it needs a **new version** (for example 0.1.1). Do not replace the v0.1.0 file (see the winget notes).
2. **LICENSE.** It says "Copyright (c) 2026 Chalk contributors". Change it to your name if you want the Store copyright line to match.
3. **PRIVACY.md.** Copy `PRIVACY.md` from this folder to the repo root on `main`.
4. **Real-PC test.** The v0.1.0 notes say the installer was never run on a PC. `HANDOFF.md` lists many desktop checks as "NOT VERIFIED". The Store tests the installer on a real PC and rejects crashes. Run the checklist at the end of `store-listing.md`.
5. **Known small bugs** from my PR #2 review that a Store tester could hit: a second launch should open Settings, OCR actions show on PCs with no OCR language, and a settings save that fails does nothing visible. They are not blockers, but fix them if you have time.

## 4. Reserve the name

Source: https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msi/reserve-your-apps-name

1. Go to Partner Center → Apps and games → **New product**.
2. Choose **EXE or MSI app** (Route A) or **MSIX or PWA app** (Route B).
3. Type `Chalk` → **Check availability**. A green tick means it is free. Click **Reserve product name**.
4. If it is taken, try `Chalk - Corner File Converter`, then `Chalk File Corner`. You can reserve more than one name and choose at publish time. A reservation lasts 3 months. A name can look free but be held by an unpublished app.

## 5A. Route A: submit the EXE (only after you can sign)

Sources: https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msi/app-package-requirements · .../msi/upload-app-packages · https://v2.tauri.app/distribute/microsoft-store/

**Build and sign**

1. Get a code-signing certificate that chains to the Microsoft Trusted Root Program (OV certificate from DigiCert, Sectigo and others, or SignPath Foundation for open source). A self-signed certificate is refused.
2. Make an **offline** installer. Tauri docs say the Store build must use `webviewInstallMode: offlineInstaller` (the default installer downloads WebView2 when it runs, and the Store refuses downloader stubs). Use a second config file, `src-tauri/tauri.microsoftstore.conf.json`, as in the Tauri guide. This makes the installer much bigger.
3. Sign every program file in the package: `chalk.exe`, `ffmpeg.exe`, `ffprobe.exe`, `avcodec-62.dll`, `avdevice-62.dll`, `avfilter-11.dll`, `avformat-62.dll`, `avutil-60.dll`, `swresample-6.dll`, `swscale-9.dll`, the uninstaller, and the final `*-setup.exe`. Use `signtool sign /fd SHA256 /tr <timestamp-url> /td SHA256 <file>`. Tauri can sign with `bundle.windows.signCommand` or `certificateThumbprint`. Check with `signtool verify /pa /v <file>`.
4. Test again on a clean Windows PC as a standard user.

**Host it**

5. Upload the signed installer to a GitHub Release with a **new version** tag (for example `v0.1.1`). The URL must be HTTPS and versioned, and the file at that URL must never change. A GitHub release asset URL fits: `https://github.com/Chidanandareddyj/Chalk/releases/download/v0.1.1/Chalk_0.1.1_x64-setup.exe`. Do not replace a file after you submit it. For each update, make a new release and a new submission.
   The Store rules I read do not say anything about GitHub's "pre-release" flag. A normal (non-pre-release) release is the safer choice.

**Partner Center → your app → Start submission** (Learn: https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msi/create-app-submission)

6. **Pricing and availability:** Free. All markets. "Available in Microsoft Store".
7. **Properties:** Category "Utilities & tools". Answer the personal-information question "No". Fill support info and the declarations. Values are in `store-listing.md` sections 7, 9 and 12.
8. **Age ratings:** answer the questionnaire. Answers are in `store-listing.md` section 13.
9. **Packages → Add package:**
   - Package URL: the versioned GitHub URL.
   - Architecture: **x64**.
   - App type: **EXE**.
   - Installer parameters: **`/S`** (capital S; this is the silent switch for the NSIS installer Tauri makes). Source: Tauri guide above.
   - Language: English (United States), `en-us`.
   - Installer handling (optional): leave empty for now.
   - Click **Save draft**, then **Save all**. Wait for "Saved successfully".
10. **Store listings (English):** paste the description, short description, What's new, features, keywords, copyright, license terms. Upload the 6 screenshots and the box art, poster and tile icon. All of this is in `store-listing.md`.
11. **Submission options → Notes for certification:** paste the text from `store-listing.md` section 15.
12. Click **Submit to the Store**.

The Store runs these tests (Learn: .../msi/app-certification-process): the URL is HTTPS and gives an .exe; malware scan; **silent install as a standard user**; the app gets a Start menu entry and an entry in Settings → Apps with product name, publisher and version; clean uninstall; offline installer; no bundled third-party software; a privacy policy if needed. Then content checks.

## 5B. Route B: submit an MSIX (recommended)

Sources: https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-certification-process · https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options · https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/app-capability-declarations

**What Microsoft says:** with MSIX, Microsoft signs the package after certification. You need no certificate, and users see no SmartScreen warning.

**Can Tauri make an MSIX?** Not by itself. Tauri 2 bundle targets are `nsis` and `msi` (and Linux/macOS targets); there is no `msix` target (https://v2.tauri.app/reference/config/). A third-party tool, `@choochmeque/tauri-windows-bundle`, can generate MSIX files from a Tauri project (https://github.com/choochmeque/tauri-windows-bundle). It has 0 stars and no track record, so I do not trust it for a first release. Two safer options on a Windows PC:
- Pack by hand with `makeappx.exe` (in the Windows 10/11 SDK) from the folder that the Tauri release build makes. A draft manifest is in `msix-draft/AppxManifest.xml`. It is **untested**.
- Or use Microsoft's "MSIX Packaging Tool" to convert the NSIS installer.

**Work to do for MSIX**

1. **Package identity.** In Partner Center, open the app → Product management → Product identity. Copy `Package/Identity/Name`, `Package/Identity/Publisher` (looks like `CN=...`) and `PublisherDisplayName`. Put them in the manifest.
2. **`runFullTrust`.** A normal desktop app needs this restricted capability. Partner Center asks you to explain it (Submission options → Restricted capabilities; keep it short and concrete). Draft answer:
   > Chalk is a Win32 desktop app packaged as MSIX. runFullTrust is required so its executable can run outside the AppContainer. It uses it to receive files that the user drops on its window (OLE drag and drop), to write new files next to the user's file, to move undone files to the Recycle Bin, to run its bundled FFmpeg program, and to optionally start with Windows. It does not need administrator rights, installs no services or drivers, and has no network access or telemetry.
   Microsoft may take extra time to review this.
3. **"Start with Windows" must change.** Today Chalk writes `HKCU\...\Run`. Inside an MSIX, registry writes under HKCU are virtualized, so Windows never sees that Run entry. Use the manifest `windows.startupTask` extension, and ask Windows to enable it through the `StartupTask` API. The task starts only after the user opens the app once, and the user can also switch it off in Task Manager. This needs a small code change in `settings.rs` (detect the package, call the API). Sources: https://learn.microsoft.com/en-us/windows/msix/desktop/desktop-to-uwp-behind-the-scenes · https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/desktop-to-uwp-extensions
4. **WebView2.** Chalk's cards use Microsoft Edge WebView2. It is already on Windows 11 and on most Windows 10 PCs with Edge. An MSIX cannot download it. Say so in the certification notes.
5. **Logos.** The icon sizes MSIX needs are already in `src-tauri/icons/` (`StoreLogo.png` 50x50, `Square44x44Logo.png`, `Square150x150Logo.png`, `Square71x71Logo.png`, `Square310x310Logo.png`). Add a 310x150 wide tile only if you want one.
6. **Test with the Windows App Certification Kit (WACK)**, which is part of the Windows SDK. Fix what it reports. For a local test, sign the MSIX with a test certificate and install it. This is for testing only, not for the Store.
7. **Upload** the `.msix` (or `.msixupload`) in Partner Center → Packages. Then do the same Pricing, Properties, Age ratings, Store listing and Notes steps as Route A (steps 6, 7, 8, 10, 11). No installer URL, no `/S`, no code-signing step.

Certification for MSIX uses the Windows App Certification Kit plus content checks (Learn: .../msix/app-certification-process).

## 6. Submit and wait

- Click **Submit to the Store**. Status shows "In certification".
- Time: **up to 3 business days**, often less. After it passes, the listing shows in the Store in about 15 minutes. (Learn: .../msi/app-certification-process)
- If it fails, you get a report by email. Fix the problem and make a **new submission**. Microsoft's contact for questions: `reportapp@microsoft.com`.
- Microsoft also spot-checks apps after they go live.

## 7. After publishing

- **Update (Route A):** build a new signed installer, upload it to a new versioned URL, and make an update submission with the new URL. Package versions for EXE apps come from your installer.
- **Update (Route B):** upload a new MSIX with a higher version.
- Keep the Store listing text true. Microsoft Store Policies (section 10.1, distinct function and value) say the listing must describe the real features and limits. The "Good to know" lines in the description cover the main limits.
- Do not claim accessibility unless you test it.

## 8. If the Store is blocked for now

- **winget** accepts unsigned installers (checked: no signing rule in the winget-pkgs policy and validation docs; it runs malware and silent-install tests). See `winget/README.md`.
- GitHub Releases still works. Windows may show "Windows protected your PC" for an unsigned file.

## 9. Sources

- Developer account: https://learn.microsoft.com/en-us/windows/apps/publish/partner-center/open-a-developer-account
- Reserve name: https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msi/reserve-your-apps-name
- Submission checklist and field limits: https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msi/create-app-submission
- Package requirements (signing, HTTPS, versioned URL, silent): https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msi/app-package-requirements
- Upload packages (URL, architecture, installer parameters): https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msi/upload-app-packages
- Certification (EXE/MSI): https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msi/app-certification-process
- Certification (MSIX): https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-certification-process
- Screenshots and logos: https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msi/screenshots-and-images
- Store Policies 7.20 (10.2.9): https://learn.microsoft.com/en-us/windows/apps/publish/store-policies
- Code signing options: https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options
- Artifact Signing eligibility: https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart
- Restricted capabilities / runFullTrust: https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/app-capability-declarations and https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/manage-submission-options?pivots=store-installer-msix
- Tauri Store guide: https://v2.tauri.app/distribute/microsoft-store/
- Tauri MSIX tool (third party): https://github.com/choochmeque/tauri-windows-bundle
