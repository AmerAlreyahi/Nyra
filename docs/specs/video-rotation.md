# Video rotation (iPhone portrait films)

Owner report (2026-12-15): an iPhone `.mov` portrait video plays sideways; Windows Media Player
shows it upright.

Root cause: mpv's software render API (`vo=libmpv`, `sw`) draws the film as stored and ignores
the container's rotation flag (`vo_libmpv` claims `VO_CAP_ROTATE90`, so the core inserts no
rotate filter, and `libmpv_sw.c` never rotates). `dwidth` / `dheight` are the stored size.

CI found more (Linux libmpv): with the flag applied mpv lays the frame out as a turned one while
the software renderer cannot turn it, and aborts in `mp_image_crop`. So the engine sets
`video-rotate=no` (no rotation applied: frames come as stored) and reads the file's own flag from
`video-dec-params/rotate`.

Cheap fix chosen by the owner (the GPU path comes later): read mpv's rotation and turn the
finished frame when it is drawn.

- AC-ROT-1: Given a film flagged as rotated, when it plays, then `Frames::turns()` is the flag in
  quarter turns, the published frames carry it, the display size has width and height swapped,
  and the surface (shader), the CPU renderer's copy and the glass backdrop draw it turned
  clockwise, letterboxed by the turned shape; a plain film is unchanged; a new load clears it.
- AC-ROT-2: Given a flagged film, when the grab helper takes a frame (thumbnails, seek previews),
  then the picture is upright (taller than wide for a portrait film).

Out of scope: HDR colours (known, wait for the GPU render path); a rotation chosen by the user.
