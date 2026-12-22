// SPDX-License-Identifier: GPL-3.0-or-later
//! PEOPLE UI: the People page, a person's page, the sidebar row and the Settings rows
//! (docs/specs/people.md AC-PEOPLE-1, 4, 5, 10; goldens `people-*`, boards `people-*` in
//! docs/research/boards-2026-12-17). The face photos are mock art (the boards' silhouettes are too).
mod common;

use std::sync::Arc;
use std::time::Duration;

use iced::Size;
use lucidra_app::app::{Message, State};
use lucidra_app::library::{Inbox, Msg};
use lucidra_app::route::Route;
use lucidra_core::settings::Settings;
use lucidra_kit::testing::{self, Direction, ThemeId};
use lucidra_library::people::view::{PeopleList, Person, PersonPage};
use lucidra_media::image::Rgba;

use common::goldens::{self, SIZE, TODAY, fill};

fn state(faces: bool) -> State {
    common::gpu();
    let mut settings = Settings::default();
    settings.window.maximized = true;
    settings.smart.faces = faces;
    let mut s = State::new(settings);
    s.window_size = SIZE;
    fill(&mut s, common::catalog(60), true);
    s.library.today = TODAY;
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    s
}

/// A round picture's mock: a flat tone per person.
fn cover(i: usize) -> Rgba {
    let tone = [
        [196u8, 140, 120],
        [120, 150, 196],
        [150, 196, 130],
        [196, 170, 110],
    ][i % 4];
    let pixels = (0..112 * 112)
        .flat_map(|_| [tone[0], tone[1], tone[2], 255])
        .collect();
    Rgba {
        width: 112,
        height: 112,
        pixels,
    }
}

fn list(n: usize, hidden_n: usize) -> PeopleList {
    PeopleList {
        hidden: false,
        people: (0..n)
            .map(|i| Person {
                id: i as i64 + 1,
                name: (i % 3 != 2).then(|| ["Sara", "Omar", "Lina", "Yusuf"][i % 4].to_string()),
                photos: 214usize.saturating_sub(i * 7) + 1,
            })
            .collect(),
        hidden_n,
        count: n.to_string(),
        covers: (0..n).map(|i| (i as i64 + 1, cover(i))).collect(),
    }
}

fn show_list(s: &mut State, l: PeopleList) {
    let _ = s.update(Message::Go(Route::People));
    let generation = s.library.people.generation;
    let _ = s.update(Message::Library(Msg::In(Inbox::People(
        generation,
        Arc::new(l),
    ))));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
}

/// AC-PEOPLE-1a: no People row in the sidebar while face grouping is off; one while it is on.
#[test]
fn ac_people_1_the_sidebar_has_a_people_row_only_while_grouping_is_on() {
    let off = state(false);
    let on = state(true);
    let draw = |s: &State| {
        testing::render_rgba_in(
            || lucidra_app::view::view(s),
            SIZE,
            1.0,
            ThemeId::Daylight.theme(),
            Direction::Ltr,
        )
        .2
    };
    // (the row is drawn in one and not the other)
    assert_ne!(draw(&off), draw(&on));
    // the route is reachable while off and says so: it draws without panicking in both
    let mut s = state(false);
    let _ = s.update(Message::Go(Route::People));
    let _ = lucidra_app::view::view(&s);
}

/// AC-PEOPLE-4/5: the People page draws with 1,000 people and a person's page with their photos.
#[test]
fn ac_people_4_the_page_and_a_person_page_draw() {
    let mut s = state(true);
    show_list(&mut s, list(1000, 2));
    let _ = lucidra_app::view::view(&s);
    s.library.people.scroll = (40_000.0, 800.0);
    let _ = lucidra_app::view::view(&s);
    let _ = s.update(Message::Go(Route::Person(1)));
    let generation = s.library.category.generation;
    let cat = s.library.catalog.clone().unwrap();
    let items = (0..60)
        .filter(|i| i % 4 == 0)
        .map(|i| cat.item_id(i))
        .collect();
    let page = PersonPage {
        id: 1,
        name: Some("Sara".into()),
        photos: 15,
        taken: Some((1_500_000_000, 1_750_000_000)),
        items,
    };
    let _ = s.update(Message::Library(Msg::In(Inbox::Person(
        generation,
        1,
        Some(Arc::new(page)),
    ))));
    assert_eq!(
        s.library.category.ord.order.len(),
        15,
        "the person's photos, each once"
    );
    let _ = lucidra_app::view::view(&s);
}

/// The goldens of the People page and a person's page, in the three themes, LTR and RTL.
#[test]
fn ac_people_11_golden_pages() {
    goldens::check(
        "people",
        "people",
        "grid",
        || state(true),
        |s| show_list(s, list(14, 2)),
    );
    goldens::check(
        "people",
        "people",
        "empty-wait",
        || state(true),
        |s| show_list(s, list(0, 0)),
    );
    goldens::check(
        "people",
        "people",
        "empty-off",
        || state(false),
        |s| {
            let _ = s.update(Message::Go(Route::People));
            let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
        },
    );
    goldens::check(
        "people",
        "people",
        "person",
        || state(true),
        |s| {
            show_list(s, list(14, 2));
            let _ = s.update(Message::Go(Route::Person(1)));
            let generation = s.library.category.generation;
            let cat = s.library.catalog.clone().unwrap();
            let items = (0..60)
                .filter(|i| i % 3 == 0)
                .map(|i| cat.item_id(i))
                .collect();
            let page = PersonPage {
                id: 1,
                name: Some("Sara".into()),
                photos: 20,
                taken: Some((1_470_000_000, 1_750_000_000)),
                items,
            };
            let _ = s.update(Message::Library(Msg::In(Inbox::Person(
                generation,
                1,
                Some(Arc::new(page)),
            ))));
            let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
        },
    );
}

/// A person's page with `prepare` applied to the people state (naming, merge card, banners).
fn person_with(prepare: impl Fn(&mut State) + Copy) -> impl Fn(&mut State) {
    move |s| {
        show_list(s, list(14, 2));
        let _ = s.update(Message::Go(Route::Person(1)));
        let generation = s.library.category.generation;
        let cat = s.library.catalog.clone().unwrap();
        let items = (0..60)
            .filter(|i| i % 3 == 0)
            .map(|i| cat.item_id(i))
            .collect();
        let page = PersonPage {
            id: 1,
            name: Some("Sara".into()),
            photos: 20,
            taken: Some((1_470_000_000, 1_750_000_000)),
            items,
        };
        let _ = s.update(Message::Library(Msg::In(Inbox::Person(
            generation,
            1,
            Some(Arc::new(page)),
        ))));
        prepare(s);
        let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    }
}

/// AC-PEOPLE-6/7/8/9 goldens: the name field, the merge card, and the lines after an action.
#[test]
fn ac_people_11_golden_actions() {
    use lucidra_app::library::people::Banner;
    use lucidra_library::people::PersonId;
    use lucidra_library::people::store::MergeUndo;
    goldens::check(
        "people",
        "people",
        "person-naming",
        || state(true),
        person_with(|s| {
            s.library.people.naming = Some((1, "Sar".into()));
        }),
    );
    goldens::check(
        "people",
        "people",
        "merge",
        || state(true),
        person_with(|s| {
            s.library.people.merging = Some((1, Some(3)));
        }),
    );
    goldens::check(
        "people",
        "people",
        "merged-undo",
        || state(true),
        person_with(|s| {
            let undo = MergeUndo {
                keep_id: PersonId(1),
                other_id: PersonId(2),
                adopted_other_name: false,
                moved_faces: vec![],
                removed_rejects: vec![],
            };
            s.library.people.banner = Some(Banner::Merged {
                other: Some("Omar".into()),
                undo,
            });
        }),
    );
    goldens::check(
        "people",
        "people",
        "same-person",
        || state(true),
        person_with(|s| {
            s.library.people.banner = Some(Banner::Same {
                id: 1,
                name: "Omar".into(),
            });
        }),
    );
}

/// AC-PEOPLE-1b/10: Settings › Library › People rows: the opt-in card (with the download line), the
/// download, Face data and its delete card; the section on its own, Daylight and Sapphire.
#[test]
fn ac_people_1_golden_settings_rows() {
    if !testing::goldens_comparable() {
        return;
    }
    let update = std::env::var_os("LUCIDRA_UPDATE_GOLDEN").is_some();
    // (name, faces switch on, opt-in card, delete card, downloading, faces stored)
    let states = [
        ("off", false, false, false, None, (0, 0)),
        ("opt-in-confirm", false, true, false, None, (0, 0)),
        (
            "downloading",
            true,
            false,
            false,
            Some(18_000_000u64),
            (0, 0),
        ),
        ("on", true, false, false, None, (1240, 38)),
        ("delete-confirm", true, false, true, None, (1240, 38)),
    ];
    let mut failed = Vec::new();
    for (name, on, opt_in, delete, dl, (faces, people)) in states {
        for theme in ThemeId::ALL {
            for dir in Direction::ALL {
                let mut s = state(on);
                s.settings.appearance.language = if dir == Direction::Rtl {
                    "ar".into()
                } else {
                    "en".into()
                };
                s.library
                    .smart
                    .show_faces(opt_in, delete, dl, faces, people);
                // (the two confirms are the shared confirm card over the window's Settings)
                let card = opt_in || delete;
                if card {
                    let _ = s.update(Message::OpenSettings);
                    let _ = s.update(Message::SettingsPage(
                        lucidra_app::app::SettingsPage::Library,
                    ));
                }
                let (w, h, px) = if card {
                    testing::render_rgba(|| lucidra_app::view::view(&s), SIZE, 1.0, theme, dir)
                } else {
                    testing::render_rgba(
                        || {
                            iced::widget::container(lucidra_app::view::settings::smart_section(
                                &s,
                                lucidra_app::i18n::s(),
                            ))
                            .into()
                        },
                        Size::new(760.0, 640.0),
                        1.0,
                        theme,
                        dir,
                    )
                };
                let n = format!("people-settings-{name}-{}-{}@1x", theme.id(), dir.id());
                let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures")
                    .join(format!("{n}.png"));
                if update {
                    testing::write_png(&path, w, h, &px).unwrap();
                } else if let Err(e) = testing::golden::compare_at(&path, "people", &n, w, h, &px) {
                    failed.push(e.to_string());
                }
            }
        }
    }
    lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Budget (docs/specs/people.md): the People page with 1,000 people builds its first frame in
/// 16 ms and scrolls without building more than the rows near the screen. A measurement, not a
/// gate on a slow machine: run with `--release --ignored --nocapture`.
#[test]
#[ignore = "a release-mode measurement"]
fn ac_people_budget_page_open_and_scroll_with_1000_people() {
    let mut s = state(true);
    show_list(&mut s, list(1000, 2));
    let time = |s: &State, n: u32| {
        let t = std::time::Instant::now();
        for _ in 0..n {
            std::hint::black_box(lucidra_app::view::view(s));
        }
        t.elapsed().as_secs_f64() * 1000.0 / f64::from(n)
    };
    let top = time(&s, 50);
    let mut worst: f64 = 0.0;
    for k in 0..40 {
        s.library.people.scroll = (k as f32 * 1500.0, 800.0);
        worst = worst.max(time(&s, 3));
    }
    // the whole frame, layout and draw included, in the offscreen (software) renderer: an upper
    // bound for the GPU path's CPU side
    let draw = |s: &State| {
        let t = std::time::Instant::now();
        let _ = testing::render_rgba_in(
            || lucidra_app::view::view(s),
            SIZE,
            1.0,
            ThemeId::Sapphire.theme(),
            Direction::Ltr,
        );
        t.elapsed().as_secs_f64() * 1000.0
    };
    s.library.people.scroll = (0.0, 800.0);
    let _ = draw(&s);
    let open = draw(&s);
    let mut frames: Vec<f64> = (0..30)
        .map(|k| {
            s.library.people.scroll = (k as f32 * 2400.0, 800.0);
            draw(&s)
        })
        .collect();
    frames.sort_by(f64::total_cmp);
    eprintln!(
        "people page, 1000 people, full offscreen frame: open {open:.1} ms; scrolling p50 {:.1} ms, p99 {:.1} ms",
        frames[frames.len() / 2],
        frames[frames.len() - 1]
    );
    eprintln!(
        "people page, 1000 people: view build {top:.2} ms at the top, {worst:.2} ms worst over 40 scroll offsets"
    );
}

/// AC-PEOPLE-1b/10 (the seam): the opt-in and "Delete all face data" are the shared confirm card
/// over Settings, not rows of their own; Esc closes the card first and keeps Settings open.
#[test]
fn ac_people_1_confirms_are_the_shared_confirm_card() {
    let mut s = state(false);
    let _ = s.update(Message::OpenSettings);
    let s_ = lucidra_app::i18n::s();
    assert!(lucidra_app::view::settings::people_confirm(&s, s_).is_none());
    for (opt_in, delete) in [(true, false), (false, true)] {
        s.library.smart.show_faces(opt_in, delete, None, 10, 2);
        assert!(lucidra_app::view::settings::people_confirm(&s, s_).is_some());
        let _ = s.update(Message::CloseModal);
        assert!(lucidra_app::view::settings::people_confirm(&s, s_).is_none());
        assert!(matches!(s.modal, lucidra_app::app::Modal::Settings(_)));
    }
    // (and the smart categories' first download, the last inline confirm, is the same card)
    s.library
        .smart
        .show(lucidra_app::smart::Status::Off, true, None);
    assert!(lucidra_app::view::settings::people_confirm(&s, s_).is_some());
    let _ = s.update(Message::CloseModal);
    assert!(lucidra_app::view::settings::people_confirm(&s, s_).is_none());
    assert!(matches!(s.modal, lucidra_app::app::Modal::Settings(_)));
}
