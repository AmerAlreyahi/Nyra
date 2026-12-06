# timeline_rail

## Purpose

A scrubbable date scrollbar on the end edge of the Timeline grid (Immich / Google Photos style).
It replaces the normal scrollbar in date-sorted views: its height maps **time**, not pixels.
Dragging it shows a date bubble and jumps the grid.

## Anatomy

```
 grid …                                   ┃  2025 ─ year label (RAIL_LABEL, text_sub)
                                          ┃   ·    month dots (2 px, text_muted) — one per month with items
                       ╭───────────╮      ┃   ·
                       │ June 2025 │ ◀────╋━━    hover / drag line (2 × 20, accent) + bubble
                       ╰───────────╯      ┃   ·
                                          ┃  2024
                                          ┃   ·
                                          ┃▐▌    current viewport marker: 4 × (viewport share) pill, text_sub @ 50 %
```

- Column `rail::W` 44 (compact 36), inside the content card at its end edge, full grid height
  (below the view header). Transparent background; `divider` 1 px line on its start side only
  while hovered or dragged.
- **Year labels** `RAIL_LABEL` 11 Semibold, `text_sub`, at the y of the year's first item.
  When labels would be closer than 18 px, every other year is dropped (keep the first and last).
- **Month dots** 2 px, `text_muted` (decorative), shown only on hover.
- **Viewport marker**: a 4 px wide pill whose height = the viewport's share (min 24), `text_sub`
  at 50 %, at the end edge.
- **Bubble** while hovering/dragging: `surface::hint` pill (`dropdown` fill, `rim`, radius 12,
  `CONTROL` text "June 2025"), 8 px from the rail toward the grid, vertically centred on the
  pointer.

## Kit primitives

`surface::hint` (bubble), `scroll` (the grid's scroll state), `focus::Stop` with `steps`.
**NEW**: the rail widget (maps y ↔ date bucket via the precomputed `(month, first_row_y,
count)` table from the grid layout).

## Mapping

The rail height is split **per month bucket proportional to the bucket's content height** in the
grid, not linearly by date. Busy months get more rail and empty years take no space. This is how
Immich does it: dragging feels even over content. The year labels sit where their buckets start.

## States

| State | Look |
|---|---|
| Rest | Year labels + viewport marker only. |
| Hover | Month dots, the hover line and the bubble for the month under the pointer. The grid does not move. |
| Pressed / dragging | Bubble follows. The grid jumps to the month's first row **on every move** (cheap: only visible rows are built; thumbnails for skipped areas are cancelled by generation token). The viewport marker follows. |
| Focused | `accent_soft` shade over the rail column + the bubble shows the current month. |
| Disabled | Hidden when the view is not sorted by date or has < 2 screens of content. |
| Loading | During indexing, buckets grow live. The rail recomputes at most once per second. |
| Error | n/a |

## Keyboard

One focus stop (between the grid and the next card). When focused: **↑ / ↓** previous / next
month, **Page Up / Down** previous / next year, **Home / End** newest / oldest. The grid jumps.
**Enter** moves focus into the grid at the first item of that month. Global: **Ctrl + ↑ / ↓**
from the grid jumps by month without focusing the rail.

## RTL

The rail sits on the **left** (end) edge; the bubble opens to its right (toward the grid). Year
labels use Western digits. Vertical direction is unchanged (newest at the top).

## Motion

Bubble: `OPEN`/`CLOSE` (210 / 150) opacity + 8 px rise on hover in/out. Dots: 120 ms fade. No
animated grid scroll on drag (instant jumps). Reduced motion: no fades.

## Accessibility

Role scrollbar-like slider, name "Timeline", value "June 2025". Year labels are text, not just
marks.

## Open questions

1. Show the rail in Folders and Albums (sorted by date) too, or Timeline only? Proposed:
   anywhere sorted by date with > 2 screens.
