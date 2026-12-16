# Research: embedding libmpv in iced 0.14 (wgpu)

- Date: 2026-12-06 (cloud session, Spike A – video)
- Question: does `mpv-engine` give Lucidra an iced 0.14 + wgpu zero-copy video path (PLAN.md §0,
  §4.3), and if not, what is the fallback?
- Sources: crates.io API and `cargo info`, the published crate sources (downloaded and read),
  `git clone https://github.com/ophymx/mpv-engine` (HEAD `ad39b21`, 2026-09-06), iced 0.14.0 /
  iced_wgpu 0.14.0 / wgpu-hal 27.0.4 sources in `~/.cargo/registry`.

## Short answer

**`mpv-engine` exists and is usable, but not the way PLAN.md §0 describes it.**

1. It is a **toolkit-agnostic core**, not an iced adapter. Its README describes an "iced adapter
   crate" (widget + Subscription + shader pipeline), but that crate is **not published** on
   crates.io and is not in the repo; `mpv-engine` has **0 reverse dependencies**.
2. Its zero-copy wgpu import (`wgpu` feature) is **locked to wgpu 30**. iced 0.14 renders with
   **wgpu 27** (`iced_wgpu 0.14.0` → `wgpu = "27.0"`). Two wgpu majors cannot share a device, so
   `ExportedFrame::into_wgpu_texture` cannot be used with iced 0.14. Plainly: **the `wgpu`
   feature is unusable for us while we are locked to iced 0.14.**
3. Its **`export` feature has no wgpu dependency** and *is* usable: mpv renders on an
   engine-owned hidden GL context into exportable buffers (DMA-BUF on Linux, shared D3D11
   texture on Windows, IOSurface on macOS) and hands us raw handles. The import into wgpu is
   ~300 lines of `unsafe` per-OS glue, which the spike ports to wgpu-hal 27
   (`spikes/mpv-iced/src/gpu_import.rs`).
4. Its **software render backend** (`attach_sw_render`/`render_sw`) is the SW fallback.

**Chosen path for the spike:** `mpv-engine = "=0.2.1"` with `features = ["export"]`, our own
wgpu-27 import of `ExportedFrame`, and `render_sw` as the fallback. `libmpv2` was **not**
needed as a fallback (see below: it only wraps the OpenGL render API, which would make us
re-implement what `mpv-engine`'s `export` backend already does).

## `mpv-engine`

| Item | Finding |
|---|---|
| Exists on crates.io | Yes. Versions 0.1.0, 0.1.1 (2026-09-05), 0.2.0 (2026-09-06), **0.2.1 (2026-09-07, latest)** |
| License | MIT OR Apache-2.0 (GPL-3.0-or-later compatible) |
| Rust deps | `rsmpv` 0.2.1 (MIT OR Apache-2.0) → `rsmpv-sys` 0.1.1 (**ISC**, clean-room bindings from mpv's ISC client headers, links libmpv via pkg-config or `MPV_LIBRARY_DIR`), `parking_lot`, `thiserror`, `tracing`, `libc` |
| Repo | https://github.com/ophymx/mpv-engine — single author, last commit 2026-09-06 (≈3 months quiet at time of writing), CI compile-checks export/wgpu on all three OSes |
| Downloads | 926 total; 0 reverse dependencies |
| MSRV | 1.85 (1.87 with `wgpu`) |
| Toolkit | none by design ("no toolkit deps (gtk, iced, winit)") |
| iced version it targets | **none** (core). The unpublished iced adapter is not available; its README's "iced-side upstream watch (wgpu-30 bump via cryoglyph …)" suggests it tracks iced's git master, not 0.14 — inference, not verified |
| wgpu version (`wgpu` feature) | **30** (`wgpu`/`wgpu-hal` 30, `ash` 0.38, `objc2-metal`, `windows` 0.62) |
| Features | `export` (no new Rust deps; links EGL+GBM on Linux, OpenGL/IOSurface/CoreFoundation on macOS, opengl32/d3d11/dxgi on Windows), `wgpu` (implies `export`) |
| Maturity | Young (4 releases in 3 days) but carefully engineered: documented threading contracts, drop-order invariants, headless test suite against real libmpv (`vo=null`), byte-for-byte readback tests of the export path, a real-window lifecycle/leak harness. Treat as "pin exactly and vendor-review", per PLAN §10 |

### GPU export paths per OS (what `export` does)

| OS | mpv renders into | Handle to us | Import into wgpu 27 (spike port) | Copies |
|---|---|---|---|---|
| Linux | surfaceless EGL on a DRM render node, GBM bo, linear, `AR24`/`XR24` | DMA-BUF fd + stride | `ash`: `VkImage` with `VK_EXT_image_drm_format_modifier` (LINEAR) + `VkImportMemoryFdInfoKHR`, wrapped by `wgpu_hal::vulkan::Device::texture_from_raw` | zero-copy (0.2.1 adds zero-copy VA-API on this backend) |
| Windows | WGL on an invisible window + `WGL_NV_DX_interop2` into a D3D11 texture | shared NT handle (BGRA8, no keyed mutex) | `ID3D12Device::OpenSharedHandle` → `wgpu_hal::dx12::Device::texture_from_raw` | one GPU-local `CopyResource` inside mpv-engine per frame |
| macOS | CGL into an IOSurface | `IOSurfaceRef` | `newTextureWithDescriptor:iosurface:plane:` → `wgpu_hal::metal::Device::texture_from_raw` | zero-copy |

Requirements this puts on iced's wgpu device:

- **Linux:** wgpu must be on **Vulkan** and the driver must expose `VK_KHR_external_memory_fd`,
  `VK_EXT_external_memory_dma_buf`, `VK_EXT_image_drm_format_modifier`. wgpu-hal 27 enables
  these **whenever the driver offers them** (adapter.rs, "Optional `VK_EXT_external_memory_dma`"),
  so iced 0.14 requesting `Features::empty()` is not a blocker. (In wgpu 30 the consumer must
  opt in with `Features::VULKAN_EXTERNAL_MEMORY_DMA_BUF`; iced 0.14 hard-codes empty features,
  so even a wgpu-30 iced would need a change there.) Also needs a readable `/dev/dri/renderD*`.
- **Windows:** wgpu must be on **DX12** (wgpu may pick Vulkan on Windows; the spike sets
  `WGPU_BACKEND=dx12` when unset), on the **same adapter** as mpv-engine's hidden WGL context
  (hybrid laptops: risk), and the GL driver must support `WGL_NV_DX_interop2` (NVIDIA/AMD yes;
  Intel: verify on the owner's machine).
- **macOS:** Metal; fine on Apple silicon and Intel.

### What we lose by not using the crate's own `into_wgpu_texture`

The crate moves the frame's pool buffer into wgpu's drop callback, so the buffer returns to
mpv only after the GPU finished with it. That field is private, so an outside importer can't
do it. The spike instead **keeps the last 2 imported frames alive** (pool size 4) — correct in
practice, but not a hard GPU-completion guarantee. Product options: upstream a public
"import-and-hold" hook, a `wgpu-27` feature, or a small fork (see ADR 0002).

## `libmpv2` / `libmpv2-sys` (planned fallback)

| Item | Finding |
|---|---|
| Latest | `libmpv2` 7.0.1 (2026-11-07), `libmpv2-sys` 4.0.1 (2025-12-29); ~145k downloads; repo https://github.com/kohsine/libmpv-rs |
| License | **LGPL-2.1** (GPL-3.0-or-later compatible) |
| Render API | **OpenGL only** (`RenderParamApiType::OpenGl`); no software render type wrapped |
| Consequence | To use it we would have to create and own a GL context per OS (EGL/WGL/CGL), render to an FBO, then share/copy into wgpu — i.e. rebuild `mpv-engine`'s `export` backend ourselves, or read back pixels via `glReadPixels` (a SW-class path). Not worth it while `mpv-engine` core works |

The original `libmpv`/`libmpv-sys` (ParadoxSpiral) are unmaintained since 2020.

Other crates seen and not chosen: `mpv-wgpu-player` 0.1.0 (56 downloads, "headless libmpv playback
into a caller-owned wgpu texture"; too new to evaluate), `iced_video_player` 0.6 (GStreamer, not
mpv), `hyprforge-video` (runtime-loaded libmpv into memory).

## Licences (all GPL-3.0-or-later compatible)

| Component | License |
|---|---|
| mpv-engine, rsmpv | MIT OR Apache-2.0 |
| rsmpv-sys | ISC |
| libmpv (distro, Homebrew, shinchiro builds) | GPLv2+ (full builds) — fine for a GPL-3.0-or-later app; we must ship notices + corresponding source offer for bundled builds |
| FFmpeg inside those builds | GPL when built `--enable-gpl` (shinchiro, Homebrew, distros); never ship a `--enable-nonfree` build |
| libmpv2 / libmpv2-sys (not used) | LGPL-2.1 |
| memory-stats (spike only) | MIT OR Apache-2.0 |
| metal 0.32, windows 0.58, ash 0.38 (already in iced's tree) | MIT OR Apache-2.0 |

## libmpv distribution (input for ADR 0002)

- **Linux:** system `libmpv-dev` to build (Ubuntu 24.04: mpv 0.37.0, FFmpeg 6.1.1); runtime
  package `libmpv2`. The export backend also links `libEGL` + `libgbm` (`libegl-dev`,
  `libgbm-dev`). AppImage/Flatpak bundle libmpv.
- **Windows:** shinchiro/mpv-winbuild-cmake `mpv-dev-x86_64-<date>-git-<hash>.7z` (contains
  `libmpv-2.dll` and headers; MSVC needs an import lib, generated in CI with `dumpbin` + `lib`).
  Release downloads are blocked from the cloud container, so the pin/checksum is done in CI
  (tag `20261204`, latest at the time; SHA256 recorded by the first CI run and also checked
  against GitHub's own asset digest). Old shinchiro releases get pruned → mirror the pinned 7z
  into our own release assets before Phase 2.
- **macOS:** Homebrew `mpv` to build; bundle dylibs into the `.app` with `dylibbundler`, rpaths
  `@executable_path/../libs/`, ad-hoc re-sign.
