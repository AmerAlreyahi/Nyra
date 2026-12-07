# Now playing: how players handle the current media, and what Lucidra should do

Status: **proposal for the owner** (2026-12-07). Nothing here is built. Mockups:
`design/canvas/NowPlayingStudy.dc.html` (page "Now playing study"), render
`design/canvas/now-playing-study.png`.

Owner, 2026-12-07: *"look for the best behaviour for the currently playing media, maybe like how
Spotify handles that … I hate the current method; it needs more study of the most popular players'
behaviours. This app looks like Immich and Google Photos — great for photos only."* The current
method is the docked bar **inside the content card** (screenshot of the owner's build; also
`LibraryMusic.dc.html`).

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

### 1.4 What the evidence says

1. **Every library-first music app puts the current-media control in an app-level strip along a
   window edge**: the bottom (Spotify, YouTube Music, Tidal, Deezer, Amazon, Jellyfin, WMP, MusicBee,
   Strawberry) or the top (Apple Music, Elisa, foobar, Rhythmbox). **None puts it inside a page
   card.** The closest case, VLC 4's library mini player, has open bugs because of it. Lucidra's
   current bar sits inside the content card, so it reads as part of whatever page is open. That is
   the "current method" the owner dislikes.
2. **Expanding** happens either as a page/panel inside the main window (Spotify panel, Jellyfin
   page, YouTube Music page) or as full screen. The bar stays as the single place for transport. In
   YouTube Music's page the bar is hidden because the page has its own controls.
3. **Video is treated differently from audio.** It gets its own full player. When you leave the
   player while it plays, it becomes a **floating mini player** (YouTube in the page, Apple TV / WMP /
   Spotify as an OS window). Jellyfin explicitly hides the audio bar for video.
4. **The bar hides when nothing plays** in Jellyfin and VLC. Spotify always shows it, because it is
   only a music app. For a mixed library, hiding it is the better fit: photo-only users never see an
   empty player.
5. **One thing plays at a time** everywhere. A second media item replaces or pauses the first.

## 2. Options

### A: one window-wide bar, only while audio plays (recommended)

A 76 px bar spans the window bottom, under both the sidebar and the content card, 12 px from the
edges, with the same flat surface and 16 px radius as the two cards. The sidebar and content cards
end above it. When nothing has played, there is no bar at all.

- **Pros**
  - It matches the dominant convention (Spotify, YouTube Music, Tidal, Deezer, Jellyfin, WMP), so
    music reads as a mode of the whole app, not a page widget.
  - It never covers photos.
  - It is flat, so it costs nothing to draw and has no blur.
  - There is one place for audio controls on every page.
- **Cons**
  - 100 px less height while audio plays.
  - Layout changes once, when the bar appears (cards shrink, with no motion inside them).

### B: floating glass pill over the content (runner-up)

A 600 × 64 Liquid Glass pill, centred 16 px above the bottom of the content card.

- **Pros**
  - No height lost.
  - It is the same standard floating widget as menus and the video mini player.
- **Cons**
  - It covers the last row of tiles, so the grid needs bottom padding anyway.
  - It sits in the grid's scroll path: glass re-blurs on every scroll frame (AGENTS.md performance
    rule, ADR 0008 budget).
  - No desktop music app in the list uses it as its main audio control. It is a video pattern
    (YouTube).

### C: title-bar "LCD" (Apple Music)

Now playing is shown in the 48 px top bar.

- **Pros**
  - Zero height cost.
- **Cons**
  - It competes with the centred search field and the window drag area.
  - It is unfamiliar on Windows and Linux.
  - It is cramped in Arabic.

### D: keep the bar inside the content card (today)

Rejected. It belongs to the page, not the app, and the owner dislikes it.

## 3. Recommended behaviour (A)

### 3.1 States

| State | What is on screen | Mockup frame |
|---|---|---|
| Nothing has played | No bar. The cards run to the window bottom (as today). | 1 |
| Audio playing or paused | The window-wide bar. Music in the sidebar gets a small static level indicator (three accent bars) while audio plays. | 2, 6, 7 |
| Now playing (expanded) | Clicking the art or title, ⤢, or **Ctrl+Shift+N** open Now playing **as a page in the content card**: large art, title, artist · album · year, format line. It is a route in back/forward. The bar stays: transport is never duplicated. Up next opens with it. ⌄, Back or Esc returns to the previous page. | 3 |
| Up next (queue) | The queue button (or **Ctrl+Shift+Q**) opens a 340 px **Up next column** at the end of the content card, on any page. The page reflows once to fewer columns. It is the same component as in Now playing. | 4 |
| Audio stopped / queue cleared | The bar leaves (opacity, 150 ms) and the cards grow back. | — |
| Narrow window | < 1100 px: shuffle and repeat move into a ⋯ menu, and volume becomes an icon with a popover. < 760 px: art, title, play and next only; the scrubber becomes a 2 px line along the bar's top edge (YouTube Music / Spotify mobile pattern). | (text only) |

Bar contents (start → end): 48 px art · title / artist · album (ellipsis) | shuffle · prev ·
**play** · next · repeat, with the scrubber and times under them | queue · volume · ⤢.

What is left out on purpose: a like button (Favorites is for photos for now), lyrics and devices
(those features do not exist yet; menu rows for unbuilt features are hidden, per the owner's
2026-12-07 decision).

### 3.2 Motion (`docs/design/motion.md`)

| Change | Token |
|---|---|
| Bar enters | PANEL enter 200 ms `Soft`: fade plus a 4 px rise. The cards' bottom edge moves with the same timing. |
| Bar leaves | 150 ms `Exit`, opacity only |
| Up next column | PANEL 200 / 150 ms, fade plus 4 px from the end edge |
| Now playing page | Route change: content crossfade 160 ms (`MORPH`). No hero animation from the art. |
| Play / pause, next, seek | Instant |
| Reduced motion | Everything is instant |

### 3.3 Video

- **Videos open in the Player** (full window, existing design). The audio bar is not shown there
  (Jellyfin does the same).
- **Back** from the Player while a video plays: the video continues in an **in-app glass mini
  player**, 400 × 225, in the content card's bottom-end corner with a 16 px inset (frame 5).
  - Drag to any corner (SETTLE 200 ms).
  - Hover shows the title, ⤢ (back to the Player at the same position) and ✕ (stop and save the
    position). Transport and a thin scrubber sit at the bottom.
  - This is YouTube's desktop miniplayer behaviour. It uses the one standard Liquid Glass look
    (ADR 0008).
- **Close** (✕ / Ctrl+W) from the Player stops the video and saves the position, as Infuse, Plex
  and VLC do.
- **P** still pops the video out to the OS-level mini player window (flow 02) for watching while
  using other apps. It uses the same component and look.
- **Clips in the Timeline** (phone videos) play in the **Viewer**, as in Google Photos and Immich,
  and stop when the Viewer closes. They never leave a mini player: a clip is a moment, not a
  session.

### 3.4 Several media at once

- **One thing plays at a time** (one mpv instance; this is also the performance-first choice).
- Opening a video or a Timeline clip while music plays **pauses the music**. The bar stays and shows
  it paused, so one click resumes it.
- It does **not** auto-resume when the video ends. No listed app does, and an unexpected burst of
  music is worse than one click.
- Starting music while the video mini player is up stops the mini player (its position is saved).
- Playing audio while the Viewer is open (slideshow with music is a later feature) does not change
  this rule.

### 3.5 Viewer and Player full-window chrome

- **Viewer (photos)**: the bar is hidden behind the Viewer, like YouTube Music's full page, and the
  music keeps playing.
  - Media keys and the OS media overlay (SMTC / MPRIS / Now Playing via `souvlaki`, PLAN.md) control
    it.
  - Space stays the Viewer's own key.
  - Esc returns to the library, where the bar is.
- **Player (video)**: covers everything, and the music is paused (§3.4).

### 3.6 Keyboard

| Key | Action |
|---|---|
| Media Play/Pause, Next, Previous | Always act on the current media, through the OS integration |
| Space | Play/pause when focus is not in a text field and no Viewer or Player is open |
| Ctrl+Shift+N | Open or close Now playing |
| Ctrl+Shift+Q | Open or close Up next |
| Ctrl+← / Ctrl+→ | Previous / next track |
| Esc | Close Up next, then leave Now playing |

The bar's controls are in the normal Tab order after the content (F6 cycles sidebar → content →
bar).

### 3.7 RTL

The bar mirrors: art and title at the start (right), queue and volume at the end (left). The
transport icons and the scrubber stay LTR (frame 7). The level indicator sits at the row end, as in
LTR.

### 3.8 Making Music and Videos feel first-class (restrained)

- The bar itself is the main signal: the app has a player, not only a viewer.
- A **level indicator** on the Music / Videos sidebar row shows what is playing. It is static
  (performance rule): no animated equaliser.
- **Music and Videos pages** get a "Recently played" / "Continue watching" row at the top (frame 6).
  The data already exists (positions are saved).
- Optional, owner's choice (question 3): a start page setting (Timeline / Music / Videos). The
  sidebar groups could also be relabelled so the LIBRARY group reads as "PHOTOS", next to MEDIA.

### 3.9 Known differences from the current spec (listed for the owner)

1. The Up next column **pushes** the page instead of sliding over it. Design spec README §1 says
   panels slide over content. Reasons: readable song names over photos, no blur cost while
   scrolling, and it matches Spotify. It is opened only by an explicit click, so nothing moves on
   its own.
2. The bar is a **flat shell surface**, not glass. It does not float. Glass stays for widgets that
   float over media (menus, the mini players, Viewer and Player chrome), per ADR 0008.
3. The context-menu spec §3.9 "Docked bar" menu (Pause/Play · Previous · Next · Go to Now playing)
   stays valid for the new bar.

## 4. Questions for the owner

1. **Placement:** A (window-wide bar while audio plays, recommended) or B (floating glass pill)?
2. **Video Back:** when you press Back in the Player while a video plays, should it keep playing in
   the in-app mini player (recommended, as YouTube does), or pause?
3. **Start page and labels:** do you want a "Start on: Timeline / Music / Videos" setting, and
   should the LIBRARY group be called PHOTOS?
4. **Up next:** a column that narrows the page (recommended), or a glass panel over the page?
5. **Music while viewing photos:** is it enough that the bar is hidden in the Viewer, with media
   keys working? Or do you want a small glass "now playing" chip in the Viewer's toolbar that fades
   with the chrome?
