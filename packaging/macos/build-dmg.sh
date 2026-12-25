#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Builds dist/Nyra-macos-arm64.dmg (Nyra.app + a link to /Applications) from a release
# binary (CI app-build, macos-latest). Unsigned: Gatekeeper asks once (README-run.txt).
# usage: packaging/macos/build-dmg.sh <nyra binary> <out dir> <version> <build number>
# With BUNDLE_LIBMPV=1, Homebrew's libmpv and its dylibs go into Contents/libs (ADR 0010).
set -euo pipefail
bin=$1 out=$2 version=$3 build=$4
root=$(cd "$(dirname "$0")/../.." && pwd)
stage=$(mktemp -d)/Nyra
app="$stage/Nyra.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 "$bin" "$app/Contents/MacOS/nyra"
# The tagging helper (ADR 0022): its own executable beside nyra, built with
# `cargo build --release -p lucidra-tag-helper` (it sits next to <nyra binary>).
helper="$(dirname "$bin")/nyra-tag"
if [ -f "$helper" ]; then
  install -m 755 "$helper" "$app/Contents/MacOS/nyra-tag"
else
  echo "warning: no nyra-tag beside $bin: this bundle cannot tag photos" >&2
fi
sed -e "s/@VERSION@/$version/" -e "s/@BUILD@/$build/" "$root/packaging/macos/Info.plist" \
  > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
install -m 644 "$root/packaging/icons/nyra.icns" "$app/Contents/Resources/nyra.icns"
printf 'APPL????' > "$app/Contents/PkgInfo"
# how Nyra was installed: the updater swaps the whole bundle (ADR 0026); before the signature below
echo dmg > "$app/Contents/Resources/channel"
mkdir -p "$app/Contents/Resources/LICENSES" "$stage/LICENSES"
cp "$root"/LICENSES/* "$app/Contents/Resources/LICENSES/"
cp "$root"/LICENSES/* "$stage/LICENSES/"
if [ "${BUNDLE_LIBMPV:-0}" = 1 ]; then
  "$root/packaging/macos/bundle-libmpv.sh" "$app"
  built="Nyra.app/Contents/libs: Homebrew $(brew list --versions mpv) ($(brew list --versions ffmpeg)), bundled with dylibbundler $(brew list --versions dylibbundler | awk '{print $2}')"
  echo "$built"
  sed "s|@BUILD@|$built|" "$root/packaging/NOTICE-libmpv.txt" > "$stage/NOTICE-libmpv.txt"
  cp "$stage/NOTICE-libmpv.txt" "$app/Contents/Resources/"
fi
# the helpers of YouTube links (packaging/tube/fetch.sh, each signed there)
if [ -n "${TUBE_DIR:-}" ]; then
  cp -R "$TUBE_DIR" "$app/Contents/Resources/tube"
else
  echo "warning: no TUBE_DIR: this bundle cannot play YouTube links" >&2
fi
# ad hoc signature over the whole bundle (the bundled dylibs were rewritten)
codesign --force --deep -s - "$app"
cp "$root/LICENSE" "$stage/LICENSE.txt"
ln -s /Applications "$stage/Applications"
mkdir -p "$out"
hdiutil create -volname Nyra -srcfolder "$stage" -ov -format UDZO "$out/Nyra-macos-arm64.dmg"
ls -l "$out/Nyra-macos-arm64.dmg"
