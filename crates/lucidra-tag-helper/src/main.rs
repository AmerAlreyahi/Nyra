// SPDX-License-Identifier: GPL-3.0-or-later
//! `nyra-tag --cache <dir> --models <dir>`: the tagging helper (ADR 0022), started by `nyra` from
//! the folder it lives in. Its own executable, so the app itself carries no inference runtime.
fn main() {
    lucidra_tag::server::serve(std::env::args().skip(1));
}
