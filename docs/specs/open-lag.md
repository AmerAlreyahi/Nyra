# FIX-OPEN-LAG — smooth photo open, guarded

- Status: spec, owner OK 2026-12-17 ("perfect"; fix once and guard so it cannot come back).
- Cause and evidence: an internal study. In short: picture
  uploads (photo + ±2 neighbours) land during the 340 ms open grow and block frames; the
  animation clock is a 16 ms sleep thread, not the screen refresh; springs start at the click;
  a smaller embedded preview can replace a sharper thumbnail mid-grow.
- Plan: PLAN.md §2 (next image ≤ 16 ms perceived; no hitches > 2 frames), AGENTS.md
  "Performance is the first rule" and "Fix once, guard forever".
- Tests carry the criterion: `ac_ol_<n>_…`.

## Acceptance criteria

**AC-OL-1 No uploads while moving.** Given the Viewer's open grow or a slide is animating, when a
decode finishes, then its picture is held, not handed to the renderer. When the motion settles, the
current photo is released first, then at most one neighbour per frame. One shared module (the
upload scheduler) is the only place that creates image handles from decoded pixels.

**AC-OL-2 Guard: one place only.** `clippy.toml` `disallowed-methods` forbids creating image
handles from pixels (`iced::widget::image::Handle::from_rgba` and siblings) everywhere except the
scheduler module (`#[allow]` there, with a `ponytail:`/reason comment). Adding a direct call
elsewhere fails `cargo clippy -D warnings`.

**AC-OL-3 Screen-paced animation clock.** `motion::frames()` follows the window's frame events
(iced `window::frames()`), not a sleeping thread; with nothing animating there is no subscription
(idle CPU ~0 %, no timer).

**AC-OL-4 Springs start when drawn.** An animation's time starts at its first drawn frame, not at
the input event: the open grow's first frame is at its start value (scale 0.94), whatever the delay
before it.

**AC-OL-5 Never sharper → blurrier.** A picture is never replaced by one with fewer pixels for the
same item (a 160 px embedded preview never replaces a 640 px thumbnail).

**AC-OL-6 Guard: frame-time test.** A headless test drives a photo open with neighbours (sizes up
to 2880×1800) and asserts every grow frame ≤ 1.5× the at-rest median and none over 2×. It runs in
the gate and fails on today's code.

**AC-OL-7 Measured.** The PR reports before → after frame times (median, p95, max during the grow)
from the test and, from the owner's Windows laptop, with `LUCIDRA_TRACE_OPEN=1`; the trace gains a
per-frame line (gap since last frame, uploads sent/back) behind the same switch.

## Out of scope

Growing from the tile (the `motion.rs` ponytail); text rasterisation during scale (small, +1.4 ms,
later); thread priorities for decode/scan (measured first in HARDEN).
