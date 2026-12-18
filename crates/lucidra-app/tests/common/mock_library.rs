// SPDX-License-Identifier: GPL-3.0-or-later
//! A mock library page for the GPU tests (the Timeline full of thumbnails), shared by the glass
//! menu test and the theme crossfade measurements.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use iced::Size;
use lucidra_app::app::State;
use lucidra_app::library::Thumb;
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::testing::ThemeId;
use lucidra_kit::testing::mock::{self, Scene};
use lucidra_library::db::{self, Facts, Row};
use lucidra_library::{Catalog, Kind, catalog};
use lucidra_media::image::probe::days_from_civil;

pub const SIZE: Size = Size::new(1280.0, 800.0);

pub fn today() -> i64 {
    days_from_civil(2025, 12, 6)
}

/// One photo of the mock library (as `tests/library.rs`'s, fewer kinds).
fn put(root: i64, rel: &str, aspect: f32, taken: i64, n: usize) -> Row {
    let (w, h) = match aspect >= 1.0 {
        true => (4000, (4000.0 / aspect) as u32),
        false => ((4000.0 * aspect) as u32, 4000),
    };
    let mut id = [0u8; 32];
    id[..8].copy_from_slice(&(n as u64 + 1).to_le_bytes());
    Row::Put {
        root,
        rel: rel.into(),
        mtime: taken * 1000,
        facts: Box::new(Facts {
            id,
            kind: Kind::Image,
            ext: "jpg".into(),
            size: 3_100_000 + n as u64 * 7919,
            width: Some(w),
            height: Some(h),
            orientation: Some(1),
            duration_ms: None,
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

/// A library of 60 photos over a few days (the Timeline full of thumbnails).
fn mock_catalog() -> Catalog {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("lucidra-glass-menu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (mut w, _) = db::open(&d, db::BUSY).unwrap();
        let root = (w.add_root(Path::new("/home/amer/Pictures")).unwrap())
            .unwrap()
            .id;
        let day0 = today();
        let rows: Vec<Row> = (0..60)
            .map(|n| {
                let rel = format!("2026/Wadi Rum trip/IMG_{:04}.jpg", 2041 + n);
                let aspect = [1.5, 0.75, 1.33, 1.9, 1.0][n % 5];
                let day = -(n as i64 / 9);
                put(
                    root,
                    &rel,
                    aspect,
                    (day0 + day) * 86_400 + 60_000 - n as i64,
                    n,
                )
            })
            .collect();
        w.apply(&rows).unwrap();
        w.sweep(root, &Default::default()).unwrap();
        d
    });
    catalog::load(&db::open_reader(dir).unwrap()).unwrap()
}

pub fn state(theme: ThemeId) -> State {
    let mut settings = Settings::default();
    settings.appearance.mode = match theme {
        ThemeId::Daylight => ThemeMode::Light,
        ThemeId::Sapphire => ThemeMode::Dark,
    };
    let mut s = State::new(settings);
    s.window_size = SIZE;
    let lib = &mut s.library;
    lib.show(mock_catalog());
    lib.today = today();
    let cat = lib.catalog.clone().unwrap();
    for (n, it) in cat.items.iter().enumerate() {
        let (w, h) = match it.aspect() >= 1.0 {
            true => (320, (320.0 / it.aspect()).round() as u32),
            false => ((320.0 * it.aspect()).round() as u32, 320),
        };
        let seed = n as u64 % 7;
        let thumb = Thumb::Picture {
            handle: mock::handle(Scene::pick(seed), w, h, seed),
            w,
            h,
            final_: true,
            tier: 320,
        };
        lib.thumbs.insert(it.id, thumb, 1000);
    }
    s
}
