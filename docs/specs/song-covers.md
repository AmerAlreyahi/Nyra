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

## Built (branch `feat/song-covers`)

**One lookup** (`lucidra-app/src/covers.rs`): `of_track` (queue, mini player, pill), `stage_of` (the song stage),
`of_recent` (Recently played), `of_song` (All songs) and one `Cover::tile` (the queue's 40 px tile with the
`THUMB_IN` fade), so a cover is found and drawn one way everywhere. The decoded art for tracks and Recently played
stays the player's (its keyed cache, one cover per album folder); All songs uses the library's thumbnails (below).

**Folder art** (`lucidra-core/src/folder_art.rs`, used by the player's tag reader and by the thumbnail generator):
one `read_dir` per folder, first of `cover`, `folder`, `front`, `album`, `albumart`, `albumartsmall` (any case) with
jpg / jpeg / png / webp; else the folder's one image (two unnamed images: none, no guess); at most 20,000 entries
looked at; a folder is not a cover; remembered per folder (`FolderArt`, one `OnceLock` per folder so two threads
share one listing), asked again when the folder's modified time changes, 8,192 folders at most before it is emptied.
`lucidra_player::tags::folder_cover` is the same rule without the memory.

**Pipeline** (`lucidra-library/src/thumbs.rs`, `probe::folder_cover`): `Kind::Audio` thumbnail = embedded
picture, else the folder's, decoded through `thumb::from_bytes` (JPEG, PNG or WebP; a cover with a side over 4096 px
is refused by its header: no 50 MP decode) into the same 320 px cache as photos. Neither: `Made::None`, final for the
session (no retry), nothing written. The folder picture is opened non-blocking, must be a regular file and at most
24 MB (a link loop, a folder named `cover.jpg`, a FIFO: placeholder).

**All songs** (`library/songs.rs`, `Library::want_songs`, `Library::ask` shared with the grids' `want`): the rows built
and the rows on screen come from one `window()` the view and the asks share; the asked covers are pinned, stale asks
are cancelled on scroll (and when the page is left), the worker shrinks the 320 px picture to an 80 px square
(`cover::row_from_thumb`; texture 25 KB, not 400 KB) and sends it as its own `Inbox::Row`, kept in `Library::rows`
with its own pending map: the 320 px thumbnail stays the file's one picture for the Folders grid (review: the 80 px
picture had been stored as the file's thumbnail and drawn stretched in Folders; tested in both orders). A cover made
now fades in (`THUMB_IN`), one read back from the cache does not. The list asks by the window's height, so a resize
asks the rows it now shows.

**One cover-bytes reader** (`lucidra-core/src/cover_bytes.rs`: `embedded`, `file`, `open`): non-blocking open, regular
files only, 24 MB cap, used by the library's thumbnails and the player's cover decode (a FIFO named `cover.jpg` or
like a song no longer blocks the player; `lucidra-player/tests/tags.rs::ac_sc_5_a_fifo_*`). An embedded picture that
cannot be used (over 4096 px, a GIF, damaged) falls back to the folder's picture in the library's thumbnails
(`song_covers.rs::ac_sc_2_an_unusable_*`); the player's art choice (embedded when the tag has a picture) is unchanged.

### AC to tests

| AC | Tests |
|---|---|
| AC-SC-1 | `library/songs_tests.rs` (`window`, only rows on screen asked, stale cancelled, arrival as an 80 px texture that fades in); `lucidra-library/tests/song_covers.rs::ac_sc_1_*`; `lucidra-media/tests/song_cover_row.rs::ac_sc_1_*` |
| AC-SC-2 | `lucidra-core/src/folder_art_tests.rs::ac_sc_2_*`; `song_covers.rs::ac_sc_2_*`; `song_cover_row.rs::ac_sc_2_*` (WebP) |
| AC-SC-3 | `folder_art_tests.rs::ac_sc_3_*`; `song_covers.rs::ac_sc_3_*`; `songs_tests.rs` (none is final) |
| AC-SC-4 | `folder_art_tests.rs::ac_sc_4_*`, `song_covers.rs::ac_sc_4_*` (300 songs, 1 read); measurements `tests/song_covers_perf.rs` (app, frame) and `lucidra-library/tests/song_covers_perf.rs` (500 folders: 500 reads), numbers in `docs/perf.md` "Song covers" |
| AC-SC-5 | `folder_art_tests.rs::ac_sc_5_*` (Arabic folder, non-UTF-8 name, symlink loop, unreadable folder, 30,000-file folder); `song_covers.rs::ac_sc_5_*` (damaged, 50 MP header, folder named cover.jpg, link loop); `song_cover_row.rs::ac_sc_5_*` |
| AC-SC-6 | goldens `tests/fixtures/library-music-songs-covers-{daylight,sapphire,oled}-{ltr,rtl}@1x.png` (6; two songs have no cover, so the plain tile shows beside the pictures) |

### Differences and notes

1. "Any single image in the folder" is read as: the folder's only image. Two or more unnamed images are
   ambiguous (a back scan, a booklet page): no cover rather than a wrong one.
2. A song's thumbnail is per song (cached under the song's id), so the 12 songs of one album each decode the
   album's `cover.jpg` once when first shown; the folder listing is shared (one read), not the decode.
   ponytail: key the cached thumbnail by the cover file when an album-level key exists.
3. The row texture is a fixed 80 px (2x of the 40 pt art; `songs::ROW_PX`). ponytail: take the window's scale.
4. A replaced `cover.jpg` shows its old picture until the thumbnail cache is cleared (the cached thumbnail is
   trusted by the song's id; a `ponytail:` in `thumbs.rs` names the upgrade: compare the folder art's modified time).
5. The queue, mini player and stage still draw the player's decoded art by its key (one cover per album
   folder, decoded at the right size for the stage); only their lookup is shared with All songs, not the cache.
   Merging the two caches is a follow-up once the player's queue is library-backed.
6. The embedded-cover size limit now applies to library thumbnails too (a side over 4096 px gets the
   placeholder, as the player's cover decode already did).
