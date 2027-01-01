// SPDX-License-Identifier: GPL-3.0-or-later
//! The library's pages (docs/specs/library-1.md): goldens of Timeline, Folders, the empty state and
//! Settings › Library drawn headlessly at 1280 × 800 in Daylight and Sapphire, English (LTR) and
//! Arabic (RTL), compared with the canvas boards (`design/canvas/Library*.dc.html`,
//! `EmptyStates.dc.html`, `SettingsModal-Library.dc.html`); and the app-side behaviour (drops,
//! opening tiles, the indexing line, the extension lists). The catalog is a real one: rows written
//! through `lucidra_library::db` and loaded by `catalog::load`, as the app gets it.
//! `LUCIDRA_UPDATE_GOLDEN=1` writes the goldens anew (then look at every one).
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

mod common;
use common::floating::{film_in_card, settle, song};
use iced::Size;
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
            taken_sub_ms: None,
            modified_at: taken * 1000,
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
        key: None,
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
            w.sweep(*id, &Default::default()).unwrap();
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
        tier: 320,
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
    with_library_without(s, &HashSet::new());
}

/// [`with_library`], but the photos in `skip` have no thumbnail yet (they arrive later).
fn with_library_without(s: &mut State, skip: &HashSet<lucidra_library::ident::Id>) {
    let cat = mock_catalog(true);
    let lib = &mut s.library;
    lib.show(cat);
    lib.today = today();
    let cat = lib.catalog.clone().unwrap();
    for it in cat.items.iter() {
        if it.kind == Kind::Image && skip.contains(&it.id) {
            continue;
        }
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
        changed: 0,
        walked: true,
        paused: false,
    });
    // (the pill has come in and its bar has glided to its share)
    let p = s.library.progress.clone().unwrap();
    let _ = s.update(lucidra_app::app::Message::Library(
        lucidra_app::library::Msg::In(lucidra_app::library::Inbox::Event(
            lucidra_library::Event::Progress(p),
        )),
    ));
    let _ = s.update(lucidra_app::app::Message::Tick(
        std::time::Instant::now() + std::time::Duration::from_secs(3),
    ));
}

fn file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.png"))
}

/// Draws the `prepare`d state in every theme and direction and compares it with
/// `tests/fixtures/library-<name>-<theme>-<dir>@1x.png`.
fn check(name: &str, prepare: impl Fn(&mut State)) {
    check_at(name, SIZE, prepare);
}

/// [`check`] in a window of this size.
fn check_at(name: &str, size: Size, prepare: impl Fn(&mut State)) {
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
                testing::render_rgba(|| lucidra_app::view::view(&s), size, 1.0, theme, dir);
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

/// [`with_library`] once the films' frames have come in (AC-VT-1): every video has a picture at
/// its aspect, as a grab gives it, instead of the placeholder glyph.
fn with_film_frames(s: &mut State) {
    with_library(s);
    indexing(s);
    let cat = s.library.catalog.clone().unwrap();
    for it in cat.items.iter().filter(|it| it.kind == Kind::Video) {
        let seed = it.name.as_encoded_bytes().len() as u64 + 3;
        s.library
            .thumbs
            .insert(it.id, thumb(seed, it.aspect()), 1000);
    }
}

/// AC-VT-6: the Timeline with the films' frames, cropped like photo tiles, each with its `▶ 0:42`
/// pill (Daylight and Sapphire, LTR and RTL; OLED below).
#[test]
fn ac_vt_6_timeline_with_film_frames() {
    check("timeline-films", with_film_frames);
}

/// AC-VT-6 (owner 2026-12-13, "the Videos page has no thumbnail"): the Videos page with the
/// films' frames, drawn like the Timeline's (Daylight and Sapphire, LTR and RTL; OLED below).
#[test]
fn ac_vt_6_videos_page_with_film_frames() {
    check("videos-frames", |s| {
        with_film_frames(s);
        let _ = s.update(Message::Go(Route::Videos));
    });
}

/// AC-VT-6: the same in OLED (pure black), LTR and RTL.
#[test]
fn ac_vt_6_videos_page_with_film_frames_oled() {
    check_oled("videos-frames", |s, _| {
        with_film_frames(s);
        let _ = s.update(Message::Go(Route::Videos));
    });
}

/// AC-VT-6: a folder holding films, with their frames (Daylight and Sapphire, LTR and RTL).
#[test]
fn ac_vt_6_folder_with_film_frames() {
    check("folders-frames", |s| {
        with_film_frames(s);
        let _ = s.update(Message::Go(Route::Folders));
        let cat = s.library.catalog.clone().unwrap();
        let d = cat
            .dirs
            .iter()
            .position(|d| {
                d.items
                    .iter()
                    .any(|&i| cat.items[i as usize].kind == Kind::Video)
            })
            .unwrap() as u32;
        let _ = s.update(Message::Library(Msg::Select(d)));
    });
}

/// AC-VT-6: the same in OLED (pure black), LTR and RTL.
#[test]
fn ac_vt_6_timeline_with_film_frames_oled() {
    check_oled("timeline-films", |s, _| with_film_frames(s));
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

/// The standard folders found on the mock computer (Pictures, Videos, Music under `/home/amer`).
fn found_folders(s: &mut State) {
    use lucidra_core::folders::{Found, Standard};
    s.library.found = [
        (Standard::Pictures, "Pictures"),
        (Standard::Videos, "Videos"),
        (Standard::Music, "Music"),
    ]
    .into_iter()
    .map(|(kind, name)| Found {
        kind,
        path: PathBuf::from("/home/amer").join(name),
        shown: format!("~/{name}"),
        ticked: true,
    })
    .collect();
}

/// AC-MF-2, AC-MF-3: no folder yet, the standard folders found: the checklist (Music unticked),
/// "Add these folders" and "Add another folder…" (`EmptyStates.dc.html` + `Onboarding.dc.html`'s
/// list).
#[test]
fn ac_mf_3_empty_with_found_folders() {
    check("empty-found", |s| {
        s.library.show(mock_catalog(false));
        found_folders(s);
        let _ = s.update(Message::Library(Msg::FoundToggle(
            "/home/amer/Music".into(),
        )));
    });
}

/// AC-VM-1: the Videos page (the library's videos by day, the layout switch, the year rail).
#[test]
fn ac_vm_1_videos() {
    check("videos", |s| {
        with_library(s);
        let _ = s.update(Message::Go(Route::Videos));
    });
}

/// The films of the catalog that sit in folder `d` (all films when `None`).
fn films(s: &State, d: Option<u32>) -> Vec<lucidra_library::ident::Id> {
    let cat = s.library.catalog.clone().unwrap();
    let in_dir: Option<HashSet<u32>> =
        d.map(|d| cat.dirs[d as usize].items.iter().copied().collect());
    (0..cat.items.len() as u32)
        .filter(|i| cat.items[*i as usize].kind == Kind::Video)
        .filter(|i| in_dir.as_ref().is_none_or(|set| set.contains(i)))
        .map(|i| cat.items[i as usize].id)
        .collect()
}

/// AC-VT-2, AC-VT-6 (owner 2026-12-13, "the Videos page has no thumbnail"): every page that draws
/// films asks for their frames through the same path as the Timeline: the Timeline, the Videos
/// page and a folder holding films each have their visible films `pending`.
#[test]
fn ac_vt_2_the_videos_page_and_folders_ask_for_film_frames_like_the_timeline() {
    let cache = std::env::temp_dir().join(format!("lucidra-vt-asks-{}", std::process::id()));
    let mut s = State::new(Settings::default());
    s.window_size = SIZE;
    s.library.show(mock_catalog(true));
    s.library.today = today();
    s.library.attach_cache(cache.clone());
    let cat = s.library.catalog.clone().unwrap();
    let all = films(&s, None);
    assert!(!all.is_empty(), "the mock library has films");
    // the Videos page
    let _ = s.update(Message::Go(Route::Videos));
    let asked = all.iter().filter(|id| s.library.asked(id)).count();
    assert!(asked > 0, "the Videos page asked for no film frame");
    // a folder with films
    let d = (0..cat.dirs.len() as u32)
        .find(|d| !films(&s, Some(*d)).is_empty())
        .expect("a folder holds a film");
    let _ = s.update(Message::Go(Route::Folders));
    let _ = s.update(Message::Library(Msg::Select(d)));
    let of_d = films(&s, Some(d));
    assert!(
        of_d.iter().any(|id| s.library.asked(id)),
        "the Folders grid asked for no film frame"
    );
    // the Timeline (the control)
    let _ = s.update(Message::Go(Route::Timeline));
    assert!(all.iter().any(|id| s.library.asked(id)), "the Timeline");
    let _ = std::fs::remove_dir_all(cache);
}

/// AC-VM-2: no video in the library: the empty state, the Videos folder offered.
#[test]
fn ac_vm_2_videos_empty_with_the_videos_folder() {
    check("videos-empty", |s| {
        s.library.show(mock_catalog(false));
        found_folders(s);
        let _ = s.update(Message::Go(Route::Videos));
    });
}

/// A library of songs (tags as the scanner writes them), under `/home/amer/Music`.
fn music_catalog() -> lucidra_library::Catalog {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("lucidra-app-music-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (mut w, _) = db::open(&d, db::BUSY).unwrap();
        let root = w
            .add_root(Path::new("/home/amer/Music"))
            .unwrap()
            .unwrap()
            .id;
        let songs = [
            ("Salt Roads", "Nour Khalil", "Desert Glass", 1, 258_000),
            (
                "Last Light over Dana",
                "Nour Khalil",
                "Desert Glass",
                2,
                302_000,
            ),
            (
                "Jabal al-Weibdeh",
                "Nour Khalil",
                "Rainbow Street",
                1,
                217_000,
            ),
            (
                "Night Bus to Irbid",
                "The Amman Session",
                "Night Bus to Irbid",
                1,
                244_000,
            ),
            (
                "Rum Sessions",
                "Rum Echo",
                "Rum Sessions (Live)",
                3,
                391_000,
            ),
            ("على الطريق", "ليلى حداد", "أغاني الصيف", 1, 199_000),
            ("Saltwater", "Saltwater Choir", "Tides", 4, 263_000),
            ("Velvet", "Velvet Medina", "Velvet", 2, 208_000),
        ];
        let rows: Vec<Row> = songs
            .iter()
            .enumerate()
            .map(|(n, (title, artist, album, track, ms))| {
                let Row::Put {
                    root,
                    rel,
                    mtime,
                    mut facts,
                    ..
                } = put(
                    root,
                    &format!("{artist}/{album}/{n}.flac"),
                    Kind::Audio,
                    1.0,
                    0,
                    *ms,
                    200 + n,
                )
                else {
                    unreachable!()
                };
                facts.title = Some(title.to_string());
                facts.artist = Some(artist.to_string());
                facts.album = Some(album.to_string());
                facts.track_no = Some(*track);
                Row::Put {
                    root,
                    rel,
                    mtime,
                    facts,
                    key: None,
                }
            })
            .collect();
        w.apply(&rows).unwrap();
        w.sweep(root, &Default::default()).unwrap();
        d
    });
    catalog::load(&db::open_reader(dir).unwrap()).unwrap()
}

/// AC-VM-4: the Music page's All songs (title over artist, album, length; the switch).
#[test]
fn ac_vm_4_music_all_songs() {
    check("music-songs", |s| {
        s.settings.library.music_view = lucidra_core::music_view::MusicView::Songs;
        s.library.show(music_catalog());
        s.library.today = today();
        let _ = s.update(Message::Go(Route::Music));
    });
}

/// All songs with covers made for most songs (80 px row textures, as the library's worker makes
/// them); two songs have none, so the plain tile shows beside the pictures.
fn songs_with_covers(s: &mut State) {
    s.settings.library.music_view = lucidra_core::music_view::MusicView::Songs;
    s.library.show(music_catalog());
    s.library.today = today();
    let cat = s.library.catalog.clone().unwrap();
    for (n, song) in cat.songs.iter().enumerate() {
        let id = cat.items[song.item as usize].id;
        let thumb = match n {
            2 | 5 => Thumb::None,
            _ => Thumb::Picture {
                handle: mock::handle(Scene::pick(n as u64 % 7), 80, 80, n as u64),
                w: 80,
                h: 80,
                final_: true,
                tier: 320,
            },
        };
        s.library.rows.insert(id, thumb, 80 * 80 * 4);
    }
    let _ = s.update(Message::Go(Route::Music));
}

/// AC-SC-6: All songs with its covers (Daylight and Sapphire, LTR and RTL): the pictures, and the
/// plain tile where a song has none.
#[test]
fn ac_sc_6_music_all_songs_with_covers() {
    check("music-songs-covers", songs_with_covers);
}

/// AC-SC-6: the same in the OLED mode (LTR and RTL).
#[test]
fn ac_sc_6_music_all_songs_with_covers_oled() {
    check_oled("music-songs-covers", |s, _| songs_with_covers(s));
}

/// AC-VM-3: no song and nothing played: the empty state, the Music folder offered.
#[test]
fn ac_vm_3_music_empty_with_the_music_folder() {
    check("music-empty", |s| {
        s.library.show(mock_catalog(false));
        found_folders(s);
        let _ = s.update(Message::Go(Route::Music));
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

/// Owner 2026-12-12: Settings › Library's Remove asks first, naming the folder, over the
/// Settings dialog (the menu row's confirm).
#[test]
fn owner_2026_12_12_settings_remove_confirm() {
    check("settings-remove-confirm", |s| {
        with_library(s);
        let _ = s.update(Message::OpenSettings);
        let _ = s.update(Message::SettingsPage(SettingsPage::Library));
        let id = s.library.catalog.as_ref().unwrap().roots[0].id;
        let _ = s.update(Message::AskRemoveFolder(id));
        assert_eq!(
            s.modal,
            Modal::RemoveFolder(id, Some(SettingsPage::Library))
        );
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
    use lucidra_app::app::drive::{Came, DriveMsg};
    let new = PathBuf::from("/home/amer/Pictures/new");
    let _ = s.update(Message::Dropped(new.clone()));
    // (looked into off this thread: it holds no disc)
    let looked = DriveMsg::Looked(new, Came::Dropped, None);
    let _ = s.update(Message::Drive(looked));
    assert!(!s.video.shown);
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
    let h = lucidra_kit::upload::handle(1, 1, vec![0, 0, 0, 255]);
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
                tier: 320,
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

// ---- the floating player over the library (docs/specs/floating-player.md) ----

/// AC-FP-2: a song plays while the Timeline is browsed — the glass pill at the content card's
/// bottom-end corner (bottom-left in RTL), nothing docked (`NowPlayingStudy` frames 2, 9).
#[test]
fn ac_fp_2_pill_over_the_timeline() {
    check("fp-pill", |s| {
        with_library(s);
        song(s);
        settle(s);
    });
}

/// AC-FP-3: a film collapsed while browsing — the same widget as a picture card (frames 3, 10).
#[test]
fn ac_fp_3_video_card_over_the_timeline() {
    check("fp-card", |s| {
        with_library(s);
        film_in_card(s);
        settle(s);
    });
}

/// A film of `w x h` collapsed into the card (the still is the picture; its shape is the film's).
fn film_shaped(s: &mut State, w: u32, h: u32) {
    film_in_card(s);
    s.video.still = Some(mock::handle(Scene::Sunset, w, h, 11));
}

/// Owner 2026-12-15: the card's shape follows the film's, no bars: 4:3, 9:16 (tall: narrower,
/// clamped), 1:1 (goldens; the 16:9 one is `fp-card`).
#[test]
fn owner_2026_12_15_card_4x3() {
    check("fp-card-43", |s| {
        with_library(s);
        film_shaped(s, 816, 612);
        settle(s);
    });
}

#[test]
fn owner_2026_12_15_card_9x16() {
    check("fp-card-916", |s| {
        with_library(s);
        film_shaped(s, 460, 816);
        settle(s);
    });
}

#[test]
fn owner_2026_12_15_card_1x1() {
    check("fp-card-11", |s| {
        with_library(s);
        film_shaped(s, 612, 612);
        settle(s);
    });
}

/// The ✕ shows while the pointer is in the picture's corner (a calm fade, run to its end).
#[test]
fn owner_2026_12_15_card_close_shows_in_the_hot_corner() {
    use lucidra_app::current::Msg as C;
    use lucidra_kit::float_player::Press;
    check("fp-card-hot", |s| {
        with_library(s);
        film_in_card(s);
        let _ = s.update(Message::Current(C::Press(Press::CloseZone(true))));
        let _ = s.update(Message::Tick(s.now + std::time::Duration::from_secs(2)));
        settle(s);
    });
}

/// The ✕ is hidden without the hover, shown on it, hidden again when the pointer leaves.
#[test]
fn owner_2026_12_15_card_close_follows_the_hot_corner() {
    use lucidra_app::current::Msg as C;
    use lucidra_kit::float_player::Press;
    let mut s = State::new(Settings::default());
    with_library(&mut s);
    film_in_card(&mut s);
    let tick = |s: &mut State| {
        let _ = s.update(Message::Tick(s.now + std::time::Duration::from_secs(2)));
    };
    tick(&mut s);
    assert_eq!(s.fades.float_close.alpha(), 0.0, "no hover: hidden");
    let _ = s.update(Message::Current(C::Press(Press::CloseZone(true))));
    tick(&mut s);
    assert_eq!(s.fades.float_close.alpha(), 1.0, "in the corner: shown");
    let _ = s.update(Message::Current(C::Press(Press::CloseZone(false))));
    tick(&mut s);
    assert_eq!(s.fades.float_close.alpha(), 0.0, "left: hidden");
}

/// Owner 2026-12-15: a press on the card's picture drags the widget past 4 px (and does not open
/// the Player); released where it began, it opens the Player. A press on the picture reaches
/// the widget's own press (`Grab`) through the real view.
#[test]
fn owner_2026_12_15_card_picture_drags_or_opens() {
    use lucidra_app::current::Msg as C;
    use lucidra_kit::float_player::Press;
    let setup = || {
        let mut s = State::new(Settings::default());
        with_library(&mut s);
        film_in_card(&mut s);
        settle(&mut s);
        s
    };
    // through the view: the picture's press is `Grab`
    let s = setup();
    let card = s.float_card();
    let at = iced::Point::new(
        SIZE.width - 12.0 - 16.0 - card.width / 2.0,
        SIZE.height - 12.0 - 16.0 - card.height() + 6.0 + card.picture / 2.0,
    );
    let msgs = lucidra_kit::testing::shot::click(lucidra_app::view::view(&s), SIZE, at);
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Current(C::Press(Press::Grab)))),
        "{msgs:?}"
    );
    let drag = |s: &mut State, dx: f32| {
        let _ = s.update(Message::Current(C::Press(Press::Grab)));
        let _ = s.update(Message::Current(C::Dragged(iced::Point::new(100.0, 0.0))));
        let _ = s.update(Message::Current(C::Dragged(iced::Point::new(
            100.0 + dx,
            0.0,
        ))));
        let _ = s.update(Message::Current(C::Dropped));
    };
    let mut s = setup();
    drag(&mut s, 30.0);
    assert!(!s.video.covers(), "a drag does not open the Player");
    let mut s = setup();
    drag(&mut s, 3.0);
    assert!(s.video.covers(), "under 4 px is a click: the Player opens");
}

/// AC-FP-4: after × the page is clean but for the Resume toast (frame 6).
#[test]
fn ac_fp_4_after_stop_the_toast() {
    use lucidra_app::current::Msg as C;
    use lucidra_kit::float_player::Press;
    check("fp-stopped", |s| {
        with_library(s);
        song(s);
        let _ = s.update(Message::Current(C::Press(Press::Stop)));
        settle(s);
    });
}

/// AC-FP-2 / -4: nothing current → nothing shown; × stops, hides, saves and Resume comes back.
#[test]
fn ac_fp_2_and_4_nothing_shown_then_stop_and_resume() {
    use lucidra_app::current::{Item, Msg as C};
    use lucidra_kit::float_player::Press;
    let mut s = State::new(Settings::default());
    assert_eq!(s.float_shown(), None, "empty: nothing shown");
    assert_eq!(s.clearance(), 0.0);
    song(&mut s);
    assert_eq!(s.float_shown(), Some(Item::Song));
    let _ = s.update(Message::Current(C::Press(Press::Stop)));
    assert_eq!(s.float_shown(), None);
    assert!(s.settings.player.stopped, "remembered across a restart");
    assert_eq!(
        s.settings.player.queue_position, 112.0,
        "the place is saved"
    );
    let toast = s.current.toast.clone().expect("the Resume toast");
    assert!(toast.label.contains("Glass Harbour") && toast.label.contains("1:52"));
    // the media keys do nothing now (AC-FP-9)
    let _ = s.update(Message::PlayerKey(lucidra_app::player::Key::PlayPause));
    assert_eq!(s.float_shown(), None);
    let _ = s.update(Message::Current(C::Resume));
    assert_eq!(s.float_shown(), Some(Item::Song));
    assert!(!s.settings.player.stopped && s.current.toast.is_none());
}

/// AC-FP-6: the grids keep the widget's height + 32 px clear below their last row.
#[test]
fn ac_fp_6_pages_get_bottom_padding_while_it_shows() {
    use lucidra_kit::float_player::{CARD_H, CLEARANCE, PILL_H};
    let mut s = State::new(Settings::default());
    song(&mut s);
    assert_eq!(s.clearance(), PILL_H + CLEARANCE);
    assert_eq!(s.clearance(), 96.0);
    let mut s = State::new(Settings::default());
    film_in_card(&mut s);
    assert_eq!(s.clearance(), CARD_H + CLEARANCE);
    // expanded: the widget hides, the padding goes
    let _ = s.update(Message::Video(lucidra_app::video::Msg::Expand));
    assert_eq!(s.clearance(), 0.0);
}

/// AC-FP-1: one media at a time — a film opened over music stops the music for good; music
/// opened over a film closes the film.
#[test]
fn ac_fp_1_one_media_at_a_time() {
    use lucidra_app::current::Item;
    let mut s = State::new(Settings::default());
    song(&mut s);
    let _ = s.update(Message::Dropped("/films/clip.mkv".into()));
    assert_eq!(s.current_item(), Some(Item::Video));
    assert!(
        s.settings.player.stopped,
        "the music does not resume after the film"
    );
    assert!(s.video.covers(), "a film opens expanded (AC-FP-7)");
    let _ = s.update(Message::Dropped("/music/a.flac".into()));
    assert!(!s.video.shown, "music closes the film");
    // (the drop's files arrive found, as the walker hands them over)
    let _ = s.update(Message::Player(lucidra_app::player::Msg::Found(
        vec!["/music/a.flac".into()],
        true,
    )));
    assert_eq!(s.current_item(), Some(Item::Song));
}

/// AC-FP-5: a drag to the other side snaps there and is remembered; a click expands.
#[test]
fn ac_fp_5_drag_between_the_bottom_corners() {
    use lucidra_app::current::Msg as C;
    use lucidra_core::settings::Corner;
    use lucidra_kit::float_player::Press;
    let mut s = State::new(Settings::default());
    s.window_size = SIZE;
    song(&mut s);
    assert_eq!(s.settings.player.corner, Corner::End);
    let _ = s.update(Message::Current(C::Press(Press::Grab)));
    let _ = s.update(Message::Current(C::Dragged(iced::Point::new(900.0, 700.0))));
    let _ = s.update(Message::Current(C::Dragged(iced::Point::new(150.0, 700.0))));
    let _ = s.update(Message::Current(C::Dropped));
    assert_eq!(s.settings.player.corner, Corner::Start);
    // a press without a move is a click: the song's view opens
    let _ = s.update(Message::Current(C::Press(Press::Grab)));
    let _ = s.update(Message::Current(C::Dropped));
    assert!(s.song_expanded());
}

// Right-click menus, first PR (docs/specs/context-menus-1.md): the library's places.

use iced::Point;
use lucidra_app::context::{self as ctx, Action, Field, Place};

/// Opens the menu of `place` at `at` (mirrored in RTL: the same spot of the mirrored window).
fn open_menu(s: &mut State, place: Place, at: Point) {
    let x = match s.rtl() {
        true => SIZE.width - at.x,
        false => at.x,
    };
    let _ = s.update(Message::Ctx(ctx::Msg::Open(
        place,
        Point::new(x, at.y),
        false,
    )));
}

fn actions(s: &State) -> Vec<Action> {
    (s.ctx.iter())
        .flat_map(|m| m.rows.iter().map(|r| r.action))
        .collect()
}

fn enabled(s: &State, a: Action) -> bool {
    (s.ctx.iter())
        .flat_map(|m| m.rows.iter())
        .any(|r| r.action == a && r.enabled)
}

/// The catalog's index and id of the item named `name`.
fn item_named(s: &State, name: &str) -> (u32, lucidra_library::ident::Id) {
    let cat = s.library.catalog.as_ref().unwrap();
    let i = cat.items.iter().position(|it| &*it.name == name).unwrap();
    (i as u32, cat.items[i].id)
}

fn tile(s: &State, name: &str) -> Place {
    let (item, id) = item_named(s, name);
    Place::Tile {
        item,
        id,
        file: s.library.catalog.as_ref().unwrap().items[item as usize].file,
        from: library::From::Timeline,
    }
}

/// Folder `d`'s place (its path is its identity).
fn folder_of(s: &State, d: u32) -> Place {
    Place::folder(s.library.catalog.as_ref().unwrap(), d).unwrap()
}

/// Opens folder `d`'s menu (as `open_menu`).
fn open_folder(s: &mut State, d: u32, at: Point) {
    let place = folder_of(s, d);
    open_menu(s, place, at);
}

/// The `n`th root's folder in the tree.
fn root_dir(s: &State, n: usize) -> u32 {
    let cat = s.library.catalog.as_ref().unwrap();
    (cat.dirs.iter().enumerate())
        .filter(|(_, d)| d.parent.is_none())
        .map(|(i, _)| i as u32)
        .nth(n)
        .unwrap()
}

/// AC-OLED-7: the same in the OLED mode (pure black), LTR and RTL, English / Arabic at 1x, no
/// channel tolerance: nothing may turn black-on-black. File `library-<name>-oled-<dir>@1x.png`.
/// Returns the LTR render.
fn check_oled(name: &str, prepare: impl Fn(&mut State, Direction)) -> Vec<u8> {
    if !testing::goldens_comparable() {
        return Vec::new();
    }
    let mut ltr = Vec::new();
    for dir in Direction::ALL {
        let mut s = state(ThemeId::Sapphire, dir);
        s.settings.appearance.mode = ThemeMode::Oled;
        prepare(&mut s, dir);
        let (w, h, px) = testing::render_rgba_in(
            || lucidra_app::view::view(&s),
            SIZE,
            1.0,
            &lucidra_kit::themes::OLED,
            dir,
        );
        lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
        let path = file(&format!("library-{name}-oled-{}@1x", dir.id()));
        let name = format!("{name}-oled-{}", dir.id());
        if let Err(e) = testing::golden::compare_within(&path, "library", &name, w, h, &px, 0) {
            panic!("{e}");
        }
        if dir == Direction::Ltr {
            ltr = px;
        }
    }
    ltr
}

/// AC-OLED-7: the tile menu in OLED (a black menu on a black page: no edge, no tone; spacing and
/// its own rows only, the owner's accepted trade-off, spec "Design differences").
#[test]
fn ac_oled_7_tile_menu() {
    let px = check_oled("ctx-tile", |s, _| {
        with_library(s);
        let place = tile(s, "IMG_2041.HEIC");
        open_menu(s, place, Point::new(420.0, 250.0));
    });
    // the menu's interior (between the Copy row's label and its shortcut) is exactly #000000
    if !px.is_empty() {
        let i = ((325 * SIZE.width as usize) + 540) * 4;
        assert_eq!(px[i..i + 4], [0, 0, 0, 255], "menu interior");
    }
}

/// AC-CTX-1, AC-CTX-4: the grid tile's menu (Open · ─ · Show in folder · Open with…), the tile
/// under it wearing the focus shade (AC-CTX-3), on the flat card.
#[test]
fn ac_ctx_1_tile_menu() {
    check("ctx-tile", |s| {
        with_library(s);
        let place = tile(s, "IMG_2041.HEIC");
        open_menu(s, place, Point::new(420.0, 250.0));
    });
}

/// AC-CTX-1, AC-CTX-4: a root's menu in the Folders tree (Open · Rescan · Show in folder ·
/// Remove folder from library…).
#[test]
fn ac_ctx_1_root_menu() {
    check("ctx-root", |s| {
        with_library(s);
        let _ = s.update(Message::Go(Route::Folders));
        let d = root_dir(s, 0);
        open_folder(s, d, Point::new(380.0, 200.0));
    });
}

/// AC-CTX-1, AC-CTX-4: the search field's edit menu (nothing selected: Cut and Copy dimmed).
#[test]
fn ac_ctx_1_search_field_menu() {
    check("ctx-search", |s| {
        with_library(s);
        let sel = lucidra_kit::context_menu::Selection::default();
        open_menu(s, Place::Text(Field::Search, sel), Point::new(560.0, 30.0));
    });
}

/// AC-CTX-1: every library place's rows, in the fixed group order; rows for features not built
/// yet (tags, rating, rename, copy, trash, info) are not there at all.
#[test]
fn ac_ctx_1_library_places_show_their_rows_in_the_group_order() {
    use Action::*;
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    with_library(&mut s);
    let photo = tile(&s, "IMG_2041.HEIC");
    open_menu(&mut s, photo, Point::new(10.0, 10.0));
    assert_eq!(
        actions(&s),
        [
            Open,
            Select,
            AddFavorite,
            Copy,
            ShowInFolder,
            OpenWith,
            MoveToTrash
        ]
    );
    let m = s.ctx.as_ref().unwrap();
    assert_eq!(
        m.breaks(),
        [false, true, false, true, true, false, true],
        "Select and Favorites, Copy and Move to Trash are groups of their own"
    );
    let video = tile(&s, "PXL_20261122_0614.mp4");
    open_menu(&mut s, video, Point::new(10.0, 10.0));
    assert_eq!(
        actions(&s),
        [
            Play,
            Select,
            AddFavorite,
            IsFilm,
            Copy,
            ShowInFolder,
            OpenWith,
            MoveToTrash
        ],
        "a video plays"
    );
    let root = root_dir(&s, 0);
    open_folder(&mut s, root, Point::new(10.0, 10.0));
    assert_eq!(
        actions(&s),
        [Open, Rescan, FilmFolder, ShowInFolder, RemoveFolder]
    );
    let m = s.ctx.as_ref().unwrap();
    assert_eq!(
        m.breaks(),
        [false, true, true, true, true],
        "a hairline between groups"
    );
    let cat = s.library.catalog.clone().unwrap();
    let sub = cat.dirs.iter().position(|d| d.parent.is_some()).unwrap() as u32;
    open_folder(&mut s, sub, Point::new(10.0, 10.0));
    assert_eq!(
        actions(&s),
        [Open, FilmFolder, ShowInFolder],
        "a folder that is not a root"
    );
    open_menu(
        &mut s,
        Place::Sidebar(Route::Timeline),
        Point::new(10.0, 10.0),
    );
    assert_eq!(actions(&s), [AddFolder, CollapseSidebar]);
    open_menu(&mut s, Place::Sidebar(Route::Music), Point::new(10.0, 10.0));
    assert_eq!(actions(&s), [CollapseSidebar]);
    let m = s.ctx.as_ref().unwrap();
    assert_eq!(m.breaks(), [false], "one group: no hairline");
}

/// AC-CTX-1: an offline root's files dim the rows that need the file (it exists, it does not
/// apply now); Open stays (it shows the missing-file card).
#[test]
fn ac_ctx_1_an_offline_tile_dims_show_in_folder_and_open_with() {
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    with_library(&mut s);
    let cat = s.library.catalog.clone().unwrap();
    let offline = (0..cat.items.len() as u32)
        .find(|&i| s.library.offline(i))
        .expect("root 1 is offline");
    let place = Place::Tile {
        item: offline,
        id: cat.items[offline as usize].id,
        file: cat.items[offline as usize].file,
        from: library::From::Timeline,
    };
    open_menu(&mut s, place, Point::new(10.0, 10.0));
    assert!(!enabled(&s, Action::ShowInFolder) && !enabled(&s, Action::OpenWith));
    assert!(
        !enabled(&s, Action::Copy),
        "flow 7 §3.4: an offline tile dims Copy"
    );
    assert!(enabled(&s, Action::Open) || enabled(&s, Action::Play));
    // an offline root: Rescan and Show in folder dimmed, Remove still there
    let root = root_dir(&s, 1);
    open_folder(&mut s, root, Point::new(10.0, 10.0));
    assert!(!enabled(&s, Action::Rescan) && !enabled(&s, Action::ShowInFolder));
    assert!(enabled(&s, Action::RemoveFolder));
}

/// Owner 2026-12-12 (Copy): a tile's Copy row is the vocabulary's (Copy, Ctrl+C, the copy
/// icon, its own group); picking it closes the menu and changes nothing on screen (the file goes
/// to the clipboard on a worker); a clipboard that took nothing is said in words.
#[test]
fn owner_2026_12_12_a_tiles_copy_row_copies_its_file_off_the_ui_thread() {
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    with_library(&mut s);
    let v = ctx::vocab(Action::Copy, lucidra_app::i18n::s());
    assert_eq!(
        (v.label, v.icon, v.group),
        ("Copy", lucidra_kit::icon::Icon::Copy, ctx::Group::Copy)
    );
    assert!(v.key == Some("Ctrl+C") || v.key == Some("Cmd+C"));
    let photo = tile(&s, "IMG_2041.HEIC");
    open_menu(&mut s, photo, Point::new(10.0, 10.0));
    let at = actions(&s).iter().position(|a| *a == Action::Copy).unwrap();
    let route = s.route();
    let _ = s.update(Message::Ctx(ctx::Msg::Pick(at)));
    assert!(s.ctx.is_none(), "the menu closed");
    assert!(!s.viewer.shown && s.route() == route, "nothing opened");
    let _ = s.update(Message::Ctx(ctx::Msg::Copied(Err(
        lucidra_platform::clipboard::Failed,
    ))));
    assert_eq!(
        s.ctx_failed.map(|f| f.words(lucidra_app::i18n::s())),
        Some("Nothing could be copied to the clipboard.")
    );
    let _ = s.update(Message::Ctx(ctx::Msg::DismissFailure));
    let _ = s.update(Message::Ctx(ctx::Msg::Copied(Ok(
        lucidra_platform::clipboard::Copied::Files,
    ))));
    assert!(s.ctx_failed.is_none(), "a copy that worked says nothing");
}

/// AC-CTX-3: a right-click acts on that one item and changes no mode: nothing opens, the page
/// stays, and a second right-click replaces the menu (two menus never stack).
#[test]
fn ac_ctx_3_a_right_click_targets_the_item_and_changes_no_mode() {
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    with_library(&mut s);
    let photo = tile(&s, "IMG_2041.HEIC");
    open_menu(&mut s, photo.clone(), Point::new(10.0, 10.0));
    assert!(!s.viewer.shown && s.route() == Route::Timeline && s.modal == Modal::None);
    assert_eq!(s.ctx.as_ref().unwrap().place, photo);
    let other = tile(&s, "IMG_2042.HEIC");
    open_menu(&mut s, other.clone(), Point::new(20.0, 20.0));
    assert_eq!(
        s.ctx.as_ref().unwrap().place,
        other,
        "one menu: the new one"
    );
    // Open acts on the targeted item: the Viewer opens on it
    let _ = s.update(Message::Ctx(ctx::Msg::Pick(0)));
    assert!(s.ctx.is_none(), "a pick closes the menu at once");
    assert!(s.viewer.shown);
    let name = s.viewer.current().unwrap().file_name().unwrap().to_owned();
    assert_eq!(name, "IMG_2042.HEIC");
}

/// AC-CTX-3: "Remove folder from library…" asks first; Cancel removes nothing.
#[test]
fn ac_ctx_3_remove_folder_from_library_asks_first() {
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    with_library(&mut s);
    let _ = s.update(Message::Go(Route::Folders));
    let root = root_dir(&s, 0);
    open_folder(&mut s, root, Point::new(10.0, 10.0));
    let at = actions(&s)
        .iter()
        .position(|a| *a == Action::RemoveFolder)
        .unwrap();
    let _ = s.update(Message::Ctx(ctx::Msg::Pick(at)));
    let cat = s.library.catalog.clone().unwrap();
    let id = cat.roots[cat.dirs[root as usize].root as usize].id;
    assert_eq!(s.modal, Modal::RemoveFolder(id, None));
    let _ = s.update(Message::CloseModal);
    assert_eq!(s.modal, Modal::None);
    assert_eq!(
        s.library.catalog.as_ref().unwrap().roots.len(),
        3,
        "nothing removed"
    );
}

/// AC-CTX-5: the keyboard: the menu key opens at the focused place with its first row focused;
/// ↓ / ↑ wrap, Home / End, a letter selects, Esc closes it and nothing else.
#[test]
fn ac_ctx_5_keys_move_select_and_close() {
    use lucidra_kit::context_menu::Key;
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    with_library(&mut s);
    let root = root_dir(&s, 0);
    let key = |s: &mut State, k| {
        let _ = s.update(Message::Ctx(ctx::Msg::Key(k)));
    };
    let place = folder_of(&s, root);
    let _ = s.update(Message::Ctx(ctx::Msg::Open(
        place,
        Point::new(40.0, 200.0),
        true,
    )));
    let focus = |s: &State| s.ctx.as_ref().unwrap().focus;
    assert_eq!(focus(&s), Some(0), "opened by a key: the first row");
    key(&mut s, Key::Up);
    assert_eq!(focus(&s), Some(4), "wraps");
    key(&mut s, Key::Down);
    assert_eq!(focus(&s), Some(0));
    key(&mut s, Key::End);
    assert_eq!(focus(&s), Some(4));
    key(&mut s, Key::Home);
    key(&mut s, Key::Letter('s'));
    assert_eq!(focus(&s), Some(3), "S: Show in folder");
    key(&mut s, Key::Letter('x'));
    assert_eq!(focus(&s), Some(3), "\"sx\" matches nothing: the row stays");
    let _ = s.update(Message::Escape);
    assert!(s.ctx.is_none());
    assert_eq!(s.modal, Modal::None);
    assert_eq!(s.route(), Route::Timeline);
}

/// AC-CTX-6: opening reads nothing (the catalog's files are not on disk: no `stat` dims a row)
/// and fits a frame: the update and the window's whole view build, best of 50 (see below).
/// "Reads nothing" is deterministic: a `stat` would have dimmed Show in folder, and it is on.
#[test]
fn ac_ctx_6_opening_reads_nothing_and_fits_a_frame() {
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    with_library(&mut s);
    let photo = tile(&s, "IMG_2041.HEIC");
    let (item, _) = item_named(&s, "IMG_2041.HEIC");
    let path = s.library.catalog.as_ref().unwrap().path(item).unwrap();
    assert!(!path.exists(), "the mock catalog's files are not on disk");
    // warm the view once (fonts, the grid)
    drop(lucidra_app::view::view(&s));
    let mut times = Vec::new();
    for _ in 0..50 {
        let t = std::time::Instant::now();
        let _ = s.update(Message::Ctx(ctx::Msg::Open(
            photo.clone(),
            Point::new(400.0, 300.0),
            false,
        )));
        drop(lucidra_app::view::view(&s));
        times.push(t.elapsed());
        assert!(enabled(&s, Action::ShowInFolder), "no stat: the row is on");
        let _ = s.update(Message::Ctx(ctx::Msg::Close));
    }
    times.sort();
    let ms = |d: std::time::Duration| d.as_secs_f64() * 1e3;
    eprintln!(
        "PERF ctx_open_and_view_ms best={:.3} median={:.3} worst={:.3}",
        ms(times[0]),
        ms(times[times.len() / 2]),
        ms(times[times.len() - 1])
    );
    // Why the best run, not the median: the view measures text through iced's process-global
    // font-system lock (`iced_graphics::text::font_system`), and the other tests in this binary
    // shape and render text in parallel and hold it for hundreds of ms in a debug build. A run is
    // then either ~0.5 ms or a wait of 100-900 ms for the lock (bimodal, seen in
    // full-workspace runs), so a median or a mean measures the neighbours, not the menu. The best
    // of 50 runs is the menu's own cost (about 0.5 ms alone); 16 ms is the frame it must fit.
    // The strict number (release median 0.06 ms) is in docs/reviews/2026-12-07-context-menus-1.md.
    assert!(ms(times[0]) < 16.0, "{times:?}");
}

/// AC-CTX-1, AC-CTX-3: a queue row's menu (Play · Play next · ─ · Remove from queue) and the
/// floating player's (the transport · ─ · Go to Now playing); Remove acts on that row only, and
/// never on a file.
#[test]
fn ac_ctx_1_queue_row_and_floating_player_menus() {
    use Action::*;
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    with_library(&mut s);
    song(&mut s);
    open_menu(&mut s, Place::FloatPlayer, Point::new(10.0, 10.0));
    assert_eq!(actions(&s), [Pause, Previous, Next, GoToNowPlaying]);
    assert_eq!(
        s.ctx.as_ref().unwrap().breaks(),
        [false, false, false, true]
    );
    open_menu(&mut s, Place::QueueRow(0), Point::new(10.0, 10.0));
    assert_eq!(actions(&s), [Play, PlayNext, RemoveFromQueue]);
    let _ = s.update(Message::Ctx(ctx::Msg::Pick(2)));
    assert!(s.player.queue.is_empty(), "removed from the queue");
    open_menu(&mut s, Place::QueueRow(0), Point::new(10.0, 10.0));
    assert!(s.ctx.is_none(), "no row: no menu");
}

/// Review (nit): over an empty-state page the film's card keeps clear of the page's words (the
/// page keeps the widget's room below it).
#[test]
fn review_card_keeps_clear_of_an_empty_state() {
    check("fp-card-empty", |s| {
        s.library.show(mock_catalog(false));
        film_in_card(s);
        settle(s);
    });
}

/// Review (AC-FP-6): the pill's padding goes below the last row — the Timeline does not jump:
/// the scroll offset and every row's place stay where they were.
#[test]
fn review_ac_fp_6_no_scroll_jump() {
    let mut s = State::new(Settings::default());
    s.window_size = SIZE;
    with_library(&mut s);
    let width = 958.0;
    let _ = s.update(Message::Library(Msg::Scrolled(
        library::Which::Timeline,
        300.0,
        600.0,
        width,
    )));
    let before = s.library.scroll.get(&library::Which::Timeline).copied();
    let rows = |s: &State| {
        let g = s
            .library
            .layout(library::Which::Timeline, width, GridLayout::Justified);
        g.rows.iter().map(|r| r.y).collect::<Vec<f32>>()
    };
    let rows_before = rows(&s);
    song(&mut s);
    assert!(s.clearance() > 0.0);
    assert_eq!(
        s.library.scroll.get(&library::Which::Timeline).copied(),
        before
    );
    assert_eq!(rows(&s), rows_before);
}

/// Review (stale positions): a catalog reload renumbers items and folders; an open menu finds
/// its tile again by the item's id and its folder by its path, and acts on THAT one; a folder
/// that is gone closes the menu.
#[test]
fn review_ctx_menus_find_their_item_and_folder_again_after_a_reload() {
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    with_library(&mut s);
    // a tile whose position moved (the place says 0, its id is elsewhere)
    let (item, id) = item_named(&s, "IMG_2047.HEIC");
    assert_ne!(item, 0);
    let file = s.library.catalog.as_ref().unwrap().items[item as usize].file;
    let moved = Place::Tile {
        item: 0,
        id,
        file,
        from: library::From::Timeline,
    };
    let _ = s.update(Message::Ctx(ctx::Msg::Open(moved, Point::ORIGIN, false)));
    let m = s.ctx.as_ref().expect("found again by its id, not closed");
    assert_eq!(
        m.place,
        Place::Tile {
            item,
            id,
            file,
            from: library::From::Timeline
        }
    );
    let _ = s.update(Message::Ctx(ctx::Msg::Pick(0)));
    let name = s.viewer.current().unwrap().file_name().unwrap().to_owned();
    assert_eq!(name, "IMG_2047.HEIC", "Open acts on that tile");
    let _ = s.viewer.close();
    // a folder whose position moved
    let _ = s.update(Message::Go(Route::Folders));
    let cat = s.library.catalog.clone().unwrap();
    let wadi = cat
        .dirs
        .iter()
        .position(|d| d.name == "Wadi Rum trip")
        .unwrap() as u32;
    let path = cat.dir_path(wadi).unwrap();
    let other = (0..cat.dirs.len() as u32).find(|d| *d != wadi).unwrap();
    let moved = Place::Folder {
        dir: other,
        path: path.clone(),
    };
    let _ = s.update(Message::Ctx(ctx::Msg::Open(moved, Point::ORIGIN, false)));
    let m = s.ctx.as_ref().expect("found again by its path");
    assert_eq!(m.place, Place::Folder { dir: wadi, path });
    let _ = s.update(Message::Ctx(ctx::Msg::Pick(0)));
    assert_eq!(s.library.folder, Some(wadi), "Open shows THAT folder");
    // a folder that is gone
    let gone = Place::Folder {
        dir: wadi,
        path: "/nowhere/gone".into(),
    };
    let _ = s.update(Message::Ctx(ctx::Msg::Open(gone, Point::ORIGIN, false)));
    assert!(s.ctx.is_none());
}

/// Review: a launcher's result never touches a menu opened since; a failure is said in words
/// (English and Arabic) until dismissed.
#[test]
fn review_ctx_a_launch_result_leaves_a_later_menu_and_says_a_failure() {
    use lucidra_platform::reveal::Failure;
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    with_library(&mut s);
    let photo = tile(&s, "IMG_2041.HEIC");
    open_menu(&mut s, photo, Point::new(10.0, 10.0));
    let _ = s.update(Message::Ctx(ctx::Msg::Launched(true, Ok(()))));
    assert!(s.ctx.is_some(), "a late Ok leaves the open menu alone");
    let _ = s.update(Message::Ctx(ctx::Msg::Launched(true, Err(Failure::NoApp))));
    assert!(s.ctx.is_some(), "a late failure too");
    let failed = s.ctx_failed.expect("said");
    for lang in lucidra_app::i18n::LANGUAGES.iter() {
        for why in [Failure::NoLauncher, Failure::NoApp, Failure::Failed] {
            for open in [true, false] {
                let words = ctx::Failed {
                    open,
                    why,
                    copy: false,
                }
                .words(lang.strings);
                assert!(!words.is_empty() && !words.contains("{}"));
            }
        }
        let words = ctx::Failed::copy().words(lang.strings);
        assert!(!words.is_empty() && !words.contains("{}"));
    }
    assert_eq!(
        failed.words(lucidra_app::i18n::LANGUAGES[0].strings),
        "No app is set to open this kind of file."
    );
    let _ = s.update(Message::Ctx(ctx::Msg::DismissFailure));
    assert!(s.ctx_failed.is_none());
}

/// Review (nit): the confirm names the folder it removes; and the failure line, drawn.
#[test]
fn review_ctx_remove_confirm_names_the_folder() {
    check("ctx-remove-confirm", |s| {
        with_library(s);
        let _ = s.update(Message::Go(Route::Folders));
        let root = root_dir(s, 0);
        open_folder(s, root, Point::new(10.0, 10.0));
        let at = actions(s)
            .iter()
            .position(|a| *a == Action::RemoveFolder)
            .unwrap();
        let _ = s.update(Message::Ctx(ctx::Msg::Pick(at)));
        s.ctx_failed = Some(ctx::Failed {
            open: true,
            why: lucidra_platform::reveal::Failure::NoApp,
            copy: false,
        });
    });
}

// ---- bug: a grid stays blank after a tiny window grows again ----

/// The frame after the window was resized to `size`, on the Timeline or a folder; `tiny`: before
/// that, the grid reported the viewport `(y, h, w)` of a tiny window (iced's `on_scroll`).
fn grown_frame(
    dir: Direction,
    folders: bool,
    tiny: Option<(f32, f32, f32)>,
    size: Size,
) -> Vec<u8> {
    let theme = ThemeId::Sapphire;
    let mut s = state(theme, dir);
    with_library(&mut s);
    let which = if folders {
        let _ = s.update(Message::Go(Route::Folders));
        let cat = s.library.catalog.clone().unwrap();
        let wadi = cat
            .dirs
            .iter()
            .position(|d| d.name == "Wadi Rum trip")
            .unwrap() as u32;
        let _ = s.update(Message::Library(Msg::Select(wadi)));
        library::Which::Folder(wadi)
    } else {
        library::Which::Timeline
    };
    if let Some((y, h, w)) = tiny {
        let _ = s.update(Message::Library(Msg::Scrolled(which, y, h, w)));
    }
    let _ = s.update(Message::WindowResized(iced::window::Id::unique(), size));
    if tiny.is_some() {
        // (the thumbnails' side: the grid's viewport is the grown window's now)
        assert_eq!(s.library.scroll[&which].1, size.height);
    }
    let frame = testing::render_rgba(|| lucidra_app::view::view(&s), size, 1.0, theme, dir).2;
    lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
    frame
}

/// Bug (breaker, 6e63eaf): after the window shrank to ~300 × 200 and grew back to 1600 × 1000,
/// the Timeline and Folders grids drew no tiles. iced reports a scroll area's viewport only while
/// its content overflows it, so a grid that fits the grown window kept the viewport of the tiny
/// one (height ~0: no row in range; its thumbnails never asked). The grown grid must draw what a
/// grid that was never tiny draws at the same offset: a 0 × 0 and a 1-px viewport, a short
/// narrow one, a tiny window scrolled down; LTR and RTL; the Timeline and a folder.
#[test]
fn bug_grid_draws_its_tiles_again_after_a_tiny_window_grows() {
    let big = Size::new(1600.0, 1000.0);
    let tinies = [
        (0.0, 0.0, 0.0),
        (0.0, 1.0, 1.0),
        (0.0, 40.0, 120.0),
        (900.0, 1.0, 120.0),
    ];
    let mut failed = Vec::new();
    for dir in Direction::ALL {
        for folders in [false, true] {
            for tiny in tinies {
                // the same offset reported by a grid that was never tiny (the mock Timeline
                // overflows: its offset stays; the folder fits: it has none)
                let fresh = grown_frame(dir, folders, Some((tiny.0, 800.0, 1400.0)), big);
                let grown = grown_frame(dir, folders, Some(tiny), big);
                let off = (grown.chunks(4).zip(fresh.chunks(4)))
                    .filter(|(a, b)| a != b)
                    .count();
                if off > 0 {
                    failed.push(format!(
                        "{} {} after {tiny:?}: {off} pixels differ",
                        dir.id(),
                        if folders { "folders" } else { "timeline" }
                    ));
                }
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

// ---- the six soft animations (docs/specs/motion-rest.md): first and last frames ----

/// The `?` sheet opened at `t0` on the GPU path and drawn `ms` into its fade.
fn dialog_at(s: &mut State, ms: u64) {
    use lucidra_app::fades::Targets;
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    let t0 = std::time::Instant::now();
    let before = Targets::of(s);
    s.modal = Modal::Shortcuts;
    let now = Targets::of(s);
    s.fades.follow(before, now, None, t0);
    s.fades.tick(t0 + std::time::Duration::from_millis(ms));
}

/// AC-MR-1: the shortcut sheet's first frame (16 ms: nearly clear, dim and card still faint, the
/// card a touch smaller) and its last (300 ms: exactly the plain dialog), in both themes and
/// directions.
#[test]
fn ac_mr_1_dialog_first_and_last_frame() {
    lucidra_kit::motion::set_reduced(false);
    check("motion-dialog-first", |s| {
        with_library(s);
        dialog_at(s, 16);
        assert!(s.fades.moving(), "the first frame is mid-fade");
    });
    check("motion-dialog-last", |s| {
        with_library(s);
        dialog_at(s, 300);
        assert!(!s.fades.moving(), "the last frame has settled");
    });
}

/// AC-MR-7: with reduced motion the first frame is the last (the dialog is just there).
#[test]
fn ac_mr_7_reduced_motion_dialog_first_frame_is_the_last() {
    if !testing::goldens_comparable() {
        return;
    }
    lucidra_kit::motion::set_reduced(true);
    let draw = |ms| {
        let mut s = state(ThemeId::Sapphire, Direction::Ltr);
        with_library(&mut s);
        dialog_at(&mut s, ms);
        assert!(!s.fades.moving());
        testing::render_rgba(
            || lucidra_app::view::view(&s),
            SIZE,
            1.0,
            ThemeId::Sapphire,
            Direction::Ltr,
        )
        .2
    };
    let (first, last) = (draw(0), draw(300));
    lucidra_kit::motion::set_reduced(false);
    lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
    assert!(first == last, "reduced motion: the first frame is the last");
}

/// The first photos of the Timeline have no thumbnail until they arrive (made just now, written
/// to the cache) and are `ms` into their fade.
fn arriving(s: &mut State, ms: u64) {
    use lucidra_app::library::Inbox;
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    let mut probe = state(ThemeId::Sapphire, Direction::Ltr);
    with_library(&mut probe);
    let cat = probe.library.catalog.clone().unwrap();
    let first: Vec<_> = (probe.library.order.iter().take(7))
        .map(|&i| cat.items[i as usize].clone())
        .filter(|it| it.kind == Kind::Image)
        .collect();
    let skip = first.iter().map(|it| it.id).collect();
    with_library_without(s, &skip);
    for it in &first {
        let (w, h) = (320, (320.0 / it.aspect()).round() as u32);
        let pixels = mock::rgba(Scene::pick(3), w, h, 3);
        let px = lucidra_media::image::Rgba {
            width: w,
            height: h,
            pixels,
        };
        let _ = s.update(Message::Library(Msg::In(Inbox::Thumb(
            it.id,
            Some(std::sync::Arc::new(px)),
            true,
            900,
        ))));
    }
    let t0 = std::time::Instant::now();
    s.library.retime_fades(t0);
    s.library.tick(t0 + std::time::Duration::from_millis(ms));
}

/// AC-MR-6: thumbnails arriving on the Timeline: the first frame (16 ms: the plain tiles with the
/// pictures just coming up) and the last (170 ms: the pictures).
#[test]
fn ac_mr_6_thumbnail_first_and_last_frame() {
    lucidra_kit::motion::set_reduced(false);
    check("motion-thumb-first", |s| {
        arriving(s, 16);
        assert!(s.library.fading(), "the first frame is mid-fade");
    });
    check("motion-thumb-last", |s| {
        arriving(s, 170);
        assert!(!s.library.fading(), "the last frame has settled");
    });
}

/// Clicks a grid of points on the window `s` shows; the messages they send.
fn clicks(s: &State) -> Vec<String> {
    use iced::advanced::clipboard;
    use iced::{Event, Point, mouse};
    use iced_runtime::user_interface::{Cache, UserInterface};
    let mut r = lucidra_kit::testing::shot::renderer();
    let mut ui = UserInterface::build(lucidra_app::view::view(s), SIZE, Cache::default(), &mut r);
    let mut out: Vec<Message> = Vec::new();
    for y in (20..780).step_by(40) {
        for x in (20..1260).step_by(60) {
            let at = Point::new(x as f32, y as f32);
            for e in [
                Event::Mouse(mouse::Event::CursorMoved { position: at }),
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ] {
                let _ = ui.update(
                    &[e],
                    mouse::Cursor::Available(at),
                    &mut r,
                    &mut clipboard::Null,
                    &mut out,
                );
            }
        }
    }
    // (what a dialog sends: the page under a closed one is live again and answers its own)
    let dialog = [
        "ClearCache",
        "CacheSize",
        "PickFolder",
        "SettingsPage",
        "CloseModal",
        "RemoveFolder",
    ];
    (out.iter().map(|m| format!("{m:?}")))
        .filter(|m| dialog.iter().any(|d| m.contains(d)))
        .collect()
}

/// Break B1: Settings with its Remove confirm closed at once (Ctrl+K): the whole stack fades as
/// closed copies, and no click on any of it sends a message; the open dialog does answer clicks.
#[test]
fn review_a_closing_settings_stack_is_inert() {
    use lucidra_app::fades::Targets;
    let page = SettingsPage::Library;
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    with_library(&mut s);
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    let t0 = std::time::Instant::now();
    let go = |s: &mut State, m: Modal, ms: u64| {
        // (building a UI for the clicks switched the fades to the CPU path)
        lucidra_kit::fade::set_cpu(false);
        let before = Targets::of(s);
        s.modal = m;
        let now = Targets::of(s);
        s.fades
            .follow(before, now, None, t0 + std::time::Duration::from_millis(ms));
    };
    go(&mut s, Modal::Settings(page), 0);
    s.fades.tick(t0 + std::time::Duration::from_millis(200));
    assert!(!clicks(&s).is_empty(), "an open Settings answers clicks");
    go(&mut s, Modal::RemoveFolder(1, Some(page)), 300);
    s.fades.tick(t0 + std::time::Duration::from_millis(500));
    go(&mut s, Modal::None, 600);
    s.fades.tick(t0 + std::time::Duration::from_millis(660));
    assert!(s.fades.moving(), "both still fading");
    lucidra_kit::fade::set_cpu(false);
    let sent = clicks(&s);
    assert!(sent.is_empty(), "the closing stack took clicks: {sent:?}");
}

/// Runs `act` on the shown library (the clock at `t`), then draws the window `ms` into the motion
/// it started.
fn mid(s: &mut State, ms: u64, act: impl FnOnce(&mut State)) {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    with_library(s);
    s.window_size = SIZE;
    let _ = s.update(Message::Tick(
        std::time::Instant::now() + std::time::Duration::from_secs(3),
    ));
    act(s);
    let t = s.now;
    s.now = t + std::time::Duration::from_millis(ms);
    assert!(s.animating(), "mid-motion");
}

/// AC-ML-8: mid-motion goldens of the screens whose look moves: a page switch (the new page
/// sliding in over the old), the sidebar collapsing with the grid's tiles gliding to their new
/// places, and the filter chips' thumb between two chips. Their settled frames are the plain
/// screens' goldens (checked above).
#[test]
fn ac_ml_8_mid_motion_page_sidebar_and_chip_thumb() {
    check("motion-page-mid", |s| {
        mid(s, 50, |s| {
            let _ = s.update(Message::Go(Route::Folders));
        })
    });
    check("motion-sidebar-mid", |s| {
        mid(s, 90, |s| {
            let _ = s.update(Message::ToggleSidebar);
            assert!(s.reflow.is_some(), "the grid reflows");
        })
    });
    check("motion-chip-mid", |s| {
        mid(s, 80, |s| {
            let _ = s.update(Message::Library(Msg::Filter(library::Filter::Videos)));
        })
    });
}

/// A film that gave no frame is not asked again in the same session, even after the thumbnail
/// LRU dropped its placeholder entry.
#[test]
fn review_a_failed_thumbnail_is_not_retried_after_the_lru_forgets_it() {
    let mut s = State::new(Settings::default());
    with_library(&mut s);
    let film = s
        .library
        .catalog
        .as_ref()
        .unwrap()
        .items
        .iter()
        .find(|it| it.kind == Kind::Video)
        .unwrap()
        .id;
    let _ = s.update(Message::Library(Msg::In(library::Inbox::Thumb(
        film, None, true, 0,
    ))));
    assert!(s.library.failed(&film));
    // the LRU drops it under pressure
    for n in 0..400u32 {
        let mut id = [9u8; 32];
        id[..4].copy_from_slice(&n.to_le_bytes());
        s.library.thumbs.insert(
            id,
            Thumb::Picture {
                handle: lucidra_kit::upload::handle(1, 1, vec![0, 0, 0, 255]),
                w: 1,
                h: 1,
                final_: true,
                tier: 320,
            },
            library::THUMB_BUDGET / 8,
        );
    }
    assert!(s.library.thumbs.peek(&film).is_none(), "the LRU dropped it");
    assert!(
        s.library.failed(&film),
        "but the session remembers the failure"
    );
}

/// A server is connected: the last of the mock's folders is its.
fn with_a_server(s: &mut State, kind: lucidra_core::settings_servers::ServerKind) {
    use lucidra_core::remote;
    use lucidra_core::settings_servers::{Server, ServerKind};
    let music = kind == ServerKind::Music;
    let mut cat = (**s.library.catalog.as_ref().unwrap()).clone();
    let path = match music {
        true => remote::music_root(&[1; 16]),
        false => remote::root(&[1; 16]),
    };
    if music {
        let mut root = cat.roots[0].clone();
        (root.id, root.path) = (99, path);
        cat.roots.push(root);
        let mut dir = cat.dirs[0].clone();
        dir.root = cat.roots.len() as u32 - 1;
        let at = cat.dirs.len() as u32;
        cat.dirs.push(dir);
        cat.root_dirs.push(at);
        cat.items.iter_mut().step_by(3).for_each(|it| it.dir = at);
    } else {
        cat.roots[2].path = path;
    }
    s.settings.servers = vec![Server {
        kind,
        address: "https://photos.example.com".into(),
        source: "01".repeat(16),
        version: "navidrome 0.66.0".into(),
        started: true,
        shown: true,
        ..Server::default()
    }];
    s.servers.set([1; 16], lucidra_app::servers::Doing::Nothing);
    s.library.show(cat);
    s.library.today = today();
}

fn origin_list(s: &mut State, shelf: lucidra_app::origin::Shelf) {
    s.window_size = SIZE;
    let x = match shelf {
        lucidra_app::origin::Shelf::Media => 566.0,
        lucidra_app::origin::Shelf::Music => 312.0,
    };
    let x = if s.rtl() { SIZE.width - x - 114.0 } else { x };
    let at = iced::Rectangle::new(Point::new(x, 142.0), Size::new(114.0, 32.0));
    let _ = s.update(Message::OriginMenuAt(shelf, Some(at)));
}

/// AC-SF-1, AC-SF-2: boards 1 and 3: the button on the Timeline and on Music, its list open.
#[test]
fn ac_sf_1_the_filter_on_its_pages() {
    use lucidra_app::origin::Shelf;
    use lucidra_core::settings_servers::ServerKind;
    check("origin-timeline", |s| {
        with_library(s);
        with_a_server(s, ServerKind::Immich);
        origin_list(s, Shelf::Media);
    });
    check("origin-music", |s| {
        songs_with_covers(s);
        with_a_server(s, ServerKind::Music);
        let _ = s.update(Message::Go(Route::Music));
        origin_list(s, Shelf::Music);
    });
}

/// AC-SF-3, AC-SF-5: board 2: only what is on Immich; a page it leaves with nothing.
#[test]
fn ac_sf_3_only_immich() {
    use lucidra_app::origin::{Origin, Shelf};
    use lucidra_core::settings_servers::ServerKind;
    for (name, route) in [
        ("origin-immich", Route::Timeline),
        ("origin-nothing", Route::Favorites),
    ] {
        check(name, |s| {
            with_library(s);
            with_a_server(s, ServerKind::Immich);
            let _ = s.update(Message::Go(route));
            let from = Msg::Origin(Shelf::Media, Origin::Server([1; 16]));
            let _ = s.update(Message::Library(from));
            settle(s);
        });
    }
}

/// AC-LK-1, AC-LK-2, AC-LK-7: the links at the top of the Videos page, one row; and alone.
#[test]
fn ac_lk_1_links_on_the_videos_page() {
    use lucidra_core::settings_links::Opened;
    let links = |s: &mut State| {
        let day = today();
        let link = |address: &str, title: &str, secs, ago, kept| Opened {
            address: address.into(),
            title: title.into(),
            secs,
            day: day - ago,
            kept,
        };
        s.settings.video.links = vec![
            link(
                "https://www.youtube.com/watch?v=1",
                "Waves at sunrise, 4K",
                724,
                0,
                true,
            ),
            link(
                "https://www.youtube.com/watch?v=2",
                "A walk through the old town, from the sea to the hill",
                2300,
                1,
                false,
            ),
            link(
                "https://radio.example.com/live.mp3",
                "Coast Radio",
                0,
                1,
                true,
            ),
            link(
                "https://example.com/cam.m3u8",
                "Harbour camera",
                0,
                5,
                false,
            ),
            link("https://example.com/five.mp4", "Five", 61, 9, false),
        ];
        for (i, l) in s
            .settings
            .video
            .links
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != 2)
        {
            if let Thumb::Picture { handle, .. } = thumb(i as u64, 1.78) {
                s.links.pictures.insert(l.address.clone(), handle);
            }
        }
        let _ = s.update(Message::Go(Route::Videos));
        settle(s);
    };
    check("videos-links", |s| {
        with_library(s);
        links(s);
    });
    check("videos-links-alone", |s| {
        s.library.show(music_catalog());
        s.library.today = today();
        links(s);
    });
}

/// AC-DI-15: the discs in the drives at the top of the Videos page; and alone.
#[test]
fn ac_di_15_discs_on_the_videos_page() {
    use lucidra_app::app::drive::DriveMsg;
    use lucidra_player::disc::{Disc, Kind, Title};
    let discs = |s: &mut State, n: usize| {
        let title = |number, secs| Title { number, secs };
        let disc = |kind, name: &str, titles| Disc {
            kind,
            name: name.into(),
            titles,
            locked: false,
            root: "/media/amer/disc".into(),
        };
        let road = vec![title(1, 6482.0), title(2, 760.0), title(3, 130.0)];
        let mut all = vec![
            disc(Kind::Dvd, "The Coast Road", road),
            disc(Kind::BluRay, "", vec![title(800, 9120.0)]),
        ];
        all.truncate(n);
        let _ = s.update(Message::Go(Route::Videos));
        let _ = s.update(Message::Drive(DriveMsg::Found(all)));
        settle(s);
    };
    check("videos-disc", |s| {
        with_library(s);
        discs(s, 1);
    });
    check("videos-disc-alone", |s| {
        s.library.show(music_catalog());
        s.library.today = today();
        discs(s, 2);
    });
}

/// Films, a series and their posters, as a scan of these files gives them.
fn with_films(s: &mut State) {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("nyra-app-films-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (mut w, _) = db::open(&d, db::BUSY).unwrap();
        let root = w.add_root(Path::new("/v")).unwrap().unwrap().id;
        let mut rows = Vec::new();
        let mut add = |rel: String, kind, aspect, min: u64| {
            let n = rows.len();
            rows.push(put(
                root,
                &rel,
                kind,
                aspect,
                today() * 86_400 - n as i64,
                min * 60_000,
                n,
            ));
        };
        for (name, min) in [
            ("The Long Coast (2024)", 112),
            ("Blue Harbour (2022)", 124),
            ("City After Rain (2025)", 98),
            ("Pine Hill (2021)", 105),
            ("The House on the Sand by the Sea (2023)", 89),
        ] {
            add(format!("{name}/{name}.mkv"), Kind::Video, 1.78, min);
            if !name.starts_with("Pine") {
                add(format!("{name}/poster.jpg"), Kind::Image, 0.67, 0);
            }
        }
        add("Night Shift/poster.jpg".into(), Kind::Image, 0.67, 0);
        for (season, n) in [(1, 6), (2, 8)] {
            for e in 1..=n {
                let name = if e == 2 { " - The Door" } else { "" };
                add(
                    format!("Night Shift/Season {season}/Night Shift S0{season}E0{e}{name}.mkv"),
                    Kind::Video,
                    1.78,
                    42,
                );
            }
        }
        w.apply(&rows).unwrap();
        w.sweep(root, &Default::default()).unwrap();
        d
    });
    let mut cat = catalog::load(&db::open_reader(dir).unwrap()).unwrap();
    for f in cat
        .films
        .iter_mut()
        .filter(|f| f.episode.is_some_and(|e| e < (1, 4)))
    {
        f.seen = true;
    }
    s.library.show(cat);
    s.library.today = today();
    let cat = s.library.catalog.clone().unwrap();
    for (n, it) in cat.items.iter().enumerate() {
        let frame =
            it.name.to_string_lossy().contains("E03") || it.name.to_string_lossy().contains("Pine");
        let t = if frame {
            Thumb::None
        } else {
            thumb(n as u64, it.aspect())
        };
        s.library.thumbs.insert(it.id, t, 1000);
    }
    let at = |path: &str, min: f64| lucidra_core::settings::Resume {
        path: format!("/v/{path}"),
        at: min * 60.0,
    };
    s.settings.video.resume = vec![
        at("The Long Coast (2024)/The Long Coast (2024).mkv", 64.0),
        at("Night Shift/Season 1/Night Shift S01E04.mkv", 21.0),
        at("Blue Harbour (2022)/Blue Harbour (2022).mkv", 34.0),
    ];
    let _ = s.update(Message::Go(Route::Films));
}

/// AC-FM-3, AC-FM-4, AC-FM-5: the Films page, a series, and a library without films.
#[test]
fn ac_fm_4_the_films_page() {
    use lucidra_app::library::films_page::FilmMsg;
    check("films", |s| {
        with_films(s);
        settle(s);
    });
    check("films-series", |s| {
        with_films(s);
        let _ = s.update(Message::Library(Msg::Films(FilmMsg::Open(
            "Night Shift".into(),
        ))));
        settle(s);
    });
    check("films-none", |s| {
        with_library(s);
        let _ = s.update(Message::Go(Route::Films));
        settle(s);
    });
}

/// AC-FM-2: the menu of a video, and of a folder.
#[test]
fn ac_fm_2_the_menus() {
    check("films-menu-video", |s| {
        with_library(s);
        let _ = s.update(Message::Go(Route::Videos));
        settle(s);
        let item = s.library.videos.order[0];
        let it = &s.library.catalog.as_ref().unwrap().items[item as usize];
        let place = Place::Tile {
            item,
            id: it.id,
            file: it.file,
            from: library::From::Timeline,
        };
        open_menu(s, place, Point::new(520.0, 260.0));
    });
    check("films-menu-folder", |s| {
        with_library(s);
        let _ = s.update(Message::Go(Route::Folders));
        settle(s);
        let cat = s.library.catalog.clone().unwrap();
        let place = Place::folder(&cat, cat.root_dirs[0]).unwrap();
        open_menu(s, place, Point::new(430.0, 200.0));
    });
}

/// Stress test 2026-12-25: in a narrow window the folder's name and its details stand under each other (they stood on
/// each other).
#[test]
fn a_narrow_window_keeps_the_folders_words_apart() {
    let narrow = Size::new(720.0, 600.0);
    check_at("folders-narrow", narrow, |s| {
        s.window_size = narrow;
        with_library(s);
        let _ = s.update(Message::Go(Route::Folders));
        settle(s);
    });
}

/// AC-SF-1, AC-LK-1, AC-FM-5: the new pages in a narrow window: every word whole or cut with "…", nothing on another.
#[test]
fn ac_fm_5_the_new_pages_in_a_narrow_window() {
    use lucidra_app::library::films_page::FilmMsg;
    let narrow = Size::new(720.0, 600.0);
    let open = |s: &mut State| {
        s.window_size = narrow;
        with_films(s);
    };
    check_at("films-narrow", narrow, |s| {
        open(s);
        settle(s);
    });
    check_at("films-series-narrow", narrow, |s| {
        open(s);
        let _ = s.update(Message::Library(Msg::Films(FilmMsg::Open(
            "Night Shift".into(),
        ))));
        settle(s);
    });
    check_at("origin-narrow", narrow, |s| {
        s.window_size = narrow;
        with_library(s);
        with_a_server(s, lucidra_core::settings_servers::ServerKind::Immich);
        settle(s);
    });
}
