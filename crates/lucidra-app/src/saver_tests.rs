// SPDX-License-Identifier: GPL-3.0-or-later
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use iced::futures::StreamExt;
use lucidra_core::settings::SaverMode::{self, Auto, Off, On};

use super::{Callback, decide, events_with};

/// AC-SAVER-1: the rule, all 9 combinations of the OS answer and the mode.
#[test]
fn ac_saver_1_decide_table() {
    let table: [(SaverMode, Option<bool>, bool); 9] = [
        (On, None, true),
        (On, Some(false), true),
        (On, Some(true), true),
        (Off, None, false),
        (Off, Some(false), false),
        (Off, Some(true), false),
        (Auto, None, false),
        (Auto, Some(false), false),
        (Auto, Some(true), true),
    ];
    for (mode, os, want) in table {
        assert_eq!(decide(mode, os), want, "{mode:?} with the OS saying {os:?}");
    }
}

/// AC-SAVER-2 (the app's seam): the stream registers once with the watcher it is handed, passes
/// what the OS reports, and keeps the registration alive while the stream lives. A fake `watch`
/// counts its calls: none after the first.
#[test]
fn ac_saver_2_the_stream_is_the_watchers_events_and_registers_once() {
    struct Reg(Arc<AtomicUsize>);
    impl Drop for Reg {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }
    let live = Arc::new(AtomicUsize::new(0));
    let calls = Arc::new(AtomicUsize::new(0));
    let hand: Arc<Mutex<Option<Callback>>> = Arc::new(Mutex::new(None));
    let (l, c, h) = (live.clone(), calls.clone(), hand.clone());
    let mut stream = Box::pin(events_with(move |cb| {
        c.fetch_add(1, Ordering::SeqCst);
        l.fetch_add(1, Ordering::SeqCst);
        *h.lock().unwrap() = Some(cb);
        Some(Reg(l.clone()))
    }));
    let report = |on| (hand.lock().unwrap().as_ref().unwrap())(on);
    report(false);
    report(true);
    let got =
        iced::futures::executor::block_on(async { (stream.next().await, stream.next().await) });
    assert_eq!(got, (Some(false), Some(true)));
    assert_eq!(calls.load(Ordering::SeqCst), 1, "one registration");
    assert_eq!(
        live.load(Ordering::SeqCst),
        1,
        "kept while the stream lives"
    );
    drop(stream);
    assert_eq!(live.load(Ordering::SeqCst), 0, "unregistered with it");
}

/// AC-SAVER-2: no way to be told (`watch` gives nothing): the stream is quiet, never an error.
#[test]
fn ac_saver_2_no_watcher_is_a_quiet_stream() {
    let hand: Arc<Mutex<Option<Callback>>> = Arc::new(Mutex::new(None));
    let h = hand.clone();
    let mut stream = Box::pin(events_with(move |cb| {
        *h.lock().unwrap() = Some(cb);
        None::<()>
    }));
    // (the callback is gone with the refused registration: the stream ends, it does not poll)
    hand.lock().unwrap().take();
    assert_eq!(iced::futures::executor::block_on(stream.next()), None);
}

fn state(mode: SaverMode) -> crate::app::State {
    let mut settings = lucidra_core::settings::Settings::default();
    settings.general.saver = mode;
    crate::app::State::new(settings)
}

/// AC-SAVER-1 / AC-SAVER-5: Auto follows the OS; the change tells the library to hold, and
/// to let go, once each; a repeat of the same answer sends nothing.
#[test]
fn ac_saver_1_ac_saver_5_auto_follows_the_os_and_holds_the_library() {
    use lucidra_library::{Cmd, gate::SAVER};
    let mut s = state(Auto);
    s.refresh_saver();
    assert!(!super::active(), "Auto with the OS silent is off");
    assert!(s.library.sent_cmds().is_empty(), "no change, no command");
    s.os_saver(true);
    assert!(super::active());
    s.os_saver(true);
    s.os_saver(false);
    assert!(!super::active());
    assert_eq!(
        s.library.sent_cmds(),
        vec![Cmd::Hold(SAVER), Cmd::Hold(0)],
        "held once, released once"
    );
}

/// AC-SAVER-1: On holds whatever the OS says, Off never does; switching the setting is a refresh.
#[test]
fn ac_saver_1_on_and_off_are_the_users_word() {
    let mut s = state(On);
    s.os_saver(false);
    assert!(super::active(), "On, the OS saver off");
    s.settings.general.saver = Off;
    s.os_saver(true);
    assert!(!super::active(), "Off, the OS saver on");
    s.settings.general.saver = Auto;
    s.refresh_saver();
    assert!(super::active(), "back to Auto: the OS says on");
}
