# Spec VT: video frame thumbnails in the library

Status: built on branch `feat/video-thumbnails` (from `claude/sleepy-cannon-e4uhiu`; not pushed). Notes
`docs/sessions/2026-12-13-video-thumbnails.md`, numbers `docs/perf.md` "Video thumbnails".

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

## As built (differences from the text above, and why)

- **Where it lives.** `lucidra-player::mpv::grab` (the engine: handle, grab, idle janitor, in-process),
  `lucidra-player::mpv::grab::child` (the app's side and the helper's side of the process the engine runs in),
  `lucidra-core::helper` (the process plumbing RAW shares), `lucidra-library::frames` (which frame is good: mean
  luma < 16 is "nearly black"; the library may not depend on the player, PLAN.md §3, so it is given a `Source`),
  `lucidra-app::film_frames` (joins them on the pool thread with the tile's ticket). The photo cache, LRU, Clear,
  ordering and cancellation are `thumbs::load_or_make`'s, unchanged.
- **The grab runs in a helper process (ADR 0018, after the review).** libmpv never loads into the app: the bench process
  that stands for it stays at 3 MB after any number of grabs (the in-process design kept +58 to +144 MB), a hung drive or a crashing decoder
  costs one film and a fresh child, and a cancelled grab leaves no frame file. Three children grab at once; the
  engine's handle reuse, positions and 5 s budget are unchanged inside each. Measured cost in `docs/perf.md`.
- **One handle per concurrent grab** (inside each helper): handles are kept in the engine's idle store, taken and
  given back around each grab, freed after 30 s idle; the helper itself exits after 30 s idle.
- **The frame travels as a JPEG** (mpv's `screenshot-to-file`, q85) from mpv to the helper and as a part frame to
  the app, whose `thumb::from_bytes` decodes it DCT-scaled. The scratch files are in a private per-process folder
  (`<cache>/thumbs/320/tmp/p<pid>-<random>/<random>.tmp.jpg`, 0700; mpv follows links, so the names cannot be
  guessed), removed after mpv's answer, with the handle's leftovers swept when it goes idle or is freed; the cache
  trim sweeps only frame files older than a minute and never counts them as thumbnails. ponytail: `screenshot-raw`
  through `mpv_command_node` would skip both the encode and the decode; measured cost is in `docs/perf.md`.
- **Decode threads: 1 per handle** (`vd-lavc-threads=1`): a 4K HEVC grab peaks ~230 MB instead of ~330 MB
  and one grab never takes more than a core (three at once: the pool's bound).
- **Hardware decoding is always off for a grab (owner decision, after the review).** Measured here, the Settings
  default (on) made a one-frame grab 2.75 times slower than software (a failed GPU probe costs ~150-250 ms per
  film), and a thumbnail is one frame. Settings › Hardware decoding applies to playback only; a test reads the
  option back from mpv.
- **No libmpv (or no helper that starts):** the first grab finds out, every later one returns at once, nothing is
  written and nothing is logged; the tile keeps the placeholder until the next start.
- **A failed film** is `Made::None`, kept for the session in the app's own set of failed ids (the LRU's
  `Thumb::None` can be dropped under pressure and used to make the film retry); it is not written to disk, so the
  next start tries it once more. A grab that could not try at all (the child's work is stuck) is not a failure:
  the film is asked again later.
- **Stuck work (ponytail):** the grab's file check runs inside its 5 s deadline and, with handles that will not
  close, counts as stuck only after 3 s; four stuck pieces of work make the child refuse (`Fail::Stuck`, not
  final), and the app kills that child and starts a clean one.
- **Windows file lock.** A grab holds the film open (at most 5 s), which blocks deleting or renaming it there. The
  library has no trash action yet; when "delete to trash" is built it must first cancel the film's pending ticket
  (`Library::pending`, keyed by id) and wait for the grab to let go.
