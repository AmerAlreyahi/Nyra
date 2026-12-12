# 2026-12-12: lively motion, Part A (foundation), builder

Branch `feat/motion-lively` (from `origin/claude/sleepy-cannon-e4uhiu` at `ddb9c28`). Spec
`docs/specs/motion-lively.md`, ADR `docs/decisions/0016-motion-springs-and-widgets.md`, table
`docs/design/motion.md` (rewritten, still the one table).

## What was built

- **Tokens and springs** (`lucidra-kit/src/motion.rs`): every row of the spec's table as a constant, the
  behaviour timers (`IDLE`, `DOUBLE_CLICK`, `TOAST_FOR`, `MARK`, `TYPED_FOR`, `RESUME_AFTER`, `DROP_BATCH`,
  `CPU_FRAME_EVERY`, `SPIN`, scrollbar hold/fade) defined once; `Spring` (closed-form damped oscillator, ZETA 0.7 =
  4.6 % overshoot, retarget keeps position and velocity, exits critically damped and never cross),
  `Move`/`Shape`/`Pace`, `Shown` on top of it, `Enter` poses, `Moving`, `lerp`.
- **One shared frame clock**: `Message::Tick` and `State::animating()` replace the four `motion::frames()`
  subscriptions (the ponytail at app.rs is gone); idle = no subscription.
- **Widgets** (`lucidra-kit/src/anim/`): `Appear<T>` (kept leaving copy), `Switch<K>`, `Expand` (real animated
  layout size), `Glide<N>` and `Morph`, `Crossfade<T>`, `Stagger`, `Reactive` (= Lift + Press, widget-local,
  asks for its own frames only while it moves), `gallery` (every widget at start / mid / end).
- **The nine existing motions** migrated to the new values: dialogs (scale 0.9, rise 12), menus (0.92, rise 6),
  submenus (slide 8 px from the parent), floating panel and floating player (spring slide / rise), media chrome
  (180 / 220 ms), zoom glide (spring), thumbnails (160 ms), timers, segmented thumb (`lerp`).
- **Guard test** `lucidra-app/tests/motion_guard.rs` + `motion_guard_allow.txt` (5 lines, each with its reason).

## Tests per acceptance criterion

| AC | Tests |
|---|---|
| AC-ML-1 | `motion::tests::ac_ml_1_the_tokens_are_the_table`, `..._a_spring_overshoots_at_most_six_percent_and_settles_on_time`, `..._a_retarget_keeps_position_and_velocity`, `..._an_exit_never_overshoots`, `..._the_enter_pose_goes_from_its_start_to_rest`; `fade::tests::ac_fade_2` (Fader on springs); per widget: `anim::appear::tests::ac_ml_1_appear_*`, `anim::switch::tests::ac_ml_1_switch_*`, `anim::expand::tests::ac_ml_1_expand_moves_what_is_around_it` (layout follows) and `..._overshoots_a_little_...`, `anim::glide::tests::ac_ml_1_glide_*` / `..._morph_*`, `anim::crossfade::tests::ac_ml_1_*`, `anim::stagger::tests::ac_ml_1_*`, `anim::reactive::tests::ac_ml_1_hover_lifts_and_press_shrinks_then_springs_back`; `anim::gallery::tests::ac_ml_1_every_widget_moves_from_start_to_end` |
| AC-ML-2 | `lucidra-app/tests/motion_guard.rs` (`ac_ml_2_no_raw_motion_outside_motion_rs_and_the_widgets`, `ac_ml_2_the_rules_catch_what_they_name`). **Failed before the migration with 27 findings** (4 hand-made frame subscriptions, 11 raw durations, 3 token-arithmetic uses, 2 curve/progress calls, 3 lerps and the rest), passes after |
| AC-ML-7 | `ac_ml_7_a_frame_of_every_motion_allocates_nothing` (0 allocations / 1,000 frames), `ac_ml_7_frame_cost_per_animation` (release, <= 0.003 ms each), `app::tests::ac_ml_7_the_one_frame_clock_runs_only_while_something_moves` (idle = no clock), `motion::tests::ac_ml_7_at_rest_nothing_is_moving`, `anim::reactive::tests::ac_ml_7_reactive_asks_for_frames_only_while_it_moves` |
| AC-ML-8 | `motion::tests::ac_ml_8_reduced_motion_is_instant`; one reduced-motion + CPU-renderer test per widget (`ac_ml_8_*_is_instant_when_reduced_or_on_the_cpu` in each module) and `anim::gallery::tests::ac_ml_8_*` over the whole gallery; goldens `anim::gallery::tests::motion_gallery_goldens` (`crates/lucidra-kit/tests/fixtures/motion/<start|mid|end>-<theme>-<ltr|rtl>@1x.png`, 12 sheets) |

Goldens that changed because the dialog and thumbnail values changed: `library-motion-dialog-first-*`,
`library-motion-thumb-first-*` (the "last" frames are unchanged: they are the plain screen).

## Performance (release, Linux, no GPU; details in `docs/perf.md`)

| | Before (`ddb9c28`) | After |
|---|---|---|
| `Fades::tick` + `dialog_look` + `moving` per frame, p50 / p99 | 1,523 / 1,709 ns | **71 / 197 ns** (21x) |
| Frame of each new animation (build + layout + record draw), best | n/a | <= 0.003 ms; the 12-cell sheet 0.066 ms mid-motion vs 0.058 ms at rest |
| Allocations in 1,000 frames of every motion's maths | n/a | **0** |
| Frame clock subscriptions | 4 separate | 1, off at rest |

Not measured (no display or GPU here): the frame rate at the display's refresh on a real GPU and idle CPU
of the running app. Manual test for the owner is below.

## Differences from the spec, with reasons

1. **`Lift` and `Press` are one widget, `Reactive`** (`Look::BUTTON | TILE | PRESS`, helpers `lift`, `press`):
   both read the same pointer, and a hover that scales while pressed needs one transform. The **shadow
   growth** of a lifted tile is not done: it belongs to the tile's own style (ponytail in `reactive.rs`); do it
   when the grid tiles are migrated (Part B).
2. **"One wrapper call plus one state field"** holds for the widgets; the app also lists the field in
   `State::animating()` (one line, `Moving`) and steps nothing else. `Reactive` needs neither.
3. **Panel**: `PANEL_SHIFT` is 32 px with a fade for the floating panel (it sits 12 px from the window edge,
   so the view clamps the padding at 0); the real full-width slide with the content beside it on `Expand` is Part B
   with the panels.
4. **Chrome** slide of the bars (`CHROME_SHIFT` 8 px) is a token but not applied: the chrome is one faded
   layer today; applied when the bars are separate layers (Part B). Opacity timing is the new 180 / 220 ms.
5. **Zoom glide**: the zoom moves by a spring on its logarithm (an exit spring when zooming out: no dip under
   the end), the pan follows the zoom linearly so the anchored point stays under the pointer; it retargets by
   position, not velocity (ponytail in `viewer.rs`). Changed after the review (fix 1).
6. ~~`Switch` slide shows outside a small pane~~: fixed after the review (fix 6): the slide is clipped to the
   switch's own bounds (`Shift::clipped`).
7. **Guard rules** are textual (a lerp by any named factor, `a*(1-t)+b*t`, hand progress, frame subscriptions,
   ms literals); static drawing maths (colour mixes, a static outline) is allow-listed one by one with its
   reason. A motion spelled in a way no rule names would not be caught. See `docs/reviews/2026-12-12-motion-lively.md`.
8. The `Fader` API (`set`, `jump`, `tick`, `alpha`, `moving`) is unchanged; `alpha` is clamped to 0..1 and
   `Fader::shift(enter, origin)` is new. `Fades::alpha` call sites did not change.

## Manual test for the owner (a real GPU, the PC)

1. Build `feat/motion-lively`, run, open Settings (Ctrl+,) and close it: the dialog should grow from 0.9 with a
   little overshoot and rise 12 px; closing is quicker and does not bounce.
2. Right-click a tile: the menu grows from where you clicked, rising 6 px; open a submenu: it slides 8 px.
3. Open a video, wait for the chrome to hide and bring it back; play a song and open the panel.
4. Turn on Settings > Appearance > Reduce motion: every one of these is instant.
5. Watch CPU at rest (Task Manager): ~0 % with nothing moving.
6. Tune: edit the constants in `crates/lucidra-kit/src/motion.rs` (and `docs/design/motion.md`), then
   `LUCIDRA_UPDATE_GOLDEN=1 cargo test -p lucidra-kit motion_gallery` and look at `tests/fixtures/motion/`.

## Open questions for the lead / owner

- Is 4.6 % overshoot (ZETA 0.7) right, or should dialogs be livelier (0.6 = 9.5 %, over the spec's 6 % cap)?
- Part B: where should the app's "now" come from for views? Proposal: a `now: Instant` on `State` stamped in
  `update` and on every `Tick` (the view passes it to the widgets' `view(now, ..)`).
- `docs/STATUS.md` and `docs/NEXT_SESSION.md` were not edited (lead's to fold in).

## After the review: fixes and Part B status (Handover)

- The review's 9 findings and the lows are fixed, one commit each (`docs/reviews/2026-12-12-motion-lively.md`
  has the table: finding, commit, test). Gate in `target-ml`: `cargo fmt --all --check`, `cargo clippy
  --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast`: all green.
- Part B started, motion layer only (no `may_hide`, no key or mouse mapping touched):
  - `State.now` (the time of the message being handled; a `Tick`'s own instant) and `State.pages`, a
    `Switch<Route>`: **AC-ML-3 PAGE is done** (navigation slides the page, Back from the start edge, RTL
    mirrored, the floating player stays above, the clock stops after). Test:
    `app::tests::ac_ml_3_a_navigation_slides_the_page_and_the_clock_stops_after`.
- **Done since** (each its own commit, gate green after the block):
  - AC-ML-3 HOVER, PRESS: every live `focus::Stop` (all kit buttons, icon buttons, chips, nav rows) is a
    `Reactive` (`Look::BUTTON`, `.look(..)` overrides); disabled stops and arrow-driven controls (sliders)
    are not; the CPU renderer draws them at rest. Test `focus::tests::ac_ml_3_a_live_press_is_reactive_...`.
  - AC-ML-3 EXPAND: `Expand::width_from`, `sidebar::sidebar_with`, `State.side`, `State.group_x`.
    Tests `sidebar::tests::ac_ml_3_the_sidebar_width_animates_...`, `..._a_group_opens_by_height_...`,
    `app::tests::ac_ml_3_the_sidebar_and_its_groups_animate_and_the_clock_stops`.
  - AC-ML-3 APPEAR + GLIDE: the indexing line (`State.indexing`, `State.index_share`,
    `State.sync_indexing()`); `app::tests::ac_ml_3_the_indexing_line_appears_...`.
  - AC-ML-3 GLIDE: the window rim and corner radius (`State.rim`); `ac_ml_3_maximise_glides_the_rim_...`.
  - AC-ML-4 STAGGER: `Library.stagger`, restarted on a filter change, a layout change and `arrived()`;
    tiles numbered by their place on screen; `app::tests::ac_ml_4_the_grid_staggers_on_enter_filter_...`.
  - Perf: `tests/motion_lively_perf.rs::ac_ml_3_page_switch_frame_cost` (release, whole window, empty
    Folders page): mid-slide 0.368 ms best, at rest 0.255 ms best.
- **Done in the second builder session** (each its own commit; test names carry the AC id):
  - AC-ML-6 GLIDE toggle knob (`anim::Follow`, `button::toggle`); AC-ML-3 GLIDE the sidebar's open mark
    (`Item.lit`, `State.lit_x`); AC-ML-4 GLIDE segmented thumbs (`anim::Thumb`, `lively.rs`), scroll-to-date
    (`Library.jump`), grid tile `Look::TILE`; AC-ML-4 EXPAND folder tree (`Library.tree_x`); AC-ML-4
    CROSSFADE empty/grid (Timeline only, `State.body`); checklist tick pop (`Follow::scaling`); THUMB_IN
    for Recently played covers (`player.art_at`); APPEAR the drop target (`Message::DropOver`).
  - AC-ML-6 SWITCH Settings pages and the nav's results (`State.settings_pages`, `settings_find`);
    CROSSFADE the search hit's mark (`State.mark_fade`, fixes the wrong comment); MENU the drop-down menu
    grows and fades in (`dropdown.rs`); CROSSFADE theme / language / interface size (`State.veil`).
  - Perf (release, 100k placeholder tiles, `tests/motion_lively_grid.rs`, best/median): mid-stagger frame
    0.308 / 0.323 ms, at rest 0.287 / 0.317 ms, hover event+draw 0.013 / 0.014 ms (budget 2 ms).
    The allocation-count test moved apart from the grid tests (the counter is process-wide).
- **Differences the owner must approve**: the sidebar mark hands over by a cross-fade between rows, not one
  travelling bar (row y depends on animated group heights); the drop target is an inert tint with a 2 px
  ring, no words (no board design); the theme/language/size change dips through a veil of the old
  background colour, not a blend of two renders (no screen copy); the empty/grid crossfade covers the
  Timeline only; thumbs and the date jump carry `ponytail:` markers (a mid-glide choice restarts from the
  old choice; a wheel scroll outside the sent band cancels the jump).
- **Not done** (next, in this order):
  1. Search-pill focus ring and the global focus-ring `GLIDE` (needs a ring tracker in `focus.rs`);
     filter-chip active thumb (chips are buttons); grid reflow `LIST` (tiles gliding on resize / sidebar
     toggle); Videos page empty-to-grid crossfade; dialogs and menus at the new tokens.
  2. Goldens for changed screens and the gallery (only the Recently played golden settles its covers now).
  3. AC-ML-5 viewer and players: waits for `fix/ux-batch-1`.
  4. AC-ML-7 / 8 whole-app idle and reduced-motion proofs for the new motions, and the manual test script
     (a real GPU) for the owner.
- The page switch's leaving page keeps its widget state (scroll offset): `Switch` gives each content its own
  place in a 3-slot stack (`ac_ml_3_a_leaving_page_keeps_its_scroll_offset`).

## Third builder session: Part B continued (Handover, current)

Commits after `3379b76` (each its own, gate green at the end): filter-chip thumb (`segmented::filters`,
`lively::Pick::Filter`); Videos page empty/grid `Crossfade` (`State.videos_body`); grid reflow (`reflow.rs`,
`Grid::place`, `State::follow_reflow`, `view::library::reflow_rows`); focus ring glide (`anim/ring.rs`, hooked
in `focus::shade`); tooltip pill rise (`anim/hint.rs`, `fade::moved_by`); search pill edge (`anim/glow.rs`);
mid-motion goldens; whole-app AC-ML-7/8 proofs (`tests/motion_lively_app.rs`).

AC -> tests (new this session):

| AC | Test |
|---|---|
| AC-ML-4 GLIDE chips | `app::tests::ac_ml_4_the_filter_chip_thumb_glides_and_the_clock_stops`, `segmented::tests::ac_ml_4_the_filter_chip_thumb_moves_between_chips` (fails with the glide removed: checked) |
| AC-ML-4 CROSSFADE Videos | `app::tests::ac_ml_4_the_videos_page_crossfades_from_empty_to_grid` |
| AC-ML-4 LIST | `grid::tests::ac_ml_4_a_tiles_place_is_where_its_row_puts_it`, `app::tests::ac_ml_4_the_grid_reflows_by_gliding_and_the_clock_stops`, `tests/motion_lively_grid.rs::ac_ml_4_the_reflow_ends_on_the_layout_the_view_really_has` (the expected width is the real laid-out width), perf `ac_ml_4_grid_frame_cost_100k` |
| AC-ML-6 focus ring GLIDE | `anim::ring::tests::ac_ml_6_the_focus_ring_glides_between_controls`, `..._a_gone_ring_appears_in_place_and_reduced_motion_jumps` |
| AC-ML-6 search pill | `anim::glow::tests::ac_ml_6_the_search_pills_edge_fades_in_and_out` |
| AC-ML-6 tooltip POPOVER | `anim::hint::tests::ac_ml_6_a_tooltip_pill_rises_into_place` |
| AC-ML-6 dialogs, menus, submenus | already on the new tokens since Part A (`fades::tests` assert `DIALOG_ENTER`, `MENU_ENTER`, `SUBMENU_ENTER`; closing copies inert: `modal::tests::a_closing_dialog_is_inert`, `context_menu::tests::ac_fade_5_...`) |
| AC-ML-7 whole app | `tests/motion_lively_app.rs::ac_ml_7_every_app_motion_moves_then_the_clock_is_off` (12 scenarios) |
| AC-ML-8 whole app | `tests/motion_lively_app.rs::ac_ml_8_reduced_motion_makes_every_app_motion_instant` (OS and app switch) |
| AC-ML-8 goldens | `tests/library.rs::ac_ml_8_mid_motion_page_sidebar_and_chip_thumb` (page, sidebar with reflow, chip thumb; Daylight + Sapphire, LTR + RTL, all looked at) |

Differences the owner must approve (new):
- Filter chips: chips are 28 px with the chosen fill belonging to one thumb; the old chosen chip's border is
  transparent (the thumb draws it). At rest identical (every Timeline golden unchanged).
- Reflow: the new layout is laid out at the width the card WILL have (`content_width`, verified equal to the real
  one by test), while the card edge slides with the sidebar; tiles pass over each other mid-glide. A width change
  mid-glide keeps the old layout as the start (a tile can step a little); the Folders grid does not reflow.
  A reflow draws tiles by absolute place (a `pin` each), without the `STAGGER` wrapper.
- Focus ring: drawn by the newly focused control at the interpolated place (it can be hidden behind a later
  sibling for a frame or two); it appears in place when nothing drew a ring in the last 400 ms.
- Tooltip: rises 6 px, no fade (the pill's text colour is fixed when it is built); no exit motion (iced drops
  the overlay at once).
- Search pill: the edge fades with `WIDGET` pace; one shared glow for the window.
- No popover is used by the library window today (kit-only `popover::anchored_*` for Snip), so `POPOVER` is
  applied to tooltips only.
- `docs/STATUS.md` / `docs/NEXT_SESSION.md` not edited (the lead's).

Not done: AC-ML-5 (viewer, video, song, mini player): another branch. The gallery sheets have no cell for the
ring, the glow or the tooltip (they are drawn by the window, not by a widget with its own state).

## Manual test for the owner on Windows (a real GPU)

Build `feat/motion-lively`, run it, with a library of a few thousand photos.

1. Page switch: click Folders, Albums, then the back arrow: the page slides 24 px and fades; Back comes from
   the other side. In Arabic the sides are swapped.
2. Sidebar: Ctrl+B (or the panel button): the sidebar eases narrow; the grid's tiles glide to their new places
   as the card widens; drag the window's edge: tiles follow with a small lag.
3. Chips: click Photos, then Videos on the Timeline: one pale thumb slides between the chips. Layout
   Justified | Square: the same.
4. Videos page with no videos, then add a folder with videos: the empty text fades into the grid.
5. Keyboard: press Tab repeatedly over the sidebar and the buttons: the focus tint glides from control to
   control. Click the search pill (or Ctrl+K): its blue edge fades in; Tab away: it fades out.
6. Hover a tool button for a moment: its tooltip rises 6 px into place. Hover a tile: it lifts; press a button:
   it shrinks and springs back.
7. Ctrl+, (Settings): the dialog grows from 0.9 and rises; switch pages and type in its search: pages slide.
   Right-click a tile: the menu grows from the click; open a submenu.
8. Reduce motion: Settings > Appearance > Reduce motion (and the OS's animation switch): repeat 1 to 7: every
   change is instant.
9. Idle CPU: with nothing moving, open Task Manager > Details > Lucidra: CPU 0 % (a blinking caret in the
   search pill may show 0 to 1 %). Do 1 to 7 and watch the CPU settle back to 0 within a second. The frame
   rate during 2 should look like the display's refresh (60/120 Hz) with no stutter in a 50k-photo library.
10. Tune: constants in `crates/lucidra-kit/src/motion.rs` and `docs/design/motion.md`.

## Fourth builder session: fixes after the Part B review and break (Handover, current)

State: every finding of `docs/reviews/2026-12-12-motion-lively-b.md` is fixed or marked (table "Fixes" there, one
commit each, tests named by AC). Not pushed. Gate: fmt, clippy -D warnings, `cargo test --workspace` (see the
review file's end for the last run); `motion_lively_app` run 30 times, no failure.

What changed in behaviour:
- the layers over the window (menu, failure line, drop target, theme veil) are always in the tree (empty at rest);
- a reflow builds only the tiles near the screen in either layout (100k, release: 2.1 to 52 ms before, 0.3 to
  0.4 ms after, in every case at 50 % and 95 % depth);
- the page sliding out keeps its full grid; only the page shown runs the stagger, a gridless page runs no clock;
- the focus ring: the root begins each frame (`anim::ring::begin`), the focused control places the ring in its
  `update` (`ring::frame(bounds, radius, shell)`) and asks for frames itself; "gone" = no ring drawn in the last
  frame (no wall clock); NaN targets ignored;
- reduced motion: `Stagger::moving` obeys it, `Spring::retarget` jumps under it; a second theme change mid-veil
  continues from the veil's strength.

Open: the owner approves the new difference (dropdown menu has no exit motion, iced drops the overlay at once).
Next: PR for Part A + B (owner squash-merges; history has two commits that do not compile alone, `d9770a2`,
`7db8b44`, fixed by `ee7174c`), then AC-ML-5 (viewer, video, song, mini player) on another branch.
Manual test: the script above still applies; add: Tab, wait a second, Tab: the tint glides; change theme twice
fast: no flash; with Settings scrolled down, change theme: the scroll stays.
