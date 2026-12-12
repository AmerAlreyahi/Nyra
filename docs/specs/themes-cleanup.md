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
