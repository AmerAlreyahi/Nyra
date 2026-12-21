// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests for the People core engine keyed on permanent item IDs (`#72` / ADR 0024).
mod common;

use common::*;
use lucidra_library::db;
use lucidra_library::people::{
    self, AssignedF16, Config, DIM, Embedding, FaceId, NewFace, PersonId, PersonRef, Unassigned,
};
use lucidra_library::search;

fn basis(k: usize) -> Embedding {
    let mut v = [0.0f32; DIM];
    v[k % DIM] = 1.0;
    v
}

#[test]
fn ac_people_id_faces_survive_edit_rename_move_and_cascade_on_purge() {
    let mut rig = Rig::new("people-id");
    let (root_id, dir) = rig.root("pics");
    write(&dir.join("a.jpg"), &jpeg(32, 24, 1), 10);
    write(&dir.join("b.jpg"), &jpeg(32, 24, 2), 10);
    write(&dir.join("c.jpg"), &jpeg(32, 24, 3), 10);
    std::fs::copy(dir.join("a.jpg"), dir.join("a_copy.jpg")).unwrap();
    stamp(&dir.join("a_copy.jpg"), 10);
    rig.scan(root_id, &dir);

    let id_a = rig.item(root_id, "a.jpg").unwrap();
    let id_b = rig.item(root_id, "b.jpg").unwrap();
    let id_c = rig.item(root_id, "c.jpg").unwrap();
    assert_eq!(rig.item(root_id, "a_copy.jpg").unwrap(), id_a);

    let face = NewFace {
        x: 0.1,
        y: 0.1,
        w: 0.25,
        h: 0.25,
        px: 96,
        score: 0.96,
        embedding: basis(0),
    };
    for id in [&id_a, &id_b, &id_c] {
        people::store::record_asset_faces(
            &mut rig.w,
            id,
            "yunet-320.1/sface-2021dec.1",
            id,
            std::slice::from_ref(&face),
        )
        .unwrap();
    }
    let rep = people::store::cluster_unassigned(&mut rig.w, &Config::default()).unwrap();
    assert_eq!(rep.created_people, 1);

    let pid = people::store::list_people(rig.w.conn(), false).unwrap()[0].id;
    people::store::rename_person(&mut rig.w, pid, Some("Nadia")).unwrap();

    // 1. Edit `a_copy.jpg` -> forks into a new permanent item; ADR 0024 fork list says `faces`
    // are NOT copied to the fork, while original `a.jpg` keeps its face & person.
    write(&dir.join("a_copy.jpg"), &jpeg(32, 24, 99), 20);
    rig.scan(root_id, &dir);
    let id_fork = rig.item(root_id, "a_copy.jpg").unwrap();
    assert_ne!(id_fork, id_a);
    let fork_faces: i64 = rig.sql(&format!(
        "SELECT count(*) FROM faces WHERE asset_id = '{id_fork}'"
    ));
    assert_eq!(fork_faces, 0, "ADR 0024: faces are not copied on fork");
    assert_eq!(rig.item(root_id, "a.jpg").unwrap(), id_a);

    // 2. Rename `b.jpg` -> `b_renamed.jpg` and edit `a.jpg` (only path left for id_a) ->
    //    permanent item ids keep all 3 faces and Nadia's photos!
    std::fs::rename(dir.join("b.jpg"), dir.join("b_renamed.jpg")).unwrap();
    write(&dir.join("a.jpg"), &jpeg(32, 24, 77), 30);
    rig.scan(root_id, &dir);
    assert_eq!(rig.item(root_id, "a.jpg").unwrap(), id_a);
    assert_eq!(rig.item(root_id, "b_renamed.jpg").unwrap(), id_b);

    let reader = db::open_reader(&rig.data).unwrap();
    let nadia_photos = people::store::person_photos(&reader, pid).unwrap();
    assert_eq!(nadia_photos.item_ids.len(), 3);
    let found = search::run::ids(&reader, &search::parse::parse("person:Nadia"), None).unwrap();
    assert_eq!(found.len(), 3);

    // 3. Delete `c.jpg` and purge missing -> `ON DELETE CASCADE` deletes `c.jpg`'s face row.
    std::fs::remove_file(dir.join("c.jpg")).unwrap();
    rig.scan(root_id, &dir);
    assert_eq!(
        people::store::person_photos(&reader, pid)
            .unwrap()
            .item_ids
            .len(),
        2
    );
    assert_eq!(rig.w.forget_missing().unwrap(), 1);
    assert_eq!(people::store::face_counts(&reader).unwrap().faces, 2);
}

#[test]
fn ac_people_budget_100k_faces_query_smoke() {
    // 100,000 stored f16 faces in RAM (~27 MB), queried by 5 new faces (brute-force f16 -> f32).
    let target = people::embed::encode_f16_le(&basis(7));
    let target_words = people::embed::decode_f16_words(&target).unwrap();
    let other = people::embed::encode_f16_le(&basis(8));
    let other_words = people::embed::decode_f16_words(&other).unwrap();

    let mut assigned = Vec::with_capacity(100_000);
    for i in 0..100_000i64 {
        let emb = if i == 99_999 {
            target_words
        } else {
            other_words
        };
        assigned.push(AssignedF16 {
            id: FaceId(i + 1),
            person_id: PersonId((i % 500) + 1),
            embedding: emb,
        });
    }

    let unassigned = vec![
        Unassigned {
            id: FaceId(200_001),
            px: 96,
            score: 0.95,
            embedding: basis(7),
        },
        Unassigned {
            id: FaceId(200_002),
            px: 96,
            score: 0.95,
            embedding: basis(99),
        },
    ];

    let out = people::assign_f16(&assigned, &unassigned, &[], &Config::default());
    assert_eq!(
        out,
        vec![(
            FaceId(200_001),
            PersonRef::Existing(PersonId((99_999 % 500) + 1))
        )]
    );
}
