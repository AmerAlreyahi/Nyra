# 2026-12-13: theme crossfade (builder)

Branch `feat/theme-crossfade` (from `claude/sleepy-cannon-e4uhiu`, `f7f92e7`). Spec
`docs/specs/theme-crossfade.md` (AC-TCF-1..7). Owner, 2026-12-13: crossfade chosen from a live demo.

## What was built

- `crates/lucidra-app/src/look_fade.rs` (new): `LookFade` (the picture, its fade, the ask's ticket) and
  `Shot` (the picture cut into strips). Replaces `State.veil` / `veil_colour` and the flat veil in
  `view/mod.rs`.
- `app.rs` `follow_look` asks for the old frame (`iced::window::screenshot`) **in the same update turn
  as the change**; the answer comes back as `Message::LookShot(ticket, Shot, Instant)`.
- `view/mod.rs` `old_frame`: the strips in a column of images at the fade's opacity, inside the kit's
  `inert`. The slot is a second child of a root `stack![frame(..), old_frame_or_empty]` that is always
  there (empty at rest): no root layer comes or goes.

## How the frame is captured, and why

`iced::window::screenshot` runs `Compositor::screenshot` on the renderer's **last drawn layers**,
inside `run_action`, which iced_winit calls after `update` and before the next redraw. So a task
returned from the same `update` that changed the look still sees the old frame (the new look is not
drawn yet). One GPU render into an offscreen texture plus a read-back, at the window's physical size
(at most one screen), once per change. The glass snapshot's `Headless::screenshot`-during-draw path is
not needed: that one exists to capture what is *behind* a layer mid-draw.

Two things in iced_wgpu 0.14 shaped the rest:

1. **A picture of 2 MiB or more is uploaded on a worker thread** and frames are drawn without it until
   it lands (`image/cache.rs`, `MAX_SYNC_SIZE`). A full-screen RGBA picture (4 MB at 1280 x 800) would
   show the new look for a frame or two, then the old frame: a flash. The picture is therefore cut into
   horizontal strips under 2 MB (`Shot`, `STRIP_BYTES`); a row range is one byte range, so the strips
   share the buffer (`Bytes::slice`, no copy). Measured: the picture is on screen in its first frame
   (0 frames of lag; asserted).
2. **The overlay sits outside `frame()`** (the window's rim and rounded corners), not inside the layers
   stack: inside it, it is 1 px smaller and 1 px shifted, and the old rim shows through. With the overlay
   outside, an opaque picture is pixel-identical to the old frame over the whole window (asserted: 0
   differing pixels), so there are no seams between strips.

## Differences from the spec (for the owner)

- **A new interface size is instant (no fade).** iced synchronises the new scale factor
  (`build_user_interfaces`) before it runs the screenshot, so the old layers would be drawn at the new
  scale: a zoomed, cropped ghost, not the old frame. Marked `ponytail:` in `follow_look`. Theme, mode and
  language fade. (AC-TCF-1 listed interface size.)
- The old frame is the window as the renderer holds it, so a second change mid-fade captures the old
  frame with the first fade already blended in: it fades from what is shown (AC-TCF-3). Until that picture
  arrives the first fade goes on (no jump up; asserted).

## AC to tests

| AC | Tests |
|---|---|
| AC-TCF-1 | `tests/theme_crossfade.rs::ac_tcf_1_*` (opaque to clear, freed, language, no change no ask) |
| AC-TCF-2 | same file (asked once per change, freed after, nothing on idle ticks); `tests/theme_crossfade_gpu.rs` (the capture is the runtime's own `Headless::screenshot`) |
| AC-TCF-3 | `ac_tcf_3_*` (late, stale, second change, strips below the late-upload size); GPU test asserts 0 frames of lag |
| AC-TCF-4 | `ac_tcf_4_the_old_frame_is_inert` (clicks reach the UI under the picture) |
| AC-TCF-5 | `ac_tcf_5_*` (reduced motion, CPU renderer, reduced while waiting, interface size, no window) |
| AC-TCF-6 | `tests/theme_crossfade_gpu.rs`; numbers in `docs/perf.md` |
| AC-TCF-7 | all of the above on synthetic `Instant`s; `tests/theme_crossfade_golden.rs` + 2 goldens; `motion_lively_tree.rs` (the tree does not change), `motion_lively_app.rs` (the clock is on, then off; nothing moves under reduced motion) |

A test failed with the change turned off: with `self.shot = Some(shot)` removed in `arrive`, 4 of 9
tests failed.

Shared code: `tests/common/mock_library.rs` (the mock library page, moved out of `glass_menu_gpu.rs`,
used by it and by the crossfade GPU test).

## Goldens

`tests/fixtures/theme-crossfade-daylight-to-sapphire-{ltr,rtl}@1x.png`: 1280 x 800, Settings >
Appearance open, 45 ms into the fade (about half opaque). Looked at both: the Daylight window (light
cards, "Light" ticked) over the Sapphire UI (dark cards, "Dark" ticked ghosting through); text aligned
(no double image), the window rim covered; Arabic mirrored.

## Handover

Nothing open. Waiting on the owner: a real-GPU run of `LUCIDRA_TCF_MEASURE=15 cargo test --release -p
lucidra-app --test theme_crossfade_gpu -- --nocapture` and a look at the fade on a real window (the
read-back blocks the event loop for one capture: see `docs/perf.md`). Possible follow-up (ponytail):
the interface size fade needs the old scale; and `Renderer::present` into our own texture would drop the
read-back wait.
