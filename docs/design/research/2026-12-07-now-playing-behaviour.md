# Now playing: how players handle the current media, and what Lucidra should do

Status: **revision 4 · Decided: B (owner, 2026-12-07)**: *"I choose B for sure."* Nothing here is built yet. Mockups:
`design/canvas/NowPlayingStudy.dc.html` (page "Now playing study"), render
`design/canvas/now-playing-study.png`.

History:
- **Owner, start:** *"look for the best behaviour for the currently playing media, maybe like how
  Spotify handles that … I hate the current method … This app looks like Immich and Google Photos —
  great for photos only."* The current method is the docked bar **inside the content card**.
- **Revision 1** proposed a window-wide bar plus a separate floating video mini player. Owner: *"why
  do we need both? … look more at how YouTube Music does it."*
- **Revision 2** modelled one player on YouTube Music, but it put the video docked in the sidebar
  column and said YTM's miniplayer sits lower-left. **The owner's screenshots show that was wrong**
  (§1.5, corrected).
- **Revision 3** (owner, on those screenshots): *"I don't think YouTube Music is like this … maybe a
  floating player like your option B, and you can stop and close it to cleanly explore the other
  elements, especially since the app shows all media, not only audio and video."* Owner addition:
  show the open player page with the complete controls, for a video and for a song.
- **Revision 4** (owner, on rev 3's song page with its docked Up next column): *"I always prefer a
  floating slide-in panel rather than this kind of thing — exactly like the photo viewer's Info
  widget."* **Rule from now on:** side panels (Up next, Info, Lyrics later) are **floating glass
  panels over the content**, like the Viewer's floating Info panel (whose docked mode the owner also
  removed). They are never a docked column that narrows the page. Revision 4 changes the player page
  (§3.2).
- **Decision** (owner, 2026-12-07): **option B**, the floating glass player. Also decided:
  - the player page opens by itself for videos only;
  - the widget can be dragged between the two bottom corners, snaps, and remembers the side.

  Option A is kept below only as history.

## 1. Evidence

How sure each row is:
- **Doc**: official help page, source code or the vendor's own post, read this session.
- **Press**: a well-known teardown or news article, read this session.
- **Known**: widely known behaviour of the current app, not re-checked against a source this session.

### 1.1 Music apps

| App | Where the control lives | What it shows | Expand / back | Other sections, narrow window | Evidence |
|---|---|---|---|---|---|
| **Spotify desktop** | A full-width bar at the window bottom, under the sidebar **and** the content. It is always present. | Art, title, artist, like, shuffle · prev · play · next · repeat, scrubber, Now Playing view, lyrics, queue, device, volume, mini player, full screen | The Now Playing view is a resizable **right panel**. By default it opens when you press play (Settings › Display can turn that off). The queue shares that panel: users complain that they "can no longer see the queue AND the now playing at the same time". Full screen is a separate mode. | The bar stays on every page. Keys: Space play/pause, ↑/↓ previous/next (in-app), Alt+Shift+J Now Playing, Alt+Shift+Q queue, Alt+Shift+R toggles the right panel. | Doc: [newsroom](https://newsroom.spotify.com/tag/desktop/), [shortcuts](https://support.spotify.com/us/article/keyboard-shortcuts/), [Now Playing view FAQ thread](https://community.spotify.com/t5/Desktop-Windows/Desktop-New-quot-Now-Playing-View-quot-sidebar/td-p/5600889/page/7) |
| **Spotify Miniplayer** | A separate floating window, opened from a button in the bar between volume and full screen. It floats over other apps. | Art, title, play/pause, skip, shuffle, repeat, like, volume. It can be resized from a square down to a thin bar or a "pill". Video podcasts show as PiP. | Clicking the art or the title brings the main app back. | — | Doc: [Spotify Community blog](https://community.spotify.com/t5/Community-Blog/Introducing-the-Spotify-Miniplayer-to-Spotify-Desktop/m-p/5985474) |
| **Apple Music (macOS)** | Playback controls and an "LCD" (art, title, scrubber) sit in the **window toolbar at the top**. | Transport, LCD, volume, lyrics, Playing Next | The Playing Next / lyrics panel opens at the right. There is also a Full Screen Player (⇧⌘F) and a queue shortcut (⌥⌘U). The **MiniPlayer** is its own window: controls appear when you hover the art; it has volume, scrubber, lyrics and Playing Next, and an option to keep it on top. | — | Doc: [MiniPlayer](https://support.apple.com/guide/music/mus71d7dcfce/mac), [shortcuts](https://support.apple.com/guide/music/play-music-mus1019/mac). Top LCD placement: Known. |
| **YouTube Music (web/desktop)** | A full-width bar at the bottom | Art, title, transport, scrubber, like, volume, queue | Clicking the bar opens a **full player page** that covers the app: art over a blurred copy of itself, with **Up next / Lyrics / Related** tabs. Minimise returns to the bar. Some users now see a newer bar with centred controls. | — | Press: [9to5Google 2024](https://9to5google.com/2024/03/04/youtube-music-web-player-redesign/), [Android Authority](https://www.androidauthority.com/youtube-music-web-interface-3736889/) |
| **Tidal, Deezer, Amazon Music** | A full-width bar at the bottom | Art, title, transport, scrubber, volume, queue | Each has a queue panel and a full-screen now-playing view. | — | Known. No official help pages found ([Deezer desktop help](https://support.deezer.com/hc/en-gb/articles/115005516009-Deezer-Desktop-App) does not cover it). |
| **Jellyfin web** | `nowPlayingBar`: a bar at the bottom that slides up | 70 px art, two text lines, scrubber with a time bubble, prev/play/stop/next, mute + volume, repeat, shuffle, lyrics, favourite, ⋯ | Clicking the bar (but not its buttons) opens the Now Playing page with `appRouter.showNowPlaying()`. | It **hides when nothing plays**, and it **hides for local video** (`MediaType === 'Video'`): video gets its own full player. A route can hide the bar (`enableMediaControl: false`). | Doc: [source](https://github.com/jellyfin/jellyfin-web/blob/master/src/components/nowPlayingBar/nowPlayingBar.js) |
| **Plex / Plexamp** | Plex web: a play bar at the bottom while you browse (the forum source is unclear about which app). Plexamp: the layout follows the window size, "from super tiny player over mini-player to full-sized". | — | — | — | Press/forum: [Plexamp FAQ](https://forums.plex.tv/t/plexamp-frequently-asked-questions/217457), [Plex forum](https://forums.plex.tv/t/mini-player-for-plex-web/763289) |
| **Windows Media Player (new)** | A bar at the bottom | Art, transport, scrubber, volume, mini player, full screen | The full-screen Now Playing shows art and artist imagery. The **mini player** is opened by a button at the bottom right or **Ctrl+M**. | — | Press: [Windows Insider blog](https://blogs.windows.com/windows-insider/2021/11/16/new-media-player-for-windows-11-begins-rolling-out-to-windows-insiders/), [Windows Central](https://www.windowscentral.com/how-get-started-media-player-app-windows-11-preview) |
| **Elisa (KDE)** | A **header band at the top** with large art, title, artist and transport | — | A "Now playing" view sits beside the playlist. KDE bugs note that the header already shows the art, and that track info disappears when the header shrinks. | — | Doc: [bug 468644](https://bugs.kde.org/show_bug.cgi?id=468644), [bug 392782](https://bugs.kde.org/show_bug.cgi?id=392782) |
| **Amberol (GNOME)** | The whole window is the now-playing view. It has no library. | Art (the UI recolours from it), transport, queue | The queue is a side panel. | — | Doc: [apps.gnome.org](https://apps.gnome.org/Amberol/) |
| **foobar2000, MusicBee, Strawberry, Rhythmbox, Lollypop** | A toolbar or bar along one window edge (foobar/Rhythmbox at the top, MusicBee/Strawberry at the bottom). It never sits inside a page. | Transport, scrubber, volume, title. Art is optional or in a side panel. | A context or now-playing panel, often dockable. | — | Known |

### 1.2 Mixed-media apps: something plays while you browse other content

| App | Behaviour | Evidence |
|---|---|---|
| **YouTube desktop** | The Miniplayer is a button in the player (or a right-click). The video shrinks to a corner of the page and keeps playing while you browse. You can drag it to any of the 4 corners and resize it. **Expand** goes back to the watch page; ✕ or **Esc** closes it. Clicking another video on Home plays it in the miniplayer. | Doc: [YouTube Help](https://support.google.com/youtube/answer/9162927) |
| **Apple TV app (Mac)** | Picture in Picture puts the video in a small floating window in the top-right corner of the screen. Hovering shows controls to return to the full window or to stop. | Doc: [Apple TV app guide](https://support.apple.com/guide/tvapp-mac/atv31d6caa7) |
| **Jellyfin web** | Local video plays in its own full-window player and has no now-playing bar (see above). | Doc: source above |
| **VLC 4** | A MiniPlayer anchored to the bottom of the main display, over the library. Bug reports: it shows only in library views, and it covers the scan progress bar. | Doc: [commit](https://mailman.videolan.org/pipermail/vlc-commits/2020-August/062248.html), [#14713](https://code.videolan.org/videolan/vlc/-/issues/14713), [#25678](https://code.videolan.org/videolan/vlc/-/issues/25678) |
| **Immich, Google Photos** | Video plays **only inside the asset viewer** (`VideoNativeViewer.svelte` inside `asset-viewer/`). Closing the viewer stops it. Nothing persistent is shown while browsing. That is the "photo-only" feel the owner describes. | Doc: [Immich source tree](https://github.com/immich-app/immich/tree/main/web/src/lib/components/asset-viewer). Google Photos: Known |
| **Infuse, Plex (video)** | Full-window player. Closing it stops playback (and saves the position). PiP is OS-level (macOS/iOS). | Known |

### 1.3 RTL

Material's bidirectionality guidance says not to mirror playback controls or the media progress
bar. AOSP forces seek bars to LTR for this reason. Some other references, and browsers' `<progress>`
element, do mirror. Lucidra already decided not to mirror media timelines (design spec, RTL table).
Sources: [Material bidirectionality](https://m2.material.io/go/design-bidirectionality), the
[W3C alreq discussion](https://github.com/w3c/alreq/issues/259).


### 1.4 What the evidence says (all apps)

1. **Library-first music apps put the current-media control in an app-level strip along a window
   edge**: at the bottom (Spotify, YouTube Music, Tidal, Deezer, Amazon, Jellyfin, WMP, MusicBee,
   Strawberry) or at the top (Apple Music, Elisa, foobar, Rhythmbox). None puts it inside a page
   card.
2. **Video gets a picture that floats over the page while you browse**: YouTube's miniplayer, YTM's
   miniplayer (§1.5), Apple TV's PiP. The audio-only miniplayers float too (Spotify Miniplayer, Apple
   Music MiniPlayer), but as separate windows.
3. **Expanding happens inside the main window** (the Spotify panel, the Jellyfin page, the YTM
   player page). Full screen is a further step.
4. **One thing plays at a time**, in every app checked.

### 1.5 YouTube Music (corrected after the owner's screenshots)

How sure each row is:
- **Shot**: the owner's own screenshots, 2026-12-07, of YouTube Music in the th-ch desktop wrapper
  (the window title reads "YouTube Music"). Primary evidence.
- **Doc**: Google help page or YouTube blog.
- **Src**: source code of [th-ch/youtube-music](https://github.com/th-ch/youtube-music) (MIT). Its
  plugins select YTM's own DOM elements and attributes. Read this session.
- **Press**: a news article, with its date.

**Correction.** Revision 2 claimed the miniplayer is at the lower left, and drew the video docked in
the sidebar column. Both are **wrong**. The lower-left claim came from a 2024 browser add-on's wording
(Y7). The owner's screenshot (S2) shows the miniplayer at the **bottom-right of the content area,
just above the bar**. Rows Y7 and Y8 below are corrected.

| # | What YouTube Music does | Evidence |
|---|---|---|
| S1 | **Player page open**: the sidebar (Home, Explore, Library, playlists) stays. The content area shows the video or art **large on the start side**, with two buttons on the picture: **mini player** and **full screen**. On the end side are tabs **UP NEXT · LYRICS · COMMENTS · RELATED**; Up next shows "Playing from Liked music", a Save button and the queue with thumbnails and durations. | Shot (images/19) |
| S2 | **Player page collapsed while browsing** (a playlist page): the video **keeps playing in a small miniplayer floating at the bottom-right of the content area**, directly above the bar. It **covers the list rows behind it**: the like buttons and durations of four rows are hidden. | Shot (images/20) |
| S3 | **The bar** spans the full window width, under the sidebar **and** the content: prev · play/pause · next · time on the start side; art · title · artist · album · year · like · dislike · ⋯ in the middle; volume · repeat · shuffle · ▾/▴ on the end side. A thin red progress line runs along its top edge. The chevron is ▾ while the page is open and ▴ when it is collapsed. | Shot (images/19, 20) |
| Y1 | The bar is `ytmusic-player-bar`, with `left-controls`, `middle-controls` and `right-controls`, `#progress-bar` and `.toggle-player-page-button`. | Src |
| Y2 | The player page is `ytmusic-player-page`: `#main-panel` holds `#player` (with `#song-image` and `#song-video`), and `.side-panel` holds the tabs. The layout attribute is `player-page-open` / `player-ui-state="PLAYER_PAGE_OPEN"`. | Src |
| Y4 | Pressing play on a song **opens the player page by itself**. A plugin exists only to stop that ("Prevents the player from popping up when playing a song"). | Src |
| Y6 | The miniplayer is a **state of the same player element** (`ytmusic-player[player-ui-state='MINIPLAYER']`, next to `FULLSCREEN`), not a second player. | Src |
| Y7 | ~~Lower-left corner~~ → **bottom-right of the content area** (S2). A Firefox add-on exists only to remove the miniplayer (v1.0, 2024-07-25). Its "lower-left" wording does not match the current app. | Shot S2 · [add-on](https://addons.mozilla.org/en-US/firefox/addon/no-youtube-music-miniplayer/) |
| Y8 | The miniplayer shows the **picture of what plays**: in S2 the track's art and video frame. | Shot S2 |
| Y9 | The **Song / Video switch** keeps the playback position. It is greyed out or missing when there is no video. | [YouTube blog 2019-07-18](https://blog.youtube/news-and-events/youtube-music-now-lets-listeners-switch), [YTM Help](https://support.google.com/youtubemusic/answer/6313574), [9to5Google 2022-03-02](https://9to5google.com/2022/03/02/youtube-music-switcher/), Src |
| Y11 | **Full screen** is a state of the same player (`FULLSCREEN`), with buttons on the picture (S1). | Src, Shot |
| Y13 | **Playing something else replaces what plays**, and "Play next" / "Add to queue" keep the queue. Not confirmed by a help page. | Known |
| Y14 | **Keyboard**: no official YTM page found. YouTube's own keys are k / Space, j / l, f, i, Shift+N. | [YouTube Help](https://support.google.com/youtube/answer/7631406) |

**What this means.** Even YouTube Music shows **two surfaces for one video while browsing**: the bar
(transport) and the miniplayer (picture), stacked at the bottom-right (S2, S3). That is exactly the
"why both?" the owner asked about. The miniplayer also **covers content** (S2). Lucidra shows photos,
videos and music. For it, one floating widget that carries both the picture and the transport, and
that can be closed to leave the page clean, is simpler than YTM's own layout. The things worth
copying from YTM are:
- the **player page layout** (S1);
- the miniplayer's **corner** (bottom-right, S2);
- the miniplayer being **one player in several sizes** (Y6).

Other apps with video in the same player (unchanged from revision 2):
- **YouTube**: the miniplayer while browsing; a new video replaces what plays.
  [Help](https://support.google.com/youtube/answer/9162927)
- **Spotify**: music videos play in the Now Playing view, with "Switch to video / audio".
  [Help](https://support.spotify.com/us/article/music-videos/)
- **Jellyfin**: hides its audio bar for local video.
  [Source](https://github.com/jellyfin/jellyfin-web/blob/master/src/components/nowPlayingBar/nowPlayingBar.js)

## 2. Options (history)

**Decided: B (owner, 2026-12-07).**

- **B, decided:** one floating Liquid Glass player.
  - It is a pill for audio and the same widget grown into a picture card for video.
  - Nothing is shown when nothing plays, and × clears the screen.
  - It takes no height. Its costs are handled by page padding (§3.5) and the cheap glass path (§3.6).
- **A, not chosen, kept for history:** YouTube Music's own layout (S1–S3).
  - A full-width bar under the sidebar and content, plus the video in a miniplayer at the content's
    bottom-right above the bar.
  - It is flat and conventional (YTM, Spotify, Tidal, Deezer, Jellyfin).
  - But it takes 84 px of height on every page while anything plays, and it uses two surfaces for
    one video.
- **Rejected earlier:**
  - a title-bar "LCD" (Apple Music), because it fights the centred search;
  - the original bar inside the content card;
  - revision 1's bar plus a separate floating video player;
  - revision 2's video docked in the sidebar column.

## 3. Decided behaviour (B)

### 3.1 The rules

1. **One player, one item.** Song, film or clip: whatever plays is shown once.
2. **Starting something replaces the item** (YouTube, Y13). "Play next" / "Add to queue" keep the
   queue. Music does not resume after a video.
3. **Nothing playing → nothing shown.** **× stops playback**, saves the position, ends the OS media
   session (SMTC / MPRIS / Now Playing), and removes the widget and the grid's padding. A toast
   offers **Resume** for 4 s. After that, Continue watching / Recently played has the item.
4. **Sizes of the one player:**

| Size | Song | Video | Frames |
|---|---|---|---|
| **Pill** (browsing) | 420 × 64 glass: art 40, title / artist, prev · play · next, ⌃ expand, ×, a progress line along the bottom | — | 2, 9 |
| **Picture card** (browsing) | — | The same widget, grown upward: the live picture 408 × 230 on top, the pill row under it | 3, 10 |
| **Player page** | In the content card: the art large in the middle, with the full **Now playing controls card floating** in glass at the bottom. Up next / Info opens as a **floating glass panel** on the end side. | In the content card: the picture **fills the card** (like the Player stage), with the title chip, the full **Player controls card** and the Up next / Info panel all **floating** over it in glass | 5, 7 / 4, 8 |
| **Full screen** | — | Today's Player chrome (glass controls that auto-hide, ADR 0008) | (Player boards) |
| **OS mini player window (P)** | Optional, as in flow 02. While it is out, the in-app widget is hidden: the item is still shown once. | | — |

### 3.2 The open player page: large media, floating controls, floating panel

- **Layout.** The art or picture is large; nothing is docked, and the page never narrows.
  - **Song:** the art (380 px) and its title sit in the middle of the content card, over a soft glow
    taken from the accent. The card stays the page's own surface, so it costs nothing to draw.
  - **Video:** the picture fills the content card edge to edge, as the Player's stage does. A glass
    title chip floats at the top-start corner, with ⌄ to collapse.
- **Controls card.** A **floating glass card** along the bottom of the content card, 16 px inset.
  When the panel is open, its end edge stops 16 px before the panel, so the two never overlap.
- **No duplicated transport.** While the player page is open, **the floating widget is hidden**, and
  the controls card is the only transport on screen. Collapsing (⌄, Esc, Back) removes the card and
  brings the widget back in its corner (MORPH 160 ms crossfade, no fly-out).
  - Why not turn the widget itself into the card? The page needs the full set (speed, tracks,
    shuffle and repeat), and the pill has room only for prev / play / next.
- **Video controls card** (the set and order of `Player.dc.html` / `PlayerMenus.dc.html`):
  - top line: seek bar with the elapsed time at the start and the total at the end (chapter ticks
    and hover preview as in the Player);
  - second line: **play/pause** · previous · next · "42:10 / 1:58:32" · chapter title | volume ·
    **subtitles (CC)** · **audio track (♫)** · **speed (1×)** · **Up next** (panel toggle) · **mini
    player window** · **full screen** | ⌄ collapse · × stop.
- **Song controls card** (the set of `NowPlaying.dc.html`):
  - top line: seek bar with times;
  - second line: volume | **shuffle** · previous · **play/pause** · next · **repeat** | **Up next**
    (panel toggle) · ⌄ · ×.
- **Up next / Info panel.**
  - It is a **floating glass panel** on the end side, the same component and look as the Viewer's
    floating Info panel: 340 px wide, 16 px from the card's top, end and bottom edges, standard glass,
    tabs **Up next · Info** and ×.
  - It floats **over** the page. The song art re-centres in the free space; the video picture stays
    full size underneath.
  - **Open / close:** the Up next button in the controls card, the panel's ×, or Esc (which closes
    the panel first, then the page).
  - **Motion:** PANEL from `docs/design/motion.md`. It enters in 200 ms `Soft` with a fade and 4 px
    from the end edge, and leaves in 150 ms `Exit`, opacity only. Reduced motion makes it instant.
  - **RTL:** the panel is on the left (the end side in Arabic) and enters from the
    left edge (frame 8).
  - **Default:** **closed the first time**, then **remembered** (one global setting), exactly like the
    Viewer's Info panel (design spec: "info panel open" is persisted globally).
- **Tabs:**
  - **Up next**: the queue, with the playing item highlighted, drag to reorder, and "Save as
    playlist" for songs.
  - **Info**: file, format, resolution, codec, location.
  - Left out: Lyrics (it becomes a tab once lyrics exist; unbuilt features are hidden), and Comments
    / Related (not meaningful for local files). Chapters are on the seek bar, as in the Player.
- **Video / Audio only:** a switch for video items, adapted from YTM's Song / Video switch (Y9). It is
  not drawn: it lives in the audio-track menu, to keep the card calm. Audio only stops video decoding
  (mpv `vid=no`) and keeps the position.
- **Glass cost on the page:**
  - Song page: the panel and the controls card sit over a static page. They blur once and are then
    idle.
  - Video page: both sit over a moving picture, exactly as today's Player chrome does (ADR 0008
    budget). The same cheap path as §3.6 applies.

### 3.3 Moving between sizes

| From → to | How | Motion (`docs/design/motion.md`) |
|---|---|---|
| Nothing → pill or card | Start playing | PANEL 200 ms: fade plus a 4 px rise. The grid's bottom padding is applied at the same time (no scroll jump: the padding is added below the last row). |
| Pill ↔ card | The item changes between audio and video | 160 ms `Soft` size change, anchored at the bottom-end corner |
| Pill or card → player page | Click the widget (not its buttons), ⌃, or Ctrl+Shift+P. **Decided:** a video opens the page when it starts; a song stays in the pill (YTM opens it for everything, Y4). | MORPH 160 ms |
| Player page → pill or card | ⌄, Esc, Back | MORPH 160 ms |
| Player page → full screen | Full screen button, F, double-click the picture | CHROME_IN 150 ms |
| Any → nothing | ×, or the end of Up next | 150 ms `Exit`, opacity only; then the toast |

### 3.4 Placement and dragging

- **Default:** the bottom-end corner of the content card, 16 px inset (YTM's corner, S2). In RTL
  that is the bottom-left (frame 10).
- **Dragging (decided):** only between the **two bottom corners** (bottom-end, bottom-start). The
  widget snaps with SETTLE (200 ms), and the side is remembered (global).
  - The top corners are not allowed: they would cover page titles and toolbars, and the grid would
    need top padding as well.
  - The cost is a position change of one floating layer plus a padding side. There is no relayout of
    the grid's columns.
- The widget never covers the sidebar, the title bar or a dialog. Menus and dialogs open above it.

### 3.5 Grid and page padding

While the widget is shown, every scrolling page gets **bottom padding = widget height + 32 px**:
- 96 px for the pill;
- about 330 px for the video card.

This lets the last row scroll fully clear of it. It is applied to the scroll content, not the
viewport, so nothing jumps under the cursor (design spec: never move content under the cursor). It is
removed on ×.

### 3.6 Glass cost while content moves behind it (performance rule)

**Cheap path:**
- Blur **only the widget's rectangle** plus the refraction margin, at **half resolution**.
- Recompute the blur **only on frames where something behind it changed**: a grid scroll, a
  thumbnail arriving, the video frame under a menu. **When idle, nothing is redrawn and no frame is
  scheduled** (idle CPU 0 %).
- While the video card plays, its own picture is not behind the glass. Only the control row's strip
  needs the backdrop, so the per-frame cost is one small blur of about 420 × 60 px.
- This follows ADR 0008's port (frost 13), with its budget rule: glass ships only within the spike's
  measured numbers.

**Fallback:** a flat translucent fill (`card` at 92 % alpha, 1 px rim, no blur) on software rendering,
"Reduce transparency", battery saver, and in goldens. Same size, same layout.

**To measure in the build PR:**
- frame time while flinging the grid with the pill shown, compared with no widget;
- idle CPU with the widget shown;
- GPU memory.

### 3.7 Photos, clips, Viewer

- **Timeline clips** play inline in the Viewer, as in Google Photos and Immich. They are not the
  player's item. Opening a clip with sound **pauses** the player; there is no auto-resume.
- In the photo **Viewer**, the widget is hidden under the Viewer and playback continues. Media keys
  and the OS overlay control it, and Esc returns to the page with the widget.
- **"Explore cleanly"** (the owner's point): × is always one click away on the widget, and closing
  leaves no trace on screen except the 4 s Resume toast.

### 3.8 Keyboard

| Key | Action |
|---|---|
| Media Play/Pause, Next, Previous | Act on the player **while something plays** (the widget is visible or the page is open) |
| Space / K | Play/pause, when no text field has focus and no Viewer is open |
| J / L | −10 s / +10 s |
| Ctrl+← / Ctrl+→ | Previous / next item |
| Ctrl+Shift+P | Open or close the player page |
| F | Full screen (video) |
| Esc | Leave full screen, then close the player page |
| P | OS mini player window |

**After ×, nothing plays, so these keys do nothing.** The OS media session is ended, so the system
overlay disappears too. Resume comes from the toast or from Recently played / Continue watching.

The widget is in the Tab order after the page content (F6 cycles sidebar → content → player).

### 3.9 RTL and themes

- **RTL:** the widget sits at the bottom-left, text is right-aligned, and ⌃ and × are on the outer
  side. Transport icons, the seek bar and the progress line stay LTR (design spec, Material).
- **Themes:** dark glass in Sapphire and the other dark themes, light glass in Daylight (owner
  decision 2026-12-07). Accent #38bdf8 / #2563eb.

### 3.10 Differences from the current design spec (listed for the owner)

1. **Today's Player view becomes the full-screen size of the one player.** The player page (frame 4)
   is the normal expanded state, and flow 02 (P / PiP) stays.
2. **No bar.** The context-menu spec §3.9 "Docked bar" menu moves to the widget: Pause/Play ·
   Previous · Next · Open player · Stop.
3. **Floating over content** is allowed for this one widget. The grid's padding (§3.5) keeps every
   item reachable.
4. **Side panels float** (Up next, Info, later Lyrics). The design spec's old exception for a docked
   panel that pushes content is gone for every panel, matching the owner's removal of the Viewer's
   docked Info mode.

## 4. Decisions (owner, 2026-12-07)

1. **Option B**, the floating glass player. Option A is history (§2).
2. **The player page opens by itself for videos only.** Songs stay in the pill.
3. **Dragging** between the two bottom corners, with a snap; the side is remembered.
4. **Side panels float** (Up next, Info, later Lyrics), like the Viewer's Info panel. They are
   closed the first time, then remembered.

No open questions. Next step: a feature spec (`docs/specs/`) with acceptance criteria built from §3,
including the perf measurements listed in §3.6.
