# compare_view

## Purpose

Two or four images side by side with **synced zoom and pan**, so near-identical shots can be
judged. It is used from the Viewer (Compare with…), from a Library selection of 2–4 items, and
as the core of the Duplicates review (Phase 4), where a "keep" choice is added.

## Anatomy

```
2-up, 1280 × 800 (stage = canvas; 2 px divider in `rim` between panes)
┌──────────────────────────────────────┬──────────────────────────────────────┐
│ (A IMG_2041.HEIC · 4032×3024 · 3.1 MB)│ (B IMG_2042.HEIC · 4032×3024 · 2.9 MB)│  GLASS pills, top start of each pane
│                                      │                                      │
│            image A                    │            image B                    │  same zoom, same centre point
│                                      │                                      │  (in image-relative coordinates)
│                                 [★ Best]                                     │  duplicates only: accent chip
│ ░░░░░░░░░░░░░░░░░░░░░░░░░░░░░ SCRIM_BOTTOM ░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░ │
│        ╭───────────────────────────────────────────────────────────╮       │
│        │ [2-up|4-up]  (🔗 sync)  (−)100%(+)  (⇆ swap)  │ (✓ Keep A)(✓ Keep B) │       │  floating_toolbar
│        ╰───────────────────────────────────────────────────────────╯       │
└──────────────────────────────────────┴──────────────────────────────────────┘
4-up: 2 × 2 grid, same rules. Focused pane: SELECT_RING inset 4 px.
```

- **Panes**: each is a Viewer stage (tiled GPU rendering, same zoom code). Divider 2 px `rim`
  (over media: `media::CARD_EDGE`).
- **Labels**: per pane, `GLASS` pill: letter (A–D, `BADGE`), file name (mono, ellipsised in the
  middle), resolution and size. Differences are highlighted: a value that differs from pane A's
  is drawn in `accent`-tinted white (`#ffffff` text, `accent` underline 2 px), so "larger" and
  "sharper" are visible at a glance.
- **Toolbar** ([floating_toolbar](floating_toolbar.md) body): layout segmented (2-up / 4-up,
  kit `segmented`), sync toggle (`link` glyph, on by default), zoom group, swap (2-up only).
  Duplicates mode adds the keep group at the end: "Keep A", "Keep B" (or a menu in 4-up),
  "Keep both".
- **Best** chip (duplicates): `accent` fill, `themes::on()` text, on the auto-picked best
  (highest resolution → largest file → oldest date, PLAN Phase 4).

## Kit primitives

Viewer stage ×N, [floating_toolbar](floating_toolbar.md), `segmented`, `icon_button`,
`surface::hint` on `GLASS`, `chip`, `focus::Stop` per pane.

## Sizes and tokens

| Part | Value |
|---|---|
| Panes | equal split; 2-up: (w − 2) / 2 each. 4-up: 2 × 2. |
| Min pane | 320 × 240. Below that 4-up is disabled (2-up only). |
| Labels | 12 from the pane's top start; `GLASS` pill radius 12, padding [6, 10] |
| Sync | Zoom = the same **scale relative to each image's own pixel size** ("100 %" = 1:1 pixels in every pane). Pan = the same normalised centre (0..1 of each image). Images of different resolutions show the same region. |

## States

| State | Look |
|---|---|
| Rest | All panes fitted, sync on. |
| Hover | Hovered pane: its label shows full (no ellipsis); a 1 px crosshair at the same normalised point in the other panes (`text` at 50 %) while Alt is held. |
| Pressed (drag) | Pans all panes (sync on) or just this one (sync off). |
| Focused | Focused pane: `SELECT_RING` inset 4 px. Keys act on it (sync off) or on all. |
| Disabled | 4-up with fewer than 3 images: the 4-up segment is disabled. |
| Loading | Each pane loads on its own: preview first, full-res after (Viewer behaviour); the zoom readout shows `—` until all are decoded at the needed level. |
| Error | A pane that cannot decode shows the Viewer's error card scaled into the pane ("Can't open this image", Show in folder). The others keep working. |
| Duplicates resolved | After Keep A: B's pane shows a `trash` badge "Will move to trash" + an Undo link; applied when moving to the next group (flow 5). |

## Keyboard

| Key | Action |
|---|---|
| Ctrl + 1–4 | Focus pane A–D (plain 0 / 1 stay zoom fit / 100 %, as in the Viewer) |
| Tab / Shift+Tab | Next / previous pane, then toolbar |
| + / − / 0 / 1 | Zoom (synced) in / out / fit / 100 % |
| Arrows | Pan the image by 10 % (when zoomed); else nothing |
| L | Toggle sync |
| X | Swap A and B (2-up) |
| K then A–D | Keep that one (duplicates) |
| Enter | Open the focused pane in the Viewer |
| Esc | Back |

## RTL

Pane order mirrors: A is on the **right**. Labels are at the top right of each pane. The image
content and the pan direction (drag right = content moves right) are not mirrored. The arrows
pan the image in screen directions.

## Motion

Synced zoom: `ZOOM` 160 ms in all panes together (one clock). Layout switch 2-up ↔ 4-up: no
animation (instant re-layout). Reduced motion: zoom jumps.

## Accessibility

Each pane is named "Image A, IMG_2041.HEIC, 4032 by 3024, 3.1 MB, best". Differences are not
shown by colour alone (underline + the values themselves).

## Open questions

1. A "swipe" / slider-overlay mode (one image over the other with a draggable split) is great
   for edits. Add it as a third layout in Phase 4?
2. For video duplicates, compare first frames only, or play both synced? Proposed: first frames
   + metadata in v1.

## Implemented (review PR 1, `crates/lucidra-kit/src/compare_view.rs`)

- **Labels** sit below the window's top bar in the top panes (`panes(layout, top, ..)`). The
  letter is an `accent` disc; differing values are white with a 2 px `accent` underline. A long
  name is cut in the middle at 200 px, and each pane clips its own layers.
- **Best chip** sits under the label (start edge), not at the bottom: the toolbar owns the
  bottom centre.
- **Toolbar:** the layouts are two icon buttons (`columns-2`, `grid-2x2`, chosen =
  `accent_soft`), not the kit's `segmented` (a recessed track inside a raised segment read as
  a third level). Swap uses `repeat` until `arrow-left-right` is added to the subset font.
- **No scrims** in Compare: the panes' letterbox is mostly stage, and the labels are on
  `GLASS`.
