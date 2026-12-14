// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn dir(name: &str) -> PathBuf {
    // /tmp on Unix (canonical: /private/tmp on macOS): macOS's temp_dir (/var/folders/…/T/)
    // makes `instance/lucidra-<key>.sock` longer than sun_path allows
    let root = if cfg!(unix) {
        PathBuf::from("/tmp").canonicalize().unwrap()
    } else {
        std::env::temp_dir()
    };
    let d = root.join(format!("lci-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// An absolute path on this OS (a drive letter is needed on Windows).
fn abs(p: &str) -> PathBuf {
    PathBuf::from(format!("{}{p}", if cfg!(windows) { "C:" } else { "" }))
}

fn items() -> Vec<Item> {
    vec![
        Item {
            path: abs("/home/a/My Photos/رحلة وادي رم.jpg"),
            folder: false,
        },
        Item {
            path: abs("/home/a/Music folder"),
            folder: true,
        },
    ]
}

/// A message of `paths` (flag, bytes) for the decode tests, made by hand.
#[cfg(unix)]
fn raw(paths: &[(u8, &[u8])]) -> Vec<u8> {
    let mut m = MAGIC.to_vec();
    m.extend_from_slice(&(paths.len() as u32).to_le_bytes());
    for (flag, b) in paths {
        m.push(*flag);
        m.extend_from_slice(&(b.len() as u32).to_le_bytes());
        m.extend_from_slice(b);
    }
    m
}

#[test]
fn ac_si_6_a_message_round_trips_names_with_spaces_and_arabic() {
    let m = encode(&items());
    assert_eq!(decode(&mut &m[..]).unwrap(), items());
    // nothing to open: the count alone (the running window only comes to the front)
    assert!(decode(&mut &encode(&[])[..]).unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn ac_si_6_non_utf8_names_go_across_whole() {
    use std::os::unix::ffi::OsStrExt;
    let odd = Item {
        path: PathBuf::from(std::ffi::OsStr::from_bytes(b"/tmp/\xff\xfe odd.jpg")),
        folder: false,
    };
    let m = encode(std::slice::from_ref(&odd));
    assert_eq!(decode(&mut &m[..]).unwrap(), vec![odd]);
}

#[test]
fn ac_si_7_hostile_messages_are_errors_never_panics() {
    let good = encode(&items());
    // every truncation
    for cut in 0..good.len() {
        assert!(decode(&mut &good[..cut]).is_err(), "cut at {cut}");
    }
    // a wrong magic, a huge count, a huge length
    assert!(decode(&mut &b"NOTLUCID\0\0\0\0"[..]).is_err());
    let mut huge = MAGIC.to_vec();
    huge.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(decode(&mut &huge[..]).is_err());
    let mut long = MAGIC.to_vec();
    long.extend_from_slice(&1u32.to_le_bytes());
    long.push(0);
    long.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(decode(&mut &long[..]).is_err());
    // the sender keeps at most MAX_PATHS
    let many = vec![items()[0].clone(); MAX_PATHS + 10];
    assert_eq!(decode(&mut &encode(&many)[..]).unwrap().len(), MAX_PATHS);
}

#[test]
fn ac_si_1_the_second_launch_forwards_to_the_first_and_the_first_gets_the_paths() {
    let d = dir("fwd");
    let at = Endpoint::new(&d, Path::new("/data/one")).unwrap();
    let Claim::Primary(first) = claim(&at, &[], Duration::from_secs(2)) else {
        panic!("the first launch runs");
    };
    let (to, got) = mpsc::channel();
    first
        .serve(move |items| {
            let _ = to.send(items);
        })
        .unwrap();
    let t = Instant::now();
    assert!(matches!(
        claim(&at, &items(), Duration::from_secs(2)),
        Claim::Forwarded
    ));
    assert!(
        t.elapsed() < Duration::from_millis(500),
        "{:?}",
        t.elapsed()
    );
    assert_eq!(got.recv_timeout(Duration::from_secs(2)).unwrap(), items());
    // another library is another instance
    let other = Endpoint::new(&d, Path::new("/data/two")).unwrap();
    assert!(matches!(
        claim(&other, &[], Duration::from_secs(1)),
        Claim::Primary(_)
    ));
    drop(first);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn ac_si_3_after_the_running_one_is_gone_the_next_launch_runs() {
    let d = dir("stale");
    let at = Endpoint::new(&d, Path::new("/data/x")).unwrap();
    let Claim::Primary(first) = claim(&at, &[], Duration::from_secs(1)) else {
        panic!()
    };
    drop(first);
    // a crash leaves the socket file: the lock is free, so it is stale and replaced
    #[cfg(unix)]
    std::fs::write(&at.socket, b"").unwrap();
    // The lock is released the moment `first` is dropped (its file closes), but a process spawned
    // by a test running in parallel (`ac_si_1_two_processes…`) holds a copy of every open file
    // between its fork and its exec (the copies are close-on-exec), and so the lock, for a few
    // milliseconds on a loaded runner (ubuntu-22.04 failed here 3 times). Poll the real condition,
    // bounded, with a short forward timeout so a held lock is retried quickly.
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut last = claim(&at, &[], Duration::from_millis(50));
    while !matches!(last, Claim::Primary(_)) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        last = claim(&at, &[], Duration::from_millis(50));
    }
    assert!(
        matches!(last, Claim::Primary(_)),
        "not the instance: {last:?}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn ac_si_4_a_running_one_that_does_not_answer_lets_the_launch_start_after_the_timeout() {
    let d = dir("busy");
    let at = Endpoint::new(&d, Path::new("/data/y")).unwrap();
    // the lock is held but nobody serves the endpoint (a hung instance)
    let Claim::Primary(_held) = claim(&at, &[], Duration::from_secs(1)) else {
        panic!()
    };
    let t = Instant::now();
    assert!(matches!(
        claim(&at, &items(), Duration::from_millis(300)),
        Claim::Alone(_)
    ));
    assert!(
        t.elapsed() < Duration::from_millis(1500),
        "{:?}",
        t.elapsed()
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn ac_si_2_two_launches_racing_make_exactly_one_running_instance() {
    let d = dir("race");
    let at = Endpoint::new(&d, Path::new("/data/z")).unwrap();
    let claims: Vec<Claim> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..8)
            .map(|_| s.spawn(|| claim(&at, &[], Duration::from_millis(300))))
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let primaries = claims
        .iter()
        .filter(|c| matches!(c, Claim::Primary(_)))
        .count();
    assert_eq!(primaries, 1);
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn ac_si_5_the_socket_and_its_folder_are_this_users_only() {
    use std::os::unix::fs::PermissionsExt;
    let d = dir("perm");
    let at = Endpoint::new(&d, Path::new("/data/p")).unwrap();
    let Claim::Primary(_p) = claim(&at, &[], Duration::from_secs(1)) else {
        panic!()
    };
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&at.socket), 0o600);
    assert_eq!(mode(at.socket.parent().unwrap()), 0o700);
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn review_1_an_existing_instance_folder_is_made_0700() {
    use std::os::unix::fs::PermissionsExt;
    let d = dir("existing");
    let at = Endpoint::new(&d, Path::new("/data/e")).unwrap();
    let folder = at.socket.parent().unwrap().to_path_buf();
    // the cache folder case: it exists already, with the default mode (and a loose umask)
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    let Claim::Primary(_p) = claim(&at, &[], Duration::from_secs(1)) else {
        panic!("this user's own folder is fine")
    };
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&folder), 0o700);
    assert_eq!(mode(&at.socket), 0o600);
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn review_1_a_link_or_another_users_folder_is_refused() {
    let d = dir("link");
    let at = Endpoint::new(&d, Path::new("/data/l")).unwrap();
    let folder = at.socket.parent().unwrap().to_path_buf();
    let target = d.join("elsewhere");
    std::fs::create_dir_all(&target).unwrap();
    std::os::unix::fs::symlink(&target, &folder).unwrap();
    assert!(matches!(
        claim(&at, &[], Duration::from_secs(1)),
        Claim::Alone(e) if e.kind() == io::ErrorKind::PermissionDenied
    ));
    // (nothing was made inside the link's target)
    assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);
    // the owner check, with another user's id
    let meta = std::fs::metadata(&target).unwrap();
    let me = std::os::unix::fs::MetadataExt::uid(&meta);
    assert!(os::owned_by(&meta, me).is_ok());
    assert!(os::owned_by(&meta, me.wrapping_add(1)).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn breaker_b6_a_socket_path_that_is_too_long_is_an_error_to_show() {
    let long = dir(&"x".repeat(120));
    let why = Endpoint::new(&long, Path::new("/data/long")).unwrap_err();
    assert!(why.to_string().contains("too long"), "{why}");
}

#[test]
fn breaker_b5_one_library_is_one_key_however_its_path_is_spelled() {
    let d = dir("key");
    let lib = d.join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::create_dir_all(d.join("other")).unwrap();
    let key = |p: &Path| Endpoint::new(&d, p).unwrap().lock;
    let plain = key(&lib);
    assert_eq!(plain, key(&d.join("lib").join("")), "a trailing separator");
    assert_eq!(
        plain,
        key(&d.join("other").join("..").join("lib")),
        "a dot-dot"
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&lib, d.join("link")).unwrap();
        assert_eq!(plain, key(&d.join("link")), "a link");
    }
    assert_ne!(plain, key(&d.join("lib2")));
    let _ = std::fs::remove_dir_all(&d);
}

/// Re-review: a first-ever launch (no data folder yet) and every later one share one key.
#[test]
fn rereview_a_first_launch_and_a_later_one_share_the_key() {
    let d = dir("first");
    let fresh = d.join("not-yet");
    let first = Endpoint::new(&d, &fresh).unwrap().lock;
    assert!(fresh.is_dir(), "made before the key");
    assert_eq!(first, Endpoint::new(&d, &fresh).unwrap().lock);
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn breaker_b11_flags_empty_nul_and_relative_paths_are_refused() {
    let ok = raw(&[(1, b"/a/b")]);
    assert_eq!(decode(&mut &ok[..]).unwrap().len(), 1);
    for (why, m) in [
        ("flag 7", raw(&[(7, b"/a/b")])),
        ("empty", raw(&[(0, b"")])),
        ("NUL", raw(&[(0, b"/a\0b/c")])),
        ("relative", raw(&[(0, b"rel.png")])),
        ("relative dot", raw(&[(0, b"./x")])),
    ] {
        assert!(decode(&mut &m[..]).is_err(), "{why}");
    }
}

#[cfg(unix)]
#[test]
fn review_nit_a_message_is_capped_in_all_not_only_per_path() {
    // 20 paths of 60 KiB each pass the per-path cap (64 KiB) and the count cap, but not the
    // total: the receiver never allocates more than MAX_MESSAGE_BYTES for one message
    let big = vec![b'a'; 60 * 1024];
    let mut path = b"/".to_vec();
    path.extend_from_slice(&big);
    let m = raw(&vec![(0u8, &path[..]); 20]);
    assert!(decode(&mut &m[..]).is_err());
    // and the sender leaves out what does not fit
    let many: Vec<Item> = (0..40)
        .map(|i| Item {
            path: PathBuf::from(format!("/{i}{}", "a".repeat(60 * 1024))),
            folder: false,
        })
        .collect();
    let m = encode(&many);
    assert!(m.len() <= MAX_MESSAGE_BYTES);
    assert!(!decode(&mut &m[..]).unwrap().is_empty());
}

/// A primary serving into a channel.
fn serving(d: &Path, data: &str) -> (Endpoint, Primary, mpsc::Receiver<Vec<Item>>) {
    let at = Endpoint::new(d, Path::new(data)).unwrap();
    let Claim::Primary(p) = claim(&at, &[], Duration::from_secs(1)) else {
        panic!("the first launch runs");
    };
    let (to, got) = mpsc::channel();
    p.serve(move |items| {
        let _ = to.send(items);
    })
    .unwrap();
    (at, p, got)
}

#[cfg(unix)]
#[test]
fn breaker_b3_idle_and_dripping_senders_do_not_keep_a_launch_from_forwarding() {
    use std::os::unix::net::UnixStream;
    let d = dir("idle");
    let (at, p, got) = serving(&d, "/data/idle");
    // five peers that connect and say nothing, one that drips a byte at a time
    let _idle: Vec<_> = (0..5)
        .map(|_| UnixStream::connect(&at.socket).unwrap())
        .collect();
    let mut drip = UnixStream::connect(&at.socket).unwrap();
    let slow = std::thread::spawn(move || {
        for b in MAGIC {
            if drip.write_all(&[*b]).is_err() {
                return true; // cut off
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        false
    });
    let t = Instant::now();
    let r = claim(&at, &items(), Duration::from_millis(1500));
    assert!(matches!(r, Claim::Forwarded), "{r:?}");
    assert!(
        t.elapsed() < Duration::from_millis(400),
        "{:?}",
        t.elapsed()
    );
    assert_eq!(got.recv_timeout(Duration::from_secs(1)).unwrap(), items());
    // the dripping sender is cut at the whole-message deadline (500 ms), not per byte
    assert!(slow.join().unwrap(), "the drip should have been cut off");
    drop(p);
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn breaker_b3_a_sender_that_never_commits_is_not_delivered() {
    use std::os::unix::net::UnixStream;
    let d = dir("nocommit");
    let (at, p, got) = serving(&d, "/data/nocommit");
    let mut c = UnixStream::connect(&at.socket).unwrap();
    c.write_all(&encode(&items())).unwrap();
    let mut ack = [0u8; 2];
    c.read_exact(&mut ack).unwrap();
    assert_eq!(&ack, ACK);
    // a launch that timed out here would now start on its own: it sends no commit byte
    std::thread::sleep(SERVE_DEADLINE + Duration::from_millis(300));
    assert!(got.try_recv().is_err(), "delivered without a commit");
    drop((c, p));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn breaker_b10_after_stop_nothing_is_answered_or_delivered() {
    let d = dir("stop");
    let (at, p, got) = serving(&d, "/data/stop");
    p.stop();
    let t = Instant::now();
    assert!(matches!(
        claim(&at, &items(), Duration::from_millis(1500)),
        Claim::Alone(_)
    ));
    // (refused at once, not after the wait)
    assert!(
        t.elapsed() < Duration::from_millis(1000),
        "{:?}",
        t.elapsed()
    );
    assert!(got.recv_timeout(Duration::from_millis(300)).is_err());
    drop(p);
    let _ = std::fs::remove_dir_all(&d);
}

/// Windows: is some other process able to take the pipe's name right now? (A second
/// `CreateNamedPipeW` with `FILE_FLAG_FIRST_PIPE_INSTANCE` fails while any instance lives.)
#[cfg(windows)]
fn name_is_taken(at: &Endpoint) -> bool {
    os::instance(&at.pipe, true).is_err()
}

#[cfg(windows)]
#[test]
fn review_blocker_the_pipe_is_this_users_and_systems_only() {
    let d = dir("dacl");
    let at = Endpoint::new(&d, Path::new("/data/dacl")).unwrap();
    let Claim::Primary(p) = claim(&at, &[], Duration::from_secs(1)) else {
        panic!()
    };
    let first = p.first.lock().unwrap();
    let sddl = os::dacl_sddl(first.as_ref().unwrap());
    // exactly two allow entries (this user, SYSTEM), protected from inheritance
    assert!(sddl.starts_with("D:P"), "{sddl}");
    assert_eq!(sddl.matches("(A;").count(), 2, "{sddl}");
    assert_eq!(sddl.matches("(").count(), 2, "{sddl}");
    // (SDDL writes some well-known accounts as an alias: the built-in Administrator, which
    // CI's runner is, as LA)
    let me = os::my_sid();
    let alias = if me.ends_with("-500") {
        "LA"
    } else {
        me.as_str()
    };
    assert!(
        sddl.contains(&format!(";;;{me})")) || sddl.contains(&format!(";;;{alias})")),
        "{sddl}"
    );
    assert!(sddl.contains(";;;SY)"), "{sddl}");
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(windows)]
#[test]
fn review_blocker_the_first_pipe_instance_flag_keeps_squatters_out() {
    let d = dir("first");
    let at = Endpoint::new(&d, Path::new("/data/first")).unwrap();
    let Claim::Primary(p) = claim(&at, &[], Duration::from_secs(1)) else {
        panic!()
    };
    // (a second launch's `listen`, or a squatter, cannot make a first instance)
    assert!(name_is_taken(&at));
    let (to, got) = mpsc::channel();
    p.serve(move |i| drop(to.send(i))).unwrap();
    assert!(name_is_taken(&at));
    assert!(matches!(
        claim(&at, &items(), Duration::from_secs(2)),
        Claim::Forwarded
    ));
    assert_eq!(got.recv_timeout(Duration::from_secs(2)).unwrap(), items());
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(windows)]
#[test]
fn breaker_b2_a_pipe_instance_exists_between_every_two_connections() {
    let d = dir("always");
    let at = Endpoint::new(&d, Path::new("/data/always")).unwrap();
    let Claim::Primary(p) = claim(&at, &[], Duration::from_secs(1)) else {
        panic!()
    };
    let (to, got) = mpsc::channel();
    p.serve(move |i| drop(to.send(i))).unwrap();
    for round in 0..20 {
        // a client that connects and goes away, then a real launch; after each the name is
        // still held (the next instance was made before the served one closed)
        drop(
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&at.pipe)
                .unwrap(),
        );
        assert!(name_is_taken(&at), "round {round}: after a client left");
        assert!(matches!(
            claim(&at, &items(), Duration::from_secs(2)),
            Claim::Forwarded
        ));
        assert!(name_is_taken(&at), "round {round}: after a launch");
        assert_eq!(got.recv_timeout(Duration::from_secs(2)).unwrap(), items());
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn ac_si_10_the_check_is_cheap_when_nothing_runs() {
    // (release: 0.05 ms Linux, 0.9 ms on the owner's Windows PC, docs/perf.md
    // `PERF instance_check_ms`; a debug build on a CI runner took 146 ms on Windows. What this
    // guards: nothing running never waits for an answer, i.e. stays far below the 1.5 s
    // forward timeout.)
    let d = dir("cheap");
    let at = Endpoint::new(&d, Path::new("/data/cheap")).unwrap();
    let t = Instant::now();
    let first = claim(&at, &[], Duration::from_secs(1));
    assert!(matches!(first, Claim::Primary(_)));
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    let _ = std::fs::remove_dir_all(&d);
}

/// The child side of the two-process test: a second launch (run only when the parent asks).
#[test]
fn si_child_launch() {
    let Some(d) = std::env::var_os("LUCIDRA_SI_CHILD") else {
        return;
    };
    let at = Endpoint::new(Path::new(&d), Path::new("/data/procs")).unwrap();
    match claim(&at, &items(), Duration::from_secs(3)) {
        Claim::Forwarded => {}
        other => panic!("not forwarded: {other:?}"),
    }
}

#[test]
fn ac_si_1_two_processes_the_second_hands_over_and_exits() {
    let d = dir("procs");
    let at = Endpoint::new(&d, Path::new("/data/procs")).unwrap();
    let Claim::Primary(first) = claim(&at, &[], Duration::from_secs(1)) else {
        panic!()
    };
    let (to, got) = mpsc::channel();
    first
        .serve(move |items| {
            let _ = to.send(items);
        })
        .unwrap();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "instance::tests::si_child_launch", "--nocapture"])
        .env("LUCIDRA_SI_CHILD", &d)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    // (bounded: the child is killed if it hangs)
    let deadline = Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(st) = child.try_wait().unwrap() {
            break st;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the second process hung");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(status.success());
    assert_eq!(got.recv_timeout(Duration::from_secs(2)).unwrap(), items());
    drop(first);
    let _ = std::fs::remove_dir_all(&d);
}
