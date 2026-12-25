#!/bin/bash
# Made-up tones, tagged, into folder $1 (needs ffmpeg). Copy them in with:
#   tar -C <folder> -cf - . | docker cp - nyra-navidrome-music-1:/music/
set -e; rm -rf "$1"; mkdir -p "$1"; cd "$1"
ffmpeg -v error -y -f lavfi -i testsrc=s=300x300:d=0.1 -frames:v 1 cover.jpg
n=0
for a in "Sea" "Forest" "Night Wind"; do for b in One Two; do for t in 1 2 3 4; do n=$((n+1))
 d="$a/$a $b"; mkdir -p "$d"; cp cover.jpg "$d/cover.jpg"
 ffmpeg -v error -y -f lavfi -i "sine=f=$((200+n*20)):d=5" -ac 2 -b:a 128k -metadata artist="$a" -metadata album="$a $b" -metadata title="Tone $n" -metadata track=$t -metadata date=202$((n%6)) -metadata genre="Nature" "$d/0$t Tone $n.mp3"
done; done; done; rm cover.jpg; ls -R | grep -c mp3
# Playlists: once the server has read the songs, ask it (`POST /rest/createPlaylist`, `name` and `songId`s in order).
