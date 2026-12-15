// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// AC-SA2-7: ↑ / ↓ start at an end, stop at the ends, and walk chips, recents, then actions.
#[test]
fn ac_sa2_7_the_arrows_walk_chips_recents_and_actions_and_stop_at_the_ends() {
    let recents = 2;
    assert_eq!(len(recents), 12);
    assert_eq!(
        step(None, 1, recents),
        0,
        "down from nothing: the first chip"
    );
    assert_eq!(
        step(None, -1, recents),
        11,
        "up from nothing: the last action"
    );
    assert_eq!(step(Some(11), 1, recents), 11);
    assert_eq!(step(Some(0), -1, recents), 0);
    assert_eq!(pick_at(5, recents), Some(Pick::Chip(5)));
    assert_eq!(pick_at(6, recents), Some(Pick::Recent(0)));
    assert_eq!(pick_at(7, recents), Some(Pick::Recent(1)));
    assert_eq!(pick_at(8, recents), Some(Pick::Do(Act::ShuffleAll)));
    assert_eq!(pick_at(11, recents), Some(Pick::Do(Act::OpenSettings)));
    assert_eq!(pick_at(12, recents), None);
    for at in 0..len(recents) {
        assert_eq!(place_of(pick_at(at, recents).unwrap(), recents), at);
    }
    // (no recent searches: the actions follow the chips)
    assert_eq!(pick_at(6, 0), Some(Pick::Do(Act::ShuffleAll)));
}

/// AC-SA2-3: each chip types its filter; "This year" the current year.
#[test]
fn ac_sa2_3_the_chips_type_their_filters() {
    let typed: Vec<String> = CHIPS.iter().map(|c| c.filter.text(2026)).collect();
    assert_eq!(
        typed,
        [
            "type:photo",
            "type:video",
            "type:music",
            "is:favorite",
            "year:2026",
            "is:screenshot"
        ]
    );
    // (every one is the parser's own token, not text)
    for t in &typed {
        let q = lucidra_library::search::parse::parse(t);
        assert!(
            matches!(q.expr, Some(lucidra_library::search::ast::Expr::Filter(_))),
            "{t} is not a filter"
        );
    }
}

/// AC-SA2-9: only the actions the shared sheet has keys for show them (Settings: Ctrl ,).
#[test]
fn ac_sa2_9_shortcuts_come_from_the_sheet() {
    let s = crate::i18n::s();
    let shown: Vec<Option<String>> = ACTS
        .iter()
        .map(|(_, _, _, keys)| keys.and_then(|k| keys_of(k, false, s)))
        .collect();
    assert_eq!(shown, [None, None, None, Some("Ctrl ,".to_string())]);
}
