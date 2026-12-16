# Audio player review and breaker findings (2026-12-06)

Change under review: `eb29e8a..95b1136`. Reviewer verdict: **request changes**. Breaker: 5 functional
and 3 performance bugs reproduced (repro drivers: scratch `breaker/drv`, `breaker/appdrv`).

## Blockers
- **B1 stop() spin + mpv never freed** (`lucidra-player/src/mpv/mod.rs` ~447-455, 502-534, 570-579): END_FILE
  reason STOP leaves `loaded=true`; a failed `time-pos` read never resets `last_position`, so
  `mpv_wait_event(0)` spins (~40 % core). Clear queue: no spin but IdleTimeout never starts (AC-9).
  Fix: `loaded=false` on every END_FILE that is not EOF-with-next (+ handle MPV_EVENT_IDLE); always
  reset `last_position` after a read attempt. Test: load→stop→no events, thread blocked; idle drop fires.
- **B2 broken/deleted preloaded next stalls playback** (`lucidra-app/src/player.rs` ~805-815, 896-907;
  engine END_ERROR branch): engine emits only `Failed{next}` (no Advanced/Ended); app relinks `None`.
  Also repeat-all stops at a previously failed row. Fix: engine emits `Advanced{path}` before
  `Failed{path}` when the failed file was `s.next`; `relink` walks the play order to the first playable
  row (incl. wrap for repeat-all). Tests: engine broken-next; app Advanced→Failed; repeat-all with a failed row.

## Should-fix (functional)
1. Failure blamed on the wrong file (`mod.rs` ~514-520): use `s.current` (START_FILE) and take
   `pending` only when equal; consider `playlist_entry_id`.
2. Stale FILE_LOADED reported as a gapless `Advanced` after quick N then Shift+N (`mod.rs` ~484):
   UI shows a different track than mpv plays. Track load generations / entry ids.
3. IdleTimeout race drops a just-resumed engine (`player.rs` ~922): ignore when playing or pending.
4. Negative positions after a gapless switch: clamp `t.max(0.0)`.
5. Next at the end of the queue: keep `current` (use `peek_next`); bar must not fall back to track 1.
6. Remembered place wrong with non-UTF-8 paths (`player.rs` ~387-394); index beyond MAX_QUEUE lost.
   Persistence: one non-string entry drops the whole queue; cap 2,000 on load too; clamp position.
7. Drops: one ordered batch per drop burst (not one task per file), sort by name (AC-1), a non-audio
   first item must not take "play first".
8. FIFO / non-regular files in a dropped folder block the tag worker: accept only regular files.
9. Cover art: cap decode size (8000² PNG → 490 MB peak); remember undecodable embedded art as failed;
   decode at the window's real scale factor, not a fixed 2×.

## Should-fix (performance, owner's first rule)
10. Position updates: wake on the next whole second of `time-pos` (≈1 event/s, exact m:ss) instead of
    4 Hz; no position flow while the window is minimised/unfocused/hidden (`app.rs` ~347 `seen`).
    Measure CPU before/after three ways.
11. Queue view rebuilds every row each frame (`view/player.rs` ~171-183): render only visible rows;
    cache `art_key` on `Track`.
12. Tag batches O(batch × queue) on the UI thread (6.2 s for 10k files, worst batch 33 ms): index by
    position/HashMap.
13. Saves rebuild/clone the whole queue on every save: dirty flag.
14. mpv options: `sub-auto=no`, `audio-file-auto=no`, `cover-art-auto=no`, `load-stats-overlay=no`,
    `load-osd-console=no`, `load-auto-profiles=no`.

## Should-fix (security, architecture, licensing)
15. Windows DLL search hijack (`ffi.rs` ~104-107, 150): load with
    `LOAD_LIBRARY_SEARCH_APPLICATION_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32`; avoid bare-name cwd search on macOS.
16. `setlocale` from a worker thread (`mod.rs` ~224-229): set LC_NUMERIC once in `main()` before threads.
17. Duplicate enums (ENG-03): use `lucidra_core::settings::{ReplayGain, Repeat}` in lucidra-player.
18. Sizes outside kit tokens in `view/player.rs` → `tokens::player`.
19. Supply chain/licensing: pin `MPV_WIN_SHA256`; record Homebrew mpv/dylibbundler versions; GPL
    obligations for bundled libmpv/FFmpeg (ship COPYING texts + the corresponding source or a written
    offer); add GPL-2.0/LGPL-2.1 texts to `LICENSES/`.
20. Nits: accept only client API 1.108+/2.x; free the handle if the event thread fails to spawn; doc
    comment on shutdown; lossy Windows path conversion (ponytail or reject); `mpv_error_string` NULL;
    Ubuntu 22.04 hint is `libmpv1`.

## Design fidelity (unlisted differences → match the design)
Now playing vs `design/canvas/NowPlaying.dc.html`: remaining time (`−2:16`) under the rail; album in
accent + year in the byline; "Clear queue" footer button; queue header "album · N tracks · M min";
▶ marker on the current row. Dock vs `LibraryMusic.dc.html`: filled skip glyphs; circular repeat glyph;
`≡` queue button; volume rail without a knob.

## CI failures on 0052ab2
- Clippy (newer CI Rust): `chunks_exact` with a constant size in `lucidra-media/src/cover.rs:74`.
- Windows audio smoke: `tone.wav did not finish within 30 s` (likely no audio device on the runner:
  use the null output for the smoke, e.g. `LUCIDRA_AUDIO_OUT=null`, and verify).

## Owner manual check to add
Listen to the final second of an album's last track (Advanced/Ended arrive ~0.3-0.45 s early with
the null output; make sure `finish()`→`stop()` doesn't cut the tail).
