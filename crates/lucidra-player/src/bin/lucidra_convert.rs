// SPDX-License-Identifier: GPL-3.0-or-later
//! Standalone entry point for `lucidra-player`'s integration tests of the convert helper process.
//! The shipped application invokes itself as `nyra --convert-helper`.
fn main() {
    lucidra_player::mpv::convert::serve();
}
