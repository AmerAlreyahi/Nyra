# Manual test: the library, first slice

For the owner, on Windows 11 and Ubuntu (macOS if at hand). About 25 minutes. Spec:
`docs/specs/library-1.md`; storage and threads: ADR 0013. Get the test build from CI (`app-build`
artifacts, `docs/STATUS.md`) and install it as in its `README-run.txt`.

You need: your real Pictures folder (or any folder with a few thousand photos and some videos), a
USB stick or external drive with a folder of photos, a folder whose name is Arabic, a few songs with
embedded covers, a text file renamed `broken.jpg`, an empty file `empty.jpg`. A stopwatch (or a
phone's slow-motion video) for the timings; Task Manager / System Monitor for CPU and memory.

## First run
1. Start Lucidra with no library yet. Timeline shows **Add a folder to start** with **Add folder…**,
   **Open a file…** and "Or drop a folder anywhere in this window". Folders shows the same. No
   spinner, no flash of anything else.
2. Press **Add folder…**, pick your Pictures folder. The title bar shows
   `Indexing 1 of 1 folders · N %` with a bar; tiles appear while it works (the grid refreshes about
   once a second). Note how long it takes until the line goes, and how many items the sidebar's
   Timeline count shows. Nothing in Pictures is copied, moved or changed (check a file's modified
   date).
3. While it indexes, scroll the Timeline fast up and down: it stays smooth; thumbnails fill in on
   screen first. The window never freezes.

## Timeline
4. Sections by day: `Today`, `Yesterday`, a weekday for this week, then dates; each with
   `<weekday> <day> <month> · N items` (this week) or `N items`. Newest first.
5. **Justified / Square** (top right) switches the grid; quit and restart: it is remembered.
6. Chips **All media · Photos · Videos** filter the grid.
7. The year rail at the right (left in Arabic): years at their places, the accent thumb follows
   the scroll; click a year: the grid jumps there.
8. A video tile shows a film glyph and `▶ 0:42` (MP4 / MOV; MKV has no duration yet).
9. Click a photo: the Viewer opens on it; ← / → step through the Timeline's photos in order. Esc /
   Back: the grid is where it was. Click a video: the Player opens.
10. Tab reaches the tiles on screen; Enter on a focused tile opens it.

## Folders
11. Folders shows each library folder as a heading (name, path, a green **Online**) and its folders
    as on disk (newest first), counts at the end, ▸ / ▾ to open and close. Pick a folder: the
    breadcrumb, `N items · size · Date taken ↓`, its subfolders as chips (click one: it opens), its
    own files in a grid with names under them. Click a song: it plays (the folder's songs queued).

## Settings › Library
12. Settings (gear) › Library: LIBRARY FOLDERS lists the folder with `N items · up to date`.
    **Rescan**: the title bar's line shows again and goes quickly (only changes are read).
13. Add the same folder again, a folder inside it, and its parent: each is refused with a line
    saying why; nothing else changes. Add a file (if the dialog allows): refused.
14. Add the USB drive's folder; let it index. Quit Lucidra, unplug the drive, start Lucidra: its
    tiles are dimmed, Folders shows **Offline** (amber), Settings says `Offline · drive not
    connected · N items kept`, its Rescan is dimmed. Click a dimmed photo: the Viewer's "can't open"
    card. Plug it back in, press Rescan on another folder or restart: Online again, same items.
15. **Remove** the USB folder: its items leave the Timeline; the files on the drive are untouched.
16. Turn **Skip hidden and system folders** off, rescan: folders starting with `.` are indexed too.
17. Thumbnail cache size: pick 1 GB; `… used of 1 GB`. **Clear**: the line says 0 B used; scroll the
    Timeline: thumbnails are made again.
18. Drop a folder from Explorer / Files onto the Timeline: it is added and indexed.

## Robustness
19. While the first big folder indexes, kill Lucidra (Task Manager → End task / `kill -9`). Start it
    again: no error, the Timeline shows what was indexed, and the scan finishes.
20. `broken.jpg` and `empty.jpg` in an indexed folder: indexing does not stop; their tiles show a
    picture glyph.
21. An Arabic folder name and file names show and open.

## Look, language, numbers
22. Switch to Arabic (Settings › Appearance › Language): everything mirrors (sidebar right, rail
    left, chips and breadcrumb right to left); numbers and paths stay left to right.
23. Daylight and Sapphire both read well.
24. After indexing is done and nothing moves: CPU ~0 % for a minute; note the memory (target: the
    idle-RAM budget of 80 MB is for the Viewer alone; write what you see with N items).
25. Note the cold start with the library: from the double-click to the window (should not feel
    slower than before).
