# VT — how the Viewer shows a transparent image

- Status: built, branch `claude/zoom-keys-about-links`. Owner decision 2026-12-15 (replaces the full-window checkerboard of AC-VIEW-9).

**AC-VT-1 No checkerboard.** A picture with real alpha (`Slot::alpha`, decided once at decode by `decode::has_alpha`
on the screen level; PNG, WebP, SVG, ...) sits on the theme's normal Viewer background. Opaque pictures are unchanged.

**AC-VT-2 Glow.** Over the background and under the picture: a very soft elliptical radial glow across the WHOLE window in the
accent, peak at the centre, zero at the corners, cosine ease (no ring or edge): Sapphire 7 % of #38bdf8, Daylight 5 % of #2563eb,
OLED white 3.5 % (corners stay true black); any other dark theme 7 %, light 5 %. `lucidra-kit::glow`: one image quad, a 256 × 160
texture with a one-level dither, built once per look and cached; nothing per frame while still.

**AC-VT-3 Tag.** In the file-name pill (top left), after the "12 / 40" position: a 1 px divider (16 px tall, white 14 %),
a 12 px rounded checker icon and "Transparent" (AR "شفافة") in the position's size, a little brighter. Mirrors in RTL. No divider
or tag for opaque pictures. `bar::title_tagged`.

Proof: `ac_vt_*` in `glow_tests.rs`, `tests/viewer.rs` (`ac_vt_3_…`), goldens `viewer-transparent-*`,
`viewer-transparent-svg-*` (Daylight, Sapphire, OLED, LTR and RTL).

Not changed: the kit's `Stage::Checker` and the design crate's mock still draw the old checker (design renders); the app no longer uses it.
