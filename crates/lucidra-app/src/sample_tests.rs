// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use lucidra_core::settings::Settings;

fn page() -> State {
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::OpenSettings);
    let _ = s.update(Message::SettingsPage(SettingsPage::Player));
    s
}

/// AC-PF-13: the sea is a sound file that never cuts off, swells, and joins its own start.
#[test]
fn ac_pf_13_the_sea_is_a_clean_loop() {
    let wav = sea();
    let samples: Vec<i16> = (wav[44..].as_chunks::<2>().0.iter())
        .map(|b| i16::from_le_bytes(*b))
        .collect();
    assert_eq!(samples.len() as u32, RATE * WAVE * 2);
    assert_eq!(&wav[..4], b"RIFF");
    let loud = |s: &[i16]| {
        s.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>().sqrt() / (s.len() as f64).sqrt()
    };
    let second = RATE as usize;
    let (quiet, breaking) = (
        loud(&samples[..second / 10]),
        loud(&samples[2 * second..3 * second]),
    );
    assert!(breaking > 2.0 * quiet && quiet > 1.0, "{quiet} {breaking}");
    assert!(
        samples.iter().all(|v| v.unsigned_abs() < 31_500),
        "it is cut off"
    );
    let last = *samples.last().unwrap();
    assert!(
        last.abs_diff(samples[0]) < 3000,
        "a click where it starts again"
    );
}

/// AC-PF-13: Stop, or leaving the page, ends it, also while it is still on its way.
#[test]
fn ac_pf_13_the_sample_ends_with_the_page() {
    let mut s = page();
    let _ = s.update(Message::Sample(Msg::Toggle));
    assert!(s.sample.on);
    let press = s.sample.press;
    let _ = s.update(Message::SettingsPage(SettingsPage::General));
    assert!(!s.sample.on);
    let _ = s.update(Message::SettingsPage(SettingsPage::Player));
    let late = Playing(
        Arc::new(crate::video::tests::Fake::default()),
        Arc::new(Gone("/none".into())),
    );
    let _ = s.update(Message::Sample(Msg::Started(press, Some(late))));
    assert!(
        !s.sample.on && s.sample.playing.is_none(),
        "it came too late"
    );
}

/// AC-PF-13: what the page changes is heard at once, each change told once.
#[test]
fn ac_pf_13_the_sample_follows_the_settings() {
    use crate::video::{Msg as V, Tune};
    let mut s = page();
    let fake = Arc::new(crate::video::tests::Fake::default());
    let _ = s.update(Message::Sample(Msg::Toggle));
    let playing = Playing(fake.clone(), Arc::new(Gone("/none".into())));
    let press = s.sample.press;
    let _ = s.update(Message::Sample(Msg::Started(press, Some(playing))));
    fake.take();
    let bass = Tune::Preset(lucidra_core::film::Preset::Bass);
    let _ = s.update(Message::Video(V::Tune(bass)));
    assert!(fake.take().iter().any(|c| c.starts_with("eq Some")));
    let _ = s.update(Message::Video(V::Tune(Tune::Output("usb".into()))));
    assert!(fake.take().contains(&"audio-device usb".to_string()));
    let _ = s.update(Message::DropOver(None));
    assert!(fake.take().is_empty(), "nothing changed");
}

/// AC-PF-13: against the real libmpv and this computer's own sound, muted: by hand (`--ignored`).
#[test]
#[ignore = "needs a sound card"]
fn ac_pf_13_the_sea_plays_and_the_outputs_are_listed() {
    let options = VideoOptions {
        muted: true,
        ..VideoOptions::default()
    };
    let playing = start(&options, Equaliser::default()).expect("it plays");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let file = playing.1.0.clone();
    assert!(file.exists());
    drop(playing);
    std::thread::sleep(std::time::Duration::from_millis(1000));
    assert!(!file.exists(), "its file is left behind");
    let from = std::time::Instant::now();
    let outputs = mpv::outputs();
    eprintln!(
        "{} outputs in {} ms",
        outputs.len(),
        from.elapsed().as_millis()
    );
    assert!(!outputs.is_empty() && outputs.iter().all(|(n, w)| !n.is_empty() && !w.is_empty()));
}
