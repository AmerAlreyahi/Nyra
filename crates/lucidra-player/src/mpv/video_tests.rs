// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// Breaker 8: rapid open / Esc cycles must not pile engines up — a new engine waits while
/// `MAX_LIVE` are alive and gets its place once an older one is freed.
#[test]
fn breaker8_engine_pile_up_is_bounded() {
    // (its own count: the real engines' tests run in other processes)
    let a = Live::take(MAX_LIVE, Duration::ZERO).expect("first");
    let b = Live::take(MAX_LIVE, Duration::ZERO).expect("second");
    assert!(
        Live::take(MAX_LIVE, Duration::from_millis(20)).is_none(),
        "a third waits, then gives up"
    );
    let waiter = std::thread::spawn(|| Live::take(MAX_LIVE, Duration::from_secs(5)).is_some());
    std::thread::sleep(Duration::from_millis(50));
    drop(a); // an older engine's reaper finished
    assert!(
        waiter.join().unwrap(),
        "the waiting one gets the freed place"
    );
    drop(b);
}

#[test]
fn ac_video_7_subtitles_named_like_the_film_beside_it_and_in_subs() {
    let dir = std::env::temp_dir().join(format!("lucidra-subs-for-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("Subs")).unwrap();
    let film = dir.join("فيلم.mkv");
    for n in [
        "فيلم.srt",
        "فيلم.ar.srt",
        "فيلم.en.forced.ASS",
        "فيلم.txt",
        "other.srt",
    ] {
        std::fs::write(dir.join(n), "1\n").unwrap();
    }
    std::fs::write(dir.join("Subs").join("فيلم.fr.vtt"), "WEBVTT\n").unwrap();
    std::fs::create_dir_all(dir.join("فيلم.dir.srt")).unwrap(); // a folder: skipped
    let names: Vec<String> = subtitles_for(&film)
        .iter()
        .map(|p| {
            let rel = p.strip_prefix(&dir).unwrap().to_string_lossy();
            rel.replace('\\', "/")
        })
        .collect();
    assert_eq!(
        names,
        [
            "فيلم.ar.srt",
            "فيلم.en.forced.ASS",
            "فيلم.srt",
            "Subs/فيلم.fr.vtt"
        ]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Re-review 8: 192-byte packets (a time code before each sync byte) are a transport stream
/// too; text is not.
#[test]
fn rereview8_transport_streams_with_188_and_192_byte_packets() {
    let dir = std::env::temp_dir().join(format!("lucidra-ts-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, packet, ok) in [("a.ts", 188usize, true), ("b.ts", 192, true)] {
        let mut b = Vec::new();
        for _ in 0..4 {
            let mut p = vec![0u8; packet];
            p[packet - 188] = 0x47;
            b.extend(p);
        }
        let f = dir.join(name);
        std::fs::write(&f, b).unwrap();
        assert_eq!(is_transport_stream(&f), ok, "{name}");
    }
    let f = dir.join("c.ts");
    std::fs::write(&f, "export const G = 1;\n".repeat(40)).unwrap();
    assert!(!is_transport_stream(&f));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Re-review 1: a subtitle folder is read once on a case-insensitive file system (macOS
/// listed `Subs/` and `subs/` both), `SUBS/` counts, and the film's name matches in any case
/// (`Film.en.srt` beside `film.mkv`, as mpv's `sub-auto` did).
#[test]
fn rereview1_subtitle_folders_and_names_match_in_any_case_and_once() {
    let dir = std::env::temp_dir().join(format!("lucidra-subs-case-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("SUBS")).unwrap();
    std::fs::write(dir.join("Film.en.srt"), "1\n").unwrap();
    std::fs::write(dir.join("SUBS").join("FILM.fr.srt"), "1\n").unwrap();
    let found = subtitles_for(&dir.join("film.mkv"));
    let names: Vec<String> = found
        .iter()
        .map(|p| {
            let rel = p.strip_prefix(&dir).unwrap().to_string_lossy();
            rel.replace('\\', "/")
        })
        .collect();
    assert_eq!(names, ["Film.en.srt", "SUBS/FILM.fr.srt"]);
    let _ = std::fs::remove_dir_all(&dir);
}

// (APFS refuses names that are not UTF-8: os error 92)
#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn ac_video_7_subtitles_of_a_film_with_a_non_utf8_name() {
    use std::os::unix::ffi::OsStrExt;
    let dir = std::env::temp_dir().join(format!("lucidra-subs-raw-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let film = dir.join(OsStr::from_bytes(b"film\xff.mkv"));
    let sub = dir.join(OsStr::from_bytes(b"film\xff.en.srt"));
    std::fs::write(&sub, "1\n").unwrap();
    assert_eq!(subtitles_for(&film), [sub]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Owner, 2026-12-24 ("lighter than vlc: make it true"): a film up to Full HD does not hold a
/// picture store per core; a larger one, or one of unknown size, keeps every core.
#[test]
fn a_full_hd_film_decodes_on_four_threads_a_larger_one_on_all() {
    for (w, h) in [(320, 180), (1920, 1080), (1920, 1088), (1080, 1920)] {
        assert_eq!(super::decoder_threads(w, h), Some(4), "{w} x {h}");
    }
    for (w, h) in [(2560, 1440), (3840, 2160), (7680, 4320), (0, 0)] {
        assert_eq!(super::decoder_threads(w, h), None, "{w} x {h}");
    }
}

/// AC-PF-9 (security review, 2026-12-24): what a link leads to is judged by its name, before anything looks
/// at it: `\\\\server\\share` in a list on the net would have made Windows sign in to that server. Also once the
/// first of the list has loaded (nothing is asked for then), and for a file that leads elsewhere.
#[test]
fn ac_pf_9_nothing_but_what_was_asked_for_is_looked_at() {
    let link = (Path::new("https://a.org/x.m3u"), c"https://a.org/x.m3u");
    let file = (Path::new("/films/a.mkv"), c"/films/a.mkv");
    assert_eq!(way(Some(link), c"https://a.org/x.m3u"), Way::Link);
    assert_eq!(way(Some(link), c"http://b.org/live"), Way::Link);
    assert_eq!(way(Some(file), c"/films/a.mkv"), Way::File);
    let refused = |asked, next| matches!(way(asked, next), Way::Refused(_));
    for next in [
        c"\\\\evil\\s\\a.mkv",
        c"//evil/s/a.mkv",
        c"/etc/passwd",
        c"file:///etc/passwd",
        c"edl://a.mkv",
    ] {
        for asked in [Some(link), Some(file), None] {
            assert!(refused(asked, next), "{asked:?} -> {next:?}");
        }
    }
    // AC-YT-8: a page is opened only by its own address, and leads nowhere by itself
    let page = c"https://www.youtube.com/watch?v=DEu5EJ18wP8";
    let asked = (Path::new(page.to_str().unwrap()), page);
    assert_eq!(way(Some(asked), page), Way::Page);
    assert!(refused(Some(asked), c"https://a.org/2") && refused(None, page));
    assert!(refused(None, c"https://a.org/2") && refused(Some(file), c"https://a.org/2"));
}

/// AC-PF-20, AC-PF-21: what mpv is given for the speakers and for even volume, beside the equaliser.
#[test]
fn ac_pf_20_the_sound_goes_through_what_was_asked_for() {
    use lucidra_core::film::Speakers;
    assert_eq!(
        tune::Sound::default().filters(),
        "",
        "no filter as it starts"
    );
    assert_eq!(tune::speakers(Speakers::Auto), None);
    let all: std::collections::HashSet<_> = Speakers::ALL.map(tune::speakers).into();
    assert_eq!(all.len(), 5, "each its own");
}
