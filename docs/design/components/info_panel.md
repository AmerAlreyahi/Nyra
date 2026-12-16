# info_panel

## Purpose

A slide-over panel with everything known about the current item: file, image/video properties,
camera EXIF, location, tags, albums, rating, histogram. Used in the Viewer (current image), the
Player (current file, tracks), and the Library (the focused or selected items: a summary for
multi-select).

## Anatomy

```
                                     ╭───────────────────────────────╮  floating_card r18,
                                     │ Info                     (⇤)(✕)│  380 wide, 12 from the end
                                     │───────────────────────────────│  edge and top/bottom
                                     │ IMG_2041.HEIC              ✎  │  (CARD_HEADING, mono name)
                                     │ ★★★★☆   ♡   [tag ✕] [+ Tag]   │
                                     │ ▁▂▃▅▇█▆▄▂▁ histogram 64 high  │  R/G/B/L at 35 % alpha
                                     │ FILE                           │  SECTION caption (text_sub)
                                     │ Taken      14 Jun 2025 18:42   │  META key / ROW_TITLE value
                                     │ Size       4032 × 3024 · 3.1 MB │  (mono numbers)
                                     │ Path       D:/Photos/2025/…  ⧉ │
                                     │ CAMERA                         │
                                     │ Pixel 8 Pro · f/1.7 · 1/120 · ISO 64 · 6.9 mm │
                                     │ LOCATION                       │
                                     │ 31.9539, 35.9106  [Open in map ↗] │
                                     │ ALBUMS                         │
                                     │ [Summer 2025] [+ Add]          │
                                     ╰───────────────────────────────╯
```

- Header 40 (`size::HEADER`): title `PAGE_TITLE`, **dock toggle** (`panel-right`: "Dock" pushes
  the media instead of covering it) and close.
- Sections use `section` captions (`SECTION` role, but in `text_sub`; spec §8.3), rows as
  `setting_row`-style key/value: key column 96 wide (`META`, `text_sub`), value `ROW_TITLE`,
  numbers mono. Long values ellipsise in the middle (paths: `D:/Photos/…/IMG_2041.HEIC`) with a
  copy button on hover.
- The location "Open in map" is an **external link** (network, user-triggered; Phase 4 map is
  opt-in).
- Video adds: Duration, Codec (`HEVC Main10 · 3840 × 2160 · 59.94 fps · HDR10`), Bitrate, Audio
  tracks list, Subtitle tracks list, Chapters. Audio adds: Artist, Album, Track, Genre, Year,
  ReplayGain, Codec.
- Multi-select (Library): "12 items · 384 MB · 14 Jun – 2 Jul 2025", shared tags/albums as
  chips (tri-state: on all / on some (dashed) / none), rating sets all.

## Kit primitives

`slide_over` (380, from the end edge, over the window), `edge_slide` (the slide motion),
`floating_card`, `section`, `setting_row` layout, `chip` (tags, albums), `icon_button`,
`divider`, `field::input` (rename inline, tag add), `scroll`. **NEW**: histogram canvas widget
(computed off the UI thread from the preview), dock mode.

## Sizes and tokens

| Part | Value |
|---|---|
| Width | `slide_over::WIDTH` 380. Not resizable in v1. |
| Inset | 12 (`settings::GUTTER`) from the end, top and bottom edges. Over media: `media::CARD_EDGE`. |
| Padding | `space::PANEL` 12; sections 18 apart (`SECTION_GAP`) |
| Histogram | 64 high, full inner width, `track` background, channels R `#f87171`, G `#4ade80`, B `#60a5fa` at 35 % (NEW colours, theme-independent) and luminance `text_sub` at 60 % |
| Docked | The media area becomes window − 380 − 24, and the image refits (one refit, no animation of the image). |

## States

| State | Look |
|---|---|
| Closed | Not built (no cost). |
| Open (overlay) | Slides over the media; chrome auto-hide is suspended while open. |
| Docked | Same card, the media resized beside it. Persisted. |
| Hover | Rows: `hover` wash, copy button appears on copyable values. |
| Focused | Kit shade on the focused stop (rows with actions, chips, buttons). |
| Disabled | Values unknown: the row is omitted (not "Unknown"). If a whole section is empty, it is omitted. |
| Loading | Fields come from the DB at once. Slow parts (histogram, full EXIF for an unindexed file) show a `track` block of the final size (64 for the histogram, one line per expected row), filled when ready. No spinner. |
| Error | Metadata unreadable: one `NOTE` line in `text_sub` "Couldn't read details from this file" and the file section only. |

## Keyboard

**I** toggles (opens with focus on its first stop when opened by keyboard; by mouse, focus stays
on the media). **Esc** closes it (when focus is inside, or as the first Esc in the Viewer). Tab
walks its stops. **F2** in the panel focuses the name field. **Shift+I** toggles dock. Media keys
keep working while the panel has focus, except Space, ← and → when a text field has focus.

## RTL

Slides from the **left** (end edge in RTL). Key column on the right. Values that are numbers,
paths, codecs and coordinates are isolated LTR and aligned to the start (right) of the value
column. The histogram is **not mirrored** (dark → light runs left → right, as with the scrubber:
a measurement axis).

## Motion

Open `PANEL_OPEN` 220 ms `Out` (slide from the edge, `edge_slide`), close `PANEL_CLOSE` 180 ms
`In`. Dock toggle: the media refits once at the end of the slide (no continuous reflow). Reduced
motion: appears and disappears at once.

## Accessibility

Region "Info", heading levels for sections. Every copy button is named "Copy path". The star
rating is a radio group of 0–5 with keys 0–5.

## Open questions

1. Is the histogram worth it in v1 (cost: an extra pass over the preview)? Proposed: yes for
   images, computed lazily on panel open.
2. Docked by default on wide windows (≥ 1600 px)? Proposed: remember the last choice; default
   overlay.

## Implemented (review PR 1, `crates/lucidra-kit/src/info_panel.rs`)

- **Placement:** over media the panel starts **below the top bar** (48 px), not 12 px from the
  top, so the caption buttons stay reachable; 12 px from the end and bottom edges. The next
  edge button moves clear of it. Docked: the image refits into window − 380 − 24.
- **Rows** (Viewer): File (Taken, Size = `4080 × 3072 · 3.1 MB`, Path cut in the middle + copy),
  Camera (model, one Exposure line `f/1.7 · 1/120 s · ISO 64`), Location (place, coordinates,
  Open in map), Tags, Albums. Lens and a separate Dimensions row were dropped so the panel fits
  800 px without scrolling.
- **Rating:** set stars and the favourite are drawn filled in `accent`; unset ones are outlines
  in `text_sub` (3:1 as graphics; `text_muted` is not).
- **Histogram:** `Histogram::of_rgba` (64 bins, square-root scaled, a light 3-tap smoothing),
  R/G/B filled at 35 %, luminance as a 1.5 px line in `text_sub` at 60 %, on `track` with
  radius 10. Not mirrored. `None` = the empty block of the final size (loading).
