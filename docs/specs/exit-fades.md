# Exit fades keep their frames

Owner report (2026-12-15): the back arrow on the full now-playing song view sends the player to
the bottom-right corner; the big view froze half-transparent over the Music list for a few
hundred ms, then vanished at once.

Finding (debugging, evidence in `src/exit_fade_tests.rs`): the state machine is right. The song
stage's exit (`fades.stage_out`, `HERO` close, 280 ms) is counted by `App::animating()` through
`Fades::moving()`, the frame clock stays subscribed on every frame until the opacity is 0, the
opacity falls strictly (0.94, 0.81, 0.66 ... 0), and drawn through the offscreen wgpu renderer
the pixels change on every frame. The same holds with the Up next panel open, with other messages
(pointer moves) between frames, and for the dialog and the floating player's ×. No exit animation
in `animating()` lacks a fader. Closing the Viewer or the Player is instant by design (the
library is already there).

So the freeze is not a missing frame in the accounting: it is a frame that took hundreds of ms
(the app's thread busy on the first frame after the collapse), which the headless frames (CPU
side 1.3 ms, wgpu on lavapipe 28 ms for the first frame, 4 ms after) do not show. Needs a
measurement on the owner's machine (open question in the PR).

- AC-EX-1: Given any exit animation (the song stage's fold, a dialog closing, the floating
  player's ×), when frames tick, then the opacity takes intermediate values, only falls, the frame
  clock is wanted on every frame while it is above 0, and is off once it is 0.

## The floating player's parts leave together (2027-01-01)

Owner report: closing the small player looks uneven. Cause: its parts left each by themselves. The
glass and the film's picture went at once (the picture was drawn at full strength and then not at all),
while the title, the cover and the buttons stayed, solid, over the page.

- AC-EX-2: Given the small player (a film's card or the music pill), when it closes, then its glass,
  picture or cover, text and buttons fade as one over `FLOAT` (260 ms): in every frame each part is as
  much there as the fade says, no frame takes more than a fifth of it away, and the last frame is the
  page alone. The film keeps its last picture for the fade; its sound stops at once.
  Reduced motion and the CPU renderer: gone at once.

Proof: `crates/lucidra-app/tests/float_exit_gpu.rs` (the real glass on wgpu, frame by frame, both
widgets), `tests/player_motion.rs`, `current_tests.rs`, the kit's `float_player_tests.rs`.
