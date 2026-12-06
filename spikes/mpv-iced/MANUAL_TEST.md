# Manual test — Spike A video (`mpv-iced`), for the owner

Time needed: about 20 minutes per OS. CI cannot do this part: the runners have no real GPU, so
CI only proves the build, libmpv loading/decoding and the packaging.

## 0. What you need

- Two test files, ideally real footage (test patterns hide stutter):
  - a **4K HEVC (H.265) 10-bit** file, 60 s or longer;
  - a **4K AV1** file, 60 s or longer.
  Your own files are best. Otherwise the Jellyfin test set has both
  (https://repo.jellyfin.org/test-videos/ — e.g. the 4K HEVC 10-bit and 4K AV1 "Test Jellyfin"
  clips).
- The CI build: GitHub → Actions → **Spikes** → latest green run on the spike branch →
  Artifacts:
  - Windows: `mpv-iced-spike-windows-latest` (contains `mpv-iced-spike-windows-x64.zip`)
  - Ubuntu: `mpv-iced-spike-ubuntu-latest` (contains `mpv-iced-spike-linux-x64.tar.gz`, and an
    `.AppImage` if that step succeeded)

Each run below writes a JSON report next to where you run it. Keep them; you will paste numbers
from them.

## 1. Windows 11

1. Unzip `mpv-iced-spike-windows-x64.zip` (keep `mpv-iced-spike.exe` and `libmpv-2.dll` together).
2. Open PowerShell in that folder. Open **Task Manager → Performance → GPU** in a second window
   (set one graph to **Video Decode**), and the **Details** tab for CPU / memory.
3. GPU path, HEVC:
   ```powershell
   .\mpv-iced-spike.exe --json win-gpu-hevc.json D:\path\to\4k-hevc.mkv
   ```
   Watch for about 60 s, then close the window (the report is written on close).
4. Same with AV1: `--json win-gpu-av1.json D:\path\to\4k-av1.mkv`.
5. SW fallback for comparison: add `--sw`, e.g. `--sw --json win-sw-hevc.json …hevc.mkv`.
6. If the window is black or the report says `"render_path": "sw-readback"` without `--sw`,
   copy the `render_path_note` line; also try once with `$env:WGPU_BACKEND="vulkan"` set
   (expected: SW fallback, because the import needs DX12) to confirm the fallback is clean.

## 2. Ubuntu — X11 and Wayland

1. The binary is built on Ubuntu 24.04 (needs glibc 2.39 and `libmpv.so.2`); on 22.04 use the
   AppImage or build from source (README). `sudo apt install libmpv2` (runtime library), then
   `tar xzf mpv-iced-spike-linux-x64.tar.gz`.
2. Check GPU access: `ls -l /dev/dri/renderD*` and `groups` (you should be in `render` or
   `video`). Check the session: `echo $XDG_SESSION_TYPE`.
3. In a terminal: `nvtop` (NVIDIA/AMD/Intel) or `intel_gpu_top`, and `top` for CPU.
4. Run, ~60 s each, close the window:
   ```sh
   ./mpv-iced-spike --json ubu-$XDG_SESSION_TYPE-gpu-hevc.json ~/Videos/4k-hevc.mkv
   ./mpv-iced-spike --json ubu-$XDG_SESSION_TYPE-gpu-av1.json  ~/Videos/4k-av1.mkv
   ./mpv-iced-spike --sw --json ubu-$XDG_SESSION_TYPE-sw-hevc.json ~/Videos/4k-hevc.mkv
   ```
5. Log out, pick the other session on the login screen (gear icon: "Ubuntu" = Wayland,
   "Ubuntu on Xorg" = X11), and repeat step 4.
6. Optional: if the AppImage exists, run it once the same way (`chmod +x` first) — it should not
   need `libmpv2` installed.

## 3. What to look at (both OSes)

- **Controls over video:** the dark rounded card at the bottom is drawn on top of the moving
  video, its text is readable, and it does not flicker.
- **Controls work:** Pause/Play, drag the seek bar (video jumps there after release), Mute.
- **Smoothness:** pans and scrolling credits move evenly; no stutter, tearing, black frames,
  green/garbled frames, or frames from the past appearing.
- **Resize:** drag the window edge and maximise/restore — the picture stays sharp and
  letterboxed, no stretching, no crash.
- **Load:** CPU should stay low on the GPU path (hardware decode); Task Manager's
  "Video Decode" / nvtop's DEC should be busy.

## 4. Report back

Paste one row per run into the table in `RESULTS.md` (section "Owner runs"), or into the PR
comment, and attach the JSON files. The JSON fields are: `render_path`, `wgpu_backend`,
`mpv.hwdec_current`, `time_to_first_frame_ms`, `process_start_to_first_window_frame_ms`,
`mpv.frame_drop_count` / `decoder_frame_drop_count` / `vo_delayed_frame_count`,
`rss_idle_mib`, `rss_playback_avg_mib`.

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
