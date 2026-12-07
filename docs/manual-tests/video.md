# Manual test: the video player

For the owner, on Windows 11 and Ubuntu (X11 and Wayland; macOS if at hand), on a **real GPU**.
About 25 minutes. Spec: `docs/specs/video-player.md`; engine: ADR 0012. Get the test build from
CI (`app-build` artifacts, `docs/STATUS.md`) and install it as in its `README-run.txt`.

This PR plays through mpv's **software renderer** (ADR 0012 §4–§5): every frame is converted on
the CPU and uploaded once. The GPU zero-copy path is the next PR; this run gives its baseline.

You need: a 1080p H.264 film (an `.mp4` or `.mkv`, ideally > 2 minutes, with two audio tracks and
embedded subtitles if you have one), a 4K HEVC 10-bit clip and a 4K AV1 clip (e.g. the Jellyfin
test files, or `ffmpeg -f lavfi -i testsrc2=s=3840x2160:r=30:d=30 -c:v libx265 -pix_fmt
yuv420p10le hevc10.mkv`), an `.srt` named like the film (`Film.en.srt`) beside it, another in a
`Subs/` folder, a loose `.srt` to drop, a broken file (rename a `.txt` to `broken.mkv`), a song
playing in Lucidra's music player, Task Manager / `htop`, and a stopwatch (or a slow-motion phone
video) for the first frame.

## Open
1. **Windows "Open with"**: install `Lucidra-Setup-x64.exe`. Right-click an `.mkv` / `.mp4` in
   Explorer → Open with → Lucidra is listed; your default video app is unchanged. Pick Lucidra
   with Lucidra closed: the Player covers the window and plays. Note when the first picture
   appears after the window (target ≤ 400 ms). MSIX: the same entry appears.
2. **Ubuntu**: `./lucidra-x86_64.AppImage ~/Videos/Film.mkv` plays it (system `libmpv2`).
3. With a song playing, press **Ctrl+O** and pick the film: the song pauses, the film plays.
   Ctrl+O's first filter reads "Images, music and videos"; a "Videos" filter is there.
4. Drag a film onto the window: it opens in the Player.
5. In a terminal: `lucidra --self-test-video <film>` prints `PERF video_first_frame_ms=…` and the
   frames, and exits 0 at the end (`echo $?` / `$LASTEXITCODE`); a film over 30 s jumps to its
   last 5 s after the first frame, so a 2-hour film finishes in seconds too. On `broken.mkv` or a
   folder it exits 1.
5b. **Hand-over**: while a film plays, drag a song onto the window: the Player closes and the song
   plays (never both). Open the film again and drop a photo on it: the Player closes and the photo
   shows. Open the film, drop the loose `.srt` right away (before the picture shows): it is added
   once the film plays.

## Controls (design `player-controls`)
6. The controls card sits 16 px above the bottom, 24 px in from the sides (at most 1200 wide): the
   scrubber row (elapsed, rail, total) over the transport row (previous / back 10 s / play-pause /
   forward 10 s / next, the title, then volume + slider, CC, audio track, `1×`, picture in
   picture, fullscreen). Previous, next and picture in picture are dimmed (later PRs).
7. Keep the pointer still for 2 s while it plays: the controls, scrims and the pointer fade out.
   Move the pointer: they come back. Pause (Space): they stay. Hover the card: they stay.
8. With the controls shown, subtitles sit above the card; when they hide, subtitles drop back.
9. Keys (the `?` sheet lists them): Space / K play-pause; ← / → 5 s (never mirrored, also in
   Arabic); Shift+← / → 1 s; J / L 10 s; Home / End; `,` / `.` frame back / forward (pauses);
   `[` / `]` speed −/+ 0.25 (0.25–4×), `\` back to 1×; ↑ / ↓ volume; M mute; F fullscreen;
   Esc closes a menu, then leaves fullscreen, then goes back to the library.
10. Click on the rail: it jumps there. Drag the handle: the picture follows (to keyframes) and
    lands exactly where you let go; drag it and let go **outside the window**: the controls still
    hide 2 s later (no stuck drag). The wheel over the rail, and over the picture, seeks 5 s a
    notch (Ctrl: 1 s; a touchpad works too). Hover the rail: a timecode pill follows the pointer
    (no thumbnail yet).
11. Double-click the picture: fullscreen; again: windowed.

## Menus, tracks, subtitles
12. `1×` opens the speed menu upward (0.5× … 2×, the current one checked); pick 1.5×: the readout
    says `1.5×` and playback is faster.
13. **A** (or the audio-track button) lists the film's audio tracks (title or language, `5.1`);
    pick the other: the sound switches at once.
14. **C** (or CC) lists Off, the subtitle tracks, Load file…, then Delay and Size (dimmed: later
    PR). `Film.en.srt` beside the film and the one in `Subs/` are listed without you doing
    anything; other `.srt` files in the folder are not. **V** steps through them and Off. With a
    Blu-ray rip of 20+ subtitle tracks (or 30 copies of `Film.xx.srt`), the menu stops under the
    top bar and scrolls with the wheel; Load file… is reachable.
15. Drop the loose `.srt` on the Player: it is added and shown. Load file… opens the system dialog
    for subtitle files and does the same.

## Resume, errors, settings
16. Play the film past 1 minute **without touching the mouse** (the controls hidden), press Esc
    (back to the library), open **another** film: its own picture shows at once (never the first
    film's last frame), then Esc and open the first film again: the resume card
    "Resume from 1:0x?" shows over the first frame with Resume (accent) and Start over and a thin
    countdown line; after 8 s it resumes by itself. Enter = Resume; Start over plays from 0.
    With Settings › Appearance › Reduce motion on, the card says "Resuming in 8 s" instead of the
    line. Close Lucidra while a film plays and reopen it: the card offers that position too.
17. Watch a short film to the end: the play button shows Replay; open it again: no card.
18. Open `broken.mkv`: the error card "Can't play this video" with Retry and Show details (mpv's
    message); the controls stay, play and the rail are off. Open a good film after it: it plays.
19. Settings › Player › Video › Hardware decoding: Auto (recommended) / Off. Switch it while a
    4K film plays: playback continues (check CPU before / after in step 21).

## Sleep, speed and memory (fill in the table)
20. Let a film play for 10+ minutes with the mouse untouched (screen-off timeout set short, e.g.
    1 minute): the screen stays on and the PC does not sleep. Pause: the normal timeout applies
    again. (Linux: not yet — spec out of scope 10; note what happens.)
21. Note for each clip: the first frame time (stopwatch from the double-click, or step 5's
    `PERF`), CPU % of `lucidra` while playing with the controls hidden, its memory (Task Manager
    "Memory", `htop` RES) before opening any video and while playing, dropped frames you can see
    (stutter), with Hardware decoding Auto and Off.

| OS / GPU / session | Clip | First frame ms | CPU % (Auto / Off) | RAM idle → playing MB | Smooth? | Notes |
|---|---|---|---|---|---|---|
| Win 11 | 1080p H.264 | | | | | |
| Win 11 | 4K HEVC 10-bit | | | | | |
| Win 11 | 4K AV1 | | | | | |
| Ubuntu X11 | 1080p H.264 | | | | | |
| Ubuntu X11 | 4K HEVC 10-bit | | | | | |
| Ubuntu Wayland | 4K AV1 | | | | | |

22. Back in the library after a film (Esc): memory drops back near the idle number within a few
    seconds (the engine is freed), and CPU is 0 %. Open and close a film 20 times (Esc each
    time): memory levels off (Linux: within ~100 MB of the idle number; before the fix it climbed
    by hundreds of MB).
23. `lucidra --tiny-skia <film>` (the CPU renderer): the film shows (about 12 frames a second,
    by design there), the controls work.
24. Rename a song to `song.mkv` and open it: the error card ("no video track (audio only)" under
    Show details), no sound left playing.

Report: the table, and any step that did not do what it says (with a screenshot).
