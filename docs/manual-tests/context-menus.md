# Manual test: right-click menus (first PR)

For the owner, on Windows 11 and Ubuntu (macOS if at hand). About 15 minutes. Spec:
`docs/specs/context-menus-1.md`; design: flow 7 (`docs/design/flows/context-menus.md`), board
`design/canvas/context-menus.png`. Get the test build from CI (`app-build` artifacts) and install
it as in its `README-run.txt`.

You need: a library with one or two folders added (photos, a video, some music), one folder on a
drive you can unplug (or a network share you can disconnect), a film with two audio tracks and
subtitles, and a mouse with a right button (a touchpad's two-finger tap works too). Do every step
once in English and once in Arabic (Settings › General › Language), and once in Daylight and once
in Sapphire.

## Every menu
For each menu below check: the rows are exactly the listed ones, in that order, with a hairline
between groups; each row has an icon; keys show at the end in Latin; nothing is red; the menu opens
at the pointer (its top-left corner; in Arabic its top-right corner, growing left); near the
window's right or bottom edge it flips to the other side instead of getting squashed; a click
outside closes it and does nothing else; Esc closes it and nothing else. On Windows the menu
opens when you release the right button; on Ubuntu and macOS when you press it.

1. **Timeline tile** (a photo): Open · ─ · Show in folder · Open with…. The tile gets a blue ring
   while the menu is open. Open opens the Viewer on that photo. Show in folder opens the file
   manager on its folder (Windows: the file selected). Open with… opens it in your default photo
   app. A video tile says Play instead of Open and opens the Player.
   **Windows:** put a photo named `a,b.png` (with a comma) in a library folder: Open with… opens
   that photo, and Show in folder selects it (nothing else opens or runs).
   **Ubuntu:** rename `xdg-open` away for a moment (or try a file type with no app): a line at
   the window's bottom says so in words with Dismiss; nothing is silent.
2. **Offline tile**: unplug the drive. On one of its tiles Show in folder and Open with… are
   dimmed and do nothing; Open shows the missing-file card.
3. **Folders view**: right-click a subfolder row: Open · ─ · Show in folder. Right-click a root's
   heading (its name and path): Open · ─ · Rescan · ─ · Show in folder · ─ · Remove folder from
   library…. Rescan starts the indexing line. Remove folder from library… asks first, showing the folder's path; Cancel keeps
   it; Remove takes it out of the library and the files stay on disk (check in the file manager).
   On the unplugged root, Rescan and Show in folder are dimmed.
4. **Sidebar**: Timeline and Folders: Add folder… · ─ · Collapse sidebar. Other entries: Collapse
   sidebar only. Settings: no menu.
5. **Search field** (title bar), and the **Settings search** (Ctrl+,): type `beach sunset`,
   select `sunset`, right-click: Cut · Copy · Paste · ─ · Select all. Cut removes it, Paste puts
   it back, Select all selects everything. With nothing selected Cut and Copy are dimmed. Paste
   works with text copied from another app.
6. **Viewer photo**: Actual size · Fit to window · Full screen · ─ · Show in folder · Open with… ·
   ─ · Info. The menu is the glass of the toolbars (light glass in Daylight, dark in Sapphire).
   When fitted, Fit to window is dimmed; after Actual size, Actual size is dimmed. Full screen and
   Info show a check while on. On a broken file's error card the menu is Show in folder alone.
7. **Player picture** (a film expanded): Pause · ─ · Speed ▸ · Audio ▸ · Subtitles ▸ · Full screen
   · ─ · Open file…, on dark glass in both themes. The film keeps playing while the menu is open.
   Hover Speed: the speeds open beside it, 1× marked; pick 1.5×. Audio ▸ lists the tracks (it is
   absent for a film with no audio track); Subtitles ▸ has Off, the tracks and Load file….
8. **Floating player** (collapse a song or a film to the corner): Pause · Previous · Next (song
   only) · ─ · Go to Now playing, which expands it.
9. **Queue row** (Music page, the queue open): Play · Play next · ─ · Remove from queue. Remove
   takes that row out of the queue only; the file stays.

10a. With a tile's menu open, right-click another tile: the first menu closes and the second
    tile's menu opens at the pointer (on every OS). Scroll the wheel with a menu open: the page
    does not scroll. Open the Player's menu and let the film end: Pause turns to Play.

## Keyboard
10. Tab to a Timeline tile, press **Shift+F10** (and the **Menu** key if your keyboard has one):
    its menu opens at the tile's middle with the first row highlighted. ↓ / ↑ move and wrap,
    Home / End jump, typing `s` jumps to Show in folder, Enter picks, Esc closes and the tile
    keeps the focus.
11. In the Player, press Shift+F10: the picture's menu opens in the middle of the window. ↓ to
    Speed, → opens the speeds (← in Arabic), ↓ and Enter picks one; Esc closes the speeds first,
    then the menu, and the Player stays open.
12. In the Viewer, Shift+F10 opens the photo's menu in the middle.

## Speed
13. Right-click quickly on many tiles in a row: each menu appears at once, with no delay or
    flicker; with the menu open and the mouse still, Task Manager / `top` shows Lucidra at ~0 % CPU.

Report any row that is missing, extra, in another order, or that looks different from the board.
