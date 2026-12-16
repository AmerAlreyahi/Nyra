# Spec HC: iPhone photos (HEIC / HEIF) through the operating system's decoder

Owner decision 2026-12-14 ("HEIC / iPhone photos", option C): use the OS decoder; never ship an HEVC
decoder in Lucidra. ADR 0011 (image pipeline) is amended by a new ADR (number it next free).

## Acceptance criteria

- **AC-HC-1 Opens.** `.heic`, `.heif`, `.hif` (and the same content under another extension, sniffed by
  `ftyp` brand `heic/heix/hevc/heim/heis/mif1/msf1`) open in the Viewer, get library thumbnails and EXIF
  (date taken, camera, orientation, GPS) like JPEG. The embedded thumbnail / primary image is used for
  the first frame (show something immediately), the full image after.
- **AC-HC-2 Windows.** Decoded through WIC (`IWICImagingFactory`, the HEIF codec Microsoft's "HEIF Image
  Extensions" installs; HEVC from "HEVC Video Extensions" / the device's own). Through `windows`/
  `windows-sys` already in the tree; COM on the decode thread only (never the UI thread).
- **AC-HC-3 macOS.** Decoded through ImageIO (`CGImageSourceCreateWithURL` → `CGImage`), through crates
  already in the tree (objc2 family / core-foundation as present); orientation from the image properties.
- **AC-HC-4 Linux.** Decoded through the system `libheif` loaded at run time (dlopen, like libmpv: the
  build never links it); missing library → the "can't open" card says how to install it (apt/dnf name).
- **AC-HC-5 Missing decoder, friendly.** When the OS can't decode HEIC (Windows without the extension,
  Linux without libheif): the Viewer's error card says what's missing with an **"Get the extension"**
  link (Windows: `ms-windows-store://pdp/?ProductId=9PMMSR1CGPWG`; the HEVC one when only that is
  missing) — opened only when the user clicks (no network call by Lucidra itself); the library tile shows
  the placeholder; the message shows once per session, not per file. EN + AR.
- **AC-HC-6 Crash-safe and fast.** OS decoders are trusted platform code but files are hostile: decode
  runs off the UI thread with the existing budget/cancel; a decoder error is the friendly Damaged card.
  Measured (each OS where CI can): first frame and full decode of a 12 MP iPhone HEIC; ≤ budget in PLAN §2
  for "next image". Numbers in `docs/perf.md`.
- **AC-HC-7 Proof.** Tests per AC: a small HEIC fixture committed (generated once, licence-clean — e.g.
  made by the test author from a synthetic image; record how), decode tests that run where the OS
  decoder exists and SKIP visibly elsewhere (`LUCIDRA_REQUIRE_HEIC=1` forces; set it on the macOS CI job
  where ImageIO is guaranteed), the missing-decoder path tested by a forced "not available" hook on every
  OS, sniffing tests for misnamed files, goldens of the missing-decoder card (Daylight + Sapphire + OLED,
  LTR + RTL).

## Out of scope

Bundling libheif/libde265 (option B, later only if users ask), HEIC saving/converting, Live Photos
motion part, HDR gain maps, image sequences/bursts inside one HEIF.
