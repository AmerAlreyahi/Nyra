# Review + break: floating player (2026-12-07)

Reviewed merge `5f0c0e6` (reviewer + breaker, verdict **fix first**). Fixes on branch
`claude/floating-player-fixes` from `6e63eaf`. Each finding has a test that fails without its fix
(TST-01), named after it.

| Severity | Finding | Fix | Test |
|---|---|---|---|
| blocker | Music page while a film is current: double audio, the film invisible; `stopped` stuck | The Music page shows the floating layer (the film's card). After every update, music that plays is the current item: a film hands over (closed, its place saved) and a stale `stopped` is cleared. × and the film's open pause the music at once (`Player::pause_now`, never Play/Pause without an engine) | `app::tests::review_blocker_music_page_play_while_a_film_is_current_hands_over` |
| should-fix | Drag stuck when released outside the content card / window; Esc did not cancel | While a drag is on, the app listens to the left button's release and the pointer leaving the window anywhere (`app::drag_event`); Esc cancels (back to its corner, nothing saved) | `app::tests::review_drag_released_outside_the_card_drops_and_esc_cancels` |
| should-fix | Narrow window: pill squeezed, parts overlapping, × / play lost | `float_player::{width_for, fit}`: width from the room, parts dropped in order, play and × always kept; card picture scales | `float_player::tests::review_narrow_pill_drops_parts_in_order_and_keeps_play_and_stop`; goldens `shell-fp-narrow-{700,500,400}-*` (LTR + RTL), kit sheet rows `narrow 360/280/200/110` |
| should-fix | Tooltips on play / pause | `float_player::play_button` (no visible tooltip: `tooltip::hint_for`), also on the song view | `float_player::tests::review_play_pause_has_no_visible_tooltip` |
| should-fix | Film card cost unmeasured; whole window redrawn per film frame; no throttle hidden | `Frames::set_max_rate` + `throttled` in the render thread: the card publishes ≤ 24 pictures/s (`CARD_FPS`), a minimised window 1/s (`HIDDEN_FPS`, asked with `window::is_minimized` when the focus goes); held-back frames are rendered at 2 × 2 (mpv needs them taken) | `video::rate_tests::review_card_rate_limit_holds_frames_back` (player), `app::tests::review_film_card_and_hidden_window_hold_frames_back`; numbers in `docs/perf.md` |
| should-fix | Song position saved on close stale when unfocused | Positions are asked while a song plays, focused or not | `app::tests::review_positions_while_playing_unfocused` |
| should-fix | Tests thinner than ACs | Added | `review_ac_fp_1_music_over_a_film_saves_its_place`, `review_resume_after_stop_on_a_film_card`, the drag test above, `tests/library.rs` `review_ac_fp_6_no_scroll_jump`, `review_kjl_drive_a_collapsed_film`, the blocker test |
| nit | Ctrl+Shift+P while a text field has the focus | Only when the key was not taken (`free`) | `app::tests::the_shell_keys_map_to_their_messages` (Captured → None) |
| nit | Resume after × on the card reopened expanded | `Stopped::Video` remembers the card; Resume puts it back | `review_resume_after_stop_on_a_film_card` |
| nit | The card covered an empty state's words | Pages that do not scroll keep the widget's room below them | golden `library-fp-card-empty-*`, `shell-fp-pill-page-*` |
| nit | No-art placeholder invisible on Sapphire | The raised surface with its rim, the note in `text_sub` | golden `shell-fp-song-no-art-*` |

Numbers (release, Xvfb + lavapipe, a silent 1280 × 720 30 fps film, `scratchpad/fp/film.sh`,
before = `6e63eaf`, after = this branch; ticks over 5 s, 100 = one core):

| State | Before | After |
|---|---|---|
| Card, empty library | 431 | **213** (−51 %) |
| Card over a 100k Timeline (two runs) | 489, 478 | **241, 222** (−52 %) |
| Expanded (no change intended) | 534 / 523 (100k) | 468 / 520 |
| "Hidden" (Xvfb has no window manager to minimise: the unmap is not a minimise) | 427 | 208 (the card rate; the 1/s path is the unit test's, owner run on a real desktop) |

Not done here: a real minimise (needs a window manager: owner run); the bench example
`index_bench` stops at its final reopen with `InUse` (the single-instance lock, pre-existing; the
catalog it built was used).
