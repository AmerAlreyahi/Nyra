// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// AC-SET2-6: a track matches by 639-1, 639-2/T or 639-2/B.
#[test]
fn ac_set2_6_track_matches_every_code_form() {
    for t in ["de", "deu", "ger", "DE", "de-AT"] {
        assert!(matches("deu", t), "{t}");
        assert!(matches("de", t), "{t}");
        assert!(matches("ger", t), "{t}");
    }
    assert!(matches("por", "pt-BR"));
    assert!(!matches("deu", "fra"));
    assert!(!matches("", ""));
    // a code the table lacks matches only itself
    assert!(matches("xyz", "XYZ"));
    assert!(!matches("xyz", "deu"));
    assert_eq!(to_639_2t("ger"), Some("deu"));
    assert_eq!(to_639_2t("ms"), Some("msa"));
    assert_eq!(to_639_2t("xyz"), None);
}
