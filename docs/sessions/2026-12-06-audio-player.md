# 2026-12-06 — audio player (builder)

Branch `claude/sleepy-cannon-e4uhiu`. Owner order: shell → **audio** → video → viewer → library.

## Done
- Spec `docs/specs/audio-player.md`: AC-AUDIO-1…12, out of scope (media keys, mini player, Open
  with, playlists…), differences from the designs, test map.
- ADR 0010: `PlaybackEngine` in `lucidra-player`; libmpv **loaded at run time** (own 12-function
  FFI over `libloading`) so the app starts without libmpv and no gate job needs it; audio-only mpv
  made on the first play, dropped after 10 min idle; one blocking event thread, position ≤ 4 Hz
  only while playing and visible; gapless via mpv's playlist of two.
- Code: `lucidra-player` (queue state machine, mpv engine, lofty 0.22 tags), `lucidra-media::cover`,
  `lucidra-core` `[player]` settings, app `player.rs` + `view/player.rs`, kit `now_playing::dock`
  and failed rows, Settings › Player (searchable), shortcut sheet in two columns, EN + AR.
- Tests: queue, tags (generated tagged WAV, ffmpeg formats), cover decode, real-engine gapless /
  paused / failure (ao=null), missing libmpv, app player logic with a recording fake engine,
  goldens (now-playing, empty, dock, settings-player, missing card).
- CI: libmpv in the gate on all OS (`LUCIDRA_REQUIRE_MPV=1`), libmpv in Setup.exe / MSIX / zip and
  Lucidra.app, `--self-test-audio` smokes per installer.
- Measured (Xvfb + lavapipe): start-up unchanged, idle CPU 0, paused CPU ~0, +48.7 MB after the
  first play, binary +1.86 MB (`docs/perf.md`).

## Found
- lofty 0.24 claims MSRV 1.85 but needs 1.89 (`Take::seek`): pinned 0.22.4. rfd 0.18 needs 1.92:
  pinned 0.17.2 (xdg-portal over a dlopen'd libdbus, no GTK).
- Bundling Ubuntu's libmpv in the AppImage: 7.7 → 101 MB (distro FFmpeg with every encoder).
- linuxdeploy leaves an `AppRun` symlink to the binary: writing our AppRun through it destroyed the
  binary — fixed in `build-appimage.sh` (rm first).

## Open
- Owner: ADR 0010 §2 and §8; real-GPU CPU while playing; `MPV_WIN_SHA256`.
