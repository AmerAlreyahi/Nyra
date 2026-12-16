# Spike B – images: manual test (owner, ~20 min per machine)

Machines: Windows 11 laptop, Ubuntu (GNOME Wayland). Please paste the printed JSON/tables back
into the PR (or attach the `reports/` folder).

## Get the binaries

From the latest `Spikes` workflow run on the branch: artifacts **`images-spike-windows-latest`**
or **`images-spike-ubuntu-latest`** (contain `imgbench` and `tiles`), and
**`media-fixtures-images`** (synthetic test images + one CC0 Canon CR3).

Ubuntu needs: `sudo apt install libheif1 libheif-plugin-libde265 libheif-plugin-dav1d libdav1d7`
(the CI binary links them dynamically). Windows: the CI binary has no HEIC unless the vcpkg step
went green (see the job summary).

Or build from source:

```bash
cd spikes/images
cargo build --release --features raw,turbo,viewer            # + heif,avif-native on Linux/macOS
```

## 1. Decode bench on your own photos (most important)

Make a folder with ~20 real files: camera JPEGs (24 MP if you have them), phone photos (iPhone
HEIC, Android JPEG), a few PNG screenshots, WebP, one RAW from your camera, one AVIF/JXL if you
have any. Then:

```bash
./imgbench run <that folder> --iters 5 --json reports/imgbench-mine.json
./imgbench run <fixtures>/images --iters 5 --json reports/imgbench-fixtures.json
```

Expected: one line per (decoder, file). **Check**: `preview-*` lines for your large JPEGs —
is `preview-turbo-dct` ≤ 150 ms? Does `preview-exif-thumb` find a thumbnail? Any `ERROR` lines?

## 2. Open time, whole process (perf harness)

Linux:

```bash
scripts/perf/run.sh -n 20 -l "ubuntu laptop" -j reports/open-24mp.json -- \
  ./imgbench one preview-turbo-dct <fixtures>/images/photo-24mp.jpg --iters 1
```

Windows (PowerShell, from the repo root):

```powershell
scripts\perf\run.ps1 -N 20 -Label "win11 laptop" -Json reports\open-24mp.json -- `
  .\imgbench.exe one preview-turbo-dct <fixtures>\images\photo-24mp.jpg --iters 1
```

Repeat with `zune-jpeg` and `turbojpeg` instead of `preview-turbo-dct`. Budget: open → visible
≤ 150 ms (PLAN §2).

## 3. Tiled viewer (GPU)

```bash
./tiles <fixtures>/images/photo-24mp.jpg          # 24 MP
./tiles <a 50–100 MP image if you have one>       # or regenerate: scripts/fixtures.sh --huge
```

- Wheel = zoom around the cursor, drag = pan, `F` = fit, `1` = 100 %.
- **Look for**: no holes/black squares while zooming (the coarse level must always show), tiles
  sharpening within a few frames, no stutter while dragging at 100–400 %, correct colours (not
  washed out = sRGB handled), no seams between tiles at 100 %.
- Then the automatic run (prints JSON, window closes by itself):

```bash
./tiles <fixtures>/images/photo-24mp.jpg --autopan --exit-after 600 --json reports/tiles-24mp.json
./tiles <fixtures>/images/huge-96mp.jpg --tile 1024 --autopan --exit-after 600 --json reports/tiles-96mp.json
```

Good result: `frame_ms.p99` ≤ 2 × `p50`, `hitches_over_2_frames` ≈ 0, `prepare_ms.p99` < 4 ms.
Also note the window title bar → Task Manager / `top` RSS while idle at fit.

## Report back

`reports/*.json`, your CPU/GPU model, display refresh rate, and anything that looked wrong.
