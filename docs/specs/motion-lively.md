# Spec ML: lively, springy motion everywhere (one source of truth)

> **Superseded in part, owner 2026-12-15 (`docs/specs/calm-hover.md`): no bounce anywhere.** `ZETA` = 1
> (no overshoot), no hover lift / hover scale / press shrink; a media tile's picture zooms 1.03 on hover
> instead. The overshoot (<= 6 %), hover and press rows below are history.

- Owner decision 2026-12-12 (`docs/design/owner-decisions-2026-12-07.md`, "Motion style"): the owner tested
  the build with `motion-rest` and found almost no motion. **Lively and springy everywhere**, like the demo
  shown in the session (dialog scale 0.85 → 1 with a small overshoot, staggered tiles, screens slide,
  hover lifts, press shrinks).
- Replaces the near-invisible values and the "0 ms" rows of `docs/design/motion.md` (hover, press,
  next/previous, screen switch). `motion.md` is rewritten as part of this work and stays the one table.
- Audit of every state change today: `docs/research/2026-12-12-motion-audit.md` (9 kinds animate,
  80+ do not). Every "no" row there is in scope unless listed under Out of scope.

## Source of truth (how it stays consistent)

1. `docs/design/motion.md`: the table — every token name, duration, curve/spring, distance, scale.
2. `lucidra-kit/src/motion.rs`: the tokens in code, one constant per row; nothing else defines timing.
3. Kit **motion widgets** that wrap any element: `Appear` (enter/exit with a kept leaving copy),
   `Switch` (directional slide + crossfade between two children: screens, photos, tabs, pages),
   `Lift` (hover rise + shadow), `Press` (press shrink, spring back), `Stagger` (children enter one after
   another), `Expand` (animated size: sidebar, groups, panels, mini ↔ full), `Morph` (a rect turns into
   another rect: grid tile → viewer, mini player → stage), `Glide` (animated value: knobs, thumbs,
   indicators, scroll-to), `Crossfade` (old content fades to new: art, text, theme colours).
4. **One shared frame clock** for all of them (no per-animation subscriptions; idle = no subscription).
5. **Guard test** in CI: fails if a duration (`Duration::from_millis` / `_secs` in a UI path),
   an easing/bezier, or a lerp of a visual value appears in `lucidra-app/src` or kit widgets outside
   `motion.rs` and the motion widgets. Behaviour timers (idle hide, double-click window, toast life)
   move to `motion.rs` too, named, defined once.
6. **Motion gallery** (`--gallery motion` or a test screen) showing every widget and token; goldens at
   start / middle / end frames.

## Tokens (starting values; the owner tunes them from the gallery)

Spring = critically-under-damped, small overshoot (≤ 6 %), retargets from current position **and
velocity** (no jump when reversed mid-way). Exit motions are shorter and do not overshoot.

| Token | Enter | Exit | What moves |
|---|---|---|---|
| `PRESS` | 90 ms | spring back 220 ms | scale 0.96 |
| `HOVER` | 160 ms | 160 ms | lift 2 px (tiles 4 px), scale 1.02 on tiles/cards, shadow grows |
| `PAGE` | 280 ms spring | 160 ms | screen switch: slide 24 px + fade, direction from navigation (forward from the end edge, back from the start edge; mirrored in RTL) |
| `DIALOG` | 300 ms spring | 160 ms | scale 0.9 → 1, rise 12 px, dim fades |
| `MENU` | 220 ms spring | 120 ms | scale 0.92 → 1 from the anchor corner, rise 6 px |
| `SUBMENU` | 180 ms spring | 100 ms | slide 8 px from the parent + fade |
| `POPOVER` / `TOOLTIP` | 180 ms | 100 ms | fade + 6 px from anchor (tooltips after the usual delay) |
| `PANEL` | 300 ms spring | 200 ms | slides in fully from its edge (info, up next, queue), content beside it resizes with `Expand` |
| `EXPAND` | 300 ms spring | 240 ms | size: sidebar collapse, folder/group open, error details, controls card |
| `HERO` | 340 ms spring | 280 ms | `Morph`: grid tile → viewer/player and back; mini player ↔ full stage |
| `SLIDE` | 260 ms spring | — | next/previous photo or video: new one slides 40 px in from the travel side over the old one fading |
| `STAGGER` | 30 ms per item, max 12 items (≤ 360 ms) | — | grid/list items enter: scale 0.9 + 10 px + fade; only on screen enter/filter change, never while scrolling |
| `TOAST` | 280 ms spring | 160 ms | rise 12 px + fade; Undo, Copied, resume toast |
| `LIST` | 240 ms spring | 160 ms | queue/list rows move to new places, removed rows collapse |
| `GLIDE` | 260 ms spring | — | toggle knobs, segmented thumb, sidebar active indicator, slider handle, scroll-to-date, year rail |
| `CROSSFADE` | 250 ms | — | album art, now-playing text, slideshow, theme/mode switch, placeholder → photo |
| `CHROME_IN/OUT` | 180 / 220 ms | | media chrome (unchanged idea, livelier: + 8 px slide of bars) |
| `DOCK` | 340 ms spring | — | dragged mini player settles to a corner; pick-up scale 1.04 |
| `FLOAT` | 280 ms spring | 260 ms | the small player: it fades out whole when it is closed (2027-01-01) |
| `VIDEO_SIZE` | 320 ms | — | the film's picture between Fit, Fill, Stretch and 100 % (2027-01-01) |

## Acceptance criteria

- **AC-ML-1 Foundation.** `motion.rs` holds every token above (and the behaviour timers); the motion
  widgets exist in the kit with unit tests: spring retargets keep velocity (no position jump when the
  target flips mid-way), exit never overshoots, every widget is instant under reduced motion and on the
  CPU renderer, layout/hit areas follow animated size (`Expand`) where the thing really resizes.
- **AC-ML-2 Guard.** A test fails on a raw duration, curve or visual lerp outside `motion.rs` and the
  motion widgets (allow-list file for the few non-UI timers, each with a reason). It fails on today's
  code before the migration and passes after.
- **AC-ML-3 Shell.** Screen switches (`PAGE`, direction-aware, RTL mirrored), sidebar collapse/expand and
  groups (`EXPAND`), active-row indicator (`GLIDE`), hover/press on every button, row, tile, chip
  (`HOVER`, `PRESS`), title-bar indexing line (`Appear` + progress `GLIDE`), search pill focus,
  window maximise/restore rim and radius (`GLIDE`).
- **AC-ML-4 Library.** Grid `STAGGER` on enter/filter/layout change, filter-chip and layout segmented
  thumbs (`GLIDE`), grid reflow on resize/sidebar toggle (tiles glide to new places, `LIST`),
  scroll-to-date (`GLIDE`), folder tree expand (`EXPAND`), empty → grid (`CROSSFADE`), checklist ticks,
  recently-played covers (`THUMB_IN`), drag-over-window feedback (`Appear` drop target).
- **AC-ML-5 Viewer and players.** Grid ↔ viewer and grid ↔ video `HERO`; next/previous `SLIDE` (input is
  never delayed: the new item is current at once, a held key skips the animation); zoom menu choices
  glide (`ZOOM`); rotate/flip turn (`GLIDE` 260 ms); info panel `PANEL` with the stage resizing;
  placeholder → photo `CROSSFADE`; speed/subtitle/audio menus `MENU`; resume and error cards `Appear`,
  details `EXPAND`; Up next ↔ Info tab thumb `GLIDE` + content `Switch`; on-screen volume indicator
  `Appear`; song stage expand/collapse `HERO`; album art and now-playing text `CROSSFADE`; queue
  reorder/remove `LIST`; mini player leave (`Appear` exit), pill ↔ card `Morph`, drag pick-up and
  `DOCK` settle; resume toast and a new "Copied" toast `TOAST`.
- **AC-ML-6 Settings and dialogs.** Page switch `Switch`, search results `Switch`, hit mark fades back
  (`CROSSFADE`, fixes the comment at app.rs), toggles and segmented `GLIDE`, dropdown `MENU`, theme /
  mode / language changes: the old frame crossfades out over the new UI over `CROSSFADE_PACE`
  (**moved to `docs/specs/theme-crossfade.md`, AC-TCF-1..7**; it replaced the flat old-colour veil
  of 2026-12-13; a new interface size is instant, see that spec), dialogs and menus at the new
  `DIALOG` / `MENU` / `SUBMENU` values, keyboard focus ring `GLIDE`s between targets.
- **AC-ML-7 Performance (gates).** Each animation frame's CPU work ≤ 2 ms (release, measured, best of N)
  and runs at the display's refresh rate on the GPU renderer; no allocation in the tween/spring math;
  idle CPU ~0 % and no frame subscription once everything settles (test asserts it after every
  scenario); cold start, next-image, first-video-frame budgets (PLAN.md §2) unchanged; no animation
  ever delays input or decode.
- **AC-ML-8 Reduced motion and goldens.** OS reduce-motion and the app's Reduce motion switch make every
  motion instant (one test per widget); goldens for the gallery (start / mid / end) and the changed
  screens in Daylight + Sapphire, LTR + RTL; manual test script for the owner on the PC.

## Differences from this spec (Part A, owner approves)

3. **Panel**: the floating panel enters with `PANEL_SHIFT` 32 px plus a fade, not a full slide from
   its edge: it sits 12 px from the window edge, so the view clamps the padding at 0 (a ponytail in
   `view/current.rs`). The full-width slide with the content beside it on `Expand` comes with the panels
   in Part B.
4. **Chrome**: the 8 px slide of the bars (`CHROME_SHIFT`) is a token (`CHROME_ENTER`) that is not applied
   yet: the media chrome is one faded layer today (a ponytail in `motion.rs`); the opacity timing is the
   new 180 / 220 ms. It is applied when the bars are separate layers.

## Out of scope

- Physics on scroll (iced's own scrolling stays), parallax, particle effects, lyrics (not built),
  selection mode and slideshow (not built; they use these widgets when built), a separate PiP window.

## Build order

1. Part A — foundation: tokens, springs, widgets, shared clock, guard test, gallery (AC-ML-1, 2, 7, 8 for
   the widgets). Migrate today's 9 existing motions onto it.
2. Part B — screens: AC-ML-3 … 6, then the perf and reduced-motion proof for the whole app.
