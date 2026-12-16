// SPDX-License-Identifier: GPL-3.0-or-later
//! The public headless renderer (`lucidra_kit::testing`), as other crates use it.
use iced::widget::container;
use iced::{Element, Fill, Size};
use lucidra_kit::testing::{Direction, ThemeId, decode_png, render_png, render_rgba};
use lucidra_kit::{text, themes, tokens::Role};

fn view() -> Element<'static, ()> {
    // A line of text in reading order: at the start edge (left in LTR, right in RTL).
    let rtl = lucidra_kit::dir::rtl();
    let line = text::text(Role::ROW_TITLE, if rtl { "مرحبا" } else { "Hello" });
    let c = container(line).width(Fill).height(Fill).padding(8);
    match rtl {
        true => c.align_right(Fill).into(),
        false => c.into(),
    }
}

/// The columns holding ink unlike the top-left (window) pixel: (first, last).
fn ink(w: u32, h: u32, px: &[u8]) -> (u32, u32) {
    let bg = &px[..4];
    let cols: Vec<u32> = (0..w)
        .filter(|&x| (0..h).any(|y| &px[((y * w + x) * 4) as usize..][..4] != bg))
        .collect();
    (*cols.first().expect("ink"), *cols.last().unwrap())
}

#[test]
fn renders_any_view_at_its_scale_theme_and_direction() {
    let size = Size::new(200.0, 40.0);
    for theme in ThemeId::ALL {
        for scale in [1.0, 2.0] {
            let (w, h, px) = render_rgba(view, size, scale, theme, Direction::Ltr);
            assert_eq!((w, h), ((200.0 * scale) as u32, (40.0 * scale) as u32));
            assert_eq!(px.len(), (w * h * 4) as usize);
            let bg = theme.theme().c.bg;
            let want = [bg.r, bg.g, bg.b].map(|v| (v * 255.0).round() as i32);
            for (k, v) in want.iter().enumerate() {
                assert!(
                    (i32::from(px[k]) - v).abs() <= 1,
                    "{theme:?}: window colour"
                );
            }
        }
    }
    let (w, h, ltr) = render_rgba(view, size, 1.0, ThemeId::Sapphire, Direction::Ltr);
    let (lo, _) = ink(w, h, &ltr);
    assert!(lo < 40, "LTR text at the left: {lo}");
    let (w, h, rtl) = render_rgba(view, size, 1.0, ThemeId::Sapphire, Direction::Rtl);
    let (_, hi) = ink(w, h, &rtl);
    assert!(hi > 160, "RTL text at the right: {hi}");
    // the theme and direction are restored after the render
    assert_eq!(themes::current().id, "sapphire");
    assert!(!lucidra_kit::dir::rtl());
}

#[test]
fn writes_a_png() {
    let dir = std::env::temp_dir().join(format!("lucidra-kit-render-{}", std::process::id()));
    let path = dir.join("nested/hello@2x.png");
    render_png(
        view,
        Size::new(120.0, 30.0),
        2.0,
        ThemeId::Daylight,
        Direction::Rtl,
        &path,
    )
    .unwrap();
    let (w, h, px) = decode_png(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!((w, h, px.len()), (240, 60, 240 * 60 * 4));
    std::fs::remove_dir_all(dir).unwrap();
}
