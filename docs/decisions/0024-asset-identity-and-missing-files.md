# 0024 — Asset identity: a permanent item id, the content id beside it, missing files kept

- Status: **built** (architect, 2026-12-17). Approach approved by the owner 2026-12-17 (permanent
  id; plus the OS file id as an extra signal for renames and moves on one drive). Spec:
  [`docs/specs/stable-identity.md`](../specs/stable-identity.md). Ships as its own PR before
  v0.2's tags and albums (owner decision, 2026-12-17).
- Amends: [0013](0013-library-storage.md) §3 and its Consequences ("a changed file becomes a new
  asset … will need the `full_hash` move-tracking"), PLAN.md §6.1 ("AssetId = content hash").
- Evidence: the 2026-12-17 study of file changes and the index (kept internal; line numbers below
  are from a1c10cbb).

## Context

`assets.id` is the quick id, a hash of the content (`ident.rs:19-48`, size included at
`ident.rs:26`), and every piece of user data hangs off it: `assets.favorite` (`db.rs:57`, set by id
at `db.rs:530-545`), and in v0.2 albums, tags, faces and people. So any change to the bytes makes
a new asset, and the old one, with its favourite, is deleted by `drop_orphans` (`db.rs:548-561`)
as soon as no path points at it. Both callers go through it: `sweep` (`db.rs:672`) and
`remove_root` (`db.rs:524`). The study found seven data-loss bugs (§5). Bugs 1-4 share that one root
cause: an edit in another app; Viewer Del + Undo (`app/src/library/files.rs:19-21` rescans before
Undo); a Recycle Bin restore; and a move between roots, which loses or keeps the data depending on
root order (`lib.rs:491-505`). Bugs 5-7 sweep files that were never really looked at: an empty
mount point (`lib.rs:673` checks only `is_dir`), an unreadable sub-folder (`walk.rs:183-188`), and
a file whose probe failed once (`index.rs:159-161`). Bug 8: facts are never refreshed
(`INSERT OR IGNORE`, `db.rs:571`).

## Decision

1. **The item id is permanent.** `assets.id` keeps its value and its type (`Id`, 32 bytes, hex) but
   no longer means "this content". Existing rows keep their id. A new row is born with
   `id = content_id`. If that id is already taken (by an item whose content has since changed), the
   new id is `blake3("nyra-item" ‖ content_id ‖ now_ms ‖ n)`. Nothing ever rewrites an id, so no
   reference needs rewriting (a random UUID would have forced a rewrite of every reference and of
   the thumbnail cache).
2. **`assets.content_id`** holds the quick id of the bytes as they are now (ADR 0013 §3, unchanged).
   It is indexed and **not unique**: a fork (rule 5) can leave two items with the same content.
3. **OS file key** (owner request). `asset_paths.file_key` is a BLOB: `volume ‖ file id ‖
   created ms`. On Unix that is `st_dev ‖ st_ino ‖ btime` (std `MetadataExt` and
   `Metadata::created`, from the stat the walk already does at `walk.rs:206`, so it costs nothing).
   On Windows it comes from `GetFileInformationByHandleEx(FileIdInfo)`: a 64-bit volume serial and a
   128-bit file id, with NTFS's sequence number inside it. It needs one attributes-only open, and
   only for new or changed paths. `windows-sys` 0.52 is already in the tree (`lucidra-core`); this
   adds the `Win32_Storage_FileSystem` feature, not a new crate. Adding the creation time to the key
   guards against an inode being reused (ext4 reuses them). Where the OS gives no creation time,
   `file_key` is NULL and matching uses content alone. A key is only ever compared on the same
   machine.
4. **Matching order, for a path that is new or changed (never for an unchanged one).** All
   decisions go through one function, `identity::resolve`, in the writer (ENG-10):
   a. **Path.** The same `(root, rel_path)` is in `asset_paths` or `gone_paths` → **same item**.
      That covers an edit, a replace, a Viewer Undo and a restore to the same place. If the content
      changed, update `content_id`, re-read every fact (fixes bug 8) and set `file_key`.
   b. **OS file key.** It equals a key in `asset_paths` or `gone_paths` → same item (a rename or
      move on one drive, edited or not). If size and mtime also equal the stored ones, the file is
      **not read at all** (`Row::Rejoin`, decided in `index::check` on its read-only connection).
   c. **Content.** `content_id` equals an item's → attach to it: a copy if that item is live, or a
      move or comeback if it is missing. Prefer a missing item, then the oldest.
   d. Otherwise a **new item**.
5. **Copies share one item** (PLAN §6.1, as today). The one fork rule: when rule 4a changes the
   content of a path whose item has *other live paths*, that path gets a new item, which receives a
   **copy** of the user data (favourite now; album items and user tags when they exist). AI tags and
   faces are recomputed. Untouched copies keep the original item.
6. **Missing, not deleted.** `sweep` and `remove_root` no longer delete. The paths they drop move to
   **`gone_paths`** (same columns, plus `gone_at`), so every reader of `asset_paths` (catalog,
   search, index lookup) stays as it is. An item left with no live path gets
   `missing_since = now`, is hidden (it has no path row, and the catalog skips missing facts at
   `catalog.rs:188`), and keeps all its data. Rules 4a-c clear `missing_since`. **Purge** (one
   function, `identity::purge`): items missing for **30 days**, plus gone paths older than that,
   are deleted at the end of a sweep (no timer, the idle rule) or by `forget_missing()`; the user
   data goes by `ON DELETE CASCADE`. Every step is logged (`asset` `missing` / `revive` / `fork` /
   `purge`).
7. **Never sweep what was not read.** The scan reports what it could not look at, and the sweep
   leaves it alone:
   - **Empty mount point (bug 5).** `roots.volume` stores the root's volume, recorded at the last
     scan that found files. A scan that finds **zero** media files in a root that has paths, while
     the root's volume differs from `roots.volume` (or is unknown), is incomplete: the root is
     Offline and nothing is swept. Zero files on the same volume sweeps as usual, into missing.
   - **Unreadable folders (bug 6).** The walk returns the folders it could not list, and the ones
     where an entry failed (today `entries.flatten()` drops those silently). The sweep skips every
     path under them.
   - **Failed probe (bug 7).** A probe that fails on a path the catalog already holds gives
     `Row::Seen` (the old row stays). An unknown path gives `None`, as today.
8. **Unplugged roots** stay as today: Offline, nothing swept (`lib.rs:610-615`). **Drive letter
   change: "Locate folder…"** on an Offline root runs `UPDATE roots SET path` after checking up to
   20 known files at the new place (each must have the same size; at least 80 % must be found).
   `rel_path`s stay valid, nothing is rehashed, and items keep their ids. It is visible UI, so it
   ships in its own small PR once its screen is approved (see the spec's out of scope).
   Re-pointing a root automatically from its volume id comes later.
9. **What keys on what.** (As built: `catalog::Item.id` is the **content id**, which the thumbnail
   cache, the seek previews, the search map and the playlists already key on, so the app's many
   thumbnail call sites did not change; the permanent item id is the sparse side map
   `Catalog::item_ids` (by item index, only for items whose bytes changed) and `Catalog::item_id(i)`,
   used for favourites. Same memory budget, the inverse of the wording below.) Thumbnails and seek previews key on **content_id** (`thumbs.rs:51-56`,
   `app/src/video/seek.rs:300`), so an edit makes a fresh thumbnail and fixes the stale previews
   noted at `seek.rs:301`. Favourites, album items, user tags, faces, people links, playback state
   and future sync key on the **item id**. The catalog keeps one `Id` per item, and keeps a
   content id only for the rare items where it differs from the item id (a side map). That keeps
   the ~70 B/item budget of ADR 0013 §6, where a second `Id` on every item would add 32 B.
10. **Re-tag only when the pixels change.** A content change always re-reads the facts and the
    thumbnail. AI tags and faces re-run only if the 64-bit perceptual hash of the new 320 px
    thumbnail (`assets.phash`, `db.rs:54`) is more than 4 bits away from the stored one. A
    metadata-only edit (a rating, a date) keeps tags, faces and people. This applies once tagging
    exists (v0.2 TAG-RULES). This PR stores nothing for it.

## Schema migration 5 (after `search::fts::MIGRATION`, `db.rs:120`)

```sql
ALTER TABLE assets ADD COLUMN content_id TEXT;
UPDATE assets SET content_id = id;
CREATE INDEX assets_content ON assets(content_id);
ALTER TABLE assets ADD COLUMN missing_since INT;
CREATE INDEX assets_missing ON assets(missing_since) WHERE missing_since IS NOT NULL;
ALTER TABLE asset_paths ADD COLUMN file_key BLOB;
CREATE INDEX asset_paths_file ON asset_paths(file_key) WHERE file_key IS NOT NULL;
ALTER TABLE roots ADD COLUMN volume BLOB;
CREATE TABLE gone_paths(
    root_id INT NOT NULL, rel_path BLOB NOT NULL,
    asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
    mtime INT NOT NULL, size INT NOT NULL, file_key BLOB, gone_at INT NOT NULL,
    PRIMARY KEY(root_id, rel_path)) WITHOUT ROWID;
CREATE INDEX gone_paths_asset ON gone_paths(asset_id);
CREATE INDEX gone_paths_file ON gone_paths(file_key) WHERE file_key IS NOT NULL;
```

`gone_paths.root_id` has no foreign key: a removed root's paths stay there for 30 days, and root
ids are never reused (migration 2), so re-adding that folder rejoins by file key without reading
a file. Paths still marked `rekey` (migration 3) now resolve through rule 4a: they keep their item
and only update `content_id`. Cost: one pass over `assets` and the index builds, with no file read.
Budget: ≤ 1 s for 100k assets, measured in the spec. Old `file_key`s start NULL and fill in as files
change.

## Where the code lives (ADR 0019)

`crates/lucidra-library/src/identity/`: `mod.rs` (`resolve`), `filekey.rs` (the per-OS key),
`missing.rs` (`retire_paths`, `purge`, `forget_missing`), and each file's tests beside it. The
scenario suite is `crates/lucidra-library/tests/file_changes.rs`. `drop_orphans` goes away, and its
two callers call `retire_paths`.

## Guards ("Fix once, guard forever")

1. The file-change scenario suite (spec, Guard) runs in the gate on all three OS.
2. A source-scan test fails if `DELETE FROM assets` appears anywhere outside `identity/missing.rs`,
   or `INSERT … INTO assets` anywhere outside `identity/mod.rs`.
3. A schema test lists every table whose column references `assets(id)`. Each must have
   `ON DELETE CASCADE`, and each must appear either in `fork`'s copy list or in its explicit
   not-copied list. So a v0.2 `album_items` that nobody added to `fork` fails the gate.

## Consequences

- Bugs 1-8 are fixed at the two choke points (`resolve`, `retire_paths`), not per caller. v0.2's
  albums and tags inherit the fix for free.
- A file *replaced* by a different picture with the same name inherits the old favourite and albums
  (rule 4a, owner Q1). Lightroom and digiKam do the same.
- A missing item's data stays in the catalog for up to 30 days. That is a few hundred bytes per
  item.
- An empty nested mount *inside* a readable root is not detected (only the root's volume is
  checked). Its items go missing and come back within 30 days without loss.
  `ponytail: root-level volume check only; compare each folder's st_dev to its parent if nested
  mounts show up.`
- Edited *and* moved across drives, with no sidecar, becomes a new item. Only XMP `nyra:AssetId`
  (later) can follow it.
- `change_log` gains ops that Phase 7 sync must replay.

## Alternatives rejected

- **Path-only identity (Lightroom, Immich external).** Every move outside Nyra loses the data, the
  very bug Immich documents. Rejected.
- **Content-only identity (today, PLAN §6.1).** Every edit loses the data (bugs 1-4). Rejected.
- **XMP `xmpMM:DocumentID` as the identity.** It belongs to the editors and many files lack it
  (study case 10). Nyra must not write it, and identity must work with sidecars off. It can be read
  later as an extra matching key.
- **Random UUID for every item.** It works too, but it rewrites every id and thumbnail for no
  gain over rule 1.
- **`full_hash` now.** It has no consumer before Immich (v0.3). Not built.

## Owner questions (study §7)

| # | Question | Answer |
|---|---|---|
| 1 | Edited file = same item | **Yes**: path rule 4a, with the replace consequence above (approved with the permanent id) |
| 2 | Grace period; missing visible? | **30 days; hidden.** A "N missing · Forget" line in Settings › Library comes with the Settings redraw. **Needs the owner (visible UI)** |
| 3 | Copies share or separate | **Share**, plus the fork rule 5 |
| 4 | Sidecar name | `photo.jpg.xmp` recommended; decided in the XMP spec (out of scope here) |
| 5 | Sidecar edited elsewhere | Sidecar wins for user fields, recommended; XMP spec |
| 6 | Import pre-existing sidecars | Yes, behind the sidecar switch, recommended; XMP spec |
| 7 | File watcher | **Later**: it changes *when* Nyra notices, not what the data becomes |
| 8 | Fix bugs first, own PR | **Decided** by the owner 2026-12-17 |
