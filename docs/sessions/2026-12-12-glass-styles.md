# 2026-12-12 — glass styles (builder)

Branch `feat/glass-styles` from `6c69906` (spec `docs/specs/glass-styles.md`).

## Done

- **Setting** (`lucidra-core`): `[appearance] glass = "tinted" | "liquid" | "smoked"`, lenient (a
  missing or unknown value is Tinted). AC-GS-1 test round-trips it.
- **Kit** (`glass/material.rs`, `shaders/glass.wgsl`, `gpu.rs`, `mod.rs`): `glass::Style` and
  `Style::material(accent, dark)`. `Material` gets `sat` (CSS order, right after the blur) and
  `tint` (the shader already had the tint; the kit wrote zeros). The GPU material stays 144 bytes
  (`sat` in the shadow vector's spare float). `glass::set_style` is a process-wide atomic like
  `set_enabled`; `glass::draw` makes the material from the current theme's accent and hands it to
  the primitive, so a style switch or a theme change is the next frame's uniforms: no pipeline,
  no rebuild. Liquid composes into a window-size content texture (`ensure_size` re-makes it when
  `full_res` changes; the old one is dropped).
- **Edge fix** (AC-GS-5): the outer edge's `textureLoad` scales `p` by the content texture's size.
- **No flat ring** (AC-GS-6): `chrome::surface` and `option_list::frame` draw no 1 px rim where
  glass is sure to draw; flat surfaces keep it.
- **Settings › Appearance › Glass**: a segmented control after Motion; the labels Tinted, Liquid,
  Smoked (AR ملوّن, سائل, مدخّن) live only in `i18n/en.rs` and `ar.rs` (`glass_*`), pending the
  owner's OK (spec question 1). Settings search finds it.
- **Tests / renders**: `crates/lucidra-app/tests/glass_styles_gpu.rs`; renders and side-by-side
  sheets in `docs/design/glass-styles/`. Perf in `docs/perf.md` "Glass styles".

## Proved

AC-GS-5's test fails with the shader line reverted (the hairline reads −12.7). AC-GS-6's test
compares against a render with the rim kept (`chrome::keep_rim_under_glass`, a test hook like
`glass::force_support`).

## Not done / next

- Real-GPU perf numbers (the lead, Windows RTX 3090).
- Owner: labels (question 1), Liquid's cost (question 2), the listed differences in the spec.
- The Player's own controls card and the video Player's glass menus use the same surface; they
  are covered by the same primitive but have no style-specific golden.

## Review fixes (same day)

Review and break fixes, owner decisions (labels closed, Midnight defaults to Smoked = AC-GS-9, Liquid's
memory accepted only if it composes at full size): see `docs/reviews/2026-12-12-glass-styles.md`
"Fixes". Perf redone in `docs/perf.md`. The GPU test is now five tests sharing one lock; the render
goldens are compared, not only written.
