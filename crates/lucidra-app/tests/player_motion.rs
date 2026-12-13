// SPDX-License-Identifier: GPL-3.0-or-later
//! Mid-motion goldens of the floating player and the song stage (AC-ML-5, AC-ML-8), in a binary
//! of their own (the motion flags are process-wide): the song stage folding into the pill (its
//! copy fading over the library), and the pill leaving after ×. Daylight + Sapphire, LTR + RTL,
//! at 1000 x 640, drawn by the kit's CPU renderer with the GPU's motion state. Compared on
//! Linux only; `LUCIDRA_UPDATE_GOLDEN=1` writes them anew. Files:
//! `tests/fixtures/player-motion-<name>-<theme>-<dir>@1x.png`.
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::Size;
use lucidra_app::app::State;
use lucidra_app::player::Track;
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::testing::{self, Direction, ThemeId};

mod common;
use common::catalog;

const SIZE: Size = Size::new(1000.0, 640.0);

const ALL: [(ThemeId, Direction); 4] = [
    (ThemeId::Daylight, Direction::Ltr),
    (ThemeId::Daylight, Direction::Rtl),
    (ThemeId::Sapphire, Direction::Ltr),
    (ThemeId::Sapphire, Direction::Rtl),
];

/// A library with one song queued ("Glass Harbour"), settled.
fn state(theme: ThemeId, dir: Direction) -> State {
    common::gpu();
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
    s.window_size = SIZE;
    s.library.show(catalog(60));
    let mut t = Track::new("/music/Glass Harbour.flac".into());
    t.title = match dir {
        Direction::Ltr => "Glass Harbour".into(),
        Direction::Rtl => "ميناء الزجاج".into(),
    };
    s.player.queue.add([t]);
    s.player.queue.set_current(0);
    s
}

fn file(name: &str, theme: ThemeId, dir: Direction) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!(
            "player-motion-{name}-{}-{}@1x.png",
            theme.id(),
            dir.id()
        ))
}

fn check(name: &str, prepare: impl Fn(&mut State)) {
    if !testing::goldens_comparable() {
        return;
    }
    let update = std::env::var_os("LUCIDRA_UPDATE_GOLDEN").is_some();
    let mut failed = Vec::new();
    for (theme, dir) in ALL {
        let mut s = state(theme, dir);
        prepare(&mut s);
        common::gpu();
        let (w, h, px) =
            testing::render_rgba(|| lucidra_app::view::view(&s), SIZE, 1.0, theme, dir);
        let path = file(name, theme, dir);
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

/// AC-ML-8 (goldens): the song stage 100 ms into folding (its copy half faded over the library
/// and the pill under it), and the pill 60 ms into leaving after ×.
#[test]
fn ac_ml_8_mid_motion_stage_fold_and_pill_exit() {
    check("fold-mid", |s| {
        let t0 = Instant::now();
        // the stage was up with its chrome; it folds now
        s.fades.song = lucidra_kit::fade::Fader::new(lucidra_kit::motion::CHROME, true, t0);
        s.fades.stage_out = lucidra_kit::fade::Fader::new(lucidra_kit::motion::HERO, true, t0);
        let _ = s.fades.stage_out.set(false, t0);
        s.fades.stage_out.tick(t0 + Duration::from_millis(100));
        s.now = t0 + Duration::from_millis(100);
    });
    check("exit-mid", |s| {
        let t0 = Instant::now();
        // the pill was up; × stopped it
        let g = lucidra_app::view::current::gone(
            s,
            lucidra_app::current::Item::Song,
            lucidra_app::i18n::s(),
        );
        s.current.exit = lucidra_kit::anim::Appear::new(
            lucidra_kit::motion::TOAST_PACE,
            lucidra_kit::motion::TOAST_ENTER,
            t0,
        );
        s.current.exit.show(g, t0);
        s.current.exit.hide(t0 + Duration::from_millis(2000));
        s.settings.player.stopped = true;
        s.now = t0 + Duration::from_millis(2060);
        s.current.now = s.now;
    });
}
