# 0013 — Library storage: catalog, identity, walker, thumbnail cache, threads

- Status: **proposed** (builder, 2026-12-07), for the library's first slice
  (`docs/specs/library-1.md`). Needs the owner on §7 (RUSTSEC-2026-0459 vs the MSRV). §3 decided
  by the owner on 2026-12-12 (64 KiB chunks, migration 3 re-keys old catalogs).
- Amended by: [0018](0018-frame-grabs-in-a-helper.md) (decision 5: a film's frame comes from a helper
  process through the `frames::Source`; the cache, sizes and trim are unchanged).
- Builds on: PLAN.md §2 budgets, §4.2 threads, §6 data model and caches, §8 Phase 3; ADR 0011
  (decode pool, tickets, preview first); spike C (`spikes/grid/RESULTS.md`).

## Context

Phase 3 needs a catalog that survives a kill, an indexer that meets ≥ 2,000 files/s without
touching the UI thread, a stable identity for later sync (PLAN §6.1), and thumbnails that appear on
screen first. PLAN §6 fixes most of the shape (rusqlite bundled, WAL, user_version migrations,
`change_log`, blake3 quick id, thumbnail cache layout); this ADR records how, and where the slice
departs from the plan.

## Decision

1. **Catalog: SQLite through rusqlite, bundled** (`<data dir>/library.db`). WAL, `synchronous =
   NORMAL` (a crash or kill never corrupts; the last commit may be lost on a power cut, which the
   next rescan restores), `foreign_keys = ON`, `busy_timeout` 5 s. Migrations are SQL strings in
   `db::MIGRATIONS`; `user_version` counts those run; each runs in its own transaction; a file with
   a higher version is refused (never downgraded). Migration 1 creates `meta` (device id), `roots`,
   `assets` (every PLAN §6.2 column, so later slices add none; a rowid table with its text key
   indexed — measured 1.5× faster to fill than `WITHOUT ROWID`, whose random-key inserts split
   wide pages), `asset_paths` (`WITHOUT ROWID`, keyed by root and path), `change_log`, indexes
   `asset_paths(asset_id)` (orphan checks) and `assets(kind, taken_at)`. What a scan saw lives in
   a `TEMP` table (`seen`), never in the catalog: an unchanged rescan writes nothing but the root's
   scan time (marking 100k paths in place wrote 34 MB of log per start). Checkpoints fsync, so the
   writer lets the log grow to 32 MB (`wal_autocheckpoint = 8192`; SQLite's 4 MB made a 100k index
   spend most of its time in checkpoints) and checkpoints (`TRUNCATE`) when its scans end. Albums, tags,
   playlists, FTS come with their slices (new migrations). Every open runs `PRAGMA quick_check`
   (O(pages), skips index cross-checks; the full `integrity_check` runs in the kill test); a failed
   check moves the file aside and starts empty: the catalog is a cache of the disk, the user's media
   are never touched. Every mutation writes its `change_log` row in the same transaction (entity
   `root` / `asset` / `asset_path`, op, a small JSON payload written by hand, UTC ms, device id);
   the scan's `seen` table is local bookkeeping and not logged.
2. **Paths are the OS's bytes** (`asset_paths.rel_path`, `roots.path` are BLOBs, PLAN says TEXT):
   Unix raw bytes, Windows UTF-16 LE units. A lossy string would make non-UTF-8 names (Linux) and
   unpaired surrogates (Windows) unopenable. A catalog is per machine, so the encoding never
   travels; sync (Phase 7) maps paths per device anyway.
3. **Identity: `quick_id = blake3(size_le64 ‖ first 64 KiB ‖ middle 64 KiB ‖ last 64 KiB)`**, ≤
   192 KiB hashed whole. **Owner decision 2026-12-12: 64 KiB chunks** (option (b) below; PLAN
   §6.1 said 1 MiB). The first chunk is the read the probe needs, so a small file costs one read;
   an image whose frame header is past the first chunk (a camera JPEG's EXIF segment may be 64
   KiB on its own) reads on to 1 MiB for the probe only (`probe::PROBE_MAX`; the id still hashes
   the first 64 KiB). A 6 MB camera JPEG now costs 192 KiB of reads instead of 3 MiB (≈ 16×
   less; a cold SATA SSD at ~500 MB/s: ~2,700 files/s for such photos instead of ~170).
   Collisions only matter until `full_hash` (PLAN §6.1 stage 2), which splits them.
   *Re-keying catalogs made with 1 MiB chunks (migration 3):* an id needs the file's bytes, so SQL
   cannot compute it; the migration adds `asset_paths.rekey` and sets it on every path, and the
   indexer treats a `rekey` path as changed even when its size and time are not: the next scan of
   its root probes and hashes the file again, upserts the path (same root and name, `rekey`
   cleared) onto the new id, inserts the new asset and drops the old one once no path keeps it —
   every change in `change_log` as for any scan, plus one `catalog / quick_id / rekey` row for
   the migration itself. A root that is offline keeps its old ids until it is back. Cost: one
   first-index pass over the library (measured in docs/perf.md). Thumbnails are keyed by id, so
   re-keyed items make their thumbnails again when shown; the old files are trimmed by the
   cache's LRU (ponytail in the PR: rename them instead if the owner's libraries are large).
   Options the owner had: (a) keep PLAN's 1 MiB chunks; **(b) 64 KiB chunks (chosen)**; (c) hash
   only the first MiB at scan time and the rest in the background.
4. **Walker: our own, std only.** N threads (2–8, the machine's cores) share a stack of folders
   behind a mutex and a condvar; each lists a folder, pushes subfolders and handles its media files
   on the same thread (stat, incremental lookup on its own read-only connection, probe, hash), so
   the per-file work is parallel too. `jwalk` would add rayon (not in the tree) and still leave the
   per-file work to us; `ignore` brings a regex engine and gitignore semantics we do not want;
   `walkdir` (in the tree) is single-threaded. Symbolic links are not followed. Skips per the spec
   (AC-LIB-3). **Video facts** come from our own ~120-line ISO-BMFF reader (`mp4.rs`: `mvhd`,
   `tkhd`, `moov` read whole up to 16 MiB, wherever it is); probing through mpv would cost an
   engine per file. Matroska and the rest: later (ponytail in `mp4.rs`).
5. **Thumbnails: 320 px, JPEG q80 through libjpeg-turbo** (already linked for the Viewer; QOI when
   the picture has transparency), `<cache dir>/thumbs/320/{aa}/{id}`, atomic writes (temp + rename),
   modified time = last use, trimmed oldest-first to 90 % of the cap (Settings, default 4 GB) after
   the generator has written 64 MB, and at start. PLAN §6.3 says WebP: `image`'s WebP encoder
   (image-webp) is lossless only (320 px photos ≈ 70–110 KB, 5× JPEG) and libwebp would be a new C
   library (~0.5 MB) for ~25 % smaller files than JPEG q80. Measured in docs/perf.md "Library —
   thumbnails". The decode goes through the Viewer's pipeline (EXIF preview first, DCT-scaled JPEG,
   orientation, the decode memory budget), on a `lucidra_media::image::Pool` of 3 threads at most
   (the Viewer keeps its own pool: an open photo never waits behind a grid). Audio: the embedded
   cover (lofty). Video: a placeholder until the seek-thumbs PR (mpv frame at 10 %).
6. **Threads (PLAN §4.2).** `lucidra-db` owns the only write connection and a command channel
   (std mpsc); it batches rows into transactions of ≤ 500 and commits whenever its channel is empty
   (no timer). `lucidra-db-read` owns a read-only connection and loads the catalog snapshot (two
   table scans joined in memory — SQLite's own join looked every asset up by its text key, 2.2×
   slower — ≈ 70 B per item + names) when asked, coalescing requests; while a scan writes, at most
   once a second and at most 10 % of the reader's time (a 100k load takes ~170 ms). A scan runs on `lucidra-scan` + its walk threads (`lucidra-index-N`), one root at a
   time; rows go to the writer in batches of 64 through a counting gate (≤ 4,096 in flight: back
   pressure, bounded memory). Cancellation: one `AtomicBool` per scan, checked between entries;
   removing a root cancels its scan and drops rows already queued for it. Thumbnail jobs carry
   `Ticket`s; the grid cancels every ticket that left the visible range (± one screen). Every
   thread sleeps on a channel or condvar when idle: idle CPU 0. The UI only ever holds an
   `Arc<Catalog>` (immutable) and handles; it never blocks on any of these threads.
7. **Dependencies.**
   - `rusqlite` **0.40.2** (`bundled`, `cache`; no default features): MIT; SQLite public domain.
     +5 crates (rusqlite, libsqlite3-sys, fallible-iterator, fallible-streaming-iterator, hashlink).
     The newest rusqlite on the MSRV 1.88 (0.41+ declare 1.89).
   - `blake3` 1.8 (`std`; its C/asm SIMD built by `cc`, already in the tree): CC0-1.0 OR
     Apache-2.0. +2 crates (blake3, constant_time_eq).
   - `lofty` =0.22.4: the player's, same version, no new crate.
   - Binary size: docs/perf.md "Library — first slice".
   - **Owner decision 1:** `cargo deny check` fails on **RUSTSEC-2026-0459** (bundled SQLite
     < 3.54 may return uninitialised page-cache memory when a crafted database + `-wal` pair is
     opened). Lucidra opens only its own catalog in the user's data dir (writable only by the user),
     so the exposure needs an attacker who can already write the user's files. Options: (a) **move
     the MSRV to 1.89 and rusqlite to 0.41** (fixed SQLite 3.54; also unpins lofty's newest);
     (b) an `ignore` with that reason in `deny.toml` until (a); (c) a system SQLite (not available
     to link on Windows; distro-dependent on Linux). Recommended: (a). This PR does not change the
     MSRV or add the ignore (both are the owner's call): the `deny` job is red until decided.

## Consequences

- The UI shows the library from a snapshot; a scan refreshes it about once a second, which costs a
  catalog load (measured: docs/perf.md) on the reader thread, never on the UI.
- `assets` rows keyed by the quick id mean a changed file becomes a new asset (the old one is
  dropped when nothing keeps it); fine until favourites / albums exist, which will need the
  `full_hash` move-tracking of PLAN §6.1 before they ship.
- A drive that is offline keeps its rows untouched; a root removed while offline loses its rows (the
  user asked).
