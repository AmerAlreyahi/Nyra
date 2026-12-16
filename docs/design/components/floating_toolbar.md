# floating_toolbar

## Purpose

The control card that floats over media in the Viewer and the Player, and on the Compare view.
It holds the actions for the current item and **hides itself after 2 s of no pointer movement**.
It never hides while hovered, while focused, while a menu is open or while video is paused
(spec §9.2). One component, three bodies: Viewer actions, Player transport (with the
[scrubber](scrubber.md) above), and the selection action bar (the Library variant, docked to
the bottom of the content card and never auto-hiding).

## Anatomy

```
Viewer (≈ 520 × 56, widget-E tray, centred, media::EDGE 16 above the bottom)
╭──────────────────────────────────────────────────────────────────────────╮
│ ┌─────────────┐  ┌──────────────────────┐  ┌────────────┐  ┌─────────┐   │  tray: track fill, rim
│ │ (−) 100% (+)│  │ (⟲) (⇋) (✂) (♡)      │  │ (ⓘ) (⧉)   │  │ (⋯)    │   │  segments: widget fill
│ └─────────────┘  └──────────────────────┘  └────────────┘  └─────────┘   │
╰──────────────────────────────────────────────────────────────────────────╯
  zoom group        edit group: rotate, flip,   info, compare   more
                    crop*, favourite             (*Phase 4)

Player (window − 48 wide, max 1200, 96 high, floating_card r18)
╭──────────────────────────────────────────────────────────────────────────────────────╮
│ 00:12:41 ━━━━━━━━━━━━━━━━━━━━●─────────────────────────────────────────────  01:48:02 │ scrubber row 32
│ (⏮)  (↺10) ( ▶ ) (↻10) (⏭)        Episode 3 · Title               (🔊━━) (CC)(♫)(1×)(⧉)(⛶) │ transport row 56
╰──────────────────────────────────────────────────────────────────────────────────────╯
   start cluster: transport            centre: title (ROW_TITLE, ellipsised)   end cluster: settings
```

- **Tray** (`surface::Material::Tray`): `track` fill, `rim` edge (over media:
  `media::CARD_EDGE`), radius `CARD` 12 + `TRAY_PAD` 6, so the outer radius is 18, the same as
  a floating card.
- **Segments** (`surface::segment`): `widget` fill, `SEGMENT_PAD` [4, 5], `SEGMENT_GAP` 2
  between icon buttons, 8 between segments.
- **Icon buttons**: round 34 (`size::ICON_BUTTON`), 16 px glyph. The Player's play/pause is NEW
  `media::CONTROL_PRIMARY` 44 with a 20 px glyph, `accent` fill, `themes::on()` glyph colour.
- **Zoom readout**: mono `FIGURE`, 44 wide, click → menu (Fit, Fill, 100 %, 200 %, Custom).
- **Volume**: icon button + kit `slider` 88 wide (rail 4, handle 14). The slider appears on
  hover or focus of the volume button (it expands inline, the button group grows to the end).
- **Menus** (CC, audio, speed, more): `dropdown` fill, `MENU_W` 244, rows 34, opened **upward**
  (anchored to the button's top, `RISE` 8).

## Kit primitives

`floating_card`, `surface::{Tray, segment, segment_row}`, `icon_button`, `tooltip` (with
`keycap` hint), `popover` (menus), `slider` (volume), `chip` (A-B, speed readout), `focus::Stop`.
**NEW**: `fade::scoped` (group opacity, spec §4.7), a one-shot idle timer subscription.

## Sizes and tokens

| Part | Value |
|---|---|
| Distance from the bottom edge | `media::EDGE` 16 (compact 12) |
| Viewer tray height | 56 (`PILL_H` 36 + 2 × `SEGMENT_PAD_Y` 4 + 2 × `TRAY_PAD_Y` 6) |
| Player card height | 96 = 8 pad + 32 scrubber row + 56 transport row |
| Player card width | `min(window_w − 48, 1200)` |
| Min window for the full Player body | 720. Below that, the end cluster collapses into `⋯` (order of collapse: PiP, speed, audio, CC). |
| Fade | `CHROME_IN` 150 ms / `CHROME_OUT` 200 ms, opacity only |
| Idle | `CHROME_IDLE` 2000 ms |
| Scrim | `media::SCRIM_BOTTOM` 176 px, fades with the toolbar |

## States

| State | Look |
|---|---|
| Rest (shown) | As anatomy. Scrim visible. |
| Hidden | Opacity 0. Not hit-testable (clicks reach the media: a single click on video toggles play only when the toolbar is hidden, see Open questions). Cursor hidden. |
| Hover (card) | Card stays. Hovered button: `hover` wash, glyph `text`. |
| Pressed | Icon button 2 px inset edge (kit). No scale. |
| Focused (keyboard) | `accent_soft` shade in the button's shape + glyph in `accent` (spec §8.1). The whole toolbar stays shown while any stop inside has focus. |
| Toggle on | Glyph `accent` (CC on, loop on, favourite on). The button is `active` (raised: `elevated`) only for modes (zoom mode chosen). |
| Disabled | Kit dim 0.45, no hover, same place. Example: next at the last item, if wrap is off. |
| Loading | Viewer: buttons live; zoom readout shows `—` until decoded. Player before the first frame: play button shows the logo spinner (16 px) after 400 ms; the scrubber is a plain rail without a handle. |
| Error | Toolbar stays visible (no auto-hide). Play is disabled. An `error_card` sits above the toolbar (centre), with "Open with system player" and "Retry". |
| Menu open | Toolbar locked shown. Menu's own focus scope. Esc closes the menu first. |

## Keyboard

- The toolbar is a `focus::scope`. **Tab** from the media enters the toolbar at its first stop
  and shows it. **Shift+Tab** walks back. Tab past the last stop goes to the top bar, then
  wraps.
- **Enter / Space** on a focused stop presses it. While the toolbar has focus, Space presses the
  focused button and does **not** play/pause.
- **← / →** move between stops inside a segment row when one has focus (kit arrows). With focus
  on the media (default), they are the media keys (§10.3).
- **Esc**: closes an open menu → else leaves focus on the media and lets the toolbar auto-hide
  → else leaves fullscreen.
- All shortcuts of the toolbar's actions work with the toolbar hidden. They do **not** reveal it,
  except actions whose result shows on the toolbar (zoom readout, volume, speed). Those show it
  for 1 s.

## RTL

- Segment and button order mirrors (`dir::row`): zoom group at the right in RTL. The zoom −/+
  pair keeps − on the start side.
- **Transport cluster does not mirror its glyphs or order:** `⏮ ↺10 ▶ ↻10 ⏭` stays
  left-to-right inside its group (spec §6.2). The **group** moves to the start (right) side,
  and the title and the settings cluster mirror.
- Menus open upward and align to the button's end edge, as `popover` does.

## Motion

Show and hide: opacity only (`fade::scoped`), 150 / 200 ms, nothing moves. Body swap
(Viewer ↔ selection bar): `MORPH` 190 ms. Volume slider expand: width, `GLIDE` 200 ms. This is
the one width animation; it grows away from the cursor. Reduced motion: all instant.

## Accessibility

- Every icon button has a name and a tooltip with its keycap (`Rotate (R)`).
- Hit targets ≥ 34 × 34 (compact 30).
- Auto-hide is suspended while keyboard focus is inside, and while a screen reader is attached
  (when available).
- Setting "Always show controls" (Settings → Viewer / Player) turns off auto-hide.

## Open questions

1. Single click on video: toggle play (YouTube, mpv) or toggle chrome (Photos apps)? Proposed:
   **click = toggle play, double-click = fullscreen**. A tap on touch = toggle chrome.
2. Should the Player controls be a full-width bar flush to the bottom edge (classic) instead of
   a floating card? Spec: floating card (pillar 3). Owner to confirm on the PR 1 renders.
3. Does crop (Phase 4) belong in the Viewer toolbar or in a later "Edit" mode? Rendered greyed
   out in PR 1, or omitted?

## Implemented (review PR 1, `crates/lucidra-kit/src/floating_toolbar.rs`)

Where the kit differs from the text above:

- **Viewer body as rendered:** `[− zoom +] [rotate · flip · ♡] [info · compare · slideshow]
  [trash · more]`. Crop is **omitted** (open question 3), not greyed out. Info and More are in
  the toolbar only; the top bar keeps just Back, the title pill and the caption buttons, so the
  same action is never shown twice.
- **Top bar:** its buttons are 34 px round on `GLASS` (white glyph), like the title pill; the
  three caption buttons share one `GLASS` pill (Close turns `CLOSE_HOVER`). Glyphs straight on a
  scrim fail contrast over a white sky (§9.3).
- **Chosen mode** (2-up / 4-up, Dock): `accent_soft` behind an `accent` glyph, not `elevated`
  (a white raised button on a white segment is invisible in Daylight). Toggles that are on
  (favourite, info open, sync) only colour the glyph.
- **Focus:** the kit shade plus the glyph in `accent` (§8.1 NEW), via `focus::Stop::glyph`.
- **Heart and star on** are drawn filled (`glyph_filled`, a canvas path on Lucide's grid):
  spec §12 gap 3, resolved.
- **Scrims cover the photo only** (`fitted`), not the letterbox: a full-width scrim over the
  Daylight canvas only greys it, and the cards there already have their edge. Over a photo
  they are as specified.
- **Edge buttons** (`nav`): 44 px round on the card fill with `card_edge`, 20 px chevrons,
  `directed()` (next on the left in RTL, keys as seen).
- **Minimap** (`minimap`) for zoomed images: bottom end corner, `EDGE` in, the part in view in
  `accent`, the rest under `GLASS`.
- No fade: chrome is rendered shown or hidden (iced 0.14 has no group opacity, §4.7).
