# 2026-12-15 Viewer pointer that did not come back

Root cause: a click on the photo (and `Z`) enters zen. In zen, `Viewer::moved` woke the chrome only
for a move in the bottom 80 px band, while the photo hid the pointer whenever the chrome was off. So
the pointer stayed invisible and moving did nothing; only a click (toggle) brought it back.

Fix (viewer/step.rs, viewer/pose.rs): any move past the slop shows the controls and leaves zen;
`Viewer::pointer_hidden()` is the one rule for the photo and the slideshow. The slop test is one
helper, `lucidra_kit::motion::woke`, shared with the Player (video/keys.rs). The Player already woke
on any move. Idle hiding is the existing beat; nothing new runs while idle.

Tests: `ac_uxf_1_pointer_activity_*` (idle, click, Z, full screen, slideshow); zen test updated.

Item 2 (music stops when the Viewer closes): not reproduced at the state level. Test
`ac_fp_music_plays_on_when_the_viewer_opens_and_closes_by_any_route` (x, Esc, Back; song view up)
passes: the music keeps playing at the same place and the pill returns. Today only the pill's ×,
and opening a video (AC-FP-1, `open_video` -> `stop_music`), stop music. Needs the owner's exact steps.
