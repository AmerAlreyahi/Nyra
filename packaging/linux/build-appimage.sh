#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Builds dist/lucidra-x86_64.AppImage from a release binary (CI app-build, ubuntu-22.04).
# usage: packaging/linux/build-appimage.sh <lucidra binary> <out dir> <appimagetool> [<linuxdeploy>]
#
# The AppImage holds the binary, the desktop file and the icon; system libraries (Vulkan/GL,
# Wayland/X11, fontconfig, the sound server's client) come from the desktop, as for the tarball.
# With <linuxdeploy>, the build machine's libmpv and the libraries it needs that a desktop may
# lack (FFmpeg's, libass, …; linuxdeploy's excludelist keeps the system ones out) go into
# usr/lib: Lucidra loads libmpv from there first (ADR 0010).
set -euo pipefail
bin=$1 out=$2 tool=$3 deploy=${4:-}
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
if [ -n "$deploy" ]; then
  libmpv=$(ldconfig -p | awk '/libmpv\.so\.[0-9]+ /{print $NF; exit}')
  [ -n "$libmpv" ] || { echo "no libmpv on this machine (apt install libmpv-dev)" >&2; exit 1; }
  NO_STRIP=1 "$deploy" --appimage-extract-and-run --appdir "$app" --library "$libmpv"
  ls "$app/usr/lib" | sed 's/^/  bundled: /'
  du -sh "$app/usr/lib"
  printf 'usr/lib: libmpv (%s) and its libraries from Ubuntu %s packages (GPLv2+ / LGPL; sources:\nhttps://github.com/mpv-player/mpv, https://ffmpeg.org, and the Ubuntu source packages).\n' \
    "$(basename "$libmpv")" "$(. /etc/os-release && echo "$VERSION_ID")" \
    > "$app/usr/share/licenses/lucidra/NOTICE-libmpv.txt"
fi
# (linuxdeploy leaves an AppRun symlink to the binary: replace the link, never write through it)
rm -f "$app/AppRun"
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
