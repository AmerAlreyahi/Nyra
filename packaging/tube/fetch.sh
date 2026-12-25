#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# The helpers a YouTube link needs (ADR 0032, docs/specs/youtube.md), pinned and checked: yt-dlp's folder build
# without the parts YouTube does not use, and QuickJS-ng. Nyra finds them in `tube/` beside its program.
# usage: packaging/tube/fetch.sh <windows|linux|macos> <the new tube folder>
# A new version: change it and its sums here (the release's SHA2-256SUMS); a YouTube link must play after it.
set -euo pipefail
system=$1 out=$2
ytdlp=2026.12.12 quickjs=v0.19.0
case "$system" in
  windows)
    zip=yt-dlp_win.zip sum=838224680e56894d2873fad6441c29a6f52641d96f7ecfd03dd3c799be53a9d7 was=yt-dlp.exe is=yt-dlp.exe
    js=qjs-windows-x86_64.exe js_sum=b1315b129faab4fd7fa466946289f33446917476e86cbb5ad523124318e6628c qjs=qjs.exe ;;
  linux)
    zip=yt-dlp_linux.zip sum=37490532c844b62736f0625b355ef7af7f9006ffc7a7fcb51a4a0edd07294367 was=yt-dlp_linux is=yt-dlp
    js=qjs-linux-x86_64 js_sum=a3ccc5e977de30b9441a9100fa07479f2e307330d9df6cd62dec0ea7e14393cb qjs=qjs ;;
  macos)
    zip=yt-dlp_macos.zip sum=29148ce37b511c90c7df1972b0c42746b20eef22dfc307224a1364ca3b5e1991 was=yt-dlp_macos is=yt-dlp
    js=qjs-darwin-arm64 js_sum=7d5cb645b74e3c3f69b5b3b1c0467851d8d6e597c6edff12f60492a5af09e662 qjs=qjs ;;
  *) echo "unknown system: $system" >&2; exit 2 ;;
esac
[ ! -e "$out" ] || { echo "$out exists already" >&2; exit 2; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fetch() { # <address> <file> <sha256>
  curl -fsSL --retry 3 -o "$2" "$1"
  local got
  got=$( (sha256sum "$2" 2>/dev/null || shasum -a 256 "$2") | cut -d' ' -f1)
  [ "$got" = "$3" ] || { echo "$1: SHA256 $got differs from the pinned $3" >&2; exit 1; }
}
fetch "https://github.com/yt-dlp/yt-dlp/releases/download/$ytdlp/$zip" "$work/yt-dlp.zip" "$sum"
fetch "https://github.com/quickjs-ng/quickjs/releases/download/$quickjs/$js" "$work/$qjs" "$js_sum"
if command -v unzip >/dev/null; then
  unzip -q "$work/yt-dlp.zip" -d "$work/all"
else
  # (Git's shell on Windows has no unzip; Windows' own tar reads a zip)
  mkdir "$work/all"
  "$(cygpath "$SYSTEMROOT")/System32/tar.exe" -xf "$(cygpath -w "$work/yt-dlp.zip")" -C "$(cygpath -w "$work/all")"
fi
# Browser disguises, cookies of browsers, tags for saved files, DRM-free HLS decryption: none of it is asked for.
in="$work/all/_internal"
rm -rf "$in"/{curl_cffi,cryptography,Cryptodome,mutagen,secretstorage,jeepney}* "$in"/*sqlite3* \
  "$in"/python3.*/lib-dynload/_sqlite3*
if [ "$system" = macos ]; then
  # (the zip holds Python four times over, where links were; the one the program loads stays)
  rm -rf "$in/Python.framework"
  # both processors' code is in every file; Nyra's bundle is Apple silicon
  ditto --arch arm64 "$work/all" "$work/arm64"
  rm -rf "$work/all"
  mv "$work/arm64" "$work/all"
  find "$work/all" -type f | while read -r f; do
    if file -b "$f" | grep -q Mach-O; then codesign --force -s - "$f"; fi
  done
fi
mv "$work/all/$was" "$work/all/$is.new" && mv "$work/all/$is.new" "$work/all/$is"
mv "$work/$qjs" "$work/all/$qjs"
chmod 755 "$work/all/$is" "$work/all/$qjs"
echo "$ytdlp" > "$work/all/version"
mkdir -p "$(dirname "$out")"
mv "$work/all" "$out"
# they start, and the script engine answers (nothing goes online)
got=$("$out/$is" --version | tr -d '\r')
[ "$got" = "$ytdlp" ] || { echo "yt-dlp says $got, not $ytdlp" >&2; exit 1; }
echo 'console.log(6 * 7)' > "$work/a.js"
got=$("$out/$qjs" "$work/a.js" | tr -d '\r')
[ "$got" = 42 ] || { echo "QuickJS says $got" >&2; exit 1; }
du -sh "$out"
