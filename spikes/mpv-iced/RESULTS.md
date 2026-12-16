# Spike A – video: results

Status: **in progress** — verified in the cloud container; CI and owner runs pending.

Legend: ✅ verified · ⏳ pending CI · 👤 pending owner · ❌ failed

## Summary

| Question | Status | Evidence |
|---|---|---|
| Does `mpv-engine` give us an iced 0.14 adapter + wgpu export? | ❌ not as planned | Core only; iced adapter unpublished; its `wgpu` feature is wgpu 30 vs iced 0.14's wgpu 27 (`docs/research/mpv-embedding.md`) |
| Can we use `mpv-engine` anyway? | ✅ (compiles + runs SW path) | `export` feature has no wgpu dep; import ported to wgpu-hal 27 in `src/gpu_import.rs` |
| Spike compiles on Linux | ✅ | `cargo build` / `--release`, `cargo clippy --all-targets -- -D warnings` clean, `cargo fmt --check` clean (rustc 1.97, Ubuntu 24.04, libmpv 0.37.0) |
| Compiles for Windows / macOS | ✅ type-check only | `cargo clippy --target x86_64-pc-windows-msvc` and `--target aarch64-apple-darwin -- -D warnings` clean (no linking) · ⏳ real build in CI |
| libmpv loads, decodes and renders without a GPU (headless) | ✅ Linux · ⏳ Win/macOS | table below |
| iced window + video + control card runs end to end | ✅ Linux under Xvfb + lavapipe (SW path) · ⏳ CI · 👤 real GPUs | table below |
| GPU export path (zero-copy into wgpu) works | 👤 | Cannot run here (no `/dev/dri`); falls back to SW automatically with a clear reason |
| 4K HEVC / AV1 smooth with hwdec, controls over video | 👤 | `MANUAL_TEST.md` |
| Packaging smoke: Windows zip, AppImage, macOS `.app` play a video | ⏳ | `.github/workflows/spikes.yml` |

## Cloud container (2026-12-06) — no GPU, 4 vCPU, Ubuntu 24.04, mpv 0.37.0, FFmpeg 6.1.1

Clips generated with ffmpeg `testsrc2` (same commands as CI). Release build.

### `--headless --exit-after 5` (SW render API into memory, capped at 1080p)

| Clip | TTFF ms | frames rendered | dropped (frame / decoder / vo-delayed) | hwdec | RSS idle → playback max MiB | CPU s |
|---|---|---|---|---|---|---|
| H.264 1080p30, 5 s | 323 | 142 | 1 / 0 / 0 | no | 47 → 137 | 2.1 |
| HEVC 1080p30, 5 s | 298 | 143 | 1 / 0 / 0 | no | 47 → 144 | 2.6 |
| AV1 1080p30, 3 s (dav1d) | 298 | 90 | 1 / 0 / 0 | no | 47 → 136 | 1.4 |
| HEVC 10-bit 2160p30, 3 s (rendered at 1080p) | 536 | 89 | 1 / 0 / 0 | no | 47 → 449 | 5.2 |

`--headless --null-vo` (decode only, HEVC 1080p): file loaded → playback start 85 ms, no drops.

### Window, Xvfb + Mesa lavapipe (software Vulkan), 1280×720 window, `--exit-after 5`

Default run tries the GPU path first; it falls back because there is no DRM render node
(`render_path_note`: "no DRM render node under /dev/dri …; fell back to SW").

| Clip | Mode | render_path | wgpu | first window frame ms | TTFF ms | frames presented | drops | RSS idle / playback max MiB |
|---|---|---|---|---|---|---|---|---|
| H.264 1080p | default (fell back) | sw-readback | vulkan | 188 | 435 | 135 | 0 / 0 / 0 | 175 / 268 |
| H.264 1080p | `--sw` | sw-readback | vulkan | 185 | 310 | 134 | 0 / 0 / 0 | 195 / 297 |
| HEVC 1080p | default (fell back) | sw-readback | vulkan | 105 | 151 | 144 | 0 / 0 / 0 | 175 / 273 |
| HEVC 1080p | `--sw` | sw-readback | vulkan | 136 | 199 | 143 | 0 / 0 / 0 | 195 / 303 |
| HEVC 10-bit 2160p, 3 s | default (fell back) | sw-readback | vulkan | 155 | 258 | 58 | 15 / – / 0 | 175 / 576 |
| HEVC 10-bit 2160p, 3 s | `--sw` | sw-readback | vulkan | 271 | 510 | 36 | 39 / – / 0 | 197 / 626 |

Reading these numbers honestly:

- They prove the **plumbing** (iced wgpu window, shader widget, control card layer, mpv events,
  seek/pause/mute wiring, fallback logic, report). They say **nothing** about GPU-path
  performance: decode is software (`hwdec: no`), Vulkan is lavapipe (CPU), 4 shared vCPUs.
- Idle RSS (~175–195 MiB) is inflated by lavapipe's software rasteriser; the PLAN §2 budget
  (≤ 80 MB idle) must be measured on real drivers (owner runs). Headless idle (no window,
  mpv core only) is 47 MiB.
- 4K HEVC 10-bit with software decode drops frames here — expected without hwdec on 4 vCPUs.
- TTFF here is "load command → first frame after `file-loaded` reaches the renderer" and
  includes software decode; the ≤ 400 ms budget is for hardware decode on a real machine.

## CI (⏳ fill in from the first green **Spikes** run)

| OS | builds | headless smoke (4 clips) | windowed smoke | package | package smoke | libmpv |
|---|---|---|---|---|---|---|
| windows-latest | ⏳ | ⏳ | ⏳ (WARP, expect SW) | zip ⏳ | ⏳ | shinchiro `20261204`, SHA256 ⏳ (pin it in `spikes.yml`) |
| ubuntu-latest | ⏳ | ⏳ | ⏳ (Xvfb + lavapipe) | tar.gz ⏳, AppImage ⏳ | ⏳ | apt libmpv-dev |
| macos-latest | ⏳ | ⏳ | ⏳ (paravirtual GPU; export may work) | .app ⏳ | ⏳ | Homebrew mpv |

## Owner runs (👤 paste from `MANUAL_TEST.md`)

| OS / session | GPU + driver | file (codec, res, fps) | render_path | wgpu_backend | hwdec | TTFF ms | first window ms | drops frame / decoder / vo-delayed | RSS idle / playback MiB | CPU % | GPU % / decode % | controls over video OK? | smooth? | notes |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Win 11 | | 4K HEVC 10-bit | | | | | | | | | | | | |
| Win 11 | | 4K AV1 | | | | | | | | | | | | |
| Win 11 `--sw` | | 4K HEVC 10-bit | sw-readback | | | | | | | | | | | |
| Ubuntu X11 | | 4K HEVC 10-bit | | | | | | | | | | | | |
| Ubuntu X11 | | 4K AV1 | | | | | | | | | | | | |
| Ubuntu Wayland | | 4K HEVC 10-bit | | | | | | | | | | | | |
| Ubuntu Wayland | | 4K AV1 | | | | | | | | | | | | |
| Ubuntu `--sw` | | 4K HEVC 10-bit | sw-readback | | | | | | | | | | | |

## Exit gate (PLAN §8 Phase 0) for video

"Video plays with GPU path + floating controls on Windows and Linux (macOS may use the fallback
path)." → open until the owner rows above show `render_path: gpu-export` with controls over
video on Windows and Ubuntu (X11 + Wayland).
