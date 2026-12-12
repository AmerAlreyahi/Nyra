# Spec RAW: camera RAW photos in the viewer (v0.1.0)

Phase 1 (PLAN.md §8, v0.1 "Formats per ADR 0005"); out-of-scope item 2 of
`docs/specs/image-viewer.md`. Decoder choice already decided: ADR 0005 — **rawler in-process,
embedded preview first, full develop on zoom; +4.3 MB, not loaded until used**.

## Acceptance criteria

- **AC-RAW-1 Opens.** Given a RAW file (at least CR2, CR3, NEF, ARW, DNG, RAF, ORF, RW2) opened by
  any path (Open with, Ctrl+O, drop, folder browse), the viewer shows its embedded JPEG preview,
  oriented by the file's EXIF, within the 150 ms open budget (PLAN.md §2) on the owner's PC.
- **AC-RAW-2 Full develop on zoom.** When the user zooms past the preview's own resolution, a
  full develop runs on a worker thread (never the UI thread) and replaces the preview when ready;
  the preview stays on screen meanwhile (no spinner). Navigating away cancels it (generation
  token).
- **AC-RAW-3 No preview.** A RAW without an embedded preview (or a tiny one < 640 px) is developed
  directly on a worker thread; the screen shows the existing loading state, then the image.
- **AC-RAW-4 Damaged files.** A truncated, 0-byte or corrupt RAW shows the existing error card
  (friendly text, EN + AR); no panic, no hang, bounded memory (reuse the viewer's memory budget
  and bounded reads). A fuzz or corpus test feeds truncations of each fixture.
- **AC-RAW-5 Browse.** RAW files appear in folder browsing in natural order with the other
  formats; ±2 neighbours preload their previews only (never a full develop for a neighbour).
- **AC-RAW-6 Info panel.** EXIF (camera, lens, exposure, ISO, date) shows in the info panel as for
  JPEG.
- **AC-RAW-7 Lazy and light.** rawler is not touched until the first RAW opens (cold start and idle
  RAM unchanged: measure before/after); dependency justified (purpose, size, license
  GPL-compatible, `default-features = false`).
- **AC-RAW-8 Open with.** The installers register the RAW extensions for Open with (Inno, MSIX,
  `.desktop`), like the other formats.

## Tests and evidence

A test per AC naming it; small RAW fixtures generated or freely licensed (record source + license
in `scripts/fixtures.sh` / test README; never commit large camera files); perf numbers in
`docs/perf.md` (preview open, full develop time, cold start, idle RAM before/after); goldens of a
RAW in the viewer (Daylight + Sapphire, LTR + RTL) compared with the design render
`IMG_*.NEF`.

## Out of scope

Editing / white balance controls; RAW thumbnails in the library grid (library PR); a helper
process for crash isolation (ADR 0005 says: only if damaged files ever crash it).
