# Manual test: selection and Move to Trash (docs/specs/selection.md)

On a real window with the GPU renderer (Windows 11, Ubuntu; macOS says "open the Trash" for Undo).
Use a copy of a folder of photos: files really go to the OS trash.

1. **Start.** Timeline: Ctrl-click a photo (Cmd on macOS): it gets the accent outline and check, the
   bar appears at the bottom, the Viewer does not open. Plain-click a tile: it toggles. Click the
   last selected one: the mode ends. Hover a tile with nothing selected: a ring appears at its top
   start corner; press it: the tile is selected.
2. **Range.** Click one tile, Shift-click another far below: everything between is selected, across
   days. Ctrl+A selects all; the bar counts ("12,480 selected"). Day headers say "· 3 selected" and
   offer Select day / Deselect day.
3. **Rectangle.** Press on a gap between tiles and drag: a rectangle selects what it touches. Drag
   with Ctrl held: it adds. Hold the pointer near the top or bottom edge: the grid scrolls and the
   rectangle keeps growing.
4. **Keys.** Tab to a tile; arrows move, Shift+arrows extend, Space toggles, Enter opens, Esc clears.
   While a tile has focus Space does not pause music and the arrows do not seek. Arabic: ← goes on.
5. **Filters.** Select a video, switch the chip to Photos: the video is dropped from the selection.
6. **Trash.** Press Trash (or Delete): the card stands above the bar. Cancel does nothing. Move to
   Trash: the files leave the grid at once and are in the OS trash. Tick "Don't ask again" once:
   the next Trash needs no card; Settings › General brings it back.
7. **Undo.** "N moved to Trash · ˄ · Undo all · ✕" shows for 8 s (not while the pointer is over it
   or the list is open). ˄ opens the last five: Undo on one restores only that file and the count
   falls. Undo all restores the rest. Ctrl/Cmd+Z restores the last delete. Delete in the Viewer
   joins the same toast and stays undoable after the Viewer closes.
8. **Years zoom.** At the Years level there are no checks and a click zooms, as before.
