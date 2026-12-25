// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn ac_sync_2_a_servers_word_becomes_a_name_any_system_takes() {
    for (word, name) in [
        ("a.jpg", "a.jpg"),
        ("صورة 1.jpg", "صورة 1.jpg"),
        ("a:b?.jpg", "a_b_.jpg"),
        ("../../etc/passwd", "_._.._etc_passwd"),
        ("nul.jpg", "_nul.jpg"),
        ("com1.tar.gz", "_com1.tar.gz"),
        ("com10.jpg", "com10.jpg"),
        ("ends. ", "ends"),
        (".hidden", "_hidden"),
        ("", "item"),
        ("...", "item"),
    ] {
        assert_eq!(plain(word), name, "{word:?}");
    }
    assert!(plain(&"é".repeat(300)).len() <= 200);
}

/// AC-SYNC-7: what the hands may write together is never more than there is.
#[test]
fn ac_sync_7_room_is_spoken_for_once() {
    let all = Mutex::new(0);
    let a = Held::of(&all, 100, 60).unwrap();
    assert!(Held::of(&all, 100, 60).is_none());
    // (of a size not known: a share of what is left)
    let b = Held::of(&all, 100, 0).unwrap();
    assert_eq!((a.1, b.1), (60, 10));
    drop((a, b));
    assert_eq!(*all.lock().unwrap(), 0);
    assert!(Held::of(&all, 0, 0).is_none() && Held::of(&all, 0, 1).is_none());
}
