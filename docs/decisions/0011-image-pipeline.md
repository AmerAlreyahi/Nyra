# 0011 — Image pipeline: decode pool, cancel tickets, preview first, uploads through iced

- Status: **proposed** (builder, 2026-12-06), for the image viewer (`docs/specs/image-viewer.md`).
  Needs the owner's OK on §6 (no tiles yet: the full level is capped at 8192 px) and §7 (no ICC
  conversion in this PR).
- Builds on: ADR 0005 (decoders), ADR 0001 (iced + wgpu), PLAN.md §2 budgets, §4.2 threads, §4.3
  rendering; evidence `spikes/images/RESULTS.md`.

## Context

The Viewer's budgets are the strictest in the plan: a 24 MP JPEG visible ≤ 150 ms after the open,
next / previous ≤ 16 ms perceived, never a blocked UI thread, idle CPU 0. The spike measured that
only an embedded preview or a DCT-scaled decode reaches 150 ms on a slow core (a full 24 MP decode is
~200 ms there), that `image`'s RGB → RGBA conversion costs +35 % time and +75 % memory, and that a
tile pyramid costs ~220 ms more before the first frame. It also showed that the level-0 copy into
tiles is waste. iced 0.14's wgpu renderer has an image worker thread that uploads RGBA images over
2 MB off the render thread, and `iced::widget::image::allocate` returns once an image is on the GPU.

## Decision

1. **Crates.** `lucidra-media::image` decodes and knows nothing about iced (dependency rule): formats
   by extension, natural sort, the folder listing, EXIF orientation, metadata, the decoders, the
   pool, a byte-budget LRU. The app (`viewer.rs`, `view/viewer.rs`) owns the state, turns pixels into
   `image::Handle`s and draws. The histogram is the kit's (`Histogram::of_rgba`), computed inside the
   app's job closure, so it also runs on the pool.

2. **Decode pool.** Our own small pool (`image::pool`, ~150 lines of std: a `Mutex` + `Condvar`
   priority queue, `available_parallelism − 1` threads, at least 1, started on the first open, never
   before). Not rayon: it is not in the tree (jxl-oxide's optional rayon is left off, see §8), and
   the viewer needs what rayon does not give: **priorities** (current before ±1 before ±2 before
   full-resolution), **skip-on-cancel** of queued jobs, and a `catch_unwind` per job so a decoder
   panic becomes that file's error card. Threads are named `lucidra-decode-N` and sleep on the
   condvar when there is no work (no polling).

3. **Cancellation: tickets and generations.** Every job gets a `Ticket` (an `Arc<AtomicBool>`). The
   app holds the ticket of each image in the ±2 window; an image leaving the window has its ticket
   cancelled: a queued job is skipped when popped, a running job stops between its stages (after the
   read, the header, the preview, the screen level). Every result also carries the image's
   generation number (bumped when it is (re)requested): results of an older generation are dropped,
   so a late result never replaces a newer one.

4. **Preview first.** One job per image does: read the file once → header (size, orientation) →
   send the placeholder size → EXIF IFD1 thumbnail (JPEG/TIFF; ~0.1 ms) → screen level → send each.
   The screen level is libjpeg-turbo with DCT scaling for JPEG (the smallest of 1/8 … 8/8 whose
   result still covers the stage in device pixels), else a full decode halved (2×2 box) while both
   sides stay ≥ the stage. The full level is a separate, lower-priority job, requested only when the
   zoom asks for more pixels than the screen level has. EXIF orientation is applied to every level on
   the worker. Decoders write RGBA directly (turbojpeg `PixelFormat::RGBA`) where they can.

5. **Into iced.** A result becomes `image::Handle::from_rgba` (the `Vec` moves in, no copy), then
   `image::allocate(handle)`: iced's image worker uploads it off the render thread; when the
   allocation returns, the level replaces the shown one (so nothing ever draws blank, and a
   preloaded neighbour is already a GPU texture when → is pressed). The app keeps the `Allocation`
   while the image is in the window or the LRU; dropping it lets iced free the texture. The LRU
   (`image::cache::ByteLru`) has a budget of 256 MB of decoded pixels and never evicts the current
   image or the ±2 window. The image is drawn by a small custom widget (`view/viewer/canvas.rs`) with
   `Renderer::draw_image` (rotation through iced, clip to the stage), so zoom and pan are a transform
   of one texture, not a re-layout.

6. **No tiles yet (owner OK needed).** The spike's tile pyramid costs ~220 ms on a 24 MP image
   and only pays off at zooms above 100 % on images larger than the GPU's texture limit. Here the
   full level is decoded at most 8192 px on its long side (JPEG: DCT scale; others: halved), which
   fits every wgpu texture limit and iced's atlas. A 24 MP (6000 × 4000) photo is never reduced; a
   96 MP one is shown at 8192 × 5461 (sharp up to ~68 % zoom). Tiled rendering (512 px tiles, LOD,
   VRAM budget; the spike's `tiles.rs`) is a later PR for images above 64 MP.

7. **Colour: sRGB assumed in this PR (owner OK needed). Amended by ADR 0021: ICC profiles are converted.** Embedded ICC profiles are not converted
   yet. Most camera and phone JPEGs are sRGB; Display-P3 photos look slightly less saturated than in
   a colour-managed viewer. The follow-up converts to sRGB on the worker with `moxcms` (pure Rust,
   BSD-3/Apache-2.0) when a profile is present (cost measured then).

8. **Decoders (ADR 0005), as built here.**
   - JPEG: `turbojpeg` 1.x (libjpeg-turbo, static, built by cmake; nasm enables SIMD) behind the
     `turbo` feature (default on). Without it, zune-jpeg through `image` (no DCT scaling).
   - PNG, GIF (first frame), WebP, BMP, TIFF, ICO, TGA, QOI: `image` 0.25 (already in the tree).
   - JXL: `jxl-oxide` 0.12 without rayon (single thread per image; the pool decodes several images at
     once). Rare format; it is slow (spike: 0.7 s for 12 MP with rayon).
   - SVG: `resvg` 0.45 (the version iced already builds; its default features are already on in the
     tree), rasterised to fit the stage.
   - AVIF: `image`'s `avif-native` (dav1d, system library) behind the `avif` feature; on in the Linux
     and macOS builds. Windows with the HEIC PR (vcpkg).
   - EXIF: `kamadak-exif` 0.6 (already in the tree through iced).
   - HEIC and RAW: not in this PR (bundling not ready; spec out-of-scope 1–2).

9. **Memory.** Five screen-sized images at a 2560 × 1440 stage are ≤ 5 × 14.7 MB of pixels. An
   RGBA `Handle` owns its pixels (`Bytes`), so each image costs its pixels in RAM *and* its texture in
   VRAM while it is held; images leave both when they leave the window and the LRU. (A later
   optimisation: after `allocate`, keep a handle with the same id and no pixels — iced draws by id
   while the allocation lives — which halves RAM; not done here because the tiny-skia fallback
   re-reads pixels. Marked `ponytail:` in `viewer.rs`.) Measured RSS with five decoded images is in
   `docs/perf.md`.

## Consequences

- CI installs cmake (all runners have it) and nasm (Windows: `ilammy/setup-nasm`; macOS:
  Homebrew; Linux: apt) for libjpeg-turbo; Linux and macOS also install dav1d for AVIF.
- Binary size grows by libjpeg-turbo (~0.4 MB), jxl-oxide and the extra `image` codecs; measured in
  `docs/perf.md`.
- The viewer adds no timer: the pool sleeps on a condvar, results arrive through one channel
  subscription that exists only while the pool exists, and the chrome's 250 ms beat runs only while
  the chrome is shown and waiting to hide.

## Alternatives considered

- **rayon** for the pool: no priorities or skip-on-cancel without our own queue on top; not in the
  tree. Rejected (see §2).
- **Decode everything at full size**: 200–300 ms per 24 MP image on the spike machine and 96 MB each;
  five neighbours would be ~0.5 GB. Rejected (§4).
- **Upload ourselves through a `shader` widget** (the spike's tiles): needed for tiles later; for one
  texture per image iced's image pipeline already uploads off-thread and is what the goldens draw.
