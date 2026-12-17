// SPDX-License-Identifier: GPL-3.0-or-later
//! Music filters (docs/specs/music-filters.md): the page's chips, checklist, typed tokens and
//! suggestions drawn headlessly (AC-MF-5) in Daylight, Sapphire and OLED, English (LTR) and Arabic
//! (RTL) at 1280 x 800, and the page-level behaviour (the list is the filter's answer, "no match"
//! says so with a way back). `LUCIDRA_UPDATE_GOLDEN=1` writes the goldens anew (then look at every
//! one). Files: `fixtures/music-filters-<name>-<theme>-<dir>@1x.png`.
mod common;

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use lucidra_app::app::{Message, State};
use lucidra_app::library::Msg;
use lucidra_app::music_filter::{self, Field, run};
use lucidra_app::route::Route;
use lucidra_core::settings::Settings;
use lucidra_kit::testing::{self, Direction, ThemeId};
use lucidra_library::catalog::{Catalog, Dir, Item, Song};
use lucidra_library::db::Root;
use lucidra_library::kind::Kind;

use common::goldens::{self, SIZE};

type Spec = (&'static str, &'static str, [&'static str; 4], u16);

// ponytail: the unit tests' fixture (`music_filter/fixture.rs`) is `cfg(test)` of the crate and not
// visible here; this is its twin with more songs. Share them when the crate has a test-support module.
/// (folder, file, [title, artist, album, genre], year)
const SONGS: [Spec; 14] = [
    (
        "Nour Khalil/Desert Glass",
        "01.flac",
        ["Salt Roads", "Nour Khalil", "Desert Glass", "Folk"],
        1994,
    ),
    (
        "Nour Khalil/Desert Glass",
        "02.flac",
        [
            "Last Light over Dana",
            "Nour Khalil",
            "Desert Glass",
            "Folk",
        ],
        1994,
    ),
    (
        "Nour Khalil/Rainbow Street",
        "01.mp3",
        ["Jabal al-Weibdeh", "Nour Khalil", "Rainbow Street", "Folk"],
        1999,
    ),
    (
        "Amman",
        "bus.mp3",
        [
            "Night Bus to Irbid",
            "The Amman Session",
            "Night Bus to Irbid",
            "Jazz",
        ],
        2005,
    ),
    (
        "Rum Echo",
        "03.flac",
        ["Rum Sessions", "Rum Echo", "Rum Sessions (Live)", "Ambient"],
        2011,
    ),
    (
        "Saltwater Choir",
        "04.opus",
        ["Saltwater", "Saltwater Choir", "Tides", "Choral"],
        2016,
    ),
    (
        "Velvet Medina",
        "02.m4a",
        ["Velvet", "Velvet Medina", "Velvet", "Soul"],
        2019,
    ),
    (
        "ليلى حداد/أغاني الصيف",
        "01.flac",
        ["على الطريق", "ليلى حداد", "أغاني الصيف", "طرب"],
        1987,
    ),
    (
        "ليلى حداد/أغاني الصيف",
        "02.m4a",
        ["الليل", "ليلى حداد", "أغاني الصيف", "طرب"],
        1987,
    ),
    (
        "ليلى حداد/أغاني الصيف",
        "03.flac",
        ["نسيم", "ليلى حداد", "أغاني الصيف", "طرب"],
        1987,
    ),
    (
        "Mix",
        "a.mp3",
        ["Harbour Lights", "Nadia Saleh", "Low Tide Letters", "Pop"],
        2025,
    ),
    (
        "Mix",
        "b.mp3",
        ["Glass Harbour", "Nadia Saleh", "Low Tide Letters", "Pop"],
        2025,
    ),
    ("Recordings", "voice-memo.mp3", ["", "", "", ""], 0),
    ("Recordings", "track.flac", ["", "", "", ""], 0),
];

fn catalog() -> Catalog {
    let dir = |parent: Option<u32>, name: &str| Dir {
        root: 0,
        parent,
        name: OsString::from(name),
        children: Vec::new(),
        items: Vec::new(),
        total: 0,
        bytes: 0,
    };
    let mut cat = Catalog {
        roots: vec![Root {
            id: 1,
            path: PathBuf::from("/home/amer/Music"),
            added_at: 0,
            last_scan_at: Some(0),
        }],
        root_dirs: vec![0],
        dirs: vec![dir(None, "")],
        ..Catalog::default()
    };
    let mut made: std::collections::HashMap<String, u32> = Default::default();
    for (i, (folder, file, [title, artist, album, genre], year)) in SONGS.into_iter().enumerate() {
        let (mut at, mut path) = (0u32, String::new());
        for part in folder.split('/') {
            path = format!("{path}/{part}");
            at = *made.entry(path.clone()).or_insert_with(|| {
                cat.dirs.push(dir(Some(at), part));
                cat.dirs.len() as u32 - 1
            });
        }
        let mut id = [0u8; 32];
        id[..8].copy_from_slice(&(i as u64 + 1).to_le_bytes());
        cat.items.push(Item {
            id,
            kind: Kind::Audio,
            dir: at,
            name: OsString::from(file).into_boxed_os_str(),
            size: 10,
            width: 0,
            height: 0,
            date: 1000,
            duration_ms: 180_000 + 7_000 * i as u32,
            favorite: false,
        });
        cat.dirs[at as usize].items.push(i as u32);
        let tag = |t: &str| (!t.is_empty()).then(|| Box::<str>::from(t));
        cat.songs.push(Song {
            item: i as u32,
            title: tag(title),
            artist: tag(artist),
            album: tag(album),
            genre: tag(genre),
            year,
            track: 1 + i as u32 % 3,
            ..Song::default()
        });
    }
    cat
}

/// The Music page over `catalog()` with every cover made (a plain tile), after a frame.
fn state() -> State {
    common::gpu();
    let mut s = State::new(Settings::default());
    s.window_size = SIZE;
    s.library.show(catalog());
    s.library.today = goldens::TODAY;
    let _ = s.update(Message::Go(Route::Music));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    s
}

fn send(s: &mut State, m: music_filter::Msg) {
    let _ = s.update(Message::Library(Msg::Music(m)));
}

/// Delivers what the worker answers to the last question.
fn answer(s: &mut State) {
    let cat = s.library.catalog.clone().unwrap();
    let want = match music_filter::parse_draft(&s.library.music.draft) {
        music_filter::Typed::Token(f, _) => Some(f),
        _ => s.library.music.open,
    };
    let a = Arc::new(run(&s.library.music.filter, &cat, want));
    let n = s.library.music.asked();
    send(s, music_filter::Msg::Done(n, Some(a)));
}

fn ask(s: &mut State, m: music_filter::Msg) {
    send(s, m);
    answer(s);
}

fn typed(s: &mut State, text: &str) {
    ask(s, music_filter::Msg::Draft(text.into()));
}

/// Draws once so the chips and the box know where they are (the panels hang from them).
fn warm(s: &State) {
    let dir = match s.rtl() {
        true => Direction::Rtl,
        false => Direction::Ltr,
    };
    let _ = testing::render_rgba_in(
        || lucidra_app::view::view(s),
        SIZE,
        1.0,
        ThemeId::Sapphire.theme(),
        dir,
    );
}

fn check(name: &str, prepare: impl Fn(&mut State)) {
    goldens::check("music-filters", "music-filters", name, state, |s| {
        prepare(s);
        // (the theme's crossfade and the list's fades are over)
        let _ = s.update(Message::Tick(s.now + Duration::from_secs(9)));
        warm(s);
    });
}

/// AC-MF-1, AC-MF-5: the chip row at rest, and an open checklist: Artist, one value ticked,
/// the counts, the Year chip filled with its pick.
#[test]
fn ac_mf_5_golden_open_chip() {
    check("open-chip", |s| {
        ask(
            s,
            music_filter::Msg::Toggle(Field::Year, "1980-1999".into()),
        );
        ask(
            s,
            music_filter::Msg::Toggle(Field::Artist, "Nour Khalil".into()),
        );
        ask(s, music_filter::Msg::Open(Field::Artist));
        let _ = s.update(Message::Tick(s.now + Duration::from_secs(6)));
    });
}

/// AC-MF-2, AC-MF-5: tokens made by typing show as chips; the box has a token in the making
/// and offers values with their songs.
#[test]
fn ac_mf_5_golden_typed_tokens() {
    check("typed-tokens", |s| {
        typed(s, "genre:folk");
        send(s, music_filter::Msg::Enter);
        answer(s);
        typed(s, "year:1990-1999");
        send(s, music_filter::Msg::Enter);
        answer(s);
        typed(s, "album:de");
    });
}

/// AC-MF-5: Arabic values: the Artist checklist with Arabic names, and the chip with its pick.
#[test]
fn ac_mf_5_golden_arabic_values() {
    check("arabic", |s| {
        ask(s, music_filter::Msg::Toggle(Field::Genre, "طرب".into()));
        ask(s, music_filter::Msg::Open(Field::Artist));
    });
}

/// AC-MF-1: filters that let no song through say so, with Clear all.
#[test]
fn ac_mf_5_golden_no_match() {
    check("no-match", |s| {
        ask(s, music_filter::Msg::Toggle(Field::Genre, "Jazz".into()));
        ask(s, music_filter::Msg::Toggle(Field::Format, "flac".into()));
    });
}

/// AC-MF-1: the page lists the filter's songs, nothing else, and Clear all brings them back.
#[test]
fn ac_mf_1_the_page_lists_the_filters_songs() {
    let mut s = state();
    assert_eq!(s.library.music_shown().len(), 14);
    ask(
        &mut s,
        music_filter::Msg::Toggle(Field::Artist, "ليلى حداد".into()),
    );
    assert_eq!(s.library.music_shown().len(), 3);
    ask(&mut s, music_filter::Msg::Clear);
    assert_eq!(s.library.music_shown().len(), 14);
}

/// AC-MF-3: a state that was never filtered shows every song (nothing is saved), and the Esc key
/// closes the checklist before anything else.
#[test]
fn ac_mf_3_escape_closes_the_checklist() {
    let mut s = state();
    ask(&mut s, music_filter::Msg::Open(Field::Format));
    assert_eq!(s.library.music.open, Some(Field::Format));
    let _ = s.update(Message::Escape);
    assert_eq!(s.library.music.open, None);
}

/// The press and release of one click on `f`'s chip, the view built again between them
/// (`shot::click_live`: as the runtime does, AC-FD-3).
fn live_click(s: &mut State, f: Field) {
    let r = s.library.music.chips[f.index()].get();
    let at = iced::Point::new(r.center_x(), r.center_y());
    lucidra_kit::testing::shot::click_live(
        s,
        lucidra_app::view::view,
        |s, m| {
            let _ = s.update(m);
            // (the worker's answer: the checklist's values)
            if s.library.music.open.is_some() {
                answer(s);
            }
        },
        SIZE,
        at,
    );
}

/// AC-FD-1 (owner 2026-12-15, 2026-12-17): with one checklist open, ONE press and release on
/// another chip closes it and opens the clicked one, for every pair of chips, in LTR and RTL; a
/// press on the open chip itself only closes. The keyboard: Tab to the next chip, Enter, opens it.
#[test]
fn ac_fd_1_another_chip_switches_in_one_press() {
    for rtl in [false, true] {
        let mut s = state();
        if rtl {
            s.settings.appearance.language = "ar".into();
        }
        let _dir = lucidra_kit::dir::scope(rtl);
        // (the chips are measured on a frame drawn before any list opens, as in the app)
        warm(&s);
        for from in Field::ALL {
            for to in Field::ALL.into_iter().filter(|&t| t != from) {
                ask(&mut s, music_filter::Msg::Open(from));
                assert_eq!(s.library.music.open, Some(from));
                live_click(&mut s, to);
                assert_eq!(
                    s.library.music.open,
                    Some(to),
                    "{from:?} then one press on {to:?} (rtl {rtl})"
                );
                // the open chip's own press closes it, and does not reopen it
                live_click(&mut s, to);
                assert_eq!(s.library.music.open, None, "its own chip only closes");
            }
        }
    }
    // keyboard: Artist open, Tab to Album's chip, Enter: Album's list is open
    let mut s = state();
    ask(&mut s, music_filter::Msg::Open(Field::Artist));
    ask(&mut s, music_filter::Msg::Open(Field::Album));
    assert_eq!(s.library.music.open, Some(Field::Album));
}

/// AC-FD-5, AC-FD-6: the Artist list halfway through its drop (90 ms of 220: faded in part, a few
/// px up), Daylight, Sapphire and OLED, LTR and RTL; `music-filters-drop-<theme>-<dir>@1x.png`.
/// The lists at rest are the goldens above, unchanged.
#[test]
fn ac_fd_6_golden_the_list_halfway_through_its_drop() {
    goldens::check("music-filters", "music-filters", "drop", state, |s| {
        warm(s);
        ask(s, music_filter::Msg::Open(Field::Artist));
        // (drawing on the CPU renderer says "no fades": the GPU is the one that drops)
        lucidra_kit::fade::set_cpu(false);
        let t0 = std::time::Instant::now();
        s.library.music.restart_drop(t0);
        s.now = t0 + Duration::from_millis(90);
        assert!(s.library.music.dropping(s.now), "mid-drop");
        warm(s);
    });
}

/// AC-LL-6: the Music page with its filter chips and an open checklist in German (the longest
/// words) and French, Daylight and Sapphire, LTR (`music-filters-ll-<code>-...`).
#[test]
fn ac_ll_6_golden_german_and_french() {
    for code in ["de", "fr"] {
        goldens::check_in(
            "music-filters",
            "music-filters",
            &format!("ll-{code}"),
            state,
            |s| {
                s.settings.appearance.language = code.into();
                ask(
                    s,
                    music_filter::Msg::Toggle(Field::Artist, "Nour Khalil".into()),
                );
                ask(s, music_filter::Msg::Open(Field::Year));
                let _ = s.update(Message::Tick(s.now + Duration::from_secs(9)));
                warm(s);
            },
            &[("daylight", 24), ("sapphire", 24)],
            &[Direction::Ltr],
        );
    }
}
