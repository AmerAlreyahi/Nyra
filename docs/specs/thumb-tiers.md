# Spec TT: sharp thumbnails at every zoom (three sizes)

Owner, 2026-12-15: zoomed-in Timeline and Videos tiles are blurry, because every thumbnail is 320 px and a zoomed tile
is ~900 px wide. PLAN §2 "show something immediately, refine later" and §4 thumbnail cache.

## Acceptance criteria

- **AC-TT-1 Tiers.** Thumbnails exist in three long-edge sizes: 320 (today's), 640 and 1280, in
  `thumbs/<size>-v<n>/…` beside today's folder. The grid picks the smallest tier ≥ the tile's on-screen size in
  physical pixels (logical × the window's scale factor).
- **AC-TT-2 Show first, sharpen after.** A tile always shows the best tier already in memory or on disk at once
  (never empty, never a spinner) and swaps to the right tier when it arrives, without a flash.
- **AC-TT-3 Only on demand.** 640 and 1280 are made only for tiles on screen that need them (zoomed in, the Videos page,
  high-DPI), visible-first, through the existing thumbnail queue with cancel on scroll; nothing is pre-made for the
  whole library. 320 stays as today.
- **AC-TT-4 Sources.** Photos: a tier larger than the embedded JPEG preview decodes the real image (screen-size decode,
  ICC converted as today); RAW and HEIC use their larger preview when it is big enough. Videos: the frame is grabbed
  again at the tier size through the shared helper (one grab per film per tier).
- **AC-TT-5 Cost.** Memory: textures follow the existing grid budget (a bigger tier counts its real bytes). Disk: the
  existing cache trim and Clear cover every tier. Numbers in perf.md: time to the sharp 1280 tile for a 24 MP JPEG and a
  1080p film, and cache size per 1,000 items per tier.
- **AC-TT-6 Proof.** Tests per AC; goldens of a zoomed Timeline tile before → after (Daylight, Sapphire, OLED).

## Out of scope

Pre-generating tiers in the background; tiers above 1280.
