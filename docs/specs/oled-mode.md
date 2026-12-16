# Spec OLED: OLED as a fourth mode — pure black, white accent, no borders

Owner, 2026-12-12: "make the OLED beside light, dark, oled, auto as main theme that is clean, no
outer borders, no nothing, something minimal, not too much colours" — then "OLED mode: white
accent, no borders" (mock: `docs/design/decisions-2026-12-12/`, the "OLED, white accent" panel).

Today Midnight OLED is one of the dark colour themes, with a blue accent and a faint 7 % white
edge on the window, sidebar, cards, dialogs and menus (because black-on-black is invisible).

## Acceptance criteria

- **AC-OLED-1 Mode row.** Settings › Appearance › Mode offers four cards in this order:
  **Light · Dark · OLED · Auto** (AR: فاتح · داكن · OLED · تلقائي). Auto = today's System (follows
  the OS light/dark, using the chosen light and dark colour themes). OLED ignores the colour
  themes. The mode cards' previews show each mode (OLED: flat black, white bars, no edge).
- **AC-OLED-2 Theme lists.** "Midnight OLED" leaves the dark colour theme list (6 dark themes
  remain). The Colour theme section stays visible for Light / Dark / Auto; with OLED it says the
  mode has its own look (one line, muted) instead of the lists.
- **AC-OLED-3 Migration.** `[appearance] mode = "system"` loads as Auto (same behaviour). A saved
  `dark_theme = "midnight"` keeps working: with mode Dark or System it loads as mode **OLED**
  (the user picked pure black), and the dark theme falls back to Sapphire for when they switch
  back to Dark. Unknown values keep their current fallbacks. A test per case.
- **AC-OLED-4 The look.** Window, sidebar, cards, menus, dialogs, dropdowns, the floating player
  and every surface are #000000. **No outer border or edge anywhere**: no window frame line, no
  card / sidebar / dialog / menu / tooltip ring, no `rim`, no `card_ring`, no `elevated_border`.
  Sections are separated by spacing only. Allowed: in-list dividers only where a list already
  has them in other themes (e.g. menu separators) at ≤ 8 % white; a 1 px focus ring for
  keyboard focus (accessibility, PLAN §14).
- **AC-OLED-5 Colour.** Monochrome: text white, secondary text grey, muted grey (≥ 4.5:1 on
  black); the **accent is white** (selected row text/indicator, primary button fill with black
  text, toggles, sliders, the progress bar, links). Selection and hover use a faint white fill
  (hover ~5 %, selected ~10 %) instead of colour. Semantic colours (error red, destructive
  confirm, the green / amber status marks: difference 10) stay — they carry meaning. No other hue.
- **AC-OLED-6 Glass.** OLED uses the Smoked glass style by default (owner decision 2026-12-12,
  AC-GS-9, now keyed on the mode instead of the Midnight theme), with no rim / outer hairline in
  OLED. An explicit glass choice still wins.
- **AC-OLED-7 Proof.** Goldens for OLED (LTR + RTL): Timeline, Settings › Appearance, a context
  menu, a dialog, the Viewer chrome, the floating player. A test samples every surface interior at
  exactly #000000 and asserts that no pixel on the outer edge of any card / dialog / menu / window
  differs from black (no border). Contrast of text / text_sub / text_muted / accent measured and
  listed in this spec.
- **AC-OLED-8 Perf.** Switching mode is instant (no pipeline rebuild, uniforms only), cold start
  and idle RAM unchanged.

## Contrast (measured, AC-OLED-5 / -7; `themes::tests::ac_oled_5_contrast_of_text_and_accent`)

WCAG contrast of each ink on the surface it sits on in OLED (text and accent are #FFFFFF; secondary
text white 72 %, muted white 56 %; a control's grey is #141414, a selected / raised fill #1A1A1A):

| Ink | on #000000 | on #141414 (control) | on #1A1A1A (selected) | Needs |
|---|---|---|---|---|
| text | 21.0 | 18.4 | 17.4 | 4.5 |
| text_sub (white 72 %) | 10.5 | 9.8 | 9.5 | 4.5 |
| text_muted (white 56 %) | 6.5 | 6.4 | 6.2 | 4.5 |
| accent (white) | 21.0 | 18.4 | 17.4 | 4.5 |
| black text on the white accent fill | 21.0 | | | 4.5 |

## Out of scope

A separate OLED glass style; per-page accent colours; changing the six coloured dark themes.

## Design differences (to list as built)

The approved canvas Settings boards show Light · Dark · System and 12 themes; this spec changes
them on the owner's word (2026-12-12). Every other difference, as built (2026-12-13):

1. **Four mode cards in one row** (Light · Dark · OLED · Auto), not three; the cards are a quarter
   of the width, so a card's text is two lines: the name with the check at the end, the quiet line
   ("Pure black, no borders", "Follows your system") under it, wrapping inside the card (in every
   theme, LTR and RTL; the design's single row of name · line · check does not fit). The OLED preview is flat black with white bars and no edge (as the spec says); on the
   black dialog it is therefore only its bars that show.
2. **A menu, dialog, tooltip or card over a black page has no visible edge** (owner's accepted
   trade-off, 2026-12-13): nothing separates a menu from the page behind it but its own rows,
   spacing and the 7 % separators. Over a photo (the Viewer) the menu is a black shape on the photo.
   No border, tone or shadow was added to part them.
3. **Selection is a fill, not a ring.** The chosen card / row in Settings is a white 10 % fill and
   its check, with no accent ring (the other themes ring it in the accent, 1.5 px). Keyboard focus
   keeps its 1 px ring (PLAN §14).
4. **Controls keep a grey so they can be found**: an input, a slider rail, a segmented bar, a chip's
   fill and a toggle's off state are #141414 (white 8 % on black); a raised button #1A1A1A, hover
   #262626. They read `themes::control()`; a surface reads `track`, which is black in OLED. They are controls, not surfaces; no surface (window, sidebar, card, menu, dialog,
   dropdown, tooltip, tray, the chrome's capsule groups) has a tone. Where a box was raised inside a
   card (a Settings section) it is not raised in OLED.
5. **No rim anywhere, glass included**: the chrome surfaces are black at the same opacity as the
   Smoked flat face, with no hairline, and the glass is drawn rimless. A menu or dropdown is plain
   black, never glass, in OLED (glass over a black page would lift it to dark grey): also the menus
   over a photo or a film (the Viewer's zoom menu, the Player's menus).
6. **The scrollbar thumb** is white 22 % (it was the `rim` colour; OLED's `rim` is nothing).
7. **The Studio's dark stage** (Settings › Studio › Background › Dark, #16181E) is the user's own
   choice of backdrop and stays; OLED's Studio canvas is black.
8. **`mode = "system"` is written back as `auto`** after the first save; an older build reading a
   new file sees an unknown mode and falls back to its default (System), as for any unknown value.
9. **Midnight in the light slot** (never valid) falls back to Daylight, in the dark slot to Sapphire.
10. **Status colours stay.** The green Online / "up to date" marks and the amber Offline pill, like
    the error red, carry meaning (a state, not decoration) and are kept in OLED, as are the
    histogram's channels and the media itself. They are the only hues besides error red.
11. **Auto → OLED.** A saved `dark_theme = "midnight"` (or Obsidian, case and spaces ignored) with
    mode Auto becomes mode OLED, so an Auto user (Daylight by day) is black all day after the
    update; the dark theme falls back to Sapphire. It follows AC-OLED-3 as written (the user had
    picked pure black); the way back is the Mode row.
12. **Smoked glass over a very dark photo** is not exactly black: the 72 % black face over a
    near-black picture is about `#0a0a0b` (the Viewer's tray, pills and arrows). The tray's
    capsule groups have no fill of their own in OLED, so they are the same face as the tray, never
    darker holes in it. A menu is exactly `#000000`; the CPU path is pure black everywhere.
13. **The Player's chrome follows the mode** (OLED in OLED, else the dark pick, also under a light
    window; `State::chrome_theme`, `media::set_chrome` called from `apply`). Before, it always drew
    Sapphire, so a user's other dark theme never reached the Player.
14. **One selected fill**: white 10 % (`#1a1a1a`) for the open row, a chosen card, a chosen menu
    row and a chip, whichever token a widget reads (`accent_soft` = `card_selected` = `selected()`).
