# Feature spec: the Music page is Recently played (MUSIC-RECENT)

- Status: built on `claude/owner-batch-2026-12-12` (not pushed); review and breaker next.
- Source: owner decision 2026-12-12 (`docs/design/owner-decisions-2026-12-07.md`, "Music page:
  Recently played until the music library exists"). Replaces the Music page's Now playing
  (AC-AUDIO-6), which the full-window song view (AC-FP-7) already is. No design board draws this
  page: it uses the content card's page head, a section heading (the Timeline's `PAGE_TITLE`) and
  the queue's row look (52 px rows, 40 px art); differences below.
- Code: `crates/lucidra-app/src/view/music.rs` (the page), `player.rs` (`note_played`,
  `ask_recent_art`), `app.rs` (`Message::PlayRecent`, covers asked while the page shows),
  `lucidra-core` `settings::Player::recent` / `Played`.

## Acceptance criteria

- **AC-MR-1 What is listed.** Given songs were played, when the Music page shows, then it lists the
  last **50** songs played, newest first, one row each (a song played again moves to the top, never
  twice): its cover (40 px; the `disc` placeholder when it has none or it is not decoded yet), its
  title (the tag's, else the file name), its artist ("Unknown artist" when none) and the day it was
  last played at the end ("Today", "Yesterday", the weekday within a week, else the date — the
  Timeline's day words).
- **AC-MR-2 What counts as played.** A song counts when it starts playing (a pick, Next, the gapless
  move to the next one); a song loaded paused (the restored queue at start) counts once it plays;
  pausing and resuming the song on top changes nothing. Tags read later fill its title, artist and
  cover.
- **AC-MR-3 Play.** A click (or Enter / Space on the focused row) plays that song: it is looked for
  off the UI thread (a file that is gone is not queued), queued and played; one media at a time
  (a film closes with its place saved, AC-FP-1). The floating pill shows on the Music page as on
  every page (no transport of its own there).
- **AC-MR-4 Empty.** Given nothing was played and the library has songs, then Recently played
  (the page's switch) shows the empty state: the `music` glyph, "Nothing played yet", "Songs you
  play show here, newest first, until your music library arrives.", **Open music** (Ctrl O).
  With no song in the library either, the page's empty state is "Add your music" (AC-VM-3,
  docs/specs/media-folders.md). Since 2026-12-12 the page also has All songs (AC-VM-4).
- **AC-MR-5 Kept, cheap.** The list is saved in the settings file (`[player] recent`), with the
  queue: that file is read before the first frame anyway, the list is small (≤ 50 rows, ~10 KB at
  most), and it works with the library off — the catalog would need a migration, a reader query
  and the library running. Junk entries in the file are dropped. Covers are decoded off the UI
  thread by the player's cover worker into its LRU (shared with the queue's rows), only while the
  page shows. No timer, no network.
- **AC-MR-6 RTL and themes.** Arabic mirrors the page (covers at the start on the right, the day at
  the end on the left, the scroll bar on the left); every string EN + AR; Daylight and Sapphire.

## Out of scope

1. The clock time of a play (the day only, in UTC like the Timeline's sections; ponytail in
   `music.rs`).
2. Play counts, removing a row, clearing the list, a right-click menu on rows.
3. Non-UTF-8 Linux file names are not remembered (as the queue's; ponytail in `player.rs`).
4. The waveform: no view shows it while the Music page is Recently played (the player still has
   it; ponytail on `ask_waves`).

## Differences from the designs

No board exists for this page; it is kept minimal with existing parts. The rows have no number
column and no "current" mark (the queue's), and the day replaces the length.

## AC → tests

| AC | Tests |
|---|---|
| AC-MR-1 | core `settings::tests::owner_2026_12_12_recently_played_round_trips_newest_first_and_capped`; golden `shell-music-recent-*` (`tests/shell.rs::owner_2026_12_12_music_recently_played`) |
| AC-MR-2 | `player::tests::owner_2026_12_12_songs_that_play_go_on_top_of_recently_played` |
| AC-MR-3 | `app::tests::owner_2026_12_12_recently_played_rows_play_and_the_pill_shows_on_the_music_page` |
| AC-MR-4 | golden `shell-music-recent-empty-*`, `shell-collapsed-*` |
| AC-MR-5 | the core test (junk dropped, round trip); no timer: `app::tests::ac_fp_11_an_idle_pill_needs_no_timer` |
| AC-MR-6 | every golden in Daylight + Sapphire × LTR + RTL; `i18n::tests::every_language_has_every_string` |
