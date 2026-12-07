# Flows (PLAN §16.5)

Step-by-step interaction specs. Each flow names its screens (see [`../screens.md`](../screens.md)),
the user action and system response per step, edge cases (errors, empty, offline drive) and the
keyboard-only path. Keys are defined once in [`../README.md` §10.3](../README.md).

| # | Flow | Review PR |
|---|---|---|
| 1 | [Open a file → view → next](01-open-file-view-next.md) | 1 |
| 2 | [Play a video → picture in picture → back](02-play-video-pip-back.md) | 1 |
| 3 | [Add a folder → indexing progress → timeline](03-add-folder-indexing-timeline.md) | 2 |
| 4 | [Search → save as smart album](04-search-save-smart-album.md) | 2 |
| 5 | [Find duplicates → resolve](05-find-duplicates-resolve.md) | 2 |
| 6 | [Set a wallpaper rule](06-set-wallpaper-rule.md) | 2 |
| 7 | [Right-click (context) menus everywhere](context-menus.md) | context menus (draft, 2026-12-07) |

Shared rules in every flow: no modal spinners; nothing moves under the cursor; every destructive
step goes to Trash with an 8 s Undo toast; no network call unless the user triggered it.
