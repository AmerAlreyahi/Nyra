# 2026-12-15 — calm hover (branch `claude/calm-hover`)

Spec `docs/specs/calm-hover.md` (AC-CH-1..4); owner decisions "Bouncy motion" and "Hover (replaces bounce)".

## What changed (before -> after)

| Animation | Before | After |
|---|---|---|
| Every spring (`ZETA`: menus, dialogs, submenus, popovers, panels, pages, expand, hero, list, slide, toast, glide, zoom, dock, follow, reflow) | damping 0.7, overshoot 4.6 % | damping 1 (critically damped), never past its target; same lengths |
| Hover on buttons, chips, rows (`Look::BUTTON`) | lift 2 px, press shrink 0.96 | still; fill/colour only (no `Reactive` wrapper at all) |
| Hover on tiles (`Look::TILE`) | lift 4 px, scale 1.02, press shrink | frame still; picture zooms 1.03 inside the clipped frame, 200 ms ease-out, soft accent outline (2 px, 55 %), play icon (videos, tracks) fades in; reduced motion: outline only; CPU renderer: as at rest |
| `HOVER_PACE` | 160 ms spring | 200 ms `Curve::Out` ease |
| `PRESS` pace, `PRESS_*`, `HOVER_LIFT*`, `HOVER_SCALE_TILE`, `Look::{BUTTON,TILE,PRESS}`, `anim::{lift,button,press}` | existing | removed |
| Floating player pick-up (`PICK_UP`/`DRAG_SCALE` 1.04) | spring with overshoot | same scale, now no overshoot |

## Tests
`ac_ch_1_no_pace_overshoots` (every `Pace`, both ways, and turned half-way), `ac_ch_3_*` (zoom, reduced), `the_still_look_never_zooms`, focus test (a kit press is not wrapped). Old overshoot tests rewritten to assert none. The AC-CH-1 test was seen failing with `ZETA` 0.7.

## Goldens
Regenerated with `LUCIDRA_UPDATE_GOLDEN=1`; only the motion gallery sheet changed (the two hover cells became one zoom cell). Clock-dependent churn reverted.

## Known simplification
The zoomed picture is clipped to a rectangle, so a tile's rounded corners show about 1 px of square edge while zoomed (`ponytail:` in `reactive.rs`).
