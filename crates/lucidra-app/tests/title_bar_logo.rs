// SPDX-License-Identifier: GPL-3.0-or-later
//! The title bar's logo sits over the sidebar rows' icon column (owner, 2026-12-16): the mark's
//! ink starts where the Collapse icon's ink does, measured on the real render.
use iced::Size;
use lucidra_app::app::State;
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::testing::{self, Direction, ThemeId};

/// The ink's edge nearest the window's start in `ys` between `xs` (columns counted from the
/// start edge), against the pixel at `bg_x`.
fn edge(
    px: &[u8],
    w: usize,
    dir: Direction,
    xs: std::ops::Range<usize>,
    ys: std::ops::Range<usize>,
    bg_x: usize,
) -> usize {
    let col = |x: usize| match dir {
        Direction::Ltr => x,
        Direction::Rtl => w - 1 - x,
    };
    let at = |x: usize, y: usize| {
        let i = (y * w + col(x)) * 4;
        [px[i], px[i + 1], px[i + 2]]
    };
    xs.clone()
        .find(|&x| {
            ys.clone().any(|y| {
                let bg = at(bg_x, y);
                at(x, y).iter().zip(bg).any(|(a, b)| a.abs_diff(b) > 24)
            })
        })
        .expect("ink")
}

/// AC-OF-1: the logo's start edge equals the Collapse icon's (±2 px for the two glyphs' own
/// margins), in both themes and directions. Not on macOS: there the native traffic lights hold
/// the bar's start and the logo follows them (`TRAFFIC_LIGHTS_W`), as before.
#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "the traffic lights hold the bar's start on macOS"
)]
fn ac_of_1_the_logo_lines_up_with_the_sidebar_icons() {
    for theme in ThemeId::ALL {
        for dir in Direction::ALL {
            let mut settings = Settings::default();
            settings.appearance.mode = match theme {
                ThemeId::Daylight => ThemeMode::Light,
                ThemeId::Sapphire => ThemeMode::Dark,
            };
            settings.appearance.language = match dir {
                Direction::Ltr => "en".into(),
                Direction::Rtl => "ar".into(),
            };
            settings.window.maximized = true;
            let mut s = State::new(settings);
            s.build_id = "0000000";
            let size = Size::new(1280.0, 800.0);
            s.window_size = size;
            let (w, _, px) =
                testing::render_rgba(|| lucidra_app::view::view(&s), size, 1.0, theme, dir);
            let w = w as usize;
            // the bar's own tone at its start edge; the card's tone inside the sidebar
            let logo = edge(&px, w, dir, 0..70, 10..38, 1);
            let icon = edge(&px, w, dir, 16..80, 70..110, 14);
            eprintln!("{} {}: logo {logo} icon {icon}", theme.id(), dir.id());
            assert!(
                logo.abs_diff(icon) <= 2,
                "{theme:?} {dir:?}: {logo} vs {icon}"
            );
        }
    }
}
