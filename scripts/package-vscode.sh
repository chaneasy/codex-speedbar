#!/bin/bash
# Embed the exact verified binaries. Never resolve an executable from an open workspace.
set -euo pipefail
cd "$(dirname "$0")/.."
shasum -a 256 -c SHA256SUMS.txt
out="$PWD/vscode/codex-speedbar.vsix"
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
cp vscode/{README.md,package.json,extension.js,selection.js} "$work/"
mkdir "$work/bin"
for arch in macos windows-x64 windows-arm64; do
    case "$arch" in
        macos) plugin=codex-speedbar ;;
        windows-x64) plugin=codex-speedbar-windows ;;
        windows-arm64) plugin=codex-speedbar-windows-arm64 ;;
    esac
    cp -R "plugins/$plugin/bin" "$work/bin/$arch"
    cp "plugins/$plugin/THIRD_PARTY_NOTICES.txt" "$work/bin/$arch/"
done
cd "$work"
vsce package --no-dependencies --allow-missing-repository --out "$out"
