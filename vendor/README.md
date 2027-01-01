# Vendored crates

Used through `[patch.crates-io]` in the root `Cargo.toml`. Each is the published crate plus the change named here.

## iced_graphics 0.14.0 (MIT, `LICENSES/MIT-iced.txt`)

One change, in `src/layer.rs`: iced's own fix 6d5eb869c ("Fix off-by-one error in algorithm for layer merging",
2026-04-14, not in a release yet). Without it, on the GPU, text can be merged into an unrelated empty layer and be
clipped by it: the Timeline's Justified / Square switch had no words. Guard:
`crates/lucidra-app/tests/page_stays_put.rs`.

Remove this folder and the patch line when the app moves to an iced release that has the fix.

## iced_wgpu 0.14.0 (MIT, `LICENSES/MIT-iced.txt`)

Marked `NYRA:`. In `src/engine.rs`, `src/quad.rs` and `src/triangle.rs`: the drawing pipelines are made side
by side instead of one after another. Each waits for the driver to compile its shaders, and the window waits for all of
them. Guard: `crates/lucidra-app/tests/start_side_by_side.rs`.

And in `src/image/cache.rs`: what a photo was sent to the card in is freed when it is there (it was kept: as much memory
again as the largest photos shown).

And in `src/image/mod.rs`: a turned image is turned whole. One with a side over 2048 px is kept in tiles, and each tile
was turned about its own centre, in its unturned place: a turned photo came out cut up and out of place. Half way
through a turn its tiles are not snapped to whole pixels one by one: a dark line stood between them; and in
`src/shader/image.wgsl` they overlap by a hair, as rounding left single dark dots on that line (Metal). Guard:
`crates/lucidra-app/tests/turned_photo_gpu.rs`.

Remove this folder and the patch line when iced does the same.

## iced_winit 0.14.1 (MIT, `LICENSES/MIT-iced.txt`)

One change, marked `NYRA:` in `src/lib.rs`, with its reasons in `src/reveal.rs`: on Windows the window stays off the
screen until a frame of it has been presented, and up to `reveal::hold` longer for the photo or film it was opened with.
Guard: `crates/lucidra-app/tests/start_side_by_side.rs`.

## wgpu-hal 27.0.4 (MIT or Apache-2.0, texts in its folder)

Direct3D 11 on Windows, in the place of OpenGL there (`Backends::GL`): the folder `src/dx11`, ours, and the lines marked
`NYRA:` in `src/lib.rs`; `Cargo.toml` turns on the parts of the `windows` crate it calls. Everything above it (wgpu,
iced, the glass) is unchanged. Why, and what it leaves out: ADR 0030 and the head of `src/dx11/mod.rs`. Guards: the
tests in `crates/lucidra-app/src/direct3d.rs` and `tests/shaders_ahead.rs`, and every GPU test of the Windows CI job, which runs on it.

After a change to a shader, or to wgpu, naga or iced, the shaders compiled ahead are made again on Windows:
`LUCIDRA_UPDATE_SHADERS=1 cargo test -p lucidra-app --test shaders_ahead`.
