#!/bin/sh
# Build a drag-to-Applications disk image from a .app bundle. macOS only.
set -eu
app=${1:?usage: dmg-macos.sh <app> <out-dir> <file-name>}
out=${2:?usage: dmg-macos.sh <app> <out-dir> <file-name>}
file=${3:?usage: dmg-macos.sh <app> <out-dir> <file-name>}
command -v hdiutil >/dev/null 2>&1 || { echo "dmg-macos.sh: hdiutil is required (run on macOS)" >&2; exit 1; }
mkdir -p "$out"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
# HFS+ is required because `undmg` (used by nix/binary.nix) cannot unpack APFS.
hdiutil create -volname Trayscripter -fs HFS+ -srcfolder "$stage" -ov -format UDZO "$out/$file"
