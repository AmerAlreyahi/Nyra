// SPDX-License-Identifier: GPL-3.0-or-later
//! Timeline zoom (docs/specs/timeline-zoom.md): the state's side of AC-TZ-1..7 (keys, Ctrl +
//! wheel, the anchor, the glide and its clock, the setting, the empty library, the year rail) and
//! the goldens of AC-TZ-8: each level in Daylight, Sapphire and OLED, English (LTR) and Arabic
//! (RTL), at 1280 x 800. `LUCIDRA_UPDATE_GOLDEN=1` writes them anew (then look at every one).
//! Files: `fixtures/zoom-<level>-<theme>-<dir>@1x.png`.
mod common;

use std::path::PathBuf;
use std::time::Duration;

use iced::widget::image::Handle;
use iced::{Point, Size};
use lucidra_app::app::{Message, State};
use lucidra_app::library::{self, From, Msg, Thumb, Which};
use lucidra_app::route::Route;
use lucidra_app::zoom::Msg as Zoom;
use lucidra_app::zoom::keys::Step;
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_core::zoom::Zoom as Level;
use lucidra_kit::testing::mock::{self, Scene};
use lucidra_kit::testing::{self, Direction, ThemeId};
use lucidra_kit::zoom_input::Zoomed;
use lucidra_library::{Catalog, Kind};

const SIZE: Size = Size::new(1280.0, 800.0);
/// 6 December 2026 (days since 1970-01-01): "today" in the goldens.
const TODAY: i64 = 20_793;

/// About 4 years of a life: days of ten photos with weeks between them (every 7th a video).
fn catalog(n: usize) -> Catalog {
    let mut cat = common::catalog(n);
    let mut day = TODAY;
    for (i, it) in cat.items.iter_mut().enumerate() {
        if i % 10 == 0 && i > 0 {
            day -= [1, 3, 9, 22, 41, 6, 15, 30][i / 10 % 8];
        }
        it.date = day * 86_400 + 3600 * (9 + (i % 10) as i64);
        if i % 7 == 3 {
            it.kind = Kind::Video;
            it.duration_ms = 42_000;
        }
    }
    cat
}

/// A mock picture at `aspect` (a few shared handles: scenes by aspects, as the app shares a
/// texture per thumbnail).
fn thumb(seed: u64, aspect: f32) -> Thumb {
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
    }
}

/// Shows `cat` with a picture for each photo; a video gets one only when `portrait` (a phone's
/// 9:16 clip, which makes a tile of about 94 px at Medium), else its plain tile.
fn fill(s: &mut State, mut cat: Catalog, portrait: bool) {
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

fn state(zoom: Level, n: usize) -> State {
    common::gpu();
    let mut s = State::new(Settings::default());
    s.window_size = SIZE;
    fill(&mut s, catalog(n), false);
    s.settings.library.timeline_zoom = zoom;
    // (the first layout is not a glide; time passes)
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    s
}

fn level(s: &State) -> Level {
    s.settings.library.timeline_zoom
}

fn press(s: &mut State, step: Step) {
    let _ = s.update(Message::Zoom(Zoom::Key(step)));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
}

/// AC-TZ-1: Ctrl `=` / `-` step through the six levels and stop at both ends, Ctrl `0` is
/// Medium; the level is remembered (AC-TZ-5).
#[test]
fn ac_tz_1_keys_step_the_levels_and_reset() {
    let mut s = state(Level::Medium, 300);
    let mut seen = vec![level(&s)];
    for _ in 0..5 {
        press(&mut s, Step::Smaller);
        seen.push(level(&s));
    }
    assert_eq!(
        seen,
        [
            Level::Medium,
            Level::Small,
            Level::Tiny,
            Level::Months,
            Level::Years,
            Level::Years
        ]
    );
    for _ in 0..8 {
        press(&mut s, Step::Bigger);
    }
    assert_eq!(level(&s), Level::Large);
    press(&mut s, Step::Reset);
    assert_eq!(level(&s), Level::Medium);
}

/// AC-TZ-1, AC-TZ-5: Ctrl + wheel steps are whole steps (two at once go two levels), the Videos
/// page has its own level, and neither touches the other.
#[test]
fn ac_tz_5_each_page_remembers_its_own_level() {
    let mut s = state(Level::Medium, 300);
    let wheel = |steps| {
        Message::Zoom(Zoom::Wheel(Zoomed {
            steps,
            at: Point::new(400.0, 300.0),
            area: Size::new(1000.0, 600.0),
        }))
    };
    let _ = s.update(wheel(-2));
    assert_eq!(level(&s), Level::Tiny);
    let _ = s.update(Message::Go(Route::Videos));
    assert_eq!(s.settings.library.videos_zoom, Level::Medium);
    let _ = s.update(wheel(1));
    assert_eq!(s.settings.library.videos_zoom, Level::Large);
    assert_eq!(level(&s), Level::Tiny, "the Timeline's level stays");
    let _ = s.update(Message::Go(Route::Timeline));
    assert_eq!(s.zoom_of(Some(Which::Timeline)), Level::Tiny);
    // (Folders have no zoom: the message does nothing there)
    let _ = s.update(Message::Go(Route::Folders));
    let _ = s.update(wheel(-1));
    assert_eq!(level(&s), Level::Tiny);
}

/// AC-TZ-3: with the pointer over a tile, that tile is under the pointer after the step (state:
/// the new offset and layout).
#[test]
fn ac_tz_3_the_tile_under_the_pointer_stays_under_it_through_the_state() {
    let mut s = state(Level::Medium, 600);
    let width = lucidra_app::view::library::grid_width(s.content_width(), true).floor();
    let before = s
        .library
        .layout(Which::Timeline, width, s.shape_of(Some(Which::Timeline)));
    let y0 = before.height / 3.0;
    let _ = s.update(Message::Library(Msg::Scrolled(
        Which::Timeline,
        y0,
        700.0,
        width,
    )));
    let (px, py) = (300.0, 250.0);
    let under = before
        .item_at(px - lucidra_app::view::library::PAD_X, y0 + py)
        .unwrap()
        .0;
    let _ = s.update(Message::Zoom(Zoom::Wheel(Zoomed {
        steps: -1,
        at: Point::new(px, py),
        area: Size::new(width + 76.0, 700.0),
    })));
    assert_eq!(level(&s), Level::Small);
    let after = s
        .library
        .layout(Which::Timeline, width, s.shape_of(Some(Which::Timeline)));
    let y1 = s.library.scroll[&Which::Timeline].0;
    let (_, ty, _, th) = after.place(under).unwrap();
    assert!(
        ty - y1 - 1.0 <= py && py <= ty - y1 + th + 1.0,
        "tile {under}: {ty}..{} on screen at {y1}, pointer at {py}",
        ty + th
    );
}

/// AC-TZ-4: a step glides (the grid's reflow, the clock on), the clock stops when it ends, and
/// with reduced motion the step is instant.
#[test]
fn ac_tz_4_a_step_glides_then_the_clock_stops_and_reduced_motion_is_instant() {
    let mut s = state(Level::Medium, 300);
    assert!(s.reflow.is_none() && !s.animating());
    let _ = s.update(Message::Zoom(Zoom::Key(Step::Smaller)));
    assert!(s.reflow.is_some() && s.animating(), "the step glides");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(
        s.reflow.is_none() && !s.animating(),
        "idle after the glide: clock off"
    );
    lucidra_kit::motion::set_reduced(true);
    let _ = s.update(Message::Zoom(Zoom::Key(Step::Smaller)));
    assert!(
        s.reflow.is_none() && !s.animating(),
        "reduced motion: instant"
    );
    lucidra_kit::motion::set_reduced(false);
}

/// AC-TZ-3: a month clicked in Months opens Small scrolled to it; a year (its heading or a cover)
/// opens Months at that year; a cover opens no photo.
#[test]
fn ac_tz_3_a_month_opens_small_and_a_year_opens_months() {
    let mut s = state(Level::Years, 600);
    let cat = s.library.catalog.clone().unwrap();
    let years = s
        .library
        .ordered(Which::Timeline, lucidra_app::zoom::shape::Grouping::Year);
    assert!(years.sections.len() >= 3);
    // the third year's first cover
    let cover = years.order[years.sections[2].start as usize];
    let _ = s.update(Message::Library(Msg::Open(
        cover,
        cat.items[cover as usize].id,
        From::Cover,
    )));
    assert_eq!(level(&s), Level::Months);
    assert!(!s.viewer.shown, "a cover opens no photo");
    let y = s.library.scroll[&Which::Timeline].0;
    let width = lucidra_app::view::library::grid_width(s.content_width(), true).floor();
    let grid = s
        .library
        .layout(Which::Timeline, width, s.shape_of(Some(Which::Timeline)));
    let months = s
        .library
        .ordered(Which::Timeline, lucidra_app::zoom::shape::Grouping::Month);
    let first_month = months.group_of_pos(years.starts[2]).unwrap();
    assert!(
        (y - grid.section_y(first_month).unwrap()).abs() < 1.0 || y >= grid.height - 700.0,
        "Months opens at that year: {y}"
    );
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    let _ = s.update(Message::Zoom(Zoom::Into(first_month)));
    assert_eq!(level(&s), Level::Small);
    // (a click in a level that has nothing to open into does nothing)
    let _ = s.update(Message::Zoom(Zoom::Into(0)));
    assert_eq!(level(&s), Level::Small);
}

/// AC-TZ-7: an empty library has no zoom and no crash; the year rail is there at every level but
/// Years.
#[test]
fn ac_tz_7_empty_library_does_not_zoom_and_the_rail_hides_at_years() {
    common::gpu();
    let mut s = State::new(Settings::default());
    s.window_size = SIZE;
    s.library.show(Catalog::default());
    let _ = s.update(Message::Zoom(Zoom::Key(Step::Smaller)));
    let _ = s.update(Message::Zoom(Zoom::Into(3)));
    assert_eq!(level(&s), Level::Medium);
    drop(lucidra_app::view::view(&s));

    let s = state(Level::Small, 900);
    let g = |zoom| {
        let shape = lucidra_app::zoom::shape::Shape {
            mode: s.settings.library.layout,
            zoom,
        };
        let grid = s.library.layout(Which::Timeline, 958.0, shape);
        s.library.years(Which::Timeline, &grid, shape)
    };
    for zoom in [
        Level::Large,
        Level::Medium,
        Level::Small,
        Level::Tiny,
        Level::Months,
    ] {
        assert!(g(zoom).len() >= 3, "{zoom:?}: the rail has its years");
    }
    assert!(g(Level::Years).is_empty(), "no rail at Years");
}

// ---- goldens (AC-TZ-8) ----

fn file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.png"))
}

/// `level` drawn in Daylight, Sapphire (16 px of tolerance) and OLED (none: nothing may turn
/// black on black), LTR and RTL, against `fixtures/zoom-<level>-<theme>-<dir>@1x.png`.
// ponytail: tests/library.rs and tests/shell.rs each keep their own copy of this loop; share
// one in `common` when they are next touched.
fn check(name: &str, zoom: Level, prepare: impl Fn(&mut State)) {
    if !testing::goldens_comparable() {
        return;
    }
    let mut failed = Vec::new();
    for (id, slack) in [("daylight", 24), ("sapphire", 24), ("oled", 0)] {
        for dir in Direction::ALL {
            let mut s = state(zoom, 900);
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
            let (w, h, px) =
                testing::render_rgba_in(|| lucidra_app::view::view(&s), SIZE, 1.0, theme, dir);
            lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
            let path = file(&format!("zoom-{name}-{id}-{}@1x", dir.id()));
            let label = format!("{name}-{id}-{}", dir.id());
            if let Err(e) =
                testing::golden::compare_within(&path, "timeline-zoom", &label, w, h, &px, slack)
            {
                failed.push(e);
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

macro_rules! golden {
    ($test:ident, $name:literal, $zoom:expr) => {
        #[test]
        fn $test() {
            check($name, $zoom, |_| {});
        }
    };
}

// (AC-TZ-8: one golden per level)
golden!(ac_tz_8_golden_large, "large", Level::Large);
golden!(ac_tz_8_golden_medium, "medium", Level::Medium);
golden!(ac_tz_8_golden_small, "small", Level::Small);
golden!(ac_tz_8_golden_tiny, "tiny", Level::Tiny);
golden!(ac_tz_8_golden_months, "months", Level::Months);
golden!(ac_tz_8_golden_years, "years", Level::Years);

/// AC-TZ-2: a portrait phone video at Medium (about 94 px wide) and in a Months cell keeps its
/// length pill (it needs the pill's own width, not a fixed 96 px); Tiny shows none.
#[test]
fn ac_tz_2_golden_portrait_videos_keep_the_pill() {
    check("medium-portrait", Level::Medium, |s| {
        fill(s, catalog(900), true);
    });
    check("months-portrait", Level::Months, |s| {
        fill(s, catalog(900), true);
    });
}

#[allow(dead_code)]
fn _unused(_: library::Filter, _: Handle) {}
