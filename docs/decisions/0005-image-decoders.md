# 0005 — Image decoders

- Status: accepted by the owner, 2026-12-06 (the three recommendations)
- Evidence: `spikes/images/RESULTS.md`, `docs/research/images-decoders.md`

## Decision

| Format | Decoder | Why |
|---|---|---|
| JPEG | **libjpeg-turbo** (`turbojpeg`, static) for the screen-sized preview and the full decode; zune-jpeg as pure-Rust fallback behind a feature | Only fast reduced-size decode: sharp at screen size in ~0.1 s (24 MP) instead of a blurry thumbnail then ~0.2 s. +0.4 MB. |
| HEIC | **libheif + libde265, built into the binary** (static on Windows via vcpkg; Linux packages depend on the HEVC plugin) behind a cargo feature | One file, nothing to go missing; fits MSIX. HEVC patent position reviewed before v1.0. |
| RAW | **rawler**: embedded preview first, full develop on zoom. **Out of process since [ADR 0017](0017-raw-helper-process.md)** (it did crash on damaged files) | +4.3 MB, not loaded until used; a hostile file kills only the helper. |
| PNG, GIF, BMP, TIFF, QOI, ICO, WebP | `image` | Pure Rust, already in the tree |
| AVIF | dav1d directly | 2–2.5× faster than via libheif |
| JXL | jxl-oxide | Rare format; slow but correct |
| SVG | resvg | Already in the tree via iced |
| Resize / EXIF | fast_image_resize / kamadak-exif | SIMD resize; EXIF already in iced's tree |

## Consequences

- CI installs cmake + nasm (libjpeg-turbo) and builds libheif statically on Windows (cached).
- Binary +~5 MB total; every decoder is lazily used, never on the UI thread.
