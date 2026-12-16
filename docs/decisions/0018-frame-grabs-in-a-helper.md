# 0018 — Frame grabs in a helper process (`lucidra --grab-helper`), on one shared helper module

- Status: accepted (owner decision on the review of `feat/video-thumbnails`, 2026-12-13)
- Amends: [0012 — Video engine](0012-video-engine.md) decision 6 ("Lazy and light") and
  [0013 — Library storage](0013-library-storage.md) decision 5 (the thumbnail pipeline: where a film's
  frame comes from)
- Builds on: [0017 — Camera RAW helper process](0017-raw-helper-process.md), whose plumbing it shares
- Evidence: the review and break rounds of `feat/video-thumbnails`; numbers in `docs/perf.md`
  "Video thumbnails"

## Context

Film thumbnails (`docs/specs/video-thumbnails.md`) first grabbed their frames inside the app: a
headless libmpv handle per thumbnail thread. The break round measured what that costs and what it
cannot contain:

1. **Idle memory.** libmpv, FFmpeg and their heaps stay mapped after the last grab: +58 MB after one
   grab and +144 MB after a mixed run, which the idle free of handles and `malloc_trim` do not give
   back (glibc keeps the arenas; `trim_heap` does nothing on Windows and macOS). PLAN.md §2 allows 80 MB
   idle. ADR 0012 decision 6 promised "nothing of the video pipeline exists before the first video
   open": a library of films broke it by merely being scrolled.
2. **A hung or crashing decoder is the app's.** A film on a dead drive can hold a reaper thread for
   minutes (the cap on stuck handles turned thumbnails off for the session); FFmpeg and mpv parse
   hostile files in the app's address space.
3. **Cancelled grabs left files behind** (94 files, 54 MB after 500 scrolled films) because mpv writes
   the screenshot after the grab has given up: fixed in the engine, but the cleaner fix is that the
   process that owns mpv is the one that can be killed.

ADR 0017 solved the same class of problem for RAW with a helper process. Its plumbing (framing,
cancel, priority queue, Job Object / rlimit, parent-death watchdog, idle exit, hello handshake) is not
about RAW.

## Decision

1. **Frame grabs run in a helper process**: the same binary with a hidden subcommand,
   `lucidra --grab-helper` (entered in `main()` before iced, wgpu or single-instance start, like
   `--raw-helper`; `lucidra-player` also has a tiny `lucidra-grab` binary for its own integration
   tests). The helper loads libmpv and runs the grab engine (`mpv::grab`, unchanged: handle reuse,
   10 % / 25 % / 50 % positions, 5 s budget); the app never maps libmpv. The library's `Source`
   (ADR 0013) keeps its contract: the app's `film_frames::source` calls `grab::child::frames`, which
   is the engine's contract through the process.
2. **One shared helper module, `lucidra_core::helper`**, used by RAW and by frame grabs; each job
   adds only its request/reply layout, limits and handler:
   - `wire`: `[u32 len][payload]` frames, the little-endian encoder/decoder, and the frames the
     plumbing itself sends: hello (protocol, version, build id), cancel, "unstoppable from here" and
     **part** (new: one of several answers before the last).
   - `guard`: memory cap (rlimit / Job Object), parent-death watchdog, the 0700 per-user private temp
     dir with its start-up sweep, the parent-owned temp file and the no-follow open the child uses.
   - `client`: `Hub` (one child, one request at a time, priority queue, lazy spawn, cancel forwarding,
     kill on timeout / crash / uncancellable cancel, hello check, one retry on a child that was
     leaving) with a `Spec` (name, command, environment, hello, limits) and a `load()` measure.
   - `server`: the request loop (stdin reader that sees a Cancel while a request runs, idle exit,
     self-deadline watchdog) and `wait_cancelled`, the helper's wait for the app's verdict.
   RAW's own tests pass unchanged on it; the build-id stamp (`build.rs`) moved from `lucidra-media`
   to `lucidra-core` so every helper's hello carries it.
3. **Three helpers grab at once** (`POOL`, picked by least load): the three thumbnail threads of the
   library each get a child, as they each had a handle before. A request is
   `[id][OP_GRAB][film][scratch][timeout]`; each JPEG comes back as a part frame as soon as mpv made
   it; the app decodes it and measures it as before (`frames::best` stays in `lucidra-library`) and
   its "enough" is a **Cancel** the child obeys: after each picture the child waits up to 40 ms for
   that verdict before it seeks on, so a good first frame costs one picture and a dark one only that
   wait. The final frame carries the engine's outcome (`Fail`).
4. **Failure rules.** The app waits the grab's 5 s plus 1.5 s, then kills the child (`Fail::Timeout`,
   final for that film); a child that dies on a film (a crash, over its 4 GiB cap) gives
   `Fail::Unplayable`; a child that reports stuck work (`Fail::Stuck`) is killed and the film is asked
   again later; no helper that can start, or no libmpv in it, gives `Fail::NoLibrary`, never retried
   in the run. The grab's own `stat` runs inside the child, so a hung share costs the child, not a
   thumbnail thread.
5. **Idle exit after 30 s** (the same as RAW), which frees libmpv's memory the way no allocator trim
   can. `trim_heap` stays in the engine (it still helps a child that works for a long time) and is
   marked `ponytail:` as glibc-only.
6. **Environment.** The child starts with a cleared environment plus `LUCIDRA_LIBMPV` (a custom libmpv
   and the tests), `LD_LIBRARY_PATH` / `DYLD_*` / `PATH` (so a libmpv a user placed through the system's
   own loader variables is found as it would be by the app) and the temp variables. The loader's normal
   search, the paths next to the executable, needs none of them: the child IS the app's executable.

## Consequences

- Measured (release, this machine, `docs/perf.md`; the process measured is `grab_bench`, standing in
  for the app): its resident memory after any number of grabs is 3 MB (in process: 302 / 654 MB with
  three busy threads and +58 to +144 MB held when idle), and 0 helpers are alive 34 s after the last
  grab. Cost: a 1080p grab 82 → 102 ms (a pipe round trip and a JPEG copy), a first grab in a session
  +70 ms (spawning the child), about 40 ms more for a picture the app does not accept (a dark frame:
  the verdict wait). Pool throughput and total CPU are equal within noise (35.9 → 36.1 grabs/s at
  1080p, 332 % of one core on either side; 8.3 → 8.2 at 4K): the work moved to the children, which
  peak at 429 / 791 MB while it runs.
- A film is held open by the child, not the app. On Windows an open film still blocks deleting or
  renaming it for the length of a grab (at most 5 s): "delete to trash" must cancel the film's pending
  ticket first (the app keys its pending tickets by id); the library has no trash action yet, so this
  is a rule for that feature, noted in `docs/specs/video-thumbnails.md`.
- RAW and frame grabs now share one implementation to fix and to keep fast; a job that needs a third
  helper (an audio waveform, a document preview) adds a spec, a codec and a handler, not a copy.
- Zombies: a child that exited by itself on idle is reaped by its hub at the next request (as RAW's);
  at most one per hub waits meanwhile.
- `ponytail:` the part frame carries the JPEG that mpv encoded and the app decodes again (a round trip
  `screenshot-raw` through `mpv_command_node` would skip); the pool picks the least loaded child, not
  the one nearest in the film's folder (a reused handle's demuxer cache is per child).

## Alternatives considered

- **Keep the engine in the app and trim harder.** Cannot return libmpv's mapped libraries or the
  heap on Windows and macOS, and leaves hostile-file and hung-drive risk in the app. Rejected.
- **One helper process for RAW and grabs.** A hostile film would delay (or a hostile RAW kill) the
  other job, and libmpv (60 MB) would ride along with every RAW. Rejected: one module, separate
  processes.
- **Copying RAW's client into the player.** Rejected by "do it twice, share it" (AGENTS.md, owner,
  2026-12-13): two copies of the lifecycle rules drift.
- **The child decides which frame is good.** It would need `lucidra-library`'s luma rule in the player
  (dependency direction, PLAN §3) or a second copy of it. Rejected; the app's verdict is a Cancel.
