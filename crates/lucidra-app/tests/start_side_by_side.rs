// SPDX-License-Identifier: GPL-3.0-or-later
//! The start of the app does its slow graphics work side by side (owner, 2026-12-23: "why the app
//! takes a while to open pic or video if it was closed"). An iced update that drops the vendored
//! change, or a `main` that no longer wakes the card, brings the wait back without any error.

const MAIN: &str = include_str!("../src/main.rs");
const ENGINE: &str = include_str!("../../../vendor/iced_wgpu/src/engine.rs");
const QUAD: &str = include_str!("../../../vendor/iced_wgpu/src/quad.rs");
const TRIANGLE: &str = include_str!("../../../vendor/iced_wgpu/src/triangle.rs");
const CARGO: &str = include_str!("../../../Cargo.toml");
const LOCK: &str = include_str!("../../../Cargo.lock");

#[test]
fn the_drawing_pipelines_are_made_side_by_side() {
    for (name, src) in [("engine", ENGINE), ("quad", QUAD), ("triangle", TRIANGLE)] {
        assert!(
            src.contains("std::thread::scope"),
            "{name}: one after another"
        );
    }
    assert!(CARGO.contains(r#"iced_wgpu = { path = "vendor/iced_wgpu" }"#));
    // (a patch whose version no longer matches is only a warning: the lock says what is built)
    let used = LOCK
        .split("[[package]]")
        .find(|p| p.contains("name = \"iced_wgpu\""))
        .expect("iced_wgpu is in the lock");
    assert!(
        !used.contains("source ="),
        "the published crate is built, not ours"
    );
}

/// The card wakes before the window is made, and only in a launch that will show one.
#[test]
fn the_card_is_woken_after_the_hand_over_and_before_the_window() {
    let at = |what: &str| {
        MAIN.find(what)
            .unwrap_or_else(|| panic!("no {what} in main.rs"))
    };
    let wake = at("gpu::wake()");
    assert!(at("instance::claim(") < wake);
    assert!(
        at("gpu::prefer_power()") < wake,
        "it reads the API that picks"
    );
    assert!(wake < at("lucidra_app::run(options)"));
}
