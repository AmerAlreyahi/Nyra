#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Builds dist/nyra-x86_64.AppImage from a release binary (CI app-build, ubuntu-22.04).
# usage: packaging/linux/build-appimage.sh <nyra binary> <out dir> <appimagetool> [<linuxdeploy>]
#
# The AppImage holds the binary, the desktop file and the icon; system libraries (Vulkan/GL,
# Wayland/X11, fontconfig, the sound server's client) come from the desktop, as for the tarball.
# With <linuxdeploy>, the build machine's libmpv and the libraries it needs that a desktop may
# lack (FFmpeg's, libass, …; linuxdeploy's excludelist keeps the system ones out) go into
# usr/lib: Nyra loads libmpv from there first (ADR 0010).
set -euo pipefail
bin=$1 out=$2 tool=$3 deploy=${4:-}
root=$(cd "$(dirname "$0")/../.." && pwd)
app=$(mktemp -d)/Nyra.AppDir
mkdir -p "$app/usr/bin" "$app/usr/share/applications" "$app/usr/share/licenses/nyra"
install -m 755 "$bin" "$app/usr/bin/nyra"
# how Nyra was installed: the updater replaces the AppImage file itself (ADR 0026)
echo appimage > "$app/usr/bin/channel"
# The tagging helper (ADR 0022) is its own executable, found beside nyra: build it with
# `cargo build --release -p lucidra-tag-helper` and it sits next to <nyra binary>.
helper="$(dirname "$bin")/nyra-tag"
if [ -f "$helper" ]; then
  install -m 755 "$helper" "$app/usr/bin/nyra-tag"
else
  echo "warning: no nyra-tag beside $bin: this AppImage cannot tag photos" >&2
fi
install -m 644 "$root/packaging/linux/nyra.desktop" "$app/usr/share/applications/nyra.desktop"
install -m 644 "$root/packaging/linux/nyra.desktop" "$app/nyra.desktop"
for s in 16 24 32 48 64 128 256 512; do
  d="$app/usr/share/icons/hicolor/${s}x${s}/apps"
  mkdir -p "$d"
  install -m 644 "$root/packaging/icons/nyra-$s.png" "$d/nyra.png"
done
install -m 644 "$root/packaging/icons/nyra-256.png" "$app/nyra.png"
ln -s nyra.png "$app/.DirIcon"
install -m 644 "$root/LICENSE" "$app/usr/share/licenses/nyra/LICENSE"
cp "$root"/LICENSES/* "$app/usr/share/licenses/nyra/"
if [ -n "$deploy" ]; then
  libmpv=$(ldconfig -p | awk '/libmpv\.so\.[0-9]+ /{print $NF; exit}')
  [ -n "$libmpv" ] || { echo "no libmpv on this machine (apt install libmpv-dev)" >&2; exit 1; }
  NO_STRIP=1 "$deploy" --appimage-extract-and-run --appdir "$app" --library "$libmpv"
  ls "$app/usr/lib" | sed 's/^/  bundled: /'
  du -sh "$app/usr/lib"
  build="usr/lib: $(basename "$libmpv") and its libraries from Ubuntu $(. /etc/os-release && echo "$VERSION_ID") ($(dpkg-query -W -f='${Package} ${Version}' "$(dpkg -S "$libmpv" | cut -d: -f1)"))"
  sed "s|@BUILD@|$build|" "$root/packaging/NOTICE-libmpv.txt" \
    > "$app/usr/share/licenses/nyra/NOTICE-libmpv.txt"
fi
# the helpers of YouTube links (packaging/tube/fetch.sh); after linuxdeploy, which would collect their libraries
if [ -n "${TUBE_DIR:-}" ]; then
  cp -R "$TUBE_DIR" "$app/usr/bin/tube"
else
  echo "warning: no TUBE_DIR: this AppImage cannot play YouTube links" >&2
fi
# (linuxdeploy leaves an AppRun symlink to the binary: replace the link, never write through it)
rm -f "$app/AppRun"
cat > "$app/AppRun" <<'RUN'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
exec "$here/usr/bin/nyra" "$@"
RUN
chmod 755 "$app/AppRun"
mkdir -p "$out"
# (no FUSE on CI runners: the tool runs extracted)
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tool" --no-appstream "$app" "$out/nyra-x86_64.AppImage"
ls -l "$out/nyra-x86_64.AppImage"
