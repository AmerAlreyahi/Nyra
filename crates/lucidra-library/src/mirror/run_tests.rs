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
