// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/segmented.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
/// The width a pill gives its label is at least what the text widget lays
/// out for it, so a label never wraps ("Wait for me" broke on Windows:
/// measured kerned, drawn unkerned).
#[test]
fn a_label_measures_as_the_text_widget_lays_it_out() {
    use super::super::text::{font, width};
    use super::super::tokens::Role;
    use iced::advanced::text::{self, Paragraph as _};
    type P = <iced::Renderer as text::Renderer>::Paragraph;
    let _ = super::super::text::ui_font_name(); // the fonts loaded
    for label in [
        "Wait for me",
        "Run at once",
        "Snap to box",
        "AVA Wave",
        "Off",
    ] {
        let laid = P::with_text(text::Text {
            content: label,
            bounds: iced::Size::INFINITE,
            size: iced::Pixels(Role::CONTROL.size),
            line_height: text::LineHeight::Relative(1.25),
            font: font(Role::CONTROL),
            align_x: text::Alignment::Default,
            align_y: iced::alignment::Vertical::Top,
            shaping: text::Shaping::default(),
            wrapping: text::Wrapping::default(),
        })
        .min_width();
        let ours = width(label, Role::CONTROL.size, font(Role::CONTROL));
        assert!(
            ours.ceil() >= laid,
            "{label}: measured {ours}, laid out {laid}"
        );
    }
}

/// Every pill holds its label as drawn, Arabic too (7 px a letter was
/// too narrow for Arabic: the labels ran into each other).
#[test]
fn every_pill_holds_its_label() {
    use super::super::text::{font, width};
    use super::super::tokens::Role;
    for label in [
        "Off",
        "On",
        "Keep",
        "Remove",
        "إيقاف",
        "تشغيل",
        "النظام",
        "داكن",
    ] {
        let drawn = width(label, Role::CONTROL.size, font(Role::CONTROL));
        assert!(drawn > 0.0, "{label}");
        assert!(super::pill_width(label) >= drawn + 24.0, "{label}: {drawn}");
    }
}

/// AC-ML-4 (GLIDE): the filter chips' one thumb is drawn at the old chip at 0, at the new one at
/// 1 and between them in the middle; at rest the chosen chip looks the same either way.
#[test]
fn ac_ml_4_the_filter_chip_thumb_moves_between_chips() {
    use crate::testing::shot;
    let opts = [(0, "All media"), (1, "Photos"), (2, "Videos")];
    let at = |from: i32, chosen: i32, k: f32| {
        let v: iced::Element<'_, ()> = super::filters(&opts, chosen, from, k, |_| ());
        shot::render(v, 300, 40)
    };
    let (start, mid, end) = (at(0, 2, 0.0), at(0, 2, 0.5), at(0, 2, 1.0));
    assert_ne!(start, mid);
    assert_ne!(mid, end);
    assert_ne!(start, end);
    // (arrived: the same picture as a row that never moved)
    assert_eq!(end, at(2, 2, 1.0));
}
