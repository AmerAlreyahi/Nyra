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
| Decode pool (`rayon`, `num_cpus - 1`) | image decode, thumbnails, hashing | — |
| IO pool (small) | directory walks, file reads | — |
| DB writer (1) + read pool | single WAL writer; read-only query connections | — |
| mpv (libmpv-owned) | demux, decode, render callback → iced `Subscription` | — |

Every background job carries a **generation token**; navigating or scrolling away cancels stale
jobs. No global async runtime in the core; `lucidra-sources` may own a small one if a client
crate needs it.

## Rendering

- iced 0.14, **wgpu** renderer (D3D12 / Vulkan / Metal, GL fallback), tiny-skia as fallback
  renderer and as the offscreen golden renderer ([ADR 0001](decisions/0001-iced-wgpu.md)).
- **Images:** RGBA8 textures; large images as 512–1024 px tiles with mip levels; LRU texture cache
  with a VRAM budget; progressive: thumbnail → preview → full.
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
