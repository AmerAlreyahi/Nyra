# Spec SC: song covers in the library

Owner, 2026-12-13: "no audio thumbnail" (on the installed build). Today the Music page's All songs
rows draw an art placeholder for every song (`view/music.rs` `song_row`); only Recently played
shows covers. Songs whose art is a picture in their folder (cover.jpg, folder.jpg, …) have no
cover anywhere.

## Acceptance criteria

- **AC-SC-1 All songs shows covers.** Every All songs row shows the song's cover (40 px, the
  queue's look), through the same library thumbnail pipeline and cache as photos and films
  (`thumbs::load_or_make`, `Kind::Audio`): only the rows on screen and a screen around are asked,
  stale asks cancelled on scroll, a cover that arrives fades in (`THUMB_IN`, as Recently played).
  One source for a song's cover: Recently played, All songs, the song stage, the mini player and
  the queue use the same lookup (do it twice → share it).
- **AC-SC-2 Folder art.** A song without an embedded cover uses a picture in its own folder, in
  this order (case-insensitive): `cover`, `folder`, `front`, `album`, `albumart`, `albumartsmall`,
  then any single image in the folder, with extensions jpg, jpeg, png, webp. Looked up once per
  folder (cached per folder, invalidated when the folder changes), never a deep scan.
- **AC-SC-3 No cover.** Neither: the plain placeholder, no retry storm.
- **AC-SC-4 Perf.** 10k songs: scrolling All songs stays ≤ 16 ms a frame; the folder lookup is
  one directory read per folder; idle CPU 0 % after covers load. Numbers in `docs/perf.md`.
- **AC-SC-5 Hostile.** A huge (50 MP) or damaged cover.jpg, a symlink loop, an unreadable folder, a
  non-UTF-8 or Arabic folder name: no crash, placeholder.
- **AC-SC-6 Proof.** Tests per AC; goldens of All songs with covers (Daylight + Sapphire + OLED,
  LTR + RTL).

## Out of scope

Fetching covers from the internet (network: needs its own switch, off by default, AGENTS rule 4);
album grid view.
