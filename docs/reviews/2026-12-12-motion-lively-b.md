# Review and break: motion-lively part B (branch `feat/motion-lively`, from `ec13dfc`)

Both reports said "fix first". Summaries as the lead passed them; the fixes are in "Fixes".

## Review

| Severity | Where | Finding | Rule |
|---|---|---|---|
| High R1 | `tests/motion_lively_app.rs` `ac_ml_7`, `ac_ml_8` | The two tests run in parallel and share the process-global `USER_REDUCED` (`fresh()` -> `State::apply` -> `motion::prefer_reduced`, kit `motion.rs`). The gate fails about 1 run in 4 to 6. | TST-02 |
| High R2 | `view/mod.rs:141-150` | `stack![window, veil / drop target]` added and removed changes the root of the widget tree: every theme / mode / language / size change and every file drag-over resets all widget state (Settings scroll to 0, focus lost). | ENG-10 |
| High R3 | `view/library.rs:437-443` `reflow_rows` | Builds the union of the two index ranges (`a.start.min(b.start)..a.end.max(b.end)`): deep in 100k that is 2k to 38k tiles a frame (27 to 63 ms on resize / maximise, Ctrl+B 2.1 ms at 50 %, 3.6 ms at 90 %). Far tiles would glide about 1e6 px. | PLAN.md section 2 |
| Med R4 | `app.rs:732-736`, `view/library.rs:401` | `arrived()` restarts `library.stagger` before the leaving Timeline / Videos copy is drawn: the outgoing page's tiles go blank and re-enter while sliding out (golden `library-motion-page-mid-daylight-ltr@1x.png`). Low: the clock also ran 600 ms on pages with no grid. | ENG-10 |
| Med R5 | kit `anim/ring.rs:17,66-83`, `focus.rs:387` | The focus ring jumps after any pause over 400 ms (an idle window draws nothing; "gone" is by the wall clock); `frame()` runs in `update` before the draw retargets, so nothing asks for the next frame (it works only because the glow host asks for one per key press; in the viewer, video and song the ring stays on the old control). Low: `GONE_AFTER` timing belongs in `motion.rs`. | ENG-10 |
| Low | `anim/stagger.rs` | `Stagger::view` returns a wrapper mid-entrance and the bare tile at rest: the tile's tree changes, the hover lift is lost. | ENG-10 |
| Low | `tests/motion_lively_grid.rs:177` | Passes without `Look::TILE`: assert the 4 px lift / 1.02 scale. | TST-01 |
| Low | tests | AC-ML-8 per-widget reduced tests missing for Follow (knob, tick), dropdown MENU, glow. | TST-01 |
| Low | `tests/motion_lively_app.rs:101` | The doc comment says a view is built; it is not. | VER-01 |
| Low | `view/library.rs:880` | `TREE_ROW = 32` duplicates tree row height 30 + spacing 2: one constant. | ENG-03 |
| Low | `player.rs` `art_at`, library `tree_x` | Never pruned, scanned on each `animating()`: prune on Tick. | PLAN.md section 2 |
| Low | glow host | Asks for a frame on every key / mouse press anywhere: only when focus moves. | PLAN.md section 2 |
| Low | `library.rs:693` | `last_scrolled` shared by Timeline and Videos: one per grid. | ENG-10 |
| Low | segmented filters | Allocates a Vec per view. | PLAN.md section 2 |
| Low | git | `d9770a2` / `7db8b44` do not compile alone (`ee7174c` fixes it), `6039f90` has an unused import. | GIT-03 |

Git: history is left as it is (the owner squash-merges); nothing is rewritten.

## Break

| Severity | Finding |
|---|---|
| High B1 | Same flake as R1: `ac_ml_7` / `ac_ml_8` share `USER_REDUCED`; fails about 1 in 4 to 6 runs. |
| High B2 | `reflow_rows` on resize / maximise deep in 100k: 2k to 38k tiles built per frame, 27 to 63 ms; Ctrl+B 2.1 ms at 50 %, 3.6 ms at 90 % (`brk_reflow_deep_scroll_big_resize_100k`, `brk_sidebar_toggle_deep_scroll_100k`). |
| Med B3 | The focus ring jumps after a 450 ms pause (`brk_ring_glides_after_a_human_pause`); in viewer / video / song nothing asks for frames, the ring stays on the old control. |
| Low B4 | `Stagger` `moving()` ignores `reduced()`. |
| Low B5 | `Spring::settled` reads `reduced()` at read time: turning reduction off again revives finished motions. |
| Low B6 | `follow_look`: a second theme change while the veil fades resets its alpha to 1.0 in the stale colour (a flash). |
| Low B7 | The ring takes NaN / infinite targets (poisons the glide for the next control). |
| Low B8 | Dropdown has no MENU exit (120 ms, inert closing copy); hit areas mid-grow are those of the grown size (fine). |

## Fixes

| Finding | Commit | Test |
|---|---|---|
| R1 / B1 flake | `d884f7c` | `motion_lively_app` runs `TURN` mutex around both tests, flags reset first; 30 runs of the binary: 0 failures |
| R2 layer slot | `14b9b97` | `tests/motion_lively_tree.rs::ac_ml_8_the_theme_veil_and_the_drop_target_keep_the_widget_tree` (fails with the old `stack!` added / removed) |
| R3 / B2 reflow | `c1ae52e` | `tests/motion_lively_grid.rs::ac_ml_4_reflow_deep_in_100k_stays_within_2_ms` (release, ignored; the breaker's two cases at 50 % and 95 %, Justified and Square, Ctrl+B and resize) |
| R4 page slide | `7e52b51` | `app::tests::ac_ml_4_the_grid_staggers_on_enter_filter_and_layout` (no clock on a gridless page); the leaving copy builds bare tiles |
| R5 / B3 / B7 ring | `2c67fd7` | `anim::ring::tests::ac_ml_6_the_ring_glides_after_a_human_pause_and_asks_for_frames`, `..._a_target_that_is_not_a_number_does_not_poison_the_ring`, the two earlier ring tests rewritten through the frame flow |
| B4 / B5 reduced | `fddafd8` | `anim::stagger::tests::ac_ml_8_stagger_is_instant_when_reduced_or_on_the_cpu`, `motion::tests::ac_ml_8_reduced_motion_is_instant` ("not revived") |
| B6 veil flash | `f31d26f` | `app::tests::ac_ml_6_a_second_change_mid_veil_does_not_flash` |
| Low: Stagger tree | `0f786ea` | `anim::stagger::tests::ac_ml_1_a_tile_keeps_its_tree_from_entering_to_rest` |
| Low: tile test without `Look::TILE` | `ab0e498` | `ac_ml_4_a_tile_answers_the_pointer` pins 1.02 / -4 px of `Look::TILE` (the tie to the view's `.look(..)` is by code, not by pixels: the test renderer lifts instantly) |
| Low: per-widget AC-ML-8 | `e004242` | `follow::..ac_ml_8_a_followed_value_is_in_place_when_motion_is_reduced` (knob, tick), `dropdown::..ac_ml_8_the_menu_asks_for_no_frames_when_motion_is_reduced`, `glow::..ac_ml_8_the_edge_is_instant_when_motion_is_reduced` |
| Low: doc comment claims a view build | `ab0e498` | `ac_ml_7` now builds a view mid-motion for every scenario |
| Low: `TREE_ROW` | `56fccb8` | `TREE_ROW_H` + `TREE_GAP`, used by the row and the list height |
| Low: `art_at`, `tree_x` never pruned | `c49a512` | `library::tests::ac_ml_7_a_finished_tree_motion_is_pruned`, `player::tests::ac_ml_4_a_cover_that_arrives_fades_in` |
| Low: goldens | `1af2d10` | the four `library-motion-page-mid-*` goldens regenerated; looked at (Daylight LTR: the Timeline tiles stay, fading out, under the Folders page) |
| Git (d9770a2 / 7db8b44 / 6039f90) | no change | history left as it is; the owner squash-merges |

## Not fixed (marked, with the reason)

- Glow host asks for one frame per press or key anywhere: the host cannot see the pill's focus; marked `ponytail:` in `anim/glow.rs`. The focus ring no longer depends on it.
- `last_scrolled` shared by Timeline and Videos: `Msg::Jump` carries no grid; marked `ponytail:` in `library.rs`.
- Segmented filters allocate a few small Vecs per view (2 to 4 options each): too small to measure; left.
- Dropdown MENU exit (B8): the menu has an enter (grow + fade) and no exit; iced drops the overlay at once. Difference for the owner to approve, with: hit areas while the menu grows are those of the grown size (fine).

## Measured (release, best of 10, a whole-window frame mid-reflow, 100,000 photos)

| Case | Before | After |
|---|---|---|
| Ctrl+B, Justified, 50 % | 2.12 ms | 0.37 ms |
| Ctrl+B, Justified, 95 % | 3.76 ms | 0.37 ms |
| Ctrl+B, Square, 50 % | 2.65 ms | 0.34 ms |
| Ctrl+B, Square, 95 % | 4.67 ms | 0.31 ms |
| resize 900 -> 2560, Justified, 50 % | 39.02 ms | 0.34 ms |
| resize 900 -> 2560, Justified, 95 % | 47.71 ms | 0.31 ms |
| resize 900 -> 2560, Square, 50 % | 44.75 ms | 0.34 ms |
| resize 900 -> 2560, Square, 95 % | 52.63 ms | 0.29 ms |
| resize 2560 -> 900, Square, 95 % | 49.02 ms | 0.32 ms |
| resize 2560 -> 900, Justified, 50 % | 21.10 ms | 0.32 ms |
