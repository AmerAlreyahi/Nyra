// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::Path;

use rusqlite::params;

use super::*;
use crate::db::{self, Facts, Row, open_reader};
use crate::ident;
use crate::kind::Kind;
use crate::search;

fn temp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-people-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn put_photo(root: i64, rel: &str, id_byte: u8, taken_at: Option<i64>) -> Row {
    Row::Put {
        root,
        rel: rel.into(),
        mtime: 1_000_000,
        facts: Box::new(Facts {
            id: [id_byte; 32],
            kind: Kind::Image,
            ext: "jpg".into(),
            size: 100,
            width: Some(800),
            height: Some(600),
            orientation: Some(1),
            duration_ms: None,
            taken_at,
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

fn basis(k: usize) -> Embedding {
    let mut v = [0.0f32; super::super::embed::DIM];
    v[k % super::super::embed::DIM] = 1.0;
    v
}

fn face(px: i32, score: f32, emb: Embedding) -> NewFace {
    NewFace {
        x: 0.1,
        y: 0.1,
        w: 0.2,
        h: 0.2,
        px,
        score,
        embedding: emb,
    }
}

#[test]
fn ac_people_2_a_small_faces_below_24px_dropped() {
    let dir = temp("small-drop");
    let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
    let r = w.add_root(Path::new("/pics")).unwrap().unwrap();
    w.apply(&[put_photo(r.id, "a.jpg", 1, Some(1_700_000_000))])
        .unwrap();
    let aid = ident::hex(&[1; 32]);
    let inserted = record_asset_faces(
        &mut w,
        &aid,
        "yunet-320.1/sface-2021dec.1",
        &aid,
        &[
            face(23, 0.99, basis(0)),
            face(24, 0.90, basis(1)),
            face(40, 0.95, basis(2)),
        ],
    )
    .unwrap();
    assert_eq!(inserted.len(), 2, "23 px face must never be stored");
    let min_px: i32 = w
        .conn()
        .query_row("SELECT min(px) FROM faces", [], |r| r.get(0))
        .unwrap();
    assert!(min_px >= MIN_FACE_PX);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_people_3_c_compare_and_set_apply_user_action_wins() {
    let dir = temp("cas");
    let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
    let r = w.add_root(Path::new("/pics")).unwrap().unwrap();
    w.apply(&[
        put_photo(r.id, "1.jpg", 1, None),
        put_photo(r.id, "2.jpg", 2, None),
        put_photo(r.id, "3.jpg", 3, None),
    ])
    .unwrap();

    // Seed person P with photo 1
    let f1 = record_asset_faces(
        &mut w,
        &ident::hex(&[1; 32]),
        "m",
        "c",
        &[face(96, 0.95, basis(0))],
    )
    .unwrap()[0];
    w.conn()
        .execute(
            "INSERT INTO people(id, name, hidden, created_at, updated_at) VALUES(1, NULL, 0, 1, 1)",
            [],
        )
        .unwrap();
    w.conn()
        .execute(
            "UPDATE faces SET person_id = 1 WHERE id = ?1",
            params![f1.0],
        )
        .unwrap();

    // Insert unassigned faces f2 and f3 matching person 1
    let f2 = record_asset_faces(
        &mut w,
        &ident::hex(&[2; 32]),
        "m",
        "c",
        &[face(96, 0.95, basis(0))],
    )
    .unwrap()[0];
    let f3 = record_asset_faces(
        &mut w,
        &ident::hex(&[3; 32]),
        "m",
        "c",
        &[face(96, 0.95, basis(0))],
    )
    .unwrap()[0];

    // Take snapshot BEFORE user actions
    let reader = open_reader(&dir).unwrap();
    let snap = load_cluster_snapshot(&reader).unwrap();
    let assignments = cluster::assign_f16(
        &snap.assigned,
        &snap.unassigned,
        &snap.rejects,
        &Config::default(),
    );
    assert_eq!(assignments.len(), 2);

    // Concurrent user actions between snapshot and apply:
    // 1. User names person 1 "Sara"
    rename_person(&mut w, PersonId(1), Some("Sara")).unwrap();
    // 2. User rejects f2 from person 1 ("Not this person" during a pass)
    w.conn()
        .execute(
            "INSERT INTO face_rejects(face_id, person_id) VALUES(?1, 1)",
            params![f2.0],
        )
        .unwrap();

    // Apply cluster pass
    let rep = apply_cluster_assignments(&mut w, &assignments, MIN_FACES).unwrap();
    assert_eq!(rep.applied, 1, "only f3 applies; f2 blocked by CAS reject");
    assert_eq!(rep.skipped_cas, 1);

    // User's name "Sara" survived, f2 stayed unassigned, f3 joined Sara and is searchable
    let name: Option<String> = w
        .conn()
        .query_row("SELECT name FROM people WHERE id = 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(name.as_deref(), Some("Sara"));
    let p_f2: Option<i64> = w
        .conn()
        .query_row(
            "SELECT person_id FROM faces WHERE id = ?1",
            params![f2.0],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(p_f2, None);
    let p_f3: Option<i64> = w
        .conn()
        .query_row(
            "SELECT person_id FROM faces WHERE id = ?1",
            params![f3.0],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(p_f3, Some(1));

    let found = search::run::ids(&reader, &search::parse::parse("person:Sara"), None).unwrap();
    assert_eq!(found.len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_people_4_5_6_grid_person_photos_name_and_search() {
    let dir = temp("grid-name");
    let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
    let r = w.add_root(Path::new("/pics")).unwrap().unwrap();
    w.apply(&[
        put_photo(r.id, "p1.jpg", 1, Some(1_500_000_000)),
        put_photo(r.id, "p2.jpg", 2, Some(1_700_000_000)),
        put_photo(r.id, "p3.jpg", 3, Some(1_600_000_000)),
        put_photo(r.id, "p4.jpg", 4, Some(1_650_000_000)),
        put_photo(r.id, "p5.jpg", 5, Some(1_680_000_000)),
        put_photo(r.id, "p6.jpg", 6, Some(1_690_000_000)),
    ])
    .unwrap();

    // Cluster A (4 photos, basis 0) — p1 has TWO faces of person A (both basis 0)
    record_asset_faces(
        &mut w,
        &ident::hex(&[1; 32]),
        "m",
        "c",
        &[face(36, 0.91, basis(0)), face(128, 0.99, basis(0))],
    )
    .unwrap();
    for b in [2u8, 3, 4] {
        record_asset_faces(
            &mut w,
            &ident::hex(&[b; 32]),
            "m",
            "c",
            &[face(96, 0.92, basis(0))],
        )
        .unwrap();
    }
    // Cluster B (3 photos, basis 1)
    for b in [4u8, 5, 6] {
        // Note: p4 gets a second face (person B)
        let mut faces = Vec::new();
        if b == 4 {
            faces.push(face(96, 0.92, basis(0)));
        }
        faces.push(face(100, 0.95, basis(1)));
        record_asset_faces(&mut w, &ident::hex(&[b; 32]), "m", "c", &faces).unwrap();
    }

    let rep = cluster_unassigned(&mut w, &Config::default()).unwrap();
    assert_eq!(rep.created_people, 2);

    let reader = open_reader(&dir).unwrap();
    let grid = list_people(&reader, false).unwrap();
    assert_eq!(grid.len(), 2);
    // Person A has 4 photos (5 faces, p1 counted once!), Person B has 3 photos
    assert_eq!(grid[0].photo_count, 4);
    assert_eq!(grid[0].face_count, 5);
    assert_eq!(grid[1].photo_count, 3);
    // Cover face of Person A is the 128px 0.99 face
    let cover_px: i32 = reader
        .query_row(
            "SELECT px FROM faces WHERE id = ?1",
            params![grid[0].cover_face.unwrap().0],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(cover_px, 128);

    // Person page: distinct items & years from taken_at
    let pp = person_photos(&reader, grid[0].id).unwrap();
    assert_eq!(pp.item_ids.len(), 4);
    assert_eq!(pp.min_taken_at, Some(1_500_000_000));
    assert_eq!(pp.max_taken_at, Some(1_700_000_000));

    // Name Person B "  سارة Sara  " -> trimmed, puts named first in grid, searchable!
    rename_person(&mut w, grid[1].id, Some("  سارة  ")).unwrap();
    let grid_after = list_people(&reader, false).unwrap();
    assert_eq!(grid_after[0].id, grid[1].id, "named person sorts first");
    assert_eq!(grid_after[0].name.as_deref(), Some("سارة"));

    let by_token = search::run::ids(&reader, &search::parse::parse("person:سارة"), None).unwrap();
    assert_eq!(by_token.len(), 3);
    let by_fts = search::run::ids(&reader, &search::parse::parse("سارة"), None).unwrap();
    assert_eq!(by_fts.len(), 3);

    // Duplicate names allowed + 100-char limit + empty clears to unnamed
    let long = "a".repeat(150);
    rename_person(&mut w, grid[0].id, Some(&long)).unwrap();
    let n100: Option<String> = reader
        .query_row(
            "SELECT name FROM people WHERE id = ?1",
            params![grid[0].id.0],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n100.as_ref().unwrap().chars().count(), 100);

    rename_person(&mut w, grid[0].id, Some("سارة")).unwrap();
    assert_eq!(
        search::run::ids(&reader, &search::parse::parse("person:سارة"), None)
            .unwrap()
            .len(),
        6
    );

    rename_person(&mut w, grid[0].id, Some("   ")).unwrap();
    assert_eq!(
        search::run::ids(&reader, &search::parse::parse("person:سارة"), None)
            .unwrap()
            .len(),
        3
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_people_7_8_9_merge_undo_hide_reject_and_cover() {
    let dir = temp("ops");
    let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
    let r = w.add_root(Path::new("/pics")).unwrap().unwrap();
    for b in 1u8..=6 {
        w.apply(&[put_photo(r.id, &format!("{b}.jpg"), b, Some(1_700_000_000))])
            .unwrap();
    }
    for b in 1u8..=3 {
        record_asset_faces(
            &mut w,
            &ident::hex(&[b; 32]),
            "m",
            "c",
            &[face(96, 0.95, basis(0))],
        )
        .unwrap();
    }
    for b in 4u8..=6 {
        record_asset_faces(
            &mut w,
            &ident::hex(&[b; 32]),
            "m",
            "c",
            &[face(96, 0.95, basis(1))],
        )
        .unwrap();
    }
    cluster_unassigned(&mut w, &Config::default()).unwrap();
    let reader = open_reader(&dir).unwrap();
    let people = list_people(&reader, false).unwrap();
    let (p1, p2) = (people[0].id, people[1].id);
    rename_person(&mut w, p2, Some("Omar")).unwrap();

    // Merge unnamed p1 with named p2 (Omar) -> p1 adopts "Omar", p2 gets merged_into
    let undo = merge_people(&mut w, p1, p2).unwrap().unwrap();
    assert!(undo.adopted_other_name);
    let after_merge = list_people(&reader, false).unwrap();
    assert_eq!(after_merge.len(), 1);
    assert_eq!(after_merge[0].id, p1);
    assert_eq!(after_merge[0].name.as_deref(), Some("Omar"));
    assert_eq!(after_merge[0].photo_count, 6);

    // Undo merge -> exactly p2's faces return, p1 unnamed again
    assert!(undo_merge(&mut w, &undo).unwrap());
    let after_undo = list_people(&reader, false).unwrap();
    assert_eq!(after_undo.len(), 2);
    assert_eq!(after_undo[0].id, p2);
    assert_eq!(after_undo[0].name.as_deref(), Some("Omar"));
    assert_eq!(after_undo[1].id, p1);
    assert_eq!(after_undo[1].name, None);

    // Re-merge and purge_merged
    let _undo2 = merge_people(&mut w, p2, p1).unwrap().unwrap();
    assert_eq!(purge_merged(&mut w, None).unwrap(), 1);
    assert_eq!(face_counts(&reader).unwrap().people, 1);

    // Hide & unhide Omar (p2)
    assert!(set_hidden(&mut w, p2, true).unwrap());
    assert!(list_people(&reader, false).unwrap().is_empty());
    assert_eq!(list_people(&reader, true).unwrap().len(), 1);
    assert!(
        search::run::ids(&reader, &search::parse::parse("person:Omar"), None)
            .unwrap()
            .is_empty()
    );
    assert!(
        search::run::ids(&reader, &search::parse::parse("Omar"), None)
            .unwrap()
            .is_empty()
    );
    assert!(set_hidden(&mut w, p2, false).unwrap());
    assert_eq!(
        search::run::ids(&reader, &search::parse::parse("person:Omar"), None)
            .unwrap()
            .len(),
        6
    );

    // Use as Omar's photo (set cover)
    let aid6 = ident::hex(&[6; 32]);
    let cover = set_cover_face(&mut w, p2, &aid6).unwrap().unwrap();
    assert_eq!(
        list_people(&reader, false).unwrap()[0].cover_face,
        Some(cover)
    );

    // Not this person on photo 6 -> leaves Omar's grid, clears cover, never rejoins Omar
    let rej_undo = reject_photo(&mut w, p2, &aid6).unwrap().unwrap();
    assert_eq!(person_photos(&reader, p2).unwrap().item_ids.len(), 5);
    assert_ne!(
        list_people(&reader, false).unwrap()[0].cover_face,
        Some(cover)
    );
    // Re-run clustering: rejected face must NEVER rejoin p2
    cluster_unassigned(&mut w, &Config::default()).unwrap();
    assert_eq!(person_photos(&reader, p2).unwrap().item_ids.len(), 5);

    // Undo reject -> returns photo and cover face
    assert!(undo_reject(&mut w, &rej_undo).unwrap());
    assert_eq!(person_photos(&reader, p2).unwrap().item_ids.len(), 6);
    assert_eq!(
        list_people(&reader, false).unwrap()[0].cover_face,
        Some(cover)
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-PEOPLE-10 & Guard 3: deleting all face data wipes both catalog and WAL bytes.
#[test]
fn ac_people_guard_secure_delete() {
    let dir = temp("secure-del");
    let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
    let r = w.add_root(Path::new("/pics")).unwrap().unwrap();
    w.apply(&[
        put_photo(r.id, "sunrise_trip.jpg", 1, Some(1_700_000_000)),
        put_photo(r.id, "sunset_trip.jpg", 2, Some(1_700_000_100)),
        put_photo(r.id, "beach_trip.jpg", 3, Some(1_700_000_200)),
    ])
    .unwrap();

    // Keep a job-1 (categories) ml_done row to ensure only job 2 is deleted
    w.conn()
        .execute(
            "INSERT INTO ml_done(asset_id, job, model, content_id, at) VALUES(?1, 1, 'cats.1', ?1, 10)",
            params![ident::hex(&[1; 32])],
        )
        .unwrap();

    // Distinctive 128-D embedding whose 256-byte f16 LE representation we will search for on disk.
    let mut marker = [0.0f32; super::super::embed::DIM];
    for (i, x) in marker.iter_mut().enumerate() {
        *x = ((i as f32) + 1.0) * 0.123_45;
    }
    let expected_blob = super::super::embed::encode_f16_le(&marker);

    for b in 1u8..=3 {
        record_asset_faces(
            &mut w,
            &ident::hex(&[b; 32]),
            "m",
            "c",
            &[face(96, 0.95, marker)],
        )
        .unwrap();
    }
    cluster_unassigned(&mut w, &Config::default()).unwrap();
    let people = list_people(w.conn(), false).unwrap();
    rename_person(&mut w, people[0].id, Some("Sara")).unwrap();

    // Confirm the 256-byte embedding IS present in db or wal before delete
    w.checkpoint().unwrap();
    let db_before = std::fs::read(dir.join(db::FILE)).unwrap();
    assert!(
        db_before
            .windows(expected_blob.len())
            .any(|win| win == expected_blob),
        "sanity check: embedding bytes exist in catalog before delete"
    );

    // Delete all face data!
    delete_all_face_data(&mut w).unwrap();

    let reader = open_reader(&dir).unwrap();
    assert_eq!(face_counts(&reader).unwrap(), FaceCounts::default());
    let job1: i64 = reader
        .query_row("SELECT count(*) FROM ml_done WHERE job = 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    let job2: i64 = reader
        .query_row("SELECT count(*) FROM ml_done WHERE job = 2", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(job1, 1, "categories ml_done stays");
    assert_eq!(job2, 0, "faces ml_done deleted");

    // FTS still works after VACUUM + backfill, and Sara no longer matches
    assert_eq!(
        search::run::ids(&reader, &search::parse::parse("sunrise_trip"), None)
            .unwrap()
            .len(),
        1
    );
    assert!(
        search::run::ids(&reader, &search::parse::parse("Sara"), None)
            .unwrap()
            .is_empty()
    );
    drop(reader);
    drop(w);

    // Guard 3 (`ac_people_guard_secure_delete`): byte-search BOTH library.db and library.db-wal
    let db_after = std::fs::read(dir.join(db::FILE)).unwrap();
    assert!(
        !db_after
            .windows(32)
            .any(|win| expected_blob.windows(32).any(|chunk| win == chunk)),
        "catalog file must not contain any 32-byte slice of deleted embedding"
    );
    let wal_path = dir.join(format!("{}-wal", db::FILE));
    if wal_path.exists() {
        let wal_after = std::fs::read(&wal_path).unwrap();
        assert!(
            !wal_after
                .windows(32)
                .any(|win| expected_blob.windows(32).any(|chunk| win == chunk)),
            "WAL file must not contain any 32-byte slice of deleted embedding"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-PEOPLE-4/5 (data side): the list counts only live photos, and a person's page lists each
/// photo once.
#[test]
fn ac_people_4_the_list_and_a_person_page_read_live_photos_only() {
    let dir = temp("view");
    let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
    let r = w.add_root(Path::new("/pics")).unwrap().unwrap();
    w.apply(&[
        put_photo(r.id, "a.jpg", 1, Some(1_500_000_000)),
        put_photo(r.id, "b.jpg", 2, Some(1_600_000_000)),
        put_photo(r.id, "c.jpg", 3, Some(1_700_000_000)),
    ])
    .unwrap();
    let (a, b, c) = (
        ident::hex(&[1; 32]),
        ident::hex(&[2; 32]),
        ident::hex(&[3; 32]),
    );
    record_asset_faces(
        &mut w,
        &a,
        "m",
        "c",
        &[face(96, 0.95, basis(0)), face(96, 0.95, basis(0))],
    )
    .unwrap();
    record_asset_faces(&mut w, &b, "m", "c", &[face(96, 0.95, basis(0))]).unwrap();
    record_asset_faces(&mut w, &c, "m", "c", &[face(96, 0.95, basis(0))]).unwrap();
    cluster_unassigned(&mut w, &Config::default()).unwrap();
    let reader = open_reader(&dir).unwrap();
    let list = crate::people::view::load_list(&reader, &dir, false).unwrap();
    assert_eq!(list.people.len(), 1);
    assert_eq!(list.people[0].photos, 3, "three photos, four faces");
    let page = crate::people::view::load_person(&reader, list.people[0].id)
        .unwrap()
        .unwrap();
    assert_eq!(page.items.len(), 3);
    assert_eq!(page.taken, Some((1_500_000_000, 1_700_000_000)));
    assert!(
        crate::people::view::load_person(&reader, 999)
            .unwrap()
            .is_none()
    );
    // a photo gone missing leaves the list's count
    w.conn()
        .execute(
            "UPDATE assets SET missing_since = 1 WHERE id = ?1",
            params![b],
        )
        .unwrap();
    let list = crate::people::view::load_list(&open_reader(&dir).unwrap(), &dir, false).unwrap();
    assert_eq!(list.people[0].photos, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-PEOPLE-10: after "Delete all face data" no row of any table, the change log included, still
/// holds a person's name.
#[test]
fn ac_people_10_a_name_does_not_survive_delete_all_face_data() {
    let dir = temp("name-gone");
    let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
    let r = w.add_root(Path::new("/pics")).unwrap().unwrap();
    w.apply(&[
        put_photo(r.id, "a.jpg", 1, Some(1_700_000_000)),
        put_photo(r.id, "b.jpg", 2, Some(1_700_000_100)),
        put_photo(r.id, "c.jpg", 3, Some(1_700_000_200)),
    ])
    .unwrap();
    for b in 1u8..=3 {
        record_asset_faces(
            &mut w,
            &ident::hex(&[b; 32]),
            "m",
            "c",
            &[face(96, 0.95, basis(0))],
        )
        .unwrap();
    }
    cluster_unassigned(&mut w, &Config::default()).unwrap();
    let p = list_people(w.conn(), false).unwrap()[0].id;
    rename_person(&mut w, p, Some("Zzyzx Quillfeather")).unwrap();
    delete_all_face_data(&mut w).unwrap();
    let conn = w.conn();
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for t in tables {
        let cols: Vec<String> = conn
            .prepare(&format!("SELECT name FROM pragma_table_info('{t}')"))
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for c in cols {
            let n: i64 = conn
                .query_row(
                    &format!("SELECT count(*) FROM \"{t}\" WHERE CAST(\"{c}\" AS TEXT) LIKE '%Quillfeather%'"),
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            assert_eq!(n, 0, "{t}.{c} still holds the name");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
