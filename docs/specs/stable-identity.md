# ID — stable item identity: edits, moves, deletes and unplugged drives never lose user data

- Status: spec (2026-12-17), built in its own PR. Its own PR before v0.2's tags and albums (owner
  decisions, 2026-12-17: fix these first; "Fix once, guard forever"; "Deletes never lose anything").
- Decision: **ADR [0024](../decisions/0024-asset-identity-and-missing-files.md)**. Evidence:
  the 2026-12-17 study of file changes and the index (kept internal), §5 (bugs 1-8).
- Owner report: "what happens to the index if a file is edited, renamed or moved?" Today a favourite
  is lost on an edit, on Viewer Del + Undo, on a Recycle Bin restore, and on some moves between
  roots. The cause is that `drop_orphans` deletes an asset as soon as it has no path
  (`crates/lucidra-library/src/db.rs:548-561`, called at `db.rs:524,672`).
- Tests carry the criterion: `ac_id_<n>_…`. Each one **fails on today's code** (TST-01). The
  scenario tests run on real files in a temp folder through the real scan (`Library` → `index::run`
  → `Writer::apply` → `sweep`), not through hand-made `Row`s, so a bug in the walk or the probe
  shows up too. They live in `crates/lucidra-library/tests/file_changes.rs`.
- "Favourite" below stands for every piece of user data on an item. The guard (below) extends the
  checks to albums and tags when those tables land.

## Acceptance criteria

**AC-ID-1 Edit in another app keeps the item (bugs 1, 8).** Given `a.jpg` is a favourite, when
another app rewrites it at the same path: (a) the size changes (a crop); (b) the size stays the
same but the first 64 KiB change (an EXIF date written into padding); (c) the file is written to a
temp file and renamed over the original (a new inode or file id). Then, after a rescan, the
catalog shows **one** `a.jpg`, still a favourite, with the same item id. `content_id` is the new
quick id, `taken_at` is the new date (facts refreshed, not `INSERT OR IGNORE`), and the thumbnail
path is keyed by the new content id. Arabic file name variant: `صورة.jpg`.

**AC-ID-2 Viewer Del + Undo keeps it (bug 2).** Given a favourite photo open in the Viewer, when
the user presses Del (the file goes to the OS trash, the root is rescanned and swept,
`app/src/library/files.rs:15-21`) and then Undo (`viewer/files/undo.rs:108-140`) puts it back.
Then, after the second rescan, it is a favourite with the same item id. If the file came back
with its old size and mtime, **no file was read** (`tally.changed == 0`). Between the two scans the
item is missing (`missing_since` set), hidden from the grid, and its row still exists. Library
test (move out of the root, scan, move back, scan) plus one app test through `Library::changed`.

**AC-ID-3 Recycle Bin restore outside Nyra (bug 3).** Given a favourite, when the file is deleted
outside Nyra, the catalog is closed and reopened (an app restart) with a scan, and the file is
restored: (a) to the same path, or (b) into another folder of the same root. Then it is the same
favourite item. (a) is matched by path, (b) by file key, or by content where the OS has no
creation time. Windows CI: a real `SHFileOperation` / `IFileOperation` recycle and restore if the
runner allows it; otherwise a rename into `$Recycle.Bin`-like storage on the same volume, which
keeps the file id the same way.

**AC-ID-4 Moves across roots, either order (bug 4).** Given roots R1 (lower id) and R2, with a
favourite in each, when one file moves R1 → R2 and the other R2 → R1, then after one Rescan both
are still favourites with their item ids. The test runs both scan orders. Also: (a) a file edited
in place (appended, same inode or file id) *and* moved to the other root keeps its item through
the file key; (b) a folder of 1,000 photos renamed inside a root rejoins with **0 files read** on
Linux, macOS and Windows (file key + same size and mtime).

**AC-ID-5 An empty mount point does not sweep (bug 5).** Given a root with 100 indexed files
whose `roots.volume` was recorded, when the scan finds the root folder present but empty and its
volume differs from the recorded one (simulated through the volume seam in
`identity::filekey`; a real `mount` is not possible on CI), then the root is **Offline**, no path
moves to `gone_paths`, and no item goes missing. When the volume is back, an unchanged rescan
writes nothing but the scan time. Control case: the folder emptied on the same volume, where all
100 items go missing (not deleted).

**AC-ID-6 What was not read is not swept (bugs 6, 7).** Given a root with `ok/` and `locked/`
(10 files each), when `locked/` cannot be listed (Unix: mode 000, test skipped as root; plus a
`sweep` unit test with an injected unreadable list on all OS), then the 10 files under `locked/`
keep their paths and favourites. When a known file's probe fails this time (cut to 10 zero bytes
with the same name; on Windows also held open with no sharing), then its row is kept (`Row::Seen`)
with its old facts, and it is counted as skipped. An unknown file that fails its probe is still
not added.

**AC-ID-7 Copies.** Given `a.jpg` and its byte-identical copy `b.jpg`, then the grid shows two
tiles that share one item and one favourite. Deleting `b.jpg` leaves `a.jpg` a favourite and the
item live. Editing `b.jpg` instead **forks** it: `b.jpg` gets a new item that is a favourite (a
copied value), and `a.jpg` keeps the original item, unchanged. Un-favouriting one afterwards does
not change the other. The fork is logged (`asset` `fork`).

**AC-ID-8 Missing items are purged after 30 days, never before.** With an injected clock: an item
missing for 29 days 23 h is still in `assets` with its favourite after a sweep. At 30 days, the
next sweep deletes it, its `gone_paths` rows, and every row that references it (cascade), all
logged (`purge`). `forget_missing()` purges at once (the API only; the Settings line waits for the
owner, see below). Removing a root marks its items missing instead of deleting them, and re-adding
the same folder within 30 days brings back every favourite with 0 files read.

## Migration (blocks the merge)

`ac_id_migration_…`: a catalog at `user_version` 4 with 100k assets, favourites and `rekey` paths
opens at version 5 with `content_id = id` on every row, every favourite intact, and every rekey
path resolved to its own item at the next scan (no new item, no lost favourite). **Time: ≤ 1 s for
100k assets** on the CI runner, measured and written in `docs/perf.md` (before: n/a).

## Budgets (block the merge; numbers before → after in the PR, COM-11)

| Measure | Today (`docs/perf.md`) | Budget |
|---|---|---|
| First index, 100k files | 7.44 s, 13,437 files/s (perf.md:299) | ≥ 2,000 files/s (PLAN §2); no worse than +10 % |
| First index, 300 × 6 MB | 11,036-13,196 files/s (perf.md:316) | ≥ 2,000 files/s; no worse than +10 % |
| Unchanged rescan, 100k | 0.52-0.55 s (perf.md:318) | +5 % at most: no new work for an unchanged path |
| Folder of 1,000 renamed | (all re-read today) | 0 bytes of media read; ≥ 20,000 files/s |
| Catalog load, 100k | ~170 ms (ADR 0013 §6) | +10 % at most; ~70 B/item kept (content map sparse) |
| Idle CPU | ~0 % | unchanged: purge runs only at the end of a sweep, never on a timer |

Measured with `crates/lucidra-library/examples/index_bench.rs` (plus a rename case) and the existing
catalog-load test.

## Guard: every future library change must pass this ("Fix once, guard forever")

1. **Scenario suite** `tests/file_changes.rs`. A table of file-change scenarios: edit (3 kinds),
   metadata-only edit, rename, move in a root, move across roots (both orders), move out and back,
   copy, copy + edit, delete, Viewer Undo, restore to the same and to another place, replace with a
   different file, empty mount, unreadable folder, failed probe, root removed and re-added,
   30-day purge, Arabic and non-UTF-8 names (Linux). Each scenario asserts **no user data lost
   before the purge time** and the expected item ids. It is part of `cargo test` in the gate on all
   three OS. A new scenario found by the breaker or HARDEN is added as a row, not as a one-off
   test.
2. **Source guard** (`ac_id_guard_one_place`): `DELETE FROM assets` only in
   `identity/missing.rs`, `INSERT … INTO assets` only in `identity/mod.rs`.
3. **Schema guard** (`ac_id_guard_every_reference`): every table that references `assets(id)` has
   `ON DELETE CASCADE` and appears in `fork`'s copy list or its not-copied list. A v0.2 table that
   forgets either fails the gate.

## Out of scope

- A file watcher (owner Q7: later; it changes when Nyra notices, not what the data becomes).
- XMP sidecars, `nyra:AssetId`, `xmpMM:DocumentID` reading (the XMP spec; owner Q4-Q6).
- Immich matching and SHA-1 (`full_hash`; v0.3).
- The **"Locate folder…"** UI on an Offline root and the Settings › Library "N missing · Forget"
  line. Both are visible UI and need an approved screen first (design fidelity rule). The
  `forget_missing()` API and the relocation check (ADR 0024 §8) can land here without UI, or the
  whole UI as a follow-up PR.
- Re-tagging on pixel change (ADR 0024 §10): it arrives with TAG-RULES.
- An empty nested mount inside a readable root (ADR 0024 Consequences: recoverable within 30 days).
