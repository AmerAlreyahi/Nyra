// SPDX-License-Identifier: GPL-3.0-or-later
//! The helper's request queue (round 3, finding 4): the current image goes before neighbours, a
//! cancelled request stops without killing the (warm) helper, one waiting in the queue never
//! reaches the helper, and library thumbnails cannot delay the viewer.
mod common;

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use common::*;
use lucidra_media::image::raw_helper;
use lucidra_media::image::{self as media, Error, Step, Ticket, thumb};

/// Opens `path` as the current image (`room` large) or as a neighbour; returns the outcome.
fn open_as(path: &std::path::Path, current: bool, ticket: &Ticket) -> Result<(), Error> {
    // `media::open` develops (current image) or not (neighbour) by the pool priority; the helper
    // API underneath is what the queue sees, so call it directly.
    let mut err = None;
    if current {
        media::open(path, (1280, 800), ticket, |s| {
            if let Err(e) = s {
                err = Some(e);
            }
        });
    } else {
        media::open_with(path, (1280, 800), false, ticket, |s| {
            if let Err(e) = s {
                err = Some(e);
            }
        });
    }
    err.map_or(Ok(()), Err)
}

fn slow_dng(dir: &std::path::Path) -> std::path::PathBuf {
    let p = dir.join("slow.dng");
    std::fs::write(&p, valid_dng_bytes()).unwrap();
    p
}

#[test]
fn round3_4_cancel_frame_stops_the_request_and_keeps_the_helper_warm() {
    let _g = setup_helper();
    unsafe { std::env::set_var("LUCIDRA_RAW_STAGE_DELAY_MS", "150") };
    raw_helper::shutdown(); // the helper reads the hook at spawn
    let dir = temp_dir("cancel-frame");
    let p = slow_dng(&dir);
    let full = Instant::now();
    assert_valid_dng_opens(&p); // warm (takes ~4 stages x 150 ms)
    let full = full.elapsed();
    let pid = raw_helper::helper_pid().unwrap();

    let t = Ticket::new();
    let c = t.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        c.cancel();
    });
    let t0 = Instant::now();
    let r = open_as(&p, true, &t);
    // the helper stops at its next stage boundary (<= 150 ms later), long before it would finish
    // (relative to a whole open on this runner: slow macOS CI stretched a fixed 450 ms bound)
    assert!(
        t0.elapsed() < full.mul_f32(0.85),
        "took {:?}, a whole open takes {full:?}",
        t0.elapsed()
    );
    assert!(r.is_ok(), "a cancelled open reports nothing: {r:?}");
    assert_eq!(
        raw_helper::helper_pid(),
        Some(pid),
        "cancel must not kill the helper"
    );
    assert_valid_dng_opens(&p);
    assert_eq!(raw_helper::helper_pid(), Some(pid));
    unsafe { std::env::remove_var("LUCIDRA_RAW_STAGE_DELAY_MS") };
    raw_helper::shutdown();
}

#[test]
fn round3_4_the_current_image_goes_before_waiting_neighbours() {
    let _g = setup_helper();
    unsafe { std::env::set_var("LUCIDRA_RAW_STAGE_DELAY_MS", "60") };
    raw_helper::shutdown();
    let dir = temp_dir("priority");
    let p = slow_dng(&dir);
    let order = Arc::new(Mutex::new(Vec::new()));
    let run = |name: &'static str, current: bool, delay: u64| {
        let (p, order) = (p.clone(), Arc::clone(&order));
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(delay));
            open_as(&p, current, &Ticket::new()).unwrap();
            order.lock().unwrap().push(name);
        })
    };
    // n1 occupies the helper; n2 queues behind it; the current image arrives last but runs first
    let hs = [
        run("n1", false, 0),
        run("n2", false, 60),
        run("current", true, 120),
    ];
    for h in hs {
        h.join().unwrap();
    }
    assert_eq!(*order.lock().unwrap(), ["n1", "current", "n2"]);
    unsafe { std::env::remove_var("LUCIDRA_RAW_STAGE_DELAY_MS") };
    raw_helper::shutdown();
}

#[test]
fn round3_4_a_request_cancelled_while_queued_never_reaches_the_helper() {
    let _g = setup_helper();
    unsafe { std::env::set_var("LUCIDRA_RAW_STAGE_DELAY_MS", "100") };
    raw_helper::shutdown();
    let dir = temp_dir("queued-cancel");
    let p = slow_dng(&dir);
    let busy = {
        let p = p.clone();
        thread::spawn(move || (open_as(&p, true, &Ticket::new()), Instant::now()))
    };
    thread::sleep(Duration::from_millis(80));
    let pid = raw_helper::helper_pid().expect("spawned by the first request");
    let t = Ticket::new();
    let c = t.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(60));
        c.cancel();
    });
    assert!(open_as(&p, false, &t).is_ok());
    let left = Instant::now();
    // (relative, not a wall-clock bound: slow runners stretch every step; what matters is that
    // the cancelled request left the queue while the running one still held the helper)
    let (busy_result, busy_done) = busy.join().unwrap();
    busy_result.unwrap(); // the running request was not disturbed
    assert!(
        left < busy_done,
        "the cancelled request left the queue before the running one finished ({:?} early)",
        busy_done.checked_duration_since(left)
    );
    assert_eq!(raw_helper::helper_pid(), Some(pid), "no kill, no respawn");
    unsafe { std::env::remove_var("LUCIDRA_RAW_STAGE_DELAY_MS") };
    raw_helper::shutdown();
}

#[test]
fn round3_4_a_hanging_thumbnail_does_not_delay_the_current_image() {
    let _g = setup_helper();
    unsafe { std::env::set_var("LUCIDRA_RAW_TIMEOUT_MS", "1500") };
    raw_helper::shutdown();
    let dir = temp_dir("thumb-vs-viewer");
    let good = dir.join("good.dng");
    std::fs::write(&good, valid_dng_bytes()).unwrap();
    let hang = dir.join("loop.dng");
    std::fs::write(&hang, gen_brk_04_ifd_self_loop()).unwrap();
    assert_valid_dng_opens(&good);
    let viewer = raw_helper::helper_pid().unwrap();
    let stuck = {
        let hang = hang.clone();
        thread::spawn(move || thumb::make(&hang, &Ticket::new(), |_| {}))
    };
    thread::sleep(Duration::from_millis(200)); // the thumbnail helper is now spinning
    let t0 = Instant::now();
    assert_valid_dng_opens(&good);
    assert!(
        t0.elapsed() < Duration::from_millis(300),
        "viewer waited {:?}",
        t0.elapsed()
    );
    assert_eq!(raw_helper::helper_pid(), Some(viewer));
    assert!(matches!(stuck.join().unwrap(), Err(Error::Damaged(_))));
    unsafe { std::env::remove_var("LUCIDRA_RAW_TIMEOUT_MS") };
    raw_helper::shutdown();
    let _ = Step::Header; // keep the import honest for future steps
}

#[test]
fn round3_11_shutdown_does_not_wait_for_a_running_request() {
    let _g = setup_helper();
    unsafe { std::env::set_var("LUCIDRA_RAW_TIMEOUT_MS", "10000") };
    raw_helper::shutdown();
    let dir = temp_dir("shutdown");
    let hang = dir.join("loop.dng");
    std::fs::write(&hang, gen_brk_04_ifd_self_loop()).unwrap();
    let running = thread::spawn(move || open_as(&hang, true, &Ticket::new()));
    thread::sleep(Duration::from_millis(300));
    assert!(raw_helper::helper_pid().is_some());
    let t0 = Instant::now();
    raw_helper::shutdown();
    assert!(
        t0.elapsed() < Duration::from_millis(500),
        "shutdown took {:?}",
        t0.elapsed()
    );
    assert!(matches!(running.join().unwrap(), Err(Error::Damaged(_))));
    unsafe { std::env::remove_var("LUCIDRA_RAW_TIMEOUT_MS") };
}

/// Starts `sleep | helper &` in a shell (so the helper's stdin stays open after its parent dies and
/// only the watchdog or the idle exit can end it), kills the shell, and returns how long the
/// orphan lived (`None` when it was still there after `wait`). `request` is fed to the helper.
#[cfg(target_os = "linux")]
fn orphan_lifetime(request: Option<&std::path::Path>, wait: Duration) -> Option<Duration> {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    let exe = env!("CARGO_BIN_EXE_lucidra-raw");
    let feed = request.map_or(String::new(), |f| format!("cat '{}'; ", f.display()));
    let mut parent = Command::new("sh")
        .arg("-c")
        .arg(format!(
            "({feed}sleep 20) | '{exe}' >/dev/null & echo $!; wait"
        ))
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(parent.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let pid: u32 = line.trim().parse().unwrap();
    let alive = || std::path::Path::new(&format!("/proc/{pid}")).exists();
    thread::sleep(Duration::from_millis(300));
    assert!(
        alive(),
        "helper {pid} should be running while its parent lives"
    );
    parent.kill().unwrap();
    let _ = parent.wait();
    let t0 = Instant::now();
    while alive() && t0.elapsed() < wait {
        thread::sleep(Duration::from_millis(50));
    }
    (!alive()).then(|| t0.elapsed())
}

/// Round 3, finding 7/10: a helper whose parent dies (even by SIGKILL) while it works exits on its
/// own (the watchdog), though its stdin stays open.
#[cfg(target_os = "linux")]
#[test]
fn round3_7_an_orphaned_helper_exits_by_itself() {
    let _g = setup_helper();
    let dir = temp_dir("orphan");
    let p = dir.join("shot.dng");
    std::fs::write(&p, valid_dng_bytes()).unwrap();
    // a develop request: `[id 1][OP_FULL][path][temp path ""]`, framed
    let mut payload = 1u64.to_le_bytes().to_vec();
    payload.push(2);
    let path = p.to_str().unwrap().as_bytes();
    payload.extend((path.len() as u32).to_le_bytes());
    payload.extend(path);
    payload.extend(0u32.to_le_bytes());
    let mut frame = (payload.len() as u32).to_le_bytes().to_vec();
    frame.extend(payload);
    let f = dir.join("request.bin");
    std::fs::write(&f, frame).unwrap();
    unsafe { std::env::set_var("LUCIDRA_RAW_STAGE_DELAY_MS", "3000") }; // the request keeps it busy
    let lived = orphan_lifetime(Some(&f), Duration::from_secs(3));
    unsafe { std::env::remove_var("LUCIDRA_RAW_STAGE_DELAY_MS") };
    assert!(lived.is_some(), "an orphaned helper kept working after 3 s");
}

/// Re-review 9: an idle orphan has no watchdog polling; the idle exit ends it.
#[cfg(target_os = "linux")]
#[test]
fn rereview_9_an_idle_orphan_leaves_by_the_idle_exit() {
    let _g = setup_helper();
    unsafe { std::env::set_var("LUCIDRA_RAW_IDLE_MS", "1000") };
    let lived = orphan_lifetime(None, Duration::from_secs(3));
    unsafe { std::env::remove_var("LUCIDRA_RAW_IDLE_MS") };
    assert!(lived.is_some(), "an idle orphan outlived its idle time");
}

/// Re-review 3: a cancel that reaches a develop does not wait for it: the helper is killed at once
/// (a develop cannot stop between stages) and the next image is served by a fresh helper.
#[test]
fn rereview_3_cancelling_a_develop_kills_the_helper_at_once() {
    let _g = setup_helper();
    unsafe { std::env::set_var("LUCIDRA_RAW_DEVELOP_DELAY_MS", "800") };
    raw_helper::shutdown();
    let dir = temp_dir("cancel-develop");
    let p = slow_dng(&dir);
    assert_valid_dng_opens(&p); // warm: the cancel then meets a develop, not a spawn
    let t = Ticket::new();
    let c = t.clone();
    let p2 = p.clone();
    let job = thread::spawn(move || {
        let mut got = false;
        media::full(&p2, &t, |s| got |= s.is_ok());
        got
    });
    // the develop starts at once and then takes 800 ms
    thread::sleep(Duration::from_millis(300));
    let pid = raw_helper::helper_pid().expect("helper running");
    let t0 = Instant::now();
    c.cancel();
    assert!(!job.join().unwrap(), "a cancelled develop shows nothing");
    assert!(
        t0.elapsed() < Duration::from_millis(150),
        "cancel waited {:?}",
        t0.elapsed()
    );
    assert_ne!(raw_helper::helper_pid(), Some(pid), "the helper was killed");
    unsafe { std::env::remove_var("LUCIDRA_RAW_DEVELOP_DELAY_MS") };
    raw_helper::shutdown(); // the next spawn reads the hook again
    assert_valid_dng_opens(&p);
    raw_helper::shutdown();
}
