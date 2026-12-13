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

- **AC-TZ-9 Edge to edge at the small levels** (owner, 2026-12-13, "Timeline zoom look": "Perfect all 3 are
  good"). At Small and Tiny a day whose items fit in less than a full row (its last row) fills the width
  instead of ending early with empty space at the end side, but only when that keeps its tiles within 1.5x of
  the level's target height; a day of one or two photos would grow into giants and stays a short row at the
  target height (the usual justified rule). Large, Medium, Months, Years and the Square layout are unchanged
  (Square cells stay equal squares).

## Out of scope

Zoom in the Folders grid (later, same code); a smaller "micro" thumbnail tier (measure first);
place / map groupings.

## Built (branch `feat/timeline-zoom`)

**Levels** (`crates/lucidra-app/src/zoom/shape.rs`; tiles per row measured at the 1280 px window's grid
width, 958 px, with a mixed-aspect library, `shape_tests.rs`):

| Level | Target tile height | Gap | Heading row | Tiles per row at 958 px |
|---|---|---|---|---|
| Large | 440 px | 8 | 44 px, day words as today | 2.0–3 |
| Medium | 168 px (today) | 6 | 44 px | 5 |
| Small | 112 px | 4 | 36 px | 8 |
| Tiny | 56 px | 2 | 26 px, thin label (13 px strong + note) | 14 |
| Months | 72 px square cells | 2 | 40 px: `December 2026 · 124 items` | about 12 |
| Years | 130 px square cells, 6 covers | 8 | 56 px: `2026 · 9,431 items` | 6 covers in one row |

Justified or square follows the existing Justified / Square switch for Large to Tiny; Months and Years
are always square mosaics. A year's covers are its newest six items.

**Settings** (AC-TZ-5): `[library] timeline_zoom` and `videos_zoom` (lowercase level names, junk reads as
`medium`). Density stays stored and unused (Settings › Appearance › Density still says "applies when lists
and the grid arrive"; it was never read by the grid and nothing replaces it there, so no setting is removed).

**Gestures** (AC-TZ-1; "Ctrl" is `modifiers.command()`: Ctrl on Windows and Linux, Cmd on macOS, the Mac convention, so Cmd + scroll and Cmd `+` / `-` / `0` there): Ctrl + wheel (kit `zoom_input::zoomable`, captured so the area under it does not
scroll; a plain wheel scrolls), Ctrl `=` / `+` bigger, Ctrl `-` smaller, Ctrl `0` Medium.
Touchpad pinch by OS: **Windows** sends a pinch as Ctrl + wheel lines (the driver holds a synthetic Ctrl,
winit reads it with `GetKeyState` on every wheel message), handled as Ctrl + wheel. **macOS** winit emits
`PinchGesture`, but `iced_winit` 0.14.1 has no arm for it (`conversion.rs`), so iced delivers no event for it;
the accumulator (`Pinch::magnify`) is written and tested, the wiring waits for iced (or a patch) to forward it;
until then macOS zooms with Cmd + two-finger scroll. **Linux** (X11, Wayland): winit 0.30 has no pinch event
there; Ctrl + two-finger scroll works. Windows pinch is unverified on real hardware (needs the owner's run).

**Anchor** (AC-TZ-3): the tile under the pointer (the top-left visible tile with the keys) keeps its place on
screen, as a position in the full day order so it is found in every cut; a month heading or a year heading (or
a year's cover) opens the next level down at that heading.

**Glide** (AC-TZ-4): the grid's reflow (`reflow.rs`) between the two layouts, tiles found in both by their day-order
position, riding the scroll offset's move; only tiles near the screen are built; headings of a regrouped step
appear when the glide ends. Reduced motion: instant.

**Last row fill** (AC-TZ-9, `Metrics::fill_last`, set for Small and Tiny by `Shape::metrics`; `Grid::justified`):
the last row of a day is laid out at the height that makes it span the width exactly,
`(width - gaps) / sum of aspects`, when that is at most 1.5 x the target (Small 112 px: up to 168 px; Tiny
56 px: up to 84 px); otherwise at the target height as before. Tests: `grid_fill_tests.rs`. Goldens
`zoom-small-*` / `zoom-tiny-*` (Daylight, Sapphire, OLED, LTR, RTL) regenerated.

### Differences from the design

The canvas has no zoom, months or years board (`design/canvas/`: nothing for density, months or years), so
the owner approves these:

1. Month and year headings are text rows (name and count) with no card, background or divider.
2. A year "card" is its heading and one row of six covers; it has no card chrome.
3. Month and year headings are clickable (open the next level down); no hover affordance beyond the pointer.
4. The Tiny level hides the video length pill (tiles too small), other levels keep it.
5. No on-screen zoom control or level label; the keys, wheel and pinch are the controls.
6. Sideways, the spot stays within one tile of the pointer only as far as the rows allow: the tile lands
   where its row puts it, and when that is more than a tile width from the pointer the step pins the
   tile under the pointer in the row above, the same row or the row below (the nearest in the day order,
   a neighbour of the one first under the pointer). A row that ends short of the pointer gives its last
   tile. Exact x of the very same photo is impossible in a justified layout.
7. The video length pill shows on every level but Tiny; on a narrow tile it is the compact form (the
   length alone, a 4 px margin) or, if even that does not fit, absent.
8. The shortcut sheet (`?`) does not list the zoom keys yet (it would change its goldens and strings: a follow-up).
