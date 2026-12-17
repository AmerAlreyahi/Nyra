# Spec SA2: the search window (A2, approved by the owner 2026-12-15)

Boards: `design/canvas/Search-Approved-A2-before.dc.html` (bar idle) and
`design/canvas/Search-Approved-A2.dc.html` (window open). Decision row "Search" in
`docs/design/owner-decisions-2026-12-07.md`. Builds on `docs/specs/search.md` (the query language
and the results page).

## Acceptance criteria

- **AC-SA2-1 Open.** A press on the title-bar field, Ctrl+K or Ctrl+F opens the search window
  (`Modal::Search`); the field keeps the keyboard (a key selects its text, a press puts the caret
  at the end). Over the Viewer, a film or the song stage (no bar) nothing opens; over another
  dialog nothing opens. Ctrl+K and Ctrl+F are both bound already (Ctrl+F is not on the sheet);
  neither conflicts with another shortcut of `SHEET`.
- **AC-SA2-2 Look.** The page behind is frosted and dimmed with Settings' backdrop
  (`modal::layered_blurred`: one snapshot, `glass::veil`); the field stays where it is, sharp
  and lit, and is the only field; a 900 px card (at 1280) sits centred 110 px from the top.
  Goldens: bar idle, window open and empty, window with recent searches; Sapphire, Daylight,
  OLED; LTR and RTL.
- **AC-SA2-3 Quick filters.** Photos, Videos, Music, Favorites, This year, Screenshots; a click
  puts `type:photo`, `type:video`, `type:music`, `is:favorite`, `year:<this year>`,
  `is:screenshot` in the field and runs the search.
- **AC-SA2-4 Recent searches.** The last 8, newest first, one copy of each, kept in the
  settings file only; each has a ✕, the head has "Clear"; a click re-runs one. A search is saved
  when Enter is pressed on it or when its results open a photo or a film.
- **AC-SA2-5 Type to filter.** The help lists `type:` `artist:` `year:` `folder:` `is:`; every
  example parses to its filter (`folder:` is `in:`, `is:favorite`, `is:screenshot`,
  `year:2020..2023`). The Music page's own typed filter (`music_filter`) is the other worker's
  to remove; the parser already has `artist:` and `album:`.
- **AC-SA2-6 Results.** With text in the field the card shows the Search page's grid in place
  of the sections; the sections and the results turn into each other by `fade::first_half` /
  `second_half` (never both on screen). The search runs on the library's search thread.
- **AC-SA2-7 Keyboard.** ↑ / ↓ move one lit row through the chips, the recent searches and the
  actions (stopping at the ends); Enter acts on it, else keeps the typed search and shows its
  results; Esc clears the text first, then closes; a press outside the card closes.
- **AC-SA2-8 Motion.** The window opens and closes as Settings does (owner, 2026-12-17;
  `motion::DIALOG` and `DIALOG_ENTER`: scale 0.9 → 1, rising 12 px, about the card's centre; see
  `fix-search-anim.md`); at rest (goldens, reduced motion, the CPU renderer) it is simply there.
- **AC-SA2-9 Do.** Shuffle all music, Add a folder…, Show favorites, Open Settings run the
  existing messages; each shows its shortcut from `view::shortcuts::SHEET` when the sheet has
  one (only Open Settings, Ctrl ,).

## Differences from the boards (each with its reason)

1. The board's shortcut texts for Shuffle all music ("Ctrl Shift S") and Show favorites
   ("Ctrl 2") do not exist in `SHEET` (the brief: take them from it): those rows show none.
2. The title bar is the real bar (field 480 px wide, 36 px high, radius 10, its 1 px accent
   edge): the board's mock bar has a 600 x 40 field with a 1.5 px edge and a 4 px halo.
3. No drawn shadow and no 1 px edge on the card (the kit's `arch_tests::no_drawn_shadows` and
   AC-UXF-10: cards part by tone); the dim and the blur do the parting.
4. The window buttons stay over the dim as in Settings (the board's mock has none).
5. The chips stay on one line (no wrap) and Tab reaches the field and the chips by the kit's
   focus stops; ↑ / ↓ are the way through the rows.
6. `is:screenshot` finds nothing yet: the catalog column exists but no indexer fills it.

## Out of scope

Removing the Music page's own field; saved searches; suggestions while typing.
