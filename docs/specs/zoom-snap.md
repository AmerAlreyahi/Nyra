# ZS — Viewer zoom snaps to Fit / Fill

- Status: spec, branch `feat/zoom-snap` (from `origin/main`). Owner goal 2026-12-17.
- Builds on `docs/specs/image-viewer.md` (`AC-VIEW-5`) and `docs/specs/motion-rest.md` (`AC-MR-4`, `AC-MR-7`).
- Test names carry the criterion: `ac_zs_<n>_…`.

## Goal

When zooming in or out in the Viewer (mouse wheel, trackpad / pinch, `+` / `−` keys and toolbar buttons), the zoom pauses gently at **Fit window** (`Mode::Fit`) and **Fill window** (`Mode::Fill`), but never blocks: continued zooming passes them cleanly.

## Acceptance criteria

- **AC-ZS-1 Snap window and targets.** Given an image open in the Viewer with valid `fit` and `fill` scales in `[MIN, MAX]`, when a zoom step (in or out) crosses a target (`Fit` or `Fill`) or lands within **±4 %** (`SNAP_WINDOW = 0.04`) of it from the approaching side, then the zoom snaps to that target (`Mode::Fit` or `Mode::Fill`), choosing the first target encountered along the zoom direction. If `fit` and `fill` are within 0.1 % of each other (matching aspect ratio or small image at 100 %), they share one snap. Starting a zoom step already at `Fit` or `Fill` (not in an active dwell) moves off it instead of re-snapping to it.
- **AC-ZS-2 Non-blocking dwell (~120 ms).** Given a zoom input just snapped to `Fit` or `Fill`, when further zoom input in the same direction arrives before **`SNAP_DWELL = 120 ms`** (`lucidra_kit::motion::ZOOM_SNAP_DWELL`) has elapsed, then the zoom holds on that snapped target without restarting any active glide. Once ≥ 120 ms has elapsed, the next zoom input in the same direction passes the target and continues zooming without getting re-caught inside the same ±4 % window. Reversing zoom direction clears the dwell immediately.
- **AC-ZS-3 Inputs and single computation site.** Snap + dwell apply identically across all Viewer zoom-step inputs: mouse-wheel notches (`Msg::Wheel` with `|notches| >= 1.0`), continuous trackpad scroll / pinch (`Msg::Wheel` with `|notches| < 1.0`), and `+` / `−` keys or toolbar buttons (`Msg::ZoomIn` / `Msg::ZoomOut`). Explicit mode picks (`0`, `Shift+0`, `1`, `2`, menu `Fit`/`Fill`/`100%`/`200%`), photo navigation, rotation, resize, and drag-pan clear any active snap state. All Viewer zoom steps pass through the single shared step path (`Viewer::zoom_step` → `zoom::Snap` / `zoom::View::apply_step`).
- **AC-ZS-4 RTL-agnostic and zero idle timers.** Snap targets, windows, and dwell behaviour are identical in LTR and RTL (`rtl = false` and `rtl = true`), and anchor on the pointer (wheel / pinch) or stage centre (`+` / `−`). Dwell checks timestamps on incoming zoom events only; no background timer, beat, or frame-clock subscription runs for zoom snapping while idle (`!gliding()`, `animating() == false`).
- **AC-ZS-5 Reduced motion and performance.** Under `motion::reduced()` (and on the CPU renderer), snapping to `Fit` or `Fill` is instant (`!gliding()`, `drawn.is_none()`, zero frame-clock ticks) while still landing accurately on `Fit` / `Fill` and respecting the 120 ms input dwell. Snap math is pure O(1) arithmetic with zero allocations per zoom event; a source-scan guard ensures no Viewer code outside `viewer/zoom.rs` computes ladder steps directly.

## Out of scope

- Video player zoom (`video/zoom.rs`: 100 %–800 %, no Fit/Fill scale target) and Library grid tile zoom (`zoom/`, discrete `Zoom` enum).
- Any new preference or Settings toggle for snap.
