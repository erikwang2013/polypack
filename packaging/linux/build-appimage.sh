#!/usr/bin/env bash
# Build an AppImage for the polypack CLI. Usage: build-appimage.sh <binary> <version> <appimagetool> <output.AppImage>
set -euo pipefail

binary=${1:?usage: build-appimage.sh <binary> <version> <appimagetool> <output.AppImage>}
version=${2:?version required}
tool=${3:?appimagetool required}
output=${4:?output required}
appdir=$(mktemp -d)
trap 'rm -rf "$appdir"' EXIT
chmod 0755 "$appdir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/share/icons/hicolor/256x256/apps"
install -m 0755 "$binary" "$appdir/usr/bin/polypack"
install -m 0755 "$(dirname "$0")/AppRun" "$appdir/AppRun"
install -m 0644 "$(dirname "$0")/polypack.desktop" "$appdir/polypack.desktop"
install -m 0644 "$(dirname "$0")/../../docs/assets/pax-mark.svg" "$appdir/polypack.svg"
install -m 0644 "$(dirname "$0")/../icons/pax-256.png" "$appdir/polypack.png"
install -m 0644 "$(dirname "$0")/../icons/pax-256.png" "$appdir/usr/share/icons/hicolor/256x256/apps/polypack.png"
ARCH=x86_64 "$tool" --appimage-extract-and-run "$appdir" "$output"
