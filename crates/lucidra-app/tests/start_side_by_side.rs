// SPDX-License-Identifier: GPL-3.0-or-later
//! The start of the app does its slow graphics work side by side (owner, 2026-12-23: "why the app
//! takes a while to open pic or video if it was closed"). An iced update that drops the vendored
//! change, or a `main` that no longer wakes the card, brings the wait back without any error.

const MAIN: &str = include_str!("../src/main.rs");
const ENGINE: &str = include_str!("../../../vendor/iced_wgpu/src/engine.rs");
const QUAD: &str = include_str!("../../../vendor/iced_wgpu/src/quad.rs");
const TRIANGLE: &str = include_str!("../../../vendor/iced_wgpu/src/triangle.rs");
const SHELL: &str = include_str!("../../../vendor/iced_winit/src/lib.rs");
const PHOTO: &str = include_str!("../src/view/photo.rs");
const FILM: &str = include_str!("../src/view/surface.rs");
const RUN: &str = include_str!("../src/lib.rs");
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
    ours("iced_wgpu");
}

/// The lock builds the vendored `name`, not the published one.
fn ours(name: &str) {
    let used = LOCK
        .split("[[package]]")
        .find(|p| p.contains(&format!("name = \"{name}\"")))
        .unwrap_or_else(|| panic!("{name} is in the lock"));
    assert!(
        !used.contains("source ="),
        "{name}: the published crate is built, not ours"
    );
}

/// Owner, 2026-12-24 ("this is not acceptable, never ever, it flashes"): the window was on the screen,
/// white, before its first frame, and a ghost of it before that. It is cloaked before it is
/// maximised or shown, and what is on its stage says when it is worth seeing.
#[test]
fn the_window_is_not_seen_before_it_has_drawn() {
    ours("iced_winit");
    let at = |what: &str| {
        SHELL
            .find(what)
            .unwrap_or_else(|| panic!("no {what} in iced_winit"))
    };
    let cloak = at("reveal::Veil::over(&window)");
    assert!(at("window_attributes.with_maximized(false)") < cloak);
    assert!(at(".create_window(window_attributes)") < cloak);
    assert!(cloak < at("window.set_maximized(true)"));
    assert!(cloak < at("window.raw.set_visible(true)"));
    assert!(at("match current_compositor.present(") < at("v.presented()"));
    for (what, src) in [("a photo", PHOTO), ("a film", FILM)] {
        assert!(
            src.contains("iced_winit::reveal::ready()"),
            "{what} never says it is there"
        );
    }
    assert!(RUN.contains("iced_winit::reveal::hold("));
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
