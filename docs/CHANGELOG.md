# Changelog

All notable changes to Nyra (called Lucidra before 2026-12-16) are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[Semantic Versioning](https://semver.org/) (pre-1.0: `0.N.0-alpha` per phase).

## [Unreleased]

### Added
- **Sort your photos and videos** (`docs/specs/sorting.md`): a button on Timeline, Videos and in Folders sorts by date
  taken, date modified, name, length, size, dimensions, quality, type or folder, either way, with headings that follow
  ("1 to 16 MB", "1080p"). Each page remembers its own, and an opened photo steps through the same order.
- **Quality looks at the picture itself** (`docs/specs/sorting.md`, AC-SO-11): a 4K picture that was enlarged or saved too
  hard now stands below a good smaller one. Nyra measures your photos quietly in the background once you first sort by
  Quality, and keeps the answers.
- **Choose where it comes from** (`docs/specs/source-filter.md`): with a server connected, Timeline, Videos, Favorites and
  Music have a button that shows everything, only this computer, or only that server, with how many each has.
- **Films and series have a page of their own** (`docs/specs/films.md`): by their posters, with what you left half way,
  seasons, episodes and what you have watched. Nyra knows them by their names (`S01E04`, `Title (2024)`), by the notes
  beside them, or because you say so: right-click a folder or a video. Nothing is looked up on the internet.
- **The links you opened** (`docs/specs/links.md`) stand at the top of Videos, with a heart to keep one. The list stays on
  this computer, never holds an address with a password or a key in it, and can be turned off in Settings › Player.
- **The length of MKV, WebM and AVI videos** shows on their tiles.
- **Your own Immich server** (Settings › Sources, `docs/specs/immich.md`): its photos and videos stand among
  yours with a small server sign, with their hearts, dates and places in the Folders page. Films stream,
  photos open with the server's preview first. Your key stays in the system's keyring. Immich 2.0 or newer.
- **A page for each service, and you choose what syncs** (`docs/specs/service-pages.md`): sign in with your name and
  password (used once, for a key of Nyra's own) or an API key, test the connection, then choose: just look, keep copies on
  this PC, back up this PC, or both ways. Nyra shows what will be copied before it starts, pauses and goes on where it was,
  and never replaces a file. A delete stays on its side unless you say otherwise, and then goes to the trash. Music servers
  can keep copies too, whole or by playlist, to play without the internet.
- **Servers with their own certificate** can be trusted, after you see which one it is.
- **Your music server.** Connect Navidrome, or another server that speaks OpenSubsonic, in Settings › Sources: its songs,
  albums, artists and covers stand in Music among your own and play in the same queue. Your password stays in your system's
  keyring and is never sent as it is. Its playlists are a filter in Music and keep their order. If you want, Nyra tells the
  server what you play, so it can count it (off until you turn it on).
- **Hearts for songs** (`docs/specs/favorites.md`): on the song you play (Ctrl+D), on every row of a list, and a Favorites
  filter in Music. A song of your music server gets its heart there too.
- **More file types, and the controls that were missing** (`docs/specs/player-features.md`): films like vob, asf, rm and
  3g2 and songs like wma, ac3, dts, ape and dsf open now. Press the clock (or Ctrl+T) and type a time to go there; keep the
  window on top (T); add a sound file to a film; pick which speakers play (mono, one side, swapped); even out quiet voices
  and loud scenes; turn a picture that lies on its side (R).
- **Bookmarks in a video** (`docs/specs/bookmarks.md`): Shift+B keeps the moment you are at. Each is a small flag on the
  seek bar and a row in the player's menu, where you can name it, go to it or remove it. They stay on this computer, and
  the video is never changed.
- **Cut or convert a video** (`docs/specs/cut-convert.md`): press X (or "Cut or convert…" in the player's menu), drag the
  two ends over the film's pictures, type the times or press I and O, and save a copy: in the same quality (quick, nothing
  is lost), smaller, as MP3 or M4A, or as a GIF. The size is shown before you save. The film plays on meanwhile, and the
  original is never changed. Copies go to Videos › Nyra, or a folder you pick.
- **Record a live link** (`docs/specs/record-live.md`): a stream, a camera or a radio has a Record button (Ctrl+R). Pause
  or go back as you like, the recording goes on. If the link drops or you close Nyra, what came is kept. Films go to
  Videos › Nyra, radio to Music › Nyra.
- **DVD and Blu-ray discs** (`docs/specs/discs.md`): a disc in the drive shows at the top of Videos with a Play button. The
  film starts at once; the disc's titles are in the player's menu, and its own menu is a press of G away. Disc folders and
  `.iso` images open too. Protected discs play only where your computer can already unlock them.
- **Audio CDs** (`docs/specs/audio-cds.md`): a CD in the drive shows at the top of Music with a Play button, and its songs on
  a page of their own. They play in the music player like any other. Names printed on the disc are used; for the rest,
  "Find song names" asks MusicBrainz, after telling you what it sends.
- **Cast to a TV** (`docs/specs/cast.md`): a film of yours plays on a TV with Chromecast, from the player's menu. Every
  control works the TV, its sound and subtitles too, and the film comes back here at the same place. A film the TV can't
  play is converted while it plays.
- **More in the player's two menus** (`docs/specs/player-features.md`): brightness, contrast, colour and
  gamma; clean-up of old interlaced video; 16:9, 4:3 and 21:9; fine speed steps; a ten-band equaliser
  with ready-made curves; sound delay; which speakers or headphones to play on; two subtitles at once
  and their size, colour, box and place.
- **Louder than the film:** a film's volume goes to 200 %.
- **Shift+S saves the picture** on screen, whole, in Pictures › Nyra.
- **Open a link (Ctrl+N)** and play a video, a radio station or a live stream. Nyra goes online only for a
  link you open, never for one inside a file or a playlist.
- **YouTube links play** (`docs/specs/youtube.md`): paste one in the search box or in Open a link. A playlist or a mix
  fills Up next, a link's start time counts, live streams play. Everything needed comes with Nyra (yt-dlp and QuickJS,
  about 19 MB more to download); they run only while a link is opened.
- **Play without opening a film first:** an Open button on the Videos and Music pages, a link pasted in the
  search box, a link dragged from the browser (Windows).
- **Settings › Player** has the subtitles' look, the equaliser and the sound output, with a preview to see and
  the sea to hear.
- **Playlists:** open `.m3u` and `.m3u8` files, and save Up next as one.
- **Turning a photo turns its file**, so every app shows it turned: JPEG, HEIC and PNG, without
  quality loss. The new file is written and checked beside the old one, then takes its place. Other
  kinds of file turn in Nyra only, and say so.
- **The video player, redrawn:** a calm glass card (or a full-width bar, Settings › Player), chapters,
  subtitle timing and size, a word on screen for every key, a loading sign, and Up next sliding in.
- **Familiar keys and mouse** in the Viewer and the Player, as in YouTube, VLC and Windows Photos:
  a click hides the controls and a move brings them back; a double click is full screen for a film
  and zoom for a photo; 0–9, C, N, P, `<` `>`, I, Ctrl+arrows, Ctrl with + − 0 R, Alt+Enter. The
  Viewer has a full-screen button.
- **A welcome guide, What's new and a short tour** (`docs/specs/onboarding.md`): the first launch opens
  a six-step guide (welcome, the folders Nyra found with their counts, smart organising, a live
  look picker, updates and privacy, ready). Nothing is saved or indexed until you press Start or
  Skip, and Skip keeps what you already chose. After an update a What's new card lists the
  release; a 6-mark tour points at where things are. Everything is local: the guide makes no
  network call. Arabic and the other nine languages carry its words.
- **Nyra's Trash, kept 30 days:** every file Nyra moves to the OS trash is recorded, and the Trash
  page lists them (newest first, how long ago, days left) with Restore for one, a selection or all,
  and Empty Trash… (asks first). After 30 days Nyra deletes what it put in the OS trash for good;
  anything else in the OS trash is never touched. A file restored or emptied outside Nyra is noticed
  when the library goes idle, when the page opens and once a day (no polling). A trash on an
  unplugged drive is kept, shown as Disconnected. On macOS, Restore is not available yet.
- **Select many, in every grid** (Timeline, Folders, Videos, Search, Favorites): Ctrl/Cmd-click, the
  check circle on a tile, Shift-click for a range, Ctrl/Cmd+A, a rectangle dragged over the empty
  space (it scrolls the grid near the edges), or right-click › Select. Arrows, Space, Enter, Delete
  and Esc work on the focused tile. A bar at the bottom has Favorite, Trash and clear; each day has
  Select day. Filters and searches keep only what is still shown.
- **Move to Trash asks first** (the new card, with "Don't ask again"; Settings › General › Ask before
  moving to Trash brings it back), for a selection, a tile's menu and the Viewer's Del.
- **One Undo for every delete:** "7 moved to Trash · Undo all"; the arrow opens the last five, each
  with its own Undo; Ctrl/Cmd+Z puts back the last delete. The Viewer's deletes stay undoable after
  it closes. Undo all reads the OS trash once, however many files.

### Changed
- **Opening a photo from a folder steps through it in the folder's own order** (`docs/specs/image-viewer.md`): on Windows
  the order of the open Explorer window (by date, size, type, grouped, up or down), on GNOME the order Files keeps for
  that folder. Where no such window or order is found, by name, as before.
- **The Undo list folds and unfolds:** its toasts slide out of the pill and back into it. Reduced motion: at once, as before.

### Fixed
- The Undo toast no longer takes the glass away from the info panel, the toolbar and the right-click menu.
- A photo with a side over 2048 pixels (a 1:2 picture, a panorama, a long screenshot) is no longer cut up and out of place
  when it is turned, and no dark line stands between its parts while it turns.
- The small player, for a film or for music, fades away whole when you close it; its glass went first and its words after.
- Changing a video's size (Fit, Fill, Stretch, 100 %) glides from one size to the next.
- A video can be moved to the trash from the Player (right-click, or Delete), with Undo; only the library could.
- Windows: a file that another program holds says so when it cannot be moved to the trash.

## [0.1.0] - 2026-12-16

The first public release, on GitHub only (the Microsoft Store waits for 1.0.0). Nyra opens
photos, films and music instantly and turns the folders you already have into a library:
Timeline, Videos, Music (covers, songs, artists, the song view), Folders, Favorites and search;
the Viewer (zoom, rotate, slideshow, wallpaper, trash with Undo, rename); the Player (video and
music, background music with a tray icon, media keys, A-B loop); Settings with 9 themes and
OLED; 10 languages including Arabic (right to left). Builds are not code-signed yet.

### Added
- **One floating widget over media, with real Liquid Glass** (`docs/specs/chrome-and-scale.md`,
  ADR 0008 amended): every piece of Viewer and Player chrome (back, title pill, window buttons,
  edge buttons, toolbar, minimap, info panel, controls card, menus, resume / error cards) is the
  kit's `chrome::surface` — one corner, one 44 px bar height, one hairline, one 12 px inset; the
  Viewer toolbar is one bar with dividers. On wgpu it is Liquid Glass (liquid-rust's refraction and
  13 pt frost, ported into `lucidra-kit/src/glass/`): the photo or the playing film behind it is
  refracted and frosted, blurred once over a still photo and only where the glass samples; light
  themes get light glass, dark themes dark glass. Flat fill on the CPU renderer and with Settings ›
  Appearance › **Reduce transparency**.
- **Interface size** (Settings › Appearance): **Auto** (default) sizes the UI for the screen it is
  on (1440 × 900 logical = 100 %, 1920 × 1080 = 120 %, 90–150 % in 5 % steps), recomputed when the
  window moves to another monitor; or a fixed 90 / 100 / 110 / 125 / 150 %.
- Workspace skeleton (9 crates), CI gate on Windows, Ubuntu and macOS, crate dependency-direction test.
- Master plan, agent rules, ADR 0001 (iced 0.14 + wgpu, CPU-drawn golden snapshots).
- Roadmap: milestones v0.0 → v1.0, issues and epics.
- Design system port from OpenCircle (in progress).
- Design spec, component specs and flows (in progress).
- Phase 0 spikes: video (mpv in iced), image decoding, 100k-item grid (in progress).
- App shell: the library window with sidebar A (grouped, collapsible to an icon rail), a top bar
  (back, forward, search field), placeholder pages, back/forward navigation, keyboard shortcuts
  (Ctrl+B, Ctrl+,, Ctrl+K, ?, Alt+arrows, Esc) and a shortcut sheet; Settings as a centred
  dialog with a working Appearance page (mode + colour theme per mode, English / Arabic with
  live right-to-left, reduce motion, density stored); settings, window and sidebar state
  remembered in `settings.toml`; `lucidra --version`.
- Kit: Lucidra's Iris accent in Daylight and Sapphire; the `sidebar` component.
- Lucidra's own title bar (ADR 0009): the mark and name, back / forward, search, rounded window
  buttons (mirrored in Arabic); drag, double-click to maximise, resize from every edge; Windows 11
  snap layouts on the maximise button, rounded corners; macOS traffic lights over the bar.
- Installable test builds: Windows `Lucidra-Setup-x64.exe` (per user, Start menu, uninstaller) and
  a test-signed `Lucidra-x64.msix`; Linux `lucidra-x86_64.AppImage`; macOS `Lucidra.app` in a
  `.dmg`. App icon (placeholder mark) in the exe, installers and bundles.
- **Audio player** (`docs/specs/audio-player.md`, ADR 0010): open songs and folders (Ctrl+O,
  Ctrl+Shift+O, drag and drop); mp3, FLAC, Ogg/Opus, M4A/AAC/ALAC, WAV through libmpv (loaded at
  run time: Lucidra starts without it and says what is missing); a queue (play next, remove,
  reorder by keyboard, clear), shuffle and repeat; gapless playback and ReplayGain; tags and cover
  art (embedded or `cover.jpg`); Now playing on the Music page and a now-playing bar docked under
  every other page; Settings › Player (gapless, ReplayGain, default volume, skip interval);
  volume, queue and place remembered; player keys in the shortcut sheet; English and Arabic.
  Now playing draws the track's waveform and its format line (codec, bit depth, sample rate,
  gapless, ReplayGain). `lucidra --self-test-audio <file>`. Installers carry libmpv on Windows and macOS, with the
  GPL/LGPL texts and a written offer for the source.
- **Image viewer** (`docs/specs/image-viewer.md`, ADR 0011): open photos from the command line,
  "Open with" (Windows installers and the MSIX declare the image types; Linux desktop file), Ctrl+O
  (images and music in one dialog) and drag and drop; browse the folder in natural order (← / →,
  Home / End, edge buttons) with ±2 neighbours decoded and uploaded ahead and stale decodes
  cancelled; the embedded EXIF preview, then a screen-sized decode (libjpeg-turbo DCT scaling),
  then full resolution when zoomed; zoom (wheel about the pointer, + / − / 0 / 1 / 2, menu,
  double-click) and pan with a minimap; rotate / flip the view; EXIF orientation; auto-hiding
  chrome, zen (Z), fullscreen (F); the info panel (file, camera, location, histogram), over the
  photo or docked, remembered; JPEG, PNG, WebP, GIF (first frame), BMP, TIFF, ICO, TGA, QOI, JPEG
  XL, SVG (AVIF behind a build feature); transparent images on the checker; a friendly card for
  files that do not open, with Show in folder; English and Arabic. `lucidra --self-test-image
  <file>`.
- **Video player** (`docs/specs/video-player.md`, ADR 0012): open films from the command line,
  "Open with" (Inno Setup, MSIX, the Linux desktop file declare the video types), Ctrl+O and drag
  and drop (music pauses); libmpv's software renderer on the same run-time-loaded libmpv as audio,
  frames into one reused texture; floating controls that hide after 2 s (and the pointer with
  them); play / pause, seek (click, drag, wheel, ← → J L Home End), frame step (, .), speed
  0.25–4× (menu, [ ] \), volume and mute; audio-track and subtitle menus; subtitles named like the
  film beside it or in `Subs/` load by themselves, a dropped `.srt` is added; resume where you
  left off (a card, 8 s countdown; remembered in `settings.toml`); fullscreen (F, double-click);
  the screen stays awake while playing (Windows, macOS); Settings › Player › Hardware decoding;
  a friendly error card with Retry; the Player's shortcut sheet; English and Arabic.
  `lucidra --self-test-video <file>`.
- **Library, first slice** (`docs/specs/library-1.md`, ADR 0013): add and remove library folders
  (Settings › Library, the empty Timeline, or a folder dropped on the window) — nothing is copied
  or moved; a parallel indexer (photos, videos, music by extension and content; EXIF size,
  orientation and date; MP4 duration and size; audio tags) into a SQLite catalog (WAL,
  migrations, a change log for every edit, a quick check on every start, safe against a kill);
  the next start rescans only what changed; Rescan per folder; Skip hidden and system folders.
  Timeline (day sections, justified or square grid scrolling 100,000 items, All / Photos /
  Videos, a year rail to jump) and Folders (the tree as on disk, breadcrumb, subfolders, a grid
  with names); thumbnails on screen first, cached on disk (JPEG 320 px, size cap, Clear); a
  drive that is unplugged keeps its items, dimmed and marked Offline; tiles open the Viewer (in
  Timeline order), the Player or the music player; the title bar shows indexing progress;
  sidebar counts; English and Arabic.

### Removed
- The Viewer info panel's docked mode, its Dock button and `Shift+I` (owner); tooltips on
  controls everyone knows (back, previous / next, zoom ±, the info panel's ×).

### Fixed
- A film that is over before its first picture (a damaged file, a web server that cannot give a part of one) says that it
  cannot play; it left a black window.
- A folder reached by a link or by Windows' short name syncs all its files.
- The Folders page in a narrow window: its words stood on each other.
- A playlist file dropped on the window was ignored.
- Settings rows lost their names in the smallest window.
- Esc closes an open list first, and only then Settings.
- The picture in the small player has the same curve as its card, and a link says where it comes from.
- Next and Previous moved one film only: a second press opened the same film again.
- The cache limit and Clear take the film player's compiled shaders too.
- Audio (review): a stopped player no longer spins a core; a broken or deleted next track no
  longer stalls gapless playback; failures name the right file; quick next/previous no longer
  shows the wrong track; the remembered place survives odd file names; drops queue in name
  order; FIFOs are ignored; huge covers are refused; the end of an album is not cut short;
  `--self-test-audio` no longer hangs with a relative path on Windows.
- Windows: no console window opens next to the app (release builds are GUI programs; from a
  terminal `--version` still prints there).
- The window opened partly off-screen: it is now clamped onto a monitor's work area, and the first
  run is centred on the primary monitor at up to 1440 × 900 (90 % of the work area).
