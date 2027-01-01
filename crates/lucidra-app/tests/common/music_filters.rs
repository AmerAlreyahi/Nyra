// SPDX-License-Identifier: GPL-3.0-or-later
//! The Music filters' fixture and helpers, shared by `music_filters.rs` and
//! `music_filters_glass_gpu.rs` (the GPU test has a process of its own: the glass switches are
//! the process's).
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use lucidra_app::app::{Message, State};
use lucidra_app::library::Msg;
use lucidra_app::music_filter::{self, run};
use lucidra_app::route::Route;
use lucidra_core::settings::Settings;
use lucidra_kit::testing::{self, Direction, ThemeId};
use lucidra_library::catalog::{Catalog, Dir, Item, Playlist, Song};
use lucidra_library::db::Root;
use lucidra_library::kind::Kind;

use super::goldens::{self, SIZE};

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

pub fn catalog() -> Catalog {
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
            modified: 1000,
            duration_ms: 180_000 + 7_000 * i as u32,
            favorite: false,
            file: 0,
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

/// The same library with a music server's playlists (their chip is there then).
#[allow(dead_code)] // (each test program has its own copy of this file)
pub fn with_playlists(s: &mut State) {
    let list = |name: &str, songs: &[u32]| Playlist {
        name: name.into(),
        songs: songs.to_vec(),
    };
    let mut cat = catalog();
    cat.playlists = vec![list("Rainy drive", &[8, 3, 0, 11]), list("هدوء", &[7, 2])];
    s.library.show(cat);
}

/// The Music page over `catalog()` with every cover made (a plain tile), after a frame.
pub fn state() -> State {
    super::gpu();
    let mut s = State::new(Settings::default());
    s.window_size = SIZE;
    s.library.show(catalog());
    s.library.today = goldens::TODAY;
    let _ = s.update(Message::Go(Route::Music));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    s
}

pub fn send(s: &mut State, m: music_filter::Msg) {
    let _ = s.update(Message::Library(Msg::Music(m)));
}

/// Delivers what the worker answers to the last question.
pub fn answer(s: &mut State) {
    let cat = s.library.catalog.clone().unwrap();
    let want = match music_filter::parse_draft(&s.library.music.draft) {
        music_filter::Typed::Token(f, _) => Some(f),
        _ => s.library.music.open,
    };
    let a = Arc::new(run(&s.library.music.filter, &cat, want));
    let n = s.library.music.asked();
    send(s, music_filter::Msg::Done(n, Some(a)));
}

pub fn ask(s: &mut State, m: music_filter::Msg) {
    send(s, m);
    answer(s);
}

pub fn typed(s: &mut State, text: &str) {
    ask(s, music_filter::Msg::Draft(text.into()));
}

/// Draws once so the chips and the box know where they are (the panels hang from them).
pub fn warm(s: &State) {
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
