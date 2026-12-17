// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn checked(status: Status, updated: bool) -> Msg {
    Msg::Checked(Box::new(Outcome { status, updated }))
}

fn ready(announce: bool) -> Status {
    Status::Ready {
        version: "0.3.0".into(),
        notes: String::new(),
        announce,
    }
}

/// AC-UPD-7: "ready" is announced once (the updater says when), and a staged version is kept for
/// the quit; "Dismiss" clears the toast and the staged version stays.
#[test]
fn ac_upd_7_ready_toast_once_and_dismiss() {
    let mut u = Updates::new(Some(PathBuf::from("/nonexistent")));
    let now = Instant::now();
    u.update(checked(ready(true), false), now);
    assert_eq!(u.notice, Some(Notice::Ready("0.3.0".into())));
    u.update(Msg::Dismiss, now);
    assert_eq!(u.notice, None);
    u.update(checked(ready(false), false), now);
    assert_eq!(u.notice, None, "not announced again");
    assert_eq!(
        u.ready.as_deref(),
        Some("0.3.0"),
        "but still waiting for the quit"
    );
}

/// AC-UPD-7: after an update the one toast is "Updated to".
#[test]
fn ac_upd_7_updated_toast_after_a_new_version_starts() {
    let mut u = Updates::default();
    u.update(checked(Status::UpToDate, true), Instant::now());
    assert_eq!(
        u.notice,
        Some(Notice::Updated(env!("CARGO_PKG_VERSION").into()))
    );
}

/// AC-UPD-3 / AC-UPD-5: a focus before the next due time starts no thread; after a failure the
/// next try is an hour away, after a good check a day.
#[test]
fn ac_upd_3_focus_waits_for_the_due_time() {
    let mut u = Updates::new(Some(PathBuf::from("/nonexistent")));
    let t0 = Instant::now();
    u.update(checked(Status::UpToDate, false), t0);
    assert_eq!(
        u.not_before,
        Some(t0 + lucidra_update::policy::wait_after(&Status::UpToDate))
    );
    u.update(checked(Status::Offline, false), t0);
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
    u.update(checked(ready(true), false), Instant::now());
    assert!(u.on_quit(&Settings::default()).is_some());
    let mut off = Settings::default();
    off.general.update_check = false;
    assert!(u.on_quit(&off).is_none());
}
