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
  unknown value loads as `tinted`. Changing it repaints every glass surface at once (Viewer
  toolbar / title / captions / edge buttons, Player controls card, floating player, menus) with no
  restart and no new GPU pipeline (material uniforms only).
- **AC-GS-2 Tinted = option 5.** frost 16, refraction 0.6, the rest `Material::lucidra()`; tint in
  OKLab from the **current theme's accent**: dark `(L 0.32, a/b of the accent, strength 0.38)`,
  light `(L 0.92, a/b of the accent, strength 0.26)`. Switching theme or mode re-tints at once.
  Goldens match `docs/design/glass-options/crops/*-o5-*` element by element (Sapphire, Daylight).
- **AC-GS-3 Liquid = option 1, the approved spike.** `Material::lucidra()` unchanged, full-resolution
  backdrop (content texture at window size, compose scissor ×1), the edge fix (AC-GS-5), no flat
  ring (AC-GS-6). Goldens match `crops/*-o1-*` and `spikes/liquid-glass/results/` (ADR 0008).
  The full-resolution texture is allocated only while Liquid is chosen (freed on switching away).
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
- **AC-GS-8 Performance.** Per-frame cost of each style vs today, measured the README way (lavapipe,
  2×, best of 48 interleaved) and on the owner's Windows PC (RTX 3090, DX12) with numbers in
  `docs/perf.md`; Tinted and Smoked within 1.3× of today's cost; switching styles costs no frame
  hitch (< 16 ms); no extra GPU memory except Liquid's full-resolution texture (reported).

## Out of scope

Options 2, 3, 4, 7, 8; per-surface styles; a custom tint colour; the snapshot glass over the library
(separate, already approved); changing bar geometry, icon colours or the play button's fill (README
§1 item 4).

## Open questions for the owner

1. Labels. The owner's names are "Accent tinted", "Approved trial", "Smoked"; the UI needs short
   words. Proposed: **Tinted · Liquid · Smoked** (AR: ملوّن · سائل · مدخّن). Approve or rename.
2. Liquid costs more memory (+3.9 MB at 1440 × 900 1×, +15.6 MB at 2×) and ~1.1–1.4× today's frame
   cost; acceptable as a non-default choice?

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
