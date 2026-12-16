# Spike C – grid: manual test (owner, ~10 min per machine)

Machines: Windows 11 laptop, Ubuntu (GNOME Wayland; X11 too if easy).

## Get the binaries

Artifacts from the latest `Spikes` workflow run: **`grid-spike-windows-latest`** /
**`grid-spike-ubuntu-latest`** (`grid`, `layout-bench`) and **`media-fixtures-images`**.
Or: `cd spikes/grid && cargo build --release --features gui`.

## 1. Look and feel (2 min)

```bash
./grid --thumbs-dir <a folder with your own JPEG/PNG/WebP photos>
./grid --mode square --thumbs-dir <same folder>
```

100,000 tiles; every 20th has a real thumbnail (5,000 total, cycled from the first 256 images in
the folder), the rest are grey placeholders. Scroll with the wheel / touchpad, including hard
flings. **Look for**: stutter, tearing, blank frames, thumbnails that never appear, wrong
colours, the window resizing smoothly (rows re-justify while you drag the window edge).

## 2. Measured autoscroll (prints JSON, closes by itself)

```bash
./grid --thumbs-dir <folder> --autoscroll --exit-after 1200 --json reports/grid-justified.json
./grid --thumbs-dir <folder> --mode square --autoscroll --exit-after 1200 --json reports/grid-square.json
./grid --thumbs-dir <folder> --autoscroll --speed 15000 --exit-after 1200 --json reports/grid-fling.json
```

Good result (PLAN §2 "steady at display refresh, no hitches > 2 frames"):
`frame_ms.p50` ≈ your refresh period (16.7 ms at 60 Hz, 6.9 ms at 144 Hz), `p99` < 2 × p50,
`hitches_over_2_frames` = 0 (a handful in the first second is start-up), `prepare_ms.p99` < 2 ms.

Windows PowerShell: same commands with `.\grid.exe`. Startup time to first frame:

```powershell
scripts\perf\run.ps1 -N 10 -Json reports\grid-startup.json -- .\grid.exe --exit-after 1
```

```bash
scripts/perf/run.sh -n 10 -j reports/grid-startup.json -- ./grid --exit-after 1
```

## 3. Layout math (headless, 10 s)

```bash
./layout-bench --json reports/layout.json
```

## Report back

`reports/*.json`, CPU/GPU, refresh rate, scaling (100 % / 150 %), Wayland or X11.
