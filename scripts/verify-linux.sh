#!/usr/bin/env bash
# Linux-side verification for Chalk (the app itself targets Windows).
# - TypeScript build + node tests
# - cargo fmt / clippy / check against the Windows MSVC target (no linking)
# - Rust unit tests cross-compiled for x86_64-pc-windows-gnu and run under Wine
#
# Needs: rustup targets x86_64-pc-windows-msvc + x86_64-pc-windows-gnu,
# mingw-w64, wine. Tests that need real Windows shell APIs (IFileOperation
# undo, Windows.Data.Pdf, WebView2) are skipped under Wine via CHALK_UNDER_WINE.
set -euo pipefail
cd "$(dirname "$0")/.."
source "$HOME/.cargo/env" 2>/dev/null || true

echo "== npm build / test"
npm run build >/dev/null
npm test 2>&1 | grep -E '^ℹ (pass|fail)'

cd src-tauri
for b in ffmpeg ffprobe; do
  [ -e "binaries/$b-x86_64-pc-windows-gnu.exe" ] || ln -sf "$b-x86_64-pc-windows-msvc.exe" "binaries/$b-x86_64-pc-windows-gnu.exe"
done

echo "== cargo fmt"
cargo fmt --all --check
echo "== cargo clippy (x86_64-pc-windows-msvc)"
cargo clippy --target x86_64-pc-windows-msvc --all-targets -- -D warnings 2>&1 | grep -vE 'GNU compiler is not supported' | tail -3

echo "== cargo test under wine (x86_64-pc-windows-gnu, --lib)"
export WINEDEBUG=-all CHALK_UNDER_WINE=1
cargo test --target x86_64-pc-windows-gnu --lib --no-run 2>&1 | tail -1
EXE=$(ls -t target/x86_64-pc-windows-gnu/debug/build/chalk/*/out/chalk_lib-*.exe target/x86_64-pc-windows-gnu/debug/deps/chalk_lib-*.exe 2>/dev/null | head -1 || true)
cp -n target/x86_64-pc-windows-gnu/debug/WebView2Loader.dll "$(dirname "$EXE")/" 2>/dev/null || true
wine "$EXE" --test-threads=1 "$@" 2>&1 | grep -vE ' ok$'
# The Phase 2 screenshot test rewrites screenshots/phase-2-wheel.png; Wine
# can't capture layered windows, so keep the Windows capture in git.
git -C .. checkout -- screenshots/phase-2-wheel.png 2>/dev/null || true
