# 2026-12-13: Timeline zoom (builder)

Branch `feat/timeline-zoom` (from `claude/sleepy-cannon-e4uhiu` at `035cfdf`). Spec `docs/specs/timeline-zoom.md`
(AC-TZ-1…8; the built levels and the differences from the design are at its end). Owner decision "Timeline zoom"
(2026-12-13): full zoom like iPhone Photos / Samsung Gallery, from big tiles to months and years, anchored at the pointer.

## What was built

- **Core** (`lucidra-core`): `zoom.rs` the `Zoom` enum (Large, Medium, Small, Tiny, Months, Years; `bigger` /
  `smaller` stop at the ends); `[library] timeline_zoom` and `videos_zoom` in the settings (junk reads Medium).
- **Kit** (`lucidra-kit`): `zoom_input.rs`, the Ctrl (Cmd on macOS) + wheel / pinch step accumulator (`Pinch`) and the `zoomable`
  wrapper (a `wrap::Hook`: Ctrl + wheel over the area becomes `Zoomed { steps, at, area }` and is captured, a plain
  wheel scrolls). Listed beside `wrap` in the kit's architecture test as plumbing (no gallery sheet).
- **App** (`lucidra-app/src/zoom/`, one part per file): `shape.rs` (level to grid metrics, grouping, thin headings),
  `groups.rs` (`Ordered::regrouped`: the day sections cut by month or year; a year keeps six covers and its count;
  position maps between cuts), `anchor.rs` (the spot that stays put), `keys.rs` (Ctrl / Cmd `=` `-` `0`), `update.rs` (a step),
  `view.rs` (month and year headings). Tests in `anchor_tests.rs`, `groups_tests.rs`, `keys_tests.rs`, `shape_tests.rs`.
- **Reused, not rewritten:** `grid::Grid` (justified / square, virtualised; two small additions: `item_at`, and `place`
  returns `None` for an item no row holds), `reflow.rs` (the glide; now also a zoom step: a scroll shift, the old
  layout's sections, headings wait for the end), the year rail, the 320 px thumbnail cache and `want()` (it asks the
  level's own order, so Years asks covers only), the layout cache (one entry per grid, rebuilt on each step: a step builds the new level's layout, it does not hit a cache per level).
- `library.rs`: `layout(which, width, shape: impl Into<Shape>)` (a bare `GridLayout` is Medium, so callers and tests are
  unchanged), `ordered(which, grouping)` (cached cut), `year_of`, `scroll_to`, `From::Cover`.

## AC to tests

| AC | Tests |
|---|---|
| AC-TZ-1 | `zoom/keys_tests.rs`; kit `zoom_input::tests::ac_tz_1_a_plain_wheel_still_scrolls`; `tests/timeline_zoom.rs::ac_tz_1_keys_step_the_levels_and_reset` |
| AC-TZ-2 | core `zoom_tests::ac_tz_2_levels_step_in_order…`; `zoom/shape_tests.rs` (tiles per row: Large 2–3, Tiny 12–16, denser each step; Months / Years square); `zoom/groups_tests.rs` |
| AC-TZ-3 | `zoom/anchor_tests.rs` (pointer, top-left, month and year clicks); `tests/timeline_zoom.rs::ac_tz_3_*` (through the state, and a cover click opens no photo) |
| AC-TZ-4 | `tests/timeline_zoom.rs::ac_tz_4_a_step_glides_then_the_clock_stops_and_reduced_motion_is_instant` |
| AC-TZ-5 | core `ac_tz_5_the_level_is_remembered_per_page_and_junk_falls_back`; `tests/timeline_zoom.rs::ac_tz_5_each_page_remembers_its_own_level` |
| AC-TZ-6 | `library.rs::tests::ac_tz_6_every_level_asks_only_what_is_on_screen_and_the_year_cards_only_covers`; `tests/timeline_zoom_perf.rs` (ignored measurement, numbers in `docs/perf.md`) |
| AC-TZ-7 | `tests/timeline_zoom.rs::ac_tz_7_empty_library_does_not_zoom_and_the_rail_hides_at_years` |
| AC-TZ-8 | goldens `tests/fixtures/zoom-<level>-<daylight|sapphire|oled>-<ltr|rtl>@1x.png` (36); anchor tests; kit `ac_tz_8_*` (Ctrl + wheel lines = Windows pinch, Ctrl + pixel scroll = macOS / Linux touchpad, `Pinch::magnify` = the macOS gesture once iced forwards it) |

## Review round (2026-12-13)

- The shortcut and wheel modifier is `command()`: Ctrl on Windows and Linux, **Cmd on macOS** (the Mac convention);
  every "Ctrl" in these notes and the spec means that key. Tests send `Modifiers::COMMAND`.
- The held keys are one copy (`wrap::held`, set by the app from every `ModifiersChanged`; `context_menu` reads it too).
- One wheel event is at most 5 steps. The video length pill shows on every level but Tiny and fits narrow tiles
  by its own width (`view/pill.rs`; goldens `zoom-medium-portrait-*`, `zoom-months-portrait-*`).
- Sideways anchor: see the spec's "Built" section (the same-row neighbour under the pointer when the tile lands
  more than a tile away). A step made mid-glide leaves from the drawn places (`Reflow::after`).

## Pinch per OS (checked in the sources, `iced_winit` 0.14.1 and `winit` 0.30.13)

- Windows: a touchpad pinch arrives as Ctrl + wheel lines (winit refreshes the modifiers from `GetKeyState` on each
  wheel message). Handled. **Not run on a real Windows touchpad.**
- macOS: winit sends `WindowEvent::PinchGesture`; `iced_winit::conversion` has no arm for it, so no `iced::Event`.
  Not handled (needs iced upstream or a patch); Ctrl + two-finger scroll works. `Pinch::magnify` is ready.
- Linux: winit has no pinch event on X11 or Wayland; Ctrl + two-finger scroll works.

## Decisions waiting on the owner

- The differences listed at the end of the spec (no design board exists for months / years / density).
- macOS pinch: patch `iced_winit` (a fork) or wait for upstream?
- Add the zoom keys to the shortcut sheet (changes its strings and goldens)?
- Years covers are the newest six items of a year; a spread over the year is a later choice (`ponytail:` in `groups.rs`).

## Handover

Nothing in flight; all work is committed on `feat/timeline-zoom`. Not pushed.
