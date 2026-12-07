# Flow 7: Right-click (context) menus

Status: **draft for owner review, revision 2** (2026-12-07).

The owner asked twice:
1. "We have no right click menus. Add options in right click menus everywhere, like normal apps."
2. "Don't only assume things. Look at popular open-source media players to see the behaviour and
   actions for each part. Make them more consistent, show the real Liquid Glass, use soft and
   elegant motion, and don't over-exaggerate."

This revision sets every row from what the open-source apps in §2 actually ship, read from their
source code. A row is kept only when **most** of the apps that have a menu in that place offer
it, or when the consistency rule in §1.3 requires it. Everything else is cut. Menus are short:
the longest one has 9 rows.

Related documents:
- Component (glass look, sizes, keyboard, placement, performance):
  [`../components/context-menu.md`](../components/context-menu.md).
- Motion: [`../motion.md`](../motion.md).
- Canvas board: `design/canvas/ContextMenus.dc.html`.
- Rendered sheet: `design/canvas/context-menus.png`.

## 1. Rules for every menu

### 1.1 One fixed group order

Every menu uses the same groups, always in this order. Empty groups vanish, and so do their
separators.

| # | Group | Holds |
|---|---|---|
| 1 | **Primary** | Open, Play, Pause, Previous, Next, Play next, Add to queue |
| 2 | **Playback / View** | Speed, Audio, Subtitles, Chapters, Video, Actual size, Fit to window, Full screen, Screenshot, View, Sort by |
| 3 | **Organise** | Add tags…, Rate, Rename…, Add to playlist |
| 4 | **Copy** | Copy, Copy image |
| 5 | **Locate** | Show in folder, Open with…, Open file…, Go to artist, Go to Now playing |
| 6 | **Info** | Info |
| 7 | **Destructive** | Move to Trash, Restore, Delete permanently…, Remove from queue, Remove folder from library… |

### 1.2 Shared vocabulary

The same action always has the same label, key and icon, in every place it appears. Keys come
from design spec §10.3. Icons are Lucide names.

| Action | Label (EN) | Label (AR) | Key | Icon | Group |
|---|---|---|---|---|---|
| Open an item | Open | فتح | Enter | `arrow-up-right` | Primary |
| Play an item, or resume | Play | تشغيل | Enter (Space while playing) | `play` | Primary |
| Pause | Pause | إيقاف مؤقت | Space | `pause` | Primary |
| Previous / next item | Previous · Next | السابق · التالي | Shift+N · N | `skip-back` · `skip-forward` | Primary |
| Queue after the current track | Play next | تشغيل التالي | Shift+Enter | `list-start` | Primary |
| Queue at the end | Add to queue | إضافة إلى قائمة الانتظار | — | `list-plus` | Primary |
| Speed | Speed ▸ | السرعة | `[` `]` `\` | `gauge` | Playback / View |
| Audio track | Audio ▸ | الصوت | A | `audio-lines` | Playback / View |
| Subtitle track | Subtitles ▸ | الترجمة | C | `captions` | Playback / View |
| Chapters | Chapters ▸ | الفصول | PgUp / PgDn | `bookmark` | Playback / View |
| Zoom, aspect, rotate the video | Video ▸ | الفيديو | — | `film` | Playback / View |
| Zoom to 100 % | Actual size | الحجم الفعلي | 1 | `zoom-in` | Playback / View |
| Zoom to fit | Fit to window | ملاءمة النافذة | 0 | `scan` | Playback / View |
| Full screen (check when on) | Full screen | ملء الشاشة | F | `maximize` | Playback / View |
| Video frame to a file | Screenshot | لقطة شاشة | S | `camera` | Playback / View |
| Grid layout | View ▸ | العرض | G | `layout-grid` | Playback / View |
| Sort order | Sort by ▸ | ترتيب حسب | — | `arrow-up-down` | Playback / View |
| Tags | Add tags… | إضافة وسوم… | T | `tag` | Organise |
| Rating | Rate ▸ | تقييم | 0–5 | `star` | Organise |
| Rename | Rename… | إعادة تسمية… | F2 | `pencil` | Organise |
| Playlist | Add to playlist ▸ | إضافة إلى قائمة تشغيل | — | `list-music` | Organise |
| Copy the file(s) (grid, rows) | Copy | نسخ | Ctrl+C | `copy` | Copy |
| Copy the picture (Viewer) | Copy image | نسخ الصورة | Ctrl+C | `copy` | Copy |
| Reveal in the system file manager | Show in folder | إظهار في المجلد | — | `folder-open` | Locate |
| Another application | Open with… | فتح باستخدام… | — | `app-window` | Locate |
| Open a file into the player | Open file… | فتح ملف… | Ctrl+O | `file` | Locate |
| In-app navigation | Go to artist · Go to Now playing | الانتقال إلى الفنان · الانتقال إلى قيد التشغيل | — | `user` · `disc-3` | Locate |
| Metadata | Info | معلومات | I | `info` | Info |
| Send to the trash | Move to Trash | نقل إلى سلة المهملات | Del | `trash-2` | Destructive |
| Undo a trashing (Trash view) | Restore | استعادة | — | `archive-restore` | Destructive |
| Remove from disk (Trash view only) | Delete permanently… | حذف نهائي… | Shift+Del | `trash-2` | Destructive |
| Take out of the queue | Remove from queue | إزالة من قائمة الانتظار | Del | `x` | Destructive |
| Stop indexing a root | Remove folder from library… | إزالة المجلد من المكتبة… | — | `folder-minus` | Destructive |

Wording rules:
- **One label on every OS.** It is "Show in folder" (as in qimgv), not "Explorer", "Finder" or
  "File Manager".
- "…" means a dialog follows.
- **Copy** copies the **file**, as Gwenview, digiKam and qimgv do in their file views. The
  Viewer's **Copy image** copies the **picture**, as nomacs ("Copy buffer") and Immich ("Copy")
  do. It uses the same key and icon.
- Labels are always fixed strings. No file name is ever put into a label.

### 1.3 Behaviour rules

1. **The target follows the selection** (Gwenview, digiKam and Shotwell all act on the
   selection):
   - Outside selection mode, a right-click acts on that one item. It gets the focus ring while
     the menu is open, and selection mode is not entered.
   - In selection mode, a right-click on a selected item acts on the whole selection.
   - A right-click on an unselected item replaces the selection with that item.
2. **Omitted until it exists.** A row whose feature has not landed is omitted. If no row is left,
   the menu is not shown. A row that exists but does not apply right now is dimmed (*owner
   question 1*).
3. **Consistency beats presence.** An action that is kept appears with the same label, key, icon
   and group everywhere (§1.2). Places that share an object share rows: every *file item* offers
   the same Locate / Info / Destructive tail.
4. **Restraint:**
   - No row that most reference apps lack: no "Copy path", no "Go to folder", no history list,
     no "Reset to default", no scrollbar menus.
   - No menu on plain buttons.
   - No tooltips repeating a familiar control (design spec §1.4 "Restraint").
5. **Buttons that already open a menu** (subtitles, audio track, speed) open that same menu on
   right-click (mpv OSC: `audio_track_mbtn_right_command` and `sub_track_mbtn_right_command` in
   `player/lua/osc.lua`).
6. **Safety (Lucidra):**
   - The only file-affecting destructive row is Move to Trash, with an 8 s Undo toast.
   - Delete permanently… appears only in the Trash view, and always asks first (Gwenview shows
     Restore and Delete only inside `trash:`, in `thumbnailviewhelper.cpp`).
   - No row rewrites a file. Lucidra has no grid "Rotate", although digiKam has one.
   - No row makes a network call: no Share, Download or Copy stream URL, even though Jellyfin
     and Immich have them.
7. **Ink:** every row uses plain ink, destructive rows included. None of the reference apps
   colours menu rows; they are all plain Qt or GTK menus. The Trash group is set apart by its
   position (last, after a separator) and by its icon.
8. **Icons on every row,** as the Qt apps show them: VLC, Gwenview, digiKam and Strawberry set
   icons on their actions. The GTK apps (Shotwell, Rhythmbox) use text only.

### 1.4 Dependency tags ("Needs")

| Tag | What | State (2026-12-07) |
|---|---|---|
| `SHELL` · `VIEW` · `VIDEO` · `AUDIO` | shell, image viewer, video player, audio player | in the branch |
| `LIB-1` | library first slice (Timeline, Folders, roots, rescan) | being built |
| **`CTX`** | the context-menu PR: the component, plus glue to code that already exists (Show in folder is the Viewer error card's function; Play next is the queue API; the text edit menu) | this proposal |
| `SEL` · `TRASH` · `TAG` · `RATE` · `RENAME` · `CLIP` · `OPENWITH` · `INFO-LIB` · `PLAYLIST` · `CHAPTERS` · `VTRANSFORM` · `SHOT` · `MUSICLIB` | later features (Phase 3 and the video spec's out-of-scope list) | later: rows omitted until they land |

## 2. Sources read

Every row decision cites one of these. Files were read at their default branch on 2026-12-07.

| App | Where its menu is defined |
|---|---|
| VLC | [`modules/gui/qt/menus/menus.cpp`](https://github.com/videolan/vlc/blob/master/modules/gui/qt/menus/menus.cpp): `PopupMenu`, `PopupMenuPlaylistEntries`, `PopupMenuControlEntries` |
| mpv | [`etc/menu.conf`](https://github.com/mpv-player/mpv/blob/master/etc/menu.conf) (the built-in context menu; `MBTN_RIGHT script-binding select/context-menu` in [`etc/input.conf`](https://github.com/mpv-player/mpv/blob/master/etc/input.conf)) and [`player/lua/osc.lua`](https://github.com/mpv-player/mpv/blob/master/player/lua/osc.lua) (right-click on OSC elements) |
| Haruna | [`src/qml/Menus/MpvContextMenu.qml`](https://github.com/KDE/haruna/blob/master/src/qml/Menus/MpvContextMenu.qml) |
| SMPlayer | [`src/basegui.cpp`](https://github.com/smplayer-dev/smplayer/blob/master/src/basegui.cpp): the `popup` menu (~l. 2837) |
| Celluloid | [`src/celluloid-menu.c`](https://github.com/celluloid-player/celluloid/blob/master/src/celluloid-menu.c): `celluloid_menu_build_menu_btn` (a header menu button; no right-click menu over the video found) |
| IINA | [`iina/Preference.swift`](https://github.com/iina/iina/blob/develop/iina/Preference.swift): `rightClickAction` defaults to `.pause`, so there is no menu by default |
| Gwenview | [`app/viewmainpage.cpp`](https://github.com/KDE/gwenview/blob/master/app/viewmainpage.cpp) `showContextMenu`; [`app/thumbnailviewhelper.cpp`](https://github.com/KDE/gwenview/blob/master/app/thumbnailviewhelper.cpp) `showContextMenu`; [`app/browsemainpage.cpp`](https://github.com/KDE/gwenview/blob/master/app/browsemainpage.cpp) (sort, thumbnail details) |
| nomacs | [`ImageLounge/src/DkCore/DkActionManager.cpp`](https://github.com/nomacs/nomacs/blob/master/ImageLounge/src/DkCore/DkActionManager.cpp): `createContextMenu` |
| qimgv | [`qimgv/gui/contextmenu.cpp`](https://github.com/easymodo/qimgv/blob/master/qimgv/gui/contextmenu.cpp) |
| digiKam | [`core/app/views/stack/itemiconview.cpp`](https://github.com/KDE/digikam/blob/master/core/app/views/stack/itemiconview.cpp) (~l. 2600, item menu); [`core/libs/album/treeview/albumselectiontreeview.cpp`](https://github.com/KDE/digikam/blob/master/core/libs/album/treeview/albumselectiontreeview.cpp) (folder / album tree) |
| Shotwell | [`data/ui/collection.ui`](https://github.com/GNOME/shotwell/blob/master/data/ui/collection.ui): `CollectionContextMenu` |
| Immich | [`web/src/lib/components/asset-viewer/AssetViewerNavBar.svelte`](https://github.com/immich-app/immich/blob/main/web/src/lib/components/asset-viewer/AssetViewerNavBar.svelte) (toolbar + "More"; no right-click menu) |
| PhotoPrism | [`frontend/src/component/photo/view/cards.vue`](https://github.com/photoprism/photoprism/blob/develop/frontend/src/component/photo/view/cards.vue): `onContextMenu` only selects a range, on mobile; no menu |
| Strawberry | [`src/core/mainwindow.cpp`](https://github.com/strawberrymusicplayer/strawberry/blob/master/src/core/mainwindow.cpp) `playlist_menu_` (~l. 832); [`src/collection/collectionview.cpp`](https://github.com/strawberrymusicplayer/strawberry/blob/master/src/collection/collectionview.cpp) `AddContextMenuActions` |
| Elisa | [`src/qml/PlayListEntry.qml`](https://github.com/KDE/elisa/blob/master/src/qml/PlayListEntry.qml) (row menu) |
| Rhythmbox | [`data/ui/browser-popup.ui`](https://github.com/GNOME/rhythmbox/blob/master/data/ui/browser-popup.ui), [`data/ui/queue-popups.ui`](https://github.com/GNOME/rhythmbox/blob/master/data/ui/queue-popups.ui) |
| Jellyfin web | [`src/components/itemContextMenu.js`](https://github.com/jellyfin/jellyfin-web/blob/master/src/components/itemContextMenu.js) (command order) |
| Amberol | no row menu; [issue #351](https://gitlab.gnome.org/World/amberol/-/issues/351) asks for one |
| Not verified | Lollypop and gThumb (GNOME GitLab could not be reached from here); uosc (its menu is user-configured in `input.conf`) |

---

## 3. Places

`✓` = the app offers it in that place. `·` = it does not. `—` = the app has no menu there.

### 3.1 Video stage

| Row | VLC | mpv | Haruna | SMPlayer | Celluloid¹ | IINA | Lucidra |
|---|---|---|---|---|---|---|---|
| Play / Pause | ✓ | ✓ | ✓ | ✓ (Play ▸) | · | right-click = pause | **keep** |
| Previous / Next | ✓ | ✓ (Playback ▸) | ✓ | ✓ (Play ▸) | · | — | **keep** (`PLAYLIST`) |
| Speed ▸ | ✓ (Playback ▸) | ✓ | ✓ | ✓ (Play ▸) | · | — | **keep** |
| Audio ▸ | ✓ | ✓ | · | ✓ | ✓ | — | **keep** |
| Subtitles ▸ | ✓ | ✓ | ✓ | ✓ | ✓ | — | **keep** |
| Chapters ▸ | ✓ (Playback ▸) | ✓ | · | ✓ | · | — | **keep** (`CHAPTERS`) |
| Video ▸ (zoom, aspect, rotate) | ✓ | ✓ | · | ✓ | ✓ (track) | — | **keep** (`VTRANSFORM`) |
| Full screen | ✓ | ✓ (Window ▸) | · | ✓ (View ▸) | ✓ | — | **keep** |
| Screenshot | ✓ (Video ▸) | ✓ (Video ▸) | · | ✓ (Video ▸) | · | — | **keep** (`SHOT`) |
| Open file… | ✓ | ✓ | ✓ | ✓ | ✓ | — | **keep** |
| A-B loop | · | ✓ | · | ✓ | · | — | cut (2 of 5) |
| Copy path / title | · | ✓ (Tools ▸) | · | · | · | — | cut |
| Show in folder, Move to Trash, Picture in picture | · | · | · | · | · | — | cut |

¹ Celluloid's track and fullscreen items are in its header menu, not a right-click menu.

**Lucidra video stage menu** (Player chrome: dark glass in both themes):

| Group | Rows | Key | Needs |
|---|---|---|---|
| Primary | Pause / Play · Previous · Next | Space · Shift+N · N | `VIDEO` · `PLAYLIST` |
| Playback / View | Speed ▸ · Audio ▸ · Subtitles ▸ · Chapters ▸ · Video ▸ · Full screen (check) · Screenshot | `[ ] \` · A · C · PgUp/PgDn · — · F · S | `VIDEO` (Speed, Audio, Subtitles, Full screen); others later |
| Locate | Open file… | Ctrl+O | `VIDEO` |

Today it shows Pause, Speed ▸, Audio ▸, Subtitles ▸, Full screen and Open file…. The film keeps
playing while the menu is open (none of the apps pause).

### 3.2 Scrubber and the control buttons

| Place | VLC | mpv OSC | Lucidra |
|---|---|---|---|
| Scrubber | no menu | right-click jumps to the **nearest chapter** (`osc.lua`, seekbar `mbtn_right_up`) | **no menu**. Later, with chapters: right-click jumps to the nearest chapter (mpv). |
| Audio / subtitle buttons | — | right-click opens the track list | right-click opens the same menu as a left-click |
| Volume | — | right-click opens audio devices | no menu (Lucidra has no device picker) |

### 3.3 Viewer image

| Row | Gwenview | nomacs | qimgv | Immich² | Lucidra |
|---|---|---|---|---|---|
| Actual size / Fit to window | ✓ | ✓ (View ▸) | ✓ | ✓ (zoom) | **keep** |
| Zoom in / out | ✓ | · | ✓ | ✓ | cut: already on the toolbar ± and the wheel |
| Full screen | ✓ | ✓ | · | · | **keep** (same row as the video stage, §1.3 rule 3) |
| Rotate / flip | · | ✓ (Edit ▸) | ✓ | · | cut (2 of 4); on the toolbar and R / Shift+R |
| Copy (picture) | ✓ | ✓ | ✓ (file) | ✓ | **keep** as Copy image (`CLIP`) |
| Copy to / Move to | ✓ | · | ✓ | · | cut |
| Open with… | ✓ | ✓ | ✓ | · | **keep** (`OPENWITH`) |
| Show in folder | ✓ ("Open containing folder") | · | ✓ | · | **keep** |
| Info | · | ✓ (panels) | · | ✓ | **keep** (the file-item tail) |
| Move to Trash | · | ✓ (Edit ▸ Delete) | ✓ | ✓ | **keep** (`TRASH`) |
| Favorite, rate, album, slideshow, wallpaper, rename, zen | · | · | · | ✓ More ▸ (some) | cut |

² Immich has no right-click menu; this column is its toolbar plus its "More" menu.

**Lucidra viewer image menu:**

| Group | Rows | Key | Needs |
|---|---|---|---|
| Playback / View | Actual size · Fit to window · Full screen (check) | 1 · 0 · F | `VIEW` |
| Copy | Copy image | Ctrl+C | `CLIP` |
| Locate | Show in folder · Open with… | — | `CTX` · `OPENWITH` |
| Info | Info (check when open) | I | `VIEW` |
| Destructive | Move to Trash | Del | `TRASH` |

Today it shows Actual size, Fit to window, Full screen, Show in folder and Info.
- Zoomed: the same rows. Actual size dims at exactly 100 %, and zooms about the right-click point.
- Error card: Show in folder only.
- Toolbar, minimap and letterbox: no menus of their own.

### 3.4 Grid tile (photo / video)

| Row | Gwenview | digiKam | Shotwell | Immich | PhotoPrism | Lucidra |
|---|---|---|---|---|---|---|
| Open / View | (double-click) | ✓ View | · | — | — | **keep** (Primary, universal) |
| Tags | ✓ | ✓ | ✓ | — | — | **keep** (`TAG`) |
| Rating | · | ✓ (Labels) | ✓ | — | — | **keep** (`RATE`) |
| Rename | ✓ | ✓ | · (Edit title) | — | — | **keep** (`RENAME`) |
| Copy (file) | ✓ | ✓ | · | — | — | **keep** (`CLIP`) |
| Open with… | ✓ | ✓ | ✓ (external editor) | — | — | **keep** (`OPENWITH`) |
| Show in folder | ✓ | ✓ ("Open in file manager") | ✓ ("Show in File Manager") | — | — | **keep** |
| Properties / Info | ✓ | · | · | — | — | **keep** (file-item tail, §1.3 rule 3) |
| Move to Trash | ✓ | ✓ | ✓ | — | — | **keep** (`TRASH`) |
| Copy to / Move to / Link to | ✓ | · (cut / paste) | · | — | — | cut |
| Favorite, album, wallpaper, hide, quick look | · | · | · | — | — | cut |
| Rotate | · | ✓ | ✓ | — | — | cut (rewrites the file; Lucidra rule) |

**Lucidra grid tile menu:**

| Group | Rows | Key | Needs |
|---|---|---|---|
| Primary | Open (video: Play) | Enter | `LIB-1` |
| Organise | Add tags… · Rate ▸ · Rename… | T · 0–5 · F2 | `TAG` · `RATE` · `RENAME` |
| Copy | Copy | Ctrl+C | `CLIP` |
| Locate | Show in folder · Open with… | — | `CTX` · `OPENWITH` |
| Info | Info | I | `INFO-LIB` |
| Destructive | Move to Trash | Del | `TRASH` |

Today it shows Open (Play) and Show in folder.

An offline tile dims Show in folder, Copy and Move to Trash, using the offline flag already
held. Open still shows the missing-file card.

### 3.5 Multi-selection

Gwenview, digiKam and Shotwell use their **single-item menu for a selection** and act on all of
it. digiKam puts the count in the delete row (`addStandardActionItemDelete(…, count)` in
`itemiconview.cpp`). None of them adds "Select all / Invert" to the item menu.

**Lucidra:** the grid tile menu with three changes:
- Open opens the selection as the Viewer's sequence.
- The rows that need one item are omitted: Rename…, Open with…, Show in folder, Info.
- The last row reads **"Move 7 items to Trash"**.

There is no heading row: digiKam's count-in-label is enough. Needs `SEL`.

### 3.6 Folder tree (Folders view) and roots

| Row | digiKam album tree | Gwenview places | Lucidra |
|---|---|---|---|
| Open | (click) | (click) | **keep** |
| Show in folder | ✓ ("Open in file manager") | · | **keep** |
| Rescan / rebuild | ✓ (rebuild thumbnails, find duplicates, scan faces) | · | **keep**: Rescan, on roots (`LIB-1`) |
| New album / Rename / Delete album | ✓ | · | cut (Lucidra mirrors folders, never edits them) |
| Properties | ✓ | · | cut |

**Lucidra folder menu:**
- Open (Enter)
- ────
- Show in folder

**Root folder menu:**
- Open
- ────
- Rescan
- ────
- Show in folder
- ────
- **Remove folder from library…** (Destructive group, plain ink; the confirm says its files stay
  on disk, AC-LIB-1)

On an offline root, Rescan and Show in folder are dimmed.

### 3.7 Music: album and artist rows (Music library, later)

| Row | Jellyfin | Rhythmbox | Strawberry | Elisa | Lucidra |
|---|---|---|---|---|---|
| Play | ✓ | · | ✓ | ✓ (button) | **keep** |
| Play next | ✓ | · | ✓ ("Queue to play next") | · | **keep** |
| Add to queue | ✓ | ✓ | ✓ | ✓ (Enqueue) | **keep** |
| Add to playlist | ✓ | ✓ | · | · | **keep** |
| Go to artist (on albums) | ✓ | ✓ (Browse this Artist) | · | · | **keep** |
| Properties / Info | ✓ (Media info) | ✓ | ✓ (Edit track information) | · | **keep** |
| Delete / trash | ✓ | ✓ | ✓ (Delete from disk) | · | **keep** as Move to Trash |
| Shuffle, Instant mix, Download, Copy stream URL, Share | ✓ | · | · | · | cut |

**Lucidra album / artist row menu:**

| Group | Rows |
|---|---|
| Primary | Play · Play next · Add to queue |
| Organise | Add to playlist ▸ |
| Locate | Go to artist |
| Info | Info |
| Destructive | Move to Trash |

Needs `MUSICLIB`.

### 3.8 Music: queue row

| Row | Strawberry | Rhythmbox | Elisa | Jellyfin | Amberol | Lucidra |
|---|---|---|---|---|---|---|
| Play | ✓ | · | (click) | ✓ | — | **keep** |
| Play next | ✓ | · | · | ✓ | — | **keep** (Lucidra already has it, Shift+Enter) |
| Remove | ✓ | ✓ | ✓ | ✓ | — | **keep** |
| Info / details | ✓ (Edit track) | ✓ (Properties) | ✓ (View details) | ✓ | — | **keep** |
| Add to playlist | · | ✓ | · | ✓ | — | cut (2 of 4) |
| Move up / down | · | · | · | ✓ (top / bottom) | — | cut; Alt+↑ / ↓ stay |
| Show in file browser, Go to album | ✓ | · | · | ✓ | — | cut |

**Lucidra queue row menu:**

| Group | Rows | Key | Needs |
|---|---|---|---|
| Primary | Play · Play next | Enter · Shift+Enter | `AUDIO` |
| Info | Info | I | `INFO-LIB` |
| Destructive | Remove from queue (plain ink; no file touched) | Del | `AUDIO` |

Queue background / header: Shuffle (Alt+S) · Clear queue (Strawberry "Clear playlist",
Rhythmbox "Clear Play Queue"). Needs `AUDIO`.

### 3.9 Docked bar and Now playing

Strawberry's tray menu and the media-key overlays offer transport only.
- **Docked bar:** Pause / Play · Previous · Next · ──── · Go to Now playing (`AUDIO`).
- **Now playing art and title:** no menu. None of the music apps has one there.

### 3.10 Library background (empty grid space)

Gwenview's browse page offers Sort ▸ and thumbnail details ▸ (`browsemainpage.cpp`). digiKam's
background offers full screen and paste.

**Lucidra:**
- View ▸ (Justified · Square, radio; G)
- Sort by ▸ (later)
- ────
- Add folder… (Ctrl+O)

Needs `LIB-1`. The empty state shows Add folder… and Open file….

### 3.11 Sidebar

None of the reference apps puts more than a few rows on a navigation entry.

| Entry | Rows | Needs |
|---|---|---|
| Any item | Collapse sidebar (Ctrl+B) | `CTX` |
| Timeline, Folders | Add folder… · ──── · Collapse sidebar | `LIB-1` |
| Trash | Empty Trash… · ──── · Collapse sidebar | `TRASH` |

Group headers, the storage meter and Settings have no menu.

### 3.12 Trash view tile (later)

Restore · ──── · Info · ──── · Delete permanently… (Shift+Del, asks first). This is Gwenview's
trash menu (`thumbnailviewhelper.cpp`: Restore, Delete, ────, Properties). Needs `TRASH`.

### 3.13 Text inputs

The OS's standard edit menu, in the platform order:
- Undo · Redo (later: iced's text input has no undo yet)
- ────
- Cut · Copy · Paste · Delete
- ────
- Select all

Rules:
- Cut, Copy and Delete are dimmed with no selection.
- Paste is always enabled, because the clipboard is not read on open.
- These rows carry the same icons as everywhere else.
- Search field extras are cut: Esc clears it.

### 3.14 Window chrome and everything else

- **Title bar:** the OS window menu (Windows / Wayland via `window::show_system_menu`; our menu on
  X11; nothing on macOS).
- **No menu** on caption buttons, Back / Forward, toolbars, the scrubber, settings rows, the info
  panel, the year rail, error cards, toasts, or drop targets (winit cannot tell a right-button
  drag from a drop).

---

## 4. Keyboard, RTL, edge cases

- **Keyboard:**
  - Shift+F10 or the Menu key opens the menu at the focused element.
  - ↑ / ↓ move (wrapping), Home / End jump, letters type-to-select.
  - → / ← open and close submenus (mirrored in RTL).
  - Enter activates. Esc closes and returns focus.
  - On macOS, Ctrl+click opens the menu too. A touchpad two-finger tap arrives as a right-click.
  - Long-press is later.
- **RTL:**
  - The glass card mirrors: glyphs on the right, chevrons pointing left.
  - It grows left from the pointer, toward the inside, and submenus open to the left.
  - Shortcut hints stay Latin and LTR.
- **Edge cases:**
  - An item vanishing while the menu is open gives the friendly error on activation.
  - A right-click during a drag or scrub is ignored.
  - Two menus never stack.

## 5. First PR (`CTX`) and its criteria

It ships the component and every row tagged `SHELL`, `VIEW`, `VIDEO`, `AUDIO`, `LIB-1` or `CTX`.

- **AC-CTX-1:** each place in §3 that has at least one row today opens its menu by right-click,
  Shift+F10 and the Menu key, with the groups in the §1.1 order. One test per place.
- **AC-CTX-2:** the same action has the same label, key and icon everywhere. A test walks every
  menu against the §1.2 table.
- **AC-CTX-3:** targeting follows §1.3 rule 1. A right-click never changes the mode.
- **AC-CTX-4:** glass face and flat fallback per the component spec. Goldens in Daylight +
  Sapphire × LTR + RTL, compared with the board.
- **AC-CTX-5:** keyboard per §4. Motion per `docs/design/motion.md`; reduced motion is instant.
- **AC-CTX-6:** opening runs no disk, SQLite or clipboard read. Open-to-frame ≤ 16 ms. Idle CPU
  is 0 once the menu has settled.

## 6. Questions for the owner

1. **Omitted or dimmed** for features that are not built yet? The proposal is omitted, so menus
   show only what works.
2. **"Open with…":**
   - (a) one row that hands the file to the OS default app (recommended first);
   - (b) a submenu of installed apps, like Gwenview, nomacs and qimgv;
   - (c) neither.
3. **Glass outside the media views.** ADR 0008 limits Liquid Glass to chrome over the photo and
   video stage, because the glass shader needs the pixels behind it. Over the library or the
   settings, those pixels are iced widgets, which iced 0.14 does not hand back as a texture.
   Options:
   - (a) glass everywhere, using a **one-time snapshot** of the window under the menu when it
     opens. The menu is static, so the blur runs once. This needs a short spike on reading back
     iced's frame, plus an ADR 0008 amendment.
   - (b) glass over media, and the frosted flat card (the documented fallback) elsewhere.
   The board draws (a), as asked.
4. **Daylight glass face:** a light frosted face with dark labels (proposed, drawn on the board).
   The alternative is the media chrome's dark face everywhere, even in Daylight.
5. **Motion retune:** approve changing the kit's ported OpenCircle values to the softer set in
   `docs/design/motion.md` (for example, menu open 210 → 140 ms and scale 0.93 → 0.98).
