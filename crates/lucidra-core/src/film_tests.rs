// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// AC-PF-9: only an address of something to play is a link; a file, a folder or another kind of address
/// never is.
#[test]
fn ac_pf_9_what_counts_as_a_link() {
    for (typed, link_is) in [
        (" https://a.org/live.m3u8 ", Some("https://a.org/live.m3u8")),
        ("HTTP://a.org/x", Some("http://a.org/x")),
        (
            "radio.example.com/stream",
            Some("https://radio.example.com/stream"),
        ),
        ("rtsp://10.0.0.5:554/cam", Some("rtsp://10.0.0.5:554/cam")),
        ("", None),
        ("clip.mp4", None),
        ("file:///etc/passwd", None),
        ("smb://server/share/a.mkv", None),
        ("https://", None),
        ("https:///x", None),
        ("https://a.org/a b", None),
        ("javascript:alert(1)", None),
    ] {
        assert_eq!(link(typed).as_deref(), link_is, "{typed:?}");
    }
    assert!(is_link(Path::new("https://a.org/x")));
    for file in ["/films/a.mkv", "C:\\films\\a.mkv", "file:///a.mkv", "a.mkv"] {
        assert!(!is_link(Path::new(file)), "{file}");
    }
}

#[test]
fn ac_pf_9_a_links_name_never_shows_its_password() {
    assert_eq!(
        link_name("https://me:secret@a.org/tv/news.m3u8?key=1"),
        "news.m3u8"
    );
    assert_eq!(link_name("rtsp://me:secret@10.0.0.5/"), "10.0.0.5");
}

/// AC-PF-5: moving a band starts from the curve on screen; a broken settings file stays in range.
#[test]
fn ac_pf_5_a_moved_band_makes_the_curve_the_users_own() {
    let mut e = Equaliser {
        preset: Preset::Bass,
        ..Default::default()
    };
    let mut want = e.gains();
    e.set_band(4, 99);
    want[4] = GAIN_MAX;
    assert_eq!((e.on, e.preset, e.gains()), (true, Preset::Own, want));
    e.own = [i8::MIN; 10];
    assert_eq!(e.gains(), [-GAIN_MAX; 10]);
}

/// AC-PF-16: YouTube's addresses are pages, however they are written; one that only looks like it is not.
#[test]
fn ac_pf_16_youtube_is_a_web_page() {
    for page in [
        "https://youtu.be/DEu5EJ18wP8?si=x",
        "https://youtube.com/playlist?list=RDDEu5EJ18wP8&playnext=1",
        "https://www.YouTube.com/watch?v=x",
        "http://m.youtube.com:443/shorts/x",
        "https://music.youtube.com/watch?v=x",
    ] {
        assert!(is_web_page(page), "{page}");
    }
    for other in [
        "https://notyoutube.com/a.mp4",
        "https://youtube.com.a.org/a.mp4",
        "https://a.org/youtube.com/a.mp4",
        "https://youtube.com@a.org/a.mp4",
    ] {
        assert!(!is_web_page(other), "{other}");
    }
}
