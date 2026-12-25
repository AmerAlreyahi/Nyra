// SPDX-License-Identifier: GPL-3.0-or-later
use super::run::trouble;
use super::*;

const APART: &str = r#"{"title":"A\u0007 film","is_live":false,"chapters":[{"start_time":0,"end_time":5,"title":"One"},{"start_time":-1}],
"requested_formats":[{"url":"https://r1.googlevideo.com/v","protocol":"https","http_headers":{"User-Agent":"UA"},"vcodec":"avc1"},
{"url":"https://r2.googlevideo.com/a","protocol":"https"}]}"#;

fn json(s: &str) -> Asked {
    read(&s.replace('\n', "")).unwrap_or_else(|e| panic!("{e:?}"))
}

/// AC-YT-1: the picture, the sound beside it, the name, the chapters.
#[test]
fn ac_yt_1_reads_a_video() {
    let a = json(APART);
    assert!(a.whole);
    assert_eq!(a.film.title, "A film");
    assert_eq!(
        a.film.sound.as_deref(),
        Some("https://r2.googlevideo.com/a")
    );
    assert_eq!(
        (a.film.url.as_str(), a.film.agent.as_str()),
        ("https://r1.googlevideo.com/v", "UA")
    );
    assert_eq!(a.film.chapters, [(0.0, Some("One".into()))]);
    let live = r#"{"title":"L 2026-12-25 08:45","fulltitle":"L","is_live":true,"url":"https://manifest.googlevideo.com/x.m3u8","protocol":"m3u8_native"}"#;
    assert!(json(live).whole && json(live).film.title == "L");
    // AC-YT-4: only the small file was given: the rest was held back
    let small = r#"{"title":"S","url":"https://r.googlevideo.com/18","protocol":"https"}"#;
    assert!(!json(small).whole);
}

/// AC-YT-8: nothing but YouTube's video servers, over https.
#[test]
fn ac_yt_8_an_address_elsewhere_is_refused() {
    for url in [
        "http://r1.googlevideo.com/v",
        "https://googlevideo.com.a.org/v",
        "https://x@r1.googlevideo.com/v",
        "https://r1.googlevideo.com@a.org/v",
        "https://a.org/r1.googlevideo.com/v",
        "file:///etc/passwd",
    ] {
        let said = APART
            .replace("https://r1.googlevideo.com/v", url)
            .replace('\n', "");
        assert!(matches!(read(&said), Err(Trouble::Broken(_))), "{url}");
        let said = APART
            .replace("https://r2.googlevideo.com/a", url)
            .replace('\n', "");
        assert!(matches!(read(&said), Err(Trouble::Broken(_))), "{url}");
    }
    assert!(row(r#"{"id":"--exec","title":"x"}"#).is_none());
    assert_eq!(
        row(r#"{"id":"DEu5EJ18wP8","title":null,"duration":5}"#)
            .unwrap()
            .length,
        Some(5.0)
    );
}

/// AC-YT-6: the helper's words, as what the card says.
#[test]
fn ac_yt_6_why_it_does_not_play() {
    let kind = |s: &str| trouble(&format!("WARNING: x\nERROR: [youtube] DEu5EJ18wP8: {s}\n"));
    assert_eq!(
        kind("This video is unavailable"),
        Trouble::Gone("This video is unavailable".into())
    );
    assert!(matches!(
        kind("Private video. Sign in if you've been granted access"),
        Trouble::Gone(_)
    ));
    assert!(matches!(
        kind("Sign in to confirm your age"),
        Trouble::SignIn(_)
    ));
    assert!(matches!(
        kind("Join this channel to get access to members-only content"),
        Trouble::SignIn(_)
    ));
    assert!(matches!(
        kind("Sign in to confirm you’re not a bot"),
        Trouble::Broken(_)
    ));
    assert!(matches!(
        kind("Unable to download API page: Failed to resolve 'www.youtube.com'"),
        Trouble::Offline(_)
    ));
    assert!(matches!(
        kind("Signature extraction failed"),
        Trouble::Broken(_)
    ));
    assert!(matches!(trouble(""), Trouble::Broken(_)));
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nyra-tube-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// AC-YT-7, AC-YT-9: the packed helper, a newer one kept with the data, and a build with none.
#[test]
fn ac_yt_9_which_helper() {
    let d = scratch("which");
    let (exe, data) = (d.join("app/nyra"), d.join("data"));
    assert_eq!(Tool::find(&exe, &data), None);
    let put = |dir: &Path, v: &str| {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(PROGRAM), "").unwrap();
        std::fs::write(dir.join("version"), v).unwrap();
    };
    put(&d.join("app/tube"), "2026.12.12\n");
    let packed = d.join("app/tube").join(PROGRAM);
    assert_eq!(Tool::find(&exe, &data).unwrap().program, packed);
    put(&data.join("tube"), "2026.9.30");
    assert_eq!(
        Tool::find(&exe, &data).unwrap().program,
        packed,
        "an older one"
    );
    put(&data.join("tube"), "2027.1.2");
    let t = Tool::find(&exe, &data).unwrap();
    assert_eq!(t.program, data.join("tube").join(PROGRAM));
    assert_eq!(
        t.script,
        d.join("app/tube").join(SCRIPT),
        "the script engine is the packed one"
    );
    let _ = std::fs::remove_dir_all(d);
}

#[cfg(unix)]
mod with_a_helper {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    fn helper(d: &Path, script: &str) -> Tool {
        let program = d.join("yt-dlp");
        std::fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(&program, mode).unwrap();
        Tool {
            program,
            script: d.join("qjs"),
        }
    }

    /// AC-YT-3, AC-YT-8: a list's rows; the address is the last word, after `--`; none of this program's
    /// environment goes along.
    #[test]
    fn ac_yt_3_a_list() {
        let d = scratch("list");
        let t = helper(
            &d,
            r#"for a; do last=$a; done
echo "$@" > "${0%/*}/args"; /usr/bin/env > "${0%/*}/env"
echo '{"id":"DEu5EJ18wP8","title":"One","duration":61.0}'
echo '{"id":"bad id","title":"x"}'
echo '{"id":"aqz-KE-bpKQ","title":"Two","duration":null}'"#,
        );
        let rows = list(&t, "PLab", None, &AtomicBool::new(false)).unwrap();
        assert_eq!(
            rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(),
            ["One", "Two"]
        );
        let args = std::fs::read_to_string(d.join("args")).unwrap();
        assert!(
            args.trim_end()
                .ends_with("-- https://www.youtube.com/playlist?list=PLab")
        );
        assert!(args.starts_with("--ignore-config --no-plugin-dirs"));
        assert!(args.contains(" 1:200 "));
        // a mix never ends: fewer, and beside its video
        list(
            &t,
            "RDDEu5EJ18wP8",
            Some("DEu5EJ18wP8"),
            &AtomicBool::new(false),
        )
        .unwrap();
        let args = std::fs::read_to_string(d.join("args")).unwrap();
        assert!(args.contains(" 1:50 "));
        assert!(
            args.trim_end()
                .ends_with("v=DEu5EJ18wP8&list=RDDEu5EJ18wP8")
        );
        let env = std::fs::read_to_string(d.join("env")).unwrap();
        assert!(!env.contains("CARGO"), "{env}");
        let _ = std::fs::remove_dir_all(d);
    }

    /// AC-YT-4: what the quick way cannot give is asked for with the script, once; a video for signed-in
    /// people is not.
    #[test]
    fn ac_yt_4_the_script_only_when_needed() {
        let d = scratch("twice");
        let t = helper(
            &d,
            r#"echo x >> "${0%/*}/runs"
case "$*" in *quickjs*) echo "ERROR: [youtube] a: still broken" >&2;; *) echo '{"title":"S","url":"https://r.googlevideo.com/18"}'; exit 0;; esac
exit 1"#,
        );
        let runs = || {
            std::fs::read_to_string(d.join("runs"))
                .unwrap()
                .lines()
                .count()
        };
        let e = film(&t, "DEu5EJ18wP8", &AtomicBool::new(false)).unwrap_err();
        assert_eq!((e, runs()), (Trouble::Broken("still broken".into()), 2));
        let t = helper(
            &d,
            r#"echo x >> "${0%/*}/runs"; echo "ERROR: Sign in to confirm your age" >&2; exit 1"#,
        );
        let e = film(&t, "DEu5EJ18wP8", &AtomicBool::new(false)).unwrap_err();
        assert!(matches!(e, Trouble::SignIn(_)) && runs() == 3);
        let _ = std::fs::remove_dir_all(d);
    }

    /// AC-YT-5: stopped, the helper and what it started are gone at once.
    #[test]
    fn ac_yt_5_stopped_at_once_with_what_it_started() {
        let d = scratch("stop");
        let t = helper(&d, r#"sleep 30 & echo $! > "${0%/*}/pid"; wait"#);
        let stop = Arc::new(AtomicBool::new(false));
        let (s, pid) = (stop.clone(), d.join("pid"));
        let at = pid.clone();
        let stopper = std::thread::spawn(move || {
            while std::fs::read_to_string(&at)
                .unwrap_or_default()
                .trim()
                .is_empty()
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            s.store(true, Ordering::Relaxed);
            Instant::now()
        });
        let e = film(&t, "DEu5EJ18wP8", &stop).unwrap_err();
        let took = stopper.join().unwrap().elapsed();
        assert!(
            e == Trouble::Stopped && took < Duration::from_secs(1),
            "{e:?} {took:?}"
        );
        let child: i32 = std::fs::read_to_string(pid)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // (killed; whoever adopts it may take a moment to bury it)
        let gone = || {
            let stat = std::fs::read_to_string(format!("/proc/{child}/stat")).unwrap_or_default();
            let there = unsafe { libc::kill(child, 0) } == 0;
            !there || stat.contains(") Z")
        };
        let until = Instant::now() + Duration::from_secs(2);
        while !gone() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(gone());
        let _ = std::fs::remove_dir_all(d);
    }
}

/// AC-YT-7: a newer yt-dlp is kept only when it is the one its release lists.
#[test]
fn ac_yt_7_a_newer_helper_is_checked() {
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};
    let listed = Arc::new(Mutex::new(String::new()));
    let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let home = format!("http://{}", door.local_addr().unwrap());
    let sums = listed.clone();
    let sig = Arc::new(Mutex::new("2027".to_string()));
    let by = sig.clone();
    std::thread::spawn(move || {
        for s in door.incoming() {
            let Ok(mut s) = s else { return };
            let mut asked = [0; 2048];
            let n = s.read(&mut asked).unwrap_or(0);
            let asked = String::from_utf8_lossy(&asked[..n]).into_owned();
            let path = asked.split(' ').nth(1).unwrap_or_default().to_string();
            let (head, body) = match path.as_str() {
                "/latest" => (
                    "302 Found\r\nLocation: https://x/releases/tag/2027.01.02",
                    String::new(),
                ),
                p if p.ends_with(".sig") => ("200 OK", by.lock().unwrap().clone()),
                p if p.ends_with("SHA2-256SUMS") => ("200 OK", sums.lock().unwrap().clone()),
                p if p.starts_with("/download/2027.01.02/yt-dlp") => {
                    ("200 OK", "the program".into())
                }
                _ => ("404 Not Found", String::new()),
            };
            let _ = write!(
                s,
                "HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let d = scratch("newer");
    let stop = AtomicBool::new(false);
    // (the real check has its own test: here a "signature" is the year it was made in)
    let signed = |_: &[u8], by: &[u8]| match by {
        b"2027" => Some(1_798_848_000), // 2027-01-02
        b"2026" => Some(1_767_225_600), // 2026-01-01
        _ => None,
    };
    let build = ["yt-dlp.exe", "yt-dlp_linux", "yt-dlp_macos"];
    let say = |sum: &str| *listed.lock().unwrap() = build.map(|b| format!("{sum}  {b}\n")).concat();
    say(&"0".repeat(64));
    assert!(
        update::from(&home, &[2026, 12, 12], &d, signed, &stop).is_none(),
        "not the listed one"
    );
    assert_eq!(
        std::fs::read_dir(&d).unwrap().count(),
        0,
        "nothing is left of it"
    );
    say("b9b8a2a13ff1f5ae5d6d9c5c0a0c0c0c0000000000000000000000000000000");
    assert!(
        update::from(&home, &[2026, 12, 12], &d, signed, &stop).is_none(),
        "a broken list"
    );
    let sum = <sha2::Sha256 as sha2::Digest>::digest(b"the program");
    say(&sum.iter().map(|b| format!("{b:02x}")).collect::<String>());
    assert!(
        update::from(&home, &[2027, 1, 2], &d, signed, &stop).is_none(),
        "no newer one"
    );
    for (by, why) in [
        ("", "signed by nobody"),
        ("2026", "an old release under a new name"),
    ] {
        *sig.lock().unwrap() = by.into();
        assert!(
            update::from(&home, &[2026, 12, 12], &d, signed, &stop).is_none(),
            "{why}"
        );
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0, "{why}");
    }
    *sig.lock().unwrap() = "2027".into();
    assert!(update::from(&home, &[2026, 12, 12], &d, signed, &stop).is_some());
    assert_eq!(std::fs::read(d.join(PROGRAM)).unwrap(), b"the program");
    assert_eq!(update::version(&d), [2027, 1, 2]);
    let _ = std::fs::remove_dir_all(d);
}

/// AC-YT-4: addresses that serve a film's first part alone are found out before it plays.
#[test]
fn ac_yt_4_the_middle_of_the_film_is_asked_for() {
    use std::io::{Read, Write};
    let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", door.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut s in door.incoming().flatten() {
            let mut asked = [0; 2048];
            let n = s.read(&mut asked).unwrap_or(0);
            let asked = String::from_utf8_lossy(&asked[..n]).to_lowercase();
            // (/half serves nothing past byte 300)
            let from = asked
                .split("bytes=")
                .nth(1)
                .and_then(|r| r.split('-').next()?.parse().ok());
            let refused = asked.contains("/half") && from.unwrap_or(0u64) > 300;
            let word = if refused { "403 No" } else { "206 Part" };
            let _ = write!(
                s,
                "HTTP/1.1 {word}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
        }
    });
    let film = |picture: &str, sound: Option<&str>| Film {
        title: String::new(),
        url: format!("{at}/{picture}?clen=1000"),
        sound: sound.map(|s| format!("{at}/{s}?clen=1000")),
        agent: "UA".into(),
        chapters: vec![],
    };
    assert!(run::answers(&film("whole", None)));
    assert!(run::answers(&film("whole", Some("whole"))));
    assert!(!run::answers(&film("half", None)));
    assert!(!run::answers(&film("whole", Some("half"))));
}
