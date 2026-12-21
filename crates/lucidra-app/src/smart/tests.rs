// SPDX-License-Identifier: GPL-3.0-or-later
//! The controller: AC-TAG-7a (nothing is downloaded without a press that names the size), the
//! status row's transitions, and the switch's confirm (AC-TAG-12c).
use std::sync::atomic::{AtomicUsize, Ordering};

use iced::futures::channel::mpsc;

use super::*;

struct Counting(Arc<AtomicUsize>);

impl net::Net for Counting {
    fn get(&self, _url: &str, _from: Option<u64>) -> Result<net::Reply, String> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Err("offline".into())
    }
}

struct Rig {
    smart: Smart,
    calls: Arc<AtomicUsize>,
    cfg: settings::Smart,
    rx: mpsc::UnboundedReceiver<Inbox>,
    _lib: lucidra_library::Library,
    models: PathBuf,
}

fn rig(name: &str, cfg: settings::Smart) -> Rig {
    let data = std::env::temp_dir().join(format!("nyra-smart-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    let lib = lucidra_library::Library::start(
        data.clone(),
        lucidra_library::Options {
            scan_on_start: false,
            ..Default::default()
        },
        |_| {},
    );
    let (to, rx) = mpsc::unbounded();
    let calls = Arc::new(AtomicUsize::new(0));
    let mut smart = Smart::default();
    smart.set_net(Arc::new(Counting(calls.clone())));
    smart.start(data.clone(), None, to, lib.tag_sink(), &cfg);
    Rig {
        smart,
        calls,
        cfg,
        rx,
        _lib: lib,
        models: data.join("models"),
    }
}

/// AC-TAG-7a: start-up, a scan's end, Reset all settings (`apply`), a settings file with
/// `categories = true` and no pack, and turning the switch on: none of them downloads. Only a
/// press that names the size does (the confirm's action, the status row's Download).
#[test]
fn ac_tag_7_a_nothing_is_downloaded_without_a_press() {
    let mut r = rig("consent", settings::Smart::default());
    assert!(r.cfg.categories && !r.smart.have_model());
    assert_eq!(r.smart.status, Status::NeedsDownload);
    r.smart.on_scan_idle();
    r.smart.apply(&settings::Smart::default());
    let reset = settings::Smart {
        categories: true,
        ..settings::Smart::default()
    };
    r.smart.apply(&reset);
    // turning the switch on asks first
    r.cfg.categories = false;
    r.smart.apply(&r.cfg.clone());
    let out = r.smart.update(Msg::Switch(true), &mut r.cfg);
    assert!(
        r.smart.confirm && !out.save,
        "the confirm opens; the switch does not flip yet"
    );
    assert!(!r.cfg.categories);
    r.smart.update(Msg::CancelConfirm, &mut r.cfg);
    assert!(!r.smart.confirm);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(r.calls.load(Ordering::SeqCst), 0, "no call without a press");
    // the press that names the size: the confirm's action
    r.smart.update(Msg::Switch(true), &mut r.cfg);
    let out = r.smart.update(Msg::ConfirmDownload, &mut r.cfg);
    assert!(out.save && r.cfg.categories);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while r.calls.load(Ordering::SeqCst) == 0 {
        assert!(
            std::time::Instant::now() < until,
            "the consented download asks the network"
        );
        std::thread::yield_now();
    }
    // (offline: the status says so and offers Try again)
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let Ok(Inbox::Download(d)) = r.rx.try_recv() else {
            assert!(
                std::time::Instant::now() < until,
                "the download thread answers"
            );
            std::thread::yield_now();
            continue;
        };
        if let Dl::Done(res) = d {
            r.smart.on_download(Dl::Done(res));
            break;
        }
    }
    assert_eq!(r.smart.status, Status::DownloadFailed);
    // the status row's Download is a press too
    let before = r.calls.load(Ordering::SeqCst);
    r.smart.update(Msg::Download, &mut r.cfg);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while r.calls.load(Ordering::SeqCst) == before {
        assert!(std::time::Instant::now() < until);
        std::thread::yield_now();
    }
}

/// AC-TAG-12c: turning it off stops at once and keeps the model; the model's absence is the only
/// thing that makes the switch ask.
#[test]
fn ac_tag_12_c_off_stops_and_a_present_model_turns_it_on_without_a_download() {
    let mut r = rig("switch", settings::Smart::default());
    std::fs::create_dir_all(&r.models).unwrap();
    // (a file of the pack's size stands for the pack: only its presence matters here)
    let f = std::fs::File::create(models::path(&r.models, &models::CATEGORIES)).unwrap();
    f.set_len(models::CATEGORIES.bytes).unwrap();
    assert!(r.smart.have_model());
    r.smart.update(Msg::Switch(false), &mut r.cfg);
    assert_eq!(r.smart.status, Status::Off);
    assert!(!r.cfg.categories);
    assert!(
        models::categories_present(&r.models),
        "switching off keeps the pack (AC-TAG-7e)"
    );
    let out = r.smart.update(Msg::Switch(true), &mut r.cfg);
    assert!(
        !r.smart.confirm && out.save && r.cfg.categories,
        "no confirm, no download"
    );
    assert_eq!(r.calls.load(Ordering::SeqCst), 0);
}

/// AC-TAG-12b: Pause and Resume keep the row's numbers; the helper's death three times is its own
/// state; a damaged model deletes the file and asks to download again (AC-TAG-7d).
#[test]
fn ac_tag_12_b_the_status_row_follows_the_run() {
    let mut r = rig("status", settings::Smart::default());
    std::fs::create_dir_all(&r.models).unwrap();
    let f = std::fs::File::create(models::path(&r.models, &models::CATEGORIES)).unwrap();
    f.set_len(models::CATEGORIES.bytes).unwrap();
    use driver::Event as E;
    r.smart.on_tag(E::Starting);
    assert_eq!(r.smart.status, Status::Loading);
    r.smart.on_tag(E::Progress {
        done: 10,
        total: 100,
        stage: driver::Stage::Categories,
    });
    assert_eq!(
        r.smart.status,
        Status::Running {
            done: 10,
            total: 100
        }
    );
    r.smart.update(Msg::Pause, &mut r.cfg);
    assert_eq!(
        r.smart.status,
        Status::Paused {
            done: 10,
            total: 100
        }
    );
    r.smart.on_tag(E::Progress {
        done: 11,
        total: 100,
        stage: driver::Stage::Categories,
    });
    assert_eq!(
        r.smart.status,
        Status::Paused {
            done: 11,
            total: 100
        },
        "a paused row stays paused"
    );
    r.smart.update(Msg::Resume, &mut r.cfg);
    assert_eq!(
        r.smart.status,
        Status::Running {
            done: 11,
            total: 100
        }
    );
    r.smart.on_tag(E::Finished {
        done: 100,
        total: 100,
        unreadable: 3,
    });
    assert_eq!(r.smart.status, Status::Unreadable { files: 3 });
    r.smart.on_tag(E::Finished {
        done: 100,
        total: 100,
        unreadable: 0,
    });
    assert_eq!(r.smart.status, Status::Done { total: 100 });
    r.smart.on_tag(E::Failed {
        done: 40,
        total: 100,
    });
    assert_eq!(r.smart.status, Status::Stopped { done: 40 });
    r.smart.on_tag(E::ModelBad("model did not load".into()));
    assert_eq!(r.smart.status, Status::NeedsDownload);
    assert!(
        !models::categories_present(&r.models),
        "the damaged file is deleted"
    );
    // Saver mode's bit shows on the row and "Resume anyway" lifts it
    r.smart.on_tag(E::Progress {
        done: 5,
        total: 50,
        stage: driver::Stage::Categories,
    });
    r.smart.update(Msg::Saver(true), &mut r.cfg);
    assert_eq!(r.smart.status, Status::Saver { done: 5, total: 50 });
    r.smart.update(Msg::Resume, &mut r.cfg);
    assert_eq!(r.smart.status, Status::Running { done: 5, total: 50 });
}

/// AC-TAG-11: the work keeps the process alive only when the user asked and a run is going.
#[test]
fn ac_tag_11_background_keeps_the_process_only_while_a_run_goes() {
    let mut r = rig("bg", settings::Smart::default());
    assert!(!r.smart.keeps_alive());
    r.smart.update(Msg::Background(true), &mut r.cfg);
    assert!(r.cfg.background);
    assert!(!r.smart.keeps_alive(), "nothing runs");
    r.smart.active = true;
    assert!(r.smart.keeps_alive());
    r.smart.update(Msg::Background(false), &mut r.cfg);
    assert!(
        !r.smart.keeps_alive(),
        "off by default: closing the window stops the run"
    );
}

/// AC-PEOPLE-1a/1b + guard `ac_people_guard_off_is_off`: face grouping is off by default and
/// nothing is downloaded (start-up, a scan's end, a reset); turning it on only opens the card,
/// Cancel leaves it off, and only the card's action flips it and starts the faces download.
#[test]
fn ac_people_1_face_grouping_is_off_until_the_card_is_confirmed() {
    let mut r = rig("faces-opt_in", settings::Smart::default());
    assert!(!r.cfg.faces && !r.smart.switches.faces.load(Ordering::Relaxed));
    r.smart.on_scan_idle();
    r.smart.apply(&settings::Smart::default());
    assert_eq!(
        r.calls.load(Ordering::SeqCst),
        0,
        "no download without a press"
    );
    let out = r.smart.update(Msg::Faces(true), &mut r.cfg);
    assert!(r.smart.faces_confirm && !out.save && !r.cfg.faces);
    r.smart.update(Msg::CancelFacesConfirm, &mut r.cfg);
    assert!(!r.smart.faces_confirm && !r.cfg.faces);
    assert_eq!(r.calls.load(Ordering::SeqCst), 0);
    r.smart.update(Msg::Faces(true), &mut r.cfg);
    let out = r.smart.update(Msg::ConfirmFaces, &mut r.cfg);
    assert!(
        out.save && r.cfg.faces && r.smart.faces_dl.is_some(),
        "the action is the consent"
    );
    // (the faces pack is not on disk, so the driver is still not asked for faces)
    assert!(!r.smart.switches.faces.load(Ordering::Relaxed));
    r.smart.update(Msg::Faces(false), &mut r.cfg);
    assert!(!r.cfg.faces);
}

/// AC-PEOPLE-10: Delete asks first, then turns grouping off and asks the library to delete.
#[test]
fn ac_people_10_delete_all_face_data_asks_then_turns_grouping_off() {
    let mut r = rig(
        "faces-delete",
        settings::Smart {
            faces: true,
            ..Default::default()
        },
    );
    r.smart.update(Msg::AskDeleteFaces, &mut r.cfg);
    assert!(r.smart.delete_confirm && r.cfg.faces);
    let out = r.smart.update(Msg::CancelDeleteFaces, &mut r.cfg);
    assert!(out.cmds.is_empty() && r.cfg.faces && !r.smart.delete_confirm);
    r.smart.update(Msg::AskDeleteFaces, &mut r.cfg);
    let out = r.smart.update(Msg::DeleteFaces, &mut r.cfg);
    assert_eq!(out.cmds, vec![Cmd::DeleteFaceData]);
    assert!(!r.cfg.faces && out.save);
}
