# Motion: soft and elegant

Status: **approved by the owner (2026-12-07), in the kit** (`crates/lucidra-kit/src/motion.rs`). Owner: *"soft, elegant motion — nothing
aggressive or exaggerated."*

This page is the source of truth for every transition in Lucidra. It replaces the motion table
in [`README.md` §4.7](README.md) wherever the two differ. The kit's current values
(`crates/lucidra-kit/src/motion.rs`, ported from OpenCircle) are listed in §4 with the change
each one needs. That change is a later code PR, after the owner approves (rule 13).

## 1. Principles

1. **Quiet.**
   - Only opacity, plus a very small transform: translate ≤ 4 px, or scale 0.98 → 1.
   - Nothing bounces, overshoots, springs, wobbles or slides across the screen.
2. **Short.**
   - UI transitions take 100–200 ms.
   - Nothing is longer than 200 ms, except a crossfade between two pieces of content
     (slideshow, 200 ms) and the dragged mini player settling (200 ms).
3. **One gentle curve.** Everything that enters uses **`Soft` = cubic-bezier(0.2, 0, 0, 1)**: a
   calm start and a long, soft landing.
4. **Leave faster than you arrive.**
   - Exits are about 25–30 % shorter than entries.
   - Exits use opacity only, with `Exit` = cubic-bezier(0.4, 0, 1, 1).
5. **Instant where it matters.**
   - Next / previous image, play / pause, seeks and hover colours change at once.
   - After a menu item is chosen, the menu disappears at once, so the result is seen
     immediately.
6. **Reduced motion means instant.** The OS setting or Settings › Appearance › Reduce motion
   makes every duration 0 (`motion::reduced()`). Chrome still hides after its idle time, with
   no fade.
7. **No timer when nothing moves.**
   - The frame clock (`motion::frames`, 16 ms) is subscribed only while a transition is running,
     and stops on its last frame.
   - Idle waits (chrome auto-hide, hover intent) are one deadline checked on the next event, not
     a polling timer.
   - Idle CPU stays 0.

## 2. Curves

| Name | Bézier | Use |
|---|---|---|
| `Soft` **NEW** | (0.2, 0, 0, 1) | every enter, glide and settle |
| `Exit` (= kit `Curve::In`) | (0.4, 0, 1, 1) | every exit |
| `Linear` | — | only the logo spinner's turn |

The kit's `Out` (0.16, 1, 0.3, 1, expo) and `Standard` (0.22, 1, 0.36, 1) start too abruptly
for "soft". They are replaced by `Soft` in Lucidra's widgets.

## 3. Tokens

| Token | Enter | Exit | What moves |
|---|---|---|---|
| `MENU` (context menus, drop-downs, track / speed menus) | 140 ms `Soft` | 100 ms `Exit` | opacity; scale 0.98 → 1 from the anchor corner (enter only) |
| `SUBMENU` | 120 ms `Soft` | 80 ms `Exit` | opacity only |
| `POPOVER` (autocomplete, tooltips where allowed) | 140 ms | 100 ms | opacity; translate 4 px from the anchor side (enter only) |
| `DIALOG` (confirm, shortcut sheet, settings) | 180 ms `Soft` | 130 ms `Exit` | opacity; scale 0.98 → 1. The dim behind it fades with the same timing. |
| `TOAST` (Undo, Copied) | 180 ms `Soft` | 130 ms `Exit` | opacity; rise 4 px (enter only) |
| `PANEL` (info panel, playlist panel slide-over) | 200 ms `Soft` | 150 ms `Exit` | opacity; translate 4 px from the end edge. No full-width slide. |
| `CHROME_IN` (media chrome appears) | 150 ms `Soft` | — | opacity only |
| `CHROME_OUT` (auto-hide after 2 s idle) | — | **180 ms** `Exit` | opacity only |
| `GLIDE` (segment thumb, rail bubble, scroll-to-date) | 180 ms `Soft` | — | position |
| `MORPH` (toolbar body swap: viewer ↔ selection bar) | 160 ms `Soft` | — | crossfade opacity |
| `ZOOM` (wheel, ±, double-click step) | 160 ms `Soft` | — | transform of the image |
| `SETTLE` (dragged mini player docks) | 200 ms `Soft` | — | position; the picked-up scale is 1.01 |
| `CROSSFADE` (slideshow "fade") | 200 ms `Soft` | — | opacity between two images |
| `THUMB_IN` (thumbnail arrives in the grid) | 120 ms `Soft` | — | opacity only |
| Hover, press, focus, selection colours | 0 ms | 0 ms | instant (kit rule: states change colour only) |
| Next / previous, play / pause, seek | 0 ms | 0 ms | instant (the "Instant" pillar) |

## 4. Kit alignment (`crates/lucidra-kit/src/motion.rs`, read-only here)

| Kit today | Lucidra (this page) | Change for the code PR |
|---|---|---|
| `OPEN` 210 ms, `Curve::Out`, `OPEN_SCALE` 0.93, `RISE` 8 | `MENU` 140 / `DIALOG` 180, `Soft`, scale 0.98, rise 0 (menus) or 4 (toasts, popovers) | shorten, add `Curve::Soft`, `OPEN_SCALE` → 0.98, `RISE` → 4 |
| `CLOSE` 150 ms `In` | 100 (menus) / 130 (dialogs, toasts) `Exit` | shorten |
| `MORPH` 190 | 160 | shorten |
| `GLIDE` 200 `Standard` | 180 `Soft` | shorten, new curve |
| `DOCK` 240 `Standard` | `SETTLE` 200 `Soft` | shorten |
| `TOAST` 200 `Ease`, `TOAST_RISE` 8 | 180 / 130, rise 4 | shorten, smaller rise |
| `PANEL_OPEN` / `PANEL_CLOSE` 220 / 180 | 200 / 150, translate 4 px plus fade instead of a full slide | shorten; replace the slide |
| `DRAG_SCALE` 1.012 | 1.01 | — (the same, to the eye) |
| `FRAME` 16 ms, `frames()` only while subscribed | unchanged | — |
| `reduced()` / `prefer_reduced()` | unchanged: all durations 0 | — |

The design spec §4.7 media tokens (`CHROME_IN` 150, `ZOOM` 160, `CROSSFADE` 160 → 200) move here.
`CHROME_OUT` changes 200 → 180.

**Subtree fade.** Chrome and menu fades use the kit's `fade::scoped` / `fade::fade` (2026-12-12,
ADR 0014): every colour of the subtree at the scope's alpha, the glass by its coverage. The app's
faders (`lucidra-app/src/fades.rs`): media chrome (Viewer, Player, song stage), context menus, the
floating player's entrance and the floating panel. Instant with reduced motion and on the CPU
renderer. A widget that cannot fade yet (the floating player leaving) appears and disappears
instantly: instant is always acceptable, an abrupt slide is not.

## 5. Checks (for the PRs that implement this)

- A test asserts that every duration is ≤ 200 ms and every transform is ≤ 4 px or ≥ 0.98 scale.
- A test asserts that no curve overshoots: y stays in [0, 1].
- The idle-CPU budget (0 %) is measured with a menu, a toast and the chrome after they have
  settled.
- Reduced motion: goldens of the first frame equal those of the last frame.
- The six later uses (`docs/specs/motion-rest.md`: dialogs, submenus, toolbar morph, viewer zoom,
  slideshow crossfade, thumbnails) are inside the same checks: `ac_polish_10` lists their tokens
  (all ≤ 200 ms, submenu and dialog exits shorter than entries, scale ≥ 0.98), the curves test covers
  `Soft` for the zoom's easing, and `ac_mr_*` assert instant under reduced motion and on the CPU
  renderer, a retargeted zoom without a jump, thumbnails read back from the cache without a fade, and
  that no frame clock runs at rest. A frame of each animation allocates nothing
  (`tests/motion_rest_perf.rs`).
