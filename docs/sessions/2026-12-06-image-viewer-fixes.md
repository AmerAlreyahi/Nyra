# 2026-12-06 — image viewer: review and breaker fixes (builder)

Branch `claude/image-viewer` (worktree). Input: the reviewer's and breaker's reports on
the eight commits up to `5482b5f`, summarised with each fix and its test in `docs/reviews/2026-12-06-image-viewer.md`.

## Done
- Merged `claude/sleepy-cannon-e4uhiu` (c668261: audio review fixes, waveform, format line) with a
  merge commit; conflicts in `app.rs` (Escape, Opened, events: the Viewer's escape and drop routing
  kept next to main's scale / focus messages), i18n, `lucidra-media` (image + symphonia), CI smoke,
  CHANGELOG, STATUS.
- `lucidra-media::image`: bounded reads (regular files, ≤ 512 MB, stat → open → handle check); a
  shared 1.5 GiB decode budget (`image::budget`, reservations from the header, no hold-and-wait);
  SVG markup scan (depth 256, entities with markup refused, `<svg:text>`), gzip refused, `data:`
  rasters only, sizes clamped; JXL refused above the budget at 32 B/px; libjpeg-turbo scan limit
  and warnings kept as pixels; EXIF thumbnails checked before decoding; halving that never goes
  below MAX_SIDE (row-streaming area average for the last step); an RGBA copy past 1 GiB refused;
  `full_long_side`; in-place mirror; pool ≤ 6 threads, 8 MiB stacks.
- App: the error card over a preview (zoom dimmed, no retry), errors forgotten on leaving, empty
  slots evicted, results of a cancelled slot dropped, the full level given back for the kept
  screen level, no full decode that equals the screen level, `Error::Empty` words (EN + AR), dead
  details state removed, the edge button 16 px clear of the floating panel (goldens `viewer-info-*`).
- CLI: absolute paths, `--`, the first of several paths opens (ponytail).
- Licences (`LICENSES/libjpeg-turbo.txt`, IJG sentence in the README), Inno
  `ChangesAssociations=yes`, CI pins (setup-nasm by SHA, Pillow 12.1.1), AVIF comment.
- Docs: spec (limits, out of scope 11–12, differences), manual test 7b (real-GPU burst), perf
  before → after, STATUS, NEXT_SESSION.

## Found
- `image::imageops::resize` keeps an f32 copy of the whole picture: the first version of the
  MAX_SIDE step aborted on a 16000² PNG under a 3 GB cap. Replaced by a row-streaming area average.
- usvg's default `ImageHrefResolver` reads any path; data-URL SVGs inside SVGs go through
  `Tree::from_data` with no depth check of ours, so nested SVG images are not drawn (ponytail).
- Proving the "fails without the fix" tests on the old decode code once ran the `/dev/zero` test
  without a memory cap: the old code read it until the kernel OOM-killed a process in the shared
  container. Later bomb runs were all under `prlimit --as`.
- `image`'s JPEG decoder copies its input into a `Vec`: a non-turbo JPEG costs its file size twice
  (bounded by the 512 MB cap and the budget).

## Next
- Push; CI on all OS; the owner's manual run incl. step 7b.
- Later PRs: folder watching, multi-path open, HEIC / AVIF bundling (spec out of scope).
