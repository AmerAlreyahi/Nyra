# Spike B – images: results

Status: **in progress** — CPU decode measured in the cloud container; GPU tiles compile-checked
here, windowed runs pending CI and owner.

Legend: ✅ measured/verified · ⏳ pending CI · 👤 pending owner · ❌ failed / budget missed

## Summary

| Question | Status | Evidence |
|---|---|---|
| Every Phase 1 format decodes with a GPL-compatible crate | ✅ JPEG PNG WebP GIF APNG BMP TIFF QOI ICO AVIF JXL HEIC SVG CR3 | table below; licences in `docs/research/images-decoders.md` |
| 24 MP JPEG open → visible ≤ 150 ms (preview first) | ✅ with embedded preview · ⚠️ 170 ms with DCT-scaled decode · ❌ 200+ ms full decode — **on a contended 2.1 GHz cloud vCPU** | "24 MP JPEG" below; 👤 owner laptop numbers decide |
| Pure-Rust JPEG fast enough for full decode | ✅ zune-jpeg within 5–15 % of libjpeg-turbo | per-format table |
| Fast reduced-size JPEG decode | ✅ libjpeg-turbo (`turbojpeg`) 1/2–1/8 IDCT · ⚠️ `jpeg-decoder` slower · ❌ zune-jpeg has no scaled IDCT yet | "24 MP JPEG" |
| HEIC on all OSes | ✅ Linux (system libheif) · ⏳ macOS (Homebrew) · ⏳ Windows (vcpkg, best-effort CI step) | `docs/research/images-decoders.md` §HEIC |
| RAW (CR3) | ✅ embedded preview 145 ms; full develop 2.0 s / 0.8 GB | table |
| Tiled GPU viewer (512/1024 tiles, LOD pyramid, LRU VRAM budget) | ✅ compiles (iced 0.14 shader widget, wgpu 27) · ✅ CPU pyramid timed · ⏳ CI window run · 👤 smoothness on real GPUs | `src/bin/tiles.rs`, `MANUAL_TEST.md` |

## Machine and method (cloud container, 2026-12-06)

- **Cloud container, CPU only**: 4 vCPU Intel Xeon @ 2.1 GHz, 15 GB RAM, Ubuntu 24.04, rustc
  1.97, release build (`opt-level 3`, `codegen-units 4`, no LTO). **Shared with other
  agents compiling: load average 4–7 during runs**, so absolute times are pessimistic and noisy;
  read the *min* column and the *ratios*. A mid-range laptop core is expected to be ~1.5–2× faster
  single-threaded; that is an estimate, not a measurement.
- Fixtures from `scripts/fixtures.sh --huge --raw` (synthetic `testsrc2` + grain, see below), plus
  one CC0 Canon EOS R100 CR3 from raw.pixls.us.
- `imgbench run tests/fixtures/media/images --iters 7`: each (decoder, file) runs in a **fresh
  child process**; times = decode **to RGBA8 in memory** (what we upload), file already read
  (page cache warm). Peak RSS = OS high-water mark of that child (includes C libraries);
  heap = Rust allocator high-water mark. Raw JSON: `results/cloud-2026-12-06.json`.
- About the fixtures: `photo-24mp.*` has heavy grain (9.6 MB JPEG at q≈90, like a camera JPEG at
  high quality) — entropy-bound decoders are at their worst. `phone-12mp.*` has light grain and
  compresses ~15× better, so the same decoder is ~4× faster per pixel. Real photos fall in
  between; **re-run `imgbench run <your photo folder>` on real files** (`MANUAL_TEST.md`).

## 24 MP JPEG (6000×4000, 9.6 MB): open → preview → full

Screen fit box 2560×1440 (a 3:2 image fits as 2160×1440). Times are in-process (file read
~5 ms is extra), min of 7 runs, plus the process-level harness (`scripts/perf/run.sh -n 10`,
includes process start, page cache warm).

| Path | Output | decode ms (min / median) | process wall ms (median) | peak RSS MB | Meets ≤ 150 ms? |
|---|---|---|---|---|---|
| EXIF IFD1 thumbnail (`kamadak-exif` + zune) | 160×107 | 0.1 / 0.1 | 18.5 | 17 | ✅ (but tiny: a blurred placeholder) |
| libjpeg-turbo DCT 1/8 | 750×500 | 110 / 117 | — | 18 | ✅ (soft) |
| libjpeg-turbo DCT 1/2 + resize to fit | 2160×1440 | **170 / 173** | 225 | 69 | ⚠️ 13 % over here |
| `jpeg-decoder` DCT 1/2 + resize | 2160×1440 | 195 / 216 | — | 83 | ❌ |
| full libjpeg-turbo + resize | 2160×1440 | 248 / 284 | — | 154 | ❌ |
| full decode, libjpeg-turbo | 6000×4000 | 202 / 210 | 242 | 108 | ❌ |
| full decode, zune-jpeg (direct, RGBA out) | 6000×4000 | 211 / 237 | 251 | 109 | ❌ |
| full decode, `image::load_from_memory` + `into_rgba8` | 6000×4000 | 290 / 308 | — | 188 | ❌ |
| full decode, `jpeg-decoder` | 6000×4000 | 273 / 316 | — | 212 | ❌ |

What this means:

1. Entropy decoding dominates: even 1/8-scale IDCT still Huffman-decodes every coefficient, so
   scaled decode only saves ~45 %. On this noisy 9.6 MB file nothing but an embedded preview is
   under 150 ms **on this machine**.
2. The plan that meets the budget everywhere: **(a)** show the largest embedded preview at once
   (EXIF IFD1 thumbnail always; MPF/APP2 "large thumbnail" when the camera wrote one — most
   modern cameras embed ~1620–1920 px; not in our synthetic fixture), **(b)** in parallel a
   DCT-scaled decode to ≥ screen size (turbo 1/2 or 1/4), **(c)** full decode on another worker,
   then tile upload. (a) is ~6 ms; (b) should land ≈ 90–110 ms on a mid-range laptop (estimate
   from ~1.7× single-thread headroom; 👤 to be measured); (c) ≈ 110–130 ms there.
3. Decode straight to RGBA (zune `ColorSpace::RGBA` / turbo `PixelFormat::RGBA`): `image`'s
   RGB→RGBA conversion costs +35 % time and +75 % peak memory for a 24 MP image.
4. zune-jpeg vs libjpeg-turbo at full size: 4–15 % apart. zune-core 0.5.4 already defines
   `JpegScale`, but zune-jpeg 0.5.15 and 0.5.16-rc3 do not implement it yet (checked the source).

## Per-format decode (to RGBA8), min of 7, cloud container

| File | Size | Decoder | decode ms (min / median) | peak RSS MB |
|---|---|---|---|---|
| phone-12mp.jpg (4032×3024, light grain) | 0.6 MB | turbojpeg / zune-jpeg / image / jpeg-decoder | 42 / 49 / 76 / 82 | 54 / 55 / 90 / 107 |
| photo-24mp.png (heavy grain) | 43 MB | image (`png`) | 344 / 439 | 211 |
| phone-12mp.png | 15.9 MB | image | 155 / 167 | 105 |
| phone-12mp.webp (lossy q85) | 0.5 MB | image (`image-webp`, pure Rust) | 258 / 262 | 108 |
| photo-24mp.webp (lossy) | 6.6 MB | image | 1108 / 1144 | 176 |
| alpha-lossless.webp 800×600 | 35 KB | image | 5.3 / 5.5 | 9 |
| phone-12mp.avif | 0.2 MB | image `avif-native` (dav1d) / libheif | **90** / 230 | 96 / 138 |
| photo-24mp.avif | 1.0 MB | image `avif-native` (dav1d) / libheif | 262 / 481 | 163 / 228 |
| phone-12mp.jxl (cjxl -e 3 q85) | 0.5 MB | jxl-oxide 0.12.6 (rayon) | 699 / 806 | 384 |
| photo-24mp.jxl | 4.0 MB | jxl-oxide | 2012 / 2048 | 747 |
| phone-12mp.heic (heif-enc q60, **single tile**) | 3.1 MB | libheif 1.17.6 + libde265 | 1000 / 1101 | 130 |
| photo-24mp.heic (single tile, heavy grain) | 20 MB | libheif + libde265 | 3310 / 3328 | 306 |
| sample.cr3 (Canon EOS R100, 24 MP) | 15 MB | rawler 0.8 embedded preview (6000×4000 JPEG) | **145** / 152 | 217 |
| sample.cr3 | 15 MB | rawler full develop (demosaic, colour) | 2049 / 2208 | 814 |
| vector.svg → 2160×1440 | 1 KB | resvg 0.50 (incl. system font load) | 24 / 25 | 25 |
| photo-1600.bmp / .tiff / .qoi | 5.5 MB | image | 5.6 / 3.3 / 16 | 25 |
| anim.gif / anim.apng / anim.webp (first frame) | — | image | 0.4 / 0.3 / 1.3 | 8 |
| huge-96mp.jpg (12000×8000) | 38 MB | turbojpeg / zune-jpeg | 740 / 882 | 411 / 413 |
| huge-96mp.jpg → 2160×1440 | 38 MB | turbo DCT 1/4 + resize | 531 | 98 |

Notes:

- **HEIC is slow here for a known reason**: `heif-enc` wrote one 24 MP / 12 MP HEVC frame, so
  libde265 decodes it on one thread. Phone HEICs are grids of 512×512 tiles, which libheif
  decodes in parallel. 👤 Re-measure with real iPhone/Samsung files before judging.
- **libheif's AVIF path is 2–2.5× slower than calling dav1d directly** (same file). libheif
  chooses among installed plugins (aom, dav1d); with plugin loading the order is not under our
  control. If libheif is bundled anyway, pin the dav1d decoder when it builds, or decode AVIF with
  dav1d directly.
- **jxl-oxide is the slow one** (≈ 10× zune-jpeg per pixel). Acceptable for a rare format in
  Phase 1; libjxl via `jpegxl-rs` (BSD-3) is the faster alternative at the cost of a C++ build.
- **image-webp lossy is ~3× slower than libwebp** would be (known; pure-Rust VP8). Fine for
  thumbnails at 256 px; a 24 MP WebP takes > 1 s here.
- RAW: the embedded preview is the only path for browsing (full develop is 2 s and 0.8 GB). Cache
  a screen-sized preview (`cache/previews/`, PLAN §6.3) on first view.

## Tiled GPU viewer (`src/bin/tiles.rs`)

Design: decode once → CPU tile pyramid (level 0 = full res, each next level half size by box
filter, until one tile) → tiles uploaded on demand as wgpu textures (one texture + bind group per
tile, `Rgba8UnormSrgb` when the surface is sRGB) → each frame draws the always-resident coarsest
level, then the visible tiles of the level matching the zoom (`floor(log2(1/zoom))`) on top as
they arrive (≤ 8 uploads per frame, redraw requested while any are pending) → LRU eviction above
a VRAM budget (`--vram-mb`, default 512). Zoom around the cursor, drag to pan, `F` fit, `1` 100 %.
`--autopan --exit-after N --json out.json` zooms fit↔2× while orbiting (forces level changes,
uploads, evictions) and prints frame-interval p50/p95/p99, hitches > 2 frames, CPU prepare time.

| Measurement | Value | Status |
|---|---|---|
| Builds with iced 0.14 `shader` widget + wgpu 27 (Linux) | clean, clippy clean | ✅ |
| Cross-check imgbench for `x86_64-pc-windows-gnu` | clean | ✅ (type-check only) |
| CPU pyramid, 24 MP, 512 px tiles: 5 levels, 129 tiles, 121 MB | 198–233 ms | ✅ |
| CPU pyramid, 24 MP, 1024 px tiles: 4 levels, 33 tiles | 216–226 ms | ✅ |
| CPU pyramid, 96 MP, 512 / 1024 px tiles: 6 / 5 levels, 488 MB | 833 / 789 ms | ✅ |
| Window run under Xvfb + lavapipe (plumbing only, CPU Vulkan) | runs, no holes in the logic, JSON report | ✅ |
| Frame times while zooming/panning 24 MP and 96 MP on real GPUs | — | 👤 / ⏳ CI artifact |

Window runs here (Xvfb + Mesa lavapipe: Vulkan rasterised on the same shared CPUs, no vsync →
plumbing only), `--autopan --exit-after 600` (fit ↔ 200 % while orbiting), stats after 30
warm-up frames, raw JSON in `results/tiles-xvfb-lavapipe-*.json`:

| Image | Tile | Frame interval p50 / p95 / p99 / max ms | Hitches > 2×p50 | CPU `prepare` p50 / p99 ms | Resident tile VRAM |
|---|---|---|---|---|---|
| 24 MP JPEG | 512 | 10.2 / 14.8 / 23.1 / 32.6 | 9 | 0.02 / 0.75 | 52 MB |
| 96 MP JPEG | 1024 | 9.7 / 13.9 / 17.7 / 75.4 | 6 | 0.02 / 0.07 | 124 MB |

Process start → first frame (perf harness, 5 runs, 24 MP): **605 / 704 / 794 ms** (min / median /
max) = decode 300–390 ms + pyramid 226–278 ms + window. The real viewer must not wait for the
pyramid (show the DCT-scaled preview first) — that is exactly the 150 ms budget path above.

Pyramid lessons for the real viewer: the level-0 copy into tiles is pure waste —
`queue.write_texture` takes any `bytes_per_row`, so tiles can be uploaded straight out of the
decoded buffer; only levels ≥ 1 need CPU work (and can run on a worker after the first frame).
Show the screen-sized preview as a single texture first; tiles replace it when ready.

## Binary size

Stripped release `imgbench` (Linux x86_64, `codegen-units 4`, no LTO), one build per feature set:

| Features | Size | Delta vs default | Native libs (ldd) |
|---|---|---|---|
| default: `image` (JPEG/PNG/WebP/GIF/BMP/TIFF/QOI/ICO), zune-jpeg, jpeg-decoder, jxl-oxide, resvg (+text/system fonts), fast_image_resize, kamadak-exif | 14.10 MB | — | none |
| + `turbo` (libjpeg-turbo, vendored static via cmake) | 14.48 MB | **+0.39 MB** | none (static) |
| + `heif` (libheif-rs; libheif linked dynamically) | 14.11 MB | +0.01 MB (+ libheif/libde265/dav1d shipped separately) | `libheif.so.1` |
| + `avif-native` (dav1d via `image`, mp4parse) | 14.51 MB | +0.42 MB (+ libdav1d) | `libdav1d.so.7` |
| + `raw` (rawler) | 18.40 MB | **+4.30 MB** | none |
| all four | 19.47 MB | +5.37 MB | libheif, libdav1d |
| `tiles` (iced 0.14 wgpu + decode stack, no turbo/heif/raw) | 20.22 MB | — | — |

rawler is the only large one (+4.3 MB, flagged by the "+2 MB" rule in PLAN §2): consider
loading RAW support lazily (separate helper process, like extensions) or accept it in the ADR.
The default set was not split further; resvg's text stack (rustybuzz, fontdb) is a likely
1–2 MB of it.

## What is pending

- ⏳ CI (`.github/workflows/spikes.yml`, jobs `images · <os>`): same bench on Windows/macOS/Linux
  runners, Windows libheif via vcpkg (best effort, timed), process-level open-time via the perf
  harness, windowed `tiles --autopan` (no real GPU on runners: plumbing only).
- 👤 Owner (`MANUAL_TEST.md`): real photo folders (JPEG from a camera, iPhone HEIC, a RAW), open
  time on the Windows 11 and Ubuntu machines, tiles smoothness at 100–400 % zoom on a 96 MP image.
