// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// Review finding 5: a patch made from an older catalog must not replace a newer one (a scan's
/// catalog that landed while the patch was made off-thread).
#[test]
fn ac_tr_1_a_stale_patch_is_dropped() {
    let mut l = Library::default();
    l.show(Catalog::default());
    let stale = l.generation;
    // a newer catalog arrives (the scan), then the patch made from the old one lands
    let newer = Catalog {
        roots: vec![lucidra_library::db::Root {
            id: 7,
            path: "/p".into(),
            added_at: 0,
            last_scan_at: Some(0),
        }],
        ..Catalog::default()
    };
    l.show(newer);
    let _ = l.update(
        Msg::Patched(stale, Some(Arc::new(Catalog::default()))),
        &mut Default::default(),
    );
    assert_eq!(
        l.catalog.as_ref().unwrap().roots.len(),
        1,
        "the newer catalog stays"
    );
    // a patch made from the current one is shown
    let now = l.generation;
    let _ = l.update(
        Msg::Patched(now, Some(Arc::new(Catalog::default()))),
        &mut Default::default(),
    );
    assert!(l.catalog.as_ref().unwrap().roots.is_empty());
}
