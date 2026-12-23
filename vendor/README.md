# Vendored crates

Used through `[patch.crates-io]` in the root `Cargo.toml`. Each is the published crate plus the change named here.

## iced_graphics 0.14.0 (MIT, `LICENSES/MIT-iced.txt`)

One change, in `src/layer.rs`: iced's own fix 6d5eb869c ("Fix off-by-one error in algorithm for layer merging",
2026-04-14, not in a release yet). Without it, on the GPU, text can be merged into an unrelated empty layer and be
clipped by it: the Timeline's Justified / Square switch had no words. Guard:
`crates/lucidra-app/tests/page_stays_put.rs`.

Remove this folder and the patch line when the app moves to an iced release that has the fix.
