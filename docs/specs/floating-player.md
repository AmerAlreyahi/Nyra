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

Narrow window (review fix): the widget is 420 wide when the content card has room, else as wide
as the room (never under 104). The pill's row drops parts in this order as it narrows — the art
(< 400), previous / next (< 330), ⌃ and its divider (< 250), the two lines (< 170) — and play and
× always stay; nothing overlaps (`float_player::fit`, goldens `shell-fp-narrow-{700,500,400}-*`).
The card's picture keeps 408 : 230 at the smaller width. Pages that do not scroll (placeholders,
empty states) keep the widget's room below them.

## Out of scope (this PR)

1. OS media session (SMTC / MPRIS / Now Playing) — not in the app yet; × will end it when it lands.
2. The OS mini player window (P, flow 02).
3. A film playlist (Up next for films lists the one film; previous / next dimmed).
4. Lyrics, Comments, Related tabs; drag-to-reorder in Up next; "Save as playlist".
5. Glass over the library grid (needs a backdrop capture of iced's own scene; flat face instead).

## Differences from the board (for the owner)

1. **Expanded views are full-window** (owner change above), not inside the content card; the
   song's view uses the Viewer's stage colour (no accent glow behind the art).
2. The widget uses the standard chrome corner (`chrome::RADIUS` 22) instead of the board's 14
   (owner rule: one floating widget look).
3. Transport buttons keep 34 px hit targets (the board's 16 px glyphs sit 18 px apart, not 12).
4. Motion: the widget and the panel **enter** with the kit's PANEL tokens (200 ms `Soft`,
   4 px rise / shift, **and a fade** since 2026-12-12, ADR 0014); the panel also **fades out**
   (150 ms). ~~The widget leaves at once~~ **Superseded 2027-01-01 (owner): closed, the widget fades
   out whole** (the film's card and the music pill; `FLOAT`, 260 ms, `exit-fades.md` AC-EX-2). Reduced motion and the CPU renderer: no motion. Pill ↔ card size change and
   MORPH / SETTLE are instant.
5. ~~Over the library grid the widget has the flat translucent face~~ **Superseded 2026-12-15 (owner): real glass over a live snapshot, `docs/specs/float-glass.md`.** Old reasoning: a snapshot of
   the grid would have to be taken on every scroll frame (+15 ms/frame on lavapipe,
   `spikes/glass-snapshot/RESULTS.md`), so the owner-approved snapshot glass is used for menus
   only. Glass applies over the film (the Player's surface) as before.
6. The panel is 340 wide (the board) while the Viewer's info panel is 380 (`slide_over::WIDTH`).
7. The film's controls card keeps the Player's transport order (prev · −10 · play · +10 · next ·
   title) and adds **Up next · ⌄ · ×** after full screen; the narrow card adds × after `⋯`.
   The board's "time · chapter" line is the scrubber's own times (chapters: Player out of scope).
8. A film's card byline reads "Media" (no resolution yet: `Videos · 2160p` needs the library's
   video facts in the Player).
9. ~~The Music page keeps today's Now playing; the pill hides there.~~ **Owner 2026-12-12: the
   Music page is Recently played** until the music library exists (`docs/specs/music-recent.md`):
   it has no transport, so the pill (or a film's card) shows there as on every page.
10. A restored queue that × did not stop shows the pill paused at start (**owner 2026-12-12: keep**; `app::tests::owner_2026_12_12_a_restored_unstopped_queue_shows_the_paused_pill_at_start`).
11. The film's card shows at most 24 pictures a second (`video::CARD_FPS`), and a minimised
    window one: every picture costs a redraw of the whole window (review: film card cost).
12. Music positions are asked of the engine while a song plays, focused or not (one message a
    second), so the place saved on close is current (it was not while unfocused).

## AC → tests

| AC | Tests |
|---|---|
| AC-FP-1 | `tests/library.rs` `ac_fp_1_one_media_at_a_time`; `app::tests::breaker3_*` (music closes a film; an image collapses it) |
| AC-FP-2 | goldens `library-fp-pill-*`, `shell-fp-pill-page-*`, kit `float_player-*`; `ac_fp_2_and_4_nothing_shown_then_stop_and_resume` (empty: nothing shown) |
| AC-FP-3 | golden `library-fp-card-*`; `ac_fp_6_pages_get_bottom_padding_while_it_shows` (card / expand); `video::tests::ac_video_11_esc_order…` (Esc collapses, keeps playing) |
| AC-FP-4 | `current::tests::ac_fp_4_the_resume_toast_goes_after_four_seconds`, `ac_fp_2_and_4_…`, golden `library-fp-stopped-*` |
| AC-FP-5 | `current::tests::ac_fp_5_*` (snap, click vs drag), `tests/library.rs` `ac_fp_5_drag_between_the_bottom_corners` |
| AC-FP-6 | `float_player::tests::ac_fp_6_clearance_is_the_height_plus_32`, `ac_fp_6_pages_get_bottom_padding_while_it_shows` |
| AC-FP-7 | goldens `shell-fp-song-*`, `shell-now-playing-missing-*` (the error on the song view); `ac_fp_1_…` (a film opens expanded) |
| AC-FP-8 | goldens `shell-fp-song-panel-*`, `player-fp-film-panel-*`; `current::tests::ac_fp_8_the_song_chrome_hides_like_the_viewers` |
| AC-FP-9 | `tests/shell.rs` `ac_fp_9_song_view_keys_and_esc_order`; `video::tests::ac_video_11_*`, `breaker1_*`, `review_esc_and_enter_*`; `app::tests::the_shell_keys_map_to_their_messages` |
| AC-FP-10 | `float_player::tests::ac_fp_10_the_end_corner_mirrors_in_rtl`; every golden in Daylight + Sapphire × LTR + RTL |
| AC-FP-11 | `app::tests::ac_fp_11_an_idle_pill_needs_no_timer`, `current::tests::ac_fp_11_the_entrance_springs_twelve_px_and_stops`; `tests/float_player_perf.rs` (numbers in `docs/perf.md`) |

Review fixes (`docs/reviews/2026-12-07-floating-player.md`): every finding has a test named
`review_*` after it (map in the review).

## Status (2026-12-07, end of the build)

**Done:** everything in AC-FP-1…11 within the out-of-scope list and the differences above; the
merge of the visual polish; goldens regenerated on the merged tree and looked at.

**Next:** review + breaker; CI on all OS; the owner's manual run on a real GPU (drag, glass over
the film card, idle CPU with the pill, media keys); the OS media session (out of scope 1).

**Open questions for the owner:**
1. ~~A restored (not stopped) queue shows the pill paused at start: keep, or nothing until play?~~
   **Decided 2026-12-12: keep** (shows the paused pill).
2. ~~The Music page after Now playing moved to the full-window view: keep today's page until the
   music library, or a placeholder?~~ **Decided 2026-12-12: Recently played** (`music-recent.md`).
