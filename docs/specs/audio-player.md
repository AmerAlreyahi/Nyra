# AUDIO — the audio player (Phase 2, audio part)

- Status: built, in review (builder, branch `claude/sleepy-cannon-e4uhiu`). Owner order: shell → **audio** →
  video → viewer → library.
- Plan: PLAN.md §8 Phase 2 "Audio", §2 budgets, §4.2 threads. Design: ADR 0010 (engine),
  `docs/design/components/{now_playing,scrubber}.md`, kit renders `design/screens/player-now-playing*/`,
  canvas `design/canvas/{NowPlaying,LibraryMusic}.dc.html` (the docked bar).
- Test names carry the criterion: `ac_audio_<n>_…` (Rust tests) and `AC-AUDIO-<n>` in comments.

## What the owner gets

Open a song, several songs or a folder of music; it plays in Lucidra with gapless album playback and
ReplayGain; the Music page shows **Now playing** (art, title, artist · album, progress, transport,
volume) beside **Up next** (the queue); on every other page a compact bar docked at the bottom of
the content card keeps the transport in reach. Volume and the place in the queue survive a restart.

## Acceptance criteria

Each criterion: Given / when / then. Numbers are budgets that block the merge (AGENTS.md).

**AC-AUDIO-1 Open.** Given the app is running, when the user presses Ctrl+O (files) or
Ctrl+Shift+O (a folder) and picks audio, or drops audio files / folders on the window, then the
supported files (mp3, flac, ogg, opus, m4a, aac, alac in m4a, wav, wma, ac3,
eac3, dts, aiff, mka, wv, ape, mpc, tta, tak, caf, amr, mp2, spx, dsf, dff, au; by extension) are added to the
queue in name order (a folder: its files and sub-folders, depth ≤ 8, at most 10 000 files), playback
starts at the first opened file, and the Music page is shown. Non-audio files are ignored; a drop or
pick with no audio changes nothing. The dialog and the folder walk never run on the UI thread.

**AC-AUDIO-2 Queue.** Given a queue, the user can: play a row (click / Enter), *play next*
(Shift+Enter on the row the keyboard is on — Q gives the queue the keyboard — moves it after the
current one), remove a row (Del), move a row up / down (Alt+↑ / Alt+↓), clear the queue (the
queue card's "Clear queue" button). The current
track stays the current track through every edit (removing the current one plays the next). The
queue is a pure state machine in `lucidra-player::queue`, unit-tested per operation.

**AC-AUDIO-3 Transport.** Play / pause (button, Space), previous / next (buttons, Shift+N / N;
previous restarts the track after 3 s played), seek (click / drag on the scrubber; ← / → by the
skip interval, 5 s default), volume (slider; ↑ / ↓ 5 %), mute (button, M), shuffle (button,
Alt+S: a random order of the rest, the current track kept), repeat off → all → one (button, Alt+R).
At the queue's end with repeat off, playback stops at the last track's end and previous is dimmed
at the start.

**AC-AUDIO-4 Gapless and ReplayGain.** With *Gapless playback* on (default), the next track is
preloaded in mpv (`gapless-audio=weak`, `prefetch-playlist=yes`) so an album plays with no gap;
the engine reports the switch as `Advanced`. *ReplayGain* Off / Track / Album (default Album, mpv
`replaygain`, clip protection on) applies from the next track. Both are mpv options, verified by the
engine integration test (two generated clips back to back: `Started`, `Position`, `Advanced`, `Ended`).

**AC-AUDIO-5 Tags and art.** Title, artist, album, track number and length come from the file's
tags via `lofty` (missing title: the file name without extension; missing artist: "Unknown
artist"). Cover art: the embedded front cover (else the first picture), else `cover`, `folder`,
`front` or `album` `.jpg/.jpeg/.png` in the file's folder. Tags and art are read off the UI thread;
art is decoded off the UI thread to the stage size (≤ 480 px) and the row size (40 px) and kept in a
small LRU (32 albums). A file without tags or art still plays and shows the `disc` placeholder.

**AC-AUDIO-6 Now playing (Music page).** *Superseded (owner 2026-12-12): the Music page is
Recently played until the music library exists (`docs/specs/music-recent.md`); Now playing is the
full-window song view (`docs/specs/floating-player.md` AC-FP-7). The text below is history.* The Music page shows the kit's Now playing exactly as
`design/screens/player-now-playing/` inside the shell (the stage card and the 380 px queue card in
place of the content card, sidebar and title bar as everywhere): art 360 (480 when the window is
≥ 1800 × 1000; never more than the stage card's height − 300), title, `artist · album`, scrubber with timecodes, transport, favourite + volume,
queue rows (number or the `audio-lines` glyph, 40 px art, title, artist, length) with the current row
marked, `N songs · M min` at the foot. Below 1100 px of window width the queue folds into the
`list-music` toggle. Nothing queued: the empty state of `design/screens/player-now-playing-empty/`
("Nothing playing", "Open music" + Ctrl O). Goldens: Daylight / Sapphire × LTR / RTL.

**AC-AUDIO-7 Docked bar — superseded (owner decision B, 2026-12-07) by the floating player,
`docs/specs/floating-player.md` AC-FP-2.** Kept for history: while something is queued, every page except Music shows the bar of
`design/canvas/LibraryMusic.dc.html` docked at the bottom of the content card (76 high, 12 px
from the card's sides and bottom, radius 16): art 48, title over `artist · album`, the transport
with a 440 px progress row under it, volume, queue and "Open now playing" (to the Music page).
Goldens: Daylight / Sapphire × LTR / RTL.

**AC-AUDIO-8 Settings and memory.** Settings › Player shows Gapless playback, ReplayGain, Default
volume and Skip interval; each is found by the Settings search (EN + AR words). The volume, the
queue (file paths, ≤ 2 000) and the position in it (track index + seconds) are saved in
`settings.toml` (on pause, track change, quit — never per position tick) and restored at start,
paused: the next start shows the same track at the same place without creating mpv.

**AC-AUDIO-9 Light and lazy (budgets).** mpv is created only on the first play and destroyed after
10 min with nothing playing. Cold start to first frame is unchanged within noise (≤ +5 %) with a
saved queue. While paused or idle there is no timer and no position work (the player adds no
subscription that ticks; the engine thread blocks in `mpv_wait_event(-1)`); while playing, position
reaches the UI when its whole second changes (about once a second, so the m:ss shown is exact) and
only while the Now playing page or the bar is visible and the window has the focus. After `stop`
the engine thread blocks too and the idle drop follows (review B1).
CPU while paused ~0 %. No UI-thread disk, tag, decode or mpv waits.

**AC-AUDIO-10 libmpv missing.** When libmpv cannot be loaded (portable copy without it), the app
starts normally; pressing play shows the kit error card "Can't play audio" with what to do (install
mpv / libmpv, or use the installer) and the loader's message under "Show details". It never panics
or exits. `lucidra --self-test-audio <file>` plays the file with `ao=null` and exits 0 when it
reached its end (CI smoke on every OS and installer).

**AC-AUDIO-11 Unplayable file.** A file mpv cannot play is skipped: its row gets the `alert` glyph
and the next track plays; when every track fails, playback stops on the error card. Arabic and
non-UTF-8-safe paths (Windows wide paths, Linux bytes) open and play.

**AC-AUDIO-12 Arabic.** Every new string exists in English and Arabic; the Now playing view,
the bar and Settings › Player mirror per the component specs (progress and transport never mirror).

## Out of scope (later PRs, in this order)

1. Media keys and OS now-playing (SMTC / MPRIS / MPNowPlayingInfoCenter via `souvlaki`) — next PR.
2. The mini-player window (separate OS window, `mini_player::audio`) — the PR after.
3. Open with / CLI file arguments and single-instance forwarding (needs the instance socket).
4. Saved playlists (`Save as playlist`), favourites storage (the heart is shown, not stored yet).
5. Waveform progress, lyrics, equaliser presets, the Music library (artists / albums / songs).
6. Drag-to-reorder rows with the mouse (keyboard reorder is in).
7. Seek-preview thumbnails (video), chapters, A-B loop, speed (video PR).

## Differences from the designs (and why)

| Design | Here | Why |
|---|---|---|
| Kit render: a Player window with its own "← Now playing" title bar, no sidebar | The shell's title bar and sidebar stay; the two cards replace the content card | The owner's task puts Now playing on the Music route of the one window; canvas `NowPlaying.dc.html` shows it with the sidebar |
| Canvas `NowPlaying`: remaining time under the rail, album in accent + year, header "album · N tracks · M min", "Clear queue" footer, ▶ on the current row | **Matched** (review fidelity round): scrubber `stacked` form (`1:12 … −2:06` under the rail), byline `Artist · Album · Year`, header summary, Clear queue button, drawn ▶ | — |
| Canvas `NowPlaying`: waveform (420 × 40, 84 bars) and the format line (`FLAC 24-bit · 96 kHz · ● Gapless · ReplayGain album −6.2 dB`) | **Matched**: kit `waveform` (peaks from symphonia, lazily for the current + next track), the format line from the tags and Settings › Player | Opus has no symphonia decoder: its waveform stays flat (shortest bars); the format line shows only what is known (no gain tag: no ReplayGain part; gapless off: no Gapless part) |
| Canvas `NowPlaying`: no volume / favourite row, rows without art, 40 px rows, current title bold in `text` | Kit render: volume + favourite row, rows with 40 px art and artist (52 px), current title in `accent` | The kit component (`now_playing.md`, approved in review PR 1) for these; the lead's list did not include them |
| Canvas `NowPlaying`: "Save as playlist" | Not shown | Saved playlists are out of scope (next PRs) |
| Kit render: queue `⋯` menu | Removed | Not in the canvas; play next / remove are keys (Shift+Enter, Del), clear is the footer button |
| Empty state: "Go to Music" | Not shown on the Music page itself (it is already there) | The button would lead to the page it is on |
| Docked bar: "Lyrics" button | Not shown | No lyrics feature (out of scope); a dead button is not allowed (UX rules) |
| Favourite heart | Shown, toggles for the session only | Favourites storage is a library feature (Phase 3) |
| Docked bar: filled ⏮ ⏭, circular ↻, `≡` queue, volume as a plain rail | **Matched**: kit drawn glyphs (`floating_toolbar::Drawn`), `rotate-cw`, `slider::plain` (no knob, `text_sub` fill) | Repeat one keeps `repeat-1` (the state must show; the canvas has no repeat-one glyph) |
| Docked bar progress: 4 px rail | The kit scrubber's thin form (3 px, 6 under the pointer) between `META` (11 px) timecodes | One scrubber look across the app (kit rule) |
| Narrow window (< 1100): queue as a slide-over | The `list-music` toggle swaps the stage card for the queue card | `ponytail:` in `view/player.rs`; the kit slide-over comes with the Player window (video PR) |
| Kit render: art with rounded corners | Goldens show square art | The headless renderer ignores `image::border_radius` (kit note in `mini_player.md`); the GPU renderer rounds it |
| Queue total "48 min" | Same (whole minutes, as the design) | — |

## Test map

| Criterion | Tests |
|---|---|
| AC-AUDIO-1 | `lucidra-player` `tags::tests::ac_audio_1_*`; app `player::tests::ac_audio_1_folders_are_walked_*` |
| AC-AUDIO-2 | `queue::tests::ac_audio_2_*` (add, remove, move, play next, clear); app `ac_audio_2_removing_the_playing_row_*` |
| AC-AUDIO-3 | `queue::tests::ac_audio_3_*` (next/previous, repeat, shuffle); app `ac_audio_3_*` (load + gapless link, restart after 3 s, skip interval); `app::tests::the_shell_keys_map_to_their_messages` |
| AC-AUDIO-4 | `tests/engine.rs` `ac_audio_4_plays_two_tracks_gaplessly_*` (real mpv, `ao=null`) |
| AC-AUDIO-5 | `tests/tags.rs` `ac_audio_5_*` (generated tagged WAV with embedded PNG, folder covers, ffmpeg formats); `lucidra-media` `cover::tests::ac_audio_5_*` |
| AC-AUDIO-6 | (superseded 2026-12-12: the goldens `shell-now-playing-*`, `shell-now-playing-empty-*` went with the page; `docs/specs/music-recent.md`) media `waveform::tests::ac_audio_6_*`; app `ac_audio_6_waveforms_for_current_and_next_only_cancelled_on_change`; tags `ac_audio_6_replaygain_values_parse_and_junk_does_not`, codec names in `tests/tags.rs` |
| AC-AUDIO-7 | superseded by AC-FP-2: goldens `shell-fp-pill-page-*`, `library-fp-pill-*`; kit gallery `float_player` (the `now_playing_dock` sheet stays until the kit part is removed) |
| AC-AUDIO-8 | core `settings::tests::ac_audio_8_*`; app `ac_audio_8_*` (place restored, settings reach the engine); golden `shell-settings-player-*`; settings search entries |
| AC-AUDIO-9 | `tests/engine.rs` `ac_audio_9_no_position_events_while_paused`, `ac_audio_9_after_stop_the_thread_blocks_and_the_idle_drop_comes`; app `ac_audio_9_an_idle_engine_is_dropped_*`, `ac_audio_9_an_idle_timeout_while_playing_is_ignored`, `ac_audio_9_ten_thousand_files_cost_the_ui_thread_little`; kit `only_the_rows_on_screen_are_built`; `docs/perf.md` |
| AC-AUDIO-10 | `tests/missing.rs`; golden `shell-now-playing-missing-*`; CI `--self-test-audio` smokes |
| AC-AUDIO-11 | `tests/engine.rs` `ac_audio_11_*` (incl. broken preloaded next, failures named by entry id), `ac_audio_4_no_spurious_advanced_when_loads_race`; app `ac_audio_11_*` (skip failed rows, repeat all past a failed row); Arabic file names in `tests/engine.rs` and `tests/tags.rs` |
| AC-AUDIO-10 (Windows hang) | `tests/engine.rs` `ac_audio_10_a_relative_path_plays_to_its_end`; CI smoke with a relative path |
| AC-AUDIO-12 | `i18n::tests::every_language_has_every_string`, `every_string_is_used`; RTL goldens |
