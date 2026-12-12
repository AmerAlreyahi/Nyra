# 0016 — Motion: springs, one shared frame clock, and the motion widgets

- Status: proposed by the builder 2026-12-12 (Part A of `docs/specs/motion-lively.md`; the owner's
  decision "lively and springy everywhere" is in `docs/design/owner-decisions-2026-12-07.md`).
- Code: `crates/lucidra-kit/src/motion.rs` (tokens, `Spring`, `Shown`, `Moving`),
  `crates/lucidra-kit/src/anim/` (the widgets and the gallery), `crates/lucidra-kit/src/fade.rs`
  (`Fader`, `Shift`), `crates/lucidra-app/src/app.rs` (`Message::Tick`, `State::animating`),
  `crates/lucidra-app/tests/motion_guard.rs`. Table: `docs/design/motion.md`.
- Supersedes the "soft, no bounce" part of `docs/design/motion.md` (2026-12-07) and the per-animation
  `motion::frames()` subscriptions of ADR 0014's follow-ups.

## Context

The owner tested a build and saw almost no motion: nine kinds of change animated (all fades of 100-200 ms),
80 did not, and each new animation cost five hand-made steps (a `Fader` in `Fades`, its own
`motion::frames()` subscription, a `layer`/`faded` wrapper, a kept "leaving" copy, a CPU-renderer check),
so most were never added. Timings were also written in many files.

## Decision

1. **A spring, not a curve, for everything that moves.** `motion::Spring` is a damped oscillator solved in
   closed form: `at(now)` is a pure function of the time since the last retarget, from the position and
   velocity it had then. Damping `ZETA` = 0.7 gives a 4.6 % overshoot (limit 6 %); `Move::exit` is critically
   damped and clamped so it never crosses its target. A retarget (`Spring::retarget`) starts from the
   current position **and velocity**: reversing halfway never jumps. Length is "settled (under 1 %) by":
   the token's duration. Fades that must not overshoot (chrome, thumbnails, crossfades) use the existing
   cubic-bezier `Curve` through `Shape::Ease`. Pure in time (never a step per frame), `Copy`, no heap.
2. **One shared frame clock.** `Message::Tick` replaces the four `motion::frames()` subscriptions;
   `State::animating()` is the one condition that subscribes (idle = nothing, asserted by
   `ac_ml_7_the_one_frame_clock_runs_only_while_something_moves`). Every animation state implements
   `motion::Moving`; the app lists them in `animating()` and steps them in the `Tick` arm.
   Widget-local motion that needs no app state (`Reactive`: hover and press) asks iced for its own frames
   with `Shell::request_redraw_at(now + FRAME)` on the same 16 ms beat, only while it moves, so it too is free
   at rest.
3. **Nine widgets with one state field and one wrapper call** (`lucidra-kit/src/anim/`): `Appear<T>` (with
   the kept leaving copy), `Switch<K>`, `Expand`, `Glide<N>` and `Morph`, `Crossfade<T>`, `Stagger`, and
   `Reactive` (`Lift` + `Press`). They draw by `fade`'s scopes (colours multiplied, the subtree moved or
   scaled): no offscreen texture. `Expand` really lays out at the animated length so neighbours move.
4. **Instant where motion cannot run.** Under reduced motion `Spring` returns its target; on the CPU
   renderer (`fade::cpu()`) the widgets jump (as `Fader` always did). One test per widget.
5. **One source of truth, enforced.** Durations, curves, frame-progress calls, token distance arithmetic and
   visual lerps may only be written in `motion.rs` and `anim/` (`motion_guard.rs`; non-UI timers in an
   allow-list with a reason each). The behaviour timers (`IDLE`, `DOUBLE_CLICK`, `TOAST_FOR`, `MARK`,
   `TYPED_FOR`, `RESUME_AFTER`, `DROP_BATCH`, `CPU_FRAME_EVERY`) are tokens too, defined once.
6. **A gallery** (`anim::gallery`, `tests/fixtures/motion/`) draws every widget at start, middle and end in
   both themes and directions; the owner tunes tokens from it.

## Consequences

- Entering things overshoot by up to 4.6 %: scale and offset use the raw spring value, opacity is clamped
  (`Shown::alpha`); a fade that must not pass 1 uses an ease.
- `Fader::moving` is now "its `Shown` still moves at the last frame it saw", not an alpha comparison
  (an overshoot can pass through its target while still moving).
- Known limits, marked `ponytail:` in the code: iced does not clip the layers a transformed child makes, so a
  `Switch` slide shows outside a small pane (invisible at the window edge); a lifted tile's shadow growth
  belongs to the tile's own style; the zoom glide retargets by position only (its pan is tied to its zoom).
- Part B wires the widgets screen by screen (`docs/specs/motion-lively.md`, AC-ML-3 .. 6).
