// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-FAV-1: a favourite is stored on the asset (its content id), so it survives a rename and a
//! move inside the library; it is logged; the catalog carries it.
use std::path::Path;

use crate::catalog::{self, Catalog};
use crate::db::{self, Facts, Row};
use crate::kind::Kind;

fn temp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-fav-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn put(root: i64, rel: &str, id: u8, kind: Kind) -> Row {
    Row::Put {
        root,
        rel: rel.into(),
        mtime: 1_000_000,
        facts: Box::new(Facts {
            id: [id; 32],
            kind,
            ext: "jpg".into(),
            size: 10,
            width: Some(4),
            height: Some(3),
            orientation: None,
            duration_ms: None,
            taken_at: Some(100),
            taken_sub_ms: None,
            modified_at: 5,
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

fn names_of_favorites(cat: &Catalog) -> Vec<String> {
    let mut v: Vec<String> = cat
        .items
        .iter()
        .filter(|i| i.favorite)
        .map(|i| i.name.to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn ac_fav_1_a_favourite_is_stored_loaded_and_logged() {
    let dir = temp("store");
    let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
    let r = w.add_root(Path::new("/pics")).unwrap().unwrap();
    w.apply(&[
        put(r.id, "a.jpg", 1, Kind::Image),
        put(r.id, "clip.mp4", 2, Kind::Video),
    ])
    .unwrap();
    let load = || catalog::load(&db::open_reader(&dir).unwrap()).unwrap();
    assert!(names_of_favorites(&load()).is_empty(), "none by default");
    assert!(w.set_favorite(&[1; 32], true).unwrap());
    assert!(w.set_favorite(&[2; 32], true).unwrap(), "a video too");
    assert!(
        !w.set_favorite(&[1; 32], true).unwrap(),
        "already on: nothing changes, nothing is logged"
    );
    assert_eq!(names_of_favorites(&load()), ["a.jpg", "clip.mp4"]);
    assert!(w.set_favorite(&[1; 32], false).unwrap());
    assert_eq!(names_of_favorites(&load()), ["clip.mp4"]);
    assert!(
        !w.set_favorite(&[9; 32], true).unwrap(),
        "an id the catalog does not hold changes nothing"
    );
    let logged: i64 = w
        .conn()
        .query_row(
            "SELECT count(*) FROM change_log WHERE entity = 'asset' AND op = 'update'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(logged, 3, "on, on, off");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_fav_1_a_favourite_survives_a_rename_and_an_arabic_name() {
    let dir = temp("rename");
    let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
    let r = w.add_root(Path::new("/pics")).unwrap().unwrap();
    w.apply(&[put(r.id, "رحلة/صورة.jpg", 1, Kind::Image)])
        .unwrap();
    w.sweep(r.id, &Default::default()).unwrap();
    assert!(w.set_favorite(&[1; 32], true).unwrap());
    // renamed (and moved into another folder): the next scan finds the same content under a new
    // path, and the old path is swept
    w.apply(&[put(r.id, "عائلة/جديد.jpg", 1, Kind::Image)])
        .unwrap();
    w.sweep(r.id, &Default::default()).unwrap();
    let cat = catalog::load(&db::open_reader(&dir).unwrap()).unwrap();
    assert_eq!(cat.items.len(), 1);
    assert_eq!(names_of_favorites(&cat), ["جديد.jpg"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_fav_1_the_catalog_edit_marks_one_item_without_touching_the_rest() {
    let dir = temp("edit");
    let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
    let r = w.add_root(Path::new("/pics")).unwrap().unwrap();
    w.apply(&[
        put(r.id, "a.jpg", 1, Kind::Image),
        put(r.id, "b.jpg", 2, Kind::Image),
    ])
    .unwrap();
    let cat = catalog::load(&db::open_reader(&dir).unwrap()).unwrap();
    let a = cat.items.iter().position(|i| &*i.name == "a.jpg").unwrap() as u32;
    let on = cat.favored(a, true).unwrap();
    assert_eq!(names_of_favorites(&on), ["a.jpg"]);
    assert!(
        names_of_favorites(&cat).is_empty(),
        "the original is as it was"
    );
    assert!(cat.favored(99, true).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}
