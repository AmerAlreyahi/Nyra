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
