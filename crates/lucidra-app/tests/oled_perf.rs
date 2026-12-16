//! AC-OLED-8 (spec `docs/specs/oled-mode.md`): the OLED look costs no more than Sapphire. A whole
//! window (Timeline with the library of the Library tests' kind is not needed: the shell with its
//! sidebar, header and empty state) is drawn on the CPU renderer in each; run with
//! `cargo test --release -p lucidra-app --test oled_perf -- --ignored --nocapture`.

use std::time::Instant;

use iced::Size;
use lucidra_app::app::{Message, State};
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::testing::{self, Direction};
use lucidra_kit::themes::{self, OLED, SAPPHIRE};

const SIZE: Size = Size::new(1280.0, 800.0);

fn frame_ms(s: &State, theme: &'static themes::Theme, n: usize) -> f64 {
    let mut times: Vec<f64> = (0..n)
        .map(|_| {
            let t = Instant::now();
            let _ = testing::render_rgba_in(
                || lucidra_app::view::view(s),
                SIZE,
                1.0,
                theme,
                Direction::Ltr,
            );
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[n / 2]
}

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_oled_8_a_whole_window_frame_in_oled_against_sapphire() {
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Mode(ThemeMode::Dark));
    let sapphire = frame_ms(&s, &SAPPHIRE, 60);
    let _ = s.update(Message::Mode(ThemeMode::Oled));
    let oled = frame_ms(&s, &OLED, 60);
    println!("PERF oled_window_frame_median_ms sapphire {sapphire:.2} oled {oled:.2}");
    assert!(
        oled <= sapphire * 1.25,
        "OLED {oled:.2} ms vs Sapphire {sapphire:.2} ms"
    );
}

/// How many subscriptions the state holds.
fn subscriptions(s: &State) -> usize {
    iced::advanced::subscription::into_recipes(s.subscription()).len()
}

/// AC-OLED-8: switching mode only changes which colours are read: the clock is not left running
/// and the set of subscriptions is the same in OLED, Dark and Light (the event listener); Auto adds
/// only the OS theme's.
#[test]
fn ac_oled_8_a_mode_switch_leaves_nothing_running() {
    let mut s = State::new(Settings::default());
    let mut counts = Vec::new();
    for mode in [
        ThemeMode::Oled,
        ThemeMode::Dark,
        ThemeMode::Light,
        ThemeMode::Auto,
    ] {
        let _ = s.update(Message::Mode(mode));
        assert!(
            !s.animating(),
            "{mode:?}: a mode switch starts no animation"
        );
        counts.push(subscriptions(&s));
    }
    assert_eq!(counts[0], counts[1], "OLED subscribes to what Dark does");
    assert_eq!(counts[1], counts[2]);
    assert_eq!(
        counts[3],
        counts[2] + 1,
        "Auto adds the OS theme, nothing else"
    );
}
