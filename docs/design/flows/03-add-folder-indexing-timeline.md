# Flow 3 — Add a folder → indexing progress → timeline

Screens: **Onboarding / add folders** (first run), **Library / indexing** (empty → filling),
**Library / timeline**, **Settings / Folders**, **Library / root offline**. Components:
[empty_state](../components/empty_state.md), [media_grid](../components/media_grid.md),
[timeline_rail](../components/timeline_rail.md).

```mermaid
flowchart TD
  A{First run?} -- yes --> B[Onboarding: Add folders · suggested Pictures, Videos, Music checked]
  A -- no --> C[Library empty state 'Add your first folder' or Settings › Folders › Add]
  B --> D[OS folder picker]
  C --> D
  D --> E{Folder OK?}
  E -- no permission / not found --> E1[Inline error under the row: Lucidra can't read this folder · Choose another]
  E -- inside an existing root --> E2[Inline note: Already included in Pictures · nothing added]
  E -- yes --> F[Root added · walk starts in background]
  F --> G[Timeline opens immediately; status pill in title bar: Reading Pictures · 1,204 found]
  G --> H[Items appear by date as metadata lands; thumbnails visible-first]
  H --> I[Status pill → Making thumbnails 63 % → done: check + 'Up to date' for 4 s, then hides]
  I --> J[Timeline with rail; watcher keeps it live]
  J -. drive unplugged .-> K[Items greyed with unplug badge; banner on folder view; search still works]
```

## Steps

| # | Screen | User action | System response |
|---|---|---|---|
| 1 | Onboarding (step 2 of 3: Folders) | Sees the suggested folders (Pictures, Videos, Music, Desktop off) as rows with switches and counts unknown (`—`) | Nothing is scanned until **Continue**. |
| 2 | Onboarding | Clicks **Add folder…** | OS picker (`rfd`). The chosen folder appears as a new row, switched on. |
| 3 | Onboarding → Library | **Continue** | Roots saved; the indexer starts (background, low priority). The Library opens on **Timeline** at once (never wait). |
| 4 | Library / indexing | — | The grid shows the indexing empty state only until the first ~50 items exist (≤ 1 s typical), then items stream in. The **status pill** (title bar end, `chip::status` look: dot + `NOTE` text) reads "Reading Pictures · 1,204 found". Click → a popover with per-root progress (kit `progress::bar`, 6 px), Pause / Resume, and "Skipped 12 files" (list). |
| 5 | Library / timeline | Scrolls while indexing | Nothing moves under the cursor: new items above the viewport are inserted with scroll-anchor correction; sections grow below. The rail's buckets update ≤ 1×/s. |
| 6 | Library | — | Metadata phase done (≥ 2,000 files/s target) → pill "Making thumbnails · 63 %"; visible tiles first. Then "Up to date" with a `SUCCESS` check for 4 s, then the pill hides. |
| 7 | Library / timeline | Drags the rail | Bubble "June 2025", grid jumps (component spec). |

## Edge cases

| Case | Behaviour |
|---|---|
| Folder unreadable | Inline error on the row (not a dialog). Nothing else is affected. |
| Folder already covered by another root, or contains one | Nested: note "Already included in Pictures". Parent of an existing root: the roots merge (the child root row disappears with a note). |
| Huge folder (500k files) | Same flow; the pill shows counts; metadata first. Pause available. |
| Removable drive unplugged during indexing | That root's progress shows "Paused · 'Photos-SSD' disconnected"; other roots continue; resumes automatically when the drive returns (same volume ID). |
| Root offline later | Items stay in the library, greyed (45 %) with an `unplug` badge; the folder view shows the offline empty state banner; search and metadata still work; opening one explains. |
| Network share slow | Throttled walk; the pill says "Reading NAS · slow connection". |
| App closed mid-index | Next start resumes incrementally (size + mtime). A forced kill never corrupts the DB (PLAN Phase 3 exit gate). |
| 0 media files in the folder | Root added; toast "No photos, videos or music found in Downloads"; row stays, with count 0. |
| Hidden / system / `node_modules` folders | Skipped by rule; listed under "Skipped" in the popover with a reason. |

## Keyboard path

Onboarding: `Tab` to **Add folder…** → `Enter` → picker → `Tab` to **Continue** → `Enter`.
Library: `Ctrl+O` = Add folder. `Tab` to the status pill → `Enter` (progress popover) → `Esc`.
Rail: `Tab` to the rail → `↑/↓` months → `Enter` into the grid.
