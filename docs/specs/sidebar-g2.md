# Spec SB: Sidebar G2

Owner decision 2026-12-15 (`docs/design/owner-decisions-2026-12-07.md`, row "Sidebar"); board
`design/canvas/Sidebar-Approved-G2.dc.html`. Code: `crates/lucidra-kit/src/sidebar.rs` (the view),
`crates/lucidra-app/src/view/mod.rs` `nav()` (the groups). Tests: `sidebar_tests.rs`,
`tests/sidebar_g2.rs`, `tests/shell.rs` (`sidebar_g2_*`).

## Acceptance criteria

- **AC-SB-1 Collapse row.** The top row is the Collapse button with its label "Collapse" ("طي"), styled
  as a normal row (icon + text). Collapsed it is the icon only at the same place; its tooltip reads
  "Expand" ("توسيع"). Trash and Settings sit at the bottom as two rows.
- **AC-SB-2 Groups.** In order: Your media (Timeline, Music, Videos), Collections (Favorites, Albums,
  Folders), Smart albums (Ultrawide, 4K and above, Smart album), Tidy up (Duplicates, Wallpapers,
  Storage). Pages hidden today (Albums, all of Smart albums, all of Tidy up) stay hidden (`HIDDEN` in
  `nav()`, with its ponytail notes); a group with no visible row is not drawn. Today: Your media and
  Collections (Favorites, Folders). The old "LIBRARY / MEDIA" lists are gone.
- **AC-SB-3 Fold.** Every group folds under its title (small caps, ⌄ open, › folded, mirrored in RTL).
  The title is a focus stop; click, Enter and Space toggle it. A folded group shows no rows (card and
  rail). The fold is remembered in the settings (`sidebar.closed_groups`, ids `your-media`,
  `collections`, `smart`, `tidy`).
- **AC-SB-4 Same rows in the rail.** Each title becomes a hairline in a block as high as the title
  row (28), so every icon, the selection pill (88..124 for the first row) and the accent bar
  (96..116) sit at the same y expanded and collapsed, folded or not, LTR and RTL.
- **AC-SB-5 Grid.** From the board: Collapse row 12..48, first title 60..88, rows 36 high 38 apart,
  titles 28, glyph 20, bar 3 x 20 at 3 px from the card's edge, pill radius 10, rail tile 48.
- **AC-SB-6 Motion.** A fold is a height and opacity ease on the kit's `EXPAND` pace (critically
  damped, no bounce); none under reduce-motion.
- **AC-SB-7 Goldens.** `shell-sidebar-g2-{open,folded,rail-open,rail-folded}-{sapphire,daylight}-{ltr,rtl}@1x`
  (the real window) and the kit sheet `kit/sidebar-{sapphire,daylight}@{1,2}x` (the board's four groups).

## Differences from the board (each with its reason)

1. Card width stays 256 (the board draws 220): decision row "Sidebar width: Keep as is".
2. The "later" tags are not drawn: the pages stay hidden in the app (decision row).
3. Titles and counts use `text_sub`, not the board's `text_muted` (#6f81a0): `text_muted` fails AA.
4. No letter-spacing on titles (iced has none for text); kit icons' shapes differ slightly from the
   board's drawings (Albums, Ultrawide, 4K, Wallpapers).
5. The storage meter above Trash is gone: the board has none.

## Out of scope

Title-bar search, the Settings dialog, glass, crossfade, the Music and Player views.
