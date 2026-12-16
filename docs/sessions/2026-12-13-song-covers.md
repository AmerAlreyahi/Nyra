# 2026-12-13: Song covers and the small-level last-row fill (builder)

Branch `feat/song-covers` (from `claude/sleepy-cannon-e4uhiu` at `8ed4558`). Specs `docs/specs/song-covers.md`
(AC-SC-1…6, "Built" at its end) and `docs/specs/timeline-zoom.md` (AC-TZ-9). Owner: "no audio thumbnail" on the
installed build; "Timeline zoom look: as recommended" (`docs/design/owner-decisions-2026-12-07.md`).

## Commits (oldest first)

1. `feat(core)`: `lucidra-core::folder_art` (the one folder-art rule and its per-folder memory).
2. `feat(media)`: WebP covers, the 4096 px side limit for library covers, `cover::row_from_thumb`.
3. `feat(library)`: `Kind::Audio` thumbnails fall back to the folder picture (`probe::folder_cover`).
4. `test(media,library,core)`: tests per criterion.
5. `feat(app)`: All songs covers (`library/songs.rs`, `Library::ask`), `covers.rs` (one lookup), goldens, perf tests.
6. `feat(app)`: the Small / Tiny last-row fill (`Metrics::fill_last`, `grid_fill_tests.rs`), Tiny goldens.
7. docs: specs, `docs/perf.md`, `docs/STATUS.md`, this note.

## Decisions taken (all reversible, listed in the spec)

- "Any single image" = the folder's only image (two unnamed images: none).
- Row textures are shrunk to 80 px on the worker (400 KB to 25 KB per row); fixed 2x.
- The player's own decoded-art cache stays (keyed per album folder, stage size); only the lookup and the tile are
  shared. Folding that cache into the library's is a follow-up.
- The last-row fill is for the justified layout only (Square cells stay equal squares); Small's golden did not
  change because its short rows (3 tiles of a 10-item day) would need more than 1.5x.

## Verified

- Each new test fails with the change off (fill off: 3 of 5 fail; folder fallback off: 2 of 5 fail).
- Goldens looked at: all six All songs covers goldens (Daylight, Sapphire, OLED, LTR and RTL; two songs without a
  cover show the plain tile) and the Tiny ones (before / after: rows now edge to edge in Daylight LTR, Sapphire RTL,
  OLED LTR); Small regenerated, identical.
- Numbers: `docs/perf.md` "Song covers" (frames, reads, per-song cost); `timeline_zoom_perf` unchanged.
- Gate: see the final report (fmt, clippy `-D warnings`, `cargo test --workspace`).

## Open / for the lead

- Not reviewed or broken yet (reviewer and breaker are separate steps); not pushed.
- The owner should look at a real library with mixed covers (embedded, folder, none) in the installed build.
- A cover made now fades in; one read back from the cache does not (as photos).
