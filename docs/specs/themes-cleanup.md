# Spec: theme clean-up (TC)

Owner decision 2026-12-12 (`docs/design/owner-decisions-2026-12-07.md` "Glass styles" → "Themes
approved"): remove **Obsidian**, **Mica Slate** and **Arctic Frost**; saved choices move to
**Midnight OLED**, **Sapphire** and **Daylight**; **Midnight OLED** becomes true black. Themes live
in `crates/lucidra-kit/src/themes.rs`; names in `crates/lucidra-app/src/i18n/`.

## Acceptance criteria

- **AC-TC-1 Removed.** Obsidian, Mica Slate and Arctic Frost are gone from the theme list, the
  Settings › Appearance theme grid, the strings (EN + AR) and the goldens; 9 themes remain, in the
  same order as before minus the three.
- **AC-TC-2 Saved choices migrate.** A `settings.toml` naming Obsidian loads as Midnight OLED, Mica
  Slate as Sapphire, Arctic Frost as Daylight (whatever key the file uses today, plus any per-mode
  theme slots OpenCircle's mode logic keeps); the file is rewritten with the new name on the next
  save; an unknown theme still loads as the default.
- **AC-TC-3 Midnight OLED is true black.** Window, sidebar and cards `#000000`; areas separated by
  a faint edge (keep today's 7 % white card edge or the minimum that separates them; no grey fills);
  main text pure white `#ffffff`; secondary text, accent and states keep AA contrast on black
  (measure and list the ratios).
- **AC-TC-4 Nothing else changes.** Every other theme's goldens are byte-identical; glass, menus and
  the floating player over Midnight OLED render correctly (no black-on-black controls).
- **AC-TC-5 Narrow/tall check.** The Settings › Appearance theme grid with 9 themes at a portrait-ish
  window (1440 × 1800 at 2×, and a short 1280 × 720) — golden or screenshot, listed in the PR; fix
  only what this change makes worse.

## Measured (Midnight OLED, on `#000000`; WCAG, same formula as `themes::contrast`)

| Item | Ratio |
|---|---|
| text `#ffffff` | 21.00 |
| text_sub (203,213,225 at 64 %) | 5.89 |
| text_muted (same at 56 %; was 40 % = 2.80) | 4.66 |
| accent `#38bdf8` | 9.80 |
| text on the accent fill (`on(accent)`) | >= 4.5 (tested) |
| non-text: hover 5 % 1.08, card edge / divider 7 % 1.12, rim 13 % 1.31, keycap border 15 % 1.39, elevated `#172033` 1.29, accent_soft 1.28 | |

`text_muted` on `elevated` is 4.38, used only for disabled labels (WCAG-exempt). Re-measure if a
Midnight colour changes. Tests: `ac_tc_3_midnight_is_true_black_and_readable` (kit),
`ac_tc_3_midnight_surfaces_render_exactly_black` (app, tolerance-free pixel samples).

## Differences from the designs

`docs/design/README.md` (updated) and the `design/canvas` Settings and `PolishCompare-Themes`
boards still draw 12 themes and a non-black Midnight OLED. They are historical references; the
app follows the owner decision of 2026-12-12 (9 themes, true black). Not redrawn: owner to say if
the boards should be.

## Midnight proof (AC-TC-4)

Goldens (zero channel tolerance): `shell-{timeline,settings-appearance,shortcuts,fp-pill-page}-midnight-ltr@1x`,
`library-ctx-tile-midnight-ltr@1x` (menu), `viewer-toolbar-midnight-ltr@1x` (Viewer chrome; the
CPU renderer draws the glass faces flat, GPU glass is covered by `glass_*_gpu.rs`, not run here).

## Out of scope

Responsive Settings layout in general (owner: later); new themes; renaming themes.

## Test map

| AC | Test |
|---|---|
| AC-TC-1 | kit theme list test; app strings test; goldens |
| AC-TC-2 | settings migration test per removed theme (+ per-mode slots) |
| AC-TC-3 | palette test (exact hex) + contrast test; Midnight OLED goldens |
| AC-TC-4 | unchanged goldens |
| AC-TC-5 | goldens at the two sizes |
