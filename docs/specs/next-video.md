# Spec NV: next video, and Up next looks like option A

Owner decisions 2026-12-15 (rows "Next video", "Video Up next" in `docs/design/owner-decisions-2026-12-07.md`); canvas
https://claude.ai/artifact/RAZqt9yuvoExniSxb6nRbz boards Main (option A) and Sizes.

## Acceptance criteria

- **AC-NV-1 Buttons and keys.** ⏮ ⏭ beside play in the Player's card, hints "Previous video (Shift+N)" / "Next video
  (N)"; N / Shift+N work; disabled at the ends (no repeat). The list is the playing film's folder, in the library's sort
  order (today's Up next source).
- **AC-NV-2 Auto-play.** At the end of a film the next one starts after a 5 s "Up next" card (next film's frame,
  title, "Play now", "Cancel"), bottom-right above the bar; Esc or Cancel stops it; a Settings › Player switch "Play the
  next video automatically" (on by default) turns it off (then the film stops at the end).
- **AC-NV-3 Resume.** Going back to an earlier film uses the existing resume card (AC-VIDEO-9) unchanged.
- **AC-NV-4 Up next looks like A.** Rows: a 16:9 frame thumbnail (the library's video thumbnail), one-line title,
  length · quality ("2:04:28 · 1080p"); the current row highlighted with its watched progress; a click plays it.
- **AC-NV-5 Small windows.** Under 800 px wide the list is a sheet above the bar (not a side panel); the bar moves
  volume, speed and subtitles into ⋯ and keeps play, ⏮ ⏭, seek and time. Player minimum window 480 × 270. (Wide and
  medium placement is already merged: the bar never moves, the panel stops above it.)
- **AC-NV-6 Proof.** Tests per AC; goldens (Daylight, Sapphire, OLED; LTR and RTL; wide, 1000 px, 700 px).
