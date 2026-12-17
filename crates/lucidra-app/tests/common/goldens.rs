// SPDX-License-Identifier: GPL-3.0-or-later
//! What the golden tests of the library pages share: mock thumbnails for a catalog, and the loop
//! over Daylight, Sapphire and OLED, LTR and RTL against `fixtures/<prefix>-<name>-<theme>-<dir>@1x.png`
//! (`LUCIDRA_UPDATE_GOLDEN=1` writes them anew; then look at every one).
#![allow(dead_code)]
use std::path::PathBuf;

use iced::Size;
use iced::widget::image::Handle;
use lucidra_app::app::State;
use lucidra_app::library::Thumb;
use lucidra_core::settings::ThemeMode;
use lucidra_kit::testing::mock::{self, Scene};
use lucidra_kit::testing::{self, Direction, ThemeId};
use lucidra_library::{Catalog, Kind};

pub const SIZE: Size = Size::new(1280.0, 800.0);
/// 6 December 2026 (days since 1970-01-01): "today" in the goldens.
pub const TODAY: i64 = 20_793;

/// A mock picture at `aspect` (a few shared handles: scenes by aspects, as the app shares a
/// texture per thumbnail).
pub fn thumb(seed: u64, aspect: f32) -> Thumb {
    thread_local! {
        static HANDLES: std::cell::RefCell<std::collections::HashMap<(u64, u32, u32), Handle>> =
            std::cell::RefCell::new(std::collections::HashMap::new());
    }
    let (w, h) = match aspect >= 1.0 {
        true => (320, (320.0 / aspect).round() as u32),
        false => ((320.0 * aspect).round() as u32, 320),
    };
    let handle = HANDLES.with(|m| {
        m.borrow_mut()
            .entry((seed % 7, w, h))
            .or_insert_with(|| mock::handle(Scene::pick(seed % 7), w, h, seed % 7))
            .clone()
    });
    Thumb::Picture {
        handle,
        w,
        h,
        final_: true,
        tier: 320,
    }
}

/// Shows `cat` with a picture for each photo; a video gets one only when `portrait` (a phone's
/// 9:16 clip), else its plain tile.
pub fn fill(s: &mut State, mut cat: Catalog, portrait: bool) {
    if portrait {
        for it in cat.items.iter_mut().filter(|it| it.kind == Kind::Video) {
            (it.width, it.height) = (1080, 1920);
        }
    }
    s.library.show(cat);
    s.library.today = TODAY;
    let cat = s.library.catalog.clone().unwrap();
    for (i, it) in cat.items.iter().enumerate() {
        match it.kind {
            Kind::Image => {
                s.library
                    .thumbs
                    .insert(it.id, thumb(i as u64 * 7 + 3, it.aspect()), 1000)
            }
            Kind::Video if portrait => {
                s.library
                    .thumbs
                    .insert(it.id, thumb(i as u64 * 7 + 5, it.aspect()), 1000)
            }
            _ => s.library.thumbs.insert(it.id, Thumb::None, 64),
        }
    }
}

pub fn file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.png"))
}

/// `make()` drawn (after `prepare`) in Daylight, Sapphire (24 of tolerance) and OLED (none:
/// nothing may turn black on black), LTR and RTL, against the fixtures of `prefix` and `name`.
pub fn check(
    feature: &str,
    prefix: &str,
    name: &str,
    make: impl Fn() -> State,
    prepare: impl Fn(&mut State),
) {
    let all = [("daylight", 24), ("sapphire", 24), ("oled", 0)];
    check_in(feature, prefix, name, make, prepare, &all, &Direction::ALL);
}

/// `check` in the given themes (id, slack) and directions only.
pub fn check_in(
    feature: &str,
    prefix: &str,
    name: &str,
    make: impl Fn() -> State,
    prepare: impl Fn(&mut State),
    themes: &[(&str, u8)],
    dirs: &[Direction],
) {
    check_cropped(feature, prefix, name, make, prepare, themes, dirs, None);
}

/// `check_in`, keeping only the window's top `crop` rows when given (the title bar: a crop of a
/// state that only changes there is a smaller golden with the same proof).
#[allow(clippy::too_many_arguments)]
pub fn check_cropped(
    feature: &str,
    prefix: &str,
    name: &str,
    make: impl Fn() -> State,
    prepare: impl Fn(&mut State),
    themes: &[(&str, u8)],
    dirs: &[Direction],
    crop: Option<u32>,
) {
    if !testing::goldens_comparable() {
        return;
    }
    let mut failed = Vec::new();
    for &(id, slack) in themes {
        for &dir in dirs {
            let mut s = make();
            s.settings.appearance.language = match dir {
                Direction::Ltr => "en".into(),
                Direction::Rtl => "ar".into(),
            };
            s.settings.appearance.mode = match id {
                "daylight" => ThemeMode::Light,
                "sapphire" => ThemeMode::Dark,
                _ => ThemeMode::Oled,
            };
            prepare(&mut s);
            let theme = match id {
                "oled" => &lucidra_kit::themes::OLED,
                "daylight" => ThemeId::Daylight.theme(),
                _ => ThemeId::Sapphire.theme(),
            };
            // (a cropped title bar is drawn at the state's own width: the narrow window's goldens)
            let size = match crop {
                Some(_) => s.window_size,
                None => SIZE,
            };
            let (w, h, mut px) =
                testing::render_rgba_in(|| lucidra_app::view::view(&s), size, 1.0, theme, dir);
            lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
            let h = match crop {
                Some(rows) => {
                    px.truncate(w as usize * rows as usize * 4);
                    rows.min(h)
                }
                None => h,
            };
            let path = file(&format!("{prefix}-{name}-{id}-{}@1x", dir.id()));
            let label = format!("{name}-{id}-{}", dir.id());
            if let Err(e) =
                testing::golden::compare_within(&path, feature, &label, w, h, &px, slack)
            {
                failed.push(e);
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// The title bar of `prepare`d state (`name`: a pill state), all themes and both directions.
pub fn check_in_crop(name: &str, prepare: impl Fn(&mut State), size: Size) {
    let all = [("daylight", 24), ("sapphire", 24), ("oled", 0)];
    check_cropped(
        "act",
        "act",
        name,
        || {
            let mut s = crate::common::act::state_in(false, size, false);
            s.window_size = size;
            s
        },
        prepare,
        &all,
        &Direction::ALL,
        Some(58),
    );
}
