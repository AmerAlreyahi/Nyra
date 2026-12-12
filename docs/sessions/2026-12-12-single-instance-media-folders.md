# 2026-12-12 — single instance, media folders, Videos and Music pages (builder)

Branch `feat/single-instance-media-folders` from `claude/sleepy-cannon-e4uhiu` (`ab51ea8`).

## Done

1. **Single instance (owner option A, ADR 0015).** `lucidra-platform::instance`: a lock file
   decides; Unix domain socket / per-user named pipe; message `LUCIDRA1` with folder flags and
   raw path bytes; `OK` from the listener thread; 1.5 s timeout then the normal start (library
   `InUse` fallback). `main.rs` claims before anything else (not for self-tests, `--version`,
   `--help`, or with the library off). The app brings its window up and opens forwarded paths as
   the command line would. No new dependency (std + windows-sys features).
2. **Media folders.** `lucidra-core::folders` (dirs: known folders / XDG user dirs / macOS
   names; exists, non-empty, never home). Detected once on a thread when the first catalog shows
   a page could offer one. The empty states show the Onboarding checklist and add only what is
   ticked on the user's click.
3. **Videos and Music pages.** Videos: the Timeline's dated grid of videos (`Which::Videos`,
   `Ordered`). Music: `Catalog::songs` (title, artist, album, track) in a virtualised All songs
   list, a Songs | Recently played switch; both pages have empty states with Add folder and the
   found folder.

## Measured

Cold start unchanged (169–175 vs 176–177 ms, Xvfb, loaded host); the check 0.05 ms; a forwarded
second launch 9–28 ms; catalog load unchanged after moving the tags to an indexed second query
(they cost +6 % in the main scan). `docs/perf.md`.

## Not done / next

Review + breaker; CI on all OS; macOS Apple "open documents"; Wayland activation tokens; artists
and albums; the Videos board's sections. See the specs' out-of-scope lists.
