# Spec FAV: Favorites

Owner decision 2026-12-15: build Favorites now; Albums wait. PLAN.md §5 (Library: favorites),
`docs/design/components/empty_state.md` (Favourites, none), `docs/design/components/media_grid.md`
(Ctrl+D), the Viewer design's toolbar heart (`Ctrl+D`). Stored in the library database:
`assets.favorite` has been in the schema since migration 1 (PLAN §6.2), so there is no migration.

## Acceptance criteria

- **AC-FAV-1 Mark.** A heart toggles a photo or a video as a favourite.
  - Viewer: the toolbar's heart (filled in the accent colour while on), the right-click row "Add to
    Favorites" / "Remove from Favorites", and **Ctrl+D** (the key the design names; free: the Viewer
    uses R, I, Z, H, F, 0, 1, 2, +, -, comma, period, Del, F2, Ctrl+Z). Cmd+D on macOS. A photo that
    is not in the library has no heart and no row (no asset to mark); a slideshow ignores the key.
  - Grid tiles: a favourite wears a small heart badge at the tile's top end (not at the Tiny level),
    and the tile's right-click menu has the same row (a song's too).
  - Stored on the asset (its content id, `assets.favorite`), so a rename or a move inside the
    library keeps it; each change is logged in `change_log`.
- **AC-FAV-2 Page.** Sidebar › Favorites is the Timeline's grid (layout, zoom level, tiles, day
  sections, year rail) of the favourites, videos included, newest first. A photo opened from it
  steps through the favourite photos. Nothing marked: the empty state "No favourites yet · Press the
  heart on a photo or video, or Ctrl+D, and it will be here." with "Go to Timeline" (EN and AR).
- **AC-FAV-3 Order.** Sidebar (superseded by G2, `docs/specs/sidebar-g2.md`): Your media: Timeline, Music, Videos; Collections: Favorites, Folders. Albums
  is hidden until it is built (ponytail, as Smart albums and Organise). Favorites shows its count.
- **AC-FAV-4 Rules.** No bouncy motion: the heart changes colour (the toolbar's `on`), the badge
  appears with the tile; no animation of its own. Nothing on the UI thread: the marked copy of the
  catalog is made on a job thread and the database write is `Cmd::Favorite` on the `lucidra-db`
  thread.
- **AC-FAV-5 Proof.** A test per criterion (`library/favorites_tests.rs`, `lucidra-library`
  `favorites_tests.rs`), including that a favourite survives a rename and an Arabic file name works.
  Goldens (`tests/favorites.rs`): the page with items, the empty page, the Viewer with the heart on
  (Daylight, Sapphire, OLED; LTR and RTL).

## Songs (v0.3)

- **AC-SH-1 The song view** has a heart in its controls, and Ctrl+D while it is open. It is the library's heart (kept, by the
  asset's id). A song that is not in the library has none; with the view closed the key does nothing.
- **AC-SH-2 A row** of the Songs list, an album or an artist has a heart before the time: an outline, filled in the accent while
  on. A press marks the song and does not play it.
- **AC-SH-3 The Favorites chip**, first in Music's filter row, shows only the songs with a heart in every view, with the other
  chips; the list follows a heart that comes or goes, and is headed "Favorites".
- **AC-SH-4 The menu** of a song's tile in Folders has the same row as a photo's.
- A music server's song: the server is told first and the heart shows once it agreed (`music-servers.md` AC-SUB-8).
- The sidebar's Favorites page stays the photos and videos.

## Out of scope

Albums; the selection (multi-select ♥, Ctrl+D on a selection or a focused tile); a Favorites chip on
the Timeline; the heart in the video Player; the
info panel's favourite toggle; sync of favourites across devices (the change log has them).

## Differences from the design

| Design | Built | Reason |
|---|---|---|
| Empty body "Press Ctrl+D on any photo or video." | "Press the heart on a photo or video, or Ctrl+D, and it will be here." | The owner's brief says to press the heart; Ctrl+D stays the key |
| Tile menu row shows no key | Same: the vocabulary has no key for the favourite row | Ctrl+D acts in the Viewer only until selection exists |
| Tile heart: not in the design | A small glass pill with the accent heart, top end | Design silent; same glass pill as the video's length |
