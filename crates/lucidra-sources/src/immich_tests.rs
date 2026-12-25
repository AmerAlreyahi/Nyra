// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::fake::Fake;

const USER: &str = "7a7140ff-fb70-4063-acd2-ed76fbf60109";
const ITEM: &str = "cd696c63-1152-40ac-bec3-b3b127a318c7";

fn ok(text: impl Into<Vec<u8>>) -> (u16, Vec<u8>) {
    (200, text.into())
}

/// Answers "Test connection" as version `v`, to the key "good".
fn server(v: &'static str) -> Fake {
    Fake::new(move |a| match a.at.as_str() {
        "/api/server/version" => ok(v),
        _ if a.key != "good" => (401, b"{}".to_vec()),
        "/api/users/me" => ok(format!(r#"{{"id":"{USER}","name":"Amal"}}"#)),
        "/api/assets/statistics?visibility=timeline" => {
            ok(r#"{"images":49,"videos":1,"total":50}"#)
        }
        _ => (404, vec![]),
    })
}

#[test]
fn ac_imm_2_the_test_says_who_it_is_or_what_is_wrong() {
    let s = server(r#"{"major":4,"minor":0,"patch":1,"prerelease":null}"#);
    let found = Immich::new(&s.base, " good\n").check().unwrap();
    assert_eq!(
        (found.version.as_str(), found.user.as_str()),
        ("4.0.1", "Amal")
    );
    assert_eq!((found.photos, found.videos), (49, 1));
    let again = Immich::new(&s.base, "good").check().unwrap();
    assert_eq!(
        again.source, found.source,
        "the same server and user, the same number"
    );
    assert_eq!(Immich::new(&s.base, "bad").check(), Err(Fault::WrongKey));
    let old = server(r#"{"major":1,"minor":106,"patch":0}"#);
    assert_eq!(
        Immich::new(&old.base, "good").check(),
        Err(Fault::TooOld("1.106.0".into()))
    );
    let other = Fake::new(|_| ok("<html>hello</html>"));
    assert_eq!(
        Immich::new(&other.base, "good").check(),
        Err(Fault::OtherServer)
    );
    let empty = Fake::new(|_| (404, vec![]));
    assert_eq!(
        Immich::new(&empty.base, "good").check(),
        Err(Fault::OtherServer)
    );
    // (a port nothing listens on)
    let gone = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let gone = Immich::new(&format!("http://{gone}"), "good").check();
    assert!(matches!(gone, Err(Fault::Unreachable(_))), "{gone:?}");
}

#[test]
fn ac_imm_3_the_key_is_in_a_header_alone_and_never_follows_a_redirect() {
    let s = Fake::new(|_| (302, vec![]));
    let c = Immich::new(&s.base, "secret-key");
    assert!(c.check().is_err());
    assert_eq!(s.count(), 1, "the redirect was followed");
    let asked = s.asked.lock().unwrap().clone();
    assert!(
        asked
            .iter()
            .all(|a| a.key == "secret-key" && !a.at.contains("secret"))
    );
    assert_eq!(
        c.film(&[1; 16]),
        Err(Fault::Refused(302)),
        "it would take the key along"
    );
    // (the engine gets the film's bytes, never the key)
    let fine = Fake::new(|_| (206, b"the film".to_vec()));
    let film = Immich::new(&fine.base, "secret-key").film(&[1; 16]);
    let film = film.unwrap();
    let mut end = String::new();
    std::io::Read::read_to_string(&mut film.read_from(4), &mut end).unwrap();
    assert_eq!((film.size, &*end), (8, "film"));
    assert!(!format!("{film:?}").contains("secret"));
    assert!(!format!("{c:?}").contains("secret"));
}

/// The answers of 4.0.1 and of older servers (a length in words, the size only in the photo's data).
#[test]
fn ac_imm_5_items_of_new_and_older_servers_are_read() {
    let new = format!(
        r#"{{"id":"{ITEM}","type":"VIDEO","originalFileName":"clip.mp4","localDateTime":"2026-12-05T04:48:00.000Z",
        "updatedAt":"2026-12-24T20:29:20.090Z","isFavorite":true,"isTrashed":false,"checksum":"abc=","duration":4000,
        "width":640,"height":360,"exifInfo":{{"make":"Canon","model":"Canon R6","fileSizeInByte":429810,"lensModel":" "}}}}"#
    );
    let old = format!(
        r#"{{"id":"{USER}","type":"IMAGE","originalFileName":"a.jpg","localDateTime":"1969-12-31T23:59:59.000Z",
        "updatedAt":"2025-01-02T03:04:05.6+02:00","duration":"0:00:00.00000",
        "exifInfo":{{"exifImageWidth":4000,"exifImageHeight":3000,"orientation":"6","make":"Sony","model":"A7"}}}}"#
    );
    let audio =
        r#"{"id":"x","type":"AUDIO","originalFileName":"","localDateTime":"","updatedAt":""}"#;
    let page =
        format!(r#"{{"albums":{{}},"assets":{{"items":[{new},{old},{audio}],"nextPage":"2"}}}}"#);
    let s = Fake::new(move |_| ok(page.clone()));
    let c = Immich::new(&s.base, "k");
    let p = c.page(1, Some(1_766_000_000_123)).unwrap();
    assert_eq!((p.assets.len(), p.next), (2, Some(2)));
    let (film, photo) = (&p.assets[0], &p.assets[1]);
    assert_eq!(film.item, remote::unhex(ITEM).unwrap());
    assert_eq!(
        (film.width, film.height, film.duration_ms),
        (640, 360, Some(4000))
    );
    assert_eq!(
        (film.taken, film.changed),
        (1_796_446_080, 1_798_144_160_090)
    );
    assert_eq!(
        (film.camera.as_deref(), film.lens.as_deref()),
        (Some("Canon R6"), None)
    );
    assert!(film.video && film.favorite && film.size == 429_810);
    assert_eq!(
        (photo.width, photo.height, photo.duration_ms),
        (3000, 4000, None),
        "turned"
    );
    assert_eq!((photo.taken, photo.changed), (-1, 1_735_779_845_600));
    assert_eq!(photo.camera.as_deref(), Some("Sony A7"));
    let asked = s.asked.lock().unwrap()[0].clone();
    assert!(
        asked
            .body
            .contains(r#""updatedAfter":"2025-12-17T19:33:20.123Z""#),
        "{}",
        asked.body
    );
}

#[test]
fn ac_imm_9_the_heart_falls_back_for_older_servers() {
    let s = Fake::new(|a| {
        if a.method == "PATCH" {
            (404, vec![])
        } else {
            (204, vec![])
        }
    });
    Immich::new(&s.base, "k")
        .favorite(&[remote::unhex(ITEM).unwrap()], true)
        .unwrap();
    let asked = s.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 2);
    assert!(
        asked[1].method == "PUT" && asked[1].body.contains(ITEM) && asked[1].body.contains("true")
    );
    let no = Fake::new(|_| (403, vec![]));
    assert_eq!(
        Immich::new(&no.base, "k").favorite(&[[1; 16]], true),
        Err(Fault::NotAllowed)
    );
}

#[test]
fn ac_imm_7_a_picture_comes_whole_or_not_at_all() {
    let dir = std::env::temp_dir().join(format!("nyra-imm-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let s = Fake::new(|a| {
        if a.at.contains("preview") {
            ok(vec![9; 300_000])
        } else {
            (404, vec![])
        }
    });
    let c = Immich::new(&s.base, "k");
    let to = dir.join("p");
    c.fetch(&[1; 16], Size::Preview, &to, &|| false).unwrap();
    assert_eq!(std::fs::read(&to).unwrap(), vec![9; 300_000]);
    std::fs::remove_file(&to).unwrap();
    assert!(
        c.fetch(&[1; 16], Size::Preview, &to, &|| true).is_err(),
        "stopped"
    );
    assert_eq!(
        c.fetch(&[1; 16], Size::Original, &to, &|| false),
        Err(Fault::Gone)
    );
    let endless = Fake::new(|_| ok(vec![0; (LONGEST + 1) as usize]));
    let endless = Immich::new(&endless.base, "k").fetch(&[1; 16], Size::Thumb, &to, &|| false);
    assert!(endless.is_err(), "it never ends");
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        0,
        "a part was left"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dates_go_both_ways() {
    for ms in [0, 1_766_000_000_123, -1, 951_782_400_000, 4_102_444_799_999] {
        assert_eq!(instant(&stamp(ms)), Some(ms), "{}", stamp(ms));
    }
    for bad in [
        "",
        "2026",
        "2026-12-05",
        "not a date at all, no",
        "2026-12-05Txx:48:00Z",
    ] {
        assert_eq!(instant(bad), None, "{bad}");
    }
}

#[test]
fn ac_imm_8_a_photos_facts_are_read_for_the_info_panel() {
    let one = format!(
        r#"{{"id":"{ITEM}","type":"IMAGE","originalFileName":"a.jpg","localDateTime":"2026-12-05T04:48:30.000Z",
        "updatedAt":"2026-12-24T20:29:20.090Z","width":6000,"height":4000,"exifInfo":{{"make":"Canon","model":"R6",
        "fNumber":2.8,"focalLength":35,"iso":400,"exposureTime":"1/250","latitude":-33.9,"longitude":18.4,
        "fileSizeInByte":9000000}}}}"#
    );
    let s = Fake::new(move |_| ok(one.clone()));
    let f = Immich::new(&s.base, "k")
        .facts(&remote::unhex(ITEM).unwrap())
        .unwrap();
    assert_eq!((f.width, f.height, f.size), (6000, 4000, 9_000_000));
    assert_eq!(
        (f.f_number, f.focal_mm, f.iso, f.exposure),
        (Some(2.8), Some(35.0), Some(400), Some(0.004))
    );
    assert_eq!(
        (f.taken.as_deref(), f.gps),
        (Some("2026-12-05 04:48"), Some((-33.9, 18.4)))
    );
    assert_eq!(s.asked.lock().unwrap()[0].at, format!("/api/assets/{ITEM}"));
}

/// One server and user is one source (so one key in the keyring) whether its address says http or https.
#[test]
fn ac_imm_3_the_scheme_is_no_part_of_who_the_server_is() {
    let of = |base: &str, user: u8| source(base, &[user; 16]);
    assert_eq!(of("http://a.org", 1), of("https://a.org", 1));
    assert_ne!(of("https://a.org", 1), of("https://a.org", 2));
    assert_ne!(of("https://a.org", 1), of("https://b.org", 1));
}
