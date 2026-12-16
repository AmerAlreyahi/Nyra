# context_menu

Status: **draft for owner review, revision 2** (2026-12-07). The rows each place shows, and the
evidence for them, are in [`../flows/context-menus.md`](../flows/context-menus.md). Motion is in
[`../motion.md`](../motion.md). Canvas board: `design/canvas/ContextMenus.dc.html`.

## Purpose

The one right-click menu of the whole app. Every place that reacts to a right-click, to
Shift+F10 or to the Menu key opens this component; only its rows change.

It is the kit's **style E floating menu** (`kit::option_list::floating_menu` / `floating_item`),
the same object as the Player's subtitle / audio / speed menus. It is drawn as **Liquid Glass**:
the standard chrome material of ADR 0008, frost 13 pt, no drop shadow. The real look is in
`spikes/liquid-glass/results/glass-*-1440x900.png` and `frost-before-after.png`.

## Anatomy

```
 pointer
   ↘
   ╭──────────────────────────────────────╮  Liquid Glass card: frost 13, bevel refraction,
   │ ┌──────────────────────────────────┐ │  1 px lit rim, radius 14, no drop shadow
   │ │ (↗)  Open                  Enter │ │  row 34, radius 10
   │ │ ──────────────────────────────── │ │  separator 11
   │ │ (#)  Add tags…                 T │ │
   │ │ (☆)  Rate                      › │ │  submenu row: chevron at the end
   │ │ ──────────────────────────────── │ │
   │ │ (⎘)  Copy                 Ctrl+C │ │
   │ │ ──────────────────────────────── │ │
   │ │ (📂)  Show in folder              │ │
   │ │ ──────────────────────────────── │ │
   │ │ (🗑)  Move to Trash           Del │ │  destructive: last group, plain ink
   │ └──────────────────────────────────┘ │
   ╰──────────────────────────────────────╯
     icon 16 · gap 10 · label (MENU 13) · flex · hint (MENU_HINT 10.5) · chevron 14
```

Groups always come in this order: Primary → Playback / View → Organise → Copy → Locate → Info
→ Destructive (flow §1.1). Labels, keys and icons come from the shared vocabulary (flow §1.2).

## Material: Liquid Glass

| Face | Where | Fill under the frost | Rim | Labels |
|---|---|---|---|---|
| **Dark glass** (the ADR 0008 chrome material) | Sapphire, and the Viewer / Player / mini player in both themes | `chrome::lucidra_glass` face: dark, luminosity 0.2 @ 50 %, darken 0.1 @ 50 %, `adapt_to_content: false` | 1 px rim light (white ≈ 18 % at the top edge, ≈ 8 % at the sides), bevel refraction at the edge | `text` #f0f7ff; sub `rgba(240,247,255,0.62)`; hints `rgba(240,247,255,0.45)` |
| **Light glass** (proposed, owner question 4) | Daylight library, settings and text fields | liquid-rust light appearance, frost 13, a luminosity lift to ≈ 0.94 | 1 px white rim ≈ 70 % at the top, plus an outer hairline `rgba(15,23,42,0.10)` so the edge reads on white | Daylight `text` #0f141e; sub `text_sub`; hints `text_muted` |

**Frost and contrast.** The frost is 13 pt (owner-tuned in ADR 0008). White labels measured
**≥ 6.7:1 at worst** over bright snow (spike RESULTS §3). Dark labels on light glass must hold
**≥ 7:1**, measured the same way in the CTX PR.

**No shadow.** Elevation comes from the frost, the refraction and the rim alone. The kit's
`no_drawn_shadows` test stays green.

**Flat fallback.** The menu falls back to today's flat card:
- `dropdown` fill, 1 px `rim`, same radius and metrics;
- in the Player, the `CHROME_DARK` values.

The fallback is used in every case where ADR 0008 falls back:
- a software / CPU adapter;
- the OS's reduce-transparency or high-contrast setting;
- battery saver;
- glass repeatedly missing the frame budget;
- the Settings switch "Glass" turned off;
- **the goldens**, because the CPU renderer cannot run the shader. lavapipe PNGs verify the
  glass instead.

**Backdrop source** (owner question 3 in the flow doc):
- **Over media** (Viewer, Player), the glass reads the live media texture, as the toolbars do.
- **Over iced content** (library, settings), it reads a **one-time snapshot** of the window
  region under the menu, taken when the menu opens. The menu and what is under it do not move
  while it is open, so the blur pyramid runs **once**: no per-frame glass cost.
- Reading back iced's frame needs a short spike. Until then, those places draw the flat
  fallback.

## Kit primitives

| Part | Kit | Note |
|---|---|---|
| Surface | `option_list::floating_menu_width` / `floating_menu_scrolling` around **NEW** `glass::panel` | The glass shader widget from `lucidra-glass` (ADR 0008) as the background; `frame` stays as the flat fallback |
| Row | `option_list::floating_item` / `floating_item_when` | 34 px, radius 10. **NEW** variant with a lead glyph and a trailing chevron |
| Separator | `option_list::floating_separator` | 11 |
| Placement | `option_list::place` | extended: flips instead of clamping |
| Height | `option_list::floating_menu_height` | measured before drawing |

## Sizes and tokens

| What | Value |
|---|---|
| Width | content-fit, **min 244, max 320**. Arabic min 264. Submenus min 180. |
| Padding | 6 inside the rim (7 with it). `widget_e::MENU_PAD` |
| Corner | 14 (`radius::DROPDOWN`). Rows 10 (`radius::TRACK`). |
| Row height | 34 (compact 28). `widget_e::MENU_ITEM_H` |
| Row padding | 10 |
| Icon | 16 px glyph, sub ink (label ink on the hot row), 10 px gap |
| Label | 13 / Normal. `Role::MENU` |
| Shortcut hint | 10.5 / Normal, hint ink, at the end, at least 8 px from the label. Latin and LTR even in Arabic. `Role::MENU_HINT` |
| Submenu chevron | `chevron-right` 14 (`chevron-left` in RTL) |
| Separator | 1 px. Dark glass: `rgba(255,255,255,0.12)`. Light glass: `divider`. 5 px above and below, 6 px in. |
| Hot row (pointer) | wash: dark glass `rgba(255,255,255,0.10)`, light glass `hover` |
| Keyboard row | `accent_soft` (dark glass: accent @ 0.28, so it reads through the frost). A shade, never a ring. |
| Toggle on | `check` 14 in the icon column, `accent` |
| Radio (in submenus) | the kit current row: `accent_soft`, a 3 × 16 start bar, an accent ✓ at the end |
| Disabled | 38 % |
| Destructive | **plain ink**, like every row. It is set apart by being the last group, after a separator. None of the reference apps colours a menu row (flow §1.3 rule 7). |
| Submenu gap | 4 px. First row level with its parent row. |
| Max height | the window − 16. Longer menus scroll with the kit scroller. |
| Window margin | 8 |

## States and motion (from `docs/design/motion.md`)

| State | Behaviour |
|---|---|
| Open | **140 ms**, `Soft` cubic-bezier(0.2, 0, 0, 1). Opacity 0 → 1, scale 0.98 → 1, from the pointer corner. No rise, no bounce. |
| Submenu open | 120 ms, opacity only, after a 200 ms hover intent (a deadline compared on pointer events: no timer runs) |
| Close (Esc, click outside) | **100 ms**, opacity only, `Exit` cubic-bezier(0.4, 0, 1, 1) |
| Activation | closes at once (0 ms), so the action's result shows immediately |
| Hot row | colour changes instantly. No animated hover. |
| Reduced motion | everything instant |

## Placement

- **From the pointer:** the top-start corner at the pointer. In RTL it is the top-right corner,
  and the menu grows left, toward the inside.
- **Flip, don't squash:** at the end edge it flips to the start side; at the bottom it flips
  upward. It is clamped 8 px inside only if neither way fits, and scrolls if taller than the
  window.
- **From the keyboard:** a tile → its centre; a row → 12 px in from its start edge, at its
  middle; a text field → the caret; nothing focused → the window's centre.
- **Submenus** open on the end side and flip if needed.
- The menu stays inside the Lucidra window (iced overlay).

## Keyboard and mouse

| Input | Behaviour |
|---|---|
| Shift+F10, Menu key | open for the focused element (macOS: Ctrl+click too) |
| ↓ ↑ · Home End | move, wrapping (dimmed rows are reachable but inert) · first / last |
| → / ← (mirrored in RTL) | open / close a submenu |
| Enter, Space | activate |
| Esc | close one level; focus returns to the opener |
| Letters | type-to-select (the prefix resets after 600 ms, checked on the next key press) |
| Mouse | Windows opens on release. macOS and Linux open on press, with press-drag-release. A click outside closes the menu and is consumed. |
| Touch | a two-finger tap is a right-click from the OS. Long-press is later. |

## Accessibility

- Role `menu`; rows are `menuitem`, `menuitemcheckbox` or `menuitemradio`.
- Dimmed rows carry `aria-disabled`. The hint is the row's `aria-keyshortcuts`.
- Contrast on glass is measured over the worst backdrop (spike method): labels ≥ 7:1, AA at
  the very least.

## Performance

- The rows are built when the menu opens, from state already held. No disk, SQLite, `stat` or
  clipboard read.
- Dark glass over media costs the toolbars' per-pixel price, only for the menu's area, only
  while it is open.
- Over iced content, the blur runs once per open.
- Open-to-first-frame ≤ 16 ms. Idle CPU 0 once the open animation ends, because the frame clock
  stops.
