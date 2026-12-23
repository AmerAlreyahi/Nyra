// SPDX-License-Identifier: GPL-3.0-or-later
use super::{backend, power};
use std::ffi::OsStr;

#[test]
fn windows_picks_one_api_the_user_can_override() {
    assert_eq!(backend(None, true), Some("dx12"));
    assert_eq!(backend(Some(OsStr::new("vulkan")), true), None);
    assert_eq!(backend(None, false), None);
}

/// Owner, 2026-12-22: the power-saving GPU on a laptop or under the OS battery saver, the fast one on
/// a desktop, and the user's own `WGPU_POWER_PREF` always wins.
#[test]
fn power_saving_gpu_on_laptops_and_under_the_saver_only() {
    assert_eq!(power(None, true, false), Some("low"), "a laptop");
    assert_eq!(
        power(None, false, true),
        Some("low"),
        "the OS saver on a desktop"
    );
    assert_eq!(power(None, true, true), Some("low"));
    assert_eq!(
        power(None, false, false),
        None,
        "a desktop keeps iced's fast GPU"
    );
    assert_eq!(
        power(Some(OsStr::new("high")), true, true),
        None,
        "the user's choice wins"
    );
}

/// Waking the cards never holds the start up, whatever cards there are (CI has none).
#[test]
fn waking_the_cards_returns_at_once() {
    let from = std::time::Instant::now();
    super::wake();
    assert!(from.elapsed() < std::time::Duration::from_millis(100));
}
