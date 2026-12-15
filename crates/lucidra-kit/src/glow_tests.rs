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

/// AC-VT-2: the peak is at the centre, zero at every corner, never rising on the way out, and no
/// step anywhere (no ring or edge).
#[test]
fn ac_vt_2_the_glow_fades_from_the_centre_to_nothing_at_the_corners() {
    assert!((alpha_at(0.0, 0.0, 0.07) - 0.07).abs() < 1e-6);
    for (x, y) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
        assert!(alpha_at(x, y, 0.07) < 1e-6, "corner {x} {y}");
    }
    let mut last = f32::MAX;
    let mut step = 0.0f32;
    for i in 0..=200 {
        let a = alpha_at(i as f32 / 200.0, i as f32 / 200.0, 0.07);
        assert!(a <= last + 1e-7, "never rises");
        step = step.max((last.min(1.0) - a).abs().min(1.0) * f32::from(i > 0));
        last = a;
    }
    assert!(step < 0.003, "no step: {step}");
}

/// AC-VT-2: the texture is real (sized, accent-coloured), its corners are clear, its centre holds
/// the peak (7 % is about 18 of 255), and building it twice gives the same bytes.
#[test]
fn ac_vt_2_the_texture_has_clear_corners_and_the_peak_in_the_middle() {
    let accent = iced::Color::from_rgb8(0x38, 0xbd, 0xf8);
    let px = pixels(accent, 0.07);
    assert_eq!(px.len(), (W * H * 4) as usize);
    assert_eq!(px, pixels(accent, 0.07), "deterministic");
    let at = |x: u32, y: u32| &px[((y * W + x) * 4) as usize..][..4];
    assert_eq!(&at(0, 0)[..3], &[0x38, 0xbd, 0xf8]);
    assert!(
        at(0, 0)[3] <= 1 && at(W - 1, H - 1)[3] <= 1,
        "corners clear"
    );
    let mid = at(W / 2, H / 2)[3];
    assert!((16..=20).contains(&mid), "{mid}");
}

/// AC-VT-2: Sapphire 7 % of its accent, Daylight 5 %, OLED white 3.5 %.
#[test]
fn ac_vt_2_each_theme_has_its_strength() {
    use crate::themes::{self, DAYLIGHT, OLED, SAPPHIRE};
    themes::set(&SAPPHIRE);
    assert!((window_look().1 - 0.07).abs() < 1e-6);
    assert_eq!(window_look().0, SAPPHIRE.c.accent);
    themes::set(&DAYLIGHT);
    assert!((window_look().1 - 0.05).abs() < 1e-6);
    themes::set(&OLED);
    assert_eq!(window_look().0, iced::Color::WHITE);
    assert!((window_look().1 - 0.035).abs() < 1e-6);
    themes::set(&SAPPHIRE);
}
