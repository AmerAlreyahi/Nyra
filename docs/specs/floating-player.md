# Feature spec: the floating player (FP)

Source of behaviour: `docs/design/research/2026-12-07-now-playing-behaviour.md` (rev 4, "Decided:
B"), boards `design/canvas/NowPlayingStudy.dc.html` / `now-playing-study.png` (frames 1–10), with
the **owner change of 2026-12-07** below. Related: ADR 0008 (+ amendment, glass), ADR 0010 (mpv),
ADR 0012 (video), `docs/specs/{audio-player,video-player,chrome-and-scale}.md`,
`docs/design/motion.md`.

## Owner change vs the rev 4 board (2026-12-07)

> "The video and audio player maximised preview should be like the image preview — show only the
> content that matters."

The **expanded** player is not a page inside the content card with the sidebar showing (rev 4
frames 4, 5, 7, 8). It takes **the whole window like the photo Viewer**: no sidebar, no app title
bar or search, only the media on the stage (the picture for a film, the large art for a song) with
the floating glass chrome — back (collapse to the pill / card), title, window buttons, the floating
controls card and the floating Up next / Info panel. The chrome auto-hides like the Viewer's (2 s;
the pointer hides over a film). Collapsing returns to the library with the pill or card. Full
screen is the OS full screen of that same view.

## Acceptance criteria

Budgets are PLAN.md §2: idle CPU ~0 %, idle RAM ≤ 80 MB, no UI-thread blocking.

- **AC-FP-1 One media at a time.** Given music plays, when a film is opened, then the music stops
  (it does not resume after the film) and the film is the current item; given a film is open,
  when music is opened, then the film closes with its place saved. "Play next" / "Add to queue"
  keep the queue.
- **AC-FP-2 Pill for a song.** Given a song is current and the library is browsed, then a 420 × 64
  glass pill (art 40, title / artist, previous · play · next, ⌃, ×, progress line) floats at the
  content card's bottom-end corner, 16 px in (RTL: bottom-left); nothing is docked in the card.
  Given nothing is current, then nothing is shown (empty case).
- **AC-FP-3 Picture card for a film.** Given a film is collapsed (Back / ⌄ / Esc on its expanded
  Player), then the same widget shows the live picture (408 × 230, from the one video engine — no
  second engine, no second transport) over the pill's row, and the film keeps playing.
- **AC-FP-4 × stops cleanly.** When × is pressed, then playback stops, the place is saved, the
  widget and the page padding go, and a toast "Stopped “title” at m:ss · Resume" shows for 4 s;
  Resume plays it again from that place. After the toast nothing is shown; the media keys do
  nothing. A restored queue that was stopped stays hidden after a restart.
- **AC-FP-5 Two corners.** When the widget is dragged and let go, then it snaps to the nearer
  bottom corner (top corners are not allowed) and the side is remembered (`[player] corner`). A
  press that moves < 6 px is a click: it expands.
- **AC-FP-6 No covered last row.** While the widget shows, every scrolling page (Timeline, Folders)
  gets bottom padding = widget height + 32 px (96 for the pill, 332 for the card), added below the
  last row (no scroll jump); removed on ×.
- **AC-FP-7 Expanded player.** A film opens expanded over the whole window (owner change); a song
  stays in the pill. Clicking the widget, ⌃ or Ctrl+Shift+P expands; the expanded song view shows
  the art large on the stage with the floating song controls card (volume | shuffle · prev · play ·
  next · repeat | Up next · ⌄ · ×); the film's expanded view is today's Player chrome plus Up next,
  ⌄ and ×. While expanded the widget is hidden (one transport on screen).
- **AC-FP-8 Floating panel.** The Up next / Info panel is a floating glass panel (340 wide, 16 px
  in, the Viewer's info-panel component) on the end side (RTL: left), toggled by the Up next button,
  its × or Esc; closed the first time, then remembered (`[player] panel`). It never narrows the
  page; the controls card stops 16 px before it. The chrome never auto-hides while it is open.
- **AC-FP-9 Keys and Esc order.** Space / K play-pause, J / L −/+ (skip), Ctrl+← / → previous /
  next, Ctrl+Shift+P expand / collapse, F full screen (film), Esc: a menu → the resume card → full
  screen → the panel → collapse. Keys act only while something is current, no text field has the
  focus and no Viewer is open.
- **AC-FP-10 RTL and themes.** Bottom-left in RTL, text right-aligned, ⌃ and × on the outer side;
  transport, progress line and seek bar stay LTR. Light glass in light themes, dark glass in dark
  themes. EN + AR strings.
- **AC-FP-11 Cost.** No timer or redraw while idle (the toast's beat and the chrome's beat only
  while they run). Glass only where something registered lies behind (the expanded views, the
  card's own picture); over the library grid the flat translucent face (the documented fallback).
  Measured: Timeline 100k scroll frame with / without the widget (lavapipe), idle CPU, memory →
  `docs/perf.md`.

Narrow window: below 520 px of content card the pill keeps 420 px and the corner rule; the card
(a film) falls back to the pill row only (to be built, see Next).

## Out of scope (this PR)

1. OS media session (SMTC / MPRIS / Now Playing) — not in the app yet; × will end it when it lands.
2. The OS mini player window (P, flow 02).
3. A film playlist (Up next for films lists the one film; previous / next dimmed).
4. Lyrics, Comments, Related tabs; drag-to-reorder in Up next; "Save as playlist".
5. Glass over the library grid (needs a backdrop capture of iced's own scene; flat face instead).

## Differences from the board (for the owner)

1. Expanded views are full-window (owner change above), not inside the content card.
2. The widget uses the standard chrome corner (`chrome::RADIUS` 22) instead of the board's 14
   (owner rule: one floating widget look).
3. Transport buttons keep 34 px hit targets (the board's 16 px glyphs sit 18 px apart, not 12).
4. Motion (PANEL 200 / 150 ms, MORPH, SETTLE) is instant for now (see Next): the visual-polish
   builder is retuning `motion.rs`; the widget will use its tokens.

## Status (2026-12-07, paused at the lead's request; resumes after 15:00 +03:00)

**Done (builds; `cargo test -p lucidra-app --lib`, `-p lucidra-kit` green; clippy clean on
app / kit / core):**
- kit `float_player` (pill + picture card on `chrome::surface`), gallery sheet + goldens;
  `info_panel::over_media_with` (tabs header) for the panel.
- settings `[player] corner / panel / stopped`.
- app `current.rs` (item, drag + snap, toast, song-chrome clock) with tests AC-FP-4/5/8;
  `State::{current_item, expanded, float_shown, clearance}`; × / Resume / one-media rules;
  key routing (K/J/L, Ctrl+Shift+P, Esc order, Back collapses); video `mini` (collapse / expand,
  Esc collapses instead of closing, `open_at` for Resume).
- view: the floating layer replaces the docked bar in the content card; Timeline / Folders bottom
  padding; the Resume toast.
- updated tests for the new Esc / image-over-film behaviour.

**Next:**
1. The song's full-window stage (`view/player.rs`): art, title, floating song controls card,
   auto-hide; until then a song expands to the Music page's Now playing (`ponytail:` in `app.rs`).
2. The Up next / Info panel on both expanded views (+ Up next, ⌄, × in the film's controls card,
   menu offsets, title room); re-add its strings (removed while unused: the i18n test).
3. App goldens: `shell-dock` → pill over Timeline, video card, expanded views with the panel
   (Daylight + Sapphire, LTR + RTL); remove / update AC-AUDIO-6/7 goldens in `audio-player.md`.
4. Tests per AC with ids for AC-FP-1/2/3/6/7/9/10 (state-level, in `app.rs` / `tests/shell.rs`).
5. Motion with the kit tokens; perf on lavapipe into `docs/perf.md`; `docs/STATUS.md`,
   `docs/NEXT_SESSION.md`, session log; full gate (workspace tests with mpv, MSRV, deny, typos).

**Open questions for the owner:** a restored (not stopped) queue shows the pill paused at start —
OK, or nothing until play? Music route content now that Now playing moves to the expanded stage
(placeholder until the music library)?
