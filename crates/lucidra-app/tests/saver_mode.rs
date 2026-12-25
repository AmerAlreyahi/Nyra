// SPDX-License-Identifier: GPL-3.0-or-later
//! Saver mode on the real flags (spec `saver-mode.md` AC-SAVER-3, AC-SAVER-4): glass and loops
//! follow `saver::active()` through the one `apply()`. One test, in its own process, because it
//! sets the process-wide flags.
use lucidra_app::{Message, State};
use lucidra_core::settings::{SaverMode, Settings};
use lucidra_kit::{glass, motion, spinner};

fn state(mode: SaverMode, reduce_transparency: bool) -> State {
    let mut settings = Settings::default();
    settings.general.saver = mode;
    settings.appearance.reduce_transparency = reduce_transparency;
    State::new(settings)
}

#[test]
fn ac_saver_3_ac_saver_4_glass_goes_flat_and_loops_stop() {
    let mut s = state(SaverMode::Auto, false);
    s.apply();
    assert!(
        glass::enabled() && motion::loops(),
        "normal: glass and loops"
    );
    assert!(!lucidra_app::saver::active());

    // the OS saver turns on: flat, still, through apply() alone
    let _ = s.update(Message::OsSaver(true));
    assert!(lucidra_app::saver::active());
    assert!(!glass::enabled(), "glass is flat in Saver");
    assert!(!motion::loops(), "loops are still in Saver");
    assert_eq!(spinner::opacity(0.5, false), spinner::opacity(0.0, false));
    assert!(
        !s.settings.appearance.reduce_transparency,
        "the user's own Reduce transparency is not written"
    );

    // ... and off again: glass and loops return
    let _ = s.update(Message::OsSaver(false));
    assert!(glass::enabled() && motion::loops());

    // Reduce transparency stays the user's: glass stays off after Saver ends
    let mut s = state(SaverMode::On, true);
    s.refresh_saver();
    assert!(!glass::enabled());
    s.settings.general.saver = SaverMode::Off;
    s.refresh_saver();
    assert!(!glass::enabled(), "Reduce transparency is on");
    assert!(motion::loops());
}
