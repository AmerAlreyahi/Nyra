// SPDX-License-Identifier: GPL-3.0-or-later
//! The git hash changes with every commit and whatever holds it rebuilds: it lives in
//! `lucidra-build-id`, never in the crate everything depends on.
#[test]
fn review_core_has_no_build_script_stamping_the_commit() {
    let core = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(
        !core.join("build.rs").exists(),
        "lucidra-core must not rebuild per commit"
    );
}
