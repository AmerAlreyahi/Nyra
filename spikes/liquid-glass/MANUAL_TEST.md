# Manual test — Liquid Glass spike (`liquid-glass`), for the owner

Time needed: about 15 minutes per machine. CI cannot do this part: its runners have no real GPU,
so the CI numbers are software-rasterizer numbers. What we need from your machines: **does it look
right, is it smooth, and what does it cost on a real GPU.**

## 0. What you need

- The CI build: GitHub → Actions → **Spikes** → latest green run on the spike branch → Artifacts:
  - Windows 11: `liquid-glass-windows-latest` (contains `glass-demo.exe`, `glass-render.exe`)
  - Ubuntu: `liquid-glass-ubuntu-latest` (contains `glass-demo`, `glass-render`; built on Ubuntu
    24.04). After unzipping: `chmod +x glass-demo glass-render`.
  - Or build it yourself: `cd spikes/liquid-glass && cargo build --release` (binaries in
    `target/release/`).
- Nothing else. No media files: the backdrops are generated on the GPU.

Write down your GPU (Windows: Task Manager → Performance → GPU; Ubuntu: `lspci | grep -i vga`) and
the display resolution / scale (e.g. 2560×1600 at 150 %).

## 1. Look at it (both OSes)

Run `glass-demo` (Windows: double-click `glass-demo.exe` or run it from PowerShell; Ubuntu:
`./glass-demo`). A 1440 × 900 window opens: a snowy landscape, the viewer toolbar at the bottom,
a round play button and the Info panel on the right.

- Press **G** (or the top-left button) to switch **Glass ↔ Flat** (today's design). Do it several
  times on each backdrop.
- Press **B** to cycle the backdrop: alpine (bright snow), night (dark city), video (moving beach),
  gradient (moving colours).
- Maximise the window and drag it between monitors if you have a HiDPI one (the chrome scales
  with the window).

What to judge — please answer each with a short sentence:

1. **Does the glass look like glass?** Look at the toolbar's top and bottom edges and the
   panel's rounded corners: the fence posts / lights behind them should visibly *bend* near the
   rim, while the middle is a calm frosted blur. Is it pleasant, or distracting?
2. **Can you read everything?** White labels on the toolbar over the bright snow (alpine) and on
   the panel over the bright sky (video). Compare with Flat.
3. **Over moving video** (video / gradient backdrop): is the glass calm, or does the refraction
   shimmer in a way that pulls your eye away from the video?
4. Glass or Flat — which would you want in the Viewer and the Player? As default, or as an
   option?

## 2. Measure it

### Windowed frame times

```powershell
# Windows (PowerShell, in the folder with the .exe)
.\glass-demo.exe --measure 8                       > win-demo-video.txt
.\glass-demo.exe --backdrop photo --measure 8      > win-demo-photo.txt
```

```sh
# Ubuntu (run once in each session type: "Ubuntu" = Wayland, "Ubuntu on Xorg" = X11)
./glass-demo --measure 8                  > ubu-$XDG_SESSION_TYPE-demo-video.txt
./glass-demo --backdrop photo --measure 8 > ubu-$XDG_SESSION_TYPE-demo-photo.txt
```

Each run shows 8 s with glass, then 8 s flat, prints frame-time stats for both and closes. Do
not touch the window while it runs. On a real GPU with v-sync both lines should say about 60 fps
(or your monitor's rate); what matters is **whether glass drops frames** (p95 / p99 / max higher
than flat).

To see the GPU cost without the v-sync cap, run once more with the present mode unlocked:

```powershell
$env:ICED_PRESENT_MODE="immediate"; .\glass-demo.exe --measure 8 > win-demo-video-uncapped.txt
```
```sh
ICED_PRESENT_MODE=immediate ./glass-demo --measure 8 > ubu-$XDG_SESSION_TYPE-demo-video-uncapped.txt
```

### Headless costs (exact per-pass numbers on your GPU)

```powershell
.\glass-render.exe --out win-results --scales 1,2 --measure --iters 60
```
```sh
./glass-render --out ubu-results --scales 1,2 --measure --iters 60
```

This writes the same PNGs as the spike's `results/` folder (rendered by your GPU this time) plus
`report.txt`. The first line printed names the adapter: check it is your real GPU, not
"llvmpipe" / "Microsoft Basic Render Driver". On a laptop with two GPUs, run it once on battery
and once plugged in.

Optional (Windows laptops): watch Task Manager → Performance → GPU while `glass-demo` shows the
gradient backdrop, Glass vs Flat; note the GPU % for each.

## 3. What to send back

- The `.txt` files from step 2 and `report.txt` from each results folder.
- Your answers to the four questions in step 1.
- GPU model, display resolution and scale, and Windows/Ubuntu version (+ X11/Wayland).
- Anything that looked wrong: black or flickering glass, wrong colours (too bright or washed out:
  would point at an sRGB mismatch), the window failing to open (copy the terminal output).
