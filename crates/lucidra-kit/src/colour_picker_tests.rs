// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/colour_picker.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use crate::testing::shot;

#[derive(Debug, Clone, PartialEq)]
enum M {
    Hsv(Hsv),
    Done,
    Set(Hsv),
    Rgb([u8; 3]),
    Hex(String),
}

const SIZE: iced::Size = iced::Size::new(WIDTH, 340.0);
static PRESETS: [Color; 2] = [
    Color::from_rgb8(255, 59, 48),
    Color::from_rgb8(10, 132, 255),
];

fn picker(hsv: Hsv) -> Element<'static, M> {
    view(Picker {
        hsv,
        old: Color::BLACK,
        hex: "#000000",
        presets: &PRESETS,
        recent: vec![[1, 2, 3]],
        eyedropper: None,
        recent_label: "Recent",
        on_hsv: Rc::new(M::Hsv),
        done: M::Done,
        on_set: Rc::new(M::Set),
        on_rgb: Rc::new(M::Rgb),
        on_hex: Rc::new(M::Hex),
    })
}

fn start() -> Hsv {
    Hsv {
        h: 120.0,
        s: 0.5,
        v: 0.5,
    }
}

#[test]
fn hsv_and_rgb_round_trip_and_keep_the_hue_of_a_grey() {
    for rgb in [
        [255, 0, 0],
        [10, 132, 255],
        [255, 214, 10],
        [30, 30, 30],
        [255, 255, 255],
        [0, 0, 0],
    ] {
        assert_eq!(Hsv::of(rgb).rgb(), rgb, "{rgb:?}");
    }
    assert_eq!(Hsv::of([0, 0, 255]).h, 240.0);
    // a grey chosen on the square keeps the slider's hue
    let grey = Hsv {
        h: 200.0,
        s: 0.0,
        v: 0.5,
    };
    assert_eq!(grey.rgb()[0], grey.rgb()[2]);
    assert_eq!(grey.nudged(0.0, 0.1).h, 200.0);
}

#[test]
fn nudging_stays_on_the_square() {
    let h = Hsv {
        h: 10.0,
        s: 0.995,
        v: 0.002,
    };
    let n = h.nudged(0.05, -0.05);
    assert_eq!((n.s, n.v), (1.0, 0.0));
}

/// W112: a drag on the square sets saturation (across) and brightness (up) live, stays on
/// the square when the pointer leaves it, keeps the hue, and ends with `done`.
#[test]
fn dragging_the_square_sets_saturation_and_brightness() {
    // the square is the picker's first control: PAD in, SQUARE_H tall
    let from = Point::new(PAD + 0.5 * (WIDTH - 2.0 * PAD), PAD + 0.5 * SQUARE_H);
    let to = Point::new(WIDTH + 300.0, -40.0); // far outside, top right
    let (got, _) = shot::drag(
        || picker(start()),
        SIZE,
        (from, to, 1),
        &[],
        &mut shot::Clip::default(),
    );
    let moved: Vec<Hsv> = got
        .iter()
        .filter_map(|m| match m {
            M::Hsv(h) => Some(*h),
            _ => None,
        })
        .collect();
    assert!(moved.len() >= 2, "{got:?}");
    assert!(
        (moved[0].s - 0.5).abs() < 0.02 && (moved[0].v - 0.5).abs() < 0.02,
        "the press picks under the pointer: {:?}",
        moved[0]
    );
    let last = moved.last().unwrap();
    assert_eq!(
        (last.s, last.v, last.h),
        (1.0, 1.0, 120.0),
        "clamped; hue kept"
    );
    assert_eq!(got.last(), Some(&M::Done), "{got:?}");
}

/// W112: the hue slider picks the hue across it, mirrored right to left (the first
/// colour is at the right), keeping saturation and brightness.
#[test]
fn the_hue_slider_runs_mirrored_in_arabic() {
    let y = PAD + SQUARE_H + space::GAP + HUE_H / 2.0;
    let near_start = Point::new(PAD + 2.0, y);
    let hue_at = |p: Point| {
        let (got, _) = shot::drag(
            || picker(start()),
            SIZE,
            (p, p, 1),
            &[],
            &mut shot::Clip::default(),
        );
        got.into_iter().find_map(|m| match m {
            M::Hsv(h) => Some(h),
            _ => None,
        })
    };
    let ltr = hue_at(near_start).expect("a drag on the slider");
    assert!(ltr.h < 10.0, "left end = the first colour: {ltr:?}");
    assert_eq!((ltr.s, ltr.v), (0.5, 0.5));
    let _ar = crate::testing::arabic();
    let rtl = hue_at(near_start).expect("a drag on the slider");
    assert!(
        rtl.h > 350.0,
        "left end = the last colour in Arabic: {rtl:?}"
    );
}

/// W112: a recent or preset swatch sends its colour; the hex read-out is only a small field.
#[test]
fn swatches_send_their_colour() {
    let texts = shot::texts(picker(start()));
    assert!(texts.iter().any(|t| t == "Recent"), "{texts:?}");
    let mut seen = Vec::new();
    for x in (0..WIDTH as usize).step_by(3) {
        for y in (200..SIZE.height as usize).step_by(4) {
            seen.extend(shot::click(
                picker(start()),
                SIZE,
                Point::new(x as f32, y as f32),
            ));
        }
    }
    assert!(seen.contains(&M::Rgb([1, 2, 3])), "the recent colour");
    assert!(seen.contains(&M::Rgb([255, 59, 48])), "a preset");
}

/// W112 review: a drag on the hue slider ends with `done` too (the colour is remembered).
#[test]
fn a_hue_drag_ends_with_done() {
    let y = PAD + SQUARE_H + space::GAP + HUE_H / 2.0;
    let (got, _) = shot::drag(
        || picker(start()),
        SIZE,
        (Point::new(60.0, y), Point::new(150.0, y), 1),
        &[],
        &mut shot::Clip::default(),
    );
    assert!(got.iter().any(|m| matches!(m, M::Hsv(_))), "{got:?}");
    assert_eq!(got.last(), Some(&M::Done), "{got:?}");
}

#[test]
fn arrows_are_read_as_seen_with_shift_ten_times() {
    use iced::keyboard::{self, Key, Modifiers, key::Named};
    let press = |named, modifiers| {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(named),
            modified_key: Key::Named(named),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    };
    let n = Modifiers::empty();
    assert_eq!(focus::arrow_dir(&press(Named::ArrowRight, n)), Some((1, 0)));
    assert_eq!(focus::arrow_dir(&press(Named::ArrowDown, n)), Some((0, -1)));
    assert_eq!(
        focus::arrow_dir(&press(Named::ArrowUp, Modifiers::SHIFT)),
        Some((0, 10))
    );
    assert_eq!(
        focus::arrow_dir(&press(Named::ArrowLeft, Modifiers::CTRL)),
        None
    );
}

/// W117: pressing and dragging known local points on both the saturation/brightness square
/// and the hue bar puts the handle right under the pointer at any window position and scale
/// (origin, pinned popover like Studio, floated+translated like Snip, scaled, and inside a
/// scrolled view like Settings).
#[test]
fn w117_pointer_maps_known_local_points_at_any_position_and_scale() {
    use iced::{Size, Vector};
    let win = Size::new(1200.0, 900.0);
    let sq_w = WIDTH - 2.0 * PAD;
    let hue_y = PAD + SQUARE_H + space::GAP + HUE_H / 2.0;

    let check = |label: &str, got: Vec<M>, want_s: f32, want_v: f32, want_h: Option<f32>| {
        let hsvs: Vec<Hsv> = got
            .into_iter()
            .filter_map(|m| match m {
                M::Hsv(h) => Some(h),
                _ => None,
            })
            .collect();
        assert!(!hsvs.is_empty(), "{label}: no Hsv messages");
        let last = *hsvs.last().unwrap();
        match want_h {
            Some(h) => assert!(
                (last.h - h).abs() < 2.0,
                "{label}: hue {:.1} != {:.1}",
                last.h,
                h
            ),
            None => {
                assert!(
                    (last.s - want_s).abs() < 0.02 && (last.v - want_v).abs() < 0.02,
                    "{label}: ({:.3}, {:.3}) != ({:.3}, {:.3})",
                    last.s,
                    last.v,
                    want_s,
                    want_v
                );
            }
        }
    };

    // 1. Pinned at an arbitrary window offset (Studio popover path)
    let off = Point::new(430.0, 210.0);
    let sq_from = Point::new(off.x + PAD + 0.25 * sq_w, off.y + PAD + 0.30 * SQUARE_H);
    let sq_to = Point::new(off.x + PAD + 0.70 * sq_w, off.y + PAD + 0.65 * SQUARE_H);
    let got = shot::press_move(
        iced::widget::pin(picker(start())).position(off).into(),
        win,
        sq_from,
        sq_to,
    );
    check("pin square", got, 0.70, 0.35, None);
    let h_from = Point::new(off.x + PAD + 0.20 * sq_w, off.y + hue_y);
    let h_to = Point::new(off.x + PAD + 0.75 * sq_w, off.y + hue_y);
    let got = shot::press_move(
        iced::widget::pin(picker(start())).position(off).into(),
        win,
        h_from,
        h_to,
    );
    check("pin hue", got, 0.5, 0.5, Some(270.0));

    // 2. Floated + translated (Snip popover path: float::translate)
    let tx = Vector::new(460.0, 290.0);
    let floated = || -> Element<'static, M> {
        iced::widget::float(picker(start()))
            .translate(move |_, _| tx)
            .into()
    };
    let sq_from = Point::new(tx.x + PAD + 0.20 * sq_w, tx.y + PAD + 0.25 * SQUARE_H);
    let sq_to = Point::new(tx.x + PAD + 0.60 * sq_w, tx.y + PAD + 0.80 * SQUARE_H);
    check(
        "float square",
        shot::press_move(floated(), win, sq_from, sq_to),
        0.60,
        0.20,
        None,
    );
    let h_from = Point::new(tx.x + PAD + 0.15 * sq_w, tx.y + hue_y);
    let h_to = Point::new(tx.x + PAD + 0.50 * sq_w, tx.y + hue_y);
    check(
        "float hue",
        shot::press_move(floated(), win, h_from, h_to),
        0.5,
        0.5,
        Some(180.0),
    );

    // 3. Floated + translated + scaled (non-1.0 transformation scale)
    // Float scales about the widget centre: screen = centre + tx + (local - centre) * k.
    let k = 1.5_f32;
    let scaled = || -> Element<'static, M> {
        iced::widget::float(container(picker(start())).height(340.0))
            .scale(k)
            .translate(move |_, _| Vector::new(300.0, 200.0))
            .into()
    };
    let centre = Point::new(WIDTH / 2.0, 170.0);
    let map = |local: Point| {
        Point::new(
            centre.x + 300.0 + (local.x - centre.x) * k,
            centre.y + 200.0 + (local.y - centre.y) * k,
        )
    };
    let sq_a = map(Point::new(PAD + 0.25 * sq_w, PAD + 0.25 * SQUARE_H));
    let sq_b = map(Point::new(PAD + 0.80 * sq_w, PAD + 0.40 * SQUARE_H));
    check(
        "scaled float square",
        shot::press_move(scaled(), win, sq_a, sq_b),
        0.80,
        0.60,
        None,
    );
    let h_a = map(Point::new(PAD + 0.25 * sq_w, hue_y));
    let h_b = map(Point::new(PAD + 0.65 * sq_w, hue_y));
    check(
        "scaled float hue",
        shot::press_move(scaled(), win, h_a, h_b),
        0.5,
        0.5,
        Some(0.65 * 360.0),
    );

    // 4. Inside a scrolled view (Settings Appearance page path)
    let scroll_y = 320.0_f32;
    let top_pad = 400.0_f32;
    let scrolled = || -> Element<'static, M> {
        crate::scroll::scroll(iced::widget::column![
            iced::widget::Space::new().height(top_pad),
            picker(start()),
            iced::widget::Space::new().height(400.0),
        ])
        .id("cp-scroll")
        .width(WIDTH + 40.0)
        .height(420.0)
        .into()
    };
    let vis_y = top_pad - scroll_y;
    let sq_a = Point::new(PAD + 0.30 * sq_w, vis_y + PAD + 0.20 * SQUARE_H);
    let sq_b = Point::new(PAD + 0.75 * sq_w, vis_y + PAD + 0.70 * SQUARE_H);
    check(
        "scrolled square",
        shot::press_move_scrolled(
            scrolled(),
            Size::new(WIDTH + 40.0, 420.0),
            ("cp-scroll", Vector::new(0.0, scroll_y)),
            sq_a,
            sq_b,
        ),
        0.75,
        0.30,
        None,
    );
    let h_a = Point::new(PAD + 0.10 * sq_w, vis_y + hue_y);
    let h_b = Point::new(PAD + 0.85 * sq_w, vis_y + hue_y);
    check(
        "scrolled hue",
        shot::press_move_scrolled(
            scrolled(),
            Size::new(WIDTH + 40.0, 420.0),
            ("cp-scroll", Vector::new(0.0, scroll_y)),
            h_a,
            h_b,
        ),
        0.5,
        0.5,
        Some(0.85 * 360.0),
    );
}

/// W117 review LOW: RTL (Arabic) drag on the hue bar puts the handle under the pointer
/// (mirrored: left = 360 deg, right = 0 deg) at any window position and scale.
#[test]
fn w117_review_rtl_drag_on_hue_bar_puts_handle_under_pointer() {
    use iced::{Size, Vector};
    let _ar = crate::testing::arabic();
    let win = Size::new(1200.0, 900.0);
    let sq_w = WIDTH - 2.0 * PAD;
    let hue_y = PAD + SQUARE_H + space::GAP + HUE_H / 2.0;

    let check_hue = |label: &str, got: Vec<M>, want_h: f32| {
        let last = got
            .into_iter()
            .filter_map(|m| match m {
                M::Hsv(h) => Some(h),
                _ => None,
            })
            .next_back()
            .unwrap_or_else(|| panic!("{label}: expected Hsv"));
        assert!(
            (last.h - want_h).abs() <= 4.0,
            "{label}: hue {} vs expected {want_h}",
            last.h
        );
    };

    // 1. Pinned at offset in RTL
    let off = Point::new(280.0, 170.0);
    let h_from = Point::new(off.x + PAD + 0.80 * sq_w, off.y + hue_y);
    let h_to = Point::new(off.x + PAD + 0.25 * sq_w, off.y + hue_y);
    let got = shot::press_move(
        iced::widget::pin(picker(start())).position(off).into(),
        win,
        h_from,
        h_to,
    );
    check_hue("rtl pin hue", got, (1.0 - 0.25) * 360.0);

    // 2. Floated + translated in RTL
    let tx = Vector::new(420.0, 260.0);
    let floated = || -> Element<'static, M> {
        iced::widget::float(picker(start()))
            .translate(move |_, _| tx)
            .into()
    };
    let h_from = Point::new(tx.x + PAD + 0.15 * sq_w, tx.y + hue_y);
    let h_to = Point::new(tx.x + PAD + 0.70 * sq_w, tx.y + hue_y);
    check_hue(
        "rtl float hue",
        shot::press_move(floated(), win, h_from, h_to),
        (1.0 - 0.70) * 360.0,
    );

    // 3. Floated + translated + 1.5x scaled in RTL
    let k = 1.5_f32;
    let scaled = || -> Element<'static, M> {
        iced::widget::float(container(picker(start())).height(340.0))
            .scale(k)
            .translate(move |_, _| Vector::new(300.0, 200.0))
            .into()
    };
    let centre = Point::new(WIDTH / 2.0, 170.0);
    let map = |local: Point| {
        Point::new(
            centre.x + 300.0 + (local.x - centre.x) * k,
            centre.y + 200.0 + (local.y - centre.y) * k,
        )
    };
    let h_a = map(Point::new(PAD + 0.75 * sq_w, hue_y));
    let h_b = map(Point::new(PAD + 0.30 * sq_w, hue_y));
    check_hue(
        "rtl scaled float hue",
        shot::press_move(scaled(), win, h_a, h_b),
        (1.0 - 0.30) * 360.0,
    );
}
