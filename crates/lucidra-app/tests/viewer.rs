// SPDX-License-Identifier: GPL-3.0-or-later
//! Golden snapshots of the image viewer (docs/specs/image-viewer.md, AC-VIEW-11): the window's
//! real `view` with decoded images put in place (no pool, no disk), drawn headlessly by the kit's
//! CPU renderer at 1280 × 800 like the design renders in `design/screens/viewer-*` (same mock
//! photos, names and EXIF), in Daylight and Sapphire, English (LTR) and Arabic (RTL). Maximised,
//! as the design renders (no window rim). Compared on Linux only; `LUCIDRA_UPDATE_GOLDEN=1` writes
//! them anew. Files: `tests/fixtures/viewer-<name>-<theme>-<dir>@1x.png`.
use lucidra_media::image::heic::Missing;
use std::path::PathBuf;
use std::sync::OnceLock;

use iced::{Size, Vector};
use lucidra_app::app::State;
use lucidra_app::viewer::files::{Entry, Renaming};
use lucidra_app::viewer::zoom::{Mode, View};
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::testing::mock::{Scene, rgba};
use lucidra_kit::testing::{self, Direction, ThemeId};
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::{Error, Format, Header, Meta};
use lucidra_platform::fileop::Failure;
use lucidra_platform::names::Refusal;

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

/// The design's transparent lens mark (`viewer/transparent`), `px` square.
fn transparent_mark(px: u32) -> Vec<u8> {
    let n = px as f32;
    let mut out = Vec::with_capacity((px * px * 4) as usize);
    let smooth = |e0: f32, e1: f32, x: f32| ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    for y in 0..px {
        for x in 0..px {
            let (u, v) = ((x as f32 + 0.5) / n - 0.5, (y as f32 + 0.5) / n - 0.5);
            let r = (u * u + v * v).sqrt();
            let aa = 1.0 / n;
            let ring = smooth(0.30 - aa, 0.30 + aa, r) * (1.0 - smooth(0.40 - aa, 0.40 + aa, r));
            let disc = 1.0 - smooth(0.22 - aa, 0.22 + aa, r);
            let glow = (1.0 - smooth(0.40, 0.48, r)) * smooth(0.22, 0.30, r) * 0.35;
            let t = (u + v + 1.0) / 2.0;
            let base = [0.42 + 0.10 * t, 0.25 + 0.20 * t, 0.88 - 0.10 * t];
            let hi =
                (1.0 - smooth(0.0, 0.09, ((u + 0.08).powi(2) + (v + 0.08).powi(2)).sqrt())) * disc;
            let a = ring.max(disc * 0.92).max(glow);
            let mix = |c: f32| (c * (1.0 - hi) + hi).clamp(0.0, 1.0);
            out.extend_from_slice(&[
                (mix(base[0]) * 255.0) as u8,
                (mix(base[1]) * 255.0) as u8,
                (mix(base[2]) * 255.0) as u8,
                (a * 255.0).round() as u8,
            ]);
        }
    }
    out
}

fn folder_of(n: usize, at: usize, name: &str) -> (Vec<PathBuf>, usize) {
    let files = (0..n)
        .map(|i| match i == at {
            true => PathBuf::from(format!("/photos/{name}")),
            false => PathBuf::from(format!("/photos/{i:03}.jpg")),
        })
        .collect();
    (files, at)
}

// --- states ---

/// AC-OLED-7: the same in the OLED mode (pure black), LTR and RTL, English / Arabic at 1x, no
/// channel tolerance: nothing may turn black-on-black. File `viewer-<name>-oled-<dir>@1x.png`.
fn check_oled(name: &str, prepare: impl Fn(&mut State, Direction)) {
    if !testing::goldens_comparable() {
        return;
    }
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
        let path = file(&format!("viewer-{name}-oled-{}@1x", dir.id()));
        let name = format!("{name}-oled-{}", dir.id());
        if let Err(e) = testing::golden::compare_within(&path, "viewer", &name, w, h, &px, 0) {
            panic!("{e}");
        }
    }
}

/// AC-OLED-7: the Viewer's chrome (top bar, nav arrows, bottom toolbar) over the photo in OLED.
#[test]
fn ac_oled_7_viewer_chrome() {
    check_oled("toolbar", m1_shown);
}

/// viewer/toolbar ◆: M1 fitted with all chrome (AC-VIEW-4, -5, -11).
#[test]
fn ac_view_11_toolbar() {
    check("toolbar", &ALL, m1_shown);
}

/// viewer/trash-undo: Del moved the photo to the trash, the next one (IMG_2042.HEIC, 3 of 127)
/// shows, and "Moved to trash · Undo" sits over the toolbar (AC-TR-2; design
/// `design/screens/viewer-trash-undo`).
fn trash_undo_shown(s: &mut State, d: Direction) {
    folder_shown(s, d);
    let gone = PathBuf::from("/photos/IMG_2041.HEIC");
    s.undo
        .push_batch(vec![trashed(gone, 1)], std::time::Instant::now());
}

/// The Viewer on IMG_2042.HEIC of a folder of 127 (the base of the file-edit toasts).
fn folder_shown(s: &mut State, _: Direction) {
    static PX: OnceLock<Vec<u8>> = OnceLock::new();
    let (w, h) = (1920, 1280);
    let px = PX.get_or_init(|| rgba(Scene::Sunset, w, h, 1)).clone();
    let (files, index) = folder_of(127, 2, "IMG_2042.HEIC");
    s.viewer.show_decoded(
        files,
        index,
        header(6000, 4000, Format::Jpeg),
        (w, h, px),
        None,
    );
}

#[test]
fn ac_tr_5_trash_undo() {
    check("trash-undo", &ALL, trash_undo_shown);
}

#[test]
fn ac_tr_5_trash_undo_oled() {
    check_oled("trash-undo", trash_undo_shown);
}

/// A file the app's Undo stack holds (what the Viewer's Del hands over).
fn trashed(path: PathBuf, at: usize) -> lucidra_app::select::Target {
    lucidra_app::select::Target {
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        path,
        asset: None,
        at,
        ..Default::default()
    }
}

/// Three trashes in a row: the toast counts them (Arabic: the count after the colon).
#[test]
fn ac_tr_2_trash_undo_counts() {
    check("trash-undo-3", &ALL[1..2], |s, dir| {
        trash_undo_shown(s, dir);
        for i in 0..2 {
            let path = PathBuf::from(format!("/photos/gone-{i}.jpg"));
            s.undo
                .push_batch(vec![trashed(path, 1)], std::time::Instant::now());
        }
    });
}

/// AC-WP-4, AC-WP-5: "Set as wallpaper" over the toolbar, with Undo (the OS said what it replaced)
/// and without (it did not): no button then.
fn wallpaper_toast(s: &mut State, dir: Direction, undo: bool) {
    folder_shown(s, dir);
    s.viewer.edits = Default::default();
    let previous = undo.then(|| {
        vec![(
            lucidra_platform::wallpaper::Target::All,
            PathBuf::from("/data/wallpapers/0123456789abcdef.jpg"),
        )]
    });
    s.viewer
        .edits
        .undo
        .push(Entry::Wallpaper { previous }, std::time::Instant::now());
}

#[test]
fn ac_wp_5_wallpaper_toast_with_undo() {
    check("wallpaper-toast", &ALL, |s, d| wallpaper_toast(s, d, true));
}

#[test]
fn ac_wp_5_wallpaper_toast_without_undo() {
    check("wallpaper-toast-no-undo", &ALL, |s, d| {
        wallpaper_toast(s, d, false)
    });
}

/// F2: the title pill's name is a field (AC-TR-3).
fn rename_shown(s: &mut State, dir: Direction) {
    folder_shown(s, dir);
    s.viewer.edits = Default::default();
    s.viewer.edits.renaming = Some(Renaming {
        text: match dir {
            Direction::Ltr => "IMG_2042.HEIC".into(),
            Direction::Rtl => "غروب الشمس 📷.heic".into(),
        },
        refused: None,
    });
}

#[test]
fn ac_tr_5_rename_field() {
    check("rename", &ALL, rename_shown);
}

#[test]
fn ac_tr_5_rename_field_oled() {
    check_oled("rename", rename_shown);
}

/// A name the OS refuses: the reason sits under the field, the file is untouched (AC-TR-3).
#[test]
fn ac_tr_3_rename_refused() {
    check("rename-refused", &ALL[..2], |s, dir| {
        rename_shown(s, dir);
        let r = s.viewer.edits.renaming.as_mut().unwrap();
        r.text = "a/b.jpg".into();
        r.refused = Some(Failure::Name(Refusal::Forbidden('/')));
    });
}

/// viewer/zen: the same photo, no chrome (AC-VIEW-7).
#[test]
fn ac_view_7_zen() {
    check("zen", &ALL[..1], |s, dir| {
        m1_shown(s, dir);
        s.viewer.zen = true;
        s.viewer.chrome = false;
    });
}

/// viewer/info: the panel over the media (AC-VIEW-8).
#[test]
fn ac_view_8_info() {
    check("info", &ALL, |s, dir| {
        m1_shown(s, dir);
        s.settings.viewer.info = true;
    });
}

/// AC-RAW-1, AC-RAW-6: a camera RAW photo (`DSC_0192.NEF`) in the Viewer with its info panel
/// showing camera, lens, exposure, ISO, focal length, and date (Daylight + Sapphire, LTR + RTL).
#[test]
fn ac_raw_1_viewer_raw() {
    check("raw", &ALL, |s, _| {
        let (files, index) = folder_of(128, 2, "DSC_0192.NEF");
        let meta = Meta {
            taken: Some("2026-12-12 10:15".into()),
            camera: Some("Nikon Z8".into()),
            lens: Some("NIKKOR Z 50mm f/1.8 S".into()),
            f_number: Some(2.8),
            exposure: Some(1.0 / 500.0),
            iso: Some(400),
            focal_mm: Some(50.0),
            gps: Some((31.9539, 35.9106)),
        };
        let mut h = header(6000, 4000, Format::Raw);
        h.file_bytes = 28_400_000;
        s.viewer.show_decoded(files, index, h, m1(), Some(meta));
        s.settings.viewer.info = true;
    });
}

/// viewer/zoom-100: a 24 MP night photo at 100 %, the zoom menu open, the minimap (AC-VIEW-5).
#[test]
fn ac_view_5_zoom_100() {
    check("zoom-100", &ALL, |s, _| {
        static PX: OnceLock<Vec<u8>> = OnceLock::new();
        let (w, h) = (6000, 4000);
        let px = PX.get_or_init(|| rgba(Scene::CityNight, w, h, 5)).clone();
        let (files, index) = folder_of(128, 16, "IMG_0007.DNG");
        s.viewer
            .show_decoded(files, index, header(w, h, Format::Jpeg), (w, h, px), None);
        // the part right of the centre the design shows (its top-left at 30 %, 64 %)
        s.viewer.view = View {
            mode: Mode::Scale(1.0),
            pan: Vector::new(560.0, -960.0),
        };
        s.viewer.menu = true;
    });
}

/// viewer/transparent (owner, 2026-12-15, AC-VT-1): a PNG or an SVG with alpha sits on the
/// theme's own background with the accent glow over the whole window: no checkerboard.
fn transparent(s: &mut State, name: &str, format: Format) {
    let (files, index) = folder_of(40, 11, name);
    s.viewer.show_decoded(
        files,
        index,
        header(900, 900, format),
        (900, 900, transparent_mark(900)),
        None,
    );
}

#[test]
fn ac_view_9_transparent() {
    check("transparent", &ALL, |s, _| {
        transparent(s, "lucidra-mark.png", Format::Png)
    });
    check_oled("transparent", |s, _| {
        transparent(s, "lucidra-mark.png", Format::Png)
    });
}

#[test]
fn ac_view_9_transparent_svg() {
    check("transparent-svg", &ALL, |s, _| {
        transparent(s, "lucidra-mark.svg", Format::Svg)
    });
    check_oled("transparent-svg", |s, _| {
        transparent(s, "lucidra-mark.svg", Format::Svg)
    });
}

/// AC-VT-3: "Transparent" is in the file-name pill only when the picture really has alpha, in
/// English and Arabic; an opaque photo's pill has no tag (and the glow is only for the former).
#[test]
fn ac_vt_3_the_tag_is_there_only_for_a_transparent_picture() {
    let words = |dir: Direction, alpha: bool| {
        let mut s = state(ThemeId::Sapphire, dir);
        match alpha {
            true => transparent(&mut s, "lucidra-mark.png", Format::Png),
            false => {
                let (files, index) = folder_of(40, 11, "IMG_0007.jpg");
                s.viewer
                    .show_decoded(files, index, header(4080, 3072, Format::Jpeg), m1(), None);
            }
        }
        lucidra_kit::testing::shot::texts(lucidra_app::view::view(&s))
    };
    for (dir, word) in [(Direction::Ltr, "Transparent"), (Direction::Rtl, "شفافة")] {
        assert!(words(dir, true).iter().any(|w| w == word), "{dir:?} tag");
        assert!(
            !words(dir, false).iter().any(|w| w == word),
            "{dir:?} opaque"
        );
    }
}

/// viewer/error: a damaged file, the kit's error card on the stage (AC-VIEW-10).
#[test]
fn ac_view_10_error() {
    check("error", &ALL, |s, _| {
        let (files, index) = folder_of(128, 4, "DSC_0193.NEF");
        s.viewer.show_state(
            files,
            index,
            None,
            Some(Error::Damaged("unexpected end of file".into())),
        );
    });
}

/// viewer/error-heic*: no HEIC decoder on this OS (AC-HC-5). `store`: Windows (the card offers the
/// Store link); `missing`: which part; `again`: another photo already said it (the short line).
fn heic_card(store: bool, missing: Missing, again: bool) -> impl Fn(&mut State, Direction) {
    move |s, _| {
        let (files, index) = folder_of(128, 4, "IMG_4821.HEIC");
        s.viewer.decoder_store = store;
        if again {
            s.viewer.decoder_hint = vec![(missing, files[0].clone())];
        }
        s.viewer
            .show_state(files, index, None, Some(Error::NoDecoder(missing)));
    }
}

/// The five cards of the missing-decoder family, each in the four theme/direction cases and OLED.
const HEIC_CARDS: [(&str, bool, Missing, bool); 5] = [
    ("error-heic", true, Missing::Codec, false),
    ("error-heic-hevc", true, Missing::Hevc, false),
    ("error-heic-pkg", false, Missing::Codec, false),
    ("error-heic-pkg-hevc", false, Missing::Hevc, false),
    ("error-heic-again", true, Missing::Codec, true),
];

#[test]
fn ac_hc_5_missing_decoder_cards() {
    for (name, store, missing, again) in HEIC_CARDS {
        check(name, &ALL, heic_card(store, missing, again));
    }
}

#[test]
fn ac_hc_5_missing_decoder_cards_oled() {
    for (name, store, missing, again) in HEIC_CARDS {
        check_oled(name, heic_card(store, missing, again));
    }
}

/// viewer/loading: the header is read, no pixel yet: a placeholder at the final aspect,
/// readout `—` (AC-VIEW-4).
#[test]
fn ac_view_4_loading() {
    check("loading", &ALL, |s, dir| {
        let (files, index) = m1_files(dir);
        s.viewer
            .show_state(files, index, Some(header(4080, 3072, Format::Jpeg)), None);
    });
}

/// viewer/empty: an opened folder with no image.
#[test]
fn ac_view_1_empty() {
    check("empty", &ALL, |s, _| {
        s.viewer.shown = true;
    });
}

/// viewer/portrait-dark: a low-key portrait letterboxed on the stage.
#[test]
fn ac_view_11_portrait() {
    check(
        "portrait",
        &[
            (ThemeId::Daylight, Direction::Ltr),
            (ThemeId::Sapphire, Direction::Ltr),
        ],
        |s, _| {
            static PX: OnceLock<Vec<u8>> = OnceLock::new();
            let (w, h) = (1440, 1920);
            let px = PX.get_or_init(|| rgba(Scene::Portrait, w, h, 3)).clone();
            let (files, index) = folder_of(128, 3, "PXL_20250614_184233.jpg");
            s.viewer.show_decoded(
                files,
                index,
                header(3024, 4032, Format::Jpeg),
                (w, h, px),
                None,
            );
        },
    );
}

// Right-click menus, first PR (docs/specs/context-menus-1.md): the Viewer's photo.

use iced::Point;
use lucidra_app::app::Message;
use lucidra_app::context::{self as ctx, Action, Place};

fn open_photo_menu(s: &mut State, dir: Direction) {
    s.window_size = SIZE;
    let x = match dir {
        Direction::Ltr => 560.0,
        Direction::Rtl => SIZE.width - 560.0,
    };
    let _ = s.update(Message::Ctx(ctx::Msg::Open(
        Place::ViewerImage,
        Point::new(x, 260.0),
        false,
    )));
}

/// AC-CTX-1, AC-CTX-4: the photo's menu (Actual size · Fit to window (dimmed: fitted) · Full
/// screen · ─ · Show in folder · Open with… · ─ · Info) on the chrome's glass.
#[test]
fn ac_ctx_1_viewer_photo_menu() {
    check("ctx-photo", &ALL, |s, dir| {
        m1_shown(s, dir);
        open_photo_menu(s, dir);
    });
}

#[test]
fn ac_ctx_1_viewer_photo_menu_oled() {
    check_oled("ctx-photo", |s, dir| {
        m1_shown(s, dir);
        open_photo_menu(s, dir);
    });
}

/// AC-CTX-1: the photo's rows and their states; the error card's menu is Rename, Show in folder and Move to trash
/// (none for a missing file); Actual size dims at exactly 100 %.
#[test]
fn ac_ctx_1_viewer_rows() {
    use Action::*;
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    m1_shown(&mut s, Direction::Ltr);
    open_photo_menu(&mut s, Direction::Ltr);
    let m = s.ctx.as_ref().unwrap();
    let rows: Vec<(Action, bool, bool)> = m
        .rows
        .iter()
        .map(|r| (r.action, r.enabled, r.checked))
        .collect();
    assert_eq!(
        rows,
        [
            (ActualSize, true, false),
            (Fit, false, false),
            (Fill, true, false),
            (FullScreen, true, false),
            (HideControls, true, false),
            (Rename, true, false),
            (SetWallpaper, true, false),
            (CopyImage, true, false),
            (ShowInFolder, true, false),
            (OpenWith, true, false),
            (Info, true, false),
            (MoveToTrash, true, false),
        ]
    );
    assert_eq!(
        m.breaks(),
        [
            false, false, false, false, false, true, false, true, true, false, true, true
        ]
    );
    let v = ctx::vocab(CopyImage, lucidra_app::i18n::s());
    assert_eq!((v.label, v.group), ("Copy image", ctx::Group::Copy));
    assert!(v.key == Some("Ctrl+C") || v.key == Some("Cmd+C"));
    // Actual size: picked, the zoom is 100 % and the row dims
    let _ = s.update(Message::Ctx(ctx::Msg::Pick(0)));
    assert!(s.ctx.is_none());
    open_photo_menu(&mut s, Direction::Ltr);
    let m = s.ctx.as_ref().unwrap();
    assert!(
        !m.rows[0].enabled && m.rows[1].enabled,
        "at 100 %: Actual size dims"
    );
    // Info checks when the panel is open
    let _ = s.update(Message::Ctx(ctx::Msg::Pick(10)));
    assert!(s.settings.viewer.info);
    open_photo_menu(&mut s, Direction::Ltr);
    assert!(s.ctx.as_ref().unwrap().rows[10].checked);
    // the error card
    let _ = s.update(Message::Ctx(ctx::Msg::Open(
        Place::ViewerError,
        Point::new(10.0, 10.0),
        false,
    )));
    let rows: Vec<Action> = s
        .ctx
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .map(|r| r.action)
        .collect();
    assert_eq!(rows, [Rename, ShowInFolder, MoveToTrash]);
}

/// AC-WP-1: the photo's menu has "Set as wallpaper" with a submenu, "This screen" and "All
/// screens", in English and Arabic; it is on once a picture is decoded and not on the error card.
#[test]
fn ac_wp_1_the_photo_menu_has_set_as_wallpaper_with_two_screens() {
    use lucidra_platform::wallpaper::Scope;
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    m1_shown(&mut s, Direction::Ltr);
    open_photo_menu(&mut s, Direction::Ltr);
    let m = s.ctx.as_ref().unwrap();
    let at = m
        .rows
        .iter()
        .position(|r| r.action == Action::SetWallpaper)
        .unwrap();
    assert!(m.rows[at].enabled);
    let v = ctx::vocab(Action::SetWallpaper, lucidra_app::i18n::s());
    assert_eq!(
        (v.label, v.submenu, v.key),
        ("Set as wallpaper", true, None)
    );
    // hovering the row opens the submenu: This screen, All screens
    let _ = s.update(Message::Ctx(ctx::Msg::Hover(at)));
    let sub = s.ctx.as_ref().unwrap().sub.expect("the submenu opens");
    let rows = ctx::sub_rows(sub.sub, &s, lucidra_app::i18n::s());
    let got: Vec<(&str, ctx::Choice)> = rows.iter().map(|r| (r.0, r.2)).collect();
    assert_eq!(
        got,
        [
            ("This screen", ctx::Choice::Wallpaper(Scope::ThisScreen)),
            ("All screens", ctx::Choice::Wallpaper(Scope::AllScreens)),
        ]
    );
    // Arabic
    let ar = lucidra_app::i18n::LANGUAGES
        .iter()
        .find(|l| l.code == "ar")
        .unwrap()
        .strings;
    let rows = ctx::sub_rows(sub.sub, &s, ar);
    assert_eq!((rows[0].0, rows[1].0), ("هذه الشاشة", "كل الشاشات"));
    assert_eq!(ctx::vocab(Action::SetWallpaper, ar).label, "تعيين كخلفية");
    // a choice closes the menu; it reaches the OS only through the viewer's desktop (none here)
    let _ = s.update(Message::Ctx(ctx::Msg::Choose(ctx::Choice::Wallpaper(
        Scope::AllScreens,
    ))));
    assert!(s.ctx.is_none());
    // a photo with no decoded picture yet: dimmed
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    let (files, index) = folder_of(3, 1, "x.jpg");
    s.viewer.files = files;
    s.viewer.index = index;
    s.viewer.shown = true;
    open_photo_menu(&mut s, Direction::Ltr);
    let m = s.ctx.as_ref().unwrap();
    assert!(
        !m.rows
            .iter()
            .find(|r| r.action == Action::SetWallpaper)
            .unwrap()
            .enabled
    );
}

/// AC-WP-1, AC-WP-5: the menu with the submenu open (Daylight, Sapphire, OLED; LTR, RTL) on the
/// chrome's glass.
fn open_wallpaper_sub(s: &mut State, dir: Direction) {
    m1_shown(s, dir);
    open_photo_menu(s, dir);
    let at = (s.ctx.as_ref().unwrap().rows.iter())
        .position(|r| r.action == Action::SetWallpaper)
        .unwrap();
    let _ = s.update(Message::Ctx(ctx::Msg::Hover(at)));
}

#[test]
fn ac_wp_5_wallpaper_submenu() {
    check("ctx-wallpaper", &ALL, open_wallpaper_sub);
}

#[test]
fn ac_wp_5_wallpaper_submenu_oled() {
    check_oled("ctx-wallpaper", open_wallpaper_sub);
}

/// Owner 2026-12-12 (Copy image): the row and Ctrl+C hand the picture on screen (its decoded
/// RGBA, shared with the texture) to the clipboard thread; nothing on screen changes.
#[test]
fn owner_2026_12_12_copy_image_takes_the_picture_on_screen() {
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    m1_shown(&mut s, Direction::Ltr);
    let (w, h, px) = lucidra_app::viewer::picture(&s.viewer).expect("a decoded picture");
    assert_eq!(px.as_ref().len(), w as usize * h as usize * 4);
    let level = s.viewer.slot().unwrap().level.as_ref().unwrap();
    assert_eq!((w, h), (level.width, level.height), "the level on screen");
    let view = s.viewer.view;
    open_photo_menu(&mut s, Direction::Ltr);
    let at = (s.ctx.as_ref().unwrap().rows.iter())
        .position(|r| r.action == Action::CopyImage)
        .unwrap();
    let _ = s.update(Message::Ctx(ctx::Msg::Pick(at)));
    assert!(s.ctx.is_none() && s.viewer.shown && s.viewer.view == view);
    let _ = s.update(Message::CopyKey);
    assert!(
        s.viewer.shown && s.viewer.view == view,
        "Ctrl+C changes nothing on screen"
    );
}

/// AC-UXF-2: the photo's menu has "Hide controls" (key H), checked while they are hidden; picking
/// it hides them on purpose, picking it again shows them.
#[test]
fn ac_uxf_2_the_photo_menu_hides_the_controls() {
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    m1_shown(&mut s, Direction::Ltr);
    let v = ctx::vocab(Action::HideControls, lucidra_app::i18n::s());
    assert_eq!((v.label, v.key), ("Hide controls", Some("H")));
    open_photo_menu(&mut s, Direction::Ltr);
    let hide = s
        .ctx
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .position(|r| r.action == Action::HideControls)
        .expect("Hide controls row");
    let _ = s.update(Message::Ctx(ctx::Msg::Pick(hide)));
    assert!(s.viewer.zen && !s.viewer.chrome);
    open_photo_menu(&mut s, Direction::Ltr);
    assert!(s.ctx.as_ref().unwrap().rows[hide].checked);
    let _ = s.update(Message::Ctx(ctx::Msg::Pick(hide)));
    assert!(!s.viewer.zen && s.viewer.chrome);
}

/// AC-CTX-3, AC-CTX-5: opening changes no mode (no zoom, no chrome change); Esc closes the
/// menu and not the Viewer, not full screen.
#[test]
fn ac_ctx_3_viewer_menu_changes_no_mode() {
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    m1_shown(&mut s, Direction::Ltr);
    let view = s.viewer.view;
    let _ = s.update(Message::Ctx(ctx::Msg::KeyOpen));
    assert_eq!(s.ctx.as_ref().unwrap().place, Place::ViewerImage);
    assert_eq!(s.viewer.view, view);
    let _ = s.update(Message::Escape);
    assert!(s.ctx.is_none() && s.viewer.shown);
}

/// Review (rows went stale): the open menu's rows follow the state: after the wheel or a key
/// zooms the photo under it, Fit to window is on again.
#[test]
fn review_ctx_viewer_rows_follow_the_zoom() {
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    m1_shown(&mut s, Direction::Ltr);
    open_photo_menu(&mut s, Direction::Ltr);
    assert!(
        !s.ctx.as_ref().unwrap().rows[1].enabled,
        "fitted: Fit dimmed"
    );
    let _ = s.update(Message::Viewer(lucidra_app::viewer::Msg::Zoom(
        Mode::Scale(3.0),
    )));
    let m = s.ctx.as_ref().expect("the menu stays");
    assert_eq!(m.rows[1].action, Action::Fit);
    assert!(m.rows[1].enabled, "zoomed: Fit on");
    assert!(m.rows[0].enabled, "at 300 %: Actual size on");
}

/// Review (nit): a small photo fitted at 100 % already: Actual size is dimmed (it would do
/// nothing).
#[test]
fn review_ctx_actual_size_dims_when_the_fitted_photo_is_at_100() {
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    let (files, index) = folder_of(3, 1, "icon.png");
    s.viewer.show_decoded(
        files,
        index,
        header(64, 64, Format::Png),
        (64, 64, transparent_mark(64)),
        None,
    );
    open_photo_menu(&mut s, Direction::Ltr);
    let m = s.ctx.as_ref().unwrap();
    assert_eq!(m.rows[0].action, Action::ActualSize);
    assert!(!m.rows[0].enabled);
}

/// Review (motion-rest): mid zoom glide the minimap and the scrims follow the picture as drawn,
/// not the target: a view whose target is panned elsewhere but whose drawn frame is at a pan
/// looks exactly like a view at that pan (the minimap's mark in the same place).
#[test]
fn review_the_minimap_follows_the_drawn_view_during_a_glide() {
    if !testing::goldens_comparable() {
        return;
    }
    let draw = |mid_glide: bool| {
        let mut s = state(ThemeId::Sapphire, Direction::Ltr);
        let (w, h) = (6000, 4000);
        let px = rgba(Scene::CityNight, w, h, 5);
        let (files, index) = folder_of(8, 2, "IMG_0007.DNG");
        s.viewer
            .show_decoded(files, index, header(w, h, Format::Jpeg), (w, h, px), None);
        let at_100 = View {
            mode: Mode::Scale(1.0),
            pan: Vector::new(300.0, -200.0),
        };
        match mid_glide {
            // (the target is the same zoom, panned elsewhere: the drawn frame is mid-way)
            true => {
                s.viewer.view = View {
                    pan: Vector::ZERO,
                    ..at_100
                };
                s.viewer.drawn = Some(at_100);
            }
            false => s.viewer.view = at_100,
        }
        testing::render_rgba(
            || lucidra_app::view::view(&s),
            SIZE,
            1.0,
            ThemeId::Sapphire,
            Direction::Ltr,
        )
        .2
    };
    assert!(draw(true) == draw(false), "the minimap lagged the picture");
}

/// Every point of a band of the window clicked once: the `Viewer(Click)` messages (the photo's
/// "hide or show the controls") that came out, as points.
fn photo_clicks(
    s: &State,
    x: std::ops::Range<u32>,
    y: std::ops::Range<u32>,
    step: usize,
) -> Vec<Point> {
    use lucidra_kit::testing::shot;
    let mut hit = Vec::new();
    for py in y.step_by(step) {
        for px in x.clone().step_by(step) {
            let at = Point::new(px as f32, py as f32);
            let got = shot::click(lucidra_app::view::view(s), SIZE, at);
            if got.iter().any(|m| format!("{m:?}") == "Viewer(Click)") {
                hit.push(at);
            }
        }
    }
    hit
}

/// AC-UXF-1 (review): a press on the chrome's dead space (the tray's gaps and padding, the top
/// bar, the info panel's text rows) is not a click on the photo: the controls stay.
#[test]
fn ac_uxf_1_a_press_on_dead_chrome_does_not_hide_the_controls() {
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    m1_shown(&mut s, Direction::Ltr);
    // the toolbar tray, bottom centre
    let tray = photo_clicks(&s, 518..762, 748..780, 4);
    assert!(
        tray.is_empty(),
        "the tray passes presses to the photo ({} points, first {:?})",
        tray.len(),
        tray.first()
    );
    // the top bar
    let top = photo_clicks(&s, 20..1260, 6..46, 20);
    assert!(
        top.is_empty(),
        "the top bar passes presses to the photo ({} points, first {:?})",
        top.len(),
        top.first()
    );
    // the info panel
    s.settings.viewer.info = true;
    let panel = photo_clicks(&s, 900..1260, 80..700, 20);
    assert!(
        panel.is_empty(),
        "the info panel passes presses to the photo ({} points, first {:?})",
        panel.len(),
        panel.first()
    );
    // and the open photo itself still takes the click
    let photo = photo_clicks(&s, 100..140, 300..340, 40);
    assert!(!photo.is_empty(), "the photo takes a click");
}

/// AC-UXF-3 (break B5; owner 2026-12-23, "make it zoom"): a double click on a photo whose controls
/// had idled away zooms only, and another goes back to the whole photo: never full screen, and
/// the controls are as the first click found them (hidden, not zen).
#[test]
fn ac_uxf_3_a_double_click_on_an_idle_photo_does_not_enter_zen() {
    use lucidra_kit::testing::shot;
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    m1_shown(&mut s, Direction::Ltr);
    for (zen, chrome) in [(false, false), (false, true), (true, false)] {
        s.viewer.zen = zen;
        s.viewer.chrome = chrome;
        s.viewer.fullscreen = false;
        s.viewer.view = lucidra_app::viewer::zoom::View::default();
        let whole = s.viewer.zoom().expect("a photo");
        let at = Point::new(120.0, 320.0);
        for closer in [true, false] {
            let msgs = shot::clicks(|| lucidra_app::view::view(&s), SIZE, &[at, at]);
            for m in msgs {
                let _ = s.update(m);
            }
            let now = s.viewer.zoom().expect("a photo");
            assert_eq!(now > whole, closer, "in, then back: {now} from {whole}");
            assert!(!s.viewer.fullscreen);
        }
        assert_eq!(
            (s.viewer.zen, s.viewer.chrome),
            (zen, chrome),
            "the controls are as they were"
        );
    }
}

/// AC-UXF-1 (review): a Tab on another page (a stop focused in the library) must not keep the
/// next opened photo's controls up forever: opening starts with nothing held.
#[test]
fn ac_uxf_1_a_tab_on_another_page_does_not_pin_the_viewer() {
    use iced::keyboard::key::Named;
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    let tab = lucidra_kit::testing::shot::named(Named::Tab, false)[1].clone();
    let _ = lucidra_kit::testing::shot::focus_walk(|| lucidra_app::view::view(&s), SIZE, &[tab]);
    assert!(
        lucidra_kit::focus::holding(),
        "Tab focused a stop in the library"
    );
    let _ = s.viewer.open_folder(PathBuf::from("."), SIZE);
    assert!(
        !lucidra_kit::focus::holding(),
        "the Viewer opens with nothing held"
    );
}

/// viewer/wrap-note: "Back to the first photo" after a step round the folder (AC-UXF-4).
#[test]
fn ac_uxf_4_wrap_note() {
    check("wrap-note", &ALL, |s, dir| {
        m1_shown(s, dir);
        s.viewer.note = Some((std::time::Instant::now(), lucidra_app::viewer::Wrap::First));
    });
}

/// viewer/copied: the info panel with the "Copied" note after Copy path (AC-UXF-7).
#[test]
fn ac_uxf_7_copied_note() {
    check("copied", &ALL, |s, dir| {
        m1_shown(s, dir);
        s.settings.viewer.info = true;
        s.notify(lucidra_app::activity::New::info(
            lucidra_app::activity::What::Copied,
        ));
    });
}

/// AC-UXF-7 (review): the "Copied" note sits clear of the toolbar tray, not over its capsules.
#[test]
fn ac_uxf_7_the_copied_note_does_not_cover_the_toolbar() {
    let draw = |copied: bool| {
        let mut s = state(ThemeId::Sapphire, Direction::Ltr);
        m1_shown(&mut s, Direction::Ltr);
        if copied {
            s.notify(lucidra_app::activity::New::info(
                lucidra_app::activity::What::Copied,
            ));
        }
        let (w, _, px) = testing::render_rgba(
            || lucidra_app::view::view(&s),
            SIZE,
            1.0,
            ThemeId::Sapphire,
            Direction::Ltr,
        );
        (w as usize, px)
    };
    let (w, with) = draw(true);
    let (_, without) = draw(false);
    // the tray's rows (y 734..788, x 500..780) are the same pixels with and without the note
    for y in 734..788usize {
        let (a, b) = (
            &with[(y * w + 500) * 4..(y * w + 780) * 4],
            &without[(y * w + 500) * 4..(y * w + 780) * 4],
        );
        assert_eq!(a, b, "row {y} of the tray is covered by the note");
    }
    assert_ne!(with, without, "the note is drawn somewhere");
}

/// AC-FW-2: Shift+0 (both `)` and `0` with Shift) and the Viewer right-click menu row
/// "Fill window" set `Mode::Fill` immediately (no bouncy glide), dim the Fill row while active,
/// and still allow zooming and panning afterward.
#[test]
fn ac_fw_2_shift_0_and_the_menu_row_set_fill() {
    use iced::keyboard::{self, Key as K, Modifiers};
    use lucidra_app::viewer::{Key, Msg as VMsg, on_event};

    // Shift+0 event mapping (both shifted character ")" on US keyboards and "0" + Shift).
    for ch in [")", "0"] {
        let ev = iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: K::Character(ch.into()),
            modified_key: K::Character(ch.into()),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::SHIFT,
            text: None,
            repeat: false,
        });
        assert!(
            matches!(
                on_event(ev, iced::event::Status::Ignored, iced::window::Id::unique()),
                Some(VMsg::Key(Key::Fill))
            ),
            "Shift+{ch} must map to Key::Fill"
        );
    }

    // Shift+0 via State::update sets Mode::Fill with no glide.
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    m1_shown(&mut s, Direction::Ltr);
    assert_eq!(s.viewer.view.mode, Mode::Fit);
    let _ = s.update(Message::Viewer(VMsg::Key(Key::Fill)));
    assert_eq!(s.viewer.view.mode, Mode::Fill);
    assert!(
        !s.viewer.gliding(),
        "Fill must be instant (no bouncy glide)"
    );

    // While in Fill, the Fill row is dimmed and Fit is enabled; picking Fit restores Fit.
    open_photo_menu(&mut s, Direction::Ltr);
    let m = s.ctx.as_ref().unwrap();
    assert_eq!(m.rows[1].action, Action::Fit);
    assert_eq!(m.rows[2].action, Action::Fill);
    assert!(m.rows[1].enabled && !m.rows[2].enabled);
    let _ = s.update(Message::Ctx(ctx::Msg::Pick(1)));
    assert_eq!(s.viewer.view.mode, Mode::Fit);

    // Picking the Fill menu row sets Fill again.
    open_photo_menu(&mut s, Direction::Ltr);
    let _ = s.update(Message::Ctx(ctx::Msg::Pick(2)));
    assert_eq!(s.viewer.view.mode, Mode::Fill);

    // After Fill, user can still pan and zoom.
    let before = s.viewer.view.zoom(Size::new(4080.0, 3072.0), SIZE, 1.0);
    let _ = s.update(Message::Viewer(VMsg::Pan(Vector::new(20.0, 0.0))));
    assert!(matches!(s.viewer.view.mode, Mode::Scale(_)));
    let _ = s.update(Message::Viewer(VMsg::ZoomIn));
    let after = s.viewer.view.zoom(Size::new(4080.0, 3072.0), SIZE, 1.0);
    assert!(after > before, "ZoomIn after Fill must zoom further in");
}

/// AC-FW-3 (owner 2026-12-23): Fill or Actual size chosen in the Viewer opens the next photos
/// until Nyra closes; a new run opens at Settings › Viewer › Opening size.
#[test]
fn ac_fw_3_the_viewers_size_lasts_until_nyra_closes() {
    use lucidra_core::settings::ViewerZoom;
    for (key, mode) in [
        (lucidra_app::viewer::Key::Fill, Mode::Fill),
        (lucidra_app::viewer::Key::Actual, Mode::Scale(1.0)),
    ] {
        let mut s = state(ThemeId::Sapphire, Direction::Ltr);
        m1_shown(&mut s, Direction::Ltr);
        let _ = s.update(Message::Viewer(lucidra_app::viewer::Msg::Key(key)));
        // the next photo of this run
        let (files, index) = folder_of(3, 0, "portrait.jpg");
        let _ = s.viewer.open_list(files, index, SIZE, None);
        assert_eq!(s.viewer.default_mode, mode);
        assert_eq!(s.viewer.view.mode, mode, "the next photo opens the same");
        // nothing is kept: a new run opens at the setting
        assert_eq!(s.settings.viewer.zoom_mode, ViewerZoom::Fit);
        for opening in [ViewerZoom::Fit, ViewerZoom::Fill] {
            let mut saved = s.settings.clone();
            saved.viewer.zoom_mode = opening;
            let mut s2 = State::new(saved);
            s2.viewer.viewport = SIZE;
            let (files, index) = folder_of(3, 0, "portrait.jpg");
            let _ = s2.viewer.open_list(files, index, SIZE, None);
            assert_eq!(
                s2.viewer.view.mode,
                opening.into(),
                "a new run: {opening:?}"
            );
        }
    }
}

/// Filled portrait photo in the landscape Viewer window: covers both axes with no side bars.
#[test]
fn ac_fw_fill_portrait() {
    let setup = |s: &mut State, dir: Direction| {
        let (w, h) = (1200, 1800);
        let px = rgba(Scene::CityNight, w, h, 3);
        let (files, index) = folder_of(4, 1, "IMG_PORTRAIT.JPG");
        s.viewer
            .show_decoded(files, index, header(w, h, Format::Jpeg), (w, h, px), None);
        s.viewer.chrome = false;
        let _ = dir;
        let _ = s.update(Message::Viewer(lucidra_app::viewer::Msg::Zoom(Mode::Fill)));
    };
    check("fill-portrait", &ALL, setup);
}
