# 2026-12-13: video frame thumbnails (builder)

Branch `feat/video-thumbnails` (from `claude/sleepy-cannon-e4uhiu` at `bfc06d7`; not pushed). Spec
`docs/specs/video-thumbnails.md` (AC-VT-1…6; "As built" at its end). Closes library-1 out of scope 5.

## What was built

- `lucidra-player::mpv::grab` (one part per file): `mod.rs` the grab (`frames`: 10 %, 25 %, 50 %, JPEG bytes to a
  callback; `Fail`, `Limits`, the 5 s timeout, the 16 MiB frame cap, `set_hwdec`), `session.rs` one headless
  handle (`vo=null`, no audio, no subtitles, no config / scripts, `access-references=no`, 8 MiB demuxer cache,
  one decode thread; async commands and `wait_event` from the grabbing thread, no event thread), `idle.rs` the
  idle handles and the janitor (exists only while handles do; frees them after 30 s). Reuses the runtime loader
  (`mpv::library()`), `Client`, `path_c`, `hwdec_value`; no new crate (`image` is a dev-dependency of the player's
  tests only, already in the tree).
- `lucidra-library::frames` (which frame: first with mean luma >= 16, else the brightest) and
  `thumbs::load_or_make` taking a `frames::Source` (`Kind::Video` arm). `lucidra-app::film_frames` joins the
  player's grab to it on the pool thread with the tile's ticket (the library may not depend on the player).
  Cache, LRU, Clear, ordering, cancellation, `Thumb::None` for a failed film: the photos' own.
- `scripts/fixtures.sh`: `video/vt-*` films (dark start, short, 10 hours, 8K, audio only, truncated, empty, noise).
  `crates/lucidra-player/examples/grab_bench.rs`: the numbers.

## Tests per criterion (names carry the AC)

- AC-VT-1: player `tests/grab.rs` (`ac_vt_1_*`: frames at 10/25/50 % of a film whose picture says when it was
  taken, stop at a good first frame, the 1 s rule), library `frames/tests.rs` (black skipped, brightest kept,
  16 limit).
- AC-VT-2: library `thumbs_film_tests.rs` (cached once, final placeholder, cancelled not final, strays trimmed),
  app `tests/film_thumbs.rs` (the real grab through `load_or_make`, cache hit without the film).
- AC-VT-3: `grab.rs` (`ac_vt_3_*`: handle reused and freed idle, cancel, timeout frees the handle),
  `grab_missing.rs` (no libmpv: `NoLibrary` at once, never retried, nothing written).
- AC-VT-4: `grab.rs` (`ac_vt_4_*`: 0-byte, folder, missing, audio-only, noise, truncated, playlist, deleted
  while grabbed, 10 hours, 8K, truncated MP4; after each the next film still works; each ends inside the budget).
- AC-VT-5: `docs/perf.md` "Video thumbnails"; `library_perf.rs::ac_vt_5_*` (ignored measurement).
- AC-VT-6: goldens `library-timeline-films-{daylight,sapphire,oled}-{ltr,rtl}@1x.png` (`tests/library.rs`).
- Test proved to fail with the change off: `positions()` taking the 50 % share first fails
  `ac_vt_1_frames_come_from_10_then_25_then_50_percent` ("10 %: 133 vs 50"); reverted.

## Skipped visibly, and which CI OS runs the grab tests

Every grab test starts with `mpv_here()`: no libmpv prints `SKIP grab test (no libmpv here): ...` and returns;
`LUCIDRA_REQUIRE_MPV=1` (set by CI's `cargo test --workspace` step on every OS) turns that into a failure. The
films are YUV4MPEG2 written by the test itself, so **no ffmpeg is needed**: the grab tests run on **Ubuntu
(latest and 22.04, libmpv-dev) and macOS (Homebrew mpv) and Windows (the pinned shinchiro libmpv-2.dll via
`LUCIDRA_LIBMPV`)**. Only the 8K and truncated-MP4 tests need `ffmpeg` (Ubuntu CI installs it; macOS gets it
with Homebrew's mpv; Windows prints `SKIP ... no ffmpeg`). Locally here there was no libmpv: the Ubuntu
`libmpv2` 0.37 package and its 16 dependencies were extracted into a scratch folder (`apt-get download` +
`dpkg -x`) and used through `LD_LIBRARY_PATH`. **Not yet run on Windows or macOS: CI will be their first run.**

## Gate (Linux, libmpv + `LUCIDRA_REQUIRE_MPV=1`)

`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`:
1047 passed, 0 failed, 22 ignored (measurements). Without libmpv the 11 grab tests print SKIP and pass; with
`LUCIDRA_REQUIRE_MPV=1` they fail.

## Open / decisions for the owner

1. Hardware decoding for thumbnails: follow the Settings switch (as the spec says, built) or always software?
   Measured here: the switch ON is slower for a one-frame grab on all but 4K HEVC (docs/perf.md). Needs a number
   from the RTX 3090: `grab_bench one <film>` with `LUCIDRA_BENCH_HWDEC=0` and `=1`.
2. A library with films now loads libmpv at the first thumbnail (idle RSS +65-80 MB, mostly shared libs),
   not only at the first play.
3. CI is the first run on Windows and macOS; a manual script is not needed (no window), but the owner can see
   a film tile with a real GPU: open the Timeline on a folder with a few films.
4. ponytail debts: `screenshot-raw` instead of the JPEG hop; the 4-reapers bound never resets by time.

## Handover

Nothing in progress. Next: push the branch, let CI run on all three OS (watch the grab tests on Windows: file
names with `screenshot-to-file`, a file deleted while mpv holds it), then review + break.
