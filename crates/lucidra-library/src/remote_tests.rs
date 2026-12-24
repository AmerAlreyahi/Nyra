// SPDX-License-Identifier: GPL-3.0-or-later
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lucidra_sources::fake::Fake;

use super::*;
use crate::{Catalog, Cmd, Event, Library, Options};

const S: Source = [0x5e; 16];

/// An item on the fake server.
#[derive(Clone)]
struct There {
    n: u8,
    taken: &'static str,
    changed: i64,
    favorite: bool,
    checksum: &'static str,
}

fn there(n: u8, taken: &'static str) -> There {
    There {
        n,
        taken,
        changed: 1000,
        favorite: false,
        checksum: "a",
    }
}

type Items = Arc<Mutex<Vec<There>>>;

fn id(n: u8) -> ItemId {
    [n; 16]
}

/// Answers as Immich does: pages of two, `updatedAfter`, the months, a month.
fn immich(items: &Items) -> Fake {
    let items = items.clone();
    Fake::new(move |a| {
        let items = items.lock().unwrap().clone();
        let text = match a.at.split('?').next().unwrap() {
            "/api/search/metadata" => {
                let number = |k: &str| {
                    let at = a.body.find(&format!("\"{k}\":"))? + k.len() + 3;
                    let digits: String = a.body[at..]
                        .chars()
                        .take_while(char::is_ascii_digit)
                        .collect();
                    digits.parse::<usize>().ok()
                };
                let after = match a.body.contains("updatedAfter") {
                    // (1970-01-01T00:00:0N.000Z: whole seconds do for these tests)
                    true => {
                        a.body.split("T00:00:0").nth(1).unwrap()[..1]
                            .parse::<i64>()
                            .unwrap()
                            * 1000
                    }
                    false => 0,
                };
                let found: Vec<&There> = items.iter().filter(|i| i.changed >= after).collect();
                let page = number("page").unwrap();
                let shown: Vec<String> = found
                    .iter()
                    .skip((page - 1) * 2)
                    .take(2)
                    .map(|i| json(i))
                    .collect();
                let next = match found.len() > page * 2 {
                    true => format!("\"{}\"", page + 1),
                    false => "null".into(),
                };
                format!(
                    r#"{{"assets":{{"items":[{}],"nextPage":{next}}}}}"#,
                    shown.join(",")
                )
            }
            "/api/timeline/buckets" => {
                let mut months: Vec<&str> = items.iter().map(|i| &i.taken[..7]).collect();
                months.sort_unstable();
                months.dedup();
                let count = |m: &str| items.iter().filter(|i| i.taken.starts_with(m)).count();
                let all: Vec<String> = (months.iter())
                    .map(|m| format!(r#"{{"timeBucket":"{m}-01","count":{}}}"#, count(m)))
                    .collect();
                format!("[{}]", all.join(","))
            }
            "/api/timeline/bucket" => {
                let month = a.at.split("timeBucket=").nth(1).unwrap()[..7].to_string();
                let ids: Vec<String> = (items.iter().filter(|i| i.taken.starts_with(&month)))
                    .map(|i| format!("\"{}\"", remote::hex(&id(i.n))))
                    .collect();
                format!(r#"{{"id":[{}]}}"#, ids.join(","))
            }
            _ => return (404, vec![]),
        };
        (200, text.into_bytes())
    })
}

fn json(i: &There) -> String {
    format!(
        r#"{{"id":"{}","type":"{}","originalFileName":"photo {}.jpg","localDateTime":"{}T10:00:00.000Z",
        "updatedAt":"1970-01-01T00:00:0{}.000Z","isFavorite":{},"checksum":"{}","width":400,"height":300,
        "exifInfo":{{"fileSizeInByte":1234}}}}"#,
        remote::hex(&id(i.n)),
        if i.n.is_multiple_of(5) {
            "VIDEO"
        } else {
            "IMAGE"
        },
        i.n,
        i.taken,
        i.changed / 1000,
        i.favorite,
        i.checksum
    )
}

struct Lib {
    lib: Library,
    events: Receiver<Event>,
    dir: std::path::PathBuf,
}

impl Lib {
    fn new(name: &str) -> Lib {
        let dir = std::env::temp_dir().join(format!("nyra-remote-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (tx, events) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        let lib = Library::start(dir.clone(), Options::default(), move |e| {
            let _ = tx.lock().unwrap().send(e);
        });
        Lib { lib, events, dir }
    }

    fn sync(&self, server: &Fake) -> Result<Synced, Stopped> {
        self.sync_while(server, &mut |_| true)
    }

    fn sync_while(
        &self,
        server: &Fake,
        step: &mut dyn FnMut(u64) -> bool,
    ) -> Result<Synced, Stopped> {
        Sync {
            server: &Immich::new(&server.base, "k"),
            source: S,
            data: &self.dir,
            cache: &self.dir.join("cache"),
            shelf: &self.lib.shelf(),
        }
        .run(step)
    }

    /// The catalog once `want` holds.
    fn catalog(&self, want: impl Fn(&Catalog) -> bool) -> Arc<Catalog> {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self
                .events
                .recv_timeout(left)
                .expect("the catalog never came to that")
            {
                Event::Catalog(c) if want(&c) => return c,
                Event::WriteFailed(e) => panic!("{e}"),
                _ => {}
            }
        }
    }
}

impl Drop for Lib {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn five() -> Items {
    Arc::new(Mutex::new(vec![
        there(1, "2026-12-05"),
        there(2, "2026-12-04"),
        there(3, "2026-11-30"),
        there(4, "2025-01-01"),
        there(5, "2024-02-29"),
    ]))
}

#[test]
fn ac_imm_5_the_items_stand_in_the_timeline_with_a_path_that_says_where_they_are() {
    let items = five();
    items.lock().unwrap()[1].favorite = true;
    let server = immich(&items);
    let lib = Lib::new("first");
    assert_eq!(lib.sync(&server), Ok(Synced { put: 5, gone: 0 }));
    let cat = lib.catalog(|c| c.items.len() == 5);
    assert_eq!((cat.images, cat.videos, cat.timeline.len()), (4, 1, 5));
    let newest = cat.timeline[0];
    assert_eq!(&*cat.items[newest as usize].name, "photo 1.jpg");
    let path = cat.path(newest).unwrap();
    assert_eq!(
        remote::parse(&path),
        Some(Remote {
            source: S,
            item: id(1)
        })
    );
    assert!(cat.items[cat.timeline[1] as usize].favorite);
    // every item is found by its path again (the Viewer's heart, a film's neighbours)
    for i in 0..cat.items.len() as u32 {
        assert_eq!(cat.find(&cat.path(i).unwrap()), Some(i));
        assert!(cat.is_remote(i));
    }
    // the folders: years and months, no folder per photo
    let dirs: Vec<String> = cat
        .dirs
        .iter()
        .map(|d| d.name.to_string_lossy().into_owned())
        .collect();
    for d in ["2026", "12", "11", "2025", "2024"] {
        assert!(dirs.iter().any(|x| x == d), "{dirs:?}");
    }
    assert!(dirs.iter().all(|d| d.len() <= 4), "{dirs:?}");
    // not to be shown: gone from the views, there again when they are
    assert!(lib.lib.shelf().show(S, false));
    lib.catalog(|c| c.items.is_empty() && c.roots.is_empty());
    assert!(lib.lib.shelf().show(S, true));
    let cat = lib.catalog(|c| c.items.len() == 5);
    let newest = cat.timeline[0];
    // a rescan of everything leaves them (there is no folder to walk)
    lib.lib.send(Cmd::Rescan(None));
    lib.lib.send(Cmd::Favorite(cat.item_id(newest), true));
    let cat = lib.catalog(|c| c.items.iter().filter(|i| i.favorite).count() == 2);
    assert_eq!(cat.items.len(), 5);
    // nothing of them is looked at for tags or faces, nor waits in the change log
    let conn = db::open_reader(&lib.dir).unwrap();
    let n = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(n("SELECT count(*) FROM roots WHERE smart = 1"), 0);
    assert_eq!(n("SELECT count(*) FROM search_fts"), 5);
}

#[test]
fn ac_imm_6_a_later_sync_asks_for_changes_alone_and_sees_what_is_gone() {
    let items = five();
    // (the server answers "since" with that very moment in it: only this one is of it)
    items.lock().unwrap()[0].changed = 2000;
    let server = immich(&items);
    let lib = Lib::new("later");
    lib.sync(&server).unwrap();
    let first = server.count();
    assert_eq!(first, 4, "three pages and the months");
    assert_eq!(lib.sync(&server).unwrap().gone, 0);
    {
        let mut i = items.lock().unwrap();
        // one deleted, one with another heart, one new
        i.remove(3);
        i[0].favorite = true;
        i[0].changed = 3000;
        i.push(There {
            changed: 3000,
            ..there(6, "2023-06-01")
        });
    }
    let thumb = thumbs::file_at(
        &lib.dir.join("cache"),
        &Remote {
            source: S,
            item: id(4),
        }
        .id(),
        320,
    );
    std::fs::create_dir_all(thumb.parent().unwrap()).unwrap();
    std::fs::write(&thumb, "x").unwrap();
    let before = server.count();
    assert_eq!(lib.sync(&server), Ok(Synced { put: 2, gone: 1 }));
    assert!(!thumb.exists());
    // (one page, the months; the month of the deleted one is empty there: not asked for)
    assert_eq!(server.count() - before, 2);
    let cat =
        lib.catalog(|c| c.items.len() == 5 && c.items.iter().any(|i| &*i.name == "photo 6.jpg"));
    let names: Vec<_> = cat
        .timeline
        .iter()
        .map(|&i| cat.items[i as usize].name.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        [
            "photo 1.jpg",
            "photo 2.jpg",
            "photo 3.jpg",
            "photo 5.jpg",
            "photo 6.jpg"
        ]
    );
    assert!(cat.items[cat.timeline[0] as usize].favorite);
    // an old one comes back without having changed (out of the archive): it is found all the same
    items.lock().unwrap().push(there(4, "2025-01-01"));
    lib.sync(&server).unwrap();
    lib.catalog(|c| c.items.len() == 6);
}

#[test]
fn ac_imm_6_another_day_or_name_moves_the_item_and_a_new_picture_is_told() {
    let items = five();
    let server = immich(&items);
    let lib = Lib::new("moved");
    lib.sync(&server).unwrap();
    {
        let mut i = items.lock().unwrap();
        i[0].taken = "2020-05-05";
        i[0].changed = 2000;
    }
    lib.sync(&server).unwrap();
    let cat = lib.catalog(|c| {
        c.timeline
            .last()
            .is_some_and(|&i| &*c.items[i as usize].name == "photo 1.jpg")
    });
    assert_eq!(cat.items.len(), 5, "it was copied, not moved");
    let shelf = lib.lib.shelf();
    let same = |sum: &str| Asset {
        item: id(9),
        video: false,
        name: "x.jpg".into(),
        size: 1,
        width: 1,
        height: 1,
        taken: 0,
        changed: 0,
        duration_ms: None,
        favorite: false,
        camera: None,
        lens: None,
        checksum: sum.into(),
    };
    let root = shelf.ask(Write::Open(S)).unwrap().root;
    let put = |sum: &str| {
        shelf
            .ask(Write::Put(root, S, vec![same(sum)]))
            .unwrap()
            .changed
    };
    assert_eq!(
        (put("a"), put("a"), put("b")),
        (vec![], vec![], vec![id(9)])
    );
}

#[test]
fn ac_imm_3_disconnecting_leaves_nothing_behind() {
    let items = five();
    let server = immich(&items);
    let lib = Lib::new("closed");
    lib.sync(&server).unwrap();
    let cat = lib.catalog(|c| c.items.len() == 5);
    let cache = lib.dir.join("cache");
    let here = |i: usize, side| thumbs::file_at(&cache, &cat.items[i].id, side);
    let other = thumbs::file_at(&cache, &[0x5e; 32].map(|b: u8| b ^ 1), 320);
    for f in [here(0, 320), here(1, 640), here(2, 1280), other.clone()] {
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, "x").unwrap();
    }
    let shelf = lib.lib.shelf();
    let root = shelf.ask(Write::Open(S)).unwrap().root;
    assert!(shelf.close(S, &cache));
    assert!(!here(0, 320).exists() && !here(1, 640).exists() && !here(2, 1280).exists());
    assert!(other.exists(), "another's thumbnail went too");
    // what a sync still brings does not bring the server back, nor after it was connected anew
    assert_eq!(shelf.ask(Write::Put(root, S, vec![])), None);
    assert_eq!(shelf.ask(Write::Synced(root, S, 5)), None);
    let anew = shelf.ask(Write::Open(S)).unwrap().root;
    assert_ne!(anew, root);
    assert_eq!(shelf.ask(Write::Put(root, S, vec![])), None);
    assert!(shelf.close(S, &cache));
    lib.catalog(|c| c.items.is_empty() && c.roots.is_empty());
    let conn = db::open_reader(&lib.dir).unwrap();
    for table in ["roots", "assets", "asset_paths", "search_fts", "gone_paths"] {
        let n: i64 = conn
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "{table}");
    }
    assert_eq!(last_sync(&conn, &S), Ok(None));
}

#[test]
fn ac_imm_5_a_sync_can_be_stopped_and_a_broken_one_is_not_taken_for_whole() {
    let items = five();
    let server = immich(&items);
    let lib = Lib::new("stopped");
    let r = lib.sync_while(&server, &mut |n| n < 2);
    assert_eq!(r, Err(Stopped::Asked));
    lib.catalog(|c| c.items.len() == 2);
    let gone = Fake::new(|_| (500, vec![]));
    assert_eq!(lib.sync(&gone), Err(Stopped::Server(Fault::Refused(500))));
    assert_eq!(
        lib.sync(&server),
        Ok(Synced { put: 5, gone: 0 }),
        "the next one reads it whole"
    );
}

/// AC-IMM-12: `cargo test -p lucidra-library --release -- --ignored imm_12 --nocapture`.
#[test]
#[ignore = "a measurement"]
fn ac_imm_12_a_hundred_thousand_server_items() {
    let lib = Lib::new("many");
    let shelf = lib.lib.shelf();
    let root = shelf.ask(Write::Open(S)).unwrap().root;
    let t = Instant::now();
    for page in 0..100u32 {
        let of = |i: u32| {
            let n = page * 1000 + i;
            let mut item = [0; 16];
            item[..4].copy_from_slice(&n.to_be_bytes());
            Asset {
                item,
                video: n.is_multiple_of(20),
                name: format!("IMG_{n:06}.jpg"),
                size: 3_000_000,
                width: 4000,
                height: 3000,
                taken: 1_766_000_000 - i64::from(n) * 3000,
                changed: 1,
                duration_ms: None,
                favorite: false,
                camera: Some("Canon R6".into()),
                lens: None,
                checksum: n.to_string(),
            }
        };
        shelf
            .ask(Write::Put(root, S, (0..1000).map(of).collect()))
            .unwrap();
    }
    eprintln!("written in {} ms", t.elapsed().as_millis());
    let conn = db::open_reader(&lib.dir).unwrap();
    let t = Instant::now();
    let cat = crate::catalog::load(&conn).unwrap();
    eprintln!(
        "loaded in {} ms, {} items, {} folders",
        t.elapsed().as_millis(),
        cat.items.len(),
        cat.dirs.len()
    );
    let t = Instant::now();
    let known: usize = known(&conn, &S).unwrap().values().map(HashSet::len).sum();
    eprintln!("compared in {} ms, {known}", t.elapsed().as_millis());
}
