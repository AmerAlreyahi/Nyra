# VIDEO — the video player (Phase 2 video)

- Status: built, in review (builder, branch `claude/sleepy-cannon-e4uhiu`).
- Plan: PLAN.md §8 Phase 2 (video), §2 budgets, §4.2 threads, §4.3 rendering, §5.3 UX rules, §14.
  Decisions: ADR 0002 (mpv, GPU import, SW fallback), ADR 0010 (runtime-loaded libmpv), **ADR 0012**
  (video engine: mpv's render API on the one runtime-loaded libmpv), ADR 0008 (glass: flat
  fallback here, see differences), ADR 0009 (title bar). Design: kit renders
  `design/screens/player-*` (drawn by `crates/lucidra-design/src/screens/player/{chrome,video}.rs`),
  canvas `design/canvas/Player.dc.html`, `PlayerMenus.dc.html`, `PlayerResume.dc.html`, flow
  `docs/design/flows/02-play-video-pip-back.md`, components `floating_toolbar.md`, `scrubber.md`,
  design spec §9 (media surfaces, auto-hide) and §10.3 (keys).
- Test names carry the criterion: `ac_video_<n>_…` (Rust tests) and `AC-VIDEO-<n>` in comments.

## What the owner gets

Double-click a film in Explorer / Files (or `lucidra film.mkv`, Ctrl+O, a drop on the window):
Lucidra opens the Player full-window, the first frame shows at once, and the floating controls
(scrubber, transport, volume, subtitles, audio track, speed, fullscreen) fade out after 2 s and
come back on a move. Keys from the design's sheet work; subtitles next to the film (or in `Subs/`)
load by themselves; a dropped `.srt` is added; the film resumes where it was left (a card asks);
the screen does not sleep while it plays (Windows, macOS). A file that cannot play shows a friendly
card. Both themes, Arabic (RTL), no network.

## Acceptance criteria

Each criterion: Given / when / then. Numbers are budgets that block the merge (AGENTS.md).

**AC-VIDEO-1 Open.** Given Lucidra is starting or running, when the user opens a video (extensions
`mkv mp4 m4v mov webm avi wmv flv ts m2ts mts mpg mpeg ogv 3gp`) by a command-line argument (also
the OS's "Open with": Inno Setup and MSIX declare the extensions, the `.desktop` file the MIME
types), Ctrl+O (one dialog for images, music and video) or a drop on the window, then the Player
covers the window and plays it. Music that was playing is paused. Images still open in the Viewer
and music in the player (AC-VIEW-1, AC-AUDIO-1). Nothing is read on the UI thread.

**AC-VIDEO-2 First frame, lazily.** Given no video was opened in this run, then no mpv instance,
thread or texture of the video pipeline exists (idle CPU 0, idle RAM unchanged). When a video opens,
the engine is made on a worker thread; the stage is black (no spinner) until the first frame, which
shows **≤ 400 ms** after the open on the reference machine (PLAN §2; measured per codec in
`docs/perf.md`: H.264, HEVC, AV1 1080p, HEVC 10-bit 2160p). Frames are mpv's software render into
two reused buffers, uploaded into one reused texture (ADR 0012 §4): no allocation per frame. A
stale open (another file opened before it loaded) is never shown.

**AC-VIDEO-3 Chrome and auto-hide.** Given a video plays, the top bar (back, window buttons), the
scrims and the controls card (scrubber row 32, transport row 56; width = window − 48, at most 1200;
16 px above the bottom) show. After **2 s** without pointer movement (> 3 px) they hide and the
cursor hides with them; a move brings them back. They never hide while paused or ended, while the
pointer is over the card or the top bar, while a menu, the resume card, the error card or a dialog
is open. While hidden there is no timer (no beat). Subtitles are lifted over the card while it shows
(mpv `sub-pos`). At 760 px wide or narrower the end cluster folds into `⋯` (a menu with the same items).

**AC-VIDEO-4 Play and seek.** Space and K toggle play / pause; the centre button does too, and
shows Replay at the end. ← / → seek −5 / +5 s, Shift+← / → 1 s, J / L 10 s, Home / End the start /
end; the keys are **never mirrored** in RTL (the timeline is LTR). A click on the scrubber seeks
there; a drag seeks while it moves (keyframes) and exactly on release; the wheel over the stage seeks
5 s per notch (Ctrl 1 s). Seeks clamp to [0, duration]. The elapsed / total timecodes follow.

**AC-VIDEO-5 Volume.** ↑ / ↓ change the volume by 5 % (0–100), M mutes, the card's slider and
button do the same; the volume and mute are the player's (Settings › Player, remembered, shared
with music).

**AC-VIDEO-6 Speed.** The `1×` readout opens the speed menu (0.5×, 0.75×, 1×, 1.25×, 1.5×, 2×;
the current one checked); `[` / `]` step −/+0.25 within **0.25–4×**, `\` resets to 1×. The readout
shows the speed (`1.25×`).

**AC-VIDEO-7 Tracks and subtitles.** The audio-track button (A) opens a menu of the file's audio
tracks (title / language, channels; the current one checked); the CC button (C) opens the subtitle
menu (Off, every track, Load file…); V cycles the subtitle tracks (with Off). Given `film.mkv`,
subtitle files named `film.*.srt|ass|ssa|vtt|sub` beside it or in its `Subs/` (or `subs/`) folder
load by themselves (mpv `sub-auto=exact`, `sub-file-paths`), and only those. A subtitle file dropped
on the Player (or picked with Load file…) is added and selected. Menus open upward from their
button, and Esc or a click elsewhere closes them.

**AC-VIDEO-8 Frame step.** `.` / `,` pause and step one frame forward / back.

**AC-VIDEO-9 Resume.** Given a film was left at a position after 30 s and before 95 % of its
length, when it is opened again then the resume card shows over the first frame (paused):
"Resume from 0:41:07?" with **Resume** (Enter, accent) and **Start over** (Quiet), and a 2 px
countdown line; after **8 s** it resumes by itself (reduced motion: the line is static and the
card says "Resuming in 8 s"). A position is saved when the film is left (Back, another open, the
window closes) and dropped once 95 % was reached. At most 100 films are remembered, in
`settings.toml` (no network, no library needed); the oldest goes first.

**AC-VIDEO-10 Errors.** Given libmpv is missing, mpv does not start, or the file cannot be played
(damaged, 0 bytes, no decoder, missing), then the error card shows in the stage ("Can't play this
video", the reason, Show details with mpv's message, **Retry**); the controls stay with play and the
scrubber off; nothing panics, and the other files still open.

**AC-VIDEO-11 Fullscreen, back and sleep.** F, the fullscreen button and a double-click on the
stage toggle fullscreen. Esc closes, in order: an open menu, the resume card (as Resume), fullscreen,
then the Player (back to the library, playback stopped, the position saved). While a video
**plays**, the system does not sleep and the display stays on (Windows `SetThreadExecutionState`,
macOS `IOPMAssertion`); pausing, the end, an error and closing release it.

**AC-VIDEO-12 Hardware decoding setting.** Settings › Player has **Hardware decoding** (on by
default): on = mpv `hwdec=auto-copy-safe`, off = `no` (ADR 0012 §4); it applies to the playing
film at once and is remembered.

**AC-VIDEO-13 Keyboard, RTL, themes, strings.** Every Player key of the design's sheet that this PR
implements is in the `?` sheet; the chrome is dark in both themes (design spec §9.4); every string
is in English and Arabic; the transport cluster and the scrubber are never mirrored, the rest of the
card mirrors. Goldens `player-*` (Daylight + Sapphire, LTR + RTL) match the kit renders.

**AC-VIDEO-14 Smoke and numbers.** `lucidra --self-test-video <file>` plays `<file>` through the
whole video pipeline (engine, software render into the frame buffers) to a null audio output, prints
`PERF video_first_frame_ms=…` and the frames rendered, and exits 0 at its end (1 when it cannot
play); CI runs it on Windows, Ubuntu and macOS with a generated clip (`scripts/test-clip.py`).

## Out of scope (later PRs, in this order)

1. GPU zero-copy import (ADR 0012 §5) and its Settings switch (compatibility mode).
2. Scrubber hover thumbnails (seek previews; the pill with the timecode and chapter shows now).
3. A-B loop (`B`), playlist / folder continuation (`N` / `Shift+N`, "Up next"), the playlist panel.
4. Mini player / picture in picture (`P`), media keys and the OS's now playing (`souvlaki`).
5. Equaliser, crop, aspect, rotate, video zoom, screenshot (`S`, Ctrl+C).
6. Subtitle delay and size (the menu rows show, dimmed), subtitle styling.
7. "Open with system player" on the error card (needs an Open-with chooser per OS: the default
   player may be Lucidra itself).
8. Network streams and `ytdl`; drive disconnect handling beyond the error card.
9. Liquid Glass over the video (ADR 0008; no `lucidra-glass` module yet; flat fallback as the Viewer).
10. Linux sleep inhibit (`org.freedesktop.ScreenSaver.Inhibit` over D-Bus: needs a D-Bus client in
    the tree).
11. Chapter ticks and PgUp / PgDn (chapter list read on load is cheap, but the scrubber's segment
    drawing with many chapters is not measured yet).
12. Remaining time (click on the total), focus ring on the scrubber.

## Dependencies

No new crate. The shader widget and `wgpu` come from iced (`iced::widget::shader`,
`iced::wgpu`, already built for the kit). The macOS sleep assertion links IOKit and
CoreFoundation (system frameworks, no crate). Windows uses `windows-sys` features already in the
tree for `lucidra-platform`. Binary size: `docs/perf.md` "Video player".

## Differences from the designs (and why)

Filled in after the goldens were compared (see "Design comparison" below).

## Test map

Filled in with the build.
