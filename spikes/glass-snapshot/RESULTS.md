# Spike: glass outside media — the one-time snapshot

Owner, 2026-12-12: "Glass outside media: try the one-time snapshot (spike first, measure, then
adopt if cheap)" (`docs/design/owner-decisions-2026-12-07.md`). Question: can a menu, dialog or
floating widget over the app's own surfaces (library grid, sidebar, Settings) frost what iced has
drawn behind it, on all three wgpu backends, cheaply, with idle staying idle?

Code: `src/main.rs` (throwaway, never imported). Run:
`CARGO_TARGET_DIR=../../target cargo run -- 9` (lavapipe where there is no GPU).

## How to get the frame in iced 0.14 + wgpu 27

| Option | Works? | Why |
|---|---|---|
| A shader primitive reads the target it draws into | **No** | iced configures the window surface `RENDER_ATTACHMENT` only (`iced_wgpu-0.14.0/src/window/compositor.rs:329`): no `COPY_SRC`, no `TEXTURE_BINDING`. Changing it means patching iced (ADR 0001: stock crates). |
| `iced::window::screenshot` (a `Task`) | Not for this | Renders the **last presented** frame (the menu itself would be in it once drawn), full resolution, and arrives asynchronously after the menu is already up. |
| **`Headless::screenshot` called while the floating layer draws** | **Yes** | It is pub on `iced::Renderer` (iced's own path behind `window::screenshot`): it renders the renderer's layer stack offscreen into a texture with `COPY_SRC` and reads it back. At the moment a floating layer starts drawing, that stack holds **exactly what lies behind it** (every layer drawn before it this frame). Any wgpu backend (Vulkan, D3D12, Metal, GL) — it is the renderer's normal draw into an offscreen texture. Rendered at ≤ 1024 px on its long side. |
| Re-describe the scene to the glass (grid thumbnails as quads) | Possible, not worth it | A second renderer of the app's own scene; text left out; lots of code. |
| `Renderer::present` into our own texture (GPU only) | Yes, later | Same as the screenshot without the read-back, but needs the wgpu device before the first glass is drawn. The upgrade path (ponytail in `glass/snapshot.rs`). |

The kit's glass then frosts the snapshot exactly as it frosts a photo's backdrop copy
(`glass::Source::Image`): composed at half resolution, blurred once while it is still, only the
glass quads drawn on later frames.

**Correctness:** the frame drawn around a mid-draw snapshot is **pixel-identical** outside the
menu (mean difference 0.000 Sapphire, ≤ 0.010 Daylight, the glass's 2 px outer rim) — taking the
snapshot does not disturb the rest of the frame. Glass primitives already in the stack (media
chrome) are left out of the snapshot (`glass::capturing`), so a snapshot never re-enters the glass.

## Numbers (lavapipe, debug build, 1440 × 900 mock library page, median of 9)

Frame = build + layout + draw + the harness's full read-back (compare differences, not absolutes).

| Case | Page | Flat menu | Glass: open frame (capture) | Glass: later frames | Snapshot memory |
|---|---|---|---|---|---|
| Sapphire 1×, 1024 px | 12.2 ms | 13.9 ms | 35.4 ms (4.8 ms) | 18.6 ms | 2.5 MB |
| Sapphire 1×, 512 px | 12.2 ms | 13.9 ms | 36.2 ms (2.9 ms) | 18.8 ms | 0.6 MB |
| Daylight 1×, 1024 px | 15.8 ms | 13.5 ms | 40.6 ms (6.0 ms) | 18.0 ms | 2.5 MB |
| Sapphire 2×, 1024 px | 59.5 ms | 45.0 ms | 113.7 ms (7.8 ms) | 61.8 ms | 2.5 MB |

The floating player pill over a **scrolling** grid (the backdrop moves every frame, so it must be
captured every frame): flat **24.9 ms/frame**, snapshot every frame **39.8 ms/frame** (+15 ms,
capture 5.1 ms) at 1×; 51.8 → 90.9 ms at 2×.

The same in the app (real library Timeline, 1280 × 800, `crates/lucidra-app/tests/glass_menu_gpu.rs`,
`LUCIDRA_GLASS_MEASURE=10`, best of 10):

| Theme | Page | Flat menu | Glass menu (later frames) | Open frame with capture | Capture alone |
|---|---|---|---|---|---|
| Sapphire | 13.8 ms | 14.7 ms | 21.6 ms (+6.9) | 49.2 ms | 9.3 ms |
| Daylight | 13.5 ms | 14.2 ms | 19.5 ms (+5.3) | 55.9 ms | 11.9 ms |

- **Capture:** 5–12 ms on lavapipe (a CPU rasteriser re-rendering the page at 0.8×); on a real GPU
  the same re-render is ~1 ms plus the read-back's wait. **Once per open.** The open frame also
  uploads the 2.5 MB picture and blurs the menu's region once (as a new photo does).
- **Later frames:** +5–7 ms on lavapipe = the glass quads, the same per-frame cost as the
  chrome's glass over a still photo (ADR 0008: +5.7 ms at 1×). Nothing is captured, uploaded or
  blurred again while the menu stays open (asserted).
- **Memory:** 2.5 MB picture in the layer's widget state while it is open (dropped on close) +
  its 2.5 MB GPU copy (the glass's one backdrop texture, replaced by the next backdrop).
- **Idle:** 0. The capture happens inside a draw; nothing schedules anything. A menu at rest
  does not redraw.

## Recommendation

1. **Adopt for menus (and later dialogs) over the app's surfaces.** Cheap (once per open), clean
   (iced's own public render path; no iced patch; every wgpu backend; tiny-skia, Reduce
   transparency and glass-less devices keep the flat card), and the look the context-menu board
   draws. Shipped in the kit as `glass::snapshot` (the menu layer) + `glass::frosted` (the card).
2. **Not for the floating player over the scrolling grid.** A capture per scroll frame costs
   +15 ms/frame on lavapipe (≈ +1–3 ms on a real GPU, plus a GPU→CPU wait per frame) for a 56 px
   pill. Keep its **flat frosted tint** (today's face). Option for later: capture once when the
   grid comes to rest and show the tint while it scrolls — but the glass↔tint swap at every scroll
   stop is a visible change; not recommended without the owner seeing it.
3. **Dialogs:** the same two calls (`snapshot` round the dialog layer, `frosted` round its card);
   not switched on here because the dialog card's opaque look is the approved design — owner's
   call.
4. **Later (ponytail):** render the stack straight into a glass texture (`present` into our own
   view) to drop the read-back wait and the CPU copy.

Renders: `results/menu-glass-*@1x.png` (spike page), `docs/design/glass/library-menu-*.png` (the
app's real library page: glass, flat, the fade-in frames).
