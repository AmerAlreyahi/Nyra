// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::fake::Fake;

const ID: &str = "7a7140ff-fb70-4063-acd2-ed76fbf60109";

fn file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("nyra-send-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let at = dir.join(name);
    std::fs::write(&at, bytes).unwrap();
    at
}

#[test]
fn ac_sync_1_a_checksum_as_the_server_has_it() {
    let at = file("abc", b"abc");
    let s = sum(&at, &|| false).unwrap();
    assert_eq!(hex(&s), "a9993e364706816aba3e25717850c26c9cd0d89d");
    assert_eq!(of_base64("qZk+NkcGgWq6PiVxeFDCbJzQ2J0="), Some(s));
    for no in ["", "qZk+", "qZk+NkcGgWq6PiVxeFDCbJzQ2J*="] {
        assert_eq!(of_base64(no), None, "{no}");
    }
    let stopped = sum(&at, &|| true).unwrap_err();
    assert_eq!(stopped.kind(), io::ErrorKind::Interrupted);
}

#[test]
fn ac_sync_1_a_file_goes_up_whole_with_its_own_name() {
    let s = Fake::new(|_| (201, format!(r#"{{"id":"{ID}","status":"created"}}"#).into()));
    let c = Immich::new(&s.base, "k");
    let name = if cfg!(windows) {
        "صورة 1.jpg"
    } else {
        "صورة \"1\"\r\nx: y.jpg"
    };
    let at = file(name, b"the picture");
    let sent = Sent {
        path: &at,
        sum: [7; 20],
        made: 0,
        changed: 86_400_000,
        favorite: true,
    };
    let item = c.put(&sent, &|| false).unwrap();
    assert_eq!(Some(item), remote::unhex(ID));
    let asked = s.asked.lock().unwrap()[0].clone();
    assert_eq!((&*asked.at, &*asked.key), ("/api/assets", "k"));
    for part in [
        "name=\"fileCreatedAt\"\r\n\r\n1970-01-01T00:00:00.000Z\r\n",
        "name=\"fileModifiedAt\"\r\n\r\n1970-01-02T00:00:00.000Z\r\n",
        "name=\"isFavorite\"\r\n\r\ntrue\r\n",
        "\r\n\r\nthe picture\r\n--nyra",
        "صورة",
    ] {
        assert!(asked.body.contains(part), "{part}: {}", asked.body);
    }
    assert!(!asked.body.contains("\r\nx: y"), "a header from a name");
    // stopped on its way: no answer is taken for one
    let n = s.count();
    assert!(c.put(&sent, &|| true).is_err());
    assert_eq!(s.count(), n);
}

#[test]
fn ac_sync_1_what_the_server_has_already() {
    let s = Fake::new(|_| {
        let a = format!(
            r#"{{"results":[{{"id":"2","action":"reject","reason":"unsupported-format"}},
            {{"id":"1","action":"reject","reason":"duplicate","assetId":"{ID}","isTrashed":true}},
            {{"id":"0","action":"accept"}},{{"id":"9","action":"accept"}}]}}"#
        );
        (200, a.into())
    });
    let all = Immich::new(&s.base, "k").has(&[[1; 20], [2; 20], [3; 20]]);
    let item = remote::unhex(ID).unwrap();
    let yes = There::Yes {
        item,
        trashed: true,
    };
    assert_eq!(all, Ok(vec![There::No, yes, There::Unwanted]));
}

#[test]
fn ac_sync_5_a_delete_there_is_the_trash_never_for_good() {
    let s = Fake::new(|_| (204, vec![]));
    Immich::new(&s.base, "k").trash(&[[1; 16]]).unwrap();
    let asked = s.asked.lock().unwrap()[0].clone();
    assert_eq!((&*asked.method, &*asked.at), ("DELETE", "/api/assets"));
    assert!(asked.body.contains(r#""force":false"#));
}
