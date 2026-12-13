# 0017 — Camera RAW helper process (`lucidra-raw`)

- Status: accepted (owner decision, 2026-12-13)
- Amends: [0005 — Image decoders](0005-image-decoders.md)
- Shared plumbing: moved to `lucidra_core::helper` by [0018](0018-frame-grabs-in-a-helper.md); the
  decisions below are unchanged, RAW keeps its request/reply layout, limits and handler.
- Evidence: `docs/reviews/2026-12-12-raw-photos.md` (Round 3), breaker findings (`brk_04`, `brk_05`, `brk_06`, `brk_14`, `brk_15`, `brk_17`)

## Context

ADR 0005 chose `rawler` in-process with the explicit escape hatch: *"Move to a helper process if damaged files ever crash it."*

Adversarial testing of `rawler` 0.8.0 uncovered six process-fatal failure modes that `catch_unwind` and `budget::MEMORY` cannot contain in-process:

1. **TIFF IFD chain self-loop (`brk_04`):** `rawler`'s `GenericTiffReader` loops unboundedly (`max_chained = None`), leaking ~1.9 GB/s until OOM.
2. **Trusted TIFF entry count (`brk_14`):** `vec![0; count]` triggers 17–34 GB allocation aborts.
3. **Tile bomb (`brk_05`):** `TileWidth`/`TileLength` of 300,000 on the raw IFD kills the helper during the develop (the embedded preview still opens). Round 3 found that the same tags on the *preview* IFD (`brk_06`) do nothing in `rawler` 0.8, and that the original generators for `brk_05`/`brk_06` never reproduced a crash; the committed fixture is a real one.
4. **RW2 SIGSEGV (`brk_15`):** a tiny RW2 sensor with borders outside the sensor wraps (`usize` subtraction) in release mode inside `rawler`. Lucidra's own header checks now refuse the committed input (`Damaged`, no crash needed); the fixture guards that.
5. **SamplesPerPixel bomb (`brk_17`):** `SamplesPerPixel = 16387` in a preview IFD allocates 7.5 GB outside the budget.
6. **Non-DNG preview bypass (`brk_07`):** `rawler` 0.8 exposes `ifd()` only for DNG, so non-DNG embedded JPEGs cannot be dimension-checked before `rawler` allocates them.

## Decision

Move all `rawler` execution (viewer open, full develop, EXIF metadata, and library thumbnails for `Format::Raw`) out of the main `lucidra` process into long-lived, lazily spawned helper processes (`lucidra-raw`), invoked as the same binary with a hidden subcommand. There are **two** helpers (round 3): one for the viewer and one for library thumbnails, so a thumbnail can neither delay nor (if hostile) kill the viewer's image:

```text
lucidra --raw-helper
```

### Why the same binary (hidden subcommand)

- **Zero packaging changes:** MSIX (`AppxManifest.xml`), Inno Setup (`lucidra.iss`), AppImage, and `.desktop` already ship one `lucidra` executable.
- **Zero extra cold-start cost for the helper:** `main()` checks `args[1] == "--raw-helper"` before initializing iced, wgpu, mpv, single-instance IPC, or settings, then enters `lucidra_media::image::raw_helper::serve()` directly (~10 ms start; **~46 MB RSS** once it has decoded a 24 MP file, measured on Linux: the earlier "~6 MB" was wrong; see the idle exit below).
- **Zero code duplication:** `lucidra-media` owns both the client (`raw_helper::Client`) and server (`raw_helper::serve`), tested directly via a tiny dev/test binary `lucidra-raw` in `lucidra-media` and via the real `lucidra --raw-helper` binary in `lucidra-app`.

### Process lifecycle and ownership (`rust-processes` principles)

- **Lazy start:** Not spawned until the first `Format::Raw` file is opened or thumbnailed. Cold start and idle RAM of `lucidra` remain unchanged.
- **Long-lived helpers, one request at a time each** (matching `budget::MEMORY` serialisation of heavy RAW develops), so later previews pay no spawn cost. Waiting callers queue by priority (the current image, then neighbours) and leave the queue when their ticket is cancelled; a request cancelled while queued never reaches the helper. A running request is never pre-empted by a higher-priority one (a preview decode runs to its next stage check, ~30 ms; `ponytail:` in `client.rs`).
- **Idle exit:** a helper with no request for 30 s exits (`recv_timeout` in the serve loop); the app drops a helper it holds past that time and starts a new one on the next RAW (~70 ms once, 79.9 ms vs 36.8 ms warm for a 24 MP preview open). This keeps the app's idle RAM at PLAN §2's ≤ 80 MB: two helpers hold ~91 MB while in use and none 30 s after the last RAW. A request that meets a helper just as it leaves is retried once on a fresh one.
- **Version handshake:** the first frame a helper writes is a hello (protocol + crate version + build id, the git hash stamped by `build.rs`). A mismatch (an exe replaced by an upgrade) is killed and respawned once, then the request fails cleanly.
- **Clean exit and orphan prevention:**
  - Closing stdin (`EOF`) tells the helper to exit cleanly.
  - **Unix:** a watchdog thread polls `getppid()` every 200 ms **while a request runs** (it sleeps parked otherwise, no wake-ups at rest) and exits when the parent changed; an idle orphan ends by its stdin closing or the idle exit. `PR_SET_PDEATHSIG` is **not** used: Linux ties it to the parent's *spawning thread*, so a pool thread that exits would kill a healthy helper mid-request (found in round 3). The same thread also exits the helper if one request runs over 30 s (the parent's own timeouts are 5 s and 15 s).
  - **Windows:** helper is assigned to a Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
  - **Shutdown:** kills the child under its own lock without waiting for an in-flight request (the app closes at once); an idle helper gets stdin EOF first.
- **Environment:** the child starts with a cleared environment plus `SystemRoot`/`TMPDIR`/`TMP`/`TEMP`. The test hooks (`LUCIDRA_RAW_HELPER`, `_TIMEOUT_MS`, `_MEM_LIMIT_MB`, `_INLINE_LIMIT`, `_STAGE_DELAY_MS`, `_DEVELOP_DELAY_MS`, `_IDLE_MS`, `_IN_PROCESS`) exist only in builds with the `testing` feature, never in the shipped app.
- **Crash / OOM / timeout recovery:** On any broken pipe, signal death, or wall-clock timeout, the parent kills and reaps the child, returns `Error::Damaged` (friendly "damaged or incomplete" card), and spawns a fresh helper on the next request. Only the one in-flight request can be the culprit, because each helper runs one at a time.

### OS memory cap and wall-clock timeout

| Platform | Memory limit (default 2 GiB) | Orphan cleanup |
|---|---|---|
| Linux | `setrlimit(RLIMIT_AS, limit)` inside `serve()` before reading any request | `getppid()` watchdog |
| Windows | Job Object `JOB_OBJECT_LIMIT_PROCESS_MEMORY` (`ProcessMemoryLimit = limit`) | `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` |
| macOS | `setrlimit(RLIMIT_DATA, limit)` (macOS does not enforce it for `mmap`) plus the watchdog, which while a request runs samples the task's physical footprint (`proc_pid_rusage`) every 50 ms and exits over the limit. An allocation nobody touches (a lazy 8 GB `Vec`) has no footprint, so it neither trips the cap nor crashes there | stdin EOF + the `getppid()` watchdog |

- **Wall-clock timeout per request:** 5 s for preview/open/thumbnail, 15 s for full develop.
- **Cancellation:** every request carries a `u64` id. When the caller's `Ticket` is cancelled while the request runs, the parent sends a `Cancel` frame; a reader thread in the helper records it and the request stops between its stages (read, header, metadata, preview, develop) with a "cancelled" reply, leaving the helper warm. The helper tells the app (`STATUS_DEVELOPING`) before its develop stage, which cannot stop between stages: a cancel that reaches a develop **kills the helper at once** (respawn ~70 ms, measured: the next image after a cancelled develop 337.0 → 104.7 ms) instead of waiting for it. Otherwise the helper is killed only if it has not stopped 500 ms after the Cancel, on timeout, or on crash.

### IPC protocol and pixel transport (measured)

Minimal length-prefixed binary protocol over stdin/stdout (`[u32 le_len][payload]`, no new dependencies, no serde):

- **Requests:** `Open` (path bytes, room W×H, flags, temp-file path), `Full` (path bytes, temp-file path), `Cancel` (target request id). A thumbnail is an `Open` with the thumbnail flag: it decodes the smallest embedded preview whose long side covers the tile and never develops. Paths are sent as raw OS bytes (non-UTF-8 safe on Unix; UTF-16LE on Windows), so the main process never reads 50 MB RAW files into its own RAM. Files are recognised as RAW by extension first; a RAW under another extension is caught after the plain read.
- **Pixel transport — pipe vs temp file.** The first measurement (a Python `os.pipe` micro-benchmark: 179.7 vs 60.4 ms, "3.0×") did not describe the shipped Rust and is withdrawn. Rust, 96 MB child → parent, n = 7, median, child spawn and fill included: nothing sent 51.4 ms; pipe 122.0 ms (+70.6); temp file 99.5 ms (+48.1); `/dev/shm` and a 1 MiB pipe buffer were no better than the temp file. The temp file is ~1.5× cheaper than the pipe, not 3×, and still the better choice above 4 MiB (and it keeps frames small; the pipe takes over only when no file can be made).

**Choice:** hybrid transport:
- Payloads `≤ 4 MiB` (headers, EXIF metadata, errors, library thumbnails) travel **inline over stdout**. A thumbnail never needs a file.
- Larger pixel payloads (large previews, full 24 MP+ develops) go through a **temp file the parent creates** (`create_new`, mode 0600, unpredictable name, in a per-user 0700 directory whose owner and mode are checked; stale files swept). The helper only opens it (`O_NOFOLLOW`, no create, no truncate, regular files only). A `Drop` guard unlinks it even when the helper is killed; an app killed mid-request leaves its file, swept at the next helper start (older than ten minutes or named for a pid that is gone). The file is made only for requests whose pixels can exceed 4 MiB; when the private directory is unusable (unwritable, planted) the pixels take the pipe in a frame (slower, still working).

### Dependencies and network

- **No new crates:** reuses `libc` (Unix) and `windows-sys` (Windows, adding `Win32_Security` (needed by `CreateJobObjectW`) and `Win32_System_JobObjects` to the existing `windows-sys` 0.52 dependency).
- **No network:** the helper performs local file reads and local stdin/stdout + temp-file IPC only.

## Consequences

- Hostile RAW files (IFD loops, entry-count bombs, tile bombs, RW2 segfaults, `SamplesPerPixel` bombs, non-DNG preview bombs) kill only the helper process; Lucidra stays alive, shows the friendly damaged card, and restarts the helper on the next RAW.
- Library thumbnails for RAW files route through their own helper (preview-only, smallest covering preview, never a develop), isolating the background indexer from hostile RAWs and from the viewer (owner decision, round 3).
- Measured contention and rapid browsing: `docs/perf.md` "RAW helper, round 3".
- Opening a RAW in the Viewer now makes one IPC round-trip (`Header + Meta + Preview`) instead of parsing the container three times.
