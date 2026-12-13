# 0017 — Camera RAW helper process (`lucidra-raw`)

- Status: accepted (owner decision, 2026-12-13)
- Amends: [0005 — Image decoders](0005-image-decoders.md)
- Evidence: `docs/reviews/2026-12-12-raw-photos.md`, breaker findings (`brk_04`, `brk_05`, `brk_06`, `brk_14`, `brk_15`, `brk_17`)

## Context

ADR 0005 chose `rawler` in-process with the explicit escape hatch: *"Move to a helper process if damaged files ever crash it."*

Adversarial testing of `rawler` 0.8.0 uncovered six process-fatal failure modes that `catch_unwind` and `budget::MEMORY` cannot contain in-process:

1. **TIFF IFD chain self-loop (`brk_04`):** `rawler`'s `GenericTiffReader` loops unboundedly (`max_chained = None`), leaking ~1.9 GB/s until OOM.
2. **Trusted TIFF entry count (`brk_14`):** `vec![0; count]` triggers 17–34 GB allocation aborts.
3. **Tile bombs (`brk_05`, `brk_06`):** `TileWidth`/`TileLength` of 300,000 on a small IFD allocates 180–540 GB → process abort (both raw and preview IFDs).
4. **RW2 SIGSEGV (`brk_15`):** a tiny RW2 sensor with an overflowing `ActiveArea` wraps in release mode and segfaults inside `rawler`'s `unsafe` develop path.
5. **SamplesPerPixel bomb (`brk_17`):** `SamplesPerPixel = 16387` in a preview IFD allocates 7.5 GB outside the budget.
6. **Non-DNG preview bypass (`brk_07`):** `rawler` 0.8 exposes `ifd()` only for DNG, so non-DNG embedded JPEGs cannot be dimension-checked before `rawler` allocates them.

## Decision

Move all `rawler` execution (viewer open, full develop, EXIF metadata, and library thumbnails for `Format::Raw`) out of the main `lucidra` process into a single long-lived, lazily spawned helper process (`lucidra-raw`), invoked as the same binary with a hidden subcommand:

```text
lucidra --raw-helper
```

### Why the same binary (hidden subcommand)

- **Zero packaging changes:** MSIX (`AppxManifest.xml`), Inno Setup (`lucidra.iss`), AppImage, and `.desktop` already ship one `lucidra` executable.
- **Zero extra cold-start cost for the helper:** `main()` checks `args[1] == "--raw-helper"` before initializing iced, wgpu, mpv, single-instance IPC, or settings, then enters `lucidra_media::image::raw_helper::serve()` directly (~10 ms start, ~6 MB RSS).
- **Zero code duplication:** `lucidra-media` owns both the client (`raw_helper::Client`) and server (`raw_helper::serve`), tested directly via a tiny dev/test binary `lucidra-raw` in `lucidra-media` and via the real `lucidra --raw-helper` binary in `lucidra-app`.

### Process lifecycle and ownership (`rust-processes` principles)

- **Lazy start:** Not spawned until the first `Format::Raw` file is opened or thumbnailed. Cold start and idle RAM of `lucidra` remain unchanged.
- **One long-lived helper:** Serialised request channel (one active decode at a time, matching `budget::MEMORY` serialisation of heavy RAW develops) with a single persistent child so subsequent RAW previews pay zero process-spawn overhead.
- **Clean exit and orphan prevention:**
  - Closing stdin (`EOF`) tells the helper to exit cleanly.
  - **Linux:** helper calls `prctl(PR_SET_PDEATHSIG, SIGKILL)` on startup so an unexpected parent crash kills the helper immediately.
  - **Windows:** helper is assigned to a Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
  - **Drop / shutdown:** parent closes stdin, waits briefly, then `kill()` + `wait()` so no zombie is left behind.
- **Crash / OOM / timeout recovery:** On any broken pipe, non-zero exit, signal death, or wall-clock timeout, the parent kills and reaps the child, drops the handle, returns `Error::Damaged` (friendly "damaged or incomplete" card in the UI), and spawns a fresh helper lazily on the next RAW request.

### OS memory cap and wall-clock timeout

| Platform | Memory limit (default 2 GiB, overridable via `LUCIDRA_RAW_MEM_LIMIT_MB`) | Orphan cleanup |
|---|---|---|
| Linux | `setrlimit(RLIMIT_AS, limit)` inside `serve()` before reading any request | `prctl(PR_SET_PDEATHSIG, SIGKILL)` |
| Windows | Job Object `JOB_OBJECT_LIMIT_PROCESS_MEMORY` (`ProcessMemoryLimit = limit`) | `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` |
| macOS | Best-effort `setrlimit(RLIMIT_DATA, limit)` (modern macOS ignores `RLIMIT_AS`); bounded by wall-clock timeout and `budget::MEMORY` | stdin EOF + `Drop` kill/wait |

- **Wall-clock timeout per request** (overridable via `LUCIDRA_RAW_TIMEOUT_MS` for tests): 5 s for preview/open/thumbnail, 15 s for full develop.
- **Cancellation:** Every request carries a `u64` request ID and checks the caller's `Ticket::cancelled()`. When cancelled while in flight, the parent sends a `Cancel` frame (or kills and reaps the helper if it is blocked inside a hung decode) so navigating away never blocks the next image.

### IPC protocol and pixel transport (measured)

Minimal length-prefixed binary protocol over stdin/stdout (`[u32 le_len][payload]`, no new dependencies, no serde):

- **Requests:** `Open` (path bytes, room W×H, `allow_develop`, `thumb_only`, optional temp-file path), `Full` (path bytes, optional temp-file path), `Cancel` (target request ID). File paths are sent as raw OS bytes (non-UTF-8 safe on Unix; UTF-16LE on Windows), so the main process never reads 50 MB RAW files into its own RAM.
- **Pixel transport — pipe vs shared temp file (measured on 24 MP = 96 MB RGBA8, n = 5, Linux):**

| Transport | Min | Median | Ratio |
|---|---|---|---|
| Pipe (`os.pipe`, 1 MiB chunks) | 149.8 ms | 179.7 ms | 1.00× |
| Shared temp file (write + read + unlink) | **58.4 ms** | **60.4 ms** | **2.98× faster (−66.4 %)** |

**Choice:** Hybrid transport:
- Payloads `≤ 4 MiB` (headers, EXIF metadata, errors, 320 px library thumbnails) travel **inline over stdout** (zero filesystem touch).
- Pixel payloads `> 4 MiB` (large embedded previews and full 24 MP+ develops) are written by the helper to a **parent-owned temp file** whose path the parent passes in the request and unlinks via a `Drop` guard — 3.0× faster for 24 MP and guaranteed zero leaked temp files even if the helper is `SIGKILL`ed on OOM or timeout.

### Dependencies and network

- **No new crates:** reuses `libc` (Unix) and `windows-sys` (Windows, adding only `Win32_System_JobObjects` to the existing `windows-sys` 0.52 dependency).
- **No network:** the helper performs local file reads and local stdin/stdout + temp-file IPC only.

## Consequences

- Hostile RAW files (IFD loops, entry-count bombs, tile bombs, RW2 segfaults, `SamplesPerPixel` bombs, non-DNG preview bombs) kill only the helper process; Lucidra stays alive, shows the friendly damaged card, and restarts the helper on the next RAW.
- Library thumbnails for RAW files also route through the helper (preview-only, never full develop), isolating the background indexer from hostile RAWs.
- Opening a RAW in the Viewer now makes one IPC round-trip (`Header + Meta + Preview`) instead of parsing the container three times.
