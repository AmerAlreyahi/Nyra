// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// AC-CHROME-6: the photo's backdrop copy is small (≤ 1024 px long side, so ≤ 4 MB on the
/// GPU however large the photo) and keeps the picture's colours.
#[test]
fn ac_chrome_6_backdrop_copy_is_small_and_faithful() {
    let (w, h) = (4000u32, 3000u32);
    let mut px = vec![0u8; (w * h * 4) as usize];
    for (i, p) in px.chunks_mut(4).enumerate() {
        let x = (i as u32) % w;
        let v = if x < w / 2 { 40 } else { 220 };
        p.copy_from_slice(&[v, v, v, 255]);
    }
    let Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = backdrop_copy(&px, w, h)
    else {
        panic!("an RGBA handle");
    };
    assert!(width <= BACKDROP_MAX && height <= BACKDROP_MAX);
    assert_eq!((width, height), (1000, 750));
    assert_eq!(pixels[0], 40, "the left half stays dark");
    let right = ((width - 1) * 4) as usize;
    assert_eq!(pixels[right], 220, "the right half stays light");
    // a small photo is copied as it is
    let Handle::Rgba { width, height, .. } = backdrop_copy(&[9; 4 * 6], 3, 2) else {
        panic!("an RGBA handle");
    };
    assert_eq!((width, height), (3, 2));
}

/// AC-CHROME-5: no backdrop is kept past the frame that registered it, and none outside a
/// media window's scope (the empty Viewer gets the flat fill, never an old photo).
#[test]
fn ac_chrome_5_backdrop_lives_for_one_frame_inside_a_scope() {
    let b = Backdrop {
        source: Source::Video,
        at: Rectangle::new(iced::Point::ORIGIN, iced::Size::new(10.0, 10.0)),
        turns: 0,
        stage: Color::BLACK,
    };
    behind(b.clone());
    assert!(current().is_none(), "outside a scope nothing is registered");
    IN_SCOPE.set(true);
    behind(b);
    assert!(current().is_some());
    IN_SCOPE.set(false);
    BEHIND.with_borrow_mut(|x| *x = None);
    assert!(current().is_none());
}
