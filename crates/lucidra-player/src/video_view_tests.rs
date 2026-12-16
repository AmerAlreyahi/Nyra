// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn ac_vz_6_each_size_maps_to_mpv_geometry() {
    let at = |size| View {
        size,
        ..View::default()
    };
    assert_eq!(at(VideoSize::Fit).mpv_size(), (0.0, true, false));
    assert_eq!(at(VideoSize::Fill).mpv_size(), (1.0, true, false));
    assert_eq!(at(VideoSize::Stretch).mpv_size(), (0.0, false, false));
    assert_eq!(at(VideoSize::Actual).mpv_size(), (0.0, true, true));
}

#[test]
fn ac_vz_4_zoom_is_log2_clamped_and_only_fit_at_100_is_default() {
    let z = |zoom| View {
        zoom,
        ..View::default()
    };
    assert_eq!(z(1.0).mpv_zoom(), 0.0);
    assert!((z(4.0).mpv_zoom() - 2.0).abs() < 1e-9);
    assert!((z(80.0).mpv_zoom() - 3.0).abs() < 1e-9);
    assert_eq!(z(f64::NAN).mpv_zoom(), 0.0);
    assert!(View::default().is_default());
    assert!(!z(1.5).is_default());
    assert!(
        !View {
            size: VideoSize::Fill,
            ..View::default()
        }
        .is_default()
    );
}
