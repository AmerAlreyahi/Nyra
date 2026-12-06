#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Builds dist/Lucidra-macos-arm64.dmg (Lucidra.app + a link to /Applications) from a release
# binary (CI app-build, macos-latest). Unsigned: Gatekeeper asks once (README-run.txt).
# usage: packaging/macos/build-dmg.sh <lucidra binary> <out dir> <version> <build number>
set -euo pipefail
bin=$1 out=$2 version=$3 build=$4
root=$(cd "$(dirname "$0")/../.." && pwd)
stage=$(mktemp -d)/Lucidra
app="$stage/Lucidra.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 "$bin" "$app/Contents/MacOS/lucidra"
sed -e "s/@VERSION@/$version/" -e "s/@BUILD@/$build/" "$root/packaging/macos/Info.plist" \
  > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
install -m 644 "$root/packaging/icons/lucidra.icns" "$app/Contents/Resources/lucidra.icns"
printf 'APPL????' > "$app/Contents/PkgInfo"
cp "$root/LICENSE" "$stage/LICENSE.txt"
ln -s /Applications "$stage/Applications"
mkdir -p "$out"
hdiutil create -volname Lucidra -srcfolder "$stage" -ov -format UDZO "$out/Lucidra-macos-arm64.dmg"
ls -l "$out/Lucidra-macos-arm64.dmg"
