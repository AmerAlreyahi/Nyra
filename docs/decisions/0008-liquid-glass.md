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
