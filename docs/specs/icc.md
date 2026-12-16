# Spec CM: colour profiles (ICC) converted to sRGB

ADR 0011 §7 ("sRGB assumed in this PR") and image-viewer out of scope 3 ("embedded ICC profiles
converted to sRGB (`moxcms`, pure Rust)"). Photos from iPhones (Display P3), cameras (Adobe RGB) and
editors carry ICC profiles; drawn as sRGB they look dull or shifted.

## Acceptance criteria

- **AC-CM-1 Converted.** An image with an embedded ICC profile (JPEG APP2, PNG iCCP, WebP ICCP, TIFF,
  HEIC `colr`, AVIF/JXL where present) is converted to sRGB for display (perceptual / relative
  colorimetric as the profile allows) in the Viewer, the library thumbnails and the slideshow. An image
  without a profile, or with an sRGB one, is not touched (no cost). PNG `cHRM`/`gAMA` without iCCP: treat as
  sRGB (documented).
- **AC-CM-2 One converter, shared.** One `colour::to_srgb(pixels, profile)` in lucidra-media used by every
  decode path (photo levels, thumbnails, RAW previews, HEIC); profiles parsed once per image; transforms
  cached by profile hash (an LRU of a few) so a folder of iPhone photos builds one transform.
- **AC-CM-3 Fast.** Measured on a 24 MP Display-P3 JPEG: added time for the screen level and the full level
  (target: ≤ 10 % of the decode), SIMD where the crate offers it, off the UI thread, no extra full-size
  allocation (convert in place). Numbers in `docs/perf.md`.
- **AC-CM-4 Hostile.** Malformed, truncated, huge (> 4 MB) or unsupported profiles (CMYK, Lab, named
  colour, v5/iccMAX) never crash or hang: the image is shown unconverted with no error card. A CMYK JPEG
  with a CMYK profile converts if the crate supports it, else shows as before.
- **AC-CM-5 Proof.** Tests per AC with generated fixtures (a P3 and an Adobe RGB profile from the crate or
  public-domain profiles, with their licence noted): known colours land within ΔE < 2 of their sRGB
  values; fuzz the profile parser path (scratch harness in the session note).
  (Lead decision 2026-12-14: no Viewer golden; the decode-level tests, which compare pixels against an
  independent reference, are the proof.)
- **AC-CM-6 Dependency.** The crate (`moxcms` as planned, or `qcms` / `lcms2`) justified per AGENTS rule 9:
  licence (GPL-3.0-or-later compatible), size delta, `default-features = false`, maintenance.

## Out of scope

Wide-gamut / HDR output (display P3 on capable monitors), soft-proofing, monitor profile detection.
