# Motion: calm, no bounce

**Update, owner decision 2026-12-15** (`docs/design/owner-decisions-2026-12-07.md`, rows "Bouncy motion" and
"Hover (replaces bounce)"; `docs/specs/calm-hover.md`): **there is no bounce anywhere.** `ZETA` is 1
(critically damped): no spring passes its target, so every "overshoot" below is gone (read "spring" as "soft
settle"). Nothing moves on hover or press (the `PRESS` and lift rows are removed): hover and press show in the
control's fill. Only a media tile's picture zooms 1.03 inside its still frame (`HOVER` 200 ms, ease-out), with a
soft outline and a play icon (videos, tracks) fading in; reduced motion: no zoom, outline only. Where the text
below still says 0.7, 4.6 % or 6 %, this note wins.

(History: lively and springy, 2026-12-12.)

Status: **owner decision 2026-12-12** (`docs/design/owner-decisions-2026-12-07.md`, "Motion style"),
replacing the "soft, elegant" table of 2026-12-07: the owner tested the build and saw almost no motion.
Everything moves, with a spring and a small overshoot, like the demo shown in that session.
Spec: `docs/specs/motion-lively.md`. Decision record: `docs/decisions/0016-motion-springs-and-widgets.md`.

**This page is the single table.** Every row is one constant in `crates/lucidra-kit/src/motion.rs`
(`ac_ml_1_the_tokens_are_the_table` pins the numbers); nothing else in the app defines a timing, a curve or
a distance (`crates/lucidra-app/tests/motion_guard.rs` fails on it). The owner tunes values here and in
`motion.rs` together, from the motion gallery (§5).

## 1. Principles

1. **Everything that changes moves.** A thing enters, leaves, resizes or moves by a token below; an instant
   change is a bug unless a row says "instant".
2. **Springs.** Entries are springs of damping `ZETA` = 0.7: they pass their place by 4.6 % (the
   limit is 6 %) and settle by the token's length. A spring is retargeted from its **position and
   velocity**: reversing it halfway never jumps.
3. **Exits are shorter and never overshoot** (critically damped, opacity only for floating things).
   A close that begins during an opening keeps its speed, so the value may still rise a little
   (up to 1.1) before it turns back: that is the spring carrying on, not a bug. A spring's last
   fifth of its length takes the remaining error to nothing (a smoothstep), so it ends without a
   pop even over 1000 px.
4. **Input is never delayed.** A key, a click, a seek or a next-photo takes effect at once; the motion
   follows it, and a held key skips it.
5. **Reduced motion = instant.** The OS setting or Settings > Appearance > Reduce motion makes every move
   instant (`motion::reduced()`); the CPU renderer is instant too (it has no frame to spare).
6. **No timer when nothing moves.** One shared frame clock (`Message::Tick`, 16 ms) is subscribed only while
   some animation moves; idle CPU stays 0.
7. **One source.** Table, constants, widgets, guard test, gallery.

## 2. Springs and curves

| Name | Definition | Use |
|---|---|---|
| Spring (enter) | damping 0.7, settled by the row's length, overshoot 4.6 % | every enter, glide, settle |
| Spring (exit) | critically damped, settled by the row's length, never past its target | every exit |
| `Soft` | cubic-bezier(0.2, 0, 0, 1) | fades that must not overshoot (chrome, thumbnails, crossfades) |
| `Exit` | cubic-bezier(0.4, 0, 1, 1) | those fades going out |
| Linear | none | the logo spinner's turn only |

## 3. Tokens

| Token (widget) | Enter | Exit | What moves |
|---|---|---|---|
| ~~`PRESS`~~ | removed 2026-12-15 | | nothing shrinks on press |
| `HOVER` (`Reactive`) | 200 ms ease-out | 200 ms | media tile picture zoom 1.03 inside its frame + outline + play icon; nothing else moves |
| `PAGE` (`Switch`) | 280 ms spring | 160 ms | screen switch: slide 24 px + fade, direction from navigation (forward from the end edge; mirrored in RTL) |
| `DIALOG` (`Appear`) | 300 ms spring | 160 ms | scale 0.9 -> 1, rise 12 px, the dim fades |
| `MENU` (`Appear`) | 220 ms spring | 120 ms | scale 0.92 -> 1 from the anchor corner, rise 6 px |
| `SUBMENU` (`Appear`) | 180 ms spring | 100 ms | slide 8 px from the parent + fade |
| `POPOVER` / tooltip (`Appear`) | 180 ms | 100 ms | fade + 6 px from the anchor |
| `PANEL` (`Appear` + `Expand`) | 300 ms spring | 200 ms | slides in from its edge (`PANEL_SHIFT` 32 px with the fade today; the full width and the content beside it resizing with `Expand` come with the panels) |
| `EXPAND` (`Expand`) | 300 ms spring | 240 ms | size: sidebar, groups, error details, controls card; layout follows |
| `HERO` (`Morph`) | 340 ms spring | 280 ms | a rect turns into another: grid tile -> viewer/player, mini player <-> stage |
| `SLIDE` (`Switch`) | 260 ms spring | 260 ms | next/previous: the new one is opaque at once and slides 40 px in from the travel side over the old, which fades out under it |
| `STAGGER` (`Stagger`) | 30 ms per item, 12 items at most (<= 360 ms) | n/a | grid/list items enter: scale 0.9 + 10 px + fade; only on screen enter or filter change |
| `TOAST` (`Appear`) | 280 ms spring | 160 ms | rise 12 px + fade |
| `LIST` (`Expand`) | 240 ms spring | 160 ms | rows move to new places, removed rows collapse |
| `GLIDE` (`Glide`) | 260 ms spring | n/a | toggle knobs, segmented thumb, active indicator, slider handle, scroll-to-date |
| `CROSSFADE` (`Crossfade`) | 250 ms `Soft` | n/a | art, text, slideshow, theme, placeholder -> photo |
| `CHROME_IN` / `CHROME_OUT` | 180 ms `Soft` | 220 ms `Exit` | media chrome fades; `CHROME_SHIFT` 8 px slide of the bars |
| `MORPH` | 200 ms `Soft` | n/a | toolbar body swap (viewer <-> selection bar) |
| `THUMB_IN` | 160 ms `Soft` | n/a | a thumbnail arrives |
| `ZOOM` (`Glide`) | 240 ms spring | n/a | zoom steps (wheel, +/-, double-click, menu choices) |
| `DOCK` | 340 ms spring | n/a | the dragged mini player settles; pick-up scale `DRAG_SCALE` 1.04 |
| `SPIN` | 1200 ms linear | n/a | the logo spinner's one turn |
| `SCROLLBAR_HOLD` / `SCROLLBAR_FADE` | 900 ms / 300 ms | n/a | the floating scrollbar stays, then fades |

### Behaviour timers (defined once, here)

| Token | Value | What it times |
|---|---|---|
| `IDLE` | 2000 ms | media chrome hides after this long without pointer or key |
| `DOUBLE_CLICK` | 400 ms | two clicks this close are a double click |
| `TOAST_FOR` | 4 s | a toast stays |
| `MARK` | 1500 ms | a found setting stays marked |
| `TYPED_FOR` | 600 ms | menu type-ahead letters make one word |
| `RESUME_AFTER` | 8 s | the resume card counts down |
| `DROP_BATCH` | 600 ms | files dropped within this are one batch |
| `CPU_FRAME_EVERY` | 80 ms | the CPU renderer shows a video frame at most this often |

## 4. Widgets (`crates/lucidra-kit/src/anim/`)

One state field and one wrapper call per component; `Moving` lists it for the clock.

| Widget | State | Wrapper |
|---|---|---|
| `Appear<T>` | `Appear<T>` (keeps the leaving copy of `T`) | `appear.view(\|t\| element)` |
| `Switch<K>` | `Switch<K>` (key, direction, the contents leaving) | `switch.view(\|k\| element)`: a `Fill` stack, clipped to its pane, whose tree never changes shape |
| `Expand` | `Expand` (animated length) | `expand.view(content)` / `expand.length()` |
| `Morph` | `Morph` (rect to rect) | `morph.rect()` and `morph.view(content)` |
| `Glide<N>` | `Glide<N>` (N values, each a spring) | `glide.get(i)` |
| `Crossfade<T>` | `Crossfade<T>` (old and new) | `crossfade.view(\|t\| element)` |
| `Stagger` | `Stagger` (start time) | `stagger.view(i, element)` |
| `Reactive` | none: hover is read from the pointer | `Reactive::new(pic, Look::MEDIA)` (a `Look::STILL` control needs no wrapper) |

## 5. Checks

- `motion::tests`: the numbers of this table, no overshoot (`ac_ch_1_no_pace_overshoots`), settled exactly by the token's length,
  retarget keeps position and velocity, an exit never crosses its target, instant under reduced motion.
- `lucidra-app/tests/motion_guard.rs`: no raw duration, curve, hand-computed progress, token arithmetic,
  visual lerp (any factor, or `a*(1-t)+b*t`), frame subscription or millisecond literal outside `motion.rs` and `anim/` (non-UI timers in `motion_guard_allow.txt`, each with a reason).
- Idle: `App::animating()` is false at rest (no frame subscription); asserted after every scenario.
- Motion gallery: `cargo test -p lucidra-kit --features testing motion_gallery` renders every widget at
  start / middle / end in Daylight and Sapphire, LTR and RTL
  (`crates/lucidra-kit/tests/fixtures/motion/`).
- Perf: `crates/lucidra-app/tests/motion_lively_perf.rs` (numbers in `docs/perf.md`).
