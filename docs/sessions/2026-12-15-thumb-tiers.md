# 2026-12-15 — Sharp thumbnails in three sizes (TT)

Branch `claude/thumb-tiers` (from `claude/sleepy-cannon-e4uhiu`). Spec `docs/specs/thumb-tiers.md` (AC-TT-1..6).

## Built

- `lucidra-media/src/image/thumb.rs`: `TIERS` (320, 640, 1280), `tier_for(px)` (the smallest tier that covers a
  tile's device pixels), `make_at` / `decode_cached_at` (the old `make` / `decode_cached` are the 320 case). A tier
  above the base decodes the real image to that size (screen-size decode, ICC as before); a RAW or HEIC takes its
  larger embedded preview when it is big enough and says `Unsupported` when not (the smaller tier stays).
- `lucidra-library/src/thumbs.rs`: `thumbs/<side>-v2/` folders, `file_at` / `folder_at` / `load_or_make_at`. On a miss the
  largest smaller tier on the disk goes to the preview callback first; usage, trim and Clear walk every tier folder
  (`sweep_old_versions` keeps all three). `frames::best_at` decodes a film's grabbed frame to the tier (the grab
  helper's frame is already full size, so one grab per film per tier needed no helper change).
- `lucidra-app/src/library/`: `Thumb::Picture.tier`; `Inbox::Sharp(id, tier, picture, wrote)` for the tiers above
  the base; `ask` takes a tier per position (`want`: the tiles on screen ask `tier_for(max(w, h) x device scale)`, what
  is only around the screen keeps 320); a sharper request replaces a smaller one still out (one request per file,
  stale ones cancelled as before); a sharper picture takes the smaller one's place at once (no fade: same tile, same
  size, only crisper; the first picture of a tile still fades as before); a late smaller picture or a preview never
  replaces a sharper one; a file with nothing sharper keeps its picture and is not asked that tier again. The
  request key includes the device scale (a move to another screen asks again).

## Decisions / differences (the owner approves each)

1. **The swap is instant, not a crossfade** (the brief: no bouncy motion, "a plain crossfade or instant"): the tile is
   the same size before and after, so only crispness changes.
2. **At 100 % the tiles of today's rows still ask 320** (a 168 px row is <= 320 px wide); 640 starts at 200 % scale
   or at the Large / Medium zoom levels, 1280 for a ~900 px tile (Large at 100 %, most tiles at 300 %).
3. **Nothing is pre-made and the first ask of a tile is its own tier** (no 320-then-640 sequence): the Videos page on
   a high-DPI screen on a fresh library makes 640 only. A tile with nothing on the disk shows the embedded preview
   (photos) or its placeholder (films) until its tier is made.
4. A Folders (square, cropped) tile is sized by its longer side, not by the thumbnail's cover-scale (`ponytail:` in
   `scrolling.rs`).
5. The 1280 tier of a film that libmpv cannot grab again, or a RAW without a big preview, keeps the 320 picture.

## Proof

- Tests per criterion: `thumb_tests.rs` (tier_for, make_at, decode_cached_at), `thumbs_tiers_tests.rs` (folders, on
  demand only, show-first, film grabbed once per tier, trim / Clear), `library/tiers_tests.rs` (tile -> tier, replace,
  swap, bytes), `tests/thumb_tiers.rs` (the crispness assertion and the goldens). With `tier_for` replaced by the
  base tier four of the six app tests fail.
- Goldens: `crates/lucidra-app/tests/fixtures/tiers-{before,after}-{daylight,sapphire,oled}-{ltr,rtl}@1x.png`
  (the Timeline at Large, one fine-detail picture drawn from the 320 tier, then from the 1280 tier).
- Numbers: `docs/perf.md` "Thumbnail tiers".
