// SPDX-License-Identifier: GPL-3.0-or-later
//! Standalone entry point for `lucidra-media` integration tests of the `lucidra-raw` helper
//! process (ADR 0017). The shipped application invokes itself as `lucidra --raw-helper`.
fn main() {
    lucidra_media::image::raw_helper::serve();
}
