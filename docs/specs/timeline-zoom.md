# Spec TZ: timeline zoom (sizes, months, years)

Owner, 2026-12-13: "when i zoom in and out in this page, the timeline gets shrunk or extended,
like iOS and Samsung", then picked **full zoom with months and years**. Reference: iPhone Photos
(Library: years · months · days · all photos, pinch to change), Samsung Gallery (pinch through
sizes to month and year grouping), Immich mobile (pinch changes tiles per row; the iOS-style
version is an open PR, immich#28641).

## Acceptance criteria

- **AC-TZ-1 Gestures.** On the Timeline (and the Videos page, which shares the grid): Ctrl + mouse
  wheel, touchpad pinch (iced's pinch / Ctrl-wheel events per OS) and Ctrl + `=` / Ctrl + `-`
  (Ctrl + `0` back to the default) step the zoom. Plain wheel still scrolls. Arabic / RTL: the same
  keys; the layout mirrors.
- **AC-TZ-2 Levels.** Zoom in to zoom out: **Large** (about 2–3 tiles per row at 1280 px),
  **Medium** (today's default), **Small**, **Tiny** (about 12–16 per row, day headers shrink to
  thin labels), **Months** (one section per month: month name + count, a dense mosaic of square
  thumbnails, no day headers), **Years** (one card per year: year + count and a few cover
  thumbnails). Exact sizes follow the design boards if they have them; else they are listed as
  differences for the owner.
- **AC-TZ-3 Anchor.** The photo (or month / year) under the pointer stays under the pointer
  across a zoom step; with keys, the top-left visible item stays in place. Clicking a month opens
  the Small level scrolled to that month; clicking a year opens the Months level at that year.
- **AC-TZ-4 Motion.** A step glides (tiles move and scale to their new places, the existing
  reflow GLIDE / Stagger primitives, AC-ML-4), and only visible tiles animate. Reduced motion:
  instant.
- **AC-TZ-5 Memory.** The level is remembered per page in settings (`[library] timeline_zoom`),
  and replaces the unused Density setting for the grid (Density stays stored for later use
  elsewhere, or is removed; builder lists which).
- **AC-TZ-6 Perf.** 100k items: a zoom step stays under the 16 ms frame budget at rest and while
  gliding (the 100k grid test). Tiny / Months use the existing 320 px thumbnail cache, with no new
  decode, and request only on-screen thumbnails. Idle after the glide: clock off. Numbers in
  `docs/perf.md`.
- **AC-TZ-7 Year rail and empty state.** The year rail keeps working at every level; the Years
  level hides it. Empty library: no zoom, no crash.
- **AC-TZ-8 Proof.** Goldens for each level (Daylight + Sapphire + OLED, LTR + RTL), a test that
  the anchor item stays under the pointer, key and Ctrl-wheel tests, and a pinch test per OS
  event type.

## Out of scope

Zoom in the Folders grid (later, same code); a smaller "micro" thumbnail tier (measure first);
place / map groupings.
