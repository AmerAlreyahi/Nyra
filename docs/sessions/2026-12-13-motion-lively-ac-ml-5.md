# 2026-12-13: lively motion, AC-ML-5 (viewer and players), builder

Branch `feat/motion-lively` (from `d6ed80e`). Spec `docs/specs/motion-lively.md`, ADR 0016. Rules kept from the
reviews: no root layer added or removed and no widget tree shape change between moving and rest (the viewer's
chrome, panel, note, menu and minimap slots are always in the stack, an empty `Space` when absent), leaving copies
inert, the clock stops after settle, reduced motion instant, chrome-hold rules and `opaque` wrappers untouched.

## What was built

| Motion | Where | How |
|---|---|---|
| Viewer / video / song chrome show-hide with slide (`CHROME`, 8 px) | `anim/bars.rs` (`bar_shift`, `Edge`), `fades::chrome`, `view/viewer.rs`, `video.rs`, `song.rs` | top bar up, toolbar and minimap down, each side arrow out toward its own edge (mirrored in RTL); driven by the existing chrome fader's opacity |
| Info panel `PANEL` | `Fades.info`, `view/viewer.rs::panel_at_end`, `anim::from_end` | rides in 32 px from the end edge and fades; leaves as an inert copy; the next arrow glides clear of it |
| Photo to photo `SLIDE` | `anim/slide.rs`, `Viewer.slide/ghost`, `view/photo.rs` | the new photo is current at once and fully opaque from the first frame; it glides the last 40 px (from the end edge for Next, mirrored in RTL) on top while the old one (kept `Ghost`) drifts out and fades underneath; a step soon after the last (a held key, by time) skips it |
| Wrap note, Copied, volume indicator (`Appear`) | `notes.rs`, `State.notes`, views | rise in (toast pace), leave as a kept copy |
| Zoom menu (`MENU`), minimap | `notes.rs` | grow in, leave as a copy |
| Floating player `DOCK` | `Current.dock`, `State::float_left` | after a drop into the other corner it springs from where it was let go |
| Viewer / video / song opening `HERO` (simplified) | `Fades.hero`, `view::hero_look` | grows from 0.94 about the window centre, fully opaque (no fade: the first frame is never empty) |
| Floating player leaving (`Appear` exit) | `Current.exit`, `view/current.rs::copy`, `gone` | × (or a stage / the Viewer covering it) leaves a copy of how it was, fading, inert; the content card always has its player layer slot (an empty `Space` at rest) |
| Floating player picked up, pill to card | `Current.lift`, `Current.card_h` | 1.04 (`PICK_UP`) while a drag runs, spring back on the drop; a pill that turns into a card grows upward (height `Glide`, clipped while it moves) |
| Song stage collapse | `Fades.stage_out`, `view::stage_out` | the stage folds as a fading copy over the library (opacity only, `HERO` exit) |
| Rotate | `Viewer.spin`, `Photo.spin` | the photo turns by the shortest way (`GLIDE`), its size and place glide with it (the zoom `Glide`); a step carries no turn |
| Queue reorder / remove (`LIST`) | `Player.list`, `kit::now_playing::{Change, ListMotion, queue_moving}` | each row is drawn from where it was (offset by rows); a removed row leaves as an inert copy over the list |
| Up next / Info tab thumb | `lively::Pick::PlayerTab` | the kit `Thumb` of the other segmented controls |
| Player menus and cards | `Notes.video_menu`, `Notes.video_card` | speed / subtitle / audio / more at `MENU`, resume and error cards `Appear`, each as an always-present layer |
| Song stage cover and words | `State.stage` (`Crossfade<Option<song::Words>>`) | a new track fades over the old; opening shows them as they are |

## AC to tests

| AC-ML-5 part | Tests |
|---|---|
| chrome travel | `anim::bars::tests::ac_ml_5_chrome_bars_travel_toward_their_edge`; golden `viewer-motion-chrome-mid-*` (4) |
| SLIDE | `anim::slide::tests::ac_ml_5_a_step_slides_in_from_the_travel_side`, `viewer::tests::ac_ml_5_a_step_slides_but_never_waits_and_a_held_key_skips_it` (fails with the ghost removed: checked); golden `viewer-motion-slide-mid-*` (4) |
| PANEL, HERO, info | `fades::tests::ac_ml_5_a_viewer_coming_up_grows_in_and_rests` |
| notes, zoom menu, minimap | `notes::tests::ac_ml_5_a_note_comes_in_leaves_as_a_copy_and_the_clock_stops` |
| DOCK | `current::tests::ac_ml_5_a_dropped_widget_settles_into_its_corner`, `app::tests::ac_ml_5_the_float_left_edge_follows_a_drag_and_each_corner` |
| mini player exit, pick-up, pill to card | `current::tests::ac_ml_5_the_floating_player_leaves_as_a_fading_copy`, `ac_ml_5_a_pill_grows_into_a_card_and_a_drag_picks_it_up`; `tests/motion_lively_tree.rs::ac_ml_5_the_floating_player_and_the_folding_stage_keep_the_widget_tree`; golden `player-motion-exit-mid-*` (4) |
| song stage collapse | `fades::tests::ac_ml_5_the_song_stage_folds_away_as_a_fading_copy`; golden `player-motion-fold-mid-*` (4) |
| rotate glide | `viewer::tests::ac_ml_5_a_quarter_turn_glides_and_the_clock_stops` |
| queue reorder / remove | `player::tests::ac_ml_5_queue_reorder_and_remove_glide_and_the_clock_stops`, `now_playing::tests::ac_ml_5_a_change_says_where_each_row_came_from` |
| tab thumb | `app::tests::ac_ml_5_the_player_tab_thumb_glides_and_the_clock_stops` |
| Player menus, resume and error cards | `notes::tests::ac_ml_5_the_player_menus_and_cards_come_in_and_leave_as_copies` |
| song cover and words | `app::tests::ac_ml_5_the_stage_words_crossfade_on_a_track_change` |
| AC-ML-7 | `tests/motion_lively_app.rs::ac_ml_7_every_app_motion_moves_then_the_clock_is_off` now 29 scenarios (17 before, +12: rotate, Player speed/subtitle menu, resume and error card, song next track, stage fold, panel tab, player exit, pick-up) |
| AC-ML-8 | `ac_ml_8_reduced_motion_makes_every_app_motion_instant` (same scenarios, OS and app switch); `slide::tests::ac_ml_8_*`, `viewer::tests::ac_ml_8_a_step_is_instant_with_reduced_motion` |

Also fixed first (own commit `b68496b`): `State::content_width` subtracted a 2 px rim that macOS never draws, so the
reflow width differed by 2 px there (CI run 49038498100); it uses `view::FRAME_RIM` now.

## Performance (release, Linux, CPU side)

Queue of 10,000 songs (`tests/queue_perf.rs`, song stage with the Up next panel, 455 widgets, one `view` + one layout, best of
30): rest 0.29 ms, rows gliding after a remove 0.31 ms (budget 16 ms). Only the visible rows are built, each now wrapped
once in a (no-op at rest) `fade::drawn`. No before number: the wrapper cannot be switched off without the old code path.

Viewer next image (one `update` + one `view` per step, `viewer_perf`, 3 runs), measured by the previous builder:

| Next-image step | Before (`d6ed80e`) | After |
|---|---|---|
| p50 | 0.012 ms | 0.013 ms |
| p95 | 0.014 to 0.019 ms | 0.016 to 0.020 ms |
After the review fixes (3 runs): p50 0.012 to 0.013 ms, p95 0.015 to 0.016 ms; 10k queue: rest 0.29 ms, gliding 0.31 ms (one removal;
a held Delete keeps up to 8 changes, 100 held removals in debug stayed under 16 ms per frame).
Budget 16 ms. The new image is current at once; the slide only moves a transform and an opacity. During the 260 ms two
textures are drawn instead of one. Not measured: frame rate on a real GPU.

## Differences from the spec (the owner approves)

1. **HERO is not a Morph from the grid tile**: the grid does not report a tile's rect. The viewer, player and song stage
   grow from 0.94 about the window centre with a fade when they open; closing is at once (no exit copy: the page is gone).
   Marked `ponytail:` in `motion.rs`.
2. **Done in this pass, simplified**: the pill to card change is a height `Glide` with the card's content in place (it grows
   upward; card to pill has no card remnant, the pill just sits in the shrinking box), not a `Morph` of one rect into another
   (ponytail in `current.rs`). The folded song stage and the leaving pill fade (opacity only: exits do not scale). Flip swaps
   when the mirrored texture arrives (ponytail in `viewer.rs`). The Up next / Info tab has the thumb glide but its content does
   not `Switch`. The song stage's own error card is not an `Appear` (the Player's is). Album art and words crossfade on the
   song stage, not in the pill. Queue `LIST` covers the keyboard moves and the removal (the only ways the queue changes order).
   Stage colours fade in a fade scope (`media::stage_colour`): only the song stage folding is in one now (the grow is opaque).
3. Zoom menu and minimap grow from their own centre, not from the anchor corner.
4. The info panel slides 32 px (as the player panel does), not a full slide.
5. Goldens of the CPU renderer show fades (the tests say "GPU" for the build); the rest frames are unchanged.

## Manual test for the owner on Windows (a real GPU)

1. Open a photo from the grid: it grows in a little with a fade. Leave the pointer still for 2 s: the top bar rises away, the
   toolbar sinks and the side arrows slide out while all fade; move the mouse: they return.
2. Press right arrow: the next photo slides in from the right over the old one, which fades out; hold the key: photos change
   with no motion. In Arabic everything mirrors.
3. At the last photo press right: "Back to the first photo" rises in and fades out after 2 s.
4. Press I: the info panel slides in from the edge and the next arrow moves clear; press I again: it fades out.
5. Click the zoom readout: the menu grows in; zoom in past the window: the minimap grows in.
6. Play a film, use the mouse wheel: the volume indicator rises in. Right-click, Copy: the Copied pill rises in.
7. With a song playing, drag the floating player to the other corner and let go: it springs into the corner.
8. Settings > Appearance > Reduce motion: every item above is instant. CPU at rest is about 0 %.

## Manual test for the owner on Windows (AC-ML-5 part 2)

1. Play a song, collapse the stage (the arrow, or Esc): the stage fades away over the library and the pill is there.
2. Click x on the pill: it fades out where it was. Drag the pill: it grows a little while held and settles into the corner.
3. Play a film in the small card, then a song: the card turns into the pill; start a film while a pill shows: the pill grows upward.
4. Open the Up next panel, click Info and Up next: the highlight slides between the two. Alt+Up / Alt+Down on a row: the rows
   slide into place; Delete on a row: the rows below slide up and the row fades out.
5. Skip to the next song on the stage: the cover and the words fade over the old ones.
6. Photo: press the rotate key: the photo turns (and resizes) instead of jumping; press next while turning: no leftover turn.
7. Film: open Speed, Subtitles and Audio: each grows in and fades out; a film with a resume point shows its card growing in.
8. Reduce motion on: all of the above are instant. CPU at rest is about 0 %.

## Review and break

AC-ML-5 got "fix first" from the reviewer and the breaker; every finding, its commit and its test are in
`docs/reviews/2026-12-13-motion-lively-ac-ml-5.md`. Changes of behaviour since the table above: a held key slides once
(decided by time since the last step), the new photo is opaque from the first frame (lead decision), rotate keeps at most
a quarter turn in flight, reduced motion turned off again does not revive a stopped motion, a card resized with the window
follows the width, the stage fold keeps its words, the grow is opaque, the queue list motion keeps every change in flight
(bounded at 8) and resets when the queue is replaced. Not fixed: a backwards tick (cannot happen with the OS clock).

## Handover

- State: AC-ML-5 is built and the review/break fixes are in (see Review and break), all committed on `feat/motion-lively`;
  nothing pushed. Gate results are in the report that came with this note.
- Not done: **HERO as a real `Morph` from the grid tile.** The grid does not report the clicked tile's rect (the tile is a kit
  `Stop` button; its rect is only known to the widget, and the justified-row x position is not kept by the library). Needs the
  library to publish the pressed tile's rect with `Msg::Open` (or a shared cell the tile writes on press). The 0.94 grow stays,
  marked `ponytail:` in `motion.rs`.
- Next: that Morph; the pill to card as a real `Morph` with a leaving card copy; the tab content `Switch`; flip crossfade; the
  song stage error card as an `Appear`; owner's tuning of the numbers on a real GPU (run the manual test above).
