# Download the BtbN LGPL shared FFmpeg build and place Tauri sidecars.
# Does not delete anything outside src-tauri/binaries/.

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$binDst = Join-Path $root "src-tauri\binaries"
New-Item -ItemType Directory -Force -Path $binDst | Out-Null

$url = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-n8.1-latest-win64-lgpl-shared-8.1.zip"
$work = Join-Path $env:TEMP "chalk-ffmpeg-fetch"
New-Item -ItemType Directory -Force -Path $work | Out-Null
$zip = Join-Path $work "ffmpeg-lgpl-shared.zip"

Write-Host "Downloading $url"
Invoke-WebRequest -Uri $url -OutFile $zip

$extract = Join-Path $work "extract"
if (Test-Path $extract) { Remove-Item $extract -Recurse -Force }
Expand-Archive -Path $zip -DestinationPath $extract -Force

$inner = Get-ChildItem $extract -Directory | Select-Object -First 1
$bin = Join-Path $inner.FullName "bin"

Copy-Item (Join-Path $bin "ffmpeg.exe") (Join-Path $binDst "ffmpeg-x86_64-pc-windows-msvc.exe") -Force
Copy-Item (Join-Path $bin "ffprobe.exe") (Join-Path $binDst "ffprobe-x86_64-pc-windows-msvc.exe") -Force
Copy-Item (Join-Path $bin "*.dll") $binDst -Force
Copy-Item (Join-Path $inner.FullName "LICENSE.txt") (Join-Path $binDst "FFMPEG-LICENSE.txt") -Force

Write-Host "Wrote sidecars to $binDst"
& (Join-Path $binDst "ffmpeg-x86_64-pc-windows-msvc.exe") -version
