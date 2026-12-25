// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn link(address: &str) -> Opened {
    Opened {
        address: address.into(),
        ..Opened::default()
    }
}

/// AC-LK-1, AC-LK-3: the newest first, each once; a kept one stays kept and outlives the others.
#[test]
fn ac_lk_1_the_list() {
    let mut v = Video::default();
    v.opened(link("https://a.org/kept.mp4"));
    v.links[0].kept = true;
    for i in 0..40 {
        v.opened(link(&format!("https://a.org/{i}.mp4")));
    }
    assert_eq!(v.links.len(), Video::MAX_LINKS + 1);
    assert_eq!(v.links[0].address, "https://a.org/39.mp4");
    assert!(v.links.last().unwrap().kept);
    v.opened(link("https://a.org/kept.mp4"));
    assert!(v.links[0].kept && v.links.iter().filter(|l| l.kept).count() == 1);
}

/// AC-LK-4: nothing is written while it is off, and an address with a password never is.
#[test]
fn ac_lk_4_what_is_never_written() {
    let mut v = Video::default();
    v.opened(link("https://me:secret@a.org/x.mp4"));
    for secret in [
        "https://",
        "https://a.org/x.m3u8?token=abc",
        "https://a.org/x.m3u8?a=1&X-Amz-Signature=abc",
        "https://a.org/get.php?username=me&password=secret",
        "https://a.org/x.mp4#access_token=abc",
        "http://tv.example.com:8080/me/secret/1234.ts",
        "http://tv.example.com/live/me/secret/1234.m3u8",
        "http://tv.example.com/live//me/secret/news.m3u8",
        "http://tv.example.com/a/b/c/d/1234",
        "http://tv.example.com/123456/987654/1234.ts",
        "http://tv.example.com/me/987654/1234.ts",
        "http://tv.example.com/2024/05/me/secret/1234.ts",
        "https://a.org/x.m3u8?%74oken=abc",
        "https://a.org/x.m3u8?wmsAuthSign=abc",
        "https://a.org/x.m3u8?md5=abc&expires=1",
        "https://a.org/x.m3u8?q=0123456789abcdef0",
        "https://a.org/hls/token=abc/x.m3u8",
        "https://a.org/hls/8f14e45fceea167a5a36dedd4bea2543/x.m3u8",
    ] {
        v.opened(link(secret));
        assert!(v.links.is_empty(), "{secret}");
    }
    for fine in [
        "https://www.youtube.com/watch?v=abc&list=def",
        "https://a.org/radio/live.mp3",
        "https://a.org/watch.m3u8?quality=high",
        "https://a.org/2024/05/film.mp4",
        "https://a.org/2024/05/01.mp4",
        "https://stream.example.com/coast_radio-128",
        "https://a.org/live/coast.m3u8",
    ] {
        v.opened(link(fine));
        assert_eq!(v.links[0].address, fine);
    }
    v.links.clear();
    v.keep_links = false;
    v.opened(link("https://a.org/x.mp4"));
    assert!(v.links.is_empty());
}

/// AC-LK-4: the file is this user's alone to read.
#[cfg(unix)]
#[test]
fn ac_lk_4_nobody_else_reads_the_file() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("nyra-links-{}", std::process::id()));
    let at = dir.join("settings.toml");
    crate::settings::save(&at, &Default::default()).unwrap();
    let mode = std::fs::metadata(&at).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_lk_1_the_file_round_trips_and_junk_is_left_out() {
    #[derive(Deserialize)]
    struct File {
        #[serde(deserialize_with = "lenient")]
        links: Vec<Opened>,
    }
    let text = "links = [{ address = \"https://a.org/x\", kept = true }, 7, { address = 3 }, {}]";
    let f: File = toml::from_str(text).unwrap();
    assert_eq!((f.links.len(), f.links[0].kept), (1, true));
}
