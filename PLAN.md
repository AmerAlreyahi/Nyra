# Lucidra — Master Plan for the Build Agent

> **Audience:** Claude Code (or any coding agent) building Lucidra from an empty repo.
> **Owner:** Amer Alreyahi (GitHub: `AmerAlreyahi`).
> **Status:** Pre-Phase 0. Nothing is built yet.
> **Read this whole file before writing code.** Then work phase by phase. Do not start a phase before the previous phase's exit gate passes.
> **Order of work:** skeleton + CI → **Phase D: Design (§16)** → Phase 0 spikes → Phase 1 … Tracking, versions and where to save artifacts: §15. Start at §17.
>
> **Owner amendment (2026-12-06, first session):** Phase 0 spikes run **in parallel** with Phase D (spikes stay throwaway code in `spikes/`; both are reviewed before Phase 1). The design review is **staged**: PR 1 = kit port + design spec + accent/logo options + Viewer and Player screens; PR 2 = Library, Organise, Settings, Sources screens.
>
> **Owner amendment (2026-12-06, ADR 0002):** `mpv-engine` (0.2.1) has no iced adapter and its wgpu feature targets wgpu 30, not iced 0.14's wgpu 27. Accepted path: use `mpv-engine`'s toolkit-free `export` core (DMA-BUF / D3D11 shared texture / IOSurface) and import frames into iced's wgpu device with Lucidra's own code; software rendering is the automatic fallback. `libmpv2` is no longer the fallback. iced stays at 0.14.

>
> **Owner amendment (2026-12-06, build order):** the owner approved starting implementation step by step, solid over fast: **1. app shell** (window, sidebar A, navigation, settings, i18n) → **2. audio player** (open files/folders, queue, now playing, mpv audio) → **3. video player** → **4. image viewer** → **5. library**, one feature at a time, each measured and tested before the next. Decisions since: sidebar A (ADR 0003), Windows MSIX via Store + signed .msix + zip (ADR 0004), image decoders (ADR 0005), logo deferred (owner makes it), accent Iris for now. Liquid Glass via a port of `liquid-rust` is being spiked (`spikes/liquid-glass/`); flat panels stay the default until it passes the budgets.

---

## 0. Locked decisions (do not re-litigate without the owner)

| Topic | Decision |
|---|---|
| Product name | **Lucidra** (app, repo, binary, crate prefix `lucidra-`) |
| What it is | A native, GPU-accelerated, all-in-one **media player + local media library ("studio")** for photos, video and audio |
| Platforms | **Windows 10/11 and Linux (X11 + Wayland) = tier 1.** **macOS = tier 2** (must build and run; polish later). **iOS/iPadOS/Android = out of scope.** |
| Language | Rust (edition 2024), stable toolchain |
| UI framework | **iced** (same major version OpenCircle uses, currently 0.14; only move up after a verified spike) with the **wgpu renderer** (not tiny-skia — video and smooth grids need the GPU) |
| Design | Port OpenCircle's design kit (`src/shared/kit`) as an **independent copy** into `crates/lucidra-kit`. No shared crate, no git dependency on OpenCircle. Keep OpenCircle's MIT notice on the copied files. |
| Playback engine | **libmpv**, embedded through the `mpv-engine` crate (iced adapter + wgpu zero-copy export). Fallback if the spike fails: `libmpv2` + mpv's OpenGL render API into an offscreen texture. Never write our own video decoder. |
| License | **GPL-3.0-or-later** for all Lucidra code (compatible with mpv's GPLv2+). Copied MIT code keeps its MIT header. |
| AI | **Not in the core app.** AI (enhance, edit, generate, semantic search) lives in **out-of-process extensions** (Phase 6) and in the separate **SIQE** server (becomes AI-only, may run on a VPS). The core app must work 100% without any AI or network. |
| Sync | Future (Phase 7). Phase 5 first integrates existing self-hosted servers: **Immich** (photos/personal videos), **OpenSubsonic/Navidrome** (music), **Jellyfin** (movies/series). Our own "Lucidra Hub" sync agent comes later. All IDs must be sync-ready from day one (see §6). |
| Privacy | Local-first. **No telemetry. No account. No network call that the user did not trigger or explicitly enable.** |

---

## 1. Product vision

**One sentence:** Lucidra opens any photo, video or song instantly, and turns the folders you already have into a fast, beautiful, searchable library, with no cloud and no import step.

**Pillars, in priority order:**

1. **Instant.** Cold start to a usable window fast; next/previous image with no visible load; scrolling 100k thumbnails stays at display refresh rate.
2. **Light.** Low idle memory, low idle CPU (0% when nothing is happening; no busy loops, no polling timers when idle).
3. **Beautiful.** OpenCircle's floating-widget design language: calm pane, floating cards, 1 px rims, no drawn shadows, generous radii, two themes (Daylight, Sapphire), full RTL (Arabic).
4. **Smart without AI.** Metadata-driven organisation that beats Google Photos on control: query language, smart albums, ultrawide/aspect filters, duplicates, wallpaper manager.
5. **Extensible.** AI and heavy features plug in as separate processes, so the core never bloats.

**Non-goals (for now):** mobile apps, a cloud service, a video editor/NLE, a DAW, DRM streaming services, our own codecs, social features.

---

## 2. Performance and quality budgets

These are **starting targets**. Phase 0 builds the harness that measures them; adjust numbers only with measured evidence and a note in `docs/perf.md`.

| Metric | Target (tier 1, mid-range laptop, SSD) |
|---|---|
| Cold start → first painted window | ≤ 520 ms on the GPU renderer (owner, 2026-12-12; measured DX12 on an RTX 3090: 514 ms, of which iced_wgpu's eager pipelines + driver are most); ≤ 300 ms with the CPU renderer |
| Open a 24 MP JPEG from Explorer/Files → visible | ≤ 150 ms (preview first, full-res after) |
| Next/previous image (neighbours preloaded) | ≤ 16 ms perceived (already decoded) |
| Video: open → first frame | ≤ 400 ms (local file, hardware decode) |
| Library grid scroll, 100k items | Steady at display refresh, no hitches > 2 frames |
| Search/filter on 100k items | ≤ 50 ms to first results |
| Idle RAM, viewer only | ≤ 125 MB on the GPU renderer (owner, 2026-12-12; measured DX12: 120 MB, ~100 MB of it the GPU driver); ≤ 80 MB with the CPU renderer |
| Idle CPU | ~0% (no timers when idle) |
| Indexing throughput (metadata only) | ≥ 2,000 files/s on SSD; thumbnails in background at low priority |
| Binary size (without libmpv) | Track per release; flag any +2 MB jump in the PR |

**Rules that protect the budgets:**

- The UI thread never touches the disk, never decodes, never hashes, never queries SQLite synchronously.
- Every new dependency gets a one-line justification in the PR (size + why not std/existing crate). Prefer crates already in the tree.
- Use `default-features = false` and enable only what is needed (OpenCircle's `Cargo.toml` is the model).

---

## 3. Repository and workspace layout

```
lucidra/
├── Cargo.toml                # [workspace], shared [workspace.dependencies], profiles
├── AGENTS.md                 # agent rules (copy §12 of this plan into it)
├── PLAN.md                   # this file
├── LICENSE                   # GPL-3.0-or-later
├── LICENSES/                 # MIT (for kit files copied from OpenCircle), third-party
├── docs/
│   ├── architecture.md
│   ├── design.md             # design tokens, components, motion, RTL rules
│   ├── perf.md               # budgets + measured results per release
│   ├── query-language.md
│   └── decisions/            # ADRs: 0001-iced-wgpu.md, 0002-mpv.md, ...
├── spikes/                   # throwaway experiments, never imported by crates
├── crates/
│   ├── lucidra-app/          # the binary: iced Application, screens, routing
│   ├── lucidra-kit/          # design system (copied from OpenCircle, adapted)
│   ├── lucidra-core/         # domain types, IDs, config, paths, errors, events
│   ├── lucidra-build-id/     # the git hash in every helper process's hello (ADR 0018); no deps, own crate so a commit rebuilds only its users
│   ├── lucidra-media/        # image decode, metadata, thumbnails, hashing
│   ├── lucidra-player/       # PlaybackEngine trait + mpv implementation
│   ├── lucidra-library/      # SQLite catalog, indexer, watcher, query engine
│   ├── lucidra-platform/     # OS integration: wallpaper, media keys, trash, file associations
│   ├── lucidra-sources/      # Phase 5: Immich, OpenSubsonic, Jellyfin adapters
│   └── lucidra-ext/          # Phase 6: extension host + protocol
├── packaging/                # Windows installer, AppImage, deb, rpm, Flatpak, macOS dmg
├── scripts/                  # dev helpers, fixture generation, perf runs
└── tests/
    └── fixtures/             # tiny generated media + golden UI snapshots
```

**Dependency direction (enforce with a test that parses `cargo metadata`):**
`app → {kit, core, media, player, library, platform, sources, ext}`;
`library → {core, media}`; `media → core`; `player → core`; `platform → core`; `sources → core`; `ext → core`;
`kit` depends on nothing from Lucidra. No cycles. No crate except `app` depends on `iced` (kit is the exception).

---

## 4. Architecture

### 4.1 Process model

- **One main process**: UI + workers.
- **Extension processes** (Phase 6): spawned on demand, talk over stdio JSON-RPC (or `interprocess` local sockets), killed when idle. A crash in an extension never takes down Lucidra.
- **Single-instance**: opening a second file while Lucidra runs forwards the path to the running instance (local socket via `interprocess`, the same approach OpenCircle uses).

### 4.2 Threading

- **UI thread:** iced event loop only. All work goes out as `Task`s/`Subscription`s and comes back as messages.
- **Decode pool:** `rayon` pool sized to `num_cpus - 1`, for image decode, thumbnails, hashing.
- **IO threads:** a small pool for filesystem walks and reads.
- **DB thread:** a single writer thread owning the SQLite write connection (WAL mode); a small pool of read-only connections for queries.
- **mpv:** its own threads (managed by libmpv). Respect the render-thread contract of `mpv-engine` (render callback fires on mpv's render thread; bridge into iced via a `Subscription`).
- **Cancellation:** every background job carries a generation token; scrolling or navigating away cancels stale jobs (critical for grid thumbnails).
- **Async runtime:** avoid a global tokio runtime in the core (OpenCircle uses blocking `ureq` + threads). Phase 5 network sources may use a small dedicated runtime inside `lucidra-sources` only, if a client crate requires async.

### 4.3 Rendering

- iced with **wgpu** (D3D12 on Windows, Vulkan on Linux, Metal on macOS; GL fallback).
- **Images:** decode to RGBA8 (or RGBA16F for HDR later), upload as wgpu textures. Large images use **tiled rendering** (tiles of 512–1024 px, mip levels) so zoom/pan stays smooth (Loupe's approach). Keep an LRU texture cache with a VRAM budget.
- **Thumbnails:** fixed sizes (e.g. 256 and 512 px long edge), stored as WebP or JPEG in a disk cache keyed by content ID + size; uploaded into a **texture atlas** for the grid to minimise draw calls.
- **Video:** mpv renders each frame into a texture exported to wgpu (`mpv-engine` GPU path: D3D11 shared texture on Windows, DMA-BUF on Linux, IOSurface on macOS). The SW readback path is the emergency fallback only.
- **No drawn shadows** (OpenCircle rule): elevation comes from fills and 1 px rims.

### 4.4 State management

- Elm architecture (iced): `State`, `Message`, `update`, `view`.
- Split by feature: `screens/{viewer,player,library,settings,...}` each with its own state + message enum, composed in `app`.
- **Navigation stack** (back/forward like a browser) with restorable state: scroll position, selection, filters.
- Undo for destructive actions (move to trash, remove from album) via toast "Undo" for 8 s.

---

## 5. Design system (lucidra-kit)

### 5.1 Port from OpenCircle

Source: `github.com/AmerAlreyahi/OpenCircle`, folder `src/shared/kit` (≈60 files: `tokens.rs`, `themes.rs`, `floating_card.rs`, `button.rs`, `icon_button.rs`, `segmented.rs`, `slider.rs`, `toast.rs`, `popover.rs`, `side_panel.rs`, `slide_over.rs`, `modal.rs`, `motion.rs`, `scroll.rs`, `tooltip.rs`, `chip.rs`, `dropdown.rs`, `field.rs`, `progress.rs`, `spinner.rs`, `table.rs`, `testing/{golden,shot,gallery}.rs`, …).

Steps:

1. Clone OpenCircle read-only into a temp folder. Copy `src/shared/kit` into `crates/lucidra-kit/src`. Keep the MIT header on every copied file and add `LICENSES/MIT-OpenCircle.txt`.
2. Remove OpenCircle-only widgets (e.g. `keycap`, `shortcut_field` if unused, `recording`, `loupe` if not needed, Circle/Snip-specific pieces). Keep everything generic.
3. Replace any `tiny-skia`-renderer assumptions with renderer-agnostic iced code so it works on wgpu.
4. Port the **golden snapshot test harness** (`testing/golden.rs`, `shot.rs`) and regenerate goldens for both themes and both directions (LTR, RTL).
5. Port the architecture tests that guard the design (e.g. "no drawn shadows", "every colour comes from tokens").

### 5.2 Lucidra-specific components to add

| Component | Purpose |
|---|---|
| `floating_toolbar` | Auto-hiding floating card over media (viewer and player controls). Fades out after 2 s of no mouse movement, never while hovered or focused. |
| `scrubber` | Video seek bar with hover thumbnail preview, chapter ticks, A-B loop markers, buffered range. |
| `media_grid` | Virtualised justified/square grid with section headers (dates), multi-select (click, shift, ctrl, rubber-band), keyboard nav. |
| `timeline_rail` | Scrubbable year/month scrollbar on the grid's edge (Immich/Google Photos style). |
| `filter_bar` | Floating search field + filter chips + query-language autocomplete. |
| `info_panel` | Slide-over panel: EXIF, file, location, tags, albums, histogram. |
| `mini_player` | Floating picture-in-picture window (always-on-top option) for video and a compact audio player. |
| `now_playing` | Audio view: cover art, queue, waveform/progress. |
| `compare_view` | Two (or four) images side by side with synced zoom/pan. |
| `empty_state` | Actionable empty states ("Add a folder", "No results – clear filters"). |

### 5.3 UX rules (non-negotiable)

- **Keyboard-first:** every action has a shortcut; `?` opens a shortcut sheet. Default bindings follow common players (Space play/pause, ←/→ seek 5 s, J/K/L, F fullscreen, M mute, [ ] speed, , . frame step, Ctrl+O open, Del trash).
- **Never block the UI.** No modal spinners; show progressive content (thumbnail → preview → full).
- **Never move content under the cursor** (no layout shift when thumbnails or metadata arrive; reserve space by aspect ratio known from metadata).
- **Remember everything:** window size/position, last view, playback position per file, volume, subtitle choice per file/series.
- **Mouse + touch + pen:** pinch-zoom on trackpads, swipe next/previous, double-click zoom-to-fit/100%.
- **RTL and i18n** from day one: English and Arabic. All strings through one translation module (copy OpenCircle's `app_language` approach).
- **Accessibility:** visible focus rings, sufficient contrast (kit has `contrast()`), reduced-motion setting honoured by `motion.rs`.
- **Motion:** short (120–200 ms), ease-out; only opacity/transform; respect reduced motion.

---

## 6. Data model (lucidra-library)

### 6.1 Identity (sync-ready)

- **AssetId = BLAKE3 content hash** (hex, 32 bytes). Paths are attributes, not identity: one asset can have several paths (copies), and a moved file keeps its ID.
- Hashing big videos fully is slow, so use a two-stage identity:
  1. `quick_id = blake3(size ‖ first 1 MiB ‖ middle 1 MiB ‖ last 1 MiB)` computed during indexing.
  2. `full_hash` computed lazily in the background at low priority; on collision of `quick_id` with different `full_hash`, split the assets.
- Every mutable row has `updated_at` (UTC ms) and the DB keeps a `change_log` (append-only op log: entity, id, op, payload, ts, device_id). Phase 7 sync replays this log. **Write it from Phase 3 onward even though nothing reads it yet.**

### 6.2 SQLite schema (initial)

Use `rusqlite` with the `bundled` feature, WAL mode, `foreign_keys=ON`, embedded migrations (numbered SQL files, `user_version` pragma).

```sql
roots(id INTEGER PK, path TEXT UNIQUE, kind TEXT, -- local|immich|subsonic|jellyfin
      enabled INT, added_at INT, last_scan_at INT)

assets(id TEXT PK,              -- quick_id until full_hash known
       full_hash TEXT,
       kind TEXT,               -- image|video|audio|raw|animated
       mime TEXT, ext TEXT, size INT,
       width INT, height INT, aspect REAL, orientation INT,
       duration_ms INT, fps REAL, video_codec TEXT, audio_codec TEXT, bitrate INT,
       taken_at INT, tz_offset INT, created_at INT, modified_at INT,
       camera_make TEXT, camera_model TEXT, lens TEXT,
       iso INT, f_number REAL, exposure TEXT, focal_mm REAL,
       gps_lat REAL, gps_lon REAL, gps_alt REAL,
       dominant_rgb INT, phash BLOB,
       is_screenshot INT, is_panorama INT, is_live_pair INT, burst_id TEXT,
       artist TEXT, album TEXT, title TEXT, track_no INT, disc_no INT, genre TEXT, year INT,
       rating INT, favorite INT, hidden INT,
       trashed_at INT,          -- soft delete; purge after 30 days
       updated_at INT)

asset_paths(asset_id TEXT, root_id INT, rel_path TEXT, mtime INT, size INT,
            PRIMARY KEY(root_id, rel_path))

albums(id TEXT PK, name TEXT, cover_asset TEXT, created_at INT, updated_at INT)
album_items(album_id TEXT, asset_id TEXT, position REAL, added_at INT, PRIMARY KEY(album_id, asset_id))
smart_albums(id TEXT PK, name TEXT, query TEXT, icon TEXT, pinned INT, updated_at INT)
tags(id TEXT PK, name TEXT UNIQUE, color INT)
asset_tags(asset_id TEXT, tag_id TEXT, PRIMARY KEY(asset_id, tag_id))
playback_state(asset_id TEXT PK, position_ms INT, audio_track INT, sub_track INT,
               sub_delay_ms INT, speed REAL, finished INT, updated_at INT)
playlists(id TEXT PK, name TEXT, updated_at INT)
playlist_items(playlist_id TEXT, asset_id TEXT, position REAL)
wallpaper_rules(id TEXT PK, monitor_id TEXT, source_query TEXT, interval_s INT, fit TEXT, enabled INT)
change_log(seq INTEGER PK, entity TEXT, entity_id TEXT, op TEXT, payload TEXT, ts INT, device_id TEXT)
search_fts USING fts5(asset_id UNINDEXED, filename, path, tags, title, artist, album, camera)
```

Indexes: `(kind, taken_at)`, `(aspect)`, `(width, height)`, `(favorite)`, `(trashed_at)`, `(phash)` via a separate BK-tree in memory, `(artist, album)`.

### 6.3 Caches on disk

- `cache/thumbs/{size}/{aa}/{asset_id}.webp` (two-level fan-out).
- `cache/previews/{asset_id}.webp` (screen-sized preview for very large/RAW images).
- `cache/waveforms/`, `cache/seek-thumbs/{asset_id}/` (video scrub previews, generated lazily via mpv screenshot or ffmpeg-less frame grab through mpv).
- Cache size cap in Settings with LRU eviction. Cache is always safe to delete.
- Locations via `dirs` (Windows: `%LOCALAPPDATA%\Lucidra`, Linux: `$XDG_CACHE_HOME/lucidra` + `$XDG_DATA_HOME/lucidra`, macOS: `~/Library/Caches/Lucidra` + `Application Support`).

---

## 7. Query language (search bar)

Free text matches filename, path, tags, title, artist, album, camera (FTS5). Tokens refine it. Tokens combine with AND; `OR` and `-` (negation) supported; parentheses optional (Phase 4).

| Token | Examples | Meaning |
|---|---|---|
| `type:` | `type:video`, `type:image`, `type:audio`, `type:raw`, `type:gif` | Kind |
| `ext:` | `ext:png`, `ext:heic,avif` | Extension |
| `ratio:` | `ratio:>2.2`, `ratio:16:9`, `ratio:1` | Aspect ratio (w/h after orientation) |
| `res:` | `res:>=4k`, `res:1080p`, `res:8k` | Long edge class |
| `w:` `h:` | `w:>=3440` | Width/height |
| `orient:` | `orient:portrait`, `landscape`, `square` | Orientation |
| `is:` | `is:ultrawide` (ratio ≥ 2.2), `is:superwide` (≥ 3.4), `is:panorama`, `is:screenshot`, `is:fav`, `is:dupe`, `is:burst`, `is:live`, `is:hidden`, `is:trashed`, `is:unwatched` | Presets |
| `date:` `year:` `month:` | `year:2024`, `date:2024-06..2024-08`, `date:lastweek` | Taken date |
| `camera:` `lens:` | `camera:"pixel 8"` | EXIF |
| `iso:` `f:` `focal:` | `iso:>3200` | EXIF numbers |
| `duration:` | `duration:>10m`, `duration:<30s` | Media length |
| `size:` | `size:>500mb` | File size |
| `color:` | `color:blue`, `color:#1e90ff` | Dominant colour (nearest in Lab space) |
| `in:` | `in:"D:/Wallpapers"` | Folder/root |
| `album:` `tag:` | `album:trip`, `tag:wallpaper` | Collections |
| `artist:` `genre:` | `artist:fairuz` | Audio tags |
| `near:` | `near:31.95,35.93,5km` | GPS radius (Phase 4) |

- **Autocomplete** for token names and values (cameras, albums, tags present in the DB).
- **Filter chips** are just a UI for tokens; the search field always shows the equivalent query text (power users can edit it).
- **Smart album = saved query.** It updates live.
- Parser: hand-written or `chumsky`/`winnow`; compiles to parameterised SQL. Never string-interpolate user input into SQL. Unit-test every token.

---

## 8. Phases

Each phase ends with a **release** (pre-release tags `v0.N.0-alpha` are fine) and an **exit gate**. The agent never publishes a GitHub release without the owner's explicit OK; the release workflow creates **drafts**.

### Phase 0 — Foundation and spikes (go/no-go)

**Goal:** prove the risky parts on all three OSes before building features.

Tasks:

1. Create the workspace (§3), `LICENSE` (GPL-3.0-or-later), `AGENTS.md`, `docs/` skeleton, `rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml`, `.editorconfig`.
2. CI (GitHub Actions) matrix: `windows-latest`, `ubuntu-latest` (and `ubuntu-22.04` for older glibc), `macos-latest`. Gate: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`. Cache with `Swatinem/rust-cache`. Also add a `sdlc.json` with the same gate (the owner's tooling reads it, as in OpenCircle).
3. Port `lucidra-kit` (§5.1) and render a **kit gallery** window with both themes, LTR and RTL. Golden snapshots pass in CI.
4. **Spike A – video:** `spikes/mpv-iced/`: iced (wgpu) window that plays a local file via `mpv-engine` with the GPU export path, with a floating control card drawn **over** the video. Verify on Windows (D3D12), Linux X11 + Wayland (Vulkan), macOS (Metal). Measure: time to first frame, CPU/GPU use during 4K H.265/AV1 playback, dropped frames, RAM.
   - If `mpv-engine` fails on a tier-1 OS: try `libmpv2` + mpv OpenGL render API into an FBO, then share/copy into wgpu. Document in `docs/decisions/0002-mpv.md`.
   - **libmpv distribution plan:** Windows: bundle `libmpv-2.dll` (shinchiro/mpv-winbuild-cmake builds, verify checksums); Linux: system `libmpv` for deb/rpm, bundled in AppImage/Flatpak; macOS: bundle dylibs in the `.app`, fix rpaths.
5. **Spike B – images:** decode JPEG/PNG/WebP/AVIF/JXL/HEIC/one RAW (CR3 or ARW) and display with GPU tiles; measure decode times and memory. Candidate crates: `image` (with `zune-jpeg` backend), `jxl-oxide`, `libheif-rs` (needs libheif; check bundling on Windows/macOS), `rawler` (RAW), `resvg` (SVG), `fast_image_resize`.
6. **Spike C – grid:** virtualised grid of 100k placeholder tiles + 5k real thumbnails from a texture atlas; measure scroll smoothness.
7. Perf harness: `scripts/perf/` with repeatable measurements (startup time, RSS, first-frame time) written to `docs/perf.md`.
8. Fixture generator: `scripts/fixtures.sh` creates tiny test media with ffmpeg (various codecs, rotations, aspect ratios, EXIF, audio tags). **Do not commit large binaries.**
9. Packaging smoke: produce an unsigned Windows portable zip, an AppImage and a macOS `.app` from CI, each able to play a video. (Early packaging avoids late surprises with libmpv bundling.)

**Exit gate:** video plays with GPU path + floating controls on Windows and Linux (macOS may use the fallback path); image spike meets the open-time budget; grid spike scrolls smoothly; written ADRs for every decision taken. **Owner reviews spike results before Phase 1.**

### Phase 1 — Viewer (images) → `v0.1.0-alpha`

Features:

- Open via CLI args, file association, drag-and-drop, Ctrl+O, "Open with" from Explorer/Files/Finder.
- Browse siblings in the same folder (sort by name/date/size; natural sort). **Preload** ±2 neighbours (decoded, uploaded), cancel when navigating fast.
- Zoom (wheel, pinch, keys), pan, fit/fill/100%, double-click toggles, smooth animated zoom, tiled rendering for huge images.
- Rotate/flip (lossless JPEG rotation where possible, else write EXIF orientation only with user confirmation).
- Fullscreen, zen mode (hide all chrome), slideshow (interval, shuffle, transitions: none/fade).
- Floating toolbar + info panel (EXIF, histogram, file details, GPS with "open in map" link).
- Copy image / copy path, set as wallpaper (current monitor), show in folder, rename (F2), move to trash (`trash` crate), with Undo toast.
- Animated GIF/WebP/APNG playback; SVG; transparent images on a smart checker/background (pick contrasting background like Loupe).
- Formats: JPEG, PNG, WebP, AVIF, JXL, HEIC/HEIF, GIF, BMP, TIFF, ICO, TGA, QOI, SVG, PSD (flattened preview), EXR/HDR (tone-mapped), RAW (embedded preview first, full decode on demand).
- Settings v1: theme (Daylight/Sapphire/System), language (EN/AR), default zoom, background, preload count, cache size.
- Single-instance forwarding.
- Colour management: respect embedded ICC profiles (convert to sRGB for display; wide-gamut output later).

Exit gate: budgets for open time and next/prev met on Windows + Linux; golden snapshots for viewer UI; works with keyboard only.

### Phase 2 — Player (video + audio) → `v0.2.0-alpha`

Video:

- Play/pause, seek (click, drag, keys, wheel on scrubber), hover thumbnail preview on the scrubber, chapters, frame step (forward/back), speed (0.25–4×, pitch-corrected audio), A-B loop, loop file/playlist.
- Hardware decoding on by default (`hwdec=auto-safe`), with a Settings switch.
- Audio tracks, subtitle tracks, external subtitle auto-load (same name, `Subs/` folder), drag-and-drop subtitle file, subtitle delay, size, position, style; audio delay.
- Aspect override, crop, zoom/pan video, rotate, deinterlace toggle, video equaliser (brightness, contrast, saturation, gamma) — all mpv properties.
- **Resume where you left off** (per file; prompt or auto per setting), "mark as watched".
- Screenshot (to file + clipboard), GIF/clip export is a later extension (not core).
- Playlist panel (folder as playlist, next file auto-play, shuffle, repeat), drag to reorder, save as playlist.
- **Mini player / PiP**: floating, resizable, always-on-top option, snaps to screen corners.
- Fullscreen with auto-hiding floating controls; cursor hides after 2 s.
- Media keys + OS now-playing integration: `souvlaki` crate (SMTC on Windows, MPRIS on Linux, MPNowPlayingInfoCenter on macOS).
- Prevent sleep/screensaver during video playback (Windows `SetThreadExecutionState`, Linux `org.freedesktop.ScreenSaver.Inhibit` / Wayland idle-inhibit, macOS `IOPMAssertion`).
- Network streams: open URL (http/https/HLS/DASH, mpv handles it; `ytdl` hook disabled by default, opt-in in Settings with a clear warning).

Audio:

- Same engine (mpv) for decode/playback; **gapless** and ReplayGain (mpv options).
- Now-playing view: embedded/folder cover art, title/artist/album, queue.
- Tags read via `lofty`.
- Equaliser presets (mpv `af` lavfi equalizer).

Exit gate: the VLC-parity checklist (`docs/vlc-parity.md`, created in this phase, tracking which VLC features exist) has every "P2" row green; 4K60 HEVC plays without dropped frames on tier-1 test machines with hwdec.

### Phase 3 — Library ("studio") → `v0.3.0-alpha`

- **Roots:** add/remove folders (local, external drives, network shares). No copying, no import. Removable drives that go offline keep their entries greyed out.
- **Indexer:** parallel walk (`jwalk` or `ignore` crate's walker), skip hidden/system/`node_modules`-like folders by rule list, extract metadata (`nom-exif` or `kamadak-exif` for images, mpv/`ffprobe`-free probing via mpv for video, `lofty` for audio), compute `quick_id`, write in batched transactions (e.g. 500 rows).
- **Watcher:** `notify` (with debounce) to pick up adds/moves/deletes live; full rescan on startup is incremental (compare size+mtime).
- **Thumbnails:** generated in the background, visible-first priority (the grid tells the generator what is on screen), RAW uses embedded preview, video uses a frame at 10% duration.
- **Views:**
  - *Timeline* (all photos/videos by date, sections by day/month, scrubbable timeline rail).
  - *Folders* (tree as on disk).
  - *Albums*, *Smart albums*, *Favorites*, *Tags*, *Trash*.
  - *Music* (artists → albums → tracks) and *Videos* (by folder, recently added, continue watching).
- **Search + filters:** query language (§7), filter chips, autocomplete, saved searches → smart albums.
- **Selection actions:** add to album, tag, favorite, hide, move/copy, trash (soft delete, 30-day auto-purge, restore), export.
- **Built-in smart albums** (pinned by default, user can unpin): Ultrawide, Screenshots, Videos, Panoramas, Portraits (orientation), 4K+, Recently added, Large files, Continue watching.
- Write `change_log` entries for every mutation.

Exit gate: 100k-item library indexes within budget, grid scroll smooth, search ≤ 50 ms, crash-free across a forced kill during indexing (DB integrity check passes on restart).

### Phase 4 — Organise+ (the "trending, everyone needs it" set) → `v0.4.0`

- **Duplicates & near-duplicates:** exact (same full hash), near (perceptual hash via `image_hasher`, Hamming distance ≤ threshold, BK-tree). Review screen: side-by-side compare, auto-pick "best" (highest resolution, then largest file, then oldest date), bulk resolve, shows "space you will free".
- **Similar/burst grouping:** cluster shots taken within 2 s with close pHash → stack under one cover.
- **Live/motion photo pairing:** pair `IMG_x.HEIC`+`IMG_x.MOV` and Google/Samsung motion photos (embedded MP4) → play on hover.
- **"On this day" / memories** (purely date-based, no AI).
- **Map view:** GPS clusters. Tiles from OpenStreetMap are **network**, so map is opt-in with a clear notice; offline fallback shows a list grouped by place name only if reverse-geocoding data is available locally (later).
- **Compare view** (2–4 images, synced zoom).
- **Batch tools:** rename with patterns (`{date:%Y-%m-%d}_{camera}_{n}`), convert (JPEG/WebP/AVIF/PNG), resize, strip metadata/GPS on export, lossless JPEG rotate.
- **Storage insights:** size by type/folder/year, largest videos, duplicates total.
- **Wallpaper manager** (in `lucidra-platform`):
  - Per-monitor rules: source = any query/smart album (e.g. `is:ultrawide tag:wallpaper`), automatic **aspect matching** per monitor (ultrawide monitor gets ultrawide images), interval rotation, shuffle, fit mode.
  - Windows: `IDesktopWallpaper` COM (per monitor) via `windows` crate.
  - macOS: `NSWorkspace setDesktopImageURL:forScreen:options:` via `objc2`.
  - Linux: detect desktop and use an adapter: GNOME (`gsettings org.gnome.desktop.background picture-uri[-dark]`, single image; span option), KDE Plasma (D-Bus `org.kde.PlasmaShell.evaluateScript` per screen), XFCE (`xfconf-query` per monitor), Hyprland/Sway/wlroots (`swww` or `swaybg` if present), Cinnamon/MATE (gsettings), fallback: tell the user it is unsupported. Detection via `XDG_CURRENT_DESKTOP` + available binaries. **Feature-detect; never crash on an unknown DE.**
  - Rotation runs only while Lucidra (or its tray icon) runs; optional "start with system" toggle with a tray icon (`tray-icon` crate, as OpenCircle).
- **Ratings & colour labels**, keyboard 0–5.
- **XMP sidecar** read/write (opt-in) so ratings/tags interoperate with darktable/digiKam/Lightroom.

Exit gate: duplicates finder validated on a fixture set with known duplicates; wallpaper rules work on Windows, GNOME, KDE (and documented status per DE).

### Phase 5 — Self-hosted sources → `v0.5.0`

`lucidra-sources` defines a trait:

```rust
pub trait Source {
    fn kind(&self) -> SourceKind;                 // Immich | Subsonic | Jellyfin
    fn list(&self, q: &RemoteQuery) -> Result<Page<RemoteAsset>>;
    fn thumbnail(&self, id: &RemoteId, size: ThumbSize) -> Result<Bytes>;
    fn stream_url(&self, id: &RemoteId) -> Result<StreamRequest>; // URL + headers for mpv
    fn download(&self, id: &RemoteId, to: &Path) -> Result<()>;
    fn set_favorite(&self, id: &RemoteId, on: bool) -> Result<()>;
}
```

- **Immich:** photos + personal videos, albums, favorites, timeline buckets, search (metadata; smart search results if the server has it). API key auth.
- **OpenSubsonic (Navidrome, Gonic, Ampache…):** music library, playlists, scrobble, cover art, streaming. Use the `opensubsonic` crate if it fits; otherwise a thin `ureq` client.
- **Jellyfin:** movies, series (seasons/episodes), continue watching, played status sync. Direct play through mpv with auth headers; transcoding only if needed.
- Credentials only in the OS keyring (`keyring` crate). Never in config files or logs.
- Remote assets appear in the same views, marked with a small source badge; filters work across local + remote where metadata allows.
- Offline cache: thumbnails + metadata cached; "make available offline" per album/playlist.

Exit gate: each adapter tested against a local Docker instance of the server (scripts in `scripts/servers/`), including auth failure and offline behaviour.

### Phase 6 — Extensions and AI hooks → `v0.6.0`

- **Extension = separate executable + `manifest.toml`**, installed under `data/extensions/{id}/`. Manifest: id, name, version, author, license, entry binary per OS, capabilities, required permissions (network? which hosts? GPU?), minimum Lucidra version, signature (minisign).
- **Protocol:** JSON-RPC 2.0 over stdio. Messages: `initialize`, `capabilities`, `run(job)`, `progress`, `result`, `cancel`, `shutdown`. Large payloads passed as file paths in a per-job temp folder, never base64 blobs.
- **Capability types:** `image.enhance` (upscale/denoise), `image.edit` (inpaint, background removal), `image.generate`, `index.embed` (semantic search vectors), `index.faces`, `video.process`.
- **Host UI:** "Enhance…" actions appear only when an extension provides them. Results are saved as **new versions** (non-destructive), grouped with the original (version stack), never overwriting originals.
- **Reference extensions** (separate repos, not in the core binary):
  1. `lucidra-ext-upscale`: ONNX Runtime with `load-dynamic` (exactly like OpenCircle's OCR worker: the runtime and models download on first use, user-confirmed).
  2. `lucidra-ext-siqe`: client to the SIQE AI server (self-hosted/VPS) for heavy models.
     Contract, settings (Settings › AI server, off by default), keyring, "Enhance…", versions, progress, cancel and offline behaviour: [`docs/integrations/siqe.md`](docs/integrations/siqe.md) (owner, 2026-12-06; SIQE side: its `docs/plan/ai-focus.md` §5).
- Extension store = a static JSON index the user can add (no central server required).

Exit gate: installing, running, cancelling and uninstalling an extension works on all tier-1 OSes; a crashing extension shows an error card and Lucidra stays up.

### Phase 7 — Lucidra Hub (own sync) — design only until the owner says go

- Small server (Rust, `axum`) self-hostable on a VPS or home server (Docker image).
- Devices push/pull the `change_log`; conflict rule: last-writer-wins per field, with tombstones; media blobs transferred by content hash (dedup across devices).
- E2E encryption option. Tailscale-friendly (works on a private tailnet without public exposure).
- Write `docs/decisions/00xx-sync.md` with the protocol before code.

### Phase 8 — Release engineering (runs alongside every phase from Phase 0)

- **Windows:** Setup exe (Inno Setup or WiX/`cargo-packager`) + portable zip; file associations registered by the installer and toggleable in Settings; code signing when the owner provides a certificate.
- **Linux:** AppImage, `.deb`, `.rpm`, **Flatpak** (Flathub later; declare `--filesystem` needs clearly), desktop file + MIME associations + icons.
- **macOS:** `.app` + `.dmg`, universal binary (arm64 + x86_64) if feasible, signing + notarisation when the owner provides credentials.
- **Updater:** same model as OpenCircle: signed `SHA256SUMS` with **minisign**, update check is opt-in or clearly disclosed, never auto-installs without consent.
- `cargo-packager` (OpenCircle uses it) is the default packaging tool; deviate only with an ADR.
- Release notes and "What's new" screen.

---

## 9. Platform specifics checklist

| Concern | Windows | Linux | macOS |
|---|---|---|---|
| GPU backend | D3D12 (Vulkan/GL fallback) | Vulkan (GL fallback) | Metal |
| Video export path | D3D11 shared texture | DMA-BUF | IOSurface |
| libmpv | bundle DLL | system lib (deb/rpm), bundled (AppImage/Flatpak) | bundle dylibs |
| HEIF | bundle libheif | system or bundled | bundle |
| Media keys / now playing | SMTC (`souvlaki`) | MPRIS (`souvlaki`) | MPNowPlayingInfoCenter (`souvlaki`) |
| Sleep inhibit | `SetThreadExecutionState` | ScreenSaver D-Bus / idle-inhibit | `IOPMAssertion` |
| Trash | `trash` crate | `trash` crate (freedesktop) | `trash` crate |
| Wallpaper | `IDesktopWallpaper` | per-DE adapters | `NSWorkspace` |
| Secrets | Credential Manager (`keyring`) | Secret Service (`keyring`, zbus) | Keychain (`keyring`) |
| File associations | installer + registry | `.desktop` + `mimeapps` | `Info.plist` |
| HiDPI / scaling | per-monitor DPI v2 | fractional scaling on Wayland | Retina |
| Window chrome | custom title bar optional; respect snap layouts | CSD/SSD on Wayland | native traffic lights |

---

## 10. Open-source building blocks (verify versions and licenses before adding)

| Need | Crate / project | Notes |
|---|---|---|
| UI | `iced` (wgpu) | Same version line as OpenCircle |
| Video/audio playback | `mpv-engine` (iced adapter, wgpu export); fallback `libmpv2` | `mpv-engine` is 0.1.x — new; spike first, pin exact version |
| Image decode | `image` (+`zune-jpeg`), `jxl-oxide`, `libheif-rs`, `rawler`, `resvg`, `psd` | |
| Resize | `fast_image_resize` | SIMD |
| EXIF/XMP | `nom-exif` or `kamadak-exif`; `xmp-toolkit` or hand-written XMP for sidecars | |
| Audio tags | `lofty` | |
| Hashing | `blake3`; `image_hasher` (pHash/dHash) | |
| DB | `rusqlite` (`bundled`, FTS5) | |
| FS walk / watch | `jwalk` or `ignore`; `notify` + `notify-debouncer-full` | |
| Parallelism | `rayon`, `crossbeam-channel` | |
| OS integration | `souvlaki`, `trash`, `keyring`, `tray-icon`, `global-hotkey`, `rfd`, `arboard`, `interprocess`, `dirs`, `windows`, `objc2`, `zbus` | Several already used by OpenCircle |
| Remote servers | `opensubsonic`; `ureq` for Immich/Jellyfin REST | |
| Extensions AI runtime | `ort` with `load-dynamic` | Same approach as OpenCircle OCR |
| Packaging | `cargo-packager`, `minisign-verify` | |
| Parser | `winnow` or `chumsky` | Query language |

**Reference apps to study for UX (do not copy code across incompatible licenses; behaviour only):**
Immich (timeline, scrubbable rail, virtual scroll), GNOME Loupe/glycin (tiled rendering, smart transparent background, sandboxed decoders), Oculante (fast viewer, caching), mpv/IINA/mpv.net (player UX, keyboard), Spacedrive (content-addressed identity), digiKam/darktable (XMP interoperability), Jellyfin/Navidrome clients (remote library UX).

---

## 11. Testing strategy

- **Unit tests:** query parser, metadata extraction per format, ID computation, schema migrations, wallpaper adapter selection logic, path handling (Windows UNC, long paths, non-UTF-8 on Linux, Arabic filenames).
- **Golden UI snapshots** (from the kit harness): every screen in Daylight + Sapphire, LTR + RTL, at 1× and 2× scale.
- **Integration tests:** index a generated fixture tree, assert counts/metadata; play fixtures through the PlaybackEngine trait with a headless mpv (`vo=null`) and assert events.
- **Perf tests:** criterion benches for decode, thumbnail, hash, query; a perf job on CI that records numbers (not a hard gate on shared runners; hard gate on the owner's machines before release).
- **Fuzzing:** `cargo-fuzz` targets for the query parser and metadata parsers (malformed files must never crash the app).
- **Robustness:** kill during indexing/writes → DB integrity check; disconnect drive during browse; 0-byte, truncated and huge files.
- **Manual release gate** (per release, on real Windows 11 + Ubuntu GNOME Wayland + KDE + macOS): install, open files from the file manager, play test set, update from previous version.

---

## 12. Agent working rules (copy into AGENTS.md)

1. **Read `AGENTS.md`, `PLAN.md`, and `docs/NEXT_SESSION.md` at the start of every session.** Update `docs/NEXT_SESSION.md` at the end with: done, in progress, next, blockers.
2. Work on a branch per task; small PRs; conventional commit messages. Never push to `main` directly. Never force-push shared branches.
3. **Never publish a release** without the owner's explicit OK for that release. Release workflows create drafts.
4. **No telemetry, no analytics, no network calls** except the ones the user triggers or explicitly enables. Every network feature has a Settings switch and is off by default unless the owner says otherwise.
5. Secrets only in the OS keyring. Never log, commit or print a secret, token or API key.
6. Never modify or delete user media without an explicit user action; deletions go to Trash (OS trash or Lucidra's 30-day trash); originals are never overwritten by edits/AI.
7. Spikes go in `spikes/` and are never imported by crates. Delete or archive them when the ADR is written.
8. Every architectural decision gets an ADR in `docs/decisions/`.
9. Every new dependency: justify in the PR (purpose, size impact, license). GPL-compatible licenses only. Prefer `default-features = false`.
10. Keep the gate green: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` on all three OS runners.
11. UI changes update golden snapshots in the same PR, with before/after images in the PR description.
12. Perf-sensitive changes include measured numbers in the PR.
13. If something in this plan is wrong or blocked, stop and write the problem + options to the owner instead of silently changing direction.
14. Ask before anything irreversible (deleting branches, rewriting history, changing the license, renaming crates, publishing).

---

## 13. Risks and mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| `mpv-engine` too new / broken on some OS | Video path blocked | Phase 0 spike on all OSes; fallback `libmpv2` + GL render → wgpu; worst case mpv `wid` embedding into a child window for that OS |
| GPU export path differs per OS / driver bugs | Black frames, tearing | Keep SW readback fallback behind a setting; test Intel/AMD/NVIDIA |
| libmpv/libheif bundling on Windows/macOS | Install failures | Packaging smoke in Phase 0 CI; pin binary builds with checksums |
| wgpu idle memory higher than tiny-skia | Misses "light" goal | Measure early; lazy-init heavy pipelines; drop textures when minimised; document real numbers |
| Wayland fragmentation (wallpaper, PiP always-on-top, global hotkeys) | Features missing on some DEs | Per-DE adapters + feature detection + honest "unsupported here" UI |
| Huge libraries (500k+) | Slow indexing, DB bloat | Batched writes, incremental scans, lazy full hashing, pagination everywhere |
| RAW/HEIC licensing/patents | Distribution issues | Use system codecs where possible on each OS; keep decoders optional by feature flag |
| Scope creep (VLC parity) | Never ships | Phased releases; `docs/vlc-parity.md` priorities; ship each phase |

---

## 14. Definition of done (any feature)

- Works on Windows and Linux (macOS builds and runs; known gaps listed in `docs/platform-status.md`).
- Keyboard accessible, RTL-correct, both themes, golden snapshots updated.
- No UI-thread blocking (verified by the debug "slow frame" logger: warn when a frame takes > 16 ms).
- Errors shown as friendly, actionable cards (kit `error_card`), never panics in release builds (`panic = "abort"` is not used; panics are caught at thread boundaries and reported).
- Strings translated (EN + AR).
- Docs updated (`docs/` and the in-app shortcut sheet if shortcuts changed).

---

## 15. Project tracking, versions and artifacts

### 15.1 GitHub Project (board)

- Create a **private** GitHub Project (Projects v2) owned by `AmerAlreyahi`, named **"Lucidra Roadmap"**, linked to this repo.
- **Board view only.** Delete the default Table/Roadmap views if they are created. Columns (Status field): `Backlog` → `Ready` → `In progress` → `In review` → `Done`.
- Custom fields: `Version` (single select: v0.0 Design, v0.0.x Spikes, v0.1.0, v0.2, v0.3, v1.0; §15.2), `Area` (design, viewer, player, library, organise, sources, extensions, platform, release, infra), `Priority` (P0, P1, P2), `Size` (S, M, L).
- Every task in this plan becomes an **issue** in this repo, added to the board, labelled by area, assigned to its **milestone**.
- This board is the only progress tracker for Lucidra. Every status change goes there.
- **If the cloud session's token cannot create a Project** (GitHub user-level Projects may be outside the session's repo-scoped permissions): do not stall. Create the issues and milestones (repo-scoped, normally allowed), write `docs/roadmap.md` mirroring the board, and tell the owner the one step to do by hand: create the private Project "Lucidra Roadmap" with board view and add all repo issues to it (GitHub can auto-add issues from a repo via a workflow).

### 15.2 Versions (GitHub milestones)

| Milestone | Content | Plan section |
|---|---|---|
| **v0.0 — Design** | Design system port, design spec, all screen designs, golden snapshots, interaction specs | §16 |
| **v0.0.x — Spikes** | mpv/iced/wgpu, images, grid, packaging smoke | Phase 0 |
| **v0.1.0 — First public release** | Image viewer, video + audio player, library (indexer, timeline, search, albums), the self-hosted sources (Immich, Navidrome / OpenSubsonic, Jellyfin) and the extension host with SIQE. Published to the Microsoft Store and GitHub Releases only when all of it is in | Phases 1, 2, 3, 5, 6 |
| **v0.2 — Organise** | Duplicates, map, batch tools (the wallpaper manager shipped earlier) | Phase 4 |
| **v0.3 — Hub (design)** | Sync protocol ADR | Phase 7 |
| **v1.0 — Stable** | Signed installers on all three OSes, docs, polish | Phase 8 |

Each milestone has a short description, its exit gate copied from this plan, and a target date the owner sets.

**Owner decision, 2026-12-16:** the first public version is **0.1.0**, and nothing is published
(Store, GitHub release) before the Immich, Navidrome / OpenSubsonic, Jellyfin and SIQE integrations
are in. It replaces the old one-milestone-per-phase numbering (v0.1 Viewer … v0.7 Hub): Phases 1, 2,
3, 5 and 6 all land in v0.1.0; Organise becomes v0.2 and the Hub design v0.3. The phases keep their
numbers and exit gates.

### 15.3 Save every artifact in the repo (nothing lives only in a chat or a session)

Cloud sessions end and their files disappear. Anything worth keeping is **committed**:

| Artifact | Where |
|---|---|
| Plan, roadmap mirror | `PLAN.md`, `docs/roadmap.md` |
| Session handover | `docs/NEXT_SESSION.md` (updated at the end of every session) |
| Session log | `docs/sessions/YYYY-MM-DD-<topic>.md` (what was done, decisions, open questions) |
| Decisions | `docs/decisions/NNNN-title.md` (ADRs) |
| Design spec, tokens, components | `docs/design/` |
| Screen designs (rendered PNGs from the real kit) | `design/screens/<screen>/<theme>-<dir>@<scale>.png` |
| Interaction specs, flows | `docs/design/flows/` |
| Research notes (libraries compared, links) | `docs/research/` |
| Spike code + results | `spikes/<name>/` + `spikes/<name>/RESULTS.md` |
| Perf numbers | `docs/perf.md` |
| Test media generator (not the media) | `scripts/fixtures.sh` |

Commit small and often, push at the end of every working block. Never keep work only in an uncommitted working tree at the end of a session.

### 15.4 Working in cloud sessions

The owner runs the agent in **Claude Code cloud sessions**. Consequences:

- There is **no display and no GPU** in the cloud container. The agent cannot watch a window or play a video there.
- UI is verified with the kit's **offscreen golden renderer** (renders to PNG without a window) — this is why the design phase relies on goldens.
- GPU, mpv and real-window checks run in **CI on all three OSes** (build + headless tests) and on the **owner's machines** (Windows 11, Ubuntu). For those, the agent produces CI build artifacts and a short manual test script in the PR, and asks the owner to run it.
- Network access may be limited to package registries and GitHub. If a download (libmpv builds, fixtures) is blocked, do it in CI instead.

## 16. Phase D — Design first (before any feature code)

The owner wants the design done first. Phase D runs **before Phase 0's spikes** (the workspace skeleton and CI from Phase 0 step 1–2 come first because the design work needs them). *(Amended 2026-12-06: spikes now run in parallel; see the note at the top.)*

Deliverables (milestone **v0.0 — Design**):

1. **Kit port** (§5.1) compiling, with the gallery window and golden tests in CI.
2. **`docs/design/README.md` — the design spec:** principles (§5.3), tokens (colours for Daylight and Sapphire, type scale, spacing, radii, elevation by rims not shadows, motion durations/easing), iconography (one icon set, consistent stroke), RTL rules, density modes (comfortable/compact).
3. **Component specs** for every Lucidra component in §5.2: anatomy, states (rest, hover, pressed, focused, disabled, loading, error), keyboard behaviour, RTL behaviour, motion.
4. **Screen designs rendered from real kit code** (static mock data, no engine), each in Daylight + Sapphire × LTR + RTL, at 1× and 2×:
   - Viewer: image with floating toolbar; zen mode; info panel open; compare view.
   - Player: video with floating controls; scrubber hover preview; subtitle/audio menu; mini player; audio now-playing with queue.
   - Library: timeline grid with timeline rail; folders; albums; smart albums; search with filter chips + autocomplete; selection mode with action bar; empty states; trash.
   - Organise: duplicates review; wallpaper manager (multi-monitor layout with per-monitor rules); storage insights.
   - Settings: all pages; first-run onboarding (add folders, choose theme/language).
   - Sources (placeholder): connect Immich / Navidrome / Jellyfin.
5. **Flows** in `docs/design/flows/`: open file → view → next; play video → PiP → back; add folder → indexing progress → timeline; search → save as smart album; find duplicates → resolve; set wallpaper rule.
6. **Owner review:** post the screens in a PR (images inline) and in a pinned issue "Design review v0.0". **No feature code starts until the owner approves the designs.** Iterate on feedback in the same PR.

Design quality bar: calm, uncluttered, content first (media fills the window; chrome floats and hides), consistent with OpenCircle's language but its own identity (Lucidra accent colour and logo to propose — 3 options for the owner to choose).

## 17. First session checklist (start here)

1. Read this whole plan. Ask the owner any blocking questions in one message before starting.
2. Create the workspace skeleton (§3) with empty crates that compile; add `LICENSE` (GPL-3.0-or-later), `AGENTS.md` (from §12 + §15.3 + §15.4), `docs/NEXT_SESSION.md`, `docs/decisions/0001-iced-wgpu.md`.
3. Set up CI on Windows, Ubuntu, macOS with the gate.
4. Create the milestones (§15.2), labels, and issues for **v0.0 Design** and **Phase 0** in full detail; create issues for later phases at epic level (one per phase section). Create the private board (§15.1) or write the manual step for the owner.
5. Start **Phase D** (§16): port the kit, then the design spec, then the screens.
6. End the session by updating `docs/NEXT_SESSION.md`, writing the session log, committing and pushing everything.
