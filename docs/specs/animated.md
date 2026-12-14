# Spec AN: animated GIF / WebP / APNG in the Viewer

Image-viewer spec out of scope 4 ("Animated GIF / WebP / APNG / JXL playback (first frame here)") and
PLAN.md Phase 1 ("Animated GIF/WebP/APNG playback"). The `image` crate already in the tree decodes
GIF / WebP / APNG frames (`AnimationDecoder`): no new dependency.

## Acceptance criteria

- **AC-AN-1 Plays.** An animated GIF, WebP or APNG opened in the Viewer plays at its own frame timing
  (delays < 20 ms treated as 100 ms, as browsers do), looping as the file says (loop count; infinite
  by default). A still GIF/WebP/PNG stays a still image (no animation machinery at all).
- **AC-AN-2 Controls.** Space pauses/resumes (Space already steps in the Viewer: while an animation is
  shown, Space toggles play, Shift+Space keeps stepping — list it on the `?` sheet), `,` / `.` step one
  frame while paused. A small frame chip ("12 / 48") shows while paused. Zoom, pan, rotate, flip and
  fullscreen work on the playing image. Leaving the photo stops it; coming back restarts from frame 0.
- **AC-AN-3 Light and fast.** Frames are decoded off the UI thread, streamed (not all at once): at most
  a bounded ring of decoded frames in memory (e.g. 8, or a byte budget of 64 MB, whichever is smaller),
  the next frames decoded ahead on the existing decode pool, cancelled when the photo changes. Frame
  uploads reuse one texture where iced allows (no per-frame allocation in widgets). The app's frame
  clock runs only while an animation plays on screen; paused or hidden = clock off, CPU 0.
- **AC-AN-4 Hostile.** Huge frame counts (10k frames), huge canvases (rejected by the existing size
  budget), zero delays, truncated files (play what decodes, then hold the last good frame), a frame
  that fails mid-way (hold + a quiet note): no crash, no hang, memory bounded.
- **AC-AN-5 Library.** Grid thumbnails stay the first frame (no animation in the grid). The slideshow
  shows the first frame and does not wait for the animation (out of scope: animating in slideshows).
- **AC-AN-6 Proof.** Tests per AC with generated animated fixtures (made in the test with `image`'s
  encoders); a perf test: 100-frame 1080p GIF → frame time while playing, memory high-water, CPU at
  pause = 0 (numbers in `docs/perf.md`); goldens of the paused frame chip (Daylight + Sapphire + OLED,
  LTR + RTL); EN + AR strings.

## Out of scope

Animated JXL / AVIF sequences, export frames, speed control, animated thumbnails in the grid.
