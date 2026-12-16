# Flow 5 — Find duplicates → resolve

Screens: **Organise / duplicates (scan)**, **Organise / duplicates review** (group list +
compare), **Organise / duplicates done**. Components:
[compare_view](../components/compare_view.md), [media_grid](../components/media_grid.md),
[empty_state](../components/empty_state.md). Phase 4 (rendered in review PR 2).

```mermaid
flowchart TD
  A[Sidebar › Organise › Duplicates] --> B{Scanned before?}
  B -- no --> C[Intro: Find exact and similar copies · Similarity: Exact / Very similar / Similar · Scan]
  B -- yes --> R[Review with last results · Scan again]
  C --> D[Scan runs in background · progress pill · results stream in as groups]
  D --> R
  R --> E[Group list start side · compare on the rest · Best auto-picked]
  E --> F{User decision per group}
  F -- Keep best Enter --> G[Others marked 'Will move to trash' · next group]
  F -- Keep A/B... --> G
  F -- Keep all / Not duplicates --> H[Group dismissed and remembered]
  F -- Auto-resolve all exact --> I[Confirm dialog: Move 1,204 files 3.2 GB to Trash?]
  G --> J[Apply on 'Review done' or per group immediately per setting]
  I --> J
  J --> K[Files moved to Lucidra Trash 30 days · toast Undo · Done: Freed 3.2 GB]
  D -. none found .-> Z[Empty state: No duplicates found · Checked 12,408 items]
```

## Steps

| # | Screen | User action | System response |
|---|---|---|---|
| 1 | Organise / duplicates intro | Opens **Duplicates** | A centred card: what it does, the similarity segmented control (Exact · Very similar · Similar; default Very similar = pHash distance ≤ 6), scope (All folders / choose), **Scan**. |
| 2 | Scan | **Scan** | The view turns into the review layout at once; groups stream in as found (exact by hash first, then near by pHash/BK-tree). Status pill: "Comparing · 8,120 / 12,408". Cancel available. |
| 3 | Review | — | Start side: group list (380 wide card, rows with 2–4 tiny thumbs, count, "save 12 MB"). Header: "214 groups · 3.2 GB can be freed". End side: [compare_view](../components/compare_view.md) of the selected group, **Best** chip on the auto-pick (highest resolution → largest file → oldest date). |
| 4 | Review | Presses **Enter** (Keep best) | The others in the group get a "Will move to trash" badge; the list row shows a check; focus moves to the next group. Nothing is deleted yet. |
| 5 | Review | Presses **K** then **B** (keep B instead) | Marks flip. |
| 6 | Review | Presses **N** ("Not duplicates") | The group is dismissed and remembered (it will not come back on rescan). |
| 7 | Review | Clicks **Apply (31 groups)** in the header | Confirm (kit `modal`): "Move 58 files (412 MB) to Trash? You can restore them for 30 days." **Move to Trash** (danger-edged button) / Cancel. |
| 8 | Done | Confirms | Files go to Lucidra's Trash (soft delete, PLAN §6); albums referencing them switch to the kept copy (metadata like rating/tags/albums is **merged** into the kept one). Toast "Moved 58 files · Undo" (8 s). Header: "Freed 412 MB". |

## Edge cases

| Case | Behaviour |
|---|---|
| No duplicates | Empty state "No duplicates found · Checked 12,408 items" + Scan again / Change similarity. |
| A file in a group is on an offline drive | It is shown greyed with `unplug`; it can be kept but not trashed (the action is disabled with the reason). |
| Same file reached through two paths (same asset, two `asset_paths`) | Not a duplicate group: shown as one asset with "2 locations" in the info panel (identity is the content hash). |
| Burst / similar shots (not duplicates) | "Similar" level may group them; **N** dismisses. Bursts are better handled by stacks (Phase 4). |
| Files changed on disk since the scan | Re-verified before trashing; changed files are skipped with a note. |
| Very large result set (10k groups) | Virtualised list; "Auto-resolve all exact" is offered only for **exact** (identical hash) groups. |
| Undo after apply | Restores all files from Lucidra Trash to their original paths and un-merges metadata. |

## Keyboard path

`Tab` to **Scan** → `Enter` → (results) → `↓/↑` groups → `Enter` keep best → … → `Ctrl+1/2`
focus panes, `+`/`−` synced zoom → `K` `B` → `N` → `Tab` to **Apply** → `Enter` → the modal
opens with focus on Cancel (kit `focus::CANCEL`, so a stray Enter is safe) → `Tab` → Move to
Trash → `Enter`.
