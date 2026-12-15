# 2026-12-15: floating players, real glass and a scrubbable line (branch `claude/float-glass`)

Spec `docs/specs/float-glass.md` (AC-FG-1..4).

## Done
- `glass::live` (kit): window snapshot retaken on a stamp, throttled; the app's floating layer uses it
  (`view/current.rs`, `backdrop_stamp`).
- `FloatPlayer.progress` became `scrub: Scrubber` (thin); song uses `player::Msg::{Seek,Hover}`, film
  `video::Msg::{Seek,SeekDone,Hover}`; hover keeps during a drag; expand/stop clear the timecode.
- Tests and goldens (`fg-*`, kit `float_player-*`, GPU renders `docs/design/glass/float-*`).

## Next
Owner: look at the glass on a real GPU (capture time while scrolling under the pill).
