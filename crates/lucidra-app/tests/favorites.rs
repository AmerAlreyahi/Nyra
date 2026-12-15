// SPDX-License-Identifier: GPL-3.0-or-later
//! Goldens of Favorites (docs/specs/favorites.md, AC-FAV-5): the page with items (tiles wear the
//! heart), the empty page, and the Viewer with the heart on and off. Daylight, Sapphire and OLED,
//! English (LTR) and Arabic (RTL); `LUCIDRA_UPDATE_GOLDEN=1` writes them anew (look at each).
mod common;

use std::path::PathBuf;
use std::time::Duration;

use lucidra_app::app::{Message, State};
use lucidra_app::route::Route;
use lucidra_core::settings::Settings;
use lucidra_kit::testing::mock::{Scene, rgba};
use lucidra_library::{Catalog, Kind};
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::{Format, Header};

use common::goldens::{self, SIZE, TODAY, fill};

/// Ten photos a day for a few days; every 7th a film; `marked(i)` are the favourites.
fn catalog(n: usize, marked: impl Fn(usize) -> bool) -> Catalog {
    let mut cat = common::catalog(n);
    let mut day = TODAY;
    for (i, it) in cat.items.iter_mut().enumerate() {
        if i % 6 == 0 && i > 0 {
            day -= [1, 2, 5, 9, 3][i / 6 % 5];
        }
        it.date = day * 86_400 + 3600 * (9 + (i % 6) as i64);
        if i % 7 == 3 {
            it.kind = Kind::Video;
            it.duration_ms = 42_000;
        }
        it.favorite = marked(i);
    }
    cat
}

fn state(cat: Catalog) -> State {
    common::gpu();
    let mut settings = Settings::default();
    settings.window.maximized = true;
    let mut s = State::new(settings);
    s.window_size = SIZE;
    fill(&mut s, cat, true);
    s
}

fn page(s: &mut State) {
    let _ = s.update(Message::Go(Route::Favorites));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
}

/// AC-FAV-5: the page with items: every third item, photos and films, by day.
#[test]
fn ac_fav_5_golden_page_with_items() {
    goldens::check(
        "favorites",
        "favorites",
        "page",
        || state(catalog(60, |i| i % 3 == 0)),
        page,
    );
}

/// AC-FAV-5: the empty page.
#[test]
fn ac_fav_5_golden_empty_page() {
    goldens::check(
        "favorites",
        "favorites",
        "empty",
        || state(catalog(60, |_| false)),
        page,
    );
}

fn header() -> Header {
    Header {
        width: 4080,
        height: 3072,
        format: Format::Jpeg,
        orientation: Orientation::default(),
        file_bytes: 3_100_000,
    }
}

/// The Viewer on `/pics/IMG_000000.jpg` (the first of the catalog), a favourite or not.
fn viewer(on: bool) -> State {
    let mut s = state(catalog(60, |i| on && i == 0));
    let (w, h) = (1920, (1920.0 * 3072.0 / 4080.0_f32).round() as u32);
    let px = rgba(Scene::Mountains, w, h, 1);
    let files: Vec<PathBuf> = (0..3)
        .map(|i| PathBuf::from(format!("/pics/IMG_{i:06}.jpg")))
        .collect();
    s.viewer.viewport = SIZE;
    s.viewer.show_decoded(files, 0, header(), (w, h, px), None);
    s
}

/// AC-FAV-5: the Viewer's toolbar with the heart on (filled, accent) ...
#[test]
fn ac_fav_5_golden_viewer_heart_on() {
    goldens::check(
        "favorites",
        "favorites",
        "viewer-on",
        || viewer(true),
        |_| {},
    );
}

/// ... and off (an outline).
#[test]
fn ac_fav_5_golden_viewer_heart_off() {
    goldens::check(
        "favorites",
        "favorites",
        "viewer-off",
        || viewer(false),
        |_| {},
    );
}
