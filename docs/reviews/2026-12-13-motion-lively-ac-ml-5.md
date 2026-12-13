# Review and break: motion-lively AC-ML-5 (viewer, players), branch `feat/motion-lively`, from `ca1b023`

Both reports said "fix first". The findings are as the lead passed them to the builder (R: reviewer,
B: breaker; the breaker's tests are brought in as `crates/lucidra-app/tests/motion_lively_review.rs`).

## Review

| Severity | Where | Finding | Rule |
|---|---|---|---|
| Med R/B1 | `viewer.rs` `go` | A held key slides every other step: a skipped step resets the slide to idle, so the next repeat slides again (100 of 200 steps slide, photos drawn at 8 to 26 % opacity: flicker). | ENG-10 |
| Low R | `current.rs` `follow_float`, `view/current.rs` | Resizing the window (or collapsing the sidebar) with a film in the floating card retargets `card_h` on every step: the card springs and clips. | ENG-10 |
| Low R | `app.rs` update | Allocations on each update: `follow_float` clones the title and byline, `follow_stage` builds the words (`format!`), `Card::of` clones the failure. | PLAN.md section 2 |
| Low R | `view/mod.rs` `stage_out` | The folding stage re-renders live state: after the queue is cleared the fold shows an empty stage. | ENG-10 |
| Low R | `view/mod.rs` `hero` | The first frame after opening the Viewer, the Player or the stage is empty (alpha 0 draws a `Space`). | AGENTS "show something immediately" |
| Low R | `player.rs` `ListAnim`, queue mutators | A queue that is cleared or replaced keeps the old list motion (rows glide for rows that are not the old ones). | ENG-10 |
| Low R | `kit media.rs` `stage_colour` | In a fade scope the Checker canvas and the video Surface do not fade (only the plain colours do). | ENG-10 |
| Low R | tests | No test for `dock_from` in the drop handler, nor for `dock` / `lift` / `card_h` in `view::current::layer`; DOCK and LIST missing from the whole-app AC-ML-7 / 8 scenarios; no mid-motion golden of the pill turning card. | TST-01 |

## Break

| Severity | Finding |
|---|---|
| Med B6 (lead decision) | PLAN section 2 "next image instant" and "show something immediately": the new photo must be fully opaque from its first frame; it faded in from 0 over the old one. |
| Med B2 | `Msg::Rotate`: turns pile up without limit (50 presses leave 50 quarter turns in flight, a held R spins many turns in one `GLIDE`). |
| Low B3 | `Spring::settled` reads `reduced()` live: turning reduced motion off again revives motions that reduction had stopped (a slide and a turn in flight). |
| Low B4 | `ListAnim::start` with a removal while one still settles: the previous leaving copy pops at about 74 % and the rows jump about 0.7 row per repeat of a held Delete. |
| Low B5 | A tick earlier than the last one restarts a clock. |

## Fixes

| Finding | Commit | Test |
|---|---|---|
| R/B1 held key slides every other step | `b299a24` "a held key slides once, decided by the time since the last step" (`last_step`: held when the step is less than `SLIDE` after the last, whatever the slide did) | `viewer::tests::ac_ml_5_a_held_key_slides_once_not_every_other_step` (200 steps: 1 slide; fails with the old rule: checked), `tests/motion_lively_review.rs::ac_ml_5_review_a_held_key_slides_once_and_the_new_photo_is_never_faint` (State level, EN + AR) |
| B6 new photo opaque at once (lead) | `462572d` `Slide::entering` is always alpha 1, only its place glides the last 40 px on top; the old one fades out underneath. Goldens `viewer-motion-slide-mid-*` (4) updated and looked at: the new photo is opaque and offset to the end edge, the dimmed old one shows on the other side | `anim::slide::tests::ac_ml_5_a_step_slides_in_from_the_travel_side` (alpha 1.0 at +0 and +16 ms, the old one fades), the review test above (alpha 1 a frame after every step) |
| B2 rotate piles up | `69179ee` the turn in flight is clamped to one quarter either way | `viewer::tests::ac_ml_5_rotate_presses_never_pile_more_than_a_quarter_turn` (fails without the clamp: checked), `tests/motion_lively_review.rs::ac_ml_5_review_rotate_spam_never_piles_up_turns` (50 presses, held R 2 s) |
| B3 reduce off revives motions | `88928b5` each `Spring` keeps the number of times reduction has come on (`REDUCE_GEN`) it began at; one begun before the last switch-on is at rest (no clock, no time compared, so a stale `now` cannot trip it) | `motion::tests::ac_ml_8_a_motion_reduce_stopped_is_not_revived` (fails without: checked), `viewer::tests::ac_ml_8_reduce_on_then_off_does_not_revive_a_slide_or_a_turn`, `tests/motion_lively_review.rs::ac_ml_8_review_reduce_on_then_off_revives_nothing` |
| R card resize springs and clips | `a9ed9b3` only a pill turning card (a different `Size`) starts the height glide; otherwise the height follows the width at once (a glide already running is retargeted) | `current::tests::ac_ml_5_a_resized_card_follows_the_width_and_does_not_glide` (fails with the old rule: checked) |
| R allocations: floating player | `332aca5` `view::current::look` borrows the title, byline and art; `Current::float_for` compares them with the kept `Gone` and only the progress moves in place unless something else changed | `current::tests::ac_ml_5_the_float_is_rebuilt_only_when_its_inputs_change` |
| R allocations: stage words | `dee0b39` `view::song::words_key` (a hash of the shown file, tags read, cover decoded, language, title); `follow_stage` builds the words only when it changes | `app::tests::ac_ml_5_the_stage_words_are_kept_for_the_fold_and_not_rebuilt_per_update` |
| R allocations: `Card::of` | not changed: it clones the error message each update, only while an error card shows (a rare, short state); marked `ponytail:` in `notes.rs` | none |
| R stage fold shows live state | `dee0b39` `State.stage_fold` keeps the `Words` the stage had when it closed; `view::song::view_as` draws the copy from it; let go once the copy is gone | same test (queue cleared while folding: the copy keeps the words, then `None`) |
| R first frame empty | `861af86` the grow is opaque (scale 0.94 to 1 only; alpha 1 from the first frame) | `view::tests::ac_ml_5_the_first_frame_after_opening_draws_the_page` |
| R/B4 list motion: replaced queue, rapid removes | `b4b1ee9` `ListAnim` is a bounded list (8) of changes in flight, oldest first: a row's drawn offset is the sum of every change's offset, each looked up at the index the newer changes give it, so a new glide starts from where the row is drawn; each leaving copy keeps its own fade, moved by the newer changes; `reset()` on `Msg::Clear` and `Msg::PlayList` | `now_playing::tests::ac_ml_5_a_change_in_flight_carries_the_older_offsets` (no jump of a row), `player::tests::ac_ml_5_rapid_removals_keep_every_leaving_copy_and_stay_bounded`, `ac_ml_5_a_replaced_queue_resets_the_list_motion`, `ac_ml_5_queue_reorder_and_remove_glide_and_the_clock_stops`, `tests/motion_lively_review.rs::ac_ml_5_review_held_delete_on_a_10k_queue` |
| R stage colour in a fade scope | smaller fix, `861af86` + `b91816b`: the hero no longer fades, so no page with a Checker canvas or a video Surface is ever in a fade scope; the only fade scope with a stage is the song stage folding (the plain theme colour, which fades). The comment in `media.rs` says so | covered by the hero test above |
| R TST-01 gaps | `af261fa`, `d7f5af5`: DOCK and LIST are scenarios of `ac_ml_7` / `ac_ml_8` (whole app, 31 now), the layer's use of dock, lift and card height is tested by pixels, the drop handler wiring by state; golden `player-motion-pill-card-mid-*` (4, looked at: the card is a clipped box growing upward from the pill) | `tests/motion_lively_app.rs` (2 scenarios), `tests/player_motion.rs::ac_ml_5_the_layer_draws_the_dock_the_lift_and_the_card_height`, `ac_ml_8_mid_motion_pill_to_card`, `app::tests::ac_ml_5_a_drop_in_the_other_corner_starts_the_dock_glide` (fails without the `dock_from` call: checked) |
| B5 backwards tick | not fixed, noted: `Instant` from the OS is monotonic, so a backwards tick cannot happen in the app; clamping `State.now` would break the tests that jump the clock forward and then use the real time. A backwards or huge tick never panics and settles | `tests/motion_lively_review.rs::ac_ml_5_review_hostile_time_settles` |

Git: history is left as it is (the owner squash-merges).
