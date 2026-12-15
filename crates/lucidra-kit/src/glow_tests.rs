// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::testing::{Direction, ThemeId, render_rgba};

/// AC-ABOUT-2: the discs piled up give the gradient's line: the alpha of ring `i` (all the discs
/// from `i` out) is `peak * (1 - mid / RINGS)`, within one level of 255.
#[test]
fn ac_about_2_the_piled_discs_make_the_gradient() {
    let peak = 0.18;
    let a = alphas(peak);
    for i in 0..RINGS {
        let piled = 1.0 - a[i..].iter().map(|a| 1.0 - a).product::<f32>();
        let want = peak * (1.0 - (i as f32 + 0.5) / RINGS as f32);
        assert!((piled - want).abs() < 1e-5, "ring {i}: {piled} vs {want}");
    }
    assert!(a.iter().all(|a| (0.0..1.0).contains(a)));
}

/// AC-ABOUT-2: drawn, the middle is tinted with the accent, the far corner is untouched, and the
/// tint falls off from the middle out.
#[test]
fn ac_about_2_the_glow_is_strongest_in_the_middle_and_gone_at_the_edge() {
    let side = 200u32;
    let (w, _, px) = render_rgba(
        || {
            glow::<()>(
                iced::widget::Space::new().width(200).height(200),
                0.18,
                92.0,
                100.0,
            )
        },
        iced::Size::new(side as f32, side as f32),
        1.0,
        ThemeId::Sapphire,
        Direction::Ltr,
    );
    let at = |x: u32, y: u32| {
        let i = ((y * w + x) * 4) as usize;
        [px[i], px[i + 1], px[i + 2]]
    };
    let bg = at(2, 2);
    let (mid, ring, edge) = (at(100, 100), at(100 + 46, 100), at(100 + 95, 100));
    let dist = |p: [u8; 3]| -> i32 { (0..3).map(|k| (p[k] as i32 - bg[k] as i32).abs()).sum() };
    assert!(dist(mid) > dist(ring), "{mid:?} vs {ring:?}");
    assert!(dist(ring) > dist(edge), "{ring:?} vs {edge:?}");
    assert_eq!(edge, bg, "outside the radius: untouched");
}
