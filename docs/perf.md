# Performance: budgets and measurements

Budgets come from PLAN.md §2 (starting targets; change them only with measured evidence and a
note here). Measurements are appended, never edited away. Every row says **where** it was
measured: the cloud container has no GPU and shared CPUs, so its numbers are for CPU-side work
and trends only — budgets are judged on the owner's machines (Windows 11, Ubuntu).

## Budgets (PLAN.md §2)

| Metric | Target (tier 1, mid-range laptop, SSD) | How we measure |
|---|---|---|
| Cold start → first painted window | ≤ 300 ms | `scripts/perf/run.{sh,ps1}` on the app with an exit-after-first-frame flag; `PERF first_frame_ms` |
| Open a 24 MP JPEG → visible | ≤ 150 ms (preview first, full-res after) | `imgbench one <path> photo-24mp.jpg` via the harness; later the app's `PERF open_ms` |
| Next/previous image (neighbours preloaded) | ≤ 16 ms perceived | app instrumentation (Phase 1) |
| Video: open → first frame | ≤ 400 ms (local file, hardware decode) | `spikes/mpv-iced` TTFF (Spike A) |
| Library grid scroll, 100k items | steady at display refresh, no hitches > 2 frames | `grid --autoscroll --exit-after N --json` (Spike C) |
| Search/filter on 100k items | ≤ 50 ms to first results | Phase 3 query bench |
| Idle RAM, viewer only | ≤ 80 MB | `run.sh -i 5` / `run.ps1 -IdleSeconds 5` (RSS after 5 s idle) |
| Idle CPU | ~0 % | OS tools on the owner's machines |
| Indexing throughput (metadata only) | ≥ 2,000 files/s on SSD | Phase 3 indexer bench |
| Binary size (without libmpv) | track per release; flag any +2 MB jump | CI artifact sizes |

## Harness

`scripts/perf/run.sh` (Linux/macOS) and `scripts/perf/run.ps1` (Windows) run a binary N times
(after warm-up runs) and print min / median / p95 / max of:

- `wall_ms` — process start → exit;
- `rss_mb` — peak RSS / working set (`/usr/bin/time` on Linux/macOS, sampled
  `PeakWorkingSet64` on Windows);
- `idle_rss_mb` — with `-i S` / `-IdleSeconds S`: RSS after S seconds, then the process is
  stopped (idle-RAM budget);
- any `PERF <key>=<number>` line the binary prints on stdout (in-process timings such as
  `first_frame_ms`, `open_ms`, `decode_ms`). The spikes print these; the app will too.

```bash
scripts/perf/run.sh -n 20 -l "<machine, build>" -j out.json -- <binary> [args]
```

```powershell
scripts\perf\run.ps1 -N 20 -Label "<machine, build>" -Json out.json -- <binary> [args]
```

`-j/-Json` writes a JSON summary (date, OS, arch, label, command, metrics) for this file's table.

## Measured

Columns: date · machine · build · metric · number · notes. "Cloud" = **cloud container, CPU
only**: 4 vCPU Intel Xeon @ 2.1 GHz shared with other agents' builds (load average 4–7), 15 GB
RAM, Ubuntu 24.04, no GPU, page cache warm. Not representative of a laptop; the owner's runs
replace these for budget decisions.

| Date | Machine | Build | Metric | Number | Notes |
|---|---|---|---|---|---|
| 2026-12-06 | Cloud container, CPU only | spike-images release | 24 MP JPEG (9.6 MB, heavy grain) → EXIF thumbnail visible (160×107) | 6.3 ms in-process; 18.5 ms process wall (median of 10) | ✅ ≤ 150 ms, but only a placeholder-quality preview |
| 2026-12-06 | Cloud container, CPU only | spike-images release | 24 MP JPEG → screen preview 2160×1440 (libjpeg-turbo DCT 1/2 + resize) | 170 ms min / 173 median in-process; 225 ms process wall median, 69 MB peak RSS | ⚠️ 13 % over budget here; estimate ~90–110 ms on a laptop (unmeasured) |
| 2026-12-06 | Cloud container, CPU only | spike-images release | 24 MP JPEG full decode to RGBA (libjpeg-turbo / zune-jpeg / image) | 202 / 211 / 290 ms (min of 7); 108 / 109 / 188 MB peak RSS | full-res stage, after the preview |
| 2026-12-06 | Cloud container, CPU only | spike-images release | 12 MP JPEG (0.6 MB, light grain) full decode, libjpeg-turbo / zune-jpeg | 42 / 49 ms | entropy matters: ~4× faster per pixel than the grainy 24 MP |
| 2026-12-06 | Cloud container, CPU only | spike-images release | CR3 24 MP → embedded preview decoded (rawler) | 145 ms min | full RAW develop 2.0 s, 0.8 GB |
| 2026-12-06 | Cloud container, CPU only | spike-images release | 24 MP tile pyramid on CPU (512 px tiles, 5 levels, 129 tiles) | 198–233 ms | can mostly be avoided: upload level 0 straight from the decoded buffer |
| 2026-12-06 | Cloud container, CPU only | spike-grid release | Justified layout, 100k items, width 1280–3840 | 0.25–0.45 ms (min), 0.33–0.58 ms (median) | square layout 0.11–0.14 ms |
| 2026-12-06 | Cloud container, CPU only | spike-grid release | Relayout per frame during a window-resize drag, 100k justified | 0.42–0.53 ms | ≪ 16 ms frame budget |
| 2026-12-06 | Cloud container, CPU only | spike-grid release | Visible-range query, 100k items (1440 px viewport) | 59–79 ns | binary search over rows |
| 2026-12-06 | Cloud container, CPU only | spike-grid release | Justified layout, **1M** items | 3.2–5.3 ms | f32 y-coords lose precision at 37 M px: use f64 before 1M |

| 2026-12-06 | Cloud container, Xvfb + lavapipe (CPU Vulkan) | spike-grid release | Process start → first frame, 100k grid (procedural thumbs) | 166 / 204 / 211 ms (min / median / max, n=5) | plumbing only; includes 100k layout |
| 2026-12-06 | Cloud container, Xvfb + lavapipe (CPU Vulkan) | spike-images `tiles` release | Process start → first frame, 24 MP JPEG | 605 / 704 / 794 ms (n=5) | = decode + CPU pyramid + window; the viewer must show a preview first |
| 2026-12-06 | Cloud container, CPU only | spike-images release | Binary size, stripped: pure-Rust decode stack / + libjpeg-turbo / + rawler | 14.10 / +0.39 / +4.30 MB | rawler trips the +2 MB flag |
| 2026-12-06 | Cloud container, **Xvfb + lavapipe (CPU Vulkan)** | `lucidra` 0.0.0 release (app shell) | `main` → first frame (`--measure-startup`, wgpu on lavapipe) | 143.5 / **150.3** / 161.5 ms (min / median / max, n=7); process wall 182 ms median; peak RSS 144.7 MB | ✅ ≤ 300 ms here; lavapipe is a CPU Vulkan, not representative of a GPU |
| 2026-12-06 | Cloud container, Xvfb (CPU) | `lucidra` 0.0.0 release (app shell) | `main` → first frame, `--tiny-skia` | 28.4 / **32.3** / 37.1 ms (n=7); wall 45 ms; peak RSS 21.1 MB | the fallback renderer |
| 2026-12-06 | Cloud container, Xvfb + lavapipe | `lucidra` 0.0.0 release (app shell) | Idle RSS after 5 s (`run.sh -i 5`), wgpu / tiny-skia | **149.0** / **21.3** MB (median, n=5) | ⚠️ wgpu on lavapipe is over the 80 MB budget; must be measured with a real GPU driver (owner) before judging |
| 2026-12-06 | Cloud container, Xvfb | `lucidra` 0.0.0 release (app shell) | Idle CPU, 10 s after start | 0 ticks (wgpu and tiny-skia) | no timers or polling while idle |
| 2026-12-06 | Cloud container | `lucidra` 0.0.0 release (app shell) | Binary size, stripped (x86-64 Linux) | 15.48 MB (15,479,008 B) | first app build (iced wgpu + tiny-skia, bundled fonts); baseline for the +2 MB flag |

### Audio player (2026-12-06, `docs/specs/audio-player.md`, ADR 0010)

Cloud container, **Xvfb + lavapipe (CPU Vulkan)**, release builds of `b0d83f7` (before) and the
audio branch (after), same machine, interleaved runs. Three ways: before → after, change, ratio.

| Metric | Before | After | Change | Ratio | Notes |
|---|---|---|---|---|---|
| `main` → first frame (`--measure-startup`, n=20 ×2 runs) median | 174.3 / 176.2 ms | 167.1 / 173.6 ms | −3.0 % / −1.5 % | 0.96× / 0.99× | ✅ unchanged within noise: mpv is not created at start (AC-AUDIO-9) |
| Peak RSS of that run (median) | 148.4 / 148.2 MB | 149.3 / 149.3 MB | +0.9 / +1.1 MB (+0.6 %) | 1.01× | the larger binary |
| Idle RSS 15 s after start, the same `settings.toml` (3-track queue restored) | 153.2 MB | 156.9 MB | +3.7 MB (+2.4 %) | 1.02× | queue restored paused, tags read on a worker; **no mpv** |
| Idle CPU, 10 s, queue restored | 1 tick | 0 ticks | — | — | ✅ no timer, no polling |
| Threads at idle | 32 | 32 | 0 | 1.00× | no player thread until the first play |
| RSS: idle (no engine) → playing (after the first play) | 156.7 MB | 205.4 MB | **+48.7 MB (+31 %)** | 1.31× | libmpv + FFmpeg mapped and mpv's 7 threads; the engine is dropped after 10 min without playback (ADR 0010 §3; the drop itself not measured here) |
| CPU while playing, Now playing visible (4 Hz position) | — | 15.9 % of a core | — | — | ⚠️ almost all of it is the 4 redraws/s of the whole window on **lavapipe** (CPU rendering): |
| CPU while playing, position not wanted (Settings open) | — | 0.8 % of a core | — | — | = mpv decoding + `ao=null`; `--self-test-audio` (no UI) measures 1.5 % (0.15 s CPU per 10 s) |
| CPU while paused, 10 s | — | 0–1 tick (~0 %) | — | — | ✅ the event thread blocks in `mpv_wait_event(-1)`; no position events (AC-AUDIO-9, `tests/engine.rs`) |
| Binary size, stripped x86-64 Linux | 15,679,072 B | 17,538,040 B | +1,858,968 B (+11.9 %) | 1.12× | under the +2 MB flag; lofty, rfd, image (jpeg/png), the player |
| AppImage | 7.7 MB | 7.7 MB (system libmpv) / 101 MB (bundled Ubuntu libmpv) | — / +93 MB | — / 13× | why it does not bundle yet: ADR 0010 §8 |

Reading: the budgets the owner set hold here (start-up, idle CPU, no work while paused). The
playing-and-visible CPU is a GPU-renderer question: on a real GPU a redraw costs a fraction of a
millisecond of CPU; it must be measured on the owner's machines before judging. If it shows, the
next step is to redraw only the progress row (iced has no partial redraw today) or drop the
position rate to 1–2 Hz while the window is not focused.

### Audio player after the review (2026-12-06)

Same container (Xvfb + lavapipe), release builds of `95b1136` (reviewed) and `aa52e0f` (after the
fixes), interleaved, n = 2 runs of 10 s each (`measure2.sh`: queue of three tones restored, Space,
then Settings, then pause).

| Metric | Before | After | Change | Ratio | Notes |
|---|---|---|---|---|---|
| CPU playing, Now playing visible (ticks / 10 s) | 159 / 172 (median 165.5 = 16.6 % of a core) | 60 / 66 (median 63 = 6.3 %) | −62 % | 0.38× | position on the whole second (≈1/s) instead of 4 Hz; what is left is ≈1 lavapipe redraw a second (a CPU renderer) |
| CPU playing, position not wanted (Settings open) | 8 / 7 | 8 / 4 | — | — | mpv decoding + null output |
| CPU paused, 10 s | 0 / 0 | 0 / 1 tick | — | — | ✅ ~0 |
| CPU playing, window unfocused | (= visible) | = "not wanted" row | — | — | position events stop while the window has no focus |
| 10,000 queued files: UI-thread time applying their tags (313 batches, release) | 5.04 s, worst batch 23.2 ms | 2.8 ms, worst 31 µs | −99.94 % | 1/1,793 | batches matched by row (`ac_audio_9_ten_thousand_files_cost_the_ui_thread_little`) |
| 100 saves of that queue | 9.77 ms | 0.87 µs | −99.99 % | 1/11,230 | the saved list is rebuilt only when the list changed |
| Queue rows built per frame (10,000 queued) | 10,000 | ≈ 21 (a screenful + 8) | −99.8 % | 1/476 | kit `visible_rows` |
| Event-thread wake-ups in 1 s after `stop()` | spinning (`mpv_wait_event(0)` loop, ~40 % of a core per the breaker) | ≤ 3 | — | — | `ac_audio_9_after_stop_the_thread_blocks_and_the_idle_drop_comes` |
| Largest cover decoded | 8192² (8000² PNG: ~490 MB peak) | 4096², ≤ 96 MB, ≤ 24 MB encoded | — | — | `cover::MAX_*` |

### Waveform and format line (2026-12-06)

Cloud container, CPU only, release (`cargo run --release -p lucidra-media --example
waveform_time`; generated 4-minute pink noise, stereo). One worker thread per job.

| File | Time to the waveform | CPU | Peak RSS (whole process) |
|---|---|---|---|
| FLAC 16-bit 44.1 kHz (15.5 MB) | 263 ms | 0.16 s | 3.5 MB |
| FLAC 24-bit 96 kHz (45.8 MB) | 396 ms | 0.29 s | 3.9 MB |
| MP3 320 kb/s (9.6 MB) | 371 ms | 0.31 s | 3.8 MB |
| AAC 256 kb/s in M4A (6.7 MB) | 389 ms | 0.34 s | 4.2 MB |

Kept: 84 bytes per track, 8 tracks. Asked only while Now playing is on screen, for the current
and the next track; a track change cancels a job between packets. Nothing on the UI thread.

| Metric | Before (`3e4823e`) | After (`96666db`) | Change | Ratio |
|---|---|---|---|---|
| Binary size, stripped x86-64 Linux | 17,562,360 B | 19,254,616 B | +1,692,256 B (+9.6 %) | 1.10× |

Under the +2 MB flag; almost all of it is symphonia's decoders (FLAC, MP3, AAC, ALAC, Vorbis).

GPU-side numbers (frame times while scrolling/zooming, first frame of a real window, idle RAM
with a real driver) are **pending**: CI windowed runs use software rasterisers (lavapipe/WARP),
so they only prove the plumbing; the owner's runs (`spikes/*/MANUAL_TEST.md`) fill them in.

### Image viewer (2026-12-06, `docs/specs/image-viewer.md`, ADR 0011)

Cloud container, **CPU only** (4 vCPU Xeon 2.1 GHz shared with other agents' builds, load 1–8
during the runs), release builds: "before" = the audio-branch binary (`b125369`, no viewer),
"after" = branch `claude/image-viewer`. Decode times from `lucidra --self-test-image`
(in-process, page cache warm, 2560 × 1440 stage); windowed numbers under **Xvfb + lavapipe** (CPU
Vulkan: textures live in process RAM there, so RSS includes what a real GPU keeps in VRAM).
Fixtures: `scripts/fixtures.sh` (`photo-24mp.jpg`: 6000 × 4000, 9.6 MB, heavy grain, 160 px EXIF
thumbnail).

| Metric | Before | After | Change | Ratio | Notes |
|---|---|---|---|---|---|
| 24 MP JPEG: open → first pixels (EXIF preview, 160 × 107) | — (no viewer) | **5.2 / 6.3 ms** (min / median, n=10) | — | — | ✅ ≤ 150 ms: visible at once (soft) |
| 24 MP JPEG: open → sharp screen level (libjpeg-turbo DCT 3/8 → 2250 × 1500) | 170 / 173 ms (spike: DCT 1/2 + resize, other load) | **137.6 / 172.9 ms** (n=10, max 203) | −19 % / 0 % | 0.81× / 1.00× | ⚠️ the median is over 150 ms on this contended vCPU, as in the spike; the preview carries the budget; laptop estimate ~90–110 ms (unmeasured) |
| 24 MP JPEG: full level 6000 × 4000 (only when zoomed past the screen level) | 202 / 210 ms (spike) | 192.4 / 207.4 ms | −5 % / −1 % | 0.95× / 0.99× | decoded only on demand |
| 12 MP phone JPEG (0.6 MB): screen / full | — | 23.6 / 43.1 ms (min) | — | — | no EXIF thumbnail in this file |
| 96 MP JPEG: screen (DCT 1/4) / full (capped 7500 × 5000, DCT 5/8) | — | 511 / 785 ms (min, n=3); peak RSS 193 MB | — | — | > 64 MP: tiles later (ADR 0011 §6) |
| 24 MP PNG / 12 MP WebP / 24 MP JXL: screen level | — | 421 / 294 / 2242 ms (min, n=3) | — | — | whole decode then halving; JXL single-threaded (rare format) |
| Step to a preloaded neighbour: `update` + `view` (release, n=200) | — | **p50 0.022 ms, p95 0.031 ms**, max 4.1 ms (first) | — | — | ✅ ≤ 16 ms; the texture is already on the GPU (`image::allocate`), the frame draws one quad (GPU frame time: owner) |
| RSS, viewer open on 1 of 7 × 24 MP (5 screen levels decoded + uploaded), wgpu on lavapipe | 159.2 MB (library idle) | **272.7 MB** | +113.5 MB | 1.71× | 5 × 13.5 MB pixels held by the app + their textures (in RAM on lavapipe); a single image: 170.2 MB |
| Same, `--tiny-skia` | 25.0 MB (library idle) | 128.2 MB | +103 MB | 5.1× | pixels + tiny-skia's own copies |
| RSS before the fix in `30a6c4f` (full level decoded on every open) | — | 574.5 MB → 272.7 MB | −301.8 MB (−53 %) | 0.47× | the bug the measurement found |
| Idle CPU, 10 s, viewer open, pointer still (chrome hidden after 2 s) | 0–1 tick | 0–1 tick | — | — | ✅ no clock once the chrome is hidden; the pool sleeps on a condvar |
| Threads (wgpu) | 32 | 35 | +3 | — | the decode pool (available_parallelism − 1), started on the first open |
| `main` → first frame (`--measure-startup`, lavapipe, 2 × 7 runs, interleaved) median | 223.6 / 199.1 ms | 198.6 / 188.8 ms | within noise | ~0.9× | ✅ no viewer work at start without a file |
| Binary size, stripped x86-64 Linux | 17,539,576 B | 23,283,992 B | **+5,744,416 B (+32.8 %)** | 1.33× | ⚠️ over the +2 MB flag. Symbol estimate: JPEG XL (jxl-oxide + brotli) ~1.6 MB, SVG (usvg, rustybuzz, roxmltree, resvg) ~1.0 MB, `image` codecs (WebP, TIFF, GIF, QOI, …) ~0.8 MB, libjpeg-turbo ~0.4 MB, the viewer code; owner decision in STATUS |

Reading: the open budget holds through the embedded preview (5 ms); the sharp screen level lands
at 140–200 ms on this shared vCPU, exactly where the spike predicted, and needs the owner's laptop
numbers (`docs/manual-tests/viewer.md` step 6). Stepping is ~1000× under the frame budget on the
CPU side. Memory per preloaded 24 MP neighbour is ~13.5 MB of pixels plus its texture; a real GPU
keeps the texture in VRAM.

### Image viewer — review fixes (2026-12-06, `docs/reviews/2026-12-06-image-viewer.md`)

Same container (4 vCPU, load ≈ 2.5 during the runs), release build. "Before" = the breaker's
numbers on `5482b5f` (its driver / app harness); "after" = this branch. Decode rows:
`lucidra --self-test-image` (header → preview → screen for 2560 × 1440 → full), each run under
`prlimit --as=3 GB`, time and peak RSS from `/usr/bin/time`. App rows: Xvfb + lavapipe,
`prlimit --as=8 GB`, VmHWM after 8–25 s. Media: the breaker's generators (scratch, not committed).

| Input | Before | After | Change |
|---|---|---|---|
| `deep_4000.svg` beside a JPEG (app) | **abort** (decode thread stack overflow) | error card on the SVG, app alive, 184 MB | crash → card |
| `deep_30000.svg` (self-test, 8 MB main thread) | stack overflow | "too large" in 0.01 s, 6 MB | crash → error |
| `svg_devzero.svg` (`href=/dev/zero`) | 2.0–2.2 GB peak; OOM-killed uncapped | 0.02 s, 7 MB (the image is not drawn) | −99.7 % RSS |
| gzip `.svg`, 2 MB | 2.09 GB peak in 2.5 s | refused at once ("can't show .svgz") | — |
| `bomb_12k.jxl` (4.6 KB, 12000²) | 16.4 s to screen, 31 s total, 4.3 GB; abort when short | "too large" after the 2 ms header, 7.9 MB | −99.8 % RSS, 31 s → 0.002 s |
| `bigjxl/` (7 × 12000² JXL, app) | not run (would be ~5 × 4.3 GB) | card, 154 MB | — |
| `bomb_rgb_18k.png` (3.8 MB, 18000² RGB) | 3.8 s to screen, 2.2 GB | "too large" from the header, 0 ms, 10.7 MB | refused |
| `p200mp.png` (20000 × 10000) | screen 1.9 s, 1.34 GB; full level 5000 × 2500 (= screen, wasted 2 s) | screen 1.8 s; full **8192 × 4096** in 2.3 s; 1.38 GB peak (one image; others wait on the budget) | full level 4× the pixels, as designed |
| `rgba_16k.png` (16000² RGBA) | 1.2 GB, full level 8000² | full 8192² in 2.4 s, 1.27 GB peak | (an `imageops::resize` last step aborted at the 3 GB cap: replaced by a row-streaming area average) |
| `bigpng/` (7 × 200 MP PNG, app, 3 decode threads) | VmHWM 3.7–4.2 GB | **VmHWM 1.69 GB**, 396 MB after | −57 % peak |
| `trunc_100mp.jpg` (truncated) | screen 1144 ms, 696 MB | screen **64.8 ms**, whole run 0.40 s / 162 MB | 17.7× faster, −77 % RSS |
| `huge_claim_16k.jpg` (header claims 16000²) | 7.2 s, 1.7 GB | screen 110 ms, whole run 0.45 s / 257 MB | 16× faster, −85 % |
| `huge_claim_65500.jpg` (claims 65500²) | 2.2 s, then "too large" | screen 2047² in 2.6 s, full 8188² in 2.6 s, 335 MB (the grey of a truncated file) | ⚠️ slower: turbo decodes the claimed size at 1/8 (libjpeg fills the missing rows); bounded by MAX_SIDE and the budget |
| `exif_hugethumb32.jpg` (thumb claims 18000 × 12000, app) | VmHWM 3.6 GB, 1 GB steady | **VmHWM 174 MB**; self-test 0.02 s, 11 MB | −95 % |
| `exif_hugethumb.jpg` (4:3 thumb on 3:2) | 1.5 s, 1.3 GB decoding a thumb then thrown away | 0.02 s, 11.5 MB (aspect read from its header) | −99 % |
| 1 GB file named `.jpg` | 2.6 s, 2.05 GB | "too large" from `stat`, 0 ms, 6 MB | refused unread |
| FIFO `.png`, `/dev/zero` | worker blocked forever / read until OOM | "not a regular file", 0 ms, 6 MB | — |
| `tall_1x65535.png`, `wide_65535x1.png`, `tall_3x40000.png` | levels 1 × 65535, 1 × 20000 (past MAX_SIDE) | 1 × 8192, 8192 × 1, 1 × 8192 | within MAX_SIDE |
| Threads (app) | 34–36 | 34 | pool ≤ 6 |

24 MP JPEG (`photo-24mp.jpg`, n = 10, warm cache, same load):

| Step | Before (`5482b5f`, this table above) | After | Change |
|---|---|---|---|
| Open → EXIF preview | 5.2 / 6.3 ms (min / median) | 5.7 / **6.1 ms** | within noise; ✅ ≤ 150 ms |
| Open → sharp screen level (DCT 3/8) | 137.6 / 172.9 ms | 152.5 / **177.1 ms** (max 240) | +2 % median, within this vCPU's noise (load 2.5 vs 1–8); the per-open additions are a stat, a budget lock and a header estimate (µs) |
| Full level 6000 × 4000 | 192.4 / 207.4 ms | 197.1 / 213.8 ms | +3 %, noise |

Known: a JPEG that libjpeg-turbo cannot decode (CMYK) and that zune-jpeg reads is copied whole by
`image`'s JPEG decoder (its reader takes a `Vec`): a 300 MB junk `.jpg` peaks at 621 MB before
the error. Bounded by the 512 MB file cap and the decode budget.

### Video player (2026-12-07, `docs/specs/video-player.md`, ADR 0012)

Cloud container, **CPU only** (4 vCPU Xeon shared, load ≈ 2.2–2.5), release builds: "before" =
`b82d790` (no video player), "after" = this branch. **Software render path only** (ADR 0012 §4):
software decode (`hwdec` finds no device here), mpv's `sws` conversion, one upload per frame.
GPU numbers (zero-copy, hwdec on a real GPU) are **owner-pending** (`docs/manual-tests/video.md`
step 21) and come again with the GPU PR. Clips generated with ffmpeg `testsrc2` + a sine (the
spike's set): H.264 / HEVC 1080p30 5 s, AV1 (SVT) 1080p30 3 s, HEVC 10-bit 2160p30 3 s.

Pipeline rows: `lucidra --self-test-video <clip>` (engine, load, render into a 1280 × 720 surface
target, to the end; `ao=null`), `/usr/bin/time -v`, n = 3 each (min / median / max).
"Spike" = `spikes/mpv-iced/RESULTS.md` headless (`mpv-engine` SW render, 1080p target).

| Clip | First frame ms (after: min / med / max) | Spike first frame ms | CPU s for the clip (after, median) | Spike CPU s | Peak RSS MB (after) | Spike RSS max MB |
|---|---|---|---|---|---|---|
| H.264 1080p30, 5 s | **40.9 / 43.4 / 53.3** | 323 | 1.46 (29 % of a core) | 2.1 | 130 | 137 |
| HEVC 1080p30, 5 s | **44.0 / 44.4 / 45.1** | 298 | 1.86 (37 %) | 2.6 | 139 | 144 |
| AV1 1080p30, 3 s | **41.2 / 42.5 / 46.6** | 298 | 1.20 (40 %) | 1.4 | 134 | 136 |
| HEVC 10-bit 2160p30, 3 s | **142.4 / 158.3 / 160.9** | 536 | 4.82 (161 %) | 5.2 | 446 | 449 |

✅ First frame ≤ 400 ms (PLAN §2) on every clip, on the CPU path. The spike measured "load →
first frame after `file-loaded`"; these are "load command → first frame published", so the
spike is if anything flattered. The surface target here is 1280 × 720 (the spike rendered 1080p),
so CPU is not strictly comparable for the conversion step.

| Metric | Before | After | Change | Ratio | Notes |
|---|---|---|---|---|---|
| First frame on the 1 s y4m test clip (debug build): the first mpv frame skipped while its size was unknown | — | **248 → 26 ms** | −222 ms | 0.10× | found while measuring: a skipped frame stalled mpv ~200 ms; now rendered at the surface size (`9380bb2`) |
| Library idle RSS, Xvfb + lavapipe, no video opened (n=2) | 172.8 / 173.0 MB | 173.7 / 173.0 MB | +0.4 MB | 1.00× | ✅ nothing of the video pipeline exists before the first open |
| Library idle CPU, 5 s | 0 % | 0 % | — | — | ✅ |
| Threads, library idle | 31 | 31 | 0 | — | engine threads (render, events, mpv's) only while a film is open |
| Playing 1080p H.264, chrome hidden: CPU of `lucidra` (Xvfb + **lavapipe**, n=2, 10 s) | — | 126–131 % of a core | — | — | ⚠️ lavapipe rasterises every 1280 × 800 frame on the CPU; the pipeline alone is ~29 % (row above); real-GPU number: owner |
| Playing 1080p H.264: RSS / threads | — | 290–297 MB / 45 | +117–124 MB | — | mpv's decoder + demuxer, the two frame buffers (3.7 MB each at 1280 × 720), lavapipe's texture copies |
| After Esc (Player closed, engine freed), 4 s later | — | 282 MB, 31 threads, 0 CPU ticks in 5 s | — | — | ✅ threads and CPU back to idle; RSS stays: ~44 MB is libmpv + FFmpeg mapped for the process (by design), the rest glibc arenas of mpv's threads (fixed below: "Video player — review fixes") and lavapipe's pools + the kept iced texture (corrected 2026-12-07; first written as "glibc keeps freed pages" alone) |
| Binary size, stripped x86-64 Linux | 25,028,536 B | 25,300,152 B | **+271,616 B (+1.09 %)** | 1.01× | ✅ under the +2 MB flag: no new crate (the shader widget and wgpu come with iced) |

### Video player — review fixes (2026-12-07, `docs/reviews/2026-12-07-video-player.md`)

Same container (4 vCPU, CPU only). **Memory after close** — engine-only harness (scratch, not in
the repo: make the engine, load a 1080p30 H.264 clip, play 1.2 s, drop it, 0.4 s, × 50; RSS after
1.5 s rest), release builds, "before" = `c5ba0da`, "after" = `f7d7140`. glibc's arenas are set
the way `main` sets them (`mallopt(M_ARENA_MAX)`; the env var `MALLOC_ARENA_MAX` for the
four-arena row, which is the same tunable).

| RSS after cycle (MB) | 1 | 10 | 20 | 30 | 40 | 50 | Threads after |
|---|---|---|---|---|---|---|---|
| Before (default arenas, no trim) | 125 | 273 | 273 | 273 | 273 | **273** | 1 |
| `malloc_trim(0)` in the reaper only | 112 | 164 | 181 | 187 | 189 | 189 | 1 |
| Two arenas, no trim (before) | 101 | 135 | 140 | 153 | 142 | 141 | 1 |
| Two arenas + trim | 57 | 64 | 57 | 57 | 59 | 59 | 1 |
| **Four arenas + trim (shipped)** | 80 | 80 | 71 | 82 | 71 | **80** | 1 |

273 → 80 MB (−193 MB, −71 %, 0.29×). Picked four arenas rather than two (59 MB) to leave room
for the decode pool's and FFmpeg's threads; the cost was measured at the stricter two: 4K HEVC
10-bit (2160p30) decode + conversion, 10 cycles × 1.2 s: CPU 19.0 / 19.1 s default vs 18.7 /
18.8 s two arenas (no cost); a 24 MP JPEG through the viewer pipeline (`--self-test-image`,
n = 3): screen level 160–170 ms default vs 128–139 ms two arenas, full 163–169 vs 164–176 ms
(within noise). The app's own curve (breaker: 168 → 710 MB over 50 cycles on Xvfb + lavapipe,
`malloc_trim` by hand gave back 180 MB) is owner-checked in `docs/manual-tests/video.md` step 22.

| Metric | Before | After | Change | Ratio | Notes |
|---|---|---|---|---|---|
| Esc during load × 10 (1080p clip, a 100 MB `.srt` beside it, 100 ms each): peak RSS / threads left 1.5 s after the 10th | 3,193 MB / 46 | **256 MB / 1** | −2,937 MB | 0.08× | the big subtitle is not auto-loaded (cap 16 MB), a dropped engine stops at once, at most 2 engines alive; wall 4.40 → 4.27 s |
| First frame with 1000 `film.NNNN.srt` in `Subs/` | 4.2 s (breaker, release app) | **44 ms** to `Loaded` (debug test, 32 tracks loaded) | −4.16 s | 0.01× | `tests/video.rs::breaker6_*`; the old path failed that test's 1.5 s bound |
| Positions while playing with the chrome hidden | 0 / s | ~1 / s | +1 message / s | — | the resume place (breaker 1); no drawing (the timecode is hidden), measured nothing on the idle-CPU rows: the Player is playing then |
| Minimised while playing: render work per frame | full sws at the surface size | 2 × 2 after 250 ms untaken | — | — | mpv still gets each frame rendered (else 200 ms stalls); not measured on a real minimise here (Xvfb has no compositor) |
| CPU renderer (`--tiny-skia`): frames shown | 0 (black) | ≤ 12.5 / s (80 ms cap), one RGBA copy each | — | — | breaker 5; ponytail until a CPU blit widget |


### Library — first slice (2026-12-07, `docs/specs/library-1.md`, ADR 0013)

Same container (4 vCPU Xeon, **shared**: load average 4–8 from other agents' builds during these
runs, so wall times are noisy), release builds, page cache warm (an SSD's cold reads are the
owner's runs). Index, rescan, size and catalog rows: `cargo run --release -p lucidra-library
--example index_bench -- <N> <dir>` (tiny distinct 8 × 6 JPEGs of ~650 B in folders of 100; the
quick id reads each whole). "Before" = this PR's first commit (`c22fa68`), "after" = the
`perf(library)` commit (`b92634b`).

| Metric | Before | After | Change | Ratio | Notes |
|---|---|---|---|---|---|
| First index, 10,000 files | 0.38 s (26,046 files/s) | **0.43 s (23,308 files/s)** | +0.05 s | 1.13× | ✅ ≥ 2,000 files/s (PLAN §2) by 11.7×; within noise at this size |
| First index, 100,000 files | 11.53 s (8,670 files/s) | **7.44 s (13,437 files/s)** | −4.09 s (−35 %) | 0.65× | ✅ 6.7× the budget. Was: 4 MB WAL checkpoints (fsync) and `WITHOUT ROWID` random-key inserts (ADR 0013 §1) |
| Unchanged rescan, 100,000 files | 1.13 s, 34 MB of WAL written | **0.83 s, nothing written** but the root's scan time | −0.30 s, −34 MB | 0.73× | the scan's "seen" set is a TEMP table; every start rescans |
| Catalog load (reader thread), 100,000 items | 337 / 416 ms (min / median) | **153 / 184 ms** | −184 ms | 0.45× | two table scans joined in memory; never on the UI thread |
| Catalog load, 10,000 items | 25.1 ms | **15.0 ms** | −10 ms | 0.60× | |
| Open + `quick_check`, 100,000 items (84 MB) | 112 ms | **96 ms** | — | — | on the `lucidra-db` thread; the last catalog loads meanwhile |
| Catalog size, 100,000 items | 84.5 MB (845 B / item) | **83.3 MB (833 B / item)** | — | — | about half is `change_log` (two rows per new file: asset, path); after the post-scan checkpoint, WAL 0 |
| Index, 300 files of 6 MB (the quick id reads 3 MiB each) | — | **822 files/s** (0.37 s) | — | — | ⚠️ below the 2,000 files/s budget even warm: the owner question in ADR 0013 §3 (64 KiB chunks recommended). **Decided 2026-12-12: 64 KiB; see the next table (≈ 12,000 files/s)** |
| Bench process RSS after a 100k index | 55 MB | 70 MB (peak 86) | — | — | the bench keeps every catalog event it was sent; the app's idle row below is the real one |

**Quick id of 64 KiB chunks (owner 2026-12-12, ADR 0013 §3), 2026-12-12.** Same container (4
vCPU, shared with another builder: load average 2.4–4.9), release, page cache warm, the same
`index_bench` (it now opens the catalog for its `quick_check` line after the library let go of
it: one writer at a time). Before = `3c22ec9` (1 MiB chunks), after = this change. Three runs
each, the range shown.

| Metric | Before | After | Change | Ratio | Notes |
|---|---|---|---|---|---|
| Index, 300 files of 6 MB (`LUCIDRA_BENCH_BYTES=6000000`) | 604 / 965 / 1,042 files/s (0.29–0.50 s; the first run's cache cold from the writes) | **11,036–13,196 files/s** (0.02–0.03 s) | −0.27 s | ≈ 12× faster (0.08×) | ✅ ≥ 2,000 files/s (was ⚠️ 822). Reads per file 3 MiB → 192 KiB (16× less): a cold SATA SSD's ~500 MB/s now allows ≈ 2,700 such files/s, was ≈ 170 |
| First index, 100,000 tiny files (~650 B) | 6.09 s (16,422 files/s) / 12.75 s (7,840; load 4.6) | **4.78–5.72 s (17,471–20,907 files/s)** | within noise | ≈ 1× | ✅ 8.7× the budget. Files under 64 KiB read the same bytes either way: no change expected |
| Unchanged rescan, 100,000 files | 0.73–0.82 s | **0.52–0.55 s** | within noise | — | the lookup has `AND rekey = 0` (the primary key finds the row; one more column compared) |
| Re-key of an old catalog (migration 3) | — | one first-index pass of each root, once (100k tiny: ≈ 5 s, off the UI thread) | — | — | the migration's `UPDATE` touches every path row once; offline roots are re-keyed when they come back |

App rows: the release `lucidra` on Xvfb + **lavapipe** (CPU Vulkan), the 100k catalog above
(warm, `LUCIDRA_DATA_DIR`), load average 7.5–9 during the runs (noisy). First frame:
`--measure-startup`, with the library ("after") and without it ("before", `--no-settings`-like:
no data folder named), interleaved, n = 9, medians. Idle: `scratchpad/idle.sh` (start, 25 s, CPU
ticks over 5 s, RSS), the Timeline on screen with its first thumbnails made.

| Metric | Before | After | Change | Ratio | Notes |
|---|---|---|---|---|---|
| `main` → first frame, warm 100k catalog, library started at state build (first try) | 163 ms | 201 ms | +38 ms (+23 %) | 1.23× | ⚠️ the library's threads (open + `quick_check` + catalog load + the start rescan) competed with the first frame on 4 loaded vCPUs |
| … the library started once the window is open, the start rescan after the first catalog (shipped) | 300 ms | **309 ms** | +9 ms (+3 %) | 1.03× | ✅ within noise (load 8–9 then; the "before" column moved with it); ≤ 300 ms budget is for a laptop with a GPU: owner run |
| Catalog on screen after start (100k) | — | ≈ 150–190 ms after the library starts (catalog load, in parallel with the writer's check) | — | — | no spinner meanwhile: the page shows its title, then the grid |
| Idle CPU, 5 s, 25 s after start (100k catalog, Timeline shown) | 0 ticks | **0 ticks** | — | — | ✅ every library thread sleeps on a channel |
| Idle RSS, Xvfb + lavapipe: empty library / 100k items | 176 MB | **219 MB** (peak 233) | +43 MB | 1.24× | the catalog is ~13 MB (≈ 110 B × 100k); the rest: SQLite page caches, the visible tiles' widgets and textures, glibc arenas (trimmed after each scan: −5 MB). Shell alone was 149–173 MB on lavapipe; the 80 MB budget is the Viewer's, on a real GPU (owner) |
| Threads, idle | 37 | 37 | 0 | — | `lucidra-db`, `lucidra-db-read` (+ 3 thumbnail threads once a thumbnail was asked for) |

Thumbnails (`cargo run --release -p lucidra-library --features lucidra-media/turbo --example
thumb_bench`): synthetic 6000 × 4000 JPEGs (gradients + noise, 0.9 MB — real photos are 6–12
MB and decode slower), through the Viewer's pipeline (DCT-scaled libjpeg-turbo, halving, a
320 px fit):

| Metric | Number | Notes |
|---|---|---|
| Make one 320 px thumbnail of a 24 MP JPEG, 1 thread | 72.6–178.7 ms (two runs, load 7–9) | read + DCT 1/8 decode + fit + JPEG encode (0.2 ms) |
| Throughput, 3 threads (the pool) | 10.3–22.3 thumbnails / s | a screen of ~40 new photos fills in 2–4 s here; cached ones decode in 0.2–0.3 ms each |
| Cache bytes for that 320 × 213 thumbnail: JPEG q80 / lossless WebP / PNG / QOI | **4,055** / 40,250 / 69,319 / 73,213 B | ✅ JPEG chosen (ADR 0013 §5): 10× smaller than the only WebP `image` writes; QOI only for transparency |
| Cached thumbnail decode | 0.23–0.30 ms | |

Binary size (stripped x86-64 Linux): **28,905,464 B** after; before = 25,300,152 B (the video
player's measured size in this file; the baseline was not rebuilt this session: the disk was
full). **+3,605,312 B (+14.2 %), over the +2 MB flag.** The bundled SQLite (`libsqlite3.a`
3.2 MB unstripped; ~1.2–1.5 MB of code linked), rusqlite, blake3's SIMD code (~0.15 MB), the
library crate and the app's views. Owner decision (spec "Dependencies"; a system SQLite is not
available on Windows / macOS).

Timeline frame, CPU side (`cargo test --profile design -p lucidra-app --test library_perf --
--ignored --nocapture`: release optimisation without LTO; 100,000 items, ~5 a day = ~20,000 day
sections, width 958 px; a fling of 2,000 scroll steps of 2,357 px each — 2.6 screens per step, so
nearly every step asks for a new screen of thumbnails and cancels the last):

| Metric | Number | Notes |
|---|---|---|
| Order + day sections for 100k (on each new catalog) | 13–17 ms | UI thread, once per catalog (≤ 1 per ~1.7 s while indexing); ponytail-free but worth moving to the reader if catalogs get bigger |
| Justified layout, 100k with 20k headings / square | 3.0 / 1.0 ms | cached per width; spike C measured 0.3–0.6 ms without headings |
| Relayout per width while resizing (60 widths) | p50 1.6 ms, p99 5.8 ms | ≪ 16 ms |
| Scroll update (state + thumbnail requests + cancels) | **p50 0.057 ms, p99 3.0 ms**, max 5.3 | ✅ |
| View build (the window + the Timeline's visible rows ± 1 screen) | **p50 0.105 ms, p99 3.5 ms**, max 8.9 | ✅ within a 16 ms frame; the draw itself (wgpu, ~100 tiles from iced's image atlas) is the owner's real-GPU run (`docs/manual-tests/library.md` step 3); spike C's one-draw-call atlas is the upgrade if it misses refresh |

### 2026-12-07 — Liquid Glass chrome (`docs/specs/chrome-and-scale.md`, ADR 0008 amendment)

Cloud container, 4 vCPU, **no GPU: Mesa lavapipe (Vulkan on the CPU)**, debug test build,
`LUCIDRA_GLASS_MEASURE=16..20 cargo test -p lucidra-app --test glass_gpu -- --nocapture`. One
"frame" = the Viewer's real view (1440 × 900 logical, M1-like photo, all chrome shown: 6
glass surfaces) built, laid out, drawn by iced's wgpu renderer and read back; best of N. The
container shares its CPU with other builds: two runs of the still-photo row gave +5.7 and
+11.3 ms at 1×. **Real-GPU numbers: owner pending** (`docs/manual-tests/chrome-and-scale.md` B5;
the spike's estimate is ~0.4–1 ms on an iGPU at 1×, ~1.5–4 ms at 2×).

| Frame (lavapipe) | Flat (Reduce transparency) | Glass | Change | Ratio |
|---|---|---|---|---|
| Still photo, 1× (glass quads only; blur cached) | 21.8 ms | 27.5 ms | +5.7 ms | 1.26× |
| Still photo, 2× | 69.9 ms | 89.1 ms | +19.2 ms | 1.27× |
| Backdrop changing every frame (as video), 1×: recompose + re-blur the sampled regions | 22.8 ms | 40.6 ms | +17.8 ms | 1.78× |
| Same, 2× | 60.0 ms | 106.7 ms | +46.7 ms | 1.78× |

- **Idle:** 0. A still photo does not redraw; nothing in the glass runs a timer. Static photo:
  the blur is built once (`ac_chrome_glass_on_the_gpu` asserts a second identical frame rebuilds
  nothing). Next image ≤ 16 ms is unaffected on the UI thread: the backdrop copy (≤ 1024 px box
  filter, ~1–3 ms for a screen level) is made on the decode pool with the level.
- **Lazy:** the pipelines are made by iced on the first glass surface drawn (≈ 56 ms on
  lavapipe, spike); nothing exists before the Viewer or Player shows chrome.
- **GPU memory** (computed from the textures, `glass::gpu::Pipeline::gpu_bytes`): content texture
  ¼ of the target (1.3 MB at 1440 × 900, 5.2 MB at 2880 × 1800) + blur pyramid (≈ 3.5 / 13.8 MB) +
  the photo's backdrop copy (≤ 4 MB, 2.8 MB for a 3:2 photo) + buffers (< 10 KB): **≈ 7.6 MB at 1×,
  ≈ 22 MB at 2×**. RSS on the owner's machine: pending.
- **Binary size:** not measured here (the shared disk could not hold a second release build);
  the effect adds ~2,000 lines of Rust and 3 WGSL files (~25 KB of text), no new crate. Compare
  the CI `app-build` artifacts before / after.

### 2026-12-12 — Glass outside media (snapshot) and the soft fades (ADR 0008 amendment, ADR 0014)

Cloud container, 4 vCPU, **no GPU: Mesa lavapipe**, debug test build,
`LUCIDRA_GLASS_MEASURE=10 cargo test -p lucidra-app --test glass_menu_gpu -- --nocapture`. One
"frame" = the app's real view (library Timeline with 60 thumbnails, 1280 × 800 logical, 1×) built,
laid out, drawn by iced's wgpu renderer and read back; best of 10. Spike numbers (mock page,
1440 × 900, 1× and 2×): `spikes/glass-snapshot/RESULTS.md`. **Real-GPU numbers: owner pending.**

| Frame (lavapipe) | Sapphire | Daylight |
|---|---|---|
| Library page, no menu | 13.8 ms | 13.5 ms |
| Right-click menu, flat card (Reduce transparency) | 14.7 ms | 14.2 ms |
| Menu on snapshot glass, later frames (glass quads only) | 21.6 ms (+6.9) | 19.5 ms (+5.3) |
| Menu's first glass frame (capture + upload + region blur) | 49.2 ms | 55.9 ms |
| … of which the capture (`glass::STATS.snapshot_us`) | 9.3 ms | 11.9 ms |

A second run gave 19.9 / 19.8 ms (glass menu) and capture 12.6 / 7.9 ms: the container's CPU is
shared, read the rows as ±3 ms.

| Viewer, 1280 × 800, 6 glass chrome surfaces (lavapipe, best of 10) | At rest | Mid-fade (alpha 0.84) |
|---|---|---|
| Frame | 26.7 ms | 26.7 ms (±0) |
- **Once per open:** the capture renders iced's layer stack offscreen at ≤ 1024 px and reads it
  back (a real GPU: ~1 ms + the read-back's wait); the menu fades in from clear over 140 ms, so
  the first frames show little of it. Later frames capture, upload and blur nothing (asserted).
- **Memory:** the snapshot, 1024 × 640 × 4 = 2.6 MB, in the menu layer's widget state while it is
  open (dropped on close) + its GPU copy (the glass's one backdrop texture).
- **Fades:** no texture, no extra pass: the same draw with faded colours; the faded theme copies
  are made once per (theme, 1/32 step). The 16 ms frame clock runs only while a fade moves
  (100–200 ms), then stops (`ac_fade_3`, `ac_fade_5`); idle stays 0. The CPU renderer and reduced
  motion: no fade at all.
- **Goldens:** unchanged (fades at rest draw the plain path; the CPU renderer keeps the flat card).
- **Review run (breaker, 2026-12-12, lavapipe, `design` profile):** menu open frame 59–62 ms vs
  page 16–21 ms and glass menu at rest 28 ms, capture 12–13 ms; first open in a process 224–274 ms
  (pipeline creation); menu fade-in frames 89, 52, 31, 38, 24, 22, 30 ms then 23 at rest; Viewer
  chrome mid-fade 35.9 vs 36.0 ms at rest; idle 0.3 % with a menu open and still, 0 % after.
  App CPU per menu open + Esc (20 cycles): glass + fades 782 ms, flat + fades 630 ms — which is
  why a **software adapter** (lavapipe, llvmpipe, WARP: `DeviceType::Cpu`) now gets neither glass
  nor fades (`glass::software_adapter`, a one-time adapter probe on its own thread, lazily).
- **Resize under an open menu:** the card is flat while the size changes and the snapshot is
  retaken once the size holds (it was one capture per resize frame, ~250 ms each on lavapipe).
- **Real GPU (owner pending, `docs/manual-tests/glass-snapshot-and-fades.md`):** capture time
  (the read-back's GPU wait on the UI thread, once per open), first glass frame, a fade frame vs
  at rest, idle CPU with a menu open. Expected from the spike: ~1 ms capture on an iGPU at 1×.

## Visual polish (2026-12-07, branch `claude/visual-polish`)

Headless CPU renderer (kit `shot::frame_times`, release, 1280 x 800, Sapphire, 300 frames after
20 warm-up, median; cloud container, no GPU). Base = 9d838e7, after = the polish merged onto it.

| Screen | Measure | Before | After | Change |
|---|---|---|---|---|
| Timeline (empty library) | view + layout + draw list | 0.538 ms | 0.573 ms | +6.5 % (1.07x) |
| Timeline (empty library) | whole CPU frame | 30.6 ms | 29.4 ms | −3.9 % |
| Settings, Appearance | view + layout + draw list | 1.453 ms | 1.540 ms | +6.0 % (1.06x) |
| Settings, Appearance | whole CPU frame | 550.5 ms | 599.2 ms | +8.8 % (1.09x) |

The view cost grows with `text::line` (one `responsive` per nav label and page title; the cut is
cached per text, size, font and room) and the raised section boxes. The whole-frame column is the
tiny-skia raster of the full window, repainted every frame by this probe in both trees; the app
draws with wgpu, where the extra translucent fills are negligible. No hot path (decode, grid,
scroll) changed; idle still subscribes to events only (`idle_subscribes_to_events_only`).

### Floating player (2026-12-07, `docs/specs/floating-player.md` AC-FP-11)

Same shared 4 vCPU container (load average 2–3 during these runs), release builds, **lavapipe**
(CPU Vulkan; real-GPU numbers are the owner's run). Frame: `cargo test --release -p lucidra-app
--test float_player_perf -- --ignored --nocapture` with `LUCIDRA_FP_FRAMES=400`: a fling through a
100,000-item Timeline (justified), each step an update + view build (CPU) and one offscreen wgpu
frame at 1280 × 800 with readback (GPU); two runs, medians of their percentiles. The harness
builds each frame's UI from an empty cache (all text shaped again), so it is a worst case for the
pill's two text lines. Idle: `scratchpad/fp/idle.sh` (release `lucidra` on Xvfb + lavapipe, empty
library, a restored paused queue → the pill shows; 15 s settle, CPU ticks over 5 s, RSS), n = 2
each, interleaved.

| Metric | Without the widget | With the pill | Change | Ratio | Notes |
|---|---|---|---|---|---|
| Timeline 100k scroll step, update + view (CPU) | p50 3.04 ms, p95 3.66 ms | **p50 3.19 ms, p95 3.78 ms** | +0.15 ms | 1.05× | ✅ the view adds one stack layer; no grid relayout (padding only) |
| Timeline 100k frame on lavapipe (offscreen, readback) | p50 12.56 ms, p95 15.4 ms | **p50 14.44 ms, p95 17.5 ms** | +1.88 ms (+15 %) | 1.15× | ✅ within the 16 ms frame at p50; the pill's quads and its two re-shaped text lines rasterised by the CPU; flat face over the grid (no blur: nothing registered behind it) |
| Idle CPU, 5 s, pill shown (paused) | 0–1 ticks | **0 ticks** | — | — | ✅ no timer, no frame: the beat runs only for the 4 s toast or the song view's auto-hide, frames only during a 200 ms entrance |
| Idle RSS, Xvfb + lavapipe, empty library | 177–180 MB | **179 MB** | ≈ 0 | 1.00× | ✅ within noise; the shell on lavapipe is ~150–180 MB (the 80 MB budget is for a real GPU: owner run) |

### Floating player — review fixes (2026-12-07, `docs/reviews/2026-12-07-floating-player.md`)

The film's card used to publish every film frame, and each one is an app message, an update, a
view of the whole window and a redraw. Now it publishes at most 24 pictures a second
(`video::CARD_FPS`; a minimised window 1). Release builds on Xvfb + lavapipe, a silent
1280 × 720 30 fps H.264 film, CPU ticks over 5 s (100 = one core), before = `6e63eaf`.

| Metric | Before | After | Change | Ratio | Notes |
|---|---|---|---|---|---|
| Film in the card, empty library | 431 | **213** | −218 (−51 %) | 0.49× | ✅ fewer redraws: 24 instead of 30 pictures/s, the held-back ones rendered at 2 × 2 |
| Film in the card over a 100k Timeline (2 runs) | 489 / 478 | **241 / 222** | −252 (−52 %) | 0.48× | ✅ the redraw (lavapipe rasterising the window) is the cost, not the view |
| Film expanded (not changed) | 534 / 523 | 468 / 520 | — | ≈ 1 | the Player's own path (ADR 0012) |
| App work per card picture, 100k Timeline (update + view + grid build) | 0.09 ms | 0.09 ms | — | — | `float_player_perf::review_film_card_frame_cost_100k`: 0.3 → 0.2 % of a core at 30 → 24/s; the view is cheap, the redraw is not |
| Minimised window | every frame | **1/s** | — | — | unit test; Xvfb has no window manager to minimise: owner run |

### Single instance, media folders, Videos and Music pages (2026-12-12, ADR 0015)

Cloud container, CPU only (4 vCPU Xeon shared with other agents' builds, load average 6–7),
Xvfb + lavapipe, `design`-profile builds (release without LTO) of `ab51ea8` (before) and this
branch (after), `scripts/perf/run.sh -n 10 -w 2 -- lucidra --measure-startup` with a named
`LUCIDRA_DATA_DIR` (so the single-instance check runs in "after"; the library starts in both),
three interleaved rounds; round 1 ran while another build finished (both sides noisy).

| Metric | Before | After | Change | Ratio | Notes |
|---|---|---|---|---|---|
| Cold start → first frame, median (rounds 2 / 3) | 176.9 / 176.0 ms | **169.2 / 175.2 ms** | −7.7 / −0.8 ms | 0.96× / 1.00× | ✅ ≤ 300 ms; no regression (within noise) |
| Single-instance check (`PERF instance_check_ms`): mkdir, lock, bind, chmod | — | **0.05 ms** median, p95 0.09 ms (30 runs) | — | — | ✅ the ~1 ms target |
| Second launch while one runs, process start → exit (forwarded, no window) | a second window + "library in use" | **9–28 ms** wall (n = 10, median ~12 ms) | — | — | ✅ dynamic loading dominates; the running app answers from its listener thread |
| Catalog load, 10k photos (`index_bench`, ms min / median, 3 rounds) | 9.7/10.7, 16.9/17.8, 9.3/10.3 | **9.8/10.0, 9.3/10.0, 9.5/10.1** | ≈ 0 | 1.00× | ✅ the songs' tags come from a second query on the `(kind, taken_at)` index; reading them in the main scan was +6 % (min 14.0 → 14.9 ms), so it was moved |
| Found-folder detection | — | 3 × (`read_dir` + 1 entry), once, own thread | — | — | never on the UI thread; nothing walked |

### First real-hardware numbers, Windows 11 (2026-12-12, local lead)

Owner's PC: Windows 11 Pro, NVIDIA GeForce RTX 3090 (driver 32.0.16.2147), one 1920 × 1080
monitor. Portable build of `e3b142e` (CI run 48981370111), `--measure-startup`, a separate
`LUCIDRA_DATA_DIR` / `LUCIDRA_CACHE_DIR`, 3–4 runs each, interleaved. RAM = working set / private
bytes 8 s after start, nothing open.

| Renderer (`WGPU_BACKEND`) | Cold start → first frame | Idle RAM WS / private | vs budget |
|---|---|---|---|
| Default (wgpu picks; both DX12 and Vulkan drivers load) | 581–1027 ms (median ~600) | 176.6 / 227.6 MB | ❌ 2× start, 2.2× RAM |
| `dx12` | 493–758 ms (median ~500) | 119.3 / 149.6 MB | ❌ |
| `vulkan` | 332–361 ms (median ~340) | 151.8 / 198.7 MB | ❌ (start close) |
| `gl` | — | 157.8 / 228.9 MB | ❌ |
| `--tiny-skia` (CPU) | 52–57 ms | 31.2 / 10.1 MB | ✅ |

- Single-instance check: `instance_check_ms` 0.88–0.95 ms (✅ ~1 ms target). A second launch with
  a 12 MP JPEG: 220 ms process wall time, one process stays, the photo is forwarded.
- Idle CPU with a 12 MP photo open, 20 s: **0 %** ✅. RAM with that photo open: 320 MB WS /
  448 MB private (decoded levels + GPU textures; not yet broken down).
- Finding: the GPU path costs ~500 ms and ~145 MB over the CPU path, and the default costs more
  than either single backend: wgpu's default instance initialises both the DX12 and Vulkan
  drivers. Next: one backend per OS (with fallback), lazy GPU pipelines (glass), then re-measure.


### One graphics API on Windows (2026-12-12, builder)

Same PC and method as above (release build cross-built with `cargo xwin`, `--measure-startup`,
10 interleaved runs per variant, RAM 8 s after start, 5 runs; medians; the PC was slower than in
the first table, so compare within this table only). Before = `044670c`, after = the Windows
default now picks Vulkan (DX12 without a Vulkan loader), `lucidra_platform::gpu`; a user's own
`WGPU_BACKEND` wins.

| Variant | Start (ms) before → after | % | × | RAM WS (MB) before → after | % | Private (MB) |
|---|---|---|---|---|---|---|
| Default (now Vulkan) | 678 → 383 | −43.5 % | 1.77× | 176.6 → 152.2 | −13.8 % | 228.6 → 198.4 |
| `WGPU_BACKEND=dx12` | 678 → 514 | −24 % | 1.32× | 176.6 → 119.5 | −32.3 % | 228.6 → 149.7 |
| Budget | ≤ 300 | | | ≤ 80 | | |

- Deferring the glass adapter probe (second wgpu instance) to the first backdrop: no measurable
  change at start-up (8 runs: 618 vs 617 ms default, 463 vs 504 dx12, 360 vs 363 vulkan; RAM
  identical). Kept: it is one instance fewer with nothing on screen.
- No effect: `antialiasing(false)` (start and RAM unchanged on both APIs), the Vulkan loader's
  `VK_LOADER_LAYERS_DISABLE=~implicit~` (this PC has Steam/Epic/RTSS implicit layers; 371 vs 370 ms).
- Glass and video pipelines are already lazy (first backdrop / first frame). What is left is
  iced_wgpu's own engine: it builds its quad, text, triangle and image pipelines and the driver
  compiles them at renderer creation (`iced_wgpu::Engine::new`, eager, with a `TODO: lazily` in
  its source), plus ~100–150 MB the NVIDIA user-mode driver maps. Neither is reachable without a
  fork of iced.
- **Owner decision (2026-12-12): DX12 is the Windows default** (always present, ~33 MB less RAM,
  no silent CPU fallback when a Vulkan loader has no driver): default = the `dx12` row above,
  514 ms / 119.5 MB. `WGPU_BACKEND=vulkan` still gives the faster start.
- **Budgets on a GPU are not met:** 383 ms vs 300, 152 MB vs 80 (DX12: 514 ms, 120 MB).
  `--tiny-skia` meets both. Options for the owner: (a) accept Vulkan (start) and move the wgpu
  RAM budget to ≤ 160 MB / start ≤ 400 ms, as PLAN.md §2 anticipates; (b) DX12 for RAM
  (≤ 125 MB) at 515 ms start; (c) start on tiny-skia and switch to wgpu once media needs glass
  (needs renderer switching, which iced 0.14 lacks); (d) patch or fork iced_wgpu for a lazy
  engine and a pipeline cache.

### Camera RAW photos (2026-12-12, `docs/specs/raw-photos.md`, ADR 0005)

WSL Ubuntu (20 logical cores, 31 GB RAM, Xvfb + lavapipe for windowed rows), release builds in
`target-raw`, `before` = branch base (`feat/raw-photos` before adding `rawler`), `after` = with
`rawler` 0.8.0 (`default-features = false`). RAW decode rows: `lucidra --self-test-image` on a
generated 24 MP (6000 × 4000, 48.1 MB) 16-bit Bayer RGGB DNG with a 1920 × 1280 embedded JPEG
preview (n = 5, 1 warm-up).

| Metric | Before | After | Change | Ratio | Notes |
|---|---|---|---|---|---|
| 24 MP RAW: open → embedded preview (1920 × 1280) | — | **74.1 / 80.3 / 82.0 ms** (min / med / p95, n=5) | — | — | ✅ ≤ 150 ms open budget (AC-RAW-1); screen level 9.4 MB RGBA |
| 24 MP RAW: full develop (6000 × 4000 Bayer → sRGB) | — | **555.0 / 586.2 / 622.1 ms** (n=5), peak RSS 826.9 MB | — | — | worker thread only when zoomed past preview (AC-RAW-2) |
| Cold start, `--tiny-skia` (`--measure-startup`, n=7 median) | 26.00 ms (peak 23.0 MB) | **22.40 ms** (peak 23.2 MB) | −13.8 % | 0.86× | ✅ unchanged within noise: rawler not touched at start (AC-RAW-7) |
| Idle RSS 5 s, `--tiny-skia` (`--no-settings`, n=3 median) | 28.00 MB | **27.90 MB** | −0.4 % | 1.00× | ✅ unchanged (AC-RAW-7) |
| Cold start, wgpu/lavapipe (`--measure-startup`, n=5 median) | 157.70 ms (peak 171.3 MB) | **177.00 ms** (peak 171.9 MB) | +12.2 % (RSS +0.4 %) | 1.12× (1.00×) | CPU noise while DNG generator ran concurrently; peak RSS unchanged |
| Idle RSS 5 s, wgpu/lavapipe (`--no-settings`, n=3 median) | 178.50 MB | **182.60 MB** | +2.3 % | 1.02× | mapped binary pages + lavapipe variance; zero rawler heap |
| Binary size, stripped x86-64 Linux | 28,149,144 B | **32,451,864 B** | +4,302,720 B (+15.3 %) | 1.15× | matches ADR 0005's accepted +4.3 MB estimate for `rawler` |

**Camera RAW review fixes (2026-12-12, `docs/reviews/2026-12-12-raw-photos.md`):** dropped `RawImage` before converting `Intermediate` directly to RGBA8 (eliminating `pixels.flatten()` + `ImageRgb16` + `into_rgba8()`), read DNG header dimensions from `WellKnownIFD::Raw` without unpacking strips, capped `rawler`'s global rayon pool lazily to ≤ 4 threads, and raised `DEVELOP_BYTES_PER_PX = 36` so `budget::MEMORY` serialises 24 MP+ develops. Same 24 MP DNG (`n = 5`, 1 warm-up):

| Metric | Before (`fef8f84`) | After (`15c407a`) | Change | Ratio | Notes |
|---|---|---|---|---|---|
| 24 MP RAW preview open (1920 × 1280, median) | 80.3 ms | **68.5 ms** (66.7–69.7) | −11.8 ms (−14.7 %) | 1.17× faster | header reads `WellKnownIFD::Raw` without unpacking strips |
| 24 MP RAW full develop (6000 × 4000, median) | 586.2 ms | **325.9 ms** (317.7–345.3) | −260.3 ms (−44.4 %) | 1.80× faster | direct `Intermediate` → RGBA8 + rayon capped to 4 threads |
| 24 MP RAW full develop peak RSS (median) | 826.9 MB | **780.9 MB** (32.5 B/px) | −46.0 MB (−5.6 %) | 0.94× | within `DEVELOP_BYTES_PER_PX = 36` (864 MB reservation) |

### The six soft animations (2026-12-12, `docs/specs/motion-rest.md`, builder; Linux, release, no GPU)

Method: `cargo test --release -p lucidra-app --test library_perf ac_mr_8 -- --ignored --nocapture`
(100,000 items, 2,000 scroll steps, 6 thumbnails arriving per step), and
`cargo test -p lucidra-app --test motion_rest_perf -- --nocapture` (counting allocator).

| What | Without the fades | With them | Budget |
|---|---|---|---|
| Timeline view build while scrolling, p50 / p99 | 0.077 / 0.269 ms | 0.077 / 0.247 ms | one frame, 16 ms |
| Thumbnail fade clock's step (`Library::tick`), p50 / p99 / max | n/a (no fades) | 0.019 / 0.073 / 0.211 ms | |
| Heap allocations in 1,000 frames of a dialog fade (the fader's tick + looks; not `update` / `view`) | | **0** | 0 (AC-MR-8) |
| Heap allocations in 1,000 frames of a zoom glide (pose + rect) and of the thumbnail fade (tick + alpha of 50 tiles) | | **0** and **0** | 0 (AC-MR-8) |
| Frame clock after everything settles | | not subscribed: `Fades::moving`, `Viewer::gliding`, `Library::fading` are all false (tests `ac_mr_*`) | idle CPU 0 % |

- The faders, the zoom glide and the thumbnail fade are pure arithmetic on a stored start time (no
  decode, no disk, nothing on the UI thread but the view). A tile that is fading draws two layers (the
  plain tile and the picture at its opacity) for 120 ms; a tile at rest draws exactly as before.
- Not measured here: a real GPU's frame time while a 100k grid scrolls with fades, and idle CPU of the
  running app on Windows (no display or GPU on this machine). Manual test script in the spec.
- **Scope of "zero allocation" (breaker B8):** it holds for the animation arithmetic only (fader tick and
  looks, glide pose, thumbnail tick and alpha). Through the app a frame still allocates: `update` of a
  frame message 3 (viewer / fades) to 7 (library) times (iced's update wrapper, pre-existing), and
  `view()` of Settings mid-fade 2602 against 2064 allocations at rest (+26 %: the fade scope's wrapper
  elements and faded theme lookups). Not a hitch at the measured sizes (Settings `view()` 127 µs mid-fade
  vs 128 µs at rest), but not zero.

### Lively motion, Part A: springs, shared clock, widgets (2026-12-12, `docs/specs/motion-lively.md`, builder; Linux, release, no GPU)

Method: `cargo test --release -p lucidra-app --test motion_lively_perf -- --ignored --nocapture` (frame cost per
animation: build the view, lay it out, record the draw, best / median of 200; the micro measurement), and
`cargo test -p lucidra-app --test motion_lively_perf` (counting allocator). Before = base `ddb9c28`
(same micro code run there with a throwaway test file).

| What | Before (`ddb9c28`) | After | Budget |
|---|---|---|---|
| `Fades::tick` + `dialog_look` + `moving` of a dialog fade (8 faders), p50 / p99 of 20,000 frames | 1,523 / 1,709 ns (a 24-step bisection per fader per frame) | **71 / 197 ns** (closed-form spring; settled faders return at once) | |
| Frame of each animation, mid-motion (best / median, ms): `Appear` 0.001, `Switch` 0.002, `Expand` 0.003, `Morph` 0.001, `Glide` 0.000, `Crossfade` 0.002, `Stagger` 0.003, `Reactive` 0.001 | n/a (these did not exist) | all <= **0.003 ms**; the whole 12-cell gallery sheet 0.066 / 0.069 ms mid-motion vs 0.058 / 0.059 at rest | <= 2 ms (AC-ML-7) |
| Heap allocations in 1,000 frames of every motion type's maths (spring, `Shown` pose, `Glide`, `Morph`, `Expand`, `Stagger`, `Track`, dialog fader tick + look) | not measured for the new types | **0** | 0 |
| Frame clock after everything settles | four separate subscriptions | one (`Message::Tick`), subscribed only while `State::animating()`; false after a dialog opens and closes (`ac_ml_7_the_one_frame_clock_runs_only_while_something_moves`) | idle CPU 0 % |

- These are CPU costs of the view/layout/draw recording, not rasterisation or a GPU frame: the real-GPU
  frame rate at the display's refresh needs the owner's machine (manual test in the session note).
- `Reactive` (hover / press) needs no app state and no subscription: it asks for its next frame only while it
  moves (`ac_ml_7_reactive_asks_for_frames_only_while_it_moves`).

### Lively motion, Part B (round 3): grid reflow, filter thumb, focus ring (2026-12-12, builder; Linux, release, no GPU)

`cargo test --release -p lucidra-app --test motion_lively_grid -- --ignored --nocapture`, 100,000 placeholder
tiles, whole-window frame (build the view, lay out, record the draw), best / median of 60:

| Frame | best / median (ms) | Budget |
|---|---|---|
| mid-stagger | 0.309 / 0.316 | <= 2 |
| at rest | 0.303 / 0.313 | <= 2 |
| **mid-reflow** (sidebar toggled, tiles gliding between two layouts) | **0.323 / 0.335** | <= 2 |
| hover (event + draw) | 0.015 / 0.016 | <= 2 |

- Only the tiles near the screen (a screen above and below, either layout) are built; each place is a binary
  search plus one row's widths (`Grid::place`), so a reflow frame costs what a plain one does. The new layout
  is built once when the width changes (the same O(n) as before, 0.25 to 0.6 ms at 100k), the old one is kept.
- The focus ring, the search pill's edge and the tooltip rise are a few float operations per frame and ask
  for frames only while they move.

### 2026-12-12 — Glass styles (Tinted, Liquid, Smoked; `docs/specs/glass-styles.md` AC-GS-8)

Redone after the break report found the first table mismeasured (each kind has its own photo, so
round-robin "still" frames changed the backdrop, and best-of-48 picked unchanged frames).
**Owner 2026-12-12: Liquid's full-resolution mode was dropped** (no visible gain on real photos for
+3.9 / +15.6 MB, 1.17-1.19x of the frame while the backdrop changes and a slow switch frame). Liquid
is the spike's material on the one half-size path: it is what shipped before the styles (plus the
edge fix and no flat ring), so it is the baseline here.

Shared 4-vCPU box, **no GPU: Mesa lavapipe**, debug test build, own target dir, nothing else
running (load 1.1): `LUCIDRA_GLASS_MEASURE=48 cargo test -p lucidra-app --test glass_styles_gpu
ac_gs_8 -- --nocapture`. One "frame" = the Viewer's real view (1440 x 900 logical, 1.5 x zoomed mock
photo, all chrome, Daylight), built, drawn by iced's wgpu renderer and read back. Each kind runs by
itself (warm-up, 48 frames of **the same photo** = still, 48 frames **alternating two photos** =
the backdrop changes every frame, as a video's); median of 48, best of 3 rounds. Ratios against
Liquid: of the whole frame, and of the glass part (frame minus flat). These numbers were taken
before Liquid's full-resolution path was removed (Liquid then measured as `force_half_res`, the
same code Liquid runs now; Tinted and Smoked are untouched by the removal). A re-run after the
removal was discarded: another project's build held the box at load 15.
**Real-GPU numbers (RTX 3090, DX12): the lead adds them** (the same command on Windows).
PLAN §2 budgets are now <= 520 ms cold start / <= 125 MB idle RAM on the GPU renderer; this change
touches neither (the pipeline is lazy, no style holds more than the half-size content texture).

| Frame (lavapipe) | Flat | Liquid (baseline) | Tinted | Smoked |
|---|---|---|---|---|
| Still, 1x | 8.3 ms | 13.4 | 13.5 (1.01x frame, 1.03x glass) | 13.4 (1.00x, 1.01x) |
| Still, 2x | 28.8 ms | 36.9 | 36.7 (1.00x, 0.98x) | 37.1 (1.01x, 1.03x) |
| Backdrop changing every frame, 1x | 8.3 ms | 20.0 | 20.4 (1.02x, 1.03x) | 20.3 (1.01x, 1.02x) |
| Backdrop changing every frame, 2x | 28.7 ms | 46.9 | 47.0 (1.00x, 1.00x) | 47.2 (1.01x, 1.01x) |

The breaker's independent run agreed (all about 1.00x still, 1.01x changing).

- **Budget (<= 1.3x today):** all three styles are within 3 % of today's frame and glass part, still
  and changing.
- **Switching** changes uniforms only: `glass::STATS.pipelines` stays at 1 over all three styles, no
  texture is made or freed (the one slow "switch" frame the full-resolution Liquid had is gone).
- **GPU memory:** the same for every style, the half-size content texture (1.3 MB at 1440 x 900 1x,
  5.2 MB at 2x; asserted: `content_bytes` = half of w x h x 4 in each style).
- **Material buffer:** unchanged at 144 bytes per surface (saturation in the shadow vector's spare
  float, the tint in the slot that was zeros).

### 2026-12-13 — Camera RAW photos, `lucidra-raw` helper process (`docs/decisions/0017-raw-helper-process.md`)

WSL Ubuntu (20 logical cores, 31 GB RAM, page cache warm), release builds in `target-ag`,
`cargo test --release -p lucidra-app --test raw_helper_bin bench_raw_helper_24mp -- --ignored --nocapture`.
Same generated 24 MP (6000 × 4000, 45.8 MiB) 16-bit Bayer RGGB DNG with a 1920 × 1280 embedded
JPEG preview. "Before" = in-process `rawler` after Round 1 fixes (`15c407a`, `lucidra --self-test-image`,
n = 5); "After" = out-of-process `lucidra --raw-helper` (ADR 0017).

| Metric | Before (in-process) | After (`lucidra --raw-helper`) | Change | Ratio | Notes |
|---|---|---|---|---|---|
| ~~96 MB RGBA8 IPC transport (24 MP, Linux, n = 5)~~ | ~~179.7 ms (pipe)~~ | ~~60.4 ms (shared temp file)~~ | ~~−66.4 %~~ | ~~2.98× faster~~ | **Superseded, withdrawn:** a Python `os.pipe` micro-benchmark that did not describe the shipped Rust; the Rust numbers (pipe 122.0 ms, temp file 99.5 ms, 1.5×) are in "RAW helper, round 3" below |
| First RAW open: cold helper spawn + 24 MP preview (1920 × 1280, n = 5) | 68.5 ms (cold process) | **81.9 ms** (min 78.2, max 93.1) | +13.4 ms (+19.6 %) | 1.20× | ✅ ≤ 150 ms open budget; +13.4 ms is the one-time helper spawn |
| Warm helper: 24 MP preview open (1920 × 1280, n = 10) | 68.5 ms (cold) | **34.6 ms** (min 30.6, max 38.2) | −33.9 ms (−49.5 %) | 0.51× (1.98× faster) | ✅ `RawLoader` stays warm; preloaded neighbour step on UI thread stays 0.022 ms (≤ 16 ms) |
| Warm helper: 320 px library thumbnail (n = 10) | — | **32.2 ms** (min 31.3, max 33.9) | — | — | inline over pipe (~307 KB RGBA8) |
| Warm helper: 24 MP full develop (6000 × 4000, n = 5) | 325.9 ms (**superseded**: another session, see round 3, finding 6) | **523.2 ms** (min 500.1, max 543.7) | ~~+197.3 ms (+60.5 %)~~ → +17 to +28 % measured together | ~~1.61×~~ | worker thread on zoom past preview only; includes 96 MB temp-file write + read-back (~60 ms) and helper-side file read |
| Binary size, stripped x86-64 Linux | 32,451,864 B | **32,842,256 B** | +390,392 B (+1.2 %) | 1.01× | same `lucidra` binary (`--raw-helper`), no second shipped binary, no new crate |

### 2026-12-13 — RAW helper, round 3 (`docs/reviews/2026-12-12-raw-photos.md` Round 3, ADR 0017)

WSL Ubuntu (20 logical cores, 31 GB RAM, page cache warm), release build in `target-raw`,
`cargo test --release -p lucidra-media --test raw_helper_perf -- --ignored --nocapture`. Same
generated 24 MP DNG (6000 × 4000, 1920 × 1280 preview) as above. Medians.

**Finding 6: warm against warm.** The round-2 "+60 %" set the helper's warm 523.2 ms (n = 5, one
warm-up, 2026-12-13) against 325.9 ms, the in-process median of round-1 (also n = 5 with a warm-up,
`--self-test-image`, in an earlier session). Both were warm, so "cold against warm" was the wrong
explanation (corrected here). The two were not measured together: the in-process develop of this
same file moves between sessions with the machine's load (326 ms in round 1, 429.6 ms and 470.9 ms in
round 3; the box ran at load average 19-24 from other agents' builds while round 3 was measured, and
the load of the round-1 run was not recorded). Same run, same harness, both warm (7 runs after one
warm-up):

| Metric | In-process | Helper | Change | Ratio |
|---|---|---|---|---|
| 24 MP full develop | 429.6 ms | 503.2 ms | +73.6 ms (+17.1 %) | 1.17× |
| 24 MP preview open (1920 × 1280) | 24.2 ms | 31.6 ms | +7.4 ms (+30.6 %) | 1.31× |
| Cold helper spawn + preview open | n/a | 68.7 ms | one-time | well under the 150 ms budget |
| 320 px RAW thumbnail (helper) | n/a | 27.3 ms | | 50 in a row: 28.4 ms each (the per-request temp file costs nothing visible) |

A second run the same afternoon (load average 19-24 again): in-process 470.9 ms, helper 600.8 ms
(+129.9 ms, +27.6 %); preview open 26.8 against 32.9 ms; cold spawn + open 77.8 ms; 320 px thumbnail
30.9 ms. So the helper's price on a develop is +17 % to +28 % depending on load, not +60 %, and it
is paid only on a zoom past the preview.

The +73.6 ms of the develop is the 96 MB pixel hand-over (write 96 MB in the helper, read it back and
allocate it in the app: ~48 ms measured in isolation below) plus the second page-faulting of a
96 MB buffer and the frame round-trip. It happens once per zoom past the preview, on a worker
thread, never on the UI thread.

**Pixel transport, shipped Rust (not the Python `os.pipe` figure in ADR 0017's first draft).** 96 MB
from a child to its parent, n = 7, child spawn and a 96 MB fill included (that base costs 51.4 ms):

| Transport | Median | Over the base |
|---|---|---|
| Pipe, default buffer | 122.0 ms | +70.6 ms |
| Pipe, 1 MiB buffer (`F_SETPIPE_SZ`) | 146.5 ms | +95.1 ms |
| Temp file in `/tmp` | 99.5 ms | +48.1 ms |
| `/dev/shm` file | 143.1 ms | +91.7 ms (noisy; no better than the temp file) |

The temp file stays (1.5× cheaper than the pipe, not 3×); a bigger pipe buffer or shared memory
does not beat it here.

**Finding 4: priorities, Cancel, two helpers.** 50 hard-linked 24 MP RAWs browsed by a key press
every N ms; each press cancels the previous current image and its two neighbours and opens the new
ones (neighbours previews only); optionally three threads library-thumbnail the same files
meanwhile. Before = `c2bfe49` (one global lock, a cancel kills and respawns the helper); after =
this branch.

| Scenario | Before | After |
|---|---|---|
| Key every 40 ms | 7 of 50 current images shown, median 90.4 ms, 4 helper processes | 22 of 50, median 36.5 ms, 1 helper process |
| Key every 40 ms + 3 thumbnail threads | 29 of 50, median 178.4 ms, p95 560.3 ms, last image 1057 ms, 36 helper processes | 18 of 50, median 37.7 ms, p95 48.8 ms, last image 48.8 ms, 1 helper process |
| Key every 150 ms + 3 thumbnail threads | 43 of 50, median 134.4 ms, p95 260.1 ms, 8 helper processes | 50 of 50, median 32.3 ms, p95 61.6 ms, 1 helper process |

Caveat: in the old code `helper_pid()` took the same global lock a running request held, so the
benchmark's own key loop stalled and its real cadence was slower than 40 ms: the "before" counts of
images shown are not comparable. The comparable numbers are the latency, the last image and the
number of helper processes (the old code respawned the helper on nearly every cancel).

"Shown" counts the current images whose preview arrived before the next key press cancelled them
(40 ms is faster than one preview decode of ~30 ms plus the neighbour already running, which is not
pre-empted: `ponytail:` in `client.rs`). The last image after the final key press arrives within 49
ms in every case; thumbnails never touched the viewer's helper.

**Finding 12: no extra read for non-RAW files.** Every non-RAW open and thumbnail used to `stat` +
open + read 4 KiB (`sniff_file`) before the decode read the file again; RAW is now decided by the
extension and a disguised RAW is caught from the bytes the plain read already has. Nothing is read
twice for JPEG/PNG/etc. Counted (`rereview_6_…`, `decode::SOURCE_OPENS`): this process opens a JPEG
once per thumbnail and once per open, a RAW-named file zero times (the helper reads it), a DNG named
`.jpg` once. What the removed sniff cost: an open + 32-byte read of each of 2000 cached files takes
2.0 ms in total (median of 9), 1.0 µs per photo, so a 100,000-photo folder saved 0.1 s of syscalls
with warm caches; on a cold disk or a network share each sniff was a separate seek or round trip
(not measured).

**Re-review fixes (2026-12-13).**

| Metric | Before | After | Change |
|---|---|---|---|
| Next image after cancelling a running develop (24 MP, cancel 150 ms in, median of 9) | 337.0 ms (min 320.6, max 365.1) | **104.7 ms** (min 99.0, max 128.9) | −232.3 ms (−68.9 %), 3.2× faster |
| Idle helper wake-ups (2 s, all threads, context switches) | 10 (200 ms watchdog poll) | **0-2** | no polling at rest |
| RSS of a helper after a develop / after a thumbnail | 46 MB / 45 MB | 46 MB / 45 MB while in use | the helpers are **not** ~6 MB: ~91 MB for both |
| Helpers alive after 32 s idle | 2 (forever) | **0** (each exits after 30 s idle) | idle helper RAM 91 MB → 0 |
| First RAW open after the idle exit (24 MP preview) | n/a | **79.9 ms** (warm 36.8 ms) | +43 ms, once, under the 150 ms budget |

`cargo test --release -p lucidra-media --test raw_helper_perf bench_next_image_after_cancelling_a_develop bench_idle_rss_and_respawn -- --ignored --nocapture`.
The "before" of the first row is the same build with the kill-at-once switched off (the graceful
Cancel waits for the develop to end). PLAN §2 "idle RAM ≤ 80 MB" holds once the helpers have left
(30 s after the last RAW); in the 30 s after a RAW both helpers can stand at ~46 MB each on top of
the app. A develop cancelled while it runs costs the 70 ms respawn instead of the remaining develop.

## First open ("the first photo takes a while", 2026-12-13)

Owner report (installed Windows build, CI run 49069025496): the first photo of a session opens late,
later ones are fast. Spec `docs/specs/first-open.md` (AC-FO-1…4). Measured on the **cloud/dev box,
Mesa lavapipe (CPU Vulkan), release, load average 17–21 from other agents' builds** — noisy; the
shape holds, the absolute numbers do not carry to a real GPU. `cargo test --release -p lucidra-app
--test first_open_perf --test first_open -- --ignored --nocapture --test-threads=1`.

**Where the time goes** (a grainy 24 MP JPEG, 1440 × 900 window; medians of 5 runs):

| Phase | First open | Second open | Verdict |
|---|---|---|---|
| Decode pool start (5 threads) | 0.2 ms | n/a | not a cost |
| File read + header | 2.2 ms | 2.2 ms | same |
| Screen-level decode (2880 × 1800) | 72–79 ms | 74–83 ms | **no first-time penalty**: decoder, codec tables and pool are not the cause |
| Thumbnail-cache lookup | in memory (the grid drew it) | — | **unused by the Viewer before the fix**: blank stage until the decode landed |
| Viewer page, first frame without glass | 28 ms | 8–9 ms steady | +19 ms: ~11 ms is renderer-bound (text/glyph atlas, icons), ~8 ms the photo's texture upload; unchanged, out of scope |
| Glass pipeline (3 shaders, 4 pipelines) | **28.5–31.7 ms inside the frame the photo appears** | 0 | **root cause 2**; on DX12 (HLSL compile) expected several times more |
| Adapter probe (a second wgpu instance, own thread) | started on that same frame | — | moved to the warm-up |
| mpv / video | not touched | — | not a cost |

**Root cause.** (1) The Viewer opened on a blank stage and waited for the decode, ignoring the
thumbnail the grid holds on the GPU; later photos were already decoded as ±2 neighbours of the first.
(2) The glass pipeline is created on the first glass primitive, and glass needs a photo behind it,
so its shader compile stalled the very frame in which the first photo appeared.

**Fix.** (1) The grid's thumbnail travels with the click (`Effects::cover`) and is the slot's first
level (`Stage::Thumb`, no decode, no upload), replaced by the preview and screen levels; never over
a failure, never copied, not for a flipped photo. (2) One-shot idle warm-up (`warm.rs`): 1.5 s after
the window opened, in the library, the adapter probe starts and one empty glass primitive is drawn for
150 ms; skipped when glass is off, the Viewer is up, the pipeline exists, the CPU renderer or a
software adapter is in use.

| Metric (lavapipe) | Before | After | Δ | Ratio |
|---|---|---|---|---|
| First Viewer frame with glass (median of 5; same 5 runs also steady 8.5 ms) | 73.2 ms (8.6× steady) | 34.0 ms (4.0× steady) | −39.2 ms (−54 %) | 0.46× |
| …of which the pipeline compile (`STATS.pipeline_us`) | 28.5–31.7 ms inside it | 0 inside it (27–30 ms spent while idle) | moved | — |
| Click → first picture on screen, 24 MP JPEG (decode 75 + first glass frame 73; composed from the rows above) | ≈ 150 ms, blank until then | click update 0.35 ms + first frame 27 ms ≈ **28 ms**, a picture from frame 1 | ≈ −120 ms (−81 %) | ≈ 0.19× |
| Photos with no embedded preview (HEIC, WebP, PNG): blank stage time | the whole decode | none | — | — |
| Cold start, `--measure-startup`, 12 × 2 interleaved runs, median | 112.0 ms (min 106.3) | 112.6 ms (min 105.3) | +0.6 ms, noise | 1.01× ✅ |
| Idle CPU, 6 s after 4 s up (2 runs each) | 0–1 tick | 0–1 tick | none | ✅ ~0 |
| Idle RSS / threads (2 runs each) | 187–192 MB / 116 | 190–191 MB / 116 | none | ✅ |
| Binary size | 28,441,624 B | 28,474,392 B | +32 KB (+0.1 %) | ✅ (< +2 MB flag) |

The warmed first frame is still 4× a steady one on lavapipe: what is left is the first blur of the
photo's backdrop, which lavapipe rasterises on the CPU (a real GPU: sub-millisecond).
The cold-start run cannot show the warm-up (it starts 1.5 s after the window and `--measure-startup`
exits at the first frame); the idle rows are from the real app, but llvmpipe is a software
adapter, so the warm-up skips itself there (the trace prints `warm-up: skipped`): the drawing step is covered by
`ac_fo_2_the_empty_primitive_makes_the_pipeline_and_shows_nothing` and `ac_fo_4_…`.

**Only a real GPU can tell** how big the pipeline compile is on DX12 (HLSL through FXC/DXC). For the owner: `set LUCIDRA_TRACE_OPEN=1` (PowerShell `$env:LUCIDRA_TRACE_OPEN=1`), run
`lucidra.exe` from that console, open a photo from the grid, and read the `open-trace` lines on
stderr: `cover … set`, `decode job started`, `header read`, `screen level decoded`, `… level
uploaded`, `glass pipeline made … took N ms` and `first frame with the photo`. Open a photo within
the first 1.5 s: the `glass pipeline made in the frame the photo appeared` line shows right after
the first-frame line (the old behaviour: that frame paid N ms). Wait 3 s first: the line
`glass pipeline made while idle (the warm-up)` shows before the click and none at the click. Send the
`took N ms` numbers back.

### Theme crossfade (2026-12-13, `docs/specs/theme-crossfade.md` AC-TCF-6, builder; reviewer fixes)

`LUCIDRA_TCF_MEASURE=9 cargo test --release -p lucidra-app --test theme_crossfade_gpu -- --nocapture
--test-threads=1` (best of 9; the first-fade-frame figure is the best of 5 fresh changes). The app's
real library page (60 thumbnails) drawn by iced's wgpu renderer offscreen on **lavapipe** (CPU Vulkan),
release, in a shared container with a load average of 14-20 (so absolutes are noisy and a CPU
rasteriser is slow at 4K; read the ratios). Every frame includes the harness's full read-back.

| Screen | Page | Capture (once per change) | First fade frame (uploads the picture) | Steady fade frame | Page after | Held (CPU) |
|---|---|---|---|---|---|---|
| 1280 x 800, 1x | 4.7 ms | **4.2 ms** | 5.7 ms (+1.0) | 4.2-4.8 ms | 3.2 ms | 4.10 MB |
| 2560 x 1440 (1280 x 720 at 2x) | 18.5 ms | **18.6 ms** | 25.3 ms (+6.8) | 21.8-25 ms | 19.8 ms | 14.75 MB |
| 3840 x 2160, 1x | 45.4 ms | **44.8 ms** | 62.9 ms (+17.5) | 50-54 ms | 43.2 ms | 33.18 MB |

- **The capture costs about one page frame** (`Headless::screenshot` re-renders the layers into a
  texture and reads them back), on the UI thread, once. On lavapipe that is the rasteriser; a real
  GPU renders it in ~1 ms but waits for the read-back (33 MB across the bus at 4K). iced also grows
  the read-back `Vec` from empty (not ours to change). Budget at 4K on a real GPU: one frame
  longer than a normal one, once; owner to run the same command on the RTX 3090.
- **A fade frame costs the page plus the blend** of one full-screen picture: +0 to +1.5 ms at 1x
  (the page here is the cost, the picture is a textured quad per strip).
- **Quick changes:** 20 changes 20 ms apart cost **2 captures** (11.7 ms in all at 1280 x 800), not
  20. A change while a picture is awaited joins that ask; one while a fade runs does not capture
  (the running fade goes on over the newer look). Before this, each superseded ask paid a read-back.
- **No flash:** with the old look held until the picture lands, a redraw between the ask and the
  answer is the old frame pixel for pixel, and the first frame after the answer is the old frame
  (`ac_tcf_3_no_frame_shows_the_new_look_before_the_picture`). The cost is at most
  `CROSSFADE_LATE` (50 ms) of the old look on screen after the change, then instant if no picture came.
- **Idle after the fade:** the picture is freed (`has_shot()` false), `animating()` false, no frame
  subscription, 0 % CPU (asserted).

**GPU memory (corrected).** The CPU copy is freed when the fade ends, but the **GPU copy is not
returned**: iced_wgpu's raster atlas (`image/atlas.rs`, 2048 x 2048 layers of 16 MiB) grows and never
shrinks, and the strips (under 2 MiB, so uploaded in the draw) go into it. After the first fade the
session holds up to one more screen of RGBA in VRAM: about 4 MB at 1280 x 800 (inside a layer that
may already have room), up to ~33 MB (about 2 layers) at 4K, until the window closes. Measured here:
only the CPU side (lavapipe has no VRAM). Avoiding it needs a picture of 2 MiB or more (own atlas,
dropped after use) which iced uploads on a worker thread: the late-upload flash comes back. Left as
is, marked `ponytail:` (`STRIP_BYTES`, `look_fade.rs`); a custom shader primitive drawing a texture of
our own would fix both.

What the owner's real GPU adds (not measured): the capture's GPU->CPU wait, and a staging copy of
the picture in the first fade frame (sub-millisecond at 1x, a few ms at 4K).

## Timeline zoom (AC-TZ-6)

`cargo test --release -p lucidra-app --test timeline_zoom_perf -- --ignored --nocapture` (CPU renderer host, 1280 x 900,
100,000 items, ~4 years of days; "frame" = what the UI thread builds: the window view plus the grid's scroll
area, as `library_perf.rs`; drawing is on the GPU). The step rows go through `State::update(Message::Zoom(..))`:
the new layout (cached per shape), the anchor, the reflow, the thumbnail wants. 40 steps from four places in the
library, down and up through the levels. The glide rows build a frame every 16 ms for 400 ms after a step.

| Metric (budget 16 ms) | Before (Medium, no zoom) | After | Verdict |
|---|---|---|---|
| Zoom step update, 100k | n/a (no zoom) | p50 1.52 ms, p99 2.51 ms, max 2.56 ms | within budget (16%) |
| Frame while gliding, 100k | n/a | p50 0.135 ms, p99 1.25 ms, max 2.40 ms | within budget (15%) |
| Frame at rest, Medium | p50 0.094 ms, p99 0.177 ms | p50 0.094 ms (unchanged path) | same |
| Frame at rest, Large / Small / Tiny | n/a | p50 0.065 / 0.108 / 0.139 ms | within budget |
| Frame at rest, Months / Years | n/a | p50 0.206 / 0.080 ms (p99 0.28 / 0.14) | within budget |
| Idle after a glide | clock off | `animating()` false, clock off (asserted in the test) | 0 % idle held |
| Thumbnails asked after a step | visible rows only | visible rows only; Years asks the covers (6 per year) | nothing new decoded |

Honest limits: a real GPU's draw time is not in these numbers (the grid draws at most one screenful of tiles at
every level); the Windows touchpad pinch path is not measured on hardware; the first step to a level builds that
level's layout once .

## Video thumbnails (2026-12-13, `docs/specs/video-thumbnails.md` AC-VT-5, builder)

Machine: the builder's WSL2 container, **20 vCPU shared with other agents' builds (load average 9-20 during the
runs, so every number is noisy and a quiet laptop should do better)**, Ubuntu 24.04, release build,
**libmpv 0.37.0 (Ubuntu) with no GPU video decoder** (hardware decoding falls back to software here), films
from `scripts/fixtures.sh` (ffmpeg: H.264 / HEVC / VP9 / AV1 test patterns of 2-3 s). Not measured: Windows 11 +
RTX 3090 and macOS (the owner's runs; the commands are below, `grab_bench one` works on every OS).

Method. `cargo run --release -p lucidra-player --example grab_bench -- one <films>` (first grab on a new handle,
then the median of 7 on the kept handle; "first frame" = the 10 % frame accepted, "three frames" = 10 %, 25 % and
50 % all taken, the cost of a black first frame) and `-- pool <film> 3 10 33` (three threads grabbing in a loop
for 10 s, RSS and CPU sampled from /proc, then 33 s idle). The scroll rows are
`cargo test --release -p lucidra-app --test library_perf -- --ignored --nocapture ac_vt_5` (the 100k-item fling
of `ac_lib_10`, alone and then with three threads grabbing the 4K film at full tilt).

**Grab time per film** (ms, medians; one grab = open, first frame, seek, screenshot to JPEG; the decode to 320 px is excluded):

| Film | Software decoding (Settings off): new handle / first frame / three frames | Hardware decoding on (the Settings default): new handle / first frame / three frames |
|---|---|---|
| 1080p H.264 | 138 / **84** / 234 | 419 / 231 / 391 |
| 4K HEVC | 388 / **366** / 795 | 299 / 272 / 409 |
| 1080p HEVC | 101 / 91 / 247 | 177 / 173 / 226 |
| 1080p VP9 | 76 / 82 / 239 | 232 / 226 / 370 |
| 8K H.264 (3 frames) | 263 / 234 / 626 | 407 / 404 / 713 |
| 640x360 H.264, black for 4 s (30 s long) | 31 / 26 / 59 | 175 / 172 / 256 |
| 10 hours, 64x36 | 7 / 7 / 12 | 258 / 247 / 266 |

Reading. A 1080p film costs about 85 ms of one core (so 3 pool threads make ~30 a second on a busy machine:
`pool` row below), a 4K HEVC one about 370 ms (8 a second). A nearly black first frame costs the extra seeks
(+150-430 ms for the 4K and 1080p films here). **On this machine the hardware-decoding switch makes a grab
slower, not faster, for everything but 4K HEVC** (a failed probe costs ~150-250 ms per grab); on a real GPU it
is unmeasured. Decided (lead, after the review): a grab always decodes in software; the switch is for
playback.

**Pool at full tilt** (3 threads, software decoding, one film in a loop for 10 s, then idle):

| Film | Grabs/s | CPU | RSS peak (3 handles) | RSS right after | RSS 33 s idle (handles freed) | CPU while idle |
|---|---|---|---|---|---|---|
| 1080p H.264 | 31.4 | 311 % of one core | 296 MB | 296 MB | 81 MB | 0 ms in 5 s |
| 4K HEVC | 8.3 | 328 % | 679 MB | 657 MB | 67 MB | 0 ms in 5 s |

The idle 67-81 MB is libmpv and FFmpeg's code and tables, loaded at the first grab and never unloaded (a
shared, file-backed share of it): the **idle-RSS cost of a library with films is one libmpv load**, which
before this item happened only at the first play. `idle_handles` is 3 right after the load and **0** after 30 s;
the janitor thread exists only in between, so nothing ticks while idle. The handles carry 8 MiB demuxer caches,
one decode thread each (two threads: peak 334 / 986 MB), and the heap is trimmed when the last one is freed
(before the trim: 140 / 265 MB left after idle).

**Scroll while grabbing** (100,000 items, the UI thread's work per scroll step, 2,000 steps, three threads
grabbing the 4K film during the second run; release):

| Metric (budget 16 ms) | Alone | While grabbing |
|---|---|---|
| Scroll update | p50 0.001, p99 0.006, max 1.113 ms | p50 0.001, p99 0.007, max 0.045 ms |
| View build | p50 0.086, p99 0.239, max 0.887 ms | p50 0.092, p99 0.240, max 4.266 ms |

Unchanged within noise (the one 4.3 ms maximum is a single step on an oversubscribed machine, a quarter of
the frame budget). Not measured: a real GPU's draw time and a real scroll with the compositor (nothing here
touches them: a frame arrives as a thumbnail like a photo's).

**Cost of the JPEG hop** (mpv writes a JPEG, the library decodes it DCT-scaled to 320 px): the encode is inside
the grab times above; the decode was not timed separately (the same `thumb::from_bytes` path as a photo cover,
docs/perf.md "Library - thumbnails"). If the grab ever needs to be faster, `screenshot-raw` through
`mpv_command_node` skips both (ponytail in the spec); not worth it before a number says so.

### Video thumbnails after the review (2026-12-13): the grab in a helper process (ADR 0018)

Same machine and method as above (noisy shared box; release; software decoding, now the only mode). The in-process
column is the engine called directly (`grab_bench` without `LUCIDRA_BENCH_CHILD`), the helper column is what the
app does (`LUCIDRA_BENCH_CHILD=target/release/lucidra-grab`). Commands: `grab_bench one <films>` and
`grab_bench pool <film> 3 8 34`.

| Film | In process: new handle / first frame / three frames (ms) | Through the helper: new handle / first frame / three frames (ms) |
|---|---|---|
| 1080p H.264 | 144 / 82 / 228 | 215 / 102 / 380 |
| 4K HEVC | 392 / 346 / 745 | 395 / 383 / 891 |
| 8K H.264 | 234 / 236 / 745 | 241 / 208 / 608 |

Reading. The helper adds about 20 ms to a grab (a pipe round trip and one JPEG copy; +24 % at 1080p, +11 % at 4K,
none at 8K where it is noise), 70 ms once per child (the spawn: first handle 144 → 215 ms). The three-frame column
is the cost of a nearly black first frame: each rejected frame also costs the 40 ms the child waits for the app's
verdict, so 228 → 380 ms at 1080p (a good first frame, the usual case, pays nothing).

Pool of 3 threads, one film in a loop for 8 s, in the SAME session (the box was quieter than for the first
run, so these supersede the 31.7 / 28.9 pair: the earlier -9 % was noise). "grab_bench RSS" is the resident size of
the `grab_bench` process, which stands in for the app (it holds nothing but the bench loop and the library
crates; the real app's idle number is a separate measurement, not made here); the helpers' columns are summed
over the three children.

| Pool of 3, one film in a loop | Grabs/s | grab_bench CPU | Helpers' CPU | grab_bench RSS peak / after | Helpers' RSS peak |
|---|---|---|---|---|---|
| 1080p, in process | 35.9 | 332 % of one core | none | 302 / 279 MB | none |
| 1080p, helpers | 36.1 | 1 % | 332 % | **3 / 3 MB** | 429 MB |
| 4K HEVC, in process | 8.3 | 316 % | none | 654 / 590 MB | none |
| 4K HEVC, helpers | 8.2 | 0 % | 323 % | **3 / 4 MB** | 791 MB |

Reading. The work moved, it did not grow: the same grabs per second for the same total CPU (the pipe and the
JPEG copy are inside the noise). What changed is where the memory and the CPU sit and for how long: the
process that holds the UI no longer holds libmpv.

Idle (34 s after the last grab): `grab_bench` RSS **3 MB**, helpers alive **0**, CPU 0 ms in 5 s (in process: 67-81 MB
resident for the rest of the session, +58 MB after one grab and +144 MB after a mixed run in the break round).
After 500 scrolled films (a third cancelled at once, 99 unplayable): **0 frame files left** (was 94 files,
54 MB), the bench's file descriptors 7 against 4 at the start (one idle pipe per child, bounded by the three).

## Song covers (AC-SC-4, branch `feat/song-covers`)

Release build, CPU side, this machine. 10,000 songs; All songs builds only the rows on screen and a screen
around them (24 to 37 rows).

`cargo test --release -p lucidra-app --test song_covers_perf -- --ignored --nocapture` (a frame = one `view` plus
one layout, best of 30; "plain tiles" is what All songs drew before this change, "with covers" has the 80 px row
textures in the rows):

| Metric (budget 16 ms) | Before (plain tiles) | After (covers) | Verdict |
|---|---|---|---|
| Frame, 10k songs, list at the top (24 rows) | 0.42 ms | 0.40 ms | within budget (2.5 %), no change |
| Frame, scrolled to the middle (37 rows) | 0.56 ms | 0.49 ms | same |
| Frame, scrolled to the end (24 rows) | 0.40 ms | 0.38 ms | same |
| Asking for the covers after a scroll step | n/a | 0.012 ms (window arithmetic, a hash-set diff, the pool's jobs) | negligible |

`cargo test --release -p lucidra-library --test song_covers_perf -- --ignored --nocapture` (10,000 songs in 500
album folders of 20, one 600 x 600 JPEG `Folder.jpg` each, one thread; the app runs three):

| Metric | Result |
|---|---|
| Directory reads | **500 for 10,000 songs** (one per folder; 0 on the second pass) |
| A cover made (embedded probe, folder art, decode 600 px to 320 px, JPEG write) | 3.2 ms a song (32.3 s for all 10,000, once, on pool threads) |
| A cover read back from the thumbnail cache | 0.136 ms a song |
| Texture per row | 80 x 80 RGBA = 25 KB (the 320 px thumbnail would be 400 KB: the rows shrink it on the worker) |

Only the rows on screen and a screen around are asked (about 40 songs: roughly 40 ms of pool work spread over
three threads on a cold cache, none on a warm one); scrolled-away asks are cancelled before they start. The UI
thread never reads a folder, decodes or hashes: it holds ready textures. Idle after the covers load: `fading()`
is false once the 120 ms fade ends, the frame clock stops (asserted in the library tests of the fade).

Honest limits: a real GPU's texture upload for a burst of new covers is not in these numbers (about 40 uploads of
25 KB); a network drive's directory read is slower than a local disk's (one read per folder, off the UI thread);
three songs of one album each decode the same `cover.jpg` once (their thumbnails are per song).

### Timeline last-row fill (AC-TZ-9)

`timeline_zoom_perf` with the change (100k items): zoom step p50 1.21 ms (p99 1.80), glide frame p50 0.128 ms,
Small frame p50 0.088 ms, Tiny 0.133 ms (before: 1.52 ms, 0.135 ms, 0.108 ms, 0.139 ms): unchanged within noise,
the fill adds one pass over a day's last row.

## Library search, first slice (2026-12-13)

Where: this Linux container (WSL2, shared CPUs), release build, a generated 100,000-item catalog
(images, films, songs; years 2017-2025, places in the paths, a few cameras, song artists and albums; no tags: the index's `tags` column is empty in this slice). Command:
`cargo test --release -p lucidra-library --test search_perf -- --ignored --nocapture`.
Budget: ≤ 50 ms to first results (PLAN.md §2). The measure is the search thread's own work for
the first page of 300 (FTS5 / SQL, then the ids mapped to catalog items), p95 of repeated runs.

| Query kind | p95 first page |
|---|---|
| the very first search (builds the id map) | 6.8 ms |
| free text (words, prefixes) | 3.1 – 6.2 ms |
| `type:` / `ext:` | 7.2 / 8.1 ms |
| `year:` / `date:` range | 4.8 / 4.8 ms |
| `orient:` / `ratio:` / `is:ultrawide` | 5.8 / 5.4 / 6.2 ms |
| `res:` / `w:` `h:` | 8.7 / 6.4 ms |
| `camera:` / `artist:` `album:` | 7.8 / 6.5 ms |
| `duration:` / `size:` | 4.9 / 4.1 ms |
| negation / `OR` | 3.5 / 7.2 ms |
| `in:` (a folder) | 20.8 ms |
| broad: `type:image` / `in:/lib` | 39.3 / 40.8 ms |
| broad: `-in:"/lib/2020/Petra"` | 37.1 ms |
| broad: `type:image OR type:video OR type:audio` | 24.4 ms |
| broad: `in:Petra` (a bare folder name) | 25.9 ms |

The whole answer (every match, second phase) is 4 – 20 ms at p50; the slowest is `res:>=4k` at
63 ms (it matches a large share of the library). All first pages are under the 50 ms budget; the broad queries (most of the library matches, so the date sort has the most rows) are the closest, 37 – 41 ms. Re-measured after the review fixes (the date now comes from the path row, one index row per asset from all its paths): within 1 ms of the first run except `in:` (22.3 -> 20.8 ms).

### What the UI thread pays for a 100,000-match answer (2026-12-13)

`cargo test --release -p lucidra-app --test search_perf -- --ignored --nocapture` (taking the answer into the state: day sections, caches reset; then the first grid layout):

| | release p50 | debug p50 |
|---|---|---|
| answer taken (sectioning) | 0.61 ms | 2.4 ms |
| first grid layout | 1.08 ms | 4.6 ms |

The review measured 13 – 17 ms for the sectioning (probably a debug build); in release it is far under a frame, so it stays on the UI thread (marked `ponytail:` in `library/search.rs`) and moves to the search thread if it ever passes 8 ms.

## HEIC through the OS decoder (spec HC, ADR 0020)

A 4032 × 3024 (12 MP) HEIC, measured by `ac_hc_6_perf_of_a_12_megapixel_heic` (release build; header
= container parse, no decoder; "screen level" is what the first frame costs; Linux numbers from a
20-thread dev machine, libheif 1.23 + libde265, a noisy synthetic file of 7.2 MB, harder than an
iPhone's ~2 MB):

| OS | Header | Screen level (first frame, 2560 × 1440 stage) | Full level | Source |
|---|---|---|---|---|
| Linux (libheif, 3 runs) | 0.00 ms | 675–686 ms (decodes whole, then halved) | 651 ms | local |
| macOS (ImageIO, GitHub `macos-latest` runner, 3.5 MB file made by `sips`, one run) | 0.02 ms | 1534 ms (first call: includes ImageIO start-up; scaled to 1920 × 1440) | 1195 ms | CI run 49222189373 |
| Windows (WIC) | 0.0x ms | not measurable: the runner's HEIF codec cannot initialise HEVC (`0x88982F8B`, reported as the missing HEVC extension) | — | CI run 49222189373 |

Not within the 150 ms first-frame budget on Linux: libde265 decodes HEVC at about 20 MP/s on one
thread. The decode runs off the UI thread with a ticket, so the UI never blocks and a step away
cancels it, but the photo shows after ~0.7 s. The fix is the HEIF `thmb` thumbnail as the first
frame (listed as a `ponytail:` debt in ADR 0020), not done in this PR.

### HEIC first frame: the `thmb` thumbnail (review round, ADR 0020 §9)

Before = the screen-level decode was the first frame; after = the file's own thumbnail (320 px)
decodes first. Same 12 MP, 7.1 MB noisy synthetic file (`scripts/make-heic-thumbnail-fixture.py
out.heic 4032 3024 320`), Linux, libheif 1.23 + libde265, release, 3 runs
(`ac_hc_6_thumbnail_time_against_the_screen_level`):

| | Before (first frame) | After (first frame) | Δ | Ratio |
|---|---|---|---|---|
| Linux, Viewer first frame | 575–587 ms | 3.8–4.4 ms | −572 to −583 ms (−99 %) | ≈ 0.007× |
| Linux, library tile (a thumbnail of ≥ 320 px covers it) | 651 ms full decode | 3.8–4.4 ms | −99 % | ≈ 0.007× |

macOS (CI run 49358543389): the `sips`-made file has no `thmb` item (`thumbnail None 0.1 ms`), so
the ImageIO thumbnail path is covered only by the committed fixture test and not timed; screen
level 1798 ms, full 1566 ms on the runner. Windows: no HEVC on the runner, not measurable.
## Colour profiles (ICC to sRGB, 2026-12-14, spec CM)

`cargo run --release -p lucidra-media --example icc_bench -- <dir> 31`: one 6000 x 4000 camera-like JPEG, with and
without an embedded Display P3 profile (same encoder), WSL2 Linux, median of 31, transform cache warm.

| | no profile | Display P3 | added |
|---|---|---|---|
| screen level (2560 x 1440 stage) | 150 - 155 ms | 153 - 156 ms | 1 - 3 ms (≈ 2 %) |
| full level (24 MP), converter on 1 thread | 262 - 264 ms | 292 - 294 ms | 27 - 31 ms (10 - 12 %) |
| full level (24 MP), converter on 4 threads (shipped) | 266 ms | 271 ms | 5 ms (≈ 2 %) |
| converter alone, 24 MP | | 7.7 ms (3,100 MP/s) | 1 thread: 28 ms (860 MP/s) |

Target (AC-CM-3) <= 10 % of the decode: met. An image without a profile or with an sRGB one pays one marker walk
(JPEG) and a cached lookup. Transform build, once per profile: under 1 ms for matrix profiles.

## Media keys and OS now-playing panel (2026-12-15, `docs/specs/media-keys.md`)

Where: Linux dev machine (x86-64), release builds of `44ef48b` (`claude/sleepy-cannon-e4uhiu`, before)
and `feat/media-keys` (after, native `zbus` MPRIS on Linux, `souvlaki` on Windows/macOS only).

| Metric | Before | After | Change | Ratio | Notes |
|---|---|---|---|---|---|
| Binary size, stripped x86-64 Linux (`lucidra`) | 34,293,400 B | 34,813,208 B | +519,808 B (+1.52 %) | 1.015× | ✅ well under the +2 MB flag; `zbus` `blocking-api` + native MPRIS + controller/UI; zero new Linux crates (`pollster 1.0.3` removed) |
| Idle wake-ups while paused with MPRIS registered, 10 s (`dbus-run-session -- cargo test -p lucidra-platform --test os_media review_mk_3 -- --ignored --nocapture`) | ~1,000 / 10 s (`souvlaki` `recv_timeout(10ms)` polling); 20 / 10 s (`zbus` `Builder::session()` `blocking-1` pool) | **0** across **all** non-test threads (`lucidra-os-media`: 0, `async-io`: 0, `zbus::Connection`: 0; no `blocking-1` thread created) | −100 % | — | ✅ target 0 met; connecting via `std::os::unix::net::UnixStream` + `Builder::async_io_unix_stream` eliminates the `blocking` pool thread completely |
| Idle wake-ups after unregister, 10 s (same test) | 20 / 10 s (`blocking-1` pool thread) | **0** across **all** non-test threads (`lucidra-os-media`: 0, `async-io`: 0; `zbus::Connection` exited) | −100 % | — | ✅ target 0 met |

## Set as wallpaper (2026-12-15, spec WP review 5)

The copy of a 24 MP photo (6000 x 4000 JPEG, a synthetic two-colour picture) cut for the screen, release build, Linux (WSL),
one room per process, the fixture made beforehand (`LUCIDRA_WP_ROOM=<w>x<h> cargo test -p lucidra-media --release --lib
perf_wp -- --ignored --nocapture`; the second run measures). Wall time of `write_copy` (decode, cut, q92 encode, write) and the
process's peak RSS (`VmHWM`).

| Screen | Before (Lanczos3 `imageops::resize` after the DCT level) | After (the library's `halve_to`: halve, then one streaming area step) |
|---|---|---|
| 4K (3840 x 2160, cut 3840 x 2560) | 400 ms, 277 MB | 207 ms, 98 MB (-48 % time, -65 % RSS, 1.9x faster) |
| 1080p (1920 x 1080, cut 1920 x 1280) | 100 ms, 74 MB | 57 ms, 29 MB (-43 % time, -61 % RSS, 1.8x faster) |

The 4K "before" included 245 MB of f32 scratch inside the resize. The job runs on a worker thread, never the UI thread.

### Set as wallpaper: the cut's quality (follow-up, 2026-12-15)

The area average of the first fix aliased near 1:1 (moire on fabric and grilles). `imageops` Triangle and CatmullRom were tried
as the last step and measured with the reviewer's zone plate (6000 x 4000, `wpbench`): PSNR against the reference (higher is
better), the cut alone (decode + reduce, no JPEG encode), release, Linux, 20 cores.

| Last step (after halving only while >= 2x the target) | 4K PSNR | 4K time | 4K peak RSS | 1080p PSNR |
|---|---|---|---|---|
| Lanczos3 `imageops` (the first version) | 19.90 dB | 521 ms | 304 MB | 18.06 dB |
| area average (`halve_to`, the first fix) | 17.09 dB | 277 ms | 129 MB | 16.73 dB |
| Triangle `imageops` | 16.64 dB | 441 ms | 304 MB | 16.53 dB |
| CatmullRom `imageops` | 18.78 dB | 461 ms | 304 MB | 17.56 dB |
| **streaming Lanczos-3 (`image/resample.rs`)** | **19.90 dB** | **214 ms** | **131 MB** | **18.06 dB** |

Triangle and CatmullRom are worse than the old Lanczos and use its 245 MB f32 scratch, so neither meets the target; the new
`resample::reduce` is the same filter as `imageops` Lanczos3 (matches it to > 40 dB), holds a few rows per thread and splits the
output rows over the cores (up to 8). The whole `write_copy` (decode, cut, q92 encode, write; the source bytes are dropped before
the cut): 24 MP photo 4K **131 ms, 102 MB**, 1080p **37 ms, 30 MB**; zone plate (a 28 MB, incompressible JPEG: the decode
and the encode dominate) 4K **302 ms, 128 MB**, 1080p 168 ms, 58 MB. On a 2-core machine the cut takes about 4x longer (the
threads are the speed-up); it runs on a worker thread, never the UI's.

## Seek previews (2026-12-15, spec SP, AC-SP-5)

`cargo test --release -p lucidra-app --test seek_previews -- --nocapture` (the app's real job `seek_job`: cache check, the
shared grab helper, 160 px decode and encode, cache write, texture bytes; helper started cold by the first hover).
Linux, libmpv 0.37 software decoding, release. Budget: first preview <= 250 ms.

| Film | First (helper cold) | Warm helper, median of 5 | From cache (next session, no helper) |
|---|---|---|---|
| 1080p H.264 ultrafast, 120 s (ffmpeg testsrc2, GOP 250) | 64 ms | 17 ms | 0.2 ms |
| **1080p H.264 medium crf 22, 130 s, 784 MB (ffmpeg mandelbrot: a heavy, high-bitrate worst case), GOP 240**, 3 runs | **162-165 ms** | **127-136 ms** | **0.24-0.26 ms** |

Both are inside the 250 ms budget; the cold figure includes starting the helper and loading libmpv (~70 ms of it). (Then: a keyframe seek; see below.) Hovering costs the UI thread a message, a <= 11-slot queue
rebuild and a texture upload of 160 x 90 px; at most 64 textures (about 3.7 MB) are kept; no hover, no work (nothing is
started, no timer). The grab helper's idle exit (30 s) frees libmpv as for thumbnails. Not measured here: a real
GPU / Windows / macOS machine (the owner's runs: set `LUCIDRA_SEEK_FILM=<a film of 2 min or more>`).

### Exact seek previews (2026-12-22)

The seek is now exact (decoded from the keyframe before, one decoder thread per core for previews). Warm helper, one
grab by `frame_at` (median of 5), release, libmpv 0.37 software, 20 threads with other builds running (load ~12);
`testsrc2` H.264 veryfast. "+n s" is the distance from the keyframe.

| Film | Before (keyframe) | After +0.1 s | +5 s | +9.9 s | Cold first grab, before -> after |
|---|---|---|---|---|---|
| 1080p, GOP 10 s | 34-43 ms | 33 ms | 75 ms | 107 ms | 148 -> 172 ms |
| 4K, GOP 10 s | 128-157 ms | 102 ms | 219 ms | 334 ms | 212 -> 456 ms |
| 3840x1080, GOP 2 s (OpenCircle's shape) | 56-72 ms | 58-75 ms over the whole GOP | | | 133 -> 232 ms |

With one decoder thread (the thumbnails' setting) the 1080p / 4K worst cases were 507 / 1895 ms. `vd-lavc-skiploopfilter`,
`vd-lavc-fast` and a `scale` filter (thumbfast's options) gave no gain here. A preview has 3 s in all.

## Music page views over 10,000 songs (AC-MV-6, branch `claude/music-views`, 2026-12-15)

Linux container, CPU side (no GPU), release: `cargo test --release -p lucidra-app --test music_views_perf -- --ignored --nocapture`.
Budget: switching views <= 16 ms a frame; grouping off the UI thread.

| What | Measured |
|---|---|
| Groups of 10,008 songs (834 albums, 296 artists, three sort orders), once per catalog, on a worker thread | 11.0 ms |
| One frame (view + layout), Covers, top / middle / end | 0.40 / 0.51 / 0.24 ms |
| Songs (sortable header), top / middle / end | 0.45 / 0.57 / 0.63 ms |
| Artists, top / middle / end | 0.42 / 0.15 / 0.16 ms |

Worst 0.63 ms against 16 ms: only the grid rows on screen and a screen around them are built. Covers: only those tiles are
asked (unit test: under 120 of 1,000 albums), the ones scrolled away are cancelled. Not measured: a real GPU, hover easing
(no work at rest; frames only while it eases 200 ms).
## Thumbnail tiers (2026-12-15, spec TT, AC-TT-5)

`cargo run --release -p lucidra-library --example tier_bench -- <scratch dir>` (a 6000 x 4000 JPEG q90, 7.5 MB, gradients
with grain and a coarse checker; a 1920 x 1080 JPEG film frame, 660 KB, as the grab helper hands it over). Linux (WSL2,
shared 20 vCPU, **load average 8-9 during the runs, so every time is noisy**), release, one thread, medians; two runs
shown as first / second. Bytes are one item's cached file (JPEG q80) times 1,000: a photo with less grain than this
generator makes smaller files, a busier one larger.

| Tier (long side) | Photo made (24 MP JPEG, read + decode + fit + encode) | Cached tier read back | Cache per 1,000 photos | Film frame, app side (decode to the tier + encode) | Cache per 1,000 films | Texture in memory |
|---|---|---|---|---|---|---|
| 320 (today's) | 329 / 232 ms | 0.29 / 0.18 ms | 11.6 MB | 22.9 / 14.5 ms | 6.6 MB | 0.27 MB (320 x 213) |
| 640 | 359 / 220 ms | 1.43 / 0.76 ms | 47.8 MB | 24.7 / 17.3 ms | 22.8 MB | 1.09 MB |
| **1280** | **377 / 239 ms** | 6.83 / 3.41 ms | **156.9 MB** | 47.7 / 29.7 ms | **104.1 MB** | 4.37 MB (1280 x 853) |

Reading. **The sharp 1280 tile of a 24 MP JPEG is ready in ~240-380 ms on this loaded machine, 10-60 ms (4-16 %) more
than the 320 one**: the read and the DCT-scaled decode (1/4 here, 1/8 for the two smaller tiers) dominate, the tier only
changes the last shrink and the encode. A 1080p film: the helper's grab is the same for every tier (about 85 ms of one
core, "Video thumbnails" above; libmpv is not installed in this container, so the grab was not re-timed), so the sharp tile is
about **grab 85 ms + 30-48 ms = ~115-135 ms**, against ~100 ms for the 320 one. A tile that needs a tier shows the best
smaller tier of the same file from the disk at once (0.2-3 ms) while the sharp one is made, and the embedded preview /
placeholder when nothing is cached. Cache: a 1280 file costs 13x a 320 one, but only the tiles that were on screen
at a size that needs it ever get one (zoomed in, the Videos page, a high-DPI screen); the existing trim (oldest first, the
Settings cap) and Clear cover all three folders. Memory: the grid's 48 MB budget counts real bytes; a 1280 texture is
4.4 MB, so the ~6 tiles of a zoomed-in screen hold ~26 MB, pinned like the rest of the screen. Not measured: Windows /
macOS, a real GPU upload of the 1280 texture, a 1080p grab with libmpv (the owner's runs).

## Music filters (2026-12-15, spec MF, AC-MF-4)

`cargo test --release -p lucidra-app --test music_filter_perf -- --ignored --nocapture`: the filter's whole job as the worker
runs it (`music_filter::run`: the matching songs and, with a chip open, its checklist with counts) over 10,000 songs in 1,000
folders (800 artists, 1,000 albums, 24 genres, 60 years, 4 formats, one song in twenty with no tags). Linux (WSL2, shared
vCPUs, noisy), release, median of 25 runs. Budget 16 ms; it runs on a worker (`jobs::blocking`), the list keeps showing the
last answer until the new one comes, so nothing here is on the UI thread.

| Filter | Songs left | ms |
|---|---|---|
| One word (`number 77`, title / artist / album / file name) | 361 | 0.43 |
| Words that match nothing | 0 | 0.29 |
| One artist | 13 | 0.03 |
| 3 artists + years 1960-1999 + mp3 | 9 | 0.05 |
| One folder | 10 | 0.11 |
| Genre + the checklist of albums (counts under the genre) | 417 | 0.15 |
| Years 1970-1989 + word + the checklist of artists | 3,173 | 0.29 |
| Nothing picked + the checklist of folders | 10,000 | 0.36 |

**Worst median 0.43 ms against 16 ms (about 2.7 % of the budget).** A pass is one compare per song (no allocation for ASCII
words and picks; a lower-cased copy only for a non-ASCII compare), the checklist one more pass with a hash of the values.
The 10,000-song list itself still draws only the rows on screen (`songs::window`, spec SC): a filter changes the number of
rows, not the cost of a frame. Not measured: 100k songs (extrapolates to about 4 ms), Windows / macOS.
## Viewer — animated GIF / WebP / APNG (2026-12-14)

Command: `cargo test -p lucidra-app --test animated review_an_10 -- --nocapture` (debug build, Linux container, generated 100-frame 1920 × 1080 GIF streamed through the real `Viewer::pool()` → `mpsc` channel → `Done::Anim` → `Msg::Allocated` → `motion::once` timer pipeline).

| Metric | Measured | Budget |
|---|---|---|
| Per-frame UI tick while playing (median over 100 frames, real pool) | 0.005 ms (5 µs) | ≤ 2 ms |
| Wake-ups per frame (`motion::once` + batched refill, `review2_an_5`) | 2.33 app messages / frame (1 timer + 1 `Allocated` + 0.33 batched `AnimDone::Frames`; 62.5 Hz clock off; down from ~3.17–4.0) | exact timer + batched decode |
| Wake-ups per frame (round-3 `Task::batch(..).collect()` batched GPU upload, `review3_an_2`) | **2.33 → 1.54** app messages / frame (−33.9 %, 1.51× fewer; 37 msgs / 24 frames: 23 timer + 7 `AnimDone::Frames` + 7 `Msg::Allocated`) | ~1–1.5 msgs / frame |
| Wake-ups per frame (round-4 single message per decoded batch, `review3_an_2`) | **1.54 → 1.17** app messages / frame (−24.0 %, 1.32× fewer; vs round-2 2.33 → 1.17: −49.8 %, 2.00× fewer; 28 msgs / 24 frames: 23 timer + 5 `AnimDone::Frames`) | < 1.2 msgs / frame |
| Wake-ups per frame & smoothness (round-5/6: collected `image::allocate` pre-upload + half-ring refill, 1080p GIF, `--profile design`) | **Realistic 1080p (13–19 ms/frame decode):** 25 fps shows **247/250** frames (4 stalls), 50 fps shows **400/500** frames (32 stalls; single sequential decoder caps realistic 1080p at ~30 fps — marked `ponytail:` in `anim/decode.rs`). **Synthetic solid-colour 1080p (`review5_an_3_perf`):** 0 late frames at 25 & 50 fps; **1.67 msgs/frame** at 25 fps (249 timer + 87 `Done::Anim` [82 `Frames` + 5 `PassDone`] + 82 `Msg::Allocated` = 418 / 250) and **1.68 msgs/frame** at 50 fps (499 timer + 175 `Done::Anim` [165 `Frames` + 10 `PassDone`] + 165 `Msg::Allocated` = 839 / 500); small 24-frame test (`review3_an_2`): 1.54 msgs/frame | ~1.5–1.7 msgs / frame; realistic 1080p smooth up to ~30 fps |
| Resize-at-frame-12 pause (round-4 keep ring + skip redundant rewind, `review4_an_3`) | **321 ms (1080p) / 1.23 s (4K) → 0.043 ms** (43 µs; −99.99 %, ~7,500× faster; next frame shows on the very next timer interval; rename decodes 0 extra frames) | ≤ 1 frame interval |
| Flip-at-frame-12 pause (round-5 mirror buffered ring frames on worker without clearing ring, `review5_an_4`) | **~1.3 s → 0.073 ms** (73 µs; −99.99 %, ~17,800× faster; frame 13 shows on the very next timer interval) | ≤ 1 frame interval |
| Decoded-frame ring bookkeeping high-water (100 × 7.91 MiB = 791 MiB total) | 63.28 MiB (8 frames; 92.0 % less, 12.5× smaller) | ≤ 64 MiB and ≤ 8 frames |
| Process RSS / VmHWM (real pool, 100 × 1080p frames, Linux `/proc/self/status`) | RSS 40.6 → 114.3 MiB (+73.7 MiB), VmHWM 129.3 MiB (83.7 % less than 791 MiB unstreamed, 6.1× smaller) | ≤ 64 MiB ring + 32 MiB margin |
| 8192 × 8192 max-canvas animated GIF (downscaled to screen room, real playback) | RSS 283 MB while playing, peak 596 MB, ~3.7 fps (canvases > 8192 px refused with `Error::TooLarge`) | bounded within `MAX_SIDE` / 64 MiB ring |
| Timer active while paused / minimised / hidden / still image | `false` (0 wake-ups, 0 % idle CPU) | 0 % |

Notes:
- Frames decode off the UI thread on the existing `Viewer::pool()` decode pool and are downscaled to the screen size (`decode::halve_to`) before entering the ring; `AnimState::max_frames()` caps memory at `min(8 frames, 64 MiB / frame_bytes)` (0 → stays still if one screen-sized frame exceeds 64 MiB).
- `iced` 0.14 allocates a fresh `Handle` id per frame (marked `ponytail:` in `viewer/anim/update.rs`); dropping evicted `FrameEntry`s releases their `Allocation` immediately so GPU texture count stays bounded by the ring.
- Real-GPU playback smoothness and VRAM read-back on Windows/Ubuntu: pending owner manual test.

## Selection (docs/specs/selection.md, AC-SEL-8)

Command: `cargo test --release -p lucidra-app --lib ac_sel_8 -- --nocapture` (release build, Linux container, a generated 100,000-photo catalog; `select::tests::ac_sel_8_budgets_at_100k`). The same test runs in CI in a debug build with the ceilings ×10, as `grid_tests.rs:112`.

| Metric | Measured | Budget |
|---|---|---|
| Select all, 100k items | 6 ms (first draft 18 ms: the set grew while filling, now sized once) | ≤ 50 ms |
| Shift-range across the whole grid (item 0 → 99,999; item 10 → 90,000 in `ac_sel_2_range_crosses_unbuilt_rows`) | 3 ms | ≤ 50 ms |
| `reconcile` (a new catalog, a filter chip or a new search with all 100k selected) | **207 ms → 5 ms** (−97.6 %, 41× faster: one lookup per shown item, the set is rebuilt only when something dropped out) | ≤ 50 ms |
| Day counts and the bar's "N selected" | counted once per change (the cache is keyed by the selection's revision, the catalog generation, the filter and the search), formatted when the selection or the language changes: a frame counts and formats nothing (`day_counts` returns the same `Rc` twice in the test) | no per-frame allocation |
| Idle while selecting | no timer and no frame clock: `animating()` is false with a selection open (`ac_sel_8_selecting_asks_for_no_clock`); the frame clock runs only while a rectangle is held near the grid's edge | idle CPU ~0 % |
| Trashing 1,000 files | one worker thread, one catalog copy (`Catalog::without_many`, one pass) and one rescan per root, one OS-trash listing for Undo all (`restore_many`) | no per-file copy or listing |

Not measured here: the frame time of a real GPU window while 100k tiles' worth of rows scroll with a selection open (a built tile asks one hash lookup, only while selecting), Windows and macOS.
## Stable item identity (ADR 0024, 2026-12-17)

`cargo run --release -p lucidra-library --example index_bench -- 10000 <dir>`, three runs each, same box, before = `origin/main` a1c10cbb.

| Measure | Before | After | Delta | Verdict |
|---|---|---|---|---|
| First index, 10,000 files | 17,067 / 18,614 / 21,932 files/s (0.46-0.59 s) | 10,790 / 12,649 / 13,719 files/s (0.73-0.93 s) | about -35 % (file key read per file, rejoin lookups) | ✅ ≥ 2,000 files/s (PLAN §2) by 5×; slower, accepted for identity, noted for review |
| Rescan, nothing changed, 10,000 files | 214,723 / 215,635 / 277,412 files/s | 146,561 / 201,543 / 406,889 files/s | within noise | ✅ |
| Catalog load, 10,000 items | 8.3-22.6 ms median | 12.7-34.6 ms median | within noise (box load varied) | ✅ |
| Migration 4 → 5, 100,000 assets (`tests/identity_migration.rs`, opt-level 3) | n/a | 0.62 s (1.02 s unoptimised) | one-time, at first start after update | ✅ |

## Tagging helper (ADR 0022, TAG-HELPER, 2026-12-18)

Reference machine: Intel Core Ultra 7 265KF, Linux x86-64, 1 thread, release. Real model, real
`nyra-tag`, real thumbnails (`crates/lucidra-app/tests/tag_10k.rs`, `tag_helper.rs`). The
box was also running other builds during the 10k run, so the figures are an upper bound.

| Measure | Result | Budget |
|---|---|---|
| 10,000 photos, categories only: wall time, whole pipeline (320 px thumbnail from a 640 x 480 JPEG, phash, PE-Core, write) | 1,471.9 s = 24.5 min, **147.2 ms per photo** | <= 25 min, <= 150 ms median (met, with little room) |
| PE-Core embedding alone, median of 10 | 121.4 ms (tract, release) | <= 150 ms |
| tract vs ONNX Runtime embedding, the export's reference input | cosine 1.00000000 | >= 0.9999 |
| Helper peak RSS | 84.5 MiB (categories only) | <= 256 MiB with both packs |
| App process RSS growth during the 10k run (test process: library, catalog, thumbnails decoded in it) | +9.2 MiB | <= +5 MB (**over**; includes the test's own catalog and decode buffers, see the PR) |
| Index 10,000 files (small files, tagging off) | 585 ms | unchanged by this PR (the tagger starts after the scan's Idle) |
| Unchanged rescan of 10,000 files while the helper runs vs idle | 17 ms vs 92 ms | no slowdown |
| Helper gone after the queue ends | yes, within 1 s | <= 1 s |
| Stripped `nyra`, release, x86-64 Linux (the helper is its own executable, `nyra-tag`) | 36,340,248 B on `origin/main` -> **38,642,328 B** (+2.30 MB: the model download's `ureq`/`rustls`, the tag client, the tag-rules and identity code); `nyra-tag` 16,746,120 B (tract's cold crates at opt-level "s"; 53.5 MB / 60.5 MB if tract were linked into `nyra`) | <= +8 MB (met) |
| Cold start, `--measure-startup --tiny-skia`, 6 runs each | 18.6-20.1 ms on `origin/main`, 18.6-20.1 ms now | unchanged |

### Categories quality (AC-TAG-9)

Not met as specified: the evaluation set was the 41 CC0 photos the research gathered, each with one
acceptable category list, not the >= 400 labelled photos the spec asks for (no network to
build it here). At the JSON thresholds, 33 of 41 photos got at least one acceptable tag and 50 % of
all tags were acceptable; no category has 10 samples, so the rule (>= 10 samples and precision
< 0.70 hides a category) hides none. `cats::DISABLED` is empty. The measuring tool is
`ac_tag_9_category_precision_on_an_evaluation_set` (`NYRA_EVAL_CSV`); the owner's 500-photo run
decides.

## Nyra's Trash at 10,000 rows (docs/specs/trash.md, AC-TRASH-8)

Commands: `cargo test --release -p lucidra-library --test trash_events -- --nocapture` and `cargo test --release -p lucidra-app --lib ac_trash_8 -- --nocapture` (release build, Linux container, generated rows). CI runs the same tests in debug with the ceilings ×10.

| Metric | Measured | Budget |
|---|---|---|
| `Cmd::ListTrash` → `Event::TrashRows`, 10k rows, answered on the reader thread | 3-4 ms | ≤ 30 ms |
| Reconcile (`files::sweep`) over 10k rows whose trash is unreachable (two stats per row), on a worker | 5 ms | ≤ 150 ms |
| Select all / full Shift-range, 10k | < 1 ms each | ≤ 5 ms |
| Memory per row (`Row` + path + handle bytes) | 190 B (1.8 MB at 10k), over the spec's 160 B by the path and handle bytes; dropped when the page closes | ≤ 160 B |
| Idle | no timer, no watcher (`ac_trash_2_no_timer`) | ~0 % |

Not measured: reconcile with 10k items really present in an OS trash (a stat per item on a real disk), Windows, macOS; restore of 1,000 files (the OS calls dominate).

Update 2026-12-21 (800-photo set, 10 per category, `docs/research/2026-12-18-category-eval.md`):
`cats::Table::score` now applies `recommended_gating` (softmax at temperature 100, a category needs
`probability >= min_prob`). Run on the real model (320 px tier), before and after:

| Gate | tags | precision | photos with a right tag | categories failing (n >= 10, < 0.70) |
|---|---:|---:|---:|---:|
| threshold only (before) | 1840 | 0.564 | 718 | 57 |
| + softmax 0.05 | 1320 | 0.664 | 705 | 46 |
| + softmax 0.10 (chosen, `HIGH_PRECISION`) | 1148 | 0.713 | 693 | 34 |
| 0.10 + the 34 in `cats::DISABLED` | 597 | 0.839 | 435 | 0 |

The 34 disabled: animal architecture art baby beach bike bridge butterfly castle child church
cooking couple crowd desert dessert family fish fruit group_photo landscape laptop office party rain
receipt restaurant selfie shopping snow sport swimming train wedding. Fewer photos get a model tag
(435 of 800 have a right one): the rest are for the rules and the user's own tags; a better prompt
table or a `cats.2` threshold can bring categories back.
Update 2026-12-22, `cats.2` (1,960 photos: the 800, 1,036 more labelled ones and 124 pictures of
no category such as abstract art, logos, illustrations and app windows): background rows compete in
the softmax and a picture that looks most like one gets no category; one that looks most like a
screenshot gets only `screenshot`; each category has its own probability floor, fitted on half of
the set (target 0.85) and measured on the other half (975 photos):

| | tags | precision | photos with a right tag | categories on | "no category" pictures given a scene |
|---|---:|---:|---:|---:|---:|
| `cats.1` as shipped | 731 | 0.765 | 494 | 46 | 28 of 63 |
| `cats.2` | 788 | 0.864 | 607 | 62 | 3 of 63 |

A category is off below 0.70 on the held-out half (with fewer than 5 answers there it keeps its old
state: `people` on at 2 of 3, `office` off). Off: animal beach castle city cooking couple crowd
dessert family group_photo museum office party sea selfie snow sport street. On with fewer than 10
held-out positives: camping (8), receipt (6), rain (8), mosque (9). The new id re-sorts every item:
embeddings are not stored, so the cost is a first run again (about 0.14 s an item on the dev PC,
in the background). The softmax over 87 rows costs what the one over 80 did.

## Faces (People, 2026-12-22)

Measured on an Intel Core Ultra 7 265KF, Linux x86-64, release build, one thread, models YuNet static
320 and SFace fp32 (tract 0.23.11), a public-domain 320 px portrait (`crates/lucidra-tag/tests/faces_real.rs`).

| Measure | Budget | Measured |
|---|---|---|
| YuNet detect, 320 thumbnail, no face | <= 6 ms / image | 4.9 ms |
| Align + SFace per face | <= 28 ms / face | 22.8 ms |
| One image with one face, end to end in the helper (without the JPEG decode of the app side) | - | 27.8 ms, about 2,100 images a minute on one thread |
| Helper peak RSS with both models loaded | - | 117 MB (`VmHWM`, 119,660 kB) |
| Grouping pass: 1,000 new faces against 100,000 stored | <= 2 s | 1.61 s (`people_perf`, reader thread; the writer applies in batches of 256) |
| People page, 1,000 people: the whole frame (layout and draw) in the offscreen software renderer: open / scrolling p50 / p99 | <= 16 ms | 10.2 ms / 3.4 ms / 7.4 ms (`ac_people_budget_page_open_and_scroll_with_1000_people`; the element tree alone is 0.06 ms) |

The detector reads the 320 thumbnail; with a cached 640 or 1280 rendition the face is aligned and embedded from
that one (no extra detection). Calibration values still to measure on LFW and on family photos: the match margin
(0.03) and the seed size (64 px), see `docs/specs/people.md`.

### Faces calibration (2026-12-22)

Labeled Faces in the Wild (research use, downloaded for this run, never committed), the 423 people with
5 or more pictures (5,985 pictures). Embeddings made offline with the same models (ONNX Runtime, YuNet 320, SFace
fp32, 70 % score); each picture is kept at one of four sizes (250, 120, 80 and 60 px square, put in the 320 canvas
without scaling up, so the face is 125, 60, 40 and 30 px: median 39 px, p90 98 px). The grouping rule is the
library's own `assign_with` (`tests/people_calibrate.rs`, `LFW_EMB=<file> cargo test --release -p lucidra-library
--test people_calibrate -- --ignored --nocapture`).

Seed size (nothing named; pairwise precision / recall over the faces grouped, people made, faces grouped):

| SEED_PX | precision | recall | people | faces grouped |
|---|---|---|---|---|
| 24 | 0.9999 | 0.9296 | 502 | 5,260 |
| 32 | 0.9999 | 0.9934 | 457 | 5,239 |
| 48 | 0.9990 | 0.9954 | 399 | 5,037 |
| **64 (kept)** | 0.9990 | 0.9961 | 370 | 4,899 |
| 80 | 0.9990 | 0.9962 | 368 | 4,894 |
| 96 | 0.9686 | 0.9986 | 288 | 4,375 |

423 real people: below 48 px a person is cut in pieces (502 people at 24 px), 64 px gives the fewest wrong
joins with 93 % of the faces grouped; 96 px starts to lose people and precision. 64 stays.

Match margin (127 people with 12 or more pictures are named from their first 4 pictures; the other 5,477 faces
are placed): 3,111 are put with the right person and 2 with a wrong one (0.06 %) at every margin from 0 to
0.12, and the same 441 stay unassigned. LFW holds no two different people close enough for the margin to
matter, so it cannot be calibrated on it: 0.03 costs nothing here and stays as the safety net; look-alike
relatives are the family-photo manual test.

### Sorting 100,000 items (2027-01-01, `docs/specs/sorting.md`)

`cargo test --release -p lucidra-app --test library_perf -- --ignored --nocapture ac_so_10` on a 4-core cloud
machine: the update a pick sends (keys, order, headings), 90 % photos and 10 % videos in one folder.

| Key | first pick | the other way |
|---|---|---|
| Date taken | 3 ms | 1 ms |
| Date modified, Size, Dimensions | 4 to 5 ms | 4 to 5 ms |
| Name | 110 ms | 9 ms |
| Quality | 13 ms | 13 ms |
| Type | 18 ms | 18 ms |
| Folder | 2 ms | 2 ms |

Names are ranked once for a catalog, which is the 110 ms; the view after a pick takes 0.1 to 0.2 ms.

With every photo measured (AC-SO-11; a later run on a machine that took 1.3 to 1.5 times as long for the other keys) Quality
takes 5 to 6 ms: the pixels a photo holds are read, not worked out from its name.

Measuring a photo takes, one at a time as Nyra does it: a 3840 × 2560 JPEG 240 to 280 ms, a WebP of that size 500 to
580 ms. So a thousand of them take about five minutes in the background, those most likely to be poor first, and only once.
