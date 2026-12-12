# Review: feat/motion-rest (2026-12-12)

## Review

Verdict: **fix first**. Reviewer is read-only; this table is the coordinator's relay.

| # | Severity | Where | Finding | Rule |
|---|---|---|---|---|
| 1 | High | `fades.rs`, `view/mod.rs`, kit `modal.rs` | A closing dialog still takes clicks and keys for its 130 ms: `fade::drawn` hooks only draw, so a second click on Remove sends `RemoveFolderConfirmed` again (`Cmd::RemoveRoot` twice), a Settings toggle can change after close, the dim's `CloseModal` swallows the page's first click, Tab can focus into the closing copy. Fix: make the kit's `Inert` hook public and wrap the closing layer in it; guard `RemoveFolderConfirmed`. Correct spec difference 2. | ENG-10, TST-01 |
| 2 | High | `fades.rs` `follow_sub` | `sub_shown` / `leaving_sub` never reset when the menu closes or another replaces it: the previous menu's submenu (Speed) fades out for 80 ms beside the new menu, clickable (hover Speed, choose 1.5x, right-click elsewhere). Fix: reset on no menu or a changed menu key; a closing submenu on a live menu is inert. | TST-01 |
| 3 | Medium | `fades.rs` `follow_dialog` | Settings to the Remove confirm (and back) is instant, contradicting spec difference 3. Make the confirm fade over a steady Settings. | AC-MR-1 |
| 4 | Medium | `view/viewer.rs` minimap | Reads `vw.view` (the target): the mark jumps during a glide and the minimap appears at glide start. Use `shown_view()`. | AC-MR-4 |
| 5 | Low | `fades.rs` | Reopening the same dialog while it fades out blinks (jump to 0). Retarget from the current alpha. | |
| 6 | Low | `zoom.rs` | Unused `Glide::retarget`. Delete. | ENG-03 |
| 7 | Low | `motion.rs` | `reduced()` with `testing` ignores the OS setting, and `lucidra-design` enables `testing` as a normal dependency. Use `TEST_REDUCED || REDUCED || USER_REDUCED`. | |
| 8 | Low | `motion_rest_perf.rs` | Claims thumbnail tick/alpha allocation counts but has no such loop. Add it. | AC-MR-8 |
| 9 | Low | `app.rs` subscription | Each animation subscribes its own `motion::frames()` (pre-existing pattern; two overlapping rebuild the view twice a frame). Do not fix now; add a ponytail marker. | ENG-11 |

Checked and fine: zoom anchor, drift, limits, snapping, RTL; thumbnail registry bounded; focus on the
first frame; clock at rest; skips of AC-MR-3 and AC-MR-5; goldens (4 sampled correct).

## Fixes

| Finding | Commit | Test (fails without the fix) |
|---|---|---|
| 1 | `fix(kit,app): a closing dialog takes no click, key or focus; Remove folder is confirmed once` | kit `modal::tests::a_closing_dialog_is_inert` (dim and card take no press when inert); app `review_remove_folder_is_confirmed_once` (no dialog open, another folder, a second click: one `RemoveRoot`). Kit `wrap::Hook::operates` hides the copy from keyboard focus walks. Spec difference 2 corrected. |
| 2 | `fix(app): no leftover submenu beside another menu; ...` | `fades::tests::review_a_new_menu_has_no_leftover_submenu` (the repro sequence: `sub_look(None)` is none, clock stops); the closing submenu on a live menu is wrapped in `context_menu::inert` |
| 3 | same commit | `fades::tests::review_the_confirm_fades_over_settings_and_a_reopen_does_not_blink` (confirm fades in and out, Settings steady) |
| 5 | same commit | same test (alpha continuous on reopen) |
| 4 | `fix(app): the minimap follows the drawn view during a zoom glide` | `tests/viewer.rs` `review_the_minimap_follows_the_drawn_view_during_a_glide` (a view whose target pan differs from its drawn frame renders as the drawn pan) |
| 6, 7, 8, 9 | `chore(app,kit): review lows` | 8: `tests/motion_rest_perf.rs` now counts the thumbnail loop (0 allocations); 7: `reduced()` reads all three; 6: deleted; 9: `ponytail:` marker above the subscriptions in `app.rs` |
| B1 | `fix(app): the Settings stack closing from its confirm fades together and is inert (break B1-B4)` | `tests/library.rs::review_a_closing_settings_stack_is_inert` (open Settings answers clicks; after Settings, confirm, then close at once, no click on the fading stack sends a dialog message) and `fades::tests::review_the_confirm_fades_over_settings_and_a_reopen_does_not_blink` (both layers fade, both closed copies). The confirm now has its own fader over the base dialog's (`Fades::confirm`, `confirm_look`). |
| B2 | same | same unit test (confirm asked again while it leaves: alpha continuous) |
| B3 | same | same unit test (Esc, Esc: Settings fades from 1.0) |
| B4 | same | same unit test (the confirm opened while Settings still fades in: Settings goes on) |
| B5 | same | `fades::tests::review_a_submenu_asked_again_while_it_leaves_does_not_blink` |
| B6 | `fix(app): a resize mid-zoom-glide leaves a set zoom where it is drawn; a non-finite wheel is ignored (break B6, B7)` | `viewer::tests::break_b6_b7_*` (resize mid-glide: zoom equals the drawn one; toward Fit: re-fitted). Chosen: end where it is for a set zoom, re-fit for Fit / Fill; `snap`'s comment now says it ends at the target. |
| B7 | same | same test (NaN, +/-inf and a NaN anchor leave the view untouched) |
| B8 | `docs: ...` | no code: `docs/perf.md` and the spec now say the zero-allocation claim is for the animation math only; `update` allocates 3-7 times a frame and a mid-fade Settings `view()` 2602 vs 2064 allocations at rest |
| B9 | none | Info, bounded and drains; left open |

## Break

Breaker (read-only), 2026-12-12, at `7e81b0a`. Harness: scratch copy of the worktree with two extra test
files (`tests/breaker.rs`, `tests/breaker_alloc.rs`, not committed), driving `State::update` / `view::view`
and clicking a 41 × 37 px grid of points through an `iced_runtime::UserInterface` built from the real
view. Release build, real-time sleeps between steps (the faders start at `Instant::now()`), GPU path
(`set_cpu(false)`). Note for future harnesses: `kit::testing::shot::renderer()` switches the fades to
the CPU path, so call `set_cpu(false)` again after rendering or every fade looks instant.

| # | Severity | Steps to reproduce | Expected | Actual | Evidence |
|---|---|---|---|---|---|
| B1 | Medium | Settings › Library › Remove (confirm over Settings) → Ctrl+K (`Message::FocusSearch`, `modal = None`) → click anywhere on Settings within 130 ms | The whole closing dialog is inert (as for Esc / Remove, review finding 1) and fades | The confirm fades and is inert, but Settings under it is drawn at full opacity and **live**: grid clicks sent `Library(ClearCache)`, `Library(CacheSize(1/2/4/8/16))`, `Library(PickFolder)`, `SettingsPage(..)`, `CloseModal` (203 of 595 points) while `state.modal == None`; it is also in the focus walk. After 130 ms Settings vanishes at once (no fade). Cause: `view/mod.rs` `Modal::RemoveFolder(id, Some(page))` draws Settings with `modal::layered(.., 1.0, Shift::NONE, false)`; the `ghost` flag and alpha reach only the confirm. Baseline (Settings closed with Esc): 0 dialog messages | `r2_realtime_ctrl_k_from_confirm` output; frame `scratchpad/breaker-mr/r2-ctrlk-mid.png` |
| B2 | Low | Settings › Library › Remove → Esc (back to Settings) → Remove again within 130 ms | Fades in from where it is (review finding 5) | Blinks: alpha 0.857 → 0.0. `follow_dialog`'s confirm branch does `jump(false)` before `set(true)`; finding 5's fix only covers None → dialog | `r1b` output |
| B3 | Low | Settings › Library › Remove → Esc → Esc again 40 ms later | Settings fades out from 1.0 | Settings jumps 1.0 → 0.857 (the confirm's fade alpha, lower the later the second Esc) and fades from there | `r1a` output |
| B4 | Low | Open Settings › Library, click Remove within 180 ms (Settings at alpha 0.55) | Settings keeps fading in | Settings snaps to 1.0 under the confirm (`layered(.., 1.0, ..)`) | `r1c` output |
| B5 | Low | Hover Speed ›, move off the row, back on within 80 ms | Submenu fades back in from where it is | Blinks: alpha 0.675 → 0.0 (`follow_sub` `(Some, _)` does `jump(false)`) | `b5_submenu_spam` output |
| B6 | Low | Wheel notch, then resize the window (or a DPI change, or rotate) 40 ms into the glide | Spec silent; `snap`'s doc says "the glide ends where it is" | Jumps to the target (drawn zoom 0.0161 → 0.0200, +24 %). Either `take_over()` there or reword the doc and list it as a difference | `b6` output |
| B7 | Info | Pre-existing, not this PR: `Viewer::Msg::Wheel { notches: NaN }` | Ignored | Zoom becomes NaN (until Fit). Infinity / ±1e30 / 0 / 1e-30 are fine | `b6` output |
| B8 | Info | AC-MR-8 scope | — | Zero allocations holds for the fader / glide / thumbnail math. Per frame through the app: `update(Motion)` 3, `update(Viewer Frame)` 3, `update(Library Frame)` 7 allocations (the update wrapper, pre-existing); `view()` with Settings mid-fade 2602 vs 2064 at rest (+26 %) | `breaker_alloc` output |
| B9 | Info | 10,000 thumbnails arrive within one frame | Registry bounded and drains | Drains on the first tick after 120 ms (tick 44 µs with 10k). The `fresh` map's capacity stays (about 0.8 MB after such a burst); not realistic with real decode rates | `b7` output |

Attacked and held (no finding):
- Dialogs: open/close/switch spam 1000× with 1–2 ms between steps: worst alpha step 0.043, no blink;
  `leaving_modal` drained; clock stopped. Click storm on every closing dialog (Remove from the tree,
  Settings, the `?` sheet, the confirm leaving back to Settings), LTR and Arabic: 0 messages from the
  closing copies; `RemoveFolderConfirmed` ×50 + Esc ×50 sends one `RemoveRoot`.
- Submenus: 1000 menus replaced quickly, with and without submenus, choice closes: no leftover
  `leaving_sub`, clock stops.
- Zoom (LTR and RTL, 4000 × 3000): 1000 notches in a burst (no jump, target 32×); a notch at max or min
  starts no glide; in/out alternating every frame (worst 0.7 % a frame); notch + pinch + drag
  interleaved (largest step is the pinch's own 7.2 %); next mid-glide is instant; a free-spinning wheel
  (a notch every 16 ms) moves smoothly (per-frame ratio rises 1.14 → 1.59, no stall) and lands 145 ms
  after the last notch.
- Thumbnails: 100k Timeline fling, 6 new thumbnails a frame: CPU side of a frame p50 64 µs, p99
  171 µs, max 1.1 ms; tiles read back from the cache (`wrote` 0) never fade; ids outside the catalog
  drain.
- Reduced motion switched on mid-animation: the dialog, the glide and the thumbnail fades snap on the
  next frame (no stall).
- Frame clock: after every scenario `fades.moving()`, `viewer.gliding()`, `library.fading()` and
  `current.moving()` are all false.
- Cost per frame (best of N): `update(Motion)` 1.4 µs; glide frame 1.3 µs; viewer `view()` 15 µs;
  Settings `view()` 127 µs mid-fade vs 128 µs at rest; CPU (tiny-skia) paint of the `?` sheet 9.6 ms
  mid-fade vs 8.6 ms at rest (the CPU renderer does not fade in the app).

Not covered here (needs a real window or GPU): wgpu frame time, live window drag-resize, the OS
reduced-motion switch on Windows.

**Open: 6** (B1 Medium; B2–B6 Low). B7–B9 are Info and stay open only if the owner wants them.
