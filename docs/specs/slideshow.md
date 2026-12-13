# Spec SS: Viewer slideshow

PLAN.md Phase 1: "slideshow (interval, shuffle, transitions: none/fade)". The Viewer's toolbar
already has a slideshow slot (`view/viewer.rs`, ponytail at the toolbar: compare, slideshow,
trash, more are hidden until built). Motion: `CROSSFADE` token (250 ms, motion-lively.md), the
kit's `anim::Crossfade` (`crates/lucidra-kit/src/anim/crossfade.rs`), AC-MR-5 in motion-rest.md.

## Acceptance criteria

- **AC-SS-1 Start and stop.** The toolbar's Slideshow button (Icon::Presentation, tooltip "Slideshow"
  / "عرض الشرائح") and the key **F5** start a slideshow from the current photo in the Viewer's
  current order. **Esc**, **F5** again, a click on the photo, or the Stop control ends it and leaves
  the Viewer on the photo shown. Leaving the Viewer ends it.
- **AC-SS-2 Showing.** While running: the chrome hides (as zen) and the window goes fullscreen if
  it was not (restored on stop); the photo is shown at fit; pointer movement shows a small floating
  control (pause/play, previous, next, interval, shuffle, stop) that hides again after the normal
  idle time. ← / → step at once and restart the interval. Space pauses / resumes.
- **AC-SS-3 Interval and order.** Interval choices 2, 3, 5 (default), 10, 20 s; shuffle off by
  default (a shuffle is a fixed random order of the folder made at start, every photo once per round);
  loop at the end. Choices are remembered in settings (`[viewer] slideshow_interval`,
  `slideshow_shuffle`) and shown in Settings › Viewer.
- **AC-SS-4 Transition.** Settings › Viewer › Slideshow transition: **Fade** (default) or **None**.
  Fade crossfades the outgoing photo into the incoming over `CROSSFADE` with the kit's Crossfade
  (no dip to black); None cuts. Reduced motion: None. The next photo is preloaded (the viewer's ±2
  preload) before its turn; a photo not decoded in time is waited for, and the timer counts from
  when it is shown (never a blank or a spinner frame).
- **AC-SS-5 Idle and power.** While running the clock runs only for the fade and the one timer for
  the next step (no per-frame polling between steps); the OS screen saver / sleep is held off
  (reuse the video player's sleep hold) and released on stop. Paused: nothing runs.
- **AC-SS-6 Hostile.** A folder of 1 photo (nothing to step: shows it, stops at nothing), 10k
  photos, a photo that fails to decode (skipped with the error noted once, the show goes on), a
  file deleted mid-show, all photos failing (stops with the error card).
- **AC-SS-7 Proof.** Tests per AC with synthetic `Instant`s, no sleeps; goldens of the running
  slideshow with the control shown (Daylight + Sapphire + OLED, LTR + RTL) and a mid-fade golden;
  EN + AR strings; the `?` shortcuts sheet lists F5 / Space / Esc for the slideshow.

## Out of scope

Ken Burns / pan-and-zoom effects, music during a slideshow, slideshows of albums or searches
(when those exist they reuse this), video items in a slideshow (skipped).
