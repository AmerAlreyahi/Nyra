# 2026-12-15 Music page views (spec MV, branch `claude/music-views`)

Built: `lucidra-library/src/albums.rs` (albums, artists, sort orders, pure, worker thread), `lucidra-core/src/music_view.rs`
(view, cover size, sort; settings), `lucidra-kit/src/calm.rs` (calm hover widget), `lucidra-app/src/library/music*.rs`
(state, messages, visible-first cover requests, layout math) and `view/music/` (covers, songs, artists, detail, tile, rows,
recent, switch, size, slot). `MusicTab` and the Songs / Recently played pill are gone; Recently played is a Covers shelf.

Decisions and differences (list for the owner):
- Album = album tag + folder (the catalog has no album-artist tag; "various" when artists differ). ponytail in `albums.rs`.
- The Recently played shelf uses the player's 40 px art (the existing recent data has no library id): soft at big sizes.
- Album and artist covers come through the grid's 320 px thumbnail store (no new pipeline).
- Artists use one fixed size; the slider and Ctrl+wheel are Covers only.
- Goldens draw on the CPU renderer, which does not round images: the artist pictures look square with a round rim; the GPU renderer rounds them.
- Hover is not in the goldens (it is state of the pointer); `calm_tests` proves pixels outside the frame never change.
- Ctrl+1/2/3 are not in the shortcuts sheet (would change its golden); add with the spec's owner.

Handoff for spec MF (filters): put the chip row in `view/music/slot.rs::chips`; the views sit under it.
