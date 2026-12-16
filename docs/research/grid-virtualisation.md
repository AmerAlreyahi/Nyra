# Virtualised 100k-item grid in iced 0.14 (Spike C research)

Date: 2026-12-06 · Spike: `spikes/grid/` · Numbers: `spikes/grid/RESULTS.md`

Budget (PLAN.md §2): library grid scroll with 100k items steady at display refresh, no hitch
> 2 frames; search/filter ≤ 50 ms to first results. Rendering rule (§4.3): thumbnails in a
texture atlas to minimise draw calls; cancellation of stale thumbnail jobs (§4.2).

## What iced 0.14 offers

| Approach | How it would work | Draw calls / frame | Verdict |
|---|---|---|---|
| `scrollable` + `column`/`row`/`grid` of `image` widgets | Build widgets for all items | iced batches images through its own atlas, but layout + diff of 100k widgets every `view()` | ❌ O(n) per frame; dead at 100k |
| `scrollable` + `Space` spacers + only visible rows as widgets ("windowing" in `view()`) | `on_scroll(Viewport)` → message → app stores offset → `view()` emits top spacer, visible rows, bottom spacer; `lazy` around rows | iced's image pipeline: one atlas (2048² layers, `iced_wgpu::image::atlas`), few draw calls | ⚠️ works, but: one frame of latency (scroll → message → view), widget tree churn on fast flings, no control over upload budget, eviction or VRAM; `image::Handle` per thumbnail re-uploads on handle change |
| `canvas` with `Frame::draw_image` | Draw visible thumbnails into a canvas frame each scroll | goes through the same image pipeline; geometry cache invalidated every scroll frame | ⚠️ simpler than widgets, same lack of atlas control |
| `sensor` widget (new in 0.14: "messages when content pops in and out of view") | Trigger loads for rows entering the viewport | — | ✅ useful helper for lazy loading in widget-based lists; not a renderer |
| **`shader` widget (custom wgpu pipeline)** — chosen for the spike | One widget for the whole grid. `Program::update` turns wheel/keys into messages; `Primitive::prepare` computes the visible range from the layout (binary search), uploads ≤ N finished thumbnails into **our** texture-array atlas, writes one instance buffer; `Primitive::draw` issues **one instanced draw** in iced's render pass (viewport/scissor already set to the widget bounds by iced_wgpu) | **1** | ✅ O(visible) per frame, explicit upload budget, LRU eviction, VRAM budget, placeholder colour when a thumb is not resident, no widget churn |

Overlay UI (selection checkboxes, hover info, date headers, the scrubbable rail) stays normal
iced widgets in a `stack` over the shader widget; they only exist for visible items.

## Spike design (what `spikes/grid/src/bin/grid.rs` does)

1. **Layout** (`spikes/grid/src/lib.rs`, no deps): items carry only an aspect ratio. Justified
   (greedy rows scaled to fill the width, last row unstretched, extreme aspects clamped 0.2–8,
   row height capped at 1.6× target) or square. Output: `Vec<Rect>` (16 B/item, 1.5 MB at 100k)
   + `Vec<Row{y,h,first}>`. Visible range = two `partition_point`s over rows.
2. **Atlas**: `texture_2d_array`, 4096² layers, 256 px cells (256 per layer), capacity
   `--atlas-cells` (default 1024 = 4 layers = 256 MB RGBA8). Thumbs are letterboxed in a cell;
   UVs per instance.
3. **Streaming**: every `--thumbs`-th item has a "real" thumbnail (5k of 100k by default, spread
   over the whole list so a fling crosses many). Worker threads (`cores − 1`) decode JPEG
   thumbnail bytes (stand-in for the on-disk `cache/thumbs/256/…` WebP/JPEG) into RGBA.
   `prepare` publishes the wanted range (visible ± one screen); a worker **drops requests whose
   item left that range before decoding** (cancellation). ≤ `--uploads-per-frame` (32) uploads
   per frame; LRU eviction of cells not drawn this frame.
4. **Measurement**: `--autoscroll --speed 4000 --exit-after N` scrolls at 4000 px/s (a fast
   fling), bouncing at the ends, and prints JSON: frame-interval p50/p95/p99/max from
   `window::frames()`, hitches > 2× p50, CPU `prepare` p50/p95/p99, uploads, evictions,
   decodes, cancellations.

## Immich (UX reference only — AGPL, no code copied)

Behaviour worth matching, from using Immich's web timeline:

- **Justified rows grouped by day**, month/day headers, row height adapts to width.
- **Scrubbable rail** on the right: month/year labels proportional to the number of assets, drag
  to jump; jump lands instantly with placeholders, thumbnails fade in.
- **Section-level virtualisation**: buckets (months) have an estimated height until their
  contents are measured, so the scrollbar is right without loading every asset. For Lucidra the
  catalog knows every asset's aspect ratio (SQLite), so exact layout of 100k is cheaper than
  estimating (0.3–0.6 ms here) — estimate only beyond ~1M or for remote sources (Phase 5).
- Thumbnail priority: visible first, then near-visible; cancelled when scrolled away.

## Risks / open points

- f32 y-coordinates: 100k justified items are 2.1–3.7 M px tall (ulp ≤ 0.25 px, fine); 1M items
  reach 37 M px (ulp 4 px) → use f64 or per-section offsets before supporting 1M.
- Atlas VRAM: 256 MB default is too much for integrated GPUs with 8 GB shared RAM next to video;
  1024 cells at 192 px (or BC7-compressed thumbs) are options. Measure on the owner's laptops.
- iced redraws only on events: the spike requests redraws while decoded thumbnails wait for
  upload (`Action::request_redraw` from `Program::update` on `RedrawRequested`). Idle = no redraw
  → 0 % CPU when nothing moves (pillar 2).
- Real frame pacing must be measured with a real GPU and vsync (CI runners only have lavapipe /
  WARP / Metal on VMs) → owner run (`spikes/grid/MANUAL_TEST.md`).
