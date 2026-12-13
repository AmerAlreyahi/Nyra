// SPDX-License-Identifier: GPL-3.0-or-later
//! The shared hub's rules, against a scripted child (python3, Unix): a retired child is never given
//! to the next caller, a child stopped under a request is `Stopped` (never a verdict on the
//! request), and a cancel the child ignores ends as `Cancelled`, not `Timeout`.
#![cfg(unix)]
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use lucidra_core::helper::client::{Failure, Hub, Request, Spec};

/// Hello `HELLO`; request `[id u64][mode u8]`; reply `[id][0][tag][pid]`. Modes 1, 2 and 3 answer
/// after 0.4 s, 3 s and 5 s (the child reads nothing meanwhile, so it ignores a cancel).
const CHILD: &str = r#"
import sys, struct, os, time
def rd(n): return sys.stdin.buffer.read(n)
def wr(p):
    sys.stdout.buffer.write(struct.pack('<I', len(p)) + p); sys.stdout.buffer.flush()
wr(b'HELLO')
while True:
    h = rd(4)
    if len(h) < 4: break
    p = rd(struct.unpack('<I', h)[0])
    mode = p[8]
    time.sleep({1: 0.4, 2: 3, 3: 5}.get(mode, 0))
    wr(p[:8] + bytes([0]) + bytes([ord('0') + mode]) + str(os.getpid()).encode())
"#;

fn spec() -> Spec {
    Spec {
        name: "test",
        command: || Ok((PathBuf::from("python3"), vec!["-c".into(), CHILD.into()])),
        env: || {
            std::env::var_os("PATH")
                .map(|p| vec![(OsString::from("PATH"), p)])
                .unwrap_or_default()
        },
        hello: || b"HELLO".to_vec(),
        mem_limit: || 1 << 30,
        idle_exit: || Duration::from_secs(30),
        max_frame: 1 << 16,
        prepare: || {},
    }
}

fn python() -> bool {
    let ok = std::process::Command::new("python3")
        .arg("-c")
        .arg("")
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        eprintln!("SKIP hub test (no python3)");
    }
    ok
}

/// The pid an OK reply names.
fn pid(frame: &[u8]) -> String {
    String::from_utf8_lossy(&frame[10..]).into_owned()
}

fn call(
    hub: &Hub,
    id: u64,
    mode: u8,
    retire: Option<&dyn Fn(&[u8]) -> bool>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, Failure> {
    let mut p = id.to_le_bytes().to_vec();
    p.push(mode);
    let req = Request {
        id,
        priority: 0,
        payload: &p,
        timeout: Duration::from_secs(10),
        cancelled,
        retire,
    };
    hub.call(&spec(), &req, None)
}

#[test]
fn review_a_retired_child_is_not_given_to_the_caller_queued_behind() {
    if !python() {
        return;
    }
    let hub = Hub::new();
    let retire = |f: &[u8]| f[9] == b'1';
    let (a, b) = std::thread::scope(|s| {
        let a = s.spawn(|| call(&hub, 1, 1, Some(&retire), &|| false));
        std::thread::sleep(Duration::from_millis(100));
        let b = s.spawn(|| call(&hub, 2, 0, None, &|| false));
        (a.join().unwrap(), b.join().unwrap())
    });
    let a = pid(&a.unwrap());
    let b = pid(&b.expect("the queued caller is served"));
    assert_ne!(a, b, "the queued caller got the retired child");
    hub.stop();
}

#[test]
fn review_a_child_stopped_under_a_request_is_stopped_not_dead() {
    if !python() {
        return;
    }
    let hub = Hub::new();
    let r = std::thread::scope(|s| {
        let h = s.spawn(|| call(&hub, 1, 2, None, &|| false));
        std::thread::sleep(Duration::from_millis(300));
        hub.stop();
        h.join().unwrap()
    });
    assert_eq!(r.unwrap_err(), Failure::Stopped);
}

#[test]
fn review_a_cancel_the_child_ignores_ends_as_cancelled_not_timeout() {
    if !python() {
        return;
    }
    let hub = Hub::new();
    let t = Instant::now();
    let cancelled = || t.elapsed() > Duration::from_millis(200);
    let r = call(&hub, 1, 3, None, &cancelled);
    assert_eq!(r.unwrap_err(), Failure::Cancelled);
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
    hub.stop();
}
