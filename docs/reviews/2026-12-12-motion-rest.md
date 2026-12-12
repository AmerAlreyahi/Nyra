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
