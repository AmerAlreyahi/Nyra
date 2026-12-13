# 0012 — Video engine: mpv's render API on the one runtime-loaded libmpv

- Status: **proposed** (builder, 2026-12-07), for the video player (`docs/specs/video-player.md`).
  Amends ADR 0002 §1–§2 (how libmpv is reached) and extends ADR 0010 §2 (runtime loading) to video.
  Needs the owner's OK on point 5 (the GPU zero-copy import lands in the next PR; this PR plays
  through mpv's software renderer, the fallback ADR 0002 §3 already requires).
- Amended by: [0018](0018-frame-grabs-in-a-helper.md) (decision 6: film thumbnails load libmpv in a
  helper process, never in the app).
- Builds on: ADR 0001 (iced 0.14, wgpu 27), ADR 0002 (mpv, GPU import, SW fallback), ADR 0010
  (audio engine, runtime-loaded libmpv), PLAN.md §2 budgets, §4.2 threads, §4.3 rendering.
- Spike: `spikes/mpv-iced/` (`src/video.rs`, `src/gpu_import.rs`, `RESULTS.md`).

## Context

ADR 0002 planned video through `mpv-engine` 0.2.1 (`export` feature: a hidden GL context per
engine rendering into DMA-BUF / shared D3D11 / IOSurface frames) and our own wgpu-27 import.
ADR 0010 then made libmpv a **run-time** load (`libloading`, our own 13-function FFI) so that:
the app starts and shows an error card where libmpv is missing; no gate job needs libmpv; the
Windows search is restricted to the app's folder and System32 (no DLL planting).

`mpv-engine` reaches libmpv through `rsmpv-sys`, whose `build.rs` emits `-lmpv` (pkg-config or
`MPV_LIBRARY_DIR`): it **links at build time** and has no `dlopen` option. Using it for video would
undo every ADR 0010 §2 property for the whole binary (the process would not reach `main` without
libmpv), and load a second copy of the client API next to ours.

## Decision

1. **One libmpv per process, loaded at run time** (ADR 0010 §2, unchanged search order and
   Windows search flags). `mpv-engine` and `rsmpv` are **not** dependencies of any crate.
2. **The same FFI grows mpv's render API** (`mpv/render.h`, stable since mpv 0.28, client API
   1.108+): `mpv_render_context_create`, `_set_update_callback`, `_update`, `_render`, `_free`,
   plus `mpv_get_property` with `MPV_FORMAT_NODE` (track lists), `mpv_set_property`,
   `mpv_hook_add` / `mpv_hook_continue` (the `on_load` hook, amendment 1). Resolved with the rest
   but **optional** (`ffi::Lib::video`): a libmpv without one of them still plays music, and only
   video says `Error::TooOld` (amended 2026-12-07; first written as if a missing symbol only failed
   video, while it failed the whole library load).
3. **One engine design.** `lucidra-player::mpv::video::VideoMpv` follows `Mpv` (ADR 0010 §3–§4):
   made on a worker thread at the first video open (never at start-up), one event thread that
   blocks in `mpv_wait_event` while nothing plays, every UI call an mpv *async* call, a reaper
   thread on drop (the UI thread never waits for mpv). The shared client helpers (`command`,
   `set_*`, `get_*`) move into one `Client` used by both engines. Video is its **own mpv
   instance** (audio is `vo=null, vid=no`; video needs `vo=libmpv`); opening a video pauses the
   music. Both instances come from the one loaded library.
4. **Frame path in this PR: mpv's software renderer.** A render thread owns the render context:
   it waits on a condvar the update callback signals (no polling, no timer), calls
   `mpv_render_context_update`, and on `MPV_RENDER_UPDATE_FRAME` renders `rgb0` into the back
   one of **two reused buffers** sized to the video fitted into the widget's physical size (never
   larger than the video; 64-byte rows), then swaps it in under a mutex. The app's iced `shader`
   widget uploads the newest frame into **one reused texture** with `queue.write_texture` in
   `prepare` and draws a letterboxed quad (the spike's pipeline). One coalesced wake-up message
   per frame reaches iced (a pending flag: none while the window does not draw). No per-frame
   allocation after the first frame of a size. `BLOCK_FOR_TARGET_TIME` stays on: the render
   thread, not the UI, waits for the frame's display time.
   - **hwdec**: Settings › Player › Hardware decoding (on by default) maps to
     `hwdec=auto-copy-safe` (the software renderer can only take copy-back decoders); off is `no`.
     `auto-safe` (zero-copy) becomes reachable with point 5.
   - **Subtitles** are drawn by mpv into the frame (design spec §9.1); the lift over the controls
     card is `sub-pos` (`sub-margin-y` is baked into a text track's style when it loads).
5. **GPU zero-copy (ADR 0002 §2) is the next PR**, on this same FFI. Options:
   - (a) **port `mpv-engine`'s `export` backend** (MIT OR Apache-2.0, ~3,300 lines of EGL/GBM,
     WGL + `WGL_NV_DX_interop2`, CGL + IOSurface) onto our runtime `Client`, keeping the spike's
     `gpu_import.rs` (wgpu-hal 27) — attribution kept, isolated in one module, tested on the three
     CI OSes; **recommended**;
   - (b) ask upstream for a `dlopen` feature in `rsmpv-sys` and depend on `mpv-engine` again once
     it exists (ADR 0002 §4 already asks upstream for the import guarantee);
   - (c) fork `rsmpv-sys` with a `dlopen` loader (two copies of the client API to keep in sync).
   This PR ships the SW path first because the GPU path cannot be exercised in the cloud container
   (no `/dev/dri`, no GPU) and must be proven on the owner's machines (ADR 0002 "Open"); the SW path
   is the permanent fallback either way (automatic on import failure, PLAN §13).
6. **Lazy and light.** Nothing of the video pipeline exists before the first video open: no mpv,
   no threads, no texture (the iced pipeline is created by the first frame's `prepare`). Closing
   the Player drops the engine (reaper thread); the texture is dropped with the next frame of
   another size or kept (one texture) until the window closes.

## Consequences

- `lucidra` still starts without libmpv; video says so in the error card (AC-VIDEO-10).
- ~250 more lines of `unsafe` FFI in `lucidra-player::mpv` (render API, nodes), covered by the
  real-engine tests on Linux CI (`LUCIDRA_REQUIRE_MPV=1`) and the `--self-test-video` smoke on all
  three OSes.
- Until point 5 lands, every frame is converted by mpv's `sws` on the CPU and copied once into a
  wgpu staging buffer: 1080p is comfortable, 4K HEVC 10-bit drops frames on a 4-vCPU machine
  without hwdec (measured in `docs/perf.md`). PLAN §2's "first video frame ≤ 400 ms" is measured
  on this path here and re-measured on the GPU path by the owner.
- The spike's `mpv-engine` code stays in `spikes/mpv-iced/` (never imported) until the port in
  point 5 replaces it; the spike is archived then.

## Alternatives considered

- **`mpv-engine` as ADR 0002 wrote it** (build-time link): breaks ADR 0010 §2 for the whole app.
  Rejected.
- **mpv's own window (`wid` embedding)**: a native child window over iced's surface; the floating
  controls cannot be drawn over it on Windows, and Wayland has no foreign-window embedding.
  Kept only as PLAN §13's last resort.
- **Decode with FFmpeg directly** (no mpv): a second media stack next to the audio engine's mpv,
  no subtitles, A/V sync and hwdec of our own. Rejected (PLAN §0: one engine).
- **A message per frame without coalescing**: unbounded queue growth when the window does not
  draw (minimised). Rejected; the pending flag bounds it to one.

## Amendments (2026-12-07, review and breaker fixes: `docs/reviews/2026-12-07-video-player.md`)

1. **Each file passes mpv's `on_load` hook** on the engine's event thread before mpv opens it:
   only a regular file is opened (a pipe would block mpv's open, a folder would play as a
   playlist; refused ones are pointed at an unknown protocol and reported failed at once); a
   `.ts` must carry MPEG-TS sync bytes; the subtitles named like the film (beside it and in
   `Subs/`, `subs/`; regular, text ≤ 16 MB, picture ≤ 256 MB, sorted, at most 32) are set as the
   file's `sub-files`. mpv's `sub-auto` is off: it loads every match, however many or large.
2. **`access-references=no`** on the video and the audio engine: a playlist or EDL file named like
   media is not followed (it could name a URL: a local file as a network beacon, AGENTS.md rule 4).
3. **Frames are tied to their engine**: `Frames` has a process-unique id, the surface keeps
   `(id, seq)`, so the shared pipeline never takes a new engine's frames for seen ones; a load
   shuts the publish gate (black stage, video size forgotten) until the new file's
   `FILE_LOADED`. Positions come about once a second whenever the Player shows (the resume
   place), not only while the chrome shows.
4. **Bounded engines**: at most two alive (the playing one and one closing); a dropped engine
   sends `stop` at once; the reaper's work runs inline if its thread cannot be made. On Linux
   glibc the process uses four malloc arenas and `malloc_trim(0)` runs when an engine is freed
   (50 open / close cycles: 273 → 80 MB, `docs/perf.md`).
5. **CPU renderer**: where iced draws with tiny-skia the shader surface cannot run; the app copies
   the newest frame into an image at most every 80 ms (ponytail until a CPU blit widget exists).
6. A frame nobody took for 250 ms (minimised window) is rendered at 2 × 2 and not published: mpv
   still gets every frame rendered (its output waits 200 ms per unrendered frame), at no
   conversion cost.

