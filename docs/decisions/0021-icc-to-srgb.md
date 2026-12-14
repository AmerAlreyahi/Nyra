# 0021 — Embedded ICC profiles converted to sRGB with `moxcms`

- Status: accepted, built by spec CM (`docs/specs/icc.md`)
- Amends: ADR 0011 §7 ("sRGB assumed in this PR"). Layout follows ADR 0019.

## Decision

1. **One converter.** `lucidra_media::colour::to_srgb(&mut Rgba, icc: &[u8]) -> bool` (files
   `colour/{mod,profile,transform,cache}.rs`). Pixels convert in place in 16 K-pixel chunks through a 64 KB
   scratch copy, so there is no second full-size image. Images of 4 MP or more split over 4 scoped threads.
2. **Where it runs.** `image/icc.rs` finds the profile of a `Source` (JPEG: our APP2 reader, chains joined,
   checked; PNG iCCP, WebP ICCP, TIFF: `image`'s `icc_profile()`), and `decode.rs` calls it after the halving
   in `level` (screen level, full level, hence the library thumbnails and the slideshow) and on the EXIF preview.
   Thumbnails are cached already converted and are not converted again on read. Thumbnails made before this change were not converted, so the cache folder is versioned (`thumbs/320-v2`, `thumb::PIPELINE`): the old `thumbs/320` is never read and `thumbs::trim` deletes it. Two call lines in `decode.rs`.
3. **Cache.** Transform per profile hash (+ length), 8 slots, LRU, failures cached too; the lock is held during a
   build so a folder shares one build. A transform that moves none of 5 probe colours by more than 1/255 is
   treated as sRGB and dropped (no cost for sRGB photos, whatever the profile is called).
4. **Refusals (AC-CM-4).** Over 4 MB, unparsable, not RGB (CMYK, grey, Lab), class named/abstract/device-link,
   v5: the pixels stay as decoded, no error. Library calls run under `catch_unwind`.
5. **Not converted, on purpose:** JXL (jxl-oxide renders to sRGB), RAW previews (`rawler` returns decoded pixels
   without the file's profile; RAW develop is already sRGB-ish) - `ponytail:` follow-up when rawler exposes the
   preview bytes; a CMYK JPEG (the decoder has already made naive RGB, so a CMYK profile cannot be applied;
   `moxcms` itself supports CMYK LUT transforms, for a later CMYK-aware decode).
   **HEIC is converted** (claude/heic, ADR 0020): `heic::decode_icc` returns the pixels and the ICC profile
   they still need, and `decode.rs` `level` converts after the halving like every other format. Linux: the
   profile from libheif (`heif_image_handle_get_raw_color_profile`, types `prof` and `rICC`); Windows:
   `IWICColorContext` of type profile (unverified without the HEVC extension); macOS: ImageIO draws into an
   sRGB bitmap, display-ready, no profile. The HEIF thumbnail is converted with the image's profile.
   `// ponytail:` an `nclx`-only (CICP) HEIC is shown as decoded (`heic/linux.rs`); build the profile from the
   CICP codes with moxcms when one turns up. AVIF stays off in shipped builds.
6. Intent: perceptual (matrix profiles ignore it). No black-point compensation.

## Library choice (rule 9, AC-CM-6)

| | moxcms 0.8 | qcms | lcms2 |
|---|---|---|---|
| Licence | BSD-3-Clause OR Apache-2.0 | MIT | MIT (binding) over C lcms2 (MIT) |
| Pure Rust | yes | yes | no (C, build/link on 3 OS) |
| Parametric TRC, LUT, v4 | yes | partial; v4 and parametric weaker | yes |
| CMYK | yes (LUT, `Layout::Cmyka`) | limited | yes |
| SIMD 8-bit RGBA | SSE/AVX2/NEON | some | none for this path |
| In tree already | **yes, via `image` 0.25 (same version, same features)** | no | no |

moxcms is GPL-3.0-or-later compatible, adds **no new crate and no new code to the binary beyond our glue**
(it is already compiled for `image`'s CICP support, with the features named in `crates/lucidra-media/Cargo.toml`;
`default-features = false` plus those explicitly, so a change in `image` cannot drop the SIMD paths). qcms and
lcms2 would add a crate (lcms2 a C build) for no capability we need. Maintenance: active, used by `image`.
Binary size delta: the glue only (not measured separately; whole-binary size is in the CI artefact).

## Numbers (docs/perf.md "Colour profiles")

24 MP Display P3 JPEG, release, single decode: screen level +1 to +3 ms (≈ 2 %), full level +5 ms (≈ 2 %, was
+28 ms / 11 % single threaded); converter alone 24 MP in 7.7 ms (3,100 MP/s, 4 threads) or 28 ms (860 MP/s, one).
