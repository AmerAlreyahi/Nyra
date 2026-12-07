# context_menu

Status: **draft for owner review** (2026-12-07). Where each menu appears and what it holds:
[`../flows/context-menus.md`](../flows/context-menus.md). Canvas board:
`design/canvas/ContextMenus.dc.html` (sheet: `design/canvas/context-menus.png`).

## Purpose

The one right-click menu of the whole app. Every place that reacts to a right-click, to
Shift+F10 or to the Menu key opens **this** component; only the rows change. It is the kit's
existing **style E floating menu** (`kit::option_list::floating_menu` / `floating_item`, the
right-click menu OpenCircle already ships), the same object as the Player's subtitle / audio /
speed menus (`design/canvas/PlayerMenus.dc.html`). No new look: one design per object (spec §1.2).

## Anatomy

```
 pointer
   ↘
   ╭──────────────────────────────────────╮  dropdown fill, 1 px rim, radius 14
   │ ┌──────────────────────────────────┐ │  7 px in (6 + the rim)
   │ │ (▣)  Open                  Enter │ │  row 34, radius 10, hover wash
   │ │ (⧉)  Open in new window          │ │
   │ │ ──────────────────────────────── │ │  separator: 1 px divider, 5 px above/below, 6 px in
   │ │ (♡)  Add to Favorites     Ctrl+D │ │
   │ │ (☆)  Rate                      › │ │  submenu row: chevron at the end
   │ │ ──────────────────────────────── │ │
   │ │ (⎘)  Copy                 Ctrl+C │ │
   │ │      Copy path                   │ │  icon column kept empty when a row has no glyph
   │ │ ──────────────────────────────── │ │
   │ │ (🗑)  Move to Trash           Del │ │  destructive: danger text and glyph
   │ └──────────────────────────────────┘ │
   ╰──────────────────────────────────────╯
     icon col 16 · gap 10 · label (MENU 13) · flex · hint (MENU_HINT 10.5) · chevron 14
```

Optional heading row (only for multi-selection and the music queue): `SECTION` role caption,
e.g. "5 ITEMS" — the kit's `option_list::group` (10.5 / 600, `text_muted` per spec §8.3 rule),
24 px tall, not focusable.

## Kit primitives

| Part | Kit | Note |
|---|---|---|
| Surface | `option_list::frame` (via `floating_menu_width`, `floating_menu_scrolling`) | `dropdown` fill, `rim` edge, `radius::DROPDOWN` 14 |
| Row | `option_list::floating_item` / `floating_item_when` | 34 px, `radius::TRACK` 10, `hover` wash, `faded(.., 0.38)` when off |
| Row with glyph | `option_list::glyph` as lead (the `ActionRow` pattern) | **NEW**: a `floating_item` variant with a lead glyph and a trailing chevron (`floating_item_lead`). Same row, same metrics. |
| Separator | `option_list::floating_separator` | `widget_e::MENU_SEP_H` 11 |
| Heading | `option_list::group` | 24 high |
| Placement | `option_list::place` | extended: flip instead of clamp (below) |
| Height | `option_list::floating_menu_height` | used to place before drawing |

## Sizes and tokens

| What | Value | Token |
|---|---|---|
| Width | content-fit: longest label + longest hint + icon column + chevron + paddings, **min 244, max 320** (Arabic: min 264; submenus: min 180) | `widget_e::MENU_W` 244 … `MENU_W_MORE_AR` 304 family; 320 is NEW |
| Padding (inside the rim) | 6 (7 with the rim) | `widget_e::MENU_PAD` |
| Corner | 14 | `radius::DROPDOWN` |
| Edge | 1 px `rim` | — |
| Fill | `dropdown` (Daylight `#ffffff`, Sapphire `#102040`). In the Player and mini player: Sapphire values in both themes | `media::CHROME_DARK` (spec §9.4) |
| Row height | 34 (compact density 28) | `widget_e::MENU_ITEM_H` |
| Row corner | 10 | `radius::TRACK` (the kit's `floating_item`) |
| Row side padding | 10 | `OPENER_PAD` |
| Icon column | 16 px glyph, `text_sub` (`text` on the hot row), 10 px gap to the label | `size::ICON`, `ACTION_SPACE` |
| Label | 13 / Normal, `text` | `Role::MENU` |
| Shortcut hint | 10.5 / Normal, `text_muted`, at the end, 8 px from the label at least; Latin, LTR even in Arabic | `Role::MENU_HINT` |
| Submenu chevron | `chevron-right` 14 px `text_sub` at the end (`chevron-left` in RTL, `Icon::directed`) | `size::ICON_SMALL` |
| Separator | 1 px `divider`, 5 above + 5 below, 6 in from the row edge | `MENU_SEP_H` 11 |
| Toggle check | `check` 14 px in the **icon column** (replaces the glyph), `accent` | (macOS / Windows convention for a checked menu row) |
| Radio (one of a set, in submenus) | the kit's **current** row: `accent_soft` fill, 3 × 16 start bar, accent ✓ at the end | `floating_item(current = true)`, as in PlayerMenus |
| Hot row (hover or keyboard) | `hover` wash; keyboard row: `accent_soft` fill (kit rule: shade, not ring) | spec §8.1 |
| Disabled row | label, glyph and hint at 38 % (`faded(.., 0.38)`), no hover, no press | `floating_item_when(None)` |
| Destructive row ("Move to Trash", "Delete permanently…", "Remove from library") | label + glyph in danger ink: Sapphire `fixed::DANGER #fb7185` (6.1:1 on `#102040`), Daylight `fixed::REC.light #dc2626` (4.8:1 on white — `DANGER` is 2.6:1 there and fails AA). Hover stays the neutral `hover` wash, never a red fill. Always the **last group**, after a separator. | matches the selection bar's red "Trash" in `LibrarySelection.dc.html` |
| Submenu gap | 4 px from the parent's edge; first row aligned with the parent row (`top = row.top − 7`) | `MENU_GAP` 4 |
| Max height | window height − 2 × 8; longer menus scroll (kit's 5 px scroller, at the start side in RTL) | `floating_menu_scrolling` |
| Window edge margin | 8 | — |

**Corners: no sharp edges** — menu 14, rows 10, scroller pill. **No shadow**: elevation is the
`dropdown` fill against what is under it plus the 1 px `rim` (spec §4.6 level 4).

**Glass or flat: flat.** ADR 0008 puts Liquid Glass on the floating chrome over media (toolbars,
info panel, mini player controls) only. A menu is short-lived text that must read over any photo,
and the existing Player menus are flat; so every context menu is the flat `dropdown` card, also
over the Viewer and the Player (Player: `CHROME_DARK` values).

## Rows: kinds and rules

1. **Action** — glyph, label, hint. Label is a verb phrase in title case per OS convention
   ("Move to Trash", "Show in Folder"; Arabic: imperative verbs). An action that opens a dialog
   ends with "…" ("Rename…", "Delete permanently…").
2. **Toggle** — check in the icon column when on, glyph when off (e.g. "Loop", "Show
   subtitles"). Prefer a label swap for state actions on items ("Add to Favorites" ↔ "Remove
   from Favorites"), as Photos and Google Photos do.
3. **Submenu** — label + chevron, no hint. Max one level deep (no submenu inside a submenu).
4. **Radio set** — only inside a submenu (Speed, Sort by, Rating): kit current-row style.
5. **Heading** — optional, first row only.

Groups are separated by separators. Order inside every menu (Windows + macOS convention):
**open / play → item actions → organise → clipboard → OS (show in folder, open with) → info →
destructive**. A menu never starts or ends with a separator and never shows two in a row
(separators around omitted rows collapse).

**Omitted vs dimmed** (proposal, owner question in the flow doc): a row whose *feature does not
exist yet* is **omitted**; a row whose feature exists but *does not apply now* is **dimmed**
(e.g. "Paste" with an empty clipboard, "Previous" on the first track). A menu never shows a dead
row that can never work.

## States

| State | Look |
|---|---|
| Opening | kit `motion::OPEN` 210 ms: opacity 0→1, scale 0.93→1 from the anchor corner, rise 0 (a context menu does not rise; it grows from the pointer). Reduced motion: appears at once. |
| Closing | `motion::CLOSE` 150 ms opacity only; after an activation the menu closes **at once** (0 ms) so the action's result is seen immediately. |
| Row hot | `hover` (pointer) / `accent_soft` (keyboard) |
| Submenu open | its parent row keeps the hot fill while the submenu is open |
| Disabled | 38 % |
| Long label | ellipsised at the max width (320), full text in the row's accessible name; file names in labels ("Open "IMG_2041.HEIC"") are never used — labels are fixed strings |

## Placement

- **Pointer-opened:** the menu's top-start corner at the pointer (LTR: grows right and down;
  RTL: top-right corner at the pointer, grows left and down).
- **Flip, don't squash:** not enough room at the end side → it grows toward the start side
  (its top-end corner at the pointer). Not enough room below → it grows upward (bottom corner at
  the pointer). Only if it fits neither way is it clamped 8 px inside the window; taller than the
  window → it scrolls.
- **Keyboard-opened** (Shift+F10, Menu key): anchored to the focused element — a tile: its
  centre; a list row: 12 px in from its start edge, at its vertical centre; a text field: at the
  caret; a slider / scrubber: above the handle; nothing focused: the window's centre.
- **Submenu:** opens on the parent's end side (4 px gap), first row level with the parent row;
  flips to the start side when it would leave the window; shifts up to stay inside vertically.
- Menus are drawn inside the Lucidra window (iced overlay), so they are clamped to the window,
  not the screen. In the mini player (PiP, can be 320 × 180) the menu is the short form listed in
  the flow doc and may cover the whole window.

## Keyboard

| Key | In the menu |
|---|---|
| Shift+F10, Menu (Apps) key | Open for the focused element (macOS: Shift+F10 too; Ctrl+click = right-click) |
| ↓ / ↑ | Next / previous row, wrapping; separators and headings are skipped; **dimmed rows are reachable** (so they can be read) but Enter does nothing (WAI-ARIA menu pattern) |
| Home / End | First / last row |
| → (← in RTL) | Open the submenu of the hot row, its first row hot |
| ← (→ in RTL), Esc in a submenu | Close the submenu, back to its parent row |
| Enter, Space | Activate the hot row (on a submenu row: open it) |
| Esc | Close the menu; focus returns to the element that opened it |
| Letters | Type-to-select: jump to the next row whose label starts with the typed prefix; the prefix resets when 600 ms pass between keys (compared on the next key press — no timer runs) |
| Shortcut of a row (e.g. Del) | Not handled while the menu is open (the menu owns the keyboard); the hint is a reminder for later use |
| Tab, Alt, window loses focus | Close |

Mouse: Windows opens on right-button **release**; macOS and Linux open on **press** and accept
press-drag-release (release over a row activates it; a release within 4 px of the press point
does nothing). A click outside closes the menu and is **consumed** (it does not also act on what
is under it). A right-click outside closes it and opens the menu of the new spot. Scrolling,
resizing or a window blur closes it. Hovering a submenu row opens it after **200 ms**; moving
diagonally toward an open submenu keeps it open (pointer-direction "safe triangle"), so the
user can cross other rows.

Touchpad: a two-finger tap / secondary click arrives as a right button from the OS on all
three platforms; no special code. Touch long-press (500 ms) opens it: **later**, with touch
support.

## RTL

The whole menu mirrors: icon column at the right, label right-aligned, hints and chevrons at the
left, chevron points left, submenus open to the left, the scroller at the left. Shortcut hints
stay Latin and LTR (`Ctrl+C`, never mirrored, spec §6.2). The menu grows left from the pointer
("toward the inside" of a right-anchored layout) and flips right when there is no room. Arabic
labels draw +1 px (`dir::size`) and the min width is 264.

## Accessibility

Role `menu`, rows `menuitem` / `menuitemcheckbox` / `menuitemradio`, `aria-disabled` on dimmed
rows, `aria-haspopup` + expanded on submenu rows; the hint is the row's `aria-keyshortcuts`.
Focus moves into the menu on open (first enabled row hot only for keyboard opens; pointer opens
leave no row hot) and back to the opener on close. Contrast: label 13 px `text` on `dropdown`
≥ 16:1; hint `text_muted` is a decorative duplicate of the `?` sheet (spec §8.3), the danger
ink is AA in both themes (table above).

## Performance

- The menu is a plain `Vec<Row>` (`&'static str` labels from the i18n table, a message per row)
  built **when it opens**, from state the view already holds: the selection, the item's kind and
  flags (favourite, offline, trashed) already in the tile's catalog row, the player state. The clipboard is
  **not** read on open (on X11 a clipboard read can block on another app), so Paste is always
  enabled and pasting nothing does nothing. **No disk, no SQLite, no `stat`, no decoding on open.** Nothing is
  built or kept while no menu is open.
- Rows whose truth needs I/O are not shown as conditional: they are always enabled and the
  action itself reports the outcome (e.g. "Show in Folder" on an offline drive opens the friendly
  error, it is not dimmed by a `stat`).
- The OS "Open with" app list (if the owner wants it, question 2) is fetched only when that
  submenu opens, on a worker thread, showing the default app first.
- Clipboard copies of images decode on the image worker, never on the UI thread; the toast
  "Copied" appears when done.
- Budget: open-to-first-frame ≤ 1 frame (16 ms) at 100k items selected (the heading shows a
  count already held by the selection, not recounted). Measured in the PR with the perf harness.
- One overlay at a time; no animation frame clock runs once the open animation ends (idle CPU 0).

## Open questions

See the flow doc's owner questions (omitted vs dimmed, Open with, Copy image, destructive ink,
icons in menus).
