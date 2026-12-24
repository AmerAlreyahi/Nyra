// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-AUDIO-4 / 9 / 11: the real mpv engine, audio to `ao=null`, on two generated tones.
//!
//! Runs where libmpv loads. Where it does not, the test prints a SKIP line — unless
//! `LUCIDRA_REQUIRE_MPV=1` (Linux CI installs libmpv), where a missing libmpv fails it: a skip
//! must never pass for a run.
mod support;

use std::sync::mpsc;
use std::time::Duration;

use lucidra_player::mpv::{self, Mpv};
use lucidra_player::{AudioOptions, Event, PlaybackEngine};

/// One engine at a time in this test process (the thread checks look for its thread by name,
/// and parallel engines would share the CPU the timings assume).
fn serial() -> std::sync::MutexGuard<'static, ()> {
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

fn engine() -> Option<(Mpv, mpsc::Receiver<Event>)> {
    engine_with(AudioOptions {
        audio_out: Some("null".into()),
        ..AudioOptions::default()
    })
}

fn engine_with(options: AudioOptions) -> Option<(Mpv, mpsc::Receiver<Event>)> {
    if let Err(e) = mpv::library() {
        if std::env::var_os("LUCIDRA_REQUIRE_MPV").is_some_and(|v| v == "1") {
            panic!("LUCIDRA_REQUIRE_MPV=1 but libmpv did not load: {e}");
        }
        eprintln!("SKIP (no libmpv here): {e}");
        return None;
    }
    let (to, from) = mpsc::channel();
    let mpv = Mpv::new(&options, move |e| {
        let _ = to.send(e);
    })
    .expect("mpv starts");
    Some((mpv, from))
}

/// The next event that `want` accepts, within `secs` (the others are returned too, in order).
fn wait_for(
    rx: &mpsc::Receiver<Event>,
    secs: u64,
    want: impl Fn(&Event) -> bool,
) -> (Option<Event>, Vec<Event>) {
    let deadline = std::time::Instant::now() + Duration::from_secs(secs);
    let mut seen = Vec::new();
    while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(e) if want(&e) => return (Some(e), seen),
            Ok(e) => seen.push(e),
            Err(_) => break,
        }
    }
    (None, seen)
}

#[test]
fn ac_audio_4_plays_two_tracks_gaplessly_with_positions_then_ends() {
    let _serial = serial();
    let Some((mpv, rx)) = engine() else { return };
    let dir = support::temp_dir("engine-gapless");
    // Arabic names: paths pass to mpv as bytes / UTF-8 (AC-AUDIO-11)
    let a = dir.join("أ first.wav");
    let b = dir.join("ب second.wav");
    support::wav_tone(&a, 1.0, 440.0);
    support::wav_tone(&b, 1.0, 660.0);

    mpv.want_position(true);
    mpv.load(&a, 0.0, false);
    mpv.set_next(Some(&b));
    let (started, _) = wait_for(&rx, 10, |e| matches!(e, Event::Started { .. }));
    match started {
        Some(Event::Started { path, duration }) => {
            assert_eq!(path, a);
            assert!(
                duration.is_some_and(|d| (d - 1.0).abs() < 0.1),
                "{duration:?}"
            );
        }
        other => panic!("no Started: {other:?}"),
    }
    let (advanced, before) = wait_for(&rx, 10, |e| matches!(e, Event::Advanced { .. }));
    match advanced {
        Some(Event::Advanced { path, duration }) => {
            assert_eq!(path, b, "the second file took over by itself");
            assert!(
                duration.is_some_and(|d| (d - 1.0).abs() < 0.1),
                "{duration:?}"
            );
        }
        other => panic!("no Advanced: {other:?} after {before:?}"),
    }
    let positions = before
        .iter()
        .filter(|e| matches!(e, Event::Position(_)))
        .count();
    // ~1 s of play at ≤ 4 a second (+1 after the start)
    assert!(
        (1..=6).contains(&positions),
        "{positions} positions: {before:?}"
    );
    assert!(
        !before.iter().any(|e| matches!(e, Event::Ended)),
        "no end between gapless tracks: {before:?}"
    );
    let (ended, _) = wait_for(&rx, 10, |e| matches!(e, Event::Ended));
    assert_eq!(ended, Some(Event::Ended));
    mpv.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_audio_9_no_position_events_while_paused() {
    let _serial = serial();
    let Some((mpv, rx)) = engine() else { return };
    let dir = support::temp_dir("engine-paused");
    let a = dir.join("tone.wav");
    support::wav_tone(&a, 3.0, 440.0);
    mpv.want_position(true);
    mpv.load(&a, 1.0, true);
    let (started, _) = wait_for(&rx, 10, |e| matches!(e, Event::Started { .. }));
    assert!(started.is_some(), "loaded, paused");
    // the start seek reports its position (the load's own restart may report 0 first: macOS
    // CI run 47670090346); then nothing while paused
    let (pos, seen) = wait_for(
        &rx,
        5,
        |e| matches!(e, Event::Position(t) if (t - 1.0).abs() < 0.2),
    );
    assert!(pos.is_some(), "no position after the start seek: {seen:?}");
    // (the load and the start seek each end in a playback restart, which reports the position
    // once: let those settle, then a paused engine must stay silent)
    std::thread::sleep(Duration::from_millis(600));
    while rx.try_recv().is_ok() {}
    let (more, seen) = wait_for(&rx, 2, |e| matches!(e, Event::Position(_)));
    assert_eq!(more, None, "paused, yet: {seen:?}");
    // playing again: positions come back
    mpv.set_paused(false);
    let (pos, _) = wait_for(&rx, 5, |e| matches!(e, Event::Position(_)));
    assert!(pos.is_some());
    mpv.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_audio_11_an_unplayable_file_fails_with_a_message() {
    let _serial = serial();
    let Some((mpv, rx)) = engine() else { return };
    let dir = support::temp_dir("engine-bad");
    let bad = dir.join("broken.mp3");
    std::fs::write(&bad, b"this is not an mp3 at all").unwrap();
    mpv.load(&bad, 0.0, false);
    let (failed, seen) = wait_for(&rx, 10, |e| matches!(e, Event::Failed { .. }));
    match failed {
        Some(Event::Failed { path, message }) => {
            assert_eq!(path, bad);
            assert!(!message.is_empty());
        }
        other => panic!("no Failed: {other:?} after {seen:?}"),
    }
    mpv.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The event thread's voluntary context switches (Linux): how often it woke up.
#[cfg(target_os = "linux")]
fn event_thread_wakeups() -> u64 {
    for e in std::fs::read_dir("/proc/self/task").unwrap().flatten() {
        let comm = std::fs::read_to_string(e.path().join("comm")).unwrap_or_default();
        if comm.trim().starts_with("lucidra-mpv-eve") {
            let status = std::fs::read_to_string(e.path().join("status")).unwrap_or_default();
            return (status.lines())
                .find(|l| l.starts_with("voluntary_ctxt_switches"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
        }
    }
    0
}

/// Review B1: after `stop()` the engine is idle — its thread blocks (no spinning on a position
/// it cannot read) and the idle clock runs, so the engine can be dropped (AC-AUDIO-9).
#[test]
fn ac_audio_9_after_stop_the_thread_blocks_and_the_idle_drop_comes() {
    let _serial = serial();
    let Some((mpv, rx)) = engine_with(AudioOptions {
        audio_out: Some("null".into()),
        idle_after: Duration::from_secs(2),
        ..AudioOptions::default()
    }) else {
        return;
    };
    let dir = support::temp_dir("engine-stop");
    let a = dir.join("long.wav");
    support::wav_tone(&a, 30.0, 440.0);
    mpv.want_position(true);
    mpv.load(&a, 0.0, false);
    let (started, _) = wait_for(&rx, 10, |e| matches!(e, Event::Started { .. }));
    assert!(started.is_some());
    std::thread::sleep(Duration::from_millis(300));
    mpv.stop();
    std::thread::sleep(Duration::from_millis(300));
    #[cfg(target_os = "linux")]
    {
        let before = event_thread_wakeups();
        std::thread::sleep(Duration::from_secs(1));
        let woke = event_thread_wakeups().saturating_sub(before);
        assert!(
            woke <= 3,
            "the stopped engine's thread woke {woke} times in 1 s"
        );
    }
    let (idle, seen) = wait_for(&rx, 5, |e| matches!(e, Event::IdleTimeout));
    assert_eq!(idle, Some(Event::IdleTimeout), "after {seen:?}");
    mpv.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Review B2: a preloaded next file that cannot play is reported as taking over and failing,
/// so the app moves on instead of stalling.
#[test]
fn ac_audio_11_a_broken_preloaded_next_reports_advanced_then_failed() {
    let _serial = serial();
    let Some((mpv, rx)) = engine() else { return };
    let dir = support::temp_dir("engine-broken-next");
    let a = dir.join("short.wav");
    let broken = dir.join("broken.mp3");
    support::wav_tone(&a, 0.5, 440.0);
    std::fs::write(&broken, b"").unwrap();
    mpv.load(&a, 0.0, false);
    mpv.set_next(Some(&broken));
    let (failed, seen) = wait_for(&rx, 10, |e| matches!(e, Event::Failed { .. }));
    match failed {
        Some(Event::Failed { path, .. }) => assert_eq!(path, broken),
        other => panic!("no Failed: {other:?} after {seen:?}"),
    }
    assert!(
        seen.iter()
            .any(|e| matches!(e, Event::Advanced { path, .. } if *path == broken)),
        "Advanced(broken) before Failed: {seen:?}"
    );
    assert!(!seen.iter().any(|e| matches!(e, Event::Ended)), "{seen:?}");
    mpv.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Review should-fix 1: a broken file replaced at once by a good one — the failure names the
/// broken file, never the good one, and the good one starts.
#[test]
fn ac_audio_11_a_failure_names_the_file_that_failed_even_when_replaced_at_once() {
    let _serial = serial();
    let Some((mpv, rx)) = engine() else { return };
    let dir = support::temp_dir("engine-misattr");
    let broken = dir.join("zero.mp3");
    let good = dir.join("good.wav");
    let nexts = [dir.join("n1.wav"), dir.join("n2.wav")];
    std::fs::write(&broken, b"").unwrap();
    support::wav_tone(&good, 1.0, 440.0);
    for n in &nexts {
        support::wav_tone(n, 1.0, 550.0);
    }
    for trial in 0..40u64 {
        mpv.load(&broken, 0.0, false);
        mpv.set_next(Some(&nexts[0]));
        std::thread::sleep(Duration::from_millis(trial % 20));
        mpv.load(&good, 0.0, false);
        mpv.set_next(Some(&nexts[1]));
        let (started, seen) = wait_for(&rx, 5, |e| matches!(e, Event::Started { .. }));
        assert!(
            matches!(&started, Some(Event::Started { path, .. }) if *path == good),
            "trial {trial}: {started:?} after {seen:?}"
        );
        for e in &seen {
            if let Event::Failed { path, .. } = e {
                assert_eq!(*path, broken, "trial {trial}: a failure blamed on {path:?}");
            }
        }
    }
    mpv.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Review should-fix 2: next then previous in quick succession — a file replaced before it
/// loaded is never reported as a gapless `Advanced`.
#[test]
fn ac_audio_4_no_spurious_advanced_when_loads_race() {
    let _serial = serial();
    let Some((mpv, rx)) = engine() else { return };
    let dir = support::temp_dir("engine-race");
    let p: Vec<_> = (1..=3).map(|i| dir.join(format!("s{i}.wav"))).collect();
    for (i, f) in p.iter().enumerate() {
        support::wav_tone(f, 1.5, 300.0 + 100.0 * i as f32);
    }
    for trial in 0..40u64 {
        mpv.load(&p[1], 0.0, false);
        mpv.set_next(Some(&p[2]));
        std::thread::sleep(Duration::from_millis(trial % 30));
        mpv.load(&p[0], 0.0, false);
        mpv.set_next(Some(&p[1]));
        let (started, seen) = wait_for(
            &rx,
            5,
            |e| matches!(e, Event::Started { path, .. } if *path == p[0]),
        );
        assert!(started.is_some(), "trial {trial}: {seen:?}");
        let (_, more) = wait_for(&rx, 0, |_| false);
        assert!(
            !seen
                .iter()
                .chain(&more)
                .any(|e| matches!(e, Event::Advanced { .. })),
            "trial {trial}: spurious Advanced in {seen:?}"
        );
    }
    mpv.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// CI run 47654146735 (Windows): `--self-test-audio tone.wav` started and never ended. The
/// engine now ties events to mpv's playlist entry ids, not to how mpv spells the path; a
/// relative path plays to its end.
#[test]
fn ac_audio_10_a_relative_path_plays_to_its_end() {
    let _serial = serial();
    let Some((mpv, rx)) = engine() else { return };
    let dir = support::temp_dir("engine-relative");
    support::wav_tone(&dir.join("tone.wav"), 0.5, 440.0);
    let back = std::env::current_dir().unwrap();
    std::env::set_current_dir(&dir).unwrap();
    mpv.load(std::path::Path::new("tone.wav"), 0.0, false);
    let (ended, seen) = wait_for(&rx, 10, |e| matches!(e, Event::Ended));
    std::env::set_current_dir(back).unwrap();
    assert_eq!(ended, Some(Event::Ended), "after {seen:?}");
    mpv.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Breaker 4: a playlist or EDL file named like music must not make the engine fetch its URL
/// (a local file as a tracking beacon); it fails like any unplayable file.
#[test]
fn breaker4_a_playlist_named_like_music_makes_no_network_request() {
    let _one = serial();
    let Some((mpv, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("audio-beacon");
    let (url, hits) = support::listener();
    for (name, body) in [
        ("list.mp3", format!("#EXTM3U\n{url}\n")),
        ("edl.flac", format!("# mpv EDL v0\n{url}\n")),
    ] {
        let file = dir.join(name);
        std::fs::write(&file, body).unwrap();
        mpv.load(&file, 0.0, false);
        let (failed, seen) = wait_for(&rx, 10, |e| matches!(e, Event::Failed { .. }));
        assert!(failed.is_some(), "{name} fails: {seen:?}");
    }
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        hits.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "no request"
    );
    mpv.shutdown();
}

/// A server's songs: their address is found on the engine's thread, however long that takes; what is asked for
/// meanwhile keeps its place, a song that cannot be found is passed over, and the newest load wins.
#[test]
fn ac_sub_3_a_servers_songs_play_in_a_queue_with_local_ones() {
    use lucidra_core::remote;
    use std::io::{Read, Write};
    use std::sync::Mutex;
    static AT: Mutex<String> = Mutex::new(String::new());
    let _serial = serial();
    let song = |n: u8| {
        remote::music_root(&[1; 16]).join(remote::song_rel("Sea", "Waves", &[n; 16], "a.wav"))
    };
    let Some((mpv, rx)) = engine_with(AudioOptions {
        audio_out: Some("null".into()),
        server: Some(|path| {
            std::thread::sleep(Duration::from_millis(200));
            match remote::parse(path).map(|at| at.item[0]) {
                Some(n @ 1..=3) => Ok(lucidra_player::Address {
                    url: format!("{}/{n}", AT.lock().unwrap()),
                    header: String::new(),
                }),
                _ => Err("server: not there".into()),
            }
        }),
        ..AudioOptions::default()
    }) else {
        return;
    };
    let dir = support::temp_dir("engine-server");
    let here = dir.join("here.wav");
    support::wav_tone(&here, 0.5, 440.0);
    let sound = std::fs::read(&here).unwrap();
    let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    *AT.lock().unwrap() = format!("http://{}", door.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut caller in door.incoming().flatten() {
            let _ = caller.read(&mut [0; 4096]);
            let long = sound.len();
            let head =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {long}\r\nConnection: close\r\n\r\n");
            let _ = caller.write_all(head.as_bytes());
            let _ = caller.write_all(&sound);
        }
    });
    let next = |want: &Event| {
        let (got, seen) = wait_for(&rx, 10, |e| match (e, want) {
            (Event::Started { path, .. }, Event::Started { path: p, .. }) => path == p,
            (Event::Advanced { path, .. }, Event::Advanced { path: p, .. }) => path == p,
            (Event::Failed { path, .. }, Event::Failed { path: p, .. }) => path == p,
            _ => e == want,
        });
        assert!(got.is_some(), "{want:?} did not come: {seen:?}");
        seen
    };
    let started = |path| Event::Started {
        path,
        duration: None,
    };
    let advanced = |path| Event::Advanced {
        path,
        duration: None,
    };
    let failed = |path| Event::Failed {
        path,
        message: String::new(),
    };
    // a server's song, a local one asked for before the first has its address, a server's again
    mpv.load(&song(1), 0.0, false);
    mpv.set_next(Some(&here));
    next(&started(song(1)));
    next(&advanced(here.clone()));
    mpv.set_next(Some(&song(2)));
    next(&advanced(song(2)));
    // one that is not there: passed over when its turn comes
    mpv.load(&here, 0.0, false);
    mpv.set_next(Some(&song(9)));
    next(&started(here.clone()));
    next(&advanced(song(9)));
    next(&failed(song(9)));
    mpv.load(&song(9), 0.0, false);
    next(&failed(song(9)));
    // a song that ends before the next one's address is there: that one still follows; taken out of the queue
    // in that moment, it is the end
    let short = dir.join("short.wav");
    support::wav_tone(&short, 0.05, 440.0);
    mpv.load(&short, 0.0, false);
    mpv.set_next(Some(&song(2)));
    next(&advanced(song(2)));
    next(&Event::Ended);
    mpv.load(&short, 0.0, false);
    mpv.set_next(Some(&song(2)));
    next(&started(short.clone()));
    std::thread::sleep(Duration::from_millis(120));
    mpv.set_next(None);
    next(&Event::Ended);
    // the end is the end: what is queued after it waits to be played
    mpv.set_next(Some(&song(1)));
    let (late, _) = wait_for(&rx, 1, |e| matches!(e, Event::Advanced { .. }));
    assert_eq!(late, None);
    // three presses in a row: only the last plays
    mpv.load(&song(1), 0.0, false);
    mpv.load(&song(2), 0.0, false);
    mpv.load(&song(3), 0.0, false);
    let seen = next(&started(song(3)));
    assert!(
        !seen.iter().any(|e| matches!(e, Event::Started { .. })),
        "{seen:?}"
    );
    // stopped while it is looked for: it does not start after all
    mpv.load(&song(1), 0.0, false);
    mpv.stop();
    let (late, _) = wait_for(&rx, 1, |e| matches!(e, Event::Started { .. }));
    assert_eq!(late, None);
    mpv.shutdown();
}

/// A "song" that is a list naming another computer, or a file here: nobody is asked, nothing is opened.
#[test]
fn ac_sub_3_a_servers_song_leads_to_nothing_else() {
    use lucidra_core::remote;
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    static AT: Mutex<String> = Mutex::new(String::new());
    let _serial = serial();
    let Some((mpv, rx)) = engine_with(AudioOptions {
        audio_out: Some("null".into()),
        server: Some(|path| {
            let n = remote::parse(path).ok_or("no song")?.item[0];
            Ok(lucidra_player::Address {
                url: format!("{}/{n}.mp3", AT.lock().unwrap()),
                header: String::new(),
            })
        }),
        ..AudioOptions::default()
    }) else {
        return;
    };
    let dir = support::temp_dir("engine-hostile");
    let here = dir.join("here.wav");
    support::wav_tone(&here, 0.3, 440.0);
    let elsewhere = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let there = format!("http://{}", elsewhere.local_addr().unwrap());
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    std::thread::spawn(move || {
        for _ in elsewhere.incoming() {
            seen.fetch_add(1, Ordering::Relaxed);
        }
    });
    let hls =
        |to: &str| format!("#EXTM3U\n#EXT-X-TARGETDURATION:5\n#EXTINF:5,\n{to}\n#EXT-X-ENDLIST\n");
    let bad: Vec<Vec<u8>> = vec![
        hls(&format!("{there}/a.ts")).into(),
        hls(&format!("file://{}", here.display())).into(),
        format!("#EXTM3U\n{there}/a.mp3\n").into(),
        format!("[playlist]\nFile1={there}/a.mp3\nNumberOfEntries=1\n").into(),
        format!("ffconcat version 1.0\nfile '{there}/a.mp3'\n").into(),
        format!("# mpv EDL v0\n{there}/a.mp3,0,5\n").into(),
        format!(
            "FILE \"{}\" WAVE\nTRACK 01 AUDIO\nINDEX 01 00:00:00\n",
            here.display()
        )
        .into(),
    ];
    let n = bad.len() as u8;
    let good = std::fs::read(&here).unwrap();
    let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    *AT.lock().unwrap() = format!("http://{}", door.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut caller in door.incoming().flatten() {
            let mut head = [0; 4096];
            let got = caller.read(&mut head).unwrap_or(0);
            let head = String::from_utf8_lossy(&head[..got]).into_owned();
            let i = head[5..].split('.').next().and_then(|i| i.parse().ok());
            let body = i.and_then(|i: usize| bad.get(i)).unwrap_or(&good);
            // (FFmpeg takes a list for one by its label)
            let kind = match body.starts_with(b"#EXTM3U") {
                true => "application/vnd.apple.mpegurl",
                false => "audio/mpeg",
            };
            let long = body.len();
            let _ = caller.write_all(
                format!("HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {long}\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            );
            let _ = caller.write_all(body);
        }
    });
    let song = |n: u8| {
        remote::music_root(&[1; 16]).join(remote::song_rel("Sea", "Waves", &[n; 16], "a.mp3"))
    };
    let outcome = |i: u8| {
        mpv.load(&song(i), 0.0, false);
        wait_for(&rx, 10, |e| {
            matches!(e, Event::Started { .. } | Event::Failed { .. })
        })
        .0
    };
    // (the options are taken: a real song plays with them)
    assert!(matches!(outcome(n), Some(Event::Started { .. })));
    for i in 0..n {
        let got = outcome(i);
        assert!(matches!(got, Some(Event::Failed { .. })), "{i}: {got:?}");
    }
    // the same behind a song that plays: mpv opens the next one ahead (gapless), before that one's own options
    // count, so what holds for the whole engine has to do it
    for i in 0..n {
        mpv.load(&here, 0.0, false);
        mpv.set_next(Some(&song(i)));
        let want = song(i);
        let (got, seen) = wait_for(
            &rx,
            10,
            |e| matches!(e, Event::Failed { path, .. } if *path == want),
        );
        assert!(got.is_some(), "{i}: {seen:?}");
    }
    assert_eq!(
        calls.load(Ordering::Relaxed),
        0,
        "another computer was asked"
    );
    mpv.shutdown();
}
