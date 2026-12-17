// SPDX-License-Identifier: GPL-3.0-or-later
use lucidra_library::Sizes;
use lucidra_library::catalog::Dir;
use lucidra_library::db::Root;

use super::*;
use crate::storage::probe::DriveProbe;

fn catalog() -> Catalog {
    let root = |id, p: &str| Root {
        id,
        path: PathBuf::from(p),
        added_at: 0,
        last_scan_at: None,
    };
    let dir = |root, total| Dir {
        root,
        parent: None,
        name: Default::default(),
        children: vec![],
        items: vec![],
        total,
        bytes: 0,
    };
    Catalog {
        roots: vec![
            root(1, "C:/Pictures"),
            root(2, "C:/Videos"),
            root(3, "D:/Photos archive"),
        ],
        root_dirs: vec![0, 1, 2],
        dirs: vec![dir(0, 10), dir(1, 5), dir(2, 2140)],
        sizes: Sizes {
            by_kind: [224, 124, 48],
            by_root: vec![300, 88, 8],
        },
        ..Catalog::default()
    }
}

fn probe() -> Probe {
    Probe {
        drives: vec![
            DriveProbe {
                key: "C:".into(),
                label: Label::Letter("C:".into()),
                space: Some(Space {
                    free: 230,
                    total: 1000,
                }),
                roots: vec![0, 1],
            },
            DriveProbe {
                key: "D:".into(),
                label: Label::Letter("D:".into()),
                space: Some(Space {
                    free: 1400,
                    total: 2000,
                }),
                roots: vec![2],
            },
        ],
        db: Some(210),
    }
}

fn local(places: Vec<Place>) -> Local {
    match places.into_iter().next().unwrap().detail {
        PlaceDetail::Local(l) => l,
    }
}

/// AC-ACT-6c/e/h: one place, this PC; a row per volume with the folder names on it and their
/// bytes; the free space and database size only once the probe is fresh.
#[test]
fn ac_act_6c_places_group_roots_by_drive_and_hide_stale_figures() {
    let cat = catalog();
    let mut st = Storage {
        probe: Some(probe()),
        ..Storage::default()
    };
    let l = local(places(&cat, &HashMap::new(), &st, Some(860)));
    assert_eq!(l.library(), 396);
    assert_eq!(l.drives.len(), 2);
    assert_eq!(l.drives[0].names, vec!["Pictures", "Videos"]);
    assert_eq!(l.drives[0].bytes, 388);
    assert_eq!(
        (l.drives[0].space, l.own.db),
        (None, None),
        "not fresh: shown as a dash"
    );
    assert_eq!(l.own.cache, Some(860));
    st.fresh = true;
    let l = local(places(&cat, &HashMap::new(), &st, None));
    assert_eq!(
        l.drives[0].space,
        Some(Space {
            free: 230,
            total: 1000
        })
    );
    assert_eq!(l.own.db, Some(210));
    assert_eq!(l.capacity, Some(3000));
}

/// AC-ACT-6f: a drive whose roots are all offline says so, with its photo count, and no free
/// space; its bytes still count in the library.
#[test]
fn ac_act_6f_offline_drive_keeps_its_bytes_and_loses_its_free_space() {
    let cat = catalog();
    let st = Storage {
        probe: Some(probe()),
        fresh: true,
        ..Storage::default()
    };
    let states = HashMap::from([(3, RootState::Offline)]);
    let l = local(places(&cat, &states, &st, None));
    assert_eq!(l.drives[1].offline, Some(2140));
    assert_eq!(l.drives[1].space, None);
    assert_eq!(l.drives[1].bytes, 8);
    assert_eq!(l.library(), 396);
    assert_eq!(l.drives[0].offline, None);
}

/// AC-ACT-6a: the row's bar is the library over the capacity (empty until the probe answers).
#[test]
fn ac_act_6a_row_bar_is_library_over_capacity() {
    let mut st = Storage::default();
    assert_eq!(st.share(412), 0.0);
    st.probe = Some(probe());
    assert!((st.share(300) - 0.1).abs() < 1e-6);
    assert_eq!(st.share(9999), 1.0);
}
