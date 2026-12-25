<div align="center">

<img src="crates/lucidra-kit/assets/logo/logo-256.png" width="128" alt="Nyra logo">

# Nyra

**Open any photo, video or song instantly — and turn the folders you already have into a fast,
beautiful, searchable library. No cloud. No import step. No account.**

[![CI](https://github.com/AmerAlreyahi/Nyra/actions/workflows/ci.yml/badge.svg)](https://github.com/AmerAlreyahi/Nyra/actions/workflows/ci.yml)
[![License: GPL v3+](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/AmerAlreyahi/Nyra?include_prereleases)](https://github.com/AmerAlreyahi/Nyra/releases/latest)
![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux%20%7C%20macOS-lightgrey)

</div>

> **Version 0.1.0, the first public release, is in the works.** It brings the viewer, player and
> library together with smart categories, people, multi-select, Saver mode and automatic updates,
> so every later version reaches you by itself. Builds will appear on the
> [releases page](https://github.com/AmerAlreyahi/Nyra/releases): a Windows installer or portable
> zip, a Linux AppImage or tarball, and a macOS disk image (Apple Silicon). Until then you can try
> the test builds from the [CI runs](https://github.com/AmerAlreyahi/Nyra/actions/workflows/ci.yml).

## What Nyra is

A native, GPU-accelerated, all-in-one **media player and local media library** for photos,
video and audio, written in Rust.

- **Viewer** — opens JPEG, PNG, WebP, AVIF, JXL, HEIC, GIF, SVG, RAW and more in milliseconds;
  next/previous with no visible load; smooth zoom on huge images.
- **Player** — video and audio powered by [mpv](https://mpv.io): hardware decoding, subtitles,
  A-B loop, resume where you left off, picture-in-picture, gapless audio.
- **Library ("studio")** — point it at your folders; it indexes in the background and gives you a
  timeline and instant search — without copying a single file.
- **Smart categories and People** — screenshots, selfies, bursts, panoramas, 4K and what's in the
  picture, plus optional face grouping, all computed on your PC.
- **Select many, Trash and Undo** — one Undo for every delete; Nyra's Trash keeps files restorable
  for 30 days.
- **Organise** (planned) — albums, smart albums, a duplicate finder and a per-monitor wallpaper
  manager.
- **Self-hosted sources** (planned) — browse and play from Immich, Navidrome/OpenSubsonic and
  Jellyfin in the same views.
- **Extensions** (planned) — AI features (upscale, semantic search, …) live in optional
  out-of-process extensions. The core app never needs AI or the network.

### Search that respects power users

```
is:ultrawide res:>=4k
type:video duration:>10m
camera:"pixel 8" year:2024 -type:video
```

Filters are plain tokens you type; saving a query as a live smart album comes with the albums
work. Full reference: [docs/query-language.md](docs/query-language.md).

## Screenshots

<p align="center">
  <img src="docs/screenshots/01-timeline-dark.png" width="49%" alt="Timeline">
  <img src="docs/screenshots/06-song-upnext-dark.png" width="49%" alt="Song view with Up next">
  <img src="docs/screenshots/08-player-dark.png" width="49%" alt="Video player">
  <img src="docs/screenshots/02-viewer-dark.png" width="49%" alt="Viewer">
  <img src="docs/screenshots/14-timeline-light.png" width="49%" alt="Timeline in the light theme">
  <img src="docs/screenshots/20-timeline-arabic-dark.png" width="49%" alt="Timeline in Arabic, right to left">
</p>

Every photo is public domain (CC0), and the music and videos were made for these screenshots. More
screens and their photo sources: [docs/screenshots](docs/screenshots/).

## Principles

1. **Instant.** Cold start ≤ 300 ms, next image ≤ 16 ms, 100k thumbnails at display refresh rate.
2. **Light.** Near-zero CPU when idle; no polling.
3. **Beautiful.** Calm surfaces, floating controls that hide, two themes (Daylight, Sapphire),
   full right-to-left support (Arabic).
4. **Smart, on your PC.** Metadata, a real query language, and small on-device models — no cloud AI.
5. **Private.** No telemetry, no account, no network call you didn't ask for. See
   [PRIVACY.md](docs/PRIVACY.md).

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
bundle it. See [CONTRIBUTING.md](docs/CONTRIBUTING.md) for the full developer setup and the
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

Architecture overview: [docs/architecture.md](docs/architecture.md) · Decisions:
[docs/decisions/](docs/decisions/) · Feature specs: [docs/specs/](docs/specs/)

## Roadmap

| Version | Content |
|---|---|
| v0.0 | Design system, screen designs, technical spikes |
| **v0.1.0** (in progress) | Viewer, player and library; smart categories and people (on this PC), multi-select, Trash restore, Saver mode, onboarding, automatic updates |
| v0.2 | Immich and cloud photo services |
| v0.3 | Music servers (Navidrome / OpenSubsonic) and playing links |
| v0.4 | Jellyfin |
| v0.5 | AI features through extensions (SIQE, your own API keys) |
| v1.0 | Signed installers on all three platforms; the Microsoft Store |

Live tracking: the [milestones](https://github.com/AmerAlreyahi/Nyra/milestones) and
[issues](https://github.com/AmerAlreyahi/Nyra/issues).

## Contributing

Issues and pull requests are welcome — read [CONTRIBUTING.md](docs/CONTRIBUTING.md) and the
[Code of Conduct](docs/CODE_OF_CONDUCT.md) first. Security problems: see [SECURITY.md](docs/SECURITY.md).

## License

Nyra is free software: [GPL-3.0-or-later](LICENSE).

Design-kit files ported from [OpenCircle](https://github.com/AmerAlreyahi/OpenCircle) keep
their MIT notice ([LICENSES/MIT-OpenCircle.txt](LICENSES/MIT-OpenCircle.txt)). Third-party
assets (fonts, icons) carry their own licences in [LICENSES/](LICENSES/). Video and audio
playback uses [libmpv](https://mpv.io) (GPLv2+).

JPEG decoding uses [libjpeg-turbo](https://libjpeg-turbo.org), linked statically (Modified BSD
and IJG licences, [LICENSES/libjpeg-turbo.txt](LICENSES/libjpeg-turbo.txt)). On Windows, films reach the graphics card
through ANGLE (BSD licence, [LICENSES/BSD-3-Clause-ANGLE.txt](LICENSES/BSD-3-Clause-ANGLE.txt)), as built by the
[Electron](https://github.com/electron/electron) project. This software is
based in part on the work of the Independent JPEG Group.
