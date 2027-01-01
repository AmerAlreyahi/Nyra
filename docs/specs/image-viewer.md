# VIEW — the image viewer (Phase 1 → v0.1)

- Status: built, in review (builder, branch `claude/image-viewer`, based on `claude/sleepy-cannon-e4uhiu`).
- Plan: PLAN.md §8 Phase 1, §2 budgets, §4.2 threads, §4.3 rendering, §5.3 UX rules. Decisions:
  ADR 0005 (decoders), ADR 0011 (image pipeline), ADR 0008 (glass: flat fallback here, see below),
  ADR 0009 (title bar). Design: kit renders `design/screens/viewer-*/` (16 states), canvas
  `design/canvas/Viewer*.dc.html`, `docs/design/flows/01-open-file-view-next.md`,
  `docs/design/components/{floating_toolbar,info_panel,empty_state}.md`, design spec §9 (chrome),
  §10.3 (keys).
- Test names carry the criterion: `ac_view_<n>_…` (Rust tests) and `AC-VIEW-<n>` in comments.

## What the owner gets

Double-click a photo in Explorer / Files (or `lucidra photo.jpg`, Ctrl+O, a drop on the window):
Lucidra opens it full-window, sharp at screen size within the budget, and ← / → walk the rest of
its folder in the order its window shows it, with no visible load. Zoom, pan, rotate, flip, zen, fullscreen and the
info panel (file, camera, location, histogram) work from the keyboard and the floating toolbar, in
both themes and in Arabic (RTL). A file that does not open shows a friendly card; the others still
open.

## Acceptance criteria

Each criterion: Given / when / then. Numbers are budgets that block the merge (AGENTS.md).

**AC-VIEW-1 Open.** Given Lucidra is starting or running, when the user opens an image by a command
line argument (`lucidra <file>`, which is also how the OS's "Open with" and file associations call
it), Ctrl+O (one dialog for images and audio: images open in the Viewer, audio goes to the player as
before), or a drop on the window, then the Viewer shows that image full-window. A folder argument
opens its first image (AC-VIEW-2's order). Audio arguments and drops go to the player (AC-AUDIO-1). A
file of an unknown type shows the "can't show .xyz files yet" card. The Windows installers (Inno
Setup and MSIX) declare Lucidra as an "Open with" handler for every supported extension; the Linux
`.desktop` file declares the MIME types. The dialog, the folder listing and every read are off the UI
thread.

**AC-VIEW-2 Browse the folder.** Given an open image, its folder's supported images are listed off
the UI thread, in the order the file manager shows the folder in (owner, 2027-01-01):

- **Windows:** the Explorer window (or tab) open on the folder is asked for its files as it lists them,
  whatever its sort. Two windows on one folder: the one the opened file is chosen in. Files it does not
  list come last. No window on the folder: by name. A window shown in groups does not say their order,
  so Nyra puts the files into the groups itself, by the property it groups by. It can for a property with
  plain values (type, camera, rating). Windows' own ranges (dates, sizes, A to H) come out right when the
  window sorts by the same property; else the files keep the window's sort without the groups.
- **GNOME (Ubuntu's Files):** the sort Files keeps for the folder, else its default (Downloads: newest
  first), by size, type, date or name, up or down. Files gives no list, so Nyra sorts by the same rule:
  types and a few names with signs in them can stand elsewhere.
- **macOS and other desktops:** by name. Neither says how a folder is shown.

By name is natural (`IMG_2` before `IMG_10`, case-insensitive, Arabic names by code point). A photo
opened inside Nyra keeps the order of the page it was opened from. → / ← go to the next / previous (mirrored in RTL: ← is next, as seen), Home / End to the
first / last, the edge buttons do the same; the title pill shows `name i / n`. At the ends there is
no wrap: the button is dimmed and the key does nothing. A single file shows no edge buttons and no
counter.

**AC-VIEW-3 Preload and cancel.** Given image *i*, images *i ± 1* and *i ± 2* are decoded at screen
size and uploaded (iced `image::allocate`) on the decode pool (`available_parallelism − 1` threads,
at least 1) in priority order (current, ±1, ±2); stepping to a preloaded neighbour shows it in the
next frame (≤ 16 ms perceived; measured as the update + view time of the step). Every job carries a
cancel ticket: a job for an image that left the ±2 window is cancelled before it starts (skipped) or
between its stages; results of cancelled or older generations are dropped. Decoded images outside the
window stay in an LRU with a memory budget (256 MB of pixels) for going back; the current image is
never evicted.

**AC-VIEW-4 Progressive display.** Given an image opens, then in this order and never blank or
shifting: (a) a placeholder at the image's final aspect (from the header, read first; a `track` block)
with the zoom readout `—`; (b) the embedded EXIF preview when the file has one; (c) a screen-sized decode
(libjpeg-turbo DCT scaling for JPEG: the smallest scale that still covers the stage in device pixels;
other formats decode whole and are halved down to the stage); (d) the full-resolution decode, only
when the zoom asks for more pixels than (c) has. Each level replaces the previous one only once it is
uploaded. Budget: a 24 MP JPEG is visible (b or c) ≤ 150 ms after the open (PLAN.md §2), measured
with `--self-test-image` (see `docs/perf.md`).

**AC-VIEW-5 Zoom and pan.** The wheel zooms about the pointer (one notch = one step of the ladder
1 %…3200 %), + / − step from the shown zoom, `0` fits, `1` shows 100 %, `2` 200 %, the readout opens the zoom
menu (Fit, Fill, 100 %, 200 %), a double-click toggles fit ↔ 100 % about the pointer. Drag pans; the
pan is clamped so the image never leaves an empty gap where it is larger than the stage, and it is
centred where it is smaller. Fit never enlarges a small image past 100 %. The readout shows the effective zoom (`89%`). While the image is larger
than the stage the minimap shows the part in view (bottom end corner). Fit zoom is kept when stepping
to another image; a custom zoom resets to fit.

**AC-VIEW-6 Orientation, rotate and flip.** EXIF orientation 1–8 is applied when decoding (every
level, the preview included). R / Shift+R rotate the view 90° clockwise / counter-clockwise, the flip
button mirrors it horizontally; the view transform is per image for this session and is never written
to the file (rule 6: originals are never modified).

**AC-VIEW-7 Chrome, zen, fullscreen.** The chrome (top bar, edge buttons, toolbar, scrims) hides
after 2 s without pointer movement (`CHROME_IDLE`), never while the pointer is over it, a menu or the
info panel is open, or an error card is shown; pointer movement or a key that is not a pure navigation
key brings it back. `Z` (or a click on a fitted photo) toggles zen (chrome and pointer stay hidden until `Z`, `Esc` or any
pointer movement beyond 3 px brings the chrome and the pointer back; idle then hides both again). `F` toggles fullscreen; `Esc` closes the menu, then the info panel,
then leaves zen, then leaves fullscreen; it never closes the Viewer. `Alt+←` and the back button
return to the library page. Idle CPU is 0 when nothing changes: the only clock is a 250 ms beat that
runs while the chrome is shown and waiting to hide, and stops once it hides.

**AC-VIEW-8 Info panel.** `I` (or the toolbar's Info) opens the panel over the media (its docked
mode, `Shift+I` and the Dock button were removed by the owner, 2026-12-07); `Esc` or its close
button closes it. It
shows the name, the histogram (computed on the decode pool from the screen-sized pixels), **File**
(Taken, Size `W × H · N MB`, Path with Copy), **Camera** (model, `f/… · 1/… s · ISO …`, focal
length) and **Location** (coordinates), each read from EXIF off the UI thread. Unknown rows and empty
sections are omitted (never "Unknown"). Open / docked is remembered.

**AC-VIEW-9 Formats.** JPEG, PNG, WebP, GIF (first frame), BMP, TIFF, ICO, TGA, QOI, JXL and SVG
decode in every build; AVIF behind the `avif` cargo feature (the system's dav1d: decoded and tested
in CI on Linux; the shipped builds get it with the HEIC/AVIF bundling PR, because linking a
distribution's libdav1d would tie the binary to that distribution's soname). Images with alpha sit on the checker stage. Every
format has a decode test on a tiny fixture generated in the test.

**AC-VIEW-10 Errors.** A file that does not decode (damaged, truncated, 0 bytes, permission denied,
gone) shows the kit error card "Can't open this image" with the cause and **Show in folder**; ← / →
still work and the toolbar stays (zoom dimmed). Nothing panics: a panic in a decoder is caught on the
worker and reported as that file's error.

**AC-VIEW-11 Keyboard, RTL, themes, strings.** Every action has a key (§10.3: ← → Home End + − 0 1 R
Shift+R I Shift+I Z F Esc Alt+←) and a tooltip naming it; the `?` sheet lists the Viewer keys. Strings
are in English and Arabic; goldens cover Daylight and Sapphire, LTR and RTL.

**AC-VIEW-12 Smoke and numbers.** `lucidra --self-test-image <file>` decodes the file through the
same pipeline (header → preview → screen → full) without a window, prints `PERF` lines and exits 0
(1 on a decode error); CI runs it on a generated JPEG on all three OS. Measured numbers are in
`docs/perf.md`.

## Out of scope (later PRs, in this order)

1. HEIC / HEIF (libheif + libde265 static, Windows via vcpkg) and AVIF on Windows — bundling is not
   ready (ADR 0005 consequences); one PR for both.
2. RAW (rawler: embedded preview first, develop on zoom; +4.3 MB, ADR 0005).
3. Colour management: embedded ICC profiles converted to sRGB (`moxcms`, pure Rust). This PR shows
   pixels as sRGB (most camera and phone JPEGs are sRGB; Display-P3 phone photos look slightly
   flat). Decision in ADR 0011 §7.
4. Animated GIF / WebP / APNG / JXL playback (first frame here).
5. Tiled rendering for images above 64 MP (ADR 0011 §6: here the full level is capped at 8192 px on
   its long side, so a 96 MP photo shows sharp at fit and up to ~70 % zoom).
6. Compare view (2-up / 4-up), slideshow, favourites, rename (F2), move to trash with Undo, set as
   wallpaper, copy image, "Open with…", rating, tags, albums, "Open in map" (library and organise PRs).
7. Single-instance forwarding (a second `lucidra photo.jpg` opens a second window today).
8. Smooth animated zoom (`ZOOM` 160 ms), pinch-zoom and swipe, chrome fade (iced 0.14 has no group
   opacity: the chrome is shown or hidden, as the kit already does).
9. Settings › Viewer (default zoom, background, wrap at the ends, preload count, cache size, always
   show controls).
10. Liquid Glass chrome (ADR 0008): built since in `docs/specs/chrome-and-scale.md` (2026-12-07):
    every floating widget is the kit's one chrome surface, real glass on wgpu.
11. Folder refresh / file watching: the listing is read once per open; a file added later does not
    appear until the folder is opened again, and a file deleted while its pixels are cached keeps
    showing them until it leaves the LRU (breaker 8; `notify` watcher with a debounce, later).
12. Several paths on the command line or an "Open with" multi-selection: the first opens, the rest
    are named on stderr (ponytail in `main.rs`).

### Limits this PR enforces (review and breaker fixes, `docs/reviews/2026-12-06-image-viewer.md`)

- Files: regular files only (FIFOs, devices refused before they are opened), at most 512 MB.
- Memory: every decode reserves its file and its decode (estimated from the header) from a shared
  1.5 GiB budget and waits while others hold too much; one larger job runs alone.
- An `image` decode whose RGBA8 result passes 1 GiB (e.g. 18000² RGB) and a JPEG XL above ≈ 50 MP
  (jxl-oxide renders in f32) are refused as "too large" from their headers.
- SVG: gzip (`.svgz` named `.svg`) is "can't show .svgz"; nesting deeper than 256 elements and DTD
  entities holding markup are refused; `<image href>` takes only `data:` rasters (≤ 64 MB decoded),
  never a file; reported sizes are clamped to 65535 px.
- JPEG: progressive scans capped at 500; a truncated file shows what it has, DCT-scaled.
- EXIF thumbnails: ≤ 1024 px, the aspect checked from the header before decoding.
- The window keeps no full level for a neighbour (it goes back to its screen level) and no entry
  without pixels outside the ±2 window; an error is tried again on a later visit.
- Real-GPU upload burst (breaker 10, seen only on lavapipe): `docs/manual-tests/viewer.md` step 7b.

## Differences from the designs (and why)

Compared element by element: goldens `crates/lucidra-app/tests/fixtures/viewer-*` against
`design/screens/viewer-*` (same window size 1280 × 800, same themes and directions).

| Design | Here | Why |
|---|---|---|
| Toolbar: favourite, compare, slideshow, trash, more | Same places, dimmed (`None`), tooltips kept | Their features are out of scope (list above); dimmed in place keeps the layout the owner approved and nothing moves when they arrive. Owner: dimmed or hidden? |
| Info panel: rename pencil, rating, favourite, Tags, Albums, "Open in map" | Not shown | Library features (Phase 3/4); a dead button is not allowed. Name, histogram, File, Camera, Location are as designed |
| Info panel: Camera as `model` + `f/1.7 · 1/120 s · ISO 64` rows | Same, plus a Focal length row when known | Design text (`info_panel.md`) lists the focal length; the render had no room for it |
| Location: place name ("Amman, Jordan") | Coordinates only | Reverse geocoding needs a network service or a gazetteer; no network by default (rule 4) |
| Zoom menu: Fit, Fill, 100 %, 200 %, Custom… | Without "Custom…" | A typed zoom field is not built yet; wheel and +/− reach any step |
| Loading: placeholder in the photo's dominant colour | A `track` block at the final aspect | The dominant colour is only known after a decode; the EXIF preview (when present) replaces it right after the header |
| Error card: "Open with…" beside Show in folder | Show in folder only; the decoder's words go to the log, not behind "Show details" (the design's card has none) | "Open with…" needs the OS dialog per platform (later) |
| Window rim (ADR 0009, 1 px when not maximised) | Goldens drawn maximised, like the design renders | The rim belongs to the window, not the Viewer; unmaximised it shows as on every page |
| Info panel's path ellipsis, dates | As the design (`D:/Photos/2025/Aqa…041.HEIC`, `14 Jun 2025, 18:42`, Arabic month names) | — |
| Design renders at 1x and 2x | App goldens at 1x only | 2x photo states are ~2.7 MB each; the kit renders keep the 2x reference |
| Chrome fades 150 / 200 ms | Shown / hidden at once | iced 0.14 has no group opacity (kit note in `floating_toolbar.rs`) |
| Glass chrome (ADR 0008) | Liquid Glass chrome, one standard widget (`docs/specs/chrome-and-scale.md`, its differences table) | Owner 2026-12-07 |
| Info panel docked (`viewer/info-docked`, Dock button, `Shift+I`) | Removed: the panel floats over the media only | Owner 2026-12-07: "wtf is that, please remove it, this isn't logic" — owner-removed |
| Empty viewer (`viewer-empty`) | Shown when an opened folder has no images | The Viewer only opens with a file; with no file Lucidra starts on the library |
| Info panel's Path row (RTL render): `D:/Photos/2025/A…041.HEIC` | `D:/Photos/2025/Aq…عقبة.jpg` | The golden shows the path of the file it names (`رحلة العقبة.jpg`); the design's RTL render names one file and shows another's path |
| Fixture file names `IMG_2041.HEIC` (LTR render), `.NEF` | Kept as in the design | Cosmetic: the goldens copy the design's names; this build cannot open HEIC / RAW (out of scope 1–2) |
| — | HiDPI: the first screen level is decoded at scale 1 when a file is opened before the window reports its scale factor, then again at 2× | Shows the photo sooner (no blank while the window comes up); a second decode at the right scale refines it. Deferring would delay every open on a 1× display |

## Test map

| Criterion | Tests |
|---|---|
| AC-VIEW-1 | `lucidra-media` `image::format::tests::ac_view_1_*`; app `viewer::tests::ac_view_1_*` (routing images / audio / unknown, folder argument), `main.rs` argument parsing; installers in `ci.yml` |
| AC-VIEW-2 | `image::natural::tests::ac_view_2_*`, `image::folder::tests::ac_view_2_*`; `lucidra-platform` `folder_order::tests::*` (what Files keeps), `tests/folder_order_windows.rs` (a real Explorer window); app `ac_view_2_*` (keys, ends, RTL mirror) |
| AC-VIEW-3 | `image::pool::tests::ac_view_3_*` (priority, cancel before start, cancel between stages, panic caught), `image::cache::tests::ac_view_3_*` (LRU budget, pinned); app `ac_view_3_*` (window ±2, stale results dropped) |
| AC-VIEW-4 | `image::decode::tests::ac_view_4_*` (header, EXIF thumbnail, DCT scale choice, halving); app `ac_view_4_*` (a level replaces the previous only when allocated); `docs/perf.md` |
| AC-VIEW-5 | app `viewer::zoom::tests::ac_view_5_*` (fit, fill, ladder, zoom about a point, pan clamp, minimap rect) |
| AC-VIEW-6 | `image::orient::tests::ac_view_6_*` (orientations 1–8 on a 2 × 3 pattern, and on generated JPEGs with an EXIF orientation tag) |
| AC-VIEW-7 | app `ac_view_7_*` (idle hide, never while hovered / menu / panel / error, zen, Esc order, no clock when hidden) |
| AC-VIEW-8 | `image::meta::tests::ac_view_8_*` (EXIF read from a generated file); app `ac_view_8_*`; goldens `viewer-info-*`, `viewer-info-docked-*` |
| AC-VIEW-9 | `image::decode::tests::ac_view_9_*` (one per format, generated in the test; AVIF with `--features avif`) |
| AC-VIEW-10 | `image::decode::tests::ac_view_10_*` (0-byte, truncated, junk); `pool` panic test; golden `viewer-error-*`; the review and breaker tests (`b1_*`, `b2_*`, `s1_*`–`s7_*`, `breaker1_*`–`breaker9_*`, `nit_*`; map in `docs/reviews/2026-12-06-image-viewer.md`) |
| AC-VIEW-11 | `i18n::tests::*` (every string in both languages); goldens `viewer-*` Daylight / Sapphire × LTR / RTL |
| AC-VIEW-12 | CI smoke `--self-test-image` (all OS); `docs/perf.md` |
