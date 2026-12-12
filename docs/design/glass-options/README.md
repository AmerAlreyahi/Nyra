# Liquid Glass options (2026-12-12)

The owner, after using the real glass: *"the liquid glass is actually not bad but not as we agreed
and said in the design … give me liquid glass options in design, I will pick the one I like most — I
don't want to copy Apple exactly."*

This folder holds eight glass looks, each rendered with Lucidra's real glass pipeline
(`crates/lucidra-kit/src/glass/`, wgpu on lavapipe, offscreen). They are not mockups. Pick one,
or mix them ("2's face with 1's edge"). The builder then turns the choice into
`Material::lucidra()` plus the few shader knobs listed under each option.

| File | What |
|---|---|
| `index.png` | Every option over the bright photo, the night photo and the library grid, in both themes |
| `sheet-viewer-bright.png` | Viewer over a bright photo: the title pill and captions (top), the toolbar (bottom), both themes |
| `sheet-viewer-dark.png` | The same over a night photo |
| `sheet-player-grid.png` | The floating music player over the library grid (glass over a window snapshot) |
| `sheet-menu-photo.png` | The photo's right-click menu over a sunset, both themes |
| `crops/<scene>-<theme>-o<N>-<key>-crop@2x.png` (and `-top@2x` for the Viewer) | Each option on its own, at 2× |

Row "Now" on each sheet is today's app, drawn by the same pipeline with no override. It matches
`docs/design/glass/`.

## 1. Where today's glass differs from what was agreed

There are two references. The **spike** (`spikes/liquid-glass/results/`, ADR 0008: frost 13, no
shadow, refraction at the edges) is what the ADR approved. The **design canvases** are what the owner
saw drawn in the design: `design/canvas/ContextMenus.dc.html` and `NowPlayingStudy.dc.html`,
rendered in `design/canvas/context-menus.png`. The canvases use CSS glass.

### Against the design canvas (most of the "not as agreed")

| | Design canvas | App today | Effect |
|---|---|---|---|
| Frost | CSS `blur(20px)` = Gaussian σ 20 px (the material's frost 40) | frost 13 = σ 6.5 pt; larger surfaces get up to ×1.6 (`resolve`, adaptive) | The canvas is about 3× softer; the app shows shapes through the glass |
| Face, dark | `rgba(26,29,38,0.50)` over the backdrop, after `saturate(1.35) brightness(0.86)` | luminosity fill 0.20 @ 50 % + darken to 0.10 @ 50 % (+ lift 0.02) | The canvas keeps the photo's colours, a little brighter and more saturated. The app's face is grey-brown and about 4× darker (face L 0.04 over the bright photo): a dim sheet |
| Face, light | `rgba(250,251,254,0.62)`, `saturate(1.5) brightness(1.06)` | lighten 0.55 + luminosity 0.94 @ 60 % | The canvas is pastel and takes the colour behind it. The app is milky white-green and almost colourless |
| Saturation | boosted ×1.35 / ×1.5 | reduced: the luminosity fill pulls 50–60 % toward grey | The app looks muddy over warm photos (brown over sand: `docs/design/glass/player-glass-1440x900.png`) |
| Edge | 1 px `rgba(255,255,255,0.10)` border + inset top line 24 % / bottom 5 % | refraction bevel 30 pt deep (it covers the whole 44 px bar), specular rim 0.3, inner rims 0.157, outer burn 0.2, **plus** the flat face's 1 px Sapphire hairline drawn under the glass | The canvas edge is a quiet hairline. The app's whole bar is lens, so it has no calm centre |
| Corner | menus 14 px, panels 18, pills 999 | everything 22 (`chrome::RADIUS`), menus too | The app's menus look like pills with square-ish sides; the canvas menus are tighter |

### Against the approved spike (smaller differences)

1. **Backdrop resolution.** The spike composed the media at full resolution. The app composes a
   ≤ 1024 px copy at half the window's resolution. Refracted detail at the edge is soft and smeared,
   and vertical streaks show in the frost.
2. **Bug: the outer edge reads the wrong texel.** `glass.wgsl` (outer edge burn) does
   `textureLoad(src, vec2i(p))` with full-size pixel coordinates on the **half-size** content
   texture. Over the bottom and right half of the window the read is out of bounds (zero or a
   clamped texel, depending on the backend's bounds-check policy); elsewhere it reads the colour
   from twice as far from the origin. In the renders, the darkened outer hairline is missing
   around the bottom toolbar (compare row "Now" with row 1). The probe's `edge_fix` scales the coordinate. Options 1–8 use it; "Now" does not.
   Fix for the builder: `vec2i(p * vec2f(textureDimensions(src)) * globals.viewport.zw)`.
3. **A flat hairline under the glass.** The surface draws its flat face with a 1 px rim, and the glass
   covers it only where coverage is 1. The anti-aliased edge shows a bluish ring the spike did not have.
4. **Geometry and labels.** These are not material, but they change the look. Bars are 44 px (the spike's
   toolbar was 56). Icons are `text_sub` blue-grey and actions not built yet are dimmed (the spike's were
   white). The spike's play button was accent-tinted glass; the app's is a flat accent fill.
5. The material values are otherwise identical (`Material::lucidra()` = the spike's `lucidra_glass()`
   plus the light face added on 2026-12-07). Over the same photo the dark face matches the spike.

## 2. How these were rendered

The renders come from a scratch probe outside the repo (`<scratchpad>/glassopts/`). It is a copy of
`lucidra-kit` at `ab51ea8` with a material override (`glass::probe`, diff in
`<scratchpad>/glassopts/out/kit-probe.diff`). A binary builds the scenes from the kit's own widgets:
`floating_toolbar` (toolbar, title, captions, edge buttons), `float_player`, `context_menu::card`
(Face::Glass), mock photos. It draws them with `testing::gpu::frame` (iced's wgpu renderer on
lavapipe) at 1440 × 900 and 2×. Nothing in the repo was changed.

Not exposed by the kit today, and emulated in the probe copy:

| Knob | How |
|---|---|
| Material per option | `Primitive::prepare` reads the override instead of `Material::lucidra()` |
| Saturation, brightness (CSS order: blur → saturate → brightness) | 1 new `vec4` in the GPU `Material` (176 bytes instead of 144); 4 ALU ops in `fs_glass` |
| Flat fill over the frost (the canvas's `rgba` layer) | 1 new `vec4`, a `mix` after the tone |
| Stained tint | Already in the shader (`tint`, OKLab); the kit writes zeros. The probe writes it |
| Tint from the content's average colour | `tint.x < 0` → 1 fetch of the top pyramid level at the surface's centre |
| Inner glow | 1 extra `inner_shadow` (SDF + erf) per pixel |
| Full-resolution backdrop (the spike) | Content texture at window size, compose scissor ×1 |
| `edge_fix`, `flat_rim` | See §1 |

Scenes: the bright photo is the mock "Mountains" shown at 1.5× so that ridges lie under the toolbar
(at 1× only a flat meadow does). The dark photo is the night city. For the player, the backdrop is a
≤ 1024 px snapshot of the grid, registered like `glass::snapshot` does. Today the app keeps the
player over a scrolling grid flat; see the snapshot ponytail. The menu is over a sunset.

## 3. The options

Notation: the `Material` fields; tone = `(lift, luminance, luminance_mix, lighten, darken_to,
darken)`; anything not listed = `Material::lucidra()` (refraction 0.7, depth 30, dispersion 0.2,
frost 13, splay 0.2, specular 0.3, rim 0.157, rim_shade 0.05, hairline 0, edge 0.2, no shadow,
adaptive). New knobs: `sat`, `bright`, `fill`, `tint` (OKLab L, a, b, strength), `glow` (amount,
σ pt), `full_res`, `flat_rim`.

Cost is **extra wall time per Viewer frame with glass over the same frame without** (lavapipe, 4
shared CPU cores, best of 48 frames interleaved round-robin; `costs.txt` in the scratch dir). At 1× all
options land within +5…+10 ms of each other, inside lavapipe's noise. The **2× numbers are the ones
to compare**. "Rel." is relative to Now's 2× still cost. Real GPUs are 10–100× faster (spike §4); the
ratios are what carries over.

Contrast is the label colour against the bare toolbar face (no labels drawn): median, and the worst 5 %
of the face. It is measured over the bright and the night photo, at 1×, in Sapphire, against
`text` / `text_sub`. Daylight's dark labels measure ≥ 7:1 (worst) on every option.

| # | Name | One line | 2× still / video-like | Rel. | Worst contrast (Sapphire, text / sub) |
|---|---|---|---|---|---|
| Now | App today | Dense dark sheet, half-res lens | +20.9 / +22.3 ms | 1.0× | 10.4 / 8.2 :1 |
| 1 | Approved spike | Today's material, full-res backdrop, edge fixed, no flat ring | +28.4 / +25.4 ms | 1.1–1.4× | 10.4 / 8.2 :1 |
| 2 | Design canvas | What the menus canvas draws: big soft frost, colour kept, hairline, no lens | +12.5 / +9.9 ms | **0.45–0.6×** | 8.9 / 7.0 :1 |
| 3 | Clear lens | Almost clear, strong refraction and colour fringes at the edge | +22.9 / +28.0 ms | 1.1–1.25× | 6.8 / **5.4** :1 (night) |
| 4 | Frosted pane | Heavy frost, no lens, a hairline: sandblasted glass | +15.2 / +18.3 ms | 0.7–0.8× | 8.9 / 7.0 :1 |
| 5 | Accent stained | Glass stained with the theme's accent (Sapphire #38bdf8, Daylight #60a5fa) | +23.5 / +29.5 ms | 1.1–1.3× | 12.0 / 9.4 :1 |
| 6 | Smoked, bright rim | Near-black smoked glass with a lit rim (light theme: pearl) | +24.4 / +25.0 ms | 1.1–1.2× | 16.2 / 12.7 :1 |
| 7 | Ice, inner glow | Cool blue-grey frost with a soft glow from the edge inward | +22.4 / +18.6 ms | 0.85–1.1× | 8.5 / 6.7 :1 |
| 8 | Chameleon | Each surface tinted by the average colour behind it | +21.5 / +22.0 ms | ~1.0× | 13.0 / 10.2 :1 |

GPU memory is unchanged for all options except those with `full_res` (1, 3). Their content texture is
the window's size instead of a quarter of it: +3.9 MB at 1440 × 900 1×, +15.6 MB at 2×. In those
two options the compose pass also does 4× the pixels whenever the backdrop changes (video, pan,
zoom).

Shader cost per covered pixel (why the numbers rank as they do): with refraction on, the whole
44 px bar is bevel, so each pixel takes 3 frosted lookups (dispersion) × 8 taps = 24 texture taps.
Refraction 0 (options 2 and 4) takes 1 lookup = 8 taps. That is why they are the cheapest. Glow
(7) adds one SDF evaluation. Chameleon (8) adds one fetch. Saturation, brightness, fill and tint are
a few ALU ops each.

### 1 · Approved spike

`Material::lucidra()` unchanged; `full_res` on, `edge_fix` on, `flat_rim` off.

- Pros: exactly what ADR 0008 approved. The fence and window lights bend crisply in the rim, and the
  dark edge hairline is back.
- Cons: it is still the dense, grey-brown face, so it does not answer "not as in the design". Costs
  the most memory.
- Dark and light faces as today.

### 2 · Design canvas (CSS frost; also the "minimal" option)

refraction 0, dispersion 0, frost 40 (σ 20 px), specular 0, rim 0, rim_shade 0, edge 0, hairline
0.22, adaptive off, both tones neutral (all 0); `flat_rim` on (the 1 px border).

- Dark: `sat 1.35, bright 0.86, fill rgba(26,29,38,0.50)`.
- Light: `sat 1.5, bright 1.06, fill rgba(250,251,254,0.62)`.
- Pros: what the approved canvases show. The photo's colour comes through, the face reads as glass
  rather than dimming, the edge is calm, and it is the cheapest option (about half of today's).
  Original, not Apple's lens.
- Cons: no refraction, so it is "frosted acrylic" rather than "liquid". Over a bright photo the
  dark face is lighter than today (worst 8.9:1 for `text`, 7.0:1 for `text_sub`: AAA, but the
  lowest of the safe options).

### 3 · Clear lens

refraction 1.0, depth 30, dispersion 0.35, frost 5, splay 0.25, specular 0.45, rim 0.2, rim_shade
0.06, edge 0.3; dark tone `(0.02, 0.20, 0.25, 0, 0.08, 0.40)`, light `(0, 0.95, 0.35, 0.40, 0.80,
0.05)`; `sat 1.15`; `full_res` on.

- Pros: the most "liquid". Over the night city, lights swim through the bar.
- Cons: busy behind icons. It **fails AAA** for `text_sub` over the night photo (5.4:1; bright lights
  behind the pill), and it moves with every video frame. Expensive. I would not ship it as the default.

### 4 · Frosted pane

refraction 0, dispersion 0, frost 30, splay 0.3, specular 0.12, rim 0.06, rim_shade 0, edge 0.1;
dark tone `(0.02, 0.20, 0.35, 0, 0.10, 0.45)`, light `(0, 0.95, 0.45, 0.50, 0.80, 0.05)`;
`sat 1.1`; `flat_rim` on.

- Pros: calm and legible; it hides busy photos completely behind the labels; cheap (0.7×).
- Cons: closer to today's tone-mapped face than to the canvas (it keeps today's dimming, just
  softer). It can read as plain translucent plastic.

### 5 · Accent stained

frost 16, refraction 0.6; tint dark `(L 0.32, a/b of the Sapphire accent, strength 0.38)`, light
`(L 0.92, a/b of the Daylight accent, 0.26)`.

- Pros: the glass belongs to Lucidra's colour and follows the user's accent. Distinctive, and very
  legible (12:1).
- Cons: a blue cast over every photo. That is a strong brand choice for a media viewer, where
  neutral chrome is usual. The light face is distinctly blue.

### 6 · Smoked, bright rim

frost 14, refraction 0.8, dispersion 0.25, splay 0.35, specular 0.8, rim 0.3, rim_shade 0.1,
hairline 0.25, edge 0.35; dark tone `(0, 0.08, 0.60, 0, 0.03, 0.70)`, light `(0, 0.97, 0.60, 0.70,
0.85, 0.05)`; `sat 0.8`.

- Pros: the most legible (16:1), cinematic over video, and the lit rim makes the shape read even over
  black.
- Cons: little of the photo shows through, so it is close to an opaque bar. The light face is just
  white.

### 7 · Ice, inner glow

frost 22, refraction 0.5, dispersion 0.1, specular 0.35, rim 0.1; dark tone `(0.02, 0.25, 0.40,
0, 0.12, 0.45)`, light `(0, 0.96, 0.50, 0.45, 0.80, 0.05)`; tint dark `#2a4a6b` @ 0.35, light
`#e6f3ff` @ 0.30; glow dark 0.14, light 0.18, σ 9 pt.

- Pros: soft and cool, with a gentle depth from the glow, and different from Apple's look.
- Cons: the glow makes the edges hazy rather than crisp, and the cool cast is subtle on the light face.
  Worst `text_sub` is 6.7:1 (AA, just under AAA).

### 8 · Chameleon (content tint)

frost 16, refraction 0.6; tint from the average colour under each surface: dark `(L 0.30, chroma
×1.6, strength 0.5)`, light `(L 0.93, ×1.6, 0.4)`; `sat 1.2`.

- Pros: every surface takes the photo's mood (warm over sunsets, blue over sky) while keeping a fixed,
  safe lightness. Legible (13:1).
- Cons: over video the tint drifts with the scene. It is one cheap fetch per pixel, but a
  visible "breathing" colour that some find restless. Two neighbouring surfaces can disagree in colour.

## 4. Recommendation

**Option 2 (design canvas)** as the default face. It is what the owner approved in the design, it
keeps the photo's colour, it is the calmest and it costs about half of today's glass. It is also not
Apple's look: no lens, a CSS-style frost.

If the owner misses the "liquid" edge, the best variant is **2 with a thin lens**: option 2's face
plus refraction ≈ 0.4 limited to a depth of 8–10 pt (so the bar keeps a flat, calm centre). That
variant is not rendered here; it is one more probe run if wanted.

Whatever is picked, these two changes should ship regardless of the option:

- fix the `textureLoad` edge bug (§1.2);
- leave out the flat 1 px ring under the glass where glass is drawn (§1.3), or make it the option's
  own hairline as in 2 and 4.

Options 3 (clear lens) and 6 (smoked) are the two extremes, kept for comparison. 3 fails AAA over
bright lights and 6 hides the photo.
