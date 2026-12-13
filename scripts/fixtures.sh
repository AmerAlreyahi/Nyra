#!/usr/bin/env bash
# Lucidra test-media generator (PLAN.md §8 Phase 0 task 8).
#
# Generates small, synthetic test media into tests/fixtures/media/ (gitignored, never commit it).
# Needs ffmpeg. Uses exiftool, cjxl, heif-enc, ImageMagick (convert/magick) when present and
# degrades gracefully: everything it cannot make is listed under "Skipped" at the end.
#
# Idempotent: existing files are kept. Use --force to regenerate everything.
#
# Usage: scripts/fixtures.sh [--force] [--quick] [--huge] [--raw] [--images-only] [--out DIR]
#   --quick   skip the slow items (4K HEVC/AV1 video, 4K VP9)
#   --huge    also make a 96 MP JPEG (12000x8000) for the tiled-viewer spike
#   --raw     download one small CC0 camera RAW sample from raw.pixls.us (network)
#   --images-only  skip video, audio and edge cases (image-decode CI jobs)
#   --out     output dir (default: <repo>/tests/fixtures/media)
#
# All content is generated from ffmpeg's lavfi sources, so it is free of third-party rights,
# except the optional --raw sample, which is CC0 (raw.pixls.us licence).
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="$ROOT/tests/fixtures/media"
FORCE=0 QUICK=0 HUGE=0 RAW=0 IMAGES_ONLY=0
while [ $# -gt 0 ]; do
  case "$1" in
    --force) FORCE=1 ;;
    --quick) QUICK=1 ;;
    --huge) HUGE=1 ;;
    --raw) RAW=1 ;;
    --images-only) IMAGES_ONLY=1 ;;
    --out) OUT="$2"; shift ;;
    -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done

have() { command -v "$1" >/dev/null 2>&1; }
if ! have ffmpeg; then echo "ffmpeg is required" >&2; exit 1; fi

IMG="$OUT/images" VID="$OUT/video" AUD="$OUT/audio" EDGE="$OUT/edge"
mkdir -p "$IMG/orientation" "$VID" "$AUD" "$EDGE" "$OUT/.tmp"
TMP="$OUT/.tmp"

MADE=() KEPT=() SKIPPED=()
skip() { SKIPPED+=("$1: $2"); }
FF=(ffmpeg -hide_banner -loglevel error -nostdin -y)
ENCODERS="$(ffmpeg -hide_banner -encoders 2>/dev/null)"
has_enc() { grep -qE "^ [A-Z.]{6} $1 " <<<"$ENCODERS"; }
IM=""; if have magick; then IM=magick; elif have convert; then IM=convert; fi

# gen <relative-path> <command...>: run command (which must write $DST), record result.
gen() {
  local rel="$1"; shift
  DST="$OUT/$rel"
  if [ -s "$DST" ] && [ "$FORCE" = 0 ]; then KEPT+=("$rel"); return 0; fi
  rm -f "$DST"
  # Encoders like SVT-AV1 chatter on stderr even at -loglevel error: keep it, show it on failure.
  if "$@" 2>"$TMP/stderr.log" && [ -s "$DST" ]; then MADE+=("$rel")
  else
    rm -f "$DST"; skip "$rel" "command failed: $(tail -n 2 "$TMP/stderr.log" | tr '\n' ' ' | cut -c1-160)"; return 1
  fi
}

# A "photo-like" source: busy test pattern + grain, so JPEG/AVIF files have realistic entropy
# (flat test patterns decode unrealistically fast).
photo() { # photo <w> <h> <out> [extra ffmpeg output args...]
  local w="$1" h="$2" out="$3"; shift 3
  "${FF[@]}" -f lavfi -i "testsrc2=size=${w}x${h}:rate=1,noise=alls=18:allf=t" -frames:v 1 "$@" "$out"
}

# A "phone-like" source: less grain, closer to what a 12 MP phone sensor + denoiser produces.
phone() { # phone <w> <h> <out> [extra ffmpeg output args...]
  local w="$1" h="$2" out="$3"; shift 3
  "${FF[@]}" -f lavfi -i "testsrc2=size=${w}x${h}:rate=1,noise=alls=5:allf=t" -frames:v 1 "$@" "$out"
}

echo "Writing fixtures to $OUT"

# ---------------------------------------------------------------- base images
gen images/base-1600x1200.png photo 1600 1200 "$IMG/base-1600x1200.png"
BASE="$IMG/base-1600x1200.png"

gen images/photo-24mp.jpg photo 6000 4000 "$IMG/photo-24mp.jpg" -q:v 3
# Camera-like: give the 24 MP JPEG an EXIF block + embedded 160x120 thumbnail (open-to-preview test).
if have exiftool && [ -s "$IMG/photo-24mp.jpg" ]; then
  if ! exiftool -s3 -ThumbnailLength "$IMG/photo-24mp.jpg" 2>/dev/null | grep -q .; then
    "${FF[@]}" -i "$IMG/photo-24mp.jpg" -vf scale=160:-1 -q:v 4 "$TMP/thumb.jpg" &&
      exiftool -q -overwrite_original -Make=Lucidra -Model=Fixture -Orientation#=1 \
        -DateTimeOriginal="2024:06:01 12:00:00" "-ThumbnailImage<=$TMP/thumb.jpg" "$IMG/photo-24mp.jpg" ||
      skip images/photo-24mp.jpg "exif thumbnail injection failed"
  fi
else
  skip "images/photo-24mp.jpg EXIF thumbnail" "exiftool not found"
fi

gen images/phone-12mp.jpg phone 4032 3024 "$IMG/phone-12mp.jpg" -q:v 4
gen images/phone-12mp.png phone 4032 3024 "$IMG/phone-12mp.png"

if [ "$HUGE" = 1 ]; then
  gen images/huge-96mp.jpg photo 12000 8000 "$IMG/huge-96mp.jpg" -q:v 3
fi

# Aspect ratios (PLAN §7 ratio:/is:ultrawide filters)
gen images/ultrawide-3440x1440.jpg "${FF[@]}" -f lavfi -i "testsrc2=size=3440x1440:rate=1" -frames:v 1 -q:v 3 "$IMG/ultrawide-3440x1440.jpg"
gen images/superwide-5120x1440.jpg "${FF[@]}" -f lavfi -i "testsrc2=size=5120x1440:rate=1" -frames:v 1 -q:v 3 "$IMG/superwide-5120x1440.jpg"
gen images/portrait-1080x1920.jpg "${FF[@]}" -f lavfi -i "testsrc2=size=1080x1920:rate=1" -frames:v 1 -q:v 3 "$IMG/portrait-1080x1920.jpg"
gen images/square-1024.jpg "${FF[@]}" -f lavfi -i "testsrc2=size=1024x1024:rate=1" -frames:v 1 -q:v 3 "$IMG/square-1024.jpg"

# EXIF orientations 1..8 (same pixels, different tag; a correct viewer shows them differently)
orient_jpg() { # orient_jpg <n> <out>: digit drawn in the top-left (if drawtext exists), tag = n
  "${FF[@]}" -f lavfi -i "testsrc2=size=640x480:rate=1" -frames:v 1 -q:v 3 \
    -vf "drawtext=text='$1':fontsize=200:x=40:y=40:fontcolor=white:box=1:boxcolor=black" "$2" 2>/dev/null ||
    "${FF[@]}" -f lavfi -i "testsrc2=size=640x480:rate=1" -frames:v 1 -q:v 3 "$2"
  exiftool -q -overwrite_original "-Orientation#=$1" "$2"
}
if have exiftool; then
  for o in 1 2 3 4 5 6 7 8; do gen "images/orientation/orient-$o.jpg" orient_jpg "$o" "$IMG/orientation/orient-$o.jpg"; done
else
  skip "images/orientation/orient-{1..8}.jpg" "exiftool not found"
fi

# PNG with alpha (horizontal alpha ramp)
gen images/alpha-800x600.png "${FF[@]}" -f lavfi -i "testsrc2=size=800x600:rate=1" -frames:v 1 \
  -vf "format=rgba,geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='255*X/W'" "$IMG/alpha-800x600.png"
gen images/photo-24mp.png photo 6000 4000 "$IMG/photo-24mp.png"

# WebP (lossy + lossless) and animated WebP
if has_enc libwebp; then
  gen images/photo-1600.webp "${FF[@]}" -i "$BASE" -c:v libwebp -quality 85 "$IMG/photo-1600.webp"
  gen images/photo-24mp.webp "${FF[@]}" -i "$IMG/photo-24mp.png" -c:v libwebp -quality 85 "$IMG/photo-24mp.webp"
  gen images/phone-12mp.webp "${FF[@]}" -i "$IMG/phone-12mp.png" -c:v libwebp -quality 85 "$IMG/phone-12mp.webp"
  gen images/alpha-lossless.webp "${FF[@]}" -i "$IMG/alpha-800x600.png" -c:v libwebp -lossless 1 "$IMG/alpha-lossless.webp"
else skip "images/*.webp" "ffmpeg has no libwebp encoder"; fi
if has_enc libwebp_anim; then
  gen images/anim.webp "${FF[@]}" -f lavfi -i "testsrc2=size=320x240:rate=10" -t 2 -c:v libwebp_anim -loop 0 -quality 70 "$IMG/anim.webp"
else skip images/anim.webp "ffmpeg has no libwebp_anim encoder"; fi

# GIF / APNG (animated)
# duration= on the source (not -t): palettegen needs EOF on its input or it buffers forever.
gen images/anim.gif "${FF[@]}" -f lavfi -i "testsrc2=size=320x240:rate=10:duration=2" \
  -vf "split[a][b];[a]palettegen[p];[b][p]paletteuse" -loop 0 "$IMG/anim.gif"
gen images/anim.apng "${FF[@]}" -f lavfi -i "testsrc2=size=320x240:rate=10" -t 2 -plays 0 -f apng "$IMG/anim.apng"

# AVIF (ffmpeg >= 6 avif muxer)
if has_enc libaom-av1; then
  gen images/photo-1600.avif "${FF[@]}" -i "$BASE" -c:v libaom-av1 -still-picture 1 -crf 30 -cpu-used 8 -pix_fmt yuv420p "$IMG/photo-1600.avif"
  gen images/photo-24mp.avif "${FF[@]}" -i "$IMG/photo-24mp.png" -c:v libaom-av1 -still-picture 1 -crf 30 -cpu-used 8 -pix_fmt yuv420p "$IMG/photo-24mp.avif"
  gen images/phone-12mp.avif "${FF[@]}" -i "$IMG/phone-12mp.png" -c:v libaom-av1 -still-picture 1 -crf 30 -cpu-used 8 -pix_fmt yuv420p "$IMG/phone-12mp.avif"
elif has_enc libsvtav1; then
  gen images/photo-1600.avif "${FF[@]}" -i "$BASE" -c:v libsvtav1 -crf 30 -preset 10 -pix_fmt yuv420p -frames:v 1 -f avif "$IMG/photo-1600.avif"
else skip "images/*.avif" "no AV1 encoder in ffmpeg"; fi

# JPEG XL
if have cjxl; then
  gen images/photo-1600.jxl cjxl -q 85 --quiet "$BASE" "$IMG/photo-1600.jxl"
  gen images/photo-24mp.jxl cjxl -q 85 -e 3 --quiet "$IMG/photo-24mp.png" "$IMG/photo-24mp.jxl"
  gen images/alpha-800x600.jxl cjxl -d 0 --quiet "$IMG/alpha-800x600.png" "$IMG/alpha-800x600.jxl"
  gen images/phone-12mp.jxl cjxl -q 85 -e 3 --quiet "$IMG/phone-12mp.png" "$IMG/phone-12mp.jxl"
elif has_enc libjxl; then
  gen images/photo-1600.jxl "${FF[@]}" -i "$BASE" -c:v libjxl -distance 1.5 "$IMG/photo-1600.jxl"
else skip "images/*.jxl" "no cjxl and no libjxl in ffmpeg"; fi

# HEIC
if have heif-enc; then
  gen images/photo-1600.heic heif-enc -q 80 "$BASE" -o "$IMG/photo-1600.heic"
  gen images/photo-24mp.heic heif-enc -q 80 "$IMG/photo-24mp.png" -o "$IMG/photo-24mp.heic"
  gen images/phone-12mp.heic heif-enc -q 60 "$IMG/phone-12mp.png" -o "$IMG/phone-12mp.heic"
else skip "images/*.heic" "heif-enc not found (apt: libheif-examples libheif-plugin-x265)"; fi

# Misc still formats (if this ffmpeg has the encoders)
for f in bmp tiff qoi; do
  if has_enc "$f"; then gen "images/photo-1600.$f" "${FF[@]}" -i "$BASE" "$IMG/photo-1600.$f"
  else skip "images/photo-1600.$f" "ffmpeg has no $f encoder"; fi
done
if [ -n "$IM" ]; then
  gen images/icon.ico "$IM" "$BASE" -resize 256x256 "$IMG/icon.ico"
else skip images/icon.ico "ImageMagick not found"; fi

# SVG (hand-written; no tool needed)
gen images/vector.svg bash -c 'cat > "$0" <<EOF
<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="800" viewBox="0 0 1200 800">
  <defs><linearGradient id="g" x1="0" x2="1"><stop offset="0" stop-color="#1e90ff"/><stop offset="1" stop-color="#ff6b6b"/></linearGradient></defs>
  <rect width="1200" height="800" fill="url(#g)"/>
  <circle cx="600" cy="400" r="260" fill="none" stroke="#fff" stroke-width="24"/>
  <path d="M300 650 Q600 150 900 650" fill="none" stroke="#111" stroke-width="12"/>
  <text x="600" y="420" font-size="96" text-anchor="middle" fill="#fff">Lucidra</text>
</svg>
EOF' "$IMG/vector.svg"

# Camera RAW: cannot be synthesised. Optional CC0 download (raw.pixls.us is CC0).
if [ "$RAW" = 1 ]; then
  RAW_URL="${LUCIDRA_RAW_URL:-https://raw.pixls.us/data/Canon/Canon%20EOS%20R100/_MG_2195%5b1%5d.CR3}"
  if have curl; then
    gen images/sample.cr3 curl -fsSL --max-time 120 -o "$IMG/sample.cr3" "$RAW_URL"
  else skip images/sample.cr3 "curl not found"; fi
elif [ -s "$IMG/sample.cr3" ]; then
  KEPT+=(images/sample.cr3)
else
  skip "images/sample.cr3 (RAW)" "not requested (pass --raw; CI does this)"
fi

if [ "$IMAGES_ONLY" = 0 ]; then
# ---------------------------------------------------------------- video
# 3 s clips: test pattern + 1 kHz tone, so players have audio too.
vclip() { # vclip <rel> <WxH> <seconds> <vcodec args...> -- <acodec args...>
  local rel="$1" size="$2" secs="$3"; shift 3
  local vargs=() aargs=()
  while [ $# -gt 0 ] && [ "$1" != "--" ]; do vargs+=("$1"); shift; done
  [ "${1:-}" = "--" ] && shift
  aargs=("$@")
  gen "$rel" "${FF[@]}" -f lavfi -i "testsrc2=size=$size:rate=30" -f lavfi -i "sine=frequency=1000:sample_rate=48000" \
    -t "$secs" -map 0:v -map 1:a "${vargs[@]}" "${aargs[@]}" "$OUT/$rel"
}
if has_enc libx264; then
  vclip video/h264-1080p.mp4 1920x1080 3 -c:v libx264 -preset veryfast -pix_fmt yuv420p -- -c:a aac -b:a 128k
  vclip video/h264-4k.mp4 3840x2160 2 -c:v libx264 -preset ultrafast -pix_fmt yuv420p -- -c:a aac -b:a 128k
  vclip video/h264-portrait-1080x1920.mp4 1080x1920 2 -c:v libx264 -preset veryfast -pix_fmt yuv420p -- -c:a aac
  vclip video/h264-ultrawide-3440x1440.mp4 3440x1440 2 -c:v libx264 -preset ultrafast -pix_fmt yuv420p -- -c:a aac
  # Rotated: same stream, display matrix says rotate 90 (phone portrait video).
  if [ -s "$VID/h264-1080p.mp4" ]; then
    gen video/h264-1080p-rot90.mp4 bash -c 'ffmpeg -hide_banner -loglevel error -nostdin -y -display_rotation 90 -i "$1" -c copy "$0" 2>/dev/null ||
      ffmpeg -hide_banner -loglevel error -nostdin -y -i "$1" -c copy -metadata:s:v:0 rotate=90 "$0"' "$VID/h264-1080p-rot90.mp4" "$VID/h264-1080p.mp4"
  fi
else skip "video/h264-*" "ffmpeg has no libx264"; fi
if has_enc libx265; then
  vclip video/hevc-1080p.mp4 1920x1080 3 -c:v libx265 -preset ultrafast -tag:v hvc1 -pix_fmt yuv420p -x265-params log-level=error -- -c:a aac
  vclip video/hevc-1080p-10bit.mkv 1920x1080 2 -c:v libx265 -preset ultrafast -pix_fmt yuv420p10le -x265-params log-level=error -- -c:a aac
  if [ "$QUICK" = 0 ]; then
    vclip video/hevc-4k.mp4 3840x2160 2 -c:v libx265 -preset ultrafast -tag:v hvc1 -pix_fmt yuv420p -x265-params log-level=error -- -c:a aac
  else skip video/hevc-4k.mp4 "--quick"; fi
else skip "video/hevc-*" "ffmpeg has no libx265"; fi
if has_enc libsvtav1; then
  vclip video/av1-1080p.mkv 1920x1080 3 -c:v libsvtav1 -preset 12 -crf 40 -pix_fmt yuv420p -- -c:a libopus
  if [ "$QUICK" = 0 ]; then
    vclip video/av1-4k.mkv 3840x2160 2 -c:v libsvtav1 -preset 12 -crf 45 -pix_fmt yuv420p -- -c:a libopus
  else skip video/av1-4k.mkv "--quick"; fi
elif has_enc libaom-av1; then
  vclip video/av1-1080p.mkv 1920x1080 2 -c:v libaom-av1 -cpu-used 8 -crf 40 -row-mt 1 -pix_fmt yuv420p -- -c:a libopus
else skip "video/av1-*" "no AV1 encoder in ffmpeg"; fi
if has_enc libvpx-vp9; then
  vclip video/vp9-1080p.webm 1920x1080 3 -c:v libvpx-vp9 -deadline realtime -cpu-used 8 -b:v 2M -pix_fmt yuv420p -- -c:a libopus
else skip "video/vp9-*" "ffmpeg has no libvpx-vp9"; fi

# ---------------------------------------------------------------- film thumbnails (docs/specs/video-thumbnails.md)
# Inputs for the frame-grab checks and `docs/perf.md` "Video thumbnails": a film that starts black
# (the 10 % frame is dark, the 25 % one is not), a short one (the 1 s rule), the hostile ones.
if has_enc libx264; then
  gen video/vt-dark-start-30s.mp4 "${FF[@]}" -f lavfi -i "testsrc2=size=640x360:rate=25,eq=brightness=-1:enable='lt(t,4)'" \
    -t 30 -c:v libx264 -preset veryfast -pix_fmt yuv420p "$VID/vt-dark-start-30s.mp4"
  gen video/vt-short-5s.mp4 "${FF[@]}" -f lavfi -i "testsrc2=size=320x180:rate=25" \
    -t 5 -c:v libx264 -preset veryfast -pix_fmt yuv420p "$VID/vt-short-5s.mp4"
  if [ "$QUICK" = 0 ]; then
    # ten hours long (one 64 x 36 frame a second: small, quick to make)
    gen video/vt-long-10h.mp4 "${FF[@]}" -f lavfi -i "testsrc2=size=64x36:rate=1" \
      -t 36000 -c:v libx264 -preset ultrafast -g 250 -pix_fmt yuv420p "$VID/vt-long-10h.mp4"
    gen video/vt-8k.mp4 "${FF[@]}" -f lavfi -i "testsrc2=size=7680x4320:rate=1" \
      -t 3 -c:v libx264 -preset ultrafast -pix_fmt yuv420p "$VID/vt-8k.mp4"
  else skip "video/vt-long-10h.mp4, video/vt-8k.mp4" "--quick"; fi
  # no picture at all
  gen video/vt-audio-only.mp4 "${FF[@]}" -f lavfi -i "sine=frequency=440:sample_rate=48000" \
    -t 3 -vn -c:a aac "$VID/vt-audio-only.mp4"
  [ -s "$VID/h264-1080p.mp4" ] && gen video/vt-truncated.mp4 bash -c \
    'head -c $(( $(wc -c < "$1") / 2 )) "$1" > "$0"' "$VID/vt-truncated.mp4" "$VID/h264-1080p.mp4"
else skip "video/vt-*" "ffmpeg has no libx264"; fi
[ -e "$VID/vt-empty.mp4" ] || { : > "$VID/vt-empty.mp4"; MADE+=("video/vt-empty.mp4 (0 bytes)"); }
gen video/vt-undecodable.mkv bash -c 'head -c 65536 /dev/urandom > "$0"' "$VID/vt-undecodable.mkv"

# ---------------------------------------------------------------- audio (tags + cover)
COVER="$TMP/cover.jpg"
"${FF[@]}" -f lavfi -i "testsrc2=size=600x600:rate=1" -frames:v 1 -q:v 4 "$COVER" 2>/dev/null
TAGS=(-metadata title="Fixture Tone" -metadata artist="Lucidra Test" -metadata album="Fixtures" \
      -metadata date=2024 -metadata genre="Test" -metadata track=1/3)
TAGS_AR=(-metadata title="نغمة الاختبار" -metadata artist="لوسيدرا" -metadata album="عينات" -metadata date=2024 -metadata track=2/3)
tone() { echo "sine=frequency=440:sample_rate=48000:duration=5"; }
if has_enc libmp3lame; then
  gen audio/tone-tagged-cover.mp3 "${FF[@]}" -f lavfi -i "$(tone)" -i "$COVER" -map 0:a -map 1:v -c:a libmp3lame -b:a 192k \
    -c:v copy -disposition:v attached_pic -id3v2_version 3 "${TAGS[@]}" "$AUD/tone-tagged-cover.mp3"
  gen audio/tone-arabic-tags.mp3 "${FF[@]}" -f lavfi -i "$(tone)" -c:a libmp3lame -b:a 128k -id3v2_version 4 "${TAGS_AR[@]}" "$AUD/tone-arabic-tags.mp3"
else skip "audio/*.mp3" "ffmpeg has no libmp3lame"; fi
gen audio/tone-tagged-cover.flac "${FF[@]}" -f lavfi -i "$(tone)" -i "$COVER" -map 0:a -map 1:v -c:a flac \
  -c:v copy -disposition:v attached_pic "${TAGS[@]}" "$AUD/tone-tagged-cover.flac"
if has_enc libopus; then
  # ffmpeg's ogg muxer cannot embed cover art; tags only.
  gen audio/tone-tagged.opus "${FF[@]}" -f lavfi -i "$(tone)" -c:a libopus -b:a 96k "${TAGS[@]}" "$AUD/tone-tagged.opus"
  skip "audio/tone-tagged.opus cover" "ffmpeg ogg muxer cannot write METADATA_BLOCK_PICTURE"
else skip "audio/*.opus" "ffmpeg has no libopus"; fi
gen audio/tone-tagged-cover.m4a "${FF[@]}" -f lavfi -i "$(tone)" -i "$COVER" -map 0:a -map 1:v -c:a aac -b:a 128k \
  -c:v copy -disposition:v attached_pic "${TAGS[@]}" "$AUD/tone-tagged-cover.m4a"

# ---------------------------------------------------------------- edge cases (robustness, §11)
[ -e "$EDGE/empty.jpg" ] || { : > "$EDGE/empty.jpg"; MADE+=("edge/empty.jpg (0 bytes)"); }
if [ -s "$IMG/square-1024.jpg" ]; then
  half() { head -c $(( $(wc -c < "$1") / 2 )) "$1" > "$2"; }
  gen edge/truncated.jpg half "$IMG/square-1024.jpg" "$EDGE/truncated.jpg"
fi
[ -s "$IMG/alpha-800x600.png" ] && gen edge/png-named.jpg cp "$IMG/alpha-800x600.png" "$EDGE/png-named.jpg"
[ -s "$IMG/square-1024.jpg" ] && gen "edge/صورة عربية.jpg" cp "$IMG/square-1024.jpg" "$EDGE/صورة عربية.jpg"
else
  skip "video/*, audio/*, edge/*" "--images-only"
fi

rm -rf "$TMP"

# ---------------------------------------------------------------- summary
( cd "$OUT" && find . -type f ! -name MANIFEST.tsv | LC_ALL=C sort | while IFS= read -r f; do
    printf '%s\t%s\n' "${f#./}" "$(wc -c < "$f" | tr -d ' ')"; done > MANIFEST.tsv )
echo
echo "Made: ${#MADE[@]}   Kept (already present): ${#KEPT[@]}   Skipped: ${#SKIPPED[@]}"
for m in "${MADE[@]+"${MADE[@]}"}"; do echo "  + $m"; done
echo "Skipped:"
for s in "${SKIPPED[@]+"${SKIPPED[@]}"}"; do echo "  - $s"; done
echo "Total size: $(du -sh "$OUT" | cut -f1)  (manifest: $OUT/MANIFEST.tsv)"
