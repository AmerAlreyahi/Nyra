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
- AC-VT-6: goldens `library-{timeline,videos,folders}-{films|frames}-...` (`tests/library.rs`): `timeline-films`, `videos-frames` (Daylight, Sapphire, OLED) and `folders-frames` (Daylight, Sapphire), LTR and RTL. The Videos page and Folders asked for frames already (shared `want_thumbs`); `ac_vt_2_the_videos_page_and_folders_ask_for_film_frames_like_the_timeline` fails when the Videos arm of `library_grid` is removed.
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

## Review round (the coordinator's "fix first", same day): items and commits

Each fix has a test that failed without it (named `review_*` in its crate, or `adr_0018_*`).

| # | Finding | Commit | Test (mutation-checked unless noted) |
|---|---|---|---|
| 1 | Grabs followed Settings > Hardware decoding (2.75x slower): now always `hwdec=no` | `33292a3` | `review_a_grab_handle_always_decodes_in_software` reads `hwdec` back from a real mpv |
| 2 | Cancelled / timed-out grabs left JPEGs (94 files, 54 MB in 500 films): the grab waits (bounded) for mpv's answer before deleting, and a handle sweeps what it still owes when it goes idle or is freed | `171ce3c` | `review_a_cancel_and_timeout_storm_leaves_no_frame_files` (8 left without the fix) |
| 6, 7, 8 | Predictable names, mpv follows links, `.tmp` hid the format, the trim could delete a running grab's file | `ee9d60d` | `review_frame_files_are_unpredictable_in_a_private_folder`, `review_the_trim_removes_stale_frame_files_but_not_a_running_grabs` |
| 5 | A hung drive turned film thumbnails off for the session; the janitor plus one stuck reaper hit the cap | `a838d22`, `647d0b0` (the registry file, left out of the first by mistake) | `review_only_work_past_its_limit_is_stuck`, `review_a_stuck_source_is_later_not_never`, `review_a_film_whose_grabber_is_stuck_is_not_a_final_placeholder` |
| 4 | A failed film retried in the same session (the LRU drops `Thumb::None`) | `55cb685` | `review_a_failed_thumbnail_is_not_retried_after_the_lru_forgets_it` |
| 3 | libmpv stayed loaded (+58..144 MB idle) | `00eb259` (shared module), `90917c0` (grabs in a helper) | `adr_0018_the_app_process_never_loads_libmpv` (fails when the test loads libmpv itself), `adr_0018_enough_ends_the_helpers_grab_early` (fails when the app never sends its verdict), plus stall / crash / cancel / parallel / missing-helper tests |
| 9 | `trim_heap` is glibc-only | `a838d22`, `90917c0` | `ponytail:` marks in the reaper and ADR 0018 (no code to test) |
| 10 | ADRs | this docs commit | ADR 0018; 0012, 0013, 0017 point to it |
| 11 | JPEG round trip | `171ce3c` | `ponytail:` on `screenshot` (upgrade: `screenshot-raw` through `mpv_command_node`) |
| 12 | The `8f382c3` commit message is wrong: it says "trim the heap after handles close" and "one decode thread", but those edits were already in `d8c04ee`; `8f382c3` is only the clippy type aliases for the frame source. History is not rewritten. | (note only) | |
| 13 | Windows file lock | (note only) | A grab holds the film open for at most 5 s; the library has no trash action yet, so there is no call site to change. Rule written in the spec "As built": when delete-to-trash is built it cancels `Library::pending[id]` first. |

Also: `tests/support/mod.rs` now holds the guards the grab tests share (`Dir`, `serial`, `mpv_here`,
`need_ffmpeg`); `grab_bench` takes `LUCIDRA_BENCH_CHILD` to measure through the helper and no longer reads a
hardware-decoding variable.

## Helper plan (step 3, done: ADR 0018)

The shared module is `lucidra_core::helper`: `wire` (frames, encoder/decoder, cancel / hello / unstoppable /
part frames), `guard` (memory cap, watchdog, job, private dir, temp file), `client` (`Hub`, `Spec`, `Failure`),
`server` (request loop, `cancelled`, `wait_cancelled`). What moved out of `lucidra-media::image::raw_helper`:
framing, the encoder/decoder, the cancel / hello / developing frames, the OS guards, the hub and client (queue,
spawn, wait, kill), the serve loop. What stayed in RAW: its ops and flags, the pixel layout (inline or temp
file), the error mapping, the test hooks, and the two hubs (viewer, thumbnails). What frame grabs add in
`lucidra-player::mpv::grab::child`: the request and reply layout (`codec`), the pool of three hubs and the
`Fail` mapping (`client`), the handler around the in-process engine (`serve`), and the `--grab-helper`
subcommand in `main.rs`. RAW's tests ran unchanged except two unit-test lines that name the build id's new home
(`lucidra_core::helper::BUILD_ID`).

## Gate (Linux, libmpv + `LUCIDRA_REQUIRE_MPV=1`), after the review round

Round-3 gate (after the last commit): `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast` with `LUCIDRA_REQUIRE_MPV=1`: 1134 passed, 0 failed, 28 ignored. Windows clippy (`--target x86_64-pc-windows-msvc --all-targets -- -D warnings`): clean for lucidra-core, lucidra-player, lucidra-build-id; lucidra-media, -library and -app cannot be cross-checked here (C build scripts need a Windows toolchain), so CI's Windows job is their check. Numbers: `docs/perf.md` "Video thumbnails after the review".

## Open / decisions for the owner

1. Grabs always decode in software (lead decision); the owner can still measure
   `grab_bench one <film>` on the RTX 3090 if hardware decoding for thumbnails is ever wanted again.
2. libmpv is no longer loaded by the app for thumbnails (the bench process standing for the app stays at 3 MB; the real app's number is not measured here). A library of films costs three child
   processes (up to ~430 MB at 1080p, ~800 MB at 4K at full tilt) while thumbnails are made, then none after 30 s.
3. CI is the first run on Windows and macOS for the helper: the Job Object path, the `--grab-helper` entry,
   `DYLD_*` / `PATH` environment for finding libmpv. The owner can see a film tile with a real GPU: open the
   Timeline on a folder with a few films.
4. ponytail debts: `screenshot-raw` instead of the JPEG hop; macOS has no enforced memory cap for the helper
   (as RAW's); a dark first frame costs the 40 ms verdict wait; one idle pipe per child stays open until the next
   grab (7 file descriptors against 4 at the start).

## Handover

Nothing in progress. Next: push the branch, let CI run on all three OS (watch the grab and helper tests on
Windows and macOS: the child's environment, the job object, file names with `screenshot-to-file`, a file deleted
while mpv holds it), then review + break the helper (a film that hangs the child, 8K at the 4 GiB cap, kill -9
mid-part-frame).

## Re-review round (second "fix first")

| # | Fix | Commit |
|---|---|---|
| 1 | Windows clippy: the unix-only imports of `grab_helper.rs` are gated. `cargo clippy --target x86_64-pc-windows-msvc --all-targets -- -D warnings` is clean for `lucidra-core` and `lucidra-player`; `lucidra-media`, `-library` and `-app` cannot be cross-checked here (their C build scripts, turbojpeg / blake3 / sqlite, need a Windows C toolchain), so CI's Windows job is their check | `fix(player): the grab helper test imports only what its Windows build uses` |
| 2 | Flaky timeout test: it assumed the 1 ms reaches the handle; now it asserts the idle count does not grow, and a test pins the file-check timeout (0 / 20 failures, before and after) | `test(player): the timeout test no longer assumes...` |
| 3, 7 | Retire inside the hub: `Request::retire` kills the child before the turn passes, so a caller queued behind never gets it; a child the app stops is `Failure::Stopped` (the grab maps it to the non-final Cancelled; RAW keeps its Damaged); a cancel past the grace is `Cancelled`, not `Timeout`. Core tests with a scripted child fail without each | `fix(core,player): a retired child is killed...` |
| 4, 6 | One constant each for the 4 GiB and 30 s; only the child's own "no libmpv" turns thumbnails off, a failing spawn is a retriable Cancelled | `fix(player): only a helper that reports no libmpv...` |
| 5 | Frame names use `random_u64` | `refactor(player): frame file names come from the shared random_u64` |
| 9 | The hub's `on_exit` hook removes the child's empty frame folder; the trim sweeps a killed one's | `fix(core,player,library): a helper that exits by itself removes its frame folder...` |
| 10 | The git-hash stamp is its own crate `lucidra-build-id` (users: lucidra-media, lucidra-player); `lucidra-core` has no build script (test) | `build: the git hash stamp moves...` |
| 8, 11 | perf.md, ADR 0018 and the spec label the 3 MB as the `grab_bench` process and give like-for-like CPU; ADR §6 corrected | this docs commit |

Measured again in one quiet session: in process 35.9 grabs/s and 332 % CPU, helpers 36.1 and 332 % (1080p); 8.3 and 316 % against 8.2 and 323 % (4K). The earlier -9 % was noise.
