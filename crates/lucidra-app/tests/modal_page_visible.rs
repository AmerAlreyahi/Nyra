// SPDX-License-Identifier: GPL-3.0-or-later
//! The page behind Settings and the search window stays in view where there is no glass (the
//! software renderer, a device without glass): a light dim, no blur (owner 2026-12-16: "i said
//! blur it, not hide it"). The GPU path's own probe: `settings_blur_gpu.rs`.
use iced::Size;
use lucidra_app::app::{Message, State};
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::testing::{self, Direction, ThemeId};

const SIZE: Size = Size::new(1280.0, 800.0);

fn state(mode: ThemeMode) -> State {
    let mut settings = Settings::default();
    settings.appearance.mode = mode;
    let mut s = State::new(settings);
    s.build_id = "0000000";
    s
}

fn luma(s: &State, theme: ThemeId) -> f64 {
    let (_, _, f) = testing::render_rgba(
        || lucidra_app::view::view(s),
        SIZE,
        1.0,
        theme,
        Direction::Ltr,
    );
    let (mut sum, mut n) = (0f64, 0f64);
    // (the strip left of the card: the sidebar)
    for y in 100..700usize {
        for x in 20..110usize {
            let i = (y * 1280 + x) * 4;
            sum += 0.2126 * f64::from(f[i])
                + 0.7152 * f64::from(f[i + 1])
                + 0.0722 * f64::from(f[i + 2]);
            n += 1.0;
        }
    }
    sum / n
}

#[test]
fn ac_modal_bg_2_the_dim_leaves_the_page_in_view() {
    for (mode, theme) in [
        (ThemeMode::Light, ThemeId::Daylight),
        (ThemeMode::Dark, ThemeId::Sapphire),
    ] {
        for open in [Message::OpenSettings, Message::FocusSearch] {
            let page = luma(&state(mode), theme);
            let mut s = state(mode);
            let _ = s.update(open.clone());
            let behind = luma(&s, theme);
            let ratio = behind / page;
            eprintln!("{mode:?} {open:?}: ratio {ratio:.3}");
            // (a ~35 % dim keeps 65 %; the old 55 % kept 45 %)
            assert!(
                ratio >= 0.6,
                "{mode:?} {open:?}: page at {ratio:.2} of itself"
            );
        }
    }
}
