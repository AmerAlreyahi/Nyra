// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::testing::{Direction, ThemeId, render_rgba};

/// AC-ABOUT-2: the halo texture is the curve: the peak in the middle, nothing at or past the rim,
/// never rising on the way out (averaged over the dither).
#[test]
fn ac_about_2_the_halo_texture_follows_the_curve() {
    let peak = 0.05;
    let px = halo_pixels(iced::Color::from_rgb(0.2, 0.7, 0.95), peak);
    let n = HALO as usize;
    let alpha = |i: usize, j: usize| px[(j * n + i) * 4 + 3] as f32;
    let mid = n / 2;
    // the row through the middle, averaged in 4 px steps
    let mean = |from: usize| (from..from + 4).map(|i| alpha(i, mid)).sum::<f32>() / 4.0;
    let centre = mean(mid - 2);
    assert!((centre - peak * 255.0).abs() < 1.5, "{centre}");
    let mut last = f32::MAX;
    for i in (mid..n - 4).step_by(4) {
        let a = mean(i);
        assert!(a <= last + 1.0, "rises at {i}: {a} after {last}");
        last = a;
    }
    assert_eq!(alpha(0, 0), 0.0, "the corner, past the rim");
    assert_eq!(alpha(n - 1, mid), 0.0, "the rim");
    // the colour is the accent's, in every channel (not one channel alone)
    let i = (mid * n + mid) * 4;
    assert_eq!(
        &px[i..i + 3],
        &iced::Color::from_rgb(0.2, 0.7, 0.95).into_rgba8()[..3]
    );
}

/// Owner 2026-12-16: the halo fades into the background with no visible rim: the curve is flat
/// at both ends and falls all the way.
#[test]
fn owner_2026_12_16_the_glow_has_no_rim() {
    assert_eq!(falloff(0.0), 1.0);
    assert_eq!(falloff(1.0), 0.0);
    assert!(
        falloff(0.98) < 0.005,
        "the rim is a sliver of the peak, not a step"
    );
    let slope = |t: f32| (falloff(t + 1e-3) - falloff(t)) / 1e-3;
    assert!(slope(0.0).abs() < 0.01 && slope(0.999).abs() < 0.01);
    assert!((1..100).all(|k| falloff(k as f32 / 100.0) < falloff((k - 1) as f32 / 100.0)));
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
