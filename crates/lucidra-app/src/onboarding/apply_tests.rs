// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::PathBuf;

use lucidra_core::folders::{Found, Standard};
use lucidra_core::settings::Settings;

use super::apply::{commit, finish};
use super::model::{Guide, Row};
use super::steps::Step;

fn guide(settings: &Settings) -> Guide {
    let mut g = Guide::new(settings, true, false);
    let found = |kind, p: &str, ticked| Found {
        kind,
        path: PathBuf::from(p),
        shown: p.into(),
        ticked,
    };
    g.rows = vec![
        Row::detected(&found(Standard::Pictures, "/h/Pictures", true)),
        Row::detected(&found(Standard::Music, "/h/Music", false)),
        Row::added(PathBuf::from("/h/Extra")),
    ];
    g.detecting = false;
    g
}

/// AC-ONBOARD-7: Start or Skip marks the guide done, adds the ticked folders only when step 2 was
/// shown, and remembers the detected folders the user unticked.
#[test]
fn ac_onboard_7_finish_adds_only_what_the_user_saw_and_ticked() {
    let mut s = Settings::default();
    let mut g = guide(&s);
    g.saw_folders = true;
    let roots = finish(&g, &mut s, "0.1.0");
    assert_eq!(
        roots,
        [PathBuf::from("/h/Pictures"), PathBuf::from("/h/Extra")]
    );
    assert!(s.onboarding.done);
    assert_eq!(s.onboarding.last_seen_version, "0.1.0");
    assert_eq!(s.onboarding.declined, ["/h/Music"]);

    // step 2 never shown: no folder, nothing declined, but done
    let mut s = Settings::default();
    let g = guide(&s);
    assert!(finish(&g, &mut s, "0.1.0").is_empty());
    assert!(s.onboarding.done && s.onboarding.declined.is_empty());
}

/// AC-ONBOARD-3e: with nothing ticked, Start adds none; a folder ticked again is offered again.
#[test]
fn ac_onboard_3_nothing_ticked_adds_nothing_and_a_retick_forgets_the_decline() {
    let mut s = Settings::default();
    let mut g = guide(&s);
    g.saw_folders = true;
    g.rows.iter_mut().for_each(|r| r.ticked = false);
    assert!(finish(&g, &mut s, "0.1.0").is_empty());
    assert_eq!(s.onboarding.declined, ["/h/Pictures", "/h/Music"]);
    g.rows[1].ticked = true;
    let _ = finish(&g, &mut s, "0.1.0");
    assert_eq!(s.onboarding.declined, ["/h/Pictures"]);
}

/// AC-ONBOARD-4: Next on step 3 records the three values; the other steps write nothing there.
#[test]
fn ac_onboard_4_the_smart_step_writes_its_three_switches() {
    let mut s = Settings::default();
    let mut g = guide(&s);
    // (the first run's draft: on, on, off; the stored background default is off, D10)
    assert!(g.draft.categories && g.draft.background && !g.draft.faces);
    assert!(!s.smart.background);
    commit(&g, Step::Look, &mut s);
    assert!(!s.smart.background);
    commit(&g, Step::Smart, &mut s);
    assert!(s.smart.categories && s.smart.background && !s.smart.faces);
    g.draft.faces = true;
    commit(&g, Step::Smart, &mut s);
    assert!(s.smart.faces);
}

/// AC-ONBOARD-6: the update switch is the setting's key.
#[test]
fn ac_onboard_6_the_updates_step_writes_the_update_key() {
    let mut s = Settings::default();
    let mut g = guide(&s);
    g.draft.update_check = false;
    commit(&g, Step::Updates, &mut s);
    assert!(!s.general.update_check);
}
