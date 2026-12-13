// SPDX-License-Identifier: GPL-3.0-or-later
//! Review B7: a duplicate key or table must not reset every setting.

use crate::settings::{Found, load};

fn loaded(tag: &str, text: &str) -> (crate::settings::Settings, Found) {
    let dir = std::env::temp_dir().join(format!("lucidra-recover-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.toml");
    std::fs::write(&path, text).unwrap();
    let out = load(&path);
    let _ = std::fs::remove_dir_all(dir);
    out
}

/// B7: a key written twice in `[appearance]` keeps its last value and every other setting; the
/// file still reports as corrupt, so the first save keeps the `.corrupt` copy.
#[test]
fn b7_a_duplicate_key_keeps_the_rest_and_the_last_value() {
    let (s, found) = loaded(
        "dupkey",
        "[player]\nvolume = 33\n[appearance]\nlanguage = \"ar\"\nlanguage = \"en\"\nreduce_motion = true\n",
    );
    assert_eq!(s.player.volume, 33, "other tables survive");
    assert!(s.appearance.reduce_motion, "other keys survive");
    assert_eq!(s.appearance.language, "en", "the last one wins");
    assert!(
        matches!(found, Found::Corrupt(_)),
        "{found:?}: the copy is kept"
    );
}

/// B7: two `[appearance]` tables merge; a key in both takes the later one.
#[test]
fn b7_a_repeated_table_merges() {
    let (s, found) = loaded(
        "duptable",
        "[appearance]\nlanguage = \"ar\"\n[player]\nvolume = 41\n[appearance]\nreduce_motion = true\n",
    );
    assert_eq!(s.player.volume, 41);
    assert_eq!(s.appearance.language, "ar");
    assert!(s.appearance.reduce_motion);
    assert!(matches!(found, Found::Corrupt(_)));
}

/// B7: a file that is broken some other way still gives the defaults.
#[test]
fn b7_other_corruption_still_gives_the_defaults() {
    let (s, found) = loaded("junk", "[appearance\nmode = = 3\n");
    assert_eq!(s, crate::settings::Settings::default());
    assert!(matches!(found, Found::Corrupt(_)));
}
