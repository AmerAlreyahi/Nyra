# Flow 7 — Right-click (context) menus everywhere

Status: **draft for owner review** (2026-12-07). Owner feedback the same day: *"we have no right
click menus — add options in right click menus everywhere like normal apps, literally
everywhere; look at what the useful options are for every normal right-click place."*

Component (look, sizes, keyboard, placement, performance):
[`../components/context-menu.md`](../components/context-menu.md). Canvas board:
`design/canvas/ContextMenus.dc.html`, sheet `design/canvas/context-menus.png`.

## 1. Rules for every menu

1. **One component everywhere** — the kit's style E floating menu (PlayerMenus look). Only rows change.
2. **The selection decides the target** (Explorer + Finder):
   - Outside selection mode, a right-click on a tile or row acts on **that item only**. The item
     gets the focus ring (`media::SELECT_RING`) while the menu is open. The app does **not**
     enter selection mode (Finder's outline ring).
   - In selection mode, a right-click on a **selected** item acts on the **whole selection**. A
     right-click on an **unselected** item replaces the selection with that item, then opens its
     single-item menu (Explorer).
3. **Omitted, not dimmed, until the feature exists.** Every row below names what it **needs**.
   Rows whose feature has not landed are **omitted**, and a menu with no rows left is not shown
   at all (the right-click does nothing, as today). A row whose feature exists but does not apply
   right now is **dimmed** (38 %): "Previous" on the first track, "Actual size" at 100 %,
   "Compare" with one photo. *Owner question 1.*
4. **Order inside every menu:** open / play → view toggles → organise (favourite, rate, tag,
   album) → clipboard → system (show in Explorer, open with) → info → destructive. The
   destructive group is last, after a separator, in danger ink.
5. **Lucidra's safety rules:**
   - Nothing deletes media without an explicit action. The only file-affecting destructive row
     is **Move to Trash** (Lucidra's 30-day trash plus the OS trash per PLAN §6). It always ends
     with an 8 s Undo toast.
   - **Delete permanently…** appears only inside the Trash view, and always asks first.
   - Originals are never overwritten. There is no "Rotate" in the grid: Explorer's grid rotate
     rewrites the file. The Viewer's rotate is a view transform (AC-VIEW-6).
   - No row makes a network call. No "Share", "Search the web", "Upload" or map lookups.
6. **Danger ink only for rows that lose user data:** Move to Trash, Delete permanently, Empty
   Trash, Delete album / smart album. Rows that only remove items from a list are normal ink:
   "Remove from queue", "Remove folder from library" (its files stay on disk, AC-LIB-1).
7. **Plain buttons have no context menu** (Windows convention), with two exceptions:
   - A button that opens a menu (subtitles, audio, speed, ⋯) opens that same menu on right-click (VLC).
   - Back / Forward show the history list (browsers, Explorer).
   Right-button release on a row of an open menu activates the row (Windows and macOS).
8. **Shortcut hints** are the bindings of design spec §10.3, shown in the platform's form
   (macOS: ⌘ for Ctrl, ⌘⌫ for Del, as in Finder). Bindings marked **NEW** are proposed here and
   go to the `?` sheet with the feature.
9. **Labels** name the system file manager per OS:
   - "Show in Explorer" (Windows), "Show in Finder" (macOS), "Show in File Manager" (Linux): VS
     Code's "Reveal in …" family.
   - In-app navigation reads "Go to …".

### Dependency tags ("Needs")

| Tag | What | State (2026-12-07) |
|---|---|---|
| `SHELL` | app shell: title bar, sidebar A, navigation stack, Settings | shipped |
| `VIEW` | image viewer (`docs/specs/image-viewer.md`) | in the branch, CI green |
| `VIDEO` | video player (`docs/specs/video-player.md`) | in the branch, CI green |
| `AUDIO` | audio player: queue, Now playing, docked bar (`docs/specs/audio-player.md`) | in the branch, CI green |
| `LIB-1` | library first slice: Timeline, Folders, roots, rescan, open (`docs/specs/library-1.md`) | being built |
| **`CTX`** | **the context-menu PR itself**: the component, plus glue that only calls code that already exists: Show in Explorer (the Viewer's error-card function), Copy path / name (text clipboard, as the info panel's Copy), Go to folder, Play next / Add to queue (queue API), Reset to default, the text edit menu, scrollbar rows, history list, Copy error details | **this proposal** |
| `SEL` | selection mode and its actions | later (Phase 3) |
| `TRASH` | Lucidra trash, Undo toast, Trash view | later (Phase 3) |
| `FAV` · `RATE` · `TAG` · `ALBUM` · `SMART` · `HIDE` | favourites, rating, tags, albums, smart albums, hidden | later (Phase 3) |
| `RENAME` | rename (F2) | later |
| `CLIP` | copy an image or frame as a picture, copy files as files (Ctrl+C) | later (*owner question 3*) |
| `OPENWITH` | open with the system app | later (*owner question 2*) |
| `MOVE` | move / copy to folder, export | later (Phase 3) |
| `INFO-LIB` | info panel in the Library and Music | later |
| `WALL` · `COMPARE` · `SLIDE` · `DUPES` | wallpaper, compare, slideshow, duplicates | later (Phase 3–4) |
| `PIP` · `ABLOOP` · `SHOT` · `CHAPTERS` · `PLAYLIST` · `VTRANSFORM` | mini player, A-B loop, screenshot, chapter list, video playlist / Up next, video zoom / aspect / rotate | later (video spec out of scope 3–5) |
| `MUSICLIB` | Music library views (artists, albums) | later |
| `SEARCH` | search field, query language, recent searches | later |
| `EXT` | extension actions (SIQE "Enhance…", "Erase objects…", `docs/integrations/siqe.md`) | later (Phase 6); a group just before "info", shown only when an extension provides it (pillar 5) |

Convention codes: **Exp** Windows Explorer · **WPh** Windows Photos · **Finder** · **MPh** macOS
Photos · **Prv** Preview · **QT** QuickTime · **Mus** Apple Music · **VLC** · **mpv** (uosc / mpv.net
menus) · **Spt** Spotify · **GPh** Google Photos · **Imm** Immich · **VSC** VS Code · **Brw**
browsers · **OS-edit** the standard text edit menu of Windows, macOS and GTK.

In the tables, `—` in **Key** means no binding; `────` is a separator.

---

## 2. Window chrome

### 2.1 Title bar (drag area) — custom 48 px bar, ADR 0009

**Windows and Wayland:** the **OS window menu**, not ours. iced `window::show_system_menu` /
winit `show_window_menu`. Windows: Restore, Move, Size, Minimize, Maximize, Close (Alt+F4);
Alt+Space opens it too. Every Windows app does this, and a custom title bar must keep it.
**X11:** our menu with the same rows (Minimize, Maximize / Restore, ────, Close Alt+F4).
**macOS:** none (macOS title bars have no menu). Needs `CTX`.

### 2.2 Back / Forward buttons (title bar)

| # | Item | Key | Enabled when | Needs | From |
|---|---|---|---|---|---|
| 1–10 | The last 10 places in that direction ("Timeline", "Folders › Holiday 2025", "Music"), newest first; the current one marked as the kit's current row | — | always | `CTX` (navigation stack is `SHELL`) | Brw, Exp |

### 2.3 Indexing progress (title bar line + bar)

| # | Item | Key | Enabled when | Needs | From |
|---|---|---|---|---|---|
| 1 | Library settings… | — | always | `CTX` | — |
| 2 | Rescan all folders | — | no scan is running | `CTX` (rescan is `LIB-1`) | Exp "Refresh" |

### 2.4 Window caption buttons (min / max / close)

None (plain buttons). On Windows, hovering Maximize shows the OS snap flyout (ADR 0009).

---

## 3. Sidebar (ADR 0003, nav card)

### 3.1 Item rows

The **common rows** below apply to every item. Item-specific rows go before them.

| # | Item | Key | Enabled when | Needs | From |
|---|---|---|---|---|---|
| a | Open | Enter | not the current page (dimmed when it is) | `CTX` | Finder sidebar |
| ──── | | | | | |
| z | Collapse sidebar / Expand sidebar | Ctrl+B | always | `CTX` (toggle is `SHELL`) | VSC, Outlook |

Item-specific rows (go between *a* and *z*, each group separated):

| Sidebar item | Rows | Needs |
|---|---|---|
| Timeline, Folders | Add folder… (Ctrl+O) · Rescan all folders | `LIB-1` / `CTX` |
| Albums | New album… | `ALBUM` |
| Favorites | Slideshow | `SLIDE` |
| Smart album (pinned row) | Edit query… · Rename… (F2) · Unpin from sidebar · ──── · **Delete smart album…** (danger, Undo toast; no media is touched) | `SMART` |
| Music | Shuffle all · Go to Now playing | `MUSICLIB` / `AUDIO` |
| Videos | Continue watching ▸ (last 5 with a resume point) | later |
| Duplicates | Scan for duplicates | `DUPES` |
| Trash | Restore all · ──── · **Empty Trash…** (danger, asks first) | `TRASH` |
| Storage meter (footer) | Go to Storage | later |
| "+ New smart album", Settings gear | none (buttons) | — |

### 3.2 Group headers (Library, Smart albums, Media, Organise) and empty sidebar space

| # | Item | Key | Enabled when | Needs | From |
|---|---|---|---|---|---|
| 1 | Collapse group / Expand group | — | on a header | `CTX` | VSC, Outlook |
| 2 | Collapse all groups | — | any open | `CTX` | VSC |
| 3 | Expand all groups | — | any closed | `CTX` | VSC |
| ──── | | | | | |
| 4 | Collapse sidebar | Ctrl+B | always | `CTX` | VSC |

Collapsed rail (64 px): the icons give the item menus of 3.1.

---

## 4. Library grid (Timeline, Folders' grid, Albums, Search results)

### 4.1 Single tile — photo

| # | Item | Key | Enabled when | Needs | From |
|---|---|---|---|---|---|
| 1 | Open | Enter | always (offline: opens the missing-file card) | `LIB-1` | all |
| 2 | Quick look | Space | online | later (media_grid) | Finder |
| ──── | | | | | |
| 3 | Add to Favorites / Remove from Favorites | Ctrl+D | always | `FAV` | MPh, GPh, Imm |
| 4 | Rate ▸ (★ 1–5, No rating) | 0–5 | always | `RATE` | WPh, Lightroom |
| 5 | Add tag… | T | always | `TAG` | MPh keywords |
| 6 | Add to album ▸ (5 recent, ────, New album…) | — | always | `ALBUM` | MPh, GPh, Imm |
| ──── | | | | | |
| 7 | Set as wallpaper ▸ (This screen, All screens) | — | online | `WALL` | Exp "Set as desktop background", WPh |
| ──── | | | | | |
| 8 | Copy | Ctrl+C | online | `CLIP` | Exp, Finder (copies the file) |
| 9 | Copy path | Ctrl+Shift+C (NEW; Exp "Copy as path") | always | `CTX` | Exp, Finder ⌥ "Copy as Pathname" |
| ──── | | | | | |
| 10 | Show in Explorer / Finder / File Manager | Shift+Alt+R (NEW, VSC) | online | `CTX` | Exp "Open file location", MPh "Show in Finder" |
| 11 | Go to folder (Lucidra's Folders view at this file) | — | always | `CTX` | MPh "Show in All Photos" |
| 12 | Open with ▸ / Open in default app | — | online | `OPENWITH` | Exp, Finder |
| 13 | Rename… | F2 | online | `RENAME` | Exp, Finder |
| ──── | | | | | |
| 14 | Get info | I | always | `INFO-LIB` | Finder ⌘I, Exp Properties |
| ──── | | | | | |
| 15 | Hide | — | always | `HIDE` | MPh ⌘L |
| 16 | **Move to Trash** | Del | online | `TRASH` | all |

Today this menu shows rows 1, 9, 10 and 11.

### 4.2 Single tile — video

Same as 4.1, with these changes:
- Row 1 is **Play** (Enter).
- After row 1: **Play from beginning**, shown only when a resume point exists (the resume map
  is already in memory, `VIDEO`). Netflix and Plex "Start over".
- Rows 2 and 7 are omitted (no wallpaper from video).
- Row 8 copies the file, not a frame.
- Before row 14: **Mark as watched / unwatched** (later; `is:unwatched`).

### 4.3 Single tile — audio (Folders grid, Music lists later)

| # | Item | Key | Needs | From |
|---|---|---|---|---|
| 1 | Play | Enter | `AUDIO` | Mus, Spt |
| 2 | Play next | Shift+Enter | `CTX` (queue API is `AUDIO`) | Spt, Mus |
| 3 | Add to queue | — | `CTX` | Spt, Mus |
| ──── | | | | |
| 4 | Go to album · Go to artist | — | `MUSICLIB` | Spt, Mus |
| 5 | Add to Favorites | Ctrl+D | `FAV` | Spt "Save to Liked" |
| ──── | | | | |
| 6–8 | Copy path · Show in Explorer · Go to folder | as 4.1 | `CTX` | |
| 9 | Get info | I | `INFO-LIB` | Mus |
| ──── | | | | |
| 10 | **Move to Trash** | Del | `TRASH` | |

### 4.4 Multi-selection (selection mode, N items)

Heading row: "7 ITEMS" (`SECTION` role). The count comes from the selection already held.

| # | Item | Key | Enabled when | Needs | From |
|---|---|---|---|---|---|
| 1 | Open (Viewer with the selection as its sequence) | Enter | any photo / video | `SEL` | Exp opens each; GPh |
| 2 | Play all · Add to queue | — | any audio | `SEL` + `AUDIO` | Spt, Mus |
| 3 | Slideshow | — | ≥ 2 photos | `SLIDE` | MPh, WPh |
| 4 | Compare | — | 2–4 photos (dimmed otherwise) | `COMPARE` | Lightroom |
| ──── | | | | | |
| 5 | Add to Favorites / Remove from Favorites (Remove only when all are favourites) | Ctrl+D | always | `FAV` | MPh, GPh |
| 6 | Rate ▸ · Add tag… (T) · Add to album ▸ | | always | `RATE` `TAG` `ALBUM` | MPh, Imm |
| ──── | | | | | |
| 7 | Copy | Ctrl+C | any online | `CLIP` | Exp |
| 8 | Copy paths (one per line) | Ctrl+Shift+C | always | `SEL` + `CTX` | Exp |
| 9 | Move to folder… · Copy to folder… · Export… | — | any online | `MOVE` | Exp, MPh Export |
| ──── | | | | | |
| 10 | Select all | Ctrl+A | not all selected | `SEL` | Exp |
| 11 | Invert selection | — | always | `SEL` | Exp |
| 12 | Clear selection | Esc | always | `SEL` | GPh |
| ──── | | | | | |
| 13 | Hide | — | always | `HIDE` | MPh |
| 14 | **Move N items to Trash** | Del | any online | `TRASH` | all |

No "Show in Explorer", "Rename" or "Get info" for several items (Explorer offers them for one only).

### 4.5 Timeline section header ("Today · Saturday 6 December · 7 items")

| # | Item | Key | Needs | From |
|---|---|---|---|---|
| 1 | Select day / Deselect day | — | `SEL` | GPh header check, `LibrarySelection.dc.html` |
| 2 | Slideshow from this day | — | `SLIDE` | MPh Memories |
| 3 | Add day to album… | — | `ALBUM` | GPh |

Not shown until `SEL` lands, because no row exists today.

### 4.6 Year rail (Timeline scrollbar)

These are the Windows scrollbar's own rows; the rail is a scrollbar (spec §6.1).

| # | Item | Needs | From |
|---|---|---|---|
| 1 | Scroll here | `CTX` | Windows scrollbars |
| ──── | | | |
| 2 | Newest (top) · Oldest (bottom) | `CTX` | Windows scrollbars ("Top", "Bottom") |

### 4.7 Empty grid space (background of the content card)

| # | Item | Key | Enabled when | Needs | From |
|---|---|---|---|---|---|
| 1 | View ▸ Justified · Square (radio) | G | Timeline | `LIB-1` | Exp "View", Finder "View as" |
| 2 | Show ▸ All media · Photos · Videos (radio, the chips) | — | Timeline | `LIB-1` | Finder "Show View Options" |
| 3 | Sort by ▸ Date taken (newest / oldest), Name, Size | — | | later (LIB-1 out of scope 11) | Exp, Finder |
| 4 | Tile size ▸ Larger (+) · Smaller (−) | + / − | | later (media_grid) | Finder icon size |
| ──── | | | | | |
| 5 | Select all | Ctrl+A | items | `SEL` | Exp, Finder |
| ──── | | | | | |
| 6 | Add folder… | Ctrl+O | always | `LIB-1` | — |
| 7 | Rescan all folders | — | no scan running | `CTX` | Exp "Refresh" |
| ──── | | | | | |
| 8 | Copy path · Show in Explorer (the current folder) | | Folders view only | `CTX` | Exp, Finder |

No "Paste": Lucidra is not a file manager and never copies files into roots.

**Empty state** (no root, `EmptyStates.dc.html`) shows only: Add folder… (Ctrl+O) · Open a file… (`LIB-1`).

---

## 5. Folders view (tree, chips, breadcrumb)

### 5.1 Folder node (tree), subfolder chip

| # | Item | Key | Enabled when | Needs | From |
|---|---|---|---|---|---|
| 1 | Open | Enter | always | `LIB-1` | Exp, Finder |
| 2 | Expand / Collapse | → / ← (mirrored in RTL) | has subfolders | `LIB-1` | Exp tree |
| 3 | Expand all below | — | has subfolders | `CTX` | Exp tree (`*` key), VSC |
| ──── | | | | | |
| 4 | Play music in this folder | — | it holds audio (count already in the snapshot) | `CTX` (folder queueing is `LIB-1` / `AUDIO`) | Mus, VLC "Play folder" |
| 5 | Slideshow | — | it holds photos | `SLIDE` | WPh |
| ──── | | | | | |
| 6 | Copy path | Ctrl+Shift+C | always | `CTX` | Exp |
| 7 | Show in Explorer / Finder / File Manager | Shift+Alt+R | root online | `CTX` | Exp, Finder |
| ──── | | | | | |
| 8 | Hide folder from library | — | | later (exclusions) | GPh "folders to skip" |

### 5.2 Root node (library folder)

Rows 1–3, then Rescan (`LIB-1`), then rows 6–7, then:
- Library settings… (`CTX`)
- ────
- **Remove folder from library…** (`LIB-1`). Normal ink. The confirm line reads "Its files stay
  on disk", per AC-LIB-1.

On an **offline** root, Rescan and Show in Explorer are dimmed (the offline flag is already held).

### 5.3 Breadcrumb segment

Open · ──── · Copy path · Show in Explorer. Needs `CTX` (Exp address bar "Copy address").

---

## 6. Viewer (`Viewer.dc.html`, ADR 0011)

### 6.1 Image (fit or zoomed)

| # | Item | Key | Enabled when | Needs | From |
|---|---|---|---|---|---|
| 1 | Actual size | 1 | zoom ≠ 100 % | `VIEW` | Prv, WPh |
| 2 | Fit to window | 0 | zoom ≠ fit | `VIEW` | Prv, WPh |
| ──── | | | | | |
| 3 | Rotate right | R | image shown | `VIEW` | WPh, Prv |
| 4 | Rotate left | Shift+R | image shown | `VIEW` | WPh, Prv |
| 5 | Flip horizontal | — | image shown | `VIEW` | Prv |
| ──── | | | | | |
| 6 | Add to Favorites / Remove · Rate ▸ · Add tag… · Add to album ▸ | Ctrl+D · 0–5 · T | from the library | `FAV` `RATE` `TAG` `ALBUM` | WPh, MPh |
| ──── | | | | | |
| 7 | Copy image | Ctrl+C | decoded | `CLIP` | WPh, Prv, GPh |
| 8 | Copy path | Ctrl+Shift+C | always | `CTX` | Exp |
| 9 | Set as wallpaper ▸ | — | | `WALL` | WPh "Set as" |
| ──── | | | | | |
| 10 | Show in Explorer / Finder / File Manager | Shift+Alt+R | always | `CTX` | WPh "Open file location", MPh |
| 11 | Open with ▸ | — | | `OPENWITH` | WPh, Prv |
| 12 | Rename… | F2 | | `RENAME` | WPh |
| ──── | | | | | |
| 13 | Slideshow | Space | ≥ 2 images | `SLIDE` | WPh, MPh |
| 14 | Zen mode | Z | always (check when on) | `VIEW` | Lucidra |
| 15 | Full screen | F | always (check when on) | `VIEW` | Prv, WPh |
| 16 | Info | I | always (check when open) | `VIEW` | WPh "File info", Prv ⌘I |
| ──── | | | | | |
| 17 | **Move to Trash** | Del | | `TRASH` | WPh "Delete", MPh |

When the image is **zoomed**, the rows are the same and only their state changes: Actual size
dims at exactly 100 %, and Fit to window becomes enabled. A right-click never pans and never
resets the zoom. The pointer's point stays put, so "Actual size" zooms about the right-click
point (Preview does this).

Today the menu shows rows 1–5, 8, 10, 14–16 (plus their separators).

### 6.2 Stage outside the image (letterbox)

The same menu as 6.1, plus a first group: **Background ▸ Theme · Black · Grey · Checker**
(radio). Needs later (Settings › Viewer, spec out of scope 9).

### 6.3 Viewer toolbar and minimap

| Place | Rows | Needs | From |
|---|---|---|---|
| Toolbar background, or any plain toolbar button | Zen mode (Z, hides the toolbar) · Keyboard shortcuts (?) | `VIEW` | Exp / Office "Hide toolbar" |
| Zoom readout ("100 %") | Zoom ▸ Fit · 25 % · 50 % · 100 % · 200 % · 400 % (radio) | `VIEW` | Prv / Photoshop zoom pop-up |
| ⋯ (More) button | Opens the More menu (same as a left click) | `VIEW` | VLC |
| Minimap | Fit to window (0) · Actual size (1) | `VIEW` | Photoshop Navigator |

### 6.4 Error card ("Can't open this image")

Show in Explorer · Copy path · ──── · Copy error details (`CTX`). The cause text goes to the
clipboard so it can be pasted into a bug report.

---

## 7. Player — video (`Player.dc.html`, `PlayerMenus.dc.html`, ADR 0012)

Chrome stays visible while the menu is open (spec §9.2). The film **keeps playing**: VLC and mpv
do not pause on a right-click.

### 7.1 Video stage

| # | Item | Key | Enabled when | Needs | From |
|---|---|---|---|---|---|
| 1 | Pause / Play | Space | always | `VIDEO` | VLC, mpv, QT |
| ──── | | | | | |
| 2 | Speed ▸ 0.25× … 2× … 4×, Normal (radio) | [ ] \ | always | `VIDEO` | VLC "Playback ▸ Speed", mpv |
| 3 | Audio ▸ tracks (radio) | A | > 0 tracks | `VIDEO` | VLC "Audio ▸ Audio track" |
| 4 | Subtitles ▸ Off, tracks (radio), ────, Load from file… | C | always | `VIDEO` | VLC "Subtitle", mpv |
| 5 | Chapters ▸ | PgUp / PgDn | has chapters | `CHAPTERS` | VLC "Navigation ▸ Chapter" |
| 6 | Video ▸ Zoom · Aspect ratio · Rotate | — | | `VTRANSFORM` | VLC "Video ▸ Aspect ratio / Crop" |
| ──── | | | | | |
| 7 | A-B loop ▸ Set A · Set B · Clear | B | | `ABLOOP` | VLC, mpv `l` |
| 8 | Screenshot · Copy frame | S · Ctrl+C | | `SHOT` | VLC "Take snapshot", mpv `s` |
| ──── | | | | | |
| 9 | Picture in picture | P | | `PIP` | Brw, QT |
| 10 | Full screen | F | always (check when on) | `VIDEO` | all |
| ──── | | | | | |
| 11 | Copy path | Ctrl+Shift+C | always | `CTX` | mpv.net |
| 12 | Show in Explorer / Finder / File Manager | Shift+Alt+R | always | `CTX` | mpv.net "Show in folder" |
| 13 | Open with system player | — | | `OPENWITH` | — |
| ──── | | | | | |
| 14 | **Move to Trash** (stops playback, goes back) | Del | | `TRASH` | — |

The menu uses `CHROME_DARK`, so it is Sapphire in both themes. Today it shows rows 1–4, 10–12.

### 7.2 Scrubber (seek bar)

Its own menu. A plain click still seeks; the menu never seeks.

| # | Item | Needs | From |
|---|---|---|---|
| 1 | Copy time "0:42:10" (the time under the pointer; keyboard: the current time) | `CTX` | YouTube "Copy video URL at current time", without the network |
| ──── | | | |
| 2 | Set loop start here · Set loop end here | `ABLOOP` | VLC A-B |
| 3 | Chapters ▸ | `CHAPTERS` | VLC |

Timecode readout: Show remaining time (toggle, later) · Copy current time (`CTX`). VLC switches
elapsed and remaining on a click.
Volume slider: Mute (M, check) · Volume 100 % (`CTX`).

### 7.3 Subtitle, audio and speed menus (already open menus)

- Right-click on the **CC**, **audio** or **1×** button opens the same menu as a left click (rule 7).
- Right-button release on a row of an open menu activates the row.
- Right-click on the **subtitle text** on the stage: Subtitles ▸ (as 7.1) · Delay ▸ (later; the
  Delay row is dimmed in the current build) · Copy subtitle line (later; needs mpv `sub-text`).

---

## 8. Music (Now playing, queue, docked bar)

### 8.1 Queue row

| # | Item | Key | Enabled when | Needs | From |
|---|---|---|---|---|---|
| 1 | Play (on the current row: Restart track) | Enter | always | `AUDIO` | Spt, Mus |
| 2 | Play next | Shift+Enter | not current, not already next | `AUDIO` | Spt, Mus |
| ──── | | | | | |
| 3 | Move up | Alt+↑ | not first | `AUDIO` | Mus "Up Next" |
| 4 | Move down | Alt+↓ | not last | `AUDIO` | Mus |
| ──── | | | | | |
| 5 | Go to album · Go to artist | — | | `MUSICLIB` | Spt, Mus |
| 6 | Add to Favorites | Ctrl+D | | `FAV` | Spt "Save to your Liked Songs" |
| 7 | Add to playlist ▸ | — | | later | Spt, Mus |
| ──── | | | | | |
| 8 | Copy title and artist ("Title — Artist") | — | always | `CTX` | Spt "Copy song link", without the network |
| 9 | Copy path | Ctrl+Shift+C | always | `CTX` | Mus "Show in Finder" family |
| 10 | Show in Explorer / Finder / File Manager | Shift+Alt+R | always | `CTX` | Mus |
| 11 | Get info | I | | `INFO-LIB` | Mus "Get Info" |
| ──── | | | | | |
| 12 | Remove from queue | Del | always | `AUDIO` | Spt, Mus |

The queue's `⋯` menu was removed from the kit render (audio spec difference); this menu gives
the same actions back without a button.

### 8.2 Queue header / footer ("Up next", "N songs · M min")

| # | Item | Key | Needs | From |
|---|---|---|---|---|
| 1 | Shuffle (check) | Alt+S | `AUDIO` | Spt, Mus |
| 2 | Repeat ▸ Off · All · One (radio) | Alt+R | `AUDIO` | Spt, Mus |
| ──── | | | | |
| 3 | Save queue as playlist… | — | later | Spt, Mus |
| 4 | Clear queue | — | `AUDIO` (normal ink, no files touched) | Spt, Mus |

### 8.3 Now playing — cover art and track title

| # | Item | Key | Needs | From |
|---|---|---|---|---|
| 1 | Pause / Play | Space | `AUDIO` | Mus |
| ──── | | | | |
| 2 | Go to album · Go to artist | — | `MUSICLIB` | Spt, Mus |
| 3 | Add to Favorites | Ctrl+D | `FAV` | Spt, Mus |
| ──── | | | | |
| 4 | Copy cover image | — | `CLIP` | Mus |
| 5 | Copy title and artist | — | `CTX` | Spt |
| 6 | Copy path · Show in Explorer | | `CTX` | Mus |
| 7 | Get info | I | `INFO-LIB` | Mus |

Empty state ("Nothing playing"): Open music… (Ctrl+O), `AUDIO`.

### 8.4 Docked bar (every page except Music)

| # | Item | Key | Enabled when | Needs | From |
|---|---|---|---|---|---|
| 1 | Pause / Play | Space | always | `AUDIO` | Spt mini bar |
| 2 | Previous · Next | Shift+N · N | as the buttons | `AUDIO` | Spt |
| ──── | | | | | |
| 3 | Shuffle (check) · Repeat ▸ | Alt+S · Alt+R | always | `AUDIO` | Spt |
| ──── | | | | | |
| 4 | Go to Now playing | — | always | `AUDIO` | Spt |
| 5 | Copy title and artist · Show in Explorer | | always | `CTX` | Spt, Mus |
| ──── | | | | | |
| 6 | Clear queue (the bar goes away) | — | always | `AUDIO` | Mus "Clear Up Next" |

### 8.5 Mini player window (PiP)

Short form, so it fits a 320 × 180 window: Pause / Play · Back to full player · Close (Esc).
Needs `PIP`.

---

## 9. Settings, info panel and text

### 9.1 Settings rows (`setting_row`: switches, segmented, drop-downs, sliders)

| # | Item | Needs | From |
|---|---|---|---|
| 1 | Reset to default (dimmed when already default; defaults come from `Settings::default()` in memory) | `CTX` | VSC "Reset Setting" |

Library folder rows (Settings › Library) also get:
- Rescan · Copy path · Show in Explorer
- ────
- Remove folder from library… (`LIB-1`, normal ink)

Shortcut rows (Settings › Shortcuts): Change shortcut… · Reset to default · Remove shortcut
(later, when shortcuts become editable). Theme cards, nav rows of Settings: none.

### 9.2 Info panel values (Viewer, later Library)

Copy value (the row's value, e.g. "3840 × 2160", "f/1.8 · 1/250 s · ISO 100"). On the Path row,
also Show in Explorer. Then ──── Copy all info (later). Needs `CTX`; Windows Properties and
Lightroom metadata panels behave this way. Location: Copy coordinates. There is no "Open in
map", because that is a network call (owner rule 4).

### 9.3 Any text input (search field, rename, album name, settings fields)

The standard edit menu (**OS-edit**, same order on Windows, macOS and GTK):

| # | Item | Key | Enabled when | Needs |
|---|---|---|---|---|
| 1 | Undo | Ctrl+Z | | later (iced 0.14's `text_input` has no undo stack) |
| 2 | Redo | Ctrl+Y / Ctrl+Shift+Z (macOS ⇧⌘Z) | | later |
| ──── | | | | |
| 3 | Cut | Ctrl+X | text selected | `CTX` |
| 4 | Copy | Ctrl+C | text selected | `CTX` |
| 5 | Paste | Ctrl+V | always (clipboard not read on open) | `CTX` |
| 6 | Delete | Del | text selected | `CTX` |
| ──── | | | | |
| 7 | Select all | Ctrl+A | field not empty | `CTX` |

- A right-click inside the field puts the caret there first, unless it lands inside the current
  selection (OS behaviour).
- Password fields (Sources, later): Cut and Copy are omitted.
- Read-only text (About, error lines): Copy · Select all.
- Later, Windows' bidi rows for mixed Arabic and English text: **Right-to-left reading order**
  and **Insert Unicode control character ▸** (Win32 edit control), with iced support.

**Search field extras** (before the edit rows, separated): Clear search (Esc) · Recent searches ▸
· Query syntax help. Needs `SEARCH`.

### 9.4 File drop targets

A drop has no right-button variant: winit delivers OS drags (including Explorer's right-drag) as
plain drops, so there is **no drop menu**. The drop does what the specs say (folder → library
root, audio → queue, media → open). Later, possibly: a drop with Ctrl / ⌥ held asks
"Add to library · Open · Play · Cancel", which needs reliable modifier state during an OS drag.
Right-click on the drop overlay: none.

---

## 10. Later views (rows reuse 4.1 plus a first group)

| View | First group | Needs |
|---|---|---|
| Trash tile | Restore · ──── · **Delete permanently…** (Shift+Del, asks first). Rows 8–11 of 4.1 for the original path. Empty Trash view background: Restore all · **Empty Trash…** | `TRASH` |
| Album cover | Open · Slideshow · Rename… (F2) · Set cover from… · ──── · **Delete album…** (Undo toast; media stay) | `ALBUM` |
| Duplicates pair | Keep this one · Keep both · Not a duplicate · ──── · Compare | `DUPES` |
| Wallpapers | Set on screen ▸ · Add to rotation | `WALL` |
| Storage category | Go to items in Library | later |

---

## 11. Keyboard-only path (every place)

1. Tab / arrows put focus on a tile, row, field or the stage.
2. **Shift+F10** or the **Menu** key opens the menu at the focused element, with its first
   enabled row hot (component spec, "Placement").
3. ↓ ↑ move, Home / End jump, letters type-to-select.
4. → (← in RTL) opens a submenu, and ← (→ in RTL) closes it.
5. Enter activates. Esc closes and returns focus to the element.

On macOS, Ctrl+click opens the menu too. Touchpad two-finger tap and secondary click come from
the OS as a right-click on all three systems. **Long-press** (touch) is later.

## 12. RTL

The menu mirrors, opens toward the inside (its top-right corner at the pointer, growing left),
and flips right only when there is no room. Submenus open to the left. Shortcut hints and
timecodes stay LTR Latin. The scrubber menu's times are LTR, because the scrubber never mirrors
(spec §6.2). Example on the board: the grid tile menu in Arabic.

| English | Arabic |
|---|---|
| Open | فتح |
| Add to Favorites | إضافة إلى المفضلة |
| Copy path | نسخ المسار |
| Show in Explorer | إظهار في المستكشف |
| Go to folder | الانتقال إلى المجلد |
| Move to Trash | نقل إلى سلة المهملات |

Final strings go through the i18n table with the PR.

## 13. Edge cases

- **Item vanishes while the menu is open** (rescan removes it, a drive unplugs): the menu stays
  open. Activating a row then gives the friendly error card or toast ("This file is no longer
  there"), never a crash.
- **Selection changes underneath** (scan adds items): the menu acts on the selection captured
  when it opened. The heading count does not change while it is open.
- **Offline drive:** Open still shows the missing-file card. Rows that need the file (Copy, Show
  in Explorer, Move to Trash, Set as wallpaper) are dimmed from the offline flag already held.
  Copy path stays enabled.
- **Right-click during a scrub, drag or rubber band:** ignored until the button is released.
- **Window narrower than the menu** (≤ 320 px mini player): the short form, scrolling if needed.
- **Two menus never stack:** opening one closes the other.

## 14. What lands first (the `CTX` PR), and its acceptance criteria

The first PR builds the component and the rows tagged `SHELL`, `VIEW`, `VIDEO`, `AUDIO`,
`LIB-1` and `CTX` above. It omits every other row. Proposed criteria for its spec
(`docs/specs/context-menus.md`):

- **AC-CTX-1** Every place in §2–§9 that has at least one row today opens its menu on
  right-click, Shift+F10 and the Menu key, with the rows in the order listed. A test per place
  checks the order.
- **AC-CTX-2** Rule 2 (target): a right-click acts on the clicked item outside selection mode,
  and never changes the selection or the mode.
- **AC-CTX-3** Placement: the menu flips at all four edges and stays 8 px inside. RTL mirrors.
  Submenus open beside their row. Goldens: Daylight + Sapphire × LTR + RTL for the grid tile,
  viewer, video stage, queue row, sidebar item and text field menus, compared with this board.
- **AC-CTX-4** Keyboard: arrows wrap, dimmed rows are reachable but inert, type-to-select, → / ←
  submenus (mirrored in RTL), Esc returns focus to the opener.
- **AC-CTX-5** Performance: opening runs no disk, SQLite or clipboard read. A test with a
  counting I/O shim checks this. Open-to-frame ≤ 16 ms with 100k items in the catalog. Idle CPU
  is 0 with a menu open after its animation.
- **AC-CTX-6** Safety: no row deletes or rewrites a file. "Remove folder from library" leaves
  the files on disk (test).

## 15. Questions for the owner

1. **Omitted or dimmed for features that are not built yet?** The proposal omits them, so a menu
   shows only what works today. The Viewer toolbar currently dims its future buttons, so the two
   differ. Menus have no layout to keep stable, so omitting costs nothing. Dimming would show the
   roadmap, but it would also show many dead rows.
2. **"Open with" another app.**
   - (a) one row, "Open in default app", which hands the file to the OS default;
   - (b) a submenu of installed apps, like Explorer and Finder. It needs a per-OS lookup on a
     worker thread when the submenu opens;
   - (c) neither.
   The recommendation is (a) first.
3. **What Ctrl+C / "Copy" copies on a tile.** Explorer copies the file, so it can be pasted into
   a folder or an e-mail. Photos apps copy the picture, so it can be pasted into a document. The
   proposal: in the grid, "Copy" copies the **file**; in the Viewer, "Copy image" copies the
   **picture**; both offer "Copy path". Or both in both places?
4. **Danger ink.** The proposal colours Move to Trash, Empty Trash and Delete in red (as the
   selection bar's red "Trash" on the approved Library board). Windows and macOS menus use no
   red, and the kit's tray menu does not either ("Quit is no different"). Keep red, or use plain
   ink?
5. **Icons in menus.** The proposal puts a 16 px glyph on every row, as in Windows 11 and the
   kit's Snip More menu. macOS context menus and the Player's track menus have none. Keep icons,
   or text only, as in PlayerMenus?
