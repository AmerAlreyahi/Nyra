# Now playing: how players handle the current media, and what Lucidra should do

Status: **revision 2, proposal for the owner** (2026-12-07). Nothing here is built. Mockups:
`design/canvas/NowPlayingStudy.dc.html` (page "Now playing study"), render
`design/canvas/now-playing-study.png`.

Owner, 2026-12-07: *"look for the best behaviour for the currently playing media, maybe like how
Spotify handles that … I hate the current method; it needs more study of the most popular players'
behaviours. This app looks like Immich and Google Photos — great for photos only."* The current
method is the docked bar **inside the content card** (screenshot of the owner's build; also
`LibraryMusic.dc.html`).

Owner on revision 1 (frame 5, which showed the bar with paused music **and** a floating video
mini player): *"why do we need both? Please look more at how YouTube Music does it, I think it is
super solid, instead of guessing things."* Revision 2 adds §1.5 (YouTube Music from evidence) and
replaces the recommendation with **one player for songs and videos** (§2–§3).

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

1. **Every library-first music app puts the current-media control in an app-level strip along a
   window edge**: the bottom (Spotify, YouTube Music, Tidal, Deezer, Amazon, Jellyfin, WMP, MusicBee,
   Strawberry) or the top (Apple Music, Elisa, foobar, Rhythmbox). **None puts it inside a page
   card.** That is why today's bar reads as part of whatever page is open.
2. **Expanding happens inside the main window**: the Spotify panel, the Jellyfin page, the YouTube
   Music player page. Full screen is a further step.
3. **One thing plays at a time**, in every app checked.

### 1.5 YouTube Music, and how other apps handle video in the same player

How sure each row is:
- **Doc**: Google help page or YouTube blog.
- **Src**: source code of [th-ch/youtube-music](https://github.com/th-ch/youtube-music) (MIT). It is
  an Electron wrapper around music.youtube.com whose plugins select YTM's own DOM elements and
  attributes, so they show the web app's real player states. Read this session at `main`.
- **Press**: a teardown or news article, with its date.
- **Known**: the behaviour as widely known, **not confirmed by a source this session**.

| # | What YouTube Music does | Evidence |
|---|---|---|
| Y1 | There is **one player** in the page. The bottom bar (`ytmusic-player-bar`) holds the transport (`left-controls`), the time and the thin `#progress-bar`, the thumbnail and title (`middle-controls`, `thumbnail-image-wrapper`) and the volume, repeat, shuffle and expand button (`right-controls`, `.toggle-player-page-button`). | Src: `src/providers/song-info-front.ts`, `plugins/picture-in-picture/{renderer.tsx,style.css}`, `plugins/captions-selector` |
| Y2 | The **player page** (`ytmusic-player-page`) is the expanded state of that same player. The app layout carries `player-page-open` / `player-ui-state="PLAYER_PAGE_OPEN"`. The page has a **main panel** (`#main-panel`) holding the player (`#player`, with `#song-image` for art and `#song-video` for video) and a **side panel** (`.side-panel`) with tabs. | Src: `plugins/unobtrusive-player/index.ts`, `plugins/ambient-mode/index.ts`, `plugins/video-toggle/{index.tsx,force-hide.css}` |
| Y3 | The side panel tabs are **Up next, Lyrics, Related**. Up next lives in the player page, not in a panel that opens over other pages. | Press: [9to5Google, 2024-03-04](https://9to5google.com/2024/03/04/youtube-music-web-player-redesign/) |
| Y4 | **Pressing play on a song opens the player page by itself.** A plugin exists only to stop that ("Prevents the player from popping up when playing a song"). It closes the page by clicking `.toggle-player-page-button` when `player-ui-state` is `PLAYER_PAGE_OPEN`. | Src: `plugins/unobtrusive-player`, `i18n/resources/en.json` |
| Y5 | Closing the player page leaves the bar, the "compact miniplayer docked at the bottom". | Press: [9to5Google, 2024-03-04](https://9to5google.com/2024/03/04/youtube-music-web-player-redesign/) |
| Y6 | **The player element itself has a `MINIPLAYER` state** (`ytmusic-player[player-ui-state='MINIPLAYER']`), next to `FULLSCREEN`. The player has a `.player-minimize-button`. So the same video element shrinks; no second player is created. | Src: `plugins/precise-volume/volume-hud.css`, `plugins/ambient-mode/style.css`, `src/music-player.css`, `plugins/picture-in-picture/renderer.tsx` |
| Y7 | That miniplayer sits **in the lower-left corner** of the YTM website, above the bar. A Firefox add-on exists only to remove it ("Removes the miniplayer in the lower-left corner from the YouTube Music website", v1.0, 2024-07-25). | Doc (add-on listing): [No YouTube Music Miniplayer](https://addons.mozilla.org/en-US/firefox/addon/no-youtube-music-miniplayer/) |
| Y8 | It is the **live video** while a music video plays and the player page is closed. For a song shown as art (no video), the bar thumbnail is enough. | Known. Consistent with Y6 and Y7; the exact rule for songs was not confirmed. |
| Y9 | **Song / Video switch**: on music tracks that have a video, a switch at the top of the player page flips between the album audio (art shown) and the music video, **keeping the playback position**. When there is no video, the switch is greyed out or missing. In YTM's data a track without video is `MUSIC_VIDEO_TYPE_ATV`, and the player then shows `#song-image` instead of `#song-video`. | Doc: [YouTube blog, 2019-07-18](https://blog.youtube/news-and-events/youtube-music-now-lets-listeners-switch), [YTM Help: audio-only or video mode](https://support.google.com/youtubemusic/answer/6313574). Press: [9to5Google, 2022-03-02 (web switcher)](https://9to5google.com/2022/03/02/youtube-music-switcher/). Src: `plugins/video-toggle/index.tsx` |
| Y10 | **Don't play music videos** (Settings › Data saving) makes playback audio-only. If only a video file exists, the video plays in audio-only mode. | Doc: [YTM Help](https://support.google.com/youtubemusic/answer/6313574) |
| Y11 | **Full screen** is a state of the same player (`player-ui-state='FULLSCREEN'`, `.fullscreen-button`, `.exit-fullscreen-button`). | Src: `src/music-player.css`, `plugins/picture-in-picture/renderer.tsx` |
| Y12 | **Narrow window**: YTM "starts aggressively pruning the interface" (like and dislike disappear). There is a newer bar variant (`is-mweb-player-bar-modernization-enabled`) with centred controls. | Press: [DEV, "How I hijacked YouTube Music's DOM"](https://dev.to/kakeroth/how-i-hijacked-youtube-musics-dom-to-build-a-custom-mini-player-3m23), [Android Authority](https://www.androidauthority.com/youtube-music-web-interface-3736889/). Src: `src/renderer.ts` |
| Y13 | **Starting something else replaces what plays.** "Play" on a song, album or video starts it and builds a new Up next. "Play next" and "Add to queue" in the ⋯ menu keep the current queue. | Known (no YTM help page found). "Play next" vs "Add to queue": [user thread](https://community.spotify.com/t5/Live-Ideas/Add-quot-Play-next-quot-Button-like-YouTube-Music-Has/idc-p/6613353) |
| Y14 | **Keyboard**: no official YTM shortcut page was found. YouTube's own help lists `k`/Space play/pause, `j`/`l` ∓10 s, `f` full screen (Esc exits), `i` Miniplayer, Shift+N next. | Doc: [YouTube keyboard shortcuts](https://support.google.com/youtube/answer/7631406) |

How other apps handle video in the same player:

| App | Behaviour | Evidence |
|---|---|---|
| **YouTube (main site)** | One player. Miniplayer (`i`) shrinks the playing video into a corner of the page while you browse. Expand returns to the watch page, Esc or ✕ closes it. Clicking another video on Home **replaces** what plays in the miniplayer. | Doc: [YouTube Help](https://support.google.com/youtube/answer/9162927) |
| **Spotify desktop** | Music videos play **in the Now Playing view** (the right panel), using "Switch to video" / "Switch to audio" above the title. Switching back resumes "from the nearest matching point". Users report that closing the view stops the video for some and keeps it in a corner for others. | Doc: [Spotify: music videos](https://support.spotify.com/us/article/music-videos/). Forum: [video podcasts](https://community.spotify.com/t5/Desktop-Windows/Disable-Video-on-desktop-app/m-p/7159810/highlight/true) |
| **Apple Music (Mac)** | No official page found on where music videos play. One user reports a video jumping to full screen. | Forum: [Apple Discussions](https://discussions.apple.com/thread/254597843) (weak) |
| **Jellyfin web** | Video uses its own full player, and the audio bar hides for local video (`MediaType === 'Video'`). | Src: [`nowPlayingBar.js`](https://github.com/jellyfin/jellyfin-web/blob/master/src/components/nowPlayingBar/nowPlayingBar.js) |

**What this means for Lucidra.** YouTube Music never shows two players. The bar, the player page,
the lower-left video and full screen are **four sizes of one player** (Y1, Y2, Y6, Y11). The
lower-left video is the same element shrunk, sitting directly above the bar. It is not a second
widget with its own transport. Revision 1's frame 5 broke this: it showed two transports for two
items at once.

## 2. Options

Revision 1 compared a window-wide bar (A), a floating glass pill (B), a title-bar "LCD" (C) and
today's in-card bar (D). A is kept as the base, because YouTube Music is an A app. **B is dropped**:
no YTM evidence supports it. C and D stay rejected (D: the owner dislikes it; C: it fights the
centred search). This revision has one question left: how to show a playing **video** while
browsing.

| | V1 · Docked live video above the bar (YTM, recommended) | V2 · Video only in the player page (Spotify-like) | V3 · Live video inside the bar thumbnail |
|---|---|---|---|
| What happens when you browse away | The picture stays live in a 256 × 144 slot at the bottom of the sidebar column, attached to the bar | The picture is hidden; sound continues; the bar shows the poster | The 85 × 48 thumbnail shows the live picture |
| Evidence | Y6, Y7 (YTM); YouTube miniplayer | Spotify (help page + forum, behaviour inconsistent) | None found |
| For | Exactly YTM's model; the video is never lost; one transport | Simplest; zero GPU cost while browsing | No extra space |
| Against | 152 px of sidebar height while a video plays collapsed | Watching a film and browsing at once is gone | Too small to watch; looks like a glitch |

**Recommendation: V1.** It is a setting, on by default, to match YTM's own "remove the miniplayer"
demand (Y7). When it is off, it behaves like V2.

## 3. Recommended behaviour: one player

### 3.1 The rules

1. **One player, one item.** A song, a film or a clip with sound: whatever plays is the player's
   item. Two never play together. There is one mpv instance, which is also the performance-first
   choice.
2. **Starting something replaces the item** (Y13; YouTube main site, §1.5).
   - "Play" on a song, album, video or folder starts it and makes a new Up next from where it was
     started.
   - "Play next" / "Add to queue" (context menu, Playback group) insert it and keep the current
     item playing.
   - Opening a film while a song plays therefore stops the song, and the film's folder or series
     becomes Up next.
   - There is no auto-resume of the song afterwards; it is in Back history and in "Recently played".
3. **Four sizes of the same player** (Y1, Y2, Y6, Y11):

| Size | Song | Video | Mockup |
|---|---|---|---|
| Nothing playing | No bar | No bar | 1 |
| **Bar** (collapsed) | Bar: art, title, artist · album | Bar: poster (16:9), title, folder · resolution. **Plus the live picture docked above the bar** (V1) | 2, 6 / 5, 7 |
| **Player page** (expanded) | In the content card: art, title, artist · album · year, and a side panel with **Up next** · Lyrics (Lyrics hidden until built) | In the content card: the picture in the art's place, the **Video / Audio only** switch above it, side panel **Up next** · Chapters | 3 / 4 |
| **Full screen** | (not for songs, as in YTM) | Today's Player chrome: Liquid Glass controls that auto-hide (ADR 0008). The Player view **becomes this size** of the one player. | 8 |

4. **The bar is the only transport** in the bar and player-page sizes. The docked video has only
   ⌃ (open the player page) and ✕ (stop). Full screen has its own glass controls because the bar
   is not visible there.

### 3.2 Moving between sizes

| From → to | How | Motion (`docs/design/motion.md`) |
|---|---|---|
| Nothing → bar | Start playing anything | PANEL 200 ms: fade plus a 4 px rise; the cards' bottom edge moves with it |
| Bar → player page | Click the bar (not its buttons) or ⌃ (Y1, Jellyfin's behaviour too). **A video opens the player page when it starts** (Y4). **A song does not**, so music can start without leaving the page you are on (owner question 3). | Route crossfade, MORPH 160 ms |
| Player page → bar | ⌄, Esc or Back. A video goes on playing in the dock. | MORPH 160 ms; the picture appears in the dock without a fly-out animation |
| Player page → full screen | ⤢ in the bar, F, or double-click the picture | CHROME_IN 150 ms |
| Full screen → player page | Esc, F | Instant / CHROME_OUT |
| Any → nothing | ✕ in the dock, Stop in the bar's menu, or the end of Up next | 150 ms `Exit`, opacity only |

### 3.3 Local files instead of YouTube's catalogue

YouTube Music's Song/Video switch (Y9) depends on its catalogue holding two versions of a track.
Lucidra's files hold one stream each, so the switch is adapted:

| Item | Has | Player page shows | Switch |
|---|---|---|---|
| Song (FLAC, MP3, …) | Audio, maybe embedded art | Art | None (as YTM does when there is no video) |
| Film, episode, phone video | Video + audio | Picture | **Video / Audio only**. Audio only hides the picture and stops video decoding (mpv `vid=no`): keep listening to a concert or a talk with no GPU cost. The position is kept (Y9). |
| Music video (a video file in a Music folder, or tagged) | Video + audio | Picture | Video / Audio only, as for a film |

**Settings › Player › "Show the video while browsing"** (on by default) controls the dock (V1). Off
behaves like V2: browsing away hides the picture, and the sound continues.

### 3.4 Photos and clips

- **Timeline clips** (short phone videos) play **inline in the Viewer**, muted-first and on screen
  only, as in Google Photos and Immich. They are not the player's item.
- If the player is playing, opening a clip with sound **pauses the player**. It is not resumed
  automatically; one click on the bar does it.
- "Play in player" on a clip (context menu) makes it the player's item under rule 2.
- In the photo Viewer, the bar and the dock are hidden under the Viewer. Playback continues, and
  media keys and the OS media overlay (SMTC / MPRIS / Now Playing via `souvlaki`, PLAN.md) control
  it.

### 3.5 The OS mini player window (P)

Optional, as today (flow 02). **P** moves the current item, song or video, into the always-on-top
window. While it is out, the bar shows "Playing in mini player" and the dock is empty, so the item
is still shown only once. P, ⤢ or Esc in that window brings it back to the size it left from.

### 3.6 Bar contents and narrow windows

- **Bar** (start → end): art or poster · title / second line | shuffle · prev · **play** · next ·
  repeat, with the scrubber and times under them | volume · ⤢ (video only) · ⌃ / ⌄.
- No queue button: Up next lives in the player page (Y3).
- No like, lyrics or devices: those features do not exist yet (rows for unbuilt features are hidden,
  owner decision 2026-12-07).
- **< 1100 px**: shuffle and repeat move into ⋯, and volume becomes an icon with a popover.
- **< 760 px**: poster/art, title, play and next only. The scrubber becomes a 2 px line along the
  bar's top edge, as YTM's `#progress-bar` does. The player page drops its side panel; Up next
  becomes a tab under the art.
- **Dock**: when the sidebar is collapsed to its rail, or the window is under 900 px tall, the dock
  hides (V2 behaviour) and the bar shows the poster.

### 3.7 Keyboard

| Key | Action |
|---|---|
| Media Play/Pause, Next, Previous | Always act on the player, through the OS integration |
| Space | Play/pause when no text field has focus and no Viewer is open (`k` also works, as on YouTube) |
| J / L | −10 s / +10 s (YouTube's keys) |
| Ctrl+← / Ctrl+→ | Previous / next item |
| Ctrl+Shift+P | Open or close the player page |
| F | Full screen (video) |
| Esc | Leave full screen, then close the player page |
| P | OS mini player window |

The bar's controls come in the normal Tab order after the content (F6 cycles sidebar → content →
bar).

### 3.8 RTL

The bar mirrors: art or poster and title at the start (right), volume and ⌃ at the end (left). The
sidebar column moves to the right, and the dock moves with it. The transport icons and the scrubber
stay LTR (frame 7).

### 3.9 Music and Videos as first-class

- The single player itself is the main signal: whatever plays, it is visible on every page.
- A static level mark on the Music or Videos sidebar row shows where the item comes from.
- "Recently played" and "Continue watching" rows go at the top of the Music and Videos pages
  (frame 6). Positions are already saved.

### 3.10 Differences from the current design spec (listed for the owner)

1. The **Player becomes the full-screen size of the one player**. Its separate back-arrow page is
   gone, and its title bar and back button become "exit full screen". Flow 02 (P / PiP) is
   unchanged.
2. The **in-app floating video mini player of revision 1 is removed.** The dock is part of the
   sidebar column. It is not floating and not glass, and it has no transport of its own.
3. The bar is a **flat shell surface**, not glass, because it does not float. Glass stays for the
   full-screen chrome, menus and the OS mini player window (ADR 0008).
4. **Up next exists only in the player page**, as in YTM. Revision 1's Up next column over other
   pages is dropped.
5. The context-menu spec §3.9 "Docked bar" menu (Pause/Play · Previous · Next · Go to Now playing)
   stays, renamed "Open player".

## 4. Questions for the owner

1. **Starting a video while music plays:** replace the item and its Up next, as YouTube Music does
   (recommended)? Or should Lucidra resume the music after the video ends, which YTM does not do?
2. **Docked live video (frames 5, 7):** keep the picture above the bar while you browse (YTM's
   lower-left miniplayer, recommended, with a setting to turn it off)? Or hide it and keep only the
   sound (the Spotify-like option)?
3. **Auto-open the player page:** YTM opens it for everything you play. Recommended: open it for
   videos, keep the page you are on for songs. Or open it for both, exactly like YTM?
4. **Start page:** add "Start on: Timeline / Music / Videos" in Settings, so a music-first user
   doesn't land on photos?
