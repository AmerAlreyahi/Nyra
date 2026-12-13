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
  confirm) stay — they carry meaning. No other hue.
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

## Out of scope

A separate OLED glass style; per-page accent colours; changing the six coloured dark themes.

## Design differences (to list as built)

The approved canvas Settings boards show Light · Dark · System and 12 themes; this spec changes
them on the owner's word (2026-12-12). List every other difference here.
