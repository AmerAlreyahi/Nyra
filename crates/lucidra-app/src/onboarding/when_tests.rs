// SPDX-License-Identifier: GPL-3.0-or-later
use lucidra_core::settings::{Found, Settings};

use super::when::{Show, decide, parts};

fn done(version: &str) -> Settings {
    let mut s = Settings::default();
    s.onboarding.done = true;
    s.onboarding.last_seen_version = version.into();
    s
}

/// AC-ONBOARD-1d: the table over {no file, file without section, done + same version, done + older
/// version, done + empty version}.
#[test]
fn ac_onboard_1_the_guide_or_what_is_new_or_nothing() {
    let guide = |prefilled| Show::Guide { prefilled };
    let fresh = Settings::default();
    // (a fresh install: no file; the defaults)
    assert_eq!(decide(&Found::Missing, &fresh, "0.1.0"), guide(false));
    // (a file without [onboarding]: the withdrawn first build's; pre-filled)
    assert_eq!(decide(&Found::File, &fresh, "0.1.0"), guide(true));
    assert_eq!(
        decide(&Found::Corrupt("x".into()), &fresh, "0.1.0"),
        guide(false)
    );
    // (done: never by itself, unless the version moved on)
    assert_eq!(decide(&Found::File, &done("0.1.0"), "0.1.0"), Show::Nothing);
    assert_eq!(
        decide(&Found::File, &done("0.1.0"), "0.2.0"),
        Show::WhatsNew {
            from: "0.1.0".into()
        }
    );
    // (never after a fresh install: no version was seen)
    assert_eq!(decide(&Found::File, &done(""), "0.2.0"), Show::Nothing);
    // (a newer version in the file than the running one: a downgrade shows nothing)
    assert_eq!(decide(&Found::File, &done("0.3.0"), "0.2.0"), Show::Nothing);
}

#[test]
fn ac_onboard_10_versions_compare_as_numbers_not_text() {
    assert_eq!(parts("0.10.2"), [0, 10, 2]);
    assert!(parts("0.9.0") < parts("0.10.0"));
    assert_eq!(parts("1.2.3-beta.1+7"), [1, 2, 3]);
    assert_eq!(parts("junk"), [0, 0, 0]);
    assert_eq!(
        decide(&Found::File, &done("0.9.0"), "0.10.0"),
        Show::WhatsNew {
            from: "0.9.0".into()
        }
    );
}
