# Review: themes clean-up (`feat/themes-cleanup`, 8d5fd88 + 1186790 on 9aebef8)

Spec: `docs/specs/themes-cleanup.md` (AC-TC-1 to 5). Owner decision: `docs/design/owner-decisions-2026-12-07.md` ("Themes approved").
Run: `cargo test -p lucidra-core -p lucidra-kit -p lucidra-app`. Everything passed except
`library::ac_ctx_6_opening_reads_nothing_and_fits_a_frame`, a 16 ms timing check in a debug build under load. It is unrelated to this change and passed on a rerun.
The AC tests `ac_tc_1_nine_themes_in_order`, `ac_tc_2_removed_themes_migrate`, `ac_tc_3_midnight_is_true_black_and_readable` and `ac_tc_5_theme_grid_tall_and_short` all pass.

## Review

| Severity | File:line | Finding | Rule | Evidence |
|---|---|---|---|---|
| Medium | crates/lucidra-app/tests/shell.rs:141-149 (`check_midnight`) | The Midnight goldens cannot catch a card that is not black. A pixel only counts as different when a channel moves by more than 24, so any fill up to about `#181818` passes. The old widget `#090b12` differs from the new `#000000` by at most 18, which is why two Midnight goldens pass without being regenerated. Today only the exact-hex token test guards the "true black" result, and it cannot see a view that paints its own fill. | TST-01, AC-TC-3 | old `widget` 0x09,0x0b,0x12 vs 0: max diff 18 ≤ 24; `text` f8fafc→ffffff diff 7 is also invisible |
| Medium | crates/lucidra-app/tests/shell.rs:157-166 | AC-TC-4's second half has no proof. The spec asks for glass, menus and the floating player over Midnight OLED with no black-on-black controls. The only Midnight goldens are timeline, settings-appearance and shortcuts. No golden shows a context menu, a dropdown menu, the floating player or a glass face in Midnight, even though `dropdown` and `track` are now `#000000` and only the 13 % `rim` separates them. | TST-01, AC-TC-4 | `rg check_midnight` shows 3 callers |
| Low | docs/specs/themes-cleanup.md AC-TC-3 / PR | The spec says "measure and list the ratios", but no list exists in the spec, a doc or the commit bodies (the commits have no body). My measurements on `#000000`: text 21:1, text_sub 5.89, text_muted 4.66 (was 2.80 at 40 %), accent 9.80, `on(accent)` on accent ≥ 4.5 (tested). Non-text parts: divider/card edge 7 % 1.12, rim 13 % 1.31, keycap_border 15 % 1.39, hover 5 % 1.08, accent_soft 1.28, elevated `#172033` 1.29. | AC-TC-3, COM-05 | python WCAG calculation, same formula as `themes::contrast` |
| Low | crates/lucidra-kit/src/themes.rs:505 | The `text_muted` change from 40 % to 56 % is limited to Midnight and is justified: at 40 % it was 2.80:1 on black and failed AA. Two side notes. On `elevated` `#172033` it is 4.38:1, but kit `button.rs:156,202` only uses that pairing for disabled labels, which WCAG exempts. Other dark themes still use about 42 % muted, which is an existing gap and out of scope. | AC-TC-3 | measured |
| Low | docs/design/README.md:77-80 | The design scope doc still says "all 12 OpenCircle themes" and lists Arctic Frost, Obsidian and Mica Slate. `design/canvas/*Settings*.dc.html` and `PolishCompare-Themes` still draw 12 themes, so the reference no longer matches the app. The difference needs a note there or in the spec. | Design fidelity, ENG-02 | `rg -il obsidian design docs` |
| Low | crates/lucidra-kit/src/tokens.rs:401; crates/lucidra-app/tests/shell.rs:119-121; crates/lucidra-kit/PORTING.md:33; docs/STATUS.md:11,33,35; docs/NEXT_SESSION.md | Stale text: "all 12 themes" in `MODAL_DIM`'s doc; `check_midnight`'s doc still says "tones alone are 1.05:1 … near-black window"; STATUS/NEXT_SESSION still say 12 themes. | ENG-02, DoD docs | rg output |
| Low | 1186790 | One commit holds two logical changes: removing three themes and making Midnight true black. | GIT-03 | `git show --stat 1186790` |
| Info | crates/lucidra-core/src/settings.rs:89-97 | The migration is correct and covers every slot. Both `light_theme` and `dark_theme` go through `lenient_theme`. `System` resolves from those same two slots, and app.rs:445 and settings.rs:1060 both use `themes::resolve`. There is no other theme store: no CLI flag, environment variable or index, and the logo and gallery tests look themes up by id. A wrong-slot result such as light=`midnight` falls back to Daylight in `resolve`, and it only arises from a hand-edited file. The next save writes the new name, which the test checks with `toml::to_string`. An unknown id is kept and falls back. | ENG-10 | read |
| Info | goldens | The only non-Midnight goldens that changed are settings-appearance (Daylight/Sapphire, LTR/RTL) and settings-search (4). Both show the theme grid, which AC-TC-1 requires to change. Every other fixture is byte-identical. The new tc5 goldens exist for Sapphire LTR and Daylight RTL. At 1440x1800 the Settings modal keeps its fixed height and still clips the second row of dark themes, which is not made worse by this change (Responsive layout is out of scope). Midnight settings-appearance shows black surfaces with a visible faint edge and white text. | AC-TC-4/5 | viewed PNGs |
| Info | crates/lucidra-app/src/i18n/{en,ar}.rs | EN and AR names and search keywords are cleaned up. Removing the fields from `strings!` means the compiler enforces AC-TC-1. No test checks that searching "obsidian" now matches nothing, which is acceptable. | AC-TC-1 | diff |

Commits are authored by the owner's git user and carry no AI trailers. No secrets and no personal data.

**fix first.** Fix the two Medium items: tighten `check_midnight` (for example, assert that sampled card and window interiors are exactly `#000000`, or use a 0 tolerance for Midnight), and add Midnight goldens for a menu or dropdown, the floating player and glass. Then list the ratios.

## Fixes

| Finding | Commit | Test / evidence |
|---|---|---|
| Medium: Midnight goldens cannot catch a non-black card | 078b79c | `midnight_oled` now compares with zero channel tolerance; `ac_tc_3_midnight_surfaces_render_exactly_black` samples window, sidebar card, main card (and the card edge); `ac_tc_4_midnight_tile_menu` samples the menu interior. Proof: with Midnight `widget` set back to `#090b12`, `midnight_oled` fails (897176 pixels differ) and the exact-black test fails ("sidebar card at 200,666"). |
| Medium: no Midnight proof for menu, pill, glass | 065dcc5 | new goldens `library-ctx-tile-midnight-ltr@1x`, `shell-fp-pill-page-midnight-ltr@1x`, `viewer-toolbar-midnight-ltr@1x`, all viewed: menu, pill and Viewer chrome keep a visible edge and readable text/icons. The Viewer chrome is flat in the CPU renderer; GPU glass tests were not run. |
| Low: ratios not listed; design docs stale | (this commit) | spec "Measured", "Differences from the designs", `docs/design/README.md` |
| Low: stale "12 themes" text | 078b79c (shell.rs doc), e23546b (tokens.rs, PORTING.md) | `rg "12 themes\|all 12"` clean outside STATUS/NEXT_SESSION (left to the lead) |
| Low: GIT-03 on 1186790 (two changes in one commit) | none | history not rewritten; noted here |
