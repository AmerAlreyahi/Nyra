# Feature spec: the user's media folders; the Music and Videos pages (MF, VM)

- Status: built on `feat/single-instance-media-folders` (not pushed); review and breaker next.
- Source: owner-approved items 2 and 3 (2026-12-12): "find the user's media folders" and "Music and
  Videos pages offer adding folders; Videos shows the library's videos, Music All songs".
- Design: `design/canvas/EmptyStates.dc.html` (the empty state), `Onboarding.dc.html` (the folder
  checklist), `LibraryVideos.dc.html`, `LibraryMusic.dc.html`. Differences below.
- Code: `crates/lucidra-core/src/folders.rs` (detection), `crates/lucidra-library/src/catalog.rs`
  (`Catalog::songs`), `crates/lucidra-app/src/library.rs` (`found`, `Ordered`, `Which::Videos`,
  `MusicTab`, `PlaySong`), `view/found.rs` (checklist + empty state), `view/videos.rs`,
  `view/music.rs`, `view/library.rs` (`dated_grid`).

## Acceptance criteria

- **AC-MF-1 Detection.** The standard folders are Windows' known folders Pictures, Videos, Music
  (`SHGetKnownFolderPath` through `dirs`: a folder redirected to OneDrive is found where it is),
  macOS `~/Pictures`, `~/Movies`, `~/Music`, Linux the XDG user dirs (`user-dirs.dirs`; without the
  file, `~/Pictures`, `~/Videos`, `~/Music`). Offered: only those that exist, are folders and hold
  at least one entry; never the home folder itself (XDG's "unused" value); each path once. Cost:
  a `read_dir` and one entry per folder, no walk, on a thread of its own, once, when the first
  catalog arrives and a page could offer one (no library folder, or no music, or no videos).
- **AC-MF-2 Nothing without the user.** Found folders are only shown. Nothing is added or scanned
  until the user presses "Add these folders" / "Add this folder"; unticked ones are left out; a
  found folder that is (or is inside) a library folder is not offered; an added one is offered no
  more.
- **AC-MF-3 The empty state.** No library folder: the Timeline's empty state
  (`EmptyStates.dc.html`) shows, under its words, the found folders as the Onboarding board's
  checklist (checkbox, folder glyph, name, `~/path`), all ticked; the primary is **Add these
  folders** (one: **Add this folder**; none ticked: **Add folder…**), the quiet one **Add another
  folder…**; then the lock line "Nothing is copied or uploaded; your files stay where they are." and
  the drop hint. Nothing found: the empty state as before (Add folder…, Open a file…). EN + AR,
  RTL mirrored (paths stay left to right), Daylight + Sapphire.
- **AC-VM-1 Videos.** Given the library has videos, the Videos page shows them newest first in the
  Timeline's grid by day (justified or square, the same switch and setting), with day headings,
  the `▶ 0:42` pills, the year rail; a tile opens the Player. Thumbnails as the Timeline's (asked
  for what is on screen, cancelled when it leaves).
- **AC-VM-2 Videos empty.** No video: an empty state ("Add your videos") with Add folder… / Open a
  file…, or the found Videos folder as a one-row checklist and **Add this folder**.
- **AC-VM-3 Music empty.** No song in the library and nothing played: an empty state ("Add your
  music") with Add folder… / Open music, or the found Music folder and **Add this folder**. Songs
  played but none in the library: Recently played as before (AC-MR-1).
- **AC-VM-4 All songs.** Given the library has songs, the Music page shows a switch **Songs |
  Recently played** at the head's end (the board's tabs) and, on Songs, **All songs**: every song,
  by artist, album, track, title (natural order, case ignored; untagged last), each row the queue's
  look: the disc placeholder, title (else the file name) over artist ("Unknown artist"), album,
  length. Virtualised: only the rows on screen and a screen around them are built.
- **AC-VM-5 Play.** A click (Enter / Space) on a song plays it and queues the songs after it in the
  list (at most 500), one media at a time (a film closes, its place saved); a click on a list that
  changed meanwhile (a reload) finds the song by its id.

## Out of scope (deferred)

1. Artists and Albums views (the board's Artists list, artist page, album grid, Popular), Playlists.
2. Covers in All songs (the catalog has no cover key yet; the disc placeholder shows).
3. The Videos board's Continue watching, Recently added and By folder sections, and its
   Movies / Home videos / Clips chips.
4. Item counts and sizes per found folder (the Onboarding board's "12,480 items · 168.4 GB"): they
   need a walk; nothing is walked before the user adds.
5. The Onboarding wizard itself (steps Look and Done).
6. Downloads (the board's fourth row, unticked): not a media folder.

## Differences from the designs

| Where | Design | Built | Why |
|---|---|---|---|
| Empty state checklist | Onboarding's 645 px list, 58 px rows, counts and sizes | 420 px (the empty state's width), 52 px rows, name + path | The empty state's column; counts need a walk (rule 6, perf) |
| Lock line | "Nothing is copied or uploaded. Lucidra indexes your files where they are." | "Nothing is copied or uploaded; your files stay where they are." | Fits one line in the 420 px column (the long one wrapped) |
| Lock glyph | green | `text_sub` | No success colour in the theme tokens |
| Videos page | Continue watching, Recently added, By folder, chips | The Timeline's dated grid of videos | "As far as cheap" (owner); the rest deferred |
| Music page | Artists / Albums / Songs / Playlists tabs, artist page | Songs / Recently played switch, All songs list | Artists and Albums deferred |
| Song rows | Popular rows: number, title, album, length | Queue rows: art placeholder, title over artist, album, length | The page's existing row look (Recently played) |

## AC → tests

| AC | Tests |
|---|---|
| AC-MF-1 | core `folders::tests::ac_mf_1_only_existing_non_empty_folders_are_offered_once_never_home`, `ac_mf_1_a_file_named_like_a_folder_is_not_offered`, `breaker_b7_…` (never `/`, home, its parents, system folders; only home folders ticked), `breaker_b8_…` (an XDG-disabled folder is none), `breaker_b9_…` (a link and its target once) |
| AC-MF-2 | app `library::tests::ac_mf_2_found_folders_are_offered_never_added_until_the_user_adds_the_ticked_ones` |
| AC-MF-3 | golden `library-empty-found-*` (`tests/library.rs::ac_mf_3_empty_with_found_folders`); `library-empty-*` unchanged (nothing found) |
| AC-VM-1 | `library::tests::ac_vm_1_the_videos_page_lists_the_library_videos_newest_first_by_day`; golden `library-videos-*` |
| AC-VM-2 | golden `library-videos-empty-*`; `shell-videos-*`, `shell-fp-pill-page-*`, `shell-fp-narrow-*` (nothing found) |
| AC-VM-3 | golden `library-music-empty-*`; `shell-music-recent-empty-*`, `shell-collapsed-*` (nothing found) |
| AC-VM-4 | library `catalog::tests::ac_vm_4_songs_are_listed_by_artist_album_track_with_their_tags`; golden `library-music-songs-*` |
| AC-VM-5 | `library::tests::ac_vm_5_a_song_plays_from_itself_on_in_list_order_found_again_after_a_reload`; one media at a time: `Open::Music` goes through `open_paths` (`app::tests::ac_fp_1_*`) |
| RTL, themes, EN + AR | every golden in Daylight + Sapphire × LTR + RTL; `i18n::tests::every_language_has_every_string`, `every_string_is_used` |
