# Owner decisions, 2026-12-07 (look and feel, menus)

Answers to the polish proposal (`docs/design/research/2026-12-07-why-ms-photos-looks-better.md`)
and the context-menu design (`docs/design/flows/context-menus.md`).

| Topic | Decision |
|---|---|
| "Blur" | The owner means **Liquid Glass** (ADR 0008), not an OS window backdrop. No Mica/Acrylic for now. |
| Iris accent | **Dropped.** Sapphire and Daylight go back to OpenCircle's own accents (`#38bdf8`, `#2563eb`). |
| Spacing | **More gap** between the search bar and the two main cards; **more inner padding** in cards so text is cut (ellipsis/fade) before it reaches a card's edge. Page title: the proposed 28. |
| Sidebar width | **Keep** as is. |
| Group headings | **Keep UPPERCASE.** |
| Menu rows for features not built yet | **Hidden**, not dimmed. |
| Open with… | **One row** that opens the file in the OS default app (no app list yet). |
| Glass in light vs dark themes | Initially by theme: **light themes → light glass, dark themes → dark glass.** Owner may revisit. |
| Motion | **Approved:** retune the kit to `docs/design/motion.md` (soft, short, no bounce). |
| Glass outside media (snapshot) | Explained to the owner; **waiting** for the answer. |
| Tooltips | None on universally familiar controls (design spec §1.4). |
| Viewer info panel | **Docked mode removed**; floating only. |

## Later (owner, 2026-12-07)

- **Now playing / current-media bar:** the owner dislikes the current docked bar inside the content
  card and asks for a study of how popular players handle the current media (Spotify and others)
  before redesigning it. The app reads as photo-first (like Immich / Google Photos); music and video
  need their own fitting behaviour. Study done: `docs/design/research/2026-12-07-now-playing-behaviour.md` **Decided: option B** (owner): one floating Liquid Glass player — a pill for music, the same widget grown into a picture card for video, × closes it and leaves the page clean; the player page with full controls opens automatically for videos only; side panels (Up next, Info) float like the Viewer's Info panel, never docked; the widget can be dragged between the two bottom corners (lead's recommendation, owner agreed it is nice).
- **Streaming from links (e.g. a YouTube video or playlist URL):** wanted later. PLAN §5 Phase 2
  already lists network streams with the `ytdl` hook **off by default, opt-in in Settings with a clear
  warning** (AGENTS rule 4: no network unless the user enables it). Not scheduled yet.
- **Expanded player = like the photo Viewer** (owner, later the same day): the maximised video and music player takes the whole window and shows only the content that matters — no sidebar, title bar or search; just the media with the floating glass chrome (back, title, window buttons, controls card, floating Up next / Info panel), auto-hiding like the Viewer. This replaces rev 4's player page inside the content card.

## Owner decisions, 2026-12-12 ("continue with the recommended")

| Topic | Decision |
|---|---|
| Quick-id chunk size | **64 KiB** ×3 (was 1 MiB); full hash still later in the background. |
| Binary +3.6 MB (bundled SQLite) | **Accepted.** |
| Glass outside media | **Try the one-time snapshot** (spike first, measure, then adopt if cheap). |
| Copy / Copy image | **Add `arboard`** (clipboard with images; MIT/Apache). |
| Move to Trash | **Hidden** until Lucidra has its own trash with Undo (no OS trash without Undo). |
| Settings › Library › Remove | **Asks first**, like the menu row. |
| Restored, unstopped queue at start | **Shows the paused pill.** |
| Music page | **Recently played** until the music library exists. |
| Next work | Soft fade for floating widgets and menus; library slice 2 (albums, favourites, search); media keys + OS media session. |

## Owner direction on integrations, 2026-12-12

- **Integrations are full clients, not thin links.** Each one should let users leave the server's
  web app entirely, keeping only the server's admin panel. Each may be a major version of its own.
- **Jellyfin:** the owner and friends watch films together on Jellyfin. Target: replace the Jellyfin
  web client completely: users and sign-in, libraries (films, series, collections), continue
  watching and played state synced with the server, search, subtitles and audio tracks,
  server-side transcoding when needed, downloads for offline, and watching together (Jellyfin
  SyncPlay groups).
- **Immich:** a full client: timeline, albums incl. shared albums, people, map, search incl. smart
  search, favourites, archive and trash, memories, partner sharing, upload/backup from local folders.
- **Streaming from sites** (YouTube etc., VLC-like but easier): wanted; opt-in, off by default
  (AGENTS rule 4).
- **Audio server:** the owner asks which server to centralise audio on. Lead's recommendation:
  **Navidrome** (OpenSubsonic API, light enough for small home servers, multi-user, playlists,
  scrobbling, transcoding; GPL-3.0). Alternative: Jellyfin's own music libraries (one server fewer,
  weaker music features). **Decided: Navidrome** (owner, 2026-12-12).
- **Order (owner, 2026-12-12):** library step 2 first, then **Jellyfin** (full client with SyncPlay),
  then Immich, then Navidrome. Lead to write the PLAN amendment for approval before any build.
- **keepfin** (github.com/HishamSanjag/keepfin, a friend's MIT project): today a Windows (Electron) +
  Android (Kotlin) downloader from YouTube / YouTube Music / SoundCloud etc., saving tagged files to a
  folder; no server, Docker or API in the repo yet (the friend is working on a Docker version for home
  servers). Lead's recommendation: work together loosely — downloading stays outside Lucidra; keepfin
  (or its future server) saves into folders that Navidrome / Jellyfin / Lucidra's library already watch.
  Any deeper link (e.g. "send this link to keepfin") only through a documented, opt-in local/LAN API
  agreed with its author. Not scheduled.

## Glass styles (owner, 2026-12-12)

- Three glass styles with a switch in Settings › Appearance: **5 Accent tinted (default; tint from
  the theme's accent)**, **1 Approved trial** (must match the approved design exactly; today's app
  does not), **6 Smoked** (the "no glass" choice for users who want zero glass look).
- Build 5 first. Options and renders: `docs/design/glass-options/`.
- Themes: the owner allows removing near-duplicate themes, but only after approving the list;
  Midnight OLED to become true OLED black.
- **Themes approved (owner, 2026-12-12):** remove **Obsidian**, **Mica Slate** and **Arctic Frost**
  (saved choices move to Midnight OLED, Sapphire and Daylight). **Midnight OLED** becomes true
  black: window, sidebar and cards `#000000`, separated by a faint edge; main text pure white.
- **Layout at other window shapes (later):** the owner notes the design assumes a wide window; at
  narrow or tall shapes (e.g. a portrait-ish 1440×1800 window) Settings wraps badly (mode cards'
  labels break, theme names wrap, cards cramped). Responsive layout for non-wide aspect ratios is
  to be worked on later; every new screen should be checked at a narrow/tall size too.
- **Moving to a local session:** the lead stops at a clean point (all builders merged, CI green,
  handover updated) and says so; the owner then asks for a handover prompt for the local
  orchestrator.


## Owner decisions, 2026-12-12 (local session)

| Topic | Decision |
|---|---|
| Installing test builds on the owner's PC | **Yes**; the lead may use the PC for manual tests. |
| Windows graphics API | **DX12** (always present, ~33 MB less RAM than Vulkan, no silent CPU fallback); `WGPU_BACKEND` still overrides. |
| GPU budgets (cold start ≤ 300 ms, idle RAM ≤ 80 MB) vs measured DX12 514 ms / 120 MB | **Move the budgets** for the GPU renderer: cold start ≤ 520 ms, idle RAM ≤ 125 MB (PLAN.md §2). No iced_wgpu fork. |
| Glass style names | **Keep Tinted · Liquid · Smoked** (AR ملوّن · سائل · مدخّن). |
| Midnight OLED muted text | **Keep 56 %** (4.66:1 on black, passes AA). |
| Liquid glass full-resolution mode | **Dropped** (option B): measured no visible gain on real photos (0 of 5.2 M pixels on sunset/mountains), cost +4 MB and 1.2× frame time during video. Liquid keeps its spike material at the normal half-size path. |
| Work order after glass + the six animations | **Viewer first → v0.1.0**: RAW (started, Antigravity worker), HEIC/AVIF, ICC colour, animated GIF/WebP/APNG, tiled huge images, slideshow / rename / trash + Undo / wallpaper / copy image, Settings › Viewer, folder refresh, then the v0.1 exit gate. Video/audio thumbnails, real search and library step 2 come after. |
| CI: software GPU on Linux | **Yes**: lavapipe + `LUCIDRA_REQUIRE_GPU=1` on the Linux gates so glass GPU tests and goldens run. |
| Extra workers | Antigravity (`agentapi`, model `gemini-4-neon-medium`) may be used as a worker. |
| OLED | **A fourth mode: Light · Dark · OLED · Auto**; pure black, **white accent, no borders at all**, monochrome (spec `docs/specs/oled-mode.md`). Midnight OLED leaves the dark theme list. |
| Midnight OLED default glass | **Smoked** (stays near-black; Tinted's navy face is not used on Midnight by default). |
| Shared studio tools | **Agreed:** the studio/markup tools move into one shared repository (MIT) used by both OpenCircle and Lucidra, so each tool is built once. Shared part = tool logic and document model; each app draws with its own renderer (OpenCircle CPU, Lucidra GPU). Set up at the start of the Photo Studio version; creating the repository is asked first. |
| Version plan | **Approved.** Stable is **v0.1.0** = photos, videos **and music**, with library and organise; everything before it is a phase (test builds `v0.1.0-alpha.N`). Then each is its own version: **v0.2.0** Photo Studio + SIQE AI (shared studio tools), **v0.3.0** Immich, **v0.4.0** Jellyfin (+ more video, watched-sync), **v0.5.0** Navidrome, **v0.6.0** video editor, **v0.7.0** audio editor, **v0.8.0+** other integrations. Every Lightroom / Google Photos / Samsung edit is on one list, added step by step; all in before **v1.0.0**. x.y.**z** = fixes only. Branding (icon, installer) goes into v0.1.0. |
| Motion style | **Lively everywhere, springy** (owner tested the build: "lacks motion, almost nothing"). Replaces the near-invisible values in `docs/design/motion.md`: screen switches, hover lift, press, staggered grid, grid→viewer zoom, next/previous slide, sidebar and panels, player controls, mini player expand/collapse, and every other state change. One source of truth: motion.md table → kit tokens → reusable motion widgets (Appear, Switch, Lift, Press, Stagger, Expand, Morph); a CI guard test forbids raw durations/curves outside the kit; a motion gallery with goldens. Reduce motion (OS setting) still turns it all off. |
| UX fixes batch 1 | **Approved: fix batch 1 and use the lead's behaviour picks** (spec `docs/specs/ux-fixes-1.md`): click on video = pause, wheel on video = volume (Shift = seek), Esc returns to the grid, mouse Back/Forward = previous/next photo, click on photo = show/hide controls (H too), double-click = fullscreen, Space = next, F11 = fullscreen, wrap at folder ends (setting), zoom resets (lock option), subtitles/audio/speed remembered, playing a song replaces the queue, 500 ms tooltips, not-built buttons hidden. |
| Outer borders on media chrome | **None** (owner, on the installed glass build: "i dont want the outer borders, it is not like the design"). The viewer/player floating chrome (toolbar tray, title pill, side arrows, window buttons, video and song controls, mini player) has no light rim in any theme or glass style; the viewer toolbar is rebuilt as the design draws it: a dark tray with four separate pill groups (design/screens/viewer-toolbar). **Extended 2026-12-12: no outer border anywhere** (owner: "yes, no outer boarder anywhere"): menus, dialogs, popovers, tooltips, cards, the library window pane, every theme and glass style. Separation by surface tone, shadow and spacing; a 1 px keyboard focus ring and dividers inside lists stay. |
| OLED surfaces | **Pure black everywhere (option B)** (owner, 2026-12-13, after seeing the real Midnight render side by side with a "tiny lift" variant, `docs/design/decisions-2026-12-12/oled-a-vs-b.png`): window, sidebar, cards, menus, dialogs all #000000, no borders; surfaces part by spacing only. Confirms AC-OLED-4; the #121214 / #1e1e20 lift added to Midnight by UX batch 1 (AC-UXF-10) goes away when OLED mode is built. |
| RAW crash safety | **Helper process** (owner, 2026-12-13): RAW decoding (rawler) runs in a separate helper process so a damaged file that loops, over-allocates or segfaults kills only the helper; Lucidra shows "damaged" and restarts it. Chosen over pre-validation and previews-only. Fulfils ADR 0005 condition "only if damaged files ever crash it". |
| File structure and reuse | **One folder per feature, many small single-purpose files joined by imports; app code aims for under ~1,000 lines a file (guide, not a hard limit; tests excluded but in their own files); do it twice → make it shared, no copied logic** (owner, 2026-12-13). Rule in AGENTS.md; existing oversized files split in one pure-move refactor after OLED and RAW merge. |
| RAW library thumbnails | **Yes, in v0.1.0** (owner, 2026-12-13): RAW photos get thumbnails in the library grid, made from the embedded preview through the crash-safe lucidra-raw helper and cached like any thumbnail. Replaces the spec line that kept them out of scope. |
| Viewer toolbar shape | **Back to one glass pill, like the other widgets there** (owner, 2026-12-13: "who told you to change this? it wasnt like this, please return it, as it was … make it look like the other widgets in the same place"; owner later confirmed the glass itself works, only the shape was wrong). The tray of four capsules (d5e94af, AC-UXF-9) was the lead's reading of "not like the design", not an owner request: revert to the single capsule with dividers as before d5e94af, same face as the title pill, arrows and window buttons, still no outer rim. |
| Theme change animation | **Crossfade** (owner, 2026-12-13, after a live demo of crossfade / circle reveal / today's veil / instant): the old screen fades into the new over ~250–300 ms, like phones and macOS. Replaces the flat old-colour veil (AC-ML-6 CROSSFADE), which read as a flash. Reduced motion: instant. Spec `docs/specs/theme-crossfade.md`. |
| Timeline zoom | **Full zoom, like iPhone Photos / Samsung Gallery** (owner, 2026-12-13): Ctrl + wheel, touchpad pinch and Ctrl + / Ctrl − change the Timeline from big tiles through smaller tiles to a months view and a years view, anchored where the pointer is. Spec `docs/specs/timeline-zoom.md`. |
| Glass over the library grid | **Measure on the owner's real GPU first** (owner, 2026-12-13): the mini player over the grid is flat translucent because the per-scroll-frame snapshot cost +15 ms on lavapipe; measure the real cost on the owner's PC with an opt-in measuring build, then decide glass or flat. |
| Timeline zoom look | **As recommended** (owner, 2026-12-13, after trying the installed build: "Perfect all 3 are good"): Years keeps the row of 6 covers per year as built; small levels fill each row edge to edge; no on-screen zoom control (keys, wheel and pinch only). |
| Sidebar hover | **No movement** (owner, 2026-12-13: "i dislike how the hovered option is jumping … not pro, make it normal, no jumping"): sidebar rows, group heads and the collapse toggle show hover and press only in their fill (`Look::STILL`); other buttons and tiles keep their lift. |
| HEIC / iPhone photos | **C: the operating system's own decoder now, a bundled decoder later only if users need it** (owner, 2026-12-14, on the lead's recommendation): Windows through WIC with Microsoft's free HEIF Image Extensions (Lucidra says once, with a link, when a HEIC is found and the extension is missing), macOS through ImageIO (built in), Linux through the system libheif loaded at run time. No HEVC decoder ships inside Lucidra (no patent exposure, no size). |
| Loop this video key | **Shift+L** (owner, 2026-12-14): plain L is Jump +10 s (AC-VIDEO-4); Shift+L matches mpv. B sets A, B, clear. |
| Smart albums | **After v0.1.0** (owner, 2026-12-15): not built for v0.1.0; the sidebar's Smart albums group (Ultrawide, 4K and above, New smart album) is hidden until they exist. Local AI (meaning search, faces) is a later optional extension, like Immich's ML service. |
| Bouncy motion | **None, anywhere, ever** (owner, 2026-12-15: "cut all of the bouncy animations, I dislike it in general … entirely remove it, don't use it again"). Reverses the 2026-12-12 "lively and springy" motion decision: no overshoot (every spring critically damped or a plain ease), no hover lift or hover scale, no press shrink/spring-back, no entry scale or slide past its place. Fades and plain eased moves stay. |
| Hover (replaces bounce) | **Calm hover** (owner, 2026-12-15): nothing moves anywhere. Buttons, rows, menus: colour/fill change only. Photo and video tiles: the frame stays still, the picture inside zooms ~3 % over 200 ms with no overshoot, a soft outline appears, the play icon fades in. Menus and dialogs: a short fade, no spring. |
| Music page | **Three views: Covers (default) · Songs · Artists** (owner, 2026-12-15; canvas https://claude.ai/artifact/4uTXM7TpvXfutYMAL1oE3w, board "Proposal"). Covers = album grid with shelves (Recently played, Recently added, All albums) and a cover-size slider + Ctrl+wheel; Songs = today's list with sortable column headers; Artists = round pictures from album covers. Switch: pill at the top right (replaces Songs / Recently played), remembered; Ctrl+1/2/3. Today's list layout stays as the Songs view. |
| Music filters | **A + D** (owner, 2026-12-15; same canvas, boards FilterA, FilterD): filter chips under the title (Folder, Artist, Album, Genre, Year, Format; each a checklist with search and counts; ✕ to remove; Clear all) plus typed filters in the search box (`artist:`, `album:`, `folder:`, `genre:`, `year:`, `format:` with suggestions, Enter makes a token). Saved smart filters come after v0.1.0. |
| Video Up next | **Option A, with the window-size plan** (owner, 2026-12-15; canvas https://claude.ai/artifact/RAZqt9yuvoExniSxb6nRbz, boards Main (A) and Sizes). The panel looks like A: 16:9 frame thumbnails, one clean title, length and quality, the current film highlighted with its progress. The control bar never moves when the panel opens. Wide (≥ 1280): panel docked in the letterbox space, picture and bar untouched. Medium (800–1280): panel floats over the picture's right edge in glass, above the bar. Narrow (< 800): the list becomes a sheet above the bar; the bar moves volume, speed and subtitles into ⋯ and keeps play, seek and time. Player window minimum 480 × 270. |
| Drag and drop | **After v0.1.0** (owner, 2026-12-15): drag to reorder in Up next (music and video: drop a song before another), and drag and drop in general ("too many useful uses"). The queue row's drag handle in `now_playing.md` waits for it. |
| Next video | **Make it obvious** (owner, 2026-12-15): ⏮ ⏭ beside play with hints "Previous video (Shift+N)" / "Next video (N)"; N / Shift+N; a click in Up next jumps; at the end the next video in the folder **auto-plays after a 5 s "Up next" card you can cancel** (the common approach, YouTube / Netflix / Media Player), with a Settings switch to stop at the end instead. Going back to an earlier video uses the existing resume card (AC-VIDEO-9: "Resume from …?", Resume / Start over, resumes by itself after 8 s). |
| Album equal to title | **Keep showing it** (owner, 2026-12-15: "do what normal apps do"): Apple Music and Spotify show the album even when a single's album has the song's name. No special case. |
| Closing while music plays | **Keeps playing in the background** (owner, 2026-12-15, as Spotify does): ✕ / Alt+F4 / the taskbar's Close hides the window while a song is loaded; a tray icon (Windows notification area, macOS menu bar) with Show Lucidra · Play/Pause · Next · Previous · Quit, left click shows the window; media keys keep working. Nothing loaded or a film: ✕ quits. Settings › Player switch "Keep playing music when the window is closed", on by default. Linux: minimises (no tray dependency). Spec `docs/specs/background-music.md`. |
| Picture in picture on the desktop | **After v0.1.0** (owner, 2026-12-15): minimising Lucidra while a video plays keeps the floating card on the desktop, always on top; closing it pauses the video; music keeps playing in the background with media keys (and a tray icon). |
| Film title cleanup | **After v0.1.0** (owner, 2026-12-15): show films with a cleaned title (release tags like `[1080p][x265][10-bit][Dual-Audio][Group]` removed, a name repeated twice collapsed), the file untouched; a setting shows the raw file name. Also: "Fill window" in the Viewer (Shift+0, the wallpaper's Fill) proposed, queued with the viewer work. |
| Organise page | **Moved to v0.2** (owner, 2026-12-15): Duplicates, Wallpapers and Storage are not built for v0.1.0 (saves about 4–5 days; v0.1.0 then aims at about 19–21 December before branding). |
| Worker split | **Claude takes the big features, Antigravity only small, well-defined ones** (owner, 2026-12-15), to cut long review loops. |
| Claude workers | **More Claude workers** (owner, 2026-12-15: "add more claude worker"): up to 4 Claude workers plus the 2 Antigravity ones; small fixes get the lead's review + green CI instead of a separate reviewer. |
| Brand art | **The owner's arched-window art** (owner, 2026-12-15: icon.jpeg = app icon, logo.png = in-app logo; ≤32 px use a close-up of the arch and moon). The loading spinner **pulses** (opacity, no turning, no bounce). |
| Favorites | **Built for v0.1.0** (owner, 2026-12-15): ♥ on photos and videos, a Favorites page; sidebar Timeline · Favorites · Folders · Music · Videos; Albums hidden until built. |
| Video zoom | **Ctrl + wheel** (owner, 2026-12-15, replaces the Z zoom mode): Ctrl + wheel zooms about the pointer any time, no mode (fit to 800 %, stops at fit); the plain wheel is the volume, Shift 5 s seek, Ctrl+Shift 1 s seek; drag pans when zoomed; double click, Alt+0 or Esc back to fit; Alt +/−/0 and Alt+arrows from the keyboard; a "Zoom 150 %" pill, one toast at a time. A Video size menu (Fit · Fill · Stretch · 100 %). |
| Sidebar icons | **Same height expanded and collapsed** (owner, 2026-12-15), at the collapsed positions. |
| Installer | **English only** (owner, 2026-12-15: no Arabic installer). Signing: options researched for an individual in Jordan; Microsoft Store (free, no SmartScreen) proposed, waiting on the owner. |
| Feature discovery | **After v0.1.0** (owner, 2026-12-15): one-time tips in context (one per session, a switch to turn them off), a "What's new" card after updates, and a command palette (Ctrl+K); designs on a canvas first. No forced tour. |
| Settings › General | **Keep the page** (owner, 2026-12-15) with what works today (Start page, shortcuts button); more rows return as their features land. |
| Report an issue | **Not in About** (owner, 2026-12-15: "why is report issue in the About page? no need"). |
| Player ⋯ button | **Add a ⋯ button to the wide control bar too** (owner, 2026-12-15), so Video size is reachable there (not only right-click and keys). |
| Settings › About | **B1 · 2 "Inline links with icons"** (owner, 2026-12-15; board `design/canvas/SettingsAbout-Approved-B1-2.dc.html`, canvas https://claude.ai/artifact/AQjTFCcp4EaMyMSw6vjN8S page "B1 — link ideas"). Centred: the transparent logo (logo-256) with a soft accent glow, "Lucidra" (36/700, −0.02em), the tagline, three pills (Version · Build · GPL-3.0), one row of icon text links (Source code · Licence · Credits, accent), and a creator chip right under them (owner's GitHub avatar with an accent ring · "Amer Alreyahi" · "Creator · @AmerAlreyahi" · divider · GitHub). No "Report an issue". Replaces the 6 Dec About board. |
| Music › Songs header | **B** (owner, 2026-12-15; board `design/canvas/MusicSongsHeader-Approved-B.dc.html`): two-line rows stay; one header "Title · Artist ↑" starting exactly at the title text (click switches title / artist sort), "Album" over the album column, "Time" right-aligned over the times. Replaces the misplaced "Title ↑ Artist" header built earlier (the owner never saw that look). |
| Song view (now playing) | **M1 + M2** (owner, 2026-12-15; boards `design/canvas/SongView-Approved-M12-UpNext.dc.html`, `…-Info.dc.html`): background tinted and blurred from the cover; cover left with title and meta under it; right column in the layout showing **Up next or Info** (nothing floats, nothing moves the cover); **no tab pill** (owner, 2026-12-15, after seeing the build: only the pill goes; the bar's queue and info buttons switch the column; everything else unchanged); Info = File (name, folder, size, added), Audio (length, format), Tags (artist, album, year, genre, plays), "Show in folder" · "Copy path"; glass control bar at the bottom. |
| Sidebar | **G2 approved** (owner, 2026-12-15; board `design/canvas/Sidebar-Approved-G2.dc.html`): groups Your media (Timeline, Music, Videos) · Collections (Favorites, Albums later, Folders) · Smart albums (later) · Tidy up (later); every group folds under its title; collapsed sidebar shows titles as lines; the top Collapse button gets its label like a normal row. Timeline = photos and videos together. Hidden-until-built pages stay hidden in the app (the board shows them marked "later"). |
| Search | **A2 approved** (owner, 2026-12-15; boards `design/canvas/Search-Approved-A2-before.dc.html`, `design/canvas/Search-Approved-A2.dc.html`): A2 (the title-bar field stays where it is and is the only field; a big centred window shows quick filters, recent searches, typing help, "Do" actions). |
| Viewer › transparent images | **Approved** (owner, 2026-12-15; canvas https://claude.ai/artifact/AQjTFCcp4EaMyMSw6vjN8S page "Viewer › transparent images", boards "T2 + very soft glow" as the owner edited them): **no checkerboard at all**, neither across the window nor under the image ("removed the noisy grids, prettier"). The image sits on the theme background with a **very soft glow in the theme accent that fades over the whole window** (no visible circle or edge; Sapphire accent at about 7 % in the centre → 0 at the corners, Daylight about 5 %, OLED about 3.5 % white so the corners stay true black). A small **"Transparent" tag with a tiny checker icon** sits **inside the top-left file-name pill after the "74 / 974" counter, behind a thin divider** (Tag A, owner 2026-12-15), only for images that really have transparent pixels. Opaque images unchanged (no glow, no tag). |
| App name | **Nyra, everywhere** (owner, 2026-12-15). Replaces "Lucidra" (the old name is in use elsewhere). Reasons: free in the Microsoft Store (owner checked), short, one pronunciation, sounds like Arabic نيّرة "shining" and echoes Nyx (night): light in the night, like the logo. Still to do before release: trademark check (Jordan, EU, US, software class) and domains; then the rename (scope and order to be agreed with the owner: user-visible name first, crate/repo renames are hard to undo). |
| Viewer › the window's ✕ | **Superseded the same day, see "Closing while music plays".** Was: keep it as "close the app", like Windows (owner, 2026-12-15). The music "stopping on closing a photo" was the window's own ✕ (it floats over the photo and closes Lucidra); the photo closes with the round ‹ at the top left, Esc or Back, and music keeps playing (test `ac_fp_music_plays_on_when_the_viewer_opens_and_closes_by_any_route`). |
| Closing while music plays | **Music keeps playing in the background** (owner, 2026-12-15: "keep music running on bg"). Closing the window (✕, Alt+F4) while music plays hides the window and keeps playing, like Spotify; a tray icon (Windows notification area / macOS menu bar) reopens it and has Play/Pause, Next, Previous, Quit; media keys keep working. With nothing playing, ✕ quits as today. A Settings › Player switch "Keep playing music when the window is closed" (on by default). Brought forward from the after-v0.1.0 desktop-PiP item (music part only; the video PiP stays after v0.1.0). |
