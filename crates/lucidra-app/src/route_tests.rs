// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// AC-POLISH-8: a page not built yet says what it will hold, in English and Arabic, never
/// "app shell" or "later step" talk; every such page has its own heading.
#[test]
fn ac_polish_8_pages_not_built_yet_say_what_comes() {
    use crate::i18n::LANGUAGES;
    let placeholders = [
        Route::Albums,
        Route::Favorites,
        Route::SmartAlbums,
        Route::Ultrawide,
        Route::FourK,
        Route::NewSmartAlbum,
        Route::Videos,
        Route::Duplicates,
        Route::Wallpapers,
        Route::Storage,
        Route::Trash,
    ];
    for lang in &LANGUAGES {
        let s = lang.strings;
        let copy = |soon: Soon| match soon {
            Soon::Albums => (s.soon_albums, s.soon_albums_d),
            Soon::Favorites => (s.soon_favorites, s.soon_favorites_d),
            Soon::Smart => (s.soon_smart, s.soon_smart_d),
            Soon::Videos => (s.soon_videos, s.soon_videos_d),
            Soon::Duplicates => (s.soon_duplicates, s.soon_duplicates_d),
            Soon::Wallpapers => (s.soon_wallpapers, s.soon_wallpapers_d),
            Soon::Storage => (s.soon_storage, s.soon_storage_d),
            Soon::Trash => (s.soon_trash, s.soon_trash_d),
        };
        let mut heads = Vec::new();
        for r in placeholders {
            let (head, body) = copy(r.soon());
            assert!(!head.is_empty() && !body.is_empty(), "{}: {r:?}", lang.code);
            for word in ["shell", "later step", "Arrives", "هيكل", "خطوة لاحقة"] {
                assert!(
                    !head.contains(word) && !body.contains(word),
                    "{head} / {body}"
                );
            }
            heads.push(head);
        }
        heads.sort();
        heads.dedup();
        assert_eq!(
            heads.len(),
            8,
            "{}: one heading per kind of page",
            lang.code
        );
    }
}

#[test]
fn ids_are_unique_and_round_trip() {
    for (i, r) in Route::ALL.iter().enumerate() {
        assert_eq!(Route::of(r.id()), Some(*r));
        assert!(Route::ALL[..i].iter().all(|o| o.id() != r.id()));
        assert!(Route::ALL[..i].iter().all(|o| o.focus_id() != r.focus_id()));
    }
    assert_eq!(
        Route::of("settings"),
        None,
        "Settings is a dialog, not a page"
    );
    assert_eq!(Route::of(""), None);
}

#[test]
fn back_and_forward_restore_the_previous_routes() {
    let mut h = History::new(Route::Timeline);
    assert!(!h.can_back() && !h.can_forward());
    assert!(h.go(Route::Music));
    assert!(h.go(Route::Videos));
    assert!(!h.go(Route::Videos), "same page: no step");
    assert!(h.back());
    assert_eq!(h.now(), Route::Music);
    assert!(h.back());
    assert_eq!(h.now(), Route::Timeline);
    assert!(!h.back());
    assert!(h.forward());
    assert_eq!(h.now(), Route::Music);
    // a new place drops what was ahead
    assert!(h.go(Route::Trash));
    assert!(!h.can_forward());
    assert!(h.back());
    assert_eq!(h.now(), Route::Music);
}

#[test]
fn the_stack_is_bounded() {
    let mut h = History::new(Route::Timeline);
    for i in 0..(History::DEPTH * 3) {
        h.go(Route::ALL[i % 2 + 1]);
    }
    let mut steps = 0;
    while h.back() {
        steps += 1;
    }
    assert_eq!(steps, History::DEPTH);
}
