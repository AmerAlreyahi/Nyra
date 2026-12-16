// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-AUDIO-10: without libmpv there is an error, never a panic or an abort (its own test
//! process: the library is looked up once per process).
use lucidra_player::AudioOptions;
use lucidra_player::mpv::{self, Error, Mpv};

#[test]
fn ac_audio_10_a_missing_libmpv_is_an_error_not_a_crash() {
    // SAFETY: set before any thread of this test process reads the environment.
    unsafe { std::env::set_var(mpv::LIBMPV_ENV, "/nowhere/libmpv-missing.so") };
    match mpv::library() {
        Err(Error::Missing(why)) => assert!(why.contains("libmpv-missing"), "{why}"),
        other => panic!("expected Missing, got {:?}", other.map(|_| ())),
    }
    let made = Mpv::new(&AudioOptions::default(), |_| {});
    assert!(matches!(made, Err(Error::Missing(_))));
    // the message the error card folds under "Show details"
    let text = made.err().unwrap().to_string();
    assert!(text.starts_with("libmpv was not found"), "{text}");
}
