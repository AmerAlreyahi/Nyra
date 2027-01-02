# Architecture

_Status: target architecture (PLAN.md §3–§6). Crates are skeletons until Phase 1; this document
is updated as each part lands._

## Crates and dependency direction

```mermaid
graph TD
  app[lucidra-app] --> kit[lucidra-kit]
  app --> core[lucidra-core]
  app --> media[lucidra-media]
  app --> player[lucidra-player]
  app --> library[lucidra-library]
  app --> platform[lucidra-platform]
  app --> sources[lucidra-sources]
  app --> ext[lucidra-ext]
  library --> core
  library --> media
  media --> core
  player --> core
  platform --> core
  sources --> core
  ext --> core
```

| Crate | Responsibility |
|---|---|
| `lucidra-app` | The binary: iced application, screens (`viewer`, `player`, `library`, `settings`, …), navigation stack, single-instance forwarding |
| `lucidra-kit` | Design system ported from OpenCircle: tokens, themes, widgets, motion, RTL, offscreen golden renderer |
| `lucidra-core` | Domain types, `AssetId`, config, paths, errors, events |
| `lucidra-media` | Image decode, metadata (EXIF/XMP/audio tags), thumbnails, hashing (BLAKE3, pHash) |
| `lucidra-player` | `PlaybackEngine` trait and the libmpv implementation |
| `lucidra-library` | SQLite catalogue, indexer, file watcher, query parser → SQL |
| `lucidra-platform` | OS integration: wallpaper, media keys / now playing, sleep inhibit, trash, file associations |
| `lucidra-sources` | Immich, OpenSubsonic, Jellyfin adapters (Phase 5) |
| `lucidra-ext` | Extension host and JSON-RPC protocol (Phase 6) |

Rules, enforced by `crates/lucidra-app/tests/dependency_direction.rs`: no cycles; `kit` depends on
no Lucidra crate; only `app` and `kit` depend on `iced`. `spikes/` are separate cargo workspaces
and are never imported.

## Processes

- **One main process**: UI plus worker pools.
- **Extensions** (Phase 6): separate executables spawned on demand, JSON-RPC 2.0 over stdio,
  killed when idle; a crashing extension never takes Lucidra down.
- **Single instance**: a second launch forwards its paths to the running instance over a local
  socket (`interprocess`).

## Threads

| Thread / pool | Does | Never does |
|---|---|---|
| UI (iced event loop) | `update` / `view`, sends `Task`s, receives messages | disk IO, decoding, hashing, synchronous SQLite |
| Decode pool (`lucidra-media::image::pool`, `available_parallelism − 1`, ADR 0011) | the Viewer's decodes (priority: current, ±1, ±2, full level), EXIF, histograms; later thumbnails, hashing | — |
| IO pool (small) | directory walks, file reads | — |
| DB writer (1) + read pool | single WAL writer; read-only query connections | — |
| mpv (libmpv-owned) | demux, decode, audio out; video later: render callback → iced `Subscription` | — |
| `lucidra-mpv-events` (1 per engine) | blocks in `mpv_wait_event` (no wake-ups while paused), turns mpv events into `Event`s, reads the position ≤ 4 Hz only while playing and visible | touch the UI |
| player jobs (short-lived) | the open dialog's wait, folder walks, tag reading (`lofty`), cover decode (`lucidra-media::cover`) | — |

Every background job carries a **generation token**; navigating or scrolling away cancels stale
jobs. No global async runtime in the core; `lucidra-sources` may own a small one if a client
crate needs it.

## Rendering

- iced 0.14, **wgpu** renderer (D3D12 / Vulkan / Metal, GL fallback), tiny-skia as fallback
  renderer and as the offscreen golden renderer ([ADR 0001](decisions/0001-iced-wgpu.md)).
- **Images:** RGBA8 textures through iced's image pipeline (`image::allocate`: uploaded off the
  render thread, swapped in once on the GPU); progressive: EXIF preview → screen level → full level
  on zoom (ADR 0011). Tiles for images above 64 MP come later (the full level is capped at 8192 px).
- **Grid:** fixed thumbnail sizes (256 / 512 px) from a disk cache, packed into a texture atlas.
- **Video:** mpv renders into a texture shared with wgpu (D3D11 shared texture / DMA-BUF /
  IOSurface); software readback only as a fallback. See ADR 0002 (in progress).
- **No drawn shadows:** elevation is fills plus 1 px rims.

## Data

- **Identity:** `AssetId` = BLAKE3 content hash. A fast `quick_id` (size + first/middle/last
  1 MiB) at index time; the full hash lazily in the background. Paths are attributes; one asset
  may have several.
- **Catalogue:** SQLite (`rusqlite`, bundled, WAL, FTS5), embedded numbered migrations. Schema in
  PLAN.md §6.2.
- **Sync readiness:** every mutable row has `updated_at`; an append-only `change_log` records
  every mutation from Phase 3 on, for the future sync hub (Phase 7).
- **Caches:** `thumbs/{size}/{aa}/{id}.webp`, `previews/`, `waveforms/`, `seek-thumbs/`; size-capped
  LRU, always safe to delete.

| | Windows | Linux | macOS |
|---|---|---|---|
| Data | `%LOCALAPPDATA%\Lucidra` | `$XDG_DATA_HOME/lucidra` | `~/Library/Application Support/Lucidra` |
| Cache | `%LOCALAPPDATA%\Lucidra\cache` | `$XDG_CACHE_HOME/lucidra` | `~/Library/Caches/Lucidra` |

## State and navigation

Elm architecture per screen (`State`, `Message`, `update`, `view`), composed in `lucidra-app`.
A browser-like navigation stack restores scroll position, selection and filters. Destructive
actions show an 8-second Undo toast.

**The shell (landed):**

| Part | Where | What |
|---|---|---|
| `State` / `Message` / `update` | `crates/lucidra-app/src/app.rs` | One state for the library window. `view` (`src/view/`) is a pure function of it: the goldens draw it headlessly. `State::apply` puts the theme, direction, language and reduced motion into the kit's per-thread scopes before a build. |
| Routes | `src/route.rs` | `Route`: one per sidebar destination (Timeline … Trash). Settings is **not** a route: it is a dialog over the current page (`Modal::Settings(page)`), as is the shortcut sheet. |
| Back / forward | `route::History` | Browser-like: going somewhere new drops what was ahead; bounded at 100 steps. Alt+← / Alt+→ as seen (mirrored in RTL), the mouse's back / forward buttons, the bar's buttons. Per-entry scroll / selection / filters join with the views that have them. |
| Dialogs | `src/view/mod.rs` | `kit::modal::over_sized`: the window dimmed, the dialog centred; while open only the dialog is a focus scope (Tab stays inside), and the focus found before it opened is restored on close. Esc and a press on the dim close it. |
| Strings | `src/i18n/` | One `Strings` struct, one static table per language (`en.rs`, `ar.rs`); a missing string does not compile; tests check completeness and use. The language is per UI thread (`i18n::set` / `s()`). |
| Settings file | `lucidra_core::settings` | `settings.toml` in the platform config dir (`dirs`; `LUCIDRA_CONFIG_DIR` overrides). Read once before the first frame; missing / corrupt → defaults (a corrupt file is kept as `.corrupt` before the first overwrite); a wrong value falls back alone. Saved by one `Saver` thread: blocks on a channel when idle, writes the newest snapshot of a burst 400 ms after it, atomically (temp + fsync + rename); flushed on window close. |
| Bookmarks file | `lucidra_core::bookmarks` | `bookmarks.toml` beside the settings file, the same rules (a corrupt one put aside, atomic writes, this user only). Read when a film opens and written at each change, off the UI thread (docs/specs/bookmarks.md). |
| Copies of a film | `lucidra_player::mpv::convert`, `--convert-helper` | A part cut out or a film converted (docs/specs/cut-convert.md): mpv encodes in a helper process of its own at low priority, one at a time; it writes an unfinished file that gets its name only when whole, and goes with the app. |
| A recording of a live link | `lucidra_player::mpv::video::record`, `lucidra-app/src/video/record.rs` | docs/specs/record-live.md: the packets the player's own mpv reads are written as they are to an MKV, MKA or MP3, from the picture on screen on; the link is opened once. The engine closes the file before it goes away, and quitting waits at most a second for it. |
| Discs | `lucidra_player::disc`, `lucidra_platform::drive`, `lucidra-app/src/app/drive.rs` | docs/specs/discs.md: Nyra reads a DVD's or Blu-ray's tables itself (names, titles, lengths); mpv plays them, with the disc's own menu from 0.42 on. The drives are looked at every 3 s on a thread of their own, only while the Videos page shows. |
| Audio CDs | `lucidra_core::cd`, `lucidra_platform::cd`, `lucidra_sources::cd_names`, `lucidra-app/src/cds.rs` | docs/specs/audio-cds.md: Nyra reads the disc's table and sectors through the system itself; a song is a path of its own that the engine reads as a WAV file made on the way. The drives are looked at every 3 s on a thread of their own, only while the Music page shows. |
| A film on a TV | `lucidra_sources::cast`, `lucidra_player::mpv::convert`, `lucidra-app/src/cast/`, `video/cast.rs` | docs/specs/cast.md: TVs are found with mDNS while their page is open and spoken to over Chromecast's own protocol (TLS, protobuf written by hand). The TV fetches the film from a small server here that answers that TV alone; one it can't play is made for it in pieces of about 4 s by the helper process that also cuts copies. `cast::engine::OnTv` stands in the Player's engine, so the controls don't know the difference. |
| Subscriptions | `State::subscription` | Events only: keys, mouse back/forward, window moved / resized / close, OS theme changes (System mode). No timer while idle; the frame clock runs only with `--measure-startup`. |
| Window | `State::window_settings`, `lucidra_core::placement` | ADR 0009: undecorated (Windows, Linux); the 48 px bar is the title bar (`view::top_bar`): free space drags (`window::drag`), double-click maximises, kit `header::window_buttons`, invisible `header::with_edges` resize strips (`drag_resize`). macOS keeps its traffic lights over a transparent titlebar. Size, position and maximised state restored, clamped onto a monitor's work area (`placement::place`, monitors from `lucidra_platform::monitors`, Windows). |
| Platform calls | `lucidra-platform` | `console::attach_parent` (a Windows release exe is GUI-subsystem; from a terminal it prints there), `monitors::work_areas` (Win32, before the window exists), `snap` (subclassed window procedure answering `HTMAXBUTTON` over the maximise button: Windows 11 snap layouts; its hover comes back through a channel subscription). |
| Packaging | `packaging/`, CI `app-build` | Test builds only: Windows Inno Setup `Lucidra-Setup-x64.exe` + test-signed `Lucidra-x64.msix` (ADR 0004) + zip; Linux `lucidra-x86_64.AppImage` + tarball; macOS `Lucidra.app` in a `.dmg`. Icons from `packaging/icons/make-icons.py`; the exe's icon and version via `build.rs` (winresource). |


## Audio playback (ADR 0010)

```mermaid
graph LR
  ui[UI thread: app::State / player::Player] -- async mpv calls --> mpv[libmpv, loaded at run time]
  mpv -- mpv_wait_event --> ev[lucidra-mpv-events thread]
  ev -- futures channel --> sub[Subscription::run_with generation]
  sub -- player::Msg::Engine --> ui
  ui -- Task --> jobs[worker threads: dialog, folder walk, tags, covers]
  jobs -- messages --> ui
```

- `lucidra-player`: `PlaybackEngine` (trait), `mpv::Mpv` (libmpv via `libloading`, audio only),
  `queue::Queue` (pure state machine), `tags` (lofty). No iced.
- `lucidra-app::player`: the app's player state; the engine is made on the first play (worker
  thread) and dropped after 10 min idle; gapless = mpv's playlist of two (current + next).
- Views: `view/player.rs` (Now playing on the Music page, the docked bar elsewhere), kit
  `now_playing` (`stage`, `queue`, `cards`, `dock`).
- Remembered in `settings.toml` `[player]`: options, volume, queue, place.

## Image viewer (ADR 0011)

```mermaid
graph LR
  ui[UI thread: app::State / viewer::Viewer] -- submit job, priority + ticket --> pool[decode pool: lucidra-decode-N]
  pool -- read, header, EXIF preview, screen level, histogram --> ch[futures channel]
  ch -- Subscription::run_with channel --> ui
  ui -- image::allocate --> gpu[iced image worker: upload off the render thread]
  gpu -- Allocated --> ui
  ui -- Task --> list[worker thread: folder listing, show in folder]
```

- `lucidra-media::image`: `format` (by extension and signature), `natural` sort, `folder`
  (siblings), `decode` (libjpeg-turbo DCT-scaled JPEG, `image`, jxl-oxide, resvg; AVIF behind a
  feature), `orient` (EXIF 1–8), `meta` (EXIF facts), `pool` (priority queue, cancel tickets,
  caught panics), `cache::ByteLru`. No iced.
- `lucidra-app::viewer`: the opened folder and index, the ±2 window (an LRU of slots with a 256 MB
  pixel budget; the window is never evicted), generations per slot (late results dropped), the
  view (`viewer::zoom`: fit / fill / scale, pan, quarter turns, flip), the chrome's auto-hide (a
  250 ms beat only while it may hide), zen, fullscreen, the info panel.
- Views: `view/viewer.rs` (the window: stage, chrome, menu, minimap, info panel, error card, empty
  state) and `view/photo.rs` (the stage widget: draws one texture at the view's transform, turns
  wheel / drag / double-click into messages, reports the stage size).
- Remembered in `settings.toml` `[viewer]`: the info panel open and docked.
