// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-TCF-7: the middle of a crossfade, Daylight to Sapphire, English (LTR) and Arabic (RTL):
//! the old frame (a real render of the Daylight window, as the runtime's screenshot would hand
//! it) half faded over the new Sapphire UI. The kit's CPU renderer draws it, so it compares on
//! Linux only, like the shell's goldens. Files:
//! `tests/fixtures/theme-crossfade-daylight-to-sapphire-<ltr|rtl>@1x.png`.
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::Size;
use lucidra_app::app::{Message, SettingsPage, State};
use lucidra_app::look_fade::Shot;
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::testing::{self, Direction};
use lucidra_kit::themes::{DAYLIGHT, SAPPHIRE};

const SIZE: Size = Size::new(1280.0, 800.0);

fn file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.png"))
}

/// The window mid-crossfade: `into` is where the fade has got to, `at` ms after the picture came.
fn mid_fade(dir: Direction, at: u64) -> (u32, u32, Vec<u8>, f32, Vec<u8>) {
    let mut settings = Settings::default();
    settings.appearance.mode = ThemeMode::Light;
    settings.appearance.language = match dir {
        Direction::Ltr => "en".into(),
        Direction::Rtl => "ar".into(),
    };
    let mut s = State::new(settings);
    let _ = s.update(Message::Opened(iced::window::Id::unique()));
    let _ = s.update(Message::OpenSettings);
    let _ = s.update(Message::SettingsPage(SettingsPage::Appearance));
    let t0 = Instant::now() + Duration::from_secs(5);
    let _ = s.update(Message::Tick(t0));
    let _ = s.update(Message::Tick(t0 + Duration::from_secs(3)));
    // the frame the window shows now (Daylight) ...
    let (w, h, old) =
        testing::render_rgba_in(|| lucidra_app::view::view(&s), SIZE, 1.0, &DAYLIGHT, dir);
    // ... then Sapphire, with that frame fading out over it
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let t = s.now + Duration::from_millis(10);
    s.settings.appearance.mode = ThemeMode::Dark;
    let _ = s.update(Message::Tick(t));
    let ticket = s.look_fade.pending().expect("the old frame is asked for");
    let _ = s.update(Message::LookShot(
        ticket,
        Shot::new(w, h, old.clone().into(), 1.0),
        t + Duration::from_millis(2),
    ));
    let _ = s.update(Message::Tick(t + Duration::from_millis(2 + at)));
    let alpha = s.look_fade.show(s.now).map_or(0.0, |(_, a)| a);
    let out = testing::render_rgba_in(|| lucidra_app::view::view(&s), SIZE, 1.0, &SAPPHIRE, dir);
    lucidra_kit::themes::set(&SAPPHIRE);
    (out.0, out.1, out.2, alpha, old)
}

/// The picture is drawn half faded over the new UI (neither the old frame alone nor the new one).
#[test]
fn ac_tcf_7_mid_fade_goldens() {
    for dir in Direction::ALL {
        let (w, h, px, alpha, _) = mid_fade(dir, 45);
        assert!(alpha > 0.2 && alpha < 0.8, "a half-faded picture: {alpha}");
        let (_, _, end, alpha, _) = mid_fade(dir, 400);
        assert_eq!(alpha, 0.0, "nothing left over the UI");
        // the first frame is the old frame itself (opaque): the strips it is drawn in leave no seam
        let (_, _, first, alpha, old) = mid_fade(dir, 0);
        assert!(alpha > 0.99, "{alpha}");
        let off = (first.chunks(4).zip(old.chunks(4)))
            .filter(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 2))
            .count();
        assert!(
            off == 0,
            "{off} pixels of the opaque picture differ from the old frame"
        );
        assert_ne!(px, end, "the picture changes what is drawn");
        if !testing::goldens_comparable() {
            continue;
        }
        let name = format!("theme-crossfade-daylight-to-sapphire-{}@1x", dir.id());
        if let Err(e) = testing::golden::compare_at(&file(&name), "shell", &name, w, h, &px) {
            panic!("{e}");
        }
    }
}
