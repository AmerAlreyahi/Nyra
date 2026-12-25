// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::fake::Fake;

fn says(inside: &str) -> Vec<u8> {
    format!(r#"{{"subsonic-response":{{"status":"ok","type":"navidrome","serverVersion":"0.66.0"{inside}}}}}"#)
        .into_bytes()
}

fn refuses(code: u16) -> Vec<u8> {
    format!(
        r#"{{"subsonic-response":{{"status":"failed","error":{{"code":{code},"message":"no"}}}}}}"#
    )
    .into_bytes()
}

#[test]
fn ac_sub_1_the_password_is_never_sent_and_no_salt_is_used_twice() {
    let s = Fake::new(|_| (200, says("")));
    let c = Subsonic::new(&s.base, " me ", "p\u{e4}ss & word");
    assert_eq!(c.check().unwrap().version, "navidrome 0.66.0");
    c.check().unwrap();
    let mut asked = s.asked.lock().unwrap().clone();
    asked.retain(|a| a.at != "/rest/getScanStatus");
    let part = |body: &str, name: &str| -> String {
        let mut parts = body.split('&').filter_map(|p| p.split_once('='));
        parts.find(|p| p.0 == name).unwrap().1.to_string()
    };
    for a in &asked {
        assert_eq!(
            (&*a.method, &*a.at),
            ("POST", "/rest/ping"),
            "nothing in the address"
        );
        assert!(!a.body.contains("word"), "{}", a.body);
        let salt = part(&a.body, "s");
        let right = format!("{:x}", md5::compute(format!("p\u{e4}ss & word{salt}")));
        assert_eq!(
            (part(&a.body, "t"), part(&a.body, "u")),
            (right, "me".into())
        );
    }
    assert_ne!(part(&asked[0].body, "s"), part(&asked[1].body, "s"));
    assert!(!format!("{c:?}").contains("word"));
    let at = c.form(&[("id", "a&b=c/../x")]);
    assert!(at.contains("id=a%26b%3Dc%2F..%2Fx") && !at.contains("word"));
}

#[test]
fn ac_sub_7_what_is_wrong_is_told_apart() {
    for (status, body, fault) in [
        (200, refuses(40), Fault::WrongKey),
        (200, refuses(50), Fault::NotAllowed),
        (200, refuses(70), Fault::Gone),
        (200, refuses(10), Fault::Refused(10)),
        (200, b"<html>hello</html>".to_vec(), Fault::OtherServer),
        (404, vec![], Fault::OtherServer),
        (302, vec![], Fault::Refused(302)),
        (500, vec![], Fault::Refused(500)),
    ] {
        let s = Fake::new(move |_| (status, body.clone()));
        let c = Subsonic::new(&s.base, "me", "p");
        assert_eq!(c.check(), Err(fault.clone()));
        assert_eq!(s.count(), 1, "asked once, no redirect followed");
        let to = std::env::temp_dir().join(format!("nyra-cover-{}", std::process::id()));
        assert_eq!(c.cover("x", 300, &to, &|| false), Err(fault));
        assert!(!to.exists(), "a refusal is no picture");
    }
    let c = Subsonic::new("http://127.0.0.1:1", "me", "p");
    assert!(matches!(c.check(), Err(Fault::Unreachable(_))));
}

#[test]
fn ac_sub_2_songs_are_read_with_what_is_missing_missing() {
    let s = Fake::new(|a| match &*a.at {
        "/rest/search3" => (
            200,
            says(
                r#","searchResult3":{"song":[{"id":"a","title":"One","artist":"Sea","album":"","track":0,
                "discNumber":2,"year":2023,"duration":5,"size":9,"suffix":"mp3","coverArt":"al-1",
                "created":"2026-12-24T21:30:17.743Z","starred":"2026-12-24T21:30:17Z"},{"id":"b"},{"id":""}]}"#,
            ),
        ),
        _ => (
            200,
            says(r#","starred2":{},"scanStatus":{"scanning":true,"count":3,"lastScan":"x"}"#),
        ),
    });
    let c = Subsonic::new(&s.base, "me", "p");
    let songs = c.songs(500).unwrap();
    assert!(s.asked.lock().unwrap()[0].body.contains("songOffset=500"));
    assert_eq!(songs.len(), 2, "one without an id is none");
    let a = &songs[0];
    assert_eq!(
        (&a.album, a.track, a.disc, a.seconds),
        (&None, None, Some(2), Some(5))
    );
    assert_eq!((a.favorite, a.added), (true, Some(1_798_147_817_743)));
    assert_eq!(
        songs[1],
        Song {
            item: item("b"),
            id: "b".into(),
            ..Song::default()
        }
    );
    assert_eq!(c.favorites().unwrap(), []);
    assert_eq!(c.scan().unwrap(), None, "not while it is scanning");
}

/// The player gets a song's bytes, never its address; a server that leads elsewhere is not followed.
#[test]
fn ac_sub_1_a_song_is_read_here_and_never_elsewhere() {
    let s = Fake::new(|_| (206, b"the song".to_vec()));
    let song = Subsonic::new(&s.base, "me", "pass-word").song("a").unwrap();
    let mut end = String::new();
    song.read_from(4).read_to_string(&mut end).unwrap();
    assert_eq!((song.size, &*end), (8, "song"));
    let asked = s.asked.lock().unwrap().clone();
    assert!(asked.iter().all(|a| a.at == "/rest/stream"), "{asked:?}");
    assert!(!format!("{asked:?} {song:?}").contains("pass-word"));
    for (status, fault) in [
        (302, Fault::Refused(302)),
        (401, Fault::WrongKey),
        (500, Fault::Refused(500)),
    ] {
        let s = Fake::new(move |_| (status, vec![]));
        let c = Subsonic::new(&s.base, "me", "p");
        assert_eq!(c.song("a"), Err(fault));
        assert_eq!(s.count(), 1, "not followed");
    }
}

#[test]
fn ac_sub_6_playlists_are_read_in_their_order() {
    let s = Fake::new(|a| match &*a.at {
        "/rest/getPlaylists" => (
            200,
            says(
                r#","playlists":{"playlist":[{"id":"p","name":"Rain","songCount":2,"changed":"2026-12-25T01:00:00Z"},{"id":"q"}]}"#,
            ),
        ),
        _ if a.body.contains("id=p") => (
            200,
            says(r#","playlist":{"id":"p","entry":[{"id":"b"},{"id":"a"}]}"#),
        ),
        _ => (200, refuses(70)),
    });
    let c = Subsonic::new(&s.base, "me", "p");
    let all = c.playlists().unwrap();
    assert_eq!((&*all[0].name, all.len()), ("Rain", 2));
    assert_eq!(all[0].stamp().unwrap(), "2026-12-25T01:00:00Z 2");
    assert_eq!(all[1].stamp(), None, "it does not say when it changed");
    assert_eq!(c.playlist("p").unwrap(), [item("b"), item("a")]);
    assert_eq!(c.playlist("q"), Err(Fault::Gone));
    // a server without any says nothing, or an empty list
    let s = Fake::new(|_| (200, says(r#","playlists":{}"#)));
    assert_eq!(Subsonic::new(&s.base, "me", "p").playlists(), Ok(vec![]));
}
