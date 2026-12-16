<div align="center">

# Nyra

**Open any photo, video or song instantly — and turn the folders you already have into a fast,
beautiful, searchable library. No cloud. No import step. No account.**

[![CI](https://github.com/AmerAlreyahi/Nyra/actions/workflows/ci.yml/badge.svg)](https://github.com/AmerAlreyahi/Nyra/actions/workflows/ci.yml)
[![License: GPL v3+](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/AmerAlreyahi/Nyra?include_prereleases)](https://github.com/AmerAlreyahi/Nyra/releases/latest)
![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux%20%7C%20macOS-lightgrey)

</div>

> **Version 0.1.0, the first public release.** Download it from the
> [latest release](https://github.com/AmerAlreyahi/Nyra/releases/latest): a Windows installer or
> portable zip, a Linux AppImage or tarball, and a macOS disk image (Apple Silicon). The builds
> are not code-signed yet, so Windows SmartScreen and macOS Gatekeeper will ask before the first
> start. The self-hosted sources (Immich, Navidrome / OpenSubsonic, Jellyfin) and SIQE come next,
> in v0.2. Follow the [live status](docs/STATUS.md) and the [roadmap](docs/roadmap.md).

## What Nyra is

A native, GPU-accelerated, all-in-one **media player and local media library** for photos,
video and audio, written in Rust.

- **Viewer** — opens JPEG, PNG, WebP, AVIF, JXL, HEIC, GIF, SVG, RAW and more in milliseconds;
  next/previous with no visible load; smooth zoom on huge images.
- **Player** — video and audio powered by [mpv](https://mpv.io): hardware decoding, subtitles,
  chapters, A-B loop, resume where you left off, picture-in-picture, gapless audio.
- **Library ("studio")** — point it at your folders; it indexes in the background and gives you a
  timeline, albums, smart albums and instant search — without copying a single file.
- **Organise** — duplicate and near-duplicate finder, burst grouping, a per-monitor wallpaper
  manager with automatic aspect matching (ultrawide monitors get ultrawide images), batch rename
  and convert.
- **Self-hosted sources** (planned) — browse and play from Immich, Navidrome/OpenSubsonic and
  Jellyfin in the same views.
- **Extensions** (planned) — AI features (upscale, semantic search, …) live in optional
  out-of-process extensions. The core app never needs AI or the network.

### Search that respects power users

```
is:ultrawide tag:wallpaper -is:dupe
type:video duration:>10m res:>=4k
camera:"pixel 8" year:2024 color:blue
```

Every filter chip is just a token in the query; save any query as a smart album that updates
live. Full reference: [docs/query-language.md](docs/query-language.md).

## Screenshots

<p align="center">
  <img src="packaging/store/screenshots/01-timeline-dark.png" width="49%" alt="Timeline">
  <img src="packaging/store/screenshots/06-song-upnext-dark.png" width="49%" alt="Song view with Up next">
  <img src="packaging/store/screenshots/08-player-dark.png" width="49%" alt="Video player">
  <img src="packaging/store/screenshots/03-viewer-controls-dark.png" width="49%" alt="Viewer">
  <img src="packaging/store/screenshots/14-timeline-light.png" width="49%" alt="Timeline in the light theme">
  <img src="packaging/store/screenshots/20-timeline-arabic-dark.png" width="49%" alt="Timeline in Arabic, right to left">
</p>

Every photo is public domain (CC0), and the music and videos were made for these screenshots. More
screens and their sources: [packaging/store](packaging/store/README.md).

## Principles

1. **Instant.** Cold start ≤ 300 ms, next image ≤ 16 ms, 100k thumbnails at display refresh rate.
2. **Light.** Near-zero CPU when idle; no polling.
3. **Beautiful.** Calm surfaces, floating controls that hide, two themes (Daylight, Sapphire),
   full right-to-left support (Arabic).
4. **Smart without AI.** Metadata, a real query language, smart albums.
5. **Private.** No telemetry, no account, no network call you didn't ask for. See
   [PRIVACY.md](PRIVACY.md).

Budgets and measurements: [docs/perf.md](docs/perf.md).

## Platforms

| Platform | Tier | Notes |
|---|---|---|
| Windows 10 / 11 | 1 | D3D12 |
| Linux (X11 + Wayland) | 1 | Vulkan; AppImage, deb, rpm, Flatpak planned |
| macOS | 2 | Builds and runs; polish later |

Mobile platforms are out of scope. Details: [docs/platform-status.md](docs/platform-status.md).

## Building from source

Requires the stable Rust toolchain (pinned by `rust-toolchain.toml`).

```bash
git clone https://github.com/AmerAlreyahi/Nyra.git
cd Nyra
cargo build --release
```

Linux needs the usual windowing headers:

```bash
sudo apt-get install libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev libvulkan-dev libfontconfig1-dev
```

The video player will need libmpv (`libmpv-dev` on Debian/Ubuntu); Windows and macOS builds
bundle it. See [CONTRIBUTING.md](CONTRIBUTING.md) for the full developer setup and the
quality gate.

## Project layout

```
crates/
  lucidra-app/       the binary: windows, screens, routing
  lucidra-kit/       the design system (ported from OpenCircle)
  lucidra-core/      domain types, IDs, config, paths, errors
  lucidra-media/     image decode, metadata, thumbnails, hashing
  lucidra-player/    playback engine (libmpv)
  lucidra-library/   SQLite catalogue, indexer, watcher, query engine
  lucidra-platform/  OS integration: wallpaper, media keys, trash, file associations
  lucidra-sources/   Immich, OpenSubsonic, Jellyfin adapters
  lucidra-ext/       extension host and protocol
design/              rendered screen designs and brand
docs/                architecture, design spec, decisions (ADRs), roadmap
spikes/              throwaway technical experiments
```

Architecture overview: [docs/architecture.md](docs/architecture.md) · Design system:
[docs/design/](docs/design/README.md) · Decisions: [docs/decisions/](docs/decisions/) ·
Full plan: [PLAN.md](PLAN.md)

## Roadmap

| Version | Content |
|---|---|
| v0.0 | Design system, screen designs, technical spikes |
| **v0.1.0** (released) | Image viewer, video and audio player, library: timeline, search, albums, wallpaper |
| v0.2 | Self-hosted sources (Immich, Navidrome / OpenSubsonic, Jellyfin) and the extension host with SIQE |
| v0.3 | Organise: duplicates, map, batch tools |
| v1.0 | Signed installers on all three platforms; the Microsoft Store |

Live tracking: [docs/roadmap.md](docs/roadmap.md) and the
[issues](https://github.com/AmerAlreyahi/Nyra/issues).

## Contributing

Issues and pull requests are welcome — read [CONTRIBUTING.md](CONTRIBUTING.md) and the
[Code of Conduct](CODE_OF_CONDUCT.md) first. Security problems: see [SECURITY.md](SECURITY.md).

## License

Nyra is free software: [GPL-3.0-or-later](LICENSE).

Design-kit files ported from [OpenCircle](https://github.com/AmerAlreyahi/OpenCircle) keep
their MIT notice ([LICENSES/MIT-OpenCircle.txt](LICENSES/MIT-OpenCircle.txt)). Third-party
assets (fonts, icons) carry their own licences in [LICENSES/](LICENSES/). Video and audio
playback uses [libmpv](https://mpv.io) (GPLv2+).

JPEG decoding uses [libjpeg-turbo](https://libjpeg-turbo.org), linked statically (Modified BSD
and IJG licences, [LICENSES/libjpeg-turbo.txt](LICENSES/libjpeg-turbo.txt)). This software is
based in part on the work of the Independent JPEG Group.
