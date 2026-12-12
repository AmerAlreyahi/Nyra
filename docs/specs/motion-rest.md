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

## Out of scope

New animation kinds not in motion.md; animating the floating player leaving (still instant,
motion.md §4); page transitions between Library / Viewer.
