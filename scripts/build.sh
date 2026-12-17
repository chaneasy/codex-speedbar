#!/bin/bash
# Rebuild native plugin executables in place on a Mac with Go and Xcode tools.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export MACOSX_DEPLOYMENT_TARGET=13.0 CGO_CFLAGS="-O2 -mmacosx-version-min=13.0" CGO_LDFLAGS="-mmacosx-version-min=13.0"
export GOFLAGS="" GOTOOLCHAIN=local
mac=plugins/codex-speedbar/bin/speedbar
win=plugins/codex-speedbar-windows/bin/speedbar.exe
arm=plugins/codex-speedbar-windows-arm64/bin/speedbar.exe
mkdir -p "$(dirname "$mac")" "$(dirname "$win")" "$(dirname "$arm")"
for arch in arm64 amd64; do
  CGO_ENABLED=1 GOOS=darwin GOARCH="$arch" CC=clang go build -buildvcs=false -trimpath -ldflags='-s -w -buildid=' -o "$work/$arch" .
done
lipo -create "$work/amd64" "$work/arm64" -output "$work/speedbar"
codesign --force --sign - --identifier com.chaneasy.speedbar "$work/speedbar"
codesign --verify --all-architectures "$work/speedbar"
install -m 755 "$work/speedbar" "$mac"
CGO_ENABLED=0 GOOS=windows GOARCH=amd64 go build -buildvcs=false -trimpath -ldflags='-s -w -buildid= -H=windowsgui' -o "$win" .
CGO_ENABLED=0 GOOS=windows GOARCH=arm64 go build -buildvcs=false -trimpath -ldflags='-s -w -buildid= -H=windowsgui' -o "$arm" .
shasum -a 256 "$mac" "$win" "$arm" > SHA256SUMS.txt
shasum -a 256 -c SHA256SUMS.txt
