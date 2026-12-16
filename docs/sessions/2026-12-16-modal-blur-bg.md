# 2026-12-16 — the page behind Settings and Search: blurred, not hidden

Owner: "why the bg is gone completely, i said blur it, not hide it."

## Root cause
Settings and the search window share `modal::layered_blurred`. On the GPU path it stacked
`glass::veil()` (a window-sized glass quad) and a 55 % black dim over the snapshot. The veil drew the
app's normal glass face: the dark tone set luminance to 0.2 and clamped to 0.1 (50 % each), the
Tinted style pulled lightness to 0.32 (38 %), and its quad is opaque (coverage 1). Colourful covers
were crushed to a flat dark grey and the 55 % dim took them to near black. The software renderer
has no veil, so its goldens only showed the 55 % dim.

## Change
- `Material::blur_only(frost)`: the blur and nothing else (no tone, tint, bevel, rim, edge); the
  veil uses it through `glass::draw_material` (`draw` builds its material and calls it).
- `fixed::MODAL_DIM_BLURRED` = black 35 % for the blurred dialogs, on GPU and CPU alike (CPU: no
  blur, just this light dim). OLED keeps its black veil and the 55 % dim (unchanged goldens).
- One path for both dialogs: `modal::layered_blurred`.

## Cost
The snapshot is taken once when the dialog first draws, kept in the layer's widget state and reused
(retaken only after a resize); the existing test still asserts exactly one capture across 60 frames.
The veil is one quad over the cached picture: no per-frame blur work.

## Tests
- `tests/settings_blur_gpu.rs::ac_modal_bg_1_...` (GPU path, lavapipe in CI): the page strip keeps
  >= 50 % of its luma behind Settings and Search, dark and light (before 0.36 / 0.44, after 0.66).
- `tests/modal_page_visible.rs::ac_modal_bg_2_...` (software path): >= 60 % (before 0.45, after 0.65).
- Goldens regenerated (Settings pages, Search, Viewer/Player settings; Daylight + Sapphire, LTR + RTL).

## Manual check (Windows 11, real GPU)
1. Sapphire, Dark mode; Timeline with covers. Press Ctrl+K: the Timeline and sidebar are visible,
   softly blurred, a little darker; the card stands out.
2. Open Settings (Ctrl+,): same. Switch to Daylight: the page is light and recognisable.
3. OLED mode: still dark behind the dialog (as decided). Reduce transparency on: a light dim, no blur.
4. Leave the dialog open: CPU/GPU idle stays ~0 (no repaint while still).
