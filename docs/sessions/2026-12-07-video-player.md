# 2026-12-07 — video player (builder)

Branch `claude/sleepy-cannon-e4uhiu` (from `b82d790`). Not pushed: the lead pushes and runs CI.
Flow: spec → ADR → tests per criterion → build → goldens → perf → CI → docs.

## Done
- Spec `docs/specs/video-player.md` (AC-VIDEO-1…14, out of scope, design differences, test map).
- ADR 0012: `mpv-engine` links libmpv at build time (`rsmpv-sys` emits `-lmpv`, no `dlopen`), so
  video uses mpv's render API through Lucidra's own runtime-loaded FFI (one libmpv, one engine
  design); this PR ships the software render path, the GPU zero-copy import is the next PR
  (§5, owner OK needed).
- `lucidra-player`: render API + node + unobserve functions in `mpv/ffi.rs`; the shared client
  calls moved into `Client`; `video.rs` (contract, `Frames`: two reused buffers, one coalesced
  wake-up, the render wait); `mpv/video.rs` (`VideoMpv`: lazy, async calls, event thread that
  blocks while paused, render thread on a condvar, reaper drop); 7 real-mpv tests on generated
  y4m clips (+ an ffmpeg mkv with two audio tracks).
- `lucidra-core`: `[player] hwdec`, `[video] resume` (newest first, 100). `lucidra-platform::awake`
  (Windows `SetThreadExecutionState`, macOS IOKit assertion; Linux ponytail).
- App: `video.rs` (state, keys, auto-hide without a timer while hidden, menus, resume card, error
  card, fullscreen, sleep hold, subtitle lift, track labels), `view/video.rs` (the kit renders'
  chrome, piece by piece), `view/surface.rs` (shader widget, one reused texture), routing in
  `app.rs` (CLI, Ctrl+O, drops, subtitle drops, Esc / Back, key gating), Settings › Player › Video,
  the Player's `?` sheet, EN + AR strings; kit scrubber `on_release`.
- Goldens `player-*` (11 states × Daylight / Sapphire × LTR / RTL) compared with
  `design/screens/player-*`; `shell-settings-player-*` updated (Video group).
- Packaging: Open with for 15 video extensions in Inno, MSIX and `.desktop` (test keeps them equal).
- `--self-test-video` + `scripts/test-clip.py`; CI runs it from the zip, Setup.exe, AppImage, dmg.
- Docs: `docs/manual-tests/video.md`, `docs/perf.md` "Video player", STATUS, NEXT_SESSION, CHANGELOG.

## Found
- mpv's first frame arrives before its size reaches the event thread; skipping it stalled mpv's
  start by ~200 ms (248 → 26 ms first frame after the fix); the first publish was a black frame
  (a resize render before any video): no render on resize until a video shows.
- `sub-margin-y` is baked into a converted text track's style at load: changing it later moved
  nothing (seen under Xvfb). The lift uses `sub-pos`.
- A frame step right after an exact seek shows the seek target (mpv); from a paused play it moves
  one frame (test covers that case). Positions while paused come from observing `time-pos` only
  while paused (unobserved while playing: no per-frame events).
- The real app was run under Xvfb + lavapipe: film, auto-loaded subtitle, lift, menus, hide,
  Esc back to the library all work through the shader surface.

## Open (owner)
- ADR 0012 §5 (SW path first), the spec's 16 design differences, real-GPU runs of
  `docs/manual-tests/video.md` (CPU while playing, RAM after closing, 4K smoothness).
