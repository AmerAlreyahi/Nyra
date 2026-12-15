# 2026-12-15: seek previews on the scrubber (spec SP, branch `claude/seek-previews`)

Spec `docs/specs/seek-previews.md` (AC-SP-1..6, "As built" at its end). Numbers `docs/perf.md` "Seek previews".

## Done

- Engine: `grab::frame_at_within` (one frame at a time, keyframe seek) beside `frames_within`; the per-film setup is
  shared (`on_film`, `open`). Helper protocol 2 adds `OP_AT`; the app calls `grab::child::frame_at`. Same helper
  process, same pool, same failures (ADR 0018); no second decoder.
- Library: `lucidra-library::seek` (slots, ±5 order, cache path, owner-only atomic write, joined to `thumbs::trim` and
  `thumbs::clear`); `thumb::from_bytes_fit` in media.
- App: `video::seek` (lazy queue, cancel flags as generation tokens, 64-texture LRU, failure memory), `Msg::SeekThumb`,
  the scrubber's `Hover.thumb` filled in `view::video`.
- Tests: one or more per AC (names carry `ac_sp_n`); `tests/seek_previews.rs` runs the real helper and a 1080p film.
  Goldens `player-scrub-seek-thumb-{daylight,sapphire,oled}-{ltr,rtl}@1x.png`.

## Design differences

Chapter title missing on the card (the Player has no chapters yet); the Player chrome around the card differs from the
old design render as it already did before this change. The card itself (frame, radius, timecode) matches.

## Next

Chapters from mpv for the card's title and the chapter list menu (design open question 2).
