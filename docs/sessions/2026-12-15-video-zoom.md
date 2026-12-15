# 2026-12-15 — Zoom inside a playing video and Video size (VZ)

Branch `claude/video-zoom` (from `claude/sleepy-cannon-e4uhiu`). Spec `docs/specs/video-zoom.md` (AC-VZ-1..6).
The coordinator added AC-VZ-6 (Video size) mid-task: built in the same branch.

## Built

- `lucidra-player`: `video_view.rs` (`VideoSize`, `View`: the size preset, zoom and pan as mpv's
  `panscan` / `keepaspect` / `video-unscaled` / `video-zoom` / `video-pan-x/y`), `VideoEngine::set_view`,
  `Frames::set_full` + `render_size` (render at the stage's size unless Fit at 100 %).
- `lucidra-app/src/video/`: `zoom.rs` (pure math: ladder, picture size per preset, clamp, zoom about the
  pointer, the glide), `zoom_step.rs` (keys, wheel, drag, Esc, `sync_view`), `zoom_tests.rs`; keys in `events.rs`
  / `keys.rs`; the Msgs `StageRelease`, `Frame`, `Size`; Esc first in `open.rs`.
- View: the pill (`Fades::zoom`), `Menu::VideoSize`, a row in `⋯`, the sheet rows; context menu `Action::VideoSize`
  + `Sub::VideoSize`; EN + AR strings; Alt+arrows skip the shell's history while a film is zoomed.

## Decisions to tell the owner

1. The brief says the wheel seeks 5 s; the code (AC-UXF-5) makes the plain wheel the volume and Shift+wheel the seek.
   Kept; zoom mode takes the plain wheel only.
2. The wide Player bar has no `⋯`; Video size is in the right-click menu and the keys there.
3. Z and Esc also leave a zoom made with Alt+=; the pill then shows without zoom mode.
4. Steps are a ladder (100, 125, 150, 200, 300, 400, 600, 800 %), so "Zoom 150 %" is a real step.

## Verified

- Unit tests `ac_vz_*` (app and player), the full gate (see the PR), goldens (32 new, 20 regenerated: context menu,
  `⋯`, shortcut sheet).
- Real mpv geometry on the software render: `ac_vz_6_the_sizes_zoom_and_pan_take_effect_on_the_software_render`
  runs where libmpv loads (CI Linux, `LUCIDRA_REQUIRE_MPV=1`); not run on the dev machine (no libmpv).
- Idle cost: the engine gets `set_view` only when the view changes (test `ac_vz_4_new_film_resets_zoom_and_the_card_is_plain`);
  the frame clock runs only during a glide (`ac_vz_4_the_glide_asks_for_frames_only_while_it_moves`).

## Open

- A Windows / macOS manual check of Alt+= on a Mac keyboard (Option changes the characters; the physical key is the fallback).
- Per-frame cost at full-size rendering (4K stage): to measure on the owner's machine.
