# Spec RAW: camera RAW photos in the viewer (v0.1.0)

Phase 1 (PLAN.md §8, v0.1 "Formats per ADR 0005"); out-of-scope item 2 of
`docs/specs/image-viewer.md`. Decoder choice: ADR 0005 (rawler, embedded preview first, full develop on zoom), run
**out of process** since ADR 0017 (the `lucidra --raw-helper` child: a hostile file kills only the
helper).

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
- **AC-RAW-7 Lazy and light.** rawler is not touched, and no helper process is spawned, until the
  first RAW opens (cold start and idle RAM unchanged: measure before/after); dependency justified (purpose, size, license
  GPL-compatible, `default-features = false`).
- **AC-RAW-8 Open with.** The installers register the RAW extensions for Open with (Inno, MSIX,
  `.desktop`), like the other formats.

- **AC-RAW-9 Library thumbnails.** Given a RAW in the library, its tile shows the smallest
  embedded preview whose long side covers the tile (320 px), fitted to it; never a sensor develop.
  A RAW with no preview that big keeps the placeholder (`Unsupported`, no error card). Thumbnails
  run in their own helper process, so one never delays the viewer's current image (measured:
  docs/perf.md) and a crash in one never reaches the viewer's helper.
- **AC-RAW-10 Crash safety.** Given a RAW that crashes, loops or exhausts memory in `rawler` (the
  committed inputs in `crates/lucidra-media/tests/fixtures/raw-crash/`), only the helper dies: the
  app shows the friendly Damaged card, the next RAW opens on a fresh helper, the helper's pid
  changes (test asserts it). The helper has a memory cap, a wall-clock timeout (5 s open and
  thumbnail, 15 s develop), a cleared environment, a private temp directory, and exits when its
  parent dies. The current image goes before neighbours in the helper's queue; cancelling stops
  the running request with a Cancel frame and leaves the helper warm; the helper is killed only on
  timeout or crash.

## Tests and evidence

A test per AC naming it; small RAW fixtures generated or freely licensed (record source + license
in `scripts/fixtures.sh` / test README; never commit large camera files); perf numbers in
`docs/perf.md` (preview open, full develop time, cold start, idle RAM before/after); goldens of a
RAW in the viewer (Daylight + Sapphire, LTR + RTL) compared with the design render
`IMG_*.NEF`.

## Out of scope

Editing / white balance controls. (RAW thumbnails and the crash-isolation helper were out of scope
until round 3; the owner brought both into v0.1.0, AC-RAW-9 and AC-RAW-10.)
