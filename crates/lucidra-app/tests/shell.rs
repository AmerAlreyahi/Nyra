// SPDX-License-Identifier: GPL-3.0-or-later
//! Golden snapshots of the shell (PLAN.md §14): the window's real `view`, drawn headlessly by the
//! kit's CPU renderer at 1280 x 800, in Daylight and Sapphire, English (LTR) and Arabic (RTL).
//! Compared on Linux only (the bundled Inter is the UI font there, as the kit's goldens);
//! `LUCIDRA_UPDATE_GOLDEN=1` writes them anew (then look at every one). Files:
//! `tests/fixtures/shell-<name>-<theme>-<dir>@<scale>x.png`.
use std::path::PathBuf;

use iced::Size;
use lucidra_app::app::{Message, Modal, SettingsPage, State};
use lucidra_app::route::Route;
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::testing::{self, Direction, ThemeId};

const SIZE: Size = Size::new(1280.0, 800.0);

fn state(theme: ThemeId, dir: Direction) -> State {
    let mut settings = Settings::default();
    settings.appearance.mode = match theme {
        ThemeId::Daylight => ThemeMode::Light,
        ThemeId::Sapphire => ThemeMode::Dark,
    };
    settings.appearance.language = match dir {
        Direction::Ltr => "en".into(),
        Direction::Rtl => "ar".into(),
    };
    State::new(settings)
}

fn file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.png"))
}

/// Draws `prepare`d states in every theme and direction (`scales` per case) and compares them.
fn check(name: &str, scales: &[f32], prepare: impl Fn(&mut State)) {
    check_in(name, &ThemeId::ALL, scales, prepare);
}

/// `check` in `themes` only.
fn check_in(name: &str, themes: &[ThemeId], scales: &[f32], prepare: impl Fn(&mut State)) {
    let cases: Vec<(ThemeId, Direction)> = (themes.iter())
        .flat_map(|&theme| Direction::ALL.map(|dir| (theme, dir)))
        .collect();
    check_cases(name, &cases, scales, prepare);
}

/// `check` in the (theme, direction) `cases` only.
fn check_cases(
    name: &str,
    cases: &[(ThemeId, Direction)],
    scales: &[f32],
    prepare: impl Fn(&mut State),
) {
    if !testing::goldens_comparable() {
        return;
    }
    let update = std::env::var_os("LUCIDRA_UPDATE_GOLDEN").is_some();
    let mut failed = Vec::new();
    for &(theme, dir) in cases {
        let mut s = state(theme, dir);
        prepare(&mut s);
        for &scale in scales {
            let (w, h, px) =
                testing::render_rgba(|| lucidra_app::view::view(&s), SIZE, scale, theme, dir);
            let path = file(&format!(
                "shell-{name}-{}-{}@{scale}x",
                theme.id(),
                dir.id()
            ));
            if update {
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                testing::write_png(&path, w, h, &px).unwrap();
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                failed.push(format!("{}: no golden", path.display()));
                continue;
            };
            let (gw, gh, golden) = testing::decode_png(&bytes).unwrap();
            if (gw, gh) != (w, h) {
                failed.push(format!("{}: {w}x{h}, golden {gw}x{gh}", path.display()));
                continue;
            }
            // tiny anti-aliasing differences between CPUs are fine (as the kit's goldens)
            let off = (px.chunks(4).zip(golden.chunks(4)))
                .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 24))
                .count();
            if off * 1000 > (w * h) as usize {
                if let Some(out) = std::env::var_os("LUCIDRA_GOLDEN_OUT") {
                    let p = PathBuf::from(out).join(path.file_name().unwrap());
                    let _ = testing::write_png(&p, w, h, &px);
                }
                failed.push(format!("{}: {off} pixels differ", path.display()));
            }
        }
    }
    lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn timeline() {
    check("timeline", &[1.0, 2.0], |_| {});
}

#[test]
fn sidebar_collapsed() {
    check("collapsed", &[1.0], |s| {
        let _ = s.update(Message::ToggleSidebar);
        let _ = s.update(Message::ToggleGroup(lucidra_app::app::Group::Organise));
        let _ = s.update(Message::Go(Route::Music));
    });
}

#[test]
fn organise_closed_on_a_placeholder() {
    check("videos", &[1.0], |s| {
        let _ = s.update(Message::ToggleGroup(lucidra_app::app::Group::Organise));
        let _ = s.update(Message::Go(Route::Videos));
    });
}

#[test]
fn settings_appearance() {
    check("settings-appearance", &[1.0], |s| {
        let _ = s.update(Message::OpenSettings);
        assert_eq!(s.modal, Modal::Settings(SettingsPage::Appearance));
    });
}

/// The search's results in the left card, in the page list's place, never over the page
/// (ADR 0007, owner 2026-12-06): English matches in the Arabic window too.
#[test]
fn settings_search_in_card() {
    let cases = [
        (ThemeId::Sapphire, Direction::Ltr),
        (ThemeId::Sapphire, Direction::Rtl),
        (ThemeId::Daylight, Direction::Ltr),
    ];
    check_cases("settings-search", &cases, &[1.0], |s| {
        let _ = s.update(Message::OpenSettings);
        let _ = s.update(Message::SettingsSearch("language".into()));
        assert!(s.find.open());
        assert!(s.find.total() >= 1);
    });
}

/// Nothing matches: the empty line in the card, the page list gone.
#[test]
fn settings_search_empty() {
    check_cases(
        "settings-search-none",
        &[(ThemeId::Sapphire, Direction::Ltr)],
        &[1.0],
        |s| {
            let _ = s.update(Message::OpenSettings);
            let _ = s.update(Message::SettingsSearch("zzqx".into()));
            assert!(s.find.open());
            assert_eq!(s.find.total(), 0);
        },
    );
}

#[test]
fn settings_sources() {
    check("settings-sources", &[1.0], |s| {
        let _ = s.update(Message::OpenSettings);
        let _ = s.update(Message::SettingsPage(SettingsPage::Sources));
    });
}

#[test]
fn shortcut_sheet() {
    check("shortcuts", &[1.0], |s| {
        let _ = s.update(Message::ToggleShortcuts);
    });
}
