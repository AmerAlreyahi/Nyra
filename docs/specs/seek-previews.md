# Spec SP: video seek previews (thumbnail on the scrubber hover)

PLAN.md §5 player ("hover thumbnail preview on the scrubber"), §4 cache (`cache/seek-thumbs/{asset_id}/`), design
`docs/design/components/scrubber.md` (anatomy, "Implemented (review PR 1)": the kit's `Scrubber` already draws the preview
card with the chapter title and timecode; what is missing is the picture). Frames come from the shared grab helper
(video thumbnails, ADR 0018), never a second decoder.

## Acceptance criteria

- **AC-SP-1 Slots.** The preview shows what the film shows at the hovered time. A slot is 1/600 of the film, at least
  0.5 s and at most 10 s under 1 h, 20 s beyond; 160 px wide, height by aspect. The hovered position maps to the slot it is
  in; the card shows the exact frame at that slot's middle. (Changed 2026-12-22: fixed 10 s slots and keyframe seeks
  showed one wrong picture over a whole short recording.)
- **AC-SP-2 Lazy, with a small prefetch.** Nothing is grabbed until the pointer first hovers the scrubber (design open
  question 1, the proposed answer). Then the hovered slot is grabbed first, then ±5 slots around it, nearest first. A new
  hover reprioritises: stale requests are dropped (generation tokens), at most one grab in flight per film, and grabs run
  through the existing helper process off the UI thread. Leaving the scrubber cancels the pending prefetch.
- **AC-SP-3 Never empty, never a spinner.** While the hovered slot isn't ready the card shows the nearest cached slot; with
  none it shows only the chapter title and timecode (design). The card never waits on disk or a grab.
- **AC-SP-4 Cache.** Thumbs are written to `cache/seek-thumbs/{asset_id}/{slot}.jpg` (written beside, then renamed,
  private permissions), reused across sessions, and dropped with the film's other cache when the film leaves the library
  (the existing cache cleanup). A hostile or broken film gives no thumbs and no retries storm (the helper's failure
  memory).
- **AC-SP-5 Budgets.** The first hovered thumb appears ≤ 250 ms on a local 1080p film (measured, perf.md); hovering
  costs no UI-thread work beyond a texture upload of a 160 px image; at most N decoded thumb textures stay in memory
  (a small LRU, e.g. 64). Idle (no hover) does no work.
- **AC-SP-6 Both forms.** The Player's full scrubber shows the preview. The mini player's thin scrubber shows only the
  timecode (no picture: the window is too small). Goldens of the hovered scrubber with a thumb (Daylight, Sapphire,
  OLED; LTR and RTL: the scrubber is never mirrored).

## Out of scope

Chapter list menu (open question 2), the playlist panel, thumbnails for audio files, background pre-generation of whole films.

## As built (differences from the text above, and why)

Status: built on branch `claude/seek-previews` (from `claude/sleepy-cannon-e4uhiu`). Notes
`docs/sessions/2026-12-15-seek-previews.md`, numbers `docs/perf.md` "Seek previews".

- **Where it lives.** `lucidra-library::seek` (slots, the ±5 order, the cache path, the owner-only write, the trim
  hook), `lucidra-player::mpv::grab` (`frame_at_within`, one more engine entry on the same handle, limits and failures)
  and `grab::child` (a second request type `OP_AT` on the same helper protocol, protocol 2: no second process type, no
  second decoder), `lucidra-app::video::seek` (the queue, the cancel flags, the LRU, the job on a `jobs::blocking`
  thread) and the one line in `view::video` that hands the card its picture. `lucidra-media` gained
  `thumb::from_bytes_fit(bytes, side)` (the thumbnail's own DCT-scaled decode at 160 px).
- **A slot is shown by the frame at its middle** (`(slot + 0.5) * step`, kept inside the film), so "the nearest slot" is the
  slot the position falls in and the first slot is never the black opening frame.
- **The seek is exact** (`absolute+exact`), decoded from the keyframe before the slot's middle on every core. A
  preview has 3 s in all (`PREVIEW_TIMEOUT`): a slot further from a keyframe than that reaches is not asked again and
  the card keeps the nearest picture made.
- **A grab made ahead stops** when the pointer asks for a picture not made yet.
- **The film's cache id is its quick id and modification time** (`seek::film_id`, read from the file on the worker,
  once per film per session), because the Player opens films the library may not know. A cached picture's name is its
  time in ms.
- **"Dropped with the film's other cache when the film leaves the library"** is done by the cache's existing cleanup
  only: `thumbs::trim` (least recently used first, same cap) and `thumbs::clear` now include
  `seek-thumbs/`. The library has no hook that fires when a film leaves it (its thumbnails are not dropped then either);
  a hook would be one `remove_dir_all` of the film's `seek-thumbs/{id}` folder where that exists.
- **Failure memory.** A slot that gave nothing is not asked again in the session; three failures in a row end the
  film's previews for the session (no retry storm); "no libmpv" ends them at once. A cancelled or busy grab is not a
  failure; a grab past its time counts towards the three only while the film has given nothing.
- **At most 64 decoded previews** (about 57 KB each, 3.7 MB) stay as textures; the least recently shown leave first.
- **Mini player.** The kit's thin scrubber already drops the picture (`thin()` clears `Hover::thumb`); a test pins it.
- **Chapter titles** are not on the card yet: the Player does not read chapters (out of scope 2 of the design).
