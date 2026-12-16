# Spike — Liquid Glass (real refraction) in Lucidra's iced 0.14 UI

Date: 2026-12-06. Throwaway code in `spikes/liquid-glass/` (own `[workspace]`, never imported by
crates). Research note: `docs/research/liquid-glass.md`. Owner: "let's use it and see what will
happen".

**Verdict: the port works.** liquid-rust's glass (Snell's-law bevel refraction, dispersion,
frosted blur pyramid, rim light, adaptive shadow) runs on iced 0.14's own wgpu 27 device, inside a
`shader` widget, and renders correctly headless on lavapipe and in a real iced window under Xvfb.
It looks like Apple's glass, not a gimmick, and white labels stay legible (≥ 6.7:1 worst case over
bright snow). It is **expensive per covered pixel**, so it is viable as an **optional setting for
media chrome (Viewer / Player)**, gated, with the flat panel staying the default and the reference
design. Real-GPU numbers from the owner's machines are still needed (MANUAL_TEST.md).

## 1. What was ported

liquid-rust 0.2.6 (MIT OR Apache-2.0, commit `e5558ce`) needs **wgpu 30** and **Rust 1.99**; iced
0.14 renders with **wgpu 27** and our toolchain is **1.97**. Two wgpu majors cannot share a device,
so (as for mpv, ADR 0002) the code was ported, not depended on:

| liquid-rust | Spike | Change |
|---|---|---|
| `src/shaders/glass.wgsl` (472 lines) | `src/glass/shaders/glass.wgsl` | Verbatim + 2 `LUCIDRA:` edits: an `OUT_ENCODE` override for non-sRGB targets; tint lightness follows the backdrop less (0.6 → 0.3) so a fixed `ON_ACCENT` glyph keeps contrast on the tinted play button |
| `src/shaders/pyramid.wgsl` (70) | `src/glass/shaders/pyramid.wgsl` | Verbatim + `OUT_ENCODE` in the blit |
| `src/material.rs` (presets, `resolve`) | `src/glass/material.rs` | Logic unchanged |
| `src/renderer.rs` (908) | `src/glass/renderer.rs` (781 after rustfmt) | wgpu 30 → 27 API (`multiview_mask` gone, `multiview: None`); split into `prepare(&mut)` / `encode(&)` because iced's `Primitive::render` only gets `&Pipeline`; bind groups cached by a content key (wgpu 27 views are not `Eq`). **Not ported:** `Scene`/springs/motion/touch, liquid merging of neighbouring shapes, glass-on-glass layers (second pyramid + 2 layer textures) |

No wgpu-30-only or Rust-1.99-only feature was needed: the WGSL compiled unchanged on naga 27.
Attribution: every ported file has a header; `LICENSE-liquid-rust` (MIT text) and `NOTICE` list
them. MIT/Apache-2.0 is GPL-3.0-compatible.

Lucidra's own code here: procedural backdrops (`src/backdrop.wgsl`, GPU), the chrome layout from
`docs/design` §10.2 (`src/chrome.rs`), CPU labels/contrast/PNG for the headless renderer
(`src/overlay.rs`, Inter + Lucide from `crates/lucidra-kit/assets`), the two binaries.

### Lucidra material

liquid-rust's `regular` preset is Apple's *adaptive* glass: small glass flips to a light face
over bright content, which assumes the label colour flips too. Lucidra's media chrome has white
labels (Sapphire `text`), so the spike uses `Appearance { dark: true, adapt_to_content: false }`
and a deeper dark face (`chrome::lucidra_glass`: frost 8 pt, luminosity fill 0.2 @ 50 %, darken to
0.1 @ 50 %, shadow 0.18). The play button is `Material::tinted(accent #b197ff)`. Tuned by looking
at the PNGs until the bevel visibly bends what is behind it while the face stays calm.

## 2. Screenshots (`results/`)

Same scene, 1440 × 900 pt, three backdrops; glass vs today's flat panel (`fixed::GLASS`
rgba(8,12,24,0.72) + 1 px Sapphire rim + `media::SCRIM_BOTTOM`, accent-filled play button). The
glass versions have **no scrim** (glass brings its own legibility).

| | Glass | Flat (today) |
|---|---|---|
| Bright snow (worst case for white labels) | `results/glass-alpine-1440x900.png` | `results/flat-alpine-1440x900.png` |
| Night city (dark, lights) | `results/glass-night-1440x900.png` | `results/flat-night-1440x900.png` |
| Video frame (beach) | `results/glass-video-1440x900.png` | `results/flat-video-1440x900.png` |
| 2× detail of the toolbar | `results/glass-*-2880x1800-crop.png` | `results/flat-*-2880x1800-crop.png` |
| Real iced window (Xvfb + lavapipe, `glass-demo --screenshot`) | `results/demo-window-glass-alpine.png` | — |

Full 2880 × 1800 frames are produced by the same run (git-ignored, uploaded by CI).

What to look at: in `glass-alpine-2880x1800-crop.png` the fence posts and rails **bend and
stretch into the toolbar's rim** and are softly frosted in the middle, where in the flat crop they
run sharply behind the icons. In `glass-night-*` the bokeh lights lens through the pill. The
large panel reads as a frosted dark sheet with a lit rim and refracted trees at its bottom edge.

## 3. Contrast (white `text` #f0f7ff over the chrome, measured before labels are drawn)

WCAG ratio against the median and the brightest 5 % of the background pixels behind the labels
(`chrome::contrast_regions`, identical at 1× and 2×):

| Backdrop | Where | Glass median / worst | Flat median / worst |
|---|---|---|---|
| alpine (bright snow) | toolbar | 7.3 / **6.7** : 1 | 11.2 / 10.7 : 1 |
| alpine | panel | 13.7 / 12.3 : 1 | 11.4 / 8.7 : 1 |
| night | toolbar | 15.8 / 14.7 : 1 | 18.0 / 17.3 : 1 |
| night | panel | 16.6 / 15.7 : 1 | 18.0 / 17.3 : 1 |
| video (beach) | toolbar | 9.0 / 8.8 : 1 | 13.4 / 13.0 : 1 |
| video | panel | 13.1 / 12.0 : 1 | 10.6 / 8.3 : 1 |

All pass WCAG AA (4.5:1) and AAA (7:1) except the glass toolbar over white snow (6.7:1, AA).
Glass is darker than flat on large panels (frost grows with size) and lighter on the small pill.
The face needs that tuning: an earlier, lighter dark face (darken 35 % instead of 50 %) measured
**3.0:1** on the toolbar over snow, and liquid-rust's default adaptive behaviour flips small glass
to a *light* face over bright media, which only works if the labels flip to dark too. Lucidra must
keep the dark, non-adaptive face (or flip label colours with the glass).

## 4. Cost (measured)

**Software rasterizer: lavapipe (llvmpipe, Mesa 25.2, 4 CPU cores, no GPU). Real GPUs are
10–100× faster.** Wall time per frame (encode + submit + wait), best of 40 (the container shares
its CPU with other builds; minimum is the least disturbed statistic). Full output:
`results/costs-lavapipe.txt`.

| 3 glass shapes (panel 380 × 876, pill 560 × 56, 44 round) | 1440 × 900 | 2880 × 1800 |
|---|---|---|
| Still photo: frame without glass (content → frame copy) | 3.1 ms | 17.2 ms |
| Still photo: **glass extra** (blur cached) | **+23.1 ms** | **+84.9 ms** |
| Video: frame without glass (new frame + copy) | 19.0 ms | 77.6 ms |
| Video: **glass extra** (blur rebuilt every frame) | **+29.4 ms** | **+108.4 ms** |
| → of which blur pyramid | ~6.3 ms | ~23.5 ms |
| CPU per frame (pack + upload) | < 1 µs | < 1 µs |
| Pipeline creation (once, on first use) | 56 ms | — |

Windowed (`glass-demo --measure 8`, Xvfb + lavapipe, `results/demo-measure-lavapipe.txt`), frame
p50: photo 47.9 ms glass vs 22.3 ms flat; video 71.1 ms vs 39.9 ms — the same ~+25–30 ms as
headless.

**Scaling with the number of panels** (equal 200 × 120 pt tiles, extra ms over the no-glass
frame): it is linear in the **covered area**, not in the count — one instanced draw for all.

| Tiles | 1 | 3 | 6 | 12 | 24 |
|---|---|---|---|---|---|
| 1440 × 900, photo / video | +3.2 / +6.2 | +9.3 / +10.7 | +15.8 / +18.2 | +31.5 / +36.4 | +65.2 / +69.4 |
| 2880 × 1800, photo / video | +7.2 / +8.0 | +26.9 / +37.1 | +54.7 / +67.3 | +114.8 / +127.9 | +235.6 / +257.7 |

**Passes and memory per frame**

- 1 copy (content → frame), 6–7 downsample passes (only when the content changed: video, or the
  first frame of a photo — then cached; glass can move over a still photo for free), 1 glass pass
  (one instanced draw, `4 vertices × N shapes`).
- Textures: blur pyramid `Rgba16Float`, half resolution, 6–7 mips: **3.5 MB** at 1440 × 900,
  **13.8 MB** at 2880 × 1800. Plus a **screen-sized content texture** the media is drawn into
  first (glass must sample what is behind it; iced's frame cannot be sampled): **5.2 MB / 20.7 MB**
  (RGBA8). Buffers: < 10 KB. Glass-on-glass (not ported) would add 2 more screen-sized textures
  and a second pyramid.

**Real-GPU estimate (an estimate, not a measurement).** The glass costs ~45 ns per covered pixel
on lavapipe, about 19× a plain copy of the same pixel. The quads cover ~516 k px at 1× (the panel
with its 88 px shadow margin is 84 % of it): about 7.5 full-screen copies' worth of work, mostly
texture fetches (frost = 2 B-spline lookups = 8 taps; 3× in the bevel for dispersion) plus ~300–500
ALU ops for the SDF, tone map and rim shadows. Scaling from the pass structure:

| | 1440 × 900 | 2880 × 1800 (HiDPI laptop) |
|---|---|---|
| Integrated GPU (Iris Xe / Radeon 780M class) | ~0.4–1 ms | ~1.5–4 ms |
| Discrete GPU (RTX 3060 / RX 6600 class) | ~0.1–0.3 ms | ~0.3–0.8 ms |

Against a 16.7 ms (60 Hz) frame that is fine on a discrete GPU and noticeable but affordable on an
iGPU at HiDPI during video (up to ~25 % of the frame, plus the blur rebuild, every video frame).
**Idle cost is zero:** a still photo does not redraw, so glass costs nothing until something
moves. Needs confirming on the owner's Windows 11 / Ubuntu machines (MANUAL_TEST.md).

Cheap wins if adopted (not done in the spike): smaller drop-shadow margins on large panels (the
shadow ring is ~20 % of the panel's pixels and nearly invisible over media), dispersion off (saves
2 of 3 lookups in the bevel), and skipping the glass pass on frames where neither content nor
chrome changed.

## 5. How it fits iced 0.14 (and where it does not)

- The `shader` primitive renders the **media** (here procedural; in Lucidra the decoded image or
  mpv frame, which are already our own wgpu passes — ADR 0002) into the content texture, copies it
  to the frame and draws the glass; labels and icons are ordinary iced widgets stacked on top
  (`canvas` in the demo), so text is never refracted and stays crisp.
- Glass can only refract **what our own pass drew**. It cannot refract other iced widgets (e.g.
  the library grid under a glass sidebar): iced 0.14 cannot render the widget tree into a
  texture we could sample, short of forking `iced_wgpu`. So: glass is realistic for **Viewer and
  Player chrome over media**, not for Library/Settings. For window backgrounds, the native
  materials (Windows 11 Mica/Acrylic, macOS NSVisualEffectView) remain the cheap option.
- The primitive assumes it fills the window (fragment coordinates are frame coordinates); a
  production version needs a viewport origin uniform (3 lines) for partial-window media.
- Works with sRGB surfaces (what iced picks: `Bgra8UnormSrgb` here) and, via `OUT_ENCODE`,
  non-sRGB ones.

## 6. Goldens

The kit's golden renderer is tiny-skia (CPU, no shaders), so it **cannot draw glass**. Proposal:
goldens keep the **flat fallback** (which is also what users get with the setting off, on a
software adapter, with Reduce Transparency, etc.). Glass gets its own check: this spike's
headless renderer on lavapipe in CI (`glass-render`, PNG artifacts, deterministic on one Mesa
version) — later a tolerance-based "GPU snapshot" test if glass ships.

## 7. Risks

- **wgpu drift / maintenance.** We own ~1 850 lines (≈ 570 WGSL, the rest rustfmt-expanded Rust) instead of a dependency.
  Upstream tracks wgpu 30 and moves fast (0.2.6, single author, 29★); fixes must be cherry-picked
  by hand. The WGSL is version-independent, so the next iced/wgpu bump is cheap; when iced reaches
  wgpu ≥ 30 and our MSRV ≥ 1.99, depending on the crate directly becomes an option again.
- **Performance on weak hardware** (iGPU + 4K/HiDPI + 60 fps video): real, see §4. Needs gating.
- **Legibility** depends on Lucidra's tuned dark material (a lighter face measured 3.0:1 over
  snow); Apple-style adaptive light glass needs label colours that flip with it.
- **Visual taste.** Over busy media the rim refraction is lively; over video it moves with every
  frame. The owner should judge whether it is calm enough (MANUAL_TEST.md §1).
- **Licence:** MIT OR Apache-2.0, compatible with GPL-3.0-or-later; keep `NOTICE`/licence text
  (move to `LICENSES/MIT-liquid-rust.txt` if it graduates into a crate).
- Not covered by the spike: liquid merging of neighbouring buttons, glass-on-glass (menus over the
  toolbar), springs/animations, touch glow.

## 8. Recommendation

**Viable as an optional setting, not as the default (for now).**

- Setting *Appearance → "Glass chrome over photos and videos"*, Viewer and Player only. Default
  **off** for v0.1; revisit the default after the owner's real-GPU numbers (if an iGPU at 2× stays
  under ~2 ms during video, default-on for discrete GPUs is reasonable).
- **Automatic flat fallback** (no setting needed): software adapter (`DeviceType::Cpu`:
  llvmpipe/lavapipe, WARP); OS **Reduce Transparency** / Transparency effects off (Windows
  `EnableTransparency` = 0, macOS `reduceTransparency`, GNOME high-contrast); **High Contrast**;
  **battery saver / on battery** (user-overridable); and an adaptive guard — if glass frames exceed
  the budget N times in a row, drop to flat for the session.
- Lazy-init (perf rule): pipelines and the pyramid are created on the first frame that shows glass
  (56 ms compile on lavapipe), freed when the setting is turned off.
- Goldens stay flat; flat stays the reference design in `docs/design`.
- If the owner likes it: an ADR, then a `lucidra-player`/viewer-side `glass` module from this
  port (+ viewport origin, shadow-margin trim, perf numbers in `docs/perf.md`).

## 9. Run it

```sh
cd spikes/liquid-glass
cargo run --release --bin glass-render -- --scales 1,2            # PNGs + contrast -> results/
cargo run --release --bin glass-render -- --scales 1,2 --measure  # + costs (report.txt/json)
cargo run --release --bin glass-demo                              # window; G = glass/flat, B = backdrop
cargo run --release --bin glass-demo -- --backdrop video --measure 8   # frame stats glass vs flat
xvfb-run -a -s '-screen 0 1440x900x24' target/release/glass-demo --exit-after 4   # headless smoke
```

CI: job `liquid_glass` in `.github/workflows/spikes.yml` builds on Windows/Ubuntu/macOS, renders
headless on Ubuntu with lavapipe (`mesa-vulkan-drivers`), runs the windowed smoke under Xvfb and
uploads PNGs, reports and binaries.

## Owner tuning (2026-12-06)

The owner liked the glass ("left is greater") and asked for "a little more blur, similar to macOS
Liquid Glass": `lucidra_glass().frost` 8 → **13 pt**, and the drop shadow under the glass removed
(Lucidra draws no shadows). Before/after: `results/frost-before-after.png`. Contrast after the change
(2×, video): toolbar 8.8:1 worst, panel 12.0:1 worst — still AAA for the panel, AA+ for the toolbar.
