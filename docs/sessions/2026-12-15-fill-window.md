# Session 2026-12-15 — Viewer "Fill window" (Shift+0)

Branch: `feat/fill-window` (worktree `.claude/worktrees/ag-fill`).

## What was built

- **Shared zoom math (`crates/lucidra-app/src/viewer/zoom.rs`):**
  - Reused the existing `zoom::Mode::Fill` and `zoom::fill(image, stage, sf)` (`max(win_w / img_w, win_h / img_h)`, centred, overflow cropped, pan/zoom still available afterward). Added `From<settings::ViewerZoom> for zoom::Mode`.
- **Persistence (`crates/lucidra-core/src/settings.rs`):**
  - Added `ViewerZoom` (`Fit` default, `Fill`, `Actual`) and `Viewer::zoom_mode` (lenient deserialization).
  - Synced `Viewer::default_mode` on `State::new` and persisted `settings.viewer.zoom_mode` whenever the user picks Fit, Fill, or Actual size (`Msg::Zoom`, instant `self.snap()` with no bouncy animation).
- **Menu, shortcut, i18n, `?` sheet:**
  - Added `Action::Fill` right under `Action::Fit` in `Place::ViewerImage` (`m_fill`: "Fill window" / "ملء النافذة", `Shift+0`, `Icon::Maximize2`, dimmed when already in `Mode::Fill`).
  - Wired `Key::Fill` (`Shift+0` / shifted `)` on US keyboards) in `viewer/events.rs` and `viewer/step.rs`.
  - Listed `Shift 0` in the `?` shortcuts sheet (`view/shortcuts.rs`) and updated `k_v_fit` in EN + AR.

## Tests & Goldens

| Criterion | Tests | Status |
|---|---|---|
| **AC-FW-1** | `lucidra-app`: `viewer::zoom::tests::ac_fw_1_fill_covers_the_window_with_no_bars` (landscape in portrait, portrait in landscape, 2× HiDPI) | Pass |
| **AC-FW-2** | `lucidra-app`: `tests/viewer.rs::ac_fw_2_shift_0_and_the_menu_row_set_fill` (`Shift+0`, `Shift+)`, menu row, dimmed state, instant snap, pan & zoom after Fill) | Pass |
| **AC-FW-3** | `lucidra-core`: `settings::tests::ac_fw_3_viewer_zoom_mode_defaults_round_trips_and_lenient`; `lucidra-app`: `tests/viewer.rs::ac_fw_3_fill_is_remembered` | Pass |
| **Goldens** | `viewer-ctx-photo-*` (Daylight, Sapphire, OLED × LTR, RTL), `viewer-ctx-wallpaper-*` (6), `viewer-fill-portrait-*` (Daylight, Sapphire × LTR, RTL) — visually inspected | Pass |
