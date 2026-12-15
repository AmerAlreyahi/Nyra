# Spec SP: video seek previews (thumbnail on the scrubber hover)

PLAN.md §5 player ("hover thumbnail preview on the scrubber"), §4 cache (`cache/seek-thumbs/{asset_id}/`), design
`docs/design/components/scrubber.md` (anatomy, "Implemented (review PR 1)": the kit's `Scrubber` already draws the preview
card with the chapter title and timecode; what is missing is the picture). Frames come from the shared grab helper
(video thumbnails, ADR 0018), never a second decoder.

## Acceptance criteria

- **AC-SP-1 Slots.** A film has seek-thumb slots every 10 s under 1 h and every 20 s beyond (design table), 160 px wide,
  height by aspect. The hovered position maps to the nearest slot; the card shows that slot's frame.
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
