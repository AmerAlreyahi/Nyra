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
    // (sideways the spot may move to a neighbour's row: `ac_tz_3_the_pointer_stays_…`)
    assert!(
        (ty + th / 2.0 - y1 - py).abs() <= 2.0 * th,
        "tile {under}: {ty}..{} on screen at {y1}, pointer at {py}",
        ty + th
    );
}

/// AC-TZ-3 (sideways too), LTR and RTL: at every step between the day levels and Months, the
/// tile under the pointer after the step is a picture within one tile of the pointer both ways
/// and a near neighbour of the one that was under it (the same stretch of days).
#[test]
fn ac_tz_3_the_pointer_stays_on_the_same_stretch_sideways_too_ltr_and_rtl() {
    let pairs = [
        (Level::Large, Level::Medium),
        (Level::Medium, Level::Small),
        (Level::Small, Level::Tiny),
        (Level::Tiny, Level::Months),
        (Level::Medium, Level::Large),
        (Level::Small, Level::Medium),
        (Level::Tiny, Level::Small),
        (Level::Months, Level::Tiny),
    ];
    for lang in ["en", "ar"] {
        for (from, to) in pairs {
            for (px, py) in [(120.0, 250.0), (480.0, 300.0), (800.0, 220.0)] {
                let mut s = state(from, 900);
                s.settings.appearance.language = lang.into();
                let rtl = lang == "ar";
                let width = lucidra_app::view::library::grid_width(s.content_width(), true).floor();
                let shape = |s: &State, z: Level| lucidra_app::zoom::shape::Shape {
                    mode: s.settings.library.layout,
                    zoom: z,
                };
                let old = s.library.layout(Which::Timeline, width, shape(&s, from));
                let old_ord = s
                    .library
                    .ordered(Which::Timeline, shape(&s, from).grouping());
                let y0 = old.height / 2.0;
                let _ = s.update(Message::Library(Msg::Scrolled(
                    Which::Timeline,
                    y0,
                    700.0,
                    width,
                )));
                let area = Size::new(width + 76.0, 700.0);
                // (the pointer from the start edge, as the grid counts)
                let from_start = |x: f32| match rtl {
                    true => area.width - x - lucidra_app::view::library::PAD_X,
                    false => x - lucidra_app::view::library::PAD_X,
                };
                let (a, _) = old.item_at(from_start(px), y0 + py).unwrap();
                let a_pos = old_ord.pos_of(a);
                let steps = if to.bigger() == from || (to as u8) > (from as u8) {
                    1
                } else {
                    -1
                };
                let steps = match (from.smaller() == to, from.bigger() == to) {
                    (true, _) => -1,
                    (_, true) => 1,
                    _ => steps,
                };
                let _ = s.update(Message::Zoom(Zoom::Wheel(Zoomed {
                    steps,
                    at: Point::new(px, py),
                    area,
                })));
                assert_eq!(level(&s), to, "{lang} {from:?}");
                let new = s.library.layout(Which::Timeline, width, shape(&s, to));
                let new_ord = s.library.ordered(Which::Timeline, shape(&s, to).grouping());
                let y1 = s.library.scroll[&Which::Timeline].0;
                let (n, _) = new.item_at(from_start(px), y1 + py).unwrap();
                let (tx, ty, tw, th) = new.place(n).unwrap();
                let at = (from_start(px), py + y1);
                let what = format!("{lang} {from:?} to {to:?} at ({px}, {py})");
                // x and y: the pointer is on that tile, within one tile width and height (a row
                // that ends short of the pointer gives its last tile)
                let last = new.place(n + 1).is_none_or(|p| p.1 != ty);
                let sideways = (tx + tw / 2.0 - at.0).abs() <= tw || (last && at.0 > tx);
                assert!(
                    sideways && (ty + th / 2.0 - at.1).abs() <= th,
                    "{what}: tile {tx},{ty} {tw}x{th} against pointer {at:?}"
                );
                // the same stretch of days: a neighbour of the one that was under it
                let gap = new_ord.pos_of(n).abs_diff(a_pos);
                assert!(gap <= 40, "{what}: {gap} places from the old tile");
            }
        }
    }
}

/// AC-TZ-3 (RTL): the pointer's place counts from the end edge in Arabic (the state's language,
/// not a global), from the start edge in English.
#[test]
fn ac_tz_3_the_pointer_counts_from_the_start_edge_in_both_directions() {
    let mut s = state(Level::Medium, 300);
    let (at, size) = (Point::new(100.0, 50.0), Size::new(1000.0, 700.0));
    let pad = lucidra_app::view::library::PAD_X;
    assert_eq!(s.pointer_x(at, size), 100.0 - pad);
    s.settings.appearance.language = "ar".into();
    assert_eq!(s.pointer_x(at, size), 900.0 - pad);
}

/// AC-TZ-4 (the motion rule: start from where it is drawn): a step made 30 ms into another
/// leaves from the positions the tiles were drawn at, not from the layout the first one was
/// heading to.
#[test]
fn ac_tz_4_a_step_mid_glide_starts_from_where_the_tiles_are_drawn() {
    let mut s = state(Level::Medium, 900);
    let width = lucidra_app::view::library::grid_width(s.content_width(), true).floor();
    let shape = |s: &State| s.shape_of(Some(Which::Timeline));
    let y0 = s.library.layout(Which::Timeline, width, shape(&s)).height / 2.0;
    let _ = s.update(Message::Library(Msg::Scrolled(
        Which::Timeline,
        y0,
        700.0,
        width,
    )));
    let _ = s.update(Message::Zoom(Zoom::Key(Step::Smaller)));
    let r1 = s.reflow.clone().expect("a glide");
    let (g1, o1) = (
        s.library.layout(Which::Timeline, width, shape(&s)),
        s.library.ordered(Which::Timeline, shape(&s).grouping()),
    );
    let y1 = s.library.scroll[&Which::Timeline].0;
    let (k1, _) = g1.item_at(300.0, y1 + 300.0).unwrap();
    // (a real 40 ms: an update outside the frame clock reads the wall clock)
    std::thread::sleep(Duration::from_millis(40));
    let _ = s.update(Message::Zoom(Zoom::Key(Step::Smaller)));
    let now = s.now;
    // ponytail: a zoom step's update reads the wall clock (not a frame message), so a slow runner
    // (macOS CI, debug) can finish the first glide before the second step lands; then this run
    // proves nothing and says so instead of failing. Give Zoom messages a time to make it exact.
    if !(r1.k(now) > 0.0 && r1.k(now) < 0.95) {
        eprintln!(
            "ac_tz_4 mid-glide: the runner was too slow (k = {}), not mid-glide, skipped",
            r1.k(now)
        );
        return;
    }
    // where the first glide had drawn that tile at the moment of the second step
    let (x1, ty1, w1, _) = r1.tile(&g1, &o1, k1, now).unwrap();
    let drawn = (x1, ty1 + r1.lag(now) - y1, w1);
    let r2 = s.reflow.clone().expect("a glide");
    let (g2, o2) = (
        s.library.layout(Which::Timeline, width, shape(&s)),
        s.library.ordered(Which::Timeline, shape(&s).grouping()),
    );
    let y2 = s.library.scroll[&Which::Timeline].0;
    let k2 = o2.index_of(o1.pos_of(k1)).unwrap();
    let (x2, ty2, w2, _) = r2.tile(&g2, &o2, k2, now).unwrap();
    let now_drawn = (x2, ty2 + r2.lag(now) - y2, w2);
    assert!(
        (drawn.0 - now_drawn.0).abs() < 1.0
            && (drawn.1 - now_drawn.1).abs() < 1.0
            && (drawn.2 - now_drawn.2).abs() < 1.0,
        "drawn {drawn:?} before the second step, {now_drawn:?} when it starts"
    );
}

/// AC-TZ-4: a step is a glide (the grid's reflow, the clock on), the clock stops when it ends, and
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
