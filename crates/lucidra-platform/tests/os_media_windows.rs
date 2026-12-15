// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-MK-7 (docs/specs/media-keys.md): on Windows a media key reaches `OsMedia`'s `on_event`.
//!
//! A hidden top-level window on its own thread with a message loop (as winit's) gives the HWND.
//! `OsMedia` registers with SMTC; the test then acts as the shell does for a media key: it asks
//! `GlobalSystemMediaTransportControlsSessionManager` for our session and calls
//! `TryTogglePlayPauseAsync` / `TrySkipNextAsync` / `TrySkipPreviousAsync` on it.
#![cfg(windows)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use lucidra_platform::os_media::{Backend, Event, Metadata, OsMedia, Playback};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    TranslateMessage, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
};
use windows::core::w;

/// Lists every session the shell can see (for the failure message).
fn describe(mgr: &GlobalSystemMediaTransportControlsSessionManager) -> String {
    let Ok(list) = mgr.GetSessions() else {
        return "GetSessions failed".into();
    };
    let ids: Vec<String> = list
        .into_iter()
        .filter_map(|s| s.SourceAppUserModelId().ok())
        .map(|h| h.to_string())
        .collect();
    format!("{} sessions: {ids:?}", ids.len())
}

/// Finds the session of this test process: its app id names this executable.
fn our_session(
    mgr: &GlobalSystemMediaTransportControlsSessionManager,
) -> Option<GlobalSystemMediaTransportControlsSession> {
    let exe = std::env::current_exe().ok()?;
    let stem = exe.file_stem()?.to_string_lossy().to_lowercase();
    mgr.GetSessions().ok()?.into_iter().find(|s| {
        s.SourceAppUserModelId()
            .is_ok_and(|id| id.to_string().to_lowercase().contains(&stem))
    })
}

#[test]
fn ac_mk_7_windows_media_keys_reach_on_event() {
    // the window thread: STA + message loop, like the app's winit thread
    let (hwnd_tx, hwnd_rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_ui = stop.clone();
    let ui = std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("Lucidra media keys test"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            200,
            100,
            None,
            None,
            None,
            None,
        )
        .expect("test window");
        hwnd_tx.send(hwnd.0 as isize).unwrap();
        let mut msg = MSG::default();
        while !stop_ui.load(Ordering::Acquire) {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = DestroyWindow(hwnd);
        CoUninitialize();
    });
    let hwnd = hwnd_rx.recv_timeout(Duration::from_secs(5)).unwrap();

    let (ev_tx, ev_rx) = mpsc::channel();
    let ev_tx = std::sync::Mutex::new(ev_tx);
    let mut media = OsMedia::start(Some(hwnd), move |ev| {
        let _ = ev_tx.lock().unwrap().send(ev);
    })
    .expect("OsMedia starts");
    media.update(
        Metadata {
            title: "Lucidra Media Keys Test".into(),
            artist: Some("Lucidra".into()),
            duration: Some(Duration::from_secs(120)),
            ..Default::default()
        },
        None,
        Playback::Playing(Duration::from_secs(3)),
    );

    let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .expect("RequestAsync")
        .join()
        .expect("session manager (no GSMTC on this machine?)");
    let end = Instant::now() + Duration::from_secs(20);
    let session = loop {
        if let Some(s) = our_session(&mgr) {
            break s;
        }
        assert!(
            Instant::now() < end,
            "our SMTC session never appeared; the shell sees {}",
            describe(&mgr)
        );
        std::thread::sleep(Duration::from_millis(200));
    };

    let press = |name: &str, send: &dyn Fn() -> windows::core::Result<bool>, want: Event| {
        let accepted = send().unwrap_or_else(|e| panic!("{name}: call failed: {e}"));
        let got = ev_rx.recv_timeout(Duration::from_secs(5));
        assert_eq!(got, Ok(want), "{name}: accepted={accepted}");
    };
    press(
        "play/pause",
        &|| session.TryTogglePlayPauseAsync()?.join(),
        // (the shell turns a toggle into the button the state allows: Pause while Playing)
        Event::Pause,
    );
    press("next", &|| session.TrySkipNextAsync()?.join(), Event::Next);
    press(
        "previous",
        &|| session.TrySkipPreviousAsync()?.join(),
        Event::Previous,
    );

    media.shutdown();
    stop.store(true, Ordering::Release);
    ui.join().unwrap();
}
