// SPDX-License-Identifier: GPL-3.0-or-later
//! The Categories page and its sidebar row (owner 2026-12-22, design A): AC-CAT-5 the sidebar's
//! count of categories with something in them, AC-CAT-6 the page in both directions (goldens
//! `categories-*`), AC-CAT-7 the empty state's link to Smart categories, AC-CAT-8 the groups.
mod common;

use std::sync::Arc;
use std::time::Duration;

use lucidra_app::app::{Message, Modal, SettingsPage, State};
use lucidra_app::library::categories::CategoriesRead;
use lucidra_app::library::{Inbox, Msg};
use lucidra_app::route::Route;
use lucidra_app::settings_search::Spot;
use lucidra_core::settings::Settings;
use lucidra_kit::testing::{self, Direction, ThemeId, shot};
use lucidra_library::categories::summary::Tile;
use lucidra_media::image::Rgba;

use common::goldens::{self, SIZE, TODAY, fill};

fn state() -> State {
    common::gpu();
    let mut settings = Settings::default();
    settings.window.maximized = true;
    let mut s = State::new(settings);
    s.window_size = SIZE;
    fill(&mut s, common::catalog(60), true);
    s.library.today = TODAY;
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    s
}

/// A cover's mock: two tones, so a crop or a stretch shows.
fn picture(i: usize) -> Rgba {
    let tone = [
        [196u8, 140, 120],
        [120, 150, 196],
        [150, 196, 130],
        [196, 170, 110],
    ][i % 4];
    let pixels = (0..160 * 160)
        .flat_map(|p| {
            let shade = if p / 160 < 100 { 0 } else { 50 };
            [tone[0] - shade, tone[1] - shade, tone[2] - shade, 255]
        })
        .collect();
    Rgba {
        width: 160,
        height: 160,
        pixels,
    }
}

/// What a read would answer for `list` (id, count); the last has no thumbnail yet.
fn read(list: &[(&'static str, u32)]) -> CategoriesRead {
    CategoriesRead {
        tiles: list
            .iter()
            .enumerate()
            .map(|(i, &(id, count))| Tile {
                id,
                count,
                videos: id.starts_with("res_"),
                cover: [i as u8; 32],
            })
            .collect(),
        pictures: (0..list.len().saturating_sub(1))
            .map(|i| ([i as u8; 32], picture(i)))
            .collect(),
    }
}

const SOME: [(&str, u32); 9] = [
    ("cat", 12),
    ("beach", 1204),
    ("food", 86),
    ("res_4k", 310),
    ("res_fhd", 42),
    ("vertical", 911),
    ("wallpaper_desktop", 57),
    ("selfie", 33),
    ("screenshot", 140),
];

fn open(s: &mut State, list: &[(&'static str, u32)]) {
    let _ = s.update(Message::Go(Route::Categories));
    let _ = s.update(Message::Library(Msg::In(Inbox::Categories(Some(
        Arc::new(read(list)),
    )))));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
}

/// The words on screen, without direction marks: the direction is one for the whole process, and
/// the right-to-left test beside this one sets it.
fn texts(s: &State) -> Vec<String> {
    shot::texts(lucidra_app::view::view(s))
        .into_iter()
        .map(|t| t.trim_start_matches('\u{200f}').to_string())
        .collect()
}

#[test]
fn ac_cat_5_the_sidebar_counts_the_categories_that_have_something() {
    let mut s = state();
    let row = |t: &[String]| t.iter().any(|x| x == "Categories");
    assert!(row(&texts(&s)), "the row is there before any read");
    open(&mut s, &SOME);
    assert_eq!(s.library.categories.count, "9");
    assert!(texts(&s).iter().any(|x| x == "9"), "{:?}", texts(&s));
    // a category page keeps the row lit: the same sidebar as on the list's page
    let _ = s.update(Message::Go(Route::Category("cat")));
    assert_eq!(s.route().focus_id(), Route::Categories.focus_id());
}

#[test]
fn ac_cat_8_groups_hide_the_empty_ones_and_keep_their_order() {
    let mut s = state();
    open(&mut s, &SOME);
    let t = texts(&s);
    let at = |w: &str| t.iter().position(|x| x == w);
    let order = [
        "From the picture",
        "Beach",
        "Food",
        "Cat",
        "Resolution",
        "4K",
        "Full HD",
        "Orientation and shape",
        "Vertical",
        "Wallpapers",
        "Desktop wallpapers",
        "Captures",
        "Screenshots",
        "Selfies",
    ];
    let found: Vec<_> = order.iter().map(|w| at(w)).collect();
    assert!(found.iter().all(Option::is_some), "{found:?} {t:?}");
    assert!(found.windows(2).all(|w| w[0] < w[1]), "{found:?} {t:?}");
    for hidden in ["8K", "2K", "Horizontal", "Bursts", "Phone wallpapers"] {
        assert!(at(hidden).is_none(), "{hidden}: {t:?}");
    }
}

/// The counts: "photos", or "items" for a category that holds a video (here the resolutions),
/// with Arabic's one, two, few and many, and the captures group named in both languages.
#[test]
fn ac_cat_8_counts_say_items_only_where_there_are_videos() {
    let list = [
        ("beach", 1),
        ("food", 2),
        ("cat", 103),
        ("square", 11),
        ("res_4k", 5),
        ("screenshot", 1),
    ];
    let mut s = state();
    open(&mut s, &list);
    let t = texts(&s);
    for want in [
        "1 photo",
        "2 photos",
        "103 photos",
        "11 photos",
        "5 items",
        "Captures",
    ] {
        assert!(t.iter().any(|x| x == want), "{want}: {t:?}");
    }
    s.settings.appearance.language = "ar".into();
    let t = texts(&s);
    for want in [
        "صورة واحدة",
        "صورتان",
        "103 صور",
        "11 صورة",
        "5 عناصر",
        "اللقطات",
    ] {
        assert!(t.iter().any(|x| x == want), "{want}: {t:?}");
    }
}

#[test]
fn ac_cat_7_the_empty_state_links_to_smart_categories() {
    let mut s = state();
    open(&mut s, &[]);
    let t = texts(&s);
    assert!(
        t.iter().any(|x| x == "Settings › Smart categories"),
        "{t:?}"
    );
    let _ = s.update(Message::SettingsAt(SettingsPage::Library, Spot::Smart));
    assert!(matches!(s.modal, Modal::Settings(SettingsPage::Library)));
    assert_eq!(s.mark.map(|m| m.0), Some(Spot::Smart));
}

#[test]
fn ac_cat_6_the_page_draws_right_to_left_in_its_own_words() {
    let draw = |dir| {
        let mut s = state();
        s.settings.appearance.language = "ar".into();
        open(&mut s, &SOME);
        testing::render_rgba_in(
            || lucidra_app::view::view(&s),
            SIZE,
            1.0,
            ThemeId::Daylight.theme(),
            dir,
        )
        .2
    };
    assert_ne!(draw(Direction::Ltr), draw(Direction::Rtl));
}

#[test]
fn ac_cat_6_golden_pages() {
    goldens::check("categories", "categories", "page", state, |s| {
        open(s, &SOME)
    });
    goldens::check("categories", "categories", "empty", state, |s| open(s, &[]));
}
