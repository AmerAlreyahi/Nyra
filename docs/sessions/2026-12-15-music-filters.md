# 2026-12-15 — Music filters: chips and typed tokens (MF)

Branch `claude/music-filters` (from `claude/sleepy-cannon-e4uhiu`). Spec `docs/specs/music-filters.md` (AC-MF-1..5;
its "Built" section lists the differences). Built in parallel with the three Music views (`claude/music-views`): the
filter lives in its own files so the merge is small.

## Built

- `lucidra-library`: `Song` carries `genre` and `year`; the scanner now writes the `genre` column (it never did); the catalog
  loads both (`catalog.rs`, `probe.rs`, `db.rs`).
- `lucidra-app/src/music_filter/` (state, logic, matching; one small file per part):
  `mod.rs` (`Field`, `Filter`: words + picks), `matching.rs` (`apply(&Filter, &Catalog) -> Vec<u32>`: pure, indexes into
  `Catalog::songs`; `run` = the worker's job; `Shown` = what a view lists), `facet.rs` (a chip's checklist with counts under
  the *other* filters), `token.rs` (the box's text: words or `key:value`), `years.rs` (one year or a range),
  `state.rs` (the live state, the worker through `jobs::blocking`, generations, suggestions, Enter, Backspace).
- `library/music.rs`: `Library::music_shown()` is the one function a Music view calls; the filter's messages are
  `library::Msg::Music(..)`; a new catalog makes the filter ask again (`music_stale`); a click on a filtered row queues the
  filter's songs (`songs_from`); the covers asked follow the filtered rows (`want_songs`).
- `view/music/filters.rs`: `bar` (the chip row: a chip per field, filled with its pick and a ✕, "Clear all", the page's search
  box) and `with_panels` (the checklist and the suggestions hang from where the chip and the box were drawn: `popover::track`
  anchors). Colour-only hover, still checkboxes (`found::tick_box`, split out of `found::checkbox`).
- `view/music.rs`: the Songs page puts the bar under the title and wraps itself in `with_panels`; zero matches show the
  empty state with "Clear all".

## For the views branch (MV)

Call `library.music_shown()` for the rows (`len()`, `song(k)` = index into `Catalog::songs`), put
`filters::bar(state, s)` under the title and wrap the page in `filters::with_panels(state, s, page)`. Everything else
(state, worker, Esc, Backspace, suggestions) is already wired in `library::Library::update` and `app/update.rs`.

## Proof

- Tests per criterion: `music_filter/*_tests.rs` (matching, checklists and counts, tokens, suggestions, Enter, Backspace,
  years, Arabic, a folder with no tags), `library/music_tests.rs` (survives switching views, queue, rows),
  `lucidra-library` `catalog_tests.rs` (genre and year loaded), `tests/music_filters.rs` (page behaviour and goldens),
  `tests/music_filter_perf.rs` (AC-MF-4).
- Goldens: `crates/lucidra-app/tests/fixtures/music-filters-{open-chip,typed-tokens,arabic,no-match}-{daylight,sapphire,oled}-{ltr,rtl}@1x.png`
  (24 images, each looked at). The existing Music page goldens (`library-music-*`) changed by the chip row under the title.
- Numbers: `docs/perf.md` "Music filters".

## Open / for the owner

- Genre of files scanned before this change stays empty until they are rescanned (Rescan in Settings).
- Delete on an empty search box removes the last token like Backspace (the box reports both the same way).
- The checklist and suggestion panels are not focus-trapped: Tab moves on under the open panel (Esc closes it).
