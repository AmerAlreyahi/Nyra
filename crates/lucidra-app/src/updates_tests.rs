// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::sync::atomic::Ordering;

fn checked(status: Status, updated: bool) -> Msg {
    Msg::Checked(Box::new(Outcome {
        status,
        updated,
        checked: 0,
    }))
}

fn ready(announce: bool) -> Status {
    Status::Ready {
        version: "0.3.0".into(),
        notes: String::new(),
        announce,
    }
}

fn step(u: &mut Updates, m: Msg) {
    u.update(m, Instant::now(), &Settings::default());
}

fn whats(u: &mut Updates) -> Vec<What> {
    std::mem::take(&mut u.raise)
        .into_iter()
        .map(|n| n.what)
        .collect()
}

/// AC-ACT-4c: "ready" is raised once (the updater says when), the staged version waits for the
/// quit, and the phase says Ready either way.
#[test]
fn ac_act_4c_ready_is_raised_once_and_the_version_waits_for_the_quit() {
    let mut u = Updates::new(Some(PathBuf::from("/nonexistent")));
    step(&mut u, checked(ready(true), false));
    assert_eq!(
        whats(&mut u),
        [What::UpdateReady {
            version: "0.3.0".into()
        }]
    );
    step(&mut u, checked(ready(false), false));
    assert!(whats(&mut u).is_empty(), "not announced again");
    assert_eq!(u.ready.as_deref(), Some("0.3.0"));
    assert_eq!(
        u.phase,
        Update::Ready {
            version: "0.3.0".into()
        }
    );
}

/// AC-UPD-7: after an update the one notice is "Updated to".
#[test]
fn ac_upd_7_updated_is_raised_after_a_new_version_starts() {
    let mut u = Updates::default();
    step(&mut u, checked(Status::UpToDate, true));
    assert_eq!(
        whats(&mut u),
        [What::Updated {
            version: env!("CARGO_PKG_VERSION").into()
        }]
    );
}

/// AC-ACT-4a: the card's figures come from the bytes the thread reports; Pause sets the cancel
/// flag and the card says paused; the pause's answer keeps the figures.
#[test]
fn ac_act_4a_progress_and_pause() {
    let mut u = Updates::new(Some(PathBuf::from("/nonexistent")));
    u.busy = true;
    let offer = lucidra_update::feed::Offer {
        version: "0.2.0".into(),
        notes: String::new(),
        asset: lucidra_update::manifest::Asset {
            name: "n".into(),
            size: 90_000_000,
            sha256: String::new(),
        },
        url: String::new(),
    };
    *u.shared.offer.lock().unwrap() = Some(offer);
    u.shared.total.store(90_000_000, Ordering::Relaxed);
    u.shared.got.store(38_000_000, Ordering::Relaxed);
    let t0 = Instant::now();
    u.pull(t0);
    u.shared.got.store(45_000_000, Ordering::Relaxed);
    u.pull(t0 + Duration::from_secs(10));
    let Update::Downloading {
        version,
        got,
        total,
        paused,
        eta,
    } = u.phase.clone()
    else {
        panic!("{:?}", u.phase)
    };
    assert_eq!(
        (version.as_str(), got, total, paused),
        ("0.2.0", 45_000_000, 90_000_000, false)
    );
    // (7 MB in 10 s, 45 MB to go: about 64 s)
    assert!(
        eta.is_some_and(|e| (60..70).contains(&e.as_secs())),
        "{eta:?}"
    );
    u.pause();
    assert!(u.shared.cancel.load(Ordering::Relaxed));
    assert!(matches!(
        u.phase,
        Update::Downloading {
            paused: true,
            eta: None,
            ..
        }
    ));
    step(&mut u, checked(Status::Paused, false));
    assert!(matches!(
        u.phase,
        Update::Downloading {
            paused: true,
            got: 45_000_000,
            ..
        }
    ));
    assert!(!u.busy && u.raise.is_empty(), "a pause is not a failure");
}

/// RC break (open since 12-18): after Pause on an automatic download Resume has the offer to go on
/// with (only a held-back "Download" ever set it).
#[test]
fn rc_resume_after_pausing_an_automatic_download_has_its_offer() {
    let mut u = Updates::new(Some(PathBuf::from("/nonexistent")));
    let offer = lucidra_update::feed::Offer {
        version: "0.2.0".into(),
        notes: String::new(),
        asset: lucidra_update::manifest::Asset {
            name: "n".into(),
            size: 90_000_000,
            sha256: String::new(),
        },
        url: String::new(),
    };
    *u.shared.offer.lock().unwrap() = Some(offer.clone());
    assert!(u.offer.is_none());
    step(&mut u, checked(Status::Paused, false));
    assert_eq!(u.offer, Some(offer));
}

/// AC-ACT-4f: a download or install that failed says "Update failed" (the card and an Error notice
/// for the pill); a check that failed before anything was found says nothing unless it was asked
/// for with Check now.
#[test]
fn ac_act_4f_a_failed_update_is_an_error_and_a_failed_check_is_quiet() {
    let mut u = Updates::new(Some(PathBuf::from("/nonexistent")));
    step(&mut u, checked(Status::Failed("http"), false));
    assert_eq!(u.phase, Update::None);
    assert!(u.raise.is_empty());
    u.manual = true;
    step(&mut u, checked(Status::Failed("http"), false));
    assert_eq!(u.phase, Update::Failed);
    assert_eq!(whats(&mut u), [What::UpdateFailed]);
    // (bytes had arrived: the download itself failed)
    u.shared.total.store(10, Ordering::Relaxed);
    step(&mut u, checked(Status::Failed("sha256"), false));
    assert_eq!(whats(&mut u), [What::UpdateFailed]);
    // (the install failed: Restart now's answer)
    step(&mut u, checked(ready(false), false));
    step(&mut u, Msg::Restarted(Restart::Failed));
    assert_eq!(u.phase, Update::Failed);
    assert!(
        u.restartable() || u.dir.is_none(),
        "the staged update stays for Retry"
    );
}

/// AC-ACT-4f: the plain-line states follow the updater's words.
#[test]
fn ac_act_4f_the_other_states_are_one_line_each() {
    let mut u = Updates::default();
    let mut off = Settings::default();
    off.general.update_check = false;
    let offer = lucidra_update::feed::Offer {
        version: "0.2.0".into(),
        notes: String::new(),
        asset: lucidra_update::manifest::Asset {
            name: "n".into(),
            size: 90_000_001,
            sha256: String::new(),
        },
        url: String::new(),
    };
    u.update(
        checked(Status::Available(offer), false),
        Instant::now(),
        &off,
    );
    assert_eq!(
        u.phase,
        Update::Available {
            version: "0.2.0".into(),
            mb: 91,
            why: Why::SwitchOff
        }
    );
    step(&mut u, checked(Status::Offline, false));
    assert_eq!(u.phase, Update::Offline);
    step(
        &mut u,
        checked(
            Status::Unmanaged {
                version: "0.2.0".into(),
            },
            false,
        ),
    );
    assert_eq!(
        u.phase,
        Update::Unmanaged {
            version: "0.2.0".into()
        }
    );
    step(&mut u, checked(Status::Store, false));
    assert_eq!(u.phase, Update::None);
}

/// AC-UPD-3 / AC-UPD-5: a focus before the next due time starts no thread; after a failure the
/// next try is an hour away, after a good check a day.
#[test]
fn ac_upd_3_focus_waits_for_the_due_time() {
    let mut u = Updates::new(Some(PathBuf::from("/nonexistent")));
    let t0 = Instant::now();
    u.update(checked(Status::UpToDate, false), t0, &Settings::default());
    assert_eq!(
        u.not_before,
        Some(t0 + lucidra_update::policy::wait_after(&Status::UpToDate))
    );
    u.update(checked(Status::Offline, false), t0, &Settings::default());
    let hour = lucidra_update::policy::wait_after(&Status::Offline);
    assert_eq!(u.not_before, Some(t0 + hour));
    // (a focus inside the wait makes no task: `busy` stays false, nothing was started)
    let _ = u.on_focus(&Settings::default(), t0 + hour / 60);
    assert!(!u.busy);
    let _ = u.on_focus(&Settings::default(), t0 + hour);
    assert!(u.busy, "an hour later one check starts");
}

/// AC-UPD-4: without an updater (goldens, `--no-settings`, tests) nothing is ever started, and
/// the switch off installs nothing on quit.
#[test]
fn ac_upd_4_no_updater_starts_nothing_and_switch_off_installs_nothing() {
    let mut none = Updates::default();
    let _ = none.start(&Settings::default());
    assert!(!none.busy);
    let mut u = Updates::new(Some(PathBuf::from("/nonexistent")));
    step(&mut u, checked(ready(true), false));
    assert!(u.on_quit(&Settings::default()).is_some());
    let mut off = Settings::default();
    off.general.update_check = false;
    assert!(u.on_quit(&off).is_none());
}
