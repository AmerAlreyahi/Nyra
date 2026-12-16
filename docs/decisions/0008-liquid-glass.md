# 0008 — Liquid Glass for media chrome

- Status: accepted by the owner, 2026-12-06 ("for sure include it"), tuned to frost 13 pt
- Evidence: `spikes/liquid-glass/RESULTS.md`, `results/glass-vs-flat.png`, `results/frost-before-after.png`

## Decision

Lucidra uses real Liquid Glass (refraction + frost, ported from liquid-rust onto iced 0.14's wgpu 27
device, MIT/Apache attribution kept) for the **floating chrome over media**: Viewer and Player
toolbars, info panel, mini player controls. Dark glass face (white labels), frost 13 pt, no drop shadow.

- **Where:** only over media drawn by Lucidra's own media pass (photo/video stage). Not over other
  iced widgets (library grid, settings) — those stay flat cards.
- **Default:** on for capable GPUs **if** the owner's real-GPU measurement stays within budget
  (≤ ~2 ms per frame at 2× during video on integrated graphics); until measured, a Settings switch
  ("Glass over photos and videos") defaults to on for discrete GPUs, off for integrated.
- **Automatic flat fallback:** software/CPU adapter; OS reduce-transparency or high-contrast; on
  battery / battery saver (user can override); glass repeatedly missing the frame budget.
- **Goldens:** the kit's CPU golden renderer cannot run shaders, so goldens show the flat fallback;
  glass is verified by the lavapipe PNG renderer in CI.
- **Cost of ownership:** ~1,850 ported lines kept in a `lucidra-glass` module; re-sync with
  liquid-rust when iced moves to a newer wgpu.

Implemented together with the Viewer (Phase 1) and Player (Phase 2) chrome.

## Amendment 2026-12-07 — implemented (owner: "real Liquid Glass, not dimming"; "standardise")

Built on `feat/chrome-and-scale` (spec `docs/specs/chrome-and-scale.md`).

- **Where it lives:** `crates/lucidra-kit/src/glass/` (not a separate crate): `material.rs`
  (liquid-rust's material + `resolve`, trimmed to what Lucidra uses), `gpu.rs` (the wgpu 27
  primitive and pipeline), `shaders/glass.wgsl` + `pyramid.wgsl` (liquid-rust, verbatim but for
  the spike's two `LUCIDRA:` edits), `shaders/compose.wgsl` (Lucidra's). Licence text:
  `LICENSES/MIT-liquid-rust.txt`. It is the one folder of the kit that names wgpu
  (`tests/architecture.rs` exempts it; ADR 0001 otherwise holds). No spike code is imported.
- **One widget:** every floating surface over media is `kit::chrome::surface` (radius 22, bars
  44 px, 1 px hairline, 12 px inset); the surface draws its flat fill, asks `glass::draw` for a
  glass primitive on top, then draws its content in a layer after it.
- **What lies behind:** iced's frame cannot be sampled, so the media stage registers its source
  while it draws (`glass::behind`, inside `glass::scope`): the Viewer's photo as a ≤ 1024 px copy
  made on the decode pool, the Player's video texture (published by the surface's `prepare`).
  The glass composes it at **half resolution** into its own content texture, builds the blur
  pyramid **only in the regions the glass samples** (with per-level margins so no stale texel is
  read), and caches both while the backdrop holds still: a still photo is blurred once; video
  recomposes its regions per new frame. Idle is idle (no redraw, no timer).
- **Material:** `Material::lucidra()` = the spike's (frost 13, no shadow, non-adaptive) plus a
  denser **light face**: the owner decided (2026-12-07) the glass face follows the theme — light
  themes get light glass with the theme's dark labels, dark themes dark glass. The Player's
  chrome stays dark (§9.4), so its glass is dark.
- **Fallbacks:** tiny-skia (goldens, `--tiny-skia`, no adapter), a device without storage buffers
  in fragment shaders (checked + pipelines made in an error scope: never a panic), and Settings ›
  Appearance › **Reduce transparency** → the flat fill. Not built (ponytail, see the spec): OS
  reduce-transparency detection, battery saver, the "misses its budget N times" guard,
  integrated/discrete GPU defaults — glass is **on by default** now (the owner asked to see it).
- **`web-colors`:** the glass computes its own colour in the shader and writes an opaque result
  inside its shape, so it looks the same with or without iced's `web-colors` feature. Only the
  flat fallback (`GLASS` 72 %, the hairlines) is a translucent iced quad and reads stronger in a
  linear-blending build; it was tuned against the sRGB-blended goldens, i.e. correct once
  `web-colors` is on (`docs/design/research/2026-12-07-why-ms-photos-looks-better.md`).
- **Cost (measured, lavapipe, `docs/perf.md`):** ~+5 ms at 1× / +14 ms at 2× per redrawn Viewer
  frame over a still photo; pipelines 56 ms once; GPU memory: content texture (¼ of the screen)
  + pyramid (≈ 3.5 MB at 1440 × 900) + the photo copy (≤ 4 MB). Real-GPU numbers: owner pending
  (`docs/manual-tests/chrome-and-scale.md`).
- **Goldens** stay flat (CPU); the glass is checked and rendered by
  `crates/lucidra-app/tests/glass_gpu.rs` on wgpu (lavapipe in CI), PNGs in `docs/design/glass/`.

## Amendment 2026-12-12 — glass outside media: the one-time snapshot (owner: "try it")

Spike: `spikes/glass-snapshot/RESULTS.md`. Code: `crates/lucidra-kit/src/glass/snapshot.rs`.

**The question.** Glass needs what lies behind it; over media the stage registers its picture, but
over the app's own surfaces (library grid, sidebar, Settings) there is nothing to register, and
iced hands no frame back.

**Options found (iced 0.14, wgpu 27):**

1. *A shader primitive reads its target:* impossible — iced configures the window surface
   `RENDER_ATTACHMENT` only (no `COPY_SRC` / `TEXTURE_BINDING`); patching iced breaks ADR 0001.
2. *`window::screenshot` task:* renders the last presented frame (with the menu already in it),
   arrives later, full size. Rejected.
3. **Mid-draw `Headless::screenshot` (chosen):** iced's own public offscreen render of its layer
   stack. When a floating layer starts drawing, the stack holds exactly what lies behind it. Taken
   **once per open** at ≤ 1024 px, kept in the layer's widget state while it is open, dropped on
   close; frosted like a photo's backdrop copy. Every wgpu backend; the rest of the frame is
   pixel-identical (measured). Glass already in the stack is left out of the snapshot.
4. *`Renderer::present` into a glass texture:* the same without the GPU→CPU read-back; needs the
   device before the first glass. The upgrade path (ponytail).
5. *Re-describing the scene to the glass:* a second renderer of the app; rejected.

**Cost (lavapipe, real library page 1280 × 800):** capture 9–12 ms **once per open** (a real GPU:
~1 ms + the read-back wait), 2.5 MB while open (+ its GPU copy); later frames +5–7 ms (the glass
quads, as over a still photo); nothing captured, uploaded or blurred again while open; idle 0.
A capture **per frame** (the floating player over a scrolling grid) costs +15 ms/frame on
lavapipe: rejected.

**Decision (builder's recommendation, pending the owner's look at
`docs/design/glass/library-menu-*.png`):**

- **Right-click menus over the app's surfaces get Liquid Glass** over the snapshot
  (`context_menu::layer` is a `glass::snapshot`; `Face::Flat` cards are `glass::frosted`). The face
  follows the theme like the chrome's. tiny-skia (goldens), Reduce transparency and glass-less
  devices keep the flat card — the goldens do not change.
- **The floating player over the grid keeps its flat frosted tint** (its backdrop moves with every
  scroll).
- **Dialogs:** the same two calls would frost them; not switched on (their opaque card is the
  approved design) — the owner's call.
- **Review fixes (2026-12-12):** glass is "available" (a surface may leave out its flat face)
  only once the device is **known** to draw it (`glass::support`, set when the pipeline is made;
  before that the glass is drawn over the flat face); a device that cannot draw it takes no
  snapshot. A **software wgpu adapter** (`DeviceType::Cpu`: lavapipe, llvmpipe, WARP) is treated
  like the CPU renderer: flat, no snapshot, no fades — found by a one-time adapter probe on its
  own thread (iced exposes no adapter information). While the window is resized under an open
  menu the card is flat; the snapshot is retaken when the size holds.
