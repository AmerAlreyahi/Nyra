#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copies Homebrew's libmpv and every non-system dylib it needs into <app>/Contents/libs, rewritten
# to load each other from there (@loader_path), so Lucidra.app plays audio on a Mac without
# Homebrew (ADR 0010). Lucidra loads libmpv at run time from Contents/libs first.
# usage: packaging/macos/bundle-libmpv.sh <Lucidra.app>   (needs: brew install mpv dylibbundler)
set -euo pipefail
app=$1
libs="$app/Contents/libs"
src="$(brew --prefix)/lib/libmpv.2.dylib"
[ -f "$src" ] || { echo "no $src (brew install mpv)" >&2; exit 1; }
mkdir -p "$libs"
cp -L "$src" "$libs/libmpv.2.dylib"
chmod u+w "$libs/libmpv.2.dylib"
install_name_tool -id @loader_path/libmpv.2.dylib "$libs/libmpv.2.dylib"
# its dependencies (recursively) into the same folder, referenced as @loader_path/<name>
dylibbundler -of -b -x "$libs/libmpv.2.dylib" -d "$libs" -p @loader_path/
# dylibbundler may add the same rpath more than once; dyld refuses duplicates
for f in "$libs"/*.dylib; do
  n=$(otool -l "$f" | grep -c "path @loader_path/ " || true)
  while [ "$n" -gt 1 ]; do install_name_tool -delete_rpath @loader_path/ "$f"; n=$((n - 1)); done
done
if otool -L "$libs"/*.dylib | grep -E '/(opt/homebrew|usr/local)/'; then
  echo "::error::the bundled libmpv still references Homebrew paths" >&2
  exit 1
fi
du -sh "$libs"
