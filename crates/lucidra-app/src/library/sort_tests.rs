// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use iced::Point;
use lucidra_core::settings::{GridLayout, Settings};
use lucidra_core::sorting::SortPage;
use lucidra_library::db::{self, Facts, Row};

use super::*;
use crate::app::{Message, State};
use crate::context::{self, Action, Place};
use crate::library::{Filter, Msg, Which};
use crate::route::Route;
use crate::view::library::head_words;

const DAY: i64 = 86_400;
const MB: u64 = 1 << 20;

/// A file of the test library: path, bytes, dimensions, length (ms; 0: a photo), the day it was
/// taken and the day it was changed.
type File = (&'static str, u64, (u32, u32), u32, i64, i64);

const FILES: [File; 9] = [
    ("Trip/beach 10.jpg", 9 * MB, (6000, 4000), 0, 20_010, 20_500),
    ("Trip/beach 2.jpg", 3 * MB, (4000, 3000), 0, 20_011, 20_400),
    ("Trip/Zoo.png", 30 * MB, (4000, 3000), 0, 20_012, 20_300),
    (
        "Trip/day/9 lives.webp",
        MB / 2,
        (1200, 800),
        0,
        20_013,
        20_200,
    ),
    ("Home/_note.jpeg", 2 * MB, (0, 0), 0, 20_014, 20_100),
    (
        "Home/film.mkv",
        3 << 30,
        (3840, 1600),
        7_300_000,
        20_015,
        20_015,
    ),
    (
        "Home/clip.mp4",
        200 * MB,
        (1080, 1920),
        90_000,
        20_016,
        20_016,
    ),
    (
        "Home/short.mp4",
        20 * MB,
        (1920, 800),
        20_000,
        20_017,
        20_017,
    ),
    ("Home/old.avi", 40 * MB, (640, 480), 400_000, 20_018, 20_018),
];

fn catalog(files: &[File]) -> Catalog {
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let d: PathBuf = std::env::temp_dir().join(format!("nyra-sort-{}-{n}", std::process::id()));
    let (mut w, _) = db::open(&d, db::BUSY).unwrap();
    let root = w.add_root(Path::new("/media/Pictures")).unwrap();
    let root = root.unwrap().id;
    let rows: Vec<Row> = (files.iter().enumerate())
        .map(|(n, f)| {
            let mut id = [0u8; 32];
            id[..8].copy_from_slice(&(n as u64 + 1).to_le_bytes());
            let ext = Path::new(f.0).extension().unwrap();
            let some = |v: u32| (v > 0).then_some(v as _);
            Row::Put {
                root,
                rel: f.0.into(),
                mtime: f.5 * DAY * 1000,
                key: None,
                facts: Box::new(Facts {
                    id,
                    kind: if f.3 > 0 { Kind::Video } else { Kind::Image },
                    ext: ext.to_str().unwrap().into(),
                    size: f.1 as _,
                    width: some(f.2.0),
                    height: some(f.2.1),
                    orientation: Some(1),
                    duration_ms: (f.3 > 0).then_some(f.3 as _),
                    taken_at: Some(f.4 * DAY),
                    taken_sub_ms: None,
                    modified_at: f.5 * DAY * 1000,
                    camera: None,
                    lens: None,
                    is_screenshot: false,
                    is_selfie: false,
                    title: None,
                    artist: None,
                    album: None,
                    track_no: None,
                    disc_no: None,
                    year: None,
                    genre: None,
                    audio_codec: None,
                }),
            }
        })
        .collect();
    w.apply(&rows).unwrap();
    w.sweep(root, &Default::default()).unwrap();
    let cat = lucidra_library::catalog::load(&db::open_reader(&d).unwrap()).unwrap();
    drop(w);
    let _ = std::fs::remove_dir_all(&d);
    cat
}

fn state() -> State {
    let mut s = State::new(Settings::default());
    s.window_size = iced::Size::new(1280.0, 800.0);
    s.library.show(catalog(&FILES));
    s
}

fn names(s: &State, which: Which) -> Vec<String> {
    let cat = s.library.catalog.as_ref().unwrap();
    (s.library.items_of(which).iter())
        .map(|&i| cat.items[i as usize].name.to_string_lossy().into_owned())
        .collect()
}

/// The headings of a page, each with how many it has.
fn heads(s: &State, which: Which) -> Vec<(String, u32)> {
    let words = crate::i18n::s();
    (s.library.heads_of(which).iter())
        .zip(s.library.sections_of(which).0)
        .map(|(h, sec)| (head_words(h, s, words), sec.len))
        .collect()
}

fn sort(s: &mut State, page: SortPage, key: SortKey, desc: bool) {
    let _ = s.update(Message::Library(Msg::Sort(page, Sort { key, desc })));
}

fn dir(s: &State, name: &str) -> u32 {
    let cat = s.library.catalog.as_ref().unwrap();
    let at = cat.dirs.iter().position(|d| &*d.name == name);
    at.unwrap() as u32
}

fn on(head: &str, n: u32) -> (String, u32) {
    (head.into(), n)
}

/// AC-SO-2: names as people read them, 2 before 10, under their letters.
#[test]
fn ac_so_2_by_name_as_windows_orders_it() {
    let mut s = state();
    sort(&mut s, SortPage::Timeline, SortKey::Name, false);
    assert_eq!(
        names(&s, Which::Timeline),
        [
            "_note.jpeg",
            "9 lives.webp",
            "beach 2.jpg",
            "beach 10.jpg",
            "clip.mp4",
            "film.mkv",
            "old.avi",
            "short.mp4",
            "Zoo.png"
        ]
    );
    let want = ["#", "0–9", "B", "C", "F", "O", "S", "Z"];
    let got = heads(&s, Which::Timeline);
    assert!(got.iter().map(|h| &*h.0).eq(want), "{got:?}");
    let mut forward = names(&s, Which::Timeline);
    sort(&mut s, SortPage::Timeline, SortKey::Name, true);
    forward.reverse();
    assert_eq!(names(&s, Which::Timeline), forward);
}

/// AC-SO-2: an accent is under its letter, and no heading comes twice.
#[test]
fn ac_so_2_signs_and_accents_in_their_place() {
    let list = [
        "a.jpg", "Éa.jpg", "e1.jpg", "Eb.jpg", "f.jpg", "!x.jpg", "_x.jpg", "1.jpg", "٣.jpg",
        "ب.jpg", "Öl.jpg", "oz.jpg", "[2].jpg",
    ];
    let files = list.map(|n| (n, MB, (100, 100), 0, 20_000, 20_000));
    let mut s = state();
    s.library.show(catalog(&files));
    sort(&mut s, SortPage::Timeline, SortKey::Name, false);
    let want = [
        on("#", 3),
        on("0–9", 2),
        on("A", 1),
        on("E", 3),
        on("F", 1),
        on("O", 2),
        on("ب", 1),
    ];
    assert_eq!(heads(&s, Which::Timeline), want);
    assert_eq!(
        names(&s, Which::Timeline)[6..9],
        ["e1.jpg", "Éa.jpg", "Eb.jpg"]
    );
}

/// AC-SO-3: bytes, dimensions and length in bands; what has none comes last, both ways.
#[test]
fn ac_so_3_by_size_dimensions_and_length_in_bands() {
    let mut s = state();
    sort(&mut s, SortPage::Timeline, SortKey::Size, true);
    assert_eq!(
        heads(&s, Which::Timeline),
        [
            on("Over 1 GB", 1),
            on("100 MB to 1 GB", 1),
            on("16 to 100 MB", 3),
            on("1 to 16 MB", 3),
            on("Under 1 MB", 1)
        ]
    );
    sort(&mut s, SortPage::Timeline, SortKey::Dimensions, true);
    assert_eq!(
        heads(&s, Which::Timeline),
        [
            on("Over 24 MP", 1),
            on("8 to 24 MP", 2),
            on("2 to 8 MP", 2),
            on("Under 2 MP", 3),
            on("Unknown", 1)
        ]
    );
    sort(&mut s, SortPage::Timeline, SortKey::Dimensions, false);
    assert_eq!(names(&s, Which::Timeline).last().unwrap(), "_note.jpeg");
    assert_eq!(names(&s, Which::Timeline)[0], "old.avi");
    sort(&mut s, SortPage::Videos, SortKey::Length, true);
    assert_eq!(
        heads(&s, Which::Videos),
        [
            on("Over 60 min", 1),
            on("5 to 20 min", 1),
            on("1 to 5 min", 1),
            on("Under 1 min", 1)
        ]
    );
}

/// AC-SO-4: quality is what a picture holds, not its pixels alone; a video's is its lines.
#[test]
fn ac_so_4_by_quality() {
    let mut s = state();
    sort(&mut s, SortPage::Videos, SortKey::Quality, true);
    assert_eq!(
        heads(&s, Which::Videos),
        [on("4K", 1), on("1080p", 2), on("Under 720p", 1)]
    );
    // (the phone's clip has far more bytes per second than the cropped film)
    assert_eq!(names(&s, Which::Videos)[1], "clip.mp4");
    sort(&mut s, SortPage::Timeline, SortKey::Quality, true);
    let got = heads(&s, Which::Timeline);
    let want = ["Very high", "High", "Low", "Unknown"];
    assert!(got.iter().map(|h| &*h.0).eq(want), "{got:?}");
    // the same 12 megapixels: whole in a PNG, and squeezed into few bytes or not in a JPEG
    let photo = |ext: &str, size: u64| {
        let name: &'static str = Box::leak(format!("a.{ext}").into_boxed_str());
        let cat = catalog(&[(name, size, (4000, 3000), 0, 20_000, 20_000)]);
        quality(&cat.items[0], 0).unwrap()
    };
    assert_eq!(photo("png", MB).1, Grade::VeryHigh);
    assert_eq!(photo("jpg", 3 * MB).1, Grade::VeryHigh);
    assert_eq!(photo("jpg", 3 * MB / 2).1, Grade::High);
    assert_eq!(photo("jpg", MB / 4).1, Grade::Low);
    assert!(photo("jpg", MB).0 < photo("jpg", 2 * MB).0);
    assert!(photo("jpg", MB).0 < photo("heic", MB).0);
}

/// AC-SO-11: a 4K picture of half a megabyte (enlarged, or pressed too hard) goes by what was
/// measured in it: under a good 720p one, which its dimensions and its bytes alone put it over.
#[test]
fn ac_so_11_a_poor_4k_picture_comes_after_a_good_small_one() {
    const PICTURES: [File; 4] = [
        ("poor 4K.jpg", MB / 2, (3840, 2160), 0, 20_003, 20_003),
        ("good 720p.jpg", MB / 2, (1280, 720), 0, 20_002, 20_002),
        ("good 4K.jpg", 3 * MB, (3840, 2160), 0, 20_001, 20_001),
        ("plain sky.jpg", MB, (3840, 2160), 0, 20_000, 20_000),
    ];
    let mut cat = catalog(&PICTURES);
    let order = |cat: &Catalog| -> Vec<String> {
        let sort = Sort {
            key: SortKey::Quality,
            desc: true,
        };
        let all = Ordered::of(cat, crate::origin::Origin::All, |_| true).sorted(cat, sort, false);
        let name = |i: &u32| cat.items[*i as usize].name.to_string_lossy().into_owned();
        all.order.iter().map(name).collect()
    };
    let before = [
        "good 4K.jpg",
        "plain sky.jpg",
        "poor 4K.jpg",
        "good 720p.jpg",
    ];
    assert_eq!(order(&cat), before);
    // (0: the sky has nothing in it to measure, and keeps its place)
    cat.held = (cat.items.iter())
        .map(|it| match &*it.name.to_string_lossy() {
            "poor 4K.jpg" => 3840 * 2160 / 16,
            "good 720p.jpg" => 1280 * 720,
            "good 4K.jpg" => 3840 * 2160,
            _ => 0,
        })
        .collect();
    let after = [
        "good 4K.jpg",
        "plain sky.jpg",
        "good 720p.jpg",
        "poor 4K.jpg",
    ];
    assert_eq!(order(&cat), after);
}

#[test]
fn ac_so_4_a_video_goes_by_the_lines_people_call_it() {
    for (w, h, want) in [
        (7680, 4320, 4320),
        (4096, 2160, 2160),
        (3840, 1600, 2160),
        (2160, 3840, 2160),
        (2560, 1440, 1440),
        (1920, 1080, 1080),
        (1920, 800, 1080),
        (1080, 1920, 1080),
        (1440, 1080, 1080),
        (1280, 720, 720),
        (640, 480, 0),
    ] {
        assert_eq!(lines(w, h), want, "{w} x {h}");
    }
}

/// AC-SO-5: by type and by folder, under their names.
#[test]
fn ac_so_5_by_type_and_by_folder() {
    let mut s = state();
    sort(&mut s, SortPage::Timeline, SortKey::Type, false);
    assert_eq!(
        heads(&s, Which::Timeline),
        [
            on("AVI", 1),
            on("JPEG", 3),
            on("MKV", 1),
            on("MP4", 2),
            on("PNG", 1),
            on("WEBP", 1)
        ]
    );
    // (within one type: newest first)
    assert_eq!(
        names(&s, Which::Timeline)[1..4],
        ["_note.jpeg", "beach 2.jpg", "beach 10.jpg"]
    );
    sort(&mut s, SortPage::Timeline, SortKey::Folder, false);
    assert_eq!(
        heads(&s, Which::Timeline),
        [on("day", 1), on("Home", 5), on("Trip", 3)]
    );
}

/// AC-SO-5: the dates keep their day headings and the year rail; nothing else has them.
#[test]
fn ac_so_5_dates_keep_the_days_and_the_rail() {
    let mut s = state();
    let newest = names(&s, Which::Timeline);
    assert!(!s.library.years.is_empty() && s.library.heads.is_empty());
    sort(&mut s, SortPage::Timeline, SortKey::Taken, false);
    let mut oldest = names(&s, Which::Timeline);
    assert!(!s.library.years.is_empty() && s.library.heads.is_empty());
    oldest.reverse();
    assert_eq!(oldest, newest);
    sort(&mut s, SortPage::Timeline, SortKey::Modified, true);
    assert_eq!(names(&s, Which::Timeline)[0], "beach 10.jpg");
    assert_eq!(s.library.days[0], 20_500);
    sort(&mut s, SortPage::Timeline, SortKey::Size, true);
    assert!(s.library.years.is_empty());
    sort(&mut s, SortPage::Timeline, SortKey::Taken, true);
    assert_eq!(names(&s, Which::Timeline), newest);
}

/// AC-SO-6: each page keeps its own order, in the settings too, through a filter and a reload.
#[test]
fn ac_so_6_each_page_keeps_its_own() {
    let mut s = state();
    sort(&mut s, SortPage::Timeline, SortKey::Size, false);
    sort(&mut s, SortPage::Videos, SortKey::Name, false);
    assert_eq!(names(&s, Which::Videos)[0], "clip.mp4");
    assert_eq!(names(&s, Which::Timeline)[0], "9 lives.webp");
    let _ = s.update(Message::Library(Msg::Filter(Filter::Photos)));
    let photos = names(&s, Which::Timeline);
    assert_eq!((photos.len(), &*photos[4]), (5, "Zoo.png"));
    s.library.show(catalog(&FILES));
    assert_eq!(names(&s, Which::Timeline), photos);
    let mut again = State::new(s.settings.clone());
    again.library.show(catalog(&FILES));
    assert_eq!(names(&again, Which::Videos), names(&s, Which::Videos));
    assert_eq!(again.library.sort(SortPage::Timeline).key, SortKey::Size);
}

/// AC-SO-7: a folder in its order, and the viewer steps through it in the same one.
#[test]
fn ac_so_7_a_folder_and_what_opens_from_it() {
    let mut s = state();
    let _ = s.update(Message::Go(Route::Folders));
    let trip = dir(&s, "Trip");
    let _ = s.update(Message::Library(Msg::Select(trip)));
    let which = Which::Folder(trip);
    assert_eq!(
        names(&s, which),
        ["Zoo.png", "beach 2.jpg", "beach 10.jpg"],
        "newest first"
    );
    sort(&mut s, SortPage::Folders, SortKey::Name, false);
    let want = ["beach 2.jpg", "beach 10.jpg", "Zoo.png"];
    assert_eq!(names(&s, which), want);
    // (another folder comes in the same order)
    let home = dir(&s, "Home");
    let _ = s.update(Message::Library(Msg::Select(home)));
    assert_eq!(names(&s, Which::Folder(home))[1], "clip.mp4");
    let _ = s.update(Message::Library(Msg::Select(trip)));
    let first = s.library.items_of(which)[0];
    let _ = s.update(Message::Library(Msg::Open(
        first,
        s.library.catalog.as_ref().unwrap().items[first as usize].id,
        crate::library::From::Folder,
    )));
    let shown: Vec<String> = (s.viewer.files.iter())
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(shown, want);
}

/// AC-SO-1: the menu is the drawing's: the keys, then the two ways in the key's own words; a
/// pick sorts and closes it.
#[test]
fn ac_so_1_the_menu_picks_the_key_then_the_way() {
    let mut s = state();
    let words = crate::i18n::s();
    let open = |s: &mut State| {
        let at = Point::new(900.0, 125.0);
        let place = Place::Sort(SortPage::Timeline);
        let _ = s.update(Message::Ctx(context::Msg::Open(place, at, false)));
        let m = s.ctx.as_ref().unwrap();
        let labels: Vec<String> = (m.rows.iter())
            .map(|r| {
                let mark = if r.checked { "* " } else { "" };
                format!("{mark}{}", m.label(r.action, words))
            })
            .collect();
        assert_eq!(m.breaks().iter().filter(|b| **b).count(), 1);
        assert!(m.breaks()[m.rows.len() - 2], "the hairline is before them");
        labels
    };
    let want = [
        "* Date taken",
        "Date modified",
        "Name",
        "Size",
        "Dimensions",
        "Quality",
        "Type",
        "Folder",
        "* Newest first",
        "Oldest first",
    ];
    assert_eq!(open(&mut s), want);
    let _ = s.update(Message::Ctx(context::Msg::Pick(3)));
    assert!(s.ctx.is_none());
    assert_eq!(s.library.sort(SortPage::Timeline), Sort::by(SortKey::Size));
    let rows = open(&mut s);
    assert_eq!(rows[3], "* Size");
    assert_eq!(rows[8..], ["* Largest first", "Smallest first"]);
    let _ = s.update(Message::Ctx(context::Msg::Pick(9)));
    let now = s.library.sort(SortPage::Timeline);
    assert_eq!((now.key, now.desc), (SortKey::Size, false));
    assert_eq!(s.settings.library.timeline_sort, now);
    // (the first way listed is the one a key starts with)
    sort(&mut s, SortPage::Timeline, SortKey::Name, false);
    assert_eq!(open(&mut s)[8..], ["* A to Z", "Z to A"]);
    // the page under it changed: the menu is gone
    let _ = s.update(Message::Go(Route::Music));
    assert!(s.ctx.is_none());
    let menu = context::rows(&Place::Sort(SortPage::Videos), &s);
    let keys: Vec<Action> = menu.iter().map(|r| r.action).collect();
    assert!(keys.contains(&Action::SortBy(SortKey::Length)));
}

/// AC-SO-8: every page at every zoom level draws its headings, in every language, and the words
/// of a band never lose a figure.
#[test]
fn ac_so_8_headings_in_every_language() {
    let s = state();
    for l in crate::i18n::CHOICES {
        let (code, words) = (l.code(), l.language().strings);
        let all = (0..=SIZES.len()).map(Head::Size);
        let all = all.chain((0..=PIXELS.len()).map(Head::Pixels));
        let all = all.chain((0..=LENGTHS.len()).map(Head::Length));
        for h in all.chain([Head::Lines(0), Head::Lines(1080), Head::Unknown]) {
            let w = head_words(&h, &s, words);
            assert!(!w.contains("{}") && !w.is_empty(), "{code}: {h:?} {w}");
            let figures = h == Head::Unknown || w.chars().any(|c| c.is_ascii_digit());
            assert!(figures, "{code}: {h:?} {w}");
        }
    }
}

/// The groups of the farther levels are the headings when there are no days.
#[test]
fn ac_so_8_months_and_years_are_the_headings() {
    use crate::zoom::shape::Shape;
    use lucidra_core::zoom::Zoom;
    let mut s = state();
    sort(&mut s, SortPage::Timeline, SortKey::Type, false);
    for zoom in [Zoom::Tiny, Zoom::Months, Zoom::Years] {
        let shape = Shape {
            mode: GridLayout::Justified,
            zoom,
        };
        let grid = s.library.layout(Which::Timeline, 900.0, shape);
        assert_eq!(grid.heads.len(), 6, "{zoom:?}");
        let _ = crate::view::view(&s);
    }
}

/// AC-SO-9: in every language and window the button leaves the page its title, and its menu is in
/// the window.
#[test]
fn ac_so_9_the_button_leaves_the_title_its_room() {
    use crate::view::sort::CHIP;
    use lucidra_kit::testing::shot;
    use lucidra_kit::text;
    use lucidra_kit::tokens::Role;
    for lang in crate::i18n::CHOICES {
        let mut settings = Settings::default();
        settings.appearance.language = lang.code().into();
        let mut s = State::new(settings);
        s.library.show(catalog(&FILES));
        let words = lang.language().strings;
        for (page, route, title) in [
            (SortPage::Timeline, Route::Timeline, words.timeline),
            (SortPage::Videos, Route::Videos, words.videos),
            (SortPage::Folders, Route::Folders, words.folders),
        ] {
            let _ = s.update(Message::Go(route));
            if page == SortPage::Folders {
                let _ = s.update(Message::Library(Msg::Select(dir(&s, "Trip"))));
            }
            sort(&mut s, page, SortKey::Modified, true);
            for width in [720.0, 900.0, 1100.0, 1280.0] {
                let at = format!("{} {page:?} {width}", lang.code());
                let size = iced::Size::new(width, 700.0);
                s.window_size = size;
                let chip = shot::containers(crate::view::view(&s), size, CHIP);
                let [chip] = chip[..] else {
                    panic!("{at}: {chip:?}")
                };
                let need = text::width(title, text::size(Role::PAGE), text::font(Role::PAGE));
                let drawn = shot::texts_at(crate::view::view(&s), size);
                let is = |words: &str, t: &str| t.trim_start_matches('\u{200f}') == words;
                let whole = drawn.iter().any(|(b, t)| {
                    is(title, t) && b.width + 1.0 >= need && (b.y - chip.y).abs() < 20.0
                });
                let cut =
                    (drawn.iter()).any(|(b, t)| t.contains('…') && (b.y - chip.y).abs() < 20.0);
                // (only the smallest window, its sidebar open, may leave the title out)
                assert!(whole || width < 760.0, "{at}: no title {chip:?}");
                assert!(!cut, "{at}: {drawn:?}");
                assert!(
                    chip.x >= 0.0 && chip.x + chip.width <= width,
                    "{at}: {chip:?}"
                );
                let _ = s.update(Message::SortMenuAt(page, Some(chip)));
                let menu = crate::view::context::placed(s.ctx.as_ref().unwrap(), &s, words);
                let over = menu.x < chip.x + chip.width && chip.x < menu.x + menu.width;
                assert!(over, "{at}: {menu:?} is not under {chip:?}");
                assert!(
                    menu.x >= 0.0 && menu.x + menu.width <= width,
                    "{at}: {menu:?}"
                );
                let _ = s.update(Message::Ctx(context::Msg::Close));
            }
        }
    }
}

/// AC-SO-9: at no width between is the title cut: where the button's words only just fit, the
/// title keeps its last part of a pixel too.
#[test]
fn ac_so_9_no_width_cuts_the_title() {
    use lucidra_kit::testing::shot;
    for lang in crate::i18n::CHOICES {
        let mut settings = Settings::default();
        settings.appearance.language = lang.code().into();
        let mut s = State::new(settings);
        s.library.show(catalog(&FILES));
        sort(&mut s, SortPage::Timeline, SortKey::Modified, true);
        for width in 760..1100 {
            let size = iced::Size::new(width as f32, 700.0);
            s.window_size = size;
            let drawn = shot::texts_at(crate::view::view(&s), size);
            let cut: Vec<_> = (drawn.iter())
                .filter(|(b, t)| t.contains('…') && (80.0..130.0).contains(&b.y))
                .collect();
            assert!(cut.is_empty(), "{} {width}: {cut:?}", lang.code());
        }
    }
}

/// AC-SO-6: thousands of steps in any order (sorts, filters, pages, windows, hearts, a library that
/// grows and shrinks meanwhile): every page shows each of its items once, under headings that add
/// up, and draws.
#[test]
fn ac_so_6_any_steps_in_any_order() {
    let mut n = 0x2545_f491_4f6c_dd1d_u64;
    let mut roll = move |of: usize| {
        n ^= n << 13;
        n ^= n >> 7;
        n ^= n << 17;
        (n % of as u64) as usize
    };
    let pages = [SortPage::Timeline, SortPage::Videos, SortPage::Folders];
    let routes = [Route::Timeline, Route::Videos, Route::Folders];
    let libraries = [
        catalog(&FILES),
        catalog(&FILES[..4]),
        catalog(&FILES[4..]),
        catalog(&[]),
    ];
    let mut s = state();
    for step in 0..1_000 {
        let page = pages[roll(3)];
        match roll(9) {
            0 | 1 => {
                let key = page.keys()[roll(page.keys().len())];
                sort(&mut s, page, key, roll(2) == 0);
            }
            2 => {
                let to = [Filter::All, Filter::Photos, Filter::Videos][roll(3)];
                let _ = s.update(Message::Library(Msg::Filter(to)));
            }
            3 => {
                let _ = s.update(Message::Go(routes[roll(3)]));
            }
            4 => s.library.show(libraries[roll(4)].clone()),
            5 => {
                let dirs = s.library.catalog.as_ref().unwrap().dirs.len();
                let _ = s.update(Message::Library(Msg::Select(roll(dirs + 1) as u32)));
            }
            6 => {
                let (w, h) = (720 + roll(1500), 480 + roll(900));
                s.window_size = iced::Size::new(w as f32, h as f32);
            }
            7 => {
                let at = Point::new(roll(1300) as f32, roll(800) as f32);
                let open = context::Msg::Open(Place::Sort(page), at, roll(2) == 0);
                let _ = s.update(Message::Ctx(open));
                let _ = crate::view::view(&s);
                let _ = s.update(Message::Ctx(context::Msg::Pick(roll(12))));
            }
            _ => {
                let cat = s.library.catalog.as_ref().unwrap();
                if !cat.items.is_empty() {
                    let id = cat.items[roll(cat.items.len())].id;
                    let _ = s.update(Message::Library(Msg::Favorite(id, roll(2) == 0)));
                }
            }
        }
        let _ = crate::view::view(&s);
        let cat = s.library.catalog.clone().unwrap();
        let video = |i: &u32| cat.items[*i as usize].kind == Kind::Video;
        let all: Vec<u32> = (0..cat.items.len() as u32).collect();
        for which in [Which::Timeline, Which::Videos] {
            let mut want = all.clone();
            match (which, s.library.filter) {
                (Which::Videos, _) | (_, Filter::Videos) => want.retain(video),
                (_, Filter::Photos) => want.retain(|i| !video(i)),
                _ => {}
            }
            let mut got = s.library.items_of(which).to_vec();
            let heads: u32 = s.library.sections_of(which).0.iter().map(|x| x.len).sum();
            assert_eq!(heads as usize, got.len(), "step {step}, {which:?}");
            got.sort_unstable();
            assert_eq!(got, want, "step {step}, {which:?}");
        }
    }
}
