// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::Path;

use super::*;
use crate::db::{self, Facts, Row, open_reader};
use crate::ident;
use crate::kind::Kind;
use crate::people::embed::DIM;
use crate::people::store::{cluster_unassigned, list_people, record_asset_faces};
use crate::people::{Config, NewFace};

fn photo(root: i64, b: u8) -> Row {
    Row::Put {
        root,
        rel: format!("{b}.jpg").into(),
        mtime: 1_000_000,
        facts: Box::new(Facts {
            id: [b; 32],
            kind: Kind::Image,
            ext: "jpg".into(),
            size: 100,
            width: Some(800),
            height: Some(600),
            orientation: Some(1),
            duration_ms: None,
            taken_at: Some(1_700_000_000),
            taken_sub_ms: None,
            modified_at: 100,
            camera: None,
            lens: None,
            is_screenshot: false,
            is_selfie: false,
            title: None,
            artist: None,
            album: None,
            track_no: None,
            disc_no: None,
            year: None,
            genre: None,
            audio_codec: None,
        }),
        key: None,
    }
}

fn face(k: usize) -> NewFace {
    let mut e = [0.0f32; DIM];
    e[k] = 1.0;
    NewFace {
        x: 0.2,
        y: 0.2,
        w: 0.4,
        h: 0.4,
        px: 96,
        score: 0.95,
        embedding: e,
    }
}

/// Two people of three photos each.
fn rig(name: &str) -> (Writer, std::path::PathBuf, i64, i64) {
    let dir = std::env::temp_dir().join(format!("lucidra-pcmd-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
    let r = w.add_root(Path::new("/pics")).unwrap().unwrap();
    for b in 1u8..=6 {
        w.apply(&[photo(r.id, b)]).unwrap();
        record_asset_faces(
            &mut w,
            &ident::hex(&[b; 32]),
            "m",
            "c",
            &[face(usize::from(b > 3))],
        )
        .unwrap();
    }
    cluster_unassigned(&mut w, &Config::default()).unwrap();
    let p = list_people(&open_reader(&dir).unwrap(), false).unwrap();
    (w, dir, p[0].id.0, p[1].id.0)
}

/// AC-PEOPLE-6 and study item 4: a new name is just saved; a name another person has asks
/// "Same person?" first; Yes merges (with an undo), No names anyway.
#[test]
fn ac_people_6_a_duplicate_name_asks_and_yes_merges_with_undo() {
    let (mut w, dir, a, b) = rig("same");
    assert_eq!(
        run(
            &mut w,
            PeopleCmd::Rename {
                id: a,
                name: "Sara".into(),
                same: None
            }
        )
        .unwrap(),
        PeopleDone::Renamed { id: a }
    );
    let ask = run(
        &mut w,
        PeopleCmd::Rename {
            id: b,
            name: " sara ".into(),
            same: None,
        },
    )
    .unwrap();
    assert_eq!(
        ask,
        PeopleDone::SameName {
            id: b,
            name: "sara".into(),
            other: a
        }
    );
    // nothing was changed by asking
    assert_eq!(
        list_people(&open_reader(&dir).unwrap(), false)
            .unwrap()
            .len(),
        2
    );
    let yes = run(
        &mut w,
        PeopleCmd::Rename {
            id: b,
            name: "sara".into(),
            same: Some(true),
        },
    )
    .unwrap();
    let PeopleDone::Merged { keep, undo, .. } = yes else {
        panic!("{yes:?}")
    };
    assert_eq!(keep, a);
    let list = list_people(&open_reader(&dir).unwrap(), false).unwrap();
    assert_eq!((list.len(), list[0].photo_count), (1, 6));
    assert_eq!(
        run(&mut w, PeopleCmd::UndoMerge(undo)).unwrap(),
        PeopleDone::Undone
    );
    assert_eq!(
        list_people(&open_reader(&dir).unwrap(), false)
            .unwrap()
            .len(),
        2
    );
    // No: the same name twice is allowed
    let no = run(
        &mut w,
        PeopleCmd::Rename {
            id: b,
            name: "Sara".into(),
            same: Some(false),
        },
    )
    .unwrap();
    assert_eq!(no, PeopleDone::Renamed { id: b });
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-PEOPLE-7/8/9: hide, merge, not this person and the cover answer with what the page undoes.
#[test]
fn ac_people_7_8_9_commands_answer_with_their_undo() {
    let (mut w, dir, a, b) = rig("cmds");
    assert_eq!(
        run(
            &mut w,
            PeopleCmd::Hide {
                id: b,
                hidden: true
            }
        )
        .unwrap(),
        PeopleDone::Hidden {
            id: b,
            hidden: true
        }
    );
    assert_eq!(
        list_people(&open_reader(&dir).unwrap(), false)
            .unwrap()
            .len(),
        1
    );
    run(
        &mut w,
        PeopleCmd::Hide {
            id: b,
            hidden: false,
        },
    )
    .unwrap();
    let asset = ident::hex(&[1; 32]);
    let rej = run(
        &mut w,
        PeopleCmd::NotThisPerson {
            person: a,
            assets: vec![asset.clone()],
        },
    )
    .unwrap();
    let PeopleDone::Rejected { undo, .. } = rej else {
        panic!("{rej:?}")
    };
    // (two photos left: an unnamed person under three faces leaves the grid)
    assert_eq!(
        list_people(&open_reader(&dir).unwrap(), false)
            .unwrap()
            .len(),
        1
    );
    run(&mut w, PeopleCmd::UndoReject(undo)).unwrap();
    assert_eq!(
        run(&mut w, PeopleCmd::UseAsPhoto { person: a, asset }).unwrap(),
        PeopleDone::Cover { person: a }
    );
    assert!(matches!(
        run(&mut w, PeopleCmd::Merge { keep: a, other: b }).unwrap(),
        PeopleDone::Merged { .. }
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-SEL-5: "Not this person" on several selected photos is one batch with one Undo.
#[test]
fn ac_sel_5_not_this_person_takes_a_batch_and_one_undo_returns_it() {
    let (mut w, dir, a, _) = rig("batch");
    let photos = |dir: &Path| {
        list_people(&open_reader(dir).unwrap(), false)
            .unwrap()
            .iter()
            .find(|p| p.id.0 == a)
            .map_or(0, |p| p.photo_count)
    };
    let assets = vec![ident::hex(&[1; 32]), ident::hex(&[2; 32])];
    let done = run(&mut w, PeopleCmd::NotThisPerson { person: a, assets }).unwrap();
    let PeopleDone::Rejected { undo, .. } = done else {
        panic!("{done:?}")
    };
    assert_eq!(undo.len(), 2);
    assert!(photos(&dir) < 3);
    run(&mut w, PeopleCmd::UndoReject(undo)).unwrap();
    assert_eq!(photos(&dir), 3);
    let _ = std::fs::remove_dir_all(&dir);
}
