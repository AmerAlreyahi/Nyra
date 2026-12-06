#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Builds dist/lucidra-x86_64.AppImage from a release binary (CI app-build, ubuntu-22.04).
# usage: packaging/linux/build-appimage.sh <lucidra binary> <out dir> <appimagetool>
#
# The AppImage holds the binary, the desktop file and the icon; system libraries (Vulkan/GL,
# Wayland/X11, fontconfig) come from the desktop, as for the tarball.
# ponytail: no bundled libraries (linuxdeploy) — every desktop since glibc 2.35 has them.
set -euo pipefail
bin=$1 out=$2 tool=$3
root=$(cd "$(dirname "$0")/../.." && pwd)
app=$(mktemp -d)/Lucidra.AppDir
mkdir -p "$app/usr/bin" "$app/usr/share/applications" "$app/usr/share/licenses/lucidra"
install -m 755 "$bin" "$app/usr/bin/lucidra"
install -m 644 "$root/packaging/linux/lucidra.desktop" "$app/usr/share/applications/lucidra.desktop"
install -m 644 "$root/packaging/linux/lucidra.desktop" "$app/lucidra.desktop"
for s in 16 24 32 48 64 128 256 512; do
  d="$app/usr/share/icons/hicolor/${s}x${s}/apps"
  mkdir -p "$d"
  install -m 644 "$root/packaging/icons/lucidra-$s.png" "$d/lucidra.png"
done
install -m 644 "$root/packaging/icons/lucidra-256.png" "$app/lucidra.png"
ln -s lucidra.png "$app/.DirIcon"
install -m 644 "$root/LICENSE" "$app/usr/share/licenses/lucidra/LICENSE"
cp "$root"/LICENSES/* "$app/usr/share/licenses/lucidra/"
cat > "$app/AppRun" <<'RUN'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
exec "$here/usr/bin/lucidra" "$@"
RUN
chmod 755 "$app/AppRun"
mkdir -p "$out"
# (no FUSE on CI runners: the tool runs extracted)
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tool" --no-appstream "$app" "$out/lucidra-x86_64.AppImage"
ls -l "$out/lucidra-x86_64.AppImage"
