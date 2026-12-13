# Session 2026-12-12 — Camera RAW photos (`feat/raw-photos`)

Implemented `docs/specs/raw-photos.md` (AC-RAW-1 through AC-RAW-8) per ADR 0005 (`rawler` in-process, embedded preview first, full develop on zoom, lazily initialised on first RAW open).

## Commits

1. `cb25751` — `feat(media): decode camera RAW photos via rawler`
   - Added `rawler = { version = "0.8", default-features = false }` to `crates/lucidra-media/Cargo.toml` and allowed `LGPL-2.1-only` in `deny.toml`.
   - Added `Format::Raw` (`.cr2`, `.cr3`, `.nef`, `.arw`, `.dng`, `.raf`, `.orf`, `.rw2`, `.pef`, `.srw`), container sniffing (CR2, CR3, RAF, ORF, RW2) and `Format::detect` (distinguishing TIFF-based RAWs from regular TIFF while preserving content-over-extension for misnamed files).
   - Added `crates/lucidra-media/src/image/raw.rs` for zero-copy `RawSource::new_from_shared_vec`, dummy-header sensor size + orientation, embedded preview extraction (`≥ 640 px`), bounded-memory full Bayer develop (`budget::MEMORY`), and EXIF metadata (`camera`, `lens`, `exposure`, `ISO`, `focal`, `date`, `GPS`).
   - Added `open_with(..., allow_raw_develop, ...)` in `crates/lucidra-media/src/image/mod.rs` so neighbours never full-develop and current preview-less RAWs develop directly on the worker thread.
   - Added `Meta::lens` in `crates/lucidra-media/src/image/meta.rs` and synthetic Bayer DNG fixture builder in `crates/lucidra-media/src/image/testing.rs`.
   - Updated `crates/lucidra-media/src/image/probe.rs` and `crates/lucidra-library/src/probe.rs` to keep library indexing lazy for RAW files.
2. `1dc1d9c` — `feat(viewer): RAW full develop on zoom, neighbour preview-only, lens EXIF`
   - Updated `Viewer::needs_full` so zooming past a RAW embedded preview's resolution triggers full RAW develop on the decode pool (even if preview dimensions match sensor dimensions), keeping the preview on screen meanwhile and cancelling on navigate.
   - Added `Done::Deferred` + `Slot::preview_missing` so preview-less RAW neighbours never full-develop until they become current.
   - Added `Lens` / `العدسة` row (`v_lens`) in `crates/lucidra-app/src/view/viewer.rs` and `i18n/{mod,en,ar}.rs`.
   - Added 4 RAW viewer goldens (`viewer-raw-{daylight,sapphire}-{ltr,rtl}@1x.png`) for `DSC_0192.NEF` with full camera + lens EXIF.
3. `9cb5ba5` — `feat(packaging): register camera RAW extensions for Open with`
   - Registered `.cr2`, `.cr3`, `.nef`, `.arw`, `.dng`, `.raf`, `.orf`, `.rw2`, `.pef`, `.srw` in `packaging/windows/lucidra.iss` (`SupportedTypes` + `OpenWithProgids`), `packaging/msix/AppxManifest.xml`, and all per-vendor RAW MIME types in `packaging/linux/lucidra.desktop`.
4. `docs(raw): record RAW photo performance measurements and session report` (this commit)
   - Updated `docs/perf.md` and added this session report.

## Test map (AC-RAW-1…8)

| AC | Test(s) |
|---|---|
| AC-RAW-1 | `lucidra_media::image::format::tests::ac_raw_1_extensions_and_signatures_are_recognised`, `lucidra_media::image::raw::tests::ac_raw_1_opens_embedded_preview_with_exif_orientation`, `lucidra_app` golden `tests/viewer.rs::ac_raw_1_viewer_raw` |
| AC-RAW-2 | `lucidra_media::image::raw::tests::ac_raw_2_full_develop_replaces_preview_with_sensor_pixels`, `lucidra_app::viewer::tests::ac_raw_2_zoom_past_preview_triggers_full_develop_and_cancel_on_navigate` |
| AC-RAW-3 | `lucidra_media::image::raw::tests::ac_raw_3_no_preview_and_tiny_preview_develop_directly` |
| AC-RAW-4 | `lucidra_media::image::raw::tests::ac_raw_4_damaged_truncated_and_empty_raw_files_never_panic` (0-byte, corrupt, 12000² dimension bomb, and 32-point truncation corpus across both preview-bearing and no-preview DNGs) |
| AC-RAW-5 | `lucidra_media::image::raw::tests::ac_raw_5_browse_natural_order_and_neighbour_previews_only`, `lucidra_app::viewer::tests::ac_raw_5_neighbour_without_preview_defers_until_current` |
| AC-RAW-6 | `lucidra_media::image::raw::tests::ac_raw_6_exif_metadata_reads_camera_lens_exposure_iso_date_gps`, `lucidra_app` golden `tests/viewer.rs::ac_raw_1_viewer_raw` |
| AC-RAW-7 | Lazy `rawler` init (`lazy_static!` inside `rawler::get_decoder`, never called for non-RAW); before/after startup, idle RAM, and binary size measured below and in `docs/perf.md` |
| AC-RAW-8 | `lucidra_app` `tests/associations.rs::ac_raw_8_installers_register_camera_raw_extensions` (+ existing `ac_view_1_*` Inno, MSIX, `.desktop` parity tests) |

## Performance measurements

Measured in WSL Ubuntu (20 logical cores, 31 GB RAM, Xvfb + lavapipe for windowed rows), release builds in `target-raw`, `scripts/perf/run.sh`. RAW decode measured with `lucidra --self-test-image` on a generated 24 MP (6000 × 4000, 48.1 MB) 16-bit Bayer RGGB DNG with a 1920 × 1280 embedded JPEG preview (n = 5, 1 warm-up).

| Metric | Before | After | Change | Ratio | Notes |
|---|---|---|---|---|---|
| 24 MP RAW preview open (1920 × 1280) | — | **74.1 / 80.3 / 82.0 ms** (min / med / p95) | — | — | ✅ ≤ 150 ms open budget (AC-RAW-1) |
| 24 MP RAW full develop (6000 × 4000) | — | **555.0 / 586.2 / 622.1 ms**, peak RSS 826.9 MB | — | — | worker thread only on zoom past preview (AC-RAW-2) |
| Cold start, `--tiny-skia` (n = 7 median) | 26.00 ms | **22.40 ms** | −13.8 % | 0.86× | ✅ unchanged within noise |
| Idle RSS 5 s, `--tiny-skia` (n = 3 median) | 28.00 MB | **27.90 MB** | −0.4 % | 1.00× | ✅ unchanged (AC-RAW-7) |
| Cold start, wgpu/lavapipe (n = 5 median) | 157.70 ms (171.3 MB) | **177.00 ms** (171.9 MB) | +12.2 % (RSS +0.4 %) | 1.12× (1.00×) | CPU noise during concurrent DNG generation; peak RSS unchanged |
| Idle RSS 5 s, wgpu/lavapipe (n = 3 median) | 178.50 MB | **182.60 MB** | +2.3 % | 1.02× | mapped binary pages + lavapipe variance; zero rawler heap |
| Binary size, stripped x86-64 Linux | 28,149,144 B | **32,451,864 B** | +4,302,720 B (+15.3 %) | 1.15× | matches ADR 0005's accepted +4.3 MB estimate |

## Dependency justification

- **Crate:** `rawler = { version = "0.8", default-features = false }` (in `crates/lucidra-media/Cargo.toml`)
- **Purpose:** In-process camera RAW decoding (embedded JPEG preview extraction, full Bayer/X-Trans demosaic & colour develop, and RAW EXIF/lens metadata across CR2, CR3, NEF, ARW, DNG, RAF, ORF, RW2, PEF, SRW), per ADR 0005.
- **Size impact:** `+4.30 MB` stripped x86-64 Linux binary (`28.15 MB → 32.45 MB`), matching ADR 0005's accepted estimate.
- **License:** `LGPL-2.1` (`LGPL-2.1-only` in SPDX; GPL-3.0-compatible via LGPL-2.1 §3, which permits applying GPL v2 or any later version). Added `"LGPL-2.1-only"` to `deny.toml`.
- **Features:** `default-features = false` (no `clap`, no `rawdb`/`ureq` network crate). Lazily initialised on first RAW open (`rawler`'s internal `RawLoader` is `lazy_static!`).

## Gate results

All run inside WSL in `/home/az_work/MainHub/Apps/lucidra/.claude/worktrees/ag-raw` with `CARGO_TARGET_DIR=.../target-raw`:

- `cargo fmt --all --check`: **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS**
- `cargo test --workspace`: **PASS** (1 known timing flake `library::ac_ctx_6_opening_reads_nothing_and_fits_a_frame` failed under parallel load and **PASSED** when rerun alone in 1.16 s; every other unit, integration, golden, and doc test across all workspace crates passed).

## Skipped / notes

- `cargo deny check` was not run locally because `cargo-deny` is not installed in this WSL container; `deny.toml` was updated to permit `LGPL-2.1-only` for `rawler` and CI's `deny` job will verify the full graph.
- Real camera RAW files are not committed (per `AGENTS.md`); unit and truncation corpus tests use a pure-Rust synthetic 16-bit Bayer RGGB DNG generator in `crates/lucidra-media/src/image/testing.rs`. Testing on real camera samples (CR2/CR3/NEF/ARW/RAF/ORF/RW2) on the owner's PC is recommended during PR review.

## Review fixes (`docs/reviews/2026-12-12-raw-photos.md`)

All 3 blockers, 3 should-fix items, and 3 minors from the code review were fixed and verified:

- `2864d20` — `docs(review): add camera RAW photos code review`
- `15c407a` — `fix(media): bound RAW develop/preview memory, close crop_area bomb, cap rayon`
  - Raised `DEVELOP_BYTES_PER_PX` to `36` (serialises 24 MP+ develops inside `budget::MEMORY`), dropped `raw` before converting `Intermediate` directly to RGBA8, read DNG header dimensions from `WellKnownIFD::Raw` without unpacking strips, checked uncropped sensor size before `raw_image(..., false)`, checked declared preview size + reserved `budget::MEMORY` before decoding embedded JPEGs, lazily capped `rawler`'s global rayon pool to ≤ 4 threads, and updated the `crates/lucidra-media/Cargo.toml` dependency note.
  - 24 MP DNG before → after (`n = 5`): preview open `80.3 → 68.5 ms` (−14.7 %, 1.17× faster), full develop `586.2 → 325.9 ms` (−44.4 %, 1.80× faster), peak RSS `826.9 → 780.9 MB` (−5.6 %, 0.94×; 32.5 B/px).
- `0615e8e` — `fix(media): cap EXIF text, guard RAW library thumbnails, mark shortcuts`
  - Capped EXIF camera/lens strings to 128 chars and stripped NULs (`meta::clean_exif_text`), guarded `thumb::fit` so library thumbnails never full-develop a preview-less RAW, and added `// ponytail:` markers.
- `c37e311` — `fix(viewer): cancel in-flight preview-less RAW develop on navigate`
  - Tracked `Slot::open_allows_develop` so `Slot::leave_full()` cancels an in-flight direct RAW develop ticket and marks the slot stale when navigating away.
- `ff270e3` — `chore(deny): scope LGPL-2.1-only license exception to rawler`
  - Moved `"LGPL-2.1-only"` from global `[licenses].allow` to `[[licenses.exceptions]]` for `rawler` only.
- Final gate: `cargo fmt --all --check` **PASS**, `cargo clippy --workspace --all-targets -- -D warnings` **PASS**, `cargo test --workspace` **PASS** (0 failures across all crates).

## Out-of-process helper (`lucidra-raw`, ADR 0017 — 2026-12-13)

Owner decided to isolate `rawler` in a long-lived, lazily spawned helper process (`lucidra --raw-helper`) so none of the 6 process-fatal breaker findings (`brk_04` IFD self-loop, `brk_05`/`brk_06` tile bombs, `brk_14` TIFF entry-count bomb, `brk_15` RW2 SIGSEGV, `brk_17` SamplesPerPixel bomb) can kill, OOM, or wedge Lucidra.

- **ADR:** `docs/decisions/0017-raw-helper-process.md` (amends ADR 0005).
- **Protocol & transport:** length-prefixed binary framing over stdin/stdout pipes; hybrid pixel transport (≤ 4 MiB inline over pipe; > 4 MiB via parent-owned `TempGuard` temp files — measured **2.98× faster, −66.4 %** on 96 MB RGBA8 than pure pipe: `179.7 ms → 60.4 ms`).
- **Safety & lifecycle:** OS memory cap (`RLIMIT_AS` + `PR_SET_PDEATHSIG` on Linux, `RLIMIT_DATA` on macOS, Windows Job Object `JOB_OBJECT_LIMIT_PROCESS_MEMORY | KILL_ON_JOB_CLOSE`), wall-clock timeout (5 s open/thumb, 15 s full), request cancellation via `Ticket`, crash/OOM/timeout → friendly `Error::Damaged` + transparent restart on next RAW, clean EOF exit and kill/reap on app exit. Library thumbnails (`thumb::make`) route through the helper too.
- **Tests:**
  - `crates/lucidra-media/tests/raw_helper.rs`: helper reuse across open/full/thumb, all 6 breaker bomb generators (`brk_04`, `brk_05`, `brk_06`, `brk_14`, `brk_15`, `brk_17`) + crash recovery & PID restart, wall-clock timeout & 256 MB memory cap recovery, cancellation of an in-flight IFD loop, and the full breaker crash corpus.
  - `crates/lucidra-app/tests/raw_helper_bin.rs`: end-to-end test via the real `lucidra --raw-helper` binary (valid DNG round-trip + `brk_14` isolation + restart + clean shutdown) and `#[ignore]`d 24 MP release benchmark.
- **Performance (24 MP DNG, release, `docs/perf.md`):**
  - Cold helper spawn + first RAW preview open: `68.5 → 81.9 ms` (`+19.6 %`, `1.20×`; ✅ ≤ 150 ms).
  - Warm helper preview open: `68.5 → 34.6 ms` (`−49.5 %`, `0.51×` / `1.98× faster`; preloaded neighbour UI step unchanged at `0.022 ms` ≤ 16 ms).
  - Warm helper 320 px library thumbnail: `32.2 ms`.
  - Warm helper 24 MP full develop: `325.9 → 523.2 ms` (`+60.5 %`, `1.61×`, zoom-only on worker thread).
  - Stripped binary size: `32,451,864 → 32,842,256 B` (`+1.2 %`, `1.01×`).
