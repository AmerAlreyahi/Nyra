# Spike A – video: `mpv-iced`

Throwaway spike for PLAN.md §8 Phase 0 task 4 (video) and the video part of task 9 (packaging
smoke). Never imported by any crate. Own cargo workspace (not part of the root workspace).

What it is: an iced 0.14 (wgpu) window that plays a file with libmpv through
[`mpv-engine`](https://crates.io/crates/mpv-engine) 0.2.1 and draws a floating control card
(play/pause, seek bar, time, mute) **over** the video. It prints measurements to stdout and
writes them as JSON.

Research and the reasons for this design: `docs/research/mpv-embedding.md`. Decision draft:
`docs/decisions/0002-mpv.md`. Results: `RESULTS.md`. Owner test script: `MANUAL_TEST.md`.

## Render paths

| Path | How | When |
|---|---|---|
| `gpu-export` (default) | mpv-engine's `export` backend renders on its own hidden GL context into a DMA-BUF (Linux) / shared D3D11 texture (Windows) / IOSurface (macOS); `src/gpu_import.rs` wraps it as a texture on **iced's wgpu 27 device** (no pixel copies); `src/video.rs` draws it with a shader widget | always tried first |
| `sw-readback` | mpv's software renderer → RGBA in memory → `queue.write_texture` | `--sw`, or automatically when export setup or import fails (reason is in the report's `render_path_note`) |

The control card is an ordinary iced `stack` layer above the shader widget.

## Usage

```
mpv-iced-spike [--sw] [--headless [--null-vo]] [--exit-after SECS] [--json PATH | --no-json]
               [--load-delay SECS] [--hwdec MODE] FILE
```

- `--sw` force the SW path.
- `--headless` no window, no GPU: libmpv renders through its SW render API into memory
  (proves libmpv loads, decodes and renders). `--null-vo` = `vo=null`, decode only.
- `--exit-after SECS` stop SECS after the load is issued (CI). Without it the window runs until
  closed; the report is written on close.
- `--json PATH` report file (default `mpv-iced-report.json` in the current directory).
- `--load-delay SECS` (default 1) wait after the first window frame before loading the file, so
  `rss_idle_mib` measures the idle window (iced + wgpu + mpv core, no media).
- `--hwdec MODE` mpv `hwdec` (default `auto-safe`; the SW path uses `auto-copy`).

Report fields: `render_path`, `render_path_note`, `wgpu_backend`,
`process_start_to_first_window_frame_ms`, `time_to_first_frame_ms` (load command → first frame
after `file-loaded` reaches `prepare`, i.e. the next present), `frames_presented`,
`rss_idle_mib`, `rss_playback_avg_mib`/`max`, `cpu_time_s` (Linux/macOS), and mpv's
`frame-drop-count`, `decoder-frame-drop-count`, `vo-delayed-frame-count`, `hwdec-current`,
codec, size, fps.

## Build

Needs stable Rust (edition 2024; tested with 1.97) and libmpv development files.

### Linux (Ubuntu 24.04 / Debian 13)

```sh
sudo apt-get install -y libmpv-dev libegl-dev libgbm-dev \
  libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev \
  libvulkan-dev libfontconfig1-dev
cd spikes/mpv-iced
cargo build --release
./target/release/mpv-iced-spike /path/to/video.mkv
```

Runtime needs only `libmpv2` (+ Mesa/driver Vulkan). The GPU path needs a readable
`/dev/dri/renderD*` (user in the `render` group) and a Vulkan driver with
`VK_EXT_external_memory_dma_buf` + `VK_EXT_image_drm_format_modifier` (Mesa, NVIDIA ≥ 545).

### Windows 11 (MSVC)

Use "Developer PowerShell for VS" (so `dumpbin` and `lib` are on PATH).

1. Install Rust (MSVC toolchain) and Visual Studio Build Tools (C++ workload).
2. Download the libmpv dev package pinned in `.github/workflows/spikes.yml` (`MPV_WIN_TAG`)
   from https://github.com/shinchiro/mpv-winbuild-cmake/releases — the asset named
   `mpv-dev-x86_64-<date>-git-<hash>.7z` (not `-v3-`, not `-aarch64-`). Check its SHA256
   against `MPV_WIN_SHA256` in the workflow (or the CI job summary):
   `Get-FileHash .\mpv-dev-x86_64-*.7z -Algorithm SHA256`.
3. Extract it to `C:\mpv-dev` and create the MSVC import library:
   ```powershell
   cd C:\mpv-dev
   if (-not (Test-Path mpv.def)) {
     $names = dumpbin /nologo /exports libmpv-2.dll |
       Select-String '^\s+\d+\s+[0-9A-Fa-f]+\s+[0-9A-Fa-f]+\s+(mpv_\w+)' |
       ForEach-Object { $_.Matches[0].Groups[1].Value }
     @('EXPORTS') + $names | Set-Content mpv.def
   }
   lib /nologo /def:mpv.def /name:libmpv-2.dll /machine:x64 /out:mpv.lib
   ```
4. Build and run:
   ```powershell
   $env:MPV_LIBRARY_DIR = 'C:\mpv-dev'
   cd spikes\mpv-iced
   cargo build --release
   Copy-Item C:\mpv-dev\libmpv-2.dll target\release\
   .\target\release\mpv-iced-spike.exe C:\path\to\video.mkv
   ```

The GPU path needs wgpu on DX12 (the spike sets `WGPU_BACKEND=dx12` when unset) and an OpenGL
driver with `WGL_NV_DX_interop2` on the same GPU.

### macOS (tier 2)

```sh
brew install mpv dylibbundler
cd spikes/mpv-iced
cargo build --release
./target/release/mpv-iced-spike /path/to/video.mkv
```

Bundle as an `.app` with the dylibs inside (what CI does):
`dylibbundler -od -b -x App.app/Contents/MacOS/mpv-iced-spike -d App.app/Contents/libs -p @executable_path/../libs/`
then `codesign --force --deep -s - App.app`.

## CI

`.github/workflows/spikes.yml` (push to `claude/**` touching `spikes/**`, or manual dispatch):
generates test clips with ffmpeg (H.264 and HEVC 1080p, HEVC 10-bit 2160p, AV1 1080p; nothing
committed), builds release on windows/ubuntu/macos, runs `--headless --exit-after 5` on every clip
(hard gate), a best-effort windowed run (Xvfb + lavapipe on Linux; no real GPU on any runner, so
expect `sw-readback`), packages (Windows zip with `libmpv-2.dll`, Linux tarball + best-effort
AppImage, macOS `.app` with bundled dylibs, each smoke-run from the package), and uploads the
packages and the JSON reports.

## Known spike shortcuts

- Frames are imported per frame (new `VkImage`/`ID3D12Resource`/`MTLTexture` + bind group each
  time); the product should cache one import per pool buffer.
- The pipeline keeps the last 2 GPU frames alive instead of a GPU-completion signal (see
  `src/gpu_import.rs` header).
- A 4 Hz ticker runs all the time (time label, RSS sampling, `--exit-after`); the product must
  not tick while idle.
- Falling back from GPU to SW after playback started reloads the file at the same position.
