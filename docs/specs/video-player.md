# VIDEO — the video player (Phase 2 video)

- Status: built; review and breaker findings fixed (`docs/reviews/2026-12-07-video-player.md`),
  branch `claude/sleepy-cannon-e4uhiu`.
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
`mkv mp4 m4v mov webm avi wmv flv ts m2ts mts mpg mpeg ogv 3gp
vob asf divx mxf rm rmvb 3g2 f4v m2v m1v mpe ogm dv mk3d qt tp trp`) by a command-line argument (also
the OS's "Open with": Inno Setup and MSIX declare the extensions, the `.desktop` file the MIME
types), Ctrl+O (one dialog for images, music and video) or a drop on the window, then the Player
covers the window and plays it. Music that was playing is paused. Images still open in the Viewer
and music in the player (AC-VIEW-1, AC-AUDIO-1). The newest open wins: an image or music opened
(or dropped) while the Player shows closes it first (its place saved), so music never plays over a
film and the Viewer never opens behind it. Nothing is read on the UI thread.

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
subtitle files named `film.srt` or `film.*.srt|ass|ssa|vtt|sub|sup|idx` (the name in any case) beside it or in its `Subs/`
(any case) folder load by themselves, and only those: found in mpv's `on_load` hook on the
engine's event thread (regular files; text ones up to 16 MB, picture ones up to 256 MB; sorted by
name, at most 32), so a folder of a thousand never holds the first frame back. A subtitle file
dropped on the Player (or picked with Load file…) is added and selected (dropped while the film
still loads: added once it has). Menus open upward from their button, scroll when they are taller
than the room under the top bar, and Esc or a click elsewhere closes them.

**AC-VIDEO-8 Frame step.** `.` / `,` pause and step one frame forward / back.

**AC-VIDEO-9 Resume.** Given a film was left at a position after 30 s and before 95 % of its
length, when it is opened again then the resume card shows over the first frame (paused):
"Resume from 0:41:07?" with **Resume** (Enter, accent) and **Start over** (Quiet), and a 2 px
countdown line; after **8 s** it resumes by itself (reduced motion: the line is static and the
card says "Resuming in 8 s"). A position is saved when the film is left (Back, another open, the
window closes) and dropped once 95 % was reached. At most 100 films are remembered, in
`settings.toml` (no network, no library needed); the oldest goes first.

**AC-VIDEO-10 Errors.** Given libmpv is missing, mpv does not start, or the file cannot be played
(damaged, 0 bytes, no decoder, missing, no video track, not a regular file — a folder, a pipe or a
device is refused before mpv opens it —, a playlist or EDL file named like a film, which mpv does
not follow: `access-references=no`, no network request), then the error card shows in the stage
("Can't play this video", the reason, Show details with mpv's message, **Retry**); the controls
stay with play and the scrubber off; nothing panics, and the other files still open.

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
play, or `<file>` is not a regular file); a film over 30 s jumps to 5 s before its end after the
first frame, so any length finishes; CI runs it on Windows, Ubuntu and macOS with a generated clip (`scripts/test-clip.py`).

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
9. Liquid Glass over the video (ADR 0008): built since in `docs/specs/chrome-and-scale.md`
   (2026-12-07): the top bar, controls card, menus, resume and error cards are the kit's chrome
   surface; the playing film shows through it frosted.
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

The goldens `crates/lucidra-app/tests/fixtures/player-*` were put next to the kit renders
`design/screens/player-*` and compared element by element (layout, sizes, order, glyphs, words,
both themes, both directions). Layout, spacing, the card, the menus, the resume and error cards and
the shortcut sheet match. Every difference, with its reason (the owner approves them):

1. **No chapter segments on the rail** and no chapter line under the hover pill: chapters are out
   of scope 11 (the list is cheap to read, the segmented rail with many chapters is not measured).
2. **No buffered band**: a local file has no buffered range (the design draws it for slow drives
   and streams).
3. **The subtitle line is mpv's**, drawn into the frame (design spec §9.1); the goldens' still has
   none. The lift over the card is real (`sub-pos`), checked on Xvfb.
4. **Previous, next and picture in picture are dimmed** in place (playlist and mini player are
   later PRs), as the Viewer's later actions (owner decision pending: dimmed or hidden).
5. **Subtitle menu: Delay and Size are dimmed** (out of scope 6).
6. **Scrubber hover**: the timecode pill alone, no seek thumbnail (out of scope 2).
7. **Resume card**: no seek thumbnail (out of scope 2), and the film's name stands where the
   design has "Chapter 4 · …" (chapters, out of scope 11). Reduced motion: that line reads
   "Resuming in 8 s" (flow 02 step 2) and the countdown line is not drawn.
8. **Error card**: one hint for every unplayable file (mpv reports no structured "no decoder"
   cause; its message is under Show details); no "Open with system player" (out of scope 7).
   libmpv missing / mpv not starting have their own hints.
9. **Title**: the file's name without its extension (no metadata title until the library reads
   video tags; the design shows "Episode 3 · The Pass", which the goldens use as the file name).
10. **Shortcut sheet**: only this PR's keys; the rows for chapters (PgUp / PgDn), A-B loop (B),
    picture in picture (P), screenshot (S) and the playlist (N / Shift+N) arrive with them.
11. **Narrow** folds at 760 px or narrower (the design shows 720, the window's minimum); the `⋯`
    menu is not designed: it lists Subtitles (C), Audio track (A), Speed and Fullscreen (F) as
    floating-menu rows that open the real menus.
12. **Track labels**: the track's title, else its language by its own name (English, العربية,
    Français …, the same in both UI languages), else "Track n"; audio adds its channel layout
    (`5.1`). The design's mock translates language names ("الإنجليزية").
13. ~~No Liquid Glass~~ — built since (`docs/specs/chrome-and-scale.md`, 2026-12-07): real glass
    on wgpu, the flat fill on the CPU renderer and with Reduce transparency.
14. **Settings › Player**: the Video group has Hardware decoding only. The canvas's Resume playback
    (Ask / Always / Never), Keep screen awake and the Subtitles group come with later PRs; until
    then the Player always asks and always keeps the screen awake while playing.
15. **No fades**: the chrome hides and shows at once (design spec §9.2: 200 / 150 ms opacity) and
    the subtitle drops back at once (not 200 ms later), as the Viewer.
16. The canvas `Player.dc.html` / `PlayerMenus.dc.html` / `PlayerResume.dc.html` are an earlier
    variant (title in the top bar, play at the start, a "Always resume this series" line); the kit
    renders, drawn with the real kit after them, are followed.
17. **Long menus scroll** (the design draws short lists only): the menu stops 8 px under the top
    bar and scrolls with the kit's one 5 px scroller (`scroll.rs`), on the left in Arabic.
18. **CPU renderer** (`--tiny-skia`, or iced's automatic fallback without a GPU adapter, ADR 0001):
    the shader surface cannot run there, so the newest frame is copied into an image at most every
    80 ms (about 12 frames a second; ponytail until a CPU blit widget draws the buffer without a
    copy). That copy runs on the UI thread (one row copy under the frame lock, the alpha set
    after, the image's bytes reused): an exception to AGENTS.md "nothing on the UI thread but
    layout and drawing", limited to the CPU renderer, which draws the whole window on the CPU
    anyway. The renderer is told from what drew (the surface drawn and no shader pipeline made),
    so a GPU window that has not drawn yet is never taken for it. The design assumes the GPU path.
19. **Error card, no accent action**: the design's accent button is "Open with system player"
    (out of scope 7); Retry stays Quiet as drawn. An audio-only file and a refused file (folder,
    pipe, a `.ts` that is not an MPEG transport stream) use the generic hint with their reason
    under Show details.
20. **The wheel over the stage** seeks 5 s a notch (Ctrl / Cmd: 1 s); up is forward. Touchpad
    scrolls add up to notches every 40 px (the design is silent on touchpads).
21. **A pick that mixes a film with images or music** (Ctrl+O) opens the film alone; the rest is
    left (the Player covers the window; music queued behind it would play over the film).
    Ponytail in `app.rs::open_paths` until the Player has a playlist.
22. **Subtitles that load by themselves are capped**: 32 files (by name), text ones up to 16 MB
    (mpv parses all of a text subtitle before the first frame, ~40 ms per MB). Ponytail: rank by
    the UI language once Settings has subtitle languages.

## Test map

| Criterion | Tests |
|---|---|
| AC-VIDEO-1 | `lucidra-player` `video::tests::ac_video_1_*`; app `video::tests::ac_video_1_*`; `tests/associations.rs` (Inno, MSIX, `.desktop` = `video::EXTENSIONS`); CI `reg query … Lucidra.Video` |
| AC-VIDEO-2 | `video::tests::ac_video_2_*` (fit, two buffers, one wake-up, render wait); `tests/video.rs` `ac_video_2_*` (real mpv: frames, no black first frame, stale open, drop does not block); app `ac_video_2_*`, `view::surface::tests::ac_video_2_*`; `docs/perf.md` |
| AC-VIDEO-3 | app `ac_video_3_*` (idle hide, holds, no beat while hidden, subtitle lift); goldens `player-hidden`, `player-narrow` |
| AC-VIDEO-4 | app `ac_video_4_*` (keys, clamps, never mirrored, keyframe drag + exact release, Replay); `tests/video.rs` `ac_video_4_6_8_*`; golden `player-scrub-hover` |
| AC-VIDEO-5 | app `ac_video_5_*` |
| AC-VIDEO-6 | app `ac_video_6_*`, `view::video::tests::ac_video_6_*`; `tests/video.rs` `ac_video_4_6_8_*` (clamped at 4×); golden `player-speed-menu` |
| AC-VIDEO-7 | `tests/video.rs` `ac_video_7_*` (beside + `Subs/`, not other names; added and selected; off; two audio tracks switch); app `ac_video_7_*`; goldens `player-subtitles-menu`, `player-audio-menu` |
| AC-VIDEO-8 | `tests/video.rs` `ac_video_4_6_8_*` (one frame on); app `ac_video_8_*` |
| AC-VIDEO-9 | `lucidra-core` `settings::tests::ac_video_9_*`; app `ac_video_9_*`; golden `player-resume` |
| AC-VIDEO-10 | `tests/video.rs` `ac_video_10_*`; app `ac_video_10_*`; golden `player-error` |
| AC-VIDEO-11 | app `ac_video_11_*`; `lucidra-platform` `awake::tests::ac_video_11_*` |
| AC-VIDEO-12 | app `ac_video_12_*`; golden `shell-settings-player-*`; settings search entry |
| AC-VIDEO-13 | goldens `player-*` (11 states × Daylight / Sapphire × LTR / RTL); `i18n::tests::*` |
| AC-VIDEO-14 | `main.rs` `self_test_video`, `tests::breaker9_*`; CI smokes (Windows zip + Setup.exe, AppImage, macOS dmg); `docs/perf.md` |
| Review / breaker fixes (2026-12-07) | every finding → fix → test: `docs/reviews/2026-12-07-video-player.md` (`blocker_*`, `breaker<n>_*`, `review_*`) |
