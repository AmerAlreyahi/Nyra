# 2026-12-13: lively motion, AC-ML-5 (viewer and players), builder

Branch `feat/motion-lively` (from `d6ed80e`). Spec `docs/specs/motion-lively.md`, ADR 0016. Rules kept from the
reviews: no root layer added or removed and no widget tree shape change between moving and rest (the viewer's
chrome, panel, note, menu and minimap slots are always in the stack, an empty `Space` when absent), leaving copies
inert, the clock stops after settle, reduced motion instant, chrome-hold rules and `opaque` wrappers untouched.

## What was built

| Motion | Where | How |
|---|---|---|
| Viewer / video / song chrome show-hide with slide (`CHROME`, 8 px) | `anim/bars.rs` (`bar_shift`, `Edge`), `fades::chrome`, `view/viewer.rs`, `video.rs`, `song.rs` | top bar up, toolbar and minimap down, each side arrow out toward its own edge (mirrored in RTL); driven by the existing chrome fader's opacity |
| Info panel `PANEL` | `Fades.info`, `view/viewer.rs::panel_at_end`, `anim::from_end` | rides in 32 px from the end edge and fades; leaves as an inert copy; the next arrow glides clear of it |
| Photo to photo `SLIDE` | `anim/slide.rs`, `Viewer.slide/ghost`, `view/photo.rs` | the new photo is current at once; it slides in 40 px (from the end edge for Next, mirrored in RTL) while the old one (kept `Ghost`) drifts out and fades; a step during a slide (held key) skips it |
| Wrap note, Copied, volume indicator (`Appear`) | `notes.rs`, `State.notes`, views | rise in (toast pace), leave as a kept copy |
| Zoom menu (`MENU`), minimap | `notes.rs` | grow in, leave as a copy |
| Floating player `DOCK` | `Current.dock`, `State::float_left` | after a drop into the other corner it springs from where it was let go |
| Viewer / video / song opening `HERO` (simplified) | `Fades.hero`, `view::hero` | grows from 0.94 about the window centre with a fade |

## AC to tests

| AC-ML-5 part | Tests |
|---|---|
| chrome travel | `anim::bars::tests::ac_ml_5_chrome_bars_travel_toward_their_edge`; golden `viewer-motion-chrome-mid-*` (4) |
| SLIDE | `anim::slide::tests::ac_ml_5_a_step_slides_in_from_the_travel_side`, `viewer::tests::ac_ml_5_a_step_slides_but_never_waits_and_a_held_key_skips_it` (fails with the ghost removed: checked); golden `viewer-motion-slide-mid-*` (4) |
| PANEL, HERO, info | `fades::tests::ac_ml_5_a_viewer_coming_up_grows_in_and_rests` |
| notes, zoom menu, minimap | `notes::tests::ac_ml_5_a_note_comes_in_leaves_as_a_copy_and_the_clock_stops` |
| DOCK | `current::tests::ac_ml_5_a_dropped_widget_settles_into_its_corner`, `app::tests::ac_ml_5_the_float_left_edge_follows_a_drag_and_each_corner` |
| AC-ML-7 | `tests/motion_lively_app.rs::ac_ml_7_every_app_motion_moves_then_the_clock_is_off` now 17 scenarios, 5 new viewer ones (chrome hide, next photo, wrap note, info panel, zoom menu) |
| AC-ML-8 | `ac_ml_8_reduced_motion_makes_every_app_motion_instant` (same scenarios, OS and app switch); `slide::tests::ac_ml_8_*`, `viewer::tests::ac_ml_8_a_step_is_instant_with_reduced_motion` |

Also fixed first (own commit `b68496b`): `State::content_width` subtracted a 2 px rim that macOS never draws, so the
reflow width differed by 2 px there (CI run 49038498100); it uses `view::FRAME_RIM` now.

## Performance (release, Linux, CPU side: one `update` + one `view` per step, `viewer_perf`, 3 runs)

| Next-image step | Before (`d6ed80e`) | After |
|---|---|---|
| p50 | 0.012 ms | 0.013 ms |
| p95 | 0.014 to 0.019 ms | 0.016 to 0.020 ms |
Budget 16 ms. The new image is current at once; the slide only moves a transform and an opacity. During the 260 ms two
textures are drawn instead of one. Not measured: frame rate on a real GPU.

## Differences from the spec (the owner approves)

1. **HERO is not a Morph from the grid tile**: the grid does not report a tile's rect. The viewer, player and song stage
   grow from 0.94 about the window centre with a fade when they open; closing is at once (no exit copy: the page is gone).
   Marked `ponytail:` in `motion.rs`.
2. **Not done**: mini player pill to card `Morph`, mini player leave as `Appear` exit, pick-up scale 1.04 on drag, song stage
   collapse as an animation, rotate/flip glide (`GLIDE` 260 ms), queue `LIST`, Up next/Info tab thumb, resume/error cards
   `Appear`, album art / now-playing `CROSSFADE`, speed/subtitle/audio menus. (Chrome, notes, panel, slide, zoom menu, minimap,
   DOCK and the open grow are done.)
3. Zoom menu and minimap grow from their own centre, not from the anchor corner.
4. The info panel slides 32 px (as the player panel does), not a full slide.
5. Goldens of the CPU renderer show fades (the tests say "GPU" for the build); the rest frames are unchanged.

## Manual test for the owner on Windows (a real GPU)

1. Open a photo from the grid: it grows in a little with a fade. Leave the pointer still for 2 s: the top bar rises away, the
   toolbar sinks and the side arrows slide out while all fade; move the mouse: they return.
2. Press right arrow: the next photo slides in from the right over the old one, which fades out; hold the key: photos change
   with no motion. In Arabic everything mirrors.
3. At the last photo press right: "Back to the first photo" rises in and fades out after 2 s.
4. Press I: the info panel slides in from the edge and the next arrow moves clear; press I again: it fades out.
5. Click the zoom readout: the menu grows in; zoom in past the window: the minimap grows in.
6. Play a film, use the mouse wheel: the volume indicator rises in. Right-click, Copy: the Copied pill rises in.
7. With a song playing, drag the floating player to the other corner and let go: it springs into the corner.
8. Settings > Appearance > Reduce motion: every item above is instant. CPU at rest is about 0 %.

## Handover

- State: the work above is committed on `feat/motion-lively`; gate (fmt, clippy, workspace tests, `motion_lively_app` 10x) in
  the final report. Nothing pushed.
- Next, in order: the items under "Not done" (start with the pill <-> card Morph and the song stage collapse), then a real tile
  `Morph` for HERO (the library must publish the pressed tile's rect with the open message).
