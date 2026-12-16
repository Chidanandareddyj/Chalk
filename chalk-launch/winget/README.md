# winget manifest for Chalk 0.1.0

Status: **ready to review, not submitted.** No PR was opened. No account was used.

## Files

```
winget/manifests/c/Chidanandareddyj/Chalk/0.1.0/
  Chidanandareddyj.Chalk.yaml               (version)
  Chidanandareddyj.Chalk.installer.yaml     (installer)
  Chidanandareddyj.Chalk.locale.en-US.yaml  (default locale)
```

Manifest schema version: **1.12.0** (the version in Microsoft's current manifest docs, https://learn.microsoft.com/en-us/windows/package-manager/package/manifest ).
Package identifier: `Chidanandareddyj.Chalk`. Installer type: `nullsoft` (Tauri's NSIS installer). Scope: `user`. Architecture: x64.
winget adds the silent switch (`/S`) by itself for `nullsoft` installers.

## What was checked

- **SHA-256 is real.** I downloaded the asset from the release URL (56,134,394 bytes) and hashed it:
  `c373a24cef6bc0a55f53329db8724c36394d05b576c9d816c5e0703a43d85563`. It matches the hash written in the release notes. The file is a "Nullsoft Installer self-extracting archive" (PE32, checked with `file`).
- **Schema check passed.** All three files validate against Microsoft's JSON schemas for 1.12.0 (`aka.ms/winget-manifest.*.1.12.0.schema.json`) with Python `jsonschema`.
- **Not checked:** `wingetcreate` and `winget validate` only run on Windows, so they were not run. Run them on your PC before the PR (steps below).
- **License:** `LICENSE` exists in the repo (proprietary). It is on `main` and on `tray-hint-card`. The manifest uses `License: Proprietary` and links to `main`.

## Policy findings (winget-pkgs)

Read from https://github.com/microsoft/winget-pkgs/blob/master/doc/Policies.md and `doc/Validation.md`, and https://learn.microsoft.com/en-us/windows/package-manager/package/windows-package-manager-policies .

| Question | Finding |
|---|---|
| Must the installer be code-signed? | **No rule found.** The docs list no signing rule. The checks are: URL reachable over HTTPS, hash matches, malware scan, silent install works, Microsoft Defender scan of the installed files. Unsigned installers are allowed, but a flag from a scan blocks the PR. |
| Are pre-releases allowed? | **No rule found** either way. I could not confirm a rule, so, to be safe, publish a normal (non-pre-release) release for the first submission. |
| Installer URL | Must be the publisher's own release location, HTTPS, and should be versioned. A GitHub release asset fits. **The file must never change.** If you upload a new `.exe` under the same name, the hash breaks and installs fail. Make a new version instead. |
| Silent install | Required. NSIS `/S` works. A UAC prompt or a license page that stops the install fails validation. The installer is per-user, so no UAC. |
| Manifest type | Singleton manifests are **not** allowed in the community repo. The 3-file layout here is correct. |
| Name match | `PackageName` and `Publisher` should match the entry in Settings → Apps. Right now the NSIS entry probably shows publisher `chalk` (see `store-launch-steps.md` section 3). Fix the publisher in `tauri.conf.json` in the next build, then update `Publisher` to match. |
| CLA | You must sign the Microsoft CLA at https://cla.opensource.microsoft.com/microsoft/winget-pkgs when you open the PR. |
| Tags | Up to 16. This manifest has 11. |

## Blockers and cautions before you submit

1. **Release is a pre-release, built on Linux, never run on a PC.** Test the installer on Windows first. Then publish a normal release (best: `v0.1.1` with the publisher fix) and update `PackageVersion`, `InstallerUrl`, `InstallerSha256`, `ReleaseDate` and the folder name.
2. **Hash must match the final file.** If you rebuild the installer for any reason, compute the hash again: `Get-FileHash .\Chalk_0.1.0_x64-setup.exe -Algorithm SHA256`.
3. **PrivacyUrl is left out** on purpose. winget checks every URL in the manifest. Add `PrivacyUrl: https://github.com/Chidanandareddyj/Chalk/blob/main/PRIVACY.md` only after `PRIVACY.md` is on `main`.
4. **Copyright** in the manifest copies the repo LICENSE ("Chalk contributors"). Change both if you change the LICENSE line.
5. FFmpeg DLLs are not signed. Defender may be strict with unknown binaries. If you get a `Validation-Defender-Error`, send the file to https://www.microsoft.com/wdsi/filesubmission as a false positive and add the PR link, then ask a moderator to re-run with `@wingetbot run`.

## How to submit (you do this; I did not)

**Option 1: wingetcreate (easiest, on Windows)**

```powershell
winget install wingetcreate
# check the files first
winget validate --manifest .\manifests\c\Chidanandareddyj\Chalk\0.1.0
# test the install from the local files (needs: winget settings --enable LocalManifestFiles, as admin)
winget install --manifest .\manifests\c\Chidanandareddyj\Chalk\0.1.0
# then open the PR from your GitHub login
wingetcreate submit .\manifests\c\Chidanandareddyj\Chalk\0.1.0 --token <GitHub token>
```

(`wingetcreate new <installer-url>` also builds a manifest from scratch and offers to submit it.)

**Option 2: by hand**

1. Fork https://github.com/microsoft/winget-pkgs on GitHub.
2. Clone your fork. Make a branch: `git checkout -b Chidanandareddyj.Chalk-0.1.0`.
3. Copy the folder `manifests/c/Chidanandareddyj/Chalk/0.1.0/` from here into the same path in your fork.
4. Test in Windows Sandbox: `.\Tools\SandboxTest.ps1 .\manifests\c\Chidanandareddyj\Chalk\0.1.0` (the script is in the winget-pkgs repo).
5. Commit with the title `New package: Chidanandareddyj.Chalk version 0.1.0`. Push. Open a PR to `microsoft/winget-pkgs` `master`. Fill in the checklist in the PR template.
6. Sign the CLA when the bot asks. Wait for validation (a bot adds labels). Fix anything it reports. A moderator merges it. Then `winget install Chidanandareddyj.Chalk` works.

Sources: https://learn.microsoft.com/en-us/windows/package-manager/package/manifest · https://github.com/microsoft/winget-pkgs (doc/Policies.md, doc/Validation.md)
