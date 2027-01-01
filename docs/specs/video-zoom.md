# VZ — zoom inside a playing video, and Video size

- Status: built, branch `claude/video-zoom` (from `claude/sleepy-cannon-e4uhiu`). Owner decision 2026-12-15.
- Builds on `docs/specs/video-player.md` (AC-VIDEO-4 wheel, AC-VIDEO-11 Esc order) and
  `docs/specs/next-video.md` (the narrow `⋯` menu). Test names carry the criterion: `ac_vz_<n>_…`.

## Criteria

**AC-VZ-1 Ctrl + wheel.** (2026-12-15, replaces Z zoom mode: the owner held Z, key repeat toggled the mode on and off,
and the wheel fell through to the volume; there is no zoom mode now, no Z key, no hold tool.) **Ctrl + wheel** over the
picture zooms in and out about the pointer, any time, no mode: ×1.1 a notch (a touchpad's pixels proportionally),
fit (100 %) to 800 %; zooming out stops at fit, where the pan is gone too. The glide is the Viewer's `Glide` (a spring that
never crosses its end, no bounce; instant under reduced motion and on the CPU renderer). Zoomed, dragging the picture pans,
clamped so it never leaves an empty gap (an axis where the zoomed picture is smaller than the stage stays centred); a press
without a drag is still the click (pause). A double click on a zoomed picture goes back to fit (unzoomed it is still full
screen); **Alt+0** and **Esc** also go back to fit. Esc order: zoom first, then a menu, the resume card, Up next, fullscreen,
then the Player collapses. Only while the Player covers the window.

**AC-VZ-2 Keys.** **Alt+=** / **Alt+−** one step in / out (the Viewer's ladder), **Alt+0** resets the free zoom only,
**Alt+arrows** pan (a tenth of the stage; the picture follows mpv's direction: Alt+← moves it right). Keyboard access
(PLAN §14). Alt+← / → are the shell's history keys everywhere else; a zoomed film takes them. The Player's `?` sheet and
Settings › Shortcuts have the row "Zoom the picture (drag pans)", Ctrl + Wheel (EN + AR).

**AC-VZ-3 Pill.** While zoomed a glass pill reads "Zoom 150 %" (`p_zoom_pill`), top centre under the top bar; a plain
opacity fade (`Fades::zoom`, `CHROME`), hidden with the chrome. **One toast at a time:** the volume note and the zoom pill
share that place, and the newer replaces the older (zooming clears the volume note; a volume change hides the pill while
its note shows), so two never overlap.

### The wheel in the Player, before → after

| Modifier | Before | After |
|---|---|---|
| plain | volume ±5 a notch | volume ±5 a notch (unchanged) |
| Shift | seek 5 s a notch | seek 5 s a notch (unchanged) |
| Ctrl | volume (Ctrl was ignored; the doc comment in `video.rs` said "Ctrl 1 s", which only held with Shift) | **zoom** about the pointer, ×1.1 a notch |
| Ctrl + Shift | seek 1 s a notch | seek 1 s a notch (unchanged: it already was the fine seek, nothing to move) |
| Alt | volume (Alt was ignored) | volume (unchanged; Alt is the keyboard zoom's key, not a wheel one) |
| (the Z key) | toggled zoom mode (the wheel then zoomed) | removed |

Nothing else reacts to the wheel over a film: the scrubber, the volume slider and long menus take their own wheel first
(`Status::Captured`); the Viewer and the grids are other screens (the grid's Ctrl + wheel, the cover size, stays).

A film flagged as turned (an iPhone's portrait one): mpv draws it as stored and the surface turns it, so the zoom's
picture is the display size (width and height swapped) and the pan is turned back into the stored axes before it goes to mpv
(`zoom::view`, test `ac_vz_4_zoom_pan_follows_a_turned_film`).

**AC-VZ-4 How it works.** mpv's own `video-zoom` (log2), `video-pan-x/y` (fractions of the zoomed picture):
no extra decode, the software render path included. The engine is told only when the view changes
(`Video::sync_view`); a glide asks the frame clock only while it moves; idle costs nothing. A new film resets the
zoom (the size preset stays); the floating player's card always shows the plain picture.

**AC-VZ-5 Proof.** Tests in `crates/lucidra-app/src/video/zoom_tests.rs` (Ctrl + wheel zooms, the plain wheel is the volume,
Ctrl+Shift seeks; held Z does nothing; wheel-down stops at fit; double click resets; toasts never stack; Esc leaves, first;
pan clamps; reset on a new film; keys map; the turned film), `video_view_tests.rs`,
`crates/lucidra-player/tests/video.rs` (real mpv: sizes, zoom and pan on the software render). Goldens
`player-zoom-pill-*` (Daylight, Sapphire, OLED × LTR, RTL) and `player-zoom-pill-hidden-*`.

**AC-VZ-6 Video size.** A "Video size" submenu in the narrow `⋯` menu and in the picture's right-click menu:
**Fit** (default; `panscan` 0) · **Fill (crop)** (`panscan` 1, covers the stage) · **Stretch** (`keepaspect` no)
· **100 %** (`video-unscaled`: one video pixel per screen pixel, no recompute on resize). Keys follow the
Viewer: **0** Fit, **Shift+0** Fill, **1** 100 %. The free zoom applies on top of the size; Alt+0 resets the
zoom only. The choice is kept for the session (across films), not saved. Goldens `player-size-{fit,fill,stretch,actual}-sapphire-ltr`,
`player-size-menu-700-*`, `player-size-more-700-*`, `player-ctx-stage-size-*`.

**AC-VZ-7 A new size glides.** (2027-01-01, owner: "why changing video size happens directly without smooth
animations?") From the menu or a key, the picture goes from the size it has on screen to the new one over
`VIDEO_SIZE` (320 ms, `Ease`), from any size to any other, also when the choice changes half way. Its width and its
height glide each by themselves, so Stretch grows one side only. No gap opens that neither end has, no frame is black, and
the free zoom keeps its place. Paused, the picture glides too. Reduced motion and the CPU renderer: at once. The Shape
choices (16:9, 4:3, 21:9) still change at once.
Proof: `ac_vz_7_*` in `zoom_tests.rs`, and in `lucidra-player/tests/video.rs` on real mpv.

## How the frame is drawn

The render thread draws the film at its fitted size, never above its own pixels (ADR 0012). With a size other
than Fit, or a zoom, mpv draws at the **stage's size** (`Frames::set_full`), so mpv fills the stage itself and
the surface shows the buffer 1:1; at Fit and 100 % the buffer is the fitted size, exactly as before.
While a size glides, mpv draws the stretched picture (`keepaspect` no) at the stage's size with a scale for each axis;
at the end it goes back to its own preset, and the last picture stays until the new one is drawn.

## Differences from the brief and the designs

1. **The wheel is the volume, not a 5 s seek** (AC-UXF-5, the code and `docs/specs/next-video.md`
   are newer than the video-player spec's AC-VIDEO-4); Shift+wheel seeks 5 s, Ctrl+Shift 1 s, Ctrl zooms.
2. **Wide layout has no `⋯` button** (the end cluster has every button). Video size is in the right-click menu and
   on keys there; at 800 px or narrower it is in `⋯`. A button in the wide bar is not designed.
3. No design exists for the pill or the menu; both reuse the kit's chrome pieces (the volume note's pill, the Speed
   menu). The owner approves.
4. Goldens draw a still where mpv's frame is: the picture itself is not zoomed in them (the CPU renderer cannot run
   mpv's output); the zoom is proven on real mpv in `lucidra-player/tests/video.rs`.
5. Full-size rendering costs a stage-sized colour conversion per frame while zoomed or in Fill / Stretch / 100 %
   (ponytail in `lucidra-player/src/video_view.rs`: cap at the video's own size times the zoom).

## Out of scope

Pinch zoom, double-click to zoom in, a saved Video size default (Settings › Player), per-film sizes,
a minimap.
