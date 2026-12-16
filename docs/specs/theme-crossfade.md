# Spec TCF: theme change crossfade

Owner, 2026-12-13: "i hate the change theme animation, make it something smoother and widely
used", then picked **crossfade** from a live demo (crossfade / circle reveal / today / instant).

Today (AC-ML-6 CROSSFADE, `app.rs` `follow_look`, `view/mod.rs` `veil_over`) a change of theme,
mode, language or interface size draws a flat block of the old background colour over the whole
window and fades it out. Content is hidden for a moment, so it reads as a blank flash.

## Acceptance criteria

- **AC-TCF-1 Real crossfade.** A change of theme, mode (Light / Dark / OLED / Auto), accent-bearing
  colour theme, language or interface size shows the **old frame** (a picture of the window as it
  was) over the new UI and fades it from opaque to transparent over `CROSSFADE_PACE` (~250–300 ms,
  ease-out). The new UI is live underneath from the first frame. No moment shows a flat colour.
- **AC-TCF-2 Source of the old frame.** The old frame is the last presented frame, captured once
  per change (a one-time GPU read-back, e.g. `iced::window::screenshot` or the glass snapshot's
  `Headless::screenshot` path, `spikes/glass-snapshot/RESULTS.md`), at most screen size. Freed
  when the fade ends. Never captured on idle frames. Builder picks the path, justified with
  numbers.
- **AC-TCF-3 Hold the old look, no flash.** The setting is saved at once, but the window keeps
  drawing the **old** theme, mode and language from the ask until the picture lands (iced answers a
  screenshot as a user event after the next redraw, so a new look drawn at once would show for a
  frame before the old frame came back). The new look comes in, with the picture on top, in the
  very update that receives it; the fade starts from there. If no picture arrives within
  `CROSSFADE_LATE` (50 ms), or none is possible, the new look is drawn instead, with no fade (never
  a late jump back to the old look). A change while a fade runs does not capture again: the running
  fade goes on over the newer look (no flash, one read-back per fade, keeps AC-ML-6's mid-veil
  rule); a change while a picture is awaited joins that ask.
- **AC-TCF-4 Inert.** The old picture takes no click, hover, key or focus; the UI under it works
  during the fade.
- **AC-TCF-5 Reduced motion and CPU renderer.** Reduced motion: instant, no capture. The CPU
  renderer (no GPU read-back): instant.
- **AC-TCF-6 Perf.** Measured on lavapipe and listed for the owner's real GPU: capture cost (one
  frame), memory held during the fade (≤ one screen RGBA, freed after), frame time during the fade
  (≤ 16 ms budget at 1×), idle after the fade: clock off, 0 % CPU. Numbers in `docs/perf.md`.
- **AC-TCF-7 Tests.** Synthetic `Instant`s, no sleeps: the overlay exists only while fading,
  opacity goes 1 → 0, the clock stops after, reduced motion makes it instant, a second change
  mid-fade does not flash; a mid-fade golden (Daylight → Sapphire, LTR and RTL).

## Differences from the first wording (owner to confirm)

- **A new interface size is instant**, and so is any change in the same update as an OS scale
  change, a resize, a maximise / restore, or while the window has no area (minimised on Windows: a
  zero-size texture would panic wgpu). iced synchronises the new viewport before it runs the
  screenshot, so the old layers would be drawn stretched or at the new scale. A resize, maximise or
  restore during a fade ends it at once (AC-TCF-5).

## Out of scope

Circle reveal; per-widget colour tweening; animating the OS title bar.
