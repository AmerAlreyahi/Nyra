# 2026-12-15 — Next video and Up next like option A (NV)

Branch `claude/next-video` (from `claude/sleepy-cannon-e4uhiu`). Spec `docs/specs/next-video.md` (AC-NV-1..6); owner
decisions rows "Next video" and "Video Up next" in `docs/design/owner-decisions-2026-12-07.md`.

## Built

- `video/playlist.rs`: the playing film's folder as a list, from the catalog when a film is opened (`State::film_list`):
  its videos in the folder's order (newest first, the library's), with each film's asset id (for its thumbnail),
  length and picture height. `previous()` / `next()` are `None` at the ends (no repeat). `quality()` reads a height as
  `1080p` / `4K`. A film the library does not hold has no list (plays alone).
- `Video`: `list`, `next_card`; `Msg::Step(bool)` (⏮ ⏭, N, Shift+N, Play now), `PlayAt(i)` (a row), `CancelNext`
  (Cancel, Esc), `AutoNext(bool)` (Settings). Stepping opens the film through the normal `open` (so the resume card of
  AC-VIDEO-9 shows for an earlier film, AC-NV-3) and keeps the card / expanded state. At `Ended`, with the setting on and
  a next film, `next_card` starts; the beat opens the next film at `NEXT_AFTER` (5 s); a replay or Esc or Cancel clears
  it; a film on loop never ends.
- Views: `view/film_list.rs` (the Up next rows and the end card, one frame / meta builder shared by both),
  `view/video.rs` (⏮ ⏭ in the transport; the narrow bar is Up next · ⋯ · ×, with the volume control moved into the
  `⋯` menu; the card's layer), `view/current.rs` (the panel is a sheet across the window, at most 60 % high, under 800 px).
  `library/films.rs` asks the library for the frames of the films round the playing one (the grid's thumbnail
  path, no new decoder); `want_thumbs` takes the Up next list or card as a wanted set.
- Narrow is now under 800 px (was 760), the Player's minimum window is 480 × 270 (`window::set_min_size` while a film
  covers the window, the library's 720 × 480 otherwise).
- Settings › Player › Video: "Play the next video automatically" (`player.autoplay_next`, on by default; EN + AR).
- Motion: the card fades in (`Fades::next`, PANEL pace); it goes at once; rows have no hover motion. Nothing moves or
  bounces.

## Tests

`video/next_tests.rs` and `video/playlist_tests.rs` (one test per AC, ID in the name), `lucidra-core` settings test,
goldens in `tests/video.rs`: `player-nv-list-{wide,1000,700}`, `nv-more-700`, `nv-min` (480 × 270), `nv-first`, `nv-last`,
`nv-card`, Daylight + Sapphire + OLED (the first / last two: Daylight + Sapphire), LTR + RTL. The older Player goldens
changed only by the new buttons (and the narrow bar). Proved once: with the card's start turned off, the two AC-NV-2
tests fail.

## Differences from the canvas (the design is not readable here; the owner approves each)

1. Rows have no hover colour (owner's "no bounce" rule; the calm-hover work may add one for the whole kit).
2. Frames are asked only for the 17 films round the playing one (`ponytail:` in `film_list.rs`).
3. Under 800 px the sheet is at most 60 % of the window; Up next stays a button in the narrow bar (with ⋯ and ×).
4. The card fades in but not out; when it is open at the same time as the side panel the card draws over it.
5. A film outside the library has no neighbours (⏮ ⏭ dimmed, one row in Up next).
6. The `?` sheet gets one row, "Previous / next video: Shift+N N".

## Next

Folder lists of hundreds: ask frames by the list's scroll offset. A film opened from outside the library: list its folder
from the disk.
