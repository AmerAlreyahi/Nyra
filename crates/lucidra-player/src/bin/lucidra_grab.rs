// SPDX-License-Identifier: GPL-3.0-or-later
//! Standalone entry point for `lucidra-player`'s integration tests of the frame-grab helper process
//! (ADR 0018). The shipped application invokes itself as `lucidra --grab-helper`.
fn main() {
    lucidra_player::mpv::grab::serve();
}
