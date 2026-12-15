# VZ — zoom inside a playing video, and Video size

- Status: built, branch `claude/video-zoom` (from `claude/sleepy-cannon-e4uhiu`). Owner decision 2026-12-15.
- Builds on `docs/specs/video-player.md` (AC-VIDEO-4 wheel, AC-VIDEO-11 Esc order) and
  `docs/specs/next-video.md` (the narrow `⋯` menu). Test names carry the criterion: `ac_vz_<n>_…`.

## Criteria

**AC-VZ-1 Zoom mode.** **Z** toggles zoom mode. While on: the wheel zooms about the pointer
(100 %–800 %, steps 100 · 125 · 150 · 200 · 300 · 400 · 600 · 800, each a 240 ms glide on the Viewer's `Glide`: a spring that never crosses its end, so no
bounce; instant under reduced motion and on the CPU renderer); dragging the picture pans, clamped so the picture never leaves an empty gap (on an axis
where the zoomed picture is smaller than the stage it stays centred); a press without a drag is still
the click (pause, double-click full screen). **Z** again or **Esc** leaves zoom mode and returns to
100 %; the wheel is the volume again (Shift+wheel seeks, as before). Esc order: zoom first, then a
menu, the resume card, Up next, fullscreen, then the Player collapses.

**AC-VZ-2 Keys.** **Alt+=** / **Alt+−** one step in / out, **Alt+0** resets the free zoom only, **Alt+arrows**
pan (a tenth of the stage; the picture follows mpv's direction: Alt+← moves it right); all work without zoom
mode. Z and Esc also leave a zoom made with the keys. Alt+← / → are the shell's history keys everywhere else; a
zoomed film takes them. The shortcut sheet has the rows (EN + AR).

**AC-VZ-3 Pill.** While zoomed a glass pill reads "Zoom 150 % · Z to exit" (`p_zoom_pill`), top centre under
the top bar; a plain opacity fade (`Fades::zoom`, `CHROME`), hidden with the chrome.

**AC-VZ-4 How it works.** mpv's own `video-zoom` (log2), `video-pan-x/y` (fractions of the zoomed picture):
no extra decode, the software render path included. The engine is told only when the view changes
(`Video::sync_view`); a glide asks the frame clock only while it moves; idle costs nothing. A new film resets the
zoom (the size preset stays); the floating player's card always shows the plain picture.

**AC-VZ-5 Proof.** Tests in `crates/lucidra-app/src/video/zoom_tests.rs` (Z toggles; the wheel zooms only in
zoom mode; Esc leaves, first; pan clamps; reset on a new film; keys map), `video_view_tests.rs`,
`crates/lucidra-player/tests/video.rs` (real mpv: sizes, zoom and pan on the software render). Goldens
`player-zoom-pill-*` (Daylight, Sapphire, OLED × LTR, RTL) and `player-zoom-pill-hidden-*`.

**AC-VZ-6 Video size.** A "Video size" submenu in the narrow `⋯` menu and in the picture's right-click menu:
**Fit** (default; `panscan` 0) · **Fill (crop)** (`panscan` 1, covers the stage) · **Stretch** (`keepaspect` no)
· **100 %** (`video-unscaled`: one video pixel per screen pixel, no recompute on resize). Keys follow the
Viewer: **0** Fit, **Shift+0** Fill, **1** 100 %. The free zoom applies on top of the size; Alt+0 resets the
zoom only. The choice is kept for the session (across films), not saved. Goldens `player-size-{fit,fill,stretch,actual}-sapphire-ltr`,
`player-size-menu-700-*`, `player-size-more-700-*`, `player-ctx-stage-size-*`.

## How the frame is drawn

The render thread draws the film at its fitted size, never above its own pixels (ADR 0012). With a size other
than Fit, or a zoom, mpv draws at the **stage's size** (`Frames::set_full`), so mpv fills the stage itself and
the surface shows the buffer 1:1; at Fit and 100 % the buffer is the fitted size, exactly as before.

## Differences from the brief and the designs

1. **The wheel is the volume, not a 5 s seek**, outside zoom mode (AC-UXF-5, the code and `docs/specs/next-video.md`
   are newer than the video-player spec's AC-VIDEO-4); Shift+wheel seeks 5 s, Ctrl+Shift 1 s. Zoom mode takes
   the plain wheel only.
2. **Wide layout has no `⋯` button** (the end cluster has every button). Video size is in the right-click menu and
   on keys there; at 800 px or narrower it is in `⋯`. A button in the wide bar is not designed.
3. No design exists for the pill or the menu; both reuse the kit's chrome pieces (the volume note's pill, the Speed
   menu). The owner approves.
4. Goldens draw a still where mpv's frame is: the picture itself is not zoomed in them (the CPU renderer cannot run
   mpv's output); the zoom is proven on real mpv in `lucidra-player/tests/video.rs`.
5. Full-size rendering costs a stage-sized colour conversion per frame while zoomed or in Fill / Stretch / 100 %
   (ponytail in `lucidra-player/src/video_view.rs`: cap at the video's own size times the zoom).

## Out of scope

Pinch and touchpad zoom, double-click to zoom, a saved Video size default (Settings › Player), per-film sizes,
a minimap.
