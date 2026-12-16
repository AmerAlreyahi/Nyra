# 2026-12-07 — floating player (builder)

Branch `claude/floating-player` from `claude/sleepy-cannon-e4uhiu` (`65f9604`), merged with
`2371417` (visual polish, library fixes). Not pushed.

- Spec first: `docs/specs/floating-player.md` (AC-FP-1…11, out of scope, differences, AC → tests).
- Owner change mid-build: the expanded player takes the whole window like the photo Viewer (no
  sidebar / title bar), chrome auto-hides like the Viewer's; full screen is the OS's of that view.
- Built: kit `float_player` (pill + picture card on `chrome::surface`); app `current.rs` (current
  item, drag + snap, toast, song chrome clock, PANEL entrances), `view/current.rs` (layer, panel),
  `view/song.rs` (song's full-window view); video `mini` (collapse / expand), `open_at` (Resume);
  key routing (K / J / L, Ctrl+Shift+P, Esc order, Back collapses); grid padding; the docked bar
  and its goldens removed; Player controls card + Up next · ⌄ · ×.
- Measured (lavapipe): Timeline 100k frame +1.9 ms with the pill (12.6 → 14.4 ms p50), CPU side
  +0.15 ms; idle 0 ticks, RSS unchanged (`docs/perf.md`).
- Disk: the shared disk filled during the build (the main checkout's target was 41 GB); the lead
  cleared it; this worktree builds without debug info and deletes its target at the end.
- Open for the owner: restored paused queue shows the pill; the Music page; OS media session.
