// SPDX-License-Identifier: GPL-3.0-or-later
//! Unit tests of the grab internals that need a real libmpv (skipped visibly without it, a failure
//! under `LUCIDRA_REQUIRE_MPV=1`).
use super::session::Session;

fn session() -> Option<Session> {
    match Session::new() {
        Ok(s) => Some(s),
        Err(e) => {
            if std::env::var_os("LUCIDRA_REQUIRE_MPV").is_some_and(|v| v == "1") {
                panic!("LUCIDRA_REQUIRE_MPV=1 but libmpv did not start: {e}");
            }
            eprintln!("SKIP grab unit test (no libmpv here): {e}");
            None
        }
    }
}

/// A grab decodes in software whatever Settings > Hardware decoding says (lead decision after the
/// review: a one-frame grab is faster without a GPU decoder's start).
#[test]
fn review_a_grab_handle_always_decodes_in_software() {
    let Some(s) = session() else { return };
    assert_eq!(s.string(c"hwdec").as_deref(), Some("no"));
}
