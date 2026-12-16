# Screen inventory (PLAN §16.4)

Every screen is rendered **from real kit code with static mock data** (no engine, no disk, no
mpv) by the offscreen golden renderer. Each is rendered in **Daylight + Sapphire × LTR + RTL × 1×
+ 2×**, so 8 PNGs per state, to `design/screens/<screen>/<state>/<theme>-<dir>@<scale>.png`
(for example `design/screens/viewer/toolbar/sapphire-rtl@2x.png`).

- **Window size: 1280 × 800 logical** for every screen, unless the table says otherwise. The mini
  player renders at its own size. A 1920 × 1080 render is added for the layout-defining
  states marked ◆ (4 in PR 1, 2 in PR 2), to check the grid in spec §10.
- **Accent: option A (Iris)** until the owner chooses (`design/brand/README.md`). **Logo: option
  A.**
- **Density:** comfortable. One compact render each for Library timeline and Player controls
  (Sapphire, LTR, 1×) to show the deltas.
- **Player chrome** is Sapphire in both themes (spec §9.4). The Daylight renders of the Player
  still differ in the title bar and any non-media surface.

## Review PR 1 — Viewer and Player

| Screen / state | Key content | Components | Mock data |
|---|---|---|---|
| **viewer/toolbar** ◆ | Landscape photo filling the window, top bar (back, title pill `IMG_2041.HEIC 3 / 128`, info, more, caption buttons), `‹ ›` edge buttons, floating toolbar, both scrims | floating_toolbar | M1 photo (landscape, high-key white sky: checks the card edge over white), M2 folder of 128 siblings |
| viewer/zen | Same photo, no chrome at all, cursor hidden | — | M1 |
| viewer/portrait-dark | Portrait photo letterboxed on the stage, toolbar visible (checks the canvas colour beside media and the card over a dark image) | floating_toolbar | M3 portrait low-key photo |
| viewer/info | Info panel open (overlay) with every section incl. histogram, rating 4, two tags, one album, GPS | info_panel | M1 + M4 EXIF (Pixel 8 Pro, f/1.7, 1/120, ISO 64, 6.9 mm, 31.9539, 35.9106) |
| viewer/info-docked | Panel docked, image refitted beside it | info_panel | M1 |
| viewer/zoom-100 | 100 % zoom on a detail, zoom readout `100%`, zoom menu open | floating_toolbar | M5 24 MP photo |
| viewer/transparent | PNG with alpha on the checker background | floating_toolbar | M6 transparent PNG logo |
| viewer/error | Error card "Can't open this image" in the stage, toolbar shown | floating_toolbar, kit error_card | M7 corrupt file name |
| viewer/loading | Placeholder at final aspect with dominant colour, zoom readout `—` (≥ 400 ms state, spinner not shown: the preview is expected) | floating_toolbar | M1 aspect + dominant colour |
| **viewer/compare-2up** ◆ | Two near-identical photos, sync on, labels with a differing size highlighted, Best chip hidden (viewer mode) | compare_view, floating_toolbar | M8 pair (4032×3024 3.1 MB vs 4032×3024 2.9 MB) |
| viewer/compare-4up | 4 photos, pane C focused (ring) | compare_view | M8 + 2 more |
| **player/controls** ◆ | 16:9 film frame, controls card (scrubber with chapters and buffered, transport, title, volume, CC on, speed `1×`), scrims | floating_toolbar, scrubber | V1 frame (bright daylight scene), V2 metadata: "Episode 3 · The Pass", 01:48:02, at 00:12:41, 6 chapters, buffered to 00:20:00 |
| player/hidden | Same frame, no chrome, subtitle line visible at low position | — | V1 + subtitle text (EN; in RTL renders an Arabic subtitle line) |
| player/scrub-hover | Hover preview at 00:41:07 with chapter title, hover line, handle | scrubber | V1, V3 seek thumbnail |
| player/subtitles-menu | CC menu open upward: Off, English (SDH) ✓, العربية, Load file…, divider, Delay 0.0 s, Size | floating_toolbar | V4 track list |
| player/audio-menu | Audio track menu: English 5.1 ✓, Commentary 2.0 | floating_toolbar | V4 |
| player/resume | Resume card over the first frame with countdown line | floating_toolbar, button | V2 saved position 0:41:07 |
| player/ab-loop | A-B band on the scrubber, `A–B` chip on | scrubber | V2 A = 00:10:00, B = 00:11:30 |
| player/error | "Can't play this video" error card, play disabled | floating_toolbar, error_card | V5 bad codec name |
| player/narrow | Window 720 × 480: end cluster collapsed into `⋯` | floating_toolbar | V1 (**720 × 480**) |
| **mini-player/video** | PiP with hover chrome (back, close, transport, thin scrubber) | mini_player | V1 (**400 × 225**) |
| mini-player/video-rest | PiP, chrome hidden | mini_player | V1 (**400 × 225**) |
| mini-player/audio | Audio mini: art, title, artist, transport, progress | mini_player | A1 track (**360 × 88**) |
| **player/now-playing** ◆ | Art, title, artist · album, scrubber, transport, queue card with current row | now_playing | A1 album art (generated gradient + shapes, no third-party art), A2 queue of 24 tracks with mixed EN/AR titles |
| player/now-playing-narrow | 1000 × 700: queue collapsed to a toggle | now_playing | A1, A2 (**1000 × 700**) |
| player/now-playing-empty | "Nothing playing" empty state | empty_state | — |
| shortcuts | `?` sheet over the Player (modal) listing Player and Viewer keys with keycaps | kit modal, keycap | spec §10.3 table |

## Review PR 2 — Library, Organise, Settings + onboarding, Sources

| Screen / state | Key content | Components | Mock data |
|---|---|---|---|
| **library/timeline** ◆ | Shell (title bar with filter bar, nav card, content card), justified grid with 3 date sections, rail with 2019–2025, badges (video duration, RAW, stack, favourite), one tile with a continue-watching line | media_grid, timeline_rail, filter_bar | L1: 240 generated thumbnails (solid/gradient fields with simple shapes, varied aspects incl. 32:9 and 9:16), dates Jun 2025 → 2019, place names (Amman, Aqaba, Petra) |
| library/timeline-square | Same in square layout, compact density | media_grid | L1 |
| library/timeline-loading | Mixed placeholders (dominant colours) and arrived thumbnails, indexing status pill | media_grid | L1 with half the thumbs missing |
| library/folders | Folder tree view: breadcrumbs, folder tiles then files; one root offline (greyed + banner) | media_grid, empty_state (banner) | L2 tree: Pictures/2025/Trip, NAS (offline) |
| library/albums | Album covers grid with names and counts | media_grid (cover variant) | L3: 9 albums |
| library/smart-albums | Built-ins (Ultrawide, Screenshots, Videos, Panoramas, Portraits, 4K+, Recently added, Large files, Continue watching) + one user album | media_grid (cover variant) | L3 |
| library/search | Query `is:ultrawide tag:wallpaper`, chips, autocomplete open on `camera:` values, results count, Save as smart album | filter_bar, media_grid | L1 + L4 camera list |
| library/search-error | Invalid token underlined, WARN chip | filter_bar | `rato:>2` |
| library/no-results | Zero results empty state | empty_state | query `type:video ratio:>3.4` |
| library/selection | 12 selected, checkboxes, selection action bar | media_grid, floating_toolbar | L1 |
| library/info-multi | Info panel for a multi-selection (tri-state tags) | info_panel | L1 |
| library/empty-first-run | No folders: "Add your first folder" | empty_state | — |
| library/trash | Trash view: items with "Deletes in 12 days" captions, Restore / Empty trash | media_grid, empty_state | L5: 14 trashed items |
| library/music | Artists → albums grid, audio tiles with captions | media_grid | A2 + 12 generated covers |
| library/videos | Continue watching row + by-folder grid | media_grid | V2 set of 20 with progress |
| **organise/duplicates** ◆ | Group list + 2-up compare with Best chip and keep group, header with space to free | compare_view, media_grid | D1: 214 groups summary, current group M8 |
| organise/duplicates-intro | Intro card with similarity segmented and Scan | kit segmented, button | — |
| organise/duplicates-none | "No duplicates found" | empty_state | count 12,408 |
| organise/wallpaper | 3 monitors (32:9 primary + 2 × 16:9 rotated one portrait), rule card for the primary, preview strip | media_grid (strip), filter_bar (query field) | W1: monitor layout, L1 ultrawide subset |
| organise/wallpaper-unsupported | Unsupported desktop card | empty_state | DE name "Unknown Wayland compositor" |
| organise/storage | Storage insights: size by type (bar), by year, largest videos list, duplicates total | kit progress, side_panel rows | S1 sizes |
| settings/<page> | Every page: General, Appearance (theme, accent preview, density, reduce motion), Viewer, Player, Library (folders), Shortcuts, Privacy, Extensions (empty), About | kit setting_row, segmented, switch, dropdown, choice_card | Settings values |
| onboarding/1-welcome | Logo, name, language (EN/AR) and theme choice cards | kit choice_card | — |
| onboarding/2-folders | Suggested folders with switches, Add folder… | kit setting_row | Pictures, Videos, Music, Desktop |
| onboarding/3-ready | Summary + Start | button | — |
| sources/connect | Placeholder page: Immich / Navidrome / Jellyfin cards with "Connect" (disabled: "Coming in v0.5") and the privacy note | kit choice_card, empty_state | — |

## Mock data rules

- **No third-party photos or album art** in the repo: mock media is **generated** (gradients,
  geometric shapes, noise) by a small script in `crates/lucidra-kit` test support or `scripts/`.
  The aspect ratios and dominant colours are realistic.
- File names, cameras and places are realistic and include **Arabic names** (`رحلة العقبة.jpg`,
  an Arabic subtitle line, Arabic track titles) to exercise bidi in both directions.
- Numbers use Western digits in both languages (spec §6.3).
- The video frame V1 and seek thumbnails V3 are generated images too (a bright "outdoor" gradient
  scene, so the scrims and card edges are tested against light content).

## Render count

PR 1: 27 states × 8 = 216 PNGs, + 4 ◆ states at 1920 × 1080 (2 themes × LTR × 1× = 8), + 1
compact Player render. PR 2: 34 states × 8 = 272 (each Settings page counted as one state), + 2 ◆
× 2 = 4, + 1 compact timeline. The PR description shows one contact sheet per screen (all
8 variants), not 200 inline images.
