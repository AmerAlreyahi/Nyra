// SPDX-License-Identifier: GPL-3.0-or-later
//! Mid-motion goldens of the image viewer, in a binary of their own: the motion flags and the
//! software-adapter probe are process-wide, and the other viewer tests, run beside these, change
//! them (this failed in the full run, alone it passed). Helpers are the viewer goldens' own.
//! (Golden snapshots of the image viewer (docs/specs/image-viewer.md, AC-VIEW-11): the window's
//! real `view` with decoded images put in place (no pool, no disk), drawn headlessly by the kit's
//! CPU renderer at 1280 × 800 like the design renders in `design/screens/viewer-*` (same mock
//! photos, names and EXIF), in Daylight and Sapphire, English (LTR) and Arabic (RTL). Maximised,
//! as the design renders (no window rim). Compared on Linux only; `LUCIDRA_UPDATE_GOLDEN=1` writes
//! them anew. Files: `tests/fixtures/viewer-<name>-<theme>-<dir>@1x.png`.)
use std::path::PathBuf;
use std::sync::OnceLock;

use iced::{Size, Vector};
use lucidra_app::app::State;
use lucidra_app::viewer::zoom::View;
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::testing::mock::{Scene, rgba};
use lucidra_kit::testing::{self, Direction, ThemeId};
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::{Format, Header, Meta};

const SIZE: Size = Size::new(1280.0, 800.0);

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
    settings.window.maximized = true;
    let mut s = State::new(settings);
    s.viewer.viewport = SIZE;
    s
}

fn file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.png"))
}

/// Draws `prepare`d states in the (theme, direction) `cases` and compares them.
fn check(name: &str, cases: &[(ThemeId, Direction)], prepare: impl Fn(&mut State, Direction)) {
    if !testing::goldens_comparable() {
        return;
    }
    let update = std::env::var_os("LUCIDRA_UPDATE_GOLDEN").is_some();
    let mut failed = Vec::new();
    for &(theme, dir) in cases {
        let mut s = state(theme, dir);
        prepare(&mut s, dir);
        let (w, h, px) =
            testing::render_rgba(|| lucidra_app::view::view(&s), SIZE, 1.0, theme, dir);
        let path = file(&format!("viewer-{name}-{}-{}@1x", theme.id(), dir.id()));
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

const ALL: [(ThemeId, Direction); 4] = [
    (ThemeId::Daylight, Direction::Ltr),
    (ThemeId::Daylight, Direction::Rtl),
    (ThemeId::Sapphire, Direction::Ltr),
    (ThemeId::Sapphire, Direction::Rtl),
];

// --- the design's mock data (crates/lucidra-design/src/mock.rs) ---

/// M1: 4080 × 3072 (Pixel 8 Pro), the landscape with the high-key sky; decoded at 1920 px.
fn m1() -> (u32, u32, Vec<u8>) {
    static PX: OnceLock<Vec<u8>> = OnceLock::new();
    let (w, h) = (1920, (1920.0 * 3072.0 / 4080.0_f32).round() as u32);
    (
        w,
        h,
        PX.get_or_init(|| rgba(Scene::Mountains, w, h, 1)).clone(),
    )
}

fn header(w: u32, h: u32, format: Format) -> Header {
    Header {
        format,
        width: w,
        height: h,
        orientation: Orientation::UPRIGHT,
        file_bytes: 3_100_000,
    }
}

/// The M1 file name in this direction (`IMG_2041.HEIC`, an Arabic name in RTL) and its folder of
/// 128 (it is the 3rd).
fn m1_files(dir: Direction) -> (Vec<PathBuf>, usize) {
    let name = match dir {
        Direction::Ltr => "IMG_2041.HEIC",
        Direction::Rtl => "رحلة العقبة.jpg",
    };
    let files = (0..128)
        .map(|i| match i {
            2 => PathBuf::from(format!("D:/Photos/2025/Aqaba/{name}")),
            i => PathBuf::from(format!("D:/Photos/2025/Aqaba/IMG_{i}.jpg")),
        })
        .collect();
    (files, 2)
}

/// M4: the info panel's EXIF.
fn m4() -> Meta {
    Meta {
        taken: Some("2025-06-14 18:42".into()),
        camera: Some("Google Pixel 8 Pro".into()),
        lens: None,
        f_number: Some(1.7),
        exposure: Some(1.0 / 120.0),
        iso: Some(64),
        focal_mm: Some(6.9),
        gps: Some((31.9539, 35.9106)),
    }
}

fn m1_shown(s: &mut State, dir: Direction) {
    let (files, index) = m1_files(dir);
    s.viewer.show_decoded(
        files,
        index,
        header(4080, 3072, Format::Jpeg),
        m1(),
        Some(m4()),
    );
}

/// AC-ML-8 (goldens): the Viewer mid-motion, Daylight + Sapphire, LTR + RTL: the chrome 100 ms into
/// hiding (faded, the bars part-way to their edges), and a photo step 100 ms in (the new photo
/// sliding in over the old one fading out; the old is a second, darker mock photo).
#[test]
fn ac_ml_8_mid_motion_chrome_and_photo_slide() {
    use iced::advanced::image::Handle;
    use std::time::{Duration, Instant};
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    // (each case says "the GPU draws" again: drawing the one before noted the CPU renderer)
    let gpu = || {
        lucidra_kit::fade::set_cpu(false);
        lucidra_kit::glass::assume_hardware();
    };
    check("motion-chrome-mid", &ALL, |s, dir| {
        gpu();
        m1_shown(s, dir);
        let t0 = Instant::now();
        s.fades.viewer = lucidra_kit::fade::Fader::new(lucidra_kit::motion::CHROME, true, t0);
        let _ = s.fades.viewer.set(false, t0);
        s.fades.viewer.tick(t0 + Duration::from_millis(100));
        s.viewer.chrome = false;
    });
    check("motion-slide-mid", &ALL, |s, dir| {
        gpu();
        m1_shown(s, dir);
        let t0 = Instant::now();
        let (w, h, mut px) = m1();
        for p in px.chunks_mut(4) {
            p[0] /= 3;
            p[1] /= 3;
            p[2] /= 3;
        }
        s.viewer.ghost = Some(lucidra_app::viewer::Ghost {
            handle: Handle::from_rgba(w, h, px),
            image: Size::new(4080.0, 3072.0),
            view: View::default(),
            turns: 0,
        });
        s.viewer.slide.start(true, t0);
        s.now = t0 + Duration::from_millis(100);
        let _ = Vector::ZERO;
    });
}
