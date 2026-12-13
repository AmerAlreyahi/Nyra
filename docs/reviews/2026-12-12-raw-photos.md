# Code review: camera RAW photos (`feat/raw-photos`)

- **Branch:** `feat/raw-photos` (`git diff 0318b81 HEAD`, commits `cb25751`, `1dc1d9c`, `9cb5ba5`, `fef8f84`)
- **Spec / ADR:** `docs/specs/raw-photos.md` (AC-RAW-1…8), `docs/decisions/0005-image-decoders.md`, `docs/decisions/0011-image-pipeline.md`
- **Verification run:** `cargo test -p lucidra-media ac_raw` (7/7 pass), `cargo test -p lucidra-app ac_raw` (4/4 pass including `viewer-raw-*` goldens and `associations`), `cargo tree -p rawler`, `cargo tree -i jxl-oxide -e features`, visual inspection of all 4 `viewer-raw-*.png` goldens, and `/usr/share/mime/globs2` check.

## Review

| Severity | file:line | finding | rule | evidence |
|---|---|---|---|---|
| **Blocker** | `crates/lucidra-media/src/image/raw.rs:29,56-65,169-205` | `DEVELOP_BYTES_PER_PX = 24` underestimates actual peak develop memory by ~40 %, and `raw::develop` keeps `raw` live while calling `intermediate.to_dynamic_image()` (`pixels.flatten()` + `ImageRgb16`) + `into_rgba8()`. On 24 MP, `develop_cost` reserves 576 MB (+ 48 MB file = 624 MB), allowing **two** 24 MP develops concurrently inside `DECODE_BUDGET` (1.5 GiB) for **~1.65 GB** actual peak; a 45–61 MP RAW passes `too_large()` (`61M × 24 = 1.46 GB ≤ 1.5 GiB`) yet peaks at **~1.55–2.2 GB**, blowing past `DECODE_BUDGET` and risking OOM on 8 GB machines. | AC-RAW-4, PLAN.md §2, ADR 0011 | `docs/perf.md` measured **826.9 MB** peak RSS for 24 MP (= 34.5 B/px). `rawler-0.8.0/src/imgop/develop.rs:105-120,168-285` clones `RawImage` (2 B/px → 4 B/px f32), allocates `Color2D<f32,3>` twice in `map_3ch_to_rgb` (24 B/px), then `to_dynamic_image()` clones `pixels.flatten()` (12 B/px) + `ImageRgb16` (6 B/px) while `raw` and `src.bytes` remain live. |
| **Blocker** | `crates/lucidra-media/src/image/raw.rs:75-85,169-177` | Dimension-bomb bypass via `crop_area`: `raw::header` reports `dummy.crop_area` as `Header::{width,height}`, and `raw::develop` checks `too_large(sw, sh)` against `header` rather than the uncropped sensor dimensions (`dummy.width, dummy.height`). A hostile DNG with `ImageWidth = 50_000, ImageLength = 50_000` and `DefaultCropSize = (100, 100)` reports `100 × 100`, bypasses `too_large()`, and allocates gigabytes in `dec.raw_image(..., false)` before `CropDefault` runs. | AC-RAW-4, SEC-08 | `raw.rs:75-78` prefers `dummy.crop_area`; `raw.rs:170-177` derives `(sw, sh)` from `header` and calls `dec.raw_image(&raw_src, &params, false)` without checking `dummy.width × dummy.height`. |
| **Blocker** | `crates/lucidra-media/src/image/raw.rs:113-143` | `raw::preview` decodes the embedded JPEG (`dec.preview_image` / `full_image` / `thumbnail_image`) *before* checking `bytes > budget::DECODE_BUDGET` or reserving `src.need(bytes)`. A hostile RAW with a large compressed JPEG preview bomb (or 5 concurrent ±2 neighbours) allocates decoded pixel buffers unbounded by `budget::MEMORY` before `src.need` executes. | AC-RAW-4, ADR 0011 §9 | `raw.rs:113-129` calls `dec.preview_image` -> `rawler` `dynamic_image_from_ifd` -> full `DynamicImage` decode; `raw.rs:140-143` checks `DECODE_BUDGET` and calls `src.need(bytes)` only afterward. |
| **Should-fix** | `crates/lucidra-app/src/viewer.rs:144-153,769-771,880-922` | Navigating away from a preview-less RAW while its direct full develop (AC-RAW-3) is in flight does not cancel it: `submit_open` stores its ticket in `slot.ticket` (not `slot.full_ticket`), and when the image becomes a `-1` neighbour, `want()` calls `slot.leave_full()` (not `slot.cancel()`), which only cancels `slot.full_ticket`. The ~586 ms / ~827 MB develop continues uncancelled and can deliver `Stage::Full` to a neighbour slot. | AC-RAW-2, AC-RAW-5, AGENTS.md perf | `viewer.rs:145` cancels only `self.full_ticket.take()`; `viewer.rs:769-771` calls `leave_full()` for non-current window slots; `viewer.rs:891-911` runs direct full develop inside `submit_open` (`slot.ticket`). |
| **Should-fix** | `deny.toml:48-50` | `"LGPL-2.1-only"` was added to the global `[licenses] allow` list instead of a narrow `[[licenses.exceptions]]` scoped to `rawler`. Any future transitive crate with `LGPL-2.1-only` would pass without review. (LGPL-2.1-only itself is confirmed GPL-3.0-or-later compatible via LGPL-2.1 §3, and all 37 other newly added crates in `Cargo.lock` are permissive MIT/Apache-2.0/BSD/Zlib/0BSD/Unlicense with no network crates.) | AGENTS.md rule 9, brief #2 | `deny.toml:50` lists `"LGPL-2.1-only"` in `[licenses].allow`. |
| **Should-fix** | `crates/lucidra-media/Cargo.toml:422-424` | Comment inaccurately claims `` `default-features = false` (no rayon pool, no sample/cli features) ``. `rawler 0.8.0` unconditionally depends on `rayon = "1"` and `jxl-oxide = "0.12.2"` (default features, which re-enables `jxl-oxide/rayon`, contrary to ADR 0011 §2 & §8). On the first full RAW develop, `rawler` initializes rayon's global thread pool (up to all logical cores, persisting until exit). | AGENTS.md rule 9, ADR 0011 §2/§8 | `cargo tree -p rawler` shows `rayon v1.12.0` and `rayon-core v1.13.0`; `cargo tree -i jxl-oxide -e features` shows `rawler v0.8.0` enabling `jxl-oxide feature "default"` → `jxl-oxide feature "rayon"`. |
| **Minor** | `crates/lucidra-media/src/image/raw.rs:233-248` | EXIF strings (`camera`, `lens`) have no length cap, and `lens` only calls `.trim()` (does not strip NUL bytes as `format_camera` does). A hostile RAW with a multi-megabyte ASCII `LensModel`/`Model` tag passes the full string to UI text layout. | AC-RAW-4, AC-RAW-6 | `raw.rs:240-248` clones `lens_name` / `lens_model` unbounded; `meta.rs:128-145` also has no max length. |
| **Minor** | `crates/lucidra-media/src/image/thumb.rs:50`, `crates/lucidra-media/src/image/probe.rs:71` | `probe::probe` returns `Some(Probe { format: Format::Raw, .. })`, so the library indexes RAW files and `thumb::make` calls `decode::screen(src, header, (320, 320))`. For preview-less RAWs (or previews < 640 px), that triggers a full ~827 MB Bayer develop just to build a 320 px grid thumbnail, even though RAW library thumbnails are out of scope in `docs/specs/raw-photos.md`. | docs/specs/raw-photos.md Out of scope, PLAN.md §2 | `thumb.rs:50` calls `decode::screen`; `decode.rs:321-324` falls back to `raw::develop` when `raw::preview` returns `None`. |
| **Minor** | `crates/lucidra-media/src/image/format.rs:165-172`, `crates/lucidra-media/src/image/raw.rs:70,111,209` | Two unmarked simplifications: (1) a DNG renamed `.tif` is detected as `Format::Tiff` and fails cleanly in `image`'s TIFF decoder instead of sniffing TIFF tag `0xC612` (`DNGVersion`); (2) opening a RAW calls `open_decoder(src)` three times (`header`, `meta`, `preview`), re-parsing the container each time. Both are fine for v0.1 if marked with `// ponytail:`. | ENG-11, AGENTS.md ponytail | `grep -rn "ponytail:"` shows no marker in `raw.rs` or `format.rs`. |

### What checked out cleanly

- **UI thread & cancellation (preview-bearing RAW):** All RAW I/O and decoding runs on `Pool` (`lucidra-decode-N`); `Stage::Screen` (embedded preview) stays on screen during zoom full develop with no spinner; `Stage::Full` is dropped by `Slot::leave_full()` when navigating away; `Pool::work` catches `rawler` panics via `catch_unwind` -> `Error::Crashed`.
- **Lazy init (AC-RAW-7):** `rawler`'s `RawLoader` is `lazy_static!` inside `rawler::get_decoder`, untouched until a `Format::Raw` file opens. Library indexing skips `rawler` (`probe.rs`). Cold start (`26.0 → 22.4 ms`, tiny-skia) and idle RAM (`28.0 → 27.9 MB`) are unchanged.
- **Paths & RTL:** `RawSource::new_from_shared_vec` never passes file paths to `rawler`; `decode::read` uses `&Path` directly; `Format::of_path` inspects only the ASCII extension. All 4 goldens (`viewer-raw-{daylight,sapphire}-{ltr,rtl}@1x.png`) render cleanly with `Lens` / `العدسة` aligned and unclipped.
- **Installers (AC-RAW-8):** All 10 extensions (`.cr2`, `.cr3`, `.nef`, `.arw`, `.dng`, `.raf`, `.orf`, `.rw2`, `.pef`, `.srw`) are registered accurately in `packaging/windows/lucidra.iss`, `packaging/msix/AppxManifest.xml`, and `packaging/linux/lucidra.desktop`, and all MIME types match `/usr/share/mime/globs2`.
- **Commit hygiene & tests:** 4 focused conventional commits, no unrelated changes, and all 11 `ac_raw_*` tests pass locally.

## Verdict

**fix first**

### Blockers (must fix before merge)

1. **Bound and reduce RAW full-develop memory (`crates/lucidra-media/src/image/raw.rs`):** Drop `raw` before converting `intermediate`, convert `Intermediate` directly to `Rgba8` (eliminating `pixels.flatten()` + `ImageRgb16` + `into_rgba8()`), and raise `DEVELOP_BYTES_PER_PX` to match the measured peak (~34–36 B/px) so `budget::MEMORY` serializes 24 MP+ develops and prevents 45–64 MP RAWs from exceeding `DECODE_BUDGET`.
2. **Close the `crop_area` dimension-bomb bypass (`crates/lucidra-media/src/image/raw.rs`):** Check `too_large(dummy.width, dummy.height)` against the uncropped sensor dimensions before calling `dec.raw_image(..., false)` (and add a regression test with a huge sensor + small `DefaultCropSize`).
3. **Bound embedded preview decode against `budget::MEMORY` (`crates/lucidra-media/src/image/raw.rs`):** Check/reserve preview memory *before* decoding the embedded JPEG in `raw::preview` (rather than after `dec.preview_image` has already allocated the full `DynamicImage`).

### Should-fix

4. **Cancel in-flight direct full develop on navigate (`crates/lucidra-app/src/viewer.rs`):** Cancel a preview-less RAW's in-flight `slot.ticket` (or run its direct develop on `slot.full_ticket`) when `leave_full()` runs as it moves from current to neighbour.
5. **Scope `LGPL-2.1-only` to `rawler` in `deny.toml`:** Move `"LGPL-2.1-only"` from global `[licenses].allow` to a `[[licenses.exceptions]]` entry for `rawler` only.
6. **Fix the `rawler` / `rayon` comment and note (`crates/lucidra-media/Cargo.toml`):** Remove the false `(no rayon pool)` claim, document that `rawler 0.8` unconditionally brings `rayon` (and unifies `jxl-oxide/rayon`), and note the global rayon pool behaviour after first full RAW develop.

## Fixes

| Finding | Commit | Test |
|---|---|---|
| Blocker 1: bound & reduce RAW full-develop memory (`DEVELOP_BYTES_PER_PX = 36`, drop `raw`, direct `Intermediate` → RGBA8) | `15c407a` | `lucidra_media::image::raw::tests::review_1_develop_cost_serialises_24mp_develops` (+ 24 MP peak RSS `826.9 → 780.9 MB`, full develop `586.2 → 325.9 ms` in `docs/perf.md`) |
| Blocker 2: close `crop_area` dimension-bomb bypass (check uncropped `WellKnownIFD::Raw` / `dummy` sensor size before allocating) | `15c407a` | `lucidra_media::image::raw::tests::review_2_crop_area_bomb_is_refused_before_allocating` |
| Blocker 3: check declared preview size and reserve `budget::MEMORY` before decoding embedded JPEG | `15c407a` | `lucidra_media::image::raw::tests::review_3_oversized_embedded_preview_is_refused_before_decoding` |
| Should-fix 4: cancel in-flight preview-less RAW direct develop when navigating away | `c37e311` | `lucidra_app::viewer::tests::review_4_navigating_away_cancels_in_flight_previewless_raw_develop` |
| Should-fix 5: scope `LGPL-2.1-only` to `rawler` via `[[licenses.exceptions]]` in `deny.toml` | `ff270e3` | verified in `deny.toml` (CI `deny` job) |
| Should-fix 6: correct `rawler` / `rayon` comment in `Cargo.toml` and lazily cap global rayon pool to ≤ 4 threads | `15c407a` | verified in `crates/lucidra-media/Cargo.toml` and `raw::cap_rayon_pool()` |
| Minor: cap EXIF camera/lens strings to 128 chars and strip NULs | `0615e8e` | `lucidra_media::image::raw::tests::review_minor_exif_camera_and_lens_are_capped_and_nul_stripped` |
| Minor: library thumbnails never full-develop RAW (embedded preview only, `// ponytail:` marked) | `0615e8e` | `lucidra_media::image::thumb::tests::review_minor_thumb_never_full_develops_previewless_raw` |
| Minor: add `// ponytail:` markers to `.tif`-named DNG detection and triple `open_decoder` | `0615e8e`, `15c407a` | `git grep "ponytail:" crates/lucidra-media/src/image/{format,raw,thumb}.rs` |

## Round 2

Re-review and non-process-fatal break findings (items 7–10; break items 1–6 deferred pending owner decision between helper process and pre-validation). Integration branch `claude/sleepy-cannon-e4uhiu` merged in `2836ad0` (both `docs/perf.md` sections kept, `viewer_motion.rs` `Meta` updated in `ea0af5f`).

| Finding | Commit | Test |
|---|---|---|
| Re-review HIGH: ≥ 45 MP develop refusal (`DEVELOP_BYTES_PER_PX = 36` blocked > 44.7 MP) — 2×2 Bayer superpixel half-size develop when wider than `MAX_SIDE` or over full-develop budget (12 B/px; accepts 45 MP, 61 MP, 100 MP, still refuses 144 MP+ bombs) | `780613c`, `ea0af5f` | `lucidra_media::image::raw::tests::rereview_high_45mp_and_61mp_use_half_size_develop_and_stay_in_budget` |
| Re-review MED: DNG crop mismatch — match `rawler`'s `dng.rs` (`DefaultCropOrigin` + `DefaultCropSize` on raw IFD, else `ActiveArea`, else full sensor) | `780613c` | `lucidra_media::image::raw::tests::rereview_med_dng_crop_matches_rawler_origin_plus_size_or_active_area` |
| Re-review MED: merge `claude/sleepy-cannon-e4uhiu` and regenerate 4 `viewer-raw-*` goldens (borderless chrome, visually verified Daylight + Sapphire × LTR + RTL) | `2836ad0`, `c7530c1`, `ea0af5f` | `lucidra_app` `tests/viewer.rs::ac_raw_1_viewer_raw` |
| Re-review LOW: skip RAW files in `thumb::fit` (`Error::Unsupported("raw")`, `// ponytail:` marked; RAW library thumbnails out of scope for v0.1) | `fb6456a` | `lucidra_media::image::thumb::tests::rereview_low_thumb_skips_raw_files` |
| Re-review LOW: `// ponytail:` marker on non-DNG preview size header estimate in `raw::preview` | `780613c` | `raw.rs` comment + `ac_raw_1_opens_embedded_preview_with_exif_orientation` |
| Re-review LOW: `leave_full` must not cancel non-RAW opens whose header has not arrived yet (`Slot::open_is_raw` from `Format::of_path`) | `a648eb0` | `lucidra_app::viewer::tests::rereview_low_leave_full_does_not_cancel_non_raw_without_header` |
| Re-review LOW: call `cap_rayon_pool()` before preview decode too (JXL-compressed DNG previews) | `780613c` | `raw::preview_inner` calls `cap_rayon_pool()` |
| Re-review NIT: remove duplicated doc comment in `raw.rs` | `780613c` | `raw.rs:declared_preview_size` |
| Break MED 7 (`brk_08`): cross-check DNG preview JPEG SOF dimensions against IFD size before reserving/decoding | `780613c` | `lucidra_media::image::raw::tests::brk_08_preview_jpeg_sof_mismatch_refused_before_decoding` |
| Break LOW 8 (`brk_03`): catch `rawler` panics in `raw.rs` and map to `Error::Damaged` (friendly damaged error text instead of `Error::Crashed`) | `780613c` | `lucidra_media::image::raw::tests::brk_03_rawler_panic_maps_to_damaged` |
| Break LOW 9 (`brk_10`): sniff DNG by TIFF IFD0 `DNGVersion` (`0xC612`) tag regardless of extension (`.jpg`, `.png`, `.tif`, no extension) | `f89f11d` | `lucidra_media::image::format::tests::brk_10_dng_sniffed_by_content_regardless_of_extension` |
| Break LOW 10 (`brk_09`): reject `rawler`'s `"!!!INVALID UTF8!!!"` / U+FFFD placeholders as `None` and strip Unicode bidi control chars (`U+202A–202E`, `U+2066–2069`, `U+200E–200F`, `U+061C`) | `320e545` | `lucidra_media::image::meta::tests::brk_09_exif_strips_bidi_and_drops_invalid_utf8` |

Gate (`CARGO_TARGET_DIR=<worktree>/target-ag`): `cargo fmt --all --check` **PASS**, `cargo clippy --workspace --all-targets -- -D warnings` **PASS**, `cargo test --workspace` **PASS** (0 failures).

## Round 3

Review of `7a07f27..c2bfe49` (`BRIEF-RAW-FINDINGS-3.md`, 16 findings) plus the owner decisions on item 5
(RAW library thumbnails ARE wanted in v0.1.0, through the helper, smallest covering preview, never
delaying the viewer) and "RAW crash safety" (the helper stays). `claude/sleepy-cannon-e4uhiu` (`f1a31ac`) merged
in `0048a9b`; the four `viewer-raw-*` goldens regenerated and looked at (`7822a24`). One logical change per
commit from here (finding 15); the review's item order was not followed where a split first made later
edits smaller (13 before 4/7/9/10/11).

| # | Finding | Commit | Test |
|---|---|---|---|
| 1 | Windows did not compile (`HANDLE` is `isize`, `Win32_Security` missing) | `78d3cf2` | `cargo check --target x86_64-pc-windows-msvc -p lucidra-media --no-default-features` failed with `unresolved import CreateJobObjectW` before, passes after (the target is installed; `lucidra-app` cannot be checked from Linux: `blake3`/`sqlite`/`turbojpeg` need an MSVC C toolchain, so CI's Windows job is the proof for the app) |
| 2 | Crash inputs did not reproduce; corpus test skipped silently | commit "feat(media): two RAW helpers ..." (`dbbe1e3`) | `tests/raw_helper_crash.rs`: fixtures in `tests/fixtures/raw-crash/` (4 real crash inputs + 1 refused); each asserts the pid changed and `Damaged`; `fixtures_are_the_recipes_output` fails when a fixture is missing or stale. See "What the crash inputs really do" below |
| 3 | Half-size develop: hand-rolled superpixel ignored the odd active-area origin | `9f62d54` | `raw::tests::round3_3_half_develop_odd_active_area_origin_keeps_channels_and_black_levels` (fails with the old code: channel 0 `0.163` vs `0.671`); now uses `rawler`'s `Superpixel3Channel` |
| 4 | One global lock; cancel killed the helper; no Cancel frame | `dbbe1e3` | `raw_helper_queue.rs`: `round3_4_cancel_frame_stops_the_request_and_keeps_the_helper_warm`, `..._the_current_image_goes_before_waiting_neighbours`, `..._a_request_cancelled_while_queued_never_reaches_the_helper`, `..._a_hanging_thumbnail_does_not_delay_the_current_image`; numbers in `docs/perf.md` |
| 5 | RAW library thumbnails: owner says wanted | `3ff0b62` (smallest covering preview), `dbbe1e3` (own helper) | `thumb::tests::ac_raw_9_thumb_uses_the_embedded_preview_and_never_develops` (was `rereview_low_thumb_skips_raw_files`); spec AC-RAW-9 |
| 6 | Transport measured on Python; "+60 %" unexplained | `f996b2d` (docs), corrected in the re-review table below | `raw_helper_perf.rs` (ignored). Measured together, warm vs warm, the develop is +17 % to +28 % (429.6 → 503.2 ms, then 470.9 → 600.8 ms; load average 19-24). The first explanation ("cold against warm") was wrong: 325.9 ms was also n = 5 with a warm-up, from another session. Pipe is 1.5× (not 3×) dearer than the temp file; kept |
| 7 | macOS memory cap leak; no parent-death watch; no request deadline | `dbbe1e3` | `raw_helper_queue::round3_7_an_orphaned_helper_exits_by_itself` (fails with the watchdog off); `ponytail:` for macOS RLIMIT_DATA; 30 s self-deadline in the watchdog |
| 8 | Predictable temp name, `File::create` follows symlinks | `a31dd77` | `raw_helper::tests::round3_8_helper_refuses_a_planted_symlink_and_never_touches_its_target` (fails without `O_NOFOLLOW`), `..._temp_file_is_private_unpredictable_and_removed_on_drop` |
| 9 | Env hooks honoured in release; full env inherited | `dbbe1e3` | `raw_helper::round3_9_the_helper_does_not_inherit_the_parents_environment`; hooks only with the `testing` feature |
| 10 | `PDEATHSIG` fires on the spawning thread; no version handshake | `dbbe1e3` | `PDEATHSIG` removed (it killed a healthy helper in the priority test when the spawning thread ended); `raw_helper::round3_10_a_helper_of_another_build_is_refused` |
| 11 | `shutdown()` waited for a running request | `dbbe1e3` | `raw_helper_queue::round3_11_shutdown_does_not_wait_for_a_running_request` |
| 12 | Extra stat+open+read per non-RAW open/thumbnail | `3ff0b62` | RAW decided by extension; `sniff_file` deleted; existing viewer/thumb/format tests (`brk_10`, helper tests with `.dng` renamed) still pass; saving in `docs/perf.md` |
| 13 | `raw_helper.rs` (996 lines) and `raw.rs` tests inline | `3bb7993` | pure move: `raw_helper/{mod,client,server,guard,codec}.rs`, `raw/tests.rs`; same 85 lib tests |
| 14 | Untested crop branches; rayon cap before preview | `766bba7` | `raw::tests::round3_14_dng_crop_origin_and_size_and_active_area_set_the_shown_size`, `..._cap_rayon_pool_runs_before_the_first_preview` (fails without the cap: 20 default threads) |
| 15 | Commits bundled several changes | this round | one change per commit, except `dbbe1e3`, whose items 4/7/9/10/11 all rewrite `client.rs`/`server.rs`/`guard.rs` together |
| 16 | Docs | `f996b2d` | ADR 0005 points to 0017; ADR 0017 rewritten to what ships; spec AC-RAW-9/10 and out-of-scope list; `docs/perf.md` |

### What the crash inputs really do

Built from the breaker's recipes and checked against `rawler` 0.8 in this tree (debug build, helper
run for each; `raw_helper_crash.rs`):

- `brk04` IFD self-loop: open and develop both hit the timeout; the helper is killed.
- `brk14` entry-count bomb: the allocation aborts the helper at once.
- `brk17` SamplesPerPixel 16387 on the preview IFD: opening kills the helper (the develop does not touch it).
- `brk05` tile bomb: the old generator (a hand-made file) was refused by `rawler` as "no CFAPattern". Rebuilt by renaming the strip tags of a valid DNG's raw IFD to the tile tags with 300 000 x 300 000: the preview opens, the **develop kills the helper**.
- `brk06` tile bomb on the preview IFD: `rawler` ignores tile tags on a JPEG preview IFD, nothing crashes. Not committed (it is not a crash input).
- `brk15` RW2 borders outside the sensor: a proper Panasonic RW2 (make/model, strip offset, borders 8/8/200/8 on a 64 x 2 sensor) is refused by Lucidra's own header checks ("corrupt RAW data") before `rawler`'s decode; committed as a *refused* fixture (the helper is asserted to stay alive). The release-mode wrap in `rawler` could not be reproduced in a debug build; if it matters, CI's release run is the place.

### Round 3, re-review ("fix first"): fixes

Twelve more findings from the re-review of the round-3 work. One change per commit; the first column is
the re-review's item number.

| # | Finding | Commit | Test (fails without the fix unless noted) |
|---|---|---|---|
| 1 | High: Windows clippy failed (`chunks_exact(2)` in `codec.rs`) | `52a097a` | `cargo clippy --target x86_64-pc-windows-msvc -p lucidra-media --no-default-features -- -D warnings`: failed on `chunks_exact_to_as_chunks`, passes |
| 2 | A JPEG named `.nef`/`.dng`/`.cr2` showed "damaged" | `466a6c0` | `raw_helper::rereview_2_a_jpeg_with_a_raw_extension_decodes_normally` (open, full and thumbnail, three extensions) |
| 3 | Cancelling a running develop made the next image wait ~466 ms | `70ecf28` | `raw_helper_queue::rereview_3_cancelling_a_develop_kills_the_helper_at_once`; next image 337.0 → 104.7 ms (`bench_next_image_after_cancelling_a_develop`). The helper announces its develop (`STATUS_DEVELOPING`); a cancel past that point kills it. Cancel of queued/preview requests stays graceful. Wrong `ponytail:` comment fixed |
| 4 | Two helpers kept ~47 MB RSS each forever (PLAN §2 idle ≤ 80 MB) | `302f569` | `raw_helper_idle::rereview_4_an_idle_helper_exits_and_the_next_raw_starts_a_new_one` (also 12 requests landing at the exit moment, none "damaged"), `raw_helper_queue::rereview_9_an_idle_orphan_leaves_by_the_idle_exit`; RSS 46/45 MB, 0 helpers after 32 s, first open after exit 79.9 ms (`b63500a`, `bench_idle_rss_and_respawn`). ADR 0017's "~6 MB" corrected |
| 5 | A temp file for every request; an unwritable or planted dir broke RAW; I/O failure cached as final | `bd0dc69` | `raw_helper::rereview_5_an_unusable_temp_dir_falls_back_to_the_pipe` (missing dir and planted symlink), `thumbs::rereview_5_an_io_failure_is_not_a_final_none`. Thumbnails never make a file; big payloads without one take the pipe (`MAX_FRAME` raised to 257 MiB) |
| 6 | `round3_12` passed without the fix | `14afc34` | `raw_helper::rereview_6_the_extension_decides_without_an_extra_read_of_the_file` counts `decode::SOURCE_OPENS` (jpg thumb 1, jpg open 1, dng open/thumb/full 0, disguised dng 1; with a sniff re-added it reads `[1, 2, 1, 0, 1, 2]`). Saving: 1.0 µs per photo warm (`docs/perf.md`) |
| 7 | perf.md: "+60 %" explanation contradicted the n = 5 row; old Python rows | docs commit of this round | the explanation is corrected, the Python transport row and the +60.5 % row are struck through and marked superseded; the in-process 326 vs 430-471 ms spread is explained by load |
| 8 | Temp files leaked when the app was killed mid-request | `35f7aaa` | `raw_helper_sweep::rereview_8_files_of_a_dead_pid_and_old_files_are_swept_at_helper_start` (the pid leads the name; also swept: older than ten minutes; kept: a live owner's fresh file). The "zero leaked files even on SIGKILL" line is gone |
| 9 | The watchdog woke every 200 ms forever | `cb6c48d` | `raw_helper_idle::rereview_9_an_idle_helper_does_not_wake_up` (10 context switches in 2 s with the poll, 0-2 without); `round3_7` now feeds the helper a request, so it still proves the watchdog |
| 10 | The hello had only the crate version | `1ff6ceb` | `raw_helper::tests::rereview_10_the_hello_carries_the_build_id_and_another_build_is_refused`; `build.rs` stamps the git hash |
| 11 | `WinJob::assign` failure was silent | `9dc14b1` | `tests::rereview_11_the_job_object_notice_is_written_once` (the notice itself only runs on Windows: CI); `ponytail:` marker |
| 12 | Commits bundled changes | all of the above | one change per commit; the idle-exit fix (`302f569`) was committed after the watchdog (`cb6c48d`) so each passes alone; the develop-cancel test's hook was folded into `70ecf28` |
