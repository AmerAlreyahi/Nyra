# Spec CH: calm hover — no bouncy motion anywhere

Owner decisions 2026-12-15 (rows "Bouncy motion" and "Hover (replaces bounce)" in
`docs/design/owner-decisions-2026-12-07.md`). Reverses the 2026-12-12 "lively and springy" motion decision
(`docs/specs/motion-lively.md`, `docs/design/motion.md`): update both docs.

## Acceptance criteria

- **AC-CH-1 No overshoot.** No animation anywhere goes past its target: every spring in `lucidra-kit::motion` is
  critically damped or replaced by a plain ease (`ZETA` ≥ 1 or gone); menus, dialogs, submenus, pages, cards, toasts and
  the floating player enter with a short fade (and at most a slide that never passes its place). A kit test walks every
  `Pace`/`Move` constant and asserts no sample exceeds its target.
- **AC-CH-2 Nothing moves on hover or press.** No hover lift, hover scale or press shrink on any control: `Look::BUTTON`,
  `Look::TILE`, `Look::PRESS` all become still (or are removed in favour of `Look::STILL`); hover and press show only in
  the control's fill/colour. A test asserts every `Look` in use has lift 0, scale 1 and no press shrink.
- **AC-CH-3 Media tiles.** Photo, video and album tiles keep a still frame; the picture INSIDE the clipped frame zooms to
  ~1.03 over 200 ms with an ease-out (no overshoot) on hover and back on leave; a soft outline (the existing focus/hover
  edge token) appears; the play icon (videos, albums) fades in. Reduced motion: no zoom, outline only.
- **AC-CH-4 Proof.** Goldens updated where the rest state changed (look at every one); before/after notes in the session
  note; no new per-frame work (the zoom uses the existing frame clock only while moving).

## Out of scope

Reworking page transitions beyond removing overshoot.
