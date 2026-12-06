# Spike C – grid: results

Status: **in progress** — layout math measured in the cloud container; GPU grid compiles and
runs here only on a software rasteriser; real scroll smoothness pending CI artifacts + owner.

Legend: ✅ measured/verified · ⏳ pending CI · 👤 pending owner · ❌ failed

## Summary

| Question | Status | Evidence |
|---|---|---|
| Layout math for 100k items fits easily in a frame | ✅ justified 0.25–0.58 ms, square 0.11–0.15 ms, query 59–79 ns | table below, `results/layout-cloud-2026-12-06.json` |
| Live re-justify during a window resize | ✅ 0.42–0.53 ms per relayout | resize sweep |
| One draw call for the whole grid (shader widget + texture-array atlas) | ✅ compiles, clippy clean (iced 0.14, wgpu 27) | `src/bin/grid.rs` |
| Thumbnail streaming with cancellation + upload budget + LRU | ✅ implemented · ✅ runs under Xvfb/lavapipe (plumbing) | "Window run" below |
| Steady at display refresh, no hitch > 2 frames, 100k items | 👤 / ⏳ | needs a real GPU + vsync: `MANUAL_TEST.md` |

## Layout math (headless, `layout-bench`)

Cloud container, CPU only (4 vCPU Xeon 2.1 GHz, shared, load ≈ 4), release build. 100,000 items
with a realistic aspect mix (phone 3:4/9:16, camera 3:2, 16:9, square, 21:9, 32:9), gap 4 px,
justified target row height 220 px, square cell ≥ 180 px.

| Benchmark | Width | Result (min / median) | Rows | Height |
|---|---|---|---|---|
| Justified layout, 100k | 1280 | 0.38 / 0.50 ms | 18,652 | 3.74 M px |
| | 1920 | 0.33 / 0.40 ms | 12,898 | 2.67 M px |
| | 2560 | 0.32 / 0.44 ms | 9,885 | 2.09 M px |
| | 3440 | 0.26 / 0.30 ms | 7,474 | 1.60 M px |
| | 3840 | 0.25 / 0.33 ms | 6,722 | 1.45 M px |
| Square layout, 100k | 1280–3840 | 0.11–0.14 / 0.12–0.15 ms | 5,000–16,667 | |
| Relayout per frame while dragging the window edge (120 widths) | 1600→2552 | justified 0.42 ms, square 0.13 ms | | |
| Visible-range query (1440 px viewport, random offsets, 10⁶ queries) | 2560 | justified 59 ns, square 79 ns | | ≈ 79 / 108 items visible |
| Justified layout, **1M** items | 1280–3840 | 3.2–5.3 ms | up to 186,607 | 37 M px |

Storage: 16 B per item (`Rect`), 1.5 MB at 100k. Two unit tests check that justified rows fill
the width and that the visible-range query matches brute force.

Takeaways: layout is not a performance concern at 100k — recompute it synchronously on resize,
no incremental layout or estimation needed. At 1M items the f32 coordinates (ulp 4 px at 37 M
px) need f64 or per-section offsets.

## GPU grid (`grid`)

Design and rationale: `docs/research/grid-virtualisation.md`. One `shader` widget; per frame
`prepare` does: visible range (binary search) → upload ≤ 32 finished thumbnails into a
`texture_2d_array` atlas (4096² layers, 256 px cells, 1024 cells) → request missing thumbnails
for visible ± one screen (workers skip requests that left that range = cancellation) → write one
instance buffer → `draw` = one instanced draw call.

### Window run here (plumbing only: Xvfb + Mesa lavapipe = Vulkan on the CPU)

1600×1000 window, release build, `--thumbs-dir tests/fixtures/media/images` (17 JPEG/PNG/WebP
sources cycled into 5,000 thumbnails), statistics over N frames after 30 warm-up frames.
Raw JSON: `results/grid-xvfb-lavapipe-*.json`.

| Run | Frames | Frame interval p50 / p95 / p99 / max ms | Hitches > 2×p50 | CPU `prepare` p50 / p99 ms | Uploads / evictions / cancelled |
|---|---|---|---|---|---|
| justified, 4,000 px/s | 600 | 6.7 / 9.4 / 13.0 / 16.8 | 5 | 0.026 / 0.29 | 35 / 0 / 0 |
| square, 4,000 px/s | 600 | 9.7 / 18.2 / 23.0 / 28.5 | 24 | 0.032 / 0.11 | 60 / 0 / 0 |
| justified, 30,000 px/s, 256-cell atlas | 600 | 5.9 / 8.0 / 11.0 / 14.1 | 4 | 0.037 / 0.30 | 194 / 0 / 0 |
| justified, 100,000 px/s, 256-cell atlas (stress) | 2000 | 5.9 / 8.5 / 10.6 / 17.8 | 9 | 0.075 / 0.58 | 2,024 / 1,768 / 0 |

- `prepare` (all CPU work per frame: range query, uploads, requests, instance buffer) stays
  **< 0.6 ms at p99** even while uploading and evicting every frame. That is the part we own;
  the rest of the frame interval here is lavapipe rasterising on the CPU.
- LRU eviction works (stress run: 1,768 evictions, nothing visible ever evicted).
- Cancellation never triggered: 3 decode workers kept up with 256 px JPEG thumbs even at
  100k px/s. It needs slower decodes (real disk cache, WebP, cold HDD) to matter.
- `PERF first_frame_ms` ≈ 2.2–2.5 s in these runs is **not** grid start-up: the spike decodes
  its 17 thumbnail sources (incl. 12 MP PNGs) before opening the window. With procedural
  thumbnails (`grid --exit-after 1`, perf harness, 5 runs): **first frame 166 / 204 / 211 ms**
  (min / median / max) after `main`, including the 100k layout. Peak RSS 410 MB there is
  lavapipe keeping the 256 MB atlas in system RAM plus Xvfb — not representative
  (`results/perf-grid-first-frame-xvfb.json`).

These numbers prove the pipeline works end to end (atlas uploads, eviction, cancellation, JSON
report). They say nothing about smoothness on a GPU: lavapipe rasterises on the same 4 shared
vCPUs, there is no vsync, and the frame interval is CPU-bound.

## What is pending

- ⏳ CI (`grid · <os>` jobs in `.github/workflows/spikes.yml`): release builds for
  Windows/macOS/Linux as artifacts, layout bench JSON per OS, best-effort windowed autoscroll.
- 👤 Owner (`MANUAL_TEST.md`): `--autoscroll --exit-after 1200` on Windows 11 and Ubuntu
  (Wayland) with real GPUs; startup to first frame via the perf harness.
