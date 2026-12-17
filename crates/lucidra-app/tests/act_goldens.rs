// SPDX-License-Identifier: GPL-3.0-or-later
//! ACT goldens (docs/specs/activity-and-storage.md "Goldens", AC-ACT-7f): the pill in each state,
//! the Activity and Storage cards, the banner, the toast, the Storage row collapsed and the
//! confirm, in Daylight, Sapphire and OLED, LTR (English) and RTL (Arabic). Built from a
//! constructed model (no live library). `LUCIDRA_UPDATE_GOLDEN=1` writes them anew; look at each
//! one and compare it with its board render (`docs/research/boards-2026-12-17/`, the report).
mod common;

use std::time::{Duration, Instant};

use iced::Size;
use lucidra_app::activity::notices::{Action, Key, New, Severity, What};
use lucidra_app::activity::{Card, Msg, Run, Update};
use lucidra_app::app::{Message, State};

use common::act::{error, run, set_run, settle, state_in};
use common::goldens::{self, SIZE, check};

const FEATURE: &str = "act";

/// The window of the boards: 1280 x 800 with the rim, a library of 241 items weighing 412 GB on a
/// 1 TB drive (the Storage row and card say so).
fn base() -> State {
    let mut s = state_in(false, SIZE, false);
    let mut cat = common::catalog(241);
    cat.sizes.by_kind = [224 << 30, 124 << 30, 48 << 30];
    cat.sizes.by_root = vec![396 << 30];
    s.library.show(cat);
    s.storage.probe = Some(probe(true));
    s.storage.fresh = true;
    s.library.cache_used = Some(860 << 20);
    s
}

fn probe(online: bool) -> lucidra_app::storage::Probe {
    use lucidra_app::storage::{DriveProbe, Probe};
    use lucidra_platform::disk::{Label, Space};
    let _ = online;
    Probe {
        drives: vec![DriveProbe {
            key: "C:".into(),
            label: Label::Letter("C:".into()),
            space: Some(Space {
                free: 230 << 30,
                total: 1024 << 30,
            }),
            roots: vec![0],
        }],
        db: Some(210 << 20),
    }
}

fn crop(name: &str, prepare: impl Fn(&mut State), size: Size) {
    goldens::check_in_crop(name, prepare, size);
}

fn card(prepare: impl Fn(&mut State), name: &str) {
    check(FEATURE, FEATURE, name, base, |s| {
        prepare(s);
        let _ = s.update(Message::Activity(Msg::Toggle(Card::Activity)));
        settle(s);
    });
}

fn running(s: &mut State, r: Run, share: f32) {
    set_run(s, run(share, r));
}

// ---- the pill (the title bar, 1280 x 58) ----

#[test]
fn ac_act_7f_pill_idle() {
    crop("pill-idle", |_| {}, SIZE);
}

#[test]
fn ac_act_7f_pill_busy() {
    crop("pill-busy", |s| running(s, Run::Running, 0.59), SIZE);
}

#[test]
fn ac_act_7f_pill_paused() {
    crop("pill-paused", |s| running(s, Run::Paused, 0.59), SIZE);
}

#[test]
fn ac_act_7f_pill_saver() {
    crop("pill-saver", |s| running(s, Run::SaverPaused, 0.59), SIZE);
}

#[test]
fn ac_act_7f_pill_done() {
    crop(
        "pill-done",
        |s| running(s, Run::Done { at: Instant::now() }, 1.0),
        SIZE,
    );
}

#[test]
fn ac_act_7f_pill_error() {
    crop(
        "pill-error",
        |s| {
            running(s, Run::Running, 0.59);
            error(s);
        },
        SIZE,
    );
}

/// AC-ACT-1c: the busy pill at 760 px, the search field centred.
#[test]
fn ac_act_7f_pill_760() {
    crop(
        "pill-760",
        |s| {
            s.window_size = Size::new(760.0, 800.0);
            running(s, Run::Running, 0.59);
        },
        Size::new(760.0, 800.0),
    );
}

/// The updater's states as the boards draw them (`pill-final-update`, `activity-C-update-*`).
fn ready(s: &mut State) {
    s.activity.update = Update::Ready {
        version: "0.2.0".into(),
    };
}

fn downloading(s: &mut State) {
    s.activity.update = Update::Downloading {
        version: "0.2.0".into(),
        got: 38_000_000,
        total: 90_000_000,
        paused: false,
        eta: Some(Duration::from_secs(50)),
    };
}

/// AC-ACT-4: the pill with an update ready and with one downloading (its share, D8).
#[test]
fn ac_act_7f_pill_update() {
    crop("pill-update", ready, SIZE);
}

#[test]
fn ac_act_7f_pill_downloading() {
    crop("pill-downloading", downloading, SIZE);
}

// ---- the Activity card ----

#[test]
fn ac_act_7f_card_indexing() {
    card(|s| running(s, Run::Running, 0.59), "card-indexing");
}

#[test]
fn ac_act_7f_card_indexing_details() {
    card(
        |s| {
            running(s, Run::Running, 0.59);
            s.activity.details = true;
        },
        "card-indexing-details",
    );
}

#[test]
fn ac_act_7f_card_paused() {
    card(|s| running(s, Run::Paused, 0.59), "card-paused");
}

#[test]
fn ac_act_7f_card_saver() {
    card(
        |s| {
            running(s, Run::SaverPaused, 0.59);
            s.activity.saver = true;
        },
        "card-saver",
    );
}

#[test]
fn ac_act_7f_card_error() {
    card(
        |s| {
            running(s, Run::Running, 0.59);
            s.activity.on_write_failed(s.now);
        },
        "card-error",
    );
}

#[test]
fn ac_act_7f_card_done() {
    card(
        |s| running(s, Run::Done { at: Instant::now() }, 1.0),
        "card-done",
    );
}

/// AC-ACT-4a / 4b: the download, the ready update (R1), and both with indexing under them.
#[test]
fn ac_act_7f_card_downloading() {
    card(downloading, "card-downloading");
}

#[test]
fn ac_act_7f_card_ready() {
    card(ready, "card-ready");
}

#[test]
fn ac_act_7f_card_both() {
    card(
        |s| {
            ready(s);
            running(s, Run::Done { at: Instant::now() }, 1.0);
        },
        "card-both",
    );
}

/// AC-ACT-4f: an update that failed: the error in the pill, "Update failed · Retry" in the card.
#[test]
fn ac_act_7f_card_update_failed() {
    card(
        |s| {
            s.activity.update = Update::Failed;
            s.notify(New {
                what: What::UpdateFailed,
                severity: Severity::Error,
                key: Some(Key::Update),
                action: Some(Action::RetryUpdate),
                paths: vec![],
            });
        },
        "card-update-failed",
    );
}

#[test]
fn ac_act_7f_card_empty() {
    card(
        |s| s.activity.checked = Some(s.now.checked_sub(Duration::from_secs(120)).unwrap_or(s.now)),
        "card-empty",
    );
}

#[test]
fn ac_act_7f_card_notices() {
    card(
        |s| {
            let t = s.now;
            let ago = |mins: u64| t.checked_sub(Duration::from_secs(mins * 60)).unwrap_or(t);
            let at = |s: &mut State, n: New, mins| {
                let id = s.activity.notices.notify(n, ago(mins));
                s.activity.notices.toast = None;
                id
            };
            at(s, New::info(What::PathCopied), 20);
            at(s, New::info(What::SaverOn), 14);
            at(
                s,
                New {
                    what: What::Unreadable { count: 3 },
                    severity: Severity::Error,
                    key: Some(Key::Unreadable(1)),
                    action: Some(Action::Details),
                    paths: vec![],
                },
                9,
            );
            at(
                s,
                New {
                    what: What::DriveOffline {
                        drive: "D".into(),
                        photos: 2140,
                    },
                    severity: Severity::Warning,
                    key: Some(Key::DriveOffline(1)),
                    action: Some(Action::Show(1)),
                    paths: vec![],
                },
                2,
            );
            // (the clock the view reads: the notices were raised 2 to 20 minutes ago)
            s.now = t;
        },
        "card-notices",
    );
}

/// The flat face (Saver, the CPU renderer, Reduce transparency): the same layout.
#[test]
fn ac_act_7a_card_indexing_flat() {
    card(
        |s| {
            running(s, Run::Running, 0.59);
            s.settings.appearance.reduce_transparency = true;
            s.activity.saver = true;
        },
        "card-indexing-flat",
    );
}

// ---- banner and toast ----

#[test]
fn ac_act_7f_banner_drive() {
    check(FEATURE, FEATURE, "banner-drive", base, |s| {
        s.notify(New {
            what: What::DriveOffline {
                drive: "D".into(),
                photos: 2140,
            },
            severity: Severity::Warning,
            key: Some(Key::DriveOffline(1)),
            action: Some(Action::Show(1)),
            paths: vec![],
        });
        s.notify(New::info(What::PathCopied));
        // (the toast's own fade-in has run)
        settle(s);
        settle(s);
    });
}

/// AC-ACT-4c: R2, the one toast "Nyra 0.2.0 is ready · Restart now · Later".
#[test]
fn ac_act_7f_toast_ready() {
    check(FEATURE, FEATURE, "toast-ready", base, |s| {
        ready(s);
        s.notify(New::info(What::UpdateReady {
            version: "0.2.0".into(),
        }));
        settle(s);
        settle(s);
    });
}

// ---- Storage ----

#[test]
fn ac_act_7f_storage_row_collapsed() {
    check(FEATURE, FEATURE, "storage-row-collapsed", base, |s| {
        let _ = s.update(Message::ToggleSidebar);
        settle(s);
    });
}

fn storage(prepare: impl Fn(&mut State), name: &str) {
    check(FEATURE, FEATURE, name, base, |s| {
        prepare(s);
        let _ = s.update(Message::Activity(Msg::Toggle(Card::Storage)));
        // (the card's own probe came back already: the figures show, nothing is read here)
        s.storage.fresh = true;
        settle(s);
    });
}

#[test]
fn ac_act_7f_storage_card() {
    storage(|_| {}, "storage-card");
}

#[test]
fn ac_act_7f_storage_card_collapsed() {
    storage(
        |s| {
            let _ = s.update(Message::ToggleSidebar);
            settle(s);
        },
        "storage-card-collapsed",
    );
}

/// AC-ACT-6f: a second drive that is disconnected (dimmed, amber, with its note).
#[test]
fn ac_act_7f_storage_card_offline() {
    storage(
        |s| {
            use lucidra_library::RootState;
            use lucidra_platform::disk::{Label, Space};
            let mut cat = common::catalog(241);
            let d = cat.roots[0].clone();
            cat.roots.push(lucidra_library::db::Root {
                id: 2,
                path: "D:/Photos archive".into(),
                ..d
            });
            cat.root_dirs.push(1);
            cat.dirs.push(lucidra_library::Dir {
                root: 1,
                parent: None,
                name: Default::default(),
                children: vec![],
                items: vec![],
                total: 2140,
                bytes: 0,
            });
            cat.sizes.by_kind = [224 << 30, 124 << 30, 48 << 30];
            cat.sizes.by_root = vec![388 << 30, 24 << 30];
            s.library.show(cat);
            s.library.states.insert(2, RootState::Offline);
            let mut p = probe(true);
            p.drives[0].roots = vec![0];
            p.drives.push(lucidra_app::storage::DriveProbe {
                key: "D:".into(),
                label: Label::Letter("D:".into()),
                space: Some(Space { free: 0, total: 0 }),
                roots: vec![1],
            });
            s.storage.probe = Some(p);
        },
        "storage-card-offline",
    );
}

#[test]
fn ac_act_7f_storage_card_flat() {
    storage(
        |s| s.settings.appearance.reduce_transparency = true,
        "storage-card-flat",
    );
}

#[test]
fn ac_act_7f_confirm_clear_cache() {
    check(FEATURE, FEATURE, "confirm-clear-cache", base, |s| {
        let _ = s.update(Message::Activity(Msg::Toggle(Card::Storage)));
        let _ = s.update(Message::Storage(lucidra_app::storage::Msg::AskClear));
        settle(s);
    });
}
