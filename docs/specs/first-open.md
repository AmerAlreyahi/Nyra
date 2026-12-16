# Spec FO: the first photo of a session opens as fast as the next ones

- Owner report on the installed Windows build (CI run 49069025496): "the first photo takes a while
  before it opens". Later photos open fast.
- Root cause (measured, `docs/perf.md` "First open"): two things happen only for the first photo.
  1. **The Viewer shows nothing until the photo has decoded.** The grid already holds the photo's
     thumbnail on the GPU, but the Viewer ignored it: a blank stage until the embedded preview or
     the screen level arrived (a real 24 MP JPEG: ~0.2 s; HEIC, WebP, PNG have no preview at all).
     Later photos were decoded in advance as neighbours of the first (the ±2 window), so they were
     there when the user stepped to them.
  2. **The glass pipeline is made on the frame the first photo appears.** It is made on the first
     glass primitive, which needs a photo behind it; its shaders (3) and pipelines (4) are compiled
     then, on the render thread. 30 ms on lavapipe; on DX12 (HLSL through FXC/DXC) expected several
     times that. The adapter probe (a second wgpu instance) also started on that frame.
- The decoder, the pool (0.2 ms to start) and the file read are **not** first-open costs: the first
  and the second open of a photo decode in the same time (`docs/perf.md`).

## Acceptance criteria

- **AC-FO-1** Given the grid holds the thumbnail of a photo, when the photo is opened from the
  library, then the first frame of the Viewer draws that thumbnail scaled to fit (no blank stage, no
  spinner), the glass behind the chrome frosts it, the photo's own levels replace it as they arrive
  (never the other way round), a failed decode shows the error card (not the thumbnail), Copy image
  never copies the thumbnail, and a photo flipped in the view gets no (unflipped) cover. Given no
  thumbnail exists yet, nothing changes (the stage, then the levels).
- **AC-FO-2** Given the library is up, when 1.5 s have passed since the window opened, then — once,
  and only where glass is on, the pipeline is not made, the Viewer is not up and the adapter is not a
  software rasteriser — one empty glass primitive is drawn in the library for ~150 ms (nothing
  shows) so the pipeline is made while idle. Nothing runs before that wait (cold start), the
  warm-up never repeats (idle CPU stays 0), and the frame in which the first photo appears does not
  compile it.
- **AC-FO-3** `LUCIDRA_TRACE_OPEN=1` prints on stderr, per photo opened, the milliseconds from the
  request to: the cover set, the decode job's start, header, preview, screen level, each level
  uploaded, the first frame drawn with each picture, and the glass pipeline made (and how long it
  took). Off unless set; nothing is written to disk or sent anywhere.
- **AC-FO-4** (perf, `#[ignore]`, release) The Viewer's first frame with glass, after the warm-up,
  is cheaper than the same frame without it by at least half the time the pipeline took to make.

## Out of scope

- Warming the text/page costs of the Viewer's first frame (the flat first frame is ~3× a steady one
  on lavapipe: new strings shaped, the page's widgets built); measured, listed in `docs/perf.md`.
- Moving the glass pipeline off the render thread (wgpu pipeline creation must use the device;
  iced offers no hook). Idle-time creation is the cheapest way to take it off the click.
- Neighbour preloading from the library before the click (would decode photos nobody asked for).
