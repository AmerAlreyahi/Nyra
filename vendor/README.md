# Vendored crates

Used through `[patch.crates-io]` in the root `Cargo.toml`. Each is the published crate plus the change named here.

## iced_graphics 0.14.0 (MIT, `LICENSES/MIT-iced.txt`)

One change, in `src/layer.rs`: iced's own fix 6d5eb869c ("Fix off-by-one error in algorithm for layer merging",
2026-04-14, not in a release yet). Without it, on the GPU, text can be merged into an unrelated empty layer and be
clipped by it: the Timeline's Justified / Square switch had no words. Guard:
`crates/lucidra-app/tests/page_stays_put.rs`.

Remove this folder and the patch line when the app moves to an iced release that has the fix.

## iced_wgpu 0.14.0 (MIT, `LICENSES/MIT-iced.txt`)

One change, marked `NYRA:` in `src/engine.rs`, `src/quad.rs` and `src/triangle.rs`: the drawing pipelines are made side
by side instead of one after another. Each waits for the driver to compile its shaders, and the window waits for all of
them. Guard: `crates/lucidra-app/tests/start_side_by_side.rs`.

Remove this folder and the patch line when iced does the same.

## iced_winit 0.14.1 (MIT, `LICENSES/MIT-iced.txt`)

One change, marked `NYRA:` in `src/lib.rs`, with its reasons in `src/reveal.rs`: on Windows the window stays off the
screen until a frame of it has been presented, and up to `reveal::hold` longer for the photo or film it was opened with.
Guard: `crates/lucidra-app/tests/start_side_by_side.rs`.
