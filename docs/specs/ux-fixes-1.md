# Spec UXF: annoying-behaviour fixes, batch 1

- Owner decision 2026-12-12: "Fix batch 1 and use all your behaviour picks". Research with file:line for
  every item: `docs/research/2026-12-12-ux-annoyances.md`. Owner-reported bug: viewer controls hide while
  being used (clicking the next arrow).
- Out of scope (already in v0.1.0 phases): delete/trash + Undo, saved rotation, slideshow, multi-select,
  keyboard grid navigation, real search, drag-out, media keys, next/previous video in a folder.

## Acceptance criteria

- **AC-UXF-1 Controls never hide while used (viewer, video, song stage).** Chrome stays up while the
  pointer is over ANY chrome region (top bar, side arrows, toolbar, minimap, video card, song controls,
  menus/popovers) — per-region hover, not one shared bool; any click, wheel, drag/pan/scrub, or key
  action restarts the idle timer; never hides while a context menu, popover, dialog or panel is open,
  while keyboard focus is in a chrome control, or while a drag/scrub/pan is active; music and video keep
  chrome while paused/ended/error. The cursor hides only when chrome is hidden and the pointer is over the
  media. Test: repeated Next clicks without moving the mouse for 10 s keep chrome up; idle over the photo
  still hides after the idle time.
- **AC-UXF-2 Hide on purpose.** Single click on a fitted photo toggles the controls; `H` and `Z` hide/show;
  a "Hide controls" entry in the viewer's ⋯/right-click menu; tooltip on it names the key.
- **AC-UXF-3 Viewer keys and mouse.** `Esc` peels menu → info → zen → fullscreen, then returns to the
  grid; mouse Back/Forward = previous/next photo in the viewer (Back still leaves other screens);
  double-click = fullscreen toggle (zoom stays on wheel, ±, menu); `Space` = next photo, `Shift+Space` =
  previous; `F11` = fullscreen; leaving the viewer (any way) leaves fullscreen.
- **AC-UXF-4 Viewer navigation.** Wrap from last to first and back with a small "Back to the first photo"
  note; Settings › Viewer switch "Loop at folder ends" (default on). Zoom resets to Fit on next/previous;
  a "Lock zoom" option keeps the zoom across photos. Returning to the grid scrolls to the photo last
  shown (Timeline and Folders; folders no longer jump to the top).
- **AC-UXF-5 Video.** Single click on the stage = play/pause (the double-click fullscreen still works, a
  click that becomes a double-click must not leave playback toggled); wheel over the video = volume with
  an on-screen volume indicator, `Shift+wheel` = seek; subtitle on/off, preferred subtitle and audio
  language, and speed are remembered (settings), applied on the next video.
- **AC-UXF-6 Music.** Playing a song from a list replaces the queue with that list starting at that song
  (Spotify behaviour); "Play next" / "Add to queue" remain the ways to add; no duplicate 500-song appends.
- **AC-UXF-7 Global.** Tooltips appear after 500 ms (then 60 ms while moving between neighbours); Settings
  search text survives page switches; Show in folder / Copy path errors show the error line, Copy shows a
  "Copied" toast; the top search pill and every permanently-dimmed not-built button (trash, slideshow,
  compare, next/previous video, …) are hidden until their feature exists (`ponytail:` marker at each).
- **AC-UXF-8 Rules.** EN + AR strings, RTL (arrows/Back/Forward and wrap note mirrored where the spec says),
  both themes; goldens updated for changed screens (Daylight + Sapphire, LTR + RTL); no UI-thread work;
  idle CPU ~0 after chrome settles; each behaviour has a test named for its AC that fails without it.
- **AC-UXF-9 Floating chrome: no outer rim; the toolbar is ONE pill.** The viewer's and player's
  floating chrome draws no outer hairline or lit rim (owner 2026-12-12; menus keep theirs). The
  Viewer's toolbar is ONE capsule (`chrome::bar`: 44 px, the same face, height and radius as the
  title pill, arrows, back and window buttons) with thin dividers between its groups, glass visible
  across the whole pill: no inner capsule fills, no darker tray. A group with no button is not
  drawn, nor its divider. _Note (2026-12-13):_ the "tray of four capsules" of `d5e94af` was an
  over-reading, not an owner request; reverted by the owner's correction (see
  `docs/design/owner-decisions-2026-12-07.md`, "Viewer toolbar shape"). The arrows and the back
  button use the same chrome face again (the `round_solid` face is gone). Test:
  `chrome::ac_uxf_9_the_toolbar_is_one_pill_of_one_face`.
