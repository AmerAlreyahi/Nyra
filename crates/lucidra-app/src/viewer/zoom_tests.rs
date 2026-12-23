// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// AC-ML-7 (review 1): a zoom-out glide (8x to Fit 0.2) never goes under its end (the raw
/// spring dipped to -0.156, clamped to the minimum: the photo shrank to a dot), a zoom-in
/// never leaves the ladder, and the anchor holds: the pan is linear in the zoom at every
/// instant, so the point under the pointer does not drift.
#[test]
fn ac_ml_7_a_zoom_glide_never_dips_under_its_end_and_keeps_the_anchor() {
    lucidra_kit::fade::set_cpu(false);
    motion::set_reduced(false);
    let t0 = Instant::now();
    let ms = |n: u64| t0 + std::time::Duration::from_millis(n);
    let (from, to) = (
        (8.0, Vector::new(300.0, -120.0)),
        (0.2, Vector::new(0.0, 0.0)),
    );
    let g = Glide::new(from, to, t0).expect("a glide");
    for t in 0..=400 {
        let (z, pan) = g.at(ms(t));
        assert!((0.2 - 1e-4..=8.0 + 1e-4).contains(&z), "{t} ms: zoom {z}");
        let f = (z - from.0) / (to.0 - from.0);
        let want = from.1 + (to.1 - from.1) * f;
        assert!(
            (pan - want).x.abs() < 0.05 && (pan - want).y.abs() < 0.05,
            "{t} ms"
        );
    }
    assert_eq!(g.at(ms(400)), to);
    // zooming in: a little past the end is fine, never past the ladder
    let g = Glide::new((0.2, Vector::ZERO), (8.0, Vector::new(40.0, 0.0)), t0).unwrap();
    assert!((0..=400).all(|t| (0.2 - 1e-4..=MAX).contains(&g.at(ms(t)).0)));
}

const STAGE: Size = Size::new(1280.0, 800.0);
const PHOTO: Size = Size::new(4080.0, 3072.0);

#[test]
fn ac_view_5_fit_fill_and_never_enlarged() {
    // the design's toolbar readout for M1 in the review window
    assert_eq!(percent(fit(PHOTO, STAGE, 1.0)), "26%");
    // on a 2x display the same window holds twice the pixels
    assert!((fit(PHOTO, STAGE, 2.0) - 2.0 * fit(PHOTO, STAGE, 1.0)).abs() < 1e-6);
    assert_eq!(fit(Size::new(100.0, 50.0), STAGE, 1.0), 1.0, "small: 100 %");
    let f = fill(PHOTO, STAGE, 1.0);
    assert!((f - 1280.0 / 4080.0).abs() < 1e-6);
}

#[test]
fn ac_view_5_the_ladder_steps_from_any_zoom() {
    assert_eq!(step_from(1.0, true), 1.25);
    assert_eq!(step_from(1.0, false), 0.75);
    assert_eq!(step_from(0.26, true), 0.33);
    assert_eq!(step_from(0.26, false), 0.25);
    assert_eq!(step_from(MAX, true), MAX);
    assert_eq!(step_from(MIN, false), MIN);
}

#[test]
fn ac_view_5_zoom_keeps_the_point_under_the_pointer() {
    let mut v = View::default();
    let at = Point::new(900.0, 300.0);
    let before = v.rect(PHOTO, STAGE, 1.0);
    let image_point = |r: Rectangle| ((at.x - r.x) / r.width, (at.y - r.y) / r.height);
    v.zoom_to(1.0, at, PHOTO, STAGE, 1.0);
    let after = v.rect(PHOTO, STAGE, 1.0);
    let (a, b) = (image_point(before), image_point(after));
    assert!(
        (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3,
        "{a:?} {b:?}"
    );
    assert_eq!(v.mode, Mode::Scale(1.0));
    assert_eq!(percent(v.zoom(PHOTO, STAGE, 1.0)), "100%");
}

#[test]
fn ac_view_5_pan_is_clamped_and_small_images_stay_centred() {
    let mut v = View::default();
    v.zoom_to(1.0, Point::new(640.0, 400.0), PHOTO, STAGE, 1.0);
    v.pan_by(Vector::new(1e6, -1e6), PHOTO, STAGE, 1.0);
    let r = v.rect(PHOTO, STAGE, 1.0);
    assert_eq!(r.x, 0.0, "the left edge stops at the stage's");
    assert_eq!(r.y + r.height, STAGE.height, "the bottom edge too");
    // an image smaller than the stage cannot be dragged off centre
    let mut small = View::default();
    small.pan_by(Vector::new(50.0, 50.0), Size::new(100.0, 100.0), STAGE, 1.0);
    let r = small.rect(Size::new(100.0, 100.0), STAGE, 1.0);
    assert_eq!((r.x, r.y), (590.0, 350.0));
}

#[test]
fn ac_view_5_double_click_toggles_fit_and_real_pixels() {
    let mut v = View::default();
    v.toggle(Point::new(640.0, 400.0), PHOTO, STAGE, 1.0);
    assert_eq!(v.mode, Mode::Scale(1.0));
    v.toggle(Point::new(10.0, 10.0), PHOTO, STAGE, 1.0);
    assert_eq!(v.mode, Mode::Fit);
    assert_eq!(v.pan, Vector::ZERO);
    // a small image is already at 100 %: twice as large, then back
    let mut s = View::default();
    s.toggle(Point::ORIGIN, Size::new(10.0, 10.0), STAGE, 1.0);
    assert_eq!(s.mode, Mode::Scale(2.0));
    s.toggle(Point::ORIGIN, Size::new(10.0, 10.0), STAGE, 1.0);
    assert_eq!(s.mode, Mode::Fit);
    // a photo that fills the window goes closer too, not smaller
    let mut f = View::default();
    f.set(Mode::Fill);
    let filled = f.zoom(PHOTO, STAGE, 1.0);
    f.toggle(Point::new(640.0, 400.0), PHOTO, STAGE, 1.0);
    assert!(f.zoom(PHOTO, STAGE, 1.0) > filled);
}

#[test]
fn ac_view_5_the_minimap_marks_the_part_in_view() {
    let v = View::default();
    let whole = v.visible(PHOTO, STAGE, 1.0);
    assert_eq!(
        (whole.x, whole.y, whole.width, whole.height),
        (0.0, 0.0, 1.0, 1.0)
    );
    let mut z = View::default();
    z.zoom_to(1.0, Point::new(640.0, 400.0), PHOTO, STAGE, 1.0);
    let part = z.visible(PHOTO, STAGE, 1.0);
    assert!((part.width - 1280.0 / 4080.0).abs() < 1e-4);
    assert!((part.height - 800.0 / 3072.0).abs() < 1e-4);
    assert!((part.x + part.width / 2.0 - 0.5).abs() < 1e-4, "centred");
    assert!(z.overflows(PHOTO, STAGE, 1.0) && !v.overflows(PHOTO, STAGE, 1.0));
}

#[test]
fn ac_view_5_readout_text() {
    assert_eq!(percent(1.0), "100%");
    assert_eq!(percent(0.889), "89%");
    assert_eq!(percent(0.015), "1.5%");
    assert_eq!(percent(0.05), "5%");
}

#[test]
fn ac_fw_1_fill_covers_the_window_with_no_bars() {
    let cases = [
        // Landscape photo in portrait window
        (Size::new(4000.0, 2000.0), Size::new(600.0, 900.0), 1.0),
        // Portrait photo in landscape window
        (Size::new(2000.0, 4000.0), Size::new(1280.0, 800.0), 1.0),
        // HiDPI 2x scale
        (Size::new(2000.0, 3000.0), Size::new(1280.0, 800.0), 2.0),
    ];
    for (image, stage, sf) in cases {
        let v = View {
            mode: Mode::Fill,
            pan: Vector::ZERO,
        };
        let r = v.rect(image, stage, sf);
        assert!(
            r.width >= stage.width - 1e-3 && r.height >= stage.height - 1e-3,
            "fill must cover both axes with no bars: rect={r:?} stage={stage:?}"
        );
        let eq_w = (r.width - stage.width).abs() < 1e-2;
        let eq_h = (r.height - stage.height).abs() < 1e-2;
        assert!(
            eq_w || eq_h,
            "fill must match stage on one axis: rect={r:?} stage={stage:?}"
        );
        assert!(
            ((r.x + r.width / 2.0) - stage.width / 2.0).abs() < 1e-2
                && ((r.y + r.height / 2.0) - stage.height / 2.0).abs() < 1e-2,
            "fill must be centred: rect={r:?} stage={stage:?}"
        );
    }
}

#[test]
fn ac_zs_1_snaps_within_window_and_on_cross_for_fit_and_fill() {
    let t0 = Instant::now();
    let ms = |n: u64| t0 + std::time::Duration::from_millis(n);
    let at = Point::new(640.0, 400.0);
    let z_fit = fit(PHOTO, STAGE, 1.0);
    let z_fill = fill(PHOTO, STAGE, 1.0);
    assert!((z_fit - 800.0 / 3072.0).abs() < 1e-6);
    assert!((z_fill - 1280.0 / 4080.0).abs() < 1e-6);

    // Zooming in from 20%: ladder 0.25 is within ±4 % of Fit (26.04%) -> snaps to Fit.
    let mut v = View {
        mode: Mode::Scale(0.20),
        pan: Vector::ZERO,
    };
    let mut snap = Snap::default();
    assert!(v.apply_step(
        StepInput::Ladder(true),
        &mut snap,
        at,
        PHOTO,
        STAGE,
        1.0,
        t0
    ));
    assert_eq!(v.mode, Mode::Fit);

    // After dwell, next step crosses Fill (31.37%) toward 33% -> snaps to Fill.
    assert!(v.apply_step(
        StepInput::Ladder(true),
        &mut snap,
        at,
        PHOTO,
        STAGE,
        1.0,
        ms(120),
    ));
    assert_eq!(v.mode, Mode::Fill);

    // After dwell, next step leaves Fill to 33%.
    assert!(v.apply_step(
        StepInput::Ladder(true),
        &mut snap,
        at,
        PHOTO,
        STAGE,
        1.0,
        ms(240),
    ));
    assert_eq!(v.mode, Mode::Scale(0.33));

    // Zooming out continuously from 0.40 enters Fill's ±4 % window -> snaps to Fill.
    let mut v = View {
        mode: Mode::Scale(0.326),
        pan: Vector::ZERO,
    };
    let mut snap = Snap::default();
    assert!(v.apply_step(
        StepInput::Continuous(-0.05),
        &mut snap,
        at,
        PHOTO,
        STAGE,
        1.0,
        t0,
    ));
    assert_eq!(v.mode, Mode::Fill);

    // Matching aspect ratio: Fit == Fill -> single snap, never snaps twice.
    let exact = Size::new(2560.0, 1600.0);
    let mut v = View {
        mode: Mode::Scale(0.33),
        pan: Vector::ZERO,
    };
    let mut snap = Snap::default();
    assert!(v.apply_step(
        StepInput::Ladder(true),
        &mut snap,
        at,
        exact,
        STAGE,
        1.0,
        t0
    ));
    assert_eq!(v.mode, Mode::Fit);
    assert!(v.apply_step(
        StepInput::Ladder(true),
        &mut snap,
        at,
        exact,
        STAGE,
        1.0,
        ms(120),
    ));
    assert_eq!(v.mode, Mode::Scale(0.67));

    // Starting at Fit or Fill with Idle snap immediately moves off it.
    let mut v = View::default();
    let mut snap = Snap::default();
    assert!(v.apply_step(
        StepInput::Continuous(-0.1),
        &mut snap,
        at,
        PHOTO,
        STAGE,
        1.0,
        t0,
    ));
    assert!(v.zoom(PHOTO, STAGE, 1.0) < z_fit);
}

#[test]
fn ac_zs_2_dwell_holds_then_releases_and_direction_reversal_escapes() {
    let t0 = Instant::now();
    let ms = |n: u64| t0 + std::time::Duration::from_millis(n);
    let at = Point::new(640.0, 400.0);
    let z_fill = fill(PHOTO, STAGE, 1.0);

    let mut v = View {
        mode: Mode::Scale(0.34),
        pan: Vector::ZERO,
    };
    let mut snap = Snap::default();
    // Approach Fill from above with continuous zoom out.
    assert!(v.apply_step(
        StepInput::Continuous(-0.16),
        &mut snap,
        at,
        PHOTO,
        STAGE,
        1.0,
        t0,
    ));
    assert_eq!(v.mode, Mode::Fill);

    // Continued input before 120 ms holds on Fill.
    for elapsed in [30, 60, 119] {
        assert!(!v.apply_step(
            StepInput::Continuous(-0.16),
            &mut snap,
            at,
            PHOTO,
            STAGE,
            1.0,
            ms(elapsed),
        ));
        assert_eq!(v.mode, Mode::Fill);
    }

    // At 120 ms, a tiny step still inside ±4 % passes Fill and is not re-caught.
    assert!(v.apply_step(
        StepInput::Continuous(-0.04),
        &mut snap,
        at,
        PHOTO,
        STAGE,
        1.0,
        ms(120),
    ));
    let z1 = v.zoom(PHOTO, STAGE, 1.0);
    assert!(z1 < z_fill, "passed Fill: {z1} < {z_fill}");
    assert!(v.apply_step(
        StepInput::Continuous(-0.04),
        &mut snap,
        at,
        PHOTO,
        STAGE,
        1.0,
        ms(136),
    ));
    let z2 = v.zoom(PHOTO, STAGE, 1.0);
    assert!(z2 < z1, "not re-caught inside window: {z2} < {z1}");

    // Reversing direction mid-dwell escapes immediately.
    let mut v = View {
        mode: Mode::Scale(0.34),
        pan: Vector::ZERO,
    };
    let mut snap = Snap::default();
    assert!(v.apply_step(
        StepInput::Continuous(-0.16),
        &mut snap,
        at,
        PHOTO,
        STAGE,
        1.0,
        t0,
    ));
    assert_eq!(v.mode, Mode::Fill);
    assert!(v.apply_step(
        StepInput::Continuous(0.16),
        &mut snap,
        at,
        PHOTO,
        STAGE,
        1.0,
        ms(20),
    ));
    assert!(v.zoom(PHOTO, STAGE, 1.0) > z_fill);
}

#[test]
fn ac_zs_3_guard_only_zoom_rs_computes_viewer_zoom_steps() {
    let viewer_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/viewer");
    let mut files = Vec::new();
    fn collect(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let p = entry.path();
            if p.is_dir() {
                collect(&p, out);
            } else if p.extension().is_some_and(|e| e == "rs") {
                out.push(p);
            }
        }
    }
    collect(&viewer_dir, &mut files);
    files.sort();
    let mut bad = Vec::new();
    for f in files {
        let name = f.file_name().unwrap().to_string_lossy();
        if name == "zoom.rs" || name.ends_with("_tests.rs") {
            continue;
        }
        let src = std::fs::read_to_string(&f).unwrap();
        for (i, line) in src.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            if trimmed.contains("step_from(")
                || trimmed.contains("2f32.powf(")
                || trimmed.contains("2.0_f32.powf(")
            {
                bad.push(format!("{}:{}: {}", f.display(), i + 1, trimmed));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "viewer zoom steps must go through viewer/zoom.rs only:\n{}",
        bad.join("\n")
    );
}
