#!/bin/sh
# Rebuilds lucide-subset.ttf: only the Lucide icons the kit uses (ISC, see LICENSE).
# Lucidra: `LUCIDE_TTF=<path>` uses a local lucide.ttf instead of unpkg (e.g. from
# `npm pack lucide-static@0.469.0` -> package/font/lucide.ttf).
# To add an icon: look up its code in the font's info.json (e.g. "copy" -> \e0a2),
# add it below with a comment, run this script, commit the new .ttf.
# Needs uv (or: pip install fonttools, then call pyftsubset directly).
set -eu
cd "$(dirname "$0")"
VERSION=0.469.0
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
if [ -n "${LUCIDE_TTF:-}" ]; then
  cp "$LUCIDE_TTF" "$tmp/lucide.ttf"
else
  curl -sfL "https://unpkg.com/lucide-static@$VERSION/font/lucide.ttf" -o "$tmp/lucide.ttf"
fi
ICONS=$(printf '%s,' \
  U+E0A2 `# copy` \
  U+E0B6 `# download` \
  U+E070 `# check (update installed)` \
  U+E154 `# search` \
  U+E416 `# sparkles` \
  U+E197 `# type` \
  U+E103 `# languages` \
  U+E1F8 `# pencil` \
  U+E04C `# arrow-left (editor: back)` \
  U+E1C2 `# mouse-pointer-2 (select)` \
  U+E16A `# square (rectangle)` \
  U+E07A `# circle (ellipse)` \
  U+E497 `# move-up-right (arrow)` \
  U+E133 `# pen-line (pen)` \
  U+E0F7 `# highlighter` \
  U+E1D0 `# list-ordered (numbered step)` \
  U+E29D `# focus (spotlight)` \
  U+E11A `# message-square (callout)` \
  U+E1B5 `# zoom-in (magnifier)` \
  U+E0AF `# crop` \
  U+E2A0 `# undo-2` \
  U+E29F `# redo-2` \
  U+E04E `# arrow-up` \
  U+E1B1 `# x` \
  U+E258 `# pin (editor: pin to screen)` \
  U+E125 `# music (song search)` \
  U+E11F `# minus (window header: minimise)` \
  U+E521 `# slash (line)` \
  U+E544 `# signpost (arrow with label)` \
  U+E182 `# tag (label)` \
  U+E123 `# mouse-pointer-click (pointer)` \
  U+E13E `# pipette (eyedropper)` \
  U+E104 `# layout-grid (board, grid layout)` \
  U+E1F6 `# image-plus (add capture)` \
  U+E43D `# rows-2 (stacked)` \
  U+E09C `# columns-2 (side by side)` \
  U+E0F2 `# hash (capture numbers)` \
  U+E10B `# list (legend)` \
  U+E0EE `# grip-vertical (drag-out)` \
  U+E0B8 `# droplet (blur brush)` \
  U+E16B `# square-asterisk (redact)` \
  U+E2B4 `# magnet (line assist)` \
  U+E145 `# radio (live translate)` \
  U+E152 `# screen-share (include the screen in a question)` \
  U+E4D6 `# gallery-vertical-end (editor: scrolling capture)` \
  U+E0A5 `# corner-down-left (the AI badge's Enter)` \
  U+E179 `# star (About: Star OpenCircle)` \
  U+E14B `# rotate-ccw (a feature preview's Replay)` \
  U+E2B5 `# pin-off (the pinned AI chat: unpin)` \
  U+E151 `# scissors (Snip: the bar button)` \
  U+E158 `# share (Snip toolbar: the share sheet)` \
  U+E3B2 `# picture-in-picture-2 (Snip toolbar: live pin)` \
  U+E5A0 `# blend (live pin: opacity)` \
  U+E5EB `# mouse-pointer-ban (live pin: clicks pass through)` \
  U+E14E `# ruler (Snip toolbar: the screen ruler)` \
  U+E1C4 `# move-diagonal-2 (ruler: line)` \
  U+E1C5 `# move-horizontal (ruler: across)` \
  U+E1C6 `# move-vertical (ruler: up and down)` \
  U+E1CA `# square-dashed (ruler: box)` \
  U+E0F9 `# image (Snip toolbar: the size chip, drag the picture out)` \
  U+E0BA `# ellipsis (Snip toolbar: More)` \
  U+E23E `# list-plus (Snip toolbar: Add step N; More: Add to steps)` \
  U+E071 `# chevron-down (a list opener, closed)` \
  U+E074 `# chevron-up (a list opener, open)` \
  U+E04D `# arrow-right (the language pill: source -> target)` \
  U+E15B `# shield (update: Windows asks for permission)` \
  U+E0BD `# external-link (update: full release notes, Get it)` \
  U+E07B `# circle-alert (the AI error card)` \
  U+E548 `# book-a (the translate pill: the glossary)` \
  U+E28E `# eraser (Snip: the Eraser tool)` \
  U+E42A `# app-window (Snip Studio: its mark)` \
  U+E12D `# panel-left (Snip Studio: the library's toggle)` \
  U+E435 `# panel-right (Snip Studio: the picture panel's toggle)` \
  U+E246 `# folder-open (Snip Studio: Open)` \
  U+E3EB `# clipboard-paste (Snip Studio: Paste)` \
  U+E140 `# plus (Snip Studio: zoom in)` \
  U+E157 `# settings (Snip Studio: the preferences button)` \
  U+E0BE `# eye (the translate pill: show the original)` \
  U+E1DC `# palette (Settings round 2)` \
  U+E3FE `# circle-arrow-out-up-right (Settings round 2)` \
  U+E119 `# message-circle (Settings round 2)` \
  U+E283 `# keyboard (Settings round 2)` \
  U+E29B `# puzzle (Settings round 2)` \
  U+E0FE `# info (Settings round 2)` \
  U+E0DA `# flask-conical (Settings round 2)` \
  U+E0D6 `# flag (Settings round 2)` \
  U+E17B `# sun (Settings round 2)` \
  U+E121 `# moon (Settings round 2)` \
  U+E120 `# monitor (Settings round 2)` \
  U+E0EB `# globe (Settings round 2)` \
  U+E1B3 `# zap (Settings round 2)` \
  U+E183 `# target (Settings round 2)` \
  U+E13F `# play (Settings round 2)` \
  U+E148 `# refresh-cw (Settings round 2)` \
  U+E0AD `# cpu (Settings round 2)` \
  U+E051 `# arrow-up-right (Settings round 2)` \
  U+E131 `# pause (recording bar)` \
  U+E18D `# trash-2 (recording bar: discard)` \
  U+E11B `# mic (recording bar)` \
  U+E11C `# mic-off (recording bar: muted)` \
  U+E1A4 `# video (recording: the clip chip)` \
  U+E55E `# audio-lines (recording: the audio chip)` \
  U+E068 `# camera (Snip pick switch: Picture)` \
  U+E1AA `# volume-2 (recording bar: PC sound on)` \
  U+E1AB `# volume-x (recording bar: PC sound off)` \
  U+E044 `# aperture (Capture: the Settings page, the bar button)` \
  U+E116 `# maximize-2 (Settings preview: show bigger)` \
  U+E162 `# skip-back (Lucidra: previous item)` \
  U+E163 `# skip-forward (Lucidra: next item)` \
  U+E3EC `# step-back (Lucidra: frame back)` \
  U+E3ED `# step-forward (Lucidra: frame forward)` \
  U+E14A `# rewind (Lucidra: seek back)` \
  U+E0C1 `# fast-forward (Lucidra: seek forward)` \
  U+E14C `# rotate-cw (Lucidra: rotate, seek +10 s)` \
  U+E1A8 `# volume (Lucidra: volume 0)` \
  U+E1A9 `# volume-1 (Lucidra: volume low)` \
  U+E3A7 `# captions (Lucidra: subtitles)` \
  U+E5C5 `# captions-off (Lucidra: subtitles off)` \
  U+E115 `# maximize (Lucidra: fullscreen)` \
  U+E11D `# minimize (Lucidra: exit fullscreen)` \
  U+E1BE `# gauge (Lucidra: speed)` \
  U+E149 `# repeat (Lucidra: loop)` \
  U+E1FC `# repeat-1 (Lucidra: repeat one)` \
  U+E161 `# shuffle (Lucidra)` \
  U+E2DF `# list-music (Lucidra: queue)` \
  U+E2E1 `# list-video (Lucidra: playlist)` \
  U+E064 `# bookmark (Lucidra: chapters)` \
  U+E0F5 `# heart (Lucidra: favourite)` \
  U+E072 `# chevron-left (Lucidra: previous, breadcrumbs)` \
  U+E073 `# chevron-right (Lucidra: next, breadcrumbs)` \
  U+E1B6 `# zoom-out (Lucidra)` \
  U+E256 `# scan (Lucidra: zoom to fit)` \
  U+E361 `# flip-horizontal-2 (Lucidra)` \
  U+E363 `# flip-vertical-2 (Lucidra)` \
  U+E503 `# grid-2x2 (Lucidra: compare 4-up)` \
  U+E107 `# link (Lucidra: compare sync)` \
  U+E4B2 `# presentation (Lucidra: slideshow)` \
  U+E44F `# wallpaper (Lucidra)` \
  U+E5C8 `# images (Lucidra: library photos)` \
  U+E0D4 `# film (Lucidra: videos)` \
  U+E0DC `# folder (Lucidra)` \
  U+E0DE `# folder-plus (Lucidra: add folder)` \
  U+E03B `# album (Lucidra: albums)` \
  U+E105 `# library (Lucidra)` \
  U+E067 `# calendar (Lucidra: timeline, dates)` \
  U+E08B `# clock (Lucidra: recent)` \
  U+E1F4 `# history (Lucidra: continue watching)` \
  U+E498 `# disc-3 (Lucidra: music albums)` \
  U+E299 `# sliders-horizontal (Lucidra: filters)` \
  U+E0D5 `# filter (Lucidra: funnel; renamed funnel after 0.469.0)` \
  U+E464 `# list-filter (Lucidra: smart album)` \
  U+E114 `# map-pin (Lucidra: location)` \
  U+E113 `# map (Lucidra)` \
  U+E225 `# circle-check (Lucidra: selected)` \
  U+E0F0 `# hard-drive (Lucidra: drives)` \
  U+E461 `# unplug (Lucidra: offline drive)` \
  U+E156 `# server (Lucidra: sources)` \
  U+E08C `# cloud (Lucidra: sources)` \
  U+E091 `# cloud-off (Lucidra: source offline)` \
  U+E0BF `# eye-off (Lucidra: hidden)` \
  U+E380 `# arrow-up-down (Lucidra: sort)` \
  U+E06F `# chart-pie (Lucidra: storage)` \
  U+E09E `# command (Lucidra: shortcuts)` \
  U+E19D `# upload (Lucidra)` \
  U+E10E `# lock (Lucidra: privacy)` \
  U+E0F8 `# house (Lucidra: home)` \
  U+E52D `# layers (Lucidra: stacks)` \
  U+E166 `# smartphone (Lucidra: device source)` \
  U+E194 `# tv (Lucidra: Jellyfin, shows)` \
  U+E06A `# cast (Lucidra)` \
  U+E29A `# clapperboard (Lucidra: movies)` \
  U+E192 `# triangle-alert (Lucidra: warnings)` \
  U+E1D6 `# hand (Lucidra: pan)` \
  U+E045 `# archive (Lucidra: trash/archive)` \
  U+E2E0 `# list-start (Lucidra: Play next)` \
  U+E0C4 `# file (Lucidra: Open file...)` \
  U+E097 `# code (Lucidra: About, Source code)` \
  U+E0D0 `# file-text (Lucidra: About, Licence)` \
  U+E0DD `# folder-minus (Lucidra: Remove folder from library...)` \
  U+E3E1 `# text-select (Lucidra: Select all)` \
  U+E038 `# activity (Lucidra: the Activity card's pulse)` \
  U+E05A `# battery-low (Lucidra: Saver mode)` \
  U+E1A3 `# users (Lucidra: People)` \
)
${PYFTSUBSET:-uvx --from fonttools pyftsubset} "$tmp/lucide.ttf" --unicodes="${ICONS%,}" \
  --output-file=lucide-subset.ttf --no-hinting --layout-features='' --name-IDs='*'
