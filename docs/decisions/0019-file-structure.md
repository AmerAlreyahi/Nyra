# 0019 — File structure: one folder per feature, many small files, tests beside

- Status: accepted (owner rule, 2026-12-13, AGENTS.md "File structure and reuse"); the split below is done on
  branch `refactor/file-structure` as a **pure move**
- Builds on: kit rules ENG-04 (small single-purpose files, folders by job), ENG-02 (one source of truth),
  ARC-03 (every control built once)
- Evidence: baseline at 19bfaa0: 1,198 tests listed, 1,168 passed, 30 ignored. After the first test-extraction
  commit the full run listed the identical names. Final full run: see the session note (Handover).

## Context

`crates/lucidra-app/src/app.rs` had grown to 5,141 lines (`impl State` alone 2,500, the tests another
1,900), `viewer.rs` 3,445, `video.rs` 2,720, `player.rs` 2,361, `library.rs` 2,232,
`view/settings.rs` 1,578, `view/library.rs` 1,316. A reader could not find a thing without a search, a
review could not hold a file in view, and the same helper had been copied from feature to feature
(`blocking()` four times). AGENTS.md now asks for one folder per feature, files under ~1,000 lines (most
200–500), tests in their own files, and shared parts where two features can reach them.

## Decision

1. **One folder per feature; the parent file keeps the types and the wiring.** A feature that was
   `foo.rs` stays `foo.rs` (Rust 2018 allows `foo.rs` next to `foo/`), and its parts become `foo/<job>.rs`.
   The parent holds the public types (`State`, `Msg`, `Viewer`, …), the constants and the
   `mod`/`use` lines; each child holds one `impl` block or a few free functions of one job:
   state accessors, `update`/`step`, keys, open/close, decode, engine events, events (raw
   subscriptions), pictures, … Children reach the parent's private fields and imports through
   `use super::*;` (a child module sees its ancestors' private items), so **no field became public**.
2. **Visibility only as needed:** methods that were private to the big file became `pub(super)` (visible to
   the feature's parent and its other children, nothing else). Items that were `pub` keep their path through
   `pub use self::child::name;` in the parent (`viewer::picture`, `video::label`, `app::drag_event`,
   `player::find_audio`, `view::library::*`, `view::settings::glass_section`, `mpv::video::refuse`, …).
3. **Tests beside, in their own files.** Every inline `#[cfg(test)] mod tests { … }` moved to a sibling
   `<file>_tests.rs` (`#[cfg(test)] #[path = "x_tests.rs"] mod tests;`, the pattern `grid.rs` and
   `library/songs.rs` already used) or `tests.rs` next to a `mod.rs`. The module path stays
   `…::tests::<name>`, so test names, `super::*` access and `cargo test` filters are unchanged.
4. **Shared parts go where two features reach them.** `blocking()` (copied in `context.rs`, `player.rs`,
   `viewer.rs`, `video.rs`, differing only in the worker thread's name) is now `crate::jobs::blocking(name, f)`;
   each caller passes the same name it had.
5. **Guards follow the files; none was weakened.** The guards that scan sources
   (`motion_guard`, `i18n::every_string_is_used`, the kit `architecture` tests) now walk the new tree and treat
   `*_tests.rs` / `tests.rs` as what they used to cut off the tail of a code file (`#[cfg(test)]`).
   `motion_guard_allow.txt` paths follow the two moved lines.
6. **CI warns, never fails** (`structure` job): `scripts/check-file-size.sh` lists app-code files over
   1,000 lines (tests, `tests/`, `testing/`, examples and benches excluded) and
   `scripts/duplicate-code.py` lists identical runs of 10+ lines (whitespace, comments and `use` lines
   ignored; ≥250 characters, so brace boilerplate does not count). No new dependency.

## The target tree (done)

| Was | Now (parent keeps types + wiring) |
|---|---|
| `app.rs` 5,141 | `app.rs` 418 + `app/` boot, look, update, current_item, open, library_state, title_bar, context_menu, subscription, helpers, events (+ `app_tests.rs`) |
| `viewer.rs` 3,445 | `viewer.rs` 434 + `viewer/` pose, open, step, decode, events, pictures (+ existing `zoom`) |
| `video.rs` 2,720 | `video.rs` 397 + `video/` info, open, step, engine, keys, tracks, events |
| `player.rs` 2,361 | `player.rs` 447 + `player/` info, step, keys, play, art, events, files, queue |
| `library.rs` 2,232 | `library.rs` 467 + `library/` catalog, update, scrolling, ask, thumb_cache, dirs, tasks (+ `songs`) |
| `view/settings.rs` 1,578 | `view/settings.rs` 148 + `view/settings/` metrics, nav, search, body, widgets, appearance, player_page, library_page |
| `view/library.rs` 1,316 | `view/library.rs` 145 + `view/library/` words, timeline, grid, tiles, rail, folders, notices |
| kit `glass/gpu.rs` 1,104 | 685 + `glass/gpu/pipeline.rs` (`impl Pipeline`, 425) |
| kit `button.rs` 1,087 | 841 + `button/compact.rs` |
| player `mpv/video.rs` 1,184 | 621 + `mpv/video/` files, events |

Every other file with a trailing test module lost it to a sibling file (about 190 files), which is what
brought `context.rs`, `fades.rs`, `current.rs`, `instance.rs`, `decode.rs`, `settings.rs`, `dropdown.rs`,
`option_list.rs`, … under 1,000 lines without moving any code.

## Left as it is (listed, not hidden)

- `lucidra-kit/src/testing/gallery.rs` (3,025) and `testing/shot.rs` (1,325) are the kit's **test harness**
  (the sheets every component is drawn on for the goldens). They count as test code (the CI check skips
  `testing/`); splitting the gallery per component is a follow-up that must also move the
  `every_kit_component_has_a_gallery_sheet` guard's text search.
- The test files themselves are long (`app_tests.rs` 1,904, `viewer_tests.rs` 1,573, `video_tests.rs`
  1,161): allowed ("tests don't count"); splitting them by feature is cheap later (`tests/` folder per
  child) but is not needed for the rule.
- **Duplicate-code report**, first run: 13 blocks of 10+ lines (`scripts/duplicate-code.py`). Real
  candidates, each a small shared function, each to be done as its own change with a test (not a pure move):
  `view/song.rs:252` = `view/video.rs:209` = `view/viewer.rs:496`; `view/music.rs:211` = `:319`;
  `kit/media.rs:504` = `kit/scale.rs:176`; `kit/scrubber.rs:191` = `kit/waveform.rs:49`;
  `kit/anim/follow.rs:87` = `kit/anim/reactive.rs:176` (and `:199` = `:309`); `kit/anim/glow.rs:47` =
  `kit/anim/hint.rs:45`; `player/mpv/grab/child/client.rs:80` = `grab/mod.rs:87`. Within one file:
  `kit/focus.rs`, `header.rs`, `field.rs`, `floating_toolbar.rs`, `theme_preview.rs`, `music.rs`.
  The earlier reviews' "catalog helper copied in tests" (`library::tests::catalog`, `tests/library.rs`) is
  across a crate boundary (unit test vs integration test), so it can only be shared through a
  `testing` module of the crate; not done here.
- `pub(super)` was added to every formerly private function of a moved block rather than one by one: a later
  pass can narrow the ones only their own file uses.

## Consequences

- A change to one feature opens one small file; `git blame` of a moved block starts at the move commit
  (use `git log --follow` or `-M`/`-C`).
- New code follows the same shape: a new feature gets its own folder from the start; a part two features
  need goes to the kit, `lucidra-core` or `lucidra-media`, or `crate::jobs`-style shared module of the crate.
- Guards that scan sources must walk the tree and skip test files by name.
