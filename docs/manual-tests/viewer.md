# Manual test: the image viewer

For the owner, on Windows 11 and Ubuntu (macOS if at hand). About 20 minutes. Spec:
`docs/specs/image-viewer.md`; pipeline: ADR 0011. Get the test build from CI (`app-build`
artifacts, `docs/STATUS.md`) and install it as in its `README-run.txt`.

You need: a folder of camera or phone photos (JPEG, ideally 24 MP or more, some taken in portrait
so they carry an EXIF orientation), a PNG with transparency, a WebP, a GIF, an SVG, a JXL if you
have one, a file with an Arabic name, a broken file (rename a `.txt` to `broken.jpg`) and an empty
file (`empty.jpg`, 0 bytes). Keep a stopwatch (or a phone's slow-motion video) for the timings.

## Open
1. **Windows "Open with"**: install `Lucidra-Setup-x64.exe`. Right-click a JPEG in Explorer →
   Open with → Lucidra is listed (also for PNG, WebP, GIF, BMP, TIFF, ICO, TGA, QOI, JXL, SVG).
   Your default photo app is unchanged. Pick Lucidra: the window opens on the photo, sharp, with
   the title pill `name 3 / 128` (its place in the folder).
   MSIX: install it (`docs/manual-tests/shell.md` C), the same Open with entry appears.
2. **Ubuntu**: `./lucidra-x86_64.AppImage ~/Pictures/IMG_0001.jpg` opens it; a folder path opens
   its first image. (Desktop "Open with" needs the AppImage integrated, e.g. Gear Lever.)
3. From the library, **Ctrl+O**: the dialog's first filter is "Images and music"; pick a photo:
   the Viewer opens; pick a song: the player plays it as before.
4. Drag a photo from Explorer / Files onto the window: it opens in the Viewer.
5. `lucidra --self-test-image <a photo>` in a terminal prints the steps with `PERF` times and exits
   0 (`echo $?` / `$LASTEXITCODE`); on `broken.jpg` it exits 1 with the reason.

## Look and speed
6. Open a 24 MP JPEG from Explorer with Lucidra closed: the photo is visible and sharp at once
   (target ≤ 150 ms after the window appears; a soft placeholder first is fine, a spinner is not).
   Note the time you see.
7. Hold → for a few seconds, then let go: each step shows a picture at once (no blank frames); the
   one you stop on becomes sharp. Press ← and → slowly: the neighbours appear instantly
   (≤ 16 ms: no visible load).
7b. **Upload burst on a real GPU** (breaker 10; on lavapipe the stage went blank for ~1.2 s and
   RSS reached 1.2 GB after 60 fast → presses, clean with `--tiny-skia`): open a folder of 60+
   6–24 MP JPEGs, press → about 60 times as fast as you can, then stop. Expected: the photo you
   stop on shows within a moment (no blank stage for more than a few frames); Task Manager /
   `top` shows Lucidra's CPU back to ~0 % within 1 s and its memory (RAM, and GPU memory in Task
   Manager › Performance › GPU) settling under ~400 MB. Note the peak RAM / GPU memory and how
   long the stage stays blank, if at all.
8. Home / End go to the first / last photo; at the last one → does nothing and the › edge button
   is dimmed. Arabic UI (Settings › Appearance › Language): ← goes to the next photo.
9. Portrait photos (EXIF orientation 6/8) stand upright. A PNG with transparency shows on the
   checkerboard.

## Zoom, pan, rotate
10. Wheel over a detail: it zooms about the pointer; the readout shows `100%` etc. `+` / `−`
    step, `0` fits, `1` is 100 % (real pixels), `2` is 200 %. Click the readout: Fit, Fill, 100 %,
    200 %.
11. Double-click: 100 % at that point; double-click again: fit. Drag to pan: the image never
    leaves a gap at the edges. The minimap (bottom corner) marks the part in view.
12. At 100 % or more the photo becomes fully sharp after a moment (the full-resolution decode).
13. R / Shift+R turn the view; the flip button mirrors it. Nothing is written to the file (check
    its modified time in Explorer / Files).

## Chrome, zen, fullscreen, info
14. Leave the mouse still for 2 s: the toolbar, top bar and the pointer hide; move it: they come
    back. With the pointer over the toolbar they never hide.
15. `Z`: zen (no chrome even when moving); moving to the bottom edge, `Z` or `Esc` ends it.
    `F`: fullscreen; `Esc` leaves it. `Esc` never closes the Viewer; `Alt+←` or the back button
    returns to the library.
16. `I`: the info panel: name, histogram, File (taken, size, path with copy), Camera (model,
    exposure, focal length), Location (coordinates) for a phone photo with GPS. `Shift+I` docks it
    (the photo refits beside it). Close and reopen Lucidra: the panel is as you left it.
17. Task Manager / `top`: with the Viewer open and the mouse still, Lucidra uses 0 % CPU once the
    chrome has hidden.

## Errors
18. Open `broken.jpg`: "Can't open this image" card with "Show in folder" (opens Explorer / Files
    on it); ← / → still work. `empty.jpg` the same. A `.txt` opened with Lucidra from a terminal:
    "Lucidra can't show .txt files yet".

Report: the times from steps 6 and 7, anything that blinked, jumped or looked different from the
design renders (`design/screens/viewer-*`), and the machine (CPU, GPU, display scale).
