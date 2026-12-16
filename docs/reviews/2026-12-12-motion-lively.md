# Review: feat/motion-lively part A (2026-12-12)

## Review

Review of feat/motion-lively part A: "fix first". Record the review verbatim as "## Review" in docs/reviews/2026-12-12-motion-lively.md plus a "## Fixes" table (finding, commit, test). Each fix gets a test that fails without it; then the gate in target-ml. Decisions: overshoot stays damping 0.7 (4.6 %); app `now` on State stamped in update/Tick — yes.
Must fix:
1 HIGH zoom.rs:215-225 — glide overshoots in raw zoom units: 8x→Fit 0.2 dips to −0.156 → clamped to MIN 0.01, photo shrinks to a dot ~100 ms, anchor drifts off pointer. Spring on log(zoom) (or no overshoot on zoom-out); test zoom never goes below min(from,to) and anchor holds.
2 HIGH appear.rs:80-95 — Appear::view returns the leaving copy live; wrap it in context_menu::inert when !on(); test a press on the leaving copy makes no message.
3 MED switch.rs / crossfade.rs / expand.rs:55-62 — tree shape changes between moving (stack/clip container) and rest (bare content) → content widget state (focus, scroll) resets when motion starts/ends. Keep the same structure always; test a focused text_input and a scrolled scrollable across the end of a motion.
4 MED expand.rs:55-62,78-86 — Expand::width ignores RTL (clips the start side) and re-lays out Fill content every frame; align to start edge per dir::rtl(), lay content out at full width; RTL width test.
5 MED motion_guard.rs:72-78 — take_while stops at the FIRST #[cfg(test)] anywhere, so library.rs 362–1259, button.rs 35–1069, popover.rs 26–280, tooltip.rs 44–123, video.rs 1212–1380 are unscanned; stop at `mod tests`. Widen rules: lerp `(b - a) * <any ident>` and a*(1-t)+b*t, Duration::new(, `as_secs_f32() /` hand progress (scroll.rs:461 does this — migrate it to motion::done), window::frames / time::every, f32 ms literals where practical; self-test one example per rule.
6 MED switch.rs — PAGE/SLIDE slide bleeds over the sidebar/neighbour pane (visible in gallery mid goldens); the ponytail's reason is wrong. Clip the switch layer now.
7 MED motion.rs:259-266,397-402 — "settled" at <1 % then snaps: exit spring pops 7–11 px on a 1000–1500 px Morph back, ~2 px on 300 px Expand. Settle to sub-pixel (e.g. higher omega for exits ≈9/len, or tolerance in absolute px); test last step < 0.5 px for 1000 px.
8 MED switch.rs go() — switching again mid-way resets the spring to 0: half-arrived screen jumps, leaving one vanishes. Continue from the current state; test two switches within 280 ms.
9 MED fixtures/motion/{start,end}-*-rtl@1x.png are byte-identical to LTR (gallery not mirrored: labels, stagger order, Glide knob end). Mirror the gallery in RTL.
Lows (same PR): Shape::Spring(z<=0) → NaN (clamp/debug_assert); add ponytail markers: zoom retarget by position only, CHROME_SHIFT unused, panel padding clamp — and list differences 3 and 4 in the spec; Morph::view negative padding when x/y < 0 (clamp); reactive.rs lift() doc says button look but returns TILE (add button helper or fix doc); switch/crossfade never clear `prev` after settle (prune); split future commits per GIT-03. Info: a close during an opening keeps rising briefly (≤1.1) — note it in motion.md.
Then continue straight into Part B (AC-ML-3…6) on the same branch after these fixes are committed — Part B is the screens; coordinate: another builder (fix/ux-batch-1) is changing viewer/video/song behaviour (may_hide, hover regions, key/mouse mapping, toolbar rebuilt as a 4-group tray without rims) — keep your Part B changes in the motion layer and expect a merge; don't touch may_hide or key mappings. Final message: fixes commits + tests, then Part B status.

## Fixes

Every test below was run once with the fix turned off and failed (the numbers are in the commit messages and the session note). Tests are in the crate of the file they test.

| # | Finding | Commit | Test (the criterion id is in its name) |
|---|---|---|---|
| 1 | zoom glide dips under its end | `bf9568b` | `lucidra-app` `viewer::zoom::tests::ac_ml_7_a_zoom_glide_never_dips_under_its_end_and_keeps_the_anchor` (zoom in `[0.2, 8]` at every ms, pan linear in the zoom; raw version dipped to 0.186 at 111 ms) |
| 2 | leaving `Appear` copy was live | `82d0882` | `lucidra-kit` `anim::appear::tests::ac_ml_1_appear_leaving_copy_takes_no_press` |
| 3 | tree shape changed between motion and rest | `15e3937` (+ `df60f8a` clippy), `9f56f66` | `anim::switch::tests::ac_ml_1_switch_keeps_the_content_state_across_the_motion`, `anim::crossfade::tests::ac_ml_1_crossfade_keeps_the_content_state_across_the_motion` (focus and a 50 px scroll across the start and the end; both fail with the bare-content rest). `anim::expand::tests::ac_ml_1_expand_keeps_the_content_state_across_the_motion` passes with the old shape too (iced's positional diff kept the state through a container-for-bare swap in this case), so Expand's change is the same-tree rule applied for safety, not a proven bug |
| 4 | `Expand::width` RTL and full-width layout | `b9ddc02`, `2e7296f` | `anim::expand::tests::ac_ml_1_expand_width_anchors_at_the_start_edge_in_rtl`, `..._expand_lays_the_content_out_at_full_width`, and `..._expand_clips_what_it_draws` (found on the way: `container().clip(true)` only narrows the children's viewport, quads still drew outside the box) |
| 5 | guard stopped at the first `#[cfg(test)]`, narrow rules | `12667ac`, `16e66b2` | `lucidra-app/tests/motion_guard.rs`: `ac_ml_2_the_scan_stops_at_mod_tests_not_at_the_first_cfg_test`, `ac_ml_2_the_rules_catch_what_they_name` (one example per rule plus variants and a non-motion example per rule that must pass). `scroll.rs` now uses `motion::done`, the spinner `motion::spin`; 7 static-maths lines are allow-listed with a reason, 1 test-helper line too |
| 6 | PAGE/SLIDE bleeds over the neighbour | `9f56f66`, `9faf5ba` | `anim::switch::tests::ac_ml_1_switch_slide_is_clipped_to_its_pane` (a blue sidebar next to the switch stays pure blue mid-slide) |
| 7 | spring snapped at `len` with 0.7 % left | `325e398` | `motion::tests::ac_ml_1_a_spring_settles_to_sub_pixel_before_it_ends` (1000 px exit and enter, 300 px exit and enter: the last millisecond moves < 0.5 px, no 1 % step in the last 20 ms; the exit left 7.4 px) |
| 8 | switching again mid-way reset the spring | `e2e2b10` | `anim::switch::tests::ac_ml_1_switching_again_midway_does_not_jump` (the picture at the instant of a second `go` is the one just before it, at 60, 120 and 200 ms; both earlier screens still leave) |
| 9 | gallery RTL identical to LTR | `52b24cc` | `anim::gallery::tests::ac_ml_1_the_gallery_is_mirrored_in_rtl` (the sheet at every phase and each directional cell differ between LTR and RTL); goldens regenerated and looked at, all 6 LTR/RTL pairs now differ |
| low | `Shape::Spring(z <= 0)` NaN | `325e398` | `motion::tests::ac_ml_1_a_bad_damping_ratio_is_not_nan` |
| low | ponytail markers (zoom position-only retarget, `CHROME_SHIFT`, panel padding clamp); differences 3 and 4 in the spec | `c6a3a5d`, `b8067b2` | `rg "ponytail:"`; `docs/specs/motion-lively.md` "Differences from this spec" |
| low | `Morph::view` negative padding | `c6a3a5d` | `anim::glide::tests::ac_ml_1_morph_never_pads_negatively` |
| low | `lift()` doc said button | `c6a3a5d` | doc fixed, `button()` added (`Look::BUTTON`); no behaviour to test |
| low | `prev` never cleared | `e2e2b10` (Switch `prune`), `c6a3a5d` (Crossfade `prune`) | `anim::switch::tests::ac_ml_1_switching_again_midway_does_not_jump` (its last lines), `anim::crossfade::tests::ac_ml_1_crossfade_prunes_the_old_content` |
| low | one logical change per commit (GIT-03) | all of the above | one commit per finding, `git log --oneline origin/claude/sleepy-cannon-e4uhiu..` |
| info | a close during an opening rises up to 1.1 | `b8067b2` | `docs/design/motion.md` principle 3 |
