# LIB-1 — the library, first slice (Phase 3)

- Status: built on branch `claude/sleepy-cannon-e4uhiu` (not pushed); review and breaker next.
- Plan: PLAN.md §8 Phase 3, §2 budgets, §4.2 threads, §6 data model and caches, §14. Decisions:
  **ADR 0013** (library storage, identity, walker, thumbnail cache, threads), ADR 0003 (sidebar,
  Sources in Settings), ADR 0007 (Settings layout), ADR 0009 (title bar), ADR 0011 (decode
  pipeline, reused for thumbnails). Spike C (`spikes/grid/RESULTS.md`): layout math reused.
  Design: canvas `design/canvas/LibraryTimeline.dc.html`, `LibraryTimelineRTL.dc.html`,
  `LibraryFolders.dc.html`, `EmptyStates.dc.html`, `SettingsModal-Library.dc.html`
  (`SettingsModal-Sources.dc.html` and `Onboarding.dc.html`: see differences). No kit renders exist
  for these screens; the goldens were compared with the canvas boards.
- Test names carry the criterion: `ac_lib_<n>_…` (Rust tests) and `AC-LIB-<n>` in comments.

## What the owner gets

Settings › Library › **Add folder…** (or the Timeline's empty state, or a folder dropped on the
window): Lucidra indexes the photos, videos and music already in that folder — nothing is copied,
moved or uploaded. The title bar says `Indexing 1 of 1 folders · 84 %` while it works. Timeline
shows every photo and video newest first in day sections, in a justified (or square) grid that
scrolls 100,000 items, with a year rail to jump; Folders shows the tree as it is on disk.
Thumbnails appear on screen first, then the rest in the background, and are cached on disk. A tile
opens the Viewer (photos, in Timeline order), the Player (videos) or the music player (audio).
A folder on a drive that is unplugged keeps its entries, dimmed. The next start rescans only what
changed. Both themes, Arabic (RTL), no network.

## Acceptance criteria

Each criterion: Given / when / then. Numbers are budgets that block the merge (AGENTS.md).

**AC-LIB-1 Roots.** Given Settings › Library, when the user presses **+ Add folder…** (the system's
folder dialog), presses **Add folder…** on the empty Timeline, or drops a folder on the window,
then the folder becomes a library root (stored absolute, canonical), its row appears under
LIBRARY FOLDERS (name, path, a status line: `Indexing · 84 % · 2,914 of 3,470 items`, `12,480
items · up to date`, `Offline · drive not connected · 3,206 items kept`) and it is scanned. No
file is copied, moved or changed, ever. **Rescan** scans that root again; **Remove** takes its
entries out of the catalog (its files stay). Refused, with a line saying why (the row's section
shows it; nothing else changes): the same folder again, a folder inside a root or holding one, a
file, a path that is not there. Removing a root while it is scanned stops its scan first.

**AC-LIB-2 Catalog.** Given the app starts, then the catalog (`<data dir>/library.db`; Linux
`$XDG_DATA_HOME/lucidra`, Windows `%LOCALAPPDATA%\lucidra`, macOS `~/Library/Application
Support/lucidra`) opens **off the UI thread**: SQLite (rusqlite, bundled), WAL, `foreign_keys=ON`,
`synchronous=NORMAL`, migrations numbered in `user_version` (PLAN §6.2 tables this slice needs:
`roots`, `assets` with every §6.2 column, `asset_paths`, `change_log`, `meta`), a `quick_check` on
every open. A catalog that fails the check (or that SQLite says is not a database) is moved aside
with its `-wal` / `-shm` (`library.db.corrupt-<ms>`, never deleted) and a new one made (a rescan
fills it); any other open error (another program's lock, a full disk, a read-only folder) is shown
and the file left alone; one made by a newer Lucidra is refused (the library is off, the rest of
the app works). One Lucidra at a time writes a catalog (`library.lock`): a second one shows "The
library is open in another Lucidra window" and leaves it alone. Root ids are never reused
(AUTOINCREMENT, migration 2). A scan whose writes failed (after retries on a busy catalog) removes
nothing. Every mutation (root added / removed / scanned, asset inserted / deleted, path
upserted / deleted) writes a `change_log` row (entity, id, op, payload, ts, device id) in the same
transaction. **A forced kill during indexing leaves a database that passes `integrity_check`,
with no path without its asset**, and the next start finishes the scan (tested by killing a child
process mid-scan, three times).

**AC-LIB-3 Indexer.** Given a root, when it is scanned, then a parallel walk (std threads, one
shared work stack, ADR 0013 §4) lists it off the UI thread: folders starting with `.`, hidden or
system folders (Windows attributes) and `node_modules`, `$RECYCLE.BIN`, `System Volume
Information`, `AppData`, `__pycache__`, `@eaDir`, `#recycle`, `#snapshot`, `lost+found` and app
bundles (`.app`, `.photoslibrary`, …) are skipped while Settings › Library › Skip hidden and system
folders is on (default); links are not followed. Kinds by extension (the Viewer's 12 image formats,
the player's 15 video and 11 audio extensions; an app test keeps the lists equal), confirmed by
content (an image signature wins over the name; a text file named `.png` is skipped). Facts: images
— size, orientation, `taken_at` (EXIF `DateTimeOriginal`, else `DateTime`; wall clock), camera —
from the first 64 KiB (on to 1 MiB when the header is further) only, no pixel decoded; audio — title, artist, album, track, year, length,
codec (lofty); video — duration and frame size from MP4 / MOV / M4V / 3GP boxes (`moov` at the start
or the end; a quarter-turn `tkhd` matrix swaps the size); other containers get neither (ponytail,
out of scope 6). A 0-byte file is not media (skipped). A truncated or damaged file, a file swapped
for a pipe, or a panic in a decoder never stops a scan (it is indexed with what is known or
skipped). On macOS, folders with the hidden flag (`~/Library`) are skipped too.

**AC-LIB-4 Identity.** Each asset's id is `quick_id = blake3(size ‖ first 64 KiB ‖ middle 64 KiB ‖
last 64 KiB)` (a file of ≤ 192 KiB: `blake3(size ‖ bytes)`), size as 8 bytes little-endian, the
first chunk being the bytes the probe read (one read; an image whose header is past it reads on to
1 MiB for the probe only). Two copies of a file are one asset with two paths. A file that changes
size while it is read is skipped this scan. (64 KiB: owner, 2026-12-12; was 1 MiB.) A catalog made
with 1 MiB ids is re-keyed by the next scan of each root (migration 3, ADR 0013 §3): paths kept,
assets re-keyed, every change logged.

**AC-LIB-5 Incremental.** Given a scanned root, when the app starts (every root is rescanned once
the first catalog is shown, so the scan never competes with the first frame) or the user presses
Rescan, then a file whose size and modified time are unchanged is not opened (only
marked seen); new and changed files are probed and hashed; files gone since the last complete scan
are removed (paths, then assets no path keeps, logged). An unchanged rescan writes nothing to the
catalog but the root's scan time (what a scan saw is a temporary table). Rows are written in
transactions of at most **500**. A scan that was cancelled, or whose root went away during it,
removes nothing.

**AC-LIB-6 Thumbnails.** Given tiles on screen, then their thumbnails are made on a background pool
(3 threads at most, ADR 0013 §6) **visible first**: the grid sends what is on screen (plus one
screen ahead), requests that left it are cancelled before they start (tickets), the newest
request wins. Photos: the decode pipeline of the Viewer (EXIF preview shown first when the file has
one, then a level fitted in **320 px**); audio: the embedded cover; video: a placeholder tile with a
film glyph and the duration until its frame is grabbed; **a frame of the film since the VT item**
(`docs/specs/video-thumbnails.md`, out of scope 5 is done). Cache: `<cache dir>/thumbs/320/{aa}/{id}`,
JPEG q80 (QOI when the picture has transparency), written atomically, touched when used, trimmed
least-recently-used past the cap (Settings › Library › Thumbnail cache size, default 4 GB), **safe
to delete** (Clear; a missing or damaged file is made again). A thumbnail in memory is kept in a
byte-bounded LRU (48 MB).

**AC-LIB-7 Progress, cancel, memory.** While a scan runs the title bar shows `Indexing <n> of <m>
folders · <p> %` and a 100 px bar (the design's), Settings' row the `Indexing · p % · done of found
items` line; both go when the scans end. A scan stops within one file of a cancel (Remove, quit).
The walk's rows in flight to the writer are bounded (**4,096**): a slow disk slows the walk, never
grows memory. Nothing of indexing or thumbnailing runs on the UI thread; the UI never queries
SQLite (it gets an immutable catalog snapshot, refreshed at most once a second while indexing).

**AC-LIB-8 Offline drive.** Given a root whose folder is not there at start or at a rescan (an
unplugged drive, an unmounted share), then its entries stay in the catalog, its tiles are dimmed,
its tree heading shows **Offline** (amber) and Settings' row `Offline · drive not connected · N items
kept`; its Rescan is dimmed; nothing of it is swept. Plugged back in, a rescan shows it Online with
the same entries. Opening a dimmed tile shows the Viewer's / Player's missing-file card.

**AC-LIB-9 RTL and names.** Given Arabic, then Timeline, Folders, the empty states, Settings ›
Library and the title-bar progress mirror (sidebar right, rail left, chips and breadcrumbs right to
left; numbers and paths stay left to right), every string is translated (EN + AR). File and folder
names in Arabic, with spaces, or not UTF-8 (Linux) / with unpaired surrogates (Windows) are stored
as the OS's bytes and open (ADR 0013 §2).

**AC-LIB-10 Timeline.** Given indexed photos and videos, then Timeline (`LibraryTimeline.dc.html`)
shows them newest first (`taken_at`, else the file's modified time), in sections by day: a heading
(`Today`, `Yesterday`, the weekday within a week, else the date) and a line (`Saturday 6 December ·
7 items`); a **justified** grid (rows ≈ 168 px, 6 px gaps; the last row of a section not stretched)
or **square** (≈ 168 px cells) by the header's switch (remembered); the chips **All media · Photos
· Videos** filter it. Only the rows on screen (± one screen) are built: **scrolling 100,000 items
stays at the display's refresh with no hitch > 2 frames** (layout ≤ 1 ms per relayout, view build
per frame measured in docs/perf.md). The year rail at the end shows the years at their places,
the thumb at the scroll position; a click on a year jumps there. A video tile has `▶ 0:42` (bottom
end); offline tiles are dimmed.

**AC-LIB-11 Folders.** Given roots, then Folders (`LibraryFolders.dc.html`) shows the tree as on
disk: per root a heading (name, path, Offline / Online), its folders with recursive counts,
expandable (▸ / ▾); **+ Add folder** at the bottom. The chosen folder's side: breadcrumb (root ›
folder › folder), `86 items · 1.4 GB · Date taken ↓`, its subfolders as chips (name · count),
its own items as a square grid with file names under the tiles (newest first).

**AC-LIB-12 Open.** Given a tile, when it is clicked or (focused) Enter is pressed, then a photo
opens in the Viewer with the Timeline's photos (Timeline) or the folder's photos (Folders) as its
sequence (← / → step through them in that order); a video opens the Player; an audio file plays in
the music player (Folders: the folder's audio queued in order). Back returns to the grid where it was.

**AC-LIB-13 Empty states and start.** Given no root, then Timeline and Folders show the empty state
(`EmptyStates.dc.html`): "Add a folder to start", its line, **Add folder…** (primary) and
**Open a file…**, and "Or drop a folder anywhere in this window". Given a warm catalog, the window's
first frame is not delayed by the library (**cold start ≤ 300 ms** holds): the library starts
once the window is open, the catalog opens and loads on its threads (the last catalog loads while
the writer checks the file), the start rescan waits for the first catalog; the grid fills when it
arrives, no spinner, no empty state flashed (the empty state shows only once the catalog says there
is no root).

**AC-LIB-14 Budgets.** Index **≥ 2,000 files/s** (metadata only, warm SSD) for 10k and 100k tiny
files; idle CPU **0** once indexing and thumbnails are done (no timer, no polling: every library
thread sleeps on a channel); idle RAM after indexing 100k items measured against **80 MB**; search
is out of scope (no ≤ 50 ms claim yet); binary size delta reported. Numbers: docs/perf.md "Library
— first slice".

## Out of scope (later PRs)

1. Albums, smart albums (the sidebar's Ultrawide / 4K rows stay placeholders), favorites, tags,
   trash UI, selection and its actions.
2. Search and the query language, filter chips beyond All / Photos / Videos (Favorites, + Filter).
3. Music and Videos library views (Music stays Now playing; Videos the placeholder), Duplicates.
4. File watcher (`notify`): rescan on start and the Rescan button only; "Watch for changes" is not
   shown.
5. ~~Video frame thumbnails (mpv at 10 %): placeholder tile.~~ **Done** (spec `docs/specs/video-thumbnails.md`
   AC-VT-1…6): a frame at 10 % (25 %, 50 % when nearly black) through a headless libmpv grab on the
   thumbnail pool, in the same cache; the placeholder stays only where libmpv is missing or the file
   gives no picture.
6. Matroska / WebM / AVI / MPEG-TS duration and size (an EBML reader).
7. `full_hash` and collision splitting (PLAN §6.1 stage 2).
8. Network shares beyond being a path (no credentials, no reconnect logic), Sources (Immich …).
9. The first-run wizard (`Onboarding.dc.html`: suggested folders, look, done): the empty state is
   the first run.
10. HiDPI thumbnails (one 320 px level for every scale), a local-time offset for files without
    EXIF (their modified time is shown as UTC).
11. Folders view: the List mode and sort choices (Grid, date taken ↓ only).
12. Scrubbing the year rail by dragging (click jumps).

## Dependencies

All recorded in ADR 0013 §7 with size and licence.

| Crate | Why | Licence | Size / crates |
|---|---|---|---|
| `rusqlite` 0.40.2 (`bundled`, `cache`; no defaults) | PLAN §6.2's catalog; bundled SQLite (no system library on Windows / macOS) | MIT (SQLite: public domain) | + rusqlite, libsqlite3-sys, fallible-iterator, fallible-streaming-iterator, hashlink; binary: docs/perf.md |
| `blake3` 1.8 (`std` only) | PLAN §6.1's quick id (SIMD, ~1 GB/s per core) | CC0-1.0 OR Apache-2.0 | + blake3, constant_time_eq |
| `lofty` =0.22.4 | audio tags (the player's crate, same version: no new crate) | MIT OR Apache-2.0 | 0 |

Binary: 25,300,152 → 28,905,464 B stripped (**+3.6 MB, +14.2 %, over the +2 MB flag**; mostly the
bundled SQLite): an owner decision (docs/perf.md "Library — first slice").

**Blocked on the owner (decision 1): `cargo deny` fails on RUSTSEC-2026-0459** (bundled SQLite <
3.54: uninitialised page-cache memory when a crafted db + `-wal` pair is opened). The fix ships
with rusqlite 0.41, which needs Rust 1.89 (MSRV is 1.88). Options in ADR 0013 §7.

## Differences from the designs (and why)

The goldens `crates/lucidra-app/tests/fixtures/library-*` were put next to the canvas renders
(`node shoot.js design/canvas <out> LibraryTimeline …`) and compared element by element. Every
difference, with its reason (the owner approves them):

1. **The search field stays in the title bar** (ADR 0009, owner-approved shell), not in the content
   header; the page header holds the title, the chips and the Justified / Square switch.
2. **Chips: All media · Photos · Videos** only (Favorites and + Filter: out of scope 1–2).
3. **Section line without a place** ("Thursday 4 December · 4 items", no "Amman"): no reverse
   geocoding (no network, no place database yet).
4. **No favourite heart on tiles** (favorites: out of scope 1); the hover file-name pill of the RTL
   board is not drawn (no hover state in this slice).
5. **Video tiles**: a frame of the film with the duration pill (spec VT); the placeholder with the
   film glyph and the duration only where no frame can be made (no libmpv, no picture); MKV / WebM
   tiles have no duration (out of scope 6).
6. **Year rail: click to jump**, no drag scrubbing (out of scope 12).
7. **Folders: Grid only** (the List switch is not drawn) and the sort label is static (out of
   scope 11); folder chips have no folder glyph (the kit's chip).
8. **Settings › Library**: the canvas's LIBRARY FOLDERS card and the Scanning group's first switch
   in the app's Settings layout (ADR 0007, flat sections, as Appearance and Player); no "Watch for
   changes" (out of scope 4) and no "Trash keeps items" (out of scope 1); the cache size is a
   segmented choice (1 · 2 · 4 · 8 · 16 GB), not a slider with a free value.
9. **Settings › Sources is unchanged** (Phase 5): its canvas board is a later PR.
10. **Empty state**: the kit's empty state (glyph tile) instead of the canvas's stacked-photos
    drawing (the kit component spec `docs/design/components/empty_state.md` is the approved part);
    the right half of the board ("Filtered to zero") belongs to search (out of scope 2).
11. **Title-bar progress**: the line and bar sit before the window buttons, the search field
    narrows while it shows (the bar's sides are 400 px instead of 208 px then).
12. **Sidebar counts**: Timeline (photos + videos), Folders (roots), Music, Videos; Albums,
    Favorites, smart albums and Trash show none (no data yet); the storage meter stays "Not
    measured yet".
13. **No onboarding wizard** (out of scope 9).

## Test map

| Criterion | Tests |
|---|---|
| AC-LIB-1 | `lucidra-library/tests/library.rs::ac_lib_1_a_folder_added_is_scanned_into_the_catalog_and_bad_ones_are_refused`; app `tests/library.rs::ac_lib_1_settings_library` (golden), `ac_lib_1_a_folder_dropped_on_a_library_page_goes_to_the_library` |
| AC-LIB-2 | `db::tests::ac_lib_2_new_catalog_is_migrated_wal_with_foreign_keys`, `ac_lib_2_every_mutation_is_logged`, `ac_lib_2_a_corrupt_catalog_is_moved_aside_and_remade`, `ac_lib_2_a_newer_schema_is_refused_not_touched`, `review_root_ids_are_never_reused`, `review_migration_2_*`, `review_a_locked_catalog_is_an_error_not_moved_aside`, `review_a_damaged_catalog_moves_with_its_log`, `review_a_second_writer_on_the_same_catalog_is_refused`; `tests/library.rs::ac_lib_2_a_forced_kill_during_indexing_leaves_a_consistent_catalog` (3 kills, all mid-scan) |
| AC-LIB-3 | `walk::tests::ac_lib_3_walks_media_skips_hidden_and_system_folders`, `kind::tests::ac_lib_3_*`, `probe::tests::ac_lib_3_*`, `mp4::tests::ac_lib_3_*`, media `image::probe::tests::ac_lib_3_*`; app `ac_lib_3_extension_lists_match_the_players_and_the_viewers` |
| AC-LIB-4 | `ident::tests::ac_lib_4_*`, `ident::tests::owner_2026_12_12_quick_id_reads_three_chunks_of_64_kib`, `probe::tests::owner_2026_12_12_an_image_header_past_the_first_chunk_is_still_read`, `tests/library.rs::owner_2026_12_12_an_old_catalog_is_re_keyed_to_64_kib_ids_by_the_next_scan` |
| AC-LIB-5 | `tests/library.rs::ac_lib_5_rescan_is_incremental_changes_and_deletions_show`, `review_a_scan_whose_writes_failed_removes_nothing`, `review_a_folder_added_after_one_was_removed_shows_its_items_at_once`, `review_a_folder_removed_while_it_is_scanned_leaves_nothing_and_the_next_one_works` |
| AC-LIB-6 | media `image::thumb::tests::ac_lib_6_*`, `thumbs::tests::ac_lib_6_*`, core `ac_lib_6_library_settings_round_trip_and_junk_falls_back`; app `library::tests::ac_lib_6_only_what_is_on_screen_and_ahead_is_asked_and_stale_is_cancelled`, `tests/library.rs::ac_lib_6_a_thumbnail_texture_is_kept_in_a_bounded_lru` |
| AC-LIB-7 | `walk::tests::ac_lib_7_a_cancelled_walk_stops`, `tests/library.rs::ac_lib_7_a_scan_can_be_cancelled`; app `ac_lib_7_the_indexing_line_says_folders_and_percent`, golden `library-timeline-*` (the line) |
| AC-LIB-8 | `walk::tests::ac_lib_8_*`, `tests/library.rs::ac_lib_8_an_offline_root_keeps_its_entries`; goldens `library-folders-*` (Offline), `library-settings-*` |
| AC-LIB-9 | `pathbytes::tests::ac_lib_9_*`; app `i18n::tests::every_language_has_every_string`, `every_string_is_used`, `view::library::tests::ac_lib_10_section_words_in_both_languages`; every golden's `-rtl` |
| AC-LIB-10 | `grid::tests::ac_lib_10_*`, `library::tests::ac_lib_10_days_make_sections_and_the_filter_reorders`, goldens `library-timeline-*`, `library-timeline-square-*`; timing `tests/library_perf.rs::ac_lib_10_a_timeline_frame_with_100k_items` (ignored, release) |
| AC-LIB-11 | `catalog::tests::ac_lib_10_the_catalog_has_the_tree_the_timeline_and_paths`; golden `library-folders-*` (`ac_lib_11_folders`) |
| AC-LIB-12 | app `library::tests::ac_lib_12_a_photo_opens_with_its_neighbours_a_video_alone`, `tests/library.rs::ac_lib_12_*` |
| AC-LIB-13 | app `ac_lib_13_the_empty_state_waits_for_the_catalog`, golden `library-empty-*`; first frame: docs/perf.md |
| AC-LIB-14 | docs/perf.md "Library — first slice" (`examples/index_bench.rs`, `examples/thumb_bench.rs`, `--measure-startup`, the idle run) |
