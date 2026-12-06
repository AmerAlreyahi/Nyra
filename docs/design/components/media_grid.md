# media_grid

## Purpose

A virtualised grid of photos, videos and audio covers. Two layouts: **justified** (rows of equal
height, each item at its true aspect; the default for Timeline) and **square** (centre-cropped
cells; the default for Folders, Albums content, Search and Trash). It has date section headers,
multi-select (click, Shift, Ctrl, rubber-band, keyboard), and stays at display refresh rate with
100k items (PLAN §2).

## Anatomy

```
content card ─────────────────────────────────────────────────────────────┬──────
 view header (64): "Timeline"  12,408 items          [▦|▤] [size −/+] [sort]│ rail
───────────────────────────────────────────────────────────────────────────┤ 44
 Saturday, 14 June 2025 · Amman                           [select all ◯]   │ 2025
 ┌──────────┐┌────┐┌──────────────────┐┌──────┐                           │  ·
 │          ││    ││ ▶ 0:42           ││  ◯   │ ← checkbox at top-start    │ Jun
 │          ││    ││                  ││      │   on hover / select mode   │  ·
 └──────────┘└────┘└──────────────────┘└──────┘                           │
  ↑ gutter 4                    GLASS badge: duration, RAW, ⧉ stack, source │
 Friday, 13 June 2025                                                       │ 2024
 ...                                                                        │
```

- **Tile**: the image fitted (justified) or covered (square), radius 6 (`radius::KEYCAP`), on a
  `track` placeholder of the **exact final size** (the aspect is known from the DB, so nothing
  ever moves).
- **Placeholder**: `track` fill. If known, the asset's `dominant_rgb` at 35 % over `track`, so
  the grid has colour before the thumbnails arrive.
- **Badges** (bottom end corner, 6 px inset, `GLASS` pill, `BADGE` role, white): duration
  `0:42` for video, `RAW`, `GIF`, stack count `⧉ 5`, source badge (Immich/Jellyfin glyph,
  Phase 5), `♡` if favourite (top end corner).
- **Continue-watching line**: 3 px at the tile's bottom, `GLASS_LINE` rail + `accent` played.
- **Checkbox**: 22 px circle at the top start corner. Hover: outline white 1.5 px on `GLASS`.
  Selected: `accent` fill + white check.
- **Section header**: `GRID_SECTION` 15 Semibold + `GRID_SUB` (place, count), 48 high, sticky
  under the view header with `widget` fill and a `divider` line under it while stuck. "Select
  all" circle at its end.
- **Audio items** (Music view): square covers, title + artist under the tile (`ROW_TITLE` /
  `META`), 40 px caption area.

## Kit primitives

`scroll` (kit scrollable styling), `focus::Stop` per **focused** tile only (virtualised: one stop
represents the grid; the grid moves the focus index internally), `thumb.rs` ring precedent →
`media::SELECT_RING`, `chip`/`surface::hint` for badges. **NEW**: virtual layout engine (rows
computed from aspects, only visible ± 1 screen built), texture-atlas tile widget (GPU), rubber-
band overlay.

## Sizes and tokens

| | Comfortable | Compact |
|---|---|---|
| Justified target row height `grid::ROW_H` | 200 (range 160–260) | 140 |
| Square target `grid::TILE` | 180 | 128 |
| Gutter | 4 | 2 |
| Side padding | 16 | 12 |
| Section header | 48 | 36 |
| Tile size steps (+/−, Ctrl+wheel) | 5 steps: 0.6×, 0.8×, 1×, 1.3×, 1.7× of the target | same |

Justified rules: the last row of a section is not stretched (left-aligned at the target height).
Panoramas (aspect > 3) are capped at the full row width and get their own row. Very tall images
(aspect < 0.4) are clamped to 0.4 and centre-cropped in the tile.

## States

| State | Look |
|---|---|
| Rest | Thumbnails, badges. No checkboxes. |
| Hover | `hover` wash, checkbox outline appears, video tiles start a muted 3 s preview loop after 600 ms (Phase 4 "play on hover"; setting). |
| Pressed | No scale. The open happens on release (double-click opens; single click selects in selection mode, else opens. See keyboard). |
| Focused | `SELECT_RING` (2 px accent + 2 px gap). |
| Selected | Selection mode is on: every tile shows the checkbox; selected tiles inset to 92 %, `accent_soft` cell, `accent` check. The [floating_toolbar](floating_toolbar.md) selection body appears at the bottom of the content card: "12 selected · Add to album · Tag · ♡ · Share · Move · Trash · ✕". |
| Disabled | Offline drive items: tile at 45 % opacity + `unplug` badge. Still selectable (metadata actions work). Opening shows "Drive 'Photos-SSD' is offline" (flow 3). |
| Loading | Placeholder at final size → thumbnail fades in over 120 ms (opacity). No spinner per tile. Indexing in progress: new items are **appended** to sections below the viewport only. Items above the viewport are inserted with a scroll-anchor correction, so the visible content never moves. |
| Error | Thumbnail failed: `track` tile with the `image` glyph (or `film` / `music`) in `text_muted` at 24 px, centred, and a tooltip with the reason. Never a red tile. |
| Empty | Replaced by [empty_state](empty_state.md). |

## Keyboard

| Key | Action |
|---|---|
| Arrows | Move focus by one tile (visual: ← / → mirrored in RTL like any layout). ↑ / ↓ go to the tile in the row above/below with the nearest horizontal centre. |
| Home / End | First / last item. Ctrl+Home/End also scrolls. |
| Page Up / Down | One viewport |
| Enter | Open in Viewer / Player |
| Space | Quick look (Viewer over the grid). Space again or Esc closes it and returns focus to the same tile. |
| Shift + arrows / Home / End | Extend selection from the anchor |
| Ctrl + Space | Toggle the focused tile's selection (keeps others) |
| Ctrl + A / Esc | Select all in the view / clear selection (Esc first clears, then leaves selection mode) |
| + / − (Ctrl + wheel) | Tile size step |
| Del | Trash the selection (Undo toast, 8 s) |
| 0–5, Ctrl+D (favourite), T (tag) | On the selection, or on the focused item if nothing is selected |
| Menu key / Shift+F10 | Context menu for the selection |

Mouse: click = focus + open (outside selection mode); Ctrl+click = toggle and enter selection
mode; Shift+click = range from the anchor; drag from empty space or a gutter = rubber band
(Ctrl adds). Touch: long-press enters selection mode.

## RTL

Rows fill from the right; the first tile is at the top right; the checkbox is at the top
**right** (start) corner and the badges at the bottom left (end). Images are not mirrored. The
timeline rail is on the left edge. Arrow keys follow screen direction.

## Motion

Thumbnail arrival: opacity 0→1, 120 ms `Ease`. Select inset: 92 % scale, `GLIDE` 200 ms. Tile
size change: no animation (re-layout around the focused tile's anchor; the focused tile stays
under the cursor or keeps its viewport position). Scroll-to-date from the rail: no animated
scroll (jump). Reduced motion: thumbnails appear without fade, selection inset is instant.

## Accessibility

- The grid exposes as a grid/list with "Photo, 14 June 2025, 4032 × 3024, selected" names.
- Selection is not shown by colour alone: check mark + inset.
- The focus ring is two-colour, so it is ≥ 3:1 against any photo (spec §8.2).

## Open questions

1. Default layout for Timeline: justified (Google Photos, Immich) or square (Apple Photos)?
   Proposed: justified; square one key away (`G`).
2. Group-by: day (default), month, year: automatic by zoom level like Apple Photos, or manual?
   Proposed: manual (segmented "Day · Month · Year" in the view header), remembered per view.
