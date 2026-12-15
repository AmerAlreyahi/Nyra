# 2026-12-15 — Favorites (FAV)

Branch `claude/favorites` (from `claude/sleepy-cannon-e4uhiu`). Spec `docs/specs/favorites.md` (AC-FAV-1..5).
Owner decision 2026-12-15: build Favorites now, Albums wait; sidebar Timeline, Favorites, Folders, then Media.

## Built

- `lucidra-library`: `assets.favorite` was already in migration 1, so no migration. `Writer::set_favorite` (by content
  id, logged in `change_log`, no-op when unchanged), `Cmd::Favorite(Id, bool)` on the `lucidra-db` thread (a reload
  follows; a failed write reloads what the database holds), `Item.favorite` loaded with the catalog (one more
  column in the existing assets scan), `Catalog::favored(item, on)` (a marked copy, like `without` / `renamed`).
- `lucidra-app`: `Which::Favorites` + `Library.favorites` (an `Ordered` of the favourite photos and videos) shared
  with the Timeline's grid code (layout, zoom level of the Timeline, rail, tiles); `view::library::dated_page` is the
  page Videos and Favorites share (the Videos page now calls it); `Library::favorite` sends the command and makes the
  marked copy on a job thread (`Msg::Patched`); `Library::favorite_at(path)` answers the Viewer's heart from a memo
  per catalog and path; the Viewer's `Key::Favourite` (Ctrl+D) / `Msg::Favourite`, the toolbar heart (filled in the
  accent while on, hidden for a photo outside the library), `Action::AddFavorite` / `RemoveFavorite` rows in the
  Viewer's and a tile's menus (photos and videos only), the tile badge (glass pill, accent heart, not at the Tiny
  level), the sidebar order and count, EN + AR strings, the `soon_favorites` strings and `Soon::Favorites` gone.

## Choices (the owner approves each)

1. **Key: Ctrl+D** (Cmd+D on macOS): the design names it (`empty_state.md`, `media_grid.md`, the Viewer's toolbar
   in `lucidra-design`); the Viewer's letters (R I Z H F 0 1 2 + - , .) are untouched, so no `L`.
2. **"Right-click toggles" on tiles** is the menu row (Add to / Remove from Favorites), as every other tile action:
   a bare right-click opens the menu (AC-CTX).
3. **Videos** are marked from their tile's menu and show on the page; the video Player has no heart yet (out of scope).
4. **The tile menu row shows no key**: Ctrl+D acts in the Viewer only until the selection exists.
5. **Empty body**: "Press the heart on a photo or video, or Ctrl+D, and it will be here." (the Lucide heart is the
   page's glyph; no ♥ character is relied on in the font).
6. ponytail: two toggles before the first marked copy is shown drop the second copy as stale; the load after the
   writes shows both.

## Verified

- `cargo test -p lucidra-library`: `favorites_tests` (store, load, log, rename + Arabic name, catalog copy) and the end
  to end `ac_fav_1_..._survives_a_rename_and_a_restart` (real threads, a file renamed on disk, a restart).
- `cargo test -p lucidra-app --lib favorites`: page order and videos, count, route and empty state (EN + AR), sidebar
  order and no Albums, Ctrl+D, Viewer and tile menus by asset id, stale copy dropped, open sequence, the heart memo.
- Goldens `tests/fixtures/favorites-{page,empty,viewer-on,viewer-off}-{daylight,sapphire,oled}-{ltr,rtl}@1x.png`
  looked at one by one.

## Next

Selection (Ctrl+D on a selection or a focused tile), a Favorites chip on the Timeline, the Player's heart for films,
Albums.
