# CHROME + SCALE — one floating widget over media (real Liquid Glass) and Interface size

- Status: built, in review (builder, branch `feat/chrome-and-scale`, based on
  `claude/sleepy-cannon-e4uhiu`). Not pushed.
- Owner requests (2026-12-07, with a screenshot of the Viewer on Windows):
  1. "We can't use many widget looks, we have to standardise. In the Viewer the bottom-middle
     toolbar doesn't have blur, isn't the same roundness and look as the other floating widgets
     (title pill, window buttons, prev/next edge buttons, minimap) — I disliked that; the others
     are good. Also the blur isn't working perfectly: it's dimming/transparency, not Liquid Glass."
  2. "I want the size to be based on the screen and screen size: on 2880×1800 at 200 % (logical
     1440×900) vs 1920×1080 at 100 % it doesn't have the same size feeling."
  Later the same day (coordinator relay): remove the info panel's docked mode; no tooltips on
  familiar controls; the glass face follows the theme (light themes → light glass, dark labels);
  glass stays over media only; motion uses the kit's tokens.
- Decisions: ADR 0008 (Liquid Glass, amended 2026-12-07 with the implementation and its cost).
  Code: `crates/lucidra-kit/src/{chrome.rs,glass/}`, `crates/lucidra-core/src/scale.rs`.
- Test names carry the criterion: `ac_chrome_<n>_…`, `ac_scale_<n>_…`.

## What the owner gets

Every floating widget over a photo or a video is the same widget: the same glass, the same corner
(a bar is a capsule), the same 44 px bar height, the same hairline, the same 12 px inset from the
window. The Viewer's toolbar is one glass bar whose groups are parted by thin dividers. On a GPU
the glass is real Liquid Glass — the photo or film behind it is refracted at the rim and frosted
13 pt — not a darkened translucent fill. And the interface is sized for the screen: on the
1080p monitor it is 20 % larger than on the 1440 × 900 (logical) laptop, so it feels the same on
both; Settings › Appearance › Interface size offers Auto (default), 90, 100, 110, 125, 150 %.

## Acceptance criteria

**AC-CHROME-1 One widget.** Given the Viewer or the Player with its chrome shown, then every
floating widget over the media (back, title pill, caption pill, edge buttons, toolbar, minimap,
info panel, the Player's controls card, menus, resume and error cards) is `chrome::surface`:
radius `chrome::RADIUS` 22 (capsule for a 44 px bar), bar height `chrome::HEIGHT` 44, a 1 px
`CHROME_RIM` hairline, inset `viewer::EDGE` 12. Test: kit sheets `chrome`, `floating_toolbar`
(goldens, both themes, 1×/2×), app goldens `viewer-*`, `player-*`.

**AC-CHROME-2 The toolbar is one surface.** Given the Viewer toolbar, then its groups (zoom;
rotate/flip/favourite; info/compare/slideshow; trash/more) sit on ONE glass bar parted by 1 × 20
px dividers, never on separate pills. Test: `floating_toolbar` sheet; `ac_chrome_glass_on_the_gpu`
counts ≥ 6 glass surfaces in the Viewer (one for the whole toolbar).

**AC-CHROME-3 The approved material.** Glass is liquid-rust's refraction + frost ported
(ADR 0008): frost 13 pt, no drop shadow, never flipping light/dark with the content. Test:
`glass::material::tests::ac_chrome_3_the_approved_material`.

**AC-CHROME-4 Real glass on the GPU.** Given wgpu (lavapipe in CI), when the Viewer draws, then the
toolbar's pixels differ from the flat fill (the photo behind is refracted and frosted). Test:
`crates/lucidra-app/tests/glass_gpu.rs::ac_chrome_glass_on_the_gpu` (renders in
`docs/design/glass/`).

**AC-CHROME-5 No stale backdrop.** What lies behind the glass is registered by the media stage in
the same frame, inside a media window's `glass::scope`; outside it, or with no media (empty
Viewer, loading), the surface keeps its flat fill. Test:
`glass::tests::ac_chrome_5_backdrop_lives_for_one_frame_inside_a_scope`.

**AC-CHROME-6 Small backdrop, off the UI thread.** The photo's backdrop is a ≤ 1024 px copy made
on the decode pool (≤ 4 MB on the GPU, whatever the photo). Test:
`glass::tests::ac_chrome_6_backdrop_copy_is_small_and_faithful`.

**AC-CHROME-7 Cheap.** Over a still photo the backdrop is composed and blurred once (half
resolution); later frames draw only the glass quads; nothing redraws while nothing changes (no
timer, no loop). Over video, each new frame recomposes only the regions the glass samples. Test:
`ac_chrome_glass_on_the_gpu` (a second identical frame rebuilds nothing); budgets in
`docs/perf.md`.

**AC-CHROME-8 Fallbacks.** The CPU renderer (tiny-skia, goldens), a device without storage buffers
in fragment shaders, and Settings › Appearance › Reduce transparency all draw the flat fill, never
crash. Test: `ac_chrome_glass_on_the_gpu` (Reduce transparency draws no glass); every CPU golden.

**AC-SCALE-1 Auto follows the screen.** Given Interface size Auto, then the factor on top of the
OS scale is min(w / 1440, h / 900) of the monitor's logical size, clamped 90–150 %, in 5 % steps:
1440×900 → 100 %, 1920×1080 → 120 %, 2560×1440 → 150 %, 3840×2160 @150 % → 150 %, 1366×768 → 90 %.
Test: `lucidra_core::scale::tests::ac_scale_1_auto_follows_the_screen`.

**AC-SCALE-2 Monitor change recomputes.** When the window moves to another monitor (iced
`Moved` / `Rescaled` events: no polling), the app asks the monitor size and recomputes; the
reported size is corrected for the app's own factor (no feedback loop). Test:
`ac_scale_2_reported_monitor_size_is_put_back_into_os_logical_px`,
`app::tests::ac_scale_2_monitor_change_recomputes`.

**AC-SCALE-3 Manual overrides Auto.** A manual size (90/100/110/125/150 %) applies on every
screen; Auto with no monitor known yet uses the last screen's percent (stored, so the window opens
at it). Test: `ac_scale_3_manual_overrides_auto`, `app::tests::ac_scale_3_manual_size_wins`.

**AC-SCALE-4 Persisted, goldens unaffected.** `interface_size` ("auto" or a percent),
`auto_percent` and `reduce_transparency` live in `settings.toml` `[appearance]`; junk falls back.
Goldens render at a fixed factor (the harness lays out at the given logical size: the app factor
is not applied). Window size and position are stored in the OS's logical px (× the factor). Test:
`scale::tests::interface_size_reads_and_writes_as_toml`.

## Out of scope

Glass over non-media surfaces (since 2026-12-12: right-click menus frost a one-time snapshot,
ADR 0008 amendment; dialogs and the floating player over the grid stay flat); OS backdrop materials (Mica:
the owner means Liquid Glass); the chrome fade (motion tokens are being retuned by the polish
builder: the chrome still shows / hides at once, see differences); OS "reduce transparency"
detection (Settings switch instead); the adaptive "glass misses its budget N times → flat" guard;
discrete/integrated GPU detection.

## Differences from the approved designs (owner to approve)

| Design | Built | Why |
|---|---|---|
| Viewer toolbar: a tray of raised segments (`design/canvas/Viewer.dc.html`, `design/screens/viewer-toolbar`) | One glass capsule, groups parted by dividers | Owner 2026-12-07 disliked the segmented look ("standardise") — owner-approved by the request |
| Floating cards opaque `widget`, radius 18; tray radius 18, 56 px tall; title/caption pills 34 px | Liquid Glass (flat `GLASS` fallback), radius 22, all bars 44 px | One widget look (owner); 44 = the edge buttons the owner liked |
| Chrome inset 16 (toolbar, edge buttons); top bar 48 | 12 everywhere (the design's gutter); top bar 68 (12 + 44 + 12) | One padding rule |
| Viewer chrome in the theme's card colours | Glass face follows the theme (light frost + dark labels on light themes, dark glass + light labels on dark); the Player stays dark (§9.4) | Owner decision 2026-12-07 |
| Info panel: docked mode + its dock button, `viewer/info-docked` | Removed (floating only) | Owner 2026-12-07: "wtf is that, please remove it" |
| Tooltips on every button | None on back, prev/next, zoom ±, close | Owner 2026-12-07: "don't over-exaggerate" |
| Settings › Appearance has no Interface size / Reduce transparency rows | Interface size (Auto + 5 sizes, Auto shows its percent) in its own section; Reduce transparency under Motion | Owner request; the design (ADR 0007) is silent |
| Chrome fades 150/200 ms | Fades in 150 ms (`Soft`) / out 180 ms (`Exit`) since 2026-12-12 (ADR 0014); at once with its page, with reduced motion and on the CPU renderer | — (was: no group opacity in iced 0.14) |
| Glass over the scrims | The glass frosts the photo without the scrim | The scrim is an iced quad, not part of the backdrop (ponytail in `glass/gpu.rs` header) |
