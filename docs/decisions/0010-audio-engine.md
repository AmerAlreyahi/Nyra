# 0010 — Audio engine: `PlaybackEngine` over a runtime-loaded libmpv, lazy and event-driven

- Status: **proposed** (builder, 2026-12-06), for the audio player (`docs/specs/audio-player.md`).
  Needs the owner's OK on point 2 (it amends how ADR 0002 links libmpv) and point 8 (the AppImage
  uses the system's libmpv for now: bundling Ubuntu's mpv makes it 13× bigger).
- Builds on: ADR 0002 (libmpv), ADR 0007 (settings), PLAN.md §2 budgets, §4.2 threads.

## Context

Audio is the first real feature. It needs decode and playback for mp3 / FLAC / Ogg / Opus / AAC /
ALAC / WAV, gapless albums and ReplayGain — all things mpv already does (PLAN.md §0 locks mpv).
The owner's first rule is speed and lightness: no work when idle, mpv created only when used, no
UI-thread blocking, and a binary that starts even where libmpv is missing (a portable copy).

ADR 0002 links libmpv through `mpv-engine` → `rsmpv-sys` (`-lmpv` at build time). That has two
costs for audio: (1) the OS loader refuses to start `lucidra` at all when libmpv is missing (no
error card is possible: the process never reaches `main`), and (2) every gate job on every OS
needs libmpv headers and an import library just to run clippy and the unit tests.

## Decision

1. **`lucidra-player` owns playback, with no iced** (dependency rule). Public surface:
   - `PlaybackEngine` — a small trait: `load(path, start_at, paused)`, `set_next(Option<path>)`
     (the gapless preload), `set_paused`, `seek(secs)`, `set_volume(0..=130)`, `set_muted`,
     `apply(&AudioOptions)` (gapless, ReplayGain), `want_position(bool)`, `stop`. Events come back
     through a callback the engine is created with (`Fn(Event) + Send + Sync`): `Started{path,
     duration}`, `Position(secs)`, `Paused(bool)`, `Advanced{path, duration}` (gapless switch),
     `Ended`, `Failed{path, message}`, `IdleTimeout`.
   - `queue::Queue` — a pure state machine (tracks, current, shuffle order, repeat) with no IO,
     unit-tested per operation (AC-AUDIO-2/3).
   - `tags::read(path)` — `lofty` tags + embedded / folder cover bytes (AC-AUDIO-5).
   - `mpv::Mpv` — the libmpv implementation.

2. **libmpv is loaded at run time** (`libloading`, already in the tree via wgpu; ISC), through our
   own 13-function FFI in `lucidra-player/src/mpv/ffi.rs` (the stable client API: create,
   initialize, set_option_string, command_async, set_property_async, get_property, observe_property,
   wait_event, wakeup, terminate_destroy, error_string, free, client_api_version, …). It looks next
   to the executable first (Windows `libmpv-2.dll`, macOS `../libs/` and `../Frameworks/`, Linux
   `../lib/`), then the system names (`libmpv.so.2`, `libmpv.so.1`, `libmpv.2.dylib`, Homebrew's
   paths). Missing library → `Error::Missing` → the kit error card (AC-AUDIO-10); the app never
   links libmpv, so it always starts, and **no gate job needs libmpv** to build or lint.
   `mpv-engine` stays the plan for **video** (its `export` render path); the video PR decides
   whether it loads libmpv the same way (an upstream `dlopen` option or a delay-load) — recorded
   there as an amendment to ADR 0002.

3. **Audio-only mpv, lazily.** The engine is created on a worker thread on the first play (never at
   start-up), with `vo=null`, `vid=no`, `audio-display=no`, `ytdl=no`, `config=no`,
   `load-scripts=no`, `input-default-bindings=no`, `terminal=no`, `idle=yes`. No GPU, no window.
   It is destroyed after **10 minutes** without playback (paused or stopped); the next play
   creates it again and restores the track and position, the same path as a restart (AC-AUDIO-8).

4. **One event thread per engine, no polling.** The thread blocks in `mpv_wait_event(-1)` while
   nothing plays (paused, stopped) — zero wake-ups — and in `mpv_wait_event(0.25)` while playing
   *and* the UI wants the position (Now playing or the bar visible), reading `time-pos` on each
   timeout: at most 4 position events a second, none while paused (AC-AUDIO-9). Idle shutdown is
   that same wait with a 600 s timeout, not a timer. Commands from the UI thread use mpv's
   **async** calls (`mpv_command_async`, `mpv_set_property_async`): they queue and return, so the
   UI thread never waits on mpv's core lock. Shutdown: `quit` → the thread sees `SHUTDOWN`, ends
   its loop, and the owner joins it, then `mpv_terminate_destroy`.

5. **Bridge to iced.** The app makes the engine with a callback that pushes into an unbounded
   `futures` channel; one `Subscription::run` turns the channel into messages. The subscription
   exists only while an engine exists; a channel that receives nothing costs nothing (no timer).
   Position events are coalesced by the 4 Hz bound above (the channel cannot grow faster).

6. **Gapless = mpv's own playlist of two.** mpv's internal playlist holds the current track and
   the queue's next one (`loadfile <next> append`), with `gapless-audio=weak` and
   `prefetch-playlist=yes`. When mpv moves on by itself (EOF → the appended entry starts), the engine
   reports `Advanced`; the app advances the queue and appends the new next. Any user jump (row,
   next, previous, shuffle) replaces both entries. Gapless off: `gapless-audio=no`,
   `prefetch-playlist=no`. ReplayGain: `replaygain=no|track|album`, `replaygain-clip=yes`.

7. **Tags and art off the UI thread; small caches.** Tags (`lofty`, MIT/Apache) are read by one
   worker thread fed by a channel, in queue order, results back as messages. Cover bytes are decoded
   in `lucidra-media::cover` (`image` with `jpeg` + `png` only; already in the tree via iced) to two
   sizes (stage ≤ 480 px, row 40 px) and kept in an LRU of 32 entries keyed by the art's source
   (embedded: file path; folder image: its path). Art for rows only loads for the visible queue.

8. **libmpv in the installers** (AC-AUDIO-10 smoke on each):

   | OS | Bundle | Verification |
   |---|---|---|
   | Windows (Setup.exe, MSIX, zip) | `libmpv-2.dll` from the pinned shinchiro build (ADR 0002), next to `lucidra.exe`, + `NOTICE-libmpv.txt` | SHA256 of the 7z checked against GitHub's asset digest and `MPV_WIN_SHA256` (to be pinned from the first green run); `lucidra --self-test-audio tone.wav` from the installed / unzipped copy |
   | Linux AppImage | **none for now** (ponytail): the system's `libmpv2` (`libmpv1` on 22.04), like the tarball; the error card and `README-run.txt` say how to install it. `packaging/linux/build-appimage.sh … <linuxdeploy>` can bundle it (tested: works, loads `usr/lib/libmpv.so.2`) | `--self-test-audio` from the AppImage on the runner (system libmpv) |
   | Linux tarball | none: needs the distro `libmpv2` (or `libmpv1` on 22.04); the error card says so | — |
   | macOS .app | Homebrew `libmpv.2.dylib` and its dylibs in `Contents/libs` (dylibbundler, `@loader_path`), re-signed ad hoc | `otool -L` shows no Homebrew path; `--self-test-audio` from the mounted dmg |

   Licence duties as ADR 0002: mpv's and FFmpeg's licence texts and a notice with the exact build.

   **Why the AppImage does not bundle libmpv yet (measured, 2026-12-06, Ubuntu 24.04 container):**
   the AppImage is 7.7 MB without libmpv and **101 MB** with Ubuntu's libmpv and the 197 libraries
   linuxdeploy pulls in (distro FFmpeg links every encoder: x265 16 MB, codec2 17 MB, ICU data 31 MB,
   SVT-AV1, flite voices, LAPACK…). That is 13× the app for features Lucidra never uses. Options for
   the owner: (a) keep the system libmpv (now; every mainstream distro packages it), (b) bundle
   anyway (one flag in CI), (c) build a lean decode-only libmpv + FFmpeg for the AppImage and
   Flatpak (the right end state; a packaging task of its own). The same bloat applies to the
   macOS bundle (Homebrew's FFmpeg); it is bundled because macOS has no system libmpv; its size
   is printed by CI (`du -sh Contents/libs`).

## Consequences

- `lucidra` starts on a machine without libmpv; audio says so in a card instead.
- ~400 lines of `unsafe` FFI to own (one module, tested by the real-engine integration test on
  Linux CI, which installs libmpv; the test **fails** there if libmpv is missing —
  `LUCIDRA_REQUIRE_MPV=1` — and prints a skip line elsewhere).
- The video PR must reconcile `mpv-engine`'s build-time link with this loader (point 2).
- Installers grow by libmpv (Windows ≈ the shinchiro DLL; measured in CI and reported in the PR).

## Alternatives considered

- **`mpv-engine` / `rsmpv` linked at build time** (ADR 0002 as is): no error card when libmpv is
  missing; libmpv needed by every gate job. Rejected for audio.
- **`libmpv2` crate**: links too, LGPL wrapper of the same API; same problems.
- **`rodio` / `symphonia`** (pure Rust): no ALAC / some AAC profiles, own gapless and ReplayGain
  work, and a second engine next to mpv for video. Rejected (PLAN §0: one engine).
- **A polling timer for position**: violates "no timers when idle"; the event-thread timeout
  only exists while playing.

## Amendments (review, 2026-12-06)

- **Events by playlist entry id (§4, §6).** Each `loadfile` carries a reply id; its reply gives
  mpv's playlist entry id, and `START_FILE` / `FILE_LOADED` / `END_FILE` are matched to what was
  asked by that id (not by mpv's `path` property, which differed from the given string for a
  relative path on Windows and left a load "pending" forever). A file replaced before it loaded
  is never reported; a failure names the file that failed; a preloaded next that fails while
  taking over is reported as `Advanced` then `Failed`.
- **Position on the whole second (§4).** While playing and wanted, the event thread wakes when
  the position's whole second changes (≈ 1/s; the shown m:ss is exact), not at 4 Hz; a failed
  read waits a second (never a zero-timeout loop); after `stop` / at idle the thread blocks.
  The app wants positions only while the window has the focus.
- **Idle drop (§3)** follows `stop` and an emptied queue too (`idle-active`); the time is
  `AudioOptions::idle_after` (10 min; tests shorten it); an idle timeout that races a resume is
  ignored.
- **Library search (§2).** Windows: only lucidra.exe's folder, loaded with
  `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | APPLICATION_DIR | SYSTEM32` (no working-folder / PATH
  DLL planting); macOS: absolute paths only. Client API 1.108+ or 2.x only.
- **mpv options:** `sub-auto`, `audio-file-auto`, `cover-art-auto`, `load-stats-overlay`,
  `load-osd-console`, `load-auto-profiles` off: nothing looked up beside the file.
- **Locale:** `LC_NUMERIC=C` is set once in `main` before any thread (`setlocale` is not
  thread-safe), not when the engine is made.
- **Licences (§8):** every installer ships `LICENSES/GPL-2.0-libmpv.txt` and
  `LICENSES/LGPL-2.1-FFmpeg.txt` and `NOTICE-libmpv.txt` (the exact build: shinchiro tag + asset +
  sha256, or Homebrew mpv/ffmpeg/dylibbundler versions, or the Ubuntu package) with a written
  offer for the corresponding source. `MPV_WIN_SHA256` is pinned.
- **Waveform (owner: everything exactly like the design).** Now playing draws the canvas
  waveform. Peaks are decoded with `symphonia` 0.5 (MPL-2.0; pure Rust; no default features:
  FLAC, MP3, Ogg Vorbis, AAC/ALAC in MP4, WAV) on a worker thread, only while Now playing is
  on screen, for the current and the preloaded next track (other jobs cancelled), reduced to
  84 bars, 8 kept. mpv is not used for it: its client API gives no decoded samples without a
  second audio-only instance writing PCM somewhere, which costs more. Measured: 0.26–0.40 s to
  the first waveform of a 4-minute file, 0.16–0.34 s of CPU, ~4 MB peak, +1.69 MB binary
  (`docs/perf.md`). Opus (no symphonia decoder) stays flat.
