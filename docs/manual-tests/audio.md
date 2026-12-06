# Manual test: the audio player

For the owner, on Windows 11 and Ubuntu (and macOS if at hand). About 20 minutes. Spec:
`docs/specs/audio-player.md`; engine: ADR 0010. Get the test build from CI (`app-build` artifacts,
`docs/STATUS.md`) and install it as in its `README-run.txt`.

You need: a folder with a whole album (FLAC or MP3, ideally one with tracks that run into each
other, e.g. a live album), a few files of other formats (OGG/Opus, M4A/AAC, WAV), one file with an
Arabic name, and one broken file (rename a `.txt` to `broken.mp3`).

## Install
A. Windows: install `Lucidra-Setup-x64.exe`. `libmpv-2.dll` is in the install folder
   (`%LOCALAPPDATA%\Programs\Lucidra`). Also unzip the portable zip: it has the DLL too.
   MSIX: install as in `docs/manual-tests/shell.md` C; it plays too.
B. Ubuntu: the AppImage uses the system's libmpv. First run it **without** libmpv
   (`apt list --installed | grep libmpv` shows none): Lucidra starts normally. Open a song: the
   Music page shows the card "Can't play audio" with what to install; "Show details" lists what
   was tried. Install it (`sudo apt install libmpv2`, 22.04: `libmpv1`), press "Try again": it plays
   without restarting Lucidra.
C. macOS: open the dmg, drag Lucidra to Applications; it plays with no Homebrew installed.
D. In a terminal: `lucidra --self-test-audio <a song>` plays it silently and exits 0
   (`echo $?` / `$LASTEXITCODE`).

## Open music
1. Start Lucidra. It starts as fast as before (no player work at start). Go to Music: "Nothing
   playing", "Open music" with Ctrl O.
2. Press **Ctrl+O**, pick three files: they queue in that order, the first plays, the Music page
   shows Now playing (art, title, artist · album, progress, transport, volume) and "Up next".
3. **Ctrl+Shift+O**, pick the album folder: its tracks join the queue in track order
   (2 before 10), sub-folders after; `cover.jpg` / `folder.jpg` or the embedded art shows on the
   stage and on the rows.
4. Drag files and a folder from Explorer / Files onto the window: they queue; the first plays.
5. Files that are not audio are ignored (a `.txt`); images open in the Viewer instead
   (`docs/manual-tests/viewer.md`).

## Play
6. Space plays / pauses; ← / → seek 5 s (Settings › Player › Skip interval 10 s makes it 10);
   click and drag on the progress seek; N / Shift+N (or Ctrl+→ / Ctrl+←) next / previous;
   previous after 3 s restarts the track; M mutes; ↑ / ↓ change the volume; Alt+S shuffles
   (the current track keeps playing); Alt+R cycles repeat off → all → one (the glyph shows `1`).
7. **Gapless**: play the album across a track change where the music runs on: no gap, no click.
   Settings › Player › Gapless playback off: a short gap appears at the next change.
8. **ReplayGain**: with a loud and a quiet album tagged with ReplayGain, Album (default) evens them
   out; Off makes the difference audible; Track evens each song.
8a. **Waveform and format line**: on the Music page the progress is a waveform (a moment after a
    track starts; flat for Opus files); the played part is purple; click and drag on it seek.
    Under the controls: e.g. `FLAC 24-bit · 96 kHz · ● Gapless · ReplayGain album −6.2 dB`
    (Gapless only when on; ReplayGain only when the file has the tag and the setting is not Off).
8b. **The very end of an album**: play the last track of an album (repeat off) and listen to its
    final second: it must play out to silence, not stop short (a cut tail would be ~0.3–0.5 s).
    Also: let a track with a missing next file (delete the next file while the first plays) run
    out — the missing one gets a ⚠ and the one after it plays.
9. Go to Timeline: the **bar docked at the bottom** of the page keeps playing and works (transport,
   progress, volume); its list button and ⤢ go back to Music.

## Queue
10. Press **Q**: a row of the queue gets the keyboard; ↑ / ↓ move it, Enter plays it, Alt+↑ /
    Alt+↓ move the row, Del removes it (the file stays on disk), Shift+Enter makes it play next.
    "Clear queue" at the foot of the queue empties it. Esc leaves the queue. A queue of
    thousands of files scrolls smoothly and the covers of the rows you scroll to appear.
11. Remove the playing row: the next one plays. Clear queue: "Nothing playing".
12. Queue the broken file between two good ones: it is skipped (a ⚠ on its row), the next plays.
    A queue of only broken files ends on the card "Couldn't play the queue".

## Remember
13. Set the volume to 35 %, play the third track to about 1:00, pause, quit, start again: the same
    queue, track and place, paused, volume 35 % (also in Settings › Player › Default volume).
14. Leave it paused for more than 10 minutes, then press Space: it resumes at the same place
    (mpv was closed and is made again).

## Arabic
15. Settings › Appearance › العربية: Now playing mirrors (queue on the left, text right-aligned);
    the progress and the transport keep their left-to-right order; Arabic titles and the Arabic
    file name show correctly; all labels and tooltips are Arabic. Settings › المشغّل shows the four
    audio settings; Settings search finds them (try "ReplayGain", "فواصل", "صوت").

## Resources (if you have time)
16. While paused, Task Manager / System Monitor shows ~0 % CPU for Lucidra. Note its memory before
    the first play and while playing (the cloud numbers are in `docs/perf.md`), and the CPU while
    playing with the Music page visible — that is the number this PR could not measure on a GPU.
