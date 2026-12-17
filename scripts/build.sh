#!/bin/bash
# Build and check every architecture before replacing any plugin files.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
export MACOSX_DEPLOYMENT_TARGET=13.0
export CARGO_TARGET_DIR="$PWD/target"
if [[ -n "${LLVM_MINGW:-}" ]]; then export PATH="$LLVM_MINGW/bin:$PATH"; fi
mingw=$(dirname "$(command -v x86_64-w64-mingw32-clang)")
export CC_x86_64_pc_windows_gnullvm=x86_64-w64-mingw32-clang
export CC_aarch64_pc_windows_gnullvm=aarch64-w64-mingw32-clang
export AR_x86_64_pc_windows_gnullvm=x86_64-w64-mingw32-ar
export AR_aarch64_pc_windows_gnullvm=aarch64-w64-mingw32-ar
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=$CC_x86_64_pc_windows_gnullvm
export CARGO_TARGET_AARCH64_PC_WINDOWS_GNULLVM_LINKER=$CC_aarch64_pc_windows_gnullvm
for arch in x86_64 aarch64; do
  cargo build --release --locked --target "$arch-apple-darwin"
  cargo build --release --locked --target "$arch-pc-windows-gnullvm"
  "$mingw/llvm-objdump" -p "target/$arch-pc-windows-gnullvm/release/speedbar.exe" > "$work/imports"
  grep -q 'Windows GUI' "$work/imports"
  if grep -Ei 'DLL Name: (libunwind|libgcc|libstdc|libwinpthread|libsqlite|sqlite3)' "$work/imports"; then
    echo "Unexpected runtime dependency in $arch" >&2
    exit 1
  fi
done
lipo -create target/{x86_64,aarch64}-apple-darwin/release/speedbar -output "$work/speedbar"
codesign --force --sign - --identifier com.chaneasy.speedbar "$work/speedbar"
codesign --verify --all-architectures "$work/speedbar"
python3 scripts/notices.py macos > "$work/mac.txt"
python3 scripts/notices.py windows "$mingw/../LICENSE.TXT" > "$work/windows.txt"
mac=plugins/codex-speedbar/bin/speedbar
win=plugins/codex-speedbar-windows/bin/speedbar.exe
arm=plugins/codex-speedbar-windows-arm64/bin/speedbar.exe
install -m 755 "$work/speedbar" "$mac"
install -m 755 target/x86_64-pc-windows-gnullvm/release/speedbar.exe "$win"
install -m 755 target/aarch64-pc-windows-gnullvm/release/speedbar.exe "$arm"
install -m 644 "$work/mac.txt" plugins/codex-speedbar/THIRD_PARTY_NOTICES.txt
for platform in codex-speedbar-windows codex-speedbar-windows-arm64; do
  install -m 644 "$work/windows.txt" "plugins/$platform/THIRD_PARTY_NOTICES.txt"
done
shasum -a 256 "$mac" "$win" "$arm" > SHA256SUMS.txt
shasum -a 256 -c SHA256SUMS.txt
