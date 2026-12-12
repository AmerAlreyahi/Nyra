# Spec: glass styles (GS)

Owner decision 2026-12-12 (`docs/design/owner-decisions-2026-12-07.md` "Glass styles"): three glass
looks with a switch in Settings › Appearance — **5 Accent tinted (default)**, **1 Approved trial**
(must match the approved spike exactly; today's app does not), **6 Smoked** (the "no glass look"
choice). Options, values and renders: `docs/design/glass-options/README.md` §3 and `crops/`.
Kit: `crates/lucidra-kit/src/glass/` (`Material`, `glass.wgsl`, `gpu.rs`), ADR 0008.

## Acceptance criteria

- **AC-GS-1 Switch.** Given Settings › Appearance, there is a "Glass" choice with three options in
  this order: Tinted (default), Liquid, Smoked (labels: see open question 1; EN + AR). The choice
  is saved in `settings.toml` (`[appearance] glass = "tinted" | "liquid" | "smoked"`); a missing or
  unknown value is "never chosen": the theme's default (AC-GS-9; `tinted` except on Midnight). Changing it repaints every glass surface at once (Viewer
  toolbar / title / captions / edge buttons, Player controls card, floating player, menus) with no
  restart and no new GPU pipeline (material uniforms only).
- **AC-GS-2 Tinted = option 5.** frost 16, refraction 0.6, the rest `Material::lucidra()`; tint in
  OKLab from the **current theme's accent**: dark `(L 0.32, a/b of the accent, strength 0.38)`,
  light `(L 0.92, a/b of the accent, strength 0.26)`. Switching theme or mode re-tints at once.
  Goldens match `docs/design/glass-options/crops/*-o5-*` element by element (Sapphire, Daylight).
- **AC-GS-3 Liquid = option 1, the approved spike.** `Material::lucidra()` unchanged, full-resolution
  backdrop (content texture at window size, compose scissor ×1), the edge fix (AC-GS-5), no flat
  ring (AC-GS-6). Goldens match `crops/*-o1-*` and `spikes/liquid-glass/results/` (ADR 0008).
  The full-resolution texture is allocated only while Liquid is chosen, and freed when it is left
  (on that frame, whether or not a glass surface is drawn after it). Liquid really composes at
  window resolution: the glass's source is the screen-sized level, not the <= 1024 px copy (the
  copy stays for the other styles). Its extra memory is accepted by the owner (2026-12-12) only
  on that condition; a test fails if Liquid's frame equals the half-size one.
- **AC-GS-4 Smoked = option 6.** frost 14, refraction 0.8, dispersion 0.25, splay 0.35, specular 0.8,
  rim 0.3, rim_shade 0.1, hairline 0.25, edge 0.35; dark tone `(0, 0.08, 0.60, 0, 0.03, 0.70)`,
  light `(0, 0.97, 0.60, 0.70, 0.85, 0.05)`; saturation 0.8 (new `sat` knob, CSS order blur →
  saturate). Goldens match `crops/*-o6-*`.
- **AC-GS-5 Edge-burn bug.** The outer edge reads the content texture at the right texel:
  `vec2i(p * vec2f(textureDimensions(src)) * globals.viewport.zw)` (README §1.2). A test renders the
  bottom toolbar and checks the dark outer hairline is present along its bottom and right edges.
- **AC-GS-6 No flat ring.** Where a surface is drawn as glass, its flat face's 1 px rim is not drawn
  under it (no bluish anti-aliased ring, README §1.3); flat surfaces (Reduce transparency, CPU
  renderer, software adapter) keep their rim.
- **AC-GS-7 Fallbacks unchanged.** Reduce transparency on, `--tiny-skia`, or a software adapter: every
  style draws the flat card exactly as today.
- **AC-GS-9 Midnight's default.** Until the user chooses a glass style, Midnight renders Smoked and
  every other theme Tinted (owner 2026-12-12: keep Midnight near-black); an explicit choice wins on
  every theme. `[appearance] glass` is then absent from `settings.toml` (unset = the theme's own),
  and Settings › Appearance › Glass shows the style in use (Smoked selected on Midnight).
- **AC-GS-8 Performance.** Per-frame cost of each style vs today, measured the README way (lavapipe,
  2×, median of 48 frames per kind, a still backdrop and one that changes every frame) and on the
  owner's Windows PC (RTX 3090, DX12) with numbers in
  `docs/perf.md`; Tinted and Smoked within 1.3× of today's cost; switching styles costs no frame
  hitch (< 16 ms); no extra GPU memory except Liquid's full-resolution texture (reported).

## Differences from the renders

Goldens: `docs/design/glass-styles/` (`<scene>-<theme>-<ltr|rtl>-<style>-<crop|top>@2x.png`; made by
`LUCIDRA_GLASS_PNG=1 cargo test -p lucidra-app --test glass_styles_gpu`), and `sheet-*.png`: the
reference crop (`docs/design/glass-options/crops/`, left) beside the golden (right). Face, tint,
rim, hairline, outer edge, icons, label colours and geometry match element by element in all
three styles, both themes. What differs, and why (the owner approves each):

| Difference | Reason |
|---|---|
| Backdrop content: the Viewer shows our mock Mountains at 1.5 x fit (the probe's 1.5 x was its own photo transform); the zoom readout shows 113 %, the reference 33 % (the probe left the readout alone) | Same photo, zoom and place are not reproducible without the probe; the glass is compared on its own face, edge and tint |
| Player: the grid behind it is one composited picture of 12 mock tiles scaled to the window; the reference shows a Timeline snapshot with margins; art is another mock scene; the pill sits 4 pt lower in the crop | The player's backdrop is a window snapshot in the app; a real Timeline needs the library fixtures. The glass is the same primitive over any backdrop |
| Menu: no "Move to Trash" row (the app hides it); the RTL renders use the app's Arabic labels (Copy and Set as wallpaper are the mock's own words: the app has no such rows yet) | The reference menu was drawn with the canvas's rows; the app's photo menu has no Trash row |
| Menu: Rotate and Show in folder use the kit's `Refresh` / `FolderOpen` glyphs (reference: a rotate arrow, a closed folder); the sunset is placed differently | The reference was drawn from the design canvas's icons; the kit has no closer glyph. The photo is a different crop of the mock |
| Settings › Appearance › Glass is a three-way segmented control after Motion | The design has no row for it (new setting, spec AC-GS-1) |
| `viewer-*-rtl-*` and `menu`/`player` RTL goldens have no reference crop | The reference set is LTR only; RTL mirrors the row order and nothing else |
| The Midnight renders (Smoked by default) have no reference crop | The reference set has Sapphire and Daylight only |
| Daylight's tint takes the app's accent `#2563eb` (the reference's Daylight blue was the probe's `#60a5fa`) | The tint follows the theme's accent (AC-GS-2); the app's Daylight accent is the OpenCircle blue |
| Smoked's `sat` is applied in linear light (the probe's ALU order is not documented) | Matches the crops within a few levels; CSS `saturate()` runs in sRGB, an upgrade if the owner sees a hue shift |

## Out of scope

Options 2, 3, 4, 7, 8; per-surface styles; a custom tint colour; the snapshot glass over the library
(separate, already approved); changing bar geometry, icon colours or the play button's fill (README
§1 item 4).

## Decided by the owner (2026-12-12)

1. Labels stay **Tinted · Liquid · Smoked** (AR: ملوّن · سائل · مدخّن). Closed.
2. Midnight's default glass is Smoked, an explicit choice still wins (AC-GS-9).
3. Liquid's memory (a window-sized content texture and photo, `docs/perf.md`) is accepted only
   because it really composes at full resolution (AC-GS-3).

## Test map

| AC | Test |
|---|---|
| AC-GS-1 | settings round-trip + unknown value; app test: switching repaints, no pipeline created |
| AC-GS-2 | material from accent (both modes); goldens `glass-tinted-*` |
| AC-GS-3 | goldens `glass-liquid-*`; full-res texture freed on switch |
| AC-GS-4 | goldens `glass-smoked-*`; `sat` applied after blur |
| AC-GS-5 | edge hairline pixel test |
| AC-GS-6 | pixel test: no rim colour under glass at the AA edge |
| AC-GS-7 | flat goldens unchanged |
| AC-GS-8 | `docs/perf.md` "Glass styles" |
| AC-GS-9 | core + app tests (Midnight Smoked, a choice wins); goldens `shell-gs9-glass-midnight`, `*-midnight-*-smoked-*` |
