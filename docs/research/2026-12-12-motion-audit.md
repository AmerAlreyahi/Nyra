# Motion audit, 2026-12-12 (branch claude/sleepy-cannon-e4uhiu after motion-rest)

Read-only audit of every visible state change. Paths relative to `crates/`. Input for
`docs/specs/motion-lively.md`.

## What animates today (9 kinds)

Media chrome fade (viewer, video, song stage); dialog fade + 0.98 scale; context-menu fade + scale;
submenu fade; Up next / Info panel fade + 4 px; floating player rise on entry; viewer zoom-step glide;
thumbnail fade-in; the resume card's countdown steps on the 250 ms beat (no tween).
Tokens defined but never used: `GLIDE`, `MORPH`, `DOCK`, `TOAST*`, `CROSSFADE`, `RISE`, `DRAG_SCALE`,
`DRAG_EDGE`. Kit primitives never used by the app: `edge_slide`, `slide_pages`, `slide_over`,
`popover::anchored_rising`, `modal::over_rising`, `spinner`, `scroll::floating`.
The floating player's rise and the panel slide check reduced motion but not the CPU renderer
(`lucidra-app/src/current.rs:215-226`).

## No motion today

- **Shell:** screen switch (app.rs:1186-1203); sidebar collapse (app.rs:1213-1216) and groups
  (1217-1226); active-row indicator (view/mod.rs:432); sidebar counts arriving (view/mod.rs:478);
  back/forward enabled state; indexing line + bar width jump + progress steps (view/mod.rs:352-368);
  search pill focus; window maximise rim/radius (view/mod.rs:219-235).
- **Library:** filter chips + reorder (library.rs:677-683); Justified ↔ Square and reflow
  (library.rs:686-690); reflow on resize/sidebar; scroll-to-date jumps (library.rs:695-704); year rail;
  folder tree expand (library.rs:766-771); offline tile dim; menu target ring; tile hover/press;
  waiting → empty/grid; Found checklist ticks; notice line; Music Songs ↔ Recent; recently-played
  covers (no `THUMB_IN`); no drag-over-window feedback (app.rs:2405).
- **Viewer:** open/close from grid; next/previous; Fit/Fill/100 % choices (`snap()`); zoom popup;
  minimap appear; rotate/flip (viewer.rs:629-643); info panel open/close and Next button jump;
  fullscreen; placeholder → photo; error/empty cards; pointer hide.
- **Video:** page open/close; speed/subtitle/audio menus (video.rs:764-771); Up next ↔ Info tab;
  controls card shrink; resume card appear; error card + details; no on-screen volume indicator;
  expanded ↔ floating card.
- **Music:** song stage expand/collapse (app.rs:795-812); album art change; art re-centre; error card;
  queue reorder/remove/clear; queue cursor row; title/byline change.
- **Floating player / toast:** leave (current.rs:213); pill ↔ card; no pick-up scale; drop jumps to the
  corner (`DOCK` unused); resume toast show/hide (`TOAST` unused); no "Copied" feedback at all
  (app.rs:1812).
- **Settings:** page switch; search results; hit mark switches off instead of fading (comment at
  app.rs:2034 is wrong); toggle knobs jump (kit button.rs:353-400); segmented `glide` always 1.0 at every
  call site; slider; dropdown; theme/mode/language/size/density/transparency changes.
- **Menus / global:** menu keyboard row and type-ahead; menu failure line; tooltips (iced tooltip);
  focus ring; theme switch; onboarding.

## Hard-coded timing outside motion.rs

- `lucidra-kit/src/scroll.rs:387-388` (`HOLD` 900, `FADE` 300, linear, `request_redraw`), unused by app.
- `lucidra-kit/src/spinner.rs:19` (`TURN` 1200, linear; allowed).
- Widget lerps: `segmented.rs:199-200`, `current.rs:252-253`, `fades.rs:113`, `fades.rs:354`.
- Timers: `viewer.rs:33` and `video.rs:24` `IDLE` 2000 (twice), `video.rs:48` `RESUME_AFTER` 8 s,
  `current.rs:25` `TOAST_FOR` 4 s, `settings_search.rs:17` `MARK` 1500, `context.rs:493` `TYPED_FOR` 600,
  `player.rs:28` `DROP_BATCH` 600, `video.rs:64` `CPU_FRAME_EVERY` 80, double-click 400 ms three times
  (`app.rs:2165`, `video.rs:50`, `view/photo.rs:23`). `motion::BEAT` 250 ms polls these (0–250 ms late).

## What a new animated component must do today (why it isn't reusable)

1. Own its state in app `State` (add a `Fader` to `Fades`: struct, `new`, `follow`, `tick`, `moving`,
   `drop_finished`), or keep its own `Shown`.
2. Add its own `motion::frames()` subscription (app.rs:2056-2078); overlapping animations rebuild the
   view twice per frame.
3. Read alpha in the view and wrap with `fades::faded` / `layer`; raw images apply `fade::alpha()`.
4. Keep a "leaving" copy of the data, or its exit is instant (why the floating player and toast vanish).
5. Check `fade::cpu()` itself when not using `Fader`.

Missing entirely: a shared value tween (position/size), layout/size animation, colour crossfade, a shared
frame clock; the fade is per-widget colour multiplication, not group opacity (fade.rs:19-21).
