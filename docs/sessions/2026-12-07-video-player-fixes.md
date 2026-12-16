# 2026-12-07 — video player: review and breaker fixes (builder)

Branch `claude/sleepy-cannon-e4uhiu`, from `c5ba0da` (CI green there). Not pushed (the lead pushes).
Inputs: the reviewer's table (1 blocker, 10 should-fix, 10 nits) and the breaker's report (11
findings). Map of every finding → fix → test: `docs/reviews/2026-12-07-video-player.md`.

## Done
- **Engine** (`lucidra-player`): `Frames` id + `Seen` (no old frame after a reopen), a load gate
  until `FILE_LOADED` (no frame of the replaced file), `on_load` hook (regular files only, `.ts`
  sniff, bounded subtitle list instead of `sub-auto`), `access-references=no` on both engines, at
  most two live engines, `stop` on drop, `Reap` drop fallback, `malloc_trim` after a free, events
  name the caller's own path, render API / hooks optional in `ffi::Lib::video`, paused positions
  only when wanted, 2 × 2 renders when nobody takes frames, buffers shrink.
- **Kit**: the scrubber ends a drag released outside the window; `floating_menu_scrolling`.
- **App**: positions whenever the Player shows (hands-off resume), newest open wins (music / image
  close the Player), queued subtitle drops, audio-only error card, CPU-renderer frames as images,
  long menus scroll (new golden `player-subtitles-long`), resume card gating, ended cleared on
  seek, volume / mute shared with the music engine, chrome held by dialogs, wheel seeking,
  refused-hold no retry storm, lossless resume keys, self-test any length and regular files only,
  four malloc arenas at start (Linux glibc).
- **Packaging**: `.desktop` categories `AudioVideo;Video;Player;`; test that no video type is
  taken over in Inno.
- **Docs**: review map, spec (AC-1/7/10/14 text, differences 17–22, test map), ADR 0012
  amendments, `docs/perf.md` "Video player — review fixes", manual test steps 5b, 10, 14, 16,
  22–24, STATUS, this log.

## Verified beyond the tests (Xvfb + lavapipe, debug build)
- Hands-off 35 s, Esc → `settings.toml` `at = 35.033`.
- Reopen with another film: 0.7 s later the new film's frame 16 shows (the old one was at 0:35).
- Resume card shows, auto-resumes after 8 s and plays to the end.
- `--tiny-skia`: picture shows and follows (slow in a debug build on lavapipe).

## Numbers
- Memory after 50 open / close cycles (engine harness): 273 → 80 MB (four arenas + trim); no
  measured CPU cost.
- Esc during load × 10 with a 100 MB `.srt`: peak 3.19 GB / 46 threads left → 256 MB / 1.
- 1000 subtitles beside a film: 4.2 s → 44 ms to `Loaded`.

## Not done / for the owner
- The Windows lossy-name test only runs on Windows with libmpv (CI skips it without libmpv).
- Minimised 2 × 2 rendering not measured on a real compositor.
- Owner decisions: the new spec differences 17–22 (scrolling menus, CPU renderer at ~12 fps,
  Retry stays Quiet, wheel direction / touchpad, mixed pick opens the film alone, subtitle cap);
  `.ts` stays registered for Open with (a TypeScript file shows the error card).

## Later: CI run 47751235594 red, re-review
- Pushed by the lead as `622fa62`; red on Windows (`unused_mut` in `tests/video.rs` stopped the
  Windows video tests compiling) and macOS (`Subs/` listed twice on APFS; non-UTF-8 test).
- Fixed with the re-review findings in `70fe562` (subtitle folders read once, any-case names,
  hook guard + checked `hook_add`, re-render after unseen frames, 192-byte TS packets, breaker8
  through `VideoMpv::new`) and `4e54a5b` (CPU renderer from what drew, recovers; CPU frame bytes
  reused, short lock). Map in the review doc's "Re-review" section.
- Lesson: run clippy for `x86_64-pc-windows-msvc` and `aarch64-apple-darwin` on the crates that
  type-check cross before reporting; a test that writes non-UTF-8 names cannot run on APFS; on
  case-insensitive file systems never read `Subs` and `subs` as two folders.
