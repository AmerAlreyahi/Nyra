// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::Path;

use super::*;
use crate::policy::{DAY, HOUR};
use crate::test_support::{Server, TestKey, publish, scratch};

const ON: Config = Config {
    enabled: true,
    metered: false,
    saver: false,
};
const T0: u64 = 1_800_000_000;

fn updater(s: &Server, k: &TestKey, dir: &Path, ch: Channel) -> Updater {
    Updater::with(
        Arc::new(Http::insecure()),
        s.releases(),
        vec![k.public()],
        dir.join("updates"),
        "0.2.0",
        ch,
    )
}

/// A `.tar.gz` of `files` (what the zip / tar.gz / macOS channels download).
pub(super) fn targz(files: &[(&str, &str)]) -> Vec<u8> {
    let mut b = tar::Builder::new(flate2::write::GzEncoder::new(
        Vec::new(),
        flate2::Compression::fast(),
    ));
    for (name, body) in files {
        let mut h = tar::Header::new_gnu();
        h.set_size(body.len() as u64);
        h.set_mode(0o644);
        h.set_cksum();
        b.append_data(&mut h, name, body.as_bytes()).unwrap();
    }
    b.into_inner().unwrap().finish().unwrap()
}

fn live_tar(dir: &Path) -> Live {
    let d = dir.join("app");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("nyra"), "exe 0.2.0").unwrap();
    std::fs::write(d.join("channel"), "tar").unwrap();
    Live {
        exe: d.join("nyra"),
        appimage: None,
    }
}

/// Whether a thread named like the updater's is alive (Linux: `/proc/self/task/*/comm`).
#[cfg(target_os = "linux")]
fn updater_thread_alive() -> bool {
    std::fs::read_dir("/proc/self/task")
        .unwrap()
        .flatten()
        .any(|t| {
            std::fs::read_to_string(t.path().join("comm")).is_ok_and(|n| n.trim() == "nyra-update")
        })
}

/// AC-UPD-1 (d): tar.gz channel, N to N+1: check, download, verify, apply on quit; the new files
/// are in, the old ones kept until the new version confirms, then gone.
#[test]
fn ac_upd_1_tar_channel_updates_to_the_next_version() {
    let (s, k, d) = (Server::start(), TestKey::new(), scratch("up-tar"));
    // (a wrapper folder, as the Linux tarball has)
    publish(
        &s,
        &k,
        "0.3.0",
        Channel::Tar,
        &targz(&[
            ("nyra-linux-x64/nyra", "exe 0.3.0"),
            ("nyra-linux-x64/LICENSE.txt", "l"),
        ]),
    );
    let (u, live) = (updater(&s, &k, &d, Channel::Tar), live_tar(&d));
    let st = u.run(Trigger::Start, ON, T0);
    assert!(
        matches!(&st, Status::Ready { version, announce: true, .. } if version == "0.3.0"),
        "{st:?}"
    );
    assert_eq!(u.apply(&live, false, true).unwrap(), Applied::Swapped);
    let app = d.join("app");
    assert_eq!(
        std::fs::read_to_string(app.join("nyra")).unwrap(),
        "exe 0.3.0"
    );
    assert_eq!(
        std::fs::read_to_string(app.join("channel")).unwrap(),
        "tar",
        "files not in the payload stay"
    );
    assert!(
        !app.join(".update-0.3.0").exists(),
        "no staging folder is left"
    );
    assert!(app.join("nyra.old").exists());
    assert!(u.staged().is_none());
    assert_eq!(
        apply::pending::on_start(u.dir()),
        apply::pending::Start::Probation
    );
    apply::pending::confirm(u.dir());
    assert!(
        !app.join("nyra.old").exists(),
        "the .old files are gone after the good start"
    );
}

/// AC-UPD-1 (e): AppImage: the file at `$APPIMAGE` equals the new one byte for byte, mode 0755.
#[cfg(unix)]
#[test]
fn ac_upd_1_appimage_is_replaced_in_place() {
    use std::os::unix::fs::PermissionsExt;
    let (s, k, d) = (Server::start(), TestKey::new(), scratch("up-img"));
    let new = b"#!AppImage new build".repeat(1000);
    publish(&s, &k, "0.3.0", Channel::AppImage, &new);
    let img = d.join("nyra-x86_64.AppImage");
    std::fs::write(&img, "old image").unwrap();
    let live = Live {
        exe: d.join("inside/nyra"),
        appimage: Some(img.clone()),
    };
    let u = updater(&s, &k, &d, Channel::AppImage);
    assert!(matches!(
        u.run(Trigger::Start, ON, T0),
        Status::Ready { .. }
    ));
    assert_eq!(u.apply(&live, false, true).unwrap(), Applied::Swapped);
    assert_eq!(std::fs::read(&img).unwrap(), new);
    assert_eq!(
        std::fs::metadata(&img).unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert!(
        std::fs::read_dir(&d)
            .unwrap()
            .flatten()
            .all(|e| !e.file_name().to_string_lossy().contains(".new"))
    );
}

/// AC-UPD-1 (g): an unmanaged copy finds the update and downloads nothing.
#[test]
fn ac_upd_1_unmanaged_copy_is_told_and_downloads_nothing() {
    let (s, k, d) = (Server::start(), TestKey::new(), scratch("up-unmanaged"));
    publish(&s, &k, "0.3.0", Channel::Unmanaged, b"x");
    let u = updater(&s, &k, &d, Channel::Unmanaged);
    assert_eq!(
        u.run(Trigger::Start, ON, T0),
        Status::Unmanaged {
            version: "0.3.0".into()
        }
    );
    assert_eq!(s.requests(), 2, "manifest and signature only");
    assert!(u.staged().is_none());
}

/// A Store copy is updated by the Store: no call at all.
#[test]
fn ac_upd_1_store_copy_makes_no_request() {
    let (s, k, d) = (Server::start(), TestKey::new(), scratch("up-store"));
    let u = updater(&s, &k, &d, Channel::Store);
    assert_eq!(u.run(Trigger::Start, ON, T0), Status::Store);
    assert_eq!(s.requests(), 0);
}

/// AC-UPD-2: every refusal leaves the install byte-identical and nothing staged.
#[test]
fn ac_upd_2_a_bad_asset_changes_nothing_and_stages_nothing() {
    let (s, k, d) = (Server::start(), TestKey::new(), scratch("up-bad"));
    let good = targz(&[("nyra", "exe 0.3.0")]);
    let name = publish(&s, &k, "0.3.0", Channel::Tar, &good);
    let mut bad = good.clone();
    bad[10] ^= 1;
    s.put_body(&format!("/download/v0.3.0/{name}"), &bad);
    let (u, live) = (updater(&s, &k, &d, Channel::Tar), live_tar(&d));
    assert_eq!(u.run(Trigger::Start, ON, T0), Status::Failed("sha256"));
    assert!(u.staged().is_none());
    assert!(matches!(
        u.apply(&live, false, true),
        Err(Error::Refused("nothing-staged"))
    ));
    assert_eq!(std::fs::read_to_string(&live.exe).unwrap(), "exe 0.2.0");
}

/// AC-UPD-2: a staged file altered on disk after the download is refused at apply time and deleted.
#[test]
fn ac_upd_2_staged_file_is_checked_again_right_before_apply() {
    let (s, k, d) = (Server::start(), TestKey::new(), scratch("up-tamper"));
    publish(
        &s,
        &k,
        "0.3.0",
        Channel::Tar,
        &targz(&[("nyra", "exe 0.3.0")]),
    );
    let (u, live) = (updater(&s, &k, &d, Channel::Tar), live_tar(&d));
    assert!(matches!(
        u.run(Trigger::Start, ON, T0),
        Status::Ready { .. }
    ));
    let file = u.staged().unwrap().file;
    std::fs::write(&file, targz(&[("nyra", "evil")])).unwrap();
    assert!(matches!(
        u.apply(&live, false, true),
        Err(Error::Refused("sha256"))
    ));
    assert_eq!(std::fs::read_to_string(&live.exe).unwrap(), "exe 0.2.0");
    assert!(u.staged().is_none() && !file.exists());
}

/// AC-UPD-3: within 24 h neither start nor focus calls the network; after 24 h exactly one check;
/// no thread is alive afterwards.
#[test]
fn ac_upd_3_one_check_a_day_and_no_thread_left() {
    let (s, k, d) = (Server::start(), TestKey::new(), scratch("up-day"));
    publish(&s, &k, "0.2.0", Channel::Tar, b"x");
    let u = Arc::new(updater(&s, &k, &d, Channel::Tar));
    let (tx, rx) = std::sync::mpsc::channel();
    u.clone()
        .spawn(Trigger::Start, ON, T0, move |st| tx.send(st).unwrap())
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(rx.recv().unwrap(), Status::UpToDate);
    #[cfg(target_os = "linux")]
    assert!(
        !updater_thread_alive(),
        "the check's thread ended with the check"
    );
    let after_first = s.requests();
    assert_eq!(after_first, 2);
    for dt in [60, HOUR, DAY - 1] {
        assert_eq!(u.run(Trigger::Focus, ON, T0 + dt), Status::UpToDate);
    }
    assert_eq!(s.requests(), after_first, "no call within 24 h");
    assert_eq!(u.run(Trigger::Focus, ON, T0 + DAY), Status::UpToDate);
    assert_eq!(s.requests(), after_first + 2, "one check after 24 h");
}

/// AC-UPD-4: switch off: start, focus and a day of focuses make zero requests, and a staged update
/// from before is deleted. "Check now" makes exactly one check and offers the download.
#[test]
fn ac_upd_4_switch_off_makes_no_request_and_drops_what_was_staged() {
    let (s, k, d) = (Server::start(), TestKey::new(), scratch("up-off"));
    publish(&s, &k, "0.3.0", Channel::Tar, &targz(&[("nyra", "n")]));
    let u = updater(&s, &k, &d, Channel::Tar);
    assert!(matches!(
        u.run(Trigger::Start, ON, T0),
        Status::Ready { .. }
    ));
    let file = u.staged().unwrap().file;
    let off = Config {
        enabled: false,
        ..ON
    };
    let before = s.requests();
    for dt in [0, HOUR, DAY, 3 * DAY] {
        assert_eq!(u.run(Trigger::Start, off, T0 + dt), Status::Disabled);
        assert_eq!(u.run(Trigger::Focus, off, T0 + dt), Status::Disabled);
    }
    assert_eq!(s.requests(), before, "zero requests with the switch off");
    assert!(
        u.staged().is_none() && !file.exists(),
        "the staged update is deleted"
    );
    let st = u.run(Trigger::Manual, off, T0 + 4 * DAY);
    assert!(
        matches!(st, Status::Available(ref o) if o.version == "0.3.0"),
        "{st:?}"
    );
    assert_eq!(s.requests(), before + 2, "Check now: one check");
    assert!(matches!(
        u.install_offer(match st {
            Status::Available(o) => o,
            _ => unreachable!(),
        }),
        Status::Ready { .. }
    ));
}

/// AC-UPD-5: offline: one failed request, no retry within the hour, then one.
#[test]
fn ac_upd_5_offline_is_quiet_and_retried_at_most_hourly() {
    let (k, d) = (TestKey::new(), scratch("up-offline"));
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let s = Server::start();
    let u = Updater::with(
        Arc::new(Http::insecure()),
        format!("http://127.0.0.1:{port}/releases"),
        vec![k.public()],
        d.join("updates"),
        "0.2.0",
        Channel::Tar,
    );
    assert_eq!(u.run(Trigger::Start, ON, T0), Status::Offline);
    let at = std::fs::read(d.join("updates/state.json")).unwrap();
    assert_eq!(
        u.run(Trigger::Focus, ON, T0 + 30 * 60),
        Status::UpToDate,
        "no call: nothing new is known"
    );
    assert_eq!(
        std::fs::read(d.join("updates/state.json")).unwrap(),
        at,
        "and nothing was recorded"
    );
    assert_eq!(u.run(Trigger::Focus, ON, T0 + HOUR), Status::Offline);
    assert_eq!(s.requests(), 0);
}

/// AC-UPD-5: metered or Saver: the check runs, the download does not; then "Download" stages it.
#[test]
fn ac_upd_5_metered_and_saver_check_but_do_not_download() {
    for cfg in [
        Config {
            metered: true,
            ..ON
        },
        Config { saver: true, ..ON },
    ] {
        let (s, k, d) = (Server::start(), TestKey::new(), scratch("up-metered"));
        publish(&s, &k, "0.3.0", Channel::Tar, &targz(&[("nyra", "n")]));
        let u = updater(&s, &k, &d, Channel::Tar);
        let Status::Available(offer) = u.run(Trigger::Start, cfg, T0) else {
            panic!()
        };
        assert_eq!(s.requests(), 2, "no asset request");
        assert!(u.staged().is_none());
        assert!(matches!(u.install_offer(offer), Status::Ready { .. }));
    }
}

/// AC-UPD-7 (the "ready" toast): announced once per version, not again at the next check.
#[test]
fn ac_upd_7_ready_is_announced_once_per_version() {
    let (s, k, d) = (Server::start(), TestKey::new(), scratch("up-announce"));
    publish(&s, &k, "0.3.0", Channel::Tar, &targz(&[("nyra", "n")]));
    let u = updater(&s, &k, &d, Channel::Tar);
    assert!(matches!(
        u.run(Trigger::Start, ON, T0),
        Status::Ready { announce: true, .. }
    ));
    assert!(matches!(
        u.run(Trigger::Start, ON, T0 + DAY),
        Status::Ready {
            announce: false,
            ..
        }
    ));
}

/// AC-UPD-6: a failed apply rolls back, is retried once at the next quit, then waits for "Retry".
#[test]
fn ac_upd_6_failed_apply_is_retried_once_then_waits_for_the_user() {
    let (s, k, d) = (Server::start(), TestKey::new(), scratch("up-retry"));
    publish(
        &s,
        &k,
        "0.3.0",
        Channel::Tar,
        &targz(&[("nyra", "exe 0.3.0")]),
    );
    let (u, live) = (updater(&s, &k, &d, Channel::Tar), live_tar(&d));
    assert!(matches!(
        u.run(Trigger::Start, ON, T0),
        Status::Ready { .. }
    ));
    let mut fail = || Err(std::io::Error::other("injected"));
    for _ in 0..2 {
        assert!(matches!(
            u.apply_gated(&live, false, true, &mut fail),
            Err(Error::ApplyFailed(_))
        ));
        assert_eq!(std::fs::read_to_string(&live.exe).unwrap(), "exe 0.2.0");
    }
    assert!(matches!(
        u.apply(&live, false, true),
        Err(Error::Refused("failed-twice"))
    ));
    assert_eq!(
        u.apply(&live, false, false).unwrap(),
        Applied::Swapped,
        "Retry still works"
    );
}

/// AC-UPD-1: the updater's own "Updated to X" detection.
#[test]
fn ac_upd_7_just_updated_is_true_once_after_the_version_changes() {
    let (s, k, d) = (Server::start(), TestKey::new(), scratch("up-just"));
    let old = updater(&s, &k, &d, Channel::Tar);
    assert!(!old.just_updated(), "a first start is not an update");
    assert!(!old.just_updated());
    let new = Updater::with(
        Arc::new(Http::insecure()),
        s.releases(),
        vec![],
        d.join("updates"),
        "0.3.0",
        Channel::Tar,
    );
    assert!(new.just_updated());
    assert!(!new.just_updated());
}

/// AC-UPD-1: the self-test path (check, download, verify, apply) on one call.
#[test]
fn ac_upd_1_self_test_runs_the_whole_path_and_names_the_failing_check() {
    let (s, k, d) = (Server::start(), TestKey::new(), scratch("up-self"));
    publish(
        &s,
        &k,
        "0.3.0",
        Channel::Tar,
        &targz(&[("nyra", "exe 0.3.0")]),
    );
    let (u, live) = (updater(&s, &k, &d, Channel::Tar), live_tar(&d));
    u.self_test(&live, T0).unwrap();
    assert_eq!(std::fs::read_to_string(&live.exe).unwrap(), "exe 0.3.0");
    // (now the feed offers what already runs: the replay case)
    let again = Updater::with(
        Arc::new(Http::insecure()),
        s.releases(),
        vec![k.public()],
        d.join("u2"),
        "0.3.0",
        Channel::Tar,
    );
    assert_eq!(again.self_test(&live, T0).unwrap_err().check(), "not-newer");
}
