// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::cast::fake::get;

const HOME: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

fn folder(name: &str) -> PathBuf {
    let at = std::env::temp_dir().join(format!("nyra-cast-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&at).unwrap();
    at
}

/// AC-CAST-4: the film is handed out whole and in parts, as the TV's player asks.
#[test]
fn ac_cast_4_a_film_is_given_in_parts() {
    let at = folder("parts");
    let film: Vec<u8> = (0..700_000u32).map(|n| (n % 251) as u8).collect();
    std::fs::write(at.join("My film.mkv"), &film).unwrap();
    let door = Door::open(HOME, HOME).unwrap();
    assert!(!door.reached());
    let url = door.put(
        Item::File(at.join("My film.mkv"), "video/x-matroska"),
        "film.mkv",
    );
    assert!(!url.contains("My"), "its name stays here: {url}");
    let (status, kind, bytes) = get(&url, None).unwrap();
    assert_eq!((status, kind.as_str()), (200, "video/x-matroska"));
    assert!(bytes == film);
    assert!(door.reached());
    for (range, want) in [
        ("bytes=0-", 0..700_000),
        ("bytes=10-19", 10..20),
        ("bytes=699990-800000", 699_990..700_000),
        ("bytes=-5", 699_995..700_000),
    ] {
        let (status, _, bytes) = get(&url, Some(range)).unwrap();
        assert_eq!(status, 206, "{range}");
        assert!(bytes == film[want], "{range}");
    }
    assert_eq!(get(&url, Some("bytes=700000-")).unwrap().0, 416);
    assert_eq!(get(&url, Some("bytes=5-2")).unwrap().0, 200);
    std::fs::remove_dir_all(at).unwrap();
}

/// AC-CAST-4: nothing else of the computer is given, to nobody else, and nothing once casting is over.
#[test]
fn ac_cast_4_nothing_else_is_given() {
    let door = Door::open(HOME, HOME).unwrap();
    let url = door.put(Item::Bytes(b"WEBVTT"[..].into(), "text/vtt"), "text.vtt");
    assert_eq!(get(&url, None).unwrap().2, b"WEBVTT");
    let (base, _) = url.rsplit_once('/').unwrap().0.rsplit_once('/').unwrap();
    for at in [
        "",
        "/text.vtt",
        "/etc/passwd",
        "/../../etc/passwd",
        "//etc/passwd",
    ] {
        assert_eq!(get(&format!("{base}/{at}"), None).unwrap().0, 404, "{at}");
    }
    // (it can only be read)
    let host = url.split('/').nth(2).unwrap().to_string();
    let mut line = TcpStream::connect(&host).unwrap();
    let path = url.split_once(&host).unwrap().1;
    write!(line, "DELETE {path} HTTP/1.1\r\n\r\n").unwrap();
    let mut said = String::new();
    line.read_to_string(&mut said).unwrap();
    assert!(said.starts_with("HTTP/1.1 405"), "{said}");
    door.clear();
    assert_eq!(get(&url, None).unwrap().0, 404);
    drop(door);
    assert!(TcpStream::connect(&host).is_err() || get(&url, None).is_none());
    // (another TV's door lets this one not in)
    let other = Door::open(HOME, "192.168.1.9".parse().unwrap()).unwrap();
    let url = other.put(Item::Bytes(b"x"[..].into(), "text/vtt"), "a.vtt");
    assert!(get(&url, None).is_none());
}

/// AC-CAST-6: a film that is still being made is listed whole, its pieces are waited for, and the old ones go.
#[test]
fn ac_cast_6_pieces_are_waited_for() {
    let at = folder("pieces");
    let made = Arc::new(Made::new(at.clone(), 4.0, 1000.5));
    let door = Door::open(HOME, HOME).unwrap();
    let url = door.put(Item::Made(made.clone()), "film.m3u8");
    let (_, kind, list) = get(&url, None).unwrap();
    let list = String::from_utf8(list).unwrap();
    assert_eq!(kind, HLS);
    assert_eq!(list.matches("#EXTINF:4.0000,").count(), 250);
    assert!(
        list.ends_with("#EXTINF:0.5000,\ns250.ts\n#EXT-X-ENDLIST\n"),
        "{list}"
    );
    let base = url.rsplit_once('/').unwrap().0.to_string();
    let first = format!("{base}/s0.ts");
    let waits = std::thread::spawn(move || get(&first, None).unwrap());
    std::thread::sleep(Duration::from_millis(150));
    assert!(!waits.is_finished());
    std::fs::write(at.join("s0.ts"), "one").unwrap();
    assert_eq!(waits.join().unwrap(), (200, TS.to_string(), b"one".into()));
    for n in 1..100 {
        std::fs::write(at.join(format!("s{n}.ts")), "x").unwrap();
    }
    assert_eq!(get(&format!("{base}/s90.ts"), None).unwrap().0, 200);
    assert_eq!(std::fs::read_to_string(at.join(WANTED)).unwrap(), "90");
    assert!(!at.join("s14.ts").exists() && at.join("s15.ts").exists());
    assert_eq!(made.until(), 400.0);
    assert_eq!(get(&format!("{base}/s251.ts"), None).unwrap().0, 404);
    assert_eq!(get(&format!("{base}/../s16.ts"), None).unwrap().0, 404);
    // (the maker is done: what isn't there won't come)
    made.end();
    assert_eq!(get(&format!("{base}/s200.ts"), None).unwrap().0, 404);
    std::fs::remove_dir_all(at).unwrap();
}
