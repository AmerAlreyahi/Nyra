# Manual test: glass menus over the library, and the soft fades

For the owner, on Windows 11 (the 2880 × 1800 laptop at 200 %) and Ubuntu. About 10 minutes.
Decisions: ADR 0008 amendment 2026-12-12 (snapshot glass), ADR 0014 (subtree fade); spike
`spikes/glass-snapshot/RESULTS.md`. Renders made on a software GPU: `docs/design/glass/library-menu-*`
and `viewer-chrome-fade-out-*`.

## A. Glass menus over the app's own surfaces
1. Library › Timeline with thumbnails. Right-click a photo.
2. Check: the menu is **glass** (the thumbnails under it show through frosted, like the Viewer's
   toolbar over a photo), light glass with dark text in Daylight, dark glass in a dark theme. No
   ghost of the menu itself inside the glass; nothing else on the page changes.
3. Right-click the sidebar, a folder, the search field: the same.
4. Settings › Appearance › Reduce transparency **on**: the menus are the flat card again. Off.
5. Start with `--tiny-skia`: flat card (the CPU renderer has no glass).
6. Feel: does opening a menu hitch? (The snapshot is taken once when it opens.) Note the GPU.

## B. Soft fades (Settings › Appearance › Reduce motion **off**)
1. Right-click a photo: the menu **fades in** (~0.14 s, a slight growth from the pointer). Press
   Esc or click outside: it **fades out** (~0.1 s) and the page answers clicks at once. Choose an
   item: the menu is gone **at once**.
2. Open a photo; keep the mouse still 2 s: the chrome **fades out** (~0.18 s). Move the mouse: it
   **fades in** (~0.15 s). Opening and closing the Viewer: the chrome comes and goes with the page,
   no fade.
3. Play a video: the same for the Player's chrome. Open Up next: the panel fades and slides in;
   close it: it fades out.
4. Play a song from the library: the floating player rises and fades in.
5. Reduce motion **on**: everything above happens at once. `--tiny-skia`: at once.
6. Idle: with a menu open and still, and with the chrome hidden, Task Manager / `top` shows ~0 %
   CPU for Lucidra.
