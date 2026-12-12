# Spec MR: the six missing soft animations

Owner, 2026-12-12: "Add the missing 6 animations next". Source of truth for values and curves:
[`docs/design/motion.md`](../design/motion.md) (approved 2026-12-07). The 8 already in the app
(media chrome, menus, panels, segmented glide, toasts, mini player settle) are not touched.

## Acceptance criteria

- **AC-MR-1 Dialogs.** Given a dialog (confirm, shortcut sheet, Settings; kit `modal.rs`) opens, the
  dialog fades in and scales 0.98 → 1 over `DIALOG_OPEN` 180 ms `Soft`, and the dim behind it fades
  in with the same timing. On close: opacity only, `DIALOG_CLOSE` 130 ms `Exit`, dim with it.
  Keyboard focus moves to the dialog on the first frame (not after the fade).
- **AC-MR-2 Submenus.** A submenu (e.g. Open with ›) fades in over `SUBMENU_OPEN` 120 ms and out over
  `SUBMENU_CLOSE` 80 ms, opacity only. Choosing an item closes every menu at once (motion.md §1.5).
- **AC-MR-3 Toolbar morph.** When the Viewer toolbar swaps body (viewer ↔ selection bar, any
  toolbar body swap that exists), the two bodies crossfade over `MORPH` 160 ms `Soft`; the
  toolbar's outer frame does not move or resize abruptly.
- **AC-MR-4 Viewer zoom.** A wheel step, `+` / `−`, or double-click zoom animates the image
  transform over `ZOOM` 160 ms `Soft`, anchored on the cursor (wheel, double-click) or the
  centre (keys). A new zoom input during the animation retargets from the current value (no jump,
  no queue). Pinch / trackpad continuous zoom and drag-pan stay direct (no easing).
  Next / previous image stays instant.
- **AC-MR-5 Slideshow crossfade.** With slideshow transition "fade", consecutive images crossfade
  over `CROSSFADE` 200 ms `Soft`. The next image is decoded before the crossfade starts (never a
  fade to an empty frame); if it isn't ready when due, the current image stays until it is.
- **AC-MR-6 Thumbnails.** A thumbnail that arrives in the library grid fades in over `THUMB_IN`
  120 ms. Thumbnails already cached when the grid first draws appear at once (no fade on
  first paint, no fade when scrolling back to cached tiles).
- **AC-MR-7 Rules for all six.** Reduced motion (OS or Settings) and the CPU renderer make each
  instant. Durations ≤ 200 ms, transforms ≤ 4 px or ≥ 0.98 scale, no overshoot (motion.md §5
  tests extended to the new uses). The frame clock runs only while one of these moves; idle CPU
  stays 0 % after each settles. RTL: anchors mirror (zoom anchor is the cursor, so unaffected).
- **AC-MR-8 Performance.** No per-frame allocation in the animated paths; a 100k-item grid
  scrolling while thumbnails fade stays at display refresh (no hitch > 2 frames); the fade adds
  no decode or disk work on the UI thread.

## Tests and evidence

Each AC gets a test naming it (state-machine tests on the faders: start, mid, end, retarget,
reduced motion = instant). Goldens: first and last frame of the dialog and the thumbnail fade in
Daylight + Sapphire, LTR + RTL; reduced-motion first frame = last frame. A short screen recording
or frame strip from the owner's PC for the zoom and the slideshow (manual test script).

## Status (2026-12-12, builder)

| AC | State |
|---|---|
| AC-MR-1 dialogs | done: `Fades::dialog`, `modal::layered` / `over_fading`; tests `ac_mr_1_*`, goldens `library-motion-dialog-{first,last}-*` |
| AC-MR-2 submenus | done: `Fades::sub`, `view/context.rs`; test `ac_mr_2_*` |
| AC-MR-3 toolbar morph | **skipped: no toolbar body swap exists yet** (the Viewer toolbar is one body; there is no selection bar in the app). `motion::MORPH` and its token test are ready for when one lands. |
| AC-MR-4 viewer zoom | done: `zoom::Glide`, `Viewer::glide_step`; tests `ac_mr_4_*` |
| AC-MR-5 slideshow | **skipped: there is no slideshow** (the Viewer's slideshow button is a dimmed placeholder). `CROSSFADE` stays a token. Nothing built. |
| AC-MR-6 thumbnails | done: `Library::fresh`, `view/library.rs::tile`; test `ac_mr_6_*`, goldens `library-motion-thumb-{first,last}-*` |
| AC-MR-7 rules | done: reduced motion and CPU renderer tests per animation; motion.md §5 extended; no new timers at rest |
| AC-MR-8 performance | numbers in `docs/perf.md`; zero allocation per frame asserted for the animation math (fader, glide, thumbnail fade) by `tests/motion_rest_perf.rs`; the app's `update` and a faded `view()` do allocate (perf.md, B8). A real-GPU scroll is for the owner's PC. |

## Differences from `docs/design/motion.md` (for the owner to approve)

1. **Dialog scale origin** is the window centre (every dialog is centred there), not the card's own
   centre; with a 0.98 scale the two differ by under 1 px for a centred card.
2. **Dialog leaving** is drawn from the same view as a copy while `state.modal` is already `None`,
   wrapped in the kit's inert hook (`context_menu::inert`, as a leaving menu's `ghost`): it takes no
   click, key or keyboard focus for its 130 ms.
3. **Dialog over Settings (Remove folder confirm):** only the confirm fades, in and out; Settings
   underneath stays put, so its dim and the confirm's dim add up while it fades (as they do at rest).
4. **Zoom**: the glide interpolates the zoom linearly (not in log space) so the anchor point stays
   exactly under the pointer all the way; the menu's Fit / Fill / 100 % choices and the number keys are
   direct (the spec names wheel, +/−, double-click). A trackpad's continuous zoom and a drag stay direct;
   a drag mid-glide starts from what is drawn; a resize or scale change mid-glide leaves a set zoom
   where it is drawn and re-fits Fit / Fill to the new stage; a non-finite wheel delta is ignored.
5. **Thumbnails**: "already cached" means read back from the disk cache (the tile appears at once);
   a thumbnail made just now (or an EXIF preview) fades in, including on the first screen of a fresh
   library. Tiles already in memory when scrolled back to never fade. Marked `ponytail:` in
   `library.rs`.
6. **Submenu** switching from one submenu to another (Speed → Audio) swaps at once (the new one fades
   in); only a submenu that closes while its menu stays fades out.

## Manual test script (owner's PC, needs a window and a GPU)

1. Open Settings, the `?` sheet and Remove folder: each fades and grows in about 0.2 s, the dim with it;
   Esc fades it out faster; with Settings › Appearance › Reduce motion on, all are instant.
2. Right-click a film, hover Speed ›: the submenu fades in; move to another row: it fades out.
3. Open a photo, scroll the wheel on a corner: the picture glides about the pointer; scroll twice
   quickly: no jump, it continues to the second step; `+`, `−`, double-click glide; drag-pan and
   pinch follow the hand directly; ← / → switch images at once.
4. Open a library with an empty thumbnail cache and scroll: pictures fade in over the plain tiles;
   scroll back: no fade. Idle afterwards: CPU 0 %.

## Out of scope

New animation kinds not in motion.md; animating the floating player leaving (still instant,
motion.md §4); page transitions between Library / Viewer.
