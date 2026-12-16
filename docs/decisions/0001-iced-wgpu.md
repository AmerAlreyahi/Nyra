# 0001 — UI: iced 0.14 with the wgpu renderer (goldens drawn by tiny-skia)

- Status: accepted (locked decision, PLAN.md §0)
- Date: 2026-12-06

## Context

Lucidra needs smooth video, zoom/pan of huge images and a 100k-item grid. OpenCircle (the
source of our design kit) uses iced 0.14 with the **tiny-skia** CPU renderer only; its
`Cargo.toml` notes that wgpu cost ~110 MB idle RAM on WSLg against its < 40 MB target.

The cloud sessions that build Lucidra have no GPU and no display (PLAN.md §15.4), yet must verify
UI with golden snapshots.

## Decision

1. The app uses **iced 0.14 with the `wgpu` feature** (D3D12 / Vulkan / Metal, GL fallback).
2. iced keeps **tiny-skia as its fallback renderer** (iced's `renderer::fallback`). This costs
   little (it is already the kit's renderer) and gives:
   - a working app on machines where wgpu cannot create an adapter;
   - the **offscreen golden renderer**: the kit's `testing::shot` draws views headlessly with
     tiny-skia into PNGs, in CI and in GPU-less cloud sessions.
3. Goldens are therefore CPU-drawn. Kit widgets are renderer-agnostic (`iced::advanced` only, no
   tiny-skia types in widget code), so both renderers draw the same primitives; small
   antialiasing differences between them are accepted and never compared.
4. Version moves above 0.14 only after a verified spike (PLAN.md §0).

## Consequences

- Idle RAM will exceed OpenCircle's. The budget in PLAN.md §2 is ≤ 80 MB; Spike A measures the
  real number on Windows D3D12 and Linux Vulkan and records it in `docs/perf.md`. If wgpu idle
  cost is far over budget, options go to the owner (lazy GPU init, drop textures when minimised).
- Golden PNGs are compared only where the bundled Inter font is the UI font (as in OpenCircle),
  i.e. on the Linux CI runners; other OSes render but do not compare.

## Amendment 2026-12-07 — colours blend in sRGB (`web-colors`)

- Status: accepted (P0 of the owner-approved polish, `docs/design/owner-decisions-2026-12-07.md`)

**Problem.** Without iced's `web-colors` feature the wgpu renderer picks an sRGB surface and
blends alpha in linear light; tiny-skia (the goldens) and the design blend in sRGB. Every token
with alpha therefore drew 2.5–3× too strong in the real window, invisible to the gate. Measured
on the owner's Windows build, Midnight over `#090b12`: `rim` 13 % `#646569` (designed `#292b31`),
`divider` 7 % `#494b4d` (`#1a1c23`), `accent_soft` 18 % `#175773` (`#112b3b`), `text_sub`
`#abafb5` (`#858c96`) (`docs/design/research/2026-12-07-why-ms-photos-looks-better.md` §2.1).

**Decision.** The kit turns on `web-colors` (one iced feature, no new crate, no runtime cost).
iced then picks a non-sRGB surface format and packs colours unconverted, so the GPU blends as the
goldens do. A compile-time assertion in `lucidra-kit/src/lib.rs` (`SRGB_BLENDING`, on
`iced::advanced::graphics::color::GAMMA_CORRECTION`) stops any build that loses the feature, and
the test `ac_polish_1_gpu_blends_in_srgb` names it.

**What else follows the switch (checked in code, iced 0.14):**

- Text: cryoglyph's colour mode follows the same flag (`iced_wgpu/src/text.rs`): glyph coverage is
  blended in sRGB too, as on the CPU renderer.
- Images, thumbnails and cover art: the atlas textures become `Rgba8Unorm` instead of
  `Rgba8UnormSrgb` (`iced_wgpu/src/image/atlas.rs`); our pixels are display-encoded sRGB, so they
  reach the screen unchanged in both cases. Filtering when scaled now happens on encoded values
  (as browsers and tiny-skia do); the difference is below what the eye sees at our zoom steps.
- Video frames: `view/surface.rs` reads the target format (`format.is_srgb()`) and only linearises
  when the target is sRGB; with the non-sRGB target it passes mpv's display-encoded frame through
  unchanged. No code change needed; the switch is already there.
- Liquid Glass (ADR 0008) blurs on the same target: its blur now averages encoded values (what the
  web's `backdrop-filter` does), so its tuning should be checked on the owner's machines.

**Verify on a real GPU (owner, manual):** Midnight OLED, Timeline: a card edge must read
`#1a1c23 ± 2` (7 % white on `#090b12`), the selected row tint `#112737 ± 2`.
