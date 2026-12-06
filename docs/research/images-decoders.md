# Image decoders for Lucidra (Spike B research)

Date: 2026-12-06 · Spike: `spikes/images/` · Numbers: `spikes/images/RESULTS.md`
(cloud container, CPU only, contended 4 vCPU; ratios matter more than absolute ms).

Rule check (AGENTS.md rule 9): GPL-3.0-or-later app → every licence below must be
GPL-3-compatible. All candidates pass; notes where it is not obvious.

## Candidates

| Crate (version checked) | Formats | Licence (crate / native lib) | Native code | Speed (this spike) | Maintenance (Dec 2026) |
|---|---|---|---|---|---|
| `image` 0.25.10 | PNG, GIF/APNG, WebP, BMP, TIFF, QOI, ICO, TGA, JPEG (via zune-jpeg), AVIF decode only with `avif-native` | MIT/Apache-2.0 | none (except `avif-native` → dav1d) | good; but `load` + `into_rgba8` costs +35 % time, +75 % peak RAM vs decoding straight to RGBA | very active, the ecosystem hub |
| `zune-jpeg` 0.5.15 | JPEG (baseline, progressive, CMYK, 12-bit no) | MIT/Apache-2.0/Zlib | none | 24 MP: 211 ms; within 4–15 % of libjpeg-turbo | active; scaled IDCT announced in zune-core (`JpegScale`) but **not implemented** in zune-jpeg 0.5.15 / 0.5.16-rc3 |
| `turbojpeg` 1.5.1 + libjpeg-turbo 3.x | JPEG incl. **DCT-scaled decode** (1/8 … 1), lossless transforms (rotate) | MIT/Unlicense / IJG + BSD-3 + zlib (FSF: GPL-compatible) | C, vendored static build via cmake (+nasm for SIMD) or system lib via pkg-config | fastest: 24 MP 202 ms; 1/2 scale 170 ms; 1/8 110 ms | active (libjpeg-turbo is the reference implementation) |
| `jpeg-decoder` 0.3.2 | JPEG incl. DCT scaling | MIT/Apache-2.0 | none | 30–50 % slower than zune; scaling works | maintenance mode (`image` moved to zune-jpeg) |
| `jxl-oxide` 0.12.6 | JPEG XL (all features, HDR, animation, progressive) | MIT/Apache-2.0 | none | slow: 12 MP 700 ms, 24 MP 2.0 s, peak RAM ≈ 3× RGBA | active |
| `libheif-rs` 3.0.0 + libheif ≥ 1.17 | HEIC/HEIF (HEVC via libde265), AVIF (via dav1d or aom plugin), tile grids, depth/aux images, Live Photo stills | MIT / **LGPL-3.0** (libheif, libde265); dav1d BSD-2; aom BSD-2 | C++ libheif + codec libs | AVIF via libheif 2–2.5× slower than dav1d direct; HEIC single-tile 12 MP 1.0 s (phone grids decode in parallel — re-measure) | active (libheif 1.23 bundled by libheif-sys 5.3.2) |
| `dav1d` (via `image` `avif-native`) + `mp4parse` | AVIF stills | dav1d BSD-2 / mp4parse MPL-2.0 (file-level copyleft, GPL-compatible) | C dav1d via pkg-config (no vendored build) | AVIF 12 MP 90 ms | active |
| `rawler` 0.8.0 | CR2/CR3, NEF, ARW, DNG, RAF, ORF, RW2, PEF…; embedded previews; develop pipeline | **LGPL-2.1** (only) — GPL-compatible: LGPL-2.1 §3 allows applying GPL v2 *or any later version* | none | CR3 embedded preview 145 ms; full develop 2.0 s / 0.8 GB | active (dnglab's core) |
| `resvg` 0.50 | SVG (static) | Apache-2.0 OR MIT | none | 1200×800 SVG → 2160×1440 in 24 ms | active |
| `fast_image_resize` 6.2 | resize (SIMD, optional rayon) | MIT/Apache-2.0 | none | 24 MP → 2160×1440 bilinear ≈ 30–40 ms | active |
| `kamadak-exif` 0.6.2 | EXIF incl. IFD1 thumbnail offsets | BSD-2-Clause | none | thumbnail lookup < 0.1 ms | slow but alive; `nom-exif` (MIT) also reads HEIF/video metadata |

## Size impact

Measured as stripped release `imgbench` size per feature set (Linux x86_64, `codegen-units 4`,
no LTO; table in `spikes/images/RESULTS.md` §Binary size): pure-Rust default stack 14.1 MB;
libjpeg-turbo static **+0.39 MB**; libheif-rs +0.01 MB (library is dynamic); dav1d path
+0.42 MB; **rawler +4.3 MB**. Native
libraries that are **dynamically** linked (system libheif, libde265, dav1d on Linux) are not in
those numbers; on Windows/macOS they ship next to the binary (≈ 2–4 MB for libheif + libde265 +
dav1d, from distro package sizes; to be confirmed by the packaging job).

## Format → decoder recommendation (proposal for the Phase 1 ADR)

| Format | Primary | Preview path | Why |
|---|---|---|---|
| JPEG | **libjpeg-turbo (`turbojpeg`)**, RGBA out | EXIF IFD1 / MPF large thumbnail → turbo DCT-scaled to ≥ screen → full | only path with fast scaled decode; fastest full decode; also gives lossless rotate (Phase 1 "lossless JPEG rotation"). Pure-Rust fallback: zune-jpeg (switch when zune implements `JpegScale`) |
| PNG, GIF/APNG, BMP, TIFF, QOI, ICO, TGA | `image` | — | pure Rust, fast enough |
| WebP | `image` (`image-webp`) | — | pure Rust; ~3× slower than libwebp on big lossy files; revisit only if users have many large WebPs |
| AVIF | dav1d (`image` `avif-native` or `dav1d` crate) | — | 2–2.5× faster than libheif's path here |
| HEIC/HEIF | `libheif-rs` + libheif + libde265 | primary image's thumbnail item (HEIC files carry one) | no pure-Rust HEVC decoder exists |
| JPEG XL | `jxl-oxide` | progressive/LF frame (not measured) | pure Rust; slow but rare format |
| RAW | `rawler` | embedded preview (full-size JPEG on most bodies) | full develop on demand only |
| SVG | `resvg` | — | the standard |
| Resize | `fast_image_resize` | | SIMD |
| EXIF | `kamadak-exif` now; evaluate `nom-exif` with the metadata work (Phase 3) | | |

Rule of thumb from the numbers: everything decodes **directly to RGBA8** in the decoder (no
`DynamicImage` round trip), on the decode pool, with cancellation.

## HEIC: bundling story per OS

`libheif-sys` 5.3.2 (`build.rs`) decides how libheif is found:

- **Linux**: `system-deps` / pkg-config → system `libheif` (≥ 1.17 with feature `v1_17`).
  Codecs are **plugins** (`libheif-plugin-libde265`, `-dav1d`, `-aomdec`) — the deb/rpm must
  depend on them; Ubuntu 24.04's `libheif1` alone decodes nothing HEVC ("Unsupported codec" until
  `libheif-plugin-libde265` was installed in this container). Fedora ships libheif without HEVC
  (patents); HEVC there comes from RPM Fusion → Flatpak/AppImage should bundle libheif +
  libde265 + dav1d. Option `embedded-libheif` builds libheif from vendored sources with cmake but
  still needs the codec libraries on the system.
- **Windows (MSVC)**: **vcpkg only** — `build.rs` calls `vcpkg::find_package("libheif")` for
  `windows-msvc`; `embedded-libheif` is ignored there. Plan: `vcpkg install
  libheif:x64-windows-static-md` in CI (vcpkg's default libheif features pull libde265 and x265;
  x265 is an *encoder*, GPL-2+, allowed but unwanted → use a vcpkg overlay/manifest with only the
  decoders), link statically. CI job `images · windows-latest` has a best-effort step that times
  the vcpkg build (⏳ first run). Alternative: ship `heif.dll` + `libde265.dll` + `dav1d.dll`
  from a pinned build next to the exe, like `libmpv-2.dll` (ADR 0002).
- **macOS**: Homebrew `libheif` for development; the `.app` bundles the dylibs (libheif,
  libde265, dav1d, aom if pulled in) with rpaths fixed — the same `dylibbundler` step the mpv
  packaging job already uses.
- **Licence**: libheif and libde265 are LGPL-3.0 → fine for GPL-3; keep their notices in
  `LICENSES/` and offer source (we already do for libmpv).
- **Alternative to consider**: we already ship libmpv, i.e. FFmpeg's HEVC and AV1 decoders.
  FFmpeg ≥ 7.1 demuxes HEIF/AVIF including tile grids. Decoding stills through libmpv/FFmpeg
  would avoid a second codec stack but needs an FFmpeg API binding (libmpv does not expose single
  image decode cleanly). Not worth it for Phase 1; note it for the ADR.

## RAW sample for CI

`scripts/fixtures.sh --raw` downloads
`https://raw.pixls.us/data/Canon/Canon%20EOS%20R100/_MG_2195%5b1%5d.CR3` (15 MB, 24 MP).
raw.pixls.us publishes all samples under **CC0** (the site's upload terms). Reachable from the
cloud container; CI downloads it in the `images · fixtures` job. Override with
`LUCIDRA_RAW_URL` (e.g. a small Sony ARW from the same site).

## Open questions for the owner / ADR

1. Accept a C dependency (libjpeg-turbo, ~500 KB static) for the JPEG open-time budget, or stay
   pure Rust (zune-jpeg) and rely on embedded previews until zune ships scaled IDCT?
2. HEIC on Windows: static vcpkg build (simpler shipping, slower CI) or prebuilt DLLs (faster CI,
   one more pinned download)?
3. AVIF via dav1d directly (one more native lib on Windows without pkg-config) or via libheif
   (one stack, slower)?
