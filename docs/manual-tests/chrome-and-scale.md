# Manual test: one floating widget with Liquid Glass, and Interface size

For the owner, on Windows 11 (the 2880 × 1800 laptop at 200 % and the 1920 × 1080 monitor at
100 %) and Ubuntu. About 15 minutes. Spec: `docs/specs/chrome-and-scale.md`; ADR 0008 (amended
2026-12-07). Get the test build from CI (`app-build` artifacts) and install it as usual. Renders
of what to expect: `docs/design/glass/` (made on a software GPU: your GPU draws the same).

You need: a bright photo (snow, sky), a dark photo (night), a 1080p video.

## A. One look for every floating widget (Viewer)
1. Open the bright photo. Move the mouse so the chrome shows.
2. Check: the back button, the title pill, the window buttons, the previous / next buttons and the
   bottom toolbar are **the same widget**: same height (the round buttons are as tall as the
   pills and the toolbar), same full roundness, same thin edge, same distance from the window's
   edges. The toolbar is **one** bar; its groups are parted by thin vertical lines (no separate
   pills inside it).
3. Zoom in (`+` twice): the minimap at the bottom corner has the same glass, edge and corner.
4. Press `I`: the info panel floats over the photo on the same glass (corner, edge, inset). There
   is no dock button any more, and `Shift+I` does nothing.
5. Hover the back arrow, the previous / next buttons, zoom − / +, the window buttons and the info
   panel's ×: **no tooltip** appears. Rotate, Flip, Info … still show theirs with the shortcut.

## B. Real Liquid Glass, not dimming
1. With the bright photo: look at the toolbar and the title pill. The photo behind them is
   **frosted** (soft, blurred) and **bent at the rim** (lines of the photo curve into the edge), with
   a lit rim — not a flat dark see-through tint. Compare with Settings › Appearance › Motion ›
   **Reduce transparency: On** (the flat panel), then turn it Off again.
2. Pan the zoomed photo (drag): the glass follows what is under it, smoothly.
3. Dark theme (Settings › Appearance › Mode › Dark): the glass is **dark** with white labels.
   Light theme (Mode › Light): the glass is **light** (white frost) with dark labels. Check the
   labels read well over the bright and the dark photo in both.
4. Open the video: the back button, window buttons, the controls card and its menus (subtitles,
   audio, speed) are the same glass (dark in both themes); the moving film shows through them
   frosted while it plays.
5. Watch for 1 minute: no stutter compared with Reduce transparency on. Task Manager → GPU: note
   the "3D" % with glass on and with it off while the video plays (write both numbers here).
6. Leave the photo still with the mouse outside the window for 30 s: CPU and GPU near 0 %.
7. `lucidra --tiny-skia photo.jpg`: the chrome is the flat panel (same shapes), nothing breaks.

## C. Interface size follows the screen (the two-monitor case)
1. Settings › Appearance › **Interface size** shows **Auto** chosen, with its percent beside it.
2. On the laptop alone (2880 × 1800 at 200 % = 1440 × 900 logical): Auto reads **100 %**.
3. Move the window to the 1920 × 1080 monitor at 100 %: as it arrives, the whole UI grows a step
   (Auto reads **120 %**); the toolbar takes about the same share of the screen as on the laptop
   (hold a ruler or compare photos: the 44 px bar ≈ 4.9 % of the screen height on both).
4. Move it back: it returns to 100 %. Text stays crisp on both (no blur from scaling).
5. Pick **110 %**: the size stays 110 % on both monitors. Pick Auto again.
6. Quit on the monitor and start again: the window opens on it at the same size and position,
   already at 120 % (no jump after it appears).
7. Arabic (Settings › Language): the Interface size rows and Reduce transparency read in Arabic,
   right to left.

Report: A–C pass/fail per step, the GPU % numbers from B5, and any glass that looks wrong (a
seam, a dark edge, a label hard to read) with a screenshot.
