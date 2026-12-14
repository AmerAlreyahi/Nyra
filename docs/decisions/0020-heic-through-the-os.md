# 0020 — HEIC / HEIF through the operating system's decoder

- Status: **accepted** (owner decision 2026-12-14, "HEIC / iPhone photos", option C); built by spec
  HC (`docs/specs/heic.md`).
- Amends: ADR 0011 §8 ("HEIC and RAW: not in this PR"). Builds on ADR 0005 (decoders), ADR 0010 §2
  (libraries loaded at run time), ADR 0017 (RAW helper).

## Context

iPhone photos are HEVC in a HEIF container. An HEVC decoder is patent-encumbered and large; bundling
libheif + libde265 (option B) was refused for now. Every desktop OS can already decode HEIC.

## Decision

1. **The OS decodes; Lucidra ships no HEVC decoder.** `lucidra-media/src/image/heic/`:
   `sniff.rs` (container), `mod.rs` (API, forced hook), `windows.rs`, `macos.rs`, `linux.rs`.
2. **Windows: WIC** (`IWICImagingFactory`, the codec of Microsoft's "HEIF Image Extensions", HEVC
   from "HEVC Video Extensions"), through the `windows` 0.62 crate lucidra-kit already builds
   (two more feature flags). COM on the decode thread only.
3. **macOS: ImageIO** (`CGImageSourceCreateThumbnailAtIndex` with a max pixel size: a scaled decode,
   `irot`/`imir` applied, drawn into an sRGB bitmap so Display P3 converts). The dozen functions are
   declared by hand in `macos.rs`: ImageIO has no binding crate in the tree, so nothing new is built.
4. **Linux: the system libheif, `dlopen`ed** (`libheif.so.1`) with `libloading` 0.8 (already in the
   tree for libmpv; Linux-only dependency of lucidra-media). The build never links it. Missing or
   without an HEVC plugin → the card says which package.
5. **Header from the container** (`sniff::info`: `ftyp` brand, `pitm`, `ipma`, `ispe`, `clap`,
   `irot`): no decoder is needed for the size, so the placeholder and the missing-decoder card work
   everywhere. Decoders return upright pixels, so `Header.orientation` is upright (EXIF orientation
   in a HEIF is ignored: `irot` is the truth).
6. **Parser differential closed.** Each decoder reports its own size before decoding a pixel
   (libheif handle size, WIC frame size, ImageIO properties); `heic::check_size` refuses
   `w·h·4 > MAX_ALLOC` and any size the container does not also give (cropped, coded or turned).
   `sniff::info` rejects a `clap` that is not whole, positive and inside `ispe`. libheif also gets
   its maximum-image-size limit where the loaded version has the call.
7. **Missing decoder is a state, not a crash.** `Error::NoDecoder(Missing::{Codec, Hevc})`: the
   Viewer card names the extension (Windows: a "Get the extension" button that opens the Store page
   **on the click**; Linux: the apt/dnf package). The full text and link show on the first such card
   of a session, a short line after. Library tiles show the placeholder. `heic::force_missing` is
   the test hook for every OS.
8. **Crash-safety.** OS decoders are trusted platform code, run on the decode pool with the existing
   budget, tickets and `catch_unwind`; unlike RAW (ADR 0017) they are not isolated in a helper
   process: a native crash inside libheif/WIC/ImageIO would take the app down.

9. **Thumbnail first.** The HEIF `thmb` item (about 320 px on an iPhone) is read through the same OS
   path (libheif's thumbnail handle, ImageIO's thumbnail-if-absent, WIC's `GetThumbnail`): the
   Viewer's first frame, and the library tile when it covers it (a 4 ms decode instead of a 0.6 s
   one on Linux). The container only says whether it exists and how big (`sniff::info`, bounded).
10. **Shared loader.** `lucidra_core::loader` (candidates, tried-list, `LUCIDRA_*` override, the
    Windows `LOAD_LIBRARY_SEARCH_*` hardening, `keep`: a failure is never remembered) serves libmpv
    and libheif. `LUCIDRA_LIBHEIF` is read in every build, as `LUCIDRA_LIBMPV` is: a path the
    user's own environment names, never a file's content; it is how a build with its own libheif
    and the tests choose one.

## Consequences

- +0 crates. Windows installers/MSIX and the Linux `.desktop` list `.heic .heif .hif`.
- Measured behaviour and the numbers: `docs/perf.md` (HEIC section).
- Not done (spec out of scope): bundling libheif (B), saving, Live Photo video, HDR gain maps.
- `// ponytail:` debts: libheif and WIC decode the whole image and the caller halves it (the
  thumbnail covers the first frame); `imir` is not applied where a decoder ignores it; whether
  WIC turns by itself is inferred (unverified on a machine with the HEVC extension, ADR note in
  `windows.rs`).
