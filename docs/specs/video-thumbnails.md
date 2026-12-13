# Spec VT: video frame thumbnails in the library

Owner, 2026-12-13 (screenshot of the Timeline, red label "No thumbnail yet" on the film tiles).
Closes library-1 out of scope 5 ("Video frame thumbnails (mpv at 10 %): placeholder tile").

## Acceptance criteria

- **AC-VT-1 A frame, not a glyph.** Every video tile in the Timeline, Videos page and Folders
  grid shows a frame of the film, cropped like a photo tile, with the existing `▶ 0:42` pill. The
  frame is taken at 10 % of the duration (or 1 s for films under 10 s); if that frame is nearly
  black (mean luma < 16), try 25 %, then 50 %, then keep the darkest-free best.
- **AC-VT-2 Same cache, same order.** Frames go through the same thumbnail pipeline as photos:
  320 px JPEG in `<cache dir>/thumbs/320/{aa}/{id}`, the same LRU cap and Clear, visible tiles
  first, stale requests cancelled on scroll, a new catalog generation re-checks. A film's
  thumbnail is made once and never again unless the file changes (same quick id rules).
- **AC-VT-3 Off the UI thread, bounded.** Frame grabs run on the thumbnail pool through the
  runtime-loaded libmpv (ADR 0010/0012: no new dependency), headless (no window, no audio, no
  subtitles, hwdec per the Settings switch), one mpv handle per pool thread reused, at most the
  pool's 3 at once, each grab with a timeout (5 s) and a size cap. No libmpv on the machine: the
  placeholder stays, no error, no retries until the next start.
- **AC-VT-4 Hostile films.** 0-byte, truncated, audio-only, a codec mpv can't decode, a 10-hour
  film, 8K, a file deleted mid-grab: no crash, no hang, the placeholder stays, the next tile goes
  on. A film that failed is not retried in the same session.
- **AC-VT-5 Perf.** Measured (release): grab time per film (1080p H.264, 4K HEVC) on lavapipe
  CI and listed for the owner's GPU; scroll frame time unchanged while grabs run (≤ 16 ms); idle
  CPU 0 % once done; RSS while grabbing and after (mpv handles freed when the pool is idle
  30 s). Numbers in `docs/perf.md`.
- **AC-VT-6 Proof.** Tests per AC with generated test films (`scripts/fixtures.sh`, ffmpeg in CI);
  goldens of the Timeline with video frames (Daylight + Sapphire + OLED, LTR + RTL).

## Out of scope

Hover scrubbing previews on tiles; seek-bar thumbnails in the Player (separate item); audio
cover art in the grid (separate item).
