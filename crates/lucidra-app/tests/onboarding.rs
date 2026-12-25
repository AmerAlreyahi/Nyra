// SPDX-License-Identifier: GPL-3.0-or-later
//! The welcome guide, What's new and the tour, drawn (docs/specs/onboarding.md, Goldens): the real
//! `view`, headless, 1280 x 800 over the mock Timeline, Daylight and Sapphire, English (LTR) and
//! Arabic (RTL). Files: `tests/fixtures/onboard-<name>-<theme>-<dir>.png`
//! (`LUCIDRA_UPDATE_GOLDEN=1` writes them anew; look at every one). The mock folder names and counts
//! are the boards' fixture data.
use std::path::PathBuf;

use iced::{Point, Rectangle, Size};
use lucidra_app::app::{Message, State};
use lucidra_app::onboarding::count::Count;
use lucidra_app::onboarding::{Anchor, Msg, Step, Tour};
use lucidra_core::folders::{Found, Standard};
use lucidra_kit::testing::{self, Direction, ThemeId};

mod common;
use common::mock_library;

const SIZE: Size = mock_library::SIZE;

fn found() -> Vec<Found> {
    let one = |kind, name: &str| Found {
        kind,
        path: PathBuf::from(format!("/home/sara/{name}")),
        shown: format!("C:\\Users\\Sara\\{name}"),
        ticked: true,
    };
    vec![
        one(Standard::Pictures, "Pictures"),
        one(Standard::Videos, "Videos"),
        one(Standard::Music, "Music"),
    ]
}

fn counted(s: &mut State) {
    let counts = [(2914, "Pictures"), (212, "Videos"), (1380, "Music")];
    for (n, name) in counts {
        let path = PathBuf::from(format!("/home/sara/{name}"));
        let _ = s.update(Message::Guide(Msg::Counted(
            0,
            path,
            Count::Known { n, capped: false },
        )));
    }
}

/// The guide open at `step`, with the boards' three folders found and counted.
fn at(s: &mut State, step: Step) {
    let _ = s.open_guide(true, false);
    let _ = s.update(Message::Guide(Msg::Detected(found())));
    counted(s);
    for _ in 0..step.index() {
        let _ = s.update(Message::Guide(Msg::Next));
    }
    settle(s);
}

/// The dialog's entrance runs to its end.
fn settle(s: &mut State) {
    let later = std::time::Instant::now() + std::time::Duration::from_secs(3);
    let _ = s.update(Message::Tick(later));
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle::new(Point::new(x, y), Size::new(w, h))
}

/// Where the boards draw each tour target at 1280 x 800.
fn targets() -> Vec<(Anchor, Rectangle)> {
    vec![
        (Anchor::Pill, rect(1050.0, 14.0, 82.0, 28.0)),
        (Anchor::Search, rect(425.0, 11.0, 430.0, 34.0)),
        (Anchor::Sidebar, rect(21.0, 143.0, 240.0, 38.0)),
        (Anchor::Tile, rect(313.0, 216.0, 268.0, 142.0)),
        (Anchor::Rail, rect(1241.0, 188.0, 10.0, 22.0)),
        (Anchor::Settings, rect(21.0, 735.0, 240.0, 34.0)),
    ]
}

fn tour(s: &mut State, coach: bool, mark: usize) {
    let mut t = Tour::new(coach);
    t.found(targets());
    t.at = mark;
    s.tour = Some(t);
}

fn file(name: &str, theme: ThemeId, dir: Direction) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("onboard-{name}-{}-{}.png", theme.id(), dir.id()))
}

fn state(theme: ThemeId, dir: Direction) -> State {
    let mut s = mock_library::state(theme);
    s.settings.appearance.language = match dir {
        Direction::Ltr => "en".into(),
        Direction::Rtl => "ar".into(),
    };
    s
}

/// Draws `prepare`d states and compares them (Sapphire LTR only when `only_sapphire_ltr`).
fn check_in(name: &str, cases: &[(ThemeId, Direction)], prepare: impl Fn(&mut State)) {
    if !testing::goldens_comparable() {
        return;
    }
    let update = std::env::var_os("LUCIDRA_UPDATE_GOLDEN").is_some();
    let mut failed = Vec::new();
    for &(theme, dir) in cases {
        let mut s = state(theme, dir);
        prepare(&mut s);
        let (w, h, px) =
            testing::render_rgba(|| lucidra_app::view::view(&s), SIZE, 1.0, theme, dir);
        let path = file(name, theme, dir);
        if update {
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
    lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
    assert!(failed.is_empty(), "{failed:#?}");
}

fn check(name: &str, prepare: impl Fn(&mut State)) {
    let all: Vec<_> = ThemeId::ALL
        .into_iter()
        .flat_map(|t| Direction::ALL.map(|d| (t, d)))
        .collect();
    check_in(name, &all, prepare);
}

#[test]
fn ac_onboard_2_welcome() {
    check("welcome", |s| at(s, Step::Welcome));
}

#[test]
fn ac_onboard_3_folders() {
    check("folders", |s| at(s, Step::Folders));
}

#[test]
fn ac_onboard_3_folders_empty() {
    check("folders-empty", |s| {
        let _ = s.open_guide(true, false);
        let _ = s.update(Message::Guide(Msg::Detected(Vec::new())));
        let _ = s.update(Message::Guide(Msg::Next));
        settle(s);
    });
}

#[test]
fn ac_onboard_3_folders_loading() {
    check("folders-loading", |s| {
        let _ = s.open_guide(true, false);
        let _ = s.update(Message::Guide(Msg::Next));
        settle(s);
    });
}

#[test]
fn ac_onboard_4_smart() {
    check("smart", |s| at(s, Step::Smart));
    // (the Saver face: no glass, the same layout)
    check_in("smart-flat", &[(ThemeId::Sapphire, Direction::Ltr)], |s| {
        s.settings.appearance.reduce_transparency = true;
        at(s, Step::Smart);
    });
}

#[test]
fn ac_onboard_4_smart_faces_confirm() {
    check("smart-faces-confirm", |s| {
        at(s, Step::Smart);
        let _ = s.update(Message::Guide(Msg::Faces(true)));
    });
}

#[test]
fn ac_onboard_5_look() {
    check("look", |s| at(s, Step::Look));
}

#[test]
fn ac_onboard_6_updates() {
    check("updates", |s| {
        at(s, Step::Smart);
        let _ = s.update(Message::Guide(Msg::Categories(false)));
        let _ = s.update(Message::Guide(Msg::Next));
        let _ = s.update(Message::Guide(Msg::Next));
        settle(s);
    });
}

#[test]
fn ac_onboard_6_updates_model() {
    check("updates-model", |s| at(s, Step::Updates));
}

#[test]
fn ac_onboard_2_ready() {
    check("ready", |s| at(s, Step::Ready));
}

#[test]
fn ac_onboard_9_coach() {
    check("coach", |s| tour(s, true, 0));
}

#[test]
fn ac_onboard_9_tour_marks() {
    for n in 0..6 {
        check(&format!("tour-{}", n + 1), |s| tour(s, false, n));
    }
}

#[test]
fn ac_onboard_10_whats_new() {
    check("whats-new", |s| {
        let _ = s.update(Message::ShowWhatsNew(Some("0.0.9".into())));
        settle(s);
    });
    check("whats-new-about", |s| {
        let _ = s.update(Message::ShowWhatsNew(None));
        settle(s);
    });
}

/// The anchors a rendered window holds (guard 3's registry read, as the tour reads it).
fn anchors_in(s: &State, size: Size) -> Vec<Anchor> {
    use iced_runtime::UserInterface;
    use iced_runtime::user_interface::Cache;
    use lucidra_app::onboarding::anchor::Collect;
    let mut renderer = lucidra_kit::testing::shot::renderer();
    let mut ui = UserInterface::build(
        lucidra_app::view::view(s),
        size,
        Cache::default(),
        &mut renderer,
    );
    let mut collect = Collect::default();
    ui.operate(&renderer, &mut collect);
    collect.found.into_iter().map(|(a, _)| a).collect()
}

fn timeline(theme: ThemeId, dir: Direction, size: Size) -> State {
    let mut s = state(theme, dir);
    s.window_size = size;
    s
}

/// Guard 3 (`ac_onboard_guard_anchors`): every tour target is an id of `Anchor`, set by its view;
/// the Timeline at 1280 x 800 and 760 x 600, LTR and RTL, holds all of them but the status pill
/// (its own test below).
#[test]
fn ac_onboard_guard_anchors() {
    let five = [
        Anchor::Search,
        Anchor::Sidebar,
        Anchor::Tile,
        Anchor::Rail,
        Anchor::Settings,
    ];
    for dir in Direction::ALL {
        for size in [SIZE, Size::new(760.0, 600.0)] {
            let s = timeline(ThemeId::Sapphire, dir, size);
            let found = anchors_in(&s, size);
            for a in five {
                assert!(found.contains(&a), "{a:?} at {size:?} {dir:?}: {found:?}");
            }
            assert!(
                found.contains(&Anchor::Pill),
                "the status pill is an anchor"
            );
        }
    }
}

/// AC-ONBOARD-9 (guard 3, the pill): the status pill (ACT) is an anchor.
#[test]
fn ac_onboard_guard_anchors_the_status_pill() {
    let s = timeline(ThemeId::Sapphire, Direction::Ltr, SIZE);
    assert!(anchors_in(&s, SIZE).contains(&Anchor::Pill));
}

/// AC-ONBOARD-9 (D7): an empty library has no tile and no year rail; those marks are skipped.
#[test]
fn ac_onboard_guard_anchors_empty_library() {
    let mut s = State::new(lucidra_core::settings::Settings::default());
    s.window_size = SIZE;
    let found = anchors_in(&s, SIZE);
    assert!(!found.contains(&Anchor::Tile) && !found.contains(&Anchor::Rail));
    assert!(found.contains(&Anchor::Search) && found.contains(&Anchor::Settings));
}

/// AC-ONBOARD-12: focus starts on Next (the guide asks for it when it opens; Enter then presses it).
#[test]
fn ac_onboard_12_focus_starts_on_next() {
    use iced::advanced::widget::{
        Id, Operation,
        operation::{self, Focusable},
    };
    use iced_runtime::UserInterface;
    use iced_runtime::user_interface::Cache;
    struct Focused(Option<Id>);
    impl Operation for Focused {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn focusable(&mut self, id: Option<&Id>, _: Rectangle, state: &mut dyn Focusable) {
            if state.is_focused() {
                self.0 = id.cloned();
            }
        }
    }
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    at(&mut s, Step::Smart);
    let mut renderer = lucidra_kit::testing::shot::renderer();
    let mut ui = UserInterface::build(
        lucidra_app::view::view(&s),
        SIZE,
        Cache::default(),
        &mut renderer,
    );
    // (what `open_guide` asks the runtime for)
    ui.operate(
        &renderer,
        &mut operation::focusable::focus::<()>(Id::new(lucidra_app::app::NEXT_ID)),
    );
    let mut found = Focused(None);
    ui.operate(&renderer, &mut found);
    assert_eq!(found.0, Some(Id::new(lucidra_app::app::NEXT_ID)));
}

/// AC-ONBOARD-11b: the guide's first frame is cheap: building and laying out the card (the
/// Timeline under it included) over the CPU renderer's debug build. Reported, loosely bounded;
/// the budget (16 ms) is measured in release in `docs/perf.md`.
#[test]
fn ac_onboard_11_the_card_lays_out_fast() {
    use iced_runtime::UserInterface;
    use iced_runtime::user_interface::Cache;
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    at(&mut s, Step::Folders);
    let mut renderer = lucidra_kit::testing::shot::renderer();
    let mut cache = Cache::default();
    let mut times = Vec::new();
    for _ in 0..9 {
        let began = std::time::Instant::now();
        let ui = UserInterface::build(lucidra_app::view::view(&s), SIZE, cache, &mut renderer);
        times.push(began.elapsed());
        cache = ui.into_cache();
    }
    times.sort();
    eprintln!("PERF onboard card build+layout median {:?}", times[4]);
    assert!(
        times[4] < std::time::Duration::from_millis(250),
        "{times:?}"
    );
}
