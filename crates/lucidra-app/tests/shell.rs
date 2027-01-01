// SPDX-License-Identifier: GPL-3.0-or-later
//! Golden snapshots of the shell (PLAN.md §14): the window's real `view`, drawn headlessly by the
//! kit's CPU renderer at 1280 x 800, in Daylight and Sapphire, English (LTR) and Arabic (RTL).
//! Compared on Linux only (the bundled Inter is the UI font there, as the kit's goldens);
//! `LUCIDRA_UPDATE_GOLDEN=1` writes them anew (then look at every one). Files:
//! `tests/fixtures/shell-<name>-<theme>-<dir>@<scale>x.png`.
use std::path::PathBuf;

use iced::Size;
use lucidra_app::app::{Message, Modal, SettingsPage, State};
use lucidra_app::route::Route;
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::testing::{self, Direction, ThemeId};

const SIZE: Size = Size::new(1280.0, 800.0);
/// The Settings page's scroll area.
const SETTINGS_PAGE: &str = lucidra_app::app::SETTINGS_PAGE_ID;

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
    let mut state = State::new(settings);
    // (the build's git hash would change every golden with every commit)
    state.build_id = "0000000";
    state
}

fn file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.png"))
}

/// Draws `prepare`d states in every theme and direction (`scales` per case) and compares them.
fn check(name: &str, scales: &[f32], prepare: impl Fn(&mut State)) {
    check_in(name, &ThemeId::ALL, scales, prepare);
}

/// `check` in `themes` only.
fn check_in(name: &str, themes: &[ThemeId], scales: &[f32], prepare: impl Fn(&mut State)) {
    let cases: Vec<(ThemeId, Direction)> = (themes.iter())
        .flat_map(|&theme| Direction::ALL.map(|dir| (theme, dir)))
        .collect();
    check_cases(name, &cases, scales, prepare);
}

/// `check` in the (theme, direction) `cases` only.
fn check_cases(
    name: &str,
    cases: &[(ThemeId, Direction)],
    scales: &[f32],
    prepare: impl Fn(&mut State),
) {
    check_at(name, SIZE, cases, scales, prepare);
}

/// `check_cases` with the window `size` (narrow windows).
fn check_at(
    name: &str,
    size: Size,
    cases: &[(ThemeId, Direction)],
    scales: &[f32],
    prepare: impl Fn(&mut State),
) {
    check_scrolled(name, size, cases, scales, None, prepare);
}

/// `check_at` with the scroll area `scrolled.0` scrolled down by `scrolled.1` first (a Settings page seen
/// from further down: the headless draw runs no `Task`, so the page is scrolled here).
fn check_scrolled(
    name: &str,
    size: Size,
    cases: &[(ThemeId, Direction)],
    scales: &[f32],
    scrolled: Option<(&'static str, f32)>,
    prepare: impl Fn(&mut State),
) {
    if !testing::goldens_comparable() {
        return;
    }
    let update = std::env::var_os("LUCIDRA_UPDATE_GOLDEN").is_some();
    let mut failed = Vec::new();
    for &(theme, dir) in cases {
        let mut s = state(theme, dir);
        prepare(&mut s);
        for &scale in scales {
            let (w, h, px) = match scrolled {
                None => {
                    testing::render_rgba(|| lucidra_app::view::view(&s), size, scale, theme, dir)
                }
                Some(to) => testing::render_rgba_scrolled(
                    || lucidra_app::view::view(&s),
                    size,
                    scale,
                    theme,
                    dir,
                    to,
                ),
            };
            let path = file(&format!(
                "shell-{name}-{}-{}@{scale}x",
                theme.id(),
                dir.id()
            ));
            if update {
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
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
            // tiny anti-aliasing differences between CPUs are fine (as the kit's goldens)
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

#[test]
fn timeline() {
    check("timeline", &[1.0, 2.0], |_| {});
}

/// The OLED mode (AC-OLED-4, AC-OLED-7): every surface `#000000`, no edge anywhere; English and
/// Arabic, at 1x. Files: `shell-<name>-oled-<ltr|rtl>@1x.png`.
fn oled_render(dir: Direction, prepare: impl Fn(&mut State)) -> (u32, u32, Vec<u8>) {
    oled_render_at(SIZE, 1.0, dir, prepare)
}

fn oled_render_at(
    size: Size,
    scale: f32,
    dir: Direction,
    prepare: impl Fn(&mut State),
) -> (u32, u32, Vec<u8>) {
    let mut s = state(ThemeId::Sapphire, dir);
    s.settings.appearance.mode = ThemeMode::Oled;
    prepare(&mut s);
    assert_eq!(s.theme().id, "oled");
    let out = testing::render_rgba_in(
        || lucidra_app::view::view(&s),
        size,
        scale,
        &lucidra_kit::themes::OLED,
        dir,
    );
    lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
    out
}

fn check_oled(name: &str, prepare: impl Fn(&mut State)) {
    check_oled_at(name, SIZE, 1.0, prepare);
}

fn check_oled_at(name: &str, size: Size, scale: f32, prepare: impl Fn(&mut State)) {
    if !testing::goldens_comparable() {
        return;
    }
    for dir in Direction::ALL {
        let (w, h, px) = oled_render_at(size, scale, dir, &prepare);
        let path = file(&format!("shell-{name}-oled-{}@{scale}x", dir.id()));
        // ponytail: zero channel slack for OLED (a grey fill must fail; the other themes' 24
        // levels would hide it); still 1 pixel in 1000 may differ across CPUs.
        let name = format!("{name}-oled-{}", dir.id());
        if let Err(e) = testing::golden::compare_within(&path, "shell", &name, w, h, &px, 0) {
            panic!("{e}");
        }
    }
}

/// AC-OLED-7: the goldens of the OLED mode, LTR and RTL: the Timeline, Settings › Appearance (the
/// four mode cards, OLED chosen, the colour themes replaced by one line), a dialog (the shortcuts
/// sheet) and the floating player over a page. (The context menu and the Viewer chrome are in
/// `library.rs` and `viewer.rs`.)
#[test]
fn ac_oled_7_goldens() {
    check_oled("timeline", |_| {});
    check_oled("settings-appearance", |s| {
        let _ = s.update(Message::OpenSettings);
    });
    // (the mode row at 1.5x: a narrower dialog, the cards narrower still)
    check_oled_at("settings-appearance", SIZE, 1.5, |s| {
        let _ = s.update(Message::OpenSettings);
    });
    check_oled("shortcuts", |s| {
        let _ = s.update(Message::ToggleShortcuts);
    });
    // the floating player pill over a page, on black
    check_oled("fp-pill-page", |s| {
        let _ = s.update(Message::Go(Route::Videos));
        playing(s);
        settle(s);
    });
}

/// AC-OLED-7: in OLED the window, the sidebar and the main card are exactly `#000000` in the
/// render (a tolerance-free sample: no grey fill can hide in a golden's slack), in both directions.
#[test]
fn ac_oled_7_surfaces_render_exactly_black() {
    for dir in Direction::ALL {
        let (w, _, px) = oled_render(dir, |_| {});
        let at = |x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            [px[i], px[i + 1], px[i + 2], px[i + 3]]
        };
        for (what, x, y) in [
            ("window (title bar)", 1000, 24),
            ("window (left gutter)", 7, 400),
            // (y 500: the space above the Storage row, which has its own words at the old 666)
            ("sidebar card", 200, 500),
            ("main card", 774, 200),
        ] {
            assert_eq!(at(x, y), [0, 0, 0, 255], "{dir:?} {what} at {x},{y}");
        }
    }
}

/// AC-SB-7 (sidebar G2): the real window with the sidebar's four states, all groups open and
/// Collections folded, expanded and as the rail (`shell-sidebar-g2-<state>-...`): the app shows
/// Your media and Collections (Favorites, Folders); the later pages stay hidden.
fn g2(name: &str, rail: bool, folded: bool) {
    check(name, &[1.0], |s| {
        if rail {
            let _ = s.update(Message::ToggleSidebar);
        }
        if folded {
            let _ = s.update(Message::ToggleGroup(lucidra_app::app::Group::Collections));
        }
    });
}

#[test]
fn sidebar_g2_open() {
    g2("sidebar-g2-open", false, false);
}

#[test]
fn sidebar_g2_collections_folded() {
    g2("sidebar-g2-folded", false, true);
}

#[test]
fn sidebar_g2_rail_open() {
    g2("sidebar-g2-rail-open", true, false);
}

#[test]
fn sidebar_g2_rail_collections_folded() {
    g2("sidebar-g2-rail-folded", true, true);
}

#[test]
fn sidebar_collapsed() {
    check("collapsed", &[1.0], |s| {
        let _ = s.update(Message::ToggleSidebar);
        let _ = s.update(Message::Go(Route::Music));
    });
}

#[test]
fn videos_page() {
    check("videos", &[1.0], |s| {
        let _ = s.update(Message::Go(Route::Videos));
    });
}

#[test]
fn settings_appearance() {
    check("settings-appearance", &[1.0, 1.5], |s| {
        let _ = s.update(Message::OpenSettings);
        assert_eq!(s.modal, Modal::Settings(SettingsPage::Appearance));
    });
}

/// AC-TC-5: the Appearance theme grid (9 themes) in a tall window (1440 x 1800 at 2x) and a short
/// one (1280 x 720); goldens `shell-tc5-<w>x<h>-...`, Sapphire LTR and Daylight RTL.
#[test]
fn ac_tc_5_theme_grid_tall_and_short() {
    let cases = [
        (ThemeId::Sapphire, Direction::Ltr),
        (ThemeId::Daylight, Direction::Rtl),
    ];
    for (size, scale) in [
        (Size::new(1440.0, 1800.0), 2.0),
        (Size::new(1280.0, 720.0), 1.0),
    ] {
        let name = format!("tc5-{}x{}", size.width, size.height);
        check_at(&name, size, &cases, &[scale], |s| {
            let _ = s.update(Message::OpenSettings);
        });
    }
}

/// AC-GS-1 / AC-GS-9: the Glass row of Settings › Appearance on its own (the dialog scrolls, the
/// render does not): Tinted is selected by default (Daylight and Sapphire, English and Arabic
/// labels); in OLED, where no choice was made, Smoked is.
fn glass_row(s: &State) -> iced::Element<'_, Message> {
    let card = lucidra_app::view::settings::glass_section(s, None, lucidra_app::i18n::s());
    iced::widget::container(card).padding(24).into()
}

#[test]
fn ac_gs_1_settings_glass_row() {
    if !testing::goldens_comparable() {
        return;
    }
    let size = Size::new(720.0, 200.0);
    let mut cases = Vec::new();
    for (theme, dir) in [
        (ThemeId::Daylight, Direction::Ltr),
        (ThemeId::Daylight, Direction::Rtl),
        (ThemeId::Sapphire, Direction::Ltr),
        (ThemeId::Sapphire, Direction::Rtl),
    ] {
        let s = state(theme, dir);
        assert_eq!(s.glass_style(), lucidra_core::settings::GlassStyle::Tinted);
        let (w, h, px) = testing::render_rgba(|| glass_row(&s), size, 1.0, theme, dir);
        cases.push((
            format!("shell-gs1-glass-{}-{}@1x", theme.id(), dir.id()),
            w,
            h,
            px,
        ));
    }
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    s.settings.appearance.mode = ThemeMode::Oled;
    assert_eq!(s.glass_style(), lucidra_core::settings::GlassStyle::Smoked);
    let (w, h, px) = testing::render_rgba_in(
        || glass_row(&s),
        size,
        1.0,
        &lucidra_kit::themes::OLED,
        Direction::Ltr,
    );
    cases.push(("shell-gs9-glass-oled-ltr@1x".into(), w, h, px));
    lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
    for (name, w, h, px) in cases {
        if let Err(e) = testing::golden::compare_at(&file(&name), "shell", &name, w, h, &px) {
            panic!("{e}");
        }
    }
}

/// The search's results in the left card, in the page list's place, never over the page
/// (ADR 0007, owner 2026-12-06): English matches in the Arabic window too.
#[test]
fn settings_search_in_card() {
    let cases = [
        (ThemeId::Sapphire, Direction::Ltr),
        (ThemeId::Sapphire, Direction::Rtl),
        (ThemeId::Daylight, Direction::Ltr),
    ];
    check_cases("settings-search", &cases, &[1.0], |s| {
        let _ = s.update(Message::OpenSettings);
        let _ = s.update(Message::SettingsSearch("language".into()));
        assert!(s.find.open());
        assert!(s.find.total() >= 1);
    });
}

/// Nothing matches: the empty line in the card, the page list gone.
#[test]
fn settings_search_empty() {
    check_cases(
        "settings-search-none",
        &[(ThemeId::Sapphire, Direction::Ltr)],
        &[1.0],
        |s| {
            let _ = s.update(Message::OpenSettings);
            let _ = s.update(Message::SettingsSearch("zzqx".into()));
            assert!(s.find.open());
            assert_eq!(s.find.total(), 0);
        },
    );
}

#[test]
fn settings_sources() {
    check("settings-sources", &[1.0], |s| {
        let _ = s.update(Message::OpenSettings);
        let _ = s.update(Message::SettingsPage(SettingsPage::Sources));
    });
}

#[test]
fn shortcut_sheet() {
    check("shortcuts", &[1.0], |s| {
        let _ = s.update(Message::ToggleShortcuts);
    });
}

/// ADR 0009: the title bar's free space drags, its window buttons act, the invisible edges
/// resize; in Arabic the window buttons are mirrored to the left (as Windows mirrors an RTL
/// window's caption and GTK an RTL header bar); a maximised window has no edges. A dialog's dim
/// keeps the window buttons. (macOS: native traffic lights, none of Lucidra's.)
#[cfg(not(target_os = "macos"))]
#[test]
fn title_bar_drags_resizes_and_its_buttons_act() {
    use iced::Point;
    use lucidra_kit::testing::shot;
    let at = |s: &State, x: f32, y: f32| -> Vec<String> {
        let messages = shot::click(lucidra_app::view::view(s), SIZE, Point::new(x, y));
        messages.iter().map(|m| format!("{m:?}")).collect()
    };
    let is = |got: Vec<String>, want: &str| assert_eq!(got, [want], "{want}");
    let caption = |c: &str| format!("Chrome(Caption({c}))");
    let resize = |d: &str| format!("Chrome(Resize({d}))");
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    // the window buttons at the right, 8 px in: close, maximise, minimise (40 px each, 2 apart)
    is(at(&s, 1250.0, 24.0), &caption("Close"));
    is(at(&s, 1208.0, 24.0), &caption("Maximise"));
    is(at(&s, 1166.0, 24.0), &caption("Minimise"));
    // the free space and the mark / name drag
    is(at(&s, 300.0, 24.0), &caption("Drag"));
    is(at(&s, 1000.0, 24.0), &caption("Drag"));
    is(at(&s, 20.0, 24.0), &caption("Drag"));
    // AC-SR-1 / AC-SA2-1: a click on the search pill opens the search window and does not drag
    is(at(&s, 640.0, 24.0), "OpenSearch");
    // the edges and corners
    is(at(&s, 2.0, 400.0), &resize("West"));
    is(at(&s, 1277.0, 400.0), &resize("East"));
    is(at(&s, 640.0, 2.0), &resize("North"));
    is(at(&s, 640.0, 797.0), &resize("South"));
    is(at(&s, 2.0, 2.0), &resize("NorthWest"));
    is(at(&s, 1277.0, 797.0), &resize("SouthEast"));
    // Arabic: the window buttons at the left, close outermost
    let ar = state(ThemeId::Sapphire, Direction::Rtl);
    is(at(&ar, 30.0, 24.0), &caption("Close"));
    is(at(&ar, 114.0, 24.0), &caption("Minimise"));
    is(at(&ar, 1260.0, 24.0), &caption("Drag"));
    // maximised: no edges
    let _ = s.update(Message::Maximized(SIZE, true));
    assert!(at(&s, 2.0, 400.0).is_empty());
    is(at(&s, 1208.0, 24.0), &caption("Maximise"));
    // a dialog open: its dim does not drag, the window buttons still act
    let _ = s.update(Message::OpenSettings);
    is(at(&s, 1250.0, 24.0), &caption("Close"));
    assert!(!at(&s, 300.0, 24.0).contains(&caption("Drag")));
    lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
    lucidra_kit::dir::set_default(false);
}

/// The kit render's queue (`lucidra-design` mock A2): title, artist, album, seconds.
const QUEUE: [(&str, &str, &str, u32); 12] = [
    ("Low Tide", "Nadia Haddad", "Coastlines", 214),
    ("سهر الليالي", "فرقة الطريق", "مدن", 247),
    ("Glass Harbour", "Nadia Haddad", "Coastlines", 198),
    ("Night Market", "The Northern Line", "Lanterns", 263),
    ("على البال", "ليلى منصور", "رسائل", 231),
    ("Paper Planes", "Ola & the Tides", "Small Hours", 189),
    ("Desert Bloom", "Karim Aziz", "Wadi", 305),
    ("Saltwater", "Nadia Haddad", "Coastlines", 222),
    ("يا بحر", "ليلى منصور", "رسائل", 276),
    ("Afterglow", "The Northern Line", "Lanterns", 241),
    ("Static Bloom", "Ola & the Tides", "Small Hours", 207),
    ("Long Way Home", "Karim Aziz", "Wadi", 318),
];

/// The design render's cover seed per album.
fn seed(album: &str) -> u64 {
    match album {
        "Coastlines" => 21,
        "مدن" => 23,
        "Lanterns" => 24,
        "رسائل" => 25,
        "Small Hours" => 26,
        _ => 27,
    }
}

/// The player as the design render shows it: the twelve tracks, the third playing at 1:12,
/// shuffle off, repeat all, the heart on, volume 72.
fn playing(s: &mut State) {
    use lucidra_app::player::{Msg, RowArt, Track};
    use lucidra_kit::testing::mock::{self, Scene};
    use lucidra_player::tags::{Art, Tags};
    let p = &mut s.player;
    p.queue
        .add(QUEUE.iter().map(|(title, artist, album, secs)| {
            let path = PathBuf::from(format!("/music/{album}/{title}.flac"));
            let mut t = Track::new(path);
            t.tagged(Tags {
                title: Some(title.to_string()),
                artist: Some(artist.to_string()),
                album: Some(album.to_string()),
                seconds: Some(f64::from(*secs)),
                year: Some(2025),
                codec: Some("FLAC"),
                bit_depth: Some(24),
                sample_rate: Some(96_000),
                gain_album: Some(-6.2),
                art: Some(Art::Folder(format!("/music/{album}/cover.jpg").into())),
                ..Tags::default()
            });
            t
        }));
    p.queue.set_repeat(lucidra_player::Repeat::All);
    p.queue.play(2);
    let path = p.queue.get(2).unwrap().path.clone();
    s.settings.player.volume = 72;
    let _ = s.update(Message::Player(Msg::Engine(
        lucidra_player::Event::Started {
            path: path.clone(),
            duration: Some(198.0),
        },
    )));
    s.player.paused = false;
    s.player.position = 72.0;
    // the waveform, as the worker would hand it over (a music-like envelope, 84 bars)
    let peaks: Vec<u8> = (0..84u32)
        .map(|i| {
            let wave =
                ((i as f32 * 0.55).sin() * 0.35 + (i as f32 * 0.13).sin() * 0.4 + 0.25).abs();
            (wave.min(1.0) * 255.0) as u8
        })
        .collect();
    let _ = s.update(Message::Player(Msg::Wave(path.clone(), Some(peaks))));
    // the covers, as the cover worker would hand them over (mean colour = the stage's tint)
    for (_, _, album, _) in QUEUE {
        let px = mock::rgba(Scene::Abstract, 32, 32, seed(album));
        let n = (px.len() / 4) as f32;
        let sum = px.chunks(4).fold([0f32; 3], |a, p| {
            [
                a[0] + f32::from(p[0]),
                a[1] + f32::from(p[1]),
                a[2] + f32::from(p[2]),
            ]
        });
        let tint =
            iced::Color::from_rgb(sum[0] / n / 255.0, sum[1] / n / 255.0, sum[2] / n / 255.0);
        let key = format!("/music/{album}/cover.jpg");
        let row = RowArt {
            row: mock::handle(Scene::Abstract, 80, 80, seed(album)),
            tint,
        };
        let stage = mock::handle(Scene::Abstract, 720, 720, seed(album));
        let _ = s.update(Message::Player(Msg::Cover(key, Some((row, stage)))));
    }
    // the stage image is kept for the current track only: ask for it last
    let key = "/music/Coastlines/cover.jpg".to_string();
    let row = s.player.row_art(&key).cloned().unwrap();
    let stage = mock::handle(Scene::Abstract, 720, 720, seed("Coastlines"));
    let _ = s.update(Message::Player(Msg::Cover(key, Some((row, stage)))));
}

/// Owner 2026-12-12: the Music page is Recently played until the music library exists: the
/// songs last played, newest first (cover, title, artist, the day), with the floating pill of
/// what plays now over the page.
#[test]
fn owner_2026_12_12_music_recently_played() {
    check("music-recent", &[1.0], |s| {
        let _ = s.update(Message::Go(Route::Music));
        playing(s);
        recently_played(s);
    });
}

/// Owner 2026-12-12: nothing played yet: the empty state.
#[test]
fn owner_2026_12_12_music_recently_played_empty() {
    check("music-recent-empty", &[1.0], |s| {
        let _ = s.update(Message::Go(Route::Music));
    });
}

/// Recently played: the queue's songs, played over the last days (a fixed today), their covers
/// as the cover worker would hand them over.
fn recently_played(s: &mut State) {
    use lucidra_app::player::{Msg, RowArt};
    use lucidra_kit::testing::mock::{self, Scene};
    const TODAY: i64 = 20_430;
    s.library.today = TODAY;
    s.settings.player.recent = (QUEUE.iter().enumerate())
        .map(|(i, (title, artist, album, _))| {
            let cover = format!("/music/{album}/cover.jpg");
            lucidra_core::settings::Played {
                path: format!("/music/{album}/{title}.flac"),
                title: title.to_string(),
                artist: (i != 5).then(|| artist.to_string()),
                at: (TODAY - [0, 0, 0, 1, 1, 2, 4, 6, 9, 30, 200, 400][i]) * 86_400 + 3_600,
                cover: (i != 7).then(|| cover.clone()),
                embedded: false,
                cover_key: (i != 7).then_some(cover),
            }
        })
        .collect();
    for (_, _, album, _) in QUEUE {
        let key = format!("/music/{album}/cover.jpg");
        let row = RowArt {
            row: mock::handle(Scene::Abstract, 80, 80, seed(album)),
            tint: iced::Color::BLACK,
        };
        let stage = mock::handle(Scene::Abstract, 80, 80, seed(album));
        let _ = s.update(Message::Player(Msg::Cover(key, Some((row, stage)))));
    }
    // (the covers fade in as they arrive: the golden is the settled page)
    let _ = s.update(Message::Tick(s.now + std::time::Duration::from_secs(2)));
}

/// AC-AUDIO-7, superseded by AC-FP-2: under another page the song is the floating pill, not a
/// docked bar (`NowPlayingStudy.dc.html` frame 2).
#[test]
fn ac_audio_7_ac_fp_2_pill_on_a_page() {
    check("fp-pill-page", &[1.0], |s| {
        let _ = s.update(Message::Go(Route::Videos));
        playing(s);
        settle(s);
    });
}

/// The playing song in the library, with a heart (AC-SH-1).
fn in_library(s: &mut State) {
    use lucidra_library::catalog::{Catalog, Dir, Item};
    let path = s.player.current().expect("a song plays").path.clone();
    let name = path.file_name().expect("a file").into();
    let item = Item {
        id: [1; 32],
        kind: lucidra_library::kind::Kind::Audio,
        dir: 0,
        name,
        size: 10,
        width: 0,
        height: 0,
        date: 0,
        modified: 0,
        duration_ms: 198_000,
        favorite: true,
        file: 0,
    };
    s.library.show(Catalog {
        roots: vec![lucidra_library::db::Root {
            id: 1,
            path: path.parent().expect("a folder").into(),
            added_at: 0,
            last_scan_at: Some(0),
        }],
        root_dirs: vec![0],
        dirs: vec![Dir {
            root: 0,
            parent: None,
            name: Default::default(),
            children: vec![],
            items: vec![0],
            total: 1,
            bytes: 10,
        }],
        audio: 1,
        items: vec![item],
        ..Catalog::default()
    });
}

/// AC-FP-7: the song's expanded view — the whole window like the Viewer: the art on the stage,
/// the top bar and the floating song controls card (owner change 2026-12-07; rev 4 frame 5).
#[test]
fn ac_fp_7_song_view() {
    use lucidra_app::current::Msg as C;
    use lucidra_kit::float_player::Press;
    check("fp-song", &[1.0], |s| {
        let _ = s.update(Message::Go(Route::Videos));
        playing(s);
        in_library(s);
        s.settings.player.panel = true;
        let _ = s.update(Message::Current(C::Press(Press::Expand)));
        settle(s);
    });
}

/// Owner 2026-12-15 (boards `SongView-Approved-M12-*`): the wide song view is the cover with its
/// words at the start and the Up next / Info column at the end, inside the layout (tabs, no
/// float); the cover's backdrop is washed with its colour. Goldens: Up next (`fp-song`) and Info.
#[test]
fn ac_fp_8_song_view_info_tab() {
    use lucidra_app::current::{Msg as C, Tab};
    use lucidra_kit::float_player::Press;
    check("fp-song-info", &[1.0], |s| {
        let _ = s.update(Message::Go(Route::Videos));
        playing(s);
        s.settings.player.panel = true;
        let _ = s.update(Message::Current(C::Press(Press::Expand)));
        // (the column is open: Info switches the tab)
        let _ = s.update(Message::Current(C::ShowTab(Tab::Info)));
        settle(s);
    });
}

/// The narrow song view (under 1000 px): the column is the floating sheet over the centred cover.
#[test]
fn ac_fp_8_song_view_with_the_sheet_narrow() {
    use lucidra_app::current::Msg as C;
    use lucidra_kit::float_player::Press;
    let cases: Vec<(ThemeId, Direction)> = ThemeId::ALL
        .into_iter()
        .flat_map(|t| Direction::ALL.map(|d| (t, d)))
        .collect();
    check_at(
        "fp-song-sheet-narrow",
        Size::new(720.0, 600.0),
        &cases,
        &[1.0],
        |s| {
            s.window_size = Size::new(720.0, 600.0);
            let _ = s.update(Message::Go(Route::Videos));
            playing(s);
            let _ = s.update(Message::Current(C::Press(Press::Expand)));
            let _ = s.update(Message::Current(C::Panel));
            settle(s);
        },
    );
}

/// Owner 2026-12-15: switching the tabs never moves the cover: everything left of the column is
/// the same pixel for pixel on Up next and on Info (wide window; LTR and RTL).
#[test]
fn owner_2026_12_15_song_column_tabs_leave_the_cover_alone() {
    use lucidra_app::current::{Msg as C, Tab};
    use lucidra_kit::float_player::Press;
    for dir in Direction::ALL {
        let draw = |tab: Tab| {
            let mut s = state(ThemeId::Sapphire, dir);
            let _ = s.update(Message::Go(Route::Videos));
            playing(&mut s);
            s.settings.player.panel = true;
            let _ = s.update(Message::Current(C::Press(Press::Expand)));
            let _ = s.update(Message::Current(C::Tab(tab)));
            settle(&mut s);
            testing::render_rgba(
                || lucidra_app::view::view(&s),
                SIZE,
                1.0,
                ThemeId::Sapphire,
                dir,
            )
            .2
        };
        let (a, b) = (draw(Tab::UpNext), draw(Tab::Info));
        assert_ne!(a, b, "the tabs differ");
        let w = SIZE.width as usize;
        // (the column starts at 640 of 1280 at the start side; the cover's block ends at 600)
        let bad = (0..SIZE.height as usize)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let left = match dir {
                    Direction::Ltr => x < 600,
                    Direction::Rtl => x >= w - 600,
                };
                let i = (y * w + x) * 4;
                // (the bottom controls and the top bar are not the cover's: their tab buttons
                // light up)
                left && y > 90 && y < 650 && a[i..i + 3] != b[i..i + 3]
            })
            .count();
        assert_eq!(bad, 0, "{dir:?}: {bad} px of the cover's side moved");
    }
}

/// AC-FP-7 / -9 / -10: the song view opens from the pill, Ctrl+Shift+P and Esc close it (the
/// panel first), the keys act while it shows; the panel's state is remembered.
#[test]
fn ac_fp_9_song_view_keys_and_esc_order() {
    use lucidra_app::current::Msg as C;
    let mut s = State::new(Settings::default());
    // (narrow: the Up next / Info sheet floats; wide, the column is in the layout)
    s.window_size = Size::new(720.0, 600.0);
    let _ = s.update(Message::Go(Route::Videos));
    playing(&mut s);
    assert!(s.float_shown().is_some() && !s.expanded());
    let _ = s.update(Message::Current(C::Toggle));
    assert!(
        s.song_expanded() && s.float_shown().is_none(),
        "one transport on screen"
    );
    let _ = s.update(Message::Current(C::Panel));
    assert!(s.settings.player.panel);
    let _ = s.update(Message::Escape);
    assert!(
        s.song_expanded() && !s.settings.player.panel,
        "Esc closes the panel first"
    );
    let _ = s.update(Message::Escape);
    assert!(!s.expanded() && s.float_shown().is_some(), "then the view");
    // Back collapses too
    let _ = s.update(Message::Current(C::Toggle));
    let _ = s.update(Message::Back);
    assert!(!s.expanded());
}

/// AC-AUDIO-8: Settings › Player.
#[test]
fn ac_audio_8_settings_player() {
    check("settings-player", &[1.0], |s| {
        let _ = s.update(Message::OpenSettings);
        let _ = s.update(Message::SettingsPage(SettingsPage::Player));
    });
}

/// AC-UXF-4 (review): Settings › Viewer, with "Loop at the folder's ends" and "Lock zoom".
#[test]
fn ac_uxf_4_settings_viewer() {
    check("settings-viewer", &[1.0], |s| {
        let _ = s.update(Message::OpenSettings);
        let _ = s.update(Message::SettingsPage(SettingsPage::Viewer));
    });
}

/// AC-AUDIO-10: libmpv missing — the error card on the stage, the details folded.
#[test]
fn ac_audio_10_libmpv_missing_card() {
    use lucidra_app::player::Msg;
    use lucidra_player::mpv::Error;
    check_cases(
        "now-playing-missing",
        &[
            (ThemeId::Sapphire, Direction::Ltr),
            (ThemeId::Daylight, Direction::Rtl),
        ],
        &[1.0],
        |s| {
            let _ = s.update(Message::Go(Route::Music));
            playing(s);
            let _ = s.update(Message::Player(Msg::Started(Err(Error::Missing(
                "libmpv.so.2: cannot open shared object file".into(),
            )))));
        },
    );
}

/// AC-POLISH-9: one dim behind every dialog in all 8 themes, black 55 % (the Settings frame and
/// the kit's dialogs alike); a dark theme's dialog card keeps a white 10 % edge, a light one none.
#[test]
fn ac_polish_9_one_dim_for_every_dialog_and_theme() {
    use lucidra_kit::themes::{self, THEMES};
    let black = iced::Color::from_rgba(0.0, 0.0, 0.0, 0.55);
    assert_eq!(lucidra_kit::tokens::fixed::MODAL_DIM, black);
    for t in THEMES {
        themes::set(t);
        assert_eq!(lucidra_app::view::scrim(), black, "{}", t.id);
        // AC-UXF-10: no dialog has an edge (tone parts it)
        assert!(themes::dialog_edge().is_none(), "{}", t.id);
        let card = lucidra_kit::modal::card_style(12.0);
        assert_eq!(card.border.width, 0.0, "{}", t.id);
    }
    themes::set(&themes::SAPPHIRE);
}

/// The entrances (PANEL, 200 ms) run to their end, as the first frames after them draw.
fn settle(s: &mut State) {
    let later = std::time::Instant::now() + std::time::Duration::from_secs(1);
    let _ = s.update(lucidra_app::app::Message::Current(
        lucidra_app::current::Msg::Frame(later),
    ));
}

/// Review (narrow window): the pill drops parts in order and never overlaps — play and × stay —
/// at 700, 500 and 400 px, in LTR and RTL (Daylight; Sapphire at 400).
#[test]
fn review_narrow_pill_layout() {
    for (w, h) in [(700.0, 500.0), (500.0, 400.0), (400.0, 300.0)] {
        let size = Size::new(w, h);
        let cases: Vec<(ThemeId, Direction)> = match w < 450.0 {
            true => vec![
                (ThemeId::Daylight, Direction::Ltr),
                (ThemeId::Daylight, Direction::Rtl),
                (ThemeId::Sapphire, Direction::Rtl),
            ],
            false => vec![
                (ThemeId::Daylight, Direction::Ltr),
                (ThemeId::Daylight, Direction::Rtl),
            ],
        };
        check_at(&format!("fp-narrow-{w}"), size, &cases, &[1.0], |s| {
            s.window_size = size;
            let _ = s.update(Message::Go(Route::Videos));
            playing(s);
            settle(s);
        });
    }
}

/// Review (nit): with no cover art the song view shows a visible tile in both themes.
#[test]
fn review_song_view_without_art() {
    use lucidra_app::current::Msg as C;
    use lucidra_kit::float_player::Press;
    check_cases(
        "fp-song-no-art",
        &[
            (ThemeId::Sapphire, Direction::Ltr),
            (ThemeId::Daylight, Direction::Rtl),
        ],
        &[1.0],
        |s| {
            let _ = s.update(Message::Go(Route::Videos));
            playing(s);
            s.player.stage_art = None;
            let _ = s.update(Message::Current(C::Press(Press::Expand)));
            settle(s);
        },
    );
}

/// The other Settings pages, for comparison with their approved boards (ADR 0007,
/// design/canvas/SettingsModal-*.dc.html).
#[test]
fn settings_other_pages() {
    for (name, page) in [
        ("settings-general", SettingsPage::General),
        ("settings-library", SettingsPage::Library),
        ("settings-shortcuts", SettingsPage::Shortcuts),
        ("settings-network", SettingsPage::Network),
        ("settings-about", SettingsPage::About),
    ] {
        check(name, &[1.0], move |s| {
            let _ = s.update(Message::OpenSettings);
            let _ = s.update(Message::SettingsPage(page));
        });
    }
}

/// AC-SET-9 / AC-ABOUT-6: the four built pages in OLED (English and Arabic, 1x), and About with the
/// licence text and the credits open (About itself in all three themes: `settings_other_pages`).
#[test]
fn settings_pages_oled_and_licence() {
    for (name, page) in [
        ("settings-general", SettingsPage::General),
        ("settings-shortcuts", SettingsPage::Shortcuts),
        ("settings-network", SettingsPage::Network),
        ("settings-about", SettingsPage::About),
    ] {
        check_oled(name, move |s| {
            let _ = s.update(Message::OpenSettings);
            let _ = s.update(Message::SettingsPage(page));
        });
    }
}

/// AC-SA2-2: the search window against `design/canvas/Search-Approved-A2*.dc.html`: the bar idle
/// (before), the window open with an empty field, and with recent searches. Daylight and
/// Sapphire, LTR and RTL, then OLED. Files `shell-search-a2-<idle|open|recent>-...`.
fn recents(s: &mut State) {
    s.settings.general.recent_searches = [
        "beach 2024",
        "artist:Leo Rojas",
        "screenshots",
        "type:video year:2025",
        "Joji",
    ]
    .map(String::from)
    .to_vec();
}

fn search_open(s: &mut State) {
    let _ = s.update(Message::FocusSearch);
    assert_eq!(s.modal, Modal::Search);
}

#[test]
fn ac_sa2_2_search_window_goldens() {
    check("search-a2-idle", &[1.0], |_| {});
    check("search-a2-open", &[1.0], search_open);
    check("search-a2-recent", &[1.0], |s| {
        recents(s);
        search_open(s);
    });
    check_oled("search-a2-idle", |_| {});
    check_oled("search-a2-open", search_open);
    check_oled("search-a2-recent", |s| {
        recents(s);
        search_open(s);
    });
}

/// The Latin-script languages (AC-LL-6, owner 2026-12-16): Settings > General in German (the
/// longest words) and French at 1280 x 800, Daylight and Sapphire, LTR. Files:
/// `shell-ll-general-<code>-<theme>-ltr@1x.png`. (Not at the narrowest window: there every
/// `setting_row` loses its text in English too, a separate bug.)
#[test]
fn ac_ll_6_settings_general_in_german_and_french() {
    let cases = [
        (ThemeId::Daylight, Direction::Ltr),
        (ThemeId::Sapphire, Direction::Ltr),
    ];
    for code in ["de", "fr"] {
        check_cases(&format!("ll-general-{code}"), &cases, &[1.0], |s| {
            s.settings.appearance.language = code.into();
            let _ = s.update(Message::OpenSettings);
            let _ = s.update(Message::SettingsPage(SettingsPage::General));
            assert_eq!(s.modal, Modal::Settings(SettingsPage::General));
        });
    }
}

/// AC-LL-7: the language list on Settings > General, open (a click on its opener): each language
/// by its own name, the current one marked, the list scrolling past ten rows; Daylight LTR and
/// Sapphire RTL. Files: `shell-ll-dropdown-open-<theme>-<dir>@1x.png`.
#[test]
fn ac_ll_7_language_dropdown_open() {
    if !testing::goldens_comparable() {
        return;
    }
    let update = std::env::var_os("LUCIDRA_UPDATE_GOLDEN").is_some();
    // (the opener, as the closed page draws it: the control column at the row's end)
    for (theme, dir, x) in [
        (ThemeId::Daylight, Direction::Ltr, 944.0),
        (ThemeId::Sapphire, Direction::Rtl, 336.0),
    ] {
        let mut s = state(theme, dir);
        let _ = s.update(Message::OpenSettings);
        let _ = s.update(Message::SettingsPage(SettingsPage::General));
        let before = lucidra_kit::themes::base();
        lucidra_kit::themes::set(theme.theme());
        let _dir = lucidra_kit::dir::scope(dir.is_rtl());
        let at = iced::Point::new(x, 362.0);
        let px = testing::shot::after_clicks(|| lucidra_app::view::view(&s), SIZE, &[at]);
        lucidra_kit::themes::set(before);
        let name = format!("shell-ll-dropdown-open-{}-{}@1x", theme.id(), dir.id());
        let (w, h) = (SIZE.width as u32, SIZE.height as u32);
        match update {
            true => testing::write_png(&file(&name), w, h, &px).unwrap(),
            false => testing::golden::compare_at(&file(&name), "shell", &name, w, h, &px).unwrap(),
        }
    }
}

// ---- the wide song view: one centred group, and the Up next button toggles the column ----

/// The song expanded in a `size` window with the column open or closed.
fn expanded_wide(theme: ThemeId, dir: Direction, size: Size, open: bool) -> State {
    let mut s = state(theme, dir);
    expand_wide(&mut s, size, open);
    s
}

fn expand_wide(s: &mut State, size: Size, open: bool) {
    use lucidra_app::current::Msg as C;
    use lucidra_kit::float_player::Press;
    s.window_size = size;
    let _ = s.update(Message::Go(Route::Videos));
    playing(s);
    s.settings.player.panel = open;
    let _ = s.update(Message::Current(C::Press(Press::Expand)));
    settle(s);
}

fn draw(s: &State, size: Size, dir: Direction) -> Vec<u8> {
    testing::render_rgba(
        || lucidra_app::view::view(s),
        size,
        1.0,
        ThemeId::Sapphire,
        dir,
    )
    .2
}

/// The same song with no cover (the note tile), to find where the cover is by what changes.
fn without_cover(s: &mut State) {
    let mut w = s.stage.value().clone().expect("the song's words");
    w.art = None;
    s.stage = lucidra_kit::anim::Crossfade::pages(Some(w), s.now);
}

/// The x range (min, max + 1) of the pixels that differ between two renders, over the stage's
/// rows (clear of the top bar and the controls card).
fn diff_x(a: &[u8], b: &[u8], size: Size) -> Option<(usize, usize)> {
    let (w, h) = (size.width as usize, size.height as usize);
    let xs = (h / 8..h * 3 / 4).flat_map(|y| (0..w).map(move |x| (x, y)));
    let xs = xs.filter(|&(x, y)| a[(y * w + x) * 4..][..3] != b[(y * w + x) * 4..][..3]);
    xs.fold(None, |r, (x, _)| match r {
        None => Some((x, x + 1)),
        Some((lo, hi)) => Some((lo.min(x), hi.max(x + 1))),
    })
}

/// (the cover's x range, the column's x range) in the open wide view, found by what changes
/// when the cover goes and when the tab changes.
fn extents(size: Size, dir: Direction) -> ((usize, usize), (usize, usize)) {
    use lucidra_app::current::{Msg as C, Tab};
    let mut s = expanded_wide(ThemeId::Sapphire, dir, size, true);
    let base = draw(&s, size, dir);
    let mut bare = expanded_wide(ThemeId::Sapphire, dir, size, true);
    without_cover(&mut bare);
    let cover = diff_x(&base, &draw(&bare, size, dir), size).expect("the cover shows");
    let _ = s.update(Message::Current(C::Tab(Tab::Info)));
    settle(&mut s);
    let col = diff_x(&base, &draw(&s, size, dir), size).expect("the tabs differ");
    (cover, col)
}

/// AC-SWT-1: wide + open: the column is capped (520) and the group (cover + column) is centred
/// in the window, at 2000 x 1000 and at the board's 1280 x 800 (LTR and RTL).
#[test]
fn ac_swt_1_wide_open_group_is_centred_and_the_column_capped() {
    for size in [Size::new(2000.0, 1000.0), Size::new(1280.0, 800.0)] {
        for dir in Direction::ALL {
            let (cover, col) = extents(size, dir);
            let w = size.width as usize;
            let (lo, hi) = (cover.0.min(col.0), cover.1.max(col.1));
            assert!(
                col.1 - col.0 <= 520,
                "{size:?} {dir:?}: column {col:?} over the cap"
            );
            // (the column's rows end a little inside the column: a few px of slack)
            let (left, right) = (lo, w - hi);
            assert!(
                left.abs_diff(right) <= 40,
                "{size:?} {dir:?}: margins {left} / {right} (cover {cover:?}, column {col:?})"
            );
        }
    }
}

/// AC-SWT-2: in the wide song view the Up next / Info buttons toggle the column (remembered),
/// as the narrow sheet: the same tab closes it, a closed column opens on the tab, the other
/// tab switches.
#[test]
fn ac_swt_2_buttons_toggle_the_wide_column() {
    use lucidra_app::current::{Msg as C, Tab};
    let mut s = expanded_wide(
        ThemeId::Sapphire,
        Direction::Ltr,
        Size::new(2000.0, 1000.0),
        true,
    );
    assert!(s.song_wide() && s.song_expanded());
    let press = |s: &mut State, tab| {
        let _ = s.update(Message::Current(C::ShowTab(tab)));
    };
    // (open on Up next) Up next again: closed
    s.current.tab = Tab::UpNext;
    press(&mut s, Tab::UpNext);
    assert!(!s.settings.player.panel);
    // closed: Info opens the column on Info
    press(&mut s, Tab::Info);
    assert!(s.settings.player.panel && s.current.tab == Tab::Info);
    // open on Info: Up next switches the tab, stays open
    press(&mut s, Tab::UpNext);
    assert!(s.settings.player.panel && s.current.tab == Tab::UpNext);
    // Info again after closing: closes
    press(&mut s, Tab::UpNext);
    assert!(!s.settings.player.panel);
}

/// AC-SWT-3: wide + closed: the cover alone, centred in the window (LTR and RTL, 2000 and 1280).
#[test]
fn ac_swt_3_wide_closed_cover_is_centred() {
    for size in [Size::new(2000.0, 1000.0), Size::new(1280.0, 800.0)] {
        for dir in Direction::ALL {
            let s = expanded_wide(ThemeId::Sapphire, dir, size, false);
            let mut bare = expanded_wide(ThemeId::Sapphire, dir, size, false);
            without_cover(&mut bare);
            let cover = diff_x(&draw(&s, size, dir), &draw(&bare, size, dir), size)
                .expect("the cover shows");
            let w = size.width as usize;
            let (left, right) = (cover.0, w - cover.1);
            assert!(
                left.abs_diff(right) <= 4,
                "{size:?} {dir:?}: cover {cover:?} margins {left} / {right}"
            );
        }
    }
}

/// AC-SWT-4 (goldens): the wide song view at 1920 x 1080, open and closed, Daylight + Sapphire,
/// LTR + RTL. (The narrow behaviour is covered by `ac_fp_8_song_view_with_the_sheet_narrow` and
/// `ac_fp_9_song_view_keys_and_esc_order`, unchanged.)
#[test]
fn ac_swt_4_goldens_wide_open_and_closed() {
    let cases: Vec<(ThemeId, Direction)> = ThemeId::ALL
        .into_iter()
        .flat_map(|t| Direction::ALL.map(|d| (t, d)))
        .collect();
    let size = Size::new(1920.0, 1080.0);
    for (name, open) in [("fp-song-wide-open", true), ("fp-song-wide-closed", false)] {
        check_at(name, size, &cases, &[1.0], |s| expand_wide(s, size, open));
    }
}

/// The y range of the pixels that differ between two renders, over the whole stage.
fn diff_y(a: &[u8], b: &[u8], size: Size) -> Option<(usize, usize)> {
    let (w, h) = (size.width as usize, size.height as usize);
    let rows =
        (0..h).filter(|&y| (0..w).any(|x| a[(y * w + x) * 4..][..3] != b[(y * w + x) * 4..][..3]));
    rows.fold(None, |r, y| {
        Some(r.map_or((y, y + 1), |(lo, hi)| (lo.min(y), hi.max(y + 1))))
    })
}

/// AC-SWT-5: the cover sits at the same y with the column open and closed, and the cover
/// (art) is vertically centred in the window's free height, at 1920x1080 and 1280x800 (LTR, RTL).
#[test]
fn ac_swt_5_cover_is_at_the_same_height_open_and_closed() {
    for size in [Size::new(1920.0, 1080.0), Size::new(1280.0, 800.0)] {
        for dir in Direction::ALL {
            let y_of = |open: bool| {
                let s = expanded_wide(ThemeId::Sapphire, dir, size, open);
                let mut bare = expanded_wide(ThemeId::Sapphire, dir, size, open);
                without_cover(&mut bare);
                diff_y(&draw(&s, size, dir), &draw(&bare, size, dir), size).expect("cover")
            };
            let (open, closed) = (y_of(true), y_of(false));
            assert_eq!(open, closed, "{size:?} {dir:?}: cover y differs");
            // (art + title + byline are the block: its centre is the window's, within a few px)
            let art_mid = (open.0 + open.1) as f32 / 2.0;
            let block_mid = art_mid + (16.0 + 24.0 + 4.0 + 16.0) / 2.0;
            assert!(
                (block_mid - size.height / 2.0).abs() <= 8.0,
                "{size:?} {dir:?}: block centre {block_mid}, window {}",
                size.height / 2.0
            );
        }
    }
}

/// AC-SET2-8: Settings v0.2's new goldens (docs/specs/settings-v02.md): General seen from its
/// foot, the update row in each drawn state, the reset confirm card, Player's foot, and
/// Library's Storage. Files `shell-settings-<page>-<what>-<theme>-<dir>@1x.png`.
#[test]
fn ac_set2_8_settings_v02_goldens() {
    use lucidra_app::prefs::UpdateRow;
    use lucidra_app::prefs::updates_row::Why;
    let page = |s: &mut State, p: SettingsPage| {
        let _ = s.update(Message::OpenSettings);
        let _ = s.update(Message::SettingsPage(p));
    };
    let all = [
        (ThemeId::Daylight, Direction::Ltr),
        (ThemeId::Daylight, Direction::Rtl),
        (ThemeId::Sapphire, Direction::Ltr),
        (ThemeId::Sapphire, Direction::Rtl),
    ];
    let end = Some((SETTINGS_PAGE, 1.0e6));
    check_scrolled("settings-general-end", SIZE, &all, &[1.0], end, |s| {
        page(s, SettingsPage::General);
        s.prefs.update_row = UpdateRow::UpToDate {
            checked: 1_765_962_720,
            now: 1_765_962_720 + 3600,
        };
    });
    let rows = [
        (
            "ready",
            UpdateRow::Ready {
                version: "0.3.0".into(),
            },
        ),
        ("checking", UpdateRow::Checking),
        ("offline", UpdateRow::Offline),
        (
            "available",
            UpdateRow::Available {
                version: "0.3.0".into(),
                mb: 48,
                why: Why::Saver,
            },
        ),
    ];
    for (name, row) in rows {
        check_scrolled(
            &format!("settings-general-updates-{name}"),
            SIZE,
            &all,
            &[1.0],
            end,
            |s| {
                page(s, SettingsPage::General);
                s.prefs.update_row = row.clone();
            },
        );
    }
    check_scrolled("settings-general-reset", SIZE, &all, &[1.0], end, |s| {
        page(s, SettingsPage::General);
        let _ = s.update(Message::Prefs(lucidra_app::prefs::Msg::ResetAsk));
    });
    check_scrolled("settings-player-end", SIZE, &all, &[1.0], end, |s| {
        page(s, SettingsPage::Player)
    });
    check_scrolled("settings-library-end", SIZE, &all, &[1.0], end, |s| {
        page(s, SettingsPage::Library)
    });
}

/// A catalog with three library folders (the Library page lists them; the Smart categories section
/// ticks them) and 12,480 photos' worth of nothing: the counts come from `Smart::status`.
fn three_folders() -> lucidra_library::Catalog {
    use lucidra_library::db;
    let d = std::env::temp_dir().join(format!("lucidra-smart-golden-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let (mut w, _) = db::open(&d, db::BUSY).unwrap();
    for p in [
        "/home/amer/Pictures",
        "/media/amer/Phone backup",
        "/mnt/NAS/Media",
    ] {
        w.add_root(std::path::Path::new(p)).unwrap();
    }
    lucidra_library::catalog::load(&db::open_reader(&d).unwrap()).unwrap()
}

/// AC-TAG-12a/b: Settings › Library › Smart categories in every state of its status row (and the
/// confirm card), Daylight and Sapphire, LTR and RTL: the section on its own (the dialog scrolls, the
/// render does not). The boards are `SettingsLibrary-SmartCategories-v02-*`; the differences are
/// listed in the PR.
#[test]
fn ac_tag_12_settings_library_smart_categories() {
    use lucidra_app::smart::Status;
    if !testing::goldens_comparable() {
        return;
    }
    let update = std::env::var_os("LUCIDRA_UPDATE_GOLDEN").is_some();
    let states: [(&str, Status, bool, Option<u64>); 10] = [
        (
            "running",
            Status::Running {
                done: 4210,
                total: 12480,
            },
            false,
            Some(25),
        ),
        (
            "paused",
            Status::Paused {
                done: 4210,
                total: 12480,
            },
            false,
            None,
        ),
        ("loading", Status::Loading, false, None),
        ("done", Status::Done { total: 12480 }, false, None),
        ("error", Status::Unreadable { files: 3 }, false, None),
        (
            "saver",
            Status::Saver {
                done: 4210,
                total: 12480,
            },
            false,
            None,
        ),
        ("off", Status::Off, false, None),
        ("needs-download", Status::NeedsDownload, false, None),
        (
            "downloading",
            Status::Downloading {
                got: 12_000_000,
                total: 31_829_333,
            },
            false,
            None,
        ),
        ("confirm-download", Status::Off, true, None),
    ];
    let mut failed = Vec::new();
    for (name, status, confirm, eta) in states {
        for theme in ThemeId::ALL {
            for dir in Direction::ALL {
                let mut s = state(theme, dir);
                s.library.show(three_folders());
                s.settings.smart.categories = !matches!(status, Status::Off);
                s.library.smart.show(status, confirm, eta);
                // (the download's confirm is the shared confirm card over the window's Settings)
                let (w, h, px) = if confirm {
                    let _ = s.update(Message::OpenSettings);
                    let _ = s.update(Message::SettingsPage(SettingsPage::Library));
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
                let n = format!(
                    "shell-settings-library-smart-{name}-{}-{}@1x",
                    theme.id(),
                    dir.id()
                );
                let path = file(&n);
                if update {
                    testing::write_png(&path, w, h, &px).unwrap();
                } else if let Err(e) = testing::golden::compare_at(&path, "shell", &n, w, h, &px) {
                    failed.push(e.to_string());
                }
            }
        }
    }
    lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Owner, 2026-12-22: Settings has no close button. A press on the dim round the dialog closes
/// it, a press inside it does not, and Esc closes it (LTR and RTL).
#[cfg(not(target_os = "macos"))]
#[test]
fn owner_2026_12_22_settings_closes_on_the_dim_and_esc_without_a_close_button() {
    use iced::Point;
    use lucidra_kit::testing::shot;
    for dir in [Direction::Ltr, Direction::Rtl] {
        let mut s = state(ThemeId::Sapphire, dir);
        let _ = s.update(Message::OpenSettings);
        settle(&mut s);
        let at = |s: &State, x: f32, y: f32| -> Vec<String> {
            shot::click(lucidra_app::view::view(s), SIZE, Point::new(x, y))
                .iter()
                .map(|m| format!("{m:?}"))
                .collect()
        };
        // the dim on both sides of the frame, and below it (the title bar's own buttons stay live)
        for (x, y) in [
            (40.0, 400.0),
            (SIZE.width - 40.0, 400.0),
            (640.0, SIZE.height - 8.0),
        ] {
            assert!(
                at(&s, x, y).iter().any(|m| m == "CloseModal"),
                "{dir:?}: a press on the dim at ({x}, {y}) closes Settings: {:?}",
                at(&s, x, y)
            );
        }
        // inside the dialog: the page and the list keep it open
        for (x, y) in [(640.0, 420.0), (200.0, 600.0)] {
            assert!(
                !at(&s, x, y).iter().any(|m| m == "CloseModal"),
                "{dir:?}: a press inside the dialog at ({x}, {y}) leaves it open"
            );
        }
        let _ = s.update(Message::Escape);
        assert_eq!(s.modal, Modal::None, "{dir:?}: Esc closes Settings");
        let _ = s.update(Message::OpenSettings);
        let _ = s.update(Message::EscapeCaptured);
        assert_eq!(
            s.modal,
            Modal::None,
            "{dir:?}: Esc in the empty search field closes it too"
        );
    }
}

/// AC-PF-13: Settings › Player, further down: the subtitles' look with its preview, the equaliser with
/// its sound, the outputs.
#[test]
fn ac_pf_13_settings_player_further_down() {
    let cases = [
        (ThemeId::Sapphire, Direction::Ltr),
        (ThemeId::Daylight, Direction::Rtl),
    ];
    for (name, down) in [("subtitles", 640.0), ("sound", 1180.0)] {
        let name = format!("settings-player-{name}");
        let to = Some((SETTINGS_PAGE, down));
        check_scrolled(&name, SIZE, &cases, &[1.0], to, |s| {
            s.settings.video.sub_style.colour = lucidra_core::film::SubColour::Yellow;
            s.settings.video.equaliser.on = true;
            s.settings.video.equaliser.preset = lucidra_core::film::Preset::Bass;
            let _ = s.update(Message::OpenSettings);
            let _ = s.update(Message::SettingsPage(SettingsPage::Player));
        });
    }
}

/// AC-PF-12, AC-PF-14, AC-PF-15: the Open button's menu, a link in the search, something held over the
/// window.
#[test]
fn ac_pf_14_the_ways_in_without_a_film() {
    let cases = [
        (ThemeId::Sapphire, Direction::Ltr),
        (ThemeId::Daylight, Direction::Rtl),
    ];
    for (name, route) in [("open-videos", Route::Videos), ("open-music", Route::Music)] {
        check_cases(name, &cases, &[1.0], |s| {
            s.window_size = SIZE;
            let _ = s.update(Message::Go(route));
            // (where the button is drawn, as `anchor::find_one` answers)
            let x = if s.rtl() { 24.0 } else { 1178.0 };
            let b = iced::Rectangle::new(iced::Point::new(x, 86.0), Size::new(78.0, 36.0));
            let _ = s.update(Message::OpenMenuAt(Some(b)));
        });
    }
    check_cases("search-link", &cases, &[1.0], |s| {
        s.window_size = SIZE;
        s.modal = lucidra_app::app::Modal::Search;
        let _ = s.update(Message::Search("https://radio.example.com/live.mp3".into()));
    });
    let page = "https://www.youtube.com/@somebody";
    check_cases("search-page", &cases, &[1.0], |s| {
        s.window_size = SIZE;
        s.modal = lucidra_app::app::Modal::Search;
        let _ = s.update(Message::Search(page.into()));
    });
    check_cases("link-page", &cases, &[1.0], |s| {
        let _ = s.update(Message::Link(lucidra_app::app::links::LinkMsg::Play(
            page.into(),
        )));
    });
    use lucidra_platform::dropped::Held;
    let link = Held::Link("https://example.com/live/coast.m3u8?key=1".into());
    let photos = Held::Files("/p/A day at the beach.jpg".into(), 3);
    for (name, held) in [("drop", link), ("drop-files", photos)] {
        check_cases(name, &cases, &[1.0], |s| {
            s.window_size = SIZE;
            let _ = s.update(Message::DropOver(Some(held.clone())));
            s.now += std::time::Duration::from_secs(2);
        });
    }
}

/// AC-PF-13: the page in the smallest window: every row has its words, and nothing runs out of the dialog.
#[test]
fn ac_pf_13_settings_player_in_a_small_window() {
    let (w, h) = lucidra_core::settings::Window::MIN;
    let small = Size::new(w, h);
    let cases = [(ThemeId::Sapphire, Direction::Ltr)];
    for (name, down) in [("small", 560.0), ("small-sound", 2010.0)] {
        let name = format!("settings-player-{name}");
        let to = Some((SETTINGS_PAGE, down));
        check_scrolled(&name, small, &cases, &[1.0], to, |s| {
            s.window_size = small;
            let _ = s.update(Message::OpenSettings);
            let _ = s.update(Message::SettingsPage(SettingsPage::Player));
        });
    }
}

/// AC-SVC-1 to -7, AC-IMM-4, AC-IMM-10, AC-SYNC-11: Settings › Sources and a service's page, as the approved boards have
/// them: the list, connecting (empty, found, what is wrong, a certificate of its own), choosing, what will change, how
/// it goes, and the question before it leaves.
#[test]
fn ac_svc_the_service_pages() {
    use lucidra_app::servers::{Doing, Leaving, Msg, Pick, Shelfful, Trouble};
    use lucidra_core::settings_servers::{Files, Mode, Server as Saved, ServerKind, What};
    use lucidra_library::mirror::{Bad, Did, Item, Plan, Step, Up, Why};
    use lucidra_sources::immich::{Fault, Rights, Server};
    let cases = [
        (ThemeId::Sapphire, Direction::Ltr),
        (ThemeId::Daylight, Direction::Rtl),
    ];
    let send = |s: &mut State, m: Msg| {
        let _ = s.update(Message::Servers(m));
    };
    let page = |s: &mut State| {
        s.window_size = SIZE;
        let _ = s.update(Message::OpenSettings);
        let _ = s.update(Message::SettingsPage(SettingsPage::Sources));
    };
    let form = |s: &mut State, at: &str, answer: Option<Result<Server, Trouble>>| {
        page(s);
        send(s, Msg::Page(Some(ServerKind::Immich)));
        send(s, Msg::Address(at.into()));
        send(s, Msg::User("sara@example.com".into()));
        send(s, Msg::Key("0123456789".into()));
        s.servers.form.as_mut().unwrap().answer = answer;
    };
    let found = Server {
        version: "4.0.1".into(),
        source: [1; 16],
        user: "Sara".into(),
        photos: 18_302,
        videos: 412,
        songs: 24,
        bytes: 96 << 30,
        room: None,
        rights: Rights {
            download: true,
            upload: true,
            trash: true,
        },
    };
    check_cases("service-connect", &cases, &[1.0], |s| {
        form(s, "photos.example.com", None);
    });
    check_cases("service-tested", &cases, &[1.0], |s| {
        form(s, "photos.example.com", Some(Ok(found.clone())));
    });
    check_cases("service-wrong", &cases, &[1.0], |s| {
        let wrong = Trouble::Server(Fault::WrongKey);
        form(s, "http://photos.example.com", Some(Err(wrong)));
    });
    check_cases("service-key", &cases[..1], &[1.0], |s| {
        form(s, "photos.example.com", None);
        send(s, Msg::ByKey(true));
        s.servers.form.as_mut().unwrap().answer = Some(Err(Trouble::Missing));
    });
    check_cases("service-certificate", &cases, &[1.0], |s| {
        let own = Fault::Certificate {
            print: std::array::from_fn(|i| (i * 41 + 9) as u8),
            changed: false,
        };
        form(s, "https://photos.home", Some(Err(Trouble::Server(own))));
    });
    check_cases("service-music", &cases, &[1.0], |s| {
        page(s);
        send(s, Msg::Page(Some(ServerKind::Music)));
        send(s, Msg::Address("https://music.example.com".into()));
        send(s, Msg::User("sara".into()));
        send(s, Msg::Key("0123456789".into()));
        s.servers.form.as_mut().unwrap().answer = Some(Ok(Server {
            version: "navidrome 0.66.0".into(),
            songs: 4812,
            ..found.clone()
        }));
    });
    let files = Files {
        mode: Mode::Both,
        folders: vec![
            "/home/sara/Pictures".into(),
            "/home/sara/Camera roll".into(),
        ],
        copies: "/home/sara/Pictures/Immich".into(),
        ..Files::default()
    };
    let connected = |s: &mut State, kind: ServerKind, started: bool, files: &Files| {
        page(s);
        s.settings.servers = vec![Saved {
            kind,
            address: "https://photos.example.com".into(),
            source: "01".repeat(16),
            user: "Sara".into(),
            version: "4.0.1".into(),
            upload: kind == ServerKind::Immich,
            started,
            files: files.clone(),
            ..Saved::default()
        }];
        s.servers.set([1; 16], Doing::Nothing);
        s.servers.found = Some(([1; 16], 18_714));
        send(s, Msg::Page(Some(kind)));
    };
    let room = |s: &mut State| send(s, Msg::Room(Some(612 << 30)));
    let look = Files {
        mode: Mode::Look,
        ..files.clone()
    };
    check_cases("service-choose", &cases, &[1.0], |s| {
        connected(s, ServerKind::Immich, false, &look);
    });
    check_cases("service-choose-music", &cases, &[1.0], |s| {
        connected(s, ServerKind::Music, false, &look);
        send(s, Msg::Pick(Pick::Mode(Mode::Copies)));
        send(s, Msg::Pick(Pick::What(What::Chosen)));
        room(s);
        let list = ["Rain", "Morning", "بحر"].map(|n| Shelfful {
            id: n.into(),
            name: n.into(),
            items: 12,
        });
        send(s, Msg::Albums([1; 16], Ok(list.into())));
        send(s, Msg::Pick(Pick::Chosen("Rain".into(), true)));
    });
    let both = |s: &mut State| {
        connected(s, ServerKind::Immich, false, &files);
        room(s);
    };
    check_cases("service-both", &cases, &[1.0], both);
    let below = Some((SETTINGS_PAGE, 560.0));
    check_scrolled("service-both-below", SIZE, &cases, &[1.0], below, both);
    let item = |n: usize| Item {
        id: [n as u8; 16],
        name: format!("IMG_{n:04}.HEIC"),
        folder: "2026/12".into(),
        size: 5_500_000,
        sum: None,
        taken: None,
        favorite: false,
        title: None,
        live: false,
    };
    let plan = || {
        let up = |n: usize| Up {
            path: format!("/p/DSC_{n:04}.jpg").into(),
            size: 16_000_000,
            taken: None,
            favorite: false,
        };
        Plan {
            up: (0..1204).map(up).collect(),
            down: (0..18_390).map(item).collect(),
            same: 324,
            ..Plan::default()
        }
    };
    let preview = |s: &mut State, plan: Plan| {
        connected(s, ServerKind::Immich, false, &files);
        room(s);
        s.servers.preview = Some(lucidra_app::servers::Preview {
            source: [1; 16],
            plan: plan.into(),
            files: files.clone(),
            list: false,
        });
    };
    check_cases("service-preview", &cases, &[1.0], |s| preview(s, plan()));
    check_cases("service-preview-list", &cases, &[1.0], |s| {
        let gone = (0..31).map(|n| format!("/p/old {n}.jpg").into()).collect();
        let drop_here = gone;
        preview(
            s,
            Plan {
                drop_here,
                ..plan()
            },
        );
        send(s, Msg::List(true));
    });
    let step = Step {
        up: 1204,
        up_of: 1204,
        down: 6114,
        down_of: 18_390,
        bad: 2,
    };
    check_cases("service-syncing", &cases, &[1.0], |s| {
        connected(s, ServerKind::Immich, true, &files);
        s.servers.set([1; 16], Doing::Files(step));
    });
    let bad = |name: &str, why| Bad {
        name: name.into(),
        why,
    };
    let did = Did {
        step: Step {
            down: 18_390,
            ..step
        },
        bad: vec![
            bad("IMG_0231.HEIC", Why::Damaged),
            bad("رحلة.jpg", Why::Unreadable),
        ],
        ..Did::default()
    };
    check_cases("service-done", &cases, &[1.0], |s| {
        connected(s, ServerKind::Immich, true, &files);
        s.servers.set_did(&[1; 16], did.clone());
    });
    check_cases("service-left-out", &cases, &[1.0], |s| {
        connected(s, ServerKind::Immich, true, &files);
        s.servers.set_did(&[1; 16], did.clone());
        send(s, Msg::Bad(true));
    });
    check_cases("service-deletes-wait", &cases[..1], &[1.0], |s| {
        connected(s, ServerKind::Immich, true, &files);
        s.servers.set([1; 16], Doing::Waiting(312));
    });
    check_cases("service-leave", &cases, &[1.0], |s| {
        connected(s, ServerKind::Immich, true, &files);
        s.servers.leaving = Some(Leaving {
            source: [1; 16],
            copies: (18_390, 95 << 30),
            trash: false,
        });
    });
    check_cases("service-runs-music", &cases, &[1.0], |s| {
        connected(s, ServerKind::Music, true, &look);
    });
    check_cases("sources-connected", &cases, &[1.0], |s| {
        connected(s, ServerKind::Immich, true, &look);
        send(s, Msg::Page(None));
    });
    check_cases("sources-down", &cases, &[1.0], |s| {
        connected(s, ServerKind::Immich, true, &look);
        let down = Fault::Unreachable(String::new());
        s.servers.set([1; 16], Doing::Failed(down));
        send(s, Msg::Page(None));
    });
}
