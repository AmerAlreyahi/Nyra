// SPDX-License-Identifier: GPL-3.0-or-later
//! The library's pages (docs/specs/library-1.md): goldens of Timeline, Folders, the empty state and
//! Settings › Library drawn headlessly at 1280 × 800 in Daylight and Sapphire, English (LTR) and
//! Arabic (RTL), compared with the canvas boards (`design/canvas/Library*.dc.html`,
//! `EmptyStates.dc.html`, `SettingsModal-Library.dc.html`); and the app-side behaviour (drops,
//! opening tiles, the indexing line, the extension lists). The catalog is a real one: rows written
//! through `lucidra_library::db` and loaded by `catalog::load`, as the app gets it.
//! `LUCIDRA_UPDATE_GOLDEN=1` writes the goldens anew (then look at every one).
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use iced::Size;
use iced::widget::image::Handle;
use lucidra_app::app::{Message, Modal, SettingsPage, State};
use lucidra_app::library::{self, Msg, Thumb};
use lucidra_app::route::Route;
use lucidra_core::settings::{GridLayout, Settings, ThemeMode};
use lucidra_kit::testing::mock::{self, Scene};
use lucidra_kit::testing::{self, Direction, ThemeId};
use lucidra_library::db::{self, Facts, Row};
use lucidra_library::{Catalog, Kind, Progress, RootState, catalog};
use lucidra_media::image::probe::days_from_civil;

const SIZE: Size = Size::new(1280.0, 800.0);

/// The design's "today": Saturday 6 December 2025 (`LibraryTimeline.dc.html`).
fn today() -> i64 {
    days_from_civil(2025, 12, 6)
}

/// One file of the mock library: (root, relative path, kind, aspect, day offset, seconds into it,
/// video length in ms).
type Spec = (usize, String, Kind, f32, i64, i64, u64);

fn put(root: i64, rel: &str, kind: Kind, aspect: f32, taken: i64, ms: u64, n: usize) -> Row {
    let (w, h) = match aspect >= 1.0 {
        true => (4000, (4000.0 / aspect) as u32),
        false => ((4000.0 * aspect) as u32, 4000),
    };
    let mut id = [0u8; 32];
    id[..8].copy_from_slice(&(n as u64 + 1).to_le_bytes());
    id[8] = root as u8;
    Row::Put {
        root,
        rel: rel.into(),
        mtime: taken * 1000,
        facts: Box::new(Facts {
            id,
            kind,
            ext: "jpg".into(),
            size: 3_100_000 + n as u64 * 7919,
            width: Some(w),
            height: Some(h),
            orientation: Some(1),
            duration_ms: (ms > 0).then_some(ms),
            taken_at: Some(taken),
            modified_at: taken * 1000,
            camera: None,
            title: None,
            artist: None,
            album: None,
            track_no: None,
            year: None,
            audio_codec: None,
        }),
    }
}

/// The mock library: the Timeline board's two days, the Folders board's three roots.
fn specs() -> Vec<Spec> {
    let mut out: Vec<Spec> = Vec::new();
    // Today: 7 items (the board's first two rows); Thursday 4 December: 4 items
    let today_items = [
        ("2026/Wadi Rum trip/IMG_2041.HEIC", Kind::Image, 1.9, 0),
        ("2026/Wadi Rum trip/IMG_2042.HEIC", Kind::Image, 0.85, 0),
        (
            "2026/Wadi Rum trip/PXL_20261122_0614.mp4",
            Kind::Video,
            2.25,
            42_000,
        ),
        ("2026/Wadi Rum trip/IMG_2047.HEIC", Kind::Image, 1.25, 0),
        (
            "2026/Wadi Rum trip/PXL_20261121_1652.jpg",
            Kind::Image,
            3.3,
            0,
        ),
        ("2026/Wadi Rum trip/IMG_2051.HEIC", Kind::Image, 2.1, 0),
        ("2026/Wadi Rum trip/IMG_2058.HEIC", Kind::Image, 0.9, 0),
    ];
    for (k, (rel, kind, a, ms)) in today_items.into_iter().enumerate() {
        out.push((0, rel.into(), kind, a, 0, 60_000 - k as i64 * 600, ms));
    }
    let thursday = [
        ("2026/Amman/IMG_1001.jpg", Kind::Image, 1.6, 0),
        ("2026/Amman/VID_1002.mp4", Kind::Video, 1.8, 728_000),
        ("2026/Amman/IMG_1003.jpg", Kind::Image, 0.8, 0),
        ("2026/Amman/IMG_1004.jpg", Kind::Image, 2.1, 0),
    ];
    for (k, (rel, kind, a, ms)) in thursday.into_iter().enumerate() {
        out.push((0, rel.into(), kind, a, -2, 50_000 - k as i64 * 600, ms));
    }
    // the rest of the Folders board, older
    let mut more = |root: usize, dir: &str, n: usize, back: i64| {
        for i in 0..n {
            out.push((
                root,
                format!("{dir}/IMG_{:04}.jpg", 3000 + out.len()),
                Kind::Image,
                [1.5, 0.75, 1.33][i % 3],
                -back - (i as i64 / 5),
                40_000,
                0,
            ));
        }
    };
    more(0, "2026/Wadi Rum trip", 3, 9);
    more(0, "2026/Wadi Rum trip/Day 1 · Disi camp", 24, 10);
    more(0, "2026/Wadi Rum trip/Day 2 · Jebel Burdah", 31, 11);
    more(0, "2026/Wadi Rum trip/Drone", 9, 12);
    more(0, "2026/Amman", 37, 30);
    more(0, "2026/Aqaba weekend", 13, 40);
    more(0, "2025", 30, 400);
    more(0, "Screenshots", 12, 500);
    more(0, "Wallpapers", 6, 900);
    more(1, "DCIM", 20, 700);
    more(1, "WhatsApp Images", 11, 720);
    more(2, "Photos", 34, 1200);
    out
}

/// The roots' paths (and names) in the mock library.
const ROOTS: [&str; 3] = [
    "/home/amer/Pictures",
    "/media/amer/Phone backup",
    "/mnt/NAS/Media",
];

fn mock_catalog(roots: bool) -> Catalog {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("lucidra-app-lib-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (mut w, _) = db::open(&d, db::BUSY).unwrap();
        let ids: Vec<i64> = ROOTS
            .iter()
            .map(|p| w.add_root(Path::new(p)).unwrap().unwrap().id)
            .collect();
        let day0 = today();
        let rows: Vec<Row> = specs()
            .into_iter()
            .enumerate()
            .map(|(n, (r, rel, kind, a, day, sec, ms))| {
                put(ids[r], &rel, kind, a, (day0 + day) * 86_400 + sec, ms, n)
            })
            .collect();
        w.apply(&rows).unwrap();
        for id in &ids {
            w.sweep(*id).unwrap();
        }
        d
    });
    match roots {
        true => catalog::load(&db::open_reader(dir).unwrap()).unwrap(),
        false => Catalog::default(),
    }
}

/// A mock thumbnail for item `n` at its aspect (a few shared handles: scenes × aspects).
fn thumb(seed: u64, aspect: f32) -> Thumb {
    let (w, h) = match aspect >= 1.0 {
        true => (320, (320.0 / aspect).round() as u32),
        false => ((320.0 * aspect).round() as u32, 320),
    };
    let scene = Scene::pick(seed % 7);
    Thumb::Picture {
        handle: mock::handle(scene, w, h, seed % 7),
        w,
        h,
        final_: true,
    }
}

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

/// The state with the mock library shown: thumbnails for every photo, root states, today.
fn with_library(s: &mut State) {
    let cat = mock_catalog(true);
    let lib = &mut s.library;
    lib.show(cat);
    lib.today = today();
    let cat = lib.catalog.clone().unwrap();
    for it in cat.items.iter() {
        if it.kind == Kind::Image {
            // (seeded by the file's name: the same picture whatever order the catalog loads in)
            let seed = it
                .name
                .as_encoded_bytes()
                .iter()
                .fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(*b)));
            lib.thumbs.insert(it.id, thumb(seed, it.aspect()), 1000);
        } else {
            lib.thumbs.insert(it.id, Thumb::None, 64);
        }
    }
    lib.states = cat
        .roots
        .iter()
        .enumerate()
        .map(|(i, r)| {
            (
                r.id,
                match i {
                    1 => RootState::Offline,
                    2 => RootState::Scanning,
                    _ => RootState::Online,
                },
            )
        })
        .collect();
}

/// The board's indexing line: 2 of 3 folders, 84 %.
fn indexing(s: &mut State) {
    let id = s.library.catalog.as_ref().unwrap().roots[2].id;
    s.library.progress = Some(Progress {
        root: id,
        of: 3,
        done_roots: 1,
        found: 3470,
        done: 2914,
        walked: true,
    });
}

fn file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.png"))
}

/// Draws the `prepare`d state in every theme and direction and compares it with
/// `tests/fixtures/library-<name>-<theme>-<dir>@1x.png`.
fn check(name: &str, prepare: impl Fn(&mut State)) {
    if !testing::goldens_comparable() {
        return;
    }
    let update = std::env::var_os("LUCIDRA_UPDATE_GOLDEN").is_some();
    let mut failed = Vec::new();
    for theme in ThemeId::ALL {
        for dir in Direction::ALL {
            let mut s = state(theme, dir);
            prepare(&mut s);
            let (w, h, px) =
                testing::render_rgba(|| lucidra_app::view::view(&s), SIZE, 1.0, theme, dir);
            let path = file(&format!("library-{name}-{}-{}@1x", theme.id(), dir.id()));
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
    }
    lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
    assert!(failed.is_empty(), "{failed:#?}");
}

/// AC-LIB-10, AC-LIB-7: the Timeline board (day sections, justified rows, video pills, the year
/// rail, the indexing line in the title bar).
#[test]
fn ac_lib_10_timeline() {
    check("timeline", |s| {
        with_library(s);
        indexing(s);
    });
}

/// AC-LIB-10: the square layout and the Photos chip.
#[test]
fn ac_lib_10_timeline_square_photos() {
    check("timeline-square", |s| {
        with_library(s);
        s.settings.library.layout = GridLayout::Square;
        let _ = s.update(Message::Library(Msg::Filter(library::Filter::Photos)));
    });
}

/// AC-LIB-11, AC-LIB-8: the Folders board (the tree with an offline root, the chosen folder's
/// breadcrumb, line, subfolder chips and grid with names).
#[test]
fn ac_lib_11_folders() {
    check("folders", |s| {
        with_library(s);
        let _ = s.update(Message::Go(Route::Folders));
        let cat = s.library.catalog.clone().unwrap();
        let wadi = cat
            .dirs
            .iter()
            .position(|d| d.name == "Wadi Rum trip")
            .unwrap() as u32;
        let _ = s.update(Message::Library(Msg::Select(wadi)));
    });
}

/// AC-LIB-13: no folder yet (the catalog says so): the empty state.
#[test]
fn ac_lib_13_empty() {
    check("empty", |s| {
        s.library.show(mock_catalog(false));
    });
}

/// AC-LIB-1, AC-LIB-3, AC-LIB-6: Settings › Library (folders with their states, the switch, the
/// cache size).
#[test]
fn ac_lib_1_settings_library() {
    check("settings", |s| {
        with_library(s);
        indexing(s);
        s.library.cache_used = Some(1_288_490_189);
        let _ = s.update(Message::OpenSettings);
        let _ = s.update(Message::SettingsPage(SettingsPage::Library));
        assert_eq!(s.modal, Modal::Settings(SettingsPage::Library));
    });
}

#[test]
fn ac_lib_13_the_empty_state_waits_for_the_catalog() {
    // the library off (`--no-settings`): the empty state at once
    let s = State::new(Settings::default());
    assert!(s.library.empty() && !s.library.loading());
    // about to start (the window not open yet): it waits, no empty state flashes
    let mut s = State::new(Settings::default());
    s.library.expect();
    assert!(!s.library.empty() && s.library.loading());
    // with a catalog of roots: neither
    let mut s = State::new(Settings::default());
    with_library(&mut s);
    assert!(!s.library.empty());
}

#[test]
fn ac_lib_12_tiles_open_the_viewer_in_timeline_order_and_videos_in_the_player() {
    let mut s = State::new(Settings::default());
    with_library(&mut s);
    let order = s.library.order.clone();
    let cat = s.library.catalog.clone().unwrap();
    // the second photo of the Timeline
    let photo = order[1];
    assert_eq!(cat.items[photo as usize].kind, Kind::Image);
    let _ = s.update(Message::Library(Msg::Open(
        photo,
        cat.items[photo as usize].id,
        library::From::Timeline,
    )));
    assert!(s.viewer.shown, "the Viewer opened");
    let cur = s.viewer.current().cloned().unwrap();
    assert_eq!(cur, cat.path(photo).unwrap());
    // Back: the grid again, where it was
    let _ = s.update(Message::Back);
    assert!(!s.viewer.shown);
    assert_eq!(s.route(), Route::Timeline);
}

#[test]
fn ac_lib_1_a_folder_dropped_on_a_library_page_goes_to_the_library() {
    let mut s = State::new(Settings::default());
    with_library(&mut s);
    // (no library thread in this test: the command goes nowhere, nothing else opens)
    let _ = s.update(Message::Dropped(PathBuf::from("/home/amer/Pictures/new")));
    assert!(!s.viewer.shown && s.player.queue.is_empty());
}

#[test]
fn ac_lib_7_the_indexing_line_says_folders_and_percent() {
    let mut s = State::new(Settings::default());
    with_library(&mut s);
    indexing(&mut s);
    let p = s.library.progress.as_ref().unwrap();
    assert_eq!((p.share() * 100.0).round(), 84.0);
    lucidra_app::i18n::set(lucidra_app::i18n::Lang::EN);
    let s_ = lucidra_app::i18n::s();
    assert_eq!(
        lucidra_app::i18n::fmt(s_.l_indexing, &[&2, &3, &84]),
        "Indexing 2 of 3 folders · 84%"
    );
}

#[test]
fn ac_lib_3_extension_lists_match_the_players_and_the_viewers() {
    assert_eq!(
        lucidra_library::kind::VIDEO,
        lucidra_player::video::EXTENSIONS
    );
    assert_eq!(
        lucidra_library::kind::AUDIO,
        lucidra_player::tags::EXTENSIONS
    );
    for ext in lucidra_media::image::format::extensions() {
        let p = PathBuf::from(format!("x.{ext}"));
        assert_eq!(
            lucidra_library::kind::by_extension(&p),
            Some(Kind::Image),
            "{ext}"
        );
    }
}

#[test]
fn ac_lib_6_a_thumbnail_texture_is_kept_in_a_bounded_lru() {
    let mut s = State::new(Settings::default());
    with_library(&mut s);
    assert!(s.library.thumbs.bytes() <= library::THUMB_BUDGET);
    let h = Handle::from_rgba(1, 1, vec![0, 0, 0, 255]);
    for i in 0..10_000u32 {
        let mut id = [9u8; 32];
        id[..4].copy_from_slice(&i.to_le_bytes());
        s.library.thumbs.insert(
            id,
            Thumb::Picture {
                handle: h.clone(),
                w: 320,
                h: 240,
                final_: true,
            },
            320 * 240 * 4,
        );
    }
    assert!(s.library.thumbs.bytes() <= library::THUMB_BUDGET);
}

#[test]
fn ac_lib_12_back_from_the_viewer_puts_the_timeline_where_it_was() {
    let mut s = State::new(Settings::default());
    with_library(&mut s);
    let _ = s.update(Message::Library(Msg::Scrolled(
        lucidra_app::library::Which::Timeline,
        640.0,
        700.0,
        958.0,
    )));
    let photo = s.library.order[1];
    let id = s.library.catalog.as_ref().unwrap().items[photo as usize].id;
    let _ = s.update(Message::Library(Msg::Open(
        photo,
        id,
        library::From::Timeline,
    )));
    assert!(s.viewer.shown);
    // (the scroll task is iced's; the place it scrolls to is kept)
    let _ = s.update(Message::Back);
    assert_eq!(
        s.library
            .scroll
            .get(&lucidra_app::library::Which::Timeline)
            .map(|v| v.0),
        Some(640.0)
    );
}
